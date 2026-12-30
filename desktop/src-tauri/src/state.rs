//! Shared desktop shell state, hydration snapshot cache, and masked config views.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use lyrics_core::LyricsEngine;
use lyrics_types::{
    AnnotationResult, AnnotatorConfig, CoreError, CoreResult, ErrorCode, LlmKind, LyricDocument,
    LyricsProviderKind, NetConfig, SyncSnapshot, TrackIdentity, TranslationResult,
    TranslatorConfig, CONTRACT_SCHEMA_VERSION,
};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::platform::{current_capabilities, DesktopCapabilities};

/// Filename inside `data_dir` holding optional user-authored overlay CSS overrides.
pub const CUSTOM_OVERLAY_CSS_FILE: &str = "custom-overlay.css";
/// Safety cap on `custom-overlay.css` size (512 KiB) to prevent accidental memory bloat.
pub const MAX_CUSTOM_OVERLAY_CSS_BYTES: u64 = 512 * 1024;

/// Floating overlay window runtime visibility and click-through state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayWindowState {
    /// Whether the floating overlay is currently shown.
    pub visible: bool,
    /// Whether pointer click-through locking is active.
    pub locked: bool,
    /// Whether the overlay stays above regular windows.
    pub always_on_top: bool,
}

impl Default for OverlayWindowState {
    fn default() -> Self {
        Self {
            visible: true,
            locked: false,
            always_on_top: true,
        }
    }
}

/// Persisted desktop UI appearance and behavior settings (stored in `data_dir/ui-settings.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopUiSettings {
    /// Display Japanese Kanji Furigana above lyrics.
    pub show_furigana: bool,
    /// Display Romanized Japanese pronunciation.
    pub show_romaji: bool,
    /// Display bilingual translation line.
    pub show_translation: bool,
    /// Overlay layout mode (`"singleLine"` or `"doubleLine"`).
    pub layout_mode: String,
    /// CSS font-family stack for lyrics rendering.
    pub font_family: String,
    /// Base font size in pixels for the active lyric line.
    pub font_size_px: u32,
    /// Furigana scale multiplier relative to `font_size_px`.
    pub furigana_scale: f32,
    /// CSS color for the active lyric line.
    pub active_text_color: String,
    /// CSS color for the inactive/preview lyric line.
    pub inactive_text_color: String,
    /// CSS color for text stroke outline.
    pub stroke_color: String,
    /// Text stroke width in pixels.
    pub stroke_width_px: f32,
    /// Translucent overlay card backdrop opacity (`0.0..=1.0`).
    pub background_opacity: f32,
    /// Hide the overlay automatically when playback is paused or stopped.
    pub auto_hide_when_paused: bool,
    /// Global shortcut string used to lock/unlock click-through mode.
    pub unlock_hotkey: String,
    /// Action when clicking the main window close button (`"hideToTray"` or `"quit"`).
    #[serde(default = "default_close_behavior")]
    pub close_behavior: String,
    /// Preferred UI language (`"system"`, `"zh-CN"`, `"ja"`, or `"en"`).
    #[serde(default = "default_ui_locale")]
    pub ui_locale: String,
    /// Preferred color theme (`"system"`, `"light"`, or `"dark"`).
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    /// Preferred accent palette (`"indigo"`, `"sky"`, `"emerald"`, `"teal"`, `"rose"`, `"amber"`, or `"graphite"`).
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    /// Whether the main window navigation sidebar is collapsed to icon-rail mode.
    #[serde(default)]
    pub sidebar_collapsed: bool,
    /// Media session source app identifiers to ignore.
    #[serde(default)]
    pub ignored_media_apps: Vec<String>,
}

fn default_close_behavior() -> String {
    "hideToTray".to_string()
}

fn default_ui_locale() -> String {
    "system".to_string()
}

fn default_theme_mode() -> String {
    "system".to_string()
}

fn default_accent_color() -> String {
    "indigo".to_string()
}

