//! Multi-level waterfall lyrics search, metadata normalization, and LRC parser (M2).
//!
//! Resolution priority:
//! - **L0a**: User-imported manual lyrics in `userdata.db` (protected from cache clears)
//! - **L0b**: Disposable cached lyrics in `cache.db` (bypassed when `force_refresh = true`)
//! - **L1**: Built-in [`LrclibProvider`] (open-source synced lyrics)
//! - **L2**: Pluggable custom [`LyricProvider`] implementations registered at runtime

pub mod custom_http;
pub mod lrc_parser;
pub mod lrclib;
pub mod normalizer;
pub mod provider;

use std::collections::HashSet;
use std::sync::{Arc, RwLock};

use lyrics_types::{
    CoreError, CoreResult, ErrorCode, LyricDocument, LyricsPreviewResult, LyricsProviderConfig,
    LyricsProviderKind, LyricsQuery, LyricsSearchCandidate, ManualLyricsSummary, ManualSearchQuery,
    TrackIdentity,
};
use tokio_util::sync::CancellationToken;

use crate::net::NetClient;
use crate::storage::StorageManager;

pub use self::custom_http::CustomHttpLyricProvider;
pub use self::lrc_parser::{extract_lrc_metadata, parse_lyrics, preview_lyrics};
pub use self::lrclib::{LrclibProvider, DEFAULT_LRCLIB_BASE_URL, LRCLIB_PROVIDER_ID};
pub use self::normalizer::{
    clean_artist, clean_title, compute_content_id, compute_track_fingerprint, detect_language_hint,
    normalize_text,
};
pub use self::provider::LyricProvider;

/// Provider identifier assigned to user-imported manual lyrics.
pub const MANUAL_PROVIDER_ID: &str = "manual";

/// Coordinates L0 local stores and L1/L2 remote [`LyricProvider`]s in waterfall order.
pub struct LyricsService {
    storage: Arc<StorageManager>,
    providers: RwLock<Vec<Arc<dyn LyricProvider>>>,
}

impl LyricsService {
    /// Creates a [`LyricsService`] pre-registered with the default L1 [`LrclibProvider`].
    pub fn new(storage: Arc<StorageManager>, net: NetClient) -> Self {
        let default_providers: Vec<Arc<dyn LyricProvider>> =
            vec![Arc::new(LrclibProvider::new(net))];
        Self::with_providers(storage, default_providers)
    }

    /// Creates a [`LyricsService`] with an explicit initial provider list (ideal for tests/custom builds).
    pub fn with_providers(
        storage: Arc<StorageManager>,
        mut providers: Vec<Arc<dyn LyricProvider>>,
    ) -> Self {
        providers.sort_by_key(|p| p.priority());
        Self {
            storage,
            providers: RwLock::new(providers),
        }
    }

    /// Registers an additional L2 [`LyricProvider`] (replacing any existing provider with the same ID).
    pub fn register_provider(&self, provider: Arc<dyn LyricProvider>) -> CoreResult<()> {
        let mut guard = self.providers.write().map_err(|_| {
            CoreError::new(
                ErrorCode::InternalError,
                "Lyrics provider registry lock poisoned",
            )
        })?;
        guard.retain(|p| p.id() != provider.id());
        guard.push(provider);
        guard.sort_by_key(|p| p.priority());
        Ok(())
    }

    /// Atomically replaces the active remote provider registry, sorted by ascending `priority`.
    pub fn replace_providers(&self, mut providers: Vec<Arc<dyn LyricProvider>>) -> CoreResult<()> {
        providers.sort_by_key(|p| p.priority());
        let mut guard = self.providers.write().map_err(|_| {
            CoreError::new(
                ErrorCode::InternalError,
                "Lyrics provider registry lock poisoned",
            )
        })?;
        *guard = providers;
        Ok(())
    }

