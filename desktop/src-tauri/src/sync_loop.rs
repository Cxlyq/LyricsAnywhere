//! CoreEvent listener bridge, hydration cache updater, and 20 Hz sync ticker.
//!
//! Implements the universal shell invariants defined in `docs/client-bridge-contract.md` §2:
//! - Listens to `CoreEvent::TrackChanged` to spawn cancellation-guarded `run_track_pipeline`.
//! - Calls `tick_sync()` right after `CoreEvent::LyricsLoaded` so paused tracks resolve immediately.
//! - Runs a 50 ms (20 Hz) ticker that drives debounce maturation and timeline interpolation while
//!   suppressing redundant `SyncTick` IPC frames when stably paused or stopped.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, SystemTime};

use lyrics_core::{CoreEventListener, LyricsEngine};
use lyrics_types::{CoreEvent, PlaybackStatus, SyncSnapshot};
use tauri::{AppHandle, Emitter};

use crate::state::{read_custom_overlay_css, DesktopEvent, HydrationCache};

/// Bridges asynchronous [`CoreEvent`]s from `LyricsEngine` into Tauri WebViews.
pub struct TauriCoreEventListener {
    app_handle: AppHandle,
    hydration: Arc<RwLock<HydrationCache>>,
    engine: OnceLock<Arc<LyricsEngine>>,
    last_emitted_sync: Mutex<Option<SyncSnapshot>>,
}

impl TauriCoreEventListener {
    /// Creates a new listener bound to the Tauri [`AppHandle`] and shared [`HydrationCache`].
    pub fn new(app_handle: AppHandle, hydration: Arc<RwLock<HydrationCache>>) -> Self {
        Self {
            app_handle,
            hydration,
            engine: OnceLock::new(),
            last_emitted_sync: Mutex::new(None),
        }
    }

    /// Attaches the constructed [`LyricsEngine`] so `TrackChanged` and `LyricsLoaded`
    /// events can asynchronously trigger pipelines and immediate sync refreshes.
    pub fn attach_engine(&self, engine: Arc<LyricsEngine>) {
        let _ = self.engine.set(engine);
    }

    fn should_emit_sync_tick(&self, snapshot: &SyncSnapshot) -> bool {
        if let Ok(mut guard) = self.last_emitted_sync.lock() {
            if let Some(prev) = guard.as_ref() {
                if prev == snapshot && snapshot.status != PlaybackStatus::Playing {
                    return false;
                }
            }
            *guard = Some(snapshot.clone());
        }
        true
    }
}

impl CoreEventListener for TauriCoreEventListener {
    fn on_event(&self, event: CoreEvent) {
        if let CoreEvent::SyncTick(ref snap) = event {
            if !self.should_emit_sync_tick(snap) {
                return;
            }
        }

        if let Ok(mut cache) = self.hydration.write() {
            match &event {
                CoreEvent::TrackChanged {
                    track_fingerprint,
                    track,
                } => {
                    cache.active_track_fingerprint = Some(track_fingerprint.clone());
                    cache.active_track = Some(track.clone());
                    cache.lyrics = None;
                    cache.annotation = None;
                    cache.translation = None;
                }
                CoreEvent::LyricsLoaded(doc)
                    if cache.active_track_fingerprint.is_none()
                        || cache.active_track_fingerprint.as_deref()
                            == Some(doc.track_fingerprint.as_str()) =>
                {
                    cache.active_track_fingerprint = Some(doc.track_fingerprint.clone());
                    cache.lyrics = Some(doc.clone());
                }
                CoreEvent::AnnotationReady(res)
                    if cache.lyrics.as_ref().map(|d| d.id.as_str())
                        == Some(res.lyric_doc_id.as_str()) =>
                {
                    cache.annotation = Some(res.clone());
                }
                CoreEvent::TranslationReady(res)
                    if cache.lyrics.as_ref().map(|d| d.id.as_str())
                        == Some(res.lyric_doc_id.as_str()) =>
                {
                    cache.translation = Some(res.clone());
                }
                CoreEvent::SyncTick(snap)
                    if cache.active_track_fingerprint.is_none()
                        || cache.active_track_fingerprint.as_deref()
                            == Some(snap.track_fingerprint.as_str()) =>
                {
                    cache.sync_snapshot = Some(snap.clone());
                }
                _ => {}
            }
        }

        let _ = self.app_handle.emit("core-event", &event);

        // Orchestrate async track pipeline and post-lyrics sync refresh off the listener stack.
        if let Some(engine) = self.engine.get().cloned() {
            match event {
                CoreEvent::TrackChanged { track, .. } => {
                    let cancel = engine.current_track_cancel_token();
                    tauri::async_runtime::spawn(async move {
                        engine.run_track_pipeline(&track, &cancel).await;
                    });
                }
                CoreEvent::LyricsLoaded(_) => {
                    tauri::async_runtime::spawn(async move {
                        let _ = engine.tick_sync();
                    });
                }
                _ => {}
            }
        }
    }
}

/// Spawns the background 20 Hz (50 ms) synchronization ticker driving debounce maturation
/// and local monotonic clock interpolation.
pub fn spawn_sync_ticker(engine: Arc<LyricsEngine>) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(50));
        loop {
            interval.tick().await;
            let _ = engine.tick_sync();
        }
    });
}

/// Spawns a low-frequency (10 s) idle watcher that automatically unloads the Japanese
/// dictionary from RAM after `config.annotator.idle_unload_secs` of inactivity.
pub fn spawn_idle_unload_watcher(engine: Arc<LyricsEngine>) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(10));
        loop {
            interval.tick().await;
            let _ = engine.unload_if_idle();
        }
    });
}

/// Spawns a lightweight 2 s metadata watcher for `data_dir/custom-overlay.css` so edits or
/// removals live-reload into the overlay window without restarting the application.
pub fn spawn_custom_css_watcher(app_handle: AppHandle, css_path: PathBuf) {
    tauri::async_runtime::spawn(async move {
        let mut last_stamp = file_stamp(&css_path);
        let mut interval = tokio::time::interval(Duration::from_secs(2));
        // Consume the immediate first tick since bootstrap already delivered initial CSS.
        interval.tick().await;

        loop {
            interval.tick().await;
            let current_stamp = file_stamp(&css_path);
            if current_stamp != last_stamp {
                last_stamp = current_stamp;
                let css = read_custom_overlay_css(&css_path);
                let _ =
                    app_handle.emit("desktop-event", DesktopEvent::CustomOverlayCssChanged(css));
            }
        }
    });
}

fn file_stamp(path: &Path) -> Option<(u64, Option<SystemTime>)> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    Some((meta.len(), meta.modified().ok()))
}
