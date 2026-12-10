use crate::config::shortcuts_path;
use crate::inspector::{list_listening_ports, list_top_processes};
use crate::shortcuts::{execute_shortcut, find_shortcut, load_shortcuts};
use crate::AppContext;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::Command;
use std::time::Duration;

const OLLAMA_HOST: &str = "127.0.0.1";
const OLLAMA_PORT: u16 = 11434;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct OllamaStatus {
    pub installed: bool,
    pub running: bool,
    pub models: Vec<String>,
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AiActionPreview {
    pub action_type: String,
    pub summary: String,
    pub executed: bool,
    pub requires_confirm: bool,
    pub payload: Value,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LocalAiReply {
    pub model: String,
    pub reply: String,
    pub action: Option<AiActionPreview>,
}

#[derive(Deserialize, Debug)]
struct StructuredModelOutput {
    reply: String,
    #[serde(default)]
    action: Option<Value>,
}

pub fn check_ollama_installed() -> bool {
    Command::new("ollama")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn start_ollama_daemon() -> Result<String, String> {
    Command::new("ollama")
        .arg("serve")
        .spawn()
        .map_err(|e| format!("Failed starting `ollama serve`: {e}"))?;
    Ok("Started local Ollama server in background. Refreshing models...".to_string())
}

pub fn get_ollama_status() -> OllamaStatus {
    let installed = check_ollama_installed();
    match http_loopback(OLLAMA_HOST, OLLAMA_PORT, "GET", "/api/tags", None, 2) {
        Ok((200, body)) => {
            let models = serde_json::from_str::<Value>(&body)
                .ok()
                .and_then(|v| v.get("models")?.as_array().cloned())
                .map(|arr| {
                    arr.into_iter()
                        .filter_map(|m| m.get("name")?.as_str().map(|s| s.to_string()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            OllamaStatus {
                installed: true,
                running: true,
                models,
                error: None,
            }
        }
        Ok((status, body)) => OllamaStatus {
            installed,
            running: false,
            models: vec![],
            error: Some(format!("Ollama returned HTTP {status}: {}", body.trim())),
        },
        Err(e) => OllamaStatus {
            installed,
            running: false,
            models: vec![],
            error: Some(e),
        },
    }
}

pub fn ask_local_ollama(
    ctx: &AppContext,
    model: &str,
    prompt: &str,
) -> Result<LocalAiReply, String> {
    let clean_prompt = prompt.trim();
    if clean_prompt.is_empty() {
        return Err("Prompt cannot be empty.".to_string());
    }
    let clean_model = model.trim();
    if clean_model.is_empty() {
        return Err("Select a local Ollama model first.".to_string());
    }

    // Gather live, compact Windows context for grounded answers
    let metrics = ctx.telemetry.cached_or_fresh(Duration::from_secs(2));
    let top_procs = list_top_processes(&ctx.telemetry.system, 8);
    let ports = list_listening_ports(&ctx.telemetry.system, None, None).unwrap_or_default();
    let tasks = ctx.store.list_tasks(None).unwrap_or_default();
    let shortcuts = load_shortcuts(&shortcuts_path(&ctx.config_dir)).unwrap_or_default();

    let context_blob = json!({
        "metrics": {
            "cpu_percent": metrics.cpu_usage.round(),
            "ram_used_mb": metrics.used_memory / (1024 * 1024),
            "ram_total_mb": metrics.total_memory / (1024 * 1024),
            "battery_available": metrics.battery_available,
            "battery_level": metrics.battery_level,
            "is_charging": metrics.is_charging
        },
        "top_processes": top_procs.iter().map(|p| json!({
            "pid": p.pid, "name": p.name, "cpu": p.cpu_usage.round(), "mem_mb": p.memory_bytes / (1024 * 1024)
        })).collect::<Vec<_>>(),
        "listening_ports": ports.iter().take(20).map(|p| json!({
            "port": p.port, "process": p.process_name, "pid": p.pid
        })).collect::<Vec<_>>(),
        "tasks": tasks.iter().take(15).map(|t| json!({
            "id": t.id, "title": t.title, "status": t.status, "priority": t.priority
        })).collect::<Vec<_>>(),
        "allowlisted_shortcuts": shortcuts.iter().map(|s| json!({
            "id": s.id, "label": s.label, "requires_confirm": s.requires_confirm
        })).collect::<Vec<_>>()
    });

    let system_prompt = format!(
        "You are CommandHUD Local AI on Windows. Be crisp, technical, and concise. \
You MUST respond with valid JSON matching this schema: \
{{\"reply\": \"string\", \"action\": null | {{\"type\": \"add_task\", \"title\": \"string\", \"priority\": 0|1|2}} | {{\"type\": \"complete_task\", \"id\": number}} | {{\"type\": \"run_shortcut\", \"id\": \"allowlisted_id\"}} | {{\"type\": \"kill_port\", \"port\": number}}}}. \
Only include an `action` if the user explicitly asked to perform one; otherwise set `action` to null. \
Never invent shortcut IDs outside `allowlisted_shortcuts`.\n\nLIVE_SYSTEM_CONTEXT:\n{}",
        serde_json::to_string(&context_blob).unwrap_or_default()
    );

    let req_body = json!({
        "model": clean_model,
        "stream": false,
        "format": "json",
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": clean_prompt }
        ]
    });

    let (status, resp_body) = http_loopback(
        OLLAMA_HOST,
        OLLAMA_PORT,
        "POST",
        "/api/chat",
        Some(&req_body.to_string()),
        60,
    )?;

    if status != 200 {
        return Err(format!("Ollama chat error (HTTP {status}): {}", resp_body.trim()));
    }

    let envelope: Value = serde_json::from_str(&resp_body)
        .map_err(|e| format!("Invalid Ollama response JSON: {e}"))?;
    let content = envelope
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .unwrap_or("")
        .trim();

    let parsed = parse_model_json(content);
    let mut action_preview: Option<AiActionPreview> = None;

    if let Some(action_val) = parsed.action {
        let action_type = action_val
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        match action_type.as_str() {
            "add_task" => {
                if let Some(title) = action_val.get("title").and_then(|v| v.as_str()) {
                    let prio = action_val
                        .get("priority")
                        .and_then(|v| v.as_i64())
                        .map(|p| p as i32);
                    if let Ok(task) = ctx.store.add_task(title, prio, None) {
                        let _ = ctx.store.log_audit(
                            "ui",
                            "local_ai:add_task",
                            Some(title),
                            "ok",
                        );
                        action_preview = Some(AiActionPreview {
                            action_type,
                            summary: format!("Added task #{}: {}", task.id, task.title),
                            executed: true,
                            requires_confirm: false,
                            payload: json!(task),
                        });
                    }
                }
            }
            "complete_task" => {
                if let Some(id) = action_val.get("id").and_then(|v| v.as_i64()) {
                    if let Ok(task) = ctx.store.update_task_status(id, "done") {
                        let _ = ctx.store.log_audit(
                            "ui",
                            "local_ai:complete_task",
                            Some(&format!("id={id}")),
                            "ok",
                        );
                        action_preview = Some(AiActionPreview {
                            action_type,
                            summary: format!("Completed task #{}: {}", task.id, task.title),
                            executed: true,
                            requires_confirm: false,
                            payload: json!(task),
                        });
                    }
                }
            }
            "run_shortcut" => {
                if let Some(id) = action_val.get("id").and_then(|v| v.as_str()) {
                    if let Ok(entry) = find_shortcut(&shortcuts_path(&ctx.config_dir), id) {
                        if entry.requires_confirm {
                            action_preview = Some(AiActionPreview {
                                action_type,
                                summary: format!(
                                    "Requires confirmation: {} ({})",
                                    entry.label, entry.id
                                ),
                                executed: false,
                                requires_confirm: true,
                                payload: json!({ "id": entry.id, "label": entry.label }),
                            });
                        } else if let Ok(msg) = execute_shortcut(&entry) {
                            let _ = ctx.store.log_audit(
                                "ui",
                                "local_ai:run_shortcut",
                                Some(id),
                                "ok",
                            );
                            action_preview = Some(AiActionPreview {
                                action_type,
                                summary: msg,
                                executed: true,
                                requires_confirm: false,
                                payload: json!({ "id": entry.id }),
                            });
                        }
                    }
                }
            }
            "kill_port" => {
                if let Some(port) = action_val.get("port").and_then(|v| v.as_u64()) {
                    let matching = list_listening_ports(
                        &ctx.telemetry.system,
                        Some(port as u16),
                        Some(port as u16),
                    )
                    .ok()
                    .and_then(|mut v| if v.is_empty() { None } else { Some(v.remove(0)) });

                    if let Some(target) = matching {
                        // Never auto-kill from a local LLM — require explicit UI click
                        action_preview = Some(AiActionPreview {
                            action_type,
                            summary: format!(
                                "Confirm kill :{} — {} (PID {})",
                                target.port, target.process_name, target.pid
                            ),
                            executed: false,
                            requires_confirm: true,
                            payload: json!({
                                "port": target.port,
                                "pid": target.pid,
                                "start_time": target.start_time,
                                "process_name": target.process_name
                            }),
                        });
                    }
                }
            }
            _ => {}
        }
    }

    Ok(LocalAiReply {
        model: clean_model.to_string(),
        reply: parsed.reply,
        action: action_preview,
    })
}

fn parse_model_json(raw: &str) -> StructuredModelOutput {
    let trimmed = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    serde_json::from_str::<StructuredModelOutput>(trimmed).unwrap_or_else(|_| {
        StructuredModelOutput {
            reply: if raw.is_empty() {
                "Empty response from model.".to_string()
            } else {
                raw.to_string()
            },
            action: None,
        }
    })
}

fn http_loopback(
    host: &str,
    port: u16,
    method: &str,
    path: &str,
    body: Option<&str>,
    read_timeout_secs: u64,
) -> Result<(u16, String), String> {
    let addr = format!("{host}:{port}");
    let mut stream = TcpStream::connect(&addr)
        .map_err(|_| format!("Ollama is not running on http://{addr}."))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(read_timeout_secs)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let payload = body.unwrap_or("");
    let req = if body.is_some() {
        format!(
            "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
            payload.len(),
            payload
        )
    } else {
        format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n")
    };

    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("Failed writing to Ollama: {e}"))?;
    let _ = stream.flush();

    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| format!("Failed reading Ollama response: {e}"))?;

    let text = String::from_utf8_lossy(&raw);
    let Some((head, resp_body)) = text.split_once("\r\n\r\n") else {
        return Err("Malformed HTTP response from Ollama.".to_string());
    };
    let status = head
        .lines()
        .next()
        .unwrap_or("")
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(500);

    let is_chunked = head.lines().any(|l| {
        let lower = l.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });

    let decoded = if is_chunked {
        decode_chunked(resp_body)
    } else {
        resp_body.to_string()
    };

    Ok((status, decoded))
}

fn decode_chunked(input: &str) -> String {
    let mut out = String::new();
    let mut rest = input;
    while let Some((size_hex, after_size)) = rest.split_once("\r\n") {
        let size = usize::from_str_radix(size_hex.trim(), 16).unwrap_or(0);
        if size == 0 {
            break;
        }
        if after_size.len() < size {
            out.push_str(after_size);
            break;
        }
        out.push_str(&after_size[..size]);
        rest = after_size[size..]
            .strip_prefix("\r\n")
            .unwrap_or(&after_size[size..]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{decode_chunked, parse_model_json};

    #[test]
    fn parses_plain_and_fenced_model_json() {
        let fenced = "```json\n{\"reply\":\"Port 3000 is held by node.exe\",\"action\":{\"type\":\"kill_port\",\"port\":3000}}\n```";
        let out = parse_model_json(fenced);
        assert_eq!(out.reply, "Port 3000 is held by node.exe");
        assert_eq!(out.action.unwrap()["port"], 3000);

        let fallback = parse_model_json("Just plain text reply");
        assert_eq!(fallback.reply, "Just plain text reply");
        assert!(fallback.action.is_none());
    }

    #[test]
    fn decodes_http_chunked_body() {
        let raw = "5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        assert_eq!(decode_chunked(raw), "hello world");
    }
}