    /// Resolves lyrics for `query` across the L0 → L1 → L2 waterfall.
    pub async fn fetch_lyrics(
        &self,
        query: &LyricsQuery,
        cancel: &CancellationToken,
    ) -> CoreResult<LyricDocument> {
        if cancel.is_cancelled() {
            return Err(CoreError::new(
                ErrorCode::Cancelled,
                "Lyrics fetch cancelled before dispatch",
            ));
        }

        let track_fingerprint = compute_track_fingerprint(&query.track);
        let stored_pref_provider = self
            .storage
            .userdata()
            .get_track_preference(&track_fingerprint)?
            .and_then(|p| p.preferred_provider);
        let preferred_provider = query
            .preferred_provider
            .as_deref()
            .or(stored_pref_provider.as_deref());

        // L0a: User-imported manual lyrics take top precedence unless user explicitly requests another source.
        let allow_manual =
            preferred_provider.is_none() || preferred_provider == Some(MANUAL_PROVIDER_ID);
        if allow_manual {
            if let Some(manual_doc) = self
                .storage
                .userdata()
                .get_manual_lyrics(&track_fingerprint)?
            {
                return Ok(manual_doc);
            }
        }

        // L0b: Disposable cache lookup unless `force_refresh` is set.
        if !query.force_refresh {
            if let Some(cached) = self.storage.cache().get_lyrics(&track_fingerprint)? {
                let provider_matches = preferred_provider
                    .map(|pref| pref == cached.source_provider)
                    .unwrap_or(true);
                if provider_matches {
                    return Ok(cached);
                }
            }
        }

        // L1 / L2: Remote waterfall sorted by preferred provider first, then ascending priority.
        let ordered_providers = self.ordered_providers(preferred_provider)?;
        let mut last_error: Option<CoreError> = None;

        for provider in ordered_providers {
            if cancel.is_cancelled() {
                return Err(CoreError::new(
                    ErrorCode::Cancelled,
                    "Lyrics fetch cancelled during waterfall lookup",
                ));
            }

            match provider.fetch_best(query, &track_fingerprint, cancel).await {
                Ok(Some(doc)) => {
                    // Cache remote result; cache write errors are non-fatal to playback.
                    let _ = self.storage.cache().put_lyrics(&doc);
                    return Ok(doc);
                }
                Ok(None) => continue,
                Err(err) if err.code == ErrorCode::Cancelled => return Err(err),
                Err(err) => {
                    last_error = Some(err);
                }
            }
        }

        if let Some(err) = last_error {
            Err(err)
        } else {
            Err(CoreError::new(
                ErrorCode::LyricsNotFound,
                format!(
                    "No lyrics found for '{}' - '{}'",
                    query.track.artist.trim(),
                    query.track.title.trim()
                ),
            ))
        }
    }

    /// Searches all registered remote providers using a manual keyword query.
    pub async fn search_manual(
        &self,
        query: &ManualSearchQuery,
        cancel: &CancellationToken,
    ) -> CoreResult<Vec<LyricsSearchCandidate>> {
        if cancel.is_cancelled() {
            return Err(CoreError::new(
                ErrorCode::Cancelled,
                "Manual lyrics search cancelled",
            ));
        }

        let providers = self.ordered_providers(None)?;
        let mut aggregated = Vec::new();
        let mut last_error: Option<CoreError> = None;

        for provider in providers {
            if cancel.is_cancelled() {
                return Err(CoreError::new(
                    ErrorCode::Cancelled,
                    "Manual lyrics search cancelled",
                ));
            }
            match provider.search(query, cancel).await {
                Ok(mut items) => aggregated.append(&mut items),
                Err(err) if err.code == ErrorCode::Cancelled => return Err(err),
                Err(err) => last_error = Some(err),
            }
        }

        if aggregated.is_empty() {
            if let Some(err) = last_error {
                return Err(err);
            }
        }

        Ok(aggregated)
    }

