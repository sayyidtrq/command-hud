use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::process::Command;

fn default_kind() -> String {
    "command".to_string()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ShortcutEntry {
    pub id: String,
    pub label: String,
    #[serde(default = "default_kind")]
    pub kind: String,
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
kind = "app"
description = "Launch a new Windows Terminal window"
program = "wt.exe"
args = []
requires_confirm = false

[[shortcut]]
id = "open-wsl"
label = "Open WSL Shell"
kind = "command"
description = "Launch default WSL distribution inside Windows Terminal"
program = "wt.exe"
args = ["wsl.exe"]
requires_confirm = false

[[shortcut]]
id = "open-taskmgr"
label = "Open Windows Task Manager"
kind = "app"
description = "Launch native Task Manager for deep system diagnostics"
program = "taskmgr.exe"
args = []
requires_confirm = false

[[shortcut]]
id = "nuke-node"
label = "Kill All Node Processes"
kind = "command"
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
    let raw =
        fs::read_to_string(path).map_err(|e| format!("Failed reading shortcuts.toml: {e}"))?;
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

pub fn validate_shortcut(entry: &ShortcutEntry) -> Result<ShortcutEntry, String> {
    let id = entry.id.trim().to_ascii_lowercase();
    if id.is_empty()
        || id.len() > 48
        || !id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        return Err("Shortcut id must be 1-48 chars using only a-z, 0-9, '-', '_'.".to_string());
    }

    let label = entry.label.trim().to_string();
    if label.is_empty() {
        return Err("Shortcut label cannot be empty.".to_string());
    }

    let kind = entry.kind.trim().to_ascii_lowercase();
    if !matches!(kind.as_str(), "folder" | "app" | "url" | "command") {
        return Err(format!(
            "Invalid shortcut kind '{kind}'. Expected folder, app, url, or command."
        ));
    }

    let program = entry.program.trim().to_string();
    if program.is_empty() {
        return Err("Target path, URL, or executable cannot be empty.".to_string());
    }

    if kind == "folder" && !Path::new(&program).is_dir() {
        return Err(format!("Folder does not exist on disk: {program}"));
    }

    if kind == "url" {
        validate_http_url(&program)?;
    }

    Ok(ShortcutEntry {
        id,
        label,
        kind,
        description: entry.description.trim().to_string(),
        program,
        args: entry.args.clone(),
        cwd: entry
            .cwd
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        requires_confirm: entry.requires_confirm,
    })
}

fn validate_http_url(url: &str) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("URL shortcut must start with https:// or http://.".to_string());
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("URL shortcut cannot contain whitespace or control characters.".to_string());
    }
    Ok(())
}

pub fn save_shortcuts_atomic(path: &Path, entries: &[ShortcutEntry]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating config dir: {e}"))?;
    }
    let body = toml::to_string_pretty(&ShortcutsFile {
        shortcut: entries.to_vec(),
    })
    .map_err(|e| format!("Failed serializing shortcuts.toml: {e}"))?;

    let header = "# CommandHUD Allowlisted Shortcuts Registry\n# Managed via UI or edited manually.\n\n";
    let tmp_path = path.with_extension("toml.tmp");
    fs::write(&tmp_path, format!("{header}{body}"))
        .map_err(|e| format!("Failed writing temporary shortcuts file: {e}"))?;
    fs::rename(&tmp_path, path)
        .map_err(|e| format!("Failed replacing shortcuts.toml atomically: {e}"))?;
    Ok(())
}

pub fn upsert_shortcut(path: &Path, entry: ShortcutEntry) -> Result<Vec<ShortcutEntry>, String> {
    let clean = validate_shortcut(&entry)?;
    let mut entries = load_shortcuts(path)?;
    if let Some(existing) = entries.iter_mut().find(|s| s.id == clean.id) {
        *existing = clean;
    } else {
        entries.push(clean);
    }
    save_shortcuts_atomic(path, &entries)?;
    Ok(entries)
}

pub fn delete_shortcut(path: &Path, id: &str) -> Result<Vec<ShortcutEntry>, String> {
    let mut entries = load_shortcuts(path)?;
    let before = entries.len();
    entries.retain(|s| s.id != id);
    if entries.len() == before {
        return Err(format!("Shortcut '{id}' not found."));
    }
    save_shortcuts_atomic(path, &entries)?;
    Ok(entries)
}

