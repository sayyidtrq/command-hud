use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::process::Command;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ShortcutEntry {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub requires_confirm: bool,
}

#[derive(Serialize, Deserialize, Default, Debug)]
struct ShortcutsFile {
    #[serde(default)]
    shortcut: Vec<ShortcutEntry>,
}

const DEFAULT_SHORTCUTS_TOML: &str = r#"# CommandHUD Allowlisted Shortcuts Registry
# Edit this file freely — CommandHUD hot-reloads it on every query/execution.
# Commands are spawned directly (Command::new(program).args(args)) with NO shell interpolation.

[[shortcut]]
id = "open-terminal"
label = "Open Windows Terminal"
description = "Launch a new Windows Terminal window"
program = "wt.exe"
args = []
requires_confirm = false

[[shortcut]]
id = "open-wsl"
label = "Open WSL Shell"
description = "Launch default WSL distribution inside Windows Terminal"
program = "wt.exe"
args = ["wsl.exe"]
requires_confirm = false

[[shortcut]]
id = "open-taskmgr"
label = "Open Windows Task Manager"
description = "Launch native Task Manager for deep system diagnostics"
program = "taskmgr.exe"
args = []
requires_confirm = false

[[shortcut]]
id = "nuke-node"
label = "Kill All Node Processes"
description = "Force-stop every running node.exe process"
program = "taskkill.exe"
args = ["/F", "/IM", "node.exe"]
requires_confirm = true
"#;

pub fn ensure_default_shortcuts(path: &Path) -> Result<(), String> {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed creating config dir: {e}"))?;
        }
        fs::write(path, DEFAULT_SHORTCUTS_TOML)
            .map_err(|e| format!("Failed writing default shortcuts.toml: {e}"))?;
    }
    Ok(())
}

pub fn load_shortcuts(path: &Path) -> Result<Vec<ShortcutEntry>, String> {
    ensure_default_shortcuts(path)?;
    let raw = fs::read_to_string(path).map_err(|e| format!("Failed reading shortcuts.toml: {e}"))?;
    parse_shortcuts_toml(&raw)
}

pub fn parse_shortcuts_toml(raw: &str) -> Result<Vec<ShortcutEntry>, String> {
    let parsed: ShortcutsFile =
        toml::from_str(raw).map_err(|e| format!("Invalid shortcuts.toml syntax: {e}"))?;
    Ok(parsed.shortcut)
}

pub fn find_shortcut(path: &Path, id: &str) -> Result<ShortcutEntry, String> {
    let entries = load_shortcuts(path)?;
    entries
        .into_iter()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("Shortcut '{id}' is not in the allowlist."))
}

/// Spawns an allowlisted shortcut directly without shell interpolation.
pub fn execute_shortcut(entry: &ShortcutEntry) -> Result<String, String> {
    let mut cmd = Command::new(&entry.program);
    cmd.args(&entry.args);
    if let Some(dir) = &entry.cwd {
        if !dir.trim().is_empty() {
            cmd.current_dir(dir);
        }
    }

    let child = cmd.spawn().map_err(|e| {
        format!(
            "Failed spawning shortcut '{}' ({}): {e}",
            entry.id, entry.program
        )
    })?;

    Ok(format!(
        "Launched '{}' (PID {})",
        entry.label,
        child.id()
    ))
}

#[cfg(windows)]
pub fn open_config_folder(dir: &Path) -> Result<(), String> {
    Command::new("explorer.exe")
        .arg(dir)
        .spawn()
        .map_err(|e| format!("Failed opening Explorer: {e}"))?;
    Ok(())
}

#[cfg(not(windows))]
pub fn open_config_folder(_dir: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{parse_shortcuts_toml, DEFAULT_SHORTCUTS_TOML};

    #[test]
    fn parses_default_shortcuts_cleanly() {
        let list = parse_shortcuts_toml(DEFAULT_SHORTCUTS_TOML).expect("valid default toml");
        assert!(list.len() >= 4);
        assert!(list.iter().any(|s| s.id == "open-terminal" && !s.requires_confirm));
        assert!(list.iter().any(|s| s.id == "nuke-node" && s.requires_confirm));
    }
}
