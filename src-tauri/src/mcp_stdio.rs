use crate::config::{app_data_dir, ensure_mcp_token, mcp_port};
use serde_json::{json, Value};
use std::io::{self, BufRead, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

/// Lightweight stdio-to-Streamable-HTTP bridge (`command-hud.exe --mcp-stdio`).
/// Allows Claude Desktop and any stdio-only MCP client to connect to the running
/// CommandHUD instance seamlessly without manually pasting Bearer tokens.
pub fn run_stdio_bridge() -> i32 {
    let dir = app_data_dir();
    let port = mcp_port();
    let token = match ensure_mcp_token(&dir) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("[command-hud --mcp-stdio] {e}");
            return 1;
        }
    };

    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line_res in stdin.lock().lines() {
        let line = match line_res {
            Ok(l) => l,
            Err(_) => break,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        match post_loopback_mcp(port, &token, trimmed) {
            Ok((202, _)) => {
                // Notification accepted — no response emitted on stdout
            }
            Ok((200, body)) => {
                let clean = body.trim();
                if !clean.is_empty() {
                    let _ = writeln!(stdout, "{clean}");
                    let _ = stdout.flush();
                }
            }
            Ok((status, body)) => {
                let id = extract_id(trimmed);
                let err = json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {
                        "code": -32000,
                        "message": format!("CommandHUD MCP HTTP {status}: {}", body.trim())
                    }
                });
                let _ = writeln!(stdout, "{err}");
                let _ = stdout.flush();
            }
            Err(msg) => {
                let id = extract_id(trimmed);
                let err = json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {
                        "code": -32000,
                        "message": msg
                    }
                });
                let _ = writeln!(stdout, "{err}");
                let _ = stdout.flush();
            }
        }
    }

    0
}

fn extract_id(raw: &str) -> Value {
    serde_json::from_str::<Value>(raw)
        .ok()
        .and_then(|v| v.get("id").cloned())
        .unwrap_or(Value::Null)
}

fn post_loopback_mcp(port: u16, token: &str, body: &str) -> Result<(u16, String), String> {
    let addr = format!("127.0.0.1:{port}");
    let mut stream = TcpStream::connect(&addr).map_err(|e| {
        format!("CommandHUD desktop app is not reachable on http://{addr}/mcp ({e}). Launch CommandHUD first.")
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(25)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nAccept: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
        body.len(),
        body
    );

    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("Failed sending request to CommandHUD: {e}"))?;
    let _ = stream.flush();

    let mut raw_resp = Vec::new();
    stream
        .read_to_end(&mut raw_resp)
        .map_err(|e| format!("Failed reading response from CommandHUD: {e}"))?;

    parse_http_response(&raw_resp)
}

fn parse_http_response(raw: &[u8]) -> Result<(u16, String), String> {
    let text = String::from_utf8_lossy(raw);
    let Some((head, body_raw)) = text.split_once("\r\n\r\n") else {
        return Err("Malformed HTTP response from CommandHUD.".to_string());
    };

    let status_line = head.lines().next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(500);

    let is_chunked = head
        .lines()
        .any(|l| l.to_ascii_lowercase().starts_with("transfer-encoding:") && l.to_ascii_lowercase().contains("chunked"));

    let body = if is_chunked {
        decode_chunked(body_raw)
    } else {
        body_raw.to_string()
    };

    Ok((status, body))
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
        rest = after_size[size..].strip_prefix("\r\n").unwrap_or(&after_size[size..]);
    }
    out
}
