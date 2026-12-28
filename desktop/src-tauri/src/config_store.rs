//! Persistent Core configuration store separating non-secret JSON metadata (`data_dir`)
//! from sensitive API keys stored in OS secure storage (Windows Credential Manager).

use std::fs;
use std::path::{Path, PathBuf};

use lyrics_types::{
    AnnotatorConfig, CoreConfig, CoreError, CoreResult, ErrorCode, LlmProfile, NetConfig,
    ProxyConfig, StoragePaths, TranslatorConfig, CONTRACT_SCHEMA_VERSION,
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
/// from OS secure storage (Windows Credential Manager).
pub fn load_core_config(storage: StoragePaths) -> CoreConfig {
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
            if let Ok(Some(secret)) = platform::secret_get(SECRET_PROXY_PASSWORD) {
                *password = Some(secret);
            }
        }
    }

    // Hydrate LLM profile API keys from OS credential store.
    for profile in &mut persisted.llm_profiles {
        if profile.api_key.trim().is_empty() {
            if let Ok(Some(secret)) = platform::secret_get(&llm_secret_key(&profile.id)) {
                profile.api_key = secret;
            }
        }
    }

    // Hydrate active translator API key from OS credential store.
    if let Some(ref mut translator) = persisted.active_translator {
        hydrate_translator_secret(translator);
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
    }
}

/// Saves non-secret fields of `config` into `data_dir/core-settings.json` and stores
/// any sensitive credentials exclusively in OS secure storage.
pub fn persist_core_config(data_dir: &Path, config: &CoreConfig) -> CoreResult<()> {
    let mut sanitized_network = config.network.clone();
    if let ProxyConfig::Custom {
        ref mut password, ..
    } = sanitized_network.proxy
    {
        if let Some(pw) = password.as_deref().filter(|s| !s.trim().is_empty()) {
            platform::secret_set(SECRET_PROXY_PASSWORD, pw)?;
        }
        *password = None;
    }

    let mut sanitized_profiles = Vec::with_capacity(config.llm_profiles.len());
    for profile in &config.llm_profiles {
        if !profile.api_key.trim().is_empty() {
            platform::secret_set(&llm_secret_key(&profile.id), &profile.api_key)?;
        }
        let mut copy = profile.clone();
        copy.api_key.clear();
        sanitized_profiles.push(copy);
    }

    let sanitized_translator = match &config.active_translator {
        Some(t) => Some(store_and_strip_translator_secret(t)?),
        None => None,
    };

    let payload = PersistedCoreSettings {
        network: sanitized_network,
        annotator: config.annotator.clone(),
        target_lang: config.target_lang.clone(),
        active_translator: sanitized_translator,
        llm_profiles: sanitized_profiles,
        default_llm_profile_id: config.default_llm_profile_id.clone(),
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

fn hydrate_translator_secret(cfg: &mut TranslatorConfig) {
    let Some(secret_key) = translator_secret_key(cfg) else {
        return;
    };
    let Ok(Some(secret)) = platform::secret_get(&secret_key) else {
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

fn store_and_strip_translator_secret(cfg: &TranslatorConfig) -> CoreResult<TranslatorConfig> {
    if let (Some(key_name), Some(secret)) =
        (translator_secret_key(cfg), extract_translator_key(cfg))
    {
        platform::secret_set(&key_name, &secret)?;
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
