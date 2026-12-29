//! Windows 11 platform adapters: WinRT GSMTC media monitor, click-through overlay,
//! Windows Credential Manager secret store, and Windows standard storage paths.

pub mod credential_store;
pub mod gsmtc;
pub mod overlay;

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

/// Applies Win32 click-through and topmost state to the overlay window.
pub fn set_overlay_click_through(window: &WebviewWindow, locked: bool) -> CoreResult<()> {
    overlay::set_overlay_click_through(window, locked)
}

/// Detects the active Windows user display language via WinRT `GlobalizationPreferences`
/// (zero `unsafe` code), falling back to `LC_ALL` / `LANG` when set.
pub fn detect_system_locale() -> Option<String> {
    if let Ok(langs) = windows::System::UserProfile::GlobalizationPreferences::Languages() {
        if let Ok(first) = langs.GetAt(0) {
            let tag = first.to_string();
            if !tag.trim().is_empty() {
                return Some(tag);
            }
        }
    }
    env::var("LC_ALL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| env::var("LANG").ok().filter(|v| !v.trim().is_empty()))
}
