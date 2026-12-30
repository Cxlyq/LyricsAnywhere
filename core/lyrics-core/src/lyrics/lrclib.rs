//! LRCLIB (`https://lrclib.net`) L1 open-source synced lyrics provider.

use async_trait::async_trait;
use lyrics_types::{
    CoreError, CoreResult, ErrorCode, LyricDocument, LyricsQuery, LyricsSearchCandidate,
    ManualSearchQuery,
};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::lyrics::lrc_parser::parse_lyrics;
use crate::lyrics::normalizer::{clean_artist, clean_title, contains_japanese_kana};
use crate::lyrics::provider::LyricProvider;
use crate::net::NetClient;

/// Official public LRCLIB API base URL.
pub const DEFAULT_LRCLIB_BASE_URL: &str = "https://lrclib.net";
/// Canonical provider ID for LRCLIB.
pub const LRCLIB_PROVIDER_ID: &str = "lrclib";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrclibRecord {
    id: u64,
    #[serde(default)]
    track_name: String,
    #[serde(default)]
    artist_name: String,
    #[serde(default)]
    album_name: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    instrumental: bool,
    #[serde(default)]
    synced_lyrics: Option<String>,
    #[serde(default)]
    plain_lyrics: Option<String>,
}

/// Built-in L1 lyrics provider backed by the open-source LRCLIB API.
pub struct LrclibProvider {
    net: NetClient,
    base_url: String,
    priority: u32,
}

impl LrclibProvider {
    /// Creates an [`LrclibProvider`] targeting the official `https://lrclib.net` endpoint.
    pub fn new(net: NetClient) -> Self {
        Self::with_config(net, DEFAULT_LRCLIB_BASE_URL, 100)
    }

    /// Creates an [`LrclibProvider`] with a custom `base_url` (useful for self-hosted mirrors or tests).
    pub fn with_base_url(net: NetClient, base_url: impl Into<String>) -> Self {
        Self::with_config(net, base_url, 100)
    }

    /// Creates an [`LrclibProvider`] with a custom `base_url` and explicit waterfall `priority`.
    pub fn with_config(net: NetClient, base_url: impl Into<String>, priority: u32) -> Self {
        Self {
            net,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            priority,
        }
    }

    async fn try_exact_get(
        &self,
        title: &str,
        artist: &str,
        album: Option<&str>,
        duration_ms: Option<u64>,
        cancel: &CancellationToken,
    ) -> CoreResult<Option<LrclibRecord>> {
        // LRCLIB `/api/get` works best when track_name, artist_name, album_name, and duration are supplied.
        let (Some(album_name), Some(dur_ms)) =
            (album.filter(|a| !a.trim().is_empty()), duration_ms)
        else {
            return Ok(None);
        };

        let duration_secs = ((dur_ms as f64) / 1000.0).round() as u64;
        let url = build_url(
            &self.base_url,
            "/api/get",
            &[
                ("track_name", title),
                ("artist_name", artist),
                ("album_name", album_name),
                ("duration", &duration_secs.to_string()),
            ],
        )?;

        self.net
            .get_json_optional::<LrclibRecord>(&url, cancel)
            .await
    }

    async fn query_search_records(
        &self,
        params: &[(&str, &str)],
        cancel: &CancellationToken,
    ) -> CoreResult<Vec<LrclibRecord>> {
        let url = build_url(&self.base_url, "/api/search", params)?;
        self.net.get_json::<Vec<LrclibRecord>>(&url, cancel).await
    }
}

#[async_trait]
impl LyricProvider for LrclibProvider {
    fn id(&self) -> &str {
        LRCLIB_PROVIDER_ID
    }

    fn priority(&self) -> u32 {
        self.priority
    }

