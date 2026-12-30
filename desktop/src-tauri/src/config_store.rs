//! Persistent Core configuration store separating non-secret JSON metadata (`data_dir`)
//! from sensitive API keys stored in OS secure storage
//! (Windows Credential Manager / Linux Secret Service).

use std::fs;
use std::path::{Path, PathBuf};

use lyrics_types::{
    default_lyrics_providers, AnnotatorConfig, CoreConfig, CoreError, CoreResult, ErrorCode,
    LlmProfile, LyricsProviderConfig, NetConfig, ProxyConfig, StoragePaths, TranslatorConfig,
    CONTRACT_SCHEMA_VERSION,
};
use serde::{Deserialize, Serialize};

use crate::platform;

const CORE_SETTINGS_FILE: &str = "core-settings.json";
const SECRET_PROXY_PASSWORD: &str = "proxy:password";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedCoreSettings {
    #[serde(default)]
    network: NetConfig,
    #[serde(default)]
    annotator: AnnotatorConfig,
    #[serde(default = "default_target_lang")]
    target_lang: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_translator: Option<TranslatorConfig>,
    #[serde(default)]
    llm_profiles: Vec<LlmProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    default_llm_profile_id: Option<String>,
    #[serde(default = "default_lyrics_providers")]
    lyrics_providers: Vec<LyricsProviderConfig>,
}

impl Default for PersistedCoreSettings {
    fn default() -> Self {
        Self {
            network: NetConfig::default(),
            annotator: AnnotatorConfig::default(),
            target_lang: default_target_lang(),
            active_translator: None,
            llm_profiles: Vec::new(),
            default_llm_profile_id: None,
            lyrics_providers: default_lyrics_providers(),
        }
    }
}

fn default_target_lang() -> String {
    "zh-CN".to_string()
}

fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join(CORE_SETTINGS_FILE)
}

fn llm_secret_key(profile_id: &str) -> String {
    format!("llm:{profile_id}")
}

fn lyrics_provider_secret_key(provider_id: &str) -> String {
    format!("lyrics-provider:{provider_id}")
}

fn translator_secret_key(cfg: &TranslatorConfig) -> Option<String> {
    match cfg {
        TranslatorConfig::LlmBatch { .. } => None,
        TranslatorConfig::Azure { .. } => Some("translator:azure".to_string()),
        TranslatorConfig::Google { .. } => Some("translator:google".to_string()),
        TranslatorConfig::DeepL { .. } => Some("translator:deepL".to_string()),
        TranslatorConfig::CustomHttp { provider_id, .. } => {
            Some(format!("translator:custom:{provider_id}"))
        }
    }
}

/// Loads `core-settings.json` from `storage.data_dir` and hydrates API keys in memory
/// from OS secure storage (Windows Credential Manager / Linux Secret Service).
pub fn load_core_config(storage: StoragePaths) -> CoreConfig {
    load_core_config_with(storage, platform::secret_get)
}

