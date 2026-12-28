//! Dual SQLite storage layer (`cache.db` + `userdata.db`) using platform-injected [`StoragePaths`].
//!
//! - [`CacheStore`] lives inside `cache_dir` and transparently self-heals if externally wiped
//!   (such as Android "Clear Cache" or OS low-storage cleanup).
//! - [`UserDataStore`] lives inside `data_dir` and preserves user-authored lyrics and offsets.
//! - `assets_dir` is provisioned and accounted for in [`StorageStats`].

mod cache_store;
mod userdata_store;

use std::fs;
use std::path::{Path, PathBuf};

use lyrics_types::{CacheScope, CoreError, CoreResult, ErrorCode, StoragePaths, StorageStats};

pub use self::cache_store::CacheStore;
pub use self::userdata_store::{TrackPreference, UserDataStore};

/// Coordinates the three injected OS directories and both isolated SQLite databases.
pub struct StorageManager {
    paths: StoragePaths,
    cache: CacheStore,
    userdata: UserDataStore,
}

impl StorageManager {
    /// Validates `paths`, creates missing directories, and opens `cache.db` + `userdata.db`.
    pub fn open(paths: StoragePaths) -> CoreResult<Self> {
        validate_storage_paths(&paths)?;

        // Provision assets_dir up front so AssetManager and StorageStats have a valid root.
        fs::create_dir_all(&paths.assets_dir).map_err(|err| {
            CoreError::new(
                ErrorCode::StorageError,
                "Failed to create manageable assets directory",
            )
            .with_detail(err.to_string())
        })?;

        let cache = CacheStore::open(PathBuf::from(&paths.cache_dir))?;
        let userdata = UserDataStore::open(PathBuf::from(&paths.data_dir))?;

        Ok(Self {
            paths,
            cache,
            userdata,
        })
    }

    /// Returns the injected [`StoragePaths`].
    pub fn paths(&self) -> &StoragePaths {
        &self.paths
    }

    /// Returns a reference to the disposable [`CacheStore`].
    pub fn cache(&self) -> &CacheStore {
        &self.cache
    }

    /// Returns a reference to the protected [`UserDataStore`].
    pub fn userdata(&self) -> &UserDataStore {
        &self.userdata
    }

    /// Clears disposable cached records matching `scope`.
    pub fn clear_cache(&self, scope: CacheScope) -> CoreResult<()> {
        self.cache.clear(scope)
    }

    /// Computes total disk usage across `cache_dir`, `data_dir`, and `assets_dir`.
    pub fn stats(&self) -> CoreResult<StorageStats> {
        Ok(StorageStats {
            cache_bytes: dir_size_bytes(Path::new(&self.paths.cache_dir))?,
            userdata_bytes: dir_size_bytes(Path::new(&self.paths.data_dir))?,
            assets_bytes: dir_size_bytes(Path::new(&self.paths.assets_dir))?,
        })
    }
}

pub(crate) fn validate_storage_paths(paths: &StoragePaths) -> CoreResult<()> {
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

fn dir_size_bytes(root: &Path) -> CoreResult<u64> {
    if !root.exists() {
        return Ok(0);
    }

    let mut total: u64 = 0;
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => {
                return Err(CoreError::new(
                    ErrorCode::StorageError,
                    "Failed to traverse storage directory while computing stats",
                )
                .with_detail(err.to_string()));
            }
        };

        for entry in entries {
            let Ok(entry) = entry else {
                continue;
            };
            let path = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(path);
            } else if meta.is_file() {
                total = total.saturating_add(meta.len());
            }
        }
    }

    Ok(total)
}

#[cfg(test)]
mod tests {
    use lyrics_types::{
        AnnotatedLine, AnnotationResult, AnnotationSource, AnnotationStatus, GrammarPoint,
        LineExplanation, LyricDocument, LyricLine, RubySegment, TranslatedLine, TranslationResult,
        VocabItem,
    };
    use tempfile::tempdir;

    use super::*;

    fn test_paths(base: &Path) -> StoragePaths {
        StoragePaths {
            cache_dir: base.join("cache").to_string_lossy().to_string(),
            data_dir: base.join("data").to_string_lossy().to_string(),
            assets_dir: base.join("assets").to_string_lossy().to_string(),
        }
    }

