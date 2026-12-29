//! Platform abstraction layer isolating OS-specific desktop capabilities.
//!
//! Windows 11 and Linux share the entire Tauri command/sync/Svelte 5 surface while
//! confining OS media listeners, overlay click-through controls, secret stores, and
//! path resolution behind the modules below.

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "windows")]
pub mod windows;

use std::sync::Arc;

use lyrics_core::LyricsEngine;
use lyrics_types::{CoreResult, StoragePaths};
use serde::{Deserialize, Serialize};
use sysinfo::{MemoryRefreshKind, RefreshKind, System};
use tauri::{AppHandle, WebviewWindow};

/// Returns currently available OS physical RAM in bytes for memory-aware dictionary auto-loading.
pub fn available_memory_bytes() -> Option<u64> {
    let sys = System::new_with_specifics(
        RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram()),
    );
    let avail = sys.available_memory();
    (avail > 0).then_some(avail)
}

/// Detects the host OS preferred UI locale tag (e.g. `"zh-Hans-CN"`, `"ja-JP"`, `"en_US.UTF-8"`).
pub fn detect_system_locale() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        windows::detect_system_locale()
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var("LC_ALL")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| std::env::var("LANG").ok().filter(|v| !v.trim().is_empty()))
    }
}

/// Runtime platform capabilities exposed to the OS-agnostic Svelte 5 frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopCapabilities {
    /// Active desktop platform identifier (`"windows"` or `"linux"`).
    pub platform: String,
    /// Whether the OS overlay supports pointer click-through locking.
    pub supports_click_through: bool,
    /// Whether global unlock hotkeys are supported on this desktop session.
    pub supports_global_hotkeys: bool,
    /// Whether a system tray icon/menu is supported.
    pub supports_system_tray: bool,
}

/// Callback returning the current list of user-ignored media app patterns.
pub type IgnoredAppsProvider = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// Resolves OS-compliant `StoragePaths` (`cache_dir`, `data_dir`, `assets_dir`) for Core.
pub fn resolve_storage_paths() -> CoreResult<StoragePaths> {
    #[cfg(target_os = "windows")]
    {
        windows::resolve_storage_paths()
    }
    #[cfg(target_os = "linux")]
    {
        linux::resolve_storage_paths()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let base = std::env::temp_dir().join("LyricsAnywhere");
        Ok(StoragePaths {
            cache_dir: base.join("cache").to_string_lossy().to_string(),
            data_dir: base.join("data").to_string_lossy().to_string(),
            assets_dir: base.join("assets").to_string_lossy().to_string(),
        })
    }
}

/// Returns capability flags describing what the host desktop session supports.
pub fn current_capabilities() -> DesktopCapabilities {
    #[cfg(target_os = "windows")]
    {
        windows::capabilities()
    }
    #[cfg(target_os = "linux")]
    {
        linux::capabilities()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        DesktopCapabilities {
            platform: "linux".to_string(),
            supports_click_through: false,
            supports_global_hotkeys: false,
            supports_system_tray: false,
        }
    }
}

/// Applies pointer click-through locking to the floating overlay window.
pub fn set_overlay_click_through(window: &WebviewWindow, locked: bool) -> CoreResult<()> {
    #[cfg(target_os = "windows")]
    {
        windows::set_overlay_click_through(window, locked)
    }
    #[cfg(target_os = "linux")]
    {
        linux::set_overlay_click_through(window, locked)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (window, locked);
        Ok(())
    }
}

/// Registers or updates the global overlay lock/unlock shortcut via the active OS backend
/// (XDG Desktop Portal `GlobalShortcuts` on Linux Wayland; `tauri-plugin-global-shortcut`
/// on Windows and Linux X11).
pub fn register_unlock_hotkey(
    app: &AppHandle,
    shortcut: &str,
    user_initiated: bool,
) -> CoreResult<()> {
    #[cfg(target_os = "windows")]
    {
        let _ = user_initiated;
        crate::tray::register_plugin_unlock_hotkey(app, shortcut)
    }
    #[cfg(target_os = "linux")]
    {
        linux::register_unlock_hotkey(app, shortcut, user_initiated)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (app, shortcut, user_initiated);
        Ok(())
    }
}

/// Starts the host OS media session monitor in the background, pushing playback anchors
/// into [`LyricsEngine::update_media_state`].
pub fn start_media_monitor(engine: Arc<LyricsEngine>, ignored_apps: IgnoredAppsProvider) {
    #[cfg(target_os = "windows")]
    {
        windows::gsmtc::start_gsmtc_monitor(engine, ignored_apps);
    }
    #[cfg(target_os = "linux")]
    {
        linux::start_media_monitor(engine, ignored_apps);
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (engine, ignored_apps);
    }
}

/// Reads an API key or secret from OS secure storage (Windows Credential Manager / Linux Secret Service).
pub fn secret_get(account: &str) -> CoreResult<Option<String>> {
    #[cfg(target_os = "windows")]
    {
        windows::credential_store::get_secret(account)
    }
    #[cfg(target_os = "linux")]
    {
        linux::secret_get(account)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = account;
        Ok(None)
    }
}

/// Persists an API key or secret in OS secure storage.
pub fn secret_set(account: &str, value: &str) -> CoreResult<()> {
    #[cfg(target_os = "windows")]
    {
        windows::credential_store::set_secret(account, value)
    }
    #[cfg(target_os = "linux")]
    {
        linux::secret_set(account, value)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (account, value);
        Ok(())
    }
}

/// Removes an API key or secret from OS secure storage.
pub fn secret_delete(account: &str) -> CoreResult<()> {
    #[cfg(target_os = "windows")]
    {
        windows::credential_store::delete_secret(account)
    }
    #[cfg(target_os = "linux")]
    {
        linux::secret_delete(account)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = account;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_non_zero_available_memory_on_desktop() {
        let avail = available_memory_bytes().expect("desktop OS should report available RAM");
        assert!(avail > 0);
    }
}
