//! Pluggable remote lyrics provider trait for L1/L2 waterfall resolution.

use async_trait::async_trait;
use lyrics_types::{
    CoreResult, LyricDocument, LyricsQuery, LyricsSearchCandidate, ManualSearchQuery,
};
use tokio_util::sync::CancellationToken;

/// Extensible interface implemented by each remote lyrics provider (e.g. LRCLIB or user plugins).
#[async_trait]
pub trait LyricProvider: Send + Sync {
    /// Stable unique provider identifier (e.g. `"lrclib"`).
    fn id(&self) -> &str;

    /// Dispatch priority in the waterfall (lower values are queried first).
    fn priority(&self) -> u32;

    /// Attempts to fetch the best matching lyrics document for `query`.
    ///
    /// Returns `Ok(None)` when the provider has no match for this track.
    async fn fetch_best(
        &self,
        query: &LyricsQuery,
        track_fingerprint: &str,
        cancel: &CancellationToken,
    ) -> CoreResult<Option<LyricDocument>>;

    /// Performs a manual free-text search returning selectable candidates.
    async fn search(
        &self,
        query: &ManualSearchQuery,
        cancel: &CancellationToken,
    ) -> CoreResult<Vec<LyricsSearchCandidate>>;

    /// Fetches a specific candidate previously returned by [`Self::search`].
    async fn fetch_by_candidate_id(
        &self,
        candidate_id: &str,
        track_fingerprint: &str,
        cancel: &CancellationToken,
    ) -> CoreResult<Option<LyricDocument>>;
}