impl Default for DesktopUiSettings {
    fn default() -> Self {
        Self {
            show_furigana: true,
            show_romaji: true,
            show_translation: true,
            layout_mode: "doubleLine".to_string(),
            font_family: "\"Noto Sans JP\", \"Yu Gothic UI\", \"Meiryo\", system-ui, sans-serif"
                .to_string(),
            font_size_px: 28,
            furigana_scale: 0.48,
            active_text_color: "#ffffff".to_string(),
            inactive_text_color: "rgba(255, 255, 255, 0.65)".to_string(),
            stroke_color: "rgba(10, 14, 24, 0.92)".to_string(),
            stroke_width_px: 2.0,
            background_opacity: 0.42,
            auto_hide_when_paused: false,
            unlock_hotkey: "Ctrl+Alt+L".to_string(),
            close_behavior: default_close_behavior(),
            ui_locale: default_ui_locale(),
            theme_mode: default_theme_mode(),
            accent_color: default_accent_color(),
            sidebar_collapsed: false,
            ignored_media_apps: Vec::new(),
        }
    }
}

/// Masked view of an [`lyrics_types::LlmProfile`] safe to return to WebViews.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmProfileView {
    /// Profile identifier.
    pub id: String,
    /// Human-readable profile name.
    pub display_name: String,
    /// Wire protocol kind.
    pub kind: LlmKind,
    /// Endpoint base URL.
    pub base_url: String,
    /// Model name.
    pub model: String,
    /// Sampling temperature.
    pub temperature: f32,
    /// Optional output token cap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    /// Whether an API key is configured.
    pub has_api_key: bool,
    /// Masked key hint (never plaintext).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_masked: Option<String>,
}

/// Masked view of [`TranslatorConfig`] safe to return to WebViews.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "provider", rename_all = "camelCase")]
pub enum TranslatorView {
    /// Whole-song contextual LLM batch translator.
    #[serde(rename_all = "camelCase")]
    LlmBatch {
        /// Referenced LLM profile ID.
        llm_profile_id: String,
        /// Whether Ateji refinement is requested alongside translation.
        include_ruby_refinement: bool,
    },
    /// Microsoft Azure Translator.
    #[serde(rename_all = "camelCase")]
    Azure {
        /// Azure region.
        region: String,
        /// Optional custom endpoint.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        endpoint: Option<String>,
        /// Whether an API key is stored.
        has_api_key: bool,
    },
    /// Google Cloud Translation.
    #[serde(rename_all = "camelCase")]
    Google {
        /// Whether an API key is stored.
        has_api_key: bool,
    },
    /// DeepL API.
    #[serde(rename_all = "camelCase")]
    DeepL {
        /// Optional custom endpoint.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        endpoint: Option<String>,
        /// Whether an API key is stored.
        has_api_key: bool,
    },
    /// Custom HTTP translator endpoint.
    #[serde(rename_all = "camelCase")]
    CustomHttp {
        /// Provider identifier.
        provider_id: String,
        /// Target HTTP URL.
        endpoint: String,
        /// Whether an API key is stored.
        has_api_key: bool,
    },
}

/// Masked view of a [`lyrics_types::LyricsProviderConfig`] safe to return to WebViews.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsProviderView {
    /// Stable provider identifier.
    pub id: String,
    /// Display name.
    pub display_name: String,
    /// Built-in LRCLIB or custom HTTP provider.
    pub kind: LyricsProviderKind,
    /// Whether this provider is active in the waterfall.
    pub enabled: bool,
    /// Waterfall priority (lower runs first).
    pub priority: u32,
    /// Base URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// Optional custom auth header name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_header_name: Option<String>,
    /// Whether an API key is configured.
    pub has_api_key: bool,
    /// Masked API key hint (never plaintext).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_masked: Option<String>,
    /// Whether `/v1/search` and `/v1/lyrics/{candidateId}` are supported.
    pub supports_search: bool,
}

/// Sanitized settings view returned to the Settings UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreSettingsView {
    /// Active network & proxy configuration.
    pub network: NetConfig,
    /// Active Japanese annotator preferences.
    pub annotator: AnnotatorConfig,
    /// Target translation/explanation language code.
    pub target_lang: String,
    /// Optional default LLM profile ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_llm_profile_id: Option<String>,
    /// Masked LLM profile metadata list.
    pub llm_profiles: Vec<LlmProfileView>,
    /// Optional masked active translator view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_translator: Option<TranslatorView>,
    /// Ordered remote lyrics providers with API keys masked.
    #[serde(default)]
    pub lyrics_providers: Vec<LyricsProviderView>,
}

