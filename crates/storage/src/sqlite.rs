use std::path::Path;
use std::sync::Mutex;

use chaptune_core::{
    ids::playlist_id, AppError, ErrorCode, LibraryVideo, MetadataStore, MoveDirection, Playlist,
    PlaylistDetail, PlaylistItem, ResolvedVideo, SavedTrack, Settings, Track, TrackStrategy, Video,
    VideoDetail, WatchRecord, WatchSource,
};
use rusqlite::{params, Connection, OptionalExtension};

const CURRENT_SCHEMA_VERSION: i64 = 3;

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
        // D-01：完整性检查下沉到构造入口，任何调用方都不可能忘记执行。
        // 失败按 STORAGE_ERROR 上抛，启动路径据此降级为 UnavailableStore，绝不删库重建。
        store.integrity_check()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<(), AppError> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let mut version: i64 = conn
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
            version = 1;
        }
        if version < 2 {
            let tx = conn.transaction().map_err(storage_error)?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS saved_tracks (
                    track_id          TEXT    PRIMARY KEY NOT NULL,
                    video_id          TEXT    NOT NULL,
                    source_video_id   TEXT    NOT NULL,
                    video_title       TEXT    NOT NULL,
                    page_no           INTEGER NOT NULL CHECK (page_no >= 1),
                    cid               INTEGER NOT NULL,
                    title             TEXT    NOT NULL,
                    custom_title      TEXT,
                    start_ms          INTEGER NOT NULL CHECK (start_ms >= 0),
                    end_ms            INTEGER NOT NULL CHECK (end_ms > start_ms),
                    order_index       INTEGER NOT NULL CHECK (order_index >= 0),
                    strategy          TEXT    NOT NULL CHECK (strategy IN ('chapter', 'page', 'single')),
                    favorited_at_ms   INTEGER,
                    created_at_ms     INTEGER NOT NULL,
                    updated_at_ms     INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_saved_tracks_favorite
                    ON saved_tracks (favorited_at_ms DESC);
                CREATE TABLE IF NOT EXISTS playlists (
                    id               TEXT    PRIMARY KEY NOT NULL,
                    name             TEXT    NOT NULL,
                    created_at_ms    INTEGER NOT NULL,
                    updated_at_ms    INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS playlist_items (
                    playlist_id      TEXT    NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
                    track_id         TEXT    NOT NULL REFERENCES saved_tracks(track_id)
                                             ON UPDATE CASCADE ON DELETE CASCADE,
                    position         INTEGER NOT NULL CHECK (position >= 0),
                    added_at_ms      INTEGER NOT NULL,
                    PRIMARY KEY (playlist_id, track_id)
                );
                CREATE INDEX IF NOT EXISTS idx_playlist_items_order
                    ON playlist_items (playlist_id, position, added_at_ms);
                PRAGMA user_version = 2;",
            )
            .map_err(storage_error)?;
            tx.commit().map_err(storage_error)?;
        }
        if version < 3 {
            let tx = conn.transaction().map_err(storage_error)?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS watch_records (
                    bvid             TEXT    NOT NULL,
                    page_no          INTEGER NOT NULL CHECK (page_no >= 1),
                    author_mid       INTEGER,
                    title            TEXT    NOT NULL,
                    author           TEXT    NOT NULL,
                    cover_url        TEXT,
                    duration_ms      INTEGER NOT NULL CHECK (duration_ms >= 0),
                    position_ms      INTEGER NOT NULL CHECK (position_ms >= 0),
                    furthest_ms      INTEGER NOT NULL CHECK (furthest_ms >= 0),
                    source           TEXT    NOT NULL,
                    viewed_at_ms     INTEGER NOT NULL,
                    updated_at_ms    INTEGER NOT NULL,
                    PRIMARY KEY (bvid, page_no)
                );
                CREATE INDEX IF NOT EXISTS idx_watch_records_viewed
                    ON watch_records (viewed_at_ms DESC);
                CREATE INDEX IF NOT EXISTS idx_watch_records_mid
                    ON watch_records (author_mid, viewed_at_ms DESC);
                PRAGMA user_version = 3;",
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

        reconcile_saved_tracks(&tx, resolved, now)?;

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
                "SELECT t.id, t.video_id, t.source_video_id, t.page_no, t.cid, t.title,
                        st.custom_title, t.start_ms, t.end_ms, t.order_index, t.strategy
                 FROM tracks t
                 LEFT JOIN saved_tracks st ON st.track_id = t.id
                 WHERE t.video_id = ?1
                 ORDER BY t.order_index ASC",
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
            "SELECT t.id, t.video_id, t.source_video_id, t.page_no, t.cid, t.title,
                    st.custom_title, t.start_ms, t.end_ms, t.order_index, t.strategy
             FROM tracks t
             LEFT JOIN saved_tracks st ON st.track_id = t.id
             WHERE t.id = ?1",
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

    fn list_favorites(&self) -> Result<Vec<SavedTrack>, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let mut stmt = conn
            .prepare(
                "SELECT st.track_id, st.video_id, st.source_video_id, st.video_title,
                        st.page_no, st.cid, st.title, st.custom_title, st.start_ms,
                        st.end_ms, st.order_index, st.strategy,
                        st.favorited_at_ms IS NOT NULL,
                        EXISTS (SELECT 1 FROM tracks t WHERE t.id = st.track_id),
                        st.created_at_ms, st.updated_at_ms
                 FROM saved_tracks st
                 WHERE st.favorited_at_ms IS NOT NULL
                 ORDER BY st.favorited_at_ms DESC, st.updated_at_ms DESC",
            )
            .map_err(storage_error)?;
        let rows = stmt.query_map([], map_saved_track).map_err(storage_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_error)
    }

    fn set_favorite(&self, track_id: &str, favorite: bool) -> Result<SavedTrack, AppError> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let tx = conn.transaction().map_err(storage_error)?;
        let now = now_ms();
        if favorite {
            ensure_saved_track(&tx, track_id, now)?;
        }
        let changed = tx
            .execute(
                "UPDATE saved_tracks
                 SET favorited_at_ms = ?1, updated_at_ms = ?2
                 WHERE track_id = ?3",
                params![if favorite { Some(now) } else { None }, now, track_id],
            )
            .map_err(storage_error)?;
        if changed == 0 {
            return Err(AppError::new(ErrorCode::VideoNotFound));
        }
        let saved = load_saved_track(&tx, track_id)?
            .ok_or_else(|| AppError::new(ErrorCode::VideoNotFound))?;
        tx.commit().map_err(storage_error)?;
        Ok(saved)
    }

    fn rename_track(&self, track_id: &str, title: Option<&str>) -> Result<SavedTrack, AppError> {
        let custom = match title {
            Some(value) => {
                let value = value.trim();
                if value.is_empty() {
                    return Err(
                        AppError::new(ErrorCode::InvalidInput).with_message("音频名称不能只有空白")
                    );
                }
                if value.chars().count() > 120 {
                    return Err(AppError::new(ErrorCode::InvalidInput)
                        .with_message("音频名称不能超过 120 个字符"));
                }
                Some(value)
            }
            None => None,
        };
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let tx = conn.transaction().map_err(storage_error)?;
        let now = now_ms();
        ensure_saved_track(&tx, track_id, now)?;
        tx.execute(
            "UPDATE saved_tracks
             SET custom_title = ?1, updated_at_ms = ?2
             WHERE track_id = ?3",
            params![custom, now, track_id],
        )
        .map_err(storage_error)?;
        let saved = load_saved_track(&tx, track_id)?
            .ok_or_else(|| AppError::new(ErrorCode::VideoNotFound))?;
        tx.commit().map_err(storage_error)?;
        Ok(saved)
    }

    fn list_playlists(&self) -> Result<Vec<Playlist>, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let mut stmt = conn
            .prepare(
                "SELECT p.id, p.name, COUNT(pi.track_id), p.created_at_ms, p.updated_at_ms
                 FROM playlists p
                 LEFT JOIN playlist_items pi ON pi.playlist_id = p.id
                 GROUP BY p.id
                 ORDER BY p.updated_at_ms DESC, p.created_at_ms DESC",
            )
            .map_err(storage_error)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(Playlist {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    item_count: row.get::<_, i64>(2)? as u32,
                    created_at_ms: row.get(3)?,
                    updated_at_ms: row.get(4)?,
                })
            })
            .map_err(storage_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_error)
    }

    fn create_playlist(&self, name: &str) -> Result<Playlist, AppError> {
        let name = validate_playlist_name(name)?;
        let conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let now = now_ms();
        let id = playlist_id();
        conn.execute(
            "INSERT INTO playlists (id, name, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?3)",
            params![id, name, now],
        )
        .map_err(storage_error)?;
        Ok(Playlist {
            id,
            name,
            item_count: 0,
            created_at_ms: now,
            updated_at_ms: now,
        })
    }

    fn rename_playlist(&self, playlist_id: &str, name: &str) -> Result<Playlist, AppError> {
        let name = validate_playlist_name(name)?;
        let conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let changed = conn
            .execute(
                "UPDATE playlists SET name = ?1, updated_at_ms = ?2 WHERE id = ?3",
                params![name, now_ms(), playlist_id],
            )
            .map_err(storage_error)?;
        if changed == 0 {
            return Err(playlist_not_found());
        }
        load_playlist(&conn, playlist_id)
    }

    fn delete_playlist(&self, playlist_id: &str) -> Result<(), AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let changed = conn
            .execute("DELETE FROM playlists WHERE id = ?1", params![playlist_id])
            .map_err(storage_error)?;
        if changed == 0 {
            return Err(playlist_not_found());
        }
        Ok(())
    }

    fn get_playlist(&self, playlist_id: &str) -> Result<PlaylistDetail, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        load_playlist_detail(&conn, playlist_id)
    }

    fn add_to_playlist(
        &self,
        playlist_id: &str,
        track_id: &str,
    ) -> Result<PlaylistDetail, AppError> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let tx = conn.transaction().map_err(storage_error)?;
        let now = now_ms();
        load_playlist(&tx, playlist_id)?;
        ensure_saved_track(&tx, track_id, now)?;
        let position: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(position) + 1, 0)
                 FROM playlist_items WHERE playlist_id = ?1",
                params![playlist_id],
                |row| row.get(0),
            )
            .map_err(storage_error)?;
        let inserted = tx
            .execute(
                "INSERT OR IGNORE INTO playlist_items
                    (playlist_id, track_id, position, added_at_ms)
                 VALUES (?1, ?2, ?3, ?4)",
                params![playlist_id, track_id, position, now],
            )
            .map_err(storage_error)?;
        if inserted > 0 {
            tx.execute(
                "UPDATE playlists SET updated_at_ms = ?1 WHERE id = ?2",
                params![now, playlist_id],
            )
            .map_err(storage_error)?;
        }
        let detail = load_playlist_detail(&tx, playlist_id)?;
        tx.commit().map_err(storage_error)?;
        Ok(detail)
    }

    fn remove_from_playlist(
        &self,
        playlist_id: &str,
        track_id: &str,
    ) -> Result<PlaylistDetail, AppError> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let tx = conn.transaction().map_err(storage_error)?;
        load_playlist(&tx, playlist_id)?;
        let removed = tx
            .execute(
                "DELETE FROM playlist_items
                 WHERE playlist_id = ?1 AND track_id = ?2",
                params![playlist_id, track_id],
            )
            .map_err(storage_error)?;
        if removed > 0 {
            tx.execute(
                "UPDATE playlists SET updated_at_ms = ?1 WHERE id = ?2",
                params![now_ms(), playlist_id],
            )
            .map_err(storage_error)?;
        }
        let detail = load_playlist_detail(&tx, playlist_id)?;
        tx.commit().map_err(storage_error)?;
        Ok(detail)
    }

    fn move_playlist_item(
        &self,
        playlist_id: &str,
        track_id: &str,
        direction: MoveDirection,
    ) -> Result<PlaylistDetail, AppError> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let tx = conn.transaction().map_err(storage_error)?;
        load_playlist(&tx, playlist_id)?;
        let current: Option<i64> = tx
            .query_row(
                "SELECT position FROM playlist_items
                 WHERE playlist_id = ?1 AND track_id = ?2",
                params![playlist_id, track_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage_error)?;
        if let Some(current) = current {
            let neighbor: Option<(String, i64)> = match direction {
                MoveDirection::Up => tx
                    .query_row(
                        "SELECT track_id, position FROM playlist_items
                         WHERE playlist_id = ?1 AND position < ?2
                         ORDER BY position DESC, added_at_ms ASC LIMIT 1",
                        params![playlist_id, current],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .optional()
                    .map_err(storage_error)?,
                MoveDirection::Down => tx
                    .query_row(
                        "SELECT track_id, position FROM playlist_items
                         WHERE playlist_id = ?1 AND position > ?2
                         ORDER BY position ASC, added_at_ms ASC LIMIT 1",
                        params![playlist_id, current],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .optional()
                    .map_err(storage_error)?,
            };
            if let Some((neighbor_id, neighbor_position)) = neighbor {
                tx.execute(
                    "UPDATE playlist_items SET position = ?1
                     WHERE playlist_id = ?2 AND track_id = ?3",
                    params![neighbor_position, playlist_id, track_id],
                )
                .map_err(storage_error)?;
                tx.execute(
                    "UPDATE playlist_items SET position = ?1
                     WHERE playlist_id = ?2 AND track_id = ?3",
                    params![current, playlist_id, neighbor_id],
                )
                .map_err(storage_error)?;
                tx.execute(
                    "UPDATE playlists SET updated_at_ms = ?1 WHERE id = ?2",
                    params![now_ms(), playlist_id],
                )
                .map_err(storage_error)?;
            }
        }
        let detail = load_playlist_detail(&tx, playlist_id)?;
        tx.commit().map_err(storage_error)?;
        Ok(detail)
    }

    fn upsert_watch_records(&self, records: &[WatchRecord]) -> Result<(), AppError> {
        if records.is_empty() {
            return Ok(());
        }
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let tx = conn.transaction().map_err(storage_error)?;
        for record in records {
            tx.execute(
                "INSERT INTO watch_records
                    (bvid, page_no, author_mid, title, author, cover_url, duration_ms,
                     position_ms, furthest_ms, source, viewed_at_ms, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                 ON CONFLICT(bvid, page_no) DO UPDATE SET
                    author_mid = COALESCE(excluded.author_mid, watch_records.author_mid),
                    title = CASE WHEN excluded.source = 'web' AND excluded.title <> ''
                                 THEN excluded.title
                                 WHEN watch_records.title = ''
                                 THEN excluded.title
                                 ELSE watch_records.title END,
                    author = CASE WHEN excluded.author <> ''
                                  THEN excluded.author ELSE watch_records.author END,
                    cover_url = COALESCE(excluded.cover_url, watch_records.cover_url),
                    duration_ms = MAX(watch_records.duration_ms, excluded.duration_ms),
                    position_ms = CASE WHEN excluded.viewed_at_ms >= watch_records.viewed_at_ms
                                       THEN excluded.position_ms
                                       ELSE watch_records.position_ms END,
                    furthest_ms = MAX(watch_records.furthest_ms, excluded.furthest_ms),
                    source = CASE WHEN excluded.viewed_at_ms >= watch_records.viewed_at_ms
                                  THEN excluded.source ELSE watch_records.source END,
                    viewed_at_ms = MAX(watch_records.viewed_at_ms, excluded.viewed_at_ms),
                    updated_at_ms = MAX(watch_records.updated_at_ms, excluded.updated_at_ms)",
                params![
                    record.bvid,
                    i64::from(record.page_no),
                    record.author_mid,
                    record.title,
                    record.author,
                    record.cover_url,
                    record.duration_ms,
                    record.position_ms,
                    record.furthest_ms,
                    record.source.as_str(),
                    record.viewed_at_ms,
                    record.updated_at_ms,
                ],
            )
            .map_err(storage_error)?;
        }
        tx.commit().map_err(storage_error)?;
        Ok(())
    }

    fn list_watch_records(&self, limit: u32) -> Result<Vec<WatchRecord>, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let limit = i64::from(limit.clamp(1, 500));
        let mut stmt = conn
            .prepare(
                "SELECT bvid, page_no, author_mid, title, author, cover_url, duration_ms,
                        position_ms, furthest_ms, source, viewed_at_ms, updated_at_ms
                 FROM watch_records
                 ORDER BY viewed_at_ms DESC, bvid ASC
                 LIMIT ?1",
            )
            .map_err(storage_error)?;
        let rows = stmt
            .query_map(params![limit], map_watch_record)
            .map_err(storage_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_error)
    }

    fn list_watch_records_by_mid(
        &self,
        mid: i64,
        limit: u32,
    ) -> Result<Vec<WatchRecord>, AppError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| storage_error("lock poisoned"))?;
        let limit = i64::from(limit.clamp(1, 500));
        let mut stmt = conn
            .prepare(
                "SELECT bvid, page_no, author_mid, title, author, cover_url, duration_ms,
                        position_ms, furthest_ms, source, viewed_at_ms, updated_at_ms
                 FROM watch_records
                 WHERE author_mid = ?1
                 ORDER BY viewed_at_ms DESC, bvid ASC
                 LIMIT ?2",
            )
            .map_err(storage_error)?;
        let rows = stmt
            .query_map(params![mid, limit], map_watch_record)
            .map_err(storage_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_error)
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

fn map_watch_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<WatchRecord> {
    Ok(WatchRecord {
        bvid: row.get(0)?,
        page_no: row.get::<_, i64>(1)? as u32,
        author_mid: row.get(2)?,
        title: row.get(3)?,
        author: row.get(4)?,
        cover_url: row.get(5)?,
        duration_ms: row.get(6)?,
        position_ms: row.get(7)?,
        furthest_ms: row.get(8)?,
        source: WatchSource::parse(&row.get::<_, String>(9)?),
        viewed_at_ms: row.get(10)?,
        updated_at_ms: row.get(11)?,
    })
}

fn map_track(row: &rusqlite::Row<'_>) -> rusqlite::Result<Track> {
    let strategy: String = row.get(10)?;
    Ok(Track {
        id: row.get(0)?,
        video_id: row.get(1)?,
        source_video_id: row.get(2)?,
        page_no: row.get(3)?,
        cid: row.get(4)?,
        title: row.get(5)?,
        custom_title: row.get(6)?,
        start_ms: row.get(7)?,
        end_ms: row.get(8)?,
        order_index: row.get(9)?,
        strategy: parse_strategy(&strategy),
    })
}

fn parse_strategy(value: &str) -> TrackStrategy {
    match value {
        "chapter" => TrackStrategy::Chapter,
        "page" => TrackStrategy::Page,
        "single" => TrackStrategy::Single,
        other => {
            // 未知值意味着脏数据或枚举漂移。为了不让整个列表读取失败，
            // 仍然降级为 Single，但必须留痕——否则曲目的章节/分P 会被静默改错。
            tracing::warn!(event = "storage_unknown_strategy", value = other);
            TrackStrategy::Single
        }
    }
}

fn map_saved_track(row: &rusqlite::Row<'_>) -> rusqlite::Result<SavedTrack> {
    let strategy: String = row.get(11)?;
    Ok(SavedTrack {
        track_id: row.get(0)?,
        video_id: row.get(1)?,
        source_video_id: row.get(2)?,
        video_title: row.get(3)?,
        page_no: row.get(4)?,
        cid: row.get(5)?,
        title: row.get(6)?,
        custom_title: row.get(7)?,
        start_ms: row.get(8)?,
        end_ms: row.get(9)?,
        order_index: row.get(10)?,
        strategy: parse_strategy(&strategy),
        favorited: row.get::<_, i64>(12)? != 0,
        available: row.get::<_, i64>(13)? != 0,
        created_at_ms: row.get(14)?,
        updated_at_ms: row.get(15)?,
    })
}

fn load_saved_track(conn: &Connection, track_id: &str) -> Result<Option<SavedTrack>, AppError> {
    conn.query_row(
        "SELECT st.track_id, st.video_id, st.source_video_id, st.video_title,
                st.page_no, st.cid, st.title, st.custom_title, st.start_ms,
                st.end_ms, st.order_index, st.strategy,
                st.favorited_at_ms IS NOT NULL,
                EXISTS (SELECT 1 FROM tracks t WHERE t.id = st.track_id),
                st.created_at_ms, st.updated_at_ms
         FROM saved_tracks st WHERE st.track_id = ?1",
        params![track_id],
        map_saved_track,
    )
    .optional()
    .map_err(storage_error)
}

fn ensure_saved_track(conn: &Connection, track_id: &str, now: i64) -> Result<SavedTrack, AppError> {
    let track = conn
        .query_row(
            "SELECT id, video_id, source_video_id, page_no, cid, title, NULL,
                    start_ms, end_ms, order_index, strategy
             FROM tracks WHERE id = ?1",
            params![track_id],
            map_track,
        )
        .optional()
        .map_err(storage_error)?;
    let Some(track) = track else {
        return Err(
            AppError::new(ErrorCode::VideoNotFound).with_message("音频分段不存在，请重新解析")
        );
    };
    let video_title: String = conn
        .query_row(
            "SELECT title FROM videos WHERE id = ?1",
            params![track.video_id],
            |row| row.get(0),
        )
        .map_err(storage_error)?;
    conn.execute(
        "INSERT INTO saved_tracks
            (track_id, video_id, source_video_id, video_title, page_no, cid,
             title, custom_title, start_ms, end_ms, order_index, strategy,
             favorited_at_ms, created_at_ms, updated_at_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, ?8, ?9, ?10, ?11,
                 NULL, ?12, ?12)
         ON CONFLICT(track_id) DO UPDATE SET
            video_id = excluded.video_id,
            source_video_id = excluded.source_video_id,
            video_title = excluded.video_title,
            page_no = excluded.page_no,
            cid = excluded.cid,
            title = excluded.title,
            start_ms = excluded.start_ms,
            end_ms = excluded.end_ms,
            order_index = excluded.order_index,
            strategy = excluded.strategy,
            updated_at_ms = excluded.updated_at_ms",
        params![
            track.id,
            track.video_id,
            track.source_video_id,
            video_title,
            track.page_no,
            track.cid,
            track.title,
            track.start_ms,
            track.end_ms,
            track.order_index,
            track.strategy.as_str(),
            now,
        ],
    )
    .map_err(storage_error)?;
    load_saved_track(conn, track_id)?.ok_or_else(|| AppError::new(ErrorCode::StorageError))
}

fn load_playlist(conn: &Connection, playlist_id: &str) -> Result<Playlist, AppError> {
    conn.query_row(
        "SELECT p.id, p.name,
                (SELECT COUNT(*) FROM playlist_items pi WHERE pi.playlist_id = p.id),
                p.created_at_ms, p.updated_at_ms
         FROM playlists p WHERE p.id = ?1",
        params![playlist_id],
        |row| {
            Ok(Playlist {
                id: row.get(0)?,
                name: row.get(1)?,
                item_count: row.get::<_, i64>(2)? as u32,
                created_at_ms: row.get(3)?,
                updated_at_ms: row.get(4)?,
            })
        },
    )
    .optional()
    .map_err(storage_error)?
    .ok_or_else(playlist_not_found)
}

fn load_playlist_items(
    conn: &Connection,
    playlist_id: &str,
) -> Result<Vec<PlaylistItem>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT st.track_id, st.video_id, st.source_video_id, st.video_title,
                    st.page_no, st.cid, st.title, st.custom_title, st.start_ms,
                    st.end_ms, st.order_index, st.strategy,
                    st.favorited_at_ms IS NOT NULL,
                    EXISTS (SELECT 1 FROM tracks t WHERE t.id = st.track_id),
                    st.created_at_ms, st.updated_at_ms, pi.position
             FROM playlist_items pi
             JOIN saved_tracks st ON st.track_id = pi.track_id
             WHERE pi.playlist_id = ?1
             ORDER BY pi.position ASC, pi.added_at_ms ASC",
        )
        .map_err(storage_error)?;
    let rows = stmt
        .query_map(params![playlist_id], |row| {
            let track = map_saved_track(row)?;
            let position: i64 = row.get(16)?;
            Ok(PlaylistItem {
                track,
                position: position as u32,
            })
        })
        .map_err(storage_error)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(storage_error)
}

