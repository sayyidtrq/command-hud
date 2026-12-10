pub mod ai_local;
pub mod approval;
pub mod config;
pub mod inspector;
pub mod mcp_server;
pub mod mcp_stdio;
pub mod media;
pub mod shortcuts;
pub mod store;
pub mod telemetry;

use crate::ai_local::{
    ask_local_ollama, get_ollama_status, start_ollama_daemon, LocalAiReply, OllamaStatus,
};
use crate::approval::ApprovalBroker;
use crate::media::{control_media, get_now_playing, NowPlaying};
use crate::config::{app_data_dir, db_path, ensure_mcp_token, mcp_port, shortcuts_path, token_path};
use crate::inspector::{
    kill_process_elevated, kill_process_safe, list_listening_ports, list_processes_sorted,
    KillResult, ListeningPort, ProcessInfo,
};
use crate::shortcuts::{
    delete_shortcut, ensure_default_shortcuts, execute_shortcut, find_shortcut, load_shortcuts,
    open_config_folder, open_folder_with, open_url_external, upsert_shortcut, ShortcutEntry,
};
use crate::store::{AuditEntry, Store, Task};
use crate::telemetry::{sample_snapshot, SystemMetrics, TelemetryState};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tauri_plugin_window_state::{Builder as WindowStateBuilder, StateFlags};

pub struct AppContext {
    pub telemetry: TelemetryState,
    pub store: Store,
    pub approvals: ApprovalBroker,
    pub config_dir: PathBuf,
    pub mcp_port: u16,
    pub mcp_token: String,
    pub mcp_online: AtomicBool,
    pub approval_active: AtomicBool,
    pub media_active: AtomicBool,
}

pub fn sync_pill_height(app: &tauri::AppHandle, ctx: &AppContext) {
    let height = if ctx.approval_active.load(Ordering::SeqCst) {
        168.0
    } else if ctx.media_active.load(Ordering::SeqCst) {
        86.0
    } else {
        48.0
    };
    if let Some(pill) = app.get_webview_window("pill") {
        let _ = pill.set_size(tauri::Size::Logical(tauri::LogicalSize::new(412.0, height)));
    }
}

#[derive(Serialize)]
pub struct HudOverview {
    pub app_version: String,
    pub metrics: SystemMetrics,
    pub active_tasks: i64,
    pub mcp_online: bool,
    pub mcp_url: String,
    pub config_dir: String,
    pub token_file: String,
}

#[derive(Serialize)]
pub struct McpSetupInfo {
    pub online: bool,
    pub url: String,
    pub token: String,
    pub exe_path: String,
    pub config_dir: String,
    pub claude_code_cmd: String,
    pub codex_toml: String,
    pub claude_desktop_json: String,
    pub gemini_cli_json: String,
}

fn show_pill(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("pill") {
        let _ = window.unminimize();
        let _ = window.show();
        if let Some(ctx) = app.try_state::<Arc<AppContext>>() {
            ctx.telemetry.notify_wakeup();
        }
    }
}

fn open_palette_tab(app: &tauri::AppHandle, tab: Option<&str>) {
    if let Some(window) = app.get_webview_window("palette") {
        let _ = window.center();
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        if let Some(t) = tab {
            let _ = app.emit("palette://focus-tab", t);
        } else {
            let _ = app.emit("palette://opened", true);
        }
    }
}

fn toggle_palette(app: &tauri::AppHandle, tab: Option<&str>) {
    if let Some(window) = app.get_webview_window("palette") {
        let visible = window.is_visible().unwrap_or(false);
        if visible && tab.is_none() {
            let _ = window.hide();
        } else {
            open_palette_tab(app, tab);
        }
    }
}

#[tauri::command]
fn get_hud_overview(ctx: State<Arc<AppContext>>) -> HudOverview {
    let metrics = ctx.telemetry.cached_or_fresh(Duration::from_secs(3));
    let active_tasks = ctx.store.count_active_tasks().unwrap_or(0);
    HudOverview {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        metrics,
        active_tasks,
        mcp_online: ctx.mcp_online.load(Ordering::SeqCst),
        mcp_url: format!("http://127.0.0.1:{}/mcp", ctx.mcp_port),
        config_dir: ctx.config_dir.to_string_lossy().into_owned(),
        token_file: token_path(&ctx.config_dir).to_string_lossy().into_owned(),
    }
}

