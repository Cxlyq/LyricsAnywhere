//! Linux desktop platform adapter (XDG storage paths, D-Bus MPRIS2 media monitor,
//! Secret Service credential store, GTK3/Wayland click-through overlay, and XDG Desktop Portal
//! `GlobalShortcuts`).

pub mod credential_store;
pub mod mpris;
pub mod overlay;
pub mod portal_shortcuts;

use std::env;
use std::path::PathBuf;
use std::sync::Arc;

use lyrics_core::LyricsEngine;
use lyrics_types::{CoreError, CoreResult, ErrorCode, StoragePaths};
use tauri::{AppHandle, WebviewWindow};

use super::{DesktopCapabilities, IgnoredAppsProvider};
use overlay::LinuxSessionKind;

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
    let session = overlay::current_session_kind();
    let supports_global_hotkeys = if !session.is_wayland() {
        true
    } else {
        portal_shortcuts::is_portal_shortcuts_active()
            || matches!(
                session,
                LinuxSessionKind::WaylandGnome
                    | LinuxSessionKind::WaylandKde
                    | LinuxSessionKind::WaylandWlroots
            )
    };

    DesktopCapabilities {
        platform: "linux".to_string(),
        supports_click_through: true,
        supports_global_hotkeys,
        supports_system_tray: true,
    }
}

/// Applies pointer click-through via persistent GTK3 widget + GDK input regions (X11 & Wayland).
pub fn set_overlay_click_through(window: &WebviewWindow, locked: bool) -> CoreResult<()> {
    overlay::set_overlay_click_through(window, locked)
}

/// Registers the global overlay lock/unlock shortcut using XDG Desktop Portal `GlobalShortcuts`
/// on Wayland sessions, or `tauri-plugin-global-shortcut` on X11 sessions.
pub fn register_unlock_hotkey(
    app: &AppHandle,
    shortcut: &str,
    user_initiated: bool,
) -> CoreResult<()> {
    if overlay::current_session_kind().is_wayland() {
        portal_shortcuts::register_unlock_hotkey(app, shortcut, user_initiated)
    } else {
        crate::tray::register_plugin_unlock_hotkey(app, shortcut)
    }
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