fn load_playlist_detail(conn: &Connection, playlist_id: &str) -> Result<PlaylistDetail, AppError> {
    let playlist = load_playlist(conn, playlist_id)?;
    let items = load_playlist_items(conn, playlist_id)?;
    Ok(PlaylistDetail {
        playlist: Playlist {
            item_count: items.len() as u32,
            ..playlist
        },
        items,
    })
}

fn validate_playlist_name(name: &str) -> Result<String, AppError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::new(ErrorCode::InvalidInput).with_message("歌单名称不能为空"));
    }
    if name.chars().count() > 80 {
        return Err(
            AppError::new(ErrorCode::InvalidInput).with_message("歌单名称不能超过 80 个字符")
        );
    }
    Ok(name.to_string())
}

fn playlist_not_found() -> AppError {
    AppError::new(ErrorCode::PlaylistNotFound)
}

fn reconcile_saved_tracks(
    conn: &Connection,
    resolved: &ResolvedVideo,
    now: i64,
) -> Result<(), AppError> {
    let saved = {
        let mut stmt = conn
            .prepare(
                "SELECT track_id, cid, start_ms, strategy
                 FROM saved_tracks WHERE source_video_id = ?1",
            )
            .map_err(storage_error)?;
        let rows = stmt
            .query_map(params![resolved.video.source_video_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(storage_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_error)?
    };

    for (old_id, cid, start_ms, strategy) in saved {
        if resolved.tracks.iter().any(|track| track.id == old_id) {
            continue;
        }
        let Some(replacement) = resolved.tracks.iter().find(|track| {
            track.cid == cid
                && track.start_ms == start_ms
                && track.strategy.as_str() == strategy.as_str()
        }) else {
            continue;
        };
        let target_exists = conn
            .query_row(
                "SELECT 1 FROM saved_tracks WHERE track_id = ?1",
                params![replacement.id],
                |_| Ok(()),
            )
            .optional()
            .map_err(storage_error)?
            .is_some();
        if target_exists {
            continue;
        }
        conn.execute(
            "UPDATE saved_tracks
             SET track_id = ?1, video_id = ?2, source_video_id = ?3,
                 video_title = ?4, page_no = ?5, title = ?6,
                 start_ms = ?7, end_ms = ?8, order_index = ?9,
                 strategy = ?10, updated_at_ms = ?11
             WHERE track_id = ?12",
            params![
                replacement.id,
                replacement.video_id,
                replacement.source_video_id,
                resolved.video.title,
                replacement.page_no,
                replacement.title,
                replacement.start_ms,
                replacement.end_ms,
                replacement.order_index,
                replacement.strategy.as_str(),
                now,
                old_id,
            ],
        )
        .map_err(storage_error)?;
    }
    Ok(())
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