const RELEASE_URL_PREFIX: &str = "https://github.com/sayyidtrq/command-hud/releases";

fn validate_release_url(url: &str) -> Result<(), String> {
    if !url.starts_with(RELEASE_URL_PREFIX)
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("Refused to open URL outside CommandHUD GitHub releases.".to_string());
    }
    Ok(())
}

// shortcut: opens GitHub release page; upgrade to tauri-plugin-updater when signing keys are set up.
#[tauri::command]
fn open_release_url_cmd(url: String) -> Result<String, String> {
    validate_release_url(&url)?;
    open_url_external(&url)
}

#[tauri::command]
fn open_palette(app: tauri::AppHandle, tab: Option<String>) {
    toggle_palette(&app, tab.as_deref());
}

#[tauri::command]
fn hide_palette(app: tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("palette") {
        let _ = window.hide();
    }
}

#[tauri::command]
fn hide_pill_cmd(app: tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("pill") {
        let _ = window.hide();
    }
}

#[tauri::command]
fn quit_app_cmd(app: tauri::AppHandle) {
    app.exit(0);
}

#[tauri::command]
fn list_processes_cmd(
    ctx: State<Arc<AppContext>>,
    limit: Option<usize>,
    sort_by: Option<String>,
    descending: Option<bool>,
) -> Vec<ProcessInfo> {
    list_processes_sorted(
        &ctx.telemetry.system,
        limit.unwrap_or(40),
        sort_by.as_deref().unwrap_or("cpu"),
        descending.unwrap_or(true),
    )
}

#[tauri::command]
fn list_ports_cmd(
    ctx: State<Arc<AppContext>>,
    port_min: Option<u16>,
    port_max: Option<u16>,
) -> Result<Vec<ListeningPort>, String> {
    list_listening_ports(&ctx.telemetry.system, port_min, port_max)
}

#[tauri::command]
fn kill_process_cmd(
    ctx: State<Arc<AppContext>>,
    pid: u32,
    start_time: u64,
) -> KillResult {
    let res = kill_process_safe(&ctx.telemetry.system, pid, start_time);
    let outcome = if res.killed {
        "ok"
    } else if res.access_denied {
        "access_denied"
    } else {
        "failed"
    };
    let _ = ctx.store.log_audit(
        "ui",
        "kill_process",
        Some(&format!("pid={pid},start_time={start_time}")),
        outcome,
    );
    res
}

#[tauri::command]
fn kill_process_admin_cmd(ctx: State<Arc<AppContext>>, pid: u32) -> Result<String, String> {
    let res = kill_process_elevated(pid);
    let _ = ctx.store.log_audit(
        "ui",
        "kill_process_admin",
        Some(&format!("pid={pid}")),
        if res.is_ok() { "ok" } else { "denied_or_failed" },
    );
    res
}

#[tauri::command]
fn list_tasks_cmd(ctx: State<Arc<AppContext>>, status: Option<String>) -> Result<Vec<Task>, String> {
    ctx.store.list_tasks(status.as_deref())
}

#[tauri::command]
fn add_task_cmd(
    app: tauri::AppHandle,
    ctx: State<Arc<AppContext>>,
    title: String,
    priority: Option<i32>,
    shortcut_id: Option<String>,
) -> Result<Task, String> {
    let task = ctx
        .store
        .add_task(&title, priority, shortcut_id.as_deref())?;
    let _ = ctx
        .store
        .log_audit("ui", "add_task", Some(&title), "ok");
    let count = ctx.store.count_active_tasks().unwrap_or(0);
    let _ = app.emit("tasks://updated", count);
    Ok(task)
}

#[tauri::command]
fn update_task_status_cmd(
    app: tauri::AppHandle,
    ctx: State<Arc<AppContext>>,
    id: i64,
    status: String,
) -> Result<Task, String> {
    let task = ctx.store.update_task_status(id, &status)?;
    let _ = ctx.store.log_audit(
        "ui",
        "update_task_status",
        Some(&format!("id={id},status={status}")),
        "ok",
    );
    let count = ctx.store.count_active_tasks().unwrap_or(0);
    let _ = app.emit("tasks://updated", count);
    Ok(task)
}

