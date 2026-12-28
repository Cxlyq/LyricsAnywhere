//! Disposable SQLite cache store (`{cache_dir}/cache.db`) with external-wipe self-healing.
//!
//! Because operating systems (notably Android "Clear Cache" or low-storage eviction) may
//! delete files inside `cache_dir` at any time, [`CacheStore`] detects missing or moved
//! database files and transparently recreates an empty schema without failing callers.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use lyrics_types::{
    AnnotationResult, CacheScope, CoreError, CoreResult, ErrorCode, LineExplanation, LyricDocument,
    TranslationResult,
};
use rusqlite::{params, Connection, OptionalExtension};

const CACHE_DB_FILENAME: &str = "cache.db";
const CACHE_SCHEMA_VERSION: i32 = 1;

/// Thread-safe, self-healing SQLite store for disposable remote and computed caches.
pub struct CacheStore {
    cache_dir: PathBuf,
    db_path: PathBuf,
    conn: Mutex<Option<Connection>>,
}

impl CacheStore {
    /// Opens (or creates) `{cache_dir}/cache.db` and applies pending schema migrations.
    pub fn open(cache_dir: impl Into<PathBuf>) -> CoreResult<Self> {
        let cache_dir = cache_dir.into();
        let db_path = cache_dir.join(CACHE_DB_FILENAME);
        let initial_conn = open_and_migrate(&cache_dir, &db_path)?;

        Ok(Self {
            cache_dir,
            db_path,
            conn: Mutex::new(Some(initial_conn)),
        })
    }

    /// Returns the filesystem path to `cache.db`.
    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    /// Fetches a cached [`LyricDocument`] by `track_fingerprint`.
    pub fn get_lyrics(&self, track_fingerprint: &str) -> CoreResult<Option<LyricDocument>> {
        self.with_conn(|conn| {
            let json: Option<String> = conn
                .query_row(
                    "SELECT payload_json FROM cached_lyrics WHERE track_fingerprint = ?1",
                    params![track_fingerprint],
                    |row| row.get(0),
                )
                .optional()
                .map_err(map_sqlite_err)?;

            deserialize_opt(json, "cached_lyrics")
        })
    }

