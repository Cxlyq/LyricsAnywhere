//! Protected persistent SQLite user-data store (`{data_dir}/userdata.db`).
//!
//! Physically isolated from `cache.db` with zero cross-database foreign keys so
//! OS cache eviction (e.g. Android "Clear Cache") can never erase per-track timing
//! offsets, preferred lyrics providers, or user-imported `.lrc` files.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use lyrics_types::{
    CoreError, CoreResult, ErrorCode, LyricDocument, ManualLyricsSummary, RubySegment,
    UserAnnotationOverride, UserTranslationOverride,
};
use rusqlite::{params, Connection, OptionalExtension};

const USERDATA_DB_FILENAME: &str = "userdata.db";
const USERDATA_SCHEMA_VERSION: i32 = 3;

/// Per-track persistent user preferences stored inside `userdata.db`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackPreference {
    /// Logical fingerprint identifying the track.
    pub track_fingerprint: String,
    /// Persistent timing offset in milliseconds (`+` shifts lyrics earlier, `-` delays).
    pub offset_ms: i64,
    /// Optional user-pinned lyrics provider ID for this track.
    pub preferred_provider: Option<String>,
    /// Last modification timestamp in UTC epoch milliseconds.
    pub updated_at_ms: i64,
}

/// Thread-safe persistent SQLite store for user-authored and user-tuned data.
pub struct UserDataStore {
    db_path: PathBuf,
    conn: Mutex<Connection>,
}

impl UserDataStore {
    /// Opens (or creates) `{data_dir}/userdata.db` and applies pending schema migrations.
    pub fn open(data_dir: impl Into<PathBuf>) -> CoreResult<Self> {
        let data_dir = data_dir.into();
        fs::create_dir_all(&data_dir).map_err(|err| {
            CoreError::new(
                ErrorCode::StorageError,
                "Failed to create persistent user data directory",
            )
            .with_detail(err.to_string())
        })?;

        let db_path = data_dir.join(USERDATA_DB_FILENAME);
        let conn = Connection::open(&db_path).map_err(map_sqlite_err)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;
             PRAGMA busy_timeout = 5000;",
        )
        .map_err(map_sqlite_err)?;

        let current_version: i32 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(map_sqlite_err)?;

        if current_version < 1 {
            migrate_v1(&conn)?;
        }
        if current_version < 2 {
            migrate_v2(&conn)?;
        }
        if current_version < USERDATA_SCHEMA_VERSION {
            migrate_v3(&conn)?;
        }