#[tauri::command]
fn delete_task_cmd(
    app: tauri::AppHandle,
    ctx: State<Arc<AppContext>>,
    id: i64,
) -> Result<bool, String> {
    let removed = ctx.store.delete_task(id)?;
    let _ = ctx
        .store
        .log_audit("ui", "delete_task", Some(&format!("id={id}")), "ok");
    let count = ctx.store.count_active_tasks().unwrap_or(0);
    let _ = app.emit("tasks://updated", count);
    Ok(removed)
}

#[tauri::command]
fn list_shortcuts_cmd(ctx: State<Arc<AppContext>>) -> Result<Vec<ShortcutEntry>, String> {
    load_shortcuts(&shortcuts_path(&ctx.config_dir))
}

#[tauri::command]
fn run_shortcut_cmd(ctx: State<Arc<AppContext>>, id: String) -> Result<String, String> {
    let entry = find_shortcut(&shortcuts_path(&ctx.config_dir), &id)?;
    let res = execute_shortcut(&entry);
    let _ = ctx.store.log_audit(
        "ui",
        "run_shortcut",
        Some(&id),
        if res.is_ok() { "ok" } else { "error" },
    );
    res
}

#[tauri::command]
fn upsert_shortcut_cmd(
    ctx: State<Arc<AppContext>>,
    entry: ShortcutEntry,
) -> Result<Vec<ShortcutEntry>, String> {
    let id = entry.id.clone();
    let list = upsert_shortcut(&shortcuts_path(&ctx.config_dir), entry)?;
    let _ = ctx.store.log_audit("ui", "upsert_shortcut", Some(&id), "ok");
    Ok(list)
}

#[tauri::command]
fn delete_shortcut_cmd(
    ctx: State<Arc<AppContext>>,
    id: String,
) -> Result<Vec<ShortcutEntry>, String> {
    let list = delete_shortcut(&shortcuts_path(&ctx.config_dir), &id)?;
    let _ = ctx.store.log_audit("ui", "delete_shortcut", Some(&id), "ok");
    Ok(list)
}

#[tauri::command]
fn open_folder_with_cmd(
    ctx: State<Arc<AppContext>>,
    id: String,
    target: String,
) -> Result<String, String> {
    let entry = find_shortcut(&shortcuts_path(&ctx.config_dir), &id)?;
    if entry.kind != "folder" {
        return Err(format!("Shortcut '{id}' is not a folder shortcut."));
    }
    let res = open_folder_with(&entry.program, &target);
    let _ = ctx.store.log_audit(
        "ui",
        "open_folder_with",
        Some(&format!("id={id},target={target}")),
        if res.is_ok() { "ok" } else { "error" },
    );
    res
}

#[tauri::command]
fn open_config_dir_cmd(ctx: State<Arc<AppContext>>) -> Result<(), String> {
    open_config_folder(&ctx.config_dir)
}

#[tauri::command]
fn list_audit_cmd(ctx: State<Arc<AppContext>>, limit: Option<usize>) -> Result<Vec<AuditEntry>, String> {
    ctx.store.list_audit(limit.unwrap_or(30))
}

#[tauri::command]
fn resolve_approval_cmd(
    ctx: State<Arc<AppContext>>,
    id: String,
    approved: bool,
) -> bool {
    ctx.approvals.resolve(&id, approved)
}

#[tauri::command]
fn get_mcp_setup_cmd(ctx: State<Arc<AppContext>>) -> McpSetupInfo {
    let url = format!("http://127.0.0.1:{}/mcp", ctx.mcp_port);
    let token = ctx.mcp_token.clone();
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "command-hud.exe".to_string());
    let exe_json_escaped = exe.replace('\\', "\\\\");

    let claude_code_cmd = format!(
        "claude mcp add --transport http command-hud {url} --header \"Authorization: Bearer {token}\""
    );
    let codex_toml = format!(
        "[mcp_servers.command-hud]\ncommand = \"{exe_json_escaped}\"\nargs = [\"--mcp-stdio\"]"
    );
    let stdio_json = format!(
        "{{\n  \"mcpServers\": {{\n    \"command-hud\": {{\n      \"command\": \"{exe_json_escaped}\",\n      \"args\": [\"--mcp-stdio\"]\n    }}\n  }}\n}}"
    );

    McpSetupInfo {
        online: ctx.mcp_online.load(Ordering::SeqCst),
        url,
        token,
        exe_path: exe,
        config_dir: ctx.config_dir.to_string_lossy().into_owned(),
        claude_code_cmd,
        codex_toml,
        claude_desktop_json: stdio_json.clone(),
        gemini_cli_json: stdio_json,
    }
}

