//! System tray icon/menu (with dynamic multi-language support) and global click-through
//! unlock shortcut management.

use lyrics_types::{CoreError, CoreResult, ErrorCode};
use tauri::menu::{Menu, MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::platform;
use crate::state::{AppState, DesktopEvent};

const TRAY_ID: &str = "lyrics-anywhere-tray";
const MENU_TOGGLE_LOCK: &str = "toggle-overlay-lock";
const MENU_TOGGLE_VISIBLE: &str = "toggle-overlay-visible";
const MENU_OPEN_MAIN: &str = "open-main-window";
const MENU_QUIT: &str = "quit-app";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TrayLabels {
    toggle_lock: &'static str,
    toggle_visible: &'static str,
    open_main: &'static str,
    quit: &'static str,
}

fn normalize_locale_tag(tag: &str) -> Option<&'static str> {
    let lower = tag.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "system" {
        return None;
    }
    if lower == "zh" || lower.starts_with("zh-") || lower.starts_with("zh_") {
        return Some("zh-CN");
    }
    if lower == "ja" || lower.starts_with("ja-") || lower.starts_with("ja_") {
        return Some("ja");
    }
    if lower == "en" || lower.starts_with("en-") || lower.starts_with("en_") {
        return Some("en");
    }
    None
}

/// Resolves a `ui_locale` preference against an explicit `system_locale` hint.
pub(crate) fn resolve_tray_locale_with_system(
    ui_locale: &str,
    system_locale: Option<&str>,
) -> &'static str {
    if let Some(explicit) = normalize_locale_tag(ui_locale) {
        return explicit;
    }
    system_locale.and_then(normalize_locale_tag).unwrap_or("en")
}

/// Resolves a `ui_locale` preference (`"system"`, `"zh-CN"`, `"ja"`, `"en"`) into a supported locale code.
pub(crate) fn resolve_tray_locale(ui_locale: &str) -> &'static str {
    let system_locale = platform::detect_system_locale();
    resolve_tray_locale_with_system(ui_locale, system_locale.as_deref())
}

fn tray_labels_for_locale(locale: &str) -> TrayLabels {
    match resolve_tray_locale(locale) {
        "zh-CN" => TrayLabels {
            toggle_lock: "切换悬浮窗锁定（鼠标穿透）",
            toggle_visible: "显示 / 隐藏悬浮歌词",
            open_main: "打开 LyricsAnywhere",
            quit: "退出软件",
        },
        "ja" => TrayLabels {
            toggle_lock: "オーバーレイ固定切替（クリック透過）",
            toggle_visible: "歌詞オーバーレイの表示 / 非表示",
            open_main: "LyricsAnywhere を開く",
            quit: "終了",
        },
        _ => TrayLabels {
            toggle_lock: "Toggle Overlay Lock (Click-Through)",
            toggle_visible: "Show / Hide Overlay",
            open_main: "Open LyricsAnywhere",
            quit: "Quit",
        },
    }
}

/// Initializes the desktop system tray menu and registers the initial global unlock shortcut.
pub fn setup_tray_and_shortcuts(app: &AppHandle, initial_hotkey: &str, initial_locale: &str) {
    if let Err(err) = build_tray(app, initial_locale) {
        eprintln!("Failed to initialize system tray: {err}");
    }
    if let Err(err) = register_unlock_hotkey(app, initial_hotkey, false) {
        eprintln!("Failed to register global unlock shortcut '{initial_hotkey}': {err}");
    }
}

/// Rebuilds the system tray menu in place to match an updated UI language preference.
pub fn update_tray_language(app: &AppHandle, ui_locale: &str) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(menu) = build_tray_menu(app, ui_locale) {
            let _ = tray.set_menu(Some(menu));
        }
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
    let is_locked = app
        .state::<AppState>()
        .overlay_state
        .read()
        .map(|g| g.locked)
        .unwrap_or(false);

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

        // Re-apply click-through input region after re-showing a locked overlay so Wayland/GTK3
        // surfaces never regain pointer capture on map.
        if visible && is_locked {
            let _ = platform::set_overlay_click_through(&overlay, true);
        }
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

/// Re-registers the global shortcut used to lock/unlock overlay click-through mode
/// via the active platform backend (XDG Portal on Wayland, `tauri-plugin-global-shortcut`
/// on Windows and X11).
pub fn register_unlock_hotkey(
    app: &AppHandle,
    shortcut: &str,
    user_initiated: bool,
) -> CoreResult<()> {
    platform::register_unlock_hotkey(app, shortcut, user_initiated)
}

/// Registers the global shortcut using `tauri-plugin-global-shortcut` (Windows & Linux X11).
pub(crate) fn register_plugin_unlock_hotkey(app: &AppHandle, shortcut: &str) -> CoreResult<()> {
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

fn build_tray_menu(app: &AppHandle, ui_locale: &str) -> tauri::Result<Menu<Wry>> {
    let labels = tray_labels_for_locale(ui_locale);
    let toggle_lock = MenuItemBuilder::with_id(MENU_TOGGLE_LOCK, labels.toggle_lock).build(app)?;
    let toggle_visible =
        MenuItemBuilder::with_id(MENU_TOGGLE_VISIBLE, labels.toggle_visible).build(app)?;
    let open_main = MenuItemBuilder::with_id(MENU_OPEN_MAIN, labels.open_main).build(app)?;
    let quit = MenuItemBuilder::with_id(MENU_QUIT, labels.quit).build(app)?;

    MenuBuilder::new(app)
        .items(&[&toggle_lock, &toggle_visible, &open_main])
        .separator()
        .item(&quit)
        .build()
}

fn build_tray(app: &AppHandle, ui_locale: &str) -> tauri::Result<()> {
    let menu = build_tray_menu(app, ui_locale)?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_and_localizes_tray_labels_for_en_zh_and_ja() {
        assert_eq!(resolve_tray_locale("zh-CN"), "zh-CN");
        assert_eq!(resolve_tray_locale("ja"), "ja");
        assert_eq!(resolve_tray_locale("en-US"), "en");

        assert_eq!(
            resolve_tray_locale_with_system("system", Some("zh-Hans-CN")),
            "zh-CN"
        );
        assert_eq!(
            resolve_tray_locale_with_system("system", Some("zh_CN.UTF-8")),
            "zh-CN"
        );
        assert_eq!(
            resolve_tray_locale_with_system("system", Some("ja-JP")),
            "ja"
        );
        assert_eq!(
            resolve_tray_locale_with_system("system", Some("fr-FR")),
            "en"
        );
        assert_eq!(
            resolve_tray_locale_with_system("ja", Some("zh-Hans-CN")),
            "ja"
        );

        let en = tray_labels_for_locale("en");
        let zh = tray_labels_for_locale("zh-CN");
        let ja = tray_labels_for_locale("ja");

        assert_eq!(en.quit, "Quit");
        assert_eq!(zh.quit, "退出软件");
        assert_eq!(ja.quit, "終了");
    }
}
