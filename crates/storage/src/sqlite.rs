use std::path::Path;
use std::sync::Mutex;

use chaptune_core::{
    AppError, ErrorCode, LibraryVideo, MetadataStore, ResolvedVideo, Settings, Track, Video,
    VideoDetail,
};
use rusqlite::{params, Connection, OptionalExtension};

const CURRENT_SCHEMA_VERSION: i64 = 1;

pub struct SqliteStore {
    conn: Mutex<Connection>,
}

impl SqliteStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, AppError> {
        let conn = Connection::open(path).map_err(storage_error)?;
        Self::from_connection(conn)
    }

    pub fn open_in_memory() -> Result<Self, AppError> {
        let conn = Connection::open_in_memory().map_err(storage_error)?;
        Self::from_connection(conn)
    }

    fn from_connection(conn: Connection) -> Result<Self, AppError> {
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(storage_error)?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;",
        )
        .map_err(storage_error)?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<(), AppError> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(storage_error)?;
        if version > CURRENT_SCHEMA_VERSION {
            return Err(AppError::new(ErrorCode::StorageError)
                .with_message("本地数据由较新版本创建，请升级应用"));
        }
        if version == 0 {
            let tx = conn.transaction().map_err(storage_error)?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS videos (
                    id               TEXT    PRIMARY KEY NOT NULL,
                    source           TEXT    NOT NULL,
                    source_video_id  TEXT    NOT NULL,
                    title            TEXT    NOT NULL,
                    duration_ms      INTEGER NOT NULL CHECK (duration_ms > 0),
                    page_count       INTEGER NOT NULL CHECK (page_count >= 1),
                    fetched_at_ms    INTEGER NOT NULL,
                    created_at_ms    INTEGER NOT NULL,
                    updated_at_ms    INTEGER NOT NULL,
                    UNIQUE (source, source_video_id)
                );
                CREATE TABLE IF NOT EXISTS tracks (
                    id               TEXT    PRIMARY KEY NOT NULL,
                    video_id         TEXT    NOT NULL REFERENCES videos(id) ON DELETE CASCADE,
                    source_video_id  TEXT    NOT NULL,
                    page_no          INTEGER NOT NULL CHECK (page_no >= 1),
                    cid              INTEGER NOT NULL,
                    title            TEXT    NOT NULL,
                    start_ms         INTEGER NOT NULL CHECK (start_ms >= 0),
                    end_ms           INTEGER NOT NULL CHECK (end_ms > start_ms),
                    order_index      INTEGER NOT NULL CHECK (order_index >= 0),
                    strategy         TEXT    NOT NULL CHECK (strategy IN ('chapter', 'page', 'single')),
                    UNIQUE (video_id, order_index)
                );
                CREATE INDEX IF NOT EXISTS idx_videos_fetched_at
                    ON videos (fetched_at_ms DESC);
                CREATE INDEX IF NOT EXISTS idx_tracks_video_order
                    ON tracks (video_id, order_index);
                CREATE INDEX IF NOT EXISTS idx_tracks_video_page
                    ON tracks (video_id, page_no, start_ms);
                CREATE TABLE IF NOT EXISTS settings (
                    key            TEXT PRIMARY KEY NOT NULL,
                    value          TEXT NOT NULL,
                    updated_at_ms  INTEGER NOT NULL
                );
                PRAGMA user_version = 1;",
            )
            .map_err(storage_error)?;
            tx.execute(
                "INSERT INTO settings (key, value, updated_at_ms)
                 VALUES ('autoplay_next', 'true', ?1)
                 ON CONFLICT(key) DO NOTHING",
                params![now_ms()],
            )
            .map_err(storage_error)?;
            tx.commit().map_err(storage_error)?;
        }
        Ok(())
    }
}

impl MetadataStore for SqliteStore {
    fn upsert_resolved(&self, resolved: &ResolvedVideo) -> Result<(), AppError> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let tx = conn.transaction().map_err(storage_error)?;
        let now = now_ms();

        tx.execute(
            "INSERT INTO videos
                (id, source, source_video_id, title, duration_ms, page_count,
                 fetched_at_ms, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)
             ON CONFLICT(source, source_video_id) DO UPDATE SET
                title = excluded.title,
                duration_ms = excluded.duration_ms,
                page_count = excluded.page_count,
                fetched_at_ms = excluded.fetched_at_ms,
                updated_at_ms = excluded.updated_at_ms",
            params![
                resolved.video.id,
                resolved.video.source,
                resolved.video.source_video_id,
                resolved.video.title,
                resolved.video.duration_ms,
                resolved.video.page_count,
                resolved.video.fetched_at_ms,
                now,
            ],
        )
        .map_err(storage_error)?;

        let actual_id: String = tx
            .query_row(
                "SELECT id FROM videos WHERE source = ?1 AND source_video_id = ?2",
                params![resolved.video.source, resolved.video.source_video_id],
                |row| row.get(0),
            )
            .map_err(storage_error)?;
        if actual_id != resolved.video.id {
            return Err(
                AppError::new(ErrorCode::StorageError).with_message("视频 ID 不一致，请重新解析")
            );
        }

        tx.execute("DELETE FROM tracks WHERE video_id = ?1", params![actual_id])
            .map_err(storage_error)?;

