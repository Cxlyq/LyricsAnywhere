//! LyricsAnywhere Desktop Tauri v2 library entrypoint.

#![forbid(unsafe_code)]

pub mod commands;
pub mod platform;
pub mod state;
pub mod sync_loop;

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use lyrics_core::LyricsEngine;
use lyrics_types::{AnnotatorConfig, CoreConfig, NetConfig, CONTRACT_SCHEMA_VERSION};
use tauri::Manager;

use crate::state::{AppState, HydrationCache};
use crate::sync_loop::{spawn_sync_ticker, TauriCoreEventListener};

/// Boots the Tauri v2 desktop application with the shared `LyricsEngine` core.
pub fn run() {
    let builder = tauri::Builder::default()
        .setup(|app| {
            let storage = platform::resolve_storage_paths()
                .map_err(|err| std::io::Error::other(err.to_string()))?;
            let data_dir = PathBuf::from(&storage.data_dir);

            let config = CoreConfig {
                schema_version: CONTRACT_SCHEMA_VERSION,
                storage,
                network: NetConfig::default(),
                annotator: AnnotatorConfig::default(),
                target_lang: "zh-CN".to_string(),
                active_translator: None,
                llm_profiles: Vec::new(),
                default_llm_profile_id: None,
            };

            let hydration = Arc::new(RwLock::new(HydrationCache::default()));
            let listener = Arc::new(TauriCoreEventListener::new(
                app.handle().clone(),
                hydration.clone(),
            ));

            let engine = Arc::new(
                LyricsEngine::new(config, listener.clone())
                    .map_err(|err| std::io::Error::other(err.to_string()))?,
            );
            listener.attach_engine(engine.clone());
            spawn_sync_ticker(engine.clone());

            let app_state = AppState::new(engine, hydration, &data_dir);
            app.manage(app_state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap_state,
            commands::adjust_offset,
            commands::set_offset,
            commands::refetch_lyrics,
            commands::search_lyrics_manual,
            commands::select_lyrics_candidate,
            commands::import_manual_lyrics,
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
            commands::update_annotator_config,
            commands::save_llm_profiles,
            commands::save_active_translator,
            commands::update_ui_settings,
            commands::set_overlay_locked,
            commands::set_overlay_visible,
            commands::open_main_window,
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        eprintln!("LyricsAnywhere desktop exited with error: {err}");
    }
}