#[tauri::command]
async fn get_ollama_status_cmd() -> OllamaStatus {
    tokio::task::spawn_blocking(get_ollama_status)
        .await
        .unwrap_or(OllamaStatus {
            installed: false,
            running: false,
            models: vec![],
            error: Some("Failed probing Ollama status.".to_string()),
        })
}

#[tauri::command]
fn start_ollama_cmd() -> Result<String, String> {
    start_ollama_daemon()
}

#[tauri::command]
async fn ask_local_ai_cmd(
    app: tauri::AppHandle,
    ctx: State<'_, Arc<AppContext>>,
    model: String,
    prompt: String,
) -> Result<LocalAiReply, String> {
    let ctx_clone = ctx.inner().clone();
    let res = tokio::task::spawn_blocking(move || ask_local_ollama(&ctx_clone, &model, &prompt))
        .await
        .map_err(|e| format!("Local AI worker panicked: {e}"))??;

    if let Some(act) = &res.action {
        if act.executed {
            let count = ctx.store.count_active_tasks().unwrap_or(0);
            let _ = app.emit("tasks://updated", count);
            let _ = app.emit("audit://updated", true);
        }
    }

    Ok(res)
}

#[tauri::command]
async fn test_approval_toast_cmd(
    app: tauri::AppHandle,
    ctx: State<'_, Arc<AppContext>>,
) -> Result<String, String> {
    let (req, rx) = ctx.approvals.register(
        "mcp",
        "Dry-Run MCP Approval Test".to_string(),
        "No process will be killed — click Allow or Deny on the pill".to_string(),
        "high",
        15,
    );

    ctx.approval_active.store(true, Ordering::SeqCst);
    sync_pill_height(&app, &ctx);
    if let Some(pill) = app.get_webview_window("pill") {
        let _ = pill.unminimize();
        let _ = pill.show();
    }
    let _ = app.emit("hud://approval-request", &req);

    let approved = ctx.approvals.await_decision(&req.id, rx, req.ttl_secs).await;

    let _ = app.emit("hud://approval-resolved", &req.id);
    ctx.approval_active.store(false, Ordering::SeqCst);
    sync_pill_height(&app, &ctx);

    let outcome = if approved { "approved" } else { "denied_or_timeout" };
    let _ = ctx
        .store
        .log_audit("mcp", "dry_run_approval_test", None, outcome);
    let _ = app.emit("audit://updated", true);

    Ok(if approved {
        "Approval toast test: APPROVED by user.".to_string()
    } else {
        "Approval toast test: DENIED or timed out.".to_string()
    })
}

#[tauri::command]
async fn get_now_playing_cmd(
    app: tauri::AppHandle,
    ctx: State<'_, Arc<AppContext>>,
) -> Result<Option<NowPlaying>, String> {
    let np = get_now_playing().await;
    let has_media = np.is_some();
    if ctx.media_active.swap(has_media, Ordering::SeqCst) != has_media {
        sync_pill_height(&app, &ctx);
    }
    Ok(np)
}