fn load_core_config_with<F>(storage: StoragePaths, secret_get: F) -> CoreConfig
where
    F: Fn(&str) -> CoreResult<Option<String>>,
{
    let data_dir = PathBuf::from(&storage.data_dir);
    let mut persisted = fs::read_to_string(settings_path(&data_dir))
        .ok()
        .and_then(|raw| serde_json::from_str::<PersistedCoreSettings>(&raw).ok())
        .unwrap_or_default();

    // Hydrate custom proxy password from OS credential store.
    if let ProxyConfig::Custom {
        ref mut password, ..
    } = persisted.network.proxy
    {
        if password.as_deref().unwrap_or_default().is_empty() {
            if let Ok(Some(secret)) = secret_get(SECRET_PROXY_PASSWORD) {
                *password = Some(secret);
            }
        }
    }

    // Hydrate LLM profile API keys from OS credential store.
    for profile in &mut persisted.llm_profiles {
        if profile.api_key.trim().is_empty() {
            if let Ok(Some(secret)) = secret_get(&llm_secret_key(&profile.id)) {
                profile.api_key = secret;
            }
        }
    }

    // Hydrate active translator API key from OS credential store.
    if let Some(ref mut translator) = persisted.active_translator {
        hydrate_translator_secret(translator, &secret_get);
    }

    // Hydrate custom lyrics provider API keys from OS credential store.
    for provider in &mut persisted.lyrics_providers {
        if provider
            .api_key
            .as_deref()
            .unwrap_or_default()
            .trim()
            .is_empty()
        {
            if let Ok(Some(secret)) = secret_get(&lyrics_provider_secret_key(&provider.id)) {
                provider.api_key = Some(secret);
            }
        }
    }

    CoreConfig {
        schema_version: CONTRACT_SCHEMA_VERSION,
        storage,
        network: persisted.network,
        annotator: persisted.annotator,
        target_lang: persisted.target_lang,
        active_translator: persisted.active_translator,
        llm_profiles: persisted.llm_profiles,
        default_llm_profile_id: persisted.default_llm_profile_id,
        lyrics_providers: persisted.lyrics_providers,
    }
}

/// Saves non-secret fields of `config` into `data_dir/core-settings.json` and stores
/// any sensitive credentials exclusively in OS secure storage.
pub fn persist_core_config(data_dir: &Path, config: &CoreConfig) -> CoreResult<()> {
    persist_core_config_with(data_dir, config, platform::secret_set)
}

fn persist_core_config_with<F>(
    data_dir: &Path,
    config: &CoreConfig,
    secret_set: F,
) -> CoreResult<()>
where
    F: Fn(&str, &str) -> CoreResult<()>,
{
    let mut sanitized_network = config.network.clone();
    if let ProxyConfig::Custom {
        ref mut password, ..
    } = sanitized_network.proxy
    {
        if let Some(pw) = password.as_deref().filter(|s| !s.trim().is_empty()) {
            secret_set(SECRET_PROXY_PASSWORD, pw)?;
        }
        *password = None;
    }

    let mut sanitized_profiles = Vec::with_capacity(config.llm_profiles.len());
    for profile in &config.llm_profiles {
        if !profile.api_key.trim().is_empty() {
            secret_set(&llm_secret_key(&profile.id), &profile.api_key)?;
        }
        let mut copy = profile.clone();
        copy.api_key.clear();
        sanitized_profiles.push(copy);
    }

    let sanitized_translator = match &config.active_translator {
        Some(t) => Some(store_and_strip_translator_secret(t, &secret_set)?),
        None => None,
    };

    let mut sanitized_lyrics_providers = Vec::with_capacity(config.lyrics_providers.len());
    for provider in &config.lyrics_providers {
        if let Some(key) = provider.api_key.as_deref().filter(|s| !s.trim().is_empty()) {
            secret_set(&lyrics_provider_secret_key(&provider.id), key)?;
        }
        let mut copy = provider.clone();
        copy.api_key = None;
        sanitized_lyrics_providers.push(copy);
    }

    let payload = PersistedCoreSettings {
        network: sanitized_network,
        annotator: config.annotator.clone(),
        target_lang: config.target_lang.clone(),
        active_translator: sanitized_translator,
        llm_profiles: sanitized_profiles,
        default_llm_profile_id: config.default_llm_profile_id.clone(),
        lyrics_providers: sanitized_lyrics_providers,
    };

    fs::create_dir_all(data_dir).map_err(|err| {
        CoreError::new(
            ErrorCode::StorageError,
            format!("Failed to create data directory: {err}"),
        )
    })?;
    let json = serde_json::to_string_pretty(&payload).map_err(|err| {
        CoreError::new(
            ErrorCode::InternalError,
            format!("Failed to serialize core settings: {err}"),
        )
    })?;
    fs::write(settings_path(data_dir), json).map_err(|err| {
        CoreError::new(
            ErrorCode::StorageError,
            format!("Failed to write core-settings.json: {err}"),
        )
    })
}

