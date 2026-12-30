//! User-configured custom third-party HTTP lyrics provider (`docs/lyrics-provider-spec.md`).
//!
//! Adheres strictly to the open LyricsAnywhere Custom Lyrics HTTP Protocol v1:
//! - `GET {baseUrl}/v1/match?title=...&artist=...&album=...&durationMs=...`
//! - `GET {baseUrl}/v1/search?q=...&artist=...` (when `supports_search = true`)
//! - `GET {baseUrl}/v1/lyrics/{candidateId}` (when `supports_search = true`)

use async_trait::async_trait;
use lyrics_types::{
    CoreError, CoreResult, ErrorCode, LyricDocument, LyricsProviderConfig, LyricsQuery,
    LyricsSearchCandidate, ManualSearchQuery,
};
use reqwest::header::{HeaderName, HeaderValue};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::lyrics::lrc_parser::parse_lyrics;
use crate::lyrics::normalizer::{clean_artist, clean_title};
use crate::lyrics::provider::LyricProvider;
use crate::net::NetClient;

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum StringOrNumber {
    Str(String),
    Int(i64),
    Uint(u64),
}

impl StringOrNumber {
    fn into_string(self) -> String {
        match self {
            Self::Str(s) => s,
            Self::Int(n) => n.to_string(),
            Self::Uint(n) => n.to_string(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CustomLyricsResponse {
    #[serde(default)]
    instrumental: bool,
    #[serde(default, alias = "synced_lyrics")]
    synced_lyrics: Option<String>,
    #[serde(default, alias = "plain_lyrics")]
    plain_lyrics: Option<String>,
    #[serde(default, alias = "language_hint")]
    language_hint: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCustomCandidate {
    #[serde(alias = "id", alias = "candidate_id")]
    candidate_id: StringOrNumber,
    #[serde(default, alias = "trackName", alias = "track_name")]
    title: String,
    #[serde(default, alias = "artistName", alias = "artist_name")]
    artist: String,
    #[serde(default, alias = "albumName", alias = "album_name")]
    album: Option<String>,
    #[serde(default, alias = "duration_ms")]
    duration_ms: Option<u64>,
    #[serde(default, alias = "is_synced")]
    is_synced: bool,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawSearchEnvelope {
    Array(Vec<RawCustomCandidate>),
    Wrapped {
        #[serde(default)]
        candidates: Vec<RawCustomCandidate>,
    },
}

/// Pluggable third-party HTTP lyrics provider routed through [`NetClient`].
pub struct CustomHttpLyricProvider {
    id: String,
    priority: u32,
    base_url: String,
    auth_header_name: Option<HeaderName>,
    api_key: Option<String>,
    supports_search: bool,
    net: NetClient,
}

impl CustomHttpLyricProvider {
    /// Validates `config` and builds a [`CustomHttpLyricProvider`].
    pub fn from_config(config: &LyricsProviderConfig, net: NetClient) -> CoreResult<Self> {
        let id = config.id.trim().to_string();
        if id.is_empty() {
            return Err(CoreError::new(
                ErrorCode::InvalidConfig,
                "Custom lyrics provider id must not be empty",
            ));
        }

        let raw_base = config
            .base_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                CoreError::new(
                    ErrorCode::InvalidConfig,
                    format!("Custom lyrics provider '{id}' requires a non-empty baseUrl"),
                )
            })?;

        let parsed = Url::parse(raw_base).map_err(|err| {
            CoreError::new(
                ErrorCode::InvalidConfig,
                format!("Custom lyrics provider '{id}' has an invalid baseUrl"),
            )
            .with_detail(err.to_string())
        })?;
        if parsed.scheme() != "http" && parsed.scheme() != "https" {
            return Err(CoreError::new(
                ErrorCode::InvalidConfig,
                format!("Custom lyrics provider '{id}' baseUrl must use http:// or https://"),
            ));
        }

        let auth_header_name = match config
            .auth_header_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(name) => Some(HeaderName::from_bytes(name.as_bytes()).map_err(|err| {
                CoreError::new(
                    ErrorCode::InvalidConfig,
                    format!("Custom lyrics provider '{id}' has an invalid authHeaderName"),
                )
                .with_detail(err.to_string())
            })?),
            None => None,
        };

        let api_key = config
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        Ok(Self {
            id,
            priority: config.priority,
            base_url: raw_base.trim_end_matches('/').to_string(),
            auth_header_name,
            api_key,
            supports_search: config.supports_search,
            net,
        })
    }

    async fn get_optional_json<T: serde::de::DeserializeOwned>(
        &self,
        url: &str,
        cancel: &CancellationToken,
    ) -> CoreResult<Option<T>> {
        let auth_header = self.auth_header_name.clone();
        let api_key = self.api_key.clone();

        let resp = match self
            .net
            .execute_with_retry(cancel, |client| {
                let mut builder = client
                    .get(url)
                    .header(reqwest::header::ACCEPT, "application/json");
                if let Some(ref key) = api_key {
                    if let Some(ref header_name) = auth_header {
                        if let Ok(val) = HeaderValue::from_str(key) {
                            builder = builder.header(header_name, val);
                        }
                    } else {
                        builder = builder.bearer_auth(key);
                    }
                }
                builder
            })
            .await
        {
            Ok(resp) => resp,
            Err(err)
                if err.code == ErrorCode::ProviderError && err.message.contains("HTTP 404") =>
            {
                return Ok(None);
            }
            Err(err) => return Err(err),
        };

        let body = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                return Err(CoreError::new(
                    ErrorCode::Cancelled,
                    "Custom lyrics provider response read cancelled",
                ));
            }
            res = resp.text() => {
                res.map_err(|err| {
                    CoreError::retryable(
                        ErrorCode::NetworkError,
                        format!("Failed to read response from custom lyrics provider '{}'", self.id),
                    )
                    .with_detail(err.to_string())
                })?
            }
        };

        if body.trim().is_empty() {
            return Ok(None);
        }

        serde_json::from_str::<T>(&body).map(Some).map_err(|err| {
            CoreError::new(
                ErrorCode::ProviderError,
                format!(
                    "Custom lyrics provider '{}' returned non-standard JSON (see docs/lyrics-provider-spec.md)",
                    self.id
                ),
            )
            .with_detail(err.to_string())
        })
    }

    fn decode_document(
        &self,
        record: CustomLyricsResponse,
        track_fingerprint: &str,
    ) -> CoreResult<Option<LyricDocument>> {
        if record.instrumental {
            return Ok(None);
        }

        let raw = record
            .synced_lyrics
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                record
                    .plain_lyrics
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            });

