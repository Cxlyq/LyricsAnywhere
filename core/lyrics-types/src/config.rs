//! Configuration, storage path injection, and network proxy contracts.

use serde::{Deserialize, Serialize};

use crate::ai::{LlmProfile, TranslatorConfig};
use crate::ja::RomajiStyle;
use crate::lyrics::LyricsProviderConfig;
use crate::CONTRACT_SCHEMA_VERSION;

/// Platform-injected directories adhering to OS storage guidelines.
///
/// Rust Core never guesses OS directories on its own; platform shells (Tauri / Android)
/// inject these paths at startup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoragePaths {
    /// Volatile cache directory (e.g. Android `context.cacheDir`, Linux `$XDG_CACHE_HOME`).
    /// Holds `cache.db` and temporary download `.part` files.
    pub cache_dir: String,
    /// Persistent user data directory (e.g. Android `context.filesDir`, Linux `$XDG_DATA_HOME`).
    /// Holds `userdata.db` (manual `.lrc`, per-track offsets, preferences).
    pub data_dir: String,
    /// Large manageable assets directory (e.g. Android `context.noBackupFilesDir/assets`).
    /// Holds downloadable dictionaries and models managed via the Asset Manager.
    pub assets_dir: String,
}

/// Storage usage breakdown reported to the frontend settings screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageStats {
    /// Total disk bytes used inside `cache_dir`.
    pub cache_bytes: u64,
    /// Total disk bytes used inside `data_dir`.
    pub userdata_bytes: u64,
    /// Total disk bytes used inside `assets_dir`.
    pub assets_bytes: u64,
}

/// Granular scope for in-app cache clearing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CacheScope {
    /// Clear all disposable caches inside `cache.db` and temporary files.
    All,
    /// Clear cached remote lyrics only.
    Lyrics,
    /// Clear cached Japanese furigana/romaji annotations only.
    Annotations,
    /// Clear cached translations only.
    Translations,
    /// Clear cached LLM line explanations only.
    Explanations,
}

/// Supported proxy transport protocols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyScheme {
    /// HTTP proxy.
    Http,
    /// HTTPS proxy.
    Https,
    /// SOCKS5 proxy (remote DNS resolution via `socks5h` when applicable).
    Socks5,
}

/// Proxy configuration applied uniformly across all network providers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum ProxyConfig {
    /// Connect directly without any proxy.
    Direct,
    /// Respect OS / environment system proxy settings.
    #[default]
    System,
    /// Connect through a custom user-specified proxy server.
    #[serde(rename_all = "camelCase")]
    Custom {
        /// Proxy protocol scheme.
        scheme: ProxyScheme,
        /// Hostname or IP address.
        host: String,
        /// Port number.
        port: u16,
        /// Optional proxy authentication username.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        username: Option<String>,
        /// Optional proxy authentication password.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        password: Option<String>,
    },
}

/// Network transport settings shared by all outbound HTTP calls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetConfig {
    /// Active proxy mode.
    #[serde(default)]
    pub proxy: ProxyConfig,
    /// TCP/TLS connect timeout in milliseconds.
    #[serde(default = "default_connect_timeout_ms")]
    pub connect_timeout_ms: u64,
    /// Per-request timeout in milliseconds.
    #[serde(default = "default_request_timeout_ms")]
    pub request_timeout_ms: u64,
    /// Maximum automatic retry attempts for retryable network errors.
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    /// Descriptive User-Agent string (required by providers like LRCLIB).
    #[serde(default = "default_user_agent")]
    pub user_agent: String,
}

impl Default for NetConfig {
    fn default() -> Self {
        Self {
            proxy: ProxyConfig::System,
            connect_timeout_ms: default_connect_timeout_ms(),
            request_timeout_ms: default_request_timeout_ms(),
            max_retries: default_max_retries(),
            user_agent: default_user_agent(),
        }
    }
}

/// Japanese annotator runtime behavior preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotatorConfig {
    /// Preferred Romanization standard.
    #[serde(default)]
    pub romaji_style: RomajiStyle,
    /// Automatically load an installed dictionary on cache miss when a Japanese track is detected.
    #[serde(default = "default_true")]
    pub auto_load_on_japanese_track: bool,
    /// Allow LLM batch translation responses to override Ateji (当て字) readings.
    #[serde(default = "default_true")]
    pub enable_llm_refinement: bool,
    /// Optional preferred installed dictionary asset ID (e.g. `"ja-ipadic-v1"`).
    /// When `None`, the engine prefers the most lightweight installed Japanese dictionary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_dictionary_id: Option<String>,
    /// Seconds of inactivity after the last Japanese annotation before automatically unloading
    /// the dictionary from RAM (`0` disables idle auto-unload). Defaults to `300` (5 minutes).
    #[serde(default = "default_idle_unload_secs")]
    pub idle_unload_secs: u64,
}

impl Default for AnnotatorConfig {
    fn default() -> Self {
        Self {
            romaji_style: RomajiStyle::Hepburn,
            auto_load_on_japanese_track: true,
            enable_llm_refinement: true,
            preferred_dictionary_id: None,
            idle_unload_secs: default_idle_unload_secs(),
        }
    }
}

/// Top-level runtime configuration injected into `LyricsEngine`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreConfig {
    /// Contract schema version for forward-compatible evolution.
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    /// Platform-injected directories.
    pub storage: StoragePaths,
    /// Global network & proxy configuration.
    #[serde(default)]
    pub network: NetConfig,
    /// Japanese annotator settings.
    #[serde(default)]
    pub annotator: AnnotatorConfig,
    /// Target language code for translations and explanations (e.g. `"zh-CN"`).
    #[serde(default = "default_target_lang")]
    pub target_lang: String,
    /// Optional active translation provider configuration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_translator: Option<TranslatorConfig>,
    /// Configured LLM profiles (secrets injected in-memory from OS secure storage).
    #[serde(default)]
    pub llm_profiles: Vec<LlmProfile>,
    /// ID of the default LLM profile used for explanations / LLM batch translation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_llm_profile_id: Option<String>,
    /// Ordered list of enabled/disabled remote lyrics providers (built-in LRCLIB + custom HTTP).
    #[serde(default = "default_lyrics_providers")]
    pub lyrics_providers: Vec<LyricsProviderConfig>,
}

/// Returns the default remote lyrics provider list containing only built-in LRCLIB.
pub fn default_lyrics_providers() -> Vec<LyricsProviderConfig> {
    vec![LyricsProviderConfig::default_lrclib()]
}

fn default_schema_version() -> u32 {
    CONTRACT_SCHEMA_VERSION
}

fn default_connect_timeout_ms() -> u64 {
    10_000
}

fn default_request_timeout_ms() -> u64 {
    30_000
}

fn default_max_retries() -> u32 {
    2
}

fn default_user_agent() -> String {
    format!("LyricsAnywhere/{}", env!("CARGO_PKG_VERSION"))
}

fn default_target_lang() -> String {
    "zh-CN".to_string()
}

fn default_true() -> bool {
    true
}

fn default_idle_unload_secs() -> u64 {
    300
}
