// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Run as a lightweight stdio-to-HTTP MCP forwarder before Tauri initializes
    if std::env::args().any(|arg| arg == "--mcp-stdio") {
        let code = command_hud_lib::mcp_stdio::run_stdio_bridge();
        std::process::exit(code);
    }

    command_hud_lib::run()
}
