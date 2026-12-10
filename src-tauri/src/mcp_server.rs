use crate::approval::ApprovalRequest;
use crate::config::{constant_time_eq, shortcuts_path};
use crate::inspector::{kill_process_safe, list_listening_ports, list_top_processes};
use crate::shortcuts::{execute_shortcut, find_shortcut, load_shortcuts};
use crate::AppContext;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Manager};
use uuid::Uuid;

const APPROVAL_TTL_SECS: u64 = 15;

#[derive(Clone)]
pub struct McpState {
    pub ctx: Arc<AppContext>,
    pub app: Option<tauri::AppHandle>,
}

#[derive(Deserialize, Debug)]
struct JsonRpcRequest {
    #[allow(dead_code)]
    jsonrpc: Option<String>,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<JsonRpcError>,
}

#[derive(Serialize)]
struct JsonRpcError {
    code: i32,
    message: String,
}

fn ok_rpc(id: Value, result: Value) -> Response {
    let body = serde_json::to_string(&JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: Some(result),
        error: None,
    })
    .unwrap_or_else(|_| "{}".to_string());

    (
        StatusCode::OK,
        [(
            axum::http::header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        )],
        body,
    )
        .into_response()
}

fn err_rpc(id: Value, code: i32, message: impl Into<String>) -> Response {
    let body = serde_json::to_string(&JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: None,
        error: Some(JsonRpcError {
            code,
            message: message.into(),
        }),
    })
    .unwrap_or_else(|_| "{}".to_string());

    (
        StatusCode::OK,
        [(
            axum::http::header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        )],
        body,
    )
        .into_response()
}

fn tool_text(text: impl Into<String>, is_error: bool) -> Value {
    json!({
        "content": [
            {
                "type": "text",
                "text": text.into()
            }
        ],
        "isError": is_error
    })
}

fn tool_json(data: &impl Serialize) -> Value {
    let serialized = serde_json::to_string_pretty(data).unwrap_or_else(|_| "{}".to_string());
    tool_text(serialized, false)
}

pub fn validate_security_headers(headers: &HeaderMap, port: u16, expected_token: &str) -> Result<(), (StatusCode, &'static str)> {
    // 1. Reject browser-origin requests (blocks CSRF / cross-origin JS fetch)
    if headers.contains_key(axum::http::header::ORIGIN) {
        return Err((
            StatusCode::FORBIDDEN,
            "Origin header rejected: browser cross-origin access is disabled.",
        ));
    }

    // 2. Enforce strict Host header (blocks DNS rebinding attacks)
    let host = headers
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let allowed_ip = format!("127.0.0.1:{port}");
    let allowed_local = format!("localhost:{port}");
    if host != allowed_ip && host != allowed_local {
        return Err((
            StatusCode::FORBIDDEN,
            "Invalid Host header: only 127.0.0.1 or localhost on the configured port is allowed.",
        ));
    }

    // 3. Enforce constant-time Bearer token check
    let auth = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let provided = auth.strip_prefix("Bearer ").unwrap_or("");
    if !constant_time_eq(provided.as_bytes(), expected_token.as_bytes()) {
        return Err((StatusCode::UNAUTHORIZED, "Missing or invalid Bearer token."));
    }

    Ok(())
}

async fn handle_health(State(state): State<McpState>, headers: HeaderMap) -> Response {
    if headers.contains_key(axum::http::header::ORIGIN) {
        return (StatusCode::FORBIDDEN, "Origin rejected").into_response();
    }
    let host = headers
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let port = state.ctx.mcp_port;
    if host != format!("127.0.0.1:{port}") && host != format!("localhost:{port}") {
        return (StatusCode::FORBIDDEN, "Host rejected").into_response();
    }
    (
        StatusCode::OK,
        [(
            axum::http::header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        )],
        r#"{"status":"ok","service":"command-hud-mcp"}"#,
    )
        .into_response()
}

