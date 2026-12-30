//! LyricsAnywhere Desktop Tauri v2 library entrypoint.

#![forbid(unsafe_code)]

pub mod commands;
pub mod config_store;
pub mod platform;
pub mod state;
pub mod sync_loop;
pub mod tray;

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use lyrics_core::LyricsEngine;
use tauri::{Manager, WindowEvent};

use crate::state::{AppState, HydrationCache};
use crate::sync_loop::{
    spawn_custom_css_watcher, spawn_idle_unload_watcher, spawn_sync_ticker, TauriCoreEventListener,
};

/// Boots the Tauri v2 desktop application with the shared `LyricsEngine` core,
/// persistent config + OS secret vault, host media session monitor, system tray,
/// and global overlay unlock shortcut.
pub fn run() {
    let builder = tauri::Builder::default()
        // Register single-instance FIRST so duplicate launches exit before binding global
        // shortcuts or touching SQLite, and focus the existing Main window instead.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main_window(app);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let storage = platform::resolve_storage_paths()
                .map_err(|err| std::io::Error::other(err.to_string()))?;
            let data_dir = PathBuf::from(&storage.data_dir);

            let config = config_store::load_core_config(storage);

            let hydration = Arc::new(RwLock::new(HydrationCache::default()));
            let listener = Arc::new(TauriCoreEventListener::new(
                app.handle().clone(),
                hydration.clone(),
            ));

            let engine = Arc::new(
                LyricsEngine::new(config, listener.clone())
                    .map_err(|err| std::io::Error::other(err.to_string()))?,
            );
            let _ = engine.set_available_ram_provider(Arc::new(platform::available_memory_bytes));
            listener.attach_engine(engine.clone());
            spawn_sync_ticker(engine.clone());
            spawn_idle_unload_watcher(engine.clone());

            let app_state = AppState::new(engine.clone(), hydration, &data_dir);
            let custom_css_path = app_state.custom_overlay_css_path();
            let (initial_hotkey, initial_locale) = app_state
                .ui_settings
                .read()
                .map(|s| (s.unlock_hotkey.clone(), s.ui_locale.clone()))
                .unwrap_or_else(|_| ("Ctrl+Alt+L".to_string(), "system".to_string()));

            app.manage(app_state);
            spawn_custom_css_watcher(app.handle().clone(), custom_css_path);

            // Start OS media session monitor (Win11 GSMTC / future Linux MPRIS2).
            let app_handle_for_monitor = app.handle().clone();
            let ignored_apps_provider = Arc::new(move || {
                app_handle_for_monitor
                    .state::<AppState>()
                    .ui_settings
                    .read()
                    .map(|s| s.ignored_media_apps.clone())
                    .unwrap_or_default()
            });
            platform::start_media_monitor(engine, ignored_apps_provider);

            // Set up system tray and global click-through unlock shortcut.
            tray::setup_tray_and_shortcuts(app.handle(), &initial_hotkey, &initial_locale);

            Ok(())
        })
        .on_window_event(|window, event| {
            // Respect user's close_behavior preference (`hideToTray` default vs `quit`).
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let should_quit = window
                        .app_handle()
                        .try_state::<AppState>()
                        .and_then(|s| {
                            s.ui_settings
                                .read()
                                .ok()
                                .map(|u| u.close_behavior == "quit")
                        })
                        .unwrap_or(false);
                    if should_quit {
                        api.prevent_close();
                        tray::graceful_quit(window.app_handle());
                    } else {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap_state,
            commands::get_custom_overlay_css,
            commands::adjust_offset,
            commands::set_offset,
            commands::refetch_lyrics,
            commands::search_lyrics_manual,
            commands::select_lyrics_candidate,
            commands::import_manual_lyrics,
            commands::preview_manual_lyrics,
            commands::list_manual_lyrics,
            commands::delete_manual_lyrics,
            commands::apply_line_correction,
            commands::reset_line_overrides,
            commands::list_user_override_lines,
            commands::explain_line,
            commands::cancel_explain,
            commands::refine_japanese_annotations,
            commands::list_assets,
            commands::download_asset,
            commands::cancel_asset_download,
            commands::import_local_asset,
            commands::load_asset,
            commands::unload_asset,
            commands::uninstall_asset,
            commands::get_storage_stats,
            commands::clear_cache,
            commands::get_core_settings_view,
            commands::update_network_config,
            commands::test_connectivity,
            commands::test_llm_connectivity,
            commands::update_annotator_config,
            commands::save_llm_profiles,
            commands::save_lyrics_providers,
            commands::test_lyrics_provider,
            commands::save_active_translator,
            commands::update_ui_settings,
            commands::set_overlay_locked,
            commands::set_overlay_visible,
            commands::open_main_window,
            commands::quit_app,
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        eprintln!("LyricsAnywhere desktop exited with error: {err}");
    }
}
