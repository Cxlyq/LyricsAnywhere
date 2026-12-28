//! Top-level orchestration facade exposed to Desktop (Tauri v2) and Android (UniFFI).

use std::sync::{Arc, RwLock};

use lyrics_types::{
    CoreConfig, CoreError, CoreEvent, CoreResult, ErrorCode, NetConfig, StoragePaths,
};
use tokio_util::sync::CancellationToken;

use crate::net::NetClient;

/// Callback interface implemented by platform shells to receive asynchronous [`CoreEvent`]s.
///
/// - Desktop (Tauri v2): forwards events via `app_handle.emit(...)`.
/// - Android (UniFFI): bridges events into a Kotlin `SharedFlow` / `StateFlow`.
pub trait CoreEventListener: Send + Sync + 'static {
    /// Invoked whenever `LyricsEngine` emits a state update or asynchronous event.
    fn on_event(&self, event: CoreEvent);
}

/// Unified entry point owning all decoupled core subsystems and cancellation lifecycles.
pub struct LyricsEngine {
    config: RwLock<CoreConfig>,
    net: NetClient,
    listener: Arc<dyn CoreEventListener>,
}

impl LyricsEngine {
    /// Initializes a new [`LyricsEngine`] after validating platform-injected configuration.
    pub fn new(config: CoreConfig, listener: Arc<dyn CoreEventListener>) -> CoreResult<Self> {
        validate_storage_paths(&config.storage)?;
        let net = NetClient::new(config.network.clone())?;
        Ok(Self {
            config: RwLock::new(config),
            net,
            listener,
        })
    }

    /// Returns a cloned snapshot of the active [`CoreConfig`].
    pub fn config(&self) -> CoreResult<CoreConfig> {
        let guard = self
            .config
            .read()
            .map_err(|_| CoreError::new(ErrorCode::InternalError, "Engine config lock poisoned"))?;
        Ok(guard.clone())
    }

    /// Returns a cloned handle to the shared outbound [`NetClient`].
    pub fn net_client(&self) -> NetClient {
        self.net.clone()
    }

    /// Atomically hot-reloads global network and proxy settings across all subsystems.
    pub fn update_network_config(&self, net_config: NetConfig) -> CoreResult<()> {
        self.net.update_config(net_config.clone())?;
        let mut guard = self
            .config
            .write()
            .map_err(|_| CoreError::new(ErrorCode::InternalError, "Engine config lock poisoned"))?;
        guard.network = net_config;
        Ok(())
    }

    /// Probes connectivity to `target_url` through the active proxy and returns latency in ms.
    pub async fn test_connectivity(
        &self,
        target_url: &str,
        cancel: &CancellationToken,
    ) -> CoreResult<u64> {
        self.net.test_connectivity(target_url, cancel).await
    }

    /// Emits an event through the registered platform listener.
    pub fn emit(&self, event: CoreEvent) {
        self.listener.on_event(event);
    }
}

fn validate_storage_paths(paths: &StoragePaths) -> CoreResult<()> {
    if paths.cache_dir.trim().is_empty()
        || paths.data_dir.trim().is_empty()
        || paths.assets_dir.trim().is_empty()
    {
        return Err(CoreError::new(
            ErrorCode::InvalidConfig,
            "StoragePaths (cache_dir, data_dir, assets_dir) must all be non-empty",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use lyrics_types::{
        AnnotatorConfig, CoreConfig, CoreEvent, NetConfig, StoragePaths, TrackIdentity,
        CONTRACT_SCHEMA_VERSION,
    };

    use super::*;

    struct RecordingListener {
        events: Mutex<Vec<CoreEvent>>,
    }

    impl RecordingListener {
        fn new() -> Self {
            Self {
                events: Mutex::new(Vec::new()),
            }
        }
    }

    impl CoreEventListener for RecordingListener {
        fn on_event(&self, event: CoreEvent) {
            if let Ok(mut guard) = self.events.lock() {
                guard.push(event);
            }
        }
    }

    fn sample_config() -> CoreConfig {
        CoreConfig {
            schema_version: CONTRACT_SCHEMA_VERSION,
            storage: StoragePaths {
                cache_dir: "/tmp/la-cache".to_string(),
                data_dir: "/tmp/la-data".to_string(),
                assets_dir: "/tmp/la-assets".to_string(),
            },
            network: NetConfig::default(),
            annotator: AnnotatorConfig::default(),
            target_lang: "zh-CN".to_string(),
            active_translator: None,
            llm_profiles: Vec::new(),
            default_llm_profile_id: None,
        }
    }

    #[test]
    fn engine_rejects_empty_storage_paths() {
        let mut cfg = sample_config();
        cfg.storage.cache_dir = "   ".to_string();

        let listener = Arc::new(RecordingListener::new());
        let err = LyricsEngine::new(cfg, listener)
            .err()
            .expect("empty cache_dir must fail validation");
        assert_eq!(err.code, ErrorCode::InvalidConfig);
    }

    #[test]
    fn engine_initializes_and_emits_events() {
        let listener = Arc::new(RecordingListener::new());
        let engine =
            LyricsEngine::new(sample_config(), listener.clone()).expect("valid config must init");

        engine.emit(CoreEvent::TrackChanged {
            track_fingerprint: "fp-demo".to_string(),
            track: TrackIdentity {
                title: "夜に駆ける".to_string(),
                artist: "YOASOBI".to_string(),
                album: None,
                duration_ms: Some(261_000),
                source_app: "spotify".to_string(),
            },
        });

        let events = listener.events.lock().expect("lock recorded events");
        assert_eq!(events.len(), 1);
    }
}