        for track in &resolved.tracks {
            if track.video_id != actual_id {
                return Err(AppError::new(ErrorCode::StorageError)
                    .with_message("曲目归属不一致，请重新解析"));
            }
            tx.execute(
                "INSERT INTO tracks
                    (id, video_id, source_video_id, page_no, cid, title,
                     start_ms, end_ms, order_index, strategy)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    track.id,
                    track.video_id,
                    track.source_video_id,
                    track.page_no,
                    track.cid,
                    track.title,
                    track.start_ms,
                    track.end_ms,
                    track.order_index,
                    track.strategy.as_str(),
                ],
            )
            .map_err(storage_error)?;
        }

        tx.commit().map_err(storage_error)?;
        Ok(())
    }

    fn list_videos(&self) -> Result<Vec<LibraryVideo>, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let mut stmt = conn
            .prepare(
                "SELECT v.id, v.source, v.source_video_id, v.title, v.duration_ms,
                        v.page_count, v.fetched_at_ms, COUNT(t.id)
                 FROM videos v
                 LEFT JOIN tracks t ON t.video_id = v.id
                 GROUP BY v.id
                 ORDER BY v.fetched_at_ms DESC, v.id ASC",
            )
            .map_err(storage_error)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(LibraryVideo {
                    video: Video {
                        id: row.get(0)?,
                        source: row.get(1)?,
                        source_video_id: row.get(2)?,
                        title: row.get(3)?,
                        duration_ms: row.get(4)?,
                        page_count: row.get(5)?,
                        fetched_at_ms: row.get(6)?,
                    },
                    track_count: row.get::<_, i64>(7)? as u32,
                })
            })
            .map_err(storage_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_error)
    }

    fn get_video(&self, video_id: &str) -> Result<Option<VideoDetail>, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let video = conn
            .query_row(
                "SELECT id, source, source_video_id, title, duration_ms, page_count, fetched_at_ms
                 FROM videos WHERE id = ?1",
                params![video_id],
                |row| {
                    Ok(Video {
                        id: row.get(0)?,
                        source: row.get(1)?,
                        source_video_id: row.get(2)?,
                        title: row.get(3)?,
                        duration_ms: row.get(4)?,
                        page_count: row.get(5)?,
                        fetched_at_ms: row.get(6)?,
                    })
                },
            )
            .optional()
            .map_err(storage_error)?;
        let Some(video) = video else {
            return Ok(None);
        };
        let mut stmt = conn
            .prepare(
                "SELECT id, video_id, source_video_id, page_no, cid, title,
                        start_ms, end_ms, order_index, strategy
                 FROM tracks WHERE video_id = ?1 ORDER BY order_index ASC",
            )
            .map_err(storage_error)?;
        let tracks = stmt
            .query_map(params![video_id], map_track)
            .map_err(storage_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage_error)?;
        Ok(Some(VideoDetail { video, tracks }))
    }

    fn get_track(&self, track_id: &str) -> Result<Option<Track>, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        conn.query_row(
            "SELECT id, video_id, source_video_id, page_no, cid, title,
                    start_ms, end_ms, order_index, strategy
             FROM tracks WHERE id = ?1",
            params![track_id],
            map_track,
        )
        .optional()
        .map_err(storage_error)
    }

    fn get_settings(&self) -> Result<Settings, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let value: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'autoplay_next'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage_error)?;
        Ok(Settings {
            autoplay_next: value.as_deref().map(|v| v != "false").unwrap_or(true),
        })
    }

    fn set_autoplay_next(&self, enabled: bool) -> Result<Settings, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        conn.execute(
            "INSERT INTO settings (key, value, updated_at_ms)
             VALUES ('autoplay_next', ?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at_ms = excluded.updated_at_ms",
            params![if enabled { "true" } else { "false" }, now_ms()],
        )
        .map_err(storage_error)?;
        Ok(Settings {
            autoplay_next: enabled,
        })
    }

    fn integrity_check(&self) -> Result<(), AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let result: String = conn
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .map_err(storage_error)?;
        if result != "ok" {
            return Err(
                AppError::new(ErrorCode::StorageError).with_message("本地数据库完整性检查失败")
            );
        }
        let mut stmt = conn
            .prepare("PRAGMA foreign_key_check")
            .map_err(storage_error)?;
        let has_orphan = stmt
            .query_map([], |_| Ok(()))
            .map_err(storage_error)?
            .next()
            .transpose()
            .map_err(storage_error)?
            .is_some();
        if has_orphan {
            return Err(
                AppError::new(ErrorCode::StorageError).with_message("本地数据库存在孤立曲目")
            );
        }
        Ok(())
    }
}

fn map_track(row: &rusqlite::Row<'_>) -> rusqlite::Result<Track> {
    let strategy: String = row.get(9)?;
    let strategy = match strategy.as_str() {
        "chapter" => chaptune_core::TrackStrategy::Chapter,
        "page" => chaptune_core::TrackStrategy::Page,
        "single" => chaptune_core::TrackStrategy::Single,
        _ => chaptune_core::TrackStrategy::Single,
    };
    Ok(Track {
        id: row.get(0)?,
        video_id: row.get(1)?,
        source_video_id: row.get(2)?,
        page_no: row.get(3)?,
        cid: row.get(4)?,
        title: row.get(5)?,
        start_ms: row.get(6)?,
        end_ms: row.get(7)?,
        order_index: row.get(8)?,
        strategy,
    })
}

fn storage_error(error: impl std::fmt::Display) -> AppError {
    let _ = error;
    AppError::new(ErrorCode::StorageError)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