    async fn fetch_best(
        &self,
        query: &LyricsQuery,
        track_fingerprint: &str,
        cancel: &CancellationToken,
    ) -> CoreResult<Option<LyricDocument>> {
        let cleaned_title = clean_title(&query.track.title);
        let cleaned_artist = clean_artist(&query.track.artist);
        if cleaned_title.is_empty() {
            return Ok(None);
        }

        // Step 1: Try exact match via `/api/get` using raw metadata first.
        // Only short-circuit immediately when the exact hit actually provides synced LRC lines;
        // if it is plain-text-only, keep it as a fallback candidate and continue to `/api/search`
        // so synced editions of the same track (e.g. Single / Spotify / album variants) win.
        let mut exact_plain_fallback: Option<LrclibRecord> = None;
        if let Some(record) = self
            .try_exact_get(
                query.track.title.trim(),
                query.track.artist.trim(),
                query.track.album.as_deref(),
                query.track.duration_ms,
                cancel,
            )
            .await?
        {
            if !record.instrumental && has_non_empty(&record.synced_lyrics) {
                if let Some(doc) = record_to_document(&record, track_fingerprint)? {
                    if doc.is_synced {
                        return Ok(Some(doc));
                    }
                }
            }
            if !record.instrumental && has_any_lyrics(&record) {
                exact_plain_fallback = Some(record);
            }
        }

        // Step 2: Structured fuzzy search using cleaned title & artist.
        let search_result = if !cleaned_artist.is_empty() {
            self.query_search_records(
                &[
                    ("track_name", &cleaned_title),
                    ("artist_name", &cleaned_artist),
                ],
                cancel,
            )
            .await
        } else {
            Ok(Vec::new())
        };

        let mut candidates = match search_result {
            Ok(records) => records,
            Err(err) if err.code == ErrorCode::Cancelled => return Err(err),
            Err(err) => {
                if let Some(fallback) = exact_plain_fallback {
                    return record_to_document(&fallback, track_fingerprint);
                }
                return Err(err);
            }
        };

        // Step 3: Broad free-text `q` fallback when structured search yields no results.
        if candidates.is_empty() {
            let combined_q = if cleaned_artist.is_empty() {
                cleaned_title.clone()
            } else {
                format!("{cleaned_title} {cleaned_artist}")
            };
            match self
                .query_search_records(&[("q", &combined_q)], cancel)
                .await
            {
                Ok(records) => candidates = records,
                Err(err) if err.code == ErrorCode::Cancelled => return Err(err),
                Err(err) => {
                    if let Some(fallback) = exact_plain_fallback {
                        return record_to_document(&fallback, track_fingerprint);
                    }
                    return Err(err);
                }
            }
        }

        if let Some(fallback) = exact_plain_fallback {
            if !candidates.iter().any(|c| c.id == fallback.id) {
                candidates.push(fallback);
            }
        }

        let best = select_best_candidate(
            &candidates,
            &cleaned_title,
            &cleaned_artist,
            query.track.duration_ms,
        );

        match best {
            Some(record) => record_to_document(record, track_fingerprint),
            None => Ok(None),
        }
    }

    async fn search(
        &self,
        query: &ManualSearchQuery,
        cancel: &CancellationToken,
    ) -> CoreResult<Vec<LyricsSearchCandidate>> {
        let keyword = query.keyword.trim();
        if keyword.is_empty() {
            return Ok(Vec::new());
        }

        let records = match query
            .artist
            .as_deref()
            .map(str::trim)
            .filter(|a| !a.is_empty())
        {
            Some(artist) => {
                let mut res = self
                    .query_search_records(
                        &[("track_name", keyword), ("artist_name", artist)],
                        cancel,
                    )
                    .await?;
                if res.is_empty() {
                    let combined = format!("{keyword} {artist}");
                    res = self
                        .query_search_records(&[("q", &combined)], cancel)
                        .await?;
                }
                res
            }
            None => self.query_search_records(&[("q", keyword)], cancel).await?,
        };

        Ok(records
            .into_iter()
            .filter(|r| !r.instrumental && has_any_lyrics(r))
            .map(|r| LyricsSearchCandidate {
                candidate_id: r.id.to_string(),
                source_provider: LRCLIB_PROVIDER_ID.to_string(),
                title: r.track_name,
                artist: r.artist_name,
                album: r.album_name.filter(|a| !a.trim().is_empty()),
                duration_ms: r
                    .duration
                    .map(|secs| (secs.max(0.0) * 1000.0).round() as u64),
                is_synced: has_non_empty(&r.synced_lyrics),
            })
            .collect())
    }

    async fn fetch_by_candidate_id(
        &self,
        candidate_id: &str,
        track_fingerprint: &str,
        cancel: &CancellationToken,
    ) -> CoreResult<Option<LyricDocument>> {
        let trimmed = candidate_id.trim();
        if trimmed.is_empty() || !trimmed.chars().all(|c| c.is_ascii_digit()) {
            return Err(CoreError::new(
                ErrorCode::InvalidConfig,
                "LRCLIB candidate_id must be a numeric identifier",
            ));
        }

        let path = format!("/api/get/{trimmed}");
        let url = build_url(&self.base_url, &path, &[])?;
        let Some(record) = self
            .net
            .get_json_optional::<LrclibRecord>(&url, cancel)
            .await?
        else {
            return Ok(None);
        };
        record_to_document(&record, track_fingerprint)
    }
}