        let Some(raw_text) = raw else {
            return Ok(None);
        };

        let mut doc = parse_lyrics(raw_text, track_fingerprint, &self.id)?;
        if let Some(hint) = record
            .language_hint
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            doc.language_hint = Some(hint.to_string());
        }
        Ok(Some(doc))
    }

    fn build_url(&self, path: &str, params: &[(&str, String)]) -> CoreResult<String> {
        let full = format!("{}{path}", self.base_url);
        let mut url = Url::parse(&full).map_err(|err| {
            CoreError::new(
                ErrorCode::InvalidConfig,
                format!(
                    "Invalid endpoint URL for custom lyrics provider '{}'",
                    self.id
                ),
            )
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
}

#[async_trait]
impl LyricProvider for CustomHttpLyricProvider {
    fn id(&self) -> &str {
        &self.id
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
        let title = clean_title(&query.track.title);
        if title.is_empty() {
            return Ok(None);
        }
        let artist = clean_artist(&query.track.artist);

        let mut params = vec![("title", title)];
        if !artist.is_empty() {
            params.push(("artist", artist));
        }
        if let Some(album) = query
            .track
            .album
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            params.push(("album", album.to_string()));
        }
        if let Some(duration_ms) = query.track.duration_ms {
            params.push(("durationMs", duration_ms.to_string()));
        }

        let url = self.build_url("/v1/match", &params)?;
        let Some(record) = self
            .get_optional_json::<CustomLyricsResponse>(&url, cancel)
            .await?
        else {
            return Ok(None);
        };

        self.decode_document(record, track_fingerprint)
    }

    async fn search(
        &self,
        query: &ManualSearchQuery,
        cancel: &CancellationToken,
    ) -> CoreResult<Vec<LyricsSearchCandidate>> {
        if !self.supports_search {
            return Ok(Vec::new());
        }
        let keyword = query.keyword.trim();
        if keyword.is_empty() {
            return Ok(Vec::new());
        }

        let mut params = vec![("q", keyword.to_string())];
        if let Some(artist) = query
            .artist
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            params.push(("artist", artist.to_string()));
        }

        let url = self.build_url("/v1/search", &params)?;
        let Some(envelope) = self
            .get_optional_json::<RawSearchEnvelope>(&url, cancel)
            .await?
        else {
            return Ok(Vec::new());
        };

        let raw_items = match envelope {
            RawSearchEnvelope::Array(items) => items,
            RawSearchEnvelope::Wrapped { candidates } => candidates,
        };

        Ok(raw_items
            .into_iter()
            .filter_map(|item| {
                let candidate_id = item.candidate_id.into_string();
                let candidate_id = candidate_id.trim().to_string();
                if candidate_id.is_empty() {
                    return None;
                }
                Some(LyricsSearchCandidate {
                    candidate_id,
                    source_provider: self.id.clone(),
                    title: item.title,
                    artist: item.artist,
                    album: item.album.filter(|a| !a.trim().is_empty()),
                    duration_ms: item.duration_ms,
                    is_synced: item.is_synced,
                })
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
        if trimmed.is_empty() {
            return Err(CoreError::new(
                ErrorCode::InvalidConfig,
                format!(
                    "Custom lyrics provider '{}' requires a non-empty candidate_id",
                    self.id
                ),
            ));
        }

        let mut url = Url::parse(&self.base_url).map_err(|err| {
            CoreError::new(
                ErrorCode::InvalidConfig,
                format!("Invalid baseUrl for custom lyrics provider '{}'", self.id),
            )
            .with_detail(err.to_string())
        })?;
        {
            let mut segments = url.path_segments_mut().map_err(|_| {
                CoreError::new(
                    ErrorCode::InvalidConfig,
                    format!(
                        "Custom lyrics provider '{}' baseUrl cannot be a base",
                        self.id
                    ),
                )
            })?;
            segments.pop_if_empty();
            segments.push("v1");
            segments.push("lyrics");
            segments.push(trimmed);
        }

        let Some(record) = self
            .get_optional_json::<CustomLyricsResponse>(url.as_str(), cancel)
            .await?
        else {
            return Ok(None);
        };

        self.decode_document(record, track_fingerprint)
    }
}
