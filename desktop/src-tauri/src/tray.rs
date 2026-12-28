//! System tray icon/menu and global click-through unlock shortcut management.

use lyrics_types::{CoreError, CoreResult, ErrorCode};
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::platform;
use crate::state::{AppState, DesktopEvent};

const MENU_TOGGLE_LOCK: &str = "toggle-overlay-lock";
const MENU_TOGGLE_VISIBLE: &str = "toggle-overlay-visible";
const MENU_OPEN_MAIN: &str = "open-main-window";
const MENU_QUIT: &str = "quit-app";

/// Initializes the desktop system tray menu and registers the initial global unlock shortcut.
pub fn setup_tray_and_shortcuts(app: &AppHandle, initial_hotkey: &str) {
    if let Err(err) = build_tray(app) {
        eprintln!("Failed to initialize system tray: {err}");
    }
    if let Err(err) = register_unlock_hotkey(app, initial_hotkey) {
        eprintln!("Failed to register global unlock shortcut '{initial_hotkey}': {err}");
    }
}

/// Applies pointer click-through locking to the overlay window and emits `DesktopEvent`.
pub fn apply_overlay_locked(app: &AppHandle, locked: bool) -> CoreResult<()> {
    if let Some(overlay) = app.get_webview_window("overlay") {
        platform::set_overlay_click_through(&overlay, locked)?;
    }

    let state = app.state::<AppState>();
    let next_state = {
        let mut guard = state
            .overlay_state
            .write()
            .map_err(|_| CoreError::new(ErrorCode::InternalError, "Overlay state lock poisoned"))?;
        guard.locked = locked;
        guard.clone()
    };
    let _ = app.emit(
        "desktop-event",
        DesktopEvent::OverlayStateChanged(next_state),
    );
    Ok(())
}

/// Toggles pointer click-through locking on the overlay window.
pub fn toggle_overlay_locked(app: &AppHandle) -> CoreResult<bool> {
    let currently_locked = app
        .state::<AppState>()
        .overlay_state
        .read()
        .map(|g| g.locked)
        .unwrap_or(false);
    let next = !currently_locked;
    apply_overlay_locked(app, next)?;
    Ok(next)
}

/// Applies visibility to the overlay window and emits `DesktopEvent`.
pub fn apply_overlay_visible(app: &AppHandle, visible: bool) -> CoreResult<()> {
    if let Some(overlay) = app.get_webview_window("overlay") {
        let res = if visible {
            overlay.show()
        } else {
            overlay.hide()
        };
        res.map_err(|err| {
            CoreError::new(
                ErrorCode::InternalError,
                format!("Failed to toggle overlay visibility: {err}"),
            )
        })?;
    }

    let state = app.state::<AppState>();
    let next_state = {
        let mut guard = state
            .overlay_state
            .write()
            .map_err(|_| CoreError::new(ErrorCode::InternalError, "Overlay state lock poisoned"))?;
        guard.visible = visible;
        guard.clone()
    };
    let _ = app.emit(
        "desktop-event",
        DesktopEvent::OverlayStateChanged(next_state),
    );
    Ok(())
}

/// Shows and focuses the main Settings / AI Explainer window.
pub fn show_main_window(app: &AppHandle) {
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.show();
        let _ = main_win.unminimize();
        let _ = main_win.set_focus();
    }
}

/// Gracefully shuts down LyricsAnywhere: cancels in-flight async tasks, releases resident
/// dictionaries from memory, and terminates all windows and the system tray cleanly.
pub fn graceful_quit(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state.engine.cancel_active_track_tasks();
        if let Ok(mut map) = state.explain_cancels.lock() {
            for (_, token) in map.drain() {
                token.cancel();
            }
        }
        let _ = state.engine.on_memory_pressure();
    }
    app.exit(0);
}

/// Re-registers the global shortcut used to lock/unlock overlay click-through mode.
pub fn register_unlock_hotkey(app: &AppHandle, shortcut: &str) -> CoreResult<()> {
    let shortcut_trimmed = shortcut.trim();
    let mgr = app.global_shortcut();
    let _ = mgr.unregister_all();

    if shortcut_trimmed.is_empty() {
        return Ok(());
    }

    mgr.on_shortcut(shortcut_trimmed, move |app_handle, _hotkey, event| {
        if event.state == ShortcutState::Pressed {
            let _ = toggle_overlay_locked(app_handle);
        }
    })
    .map_err(|err| {
        CoreError::new(
            ErrorCode::InvalidConfig,
            format!("Failed to register global shortcut '{shortcut_trimmed}': {err}"),
        )
    })
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let toggle_lock =
        MenuItemBuilder::with_id(MENU_TOGGLE_LOCK, "Toggle Overlay Lock (Click-Through)")
            .build(app)?;
    let toggle_visible =
        MenuItemBuilder::with_id(MENU_TOGGLE_VISIBLE, "Show / Hide Overlay").build(app)?;
    let open_main = MenuItemBuilder::with_id(MENU_OPEN_MAIN, "Open LyricsAnywhere").build(app)?;
    let quit = MenuItemBuilder::with_id(MENU_QUIT, "Quit").build(app)?;

    let menu = MenuBuilder::new(app)
        .items(&[&toggle_lock, &toggle_visible, &open_main])
        .separator()
        .item(&quit)
        .build()?;

    let mut builder = TrayIconBuilder::with_id("lyrics-anywhere-tray")
        .tooltip("LyricsAnywhere")
        .menu(&menu)
        .on_menu_event(|app_handle, event| match event.id().as_ref() {
            MENU_TOGGLE_LOCK => {
                let _ = toggle_overlay_locked(app_handle);
            }
            MENU_TOGGLE_VISIBLE => {
                let currently_visible = app_handle
                    .state::<AppState>()
                    .overlay_state
                    .read()
                    .map(|g| g.visible)
                    .unwrap_or(true);
                let _ = apply_overlay_visible(app_handle, !currently_visible);
            }
            MENU_OPEN_MAIN => {
                show_main_window(app_handle);
            }
            MENU_QUIT => {
                graceful_quit(app_handle);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    let _tray = builder.build(app)?;
    Ok(())
}