/// Complete bootstrap snapshot returned when any desktop window mounts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopBootstrapState {
    /// Frozen core contract schema version.
    pub schema_version: u32,
    /// Host OS capability flags.
    pub capabilities: DesktopCapabilities,
    /// Current overlay window state.
    pub overlay: OverlayWindowState,
    /// Current UI appearance settings.
    pub ui_settings: DesktopUiSettings,
    /// Optional user-authored CSS loaded from `data_dir/custom-overlay.css`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_overlay_css: Option<String>,
    /// Currently active track fingerprint, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_track_fingerprint: Option<String>,
    /// Currently active track metadata, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_track: Option<TrackIdentity>,
    /// Active lyrics document, if resolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lyrics: Option<LyricDocument>,
    /// Active Japanese annotation result, if resolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotation: Option<AnnotationResult>,
    /// Active translation result, if resolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<TranslationResult>,
    /// Latest timeline synchronization snapshot, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_snapshot: Option<SyncSnapshot>,
}

/// Desktop-shell push event emitted on the `desktop-event` Tauri channel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", content = "payload", rename_all = "camelCase")]
pub enum DesktopEvent {
    /// Overlay visibility or click-through lock changed.
    OverlayStateChanged(OverlayWindowState),
    /// Cross-window UI settings updated.
    UiSettingsChanged(Box<DesktopUiSettings>),
    /// User-authored `data_dir/custom-overlay.css` was created, modified, or removed.
    CustomOverlayCssChanged(Option<String>),
}

/// In-memory cache of the latest playback/lyrics state for instant window hydration.
#[derive(Debug, Default, Clone)]
pub struct HydrationCache {
    /// Active track fingerprint.
    pub active_track_fingerprint: Option<String>,
    /// Active track metadata.
    pub active_track: Option<TrackIdentity>,
    /// Active lyric document.
    pub lyrics: Option<LyricDocument>,
    /// Active annotation result.
    pub annotation: Option<AnnotationResult>,
    /// Active translation result.
    pub translation: Option<TranslationResult>,
    /// Latest emitted sync snapshot.
    pub sync_snapshot: Option<SyncSnapshot>,
}

/// Top-level Tauri managed application state.
pub struct AppState {
    /// Shared platform-agnostic Rust core engine.
    pub engine: Arc<LyricsEngine>,
    /// Latest playback/lyrics state for window hydration.
    pub hydration: Arc<RwLock<HydrationCache>>,
    /// Persisted UI settings.
    pub ui_settings: RwLock<DesktopUiSettings>,
    /// Overlay window state.
    pub overlay_state: RwLock<OverlayWindowState>,
    /// Active single-line LLM explanation cancellation tokens keyed by `request_id`.
    pub explain_cancels: Mutex<HashMap<String, CancellationToken>>,
    /// Protected user data directory (`data_dir`).
    data_dir: PathBuf,
    /// Path to `data_dir/ui-settings.json`.
    ui_settings_path: PathBuf,
}

const INSTALLER_LOCALE_FILE: &str = "installer-locale.txt";

impl AppState {
    /// Creates a new [`AppState`], loads persisted `ui-settings.json` if present,
    /// and applies any one-shot locale handoff written by the Windows NSIS installer.
    pub fn new(
        engine: Arc<LyricsEngine>,
        hydration: Arc<RwLock<HydrationCache>>,
        data_dir: &Path,
    ) -> Self {
        let ui_settings_path = data_dir.join("ui-settings.json");
        let ui_settings = load_initial_ui_settings(data_dir, &ui_settings_path);
        Self {
            engine,
            hydration,
            ui_settings: RwLock::new(ui_settings),
            overlay_state: RwLock::new(OverlayWindowState::default()),
            explain_cancels: Mutex::new(HashMap::new()),
            data_dir: data_dir.to_path_buf(),
            ui_settings_path,
        }
    }

    /// Returns the protected `data_dir` path for persisting non-secret configuration.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Returns the path to the optional user-authored `data_dir/custom-overlay.css` file.
    pub fn custom_overlay_css_path(&self) -> PathBuf {
        self.data_dir.join(CUSTOM_OVERLAY_CSS_FILE)
    }

    /// Reads optional user-authored overlay CSS from `data_dir/custom-overlay.css`.
    pub fn load_custom_overlay_css(&self) -> Option<String> {
        read_custom_overlay_css(&self.custom_overlay_css_path())
    }

