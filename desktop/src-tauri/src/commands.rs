//! Tauri v2 command handlers shared across Windows 11 and Linux desktop shells.
//!
//! All command names and camelCase payloads match `docs/platforms/windows.md` §3.2
//! and `desktop/src/bridge/tauriBridge.ts`.

use std::sync::Arc;

use lyrics_core::LyricsEngine;
use lyrics_types::{
    AnnotationResult, AnnotatorConfig, AssetDescriptor, CacheScope, CoreError, CoreEvent,
    CoreResult, ErrorCode, ExplainLineRequest, LineCorrectionRequest, LineExplanation,
    LlmConnectivityResult, LlmProfile, LyricDocument, LyricsPreviewResult, LyricsProviderConfig,
    LyricsProviderTestResult, LyricsSearchCandidate, ManualLyricsSummary, ManualSearchQuery,
    NetConfig, StorageStats, TrackIdentity, TranslatorConfig,
};
use tauri::{AppHandle, Emitter, State};
use tokio_util::sync::CancellationToken;

use crate::config_store;
use crate::state::{
    AppState, CoreSettingsView, DesktopBootstrapState, DesktopEvent, DesktopUiSettings,
};
use crate::tray;

#[tauri::command]
pub fn get_bootstrap_state(state: State<'_, AppState>) -> CoreResult<DesktopBootstrapState> {
    state.bootstrap_state()
}

#[tauri::command]
pub fn get_custom_overlay_css(state: State<'_, AppState>) -> CoreResult<Option<String>> {
    Ok(state.load_custom_overlay_css())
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
    if state.engine.config()?.active_translator.is_some() {
        spawn_background_translation(state.engine.clone(), doc.clone(), track);
    }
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
    if state.engine.config()?.active_translator.is_some() {
        spawn_background_translation(state.engine.clone(), doc.clone(), track);
    }
    Ok(doc)
}

#[tauri::command]
pub async fn import_manual_lyrics(
    state: State<'_, AppState>,
    track: TrackIdentity,
    raw_lrc: String,
) -> CoreResult<LyricDocument> {
    let doc = state.engine.import_manual_lyrics(&track, &raw_lrc)?;
    let is_active_track = state
        .hydration
        .read()
        .ok()
        .and_then(|cache| cache.active_track_fingerprint.clone())
        .as_deref()
        == Some(doc.track_fingerprint.as_str());

    if is_active_track {
        let engine_for_ann = state.engine.clone();
        let doc_for_ann = doc.clone();
        let _ =
            tokio::task::spawn_blocking(move || engine_for_ann.annotate_lyrics(&doc_for_ann)).await;
        if state.engine.config()?.active_translator.is_some() {
            spawn_background_translation(state.engine.clone(), doc.clone(), track);
        }
    }
    Ok(doc)
}

#[tauri::command]
pub fn preview_manual_lyrics(
    state: State<'_, AppState>,
    raw_lrc: String,
) -> CoreResult<LyricsPreviewResult> {
    state.engine.preview_manual_lyrics(&raw_lrc)
}

#[tauri::command]
pub fn list_manual_lyrics(state: State<'_, AppState>) -> CoreResult<Vec<ManualLyricsSummary>> {
    state.engine.list_manual_lyrics()
}

#[tauri::command]
pub fn delete_manual_lyrics(
    state: State<'_, AppState>,
    track_fingerprint: String,
) -> CoreResult<()> {
    state.engine.delete_manual_lyrics(&track_fingerprint)?;

    let active_track = state.hydration.read().ok().and_then(|cache| {
        if cache.active_track_fingerprint.as_deref() == Some(track_fingerprint.as_str()) {
            cache.active_track.clone()
        } else {
            None
        }
    });

    if let Some(track) = active_track {
        let engine = state.engine.clone();
        let cancel = engine.current_track_cancel_token();
        tauri::async_runtime::spawn(async move {
            engine.run_track_pipeline(&track, &cancel).await;
        });
    }
    Ok(())
}

#[tauri::command]
pub async fn apply_line_correction(
    state: State<'_, AppState>,
    request: LineCorrectionRequest,
) -> CoreResult<LyricDocument> {
    let doc = state
        .hydration
        .read()
        .map_err(|_| CoreError::new(ErrorCode::InternalError, "Hydration lock poisoned"))?
        .lyrics
        .clone()
        .filter(|d| d.id == request.lyric_doc_id)
        .ok_or_else(|| {
            CoreError::new(
                ErrorCode::LyricsNotFound,
                "Requested lyric document is not currently active",
            )
        })?;

    let engine = state.engine.clone();
    tokio::task::spawn_blocking(move || engine.apply_line_correction(&doc, &request))
        .await
        .map_err(|err| {
            CoreError::new(
                ErrorCode::InternalError,
                format!("Line correction task panicked: {err}"),
            )
        })?
}

