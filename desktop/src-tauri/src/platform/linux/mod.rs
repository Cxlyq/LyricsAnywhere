//! Linux desktop platform adapter (XDG storage paths, D-Bus MPRIS2 media monitor,
//! Secret Service credential store, click-through hook, and upcoming Wayland portal integrations).

pub mod credential_store;
pub mod mpris;

use std::env;
use std::path::PathBuf;
use std::sync::Arc;

use lyrics_core::LyricsEngine;
use lyrics_types::{CoreError, CoreResult, ErrorCode, StoragePaths};
use tauri::WebviewWindow;

use super::{DesktopCapabilities, IgnoredAppsProvider};

/// Resolves Linux XDG Base Directory paths per `docs/PRD-and-standards.md` §2.3.
pub fn resolve_storage_paths() -> CoreResult<StoragePaths> {
    let home = env::var_os("HOME").map(PathBuf::from).ok_or_else(|| {
        CoreError::new(
            ErrorCode::StorageError,
            "HOME environment variable is unavailable",
        )
    })?;

    let cache_base = env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".cache"));
    let data_base = env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"));

    let data_root = data_base.join("LyricsAnywhere");

    Ok(StoragePaths {
        cache_dir: cache_base
            .join("LyricsAnywhere")
            .to_string_lossy()
            .to_string(),
        data_dir: data_root.to_string_lossy().to_string(),
        assets_dir: data_root.join("assets").to_string_lossy().to_string(),
    })
}

/// Returns capability flags for Linux desktop sessions (X11 / Wayland).
pub fn capabilities() -> DesktopCapabilities {
    let is_wayland = env::var("XDG_SESSION_TYPE")
        .map(|v| v.eq_ignore_ascii_case("wayland"))
        .unwrap_or(false);

    DesktopCapabilities {
        platform: "linux".to_string(),
        supports_click_through: !is_wayland,
        supports_global_hotkeys: !is_wayland,
        supports_system_tray: true,
    }
}

/// Applies pointer click-through when supported by the active Linux compositor.
pub fn set_overlay_click_through(window: &WebviewWindow, locked: bool) -> CoreResult<()> {
    window.set_ignore_cursor_events(locked).map_err(|err| {
        CoreError::new(
            ErrorCode::InternalError,
            format!("Failed to update Linux overlay click-through state: {err}"),
        )
    })
}

/// Starts the Linux D-Bus MPRIS2 media session monitor in the background.
pub fn start_media_monitor(engine: Arc<LyricsEngine>, ignored_apps: IgnoredAppsProvider) {
    mpris::start_mpris_monitor(engine, ignored_apps);
}

/// Retrieves an API key or secret from Linux Secret Service (GNOME Keyring / KWallet).
pub fn secret_get(account: &str) -> CoreResult<Option<String>> {
    credential_store::get_secret(account)
}

/// Persists an API key or secret in Linux Secret Service (GNOME Keyring / KWallet).
pub fn secret_set(account: &str, value: &str) -> CoreResult<()> {
    credential_store::set_secret(account, value)
}

/// Removes an API key or secret from Linux Secret Service (GNOME Keyring / KWallet).
pub fn secret_delete(account: &str) -> CoreResult<()> {
    credential_store::delete_secret(account)
}
