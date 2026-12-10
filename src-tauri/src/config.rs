use rand::RngCore;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_MCP_PORT: u16 = 47821;

pub fn mcp_port() -> u16 {
    std::env::var("COMMAND_HUD_MCP_PORT")
        .ok()
        .and_then(|v| v.parse::<u16>().ok())
        .unwrap_or(DEFAULT_MCP_PORT)
}

pub fn app_data_dir() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("CommandHUD");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn db_path(dir: &Path) -> PathBuf {
    dir.join("state.db")
}

pub fn shortcuts_path(dir: &Path) -> PathBuf {
    dir.join("shortcuts.toml")
}

pub fn token_path(dir: &Path) -> PathBuf {
    dir.join("mcp.token")
}

pub fn ensure_mcp_token(dir: &Path) -> Result<String, String> {
    let path = token_path(dir);
    if path.exists() {
        let existing = fs::read_to_string(&path)
            .map_err(|e| format!("Failed reading MCP token: {e}"))?
            .trim()
            .to_string();
        if existing.len() >= 32 {
            return Ok(existing);
        }
    }

    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();

    fs::create_dir_all(dir).map_err(|e| format!("Failed creating config dir: {e}"))?;
    fs::write(&path, format!("{token}\n"))
        .map_err(|e| format!("Failed writing MCP token: {e}"))?;

    Ok(token)
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::constant_time_eq;

    #[test]
    fn constant_time_compare_works() {
        assert!(constant_time_eq(b"secret123", b"secret123"));
        assert!(!constant_time_eq(b"secret123", b"secret124"));
        assert!(!constant_time_eq(b"short", b"longer"));
    }
}