    /// Builds a complete [`DesktopBootstrapState`] snapshot for window initialization.
    pub fn bootstrap_state(&self) -> CoreResult<DesktopBootstrapState> {
        let cache = self
            .hydration
            .read()
            .map_err(|_| CoreError::new(ErrorCode::InternalError, "Hydration lock poisoned"))?;
        let ui_settings = self
            .ui_settings
            .read()
            .map_err(|_| CoreError::new(ErrorCode::InternalError, "UI settings lock poisoned"))?
            .clone();
        let overlay = self
            .overlay_state
            .read()
            .map_err(|_| CoreError::new(ErrorCode::InternalError, "Overlay state lock poisoned"))?
            .clone();
        let custom_overlay_css = self.load_custom_overlay_css();

        Ok(DesktopBootstrapState {
            schema_version: CONTRACT_SCHEMA_VERSION,
            capabilities: current_capabilities(),
            overlay,
            ui_settings,
            custom_overlay_css,
            active_track_fingerprint: cache.active_track_fingerprint.clone(),
            active_track: cache.active_track.clone(),
            lyrics: cache.lyrics.clone(),
            annotation: cache.annotation.clone(),
            translation: cache.translation.clone(),
            sync_snapshot: cache.sync_snapshot.clone(),
        })
    }

    /// Persists updated [`DesktopUiSettings`] into `data_dir/ui-settings.json`.
    pub fn save_ui_settings(&self, settings: DesktopUiSettings) -> CoreResult<()> {
        write_ui_settings_file(&self.ui_settings_path, &settings)?;

        let mut guard = self
            .ui_settings
            .write()
            .map_err(|_| CoreError::new(ErrorCode::InternalError, "UI settings lock poisoned"))?;
        *guard = settings;
        Ok(())
    }

    /// Returns a sanitized [`CoreSettingsView`] with all API keys masked.
    pub fn core_settings_view(&self) -> CoreResult<CoreSettingsView> {
        let cfg = self.engine.config()?;
        let llm_profiles = cfg
            .llm_profiles
            .iter()
            .map(|profile| LlmProfileView {
                id: profile.id.clone(),
                display_name: profile.display_name.clone(),
                kind: profile.kind,
                base_url: profile.base_url.clone(),
                model: profile.model.clone(),
                temperature: profile.temperature,
                max_tokens: profile.max_tokens,
                has_api_key: !profile.api_key.trim().is_empty(),
                api_key_masked: mask_secret(&profile.api_key),
            })
            .collect();

        let active_translator = cfg.active_translator.as_ref().map(|t| match t {
            TranslatorConfig::LlmBatch {
                llm_profile_id,
                include_ruby_refinement,
            } => TranslatorView::LlmBatch {
                llm_profile_id: llm_profile_id.clone(),
                include_ruby_refinement: *include_ruby_refinement,
            },
            TranslatorConfig::Azure {
                api_key,
                region,
                endpoint,
            } => TranslatorView::Azure {
                region: region.clone(),
                endpoint: endpoint.clone(),
                has_api_key: !api_key.trim().is_empty(),
            },
            TranslatorConfig::Google { api_key } => TranslatorView::Google {
                has_api_key: !api_key.trim().is_empty(),
            },
            TranslatorConfig::DeepL { api_key, endpoint } => TranslatorView::DeepL {
                endpoint: endpoint.clone(),
                has_api_key: !api_key.trim().is_empty(),
            },
            TranslatorConfig::CustomHttp {
                provider_id,
                endpoint,
                api_key,
            } => TranslatorView::CustomHttp {
                provider_id: provider_id.clone(),
                endpoint: endpoint.clone(),
                has_api_key: api_key
                    .as_deref()
                    .map(|k| !k.trim().is_empty())
                    .unwrap_or(false),
            },
        });

        let lyrics_providers = cfg
            .lyrics_providers
            .iter()
            .map(|p| {
                let raw_key = p.api_key.as_deref().unwrap_or_default();
                LyricsProviderView {
                    id: p.id.clone(),
                    display_name: p.display_name.clone(),
                    kind: p.kind,
                    enabled: p.enabled,
                    priority: p.priority,
                    base_url: p.base_url.clone(),
                    auth_header_name: p.auth_header_name.clone(),
                    has_api_key: !raw_key.trim().is_empty(),
                    api_key_masked: mask_secret(raw_key),
                    supports_search: p.supports_search,
                }
            })
            .collect();

        Ok(CoreSettingsView {
            network: cfg.network,
            annotator: cfg.annotator,
            target_lang: cfg.target_lang,
            default_llm_profile_id: cfg.default_llm_profile_id,
            llm_profiles,
            active_translator,
            lyrics_providers,
        })
    }
}