fn select_best_candidate<'a>(
    candidates: &'a [LrclibRecord],
    cleaned_title: &str,
    cleaned_artist: &str,
    target_duration_ms: Option<u64>,
) -> Option<&'a LrclibRecord> {
    let target_title_lower = cleaned_title.to_lowercase();
    let target_artist_lower = cleaned_artist.to_lowercase();

    candidates
        .iter()
        .filter(|r| !r.instrumental && has_any_lyrics(r))
        .max_by_key(|r| {
            score_candidate(
                r,
                &target_title_lower,
                &target_artist_lower,
                target_duration_ms,
            )
        })
}

fn score_candidate(
    record: &LrclibRecord,
    target_title_lower: &str,
    target_artist_lower: &str,
    target_duration_ms: Option<u64>,
) -> i64 {
    let mut score: i64 = 0;

    // Strongly prefer synced LRC over plain text.
    if has_non_empty(&record.synced_lyrics) {
        score += 1_000;
    } else if has_non_empty(&record.plain_lyrics) {
        score += 200;
    }

    // Duration proximity check (LRCLIB's strongest disambiguator across covers/TV sizes).
    if let (Some(target_ms), Some(cand_secs)) = (target_duration_ms, record.duration) {
        let cand_ms = (cand_secs.max(0.0) * 1000.0).round() as i64;
        let diff_ms = (cand_ms - i64::try_from(target_ms).unwrap_or(i64::MAX)).abs();
        if diff_ms <= 2_500 {
            score += 600;
        } else if diff_ms <= 5_000 {
            score += 300;
        } else if diff_ms <= 10_000 {
            score += 50;
        } else {
            score -= 400;
        }
    }

    let cand_title = clean_title(&record.track_name).to_lowercase();
    if cand_title == target_title_lower {
        score += 400;
    } else if cand_title.contains(target_title_lower) || target_title_lower.contains(&cand_title) {
        score += 150;
    }

    if !target_artist_lower.is_empty() {
        let cand_artist = clean_artist(&record.artist_name).to_lowercase();
        if cand_artist == target_artist_lower {
            score += 300;
        } else if cand_artist.contains(target_artist_lower)
            || target_artist_lower.contains(&cand_artist)
        {
            score += 120;
        }
    }

    // Prefer native Japanese Kanji/Kana lyrics over Romaji-only submissions on ties
    // so our Furigana/Romaji annotator gets authentic source script.
    let lyric_text = record
        .synced_lyrics
        .as_deref()
        .or(record.plain_lyrics.as_deref())
        .unwrap_or("");
    if contains_japanese_kana(lyric_text) {
        score += 180;
    }

    score
}

fn record_to_document(
    record: &LrclibRecord,
    track_fingerprint: &str,
) -> CoreResult<Option<LyricDocument>> {
    if record.instrumental {
        return Ok(None);
    }

    if let Some(synced) = record
        .synced_lyrics
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return parse_lyrics(synced, track_fingerprint, LRCLIB_PROVIDER_ID).map(Some);
    }

    if let Some(plain) = record
        .plain_lyrics
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return parse_lyrics(plain, track_fingerprint, LRCLIB_PROVIDER_ID).map(Some);
    }

    Ok(None)
}

fn has_any_lyrics(record: &LrclibRecord) -> bool {
    has_non_empty(&record.synced_lyrics) || has_non_empty(&record.plain_lyrics)
}

fn has_non_empty(opt: &Option<String>) -> bool {
    opt.as_deref().is_some_and(|s| !s.trim().is_empty())
}

fn build_url(base_url: &str, path: &str, params: &[(&str, &str)]) -> CoreResult<String> {
    let full = format!("{base_url}{path}");
    let mut url = Url::parse(&full).map_err(|err| {
        CoreError::new(ErrorCode::InvalidConfig, "Invalid LRCLIB endpoint URL")
            .with_detail(err.to_string())
    })?;
    if !params.is_empty() {
        let mut pairs = url.query_pairs_mut();
        for (k, v) in params {
            pairs.append_pair(k, v);
        }
    }
    Ok(url.to_string())
}