#[tauri::command]
pub async fn reset_line_overrides(
    state: State<'_, AppState>,
    lyric_doc_id: String,
    line_index: u32,
) -> CoreResult<()> {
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

    let engine = state.engine.clone();
    tokio::task::spawn_blocking(move || engine.reset_line_overrides(&doc, line_index))
        .await
        .map_err(|err| {
            CoreError::new(
                ErrorCode::InternalError,
                format!("Reset line override task panicked: {err}"),
            )
        })?
}

#[tauri::command]
pub fn list_user_override_lines(
    state: State<'_, AppState>,
    lyric_doc_id: String,
) -> CoreResult<Vec<u32>> {
    state.engine.list_user_override_lines(&lyric_doc_id)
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

    // If a Japanese track is already playing without annotations, immediately annotate it
    // using the newly installed dictionary via cache-miss auto-load.
    let active_doc = state
        .hydration
        .read()
        .ok()
        .and_then(|cache| cache.lyrics.clone());
    if let Some(doc) = active_doc {
        let engine = state.engine.clone();
        let _ = tokio::task::spawn_blocking(move || engine.annotate_lyrics(&doc)).await;
    }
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
pub async fn load_asset(state: State<'_, AppState>, asset_id: String) -> CoreResult<()> {
    let engine = state.engine.clone();
    let id = asset_id.clone();
    tokio::task::spawn_blocking(move || engine.load_asset(&id))
        .await
        .map_err(|err| {
            CoreError::new(
                ErrorCode::InternalError,
                format!("Dictionary loader task panicked: {err}"),
            )
        })??;

    let active_doc = state
        .hydration
        .read()
        .ok()
        .and_then(|cache| cache.lyrics.clone());
    if let Some(doc) = active_doc {
        let engine = state.engine.clone();
        let _ = tokio::task::spawn_blocking(move || engine.annotate_lyrics(&doc)).await;
    }
    Ok(())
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
    let existing = state.engine.config()?;
    let merged = config_store::merge_existing_proxy_secret(&existing.network, net_config);
    state.engine.update_network_config(merged)?;
    let updated = state.engine.config()?;
    config_store::persist_core_config(state.data_dir(), &updated)
}

#[tauri::command]
pub async fn test_connectivity(state: State<'_, AppState>, target_url: String) -> CoreResult<u64> {
    let cancel = CancellationToken::new();
    state.engine.test_connectivity(&target_url, &cancel).await
}

#[tauri::command]
pub async fn test_llm_connectivity(
    state: State<'_, AppState>,
    profile: LlmProfile,
) -> CoreResult<LlmConnectivityResult> {
    let existing = state.engine.config()?;
    let merged = config_store::merge_existing_llm_secrets(&existing.llm_profiles, vec![profile]);
    let target = merged.into_iter().next().ok_or_else(|| {
        CoreError::new(
            ErrorCode::InvalidConfig,
            "No LLM profile provided for connectivity test",
        )
    })?;
    let cancel = CancellationToken::new();
    state.engine.test_llm_profile(&target, &cancel).await
}

#[tauri::command]
pub async fn update_annotator_config(
    state: State<'_, AppState>,
    annotator_config: AnnotatorConfig,
) -> CoreResult<()> {
    state.engine.update_annotator_config(annotator_config)?;
    let updated = state.engine.config()?;
    config_store::persist_core_config(state.data_dir(), &updated)?;

    let active_doc = state
        .hydration
        .read()
        .ok()
        .and_then(|cache| cache.lyrics.clone());
    if let Some(doc) = active_doc {
        let engine = state.engine.clone();
        let _ = tokio::task::spawn_blocking(move || engine.annotate_lyrics(&doc)).await;
    }
    Ok(())
}

#[tauri::command]
pub fn save_llm_profiles(
    state: State<'_, AppState>,
    profiles: Vec<LlmProfile>,
    default_profile_id: Option<String>,
) -> CoreResult<()> {
    let existing = state.engine.config()?;
    let merged = config_store::merge_existing_llm_secrets(&existing.llm_profiles, profiles);
    state
        .engine
        .update_llm_profiles(merged, default_profile_id)?;
    let updated = state.engine.config()?;
    config_store::persist_core_config(state.data_dir(), &updated)
}

#[tauri::command]
pub fn save_lyrics_providers(
    state: State<'_, AppState>,
    providers: Vec<LyricsProviderConfig>,
) -> CoreResult<()> {
    let existing = state.engine.config()?;
    let merged =
        config_store::merge_existing_lyrics_provider_secrets(&existing.lyrics_providers, providers);
    state.engine.update_lyrics_providers(merged)?;
    let updated = state.engine.config()?;
    config_store::persist_core_config(state.data_dir(), &updated)
}

#[tauri::command]
pub async fn test_lyrics_provider(
    state: State<'_, AppState>,
    provider: LyricsProviderConfig,
) -> CoreResult<LyricsProviderTestResult> {
    let existing = state.engine.config()?;
    let merged = config_store::merge_existing_lyrics_provider_secrets(
        &existing.lyrics_providers,
        vec![provider],
    );
    let target = merged.into_iter().next().ok_or_else(|| {
        CoreError::new(
            ErrorCode::InvalidConfig,
            "No lyrics provider provided for test",
        )
    })?;
    let cancel = CancellationToken::new();
    state.engine.test_lyrics_provider(&target, &cancel).await
}

#[tauri::command]
pub fn save_active_translator(
    state: State<'_, AppState>,
    translator: Option<TranslatorConfig>,
    target_lang: Option<String>,
) -> CoreResult<()> {
    let existing = state.engine.config()?;
    let merged = config_store::merge_existing_translator_secret(
        existing.active_translator.as_ref(),
        translator,
    );
    state.engine.update_active_translator(merged, target_lang)?;
    let updated = state.engine.config()?;
    config_store::persist_core_config(state.data_dir(), &updated)?;

    // Immediately apply translation changes to the currently active song so users do not
    // have to switch tracks or manually refetch after enabling/changing a translator.
    let active_pair = state
        .hydration
        .read()
        .ok()
        .and_then(|cache| Some((cache.active_track.clone()?, cache.lyrics.clone()?)));

    if let Some((track, doc)) = active_pair {
        if updated.active_translator.is_some() {
            spawn_background_translation(state.engine.clone(), doc, track);
        } else {
            if let Ok(mut cache) = state.hydration.write() {
                cache.translation = None;
            }
            let _ = state.engine.refresh_translation_view(&doc);
        }
    }

    Ok(())
}

fn spawn_background_translation(
    engine: Arc<LyricsEngine>,
    doc: LyricDocument,
    track: TrackIdentity,
) {
    let cancel = engine.current_track_cancel_token();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = engine.translate_lyrics(&doc, &track, &cancel).await {
            if err.code != ErrorCode::Cancelled {
                engine.emit(CoreEvent::ErrorOccurred(err));
            }
        }
    });
}