#[tauri::command]
async fn media_control_cmd(
    app: tauri::AppHandle,
    ctx: State<'_, Arc<AppContext>>,
    action: String,
) -> Result<Option<NowPlaying>, String> {
    control_media(&action).await?;
    tokio::time::sleep(Duration::from_millis(120)).await;
    let np = get_now_playing().await;
    ctx.media_active.store(np.is_some(), Ordering::SeqCst);
    sync_pill_height(&app, &ctx);
    let _ = app.emit("media://updated", &np);
    Ok(np)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_pill(app);
            open_palette_tab(app, None);
        }))
        .plugin(
            WindowStateBuilder::default()
                .with_state_flags(StateFlags::POSITION)
                .with_denylist(&["palette"])
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .setup(|app| {
            let dir = app_data_dir();
            let _ = ensure_default_shortcuts(&shortcuts_path(&dir));
            let token = ensure_mcp_token(&dir).unwrap_or_else(|_| "fallback-local-token".into());
            let store = Store::open(&db_path(&dir))
                .expect("failed initializing CommandHUD SQLite store");

            let ctx = Arc::new(AppContext {
                telemetry: TelemetryState::new(),
                store,
                approvals: ApprovalBroker::new(),
                config_dir: dir.clone(),
                mcp_port: mcp_port(),
                mcp_token: token,
                mcp_online: AtomicBool::new(false),
                approval_active: AtomicBool::new(false),
                media_active: AtomicBool::new(false),
            });

            app.manage(ctx.clone());

            // Global shortcuts: Alt+Shift+Space (Palette), Alt+Shift+T (Quick Tasks)
            let palette_hotkey =
                Shortcut::new(Some(Modifiers::ALT | Modifiers::SHIFT), Code::Space);
            let tasks_hotkey = Shortcut::new(Some(Modifiers::ALT | Modifiers::SHIFT), Code::KeyT);

            app.handle().plugin(
                tauri_plugin_global_shortcut::Builder::new()
                    .with_handler(move |app, shortcut, event| {
                        if event.state == ShortcutState::Pressed {
                            if shortcut == &palette_hotkey {
                                toggle_palette(app, None);
                            } else if shortcut == &tasks_hotkey {
                                open_palette_tab(app, Some("tasks"));
                            }
                        }
                    })
                    .build(),
            )?;

            if let Err(e) = app.global_shortcut().register(palette_hotkey) {
                eprintln!("[CommandHUD] Could not register Alt+Shift+Space: {e}");
            }
            if let Err(e) = app.global_shortcut().register(tasks_hotkey) {
                eprintln!("[CommandHUD] Could not register Alt+Shift+T: {e}");
            }

            // System Tray
            let show_i = MenuItem::with_id(app, "show", "Toggle Floating Pill", true, None::<&str>)?;
            let palette_i = MenuItem::with_id(
                app,
                "palette",
                "Open Command Palette (Alt+Shift+Space)",
                true,
                None::<&str>,
            )?;
            let config_i = MenuItem::with_id(
                app,
                "config",
                "Open Config & Shortcuts Folder",
                true,
                None::<&str>,
            )?;
            let autostart_enabled = app.autolaunch().is_enabled().unwrap_or(false);
            let autostart_i = CheckMenuItem::with_id(
                app,
                "autostart",
                "Start with Windows",
                true,
                autostart_enabled,
                None::<&str>,
            )?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit CommandHUD", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[&show_i, &palette_i, &config_i, &autostart_i, &quit_i],
            )?;

            let tray_config_dir = dir.clone();
            let tray_autostart_item = autostart_i.clone();
            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("pill") {
                            if w.is_visible().unwrap_or(false) {
                                let _ = w.hide();
                            } else {
                                show_pill(app);
                            }
                        }
                    }
                    "palette" => open_palette_tab(app, None),
                    "config" => {
                        let _ = open_config_folder(&tray_config_dir);
                    }
                    "autostart" => {
                        let mgr = app.autolaunch();
                        let currently = mgr.is_enabled().unwrap_or(false);
                        let res = if currently {
                            mgr.disable()
                        } else {
                            mgr.enable()
                        };
                        if let Err(e) = res {
                            eprintln!("[CommandHUD] Autostart toggle failed: {e}");
                        }
                        let now_enabled = mgr.is_enabled().unwrap_or(currently);
                        let _ = tray_autostart_item.set_checked(now_enabled);
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_palette(tray.app_handle(), None);
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app);

            // Show floating pill unless launched silently via --autostart
            let silent = std::env::args().any(|a| a == "--autostart");
            if !silent {
                show_pill(app.handle());
            }

            // Spawn embedded hardened Streamable HTTP MCP server
            let mcp_ctx = ctx.clone();
            let mcp_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                mcp_server::start_server(mcp_ctx, mcp_app).await;
            });

            // Background Windows SMTC poller (only emits on state change, pauses when pill hidden)
            let media_ctx = ctx.clone();
            let media_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut last: Option<NowPlaying> = None;
                let mut interval = tokio::time::interval(Duration::from_secs(2));
                loop {
                    interval.tick().await;
                    let pill_visible = media_app
                        .get_webview_window("pill")
                        .map(|w| {
                            w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false)
                        })
                        .unwrap_or(false);
                    if !pill_visible {
                        continue;
                    }
                    let current = get_now_playing().await;
                    if current != last {
                        let has_media = current.is_some();
                        media_ctx.media_active.store(has_media, Ordering::SeqCst);
                        sync_pill_height(&media_app, &media_ctx);
                        let _ = media_app.emit("media://updated", &current);
                        last = current;
                    }
                }
            });

            // Background 1 Hz telemetry streamer (pauses via Condvar when pill is hidden)
            let app_handle = app.handle().clone();
            let stream_ctx = ctx.clone();
            std::thread::spawn(move || {
                let mut last_instant = Instant::now();
                let mut last_rx: u64 = 0;
                let mut last_tx: u64 = 0;
                let mut is_first = true;

                loop {
                    {
                        let (lock, cvar) = &*stream_ctx.telemetry.wakeup;
                        let mut notified = lock.lock().unwrap_or_else(|e| e.into_inner());
                        if !*notified {
                            let res = cvar
                                .wait_timeout(notified, Duration::from_secs(1))
                                .unwrap_or_else(|e| e.into_inner());
                            notified = res.0;
                        }
                        *notified = false;
                    }

                    let pill_visible = app_handle
                        .get_webview_window("pill")
                        .map(|w| {
                            w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false)
                        })
                        .unwrap_or(false);

                    if !pill_visible {
                        is_first = true;
                        continue;
                    }

                    let mut snapshot = {
                        let mut sys = stream_ctx
                            .telemetry
                            .system
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        let mut networks = stream_ctx
                            .telemetry
                            .networks
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        sample_snapshot(&mut sys, &mut networks, 0, 0)
                    };

                    let now = Instant::now();
                    let elapsed = now.duration_since(last_instant).as_secs_f64();
                    last_instant = now;

                    let (rx_speed, tx_speed) = if is_first {
                        is_first = false;
                        last_rx = snapshot.total_rx;
                        last_tx = snapshot.total_tx;
                        (0, 0)
                    } else if elapsed > 0.0 {
                        let rx_diff = snapshot.total_rx.saturating_sub(last_rx);
                        let tx_diff = snapshot.total_tx.saturating_sub(last_tx);
                        last_rx = snapshot.total_rx;
                        last_tx = snapshot.total_tx;
                        (
                            (rx_diff as f64 / elapsed).round() as u64,
                            (tx_diff as f64 / elapsed).round() as u64,
                        )
                    } else {
                        (0, 0)
                    };

                    snapshot.rx_speed = rx_speed;
                    snapshot.tx_speed = tx_speed;

                    if let Ok(mut cached) = stream_ctx.telemetry.latest_metrics.lock() {
                        *cached = snapshot.clone();
                    }
                    if let Ok(mut ts) = stream_ctx.telemetry.last_sampled_at.lock() {
                        *ts = Instant::now();
                    }

                    let _ = app_handle.emit("sys://metrics", &snapshot);
                }
            });

            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                let _ = window.hide();
                api.prevent_close();
            }
            tauri::WindowEvent::Focused(false) if window.label() == "palette" => {
                let _ = window.hide();
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            get_hud_overview,
            open_release_url_cmd,
            open_palette,
            hide_palette,
            hide_pill_cmd,
            quit_app_cmd,
            list_processes_cmd,
            list_ports_cmd,
            kill_process_cmd,
            kill_process_admin_cmd,
            list_tasks_cmd,
            add_task_cmd,
            update_task_status_cmd,
            delete_task_cmd,
            list_shortcuts_cmd,
            run_shortcut_cmd,
            upsert_shortcut_cmd,
            delete_shortcut_cmd,
            open_folder_with_cmd,
            open_config_dir_cmd,
            list_audit_cmd,
            resolve_approval_cmd,
            get_mcp_setup_cmd,
            get_ollama_status_cmd,
            start_ollama_cmd,
            ask_local_ai_cmd,
            test_approval_toast_cmd,
            get_now_playing_cmd,
            media_control_cmd
        ])
        .run(tauri::generate_context!())
        .expect("error while running CommandHUD");
}

#[cfg(test)]
mod tests {
    use super::validate_release_url;

    #[test]
    fn allows_only_command_hud_release_urls() {
        assert!(validate_release_url(
            "https://github.com/sayyidtrq/command-hud/releases/tag/v0.2.0"
        )
        .is_ok());
        assert!(validate_release_url("https://evil.example/releases/v0.2.0").is_err());
        assert!(validate_release_url(
            "https://github.com/sayyidtrq/command-hud/releases/tag/v0.2.0 && calc.exe"
        )
        .is_err());
    }
}
