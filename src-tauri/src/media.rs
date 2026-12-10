use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub source_app: String,
    pub is_playing: bool,
}

pub fn normalize_source_app(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("chrome") {
        "Chrome".to_string()
    } else if lower.contains("msedge") || lower.contains("edge") {
        "Edge".to_string()
    } else if lower.contains("firefox") {
        "Firefox".to_string()
    } else if lower.contains("brave") {
        "Brave".to_string()
    } else if lower.contains("spotify") {
        "Spotify".to_string()
    } else if lower.contains("vlc") {
        "VLC".to_string()
    } else {
        raw.rsplit(['\\', '/', '!'])
            .next()
            .unwrap_or(raw)
            .trim_end_matches(".exe")
            .trim()
            .to_string()
    }
}

#[cfg(windows)]
pub async fn get_now_playing() -> Option<NowPlaying> {
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager as MediaManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
    };

    let manager = MediaManager::RequestAsync().ok()?.await.ok()?;
    let session = manager.GetCurrentSession().ok()?;

    let props = session.TryGetMediaPropertiesAsync().ok()?.await.ok()?;
    let title = props.Title().ok()?.to_string().trim().to_string();
    if title.is_empty() {
        return None;
    }

    let artist = props
        .Artist()
        .ok()
        .map(|s| s.to_string().trim().to_string())
        .unwrap_or_default();

    let is_playing = session
        .GetPlaybackInfo()
        .ok()
        .and_then(|info| info.PlaybackStatus().ok())
        .map(|status| status == PlaybackStatus::Playing)
        .unwrap_or(false);

    let source_raw = session
        .SourceAppUserModelId()
        .ok()
        .map(|s| s.to_string())
        .unwrap_or_default();

    Some(NowPlaying {
        title,
        artist,
        source_app: normalize_source_app(&source_raw),
        is_playing,
    })
}

#[cfg(windows)]
pub async fn control_media(action: &str) -> Result<bool, String> {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as MediaManager;

    let manager = MediaManager::RequestAsync()
        .map_err(|e| format!("SMTC manager request failed: {e}"))?
        .await
        .map_err(|e| format!("SMTC manager await failed: {e}"))?;

    let session = manager
        .GetCurrentSession()
        .map_err(|_| "No active Windows media session found.".to_string())?;

    let ok = match action {
        "toggle" => session
            .TryTogglePlayPauseAsync()
            .map_err(|e| format!("SMTC toggle failed: {e}"))?
            .await
            .map_err(|e| format!("SMTC toggle await failed: {e}"))?,
        "next" => session
            .TrySkipNextAsync()
            .map_err(|e| format!("SMTC next failed: {e}"))?
            .await
            .map_err(|e| format!("SMTC next await failed: {e}"))?,
        "prev" => session
            .TrySkipPreviousAsync()
            .map_err(|e| format!("SMTC prev failed: {e}"))?
            .await
            .map_err(|e| format!("SMTC prev await failed: {e}"))?,
        other => {
            return Err(format!(
                "Invalid media action '{other}'. Expected toggle, next, or prev."
            ))
        }
    };

    Ok(ok)
}

#[cfg(not(windows))]
pub async fn get_now_playing() -> Option<NowPlaying> {
    None
}

#[cfg(not(windows))]
pub async fn control_media(_action: &str) -> Result<bool, String> {
    Err("Windows SMTC media controls are only supported on Windows.".to_string())
}

#[cfg(test)]
mod tests {
    use super::normalize_source_app;

    #[test]
    fn normalizes_common_smtc_app_ids() {
        assert_eq!(normalize_source_app("chrome.exe"), "Chrome");
        assert_eq!(normalize_source_app("MSEdge"), "Edge");
        assert_eq!(
            normalize_source_app("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"),
            "Spotify"
        );
        assert_eq!(normalize_source_app(r"C:\Apps\foobar2000.exe"), "foobar2000");
    }
}