/// Fills missing (blank) API keys in incoming UI updates using already-stored credentials
/// so editing non-secret fields (e.g. model name) never erases saved keys.
pub fn merge_existing_llm_secrets(
    existing: &[LlmProfile],
    incoming: Vec<LlmProfile>,
) -> Vec<LlmProfile> {
    incoming
        .into_iter()
        .map(|mut profile| {
            if profile.api_key.trim().is_empty() {
                if let Some(prev) = existing.iter().find(|p| p.id == profile.id) {
                    profile.api_key = prev.api_key.clone();
                } else if let Ok(Some(secret)) = platform::secret_get(&llm_secret_key(&profile.id))
                {
                    profile.api_key = secret;
                }
            }
            profile
        })
        .collect()
}

/// Preserves existing stored API keys for custom lyrics providers when the UI omits them.
pub fn merge_existing_lyrics_provider_secrets(
    existing: &[LyricsProviderConfig],
    incoming: Vec<LyricsProviderConfig>,
) -> Vec<LyricsProviderConfig> {
    incoming
        .into_iter()
        .map(|mut provider| {
            if provider
                .api_key
                .as_deref()
                .unwrap_or_default()
                .trim()
                .is_empty()
            {
                if let Some(prev_key) = existing
                    .iter()
                    .find(|p| p.id == provider.id)
                    .and_then(|p| p.api_key.as_deref())
                    .filter(|s| !s.trim().is_empty())
                {
                    provider.api_key = Some(prev_key.to_string());
                } else if let Ok(Some(secret)) =
                    platform::secret_get(&lyrics_provider_secret_key(&provider.id))
                {
                    provider.api_key = Some(secret);
                } else {
                    provider.api_key = None;
                }
            }
            provider
        })
        .collect()
}

/// Fills missing (blank) API key in an incoming translator update using the existing stored key.
pub fn merge_existing_translator_secret(
    existing: Option<&TranslatorConfig>,
    incoming: Option<TranslatorConfig>,
) -> Option<TranslatorConfig> {
    let mut next = incoming?;
    let existing_key = existing.and_then(extract_translator_key);
    let stored_key =
        translator_secret_key(&next).and_then(|k| platform::secret_get(&k).ok().flatten());
    let fallback = existing_key.or(stored_key);

    match &mut next {
        TranslatorConfig::LlmBatch { .. } => {}
        TranslatorConfig::Azure { api_key, .. }
        | TranslatorConfig::Google { api_key }
        | TranslatorConfig::DeepL { api_key, .. } => {
            if api_key.trim().is_empty() {
                if let Some(prev) = fallback {
                    *api_key = prev;
                }
            }
        }
        TranslatorConfig::CustomHttp { api_key, .. } => {
            if api_key.as_deref().unwrap_or_default().trim().is_empty() {
                if let Some(prev) = fallback {
                    *api_key = Some(prev);
                }
            }
        }
    }
    Some(next)
}

/// Preserves an existing stored custom proxy password when the UI omits it.
pub fn merge_existing_proxy_secret(existing: &NetConfig, mut incoming: NetConfig) -> NetConfig {
    if let ProxyConfig::Custom {
        ref mut password, ..
    } = incoming.proxy
    {
        if password.as_deref().unwrap_or_default().trim().is_empty() {
            if let ProxyConfig::Custom {
                password: Some(prev),
                ..
            } = &existing.proxy
            {
                *password = Some(prev.clone());
            } else if let Ok(Some(secret)) = platform::secret_get(SECRET_PROXY_PASSWORD) {
                *password = Some(secret);
            }
        }
    }
    incoming
}

