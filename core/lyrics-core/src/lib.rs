//! LyricsAnywhere platform-agnostic core engine.
//!
//! Each domain responsibility is isolated into its own submodule and orchestrated
//! exclusively through [`facade::LyricsEngine`]. See `docs/core-contract.md` for
//! full module I/O contracts.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod assets;
pub mod facade;
pub mod ja_annotator;
pub mod llm;
pub mod lyrics;
pub mod media_sync;
pub mod net;
pub mod storage;
pub mod translator;

pub use assets::{
    manifest::required_free_ram_bytes, AssetManager, AssetManifestEntry, ASSET_ID_JA_IPADIC,
    ASSET_ID_JA_UNIDIC,
};
pub use facade::{AvailableRamProvider, CoreEventListener, LyricsEngine};
pub use ja_annotator::{
    JapaneseAnnotator, LLM_REFINED_ANNOTATOR_VERSION, OFFLINE_ANNOTATOR_VERSION,
};
pub use llm::{
    build_llm_provider, LlmCompletionRequest, LlmProvider, LyricExplainer, EXPLAINER_PROMPT_VERSION,
};
pub use lyrics::{LyricProvider, LyricsService};
pub use lyrics_types::{CoreConfig, CoreError, CoreEvent, CoreResult, CONTRACT_SCHEMA_VERSION};
pub use media_sync::{Clock, MediaSyncEngine, MockClock, SyncStepOutcome, SystemClock};
pub use net::NetClient;
pub use storage::{CacheStore, StorageManager, TrackPreference, UserDataStore};
pub use translator::{
    build_translator, refine_ateji_with_llm, LlmBatchTranslator, TranslationProvider,
    TranslationService,
};