    /// Inserts or updates a cached [`LyricDocument`].
    pub fn put_lyrics(&self, doc: &LyricDocument) -> CoreResult<()> {
        let payload = serialize_json(doc, "cached_lyrics")?;
        let now = now_epoch_ms();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO cached_lyrics (
                    track_fingerprint, lyric_doc_id, source_provider, payload_json, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(track_fingerprint) DO UPDATE SET
                    lyric_doc_id = excluded.lyric_doc_id,
                    source_provider = excluded.source_provider,
                    payload_json = excluded.payload_json,
                    updated_at_ms = excluded.updated_at_ms",
                params![
                    doc.track_fingerprint,
                    doc.id,
                    doc.source_provider,
                    payload,
                    now
                ],
            )
            .map_err(map_sqlite_err)?;
            Ok(())
        })
    }

    /// Removes cached lyrics for a single track fingerprint.
    pub fn invalidate_track_lyrics(&self, track_fingerprint: &str) -> CoreResult<()> {
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM cached_lyrics WHERE track_fingerprint = ?1",
                params![track_fingerprint],
            )
            .map_err(map_sqlite_err)?;
            Ok(())
        })
    }

    /// Fetches cached Japanese Furigana/Romaji annotations for a lyrics document and engine version.
    pub fn get_annotation(
        &self,
        lyric_doc_id: &str,
        annotator_version: &str,
    ) -> CoreResult<Option<AnnotationResult>> {
        self.with_conn(|conn| {
            let json: Option<String> = conn
                .query_row(
                    "SELECT payload_json FROM cached_annotations
                     WHERE lyric_doc_id = ?1 AND annotator_version = ?2",
                    params![lyric_doc_id, annotator_version],
                    |row| row.get(0),
                )
                .optional()
                .map_err(map_sqlite_err)?;

            deserialize_opt(json, "cached_annotations")
        })
    }

    /// Inserts or updates cached Japanese annotations.
    pub fn put_annotation(
        &self,
        annotator_version: &str,
        result: &AnnotationResult,
    ) -> CoreResult<()> {
        let payload = serialize_json(result, "cached_annotations")?;
        let now = now_epoch_ms();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO cached_annotations (
                    lyric_doc_id, annotator_version, payload_json, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(lyric_doc_id, annotator_version) DO UPDATE SET
                    payload_json = excluded.payload_json,
                    updated_at_ms = excluded.updated_at_ms",
                params![result.lyric_doc_id, annotator_version, payload, now],
            )
            .map_err(map_sqlite_err)?;
            Ok(())
        })
    }

    /// Fetches a cached whole-song [`TranslationResult`].
    pub fn get_translation(
        &self,
        lyric_doc_id: &str,
        target_lang: &str,
        provider_id: &str,
    ) -> CoreResult<Option<TranslationResult>> {
        self.with_conn(|conn| {
            let json: Option<String> = conn
                .query_row(
                    "SELECT payload_json FROM cached_translations
                     WHERE lyric_doc_id = ?1 AND target_lang = ?2 AND provider_id = ?3",
                    params![lyric_doc_id, target_lang, provider_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(map_sqlite_err)?;

            deserialize_opt(json, "cached_translations")
        })
    }

    /// Inserts or updates a cached whole-song [`TranslationResult`].
    pub fn put_translation(&self, result: &TranslationResult) -> CoreResult<()> {
        let payload = serialize_json(result, "cached_translations")?;
        let now = now_epoch_ms();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO cached_translations (
                    lyric_doc_id, target_lang, provider_id, payload_json, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(lyric_doc_id, target_lang, provider_id) DO UPDATE SET
                    payload_json = excluded.payload_json,
                    updated_at_ms = excluded.updated_at_ms",
                params![
                    result.lyric_doc_id,
                    result.target_lang,
                    result.provider_id,
                    payload,
                    now
                ],
            )
            .map_err(map_sqlite_err)?;
            Ok(())
        })
    }

    /// Fetches a cached LLM [`LineExplanation`].
    pub fn get_explanation(
        &self,
        lyric_doc_id: &str,
        line_index: u32,
        context_hash: &str,
        prompt_version: &str,
    ) -> CoreResult<Option<LineExplanation>> {
        self.with_conn(|conn| {
            let json: Option<String> = conn
                .query_row(
                    "SELECT payload_json FROM cached_explanations
                     WHERE lyric_doc_id = ?1 AND line_index = ?2
                       AND context_hash = ?3 AND prompt_version = ?4",
                    params![
                        lyric_doc_id,
                        i64::from(line_index),
                        context_hash,
                        prompt_version
                    ],
                    |row| row.get(0),
                )
                .optional()
                .map_err(map_sqlite_err)?;

            deserialize_opt(json, "cached_explanations")
        })
    }

    /// Inserts or updates a cached LLM [`LineExplanation`].
    pub fn put_explanation(
        &self,
        context_hash: &str,
        prompt_version: &str,
        explanation: &LineExplanation,
    ) -> CoreResult<()> {
        let payload = serialize_json(explanation, "cached_explanations")?;
        let now = now_epoch_ms();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO cached_explanations (
                    lyric_doc_id, line_index, context_hash, prompt_version, payload_json, updated_at_ms
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(lyric_doc_id, line_index, context_hash, prompt_version) DO UPDATE SET
                    payload_json = excluded.payload_json,
                    updated_at_ms = excluded.updated_at_ms",
                params![
                    explanation.lyric_doc_id,
                    i64::from(explanation.target_line_index),
                    context_hash,
                    prompt_version,
                    payload,
                    now
                ],
            )
            .map_err(map_sqlite_err)?;
            Ok(())
        })
    }

    /// Clears cached entries for the requested [`CacheScope`] and reclaims SQLite disk pages.
    ///
    /// When `scope == CacheScope::All`, temporary `*.part` download files inside `cache_dir`
    /// are also removed.
    pub fn clear(&self, scope: CacheScope) -> CoreResult<()> {
        self.with_conn(|conn| {
            match scope {
                CacheScope::All => {
                    conn.execute_batch(
                        "DELETE FROM cached_lyrics;
                         DELETE FROM cached_annotations;
                         DELETE FROM cached_translations;
                         DELETE FROM cached_explanations;",
                    )
                    .map_err(map_sqlite_err)?;
                }
                CacheScope::Lyrics => {
                    conn.execute("DELETE FROM cached_lyrics", [])
                        .map_err(map_sqlite_err)?;
                }
                CacheScope::Annotations => {
                    conn.execute("DELETE FROM cached_annotations", [])
                        .map_err(map_sqlite_err)?;
                }
                CacheScope::Translations => {
                    conn.execute("DELETE FROM cached_translations", [])
                        .map_err(map_sqlite_err)?;
                }
                CacheScope::Explanations => {
                    conn.execute("DELETE FROM cached_explanations", [])
                        .map_err(map_sqlite_err)?;
                }
            }
            // Compact the database file and checkpoint WAL so freed bytes show up immediately.
            let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;");
            Ok(())
        })?;

        if scope == CacheScope::All {
            cleanup_part_files(&self.cache_dir);
        }

        Ok(())
    }

    /// Executes `op` against a healthy SQLite connection, automatically recreating
    /// `cache.db` if the file or directory was externally deleted (e.g. Android Clear Cache).
    fn with_conn<T, F>(&self, op: F) -> CoreResult<T>
    where
        F: Fn(&Connection) -> CoreResult<T>,
    {
        let mut guard = self
            .conn
            .lock()
            .map_err(|_| CoreError::new(ErrorCode::StorageError, "Cache store lock poisoned"))?;

        // Detect external deletion (Android Clear Cache / OS cache eviction) even while open.
        if guard.is_none() || !self.db_path.exists() {
            *guard = None;
            let rebuilt = open_and_migrate(&self.cache_dir, &self.db_path)?;
            *guard = Some(rebuilt);
        }

        let first_attempt = match guard.as_ref() {
            Some(conn) => op(conn),
            None => Err(CoreError::new(
                ErrorCode::StorageError,
                "Cache SQLite connection unavailable",
            )),
        };

        match first_attempt {
            Ok(val) => Ok(val),
            Err(err) if !self.db_path.exists() || is_recoverable_cache_error(&err) => {
                // One-time transparent self-heal if cache.db was unlinked or moved mid-query.
                *guard = None;
                let rebuilt = open_and_migrate(&self.cache_dir, &self.db_path)?;
                let res = op(&rebuilt);
                *guard = Some(rebuilt);
                res
            }
            Err(err) => Err(err),
        }
    }
}

