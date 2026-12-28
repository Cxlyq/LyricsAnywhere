//! Headless CLI verification harness for LyricsAnywhere Core.

use std::sync::Arc;

use lyrics_core::{
    CoreConfig, CoreEvent, CoreEventListener, LyricsEngine, CONTRACT_SCHEMA_VERSION,
};
use lyrics_types::{AnnotatorConfig, NetConfig, StoragePaths};

struct StdoutListener;

impl CoreEventListener for StdoutListener {
    fn on_event(&self, event: CoreEvent) {
        if let Ok(json) = serde_json::to_string(&event) {
            println!("{json}");
        }
    }
}

fn main() {
    let config = CoreConfig {
        schema_version: CONTRACT_SCHEMA_VERSION,
        storage: StoragePaths {
            cache_dir: "/tmp/lyrics-anywhere/cache".to_string(),
            data_dir: "/tmp/lyrics-anywhere/data".to_string(),
            assets_dir: "/tmp/lyrics-anywhere/assets".to_string(),
        },
        network: NetConfig::default(),
        annotator: AnnotatorConfig::default(),
        target_lang: "zh-CN".to_string(),
        active_translator: None,
        llm_profiles: Vec::new(),
        default_llm_profile_id: None,
    };

    match LyricsEngine::new(config, Arc::new(StdoutListener)) {
        Ok(engine) => {
            let version = engine
                .config()
                .map(|c| c.schema_version)
                .unwrap_or(CONTRACT_SCHEMA_VERSION);
            println!("LyricsAnywhere Core ready (contract schema v{version}).");
            if let Ok(stats) = engine.storage_stats() {
                println!(
                    "Storage bytes -> cache: {}, userdata: {}, assets: {}",
                    stats.cache_bytes, stats.userdata_bytes, stats.assets_bytes
                );
            }
        }
        Err(err) => {
            eprintln!("Failed to initialize LyricsEngine: {err}");
            std::process::exit(1);
        }
    }
}
