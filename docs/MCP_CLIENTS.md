# Connecting Official AI Subscription Clients to CommandHUD (MCP)

CommandHUD exposes a hardened, loopback-only local MCP server on `http://127.0.0.1:47821/mcp` plus a zero-config `--mcp-stdio` bridge built directly into `command-hud.exe`.

> **Prerequisite:** Launch CommandHUD once so it generates `%APPDATA%\CommandHUD\mcp.token` and `%APPDATA%\CommandHUD\shortcuts.toml` and starts listening on `127.0.0.1:47821`.

---

## Option 1 — Zero-Config Stdio Bridge (`--mcp-stdio`)

Recommended for **Claude Desktop** and any client that spawns local MCP binaries. The bridge reads `%APPDATA%\CommandHUD\mcp.token` automatically — no manual secret pasting.

### Claude Desktop (`%APPDATA%\Claude\claude_desktop_config.json`)
```json
{
  "mcpServers": {
    "command-hud": {
      "command": "C:\\Users\\sayyi\\Documents\\project\\new-repo\\src-tauri\\target\\release\\command-hud.exe",
      "args": ["--mcp-stdio"]
    }
  }
}
```

### Claude Code
```powershell
claude mcp add command-hud -- "C:\Users\sayyi\Documents\project\new-repo\src-tauri\target\release\command-hud.exe" --mcp-stdio
```

### Gemini CLI (`~/.gemini/settings.json`)
```json
{
  "mcpServers": {
    "command-hud": {
      "command": "C:\\Users\\sayyi\\Documents\\project\\new-repo\\src-tauri\\target\\release\\command-hud.exe",
      "args": ["--mcp-stdio"]
    }
  }
}
```

### Codex CLI (`~/.codex/config.toml`)
```toml
[mcp_servers.command-hud]
command = "C:\\Users\\sayyi\\Documents\\project\\new-repo\\src-tauri\\target\\release\\command-hud.exe"
args = ["--mcp-stdio"]
```

---

## Option 2 — Direct Streamable HTTP (`127.0.0.1:47821/mcp`)

Read your generated Bearer token:
```powershell
Get-Content "$env:APPDATA\CommandHUD\mcp.token"
```

Register in **Claude Code**:
```powershell
$token = (Get-Content "$env:APPDATA\CommandHUD\mcp.token").Trim()
claude mcp add --transport http command-hud http://127.0.0.1:47821/mcp --header "Authorization: Bearer $token"
```

---

## Quick Smoke Test (PowerShell)

Verify the live MCP server responds to `initialize` and `tools/list`:

```powershell
$token = (Get-Content "$env:APPDATA\CommandHUD\mcp.token").Trim()
$headers = @{
  "Authorization" = "Bearer $token"
  "Content-Type"  = "application/json"
}

Invoke-RestMethod -Uri "http://127.0.0.1:47821/mcp" -Method Post -Headers $headers -Body '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}' | ConvertTo-Json -Depth 5
```

Test a Tier-2 human-in-the-loop approval prompt (triggers a 15-second `[Allow / Deny]` card directly on your floating pill):

```powershell
Invoke-RestMethod -Uri "http://127.0.0.1:47821/mcp" -Method Post -Headers $headers -Body '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"run_shortcut","arguments":{"id":"nuke-node"}}}' | ConvertTo-Json -Depth 5
```