    /// Fetches a user-chosen candidate from `provider_id` and caches it for `track`.
    pub async fn select_candidate(
        &self,
        track: &TrackIdentity,
        provider_id: &str,
        candidate_id: &str,
        cancel: &CancellationToken,
    ) -> CoreResult<LyricDocument> {
        let provider = self
            .ordered_providers(None)?
            .into_iter()
            .find(|p| p.id() == provider_id)
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::InvalidConfig,
                    format!("Unknown lyrics provider '{provider_id}'"),
                )
            })?;

        let track_fingerprint = compute_track_fingerprint(track);
        let doc = provider
            .fetch_by_candidate_id(candidate_id, &track_fingerprint, cancel)
            .await?
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::LyricsNotFound,
                    format!("Candidate '{candidate_id}' not found on provider '{provider_id}'"),
                )
            })?;

        self.storage.cache().put_lyrics(&doc)?;
        let _ = self
            .storage
            .userdata()
            .set_preferred_provider(&track_fingerprint, Some(provider_id));
        Ok(doc)
    }

    /// Parses a user-supplied raw `.lrc` or plain text payload and persists it in `userdata.db`.
    ///
    /// Also pins `preferred_provider` to `"manual"` so manual lyrics take L0a precedence even if
    /// the user previously selected a remote provider candidate for this track.
    pub fn import_manual_lrc(
        &self,
        track: &TrackIdentity,
        raw_lrc: &str,
    ) -> CoreResult<LyricDocument> {
        if track.title.trim().is_empty() {
            return Err(CoreError::new(
                ErrorCode::InvalidConfig,
                "Track title must not be empty when importing manual lyrics",
            ));
        }
        let track_fingerprint = compute_track_fingerprint(track);
        let doc = parse_lyrics(raw_lrc, &track_fingerprint, MANUAL_PROVIDER_ID)?;
        self.storage.userdata().put_manual_lyrics_with_meta(
            &doc,
            Some(track.title.trim()),
            Some(track.artist.trim()),
        )?;
        let _ = self
            .storage
            .userdata()
            .set_preferred_provider(&track_fingerprint, Some(MANUAL_PROVIDER_ID));
        Ok(doc)
    }

    /// Dry-run validates and previews raw `.lrc` or plain text lyrics before saving.
    pub fn preview_manual_lrc(&self, raw_lrc: &str) -> CoreResult<LyricsPreviewResult> {
        preview_lyrics(raw_lrc)
    }

    /// Lists all user-imported manual lyrics entries persisted in `userdata.db`.
    pub fn list_manual_lyrics(&self) -> CoreResult<Vec<ManualLyricsSummary>> {
        self.storage.userdata().list_manual_lyrics()
    }

    /// Removes user-imported manual lyrics for `track_fingerprint` and clears `"manual"` pinning.
    pub fn delete_manual_lyrics(&self, track_fingerprint: &str) -> CoreResult<()> {
        let fp = track_fingerprint.trim();
        if fp.is_empty() {
            return Err(CoreError::new(
                ErrorCode::InvalidConfig,
                "Track fingerprint must not be empty",
            ));
        }
        self.storage.userdata().delete_manual_lyrics(fp)?;
        if let Some(pref) = self.storage.userdata().get_track_preference(fp)? {
            if pref.preferred_provider.as_deref() == Some(MANUAL_PROVIDER_ID) {
                let _ = self.storage.userdata().set_preferred_provider(fp, None);
            }
        }
        Ok(())
    }

    fn ordered_providers(
        &self,
        preferred_provider: Option<&str>,
    ) -> CoreResult<Vec<Arc<dyn LyricProvider>>> {
        let guard = self.providers.read().map_err(|_| {
            CoreError::new(
                ErrorCode::InternalError,
                "Lyrics provider registry lock poisoned",
            )
        })?;
        let mut list = guard.clone();
        if let Some(pref) = preferred_provider {
            list.sort_by_key(|p| {
                if p.id() == pref {
                    0
                } else {
                    p.priority().saturating_add(1)
                }
            });
        }
        Ok(list)
    }
}

/// Validates and instantiates a single concrete [`LyricProvider`] from `config`.
pub fn build_single_provider(
    config: &LyricsProviderConfig,
    net: NetClient,
) -> CoreResult<Arc<dyn LyricProvider>> {
    match config.kind {
        LyricsProviderKind::BuiltInLrclib => {
            let base_url = config
                .base_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(DEFAULT_LRCLIB_BASE_URL);
            Ok(Arc::new(LrclibProvider::with_config(
                net,
                base_url,
                config.priority,
            )))
        }
        LyricsProviderKind::CustomHttp => {
            Ok(Arc::new(CustomHttpLyricProvider::from_config(config, net)?))
        }
    }
}