    fn sample_doc(fp: &str, source: &str) -> LyricDocument {
        LyricDocument {
            id: format!("doc-{fp}"),
            track_fingerprint: fp.to_string(),
            source_provider: source.to_string(),
            is_synced: true,
            lines: vec![LyricLine {
                index: 0,
                start_ms: Some(12_340),
                end_ms: Some(16_000),
                text: "沈むように溶けてゆくように".to_string(),
                embedded_translation: None,
                words: None,
            }],
            raw_lrc: Some("[00:12.34]沈むように溶けてゆくように".to_string()),
            language_hint: Some("ja".to_string()),
        }
    }

    #[test]
    fn dual_db_crud_roundtrips_and_stats() {
        let dir = tempdir().expect("create tempdir");
        let paths = test_paths(dir.path());
        let storage = StorageManager::open(paths.clone()).expect("open storage");

        let doc = sample_doc("fp-yoasobi-1", "lrclib");
        storage.cache().put_lyrics(&doc).expect("put cached lyrics");
        assert_eq!(
            storage
                .cache()
                .get_lyrics("fp-yoasobi-1")
                .expect("get cached lyrics"),
            Some(doc.clone())
        );

        let ann = AnnotationResult {
            lyric_doc_id: doc.id.clone(),
            status: AnnotationStatus::Ready,
            lines: vec![AnnotatedLine {
                line_index: 0,
                segments: vec![RubySegment {
                    surface: "沈".to_string(),
                    furigana: Some("しず".to_string()),
                    romaji: "shizu".to_string(),
                    is_kanji: true,
                }],
                full_romaji: "shizumu you ni".to_string(),
                source: AnnotationSource::Offline,
            }],
        };
        storage
            .cache()
            .put_annotation("vibrato-v1", &ann)
            .expect("put annotation");
        assert_eq!(
            storage
                .cache()
                .get_annotation(&doc.id, "vibrato-v1")
                .expect("get annotation"),
            Some(ann)
        );

        let tr = TranslationResult {
            lyric_doc_id: doc.id.clone(),
            provider_id: "llm-gemini".to_string(),
            target_lang: "zh-CN".to_string(),
            lines: vec![TranslatedLine {
                line_index: 0,
                text: "仿佛下沉般 仿佛融化般".to_string(),
            }],
            ruby_overrides: None,
        };
        storage
            .cache()
            .put_translation(&tr)
            .expect("put translation");
        assert_eq!(
            storage
                .cache()
                .get_translation(&doc.id, "zh-CN", "llm-gemini")
                .expect("get translation"),
            Some(tr)
        );

        let exp = LineExplanation {
            request_id: "req-1".to_string(),
            lyric_doc_id: doc.id.clone(),
            target_line_index: 0,
            literal_translation: "As if sinking".to_string(),
            idiomatic_translation: "Like gently sinking away".to_string(),
            vocabulary: vec![VocabItem {
                surface: "沈む".to_string(),
                base_form: "沈む".to_string(),
                reading: "しずむ".to_string(),
                part_of_speech: "verb".to_string(),
                meaning: "to sink".to_string(),
            }],
            grammar_points: vec![GrammarPoint {
                pattern: "ように".to_string(),
                explanation: "Expresses simile or resemblance".to_string(),
                jlpt_level: Some("N4".to_string()),
            }],
            cultural_note: None,
            raw_markdown: "## Breakdown".to_string(),
        };
        storage
            .cache()
            .put_explanation("ctx-hash", "prompt-v1", &exp)
            .expect("put explanation");
        assert_eq!(
            storage
                .cache()
                .get_explanation(&doc.id, 0, "ctx-hash", "prompt-v1")
                .expect("get explanation"),
            Some(exp)
        );

        // UserDataStore: offsets, provider pinning, and manual lyrics.
        storage
            .userdata()
            .set_track_offset("fp-yoasobi-1", -350)
            .expect("set offset");
        storage
            .userdata()
            .set_preferred_provider("fp-yoasobi-1", Some("lrclib"))
            .expect("set preferred provider");
        let pref = storage
            .userdata()
            .get_track_preference("fp-yoasobi-1")
            .expect("get preference")
            .expect("preference must exist");
        assert_eq!(pref.offset_ms, -350);
        assert_eq!(pref.preferred_provider.as_deref(), Some("lrclib"));

        let manual = sample_doc("fp-yoasobi-1", "manual");
        storage
            .userdata()
            .put_manual_lyrics(&manual)
            .expect("put manual lyrics");
        assert_eq!(
            storage
                .userdata()
                .get_manual_lyrics("fp-yoasobi-1")
                .expect("get manual lyrics"),
            Some(manual)
        );

        // Drop a fake asset file to verify assets_bytes accounting.
        fs::write(
            Path::new(&paths.assets_dir).join("unidic.zst"),
            vec![42u8; 2048],
        )
        .expect("write dummy asset");

        let stats = storage.stats().expect("compute storage stats");
        assert!(stats.cache_bytes > 0);
        assert!(stats.userdata_bytes > 0);
        assert_eq!(stats.assets_bytes, 2048);
    }

