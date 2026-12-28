//! Pluggable whole-song batch translation provider trait.

use async_trait::async_trait;
use lyrics_types::{CoreResult, TranslateRequest, TranslationResult};
use tokio_util::sync::CancellationToken;

/// Unified interface implemented by both LLM batch translators and traditional MT APIs.
#[async_trait]
pub trait TranslationProvider: Send + Sync {
    /// Stable provider identifier used for `cache.db` keying (e.g. `"llm-batch:gemini-flash"`, `"azure"`).
    fn id(&self) -> &str;

    /// Translates an entire song's indexed lines in one contextual batch.
    ///
    /// When `include_ruby_refinement` is `true` (driven by `CoreConfig.annotator.enable_llm_refinement`),
    /// LLM-backed translators may also return Japanese Ateji `ruby_overrides` in the same call.
    async fn translate_batch(
        &self,
        req: &TranslateRequest,
        include_ruby_refinement: bool,
        cancel: &CancellationToken,
    ) -> CoreResult<TranslationResult>;
}
