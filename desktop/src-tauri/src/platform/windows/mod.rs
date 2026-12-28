//! Windows 11 platform adapter (storage paths, click-through overlay, and future GSMTC/Vault hooks).

use std::env;
use std::path::PathBuf;

use lyrics_types::{CoreError, CoreResult, ErrorCode, StoragePaths};
use tauri::WebviewWindow;

use super::DesktopCapabilities;

/// Resolves Windows 11 standard directories per `docs/platforms/windows.md` §4.4.
pub fn resolve_storage_paths() -> CoreResult<StoragePaths> {
    let local_app_data = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::StorageError,
                "LOCALAPPDATA environment variable is unavailable",
            )
        })?;
    let roaming_app_data = env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| local_app_data.clone());

    let local_root = local_app_data.join("LyricsAnywhere");
    let roaming_root = roaming_app_data.join("LyricsAnywhere");

    Ok(StoragePaths {
        cache_dir: local_root.join("cache").to_string_lossy().to_string(),
        data_dir: roaming_root.join("data").to_string_lossy().to_string(),
        assets_dir: local_root.join("assets").to_string_lossy().to_string(),
    })
}

/// Returns capability flags for Windows 11 desktop sessions.
pub fn capabilities() -> DesktopCapabilities {
    DesktopCapabilities {
        platform: "windows".to_string(),
        supports_click_through: true,
        supports_global_hotkeys: true,
        supports_system_tray: true,
    }
}

/// Applies Win32 pointer click-through via Tauri's `set_ignore_cursor_events`.
pub fn set_overlay_click_through(window: &WebviewWindow, locked: bool) -> CoreResult<()> {
    window.set_ignore_cursor_events(locked).map_err(|err| {
        CoreError::new(
            ErrorCode::InternalError,
            format!("Failed to update Windows overlay click-through state: {err}"),
        )
    })
}
