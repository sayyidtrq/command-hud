# CommandHUD

A lightweight, always-on-top Windows 11 floating command center built with **Tauri v2 (Rust)** + **React 19 / TypeScript / Tailwind CSS v4**, featuring a **Dark Tactile Precision** UI and a **compliant local MCP server** so your existing AI subscriptions (Claude Desktop, Claude Code, Codex CLI, Gemini CLI) can safely inspect telemetry, manage tasks, and run allowlisted local shortcuts without extra API billing.

> Full design, architecture, security model, and edge-case spec: [`DESIGN_AND_ARCHITECTURE.md`](./DESIGN_AND_ARCHITECTURE.md)
> Copy-paste MCP configs for Claude Desktop, Claude Code, Codex CLI, and Gemini CLI: [`docs/MCP_CLIENTS.md`](./docs/MCP_CLIENTS.md)

## Features
- **Floating Telemetry Pill:** Real-time CPU, RAM, physical-only network speeds (filters out WSL/Docker/Hyper-V/Tailscale/VPN adapters), battery status, active task counter, and live MCP indicator.
- **Command Palette (`Alt+Shift+Space`):** Pre-warmed, keyboard-first Raycast-style drawer with 4 tabs:
  - **Shortcuts:** Run allowlisted commands defined in `%APPDATA%\CommandHUD\shortcuts.toml` (zero raw shell interpolation).
  - **Ports:** Inspect listening local TCP ports mapped to owning PID & executable; one-click kill.
  - **Processes:** Top CPU/RAM processes with `(pid, start_time)` reuse-safe termination + on-demand UAC retry.
  - **Tasks (`Alt+Shift+T`):** Instant SQLite-backed micro task list synced live to the pill badge.
- **Local MCP Bridge (Streamable HTTP + `--mcp-stdio`):**
  - Loopback-only (`127.0.0.1:47821/mcp`) with Bearer token auth + strict `Host`/`Origin` validation.
  - Destructive requests (`request_kill_port`, `requires_confirm = true` shortcuts) trigger a 15-second **`[Allow / Deny]`** approval toast directly on your floating pill.

## Prerequisites (Windows)
- **Node.js 20+** and **pnpm** (or npm)
- **Rust toolchain (`rustup`)**
  - Recommended: `x86_64-pc-windows-msvc` + Visual Studio C++ Build Tools (*Desktop development with C++*)
  - Alternative: `x86_64-pc-windows-gnu` + MSYS2 (`C:\msys64\ucrt64\bin` or `mingw64\bin`)
- **Microsoft Edge WebView2 Runtime** (pre-installed on Windows 11)

## Quickstart
```powershell
pnpm install
pnpm tauri dev
```

## Connecting Your Official AI Subscription Clients (MCP)

### Option A — Stdio Bridge (Easiest for Claude Desktop & CLIs)
Point your client at the built binary with `--mcp-stdio` (auto-reads `%APPDATA%\CommandHUD\mcp.token`):

```json
{
  "mcpServers": {
    "command-hud": {
      "command": "C:\\path\\to\\command-hud.exe",
      "args": ["--mcp-stdio"]
    }
  }
}
```

### Option B — Streamable HTTP (Claude Code / Codex CLI / Gemini CLI)
Read your generated token from `%APPDATA%\CommandHUD\mcp.token` and configure:
- **URL:** `http://127.0.0.1:47821/mcp`
- **Header:** `Authorization: Bearer <your-token>`

## Attribution
Built on the MIT-licensed telemetry, physical adapter filtering, Win32 battery FFI, and Tauri v2 tray foundation of [`AndrewWangDev/Monitor_Tool`](https://github.com/AndrewWangDev/Monitor_Tool).