pub fn open_folder_with(folder_path: &str, target: &str) -> Result<String, String> {
    let dir = Path::new(folder_path);
    if !dir.is_dir() {
        return Err(format!("Folder does not exist: {folder_path}"));
    }

    let (program, args): (&str, Vec<&str>) = match target {
        "explorer" => ("explorer.exe", vec![folder_path]),
        "vscode" => ("code.cmd", vec![folder_path]),
        "terminal" => ("wt.exe", vec!["-d", folder_path]),
        other => {
            return Err(format!(
                "Unsupported folder target '{other}'. Expected explorer, vscode, or terminal."
            ))
        }
    };

    let child = Command::new(program)
        .args(&args)
        .spawn()
        .map_err(|e| format!("Failed opening folder in {target} ({program}): {e}"))?;

    Ok(format!("Opened folder in {target} (PID {})", child.id()))
}

#[cfg(windows)]
pub fn open_url_external(url: &str) -> Result<String, String> {
    validate_http_url(url)?;
    // Use rundll32 url.dll directly so there is zero cmd.exe shell interpolation.
    let child = Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn()
        .map_err(|e| format!("Failed opening URL '{url}': {e}"))?;
    Ok(format!("Opened URL (PID {})", child.id()))
}

#[cfg(not(windows))]
pub fn open_url_external(url: &str) -> Result<String, String> {
    validate_http_url(url)?;
    Ok(format!("URL validated: {url}"))
}

/// Spawns an allowlisted shortcut directly without shell interpolation.
pub fn execute_shortcut(entry: &ShortcutEntry) -> Result<String, String> {
    match entry.kind.as_str() {
        "folder" => open_folder_with(&entry.program, "explorer"),
        "url" => open_url_external(&entry.program),
        _ => {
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

            Ok(format!("Launched '{}' (PID {})", entry.label, child.id()))
        }
    }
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
    use super::{
        delete_shortcut, load_shortcuts, parse_shortcuts_toml, upsert_shortcut, validate_shortcut,
        ShortcutEntry, DEFAULT_SHORTCUTS_TOML,
    };

    #[test]
    fn parses_default_shortcuts_cleanly() {
        let list = parse_shortcuts_toml(DEFAULT_SHORTCUTS_TOML).expect("valid default toml");
        assert!(list.len() >= 4);
        assert!(list
            .iter()
            .any(|s| s.id == "open-terminal" && !s.requires_confirm));
        assert!(list
            .iter()
            .any(|s| s.id == "nuke-node" && s.requires_confirm));
    }

    #[test]
    fn validates_folder_and_url_boundaries() {
        let bad_folder = ShortcutEntry {
            id: "missing-dir".into(),
            label: "Missing".into(),
            kind: "folder".into(),
            description: String::new(),
            program: r"C:\definitely-nonexistent-folder-commandhud-xyz".into(),
            args: vec![],
            cwd: None,
            requires_confirm: false,
        };
        assert!(validate_shortcut(&bad_folder).is_err());

        let bad_url = ShortcutEntry {
            id: "bad-url".into(),
            label: "Bad URL".into(),
            kind: "url".into(),
            description: String::new(),
            program: "javascript:alert(1)".into(),
            args: vec![],
            cwd: None,
            requires_confirm: false,
        };
        assert!(validate_shortcut(&bad_url).is_err());

        let good_url = ShortcutEntry {
            id: "music-web".into(),
            label: "Music".into(),
            kind: "url".into(),
            description: String::new(),
            program: "https://example.com/search".into(),
            args: vec![],
            cwd: None,
            requires_confirm: false,
        };
        assert!(validate_shortcut(&good_url).is_ok());
    }

    #[test]
    fn atomic_upsert_and_delete_roundtrip() {
        let dir = std::env::temp_dir().join(format!("hud-shortcuts-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("shortcuts.toml");

        let folder_entry = ShortcutEntry {
            id: "temp-dir".into(),
            label: "Temp Folder".into(),
            kind: "folder".into(),
            description: "Workspace temp".into(),
            program: dir.to_string_lossy().into_owned(),
            args: vec![],
            cwd: None,
            requires_confirm: false,
        };

        let after_add = upsert_shortcut(&file, folder_entry).expect("upsert succeeds");
        assert!(after_add.iter().any(|s| s.id == "temp-dir" && s.kind == "folder"));

        let reloaded = load_shortcuts(&file).expect("reloads cleanly");
        assert!(reloaded.iter().any(|s| s.id == "temp-dir"));

        let after_del = delete_shortcut(&file, "temp-dir").expect("delete succeeds");
        assert!(!after_del.iter().any(|s| s.id == "temp-dir"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