fn extract_translator_key(cfg: &TranslatorConfig) -> Option<String> {
    match cfg {
        TranslatorConfig::LlmBatch { .. } => None,
        TranslatorConfig::Azure { api_key, .. }
        | TranslatorConfig::Google { api_key }
        | TranslatorConfig::DeepL { api_key, .. } => {
            (!api_key.trim().is_empty()).then(|| api_key.clone())
        }
        TranslatorConfig::CustomHttp { api_key, .. } => {
            api_key.as_ref().filter(|k| !k.trim().is_empty()).cloned()
        }
    }
}

fn hydrate_translator_secret<F>(cfg: &mut TranslatorConfig, secret_get: &F)
where
    F: Fn(&str) -> CoreResult<Option<String>>,
{
    let Some(secret_key) = translator_secret_key(cfg) else {
        return;
    };
    let Ok(Some(secret)) = secret_get(&secret_key) else {
        return;
    };

    match cfg {
        TranslatorConfig::LlmBatch { .. } => {}
        TranslatorConfig::Azure { api_key, .. }
        | TranslatorConfig::Google { api_key }
        | TranslatorConfig::DeepL { api_key, .. } => {
            if api_key.trim().is_empty() {
                *api_key = secret;
            }
        }
        TranslatorConfig::CustomHttp { api_key, .. } => {
            if api_key.as_deref().unwrap_or_default().trim().is_empty() {
                *api_key = Some(secret);
            }
        }
    }
}