        Ok(Self {
            db_path,
            conn: Mutex::new(conn),
        })
    }

    /// Returns the filesystem path to `userdata.db`.
    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    /// Retrieves persisted preferences for a track, if any exist.
    pub fn get_track_preference(
        &self,
        track_fingerprint: &str,
    ) -> CoreResult<Option<TrackPreference>> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT track_fingerprint, offset_ms, preferred_provider, updated_at_ms
             FROM track_preferences
             WHERE track_fingerprint = ?1",
            params![track_fingerprint],
            |row| {
                Ok(TrackPreference {
                    track_fingerprint: row.get(0)?,
                    offset_ms: row.get(1)?,
                    preferred_provider: row.get(2)?,
                    updated_at_ms: row.get(3)?,
                })
            },
        )
        .optional()
        .map_err(map_sqlite_err)
    }

    /// Persists the timing offset (`offset_ms`) for a track without clobbering `preferred_provider`.
    pub fn set_track_offset(&self, track_fingerprint: &str, offset_ms: i64) -> CoreResult<()> {
        let conn = self.lock_conn()?;
        let now = now_epoch_ms();
        conn.execute(
            "INSERT INTO track_preferences (
                track_fingerprint, offset_ms, preferred_provider, updated_at_ms
             ) VALUES (?1, ?2, NULL, ?3)
             ON CONFLICT(track_fingerprint) DO UPDATE SET
                offset_ms = excluded.offset_ms,
                updated_at_ms = excluded.updated_at_ms",
            params![track_fingerprint, offset_ms, now],
        )
        .map_err(map_sqlite_err)?;
        Ok(())
    }

    /// Persists or clears the user-pinned lyrics provider for a track without clobbering `offset_ms`.
    pub fn set_preferred_provider(
        &self,
        track_fingerprint: &str,
        preferred_provider: Option<&str>,
    ) -> CoreResult<()> {
        let conn = self.lock_conn()?;
        let now = now_epoch_ms();
        conn.execute(
            "INSERT INTO track_preferences (
                track_fingerprint, offset_ms, preferred_provider, updated_at_ms
             ) VALUES (?1, 0, ?2, ?3)
             ON CONFLICT(track_fingerprint) DO UPDATE SET
                preferred_provider = excluded.preferred_provider,
                updated_at_ms = excluded.updated_at_ms",
            params![track_fingerprint, preferred_provider, now],
        )
        .map_err(map_sqlite_err)?;
        Ok(())
    }

    /// Retrieves user-imported manual lyrics for a track, if present.
    pub fn get_manual_lyrics(&self, track_fingerprint: &str) -> CoreResult<Option<LyricDocument>> {
        let conn = self.lock_conn()?;
        let json: Option<String> = conn
            .query_row(
                "SELECT lyric_doc_json FROM manual_lyrics WHERE track_fingerprint = ?1",
                params![track_fingerprint],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_sqlite_err)?;

        match json {
            None => Ok(None),
            Some(raw) => serde_json::from_str(&raw).map(Some).map_err(|err| {
                CoreError::new(
                    ErrorCode::StorageError,
                    "Failed to deserialize manual lyrics from userdata.db",
                )
                .with_detail(err.to_string())
            }),
        }
    }

    /// Persists user-imported manual lyrics (highest priority L0 source).
    pub fn put_manual_lyrics(&self, doc: &LyricDocument) -> CoreResult<()> {
        self.put_manual_lyrics_with_meta(doc, None, None)
    }

    /// Persists user-imported manual lyrics along with human-readable title/artist metadata.
    pub fn put_manual_lyrics_with_meta(
        &self,
        doc: &LyricDocument,
        title: Option<&str>,
        artist: Option<&str>,
    ) -> CoreResult<()> {
        let payload = serde_json::to_string(doc).map_err(|err| {
            CoreError::new(
                ErrorCode::StorageError,
                "Failed to serialize manual lyrics for userdata.db",
            )
            .with_detail(err.to_string())
        })?;
        let now = now_epoch_ms();
        let clean_title = title.map(str::trim).filter(|s| !s.is_empty());
        let clean_artist = artist.map(str::trim).filter(|s| !s.is_empty());
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO manual_lyrics (track_fingerprint, lyric_doc_json, title, artist, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(track_fingerprint) DO UPDATE SET
                lyric_doc_json = excluded.lyric_doc_json,
                title = COALESCE(excluded.title, manual_lyrics.title),
                artist = COALESCE(excluded.artist, manual_lyrics.artist),
                updated_at_ms = excluded.updated_at_ms",
            params![doc.track_fingerprint, payload, clean_title, clean_artist, now],
        )
        .map_err(map_sqlite_err)?;
        Ok(())
    }

    /// Lists all user-imported manual lyrics stored in `userdata.db`, newest first.
    pub fn list_manual_lyrics(&self) -> CoreResult<Vec<ManualLyricsSummary>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT track_fingerprint, lyric_doc_json, title, artist, updated_at_ms
                 FROM manual_lyrics
                 ORDER BY updated_at_ms DESC",
            )
            .map_err(map_sqlite_err)?;

        let rows = stmt
            .query_map([], |row| {
                let fp: String = row.get(0)?;
                let raw_json: String = row.get(1)?;
                let title: Option<String> = row.get(2)?;
                let artist: Option<String> = row.get(3)?;
                let updated_at_ms: i64 = row.get(4)?;
                Ok((fp, raw_json, title, artist, updated_at_ms))
            })
            .map_err(map_sqlite_err)?;

        let mut summaries = Vec::new();
        for row in rows {
            let (track_fingerprint, raw_json, title, artist, updated_at_ms) =
                row.map_err(map_sqlite_err)?;
            let doc: LyricDocument = serde_json::from_str(&raw_json).map_err(|err| {
                CoreError::new(
                    ErrorCode::StorageError,
                    "Failed to deserialize manual lyrics summary from userdata.db",
                )
                .with_detail(err.to_string())
            })?;
            summaries.push(ManualLyricsSummary {
                track_fingerprint,
                title,
                artist,
                is_synced: doc.is_synced,
                line_count: u32::try_from(doc.lines.len()).unwrap_or(u32::MAX),
                updated_at_ms,
            });
        }
        Ok(summaries)
    }

    /// Deletes user-imported manual lyrics for a track.
    pub fn delete_manual_lyrics(&self, track_fingerprint: &str) -> CoreResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "DELETE FROM manual_lyrics WHERE track_fingerprint = ?1",
            params![track_fingerprint],
        )
        .map_err(map_sqlite_err)?;
        Ok(())
    }

    /// Retrieves all user-edited Furigana/Romaji overrides for `lyric_doc_id`.
    pub fn get_user_annotation_overrides(
        &self,
        lyric_doc_id: &str,
    ) -> CoreResult<Vec<UserAnnotationOverride>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT line_index, segments_json, full_romaji
                 FROM user_annotation_overrides
                 WHERE lyric_doc_id = ?1
                 ORDER BY line_index ASC",
            )
            .map_err(map_sqlite_err)?;

        let rows = stmt
            .query_map(params![lyric_doc_id], |row| {
                let line_idx: i64 = row.get(0)?;
                let segs_json: String = row.get(1)?;
                let full_romaji: Option<String> = row.get(2)?;
                Ok((line_idx, segs_json, full_romaji))
            })
            .map_err(map_sqlite_err)?;

        let mut out = Vec::new();
        for row in rows {
            let (line_idx, segs_json, full_romaji) = row.map_err(map_sqlite_err)?;
            let segments: Vec<RubySegment> = serde_json::from_str(&segs_json).map_err(|err| {
                CoreError::new(
                    ErrorCode::StorageError,
                    "Failed to deserialize user annotation override from userdata.db",
                )
                .with_detail(err.to_string())
            })?;
            out.push(UserAnnotationOverride {
                lyric_doc_id: lyric_doc_id.to_string(),
                line_index: u32::try_from(line_idx.max(0)).unwrap_or(0),
                segments,
                full_romaji,
            });
        }
        Ok(out)
    }

    /// Persists a user-edited Furigana/Romaji override in `userdata.db`.
    pub fn put_user_annotation_override(&self, item: &UserAnnotationOverride) -> CoreResult<()> {
        let segs_json = serde_json::to_string(&item.segments).map_err(|err| {
            CoreError::new(
                ErrorCode::StorageError,
                "Failed to serialize user annotation override",
            )
            .with_detail(err.to_string())
        })?;
        let full_romaji = item
            .full_romaji
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let now = now_epoch_ms();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO user_annotation_overrides (
                lyric_doc_id, line_index, segments_json, full_romaji, updated_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(lyric_doc_id, line_index) DO UPDATE SET
                segments_json = excluded.segments_json,
                full_romaji = excluded.full_romaji,
                updated_at_ms = excluded.updated_at_ms",
            params![
                item.lyric_doc_id,
                i64::from(item.line_index),
                segs_json,
                full_romaji,
                now
            ],
        )
        .map_err(map_sqlite_err)?;
        Ok(())
    }

    /// Removes a user-edited Furigana/Romaji override for a single line.
    pub fn delete_user_annotation_override(
        &self,
        lyric_doc_id: &str,
        line_index: u32,
    ) -> CoreResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "DELETE FROM user_annotation_overrides
             WHERE lyric_doc_id = ?1 AND line_index = ?2",
            params![lyric_doc_id, i64::from(line_index)],
        )
        .map_err(map_sqlite_err)?;
        Ok(())
    }

    /// Retrieves all user-edited translation overrides for `(lyric_doc_id, target_lang)`.
    pub fn get_user_translation_overrides(
        &self,
        lyric_doc_id: &str,
        target_lang: &str,
    ) -> CoreResult<Vec<UserTranslationOverride>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT line_index, text
                 FROM user_translation_overrides
                 WHERE lyric_doc_id = ?1 AND target_lang = ?2
                 ORDER BY line_index ASC",
            )
            .map_err(map_sqlite_err)?;

        let rows = stmt
            .query_map(params![lyric_doc_id, target_lang], |row| {
                let line_idx: i64 = row.get(0)?;
                let text: String = row.get(1)?;
                Ok((line_idx, text))
            })
            .map_err(map_sqlite_err)?;

        let mut out = Vec::new();
        for row in rows {
            let (line_idx, text) = row.map_err(map_sqlite_err)?;
            out.push(UserTranslationOverride {
                lyric_doc_id: lyric_doc_id.to_string(),
                target_lang: target_lang.to_string(),
                line_index: u32::try_from(line_idx.max(0)).unwrap_or(0),
                text,
            });
        }
        Ok(out)
    }

    /// Persists a user-edited line translation override in `userdata.db`.
    pub fn put_user_translation_override(&self, item: &UserTranslationOverride) -> CoreResult<()> {
        let now = now_epoch_ms();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO user_translation_overrides (
                lyric_doc_id, target_lang, line_index, text, updated_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(lyric_doc_id, target_lang, line_index) DO UPDATE SET
                text = excluded.text,
                updated_at_ms = excluded.updated_at_ms",
            params![
                item.lyric_doc_id,
                item.target_lang,
                i64::from(item.line_index),
                item.text,
                now
            ],
        )
        .map_err(map_sqlite_err)?;
        Ok(())
    }

    /// Removes a user-edited line translation override for a single line.
    pub fn delete_user_translation_override(
        &self,
        lyric_doc_id: &str,
        target_lang: &str,
        line_index: u32,
    ) -> CoreResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "DELETE FROM user_translation_overrides
             WHERE lyric_doc_id = ?1 AND target_lang = ?2 AND line_index = ?3",
            params![lyric_doc_id, target_lang, i64::from(line_index)],
        )
        .map_err(map_sqlite_err)?;
        Ok(())
    }

    /// Copies untouched user annotation & translation overrides when a lyric document is forked
    /// to a new content hash (e.g. after editing the text of one line), optionally skipping
    /// `skip_annotation_line` whose text changed.
    pub fn copy_overrides_to_doc(
        &self,
        old_doc_id: &str,
        new_doc_id: &str,
        skip_annotation_line: Option<u32>,
    ) -> CoreResult<()> {
        if old_doc_id == new_doc_id {
            return Ok(());
        }
        let now = now_epoch_ms();
        let conn = self.lock_conn()?;
        if let Some(skip_idx) = skip_annotation_line {
            conn.execute(
                "INSERT OR IGNORE INTO user_annotation_overrides (
                    lyric_doc_id, line_index, segments_json, full_romaji, updated_at_ms
                 )
                 SELECT ?2, line_index, segments_json, full_romaji, ?3
                 FROM user_annotation_overrides
                 WHERE lyric_doc_id = ?1 AND line_index != ?4",
                params![old_doc_id, new_doc_id, now, i64::from(skip_idx)],
            )
            .map_err(map_sqlite_err)?;
        } else {
            conn.execute(
                "INSERT OR IGNORE INTO user_annotation_overrides (
                    lyric_doc_id, line_index, segments_json, full_romaji, updated_at_ms
                 )
                 SELECT ?2, line_index, segments_json, full_romaji, ?3
                 FROM user_annotation_overrides
                 WHERE lyric_doc_id = ?1",
                params![old_doc_id, new_doc_id, now],
            )
            .map_err(map_sqlite_err)?;
        }

        conn.execute(
            "INSERT OR IGNORE INTO user_translation_overrides (
                lyric_doc_id, target_lang, line_index, text, updated_at_ms
             )
             SELECT ?2, target_lang, line_index, text, ?3
             FROM user_translation_overrides
             WHERE lyric_doc_id = ?1",
            params![old_doc_id, new_doc_id, now],
        )
        .map_err(map_sqlite_err)?;
        Ok(())
    }

    fn lock_conn(&self) -> CoreResult<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| CoreError::new(ErrorCode::StorageError, "UserData store lock poisoned"))
    }
}