/// Validates a full list of [`LyricsProviderConfig`] entries (checking unique IDs and valid URLs)
/// and returns concrete enabled [`LyricProvider`] instances sorted by ascending priority.
pub fn build_providers_from_configs(
    configs: &[LyricsProviderConfig],
    net: &NetClient,
) -> CoreResult<Vec<Arc<dyn LyricProvider>>> {
    let mut seen_ids = HashSet::new();
    let mut active = Vec::new();

    for cfg in configs {
        let id = cfg.id.trim();
        if id.is_empty() {
            return Err(CoreError::new(
                ErrorCode::InvalidConfig,
                "Lyrics provider id must not be empty",
            ));
        }
        if !seen_ids.insert(id.to_string()) {
            return Err(CoreError::new(
                ErrorCode::InvalidConfig,
                format!("Duplicate lyrics provider id '{id}'"),
            ));
        }
        // Validate every entry (even disabled ones) so malformed URLs/headers fail fast on save.
        let built = build_single_provider(cfg, net.clone())?;
        if cfg.enabled {
            active.push(built);
        }
    }

    active.sort_by_key(|p| p.priority());
    Ok(active)
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use lyrics_types::{NetConfig, ProxyConfig, StoragePaths};
    use tempfile::tempdir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    fn test_paths(base: &Path) -> StoragePaths {
        StoragePaths {
            cache_dir: base.join("cache").to_string_lossy().to_string(),
            data_dir: base.join("data").to_string_lossy().to_string(),
            assets_dir: base.join("assets").to_string_lossy().to_string(),
        }
    }

    async fn spawn_mock_lrclib<F>(handler: F) -> (String, Arc<AtomicUsize>)
    where
        F: Fn(&str) -> (u16, String) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock lrclib");
        let addr = listener.local_addr().expect("mock addr");
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = hits.clone();
        let handler = Arc::new(handler);

        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let h = handler.clone();
                let c = hits_clone.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let path = first_line.split_whitespace().nth(1).unwrap_or("/");
                    c.fetch_add(1, Ordering::SeqCst);

                    let (status, body) = h(path);
                    let reason = match status {
                        200 => "OK",
                        404 => "Not Found",
                        _ => "Error",
                    };
                    let resp = format!(
                        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.shutdown().await;
                });
            }
        });

        (format!("http://{addr}"), hits)
    }

    #[tokio::test]
    async fn lrclib_waterfall_falls_back_to_fuzzy_search_caches_and_prefers_japanese_synced() {
        let dir = tempdir().expect("tempdir");
        let storage = Arc::new(StorageManager::open(test_paths(dir.path())).expect("open storage"));

        let (base_url, hits) = spawn_mock_lrclib(|path| {
            if path.starts_with("/api/get?") {
                (404, r#"{"message":"Not Found"}"#.to_string())
            } else if path.starts_with("/api/search?") {
                // Return both a Romaji entry and an authentic Japanese Kanji/Kana synced entry.
                (
                    200,
                    r#"[
                        {
                            "id": 1001,
                            "trackName": "Yoru ni Kakeru",
                            "artistName": "YOASOBI",
                            "duration": 261.0,
                            "instrumental": false,
                            "syncedLyrics": "[00:12.00]Shizumu you ni tokete yuku you ni"
                        },
                        {
                            "id": 1002,
                            "trackName": "夜に駆ける",
                            "artistName": "YOASOBI",
                            "duration": 261.0,
                            "instrumental": false,
                            "syncedLyrics": "[00:12.00]沈むように溶けてゆくように\n[00:16.00]二人だけの空が広がる夜に"
                        }
                    ]"#
                    .to_string(),
                )
            } else {
                (404, "{}".to_string())
            }
        })
        .await;

        let net = NetClient::new(NetConfig {
            proxy: ProxyConfig::Direct,
            max_retries: 0,
            ..NetConfig::default()
        })
        .expect("net client");

        let provider = Arc::new(LrclibProvider::with_base_url(net, base_url));
        let service = LyricsService::with_providers(storage, vec![provider]);

        let query = LyricsQuery {
            track: TrackIdentity {
                title: "夜に駆ける - Remastered 2024".to_string(),
                artist: "YOASOBI".to_string(),
                album: Some("THE BOOK".to_string()),
                duration_ms: Some(261_200),
                source_app: "spotify".to_string(),
            },
            force_refresh: false,
            preferred_provider: None,
        };

        let cancel = CancellationToken::new();
        let doc = service
            .fetch_lyrics(&query, &cancel)
            .await
            .expect("waterfall should resolve Japanese synced lyrics");
        assert!(doc.is_synced);
        assert_eq!(doc.source_provider, LRCLIB_PROVIDER_ID);
        assert_eq!(doc.language_hint.as_deref(), Some("ja"));
        assert_eq!(doc.lines[0].text, "沈むように溶けてゆくように");

        let hits_after_first = hits.load(Ordering::SeqCst);
        assert!(hits_after_first >= 2);

        // Second lookup must hit L0b cache.db with zero additional HTTP calls.
        let cached_doc = service
            .fetch_lyrics(&query, &cancel)
            .await
            .expect("second lookup should hit cache");
        assert_eq!(cached_doc, doc);
        assert_eq!(hits.load(Ordering::SeqCst), hits_after_first);
    }

    #[tokio::test]
    async fn manual_import_takes_l0a_precedence_and_candidate_selection_works() {
        let dir = tempdir().expect("tempdir");
        let storage = Arc::new(StorageManager::open(test_paths(dir.path())).expect("open storage"));

        let (base_url, hits) = spawn_mock_lrclib(|path| {
            if path.starts_with("/api/search?") {
                (
                    200,
                    r#"[{
                        "id": 2025,
                        "trackName": "Lemon",
                        "artistName": "米津玄師",
                        "albumName": "STRAY SHEEP",
                        "duration": 255.0,
                        "instrumental": false,
                        "syncedLyrics": "[00:01.00]夢ならばどれほどよかったでしょう"
                    }]"#
                    .to_string(),
                )
            } else if path == "/api/get/2025" {
                (
                    200,
                    r#"{
                        "id": 2025,
                        "trackName": "Lemon",
                        "artistName": "米津玄師",
                        "albumName": "STRAY SHEEP",
                        "duration": 255.0,
                        "instrumental": false,
                        "syncedLyrics": "[00:01.00]夢ならばどれほどよかったでしょう"
                    }"#
                    .to_string(),
                )
            } else {
                (404, "{}".to_string())
            }
        })
        .await;

        let net = NetClient::new(NetConfig {
            proxy: ProxyConfig::Direct,
            max_retries: 0,
            ..NetConfig::default()
        })
        .expect("net client");

        let provider = Arc::new(LrclibProvider::with_base_url(net, base_url));
        let service = LyricsService::with_providers(storage, vec![provider]);
        let cancel = CancellationToken::new();

        // Manual keyword search + candidate selection.
        let candidates = service
            .search_manual(
                &ManualSearchQuery {
                    keyword: "Lemon".to_string(),
                    artist: Some("米津玄師".to_string()),
                },
                &cancel,
            )
            .await
            .expect("manual search");
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].candidate_id, "2025");

        let track = TrackIdentity {
            title: "Lemon".to_string(),
            artist: "米津玄師".to_string(),
            album: None,
            duration_ms: Some(255_000),
            source_app: "spotify".to_string(),
        };

        let selected = service
            .select_candidate(&track, LRCLIB_PROVIDER_ID, "2025", &cancel)
            .await
            .expect("select candidate");
        assert_eq!(selected.lines[0].text, "夢ならばどれほどよかったでしょう");

        // Now import manual LRC and verify L0a overrides remote without hitting HTTP.
        let hits_before_manual = hits.load(Ordering::SeqCst);
        let imported = service
            .import_manual_lrc(&track, "[00:05.00]カスタム手動歌詞")
            .expect("import manual lrc");
        assert_eq!(imported.source_provider, MANUAL_PROVIDER_ID);

        let fetched = service
            .fetch_lyrics(
                &LyricsQuery {
                    track,
                    force_refresh: true,
                    preferred_provider: None,
                },
                &cancel,
            )
            .await
            .expect("manual LRC should override");
        assert_eq!(fetched.source_provider, MANUAL_PROVIDER_ID);
        assert_eq!(fetched.lines[0].text, "カスタム手動歌詞");
        assert_eq!(hits.load(Ordering::SeqCst), hits_before_manual);
    }

    #[tokio::test]
    async fn lrclib_exact_plain_hit_continues_to_search_and_prefers_synced_candidate() {
        let dir = tempdir().expect("tempdir");
        let storage = Arc::new(StorageManager::open(test_paths(dir.path())).expect("open storage"));

        let (base_url, hits) = spawn_mock_lrclib(|path| {
            if path.starts_with("/api/get?") {
                // Exact album/duration hit only has plain lyrics (no timestamps).
                (
                    200,
                    r#"{
                        "id": 2601636,
                        "trackName": "盗作",
                        "artistName": "ヨルシカ",
                        "albumName": "盗作",
                        "duration": 239.0,
                        "instrumental": false,
                        "syncedLyrics": null,
                        "plainLyrics": "「音楽の切っ掛けは何だっけ。\n父の持つレコードだったかな。"
                    }"#
                    .to_string(),
                )
            } else if path.starts_with("/api/search?") {
                // Search returns both the plain album record and a synced single edition.
                (
                    200,
                    r#"[
                        {
                            "id": 2601636,
                            "trackName": "盗作",
                            "artistName": "ヨルシカ",
                            "albumName": "盗作",
                            "duration": 239.0,
                            "instrumental": false,
                            "syncedLyrics": null,
                            "plainLyrics": "「音楽の切っ掛けは何だっけ。"
                        },
                        {
                            "id": 26831414,
                            "trackName": "盗作",
                            "artistName": "ヨルシカ",
                            "albumName": "盗作 [Single]",
                            "duration": 239.1,
                            "instrumental": false,
                            "syncedLyrics": "[00:15.20]「音楽の切っ掛けは何だっけ。\n[00:19.80]父の持つレコードだったかな。"
                        }
                    ]"#
                    .to_string(),
                )
            } else {
                (404, "{}".to_string())
            }
        })
        .await;

        let net = NetClient::new(NetConfig {
            proxy: ProxyConfig::Direct,
            max_retries: 0,
            ..NetConfig::default()
        })
        .expect("net client");

        let provider = Arc::new(LrclibProvider::with_base_url(net, base_url));
        let service = LyricsService::with_providers(storage, vec![provider]);

        let query = LyricsQuery {
            track: TrackIdentity {
                title: "盗作".to_string(),
                artist: "ヨルシカ".to_string(),
                album: Some("盗作".to_string()),
                duration_ms: Some(239_000),
                source_app: "spotify".to_string(),
            },
            force_refresh: false,
            preferred_provider: None,
        };

        let cancel = CancellationToken::new();
        let doc = service
            .fetch_lyrics(&query, &cancel)
            .await
            .expect("should upgrade plain exact hit to synced search match");
        assert!(doc.is_synced);
        assert_eq!(doc.lines[0].start_ms, Some(15_200));
        assert_eq!(doc.lines[0].text, "「音楽の切っ掛けは何だっけ。");
        assert!(hits.load(Ordering::SeqCst) >= 2);
    }

    #[tokio::test]
    async fn lrclib_exact_plain_hit_falls_back_gracefully_when_no_synced_exists() {
        let dir = tempdir().expect("tempdir");
        let storage = Arc::new(StorageManager::open(test_paths(dir.path())).expect("open storage"));

        let (base_url, _hits) = spawn_mock_lrclib(|path| {
            if path.starts_with("/api/get?") {
                (
                    200,
                    r#"{
                        "id": 99001,
                        "trackName": "Rare Track",
                        "artistName": "Indie Artist",
                        "albumName": "EP",
                        "duration": 200.0,
                        "instrumental": false,
                        "syncedLyrics": null,
                        "plainLyrics": "First plain line\nSecond plain line"
                    }"#
                    .to_string(),
                )
            } else if path.starts_with("/api/search?") {
                (200, "[]".to_string())
            } else {
                (404, "{}".to_string())
            }
        })
        .await;

        let net = NetClient::new(NetConfig {
            proxy: ProxyConfig::Direct,
            max_retries: 0,
            ..NetConfig::default()
        })
        .expect("net client");

        let provider = Arc::new(LrclibProvider::with_base_url(net, base_url));
        let service = LyricsService::with_providers(storage, vec![provider]);

        let query = LyricsQuery {
            track: TrackIdentity {
                title: "Rare Track".to_string(),
                artist: "Indie Artist".to_string(),
                album: Some("EP".to_string()),
                duration_ms: Some(200_000),
                source_app: "spotify".to_string(),
            },
            force_refresh: false,
            preferred_provider: None,
        };

        let cancel = CancellationToken::new();
        let doc = service
            .fetch_lyrics(&query, &cancel)
            .await
            .expect("should keep plain exact hit when search has no synced candidates");
        assert!(!doc.is_synced);
        assert_eq!(doc.lines.len(), 2);
        assert_eq!(doc.lines[0].text, "First plain line");
    }

    #[test]
    fn manual_lyrics_preview_list_and_delete_roundtrip() {
        let dir = tempdir().expect("tempdir");
        let storage = Arc::new(StorageManager::open(test_paths(dir.path())).expect("open storage"));
        let service = LyricsService::with_providers(storage.clone(), Vec::new());

        let raw = "[ti:夜に駆ける]\n[ar:YOASOBI]\n[00:12.00]沈むように溶けてゆくように\n[00:16.50]二人だけの空が広がる夜に";
        let preview = service.preview_manual_lrc(raw).expect("preview lrc");
        assert!(preview.is_synced);
        assert_eq!(preview.line_count, 2);
        assert_eq!(preview.detected_title.as_deref(), Some("夜に駆ける"));
        assert_eq!(preview.detected_artist.as_deref(), Some("YOASOBI"));
        assert_eq!(preview.sample_lines.len(), 2);

        let track = TrackIdentity {
            title: "夜に駆ける".to_string(),
            artist: "YOASOBI".to_string(),
            album: None,
            duration_ms: None,
            source_app: "manual".to_string(),
        };
        let doc = service
            .import_manual_lrc(&track, raw)
            .expect("import manual lrc");

        let list = service.list_manual_lyrics().expect("list manual lyrics");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].track_fingerprint, doc.track_fingerprint);
        assert_eq!(list[0].title.as_deref(), Some("夜に駆ける"));
        assert_eq!(list[0].artist.as_deref(), Some("YOASOBI"));
        assert!(list[0].is_synced);
        assert_eq!(list[0].line_count, 2);

        // Blank title must be rejected cleanly.
        let bad_track = TrackIdentity {
            title: "   ".to_string(),
            artist: "YOASOBI".to_string(),
            album: None,
            duration_ms: None,
            source_app: "manual".to_string(),
        };
        assert_eq!(
            service
                .import_manual_lrc(&bad_track, raw)
                .expect_err("blank title must fail")
                .code,
            ErrorCode::InvalidConfig
        );

        // Deleting clears both manual_lyrics row and "manual" preferred_provider pinning.
        service
            .delete_manual_lyrics(&doc.track_fingerprint)
            .expect("delete manual lyrics");
        assert!(service
            .list_manual_lyrics()
            .expect("list after delete")
            .is_empty());
        let pref = storage
            .userdata()
            .get_track_preference(&doc.track_fingerprint)
            .expect("read pref");
        assert_eq!(pref.and_then(|p| p.preferred_provider), None);
    }

    #[tokio::test]
    async fn custom_http_providers_respect_priority_fallback_auth_and_search() {
        let dir = tempdir().expect("tempdir");
        let storage = Arc::new(StorageManager::open(test_paths(dir.path())).expect("open storage"));

        // Provider 1 (priority 0): returns 404 on match (should cleanly fall through to Provider 2).
        let (p1_url, p1_hits) =
            spawn_mock_lrclib(|_path| (404, r#"{"error":"miss"}"#.to_string())).await;

        // Provider 2 (priority 1): supports match, search, and candidate fetch with custom API key.
        let (p2_url, p2_hits) = spawn_mock_lrclib(|path| {
            if path.starts_with("/v1/match?") {
                (
                    200,
                    r#"{
                        "id": "custom-99",
                        "title": "夜に駆ける",
                        "artist": "YOASOBI",
                        "syncedLyrics": "[00:05.00]カスタムプロバイダー歌詞",
                        "languageHint": "ja"
                    }"#
                    .to_string(),
                )
            } else if path.starts_with("/v1/search?") {
                (
                    200,
                    r#"{"candidates":[{
                        "candidateId": "custom-99",
                        "title": "夜に駆ける",
                        "artist": "YOASOBI",
                        "durationMs": 261000,
                        "isSynced": true
                    }]}"#
                        .to_string(),
                )
            } else if path == "/v1/lyrics/custom-99" {
                (
                    200,
                    r#"{
                        "syncedLyrics": "[00:05.00]カスタム候補歌詞"
                    }"#
                    .to_string(),
                )
            } else {
                (404, "{}".to_string())
            }
        })
        .await;

        // Provider 3 (disabled): should NEVER be queried.
        let (p3_url, p3_hits) = spawn_mock_lrclib(|_path| (200, "{}".to_string())).await;

        let net = NetClient::new(NetConfig {
            proxy: ProxyConfig::Direct,
            max_retries: 0,
            ..NetConfig::default()
        })
        .expect("net");

        let configs = vec![
            LyricsProviderConfig {
                id: "p1-miss".to_string(),
                display_name: "Primary Miss".to_string(),
                kind: LyricsProviderKind::CustomHttp,
                enabled: true,
                priority: 0,
                base_url: Some(p1_url),
                auth_header_name: None,
                api_key: None,
                supports_search: false,
            },
            LyricsProviderConfig {
                id: "p2-hit".to_string(),
                display_name: "Secondary Hit".to_string(),
                kind: LyricsProviderKind::CustomHttp,
                enabled: true,
                priority: 1,
                base_url: Some(p2_url),
                auth_header_name: Some("X-API-Key".to_string()),
                api_key: Some("secret-123".to_string()),
                supports_search: true,
            },
            LyricsProviderConfig {
                id: "p3-disabled".to_string(),
                display_name: "Disabled".to_string(),
                kind: LyricsProviderKind::CustomHttp,
                enabled: false,
                priority: 2,
                base_url: Some(p3_url),
                auth_header_name: None,
                api_key: None,
                supports_search: true,
            },
        ];

        let providers = build_providers_from_configs(&configs, &net).expect("build providers");
        assert_eq!(providers.len(), 2);

        let service = LyricsService::with_providers(storage, providers);
        let cancel = CancellationToken::new();

        let track = TrackIdentity {
            title: "夜に駆ける".to_string(),
            artist: "YOASOBI".to_string(),
            album: None,
            duration_ms: Some(261_000),
            source_app: "spotify".to_string(),
        };

        let doc = service
            .fetch_lyrics(
                &LyricsQuery {
                    track: track.clone(),
                    force_refresh: false,
                    preferred_provider: None,
                },
                &cancel,
            )
            .await
            .expect("should fall through P1 404 to P2 hit");
        assert_eq!(doc.source_provider, "p2-hit");
        assert_eq!(doc.lines[0].text, "カスタムプロバイダー歌詞");
        assert_eq!(p1_hits.load(Ordering::SeqCst), 1);
        assert_eq!(p2_hits.load(Ordering::SeqCst), 1);
        assert_eq!(p3_hits.load(Ordering::SeqCst), 0);

        // Search + candidate fetch on P2.
        let cands = service
            .search_manual(
                &ManualSearchQuery {
                    keyword: "夜に駆ける".to_string(),
                    artist: None,
                },
                &cancel,
            )
            .await
            .expect("manual search");
        assert_eq!(cands.len(), 1);
        assert_eq!(cands[0].source_provider, "p2-hit");
        assert_eq!(cands[0].candidate_id, "custom-99");

        let chosen = service
            .select_candidate(&track, "p2-hit", "custom-99", &cancel)
            .await
            .expect("select custom candidate");
        assert_eq!(chosen.lines[0].text, "カスタム候補歌詞");
    }

    #[tokio::test]
    async fn custom_http_provider_rejects_malformed_json_with_detail() {
        let (bad_url, _) = spawn_mock_lrclib(|_path| (200, "not-valid-json{{".to_string())).await;
        let net = NetClient::new(NetConfig {
            proxy: ProxyConfig::Direct,
            max_retries: 0,
            ..NetConfig::default()
        })
        .expect("net");

        let provider = CustomHttpLyricProvider::from_config(
            &LyricsProviderConfig {
                id: "broken-source".to_string(),
                display_name: "Broken".to_string(),
                kind: LyricsProviderKind::CustomHttp,
                enabled: true,
                priority: 0,
                base_url: Some(bad_url),
                auth_header_name: None,
                api_key: None,
                supports_search: false,
            },
            net,
        )
        .expect("build provider");

        let cancel = CancellationToken::new();
        let err = provider
            .fetch_best(
                &LyricsQuery {
                    track: TrackIdentity {
                        title: "Test".to_string(),
                        artist: "Artist".to_string(),
                        album: None,
                        duration_ms: None,
                        source_app: "spotify".to_string(),
                    },
                    force_refresh: false,
                    preferred_provider: None,
                },
                "fp-test",
                &cancel,
            )
            .await
            .expect_err("malformed JSON must error");
        assert_eq!(err.code, ErrorCode::ProviderError);
        assert!(err.detail.is_some());
    }
}