fn load_ui_settings(path: &Path) -> DesktopUiSettings {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<DesktopUiSettings>(&raw).ok())
        .unwrap_or_default()
}

fn write_ui_settings_file(path: &Path, settings: &DesktopUiSettings) -> CoreResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            CoreError::new(
                ErrorCode::StorageError,
                format!("Failed to create UI settings directory: {err}"),
            )
        })?;
    }
    let serialized = serde_json::to_string_pretty(settings).map_err(|err| {
        CoreError::new(
            ErrorCode::InternalError,
            format!("Failed to serialize UI settings: {err}"),
        )
    })?;
    fs::write(path, serialized).map_err(|err| {
        CoreError::new(
            ErrorCode::StorageError,
            format!("Failed to write UI settings file: {err}"),
        )
    })
}

fn consume_installer_locale(path: &Path) -> Option<String> {
    if !path.is_file() {
        return None;
    }
    let raw = fs::read_to_string(path).ok();
    let _ = fs::remove_file(path);

    let normalized = raw?
        .trim()
        .trim_start_matches('\u{feff}')
        .to_ascii_lowercase();
    match normalized.as_str() {
        "en" => Some("en".to_string()),
        "zh-cn" | "zh" => Some("zh-CN".to_string()),
        "ja" => Some("ja".to_string()),
        _ => None,
    }
}

fn load_initial_ui_settings(data_dir: &Path, ui_settings_path: &Path) -> DesktopUiSettings {
    let mut settings = load_ui_settings(ui_settings_path);
    let installer_locale_path = data_dir.join(INSTALLER_LOCALE_FILE);
    if let Some(locale) = consume_installer_locale(&installer_locale_path) {
        settings.ui_locale = locale;
        let _ = write_ui_settings_file(ui_settings_path, &settings);
    }
    settings
}

/// Safely reads user-authored `custom-overlay.css`, enforcing UTF-8 and size bounds.
pub(crate) fn read_custom_overlay_css(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    if meta.len() > MAX_CUSTOM_OVERLAY_CSS_BYTES {
        eprintln!(
            "Skipping {} because it exceeds the {} byte safety limit",
            path.display(),
            MAX_CUSTOM_OVERLAY_CSS_BYTES
        );
        return None;
    }

    let raw = fs::read_to_string(path).ok()?;
    if raw.trim().is_empty() {
        None
    } else {
        Some(raw)
    }
}