fn migrate_v1(conn: &Connection) -> CoreResult<()> {
    conn.execute_batch(
        "BEGIN;
         CREATE TABLE IF NOT EXISTS track_preferences (
             track_fingerprint TEXT PRIMARY KEY NOT NULL,
             offset_ms INTEGER NOT NULL DEFAULT 0,
             preferred_provider TEXT,
             updated_at_ms INTEGER NOT NULL
         );

         CREATE TABLE IF NOT EXISTS manual_lyrics (
             track_fingerprint TEXT PRIMARY KEY NOT NULL,
             lyric_doc_json TEXT NOT NULL,
             updated_at_ms INTEGER NOT NULL
         );

         PRAGMA user_version = 1;
         COMMIT;",
    )
    .map_err(map_sqlite_err)?;
    Ok(())
}

fn migrate_v2(conn: &Connection) -> CoreResult<()> {
    let mut existing_cols = Vec::new();
    {
        let mut stmt = conn
            .prepare("PRAGMA table_info(manual_lyrics)")
            .map_err(map_sqlite_err)?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(map_sqlite_err)?;
        for col in rows {
            existing_cols.push(col.map_err(map_sqlite_err)?);
        }
    }

    conn.execute_batch("BEGIN;").map_err(map_sqlite_err)?;
    if !existing_cols.iter().any(|c| c == "title") {
        conn.execute("ALTER TABLE manual_lyrics ADD COLUMN title TEXT", [])
            .map_err(map_sqlite_err)?;
    }
    if !existing_cols.iter().any(|c| c == "artist") {
        conn.execute("ALTER TABLE manual_lyrics ADD COLUMN artist TEXT", [])
            .map_err(map_sqlite_err)?;
    }
    conn.execute_batch("PRAGMA user_version = 2; COMMIT;")
        .map_err(map_sqlite_err)?;
    Ok(())
}

fn migrate_v3(conn: &Connection) -> CoreResult<()> {
    conn.execute_batch(
        "BEGIN;
         CREATE TABLE IF NOT EXISTS user_annotation_overrides (
             lyric_doc_id TEXT NOT NULL,
             line_index INTEGER NOT NULL,
             segments_json TEXT NOT NULL,
             full_romaji TEXT,
             updated_at_ms INTEGER NOT NULL,
             PRIMARY KEY (lyric_doc_id, line_index)
         );

         CREATE TABLE IF NOT EXISTS user_translation_overrides (
             lyric_doc_id TEXT NOT NULL,
             target_lang TEXT NOT NULL,
             line_index INTEGER NOT NULL,
             text TEXT NOT NULL,
             updated_at_ms INTEGER NOT NULL,
             PRIMARY KEY (lyric_doc_id, target_lang, line_index)
         );

         PRAGMA user_version = 3;
         COMMIT;",
    )
    .map_err(map_sqlite_err)?;
    Ok(())
}

fn map_sqlite_err(err: rusqlite::Error) -> CoreError {
    CoreError::new(ErrorCode::StorageError, "UserData SQLite operation failed")
        .with_detail(err.to_string())
}

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}
