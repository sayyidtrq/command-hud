# CommandHUD — Complete Design, Architecture & Implementation Spec

> **Origin & License:** Forked and expanded from [`AndrewWangDev/Monitor_Tool`](https://github.com/AndrewWangDev/Monitor_Tool) (MIT License, Copyright © 2026 Andrew Wang Dev). All original copyright notices are preserved in `LICENSE`.

---

## 1. High-Level Purpose & Use Cases

**CommandHUD** is a lightweight (~40–60 MB RAM), always-on-top Windows 11 floating command center that fuses live hardware telemetry, one-click process/port management, micro task tracking, allowlisted routine shortcuts, and a **compliant local MCP bridge** so your existing AI subscriptions (Claude Desktop, Claude Code, Codex CLI, Gemini CLI) can safely inspect and drive local workflows without paying extra API fees or violating provider Terms of Service.

### Core Daily Use Cases
1. **Floating Telemetry Pill (Zero-Clutter HUD):** Sits cleanly at the edge of your screen showing CPU %, RAM %, real network throughput (automatically excluding WSL/Docker/Hyper-V/VPN/loopback virtual adapters), battery status, open task count badge, and MCP server status dot.
2. **Instant Port Sniper & Process Killer:** Press `Alt+Shift+Space` to inspect top CPU/RAM consumers and listening local TCP ports (`:3000`, `:5432`, `:8080`, etc.) mapped to their owning PID & executable. Kill runaway processes in one click with `(pid, start_time)` PID-reuse protection and on-demand UAC retry.
3. **Allowlisted Routine Launcher (`shortcuts.toml`):** Trigger repetitive workflows (start Postgres in WSL, open project workspaces, run local scripts) from the palette or via MCP—strictly by allowlisted `id`, never raw shell strings.
4. **Floating Micro Task List:** Press `Alt+Shift+T` (or use the Palette's Tasks tab) to capture quick tasks into local SQLite without switching context to Notion/browser. The active task counter updates live on the floating pill.
5. **Legal AI Subscription Control via Local MCP ($0 API Spend):** Instead of proxying or scraping consumer OAuth tokens (which violates ToS and triggers account bans), the architecture is inverted: CommandHUD runs a local MCP server (both Streamable HTTP on `127.0.0.1:47821/mcp` and a `--mcp-stdio` forwarder flag) that official subscription clients connect to natively:
   - Read-only telemetry, processes, ports, tasks, and shortcut catalog.
   - Safe task creation/completion and non-destructive shortcut execution.
   - **Human-in-the-loop approval gate** for destructive actions (e.g., killing a port or running a `requires_confirm = true` shortcut) via a 15-second `[Allow / Deny]` HUD toast.
6. **Friend-Shareable Release:** Builds into a single Windows installer (`.msi` / `.exe`) via GitHub Actions. Anyone can install it and customize their own `%APPDATA%\CommandHUD\shortcuts.toml`.

---

## 2. System Architecture

Everything lives inside **one single Tauri v2 process** (no separate sidecar daemons to babysit):

```text
┌─────────────────────────────────────────────────────────────────────────┐
│                    Tauri v2 Process (Single Instance)                   │
│                                                                         │
│  ┌──────────────────────────┐        ┌───────────────────────────────┐  │
│  │ Window 1: "pill"         │        │ Window 2: "palette" (hidden)  │  │
│  │ Always-on-top HUD bar    │        │ Centered Command Drawer       │  │
│  │ CPU/RAM/Net + Task/MCP   │        │ Shortcuts│Ports│Procs│Tasks   │  │
│  │ + Approval Toast Drawer  │        │ 100% Keyboard-First           │  │
│  └────────────┬─────────────┘        └──────────────┬────────────────┘  │
│               └────────────── Tauri IPC ────────────┘                   │
│                                   │                                     │
│  ┌────────────────────────────────▼──────────────────────────────────┐  │
│  │                    Rust Core (src-tauri/src/)                     │  │
│  │  • telemetry.rs   sysinfo Arc<Mutex<System>> + Condvar + fresh    │  │
│  │                   on-demand sampling for hidden-pill MCP calls    │  │
│  │  • inspector.rs   listening TCP ports->PID (iphlpapi/listeners),  │  │
│  │                   top processes, (pid, start_time) safe kill,     │  │
│  │                   on-demand UAC ShellExecuteW("runas") fallback   │  │
│  │  • store.rs       rusqlite (bundled, WAL mode, busy_timeout=5s):  │  │
│  │                   tasks + action_audit tables                     │  │
│  │  • shortcuts.rs   %APPDATA%\CommandHUD\shortcuts.toml allowlist,  │  │
│  │                   direct Command::new(program).args(args)         │  │
│  │  • approval.rs    oneshot channel pending approval queue (15s TTL)│  │
│  │  • mcp_server.rs  Axum Streamable HTTP JSON-RPC 2.0 MCP server    │  │
│  │                   (127.0.0.1:47821/mcp) + Bearer/Host/Origin ACL  │  │
│  │  • mcp_stdio.rs   --mcp-stdio pre-Tauri CLI bridge for stdio MCP  │  │
│  └────────────────────────────────────────────────▲──────────────────┘  │
└───────────────────────────────────────────────────┼─────────────────────┘
                                                    │ Streamable HTTP
                                                    │ or --mcp-stdio shim
             ┌──────────────────────────────────────┴───────────────────┐
             │ Official AI Subscription Clients                         │
             │ Claude Desktop · Claude Code · Codex CLI · Gemini CLI    │
             └──────────────────────────────────────────────────────────┘
```

### Why Two Windows Instead of One Resizing Pill?
Resizing a docked corner pill (`~320×40px`) into a `560×440px` drawer causes two classic Windows desktop bugs:
1. If the pill is docked near the bottom or right edge of the monitor, expanding down/right pushes the drawer off-screen.
2. Dynamically resizing a transparent WebView2 window causes DWM clip flicker and corrupts saved coordinates in `tauri-plugin-window-state`.

**Solution:** Declare two separate windows in `tauri.conf.json`:
- **`pill`** — compact always-on-top HUD bar (`340×42px`, expands vertically only to `136px` when an MCP Approval Toast slides in, preserving horizontal anchor). Position persisted via `tauri-plugin-window-state` (denylisting `palette` from state restoration).
- **`palette`** — pre-warmed hidden window (`580×440px`, `visible: false`, `skipTaskbar: true`, `decorations: false`, `alwaysOnTop: true`). Pressing `Alt+Shift+Space` centers it on the active monitor and focuses the search bar instantly; `Esc` or window blur hides it.

---

## 3. Design System — "Dark Tactile Precision"

A deliberate rejection of both blinding RGB cyberpunk widgets and overly clear glassmorphism that loses legibility over light browser pages. Visual inspiration: **Raycast + Linear + Windows 11 Smoked Acrylic**.

### Surface & Elevation
- **Primary Smoked Surface:** `rgba(15, 17, 22, 0.88)` with `backdrop-filter: blur(18px)` and crisp `1px solid rgba(255, 255, 255, 0.09)` hairline border (readable over both white Google Docs and dark VS Code).
- **Elevated Surface / Cards:** `#161922` (`rgba(22, 25, 34, 0.92)`), hover `#1E2330`.
- **Auto-Ghost Idle (Pill):** Drops to `opacity: 0.72` when untouched (configurable); snaps to `1.0` on hover, drag, high-load alert, or active MCP approval request.

### Semantic Color Tokens
| Role | Hex | Usage |
|---|---|---|
| Base Canvas | `#0F1115` | Primary background |
| Elevated Card | `#171A21` | Palette rows, input fields, toast card |
| Hairline Border | `rgba(255,255,255,0.09)` | Structural separation |
| Primary Text | `#F3F4F6` | Metric values, titles, active labels |
| Muted Text | `#8B92A5` | Units, secondary metadata, shortcut hints |
| Primary Accent | `#38BDF8` | Active tab, focus ring, selected palette row |
| Healthy / MCP Live | `#10B981` | MCP server online dot, completed task |
| Warning (>75%) | `#F59E0B` | Elevated CPU/RAM load, medium-risk prompt |
| Critical (>90% / Kill) | `#EF4444` | Critical load, Kill button, destructive MCP approval |

### Typography
- **UI / Labels:** `Inter`, `Segoe UI Variable`, system sans-serif.
- **Metrics / Ports / PIDs / Hotkeys:** `JetBrains Mono`, `Cascadia Code`, monospace with **`font-variant-numeric: tabular-nums`** so 1 Hz telemetry digits never jitter horizontally.

### Layout & Keyboard-First Interaction
- **Pill (`340×42px`):** Drag anywhere on the pill (`data-tauri-drag-region`) to reposition; click the search/palette button or press `Alt+Shift+Space` to open the drawer.
  `[● 18% CPU] [62% RAM] [↓1.4M] │ [✓ 3] [⚡]`
- **Palette (`580×440px`):**
  - Top instant filter bar.
  - 4 tabs (`Alt+1`..`Alt+4` or `Tab`): **Shortcuts · Ports · Processes · Tasks**.
  - Full arrow-key navigation (`↑` / `↓` / `Enter` / `Esc`), zero mouse required.
- **MCP Approval Toast:** Slides beneath the pill with a 15-second animated countdown bar:
  `MCP Request: Kill port :8080 (node.exe, PID 14820)` → `[Allow]` `[Deny]`.

### Motion Budget
- Fast, crisp `120–150ms cubic-bezier(0.16, 1, 0.3, 1)` transitions strictly on `transform` and `opacity`. Zero continuous idle animations so WebView2 stays at ~0% GPU/CPU.

---

## 4. Data Schema & Security Model

### SQLite Database (`%APPDATA%\CommandHUD\state.db`)
Opened with:
```sql
PRAGMA journal_mode = WAL;
PRAGMA busy_timeout = 5000;
PRAGMA foreign_keys = ON;
```

```sql
CREATE TABLE IF NOT EXISTS tasks (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    title       TEXT NOT NULL,
    status      TEXT NOT NULL CHECK (status IN ('open', 'doing', 'done')) DEFAULT 'open',
    priority    INTEGER NOT NULL DEFAULT 1, -- 0=low, 1=med, 2=high
    shortcut_id TEXT,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS action_audit (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    source      TEXT NOT NULL CHECK (source IN ('ui', 'hotkey', 'mcp')),
    action_name TEXT NOT NULL,
    payload     TEXT,
    outcome     TEXT NOT NULL,
    created_at  INTEGER NOT NULL
);
```

### Allowlisted Shortcuts (`%APPDATA%\CommandHUD\shortcuts.toml`)
Auto-seeded on first launch with safe starter examples. Every command spawns directly via `std::process::Command::new(program).args(args)` (no shell interpolation via `cmd /C`):

```toml
[[shortcut]]
id = "open-terminal"
label = "Open Windows Terminal"
description = "Launch a fresh Windows Terminal window"
program = "wt.exe"
args = []
requires_confirm = false

[[shortcut]]
id = "wsl-status"
label = "Open WSL Shell"
description = "Launch default WSL distribution in Windows Terminal"
program = "wt.exe"
args = ["wsl.exe"]
requires_confirm = false

[[shortcut]]
id = "nuke-node"
label = "Kill All Node Processes"
description = "Force-terminate every node.exe process"
program = "taskkill.exe"
args = ["/F", "/IM", "node.exe"]
requires_confirm = true
```

---

## 5. Local MCP Server Specification

### Transports
1. **Streamable HTTP (Primary):** `POST http://127.0.0.1:47821/mcp` (JSON-RPC 2.0, MCP protocol `2025-03-26` & `2024-11-05` compatible).
2. **Stdio Forwarder (`command-hud.exe --mcp-stdio`):** Handled in `main.rs` *before* Tauri initializes. Reads `%APPDATA%\CommandHUD\mcp.token` automatically, forwards newline-delimited JSON-RPC from `stdin` to `http://127.0.0.1:47821/mcp`, and writes responses to `stdout`. Works out of the box with Claude Desktop and any stdio-only client without manual token copy-pasting.

### Localhost Security Middleware (Anti-DNS-Rebinding & Anti-CSRF)
1. Binds strictly to `127.0.0.1:47821` (never `0.0.0.0`).
2. Rejects any request containing a browser `Origin` header (`403 Forbidden`).
3. Enforces `Host` header is strictly `127.0.0.1:47821` or `localhost:47821` (`403 Forbidden`).
4. Requires `Authorization: Bearer <token>` matching the 256-bit hex secret generated on first boot into `%APPDATA%\CommandHUD\mcp.token` (`401 Unauthorized`).

### Tool Surface (Tiered by Blast Radius)

| Tier | Tool Name | Behavior |
|---|---|---|
| 0 (Read) | `get_system_snapshot` | Returns CPU %, RAM used/total, network speeds, battery, and top 10 processes (forces fresh 200ms delta sample if telemetry thread was paused). |
| 0 (Read) | `list_listening_ports` | Lists listening TCP ports with PID, process name, and local bind address (optional `port_min`, `port_max`). |
| 0 (Read) | `list_tasks` | Lists HUD tasks (optional `status`: `open` \| `doing` \| `done`). |
| 0 (Read) | `list_shortcuts` | Lists allowlisted shortcut IDs, labels, descriptions, and whether confirmation is required. |
| 1 (Safe Write) | `add_task` | Inserts a task (`title`, optional `priority` 0–2), logs to `action_audit`, emits `tasks://updated`. |
| 1 (Safe Write) | `update_task_status` | Marks a task `open` / `doing` / `done`, logs audit, emits `tasks://updated`. |
| 1/2 (Exec) | `run_shortcut` | Executes allowlisted shortcut `id`. If `requires_confirm == true`, blocks up to 15s awaiting human `[Allow / Deny]` on the HUD pill. |
| 2 (Destructive) | `request_kill_port` | Looks up owning `(pid, start_time, exe)` for a listening TCP port, pops a 15s HUD `[Allow / Deny]` prompt, and only kills upon explicit human approval. |

---

## 6. Windows & Concurrency Edge Cases Handled

1. **Hidden-Pill Stale Telemetry Race:** When the pill is hidden to tray, the 1 Hz telemetry loop sleeps on its `Condvar`. MCP calls check `last_sampled_at`; if older than 2 seconds, they run a fresh two-sample CPU delta (`200ms`) so AI agents never see hours-old metrics.
2. **PID Reuse Race Condition:** `kill_process` requires both `pid` and `start_time` (from `sysinfo::Process::start_time()`). Right before terminating, the backend re-verifies that the live PID still has the exact same `start_time`.
3. **UAC / UIPI Privilege Boundary:** The HUD always runs unelevated so drag-and-drop, global hotkeys, and unelevated AI clients work cleanly. If `process.kill()` fails with access denied, the UI exposes a `[Retry as Admin]` action that triggers a single one-shot elevated `taskkill /PID <pid> /F` via Win32 `ShellExecuteW(..., "runas", ...)`.
4. **SQLite `SQLITE_BUSY` Contention:** WAL journal mode + `busy_timeout = 5000` + shared `Mutex<Connection>` serializes concurrent writes from React IPC and Axum MCP handlers cleanly.
5. **Tauri v2 Capability ACLs:** All plugins (`global-shortcut`, `window-state`, `autostart`, window hide/show/focus/set-size) are explicitly scoped in `src-tauri/capabilities/default.json` for both `pill` and `palette`.

---

## 7. Phased Implementation Roadmap

- **Phase 0 — Scaffold & Attribution:** Initialize Tauri v2 + React 19 + Tailwind v4 baseline preserving `Monitor_Tool` MIT attribution, icons, and physical NIC filtering.
- **Phase 1 — Two-Window HUD + Port/Process Sniper:** Add hidden `palette` window, global shortcuts (`Alt+Shift+Space`, `Alt+Shift+T`), listening TCP port→PID inspector, and `(pid, start_time)` safe killer with UAC fallback.
- **Phase 2 — SQLite Tasks + `shortcuts.toml` Runner:** Add WAL SQLite store (`tasks` + `action_audit`), allowlisted shortcut config auto-seeding, and live UI event sync.
- **Phase 3 — Embedded Local MCP Server + `--mcp-stdio` Bridge:** Mount hardened Axum JSON-RPC 2.0 Streamable HTTP MCP server (`127.0.0.1:47821/mcp`), Tier 0/1/2 tools, 15s HUD approval toast, and `--mcp-stdio` forwarder.
- **Phase 4 — Release Automation:** Add GitHub Actions Windows build workflow producing portable `.exe` and `.msi` installers + setup docs for Claude Desktop, Claude Code, Codex CLI, and Gemini CLI.