async fn handle_mcp_post(
    State(state): State<McpState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err((status, msg)) =
        validate_security_headers(&headers, state.ctx.mcp_port, &state.ctx.mcp_token)
    {
        return (status, msg).into_response();
    }

    let req: JsonRpcRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => return err_rpc(Value::Null, -32700, format!("Parse error: {e}")),
    };

    // Notifications (no `id`) receive 202 Accepted with empty body per MCP Streamable HTTP spec
    let Some(id) = req.id else {
        return StatusCode::ACCEPTED.into_response();
    };

    match req.method.as_str() {
        "initialize" => {
            let client_ver = req
                .params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("2025-03-26");
            let negotiated = match client_ver {
                "2024-11-05" | "2025-03-26" => client_ver,
                _ => "2025-03-26",
            };
            let session_id = Uuid::new_v4().to_string();
            let mut resp = ok_rpc(
                id,
                json!({
                    "protocolVersion": negotiated,
                    "capabilities": {
                        "tools": {
                            "listChanged": false
                        }
                    },
                    "serverInfo": {
                        "name": "command-hud",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }),
            );
            if let Ok(val) = HeaderValue::from_str(&session_id) {
                resp.headers_mut().insert("mcp-session-id", val);
            }
            resp
        }
        "ping" => ok_rpc(id, json!({})),
        "tools/list" => ok_rpc(id, json!({ "tools": tool_definitions() })),
        "tools/call" => {
            let tool_name = req
                .params
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let args = req
                .params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));

            let result = dispatch_tool(&state, tool_name, args).await;
            ok_rpc(id, result)
        }
        other => err_rpc(id, -32601, format!("Method not found: {other}")),
    }
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "get_system_snapshot",
            "description": "Returns real-time Windows telemetry (CPU %, RAM, physical network speeds, battery) and the top resource-consuming processes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "top_limit": {
                        "type": "integer",
                        "description": "Number of top processes to include (default 10, max 50)."
                    }
                }
            }
        },
        {
            "name": "list_listening_ports",
            "description": "Lists listening local TCP ports mapped to owning PID, executable name, and start_time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "port_min": { "type": "integer", "description": "Optional minimum TCP port filter." },
                    "port_max": { "type": "integer", "description": "Optional maximum TCP port filter." }
                }
            }
        },
        {
            "name": "list_tasks",
            "description": "Lists tasks currently tracked in CommandHUD's floating micro task list.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "status": {
                        "type": "string",
                        "enum": ["open", "doing", "done"],
                        "description": "Optional status filter."
                    }
                }
            }
        },
        {
            "name": "add_task",
            "description": "Adds a new task to CommandHUD and updates the floating pill badge immediately.",
            "inputSchema": {
                "type": "object",
                "required": ["title"],
                "properties": {
                    "title": { "type": "string", "description": "Short task title." },
                    "priority": { "type": "integer", "enum": [0, 1, 2], "description": "0=low, 1=medium, 2=high." },
                    "shortcut_id": { "type": "string", "description": "Optional allowlisted shortcut ID linked to this task." }
                }
            }
        },
        {
            "name": "update_task_status",
            "description": "Updates the status of an existing CommandHUD task.",
            "inputSchema": {
                "type": "object",
                "required": ["id", "status"],
                "properties": {
                    "id": { "type": "integer", "description": "Task numeric ID." },
                    "status": { "type": "string", "enum": ["open", "doing", "done"] }
                }
            }
        },
        {
            "name": "list_shortcuts",
            "description": "Lists allowlisted shortcuts from shortcuts.toml that CommandHUD is permitted to execute.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "run_shortcut",
            "description": "Executes an allowlisted shortcut by ID. Shortcuts marked requires_confirm=true pop a 15-second approval toast on the desktop HUD first.",
            "inputSchema": {
                "type": "object",
                "required": ["id"],
                "properties": {
                    "id": { "type": "string", "description": "Allowlisted shortcut ID from list_shortcuts." }
                }
            }
        },
        {
            "name": "request_kill_port",
            "description": "Requests human approval on the desktop HUD to terminate the process listening on a given TCP port.",
            "inputSchema": {
                "type": "object",
                "required": ["port"],
                "properties": {
                    "port": { "type": "integer", "description": "Listening TCP port number to terminate." }
                }
            }
        }
    ])
}

async fn request_human_approval(state: &McpState, req: ApprovalRequest, rx: tokio::sync::oneshot::Receiver<bool>) -> bool {
    if let Some(app) = &state.app {
        state.ctx.approval_active.store(true, Ordering::SeqCst);
        crate::sync_pill_height(app, &state.ctx);
        if let Some(pill) = app.get_webview_window("pill") {
            let _ = pill.unminimize();
            let _ = pill.show();
        }
        let _ = app.emit("hud://approval-request", &req);
    }

    let approved = state
        .ctx
        .approvals
        .await_decision(&req.id, rx, req.ttl_secs)
        .await;

    if let Some(app) = &state.app {
        let _ = app.emit("hud://approval-resolved", &req.id);
        state.ctx.approval_active.store(false, Ordering::SeqCst);
        crate::sync_pill_height(app, &state.ctx);
    }

    approved
}