fn store_and_strip_translator_secret<F>(
    cfg: &TranslatorConfig,
    secret_set: &F,
) -> CoreResult<TranslatorConfig>
where
    F: Fn(&str, &str) -> CoreResult<()>,
{
    if let (Some(key_name), Some(secret)) =
        (translator_secret_key(cfg), extract_translator_key(cfg))
    {
        secret_set(&key_name, &secret)?;
    }

    let stripped = match cfg {
        TranslatorConfig::LlmBatch { .. } => cfg.clone(),
        TranslatorConfig::Azure {
            region, endpoint, ..
        } => TranslatorConfig::Azure {
            api_key: String::new(),
            region: region.clone(),
            endpoint: endpoint.clone(),
        },
        TranslatorConfig::Google { .. } => TranslatorConfig::Google {
            api_key: String::new(),
        },
        TranslatorConfig::DeepL { endpoint, .. } => TranslatorConfig::DeepL {
            api_key: String::new(),
            endpoint: endpoint.clone(),
        },
        TranslatorConfig::CustomHttp {
            provider_id,
            endpoint,
            ..
        } => TranslatorConfig::CustomHttp {
            provider_id: provider_id.clone(),
            endpoint: endpoint.clone(),
            api_key: None,
        },
    };
    Ok(stripped)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use lyrics_types::{LlmKind, ProxyScheme};

    use super::*;

    #[test]
    fn persist_strips_all_plaintext_secrets_from_disk_and_load_hydrates_them_back() {
        let tmp_dir =
            std::env::temp_dir().join(format!("lyrics_anywhere_cfg_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();

        let storage = StoragePaths {
            cache_dir: tmp_dir.join("cache").to_string_lossy().to_string(),
            data_dir: tmp_dir.join("data").to_string_lossy().to_string(),
            assets_dir: tmp_dir.join("assets").to_string_lossy().to_string(),
        };

        let original = CoreConfig {
            schema_version: CONTRACT_SCHEMA_VERSION,
            storage: storage.clone(),
            network: NetConfig {
                proxy: ProxyConfig::Custom {
                    scheme: ProxyScheme::Socks5,
                    host: "127.0.0.1".to_string(),
                    port: 7890,
                    username: Some("proxyuser".to_string()),
                    password: Some("proxy-super-secret".to_string()),
                },
                ..NetConfig::default()
            },
            annotator: AnnotatorConfig::default(),
            target_lang: "zh-CN".to_string(),
            active_translator: Some(TranslatorConfig::DeepL {
                api_key: "deepl-super-secret".to_string(),
                endpoint: None,
            }),
            llm_profiles: vec![LlmProfile {
                id: "gemini-main".to_string(),
                display_name: "Gemini".to_string(),
                kind: LlmKind::GeminiNative,
                base_url: "https://generativelanguage.googleapis.com".to_string(),
                api_key: "gemini-super-secret".to_string(),
                model: "gemini-2.5-flash".to_string(),
                temperature: 0.3,
                max_tokens: Some(2048),
            }],
            default_llm_profile_id: Some("gemini-main".to_string()),
            lyrics_providers: vec![
                LyricsProviderConfig::default_lrclib(),
                LyricsProviderConfig {
                    id: "custom-adapter".to_string(),
                    display_name: "My Adapter".to_string(),
                    kind: lyrics_types::LyricsProviderKind::CustomHttp,
                    enabled: true,
                    priority: 1,
                    base_url: Some("http://127.0.0.1:8787".to_string()),
                    auth_header_name: Some("X-API-Key".to_string()),
                    api_key: Some("lyrics-provider-super-secret".to_string()),
                    supports_search: true,
                },
            ],
        };

        let vault: Mutex<HashMap<String, String>> = Mutex::new(HashMap::new());
        let data_dir = PathBuf::from(&storage.data_dir);

        persist_core_config_with(&data_dir, &original, |k, v| {
            vault.lock().unwrap().insert(k.to_string(), v.to_string());
            Ok(())
        })
        .expect("persist config");

        // Plaintext secrets must NEVER appear inside core-settings.json on disk.
        let on_disk = fs::read_to_string(settings_path(&data_dir)).expect("read json");
        assert!(!on_disk.contains("proxy-super-secret"));
        assert!(!on_disk.contains("deepl-super-secret"));
        assert!(!on_disk.contains("gemini-super-secret"));
        assert!(!on_disk.contains("lyrics-provider-super-secret"));

        // Re-hydrating via load_core_config_with must restore all secrets in memory.
        let loaded = load_core_config_with(storage, |k| Ok(vault.lock().unwrap().get(k).cloned()));
        assert_eq!(loaded, original);

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn merge_helpers_preserve_existing_secrets_when_ui_omits_them() {
        let existing_profiles = vec![LlmProfile {
            id: "deepseek".to_string(),
            display_name: "DeepSeek".to_string(),
            kind: LlmKind::OpenAiCompatible,
            base_url: "https://api.deepseek.com/v1".to_string(),
            api_key: "sk-keep-me".to_string(),
            model: "deepseek-chat".to_string(),
            temperature: 0.3,
            max_tokens: None,
        }];
        let incoming_profiles = vec![LlmProfile {
            model: "deepseek-reasoner".to_string(),
            api_key: String::new(),
            ..existing_profiles[0].clone()
        }];
        let merged = merge_existing_llm_secrets(&existing_profiles, incoming_profiles);
        assert_eq!(merged[0].api_key, "sk-keep-me");
        assert_eq!(merged[0].model, "deepseek-reasoner");

        let existing_net = NetConfig {
            proxy: ProxyConfig::Custom {
                scheme: ProxyScheme::Http,
                host: "127.0.0.1".to_string(),
                port: 7890,
                username: Some("u".to_string()),
                password: Some("pw-keep".to_string()),
            },
            ..NetConfig::default()
        };
        let incoming_net = NetConfig {
            proxy: ProxyConfig::Custom {
                scheme: ProxyScheme::Http,
                host: "127.0.0.1".to_string(),
                port: 7891,
                username: Some("u".to_string()),
                password: None,
            },
            ..NetConfig::default()
        };
        let merged_net = merge_existing_proxy_secret(&existing_net, incoming_net);
        match merged_net.proxy {
            ProxyConfig::Custom { port, password, .. } => {
                assert_eq!(port, 7891);
                assert_eq!(password.as_deref(), Some("pw-keep"));
            }
            _ => panic!("expected Custom proxy"),
        }
    }
}