    #[test]
    fn android_clear_cache_rebuilds_cache_db_without_affecting_userdata() {
        let dir = tempdir().expect("create tempdir");
        let paths = test_paths(dir.path());
        let storage = StorageManager::open(paths.clone()).expect("open storage");

        let cached_doc = sample_doc("fp-android-test", "lrclib");
        let manual_doc = sample_doc("fp-android-test", "manual");

        storage
            .cache()
            .put_lyrics(&cached_doc)
            .expect("write cache.db");
        storage
            .userdata()
            .set_track_offset("fp-android-test", 450)
            .expect("write offset");
        storage
            .userdata()
            .put_manual_lyrics(&manual_doc)
            .expect("write manual lyrics");

        // Simulate Android OS "Clear Cache" deleting the entire cache_dir while running.
        fs::remove_dir_all(&paths.cache_dir).expect("simulate Android Clear Cache");
        assert!(!Path::new(&paths.cache_dir).exists());

        // CacheStore must transparently rebuild cache.db and return Cache Miss (None) with zero error.
        let miss = storage
            .cache()
            .get_lyrics("fp-android-test")
            .expect("cache read after external wipe must self-heal");
        assert_eq!(miss, None);
        assert!(storage.cache().db_path().exists());

        // Subsequent writes into the rebuilt cache.db must succeed normally.
        storage
            .cache()
            .put_lyrics(&cached_doc)
            .expect("write into rebuilt cache.db");
        assert_eq!(
            storage
                .cache()
                .get_lyrics("fp-android-test")
                .expect("read back rebuilt cache"),
            Some(cached_doc)
        );

        // UserDataStore must remain 100% untouched.
        let pref = storage
            .userdata()
            .get_track_preference("fp-android-test")
            .expect("read userdata after cache wipe")
            .expect("userdata preference must survive");
        assert_eq!(pref.offset_ms, 450);
        assert_eq!(
            storage
                .userdata()
                .get_manual_lyrics("fp-android-test")
                .expect("read manual lyrics after cache wipe"),
            Some(manual_doc)
        );
    }

    #[test]
    fn granular_clear_cache_and_part_file_cleanup() {
        let dir = tempdir().expect("create tempdir");
        let paths = test_paths(dir.path());
        let storage = StorageManager::open(paths.clone()).expect("open storage");

        let doc = sample_doc("fp-clear", "lrclib");
        storage.cache().put_lyrics(&doc).expect("put lyrics");
        let tr = TranslationResult {
            lyric_doc_id: doc.id.clone(),
            provider_id: "azure".to_string(),
            target_lang: "zh-CN".to_string(),
            lines: vec![],
            ruby_overrides: None,
        };
        storage
            .cache()
            .put_translation(&tr)
            .expect("put translation");

        let part_file = Path::new(&paths.cache_dir).join("unidic.zst.part");
        fs::write(&part_file, b"partial-download").expect("create .part file");

        // Clear translations only: lyrics and .part remain.
        storage
            .clear_cache(CacheScope::Translations)
            .expect("clear translations");
        assert_eq!(
            storage
                .cache()
                .get_translation(&doc.id, "zh-CN", "azure")
                .expect("read cleared translation"),
            None
        );
        assert!(storage
            .cache()
            .get_lyrics("fp-clear")
            .expect("lyrics remain")
            .is_some());
        assert!(part_file.exists());

        // Clear all: lyrics and .part temp files are wiped.
        storage.clear_cache(CacheScope::All).expect("clear all");
        assert_eq!(
            storage
                .cache()
                .get_lyrics("fp-clear")
                .expect("lyrics cleared"),
            None
        );
        assert!(!part_file.exists());
    }
}