#[tauri::command]
pub fn update_ui_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: DesktopUiSettings,
) -> CoreResult<()> {
    let (prev_hotkey, prev_locale) = state
        .ui_settings
        .read()
        .map(|g| (g.unlock_hotkey.clone(), g.ui_locale.clone()))
        .unwrap_or_default();
    let next_hotkey = settings.unlock_hotkey.clone();
    let next_locale = settings.ui_locale.clone();

    state.save_ui_settings(settings.clone())?;
    if next_hotkey != prev_hotkey {
        let _ = tray::register_unlock_hotkey(&app, &next_hotkey, true);
    }
    if next_locale != prev_locale {
        tray::update_tray_language(&app, &next_locale);
    }
    let _ = app.emit(
        "desktop-event",
        DesktopEvent::UiSettingsChanged(Box::new(settings)),
    );
    Ok(())
}

#[tauri::command]
pub fn set_overlay_locked(app: AppHandle, locked: bool) -> CoreResult<()> {
    tray::apply_overlay_locked(&app, locked)
}

#[tauri::command]
pub fn set_overlay_visible(app: AppHandle, visible: bool) -> CoreResult<()> {
    tray::apply_overlay_visible(&app, visible)
}

#[tauri::command]
pub fn open_main_window(app: AppHandle, tab: Option<String>) -> CoreResult<()> {
    let _ = tab;
    tray::show_main_window(&app);
    Ok(())
}

#[tauri::command]
pub fn quit_app(app: AppHandle) -> CoreResult<()> {
    tray::graceful_quit(&app);
    Ok(())
}