fn mask_secret(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 6 {
        return Some("****".to_string());
    }
    let prefix: String = chars.iter().take(3).collect();
    let suffix: String = chars.iter().skip(chars.len() - 4).collect();
    Some(format!("{prefix}****{suffix}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_api_keys_without_leaking_plaintext() {
        assert_eq!(mask_secret(""), None);
        assert_eq!(mask_secret("   "), None);
        assert_eq!(mask_secret("abc123"), Some("****".to_string()));
        assert_eq!(
            mask_secret("sk-test-secret-9876"),
            Some("sk-****9876".to_string())
        );
    }

    #[test]
    fn desktop_event_serializes_camel_case_envelope() {
        let evt = DesktopEvent::OverlayStateChanged(OverlayWindowState {
            visible: true,
            locked: true,
            always_on_top: true,
        });
        let json = serde_json::to_string(&evt).expect("serialize DesktopEvent");
        assert!(json.contains("\"event\":\"overlayStateChanged\""));
        assert!(json.contains("\"alwaysOnTop\":true"));
        assert!(json.contains("\"locked\":true"));
    }

    #[test]
    fn core_settings_view_serializes_annotator_lifecycle_fields() {
        let view = CoreSettingsView {
            network: NetConfig::default(),
            annotator: AnnotatorConfig {
                preferred_dictionary_id: Some("ja-ipadic-v1".to_string()),
                idle_unload_secs: 300,
                ..AnnotatorConfig::default()
            },
            target_lang: "zh-CN".to_string(),
            default_llm_profile_id: None,
            llm_profiles: Vec::new(),
            active_translator: None,
            lyrics_providers: Vec::new(),
        };
        let json = serde_json::to_string(&view).expect("serialize CoreSettingsView");
        assert!(json.contains("\"preferredDictionaryId\":\"ja-ipadic-v1\""));
        assert!(json.contains("\"idleUnloadSecs\":300"));
    }

    #[test]
    fn ui_settings_deserializes_legacy_json_with_default_close_behavior() {
        let mut value = serde_json::to_value(DesktopUiSettings::default()).expect("to value");
        value
            .as_object_mut()
            .expect("object")
            .remove("closeBehavior");
        value.as_object_mut().expect("object").remove("themeMode");
        let decoded: DesktopUiSettings =
            serde_json::from_value(value).expect("deserialize legacy ui settings");
        assert_eq!(decoded.close_behavior, "hideToTray");
        assert_eq!(decoded.ui_locale, "system");
        assert_eq!(decoded.theme_mode, "system");
        assert_eq!(decoded.accent_color, "indigo");
        assert!(!decoded.sidebar_collapsed);
    }

    #[test]
    fn read_custom_overlay_css_handles_missing_blank_valid_and_oversized_files() {
        let tmp_dir =
            std::env::temp_dir().join(format!("lyrics_anywhere_css_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();
        let css_path = tmp_dir.join(CUSTOM_OVERLAY_CSS_FILE);

        // Missing file -> None.
        assert_eq!(read_custom_overlay_css(&css_path), None);

        // Whitespace-only file -> None.
        fs::write(&css_path, "   \n\t  ").unwrap();
        assert_eq!(read_custom_overlay_css(&css_path), None);

        // Valid CSS (including vertical Japanese layout) -> Some(content).
        let valid_css = ".la-stage { writing-mode: vertical-rl; font-family: 'Yu Mincho'; }";
        fs::write(&css_path, valid_css).unwrap();
        assert_eq!(
            read_custom_overlay_css(&css_path).as_deref(),
            Some(valid_css)
        );

        // Oversized (> 512 KiB) file -> rejected cleanly as None.
        let huge = "a".repeat((MAX_CUSTOM_OVERLAY_CSS_BYTES as usize) + 16);
        fs::write(&css_path, huge).unwrap();
        assert_eq!(read_custom_overlay_css(&css_path), None);

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn custom_overlay_css_event_serializes_in_camel_case() {
        let evt =
            DesktopEvent::CustomOverlayCssChanged(Some(".la-overlay { opacity: 0.9; }".into()));
        let json = serde_json::to_string(&evt).expect("serialize DesktopEvent");
        assert!(json.contains("\"event\":\"customOverlayCssChanged\""));
        assert!(json.contains(".la-overlay"));
    }

    #[test]
    fn consumes_installer_locale_once_and_persists_override() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "lyrics_anywhere_installer_locale_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();

        let settings_path = tmp_dir.join("ui-settings.json");
        let handoff_path = tmp_dir.join(INSTALLER_LOCALE_FILE);

        // Pre-existing settings with "system" should be overridden once by the installer choice.
        let initial = DesktopUiSettings {
            ui_locale: "system".to_string(),
            ..DesktopUiSettings::default()
        };
        write_ui_settings_file(&settings_path, &initial).unwrap();
        fs::write(&handoff_path, "\u{feff}en\r\n").unwrap();

        let loaded = load_initial_ui_settings(&tmp_dir, &settings_path);
        assert_eq!(loaded.ui_locale, "en");
        assert!(!handoff_path.exists());
        assert_eq!(load_ui_settings(&settings_path).ui_locale, "en");

        // Later in-app changes must persist normally without being overwritten.
        let mut user_changed = loaded;
        user_changed.ui_locale = "ja".to_string();
        write_ui_settings_file(&settings_path, &user_changed).unwrap();
        assert_eq!(
            load_initial_ui_settings(&tmp_dir, &settings_path).ui_locale,
            "ja"
        );

        // Invalid handoff content is ignored and still cleaned up.
        fs::write(&handoff_path, "invalid-locale").unwrap();
        assert_eq!(
            load_initial_ui_settings(&tmp_dir, &settings_path).ui_locale,
            "ja"
        );
        assert!(!handoff_path.exists());

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