async fn dispatch_tool(state: &McpState, name: &str, args: Value) -> Value {
    let ctx = &state.ctx;

    match name {
        "get_system_snapshot" => {
            let limit = args
                .get("top_limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(10)
                .clamp(1, 50) as usize;

            let ctx_clone = ctx.clone();
            let snapshot = tokio::task::spawn_blocking(move || {
                let metrics = ctx_clone.telemetry.cached_or_fresh(Duration::from_secs(2));
                let processes = list_top_processes(&ctx_clone.telemetry.system, limit);
                let active_tasks = ctx_clone.store.count_active_tasks().unwrap_or(0);
                json!({
                    "metrics": metrics,
                    "top_processes": processes,
                    "active_tasks": active_tasks
                })
            })
            .await
            .unwrap_or_else(|e| json!({ "error": format!("Snapshot task failed: {e}") }));

            tool_json(&snapshot)
        }
        "list_listening_ports" => {
            let port_min = args
                .get("port_min")
                .and_then(|v| v.as_u64())
                .and_then(|v| u16::try_from(v).ok());
            let port_max = args
                .get("port_max")
                .and_then(|v| v.as_u64())
                .and_then(|v| u16::try_from(v).ok());

            let ctx_clone = ctx.clone();
            match tokio::task::spawn_blocking(move || {
                list_listening_ports(&ctx_clone.telemetry.system, port_min, port_max)
            })
            .await
            {
                Ok(Ok(ports)) => tool_json(&ports),
                Ok(Err(e)) => tool_text(e, true),
                Err(e) => tool_text(format!("Port scan panicked: {e}"), true),
            }
        }
        "list_tasks" => {
            let status = args.get("status").and_then(|v| v.as_str());
            match ctx.store.list_tasks(status) {
                Ok(tasks) => tool_json(&tasks),
                Err(e) => tool_text(e, true),
            }
        }
        "add_task" => {
            let Some(title) = args.get("title").and_then(|v| v.as_str()) else {
                return tool_text("Missing required argument: title", true);
            };
            let priority = args.get("priority").and_then(|v| v.as_i64()).map(|p| p as i32);
            let shortcut_id = args.get("shortcut_id").and_then(|v| v.as_str());

            match ctx.store.add_task(title, priority, shortcut_id) {
                Ok(task) => {
                    let _ = ctx.store.log_audit(
                        "mcp",
                        "add_task",
                        Some(&args.to_string()),
                        "ok",
                    );
                    if let Some(app) = &state.app {
                        let count = ctx.store.count_active_tasks().unwrap_or(0);
                        let _ = app.emit("tasks://updated", count);
                        let _ = app.emit("audit://updated", true);
                    }
                    tool_json(&task)
                }
                Err(e) => tool_text(e, true),
            }
        }
        "update_task_status" => {
            let Some(id) = args.get("id").and_then(|v| v.as_i64()) else {
                return tool_text("Missing required argument: id", true);
            };
            let Some(status) = args.get("status").and_then(|v| v.as_str()) else {
                return tool_text("Missing required argument: status", true);
            };

            match ctx.store.update_task_status(id, status) {
                Ok(task) => {
                    let _ = ctx.store.log_audit(
                        "mcp",
                        "update_task_status",
                        Some(&args.to_string()),
                        "ok",
                    );
                    if let Some(app) = &state.app {
                        let count = ctx.store.count_active_tasks().unwrap_or(0);
                        let _ = app.emit("tasks://updated", count);
                        let _ = app.emit("audit://updated", true);
                    }
                    tool_json(&task)
                }
                Err(e) => tool_text(e, true),
            }
        }
        "list_shortcuts" => {
            let path = shortcuts_path(&ctx.config_dir);
            match load_shortcuts(&path) {
                Ok(list) => tool_json(&list),
                Err(e) => tool_text(e, true),
            }
        }
        "run_shortcut" => {
            let Some(id) = args.get("id").and_then(|v| v.as_str()) else {
                return tool_text("Missing required argument: id", true);
            };
            let path = shortcuts_path(&ctx.config_dir);
            let entry = match find_shortcut(&path, id) {
                Ok(s) => s,
                Err(e) => {
                    let _ = ctx.store.log_audit("mcp", "run_shortcut", Some(id), "denied_unknown");
                    return tool_text(e, true);
                }
            };

            if entry.requires_confirm {
                let (req, rx) = ctx.approvals.register(
                    "mcp",
                    format!("Run shortcut: {}", entry.label),
                    format!("{} {}", entry.program, entry.args.join(" ")).trim().to_string(),
                    "high",
                    APPROVAL_TTL_SECS,
                );
                let approved = request_human_approval(state, req, rx).await;
                if !approved {
                    let _ = ctx
                        .store
                        .log_audit("mcp", "run_shortcut", Some(id), "user_denied_or_timeout");
                    return tool_text(
                        format!("User denied or timed out approval for shortcut '{}'.", entry.id),
                        true,
                    );
                }
            }

            match execute_shortcut(&entry) {
                Ok(msg) => {
                    let _ = ctx.store.log_audit("mcp", "run_shortcut", Some(id), "ok");
                    if let Some(app) = &state.app {
                        let _ = app.emit("audit://updated", true);
                    }
                    tool_text(msg, false)
                }
                Err(e) => {
                    let _ = ctx.store.log_audit("mcp", "run_shortcut", Some(id), "error");
                    if let Some(app) = &state.app {
                        let _ = app.emit("audit://updated", true);
                    }
                    tool_text(e, true)
                }
            }
        }
        "request_kill_port" => {
            let Some(port) = args
                .get("port")
                .and_then(|v| v.as_u64())
                .and_then(|v| u16::try_from(v).ok())
            else {
                return tool_text("Missing or invalid integer argument: port", true);
            };

            let ctx_clone = ctx.clone();
            let matching = tokio::task::spawn_blocking(move || {
                list_listening_ports(&ctx_clone.telemetry.system, Some(port), Some(port))
            })
            .await;

            let target = match matching {
                Ok(Ok(mut list)) if !list.is_empty() => list.remove(0),
                Ok(Ok(_)) => return tool_text(format!("No listening TCP process found on port {port}."), true),
                Ok(Err(e)) => return tool_text(e, true),
                Err(e) => return tool_text(format!("Port lookup failed: {e}"), true),
            };

            let (req, rx) = ctx.approvals.register(
                "mcp",
                format!("Kill port :{port}"),
                format!("{} (PID {})", target.process_name, target.pid),
                "high",
                APPROVAL_TTL_SECS,
            );
            let approved = request_human_approval(state, req, rx).await;
            if !approved {
                let _ = ctx.store.log_audit(
                    "mcp",
                    "request_kill_port",
                    Some(&format!("port={port},pid={}", target.pid)),
                    "user_denied_or_timeout",
                );
                return tool_text(
                    format!("User denied or timed out kill request for port :{port} (PID {}).", target.pid),
                    true,
                );
            }

            let res = kill_process_safe(&ctx.telemetry.system, target.pid, target.start_time);
            let outcome = if res.killed { "ok" } else { "failed" };
            let _ = ctx.store.log_audit(
                "mcp",
                "request_kill_port",
                Some(&format!("port={port},pid={}", target.pid)),
                outcome,
            );
            tool_json(&res)
        }
        unknown => tool_text(format!("Unknown MCP tool: {unknown}"), true),
    }
}

pub fn build_router(state: McpState) -> Router {
    Router::new()
        .route("/health", get(handle_health))
        .route("/mcp", post(handle_mcp_post))
        .with_state(state)
}

pub async fn start_server(ctx: Arc<AppContext>, app: tauri::AppHandle) {
    let addr = format!("127.0.0.1:{}", ctx.mcp_port);
    let router = build_router(McpState {
        ctx: ctx.clone(),
        app: Some(app.clone()),
    });

    match tokio::net::TcpListener::bind(&addr).await {
        Ok(listener) => {
            ctx.mcp_online.store(true, Ordering::SeqCst);
            let _ = app.emit("mcp://status", true);
            if let Err(e) = axum::serve(listener, router).await {
                eprintln!("[CommandHUD MCP] Server stopped with error: {e}");
            }
            ctx.mcp_online.store(false, Ordering::SeqCst);
            let _ = app.emit("mcp://status", false);
        }
        Err(e) => {
            eprintln!("[CommandHUD MCP] Failed binding {addr}: {e}");
            ctx.mcp_online.store(false, Ordering::SeqCst);
            let _ = app.emit("mcp://status", false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{build_router, validate_security_headers, McpState};
    use crate::approval::ApprovalBroker;
    use crate::store::Store;
    use crate::telemetry::TelemetryState;
    use crate::AppContext;
    use axum::http::{HeaderMap, HeaderValue, StatusCode};
    use serde_json::Value;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    #[test]
    fn blocks_origin_bad_host_and_bad_token() {
        let mut h = HeaderMap::new();
        h.insert("host", HeaderValue::from_static("127.0.0.1:47821"));
        h.insert("authorization", HeaderValue::from_static("Bearer goodtoken"));
        assert!(validate_security_headers(&h, 47821, "goodtoken").is_ok());

        // Origin header must be blocked (CSRF)
        let mut with_origin = h.clone();
        with_origin.insert("origin", HeaderValue::from_static("https://evil.example"));
        assert_eq!(
            validate_security_headers(&with_origin, 47821, "goodtoken").unwrap_err().0,
            StatusCode::FORBIDDEN
        );

        // DNS rebinding Host must be blocked
        let mut bad_host = h.clone();
        bad_host.insert("host", HeaderValue::from_static("rebind.attacker.com:47821"));
        assert_eq!(
            validate_security_headers(&bad_host, 47821, "goodtoken").unwrap_err().0,
            StatusCode::FORBIDDEN
        );

        // Wrong Bearer token must return 401
        let mut bad_auth = h.clone();
        bad_auth.insert("authorization", HeaderValue::from_static("Bearer nope"));
        assert_eq!(
            validate_security_headers(&bad_auth, 47821, "goodtoken").unwrap_err().0,
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn live_mcp_streamable_http_roundtrip() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let temp_dir = std::env::temp_dir().join(format!("command-hud-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let ctx = Arc::new(AppContext {
            telemetry: TelemetryState::new(),
            store: Store::open_in_memory().unwrap(),
            approvals: ApprovalBroker::new(),
            config_dir: temp_dir.clone(),
            mcp_port: port,
            mcp_token: "test-secret-token-1234567890abcdef".to_string(),
            mcp_online: AtomicBool::new(true),
            approval_active: AtomicBool::new(false),
            media_active: AtomicBool::new(false),
        });

        let router = build_router(McpState {
            ctx: ctx.clone(),
            app: None,
        });
        let server_handle = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });

        let post = |body: String, token: String| async move {
            tokio::task::spawn_blocking(move || {
                let mut stream = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
                let req = format!(
                    "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(req.as_bytes()).unwrap();
                let mut buf = String::new();
                stream.read_to_string(&mut buf).unwrap();
                let (head, resp_body) = buf.split_once("\r\n\r\n").unwrap();
                let status = head
                    .lines()
                    .next()
                    .unwrap()
                    .split_whitespace()
                    .nth(1)
                    .unwrap()
                    .parse::<u16>()
                    .unwrap();
                (status, resp_body.to_string())
            })
            .await
            .unwrap()
        };

        let token = "test-secret-token-1234567890abcdef".to_string();

        // 1. Unauthorized rejected
        let (status, _) = post(
            r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#.into(),
            "wrong".into(),
        )
        .await;
        assert_eq!(status, 401);

        // 2. Initialize succeeds
        let (status, body) = post(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#.into(),
            token.clone(),
        )
        .await;
        assert_eq!(status, 200);
        let init_json: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(init_json["result"]["serverInfo"]["name"], "command-hud");

        // 3. tools/list returns all 8 tools
        let (status, body) = post(
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#.into(),
            token.clone(),
        )
        .await;
        assert_eq!(status, 200);
        let tools_json: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(tools_json["result"]["tools"].as_array().unwrap().len(), 8);

        // 4. add_task persists into SQLite
        let (status, body) = post(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"add_task","arguments":{"title":"Ship CommandHUD","priority":2}}}"#.into(),
            token.clone(),
        )
        .await;
        assert_eq!(status, 200);
        let add_json: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(add_json["result"]["isError"], false);
        assert_eq!(ctx.store.count_active_tasks().unwrap(), 1);

        server_handle.abort();
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