fn open_and_migrate(cache_dir: &Path, db_path: &Path) -> CoreResult<Connection> {
    fs::create_dir_all(cache_dir).map_err(|err| {
        CoreError::new(ErrorCode::StorageError, "Failed to create cache directory")
            .with_detail(err.to_string())
    })?;

    let conn = Connection::open(db_path).map_err(map_sqlite_err)?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA busy_timeout = 5000;",
    )
    .map_err(map_sqlite_err)?;

    let current_version: i32 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(map_sqlite_err)?;

    if current_version < CACHE_SCHEMA_VERSION {
        migrate_v1(&conn)?;
    }

    Ok(conn)
}

fn migrate_v1(conn: &Connection) -> CoreResult<()> {
    conn.execute_batch(
        "BEGIN;
         CREATE TABLE IF NOT EXISTS cached_lyrics (
             track_fingerprint TEXT PRIMARY KEY NOT NULL,
             lyric_doc_id TEXT NOT NULL,
             source_provider TEXT NOT NULL,
             payload_json TEXT NOT NULL,
             updated_at_ms INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_cached_lyrics_doc_id
             ON cached_lyrics(lyric_doc_id);

         CREATE TABLE IF NOT EXISTS cached_annotations (
             lyric_doc_id TEXT NOT NULL,
             annotator_version TEXT NOT NULL,
             payload_json TEXT NOT NULL,
             updated_at_ms INTEGER NOT NULL,
             PRIMARY KEY (lyric_doc_id, annotator_version)
         );

         CREATE TABLE IF NOT EXISTS cached_translations (
             lyric_doc_id TEXT NOT NULL,
             target_lang TEXT NOT NULL,
             provider_id TEXT NOT NULL,
             payload_json TEXT NOT NULL,
             updated_at_ms INTEGER NOT NULL,
             PRIMARY KEY (lyric_doc_id, target_lang, provider_id)
         );

         CREATE TABLE IF NOT EXISTS cached_explanations (
             lyric_doc_id TEXT NOT NULL,
             line_index INTEGER NOT NULL,
             context_hash TEXT NOT NULL,
             prompt_version TEXT NOT NULL,
             payload_json TEXT NOT NULL,
             updated_at_ms INTEGER NOT NULL,
             PRIMARY KEY (lyric_doc_id, line_index, context_hash, prompt_version)
         );

         PRAGMA user_version = 1;
         COMMIT;",
    )
    .map_err(map_sqlite_err)?;
    Ok(())
}

fn cleanup_part_files(cache_dir: &Path) {
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("part") {
            let _ = fs::remove_file(path);
        }
    }
}

fn is_recoverable_cache_error(err: &CoreError) -> bool {
    err.code == ErrorCode::StorageError
        && err.detail.as_deref().is_some_and(|d| {
            d.contains("readonly database")
                || d.contains("attempt to write a readonly database")
                || d.contains("unable to open database file")
                || d.contains("no such table")
        })
}

fn serialize_json<T: serde::Serialize>(value: &T, table: &str) -> CoreResult<String> {
    serde_json::to_string(value).map_err(|err| {
        CoreError::new(
            ErrorCode::StorageError,
            format!("Failed to serialize payload for {table}"),
        )
        .with_detail(err.to_string())
    })
}

fn deserialize_opt<T: serde::de::DeserializeOwned>(
    raw: Option<String>,
    table: &str,
) -> CoreResult<Option<T>> {
    match raw {
        None => Ok(None),
        Some(json) => serde_json::from_str(&json).map(Some).map_err(|err| {
            CoreError::new(
                ErrorCode::StorageError,
                format!("Failed to deserialize cached payload from {table}"),
            )
            .with_detail(err.to_string())
        }),
    }
}

fn map_sqlite_err(err: rusqlite::Error) -> CoreError {
    CoreError::new(ErrorCode::StorageError, "Cache SQLite operation failed")
        .with_detail(err.to_string())
}

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}
