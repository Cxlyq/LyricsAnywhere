//! Tauri v2 command handlers shared across Windows 11 and Linux desktop shells.
//!
//! All command names and camelCase payloads match `docs/platforms/windows.md` §3.2
//! and `desktop/src/bridge/tauriBridge.ts`.

use lyrics_types::{
    AnnotationResult, AnnotatorConfig, AssetDescriptor, CacheScope, CoreError, CoreResult,
    ErrorCode, ExplainLineRequest, LineExplanation, LlmProfile, LyricDocument,
    LyricsSearchCandidate, ManualSearchQuery, NetConfig, StorageStats, TrackIdentity,
    TranslatorConfig,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio_util::sync::CancellationToken;

use crate::platform;
use crate::state::{
    AppState, CoreSettingsView, DesktopBootstrapState, DesktopEvent, DesktopUiSettings,
};

#[tauri::command]
pub fn get_bootstrap_state(state: State<'_, AppState>) -> CoreResult<DesktopBootstrapState> {
    state.bootstrap_state()
}

#[tauri::command]
pub fn adjust_offset(state: State<'_, AppState>, delta_ms: i64) -> CoreResult<i64> {
    state.engine.adjust_offset(delta_ms)
}

#[tauri::command]
pub fn set_offset(state: State<'_, AppState>, offset_ms: i64) -> CoreResult<i64> {
    state.engine.set_offset(offset_ms)
}

#[tauri::command]
pub async fn refetch_lyrics(
    state: State<'_, AppState>,
    force_refresh: bool,
) -> CoreResult<LyricDocument> {
    let track = state
        .hydration
        .read()
        .map_err(|_| CoreError::new(ErrorCode::InternalError, "Hydration lock poisoned"))?
        .active_track
        .clone()
        .ok_or_else(|| CoreError::new(ErrorCode::LyricsNotFound, "No active track to refetch"))?;

    let cancel = state.engine.current_track_cancel_token();
    let doc = state
        .engine
        .fetch_lyrics(
            &lyrics_types::LyricsQuery {
                track: track.clone(),
                force_refresh,
                preferred_provider: None,
            },
            &cancel,
        )
        .await?;

    let _ = state.engine.annotate_lyrics(&doc);
    Ok(doc)
}

#[tauri::command]
pub async fn search_lyrics_manual(
    state: State<'_, AppState>,
    query: ManualSearchQuery,
) -> CoreResult<Vec<LyricsSearchCandidate>> {
    let cancel = CancellationToken::new();
    state.engine.search_lyrics_manual(&query, &cancel).await
}

#[tauri::command]
pub async fn select_lyrics_candidate(
    state: State<'_, AppState>,
    track: TrackIdentity,
    provider_id: String,
    candidate_id: String,
) -> CoreResult<LyricDocument> {
    let cancel = state.engine.current_track_cancel_token();
    let doc = state
        .engine
        .select_lyrics_candidate(&track, &provider_id, &candidate_id, &cancel)
        .await?;
    let _ = state.engine.annotate_lyrics(&doc);
    Ok(doc)
}

#[tauri::command]
pub fn import_manual_lyrics(
    state: State<'_, AppState>,
    track: TrackIdentity,
    raw_lrc: String,
) -> CoreResult<LyricDocument> {
    let doc = state.engine.import_manual_lyrics(&track, &raw_lrc)?;
    let _ = state.engine.annotate_lyrics(&doc);
    Ok(doc)
}

#[tauri::command]
pub async fn explain_line(
    state: State<'_, AppState>,
    request: ExplainLineRequest,
) -> CoreResult<LineExplanation> {
    let cancel = CancellationToken::new();
    let req_id = request.request_id.clone();

    if let Ok(mut map) = state.explain_cancels.lock() {
        map.insert(req_id.clone(), cancel.clone());
    }

    let result = state.engine.explain_line(&request, &cancel).await;

    if let Ok(mut map) = state.explain_cancels.lock() {
        map.remove(&req_id);
    }

    result
}

#[tauri::command]
pub fn cancel_explain(state: State<'_, AppState>, request_id: String) -> CoreResult<()> {
    if let Ok(mut map) = state.explain_cancels.lock() {
        if let Some(token) = map.remove(&request_id) {
            token.cancel();
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn refine_japanese_annotations(
    state: State<'_, AppState>,
    lyric_doc_id: String,
) -> CoreResult<AnnotationResult> {
    let doc = state
        .hydration
        .read()
        .map_err(|_| CoreError::new(ErrorCode::InternalError, "Hydration lock poisoned"))?
        .lyrics
        .clone()
        .filter(|d| d.id == lyric_doc_id)
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::LyricsNotFound,
                "Requested lyric document is not currently active",
            )
        })?;

    let cancel = state.engine.current_track_cancel_token();
    state
        .engine
        .refine_japanese_annotations(&doc, &cancel)
        .await
}

#[tauri::command]
pub fn list_assets(state: State<'_, AppState>) -> CoreResult<Vec<AssetDescriptor>> {
    state.engine.list_assets()
}

#[tauri::command]
pub async fn download_asset(state: State<'_, AppState>, asset_id: String) -> CoreResult<()> {
    let cancel = CancellationToken::new();
    let _ = state.engine.download_asset(&asset_id, &cancel).await?;
    Ok(())
}

#[tauri::command]
pub fn cancel_asset_download(state: State<'_, AppState>, asset_id: String) -> CoreResult<bool> {
    state.engine.cancel_asset_download(&asset_id)
}

#[tauri::command]
pub fn import_local_asset(
    state: State<'_, AppState>,
    asset_id: String,
    src_path: String,
) -> CoreResult<()> {
    let _ = state.engine.import_local_asset(&asset_id, src_path)?;
    Ok(())
}

#[tauri::command]
pub fn load_asset(state: State<'_, AppState>, asset_id: String) -> CoreResult<()> {
    state.engine.load_asset(&asset_id)
}

#[tauri::command]
pub fn unload_asset(state: State<'_, AppState>, asset_id: String) -> CoreResult<()> {
    state.engine.unload_asset(&asset_id)
}

#[tauri::command]
pub fn uninstall_asset(state: State<'_, AppState>, asset_id: String) -> CoreResult<()> {
    state.engine.uninstall_asset(&asset_id)
}

#[tauri::command]
pub fn get_storage_stats(state: State<'_, AppState>) -> CoreResult<StorageStats> {
    state.engine.storage_stats()
}

#[tauri::command]
pub fn clear_cache(state: State<'_, AppState>, scope: CacheScope) -> CoreResult<()> {
    state.engine.clear_cache(scope)
}

#[tauri::command]
pub fn get_core_settings_view(state: State<'_, AppState>) -> CoreResult<CoreSettingsView> {
    state.core_settings_view()
}

#[tauri::command]
pub fn update_network_config(state: State<'_, AppState>, net_config: NetConfig) -> CoreResult<()> {
    state.engine.update_network_config(net_config)
}

#[tauri::command]
pub async fn test_connectivity(state: State<'_, AppState>, target_url: String) -> CoreResult<u64> {
    let cancel = CancellationToken::new();
    state.engine.test_connectivity(&target_url, &cancel).await
}

#[tauri::command]
pub fn update_annotator_config(
    state: State<'_, AppState>,
    annotator_config: AnnotatorConfig,
) -> CoreResult<()> {
    state.engine.update_annotator_config(annotator_config)?;
    let active_doc = state
        .hydration
        .read()
        .ok()
        .and_then(|cache| cache.lyrics.clone());
    if let Some(doc) = active_doc {
        let _ = state.engine.annotate_lyrics(&doc);
    }
    Ok(())
}

#[tauri::command]
pub fn save_llm_profiles(
    state: State<'_, AppState>,
    profiles: Vec<LlmProfile>,
    default_profile_id: Option<String>,
) -> CoreResult<()> {
    state
        .engine
        .update_llm_profiles(profiles, default_profile_id)
}

#[tauri::command]
pub fn save_active_translator(
    state: State<'_, AppState>,
    translator: Option<TranslatorConfig>,
    target_lang: Option<String>,
) -> CoreResult<()> {
    state
        .engine
        .update_active_translator(translator, target_lang)
}

#[tauri::command]
pub fn update_ui_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: DesktopUiSettings,
) -> CoreResult<()> {
    state.save_ui_settings(settings.clone())?;
    let _ = app.emit("desktop-event", DesktopEvent::UiSettingsChanged(settings));
    Ok(())
}

#[tauri::command]
pub fn set_overlay_locked(
    app: AppHandle,
    state: State<'_, AppState>,
    locked: bool,
) -> CoreResult<()> {
    if let Some(overlay) = app.get_webview_window("overlay") {
        platform::set_overlay_click_through(&overlay, locked)?;
    }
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

#[tauri::command]
pub fn set_overlay_visible(
    app: AppHandle,
    state: State<'_, AppState>,
    visible: bool,
) -> CoreResult<()> {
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

#[tauri::command]
pub fn open_main_window(app: AppHandle, tab: Option<String>) -> CoreResult<()> {
    let _ = tab;
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.show();
        let _ = main_win.unminimize();
        let _ = main_win.set_focus();
    }
    Ok(())
}
