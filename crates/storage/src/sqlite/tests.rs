use super::*;
use chaptune_core::{ResolutionWarning, TrackStrategy};

fn resolved(track_count: usize) -> ResolvedVideo {
    let tracks = (0..track_count)
        .map(|index| Track {
            id: format!("t{index}"),
            video_id: "v1".to_string(),
            source_video_id: "BV1Xdnc6jEbL".to_string(),
            page_no: 1,
            cid: 1,
            title: format!("段 {index}"),
            custom_title: None,
            start_ms: index as i64 * 10_000,
            end_ms: (index as i64 + 1) * 10_000,
            order_index: index as u32,
            strategy: TrackStrategy::Chapter,
        })
        .collect();
    ResolvedVideo {
        video: Video {
            id: "v1".to_string(),
            source: "bilibili".to_string(),
            source_video_id: "BV1Xdnc6jEbL".to_string(),
            title: "测试视频".to_string(),
            duration_ms: 427_000,
            page_count: 1,
            fetched_at_ms: now_ms(),
        },
        tracks,
        warnings: Vec::<ResolutionWarning>::new(),
    }
}

#[test]
fn migrates_and_persists_tracks_transactionally() {
    let store = SqliteStore::open_in_memory().unwrap();
    store.integrity_check().unwrap();
    assert_eq!(
        store.get_settings().unwrap(),
        Settings {
            autoplay_next: true
        }
    );
    assert!(store.list_videos().unwrap().is_empty());

    store.upsert_resolved(&resolved(3)).unwrap();
    let list = store.list_videos().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].track_count, 3);
    assert_eq!(list[0].video.id, "v1");

    let detail = store.get_video("v1").unwrap().unwrap();
    assert_eq!(detail.tracks.len(), 3);
    assert_eq!(detail.tracks[1].title, "段 1");
    assert_eq!(store.get_track("t1").unwrap().unwrap().start_ms, 10_000);
    assert!(store.get_video("missing").unwrap().is_none());
    assert!(store.get_track("missing").unwrap().is_none());
    store.integrity_check().unwrap();
}

#[test]
fn replaces_tracks_and_rejects_id_mismatch() {
    let store = SqliteStore::open_in_memory().unwrap();
    store.upsert_resolved(&resolved(3)).unwrap();
    store.upsert_resolved(&resolved(1)).unwrap();
    let detail = store.get_video("v1").unwrap().unwrap();
    assert_eq!(detail.tracks.len(), 1);

    let mut mismatch = resolved(1);
    mismatch.video.id = "other".to_string();
    let error = store.upsert_resolved(&mismatch).unwrap_err();
    assert_eq!(error.code, ErrorCode::StorageError);
    assert_eq!(store.get_video("v1").unwrap().unwrap().tracks.len(), 1);
}

#[test]
fn favorites_and_custom_titles_survive_reparse() {
    let store = SqliteStore::open_in_memory().unwrap();
    store.upsert_resolved(&resolved(3)).unwrap();

    let favorite = store.set_favorite("t1", true).unwrap();
    assert!(favorite.favorited);
    assert!(favorite.available);
    assert_eq!(favorite.track_id, "t1");

    let renamed = store.rename_track("t1", Some("  我的开场  ")).unwrap();
    assert_eq!(renamed.custom_title.as_deref(), Some("我的开场"));
    assert_eq!(
        store
            .get_track("t1")
            .unwrap()
            .unwrap()
            .custom_title
            .as_deref(),
        Some("我的开场")
    );
    assert_eq!(
        store.get_video("v1").unwrap().unwrap().tracks[1]
            .custom_title
            .as_deref(),
        Some("我的开场")
    );

    store.upsert_resolved(&resolved(3)).unwrap();
    let favorites = store.list_favorites().unwrap();
    assert_eq!(favorites.len(), 1);
    assert_eq!(favorites[0].track_id, "t1");
    assert_eq!(favorites[0].custom_title.as_deref(), Some("我的开场"));
    assert!(favorites[0].available);

    store.set_favorite("t1", false).unwrap();
    assert!(store.list_favorites().unwrap().is_empty());

    let reset = store.rename_track("t1", None).unwrap();
    assert_eq!(reset.custom_title, None);
}

#[test]
fn playlists_support_crud_reorder_and_membership() {
    let store = SqliteStore::open_in_memory().unwrap();
    store.upsert_resolved(&resolved(3)).unwrap();

    let playlist = store.create_playlist("  通勤  ").unwrap();
    assert_eq!(playlist.name, "通勤");
    assert_eq!(playlist.item_count, 0);

    let renamed = store.rename_playlist(&playlist.id, "夜路").unwrap();
    assert_eq!(renamed.name, "夜路");

    let detail = store.add_to_playlist(&playlist.id, "t0").unwrap();
    assert_eq!(detail.items.len(), 1);
    assert_eq!(detail.items[0].track.track_id, "t0");
    store.add_to_playlist(&playlist.id, "t1").unwrap();
    store.add_to_playlist(&playlist.id, "t2").unwrap();
    let detail = store.add_to_playlist(&playlist.id, "t0").unwrap();
    assert_eq!(detail.items.len(), 3);
    assert_eq!(
        detail
            .items
            .iter()
            .map(|item| item.track.track_id.as_str())
            .collect::<Vec<_>>(),
        vec!["t0", "t1", "t2"]
    );

    let detail = store
        .move_playlist_item(&playlist.id, "t0", MoveDirection::Down)
        .unwrap();
    assert_eq!(
        detail
            .items
            .iter()
            .map(|item| item.track.track_id.as_str())
            .collect::<Vec<_>>(),
        vec!["t1", "t0", "t2"]
    );
    let detail = store
        .move_playlist_item(&playlist.id, "t0", MoveDirection::Up)
        .unwrap();
    assert_eq!(
        detail
            .items
            .iter()
            .map(|item| item.track.track_id.as_str())
            .collect::<Vec<_>>(),
        vec!["t0", "t1", "t2"]
    );

    let detail = store.remove_from_playlist(&playlist.id, "t1").unwrap();
    assert_eq!(detail.items.len(), 2);
    assert_eq!(store.list_playlists().unwrap()[0].item_count, 2);

    store.delete_playlist(&playlist.id).unwrap();
    assert_eq!(
        store.get_playlist(&playlist.id).unwrap_err().code,
        ErrorCode::PlaylistNotFound
    );
    assert!(store.list_playlists().unwrap().is_empty());
}

#[test]
fn playlist_validation_and_missing_ids_are_reported() {
    let store = SqliteStore::open_in_memory().unwrap();
    store.upsert_resolved(&resolved(1)).unwrap();

    assert_eq!(
        store.create_playlist("   ").unwrap_err().code,
        ErrorCode::InvalidInput
    );
    assert_eq!(
        store.add_to_playlist("missing", "t0").unwrap_err().code,
        ErrorCode::PlaylistNotFound
    );
    assert_eq!(
        store.set_favorite("missing", true).unwrap_err().code,
        ErrorCode::VideoNotFound
    );
    assert_eq!(
        store
            .rename_track("t0", Some(&"x".repeat(121)))
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );
    assert_eq!(
        store.rename_track("t0", Some("   ")).unwrap_err().code,
        ErrorCode::InvalidInput
    );
}

#[test]
fn reparse_reconciles_changed_track_ids_and_playlist_membership() {
    let store = SqliteStore::open_in_memory().unwrap();
    store.upsert_resolved(&resolved(1)).unwrap();
    let playlist = store.create_playlist("收藏夹").unwrap();
    store.add_to_playlist(&playlist.id, "t0").unwrap();
    store.set_favorite("t0", true).unwrap();

    let mut changed = resolved(1);
    changed.tracks[0].id = "t0-new".to_string();
    changed.tracks[0].end_ms = 12_000;
    store.upsert_resolved(&changed).unwrap();

    let favorites = store.list_favorites().unwrap();
    assert_eq!(favorites.len(), 1);
    assert_eq!(favorites[0].track_id, "t0-new");
    assert_eq!(favorites[0].end_ms, 12_000);
    assert!(favorites[0].available);

    let detail = store.get_playlist(&playlist.id).unwrap();
    assert_eq!(detail.items[0].track.track_id, "t0-new");
}

#[test]
fn missing_tracks_remain_visible_as_unavailable() {
    let store = SqliteStore::open_in_memory().unwrap();
    store.upsert_resolved(&resolved(3)).unwrap();
    let playlist = store.create_playlist("保留").unwrap();
    store.add_to_playlist(&playlist.id, "t2").unwrap();
    store.set_favorite("t2", true).unwrap();

    store.upsert_resolved(&resolved(2)).unwrap();

    let favorites = store.list_favorites().unwrap();
    assert_eq!(favorites.len(), 1);
    assert_eq!(favorites[0].track_id, "t2");
    assert!(!favorites[0].available);

    let detail = store.get_playlist(&playlist.id).unwrap();
    assert_eq!(detail.items.len(), 1);
    assert_eq!(detail.items[0].track.track_id, "t2");
    assert!(!detail.items[0].track.available);

    let removed = store.set_favorite("t2", false).unwrap();
    assert!(!removed.favorited);
    assert!(!removed.available);
    assert!(store.list_favorites().unwrap().is_empty());
    assert_eq!(store.get_playlist(&playlist.id).unwrap().items.len(), 1);
}

#[test]
fn schema_version_one_migrates_to_playlist_support() {
    let dir = std::env::temp_dir().join(format!(
        "chaptune-storage-migrate-{}-{}",
        std::process::id(),
        now_ms()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("v1.sqlite3");
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE videos (
                id TEXT PRIMARY KEY NOT NULL, source TEXT NOT NULL,
                source_video_id TEXT NOT NULL, title TEXT NOT NULL,
                duration_ms INTEGER NOT NULL, page_count INTEGER NOT NULL,
                fetched_at_ms INTEGER NOT NULL, created_at_ms INTEGER NOT NULL,
                updated_at_ms INTEGER NOT NULL, UNIQUE (source, source_video_id)
             );
             CREATE TABLE tracks (
                id TEXT PRIMARY KEY NOT NULL, video_id TEXT NOT NULL,
                source_video_id TEXT NOT NULL, page_no INTEGER NOT NULL,
                cid INTEGER NOT NULL, title TEXT NOT NULL, start_ms INTEGER NOT NULL,
                end_ms INTEGER NOT NULL, order_index INTEGER NOT NULL,
                strategy TEXT NOT NULL, UNIQUE (video_id, order_index)
             );
             CREATE TABLE settings (
                key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL,
                updated_at_ms INTEGER NOT NULL
             );
             INSERT INTO videos VALUES ('v1', 'bilibili', 'BV1Xdnc6jEbL', '旧视频',
                427000, 1, 1, 1, 1);
             INSERT INTO tracks VALUES ('t1', 'v1', 'BV1Xdnc6jEbL', 1, 1, '旧章节',
                0, 10000, 0, 'chapter');
             INSERT INTO settings VALUES ('autoplay_next', 'true', 1);
             PRAGMA user_version = 1;",
        )
        .unwrap();
    }
    {
        let store = SqliteStore::open(&path).unwrap();
        assert_eq!(store.get_video("v1").unwrap().unwrap().tracks.len(), 1);
        assert_eq!(store.get_track("t1").unwrap().unwrap().title, "旧章节");
        let playlist = store.create_playlist("迁移后").unwrap();
        store.add_to_playlist(&playlist.id, "t1").unwrap();
        assert_eq!(store.get_playlist(&playlist.id).unwrap().items.len(), 1);
        store.integrity_check().unwrap();
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn settings_are_persisted() {
    let store = SqliteStore::open_in_memory().unwrap();
    assert_eq!(
        store.set_autoplay_next(false).unwrap(),
        Settings {
            autoplay_next: false
        }
    );
    assert_eq!(
        store.get_settings().unwrap(),
        Settings {
            autoplay_next: false
        }
    );
    assert_eq!(
        store.set_autoplay_next(true).unwrap(),
        Settings {
            autoplay_next: true
        }
    );
}

#[test]
fn watch_records_merge_by_latest_view_and_keep_furthest() {
    let store = SqliteStore::open_in_memory().unwrap();
    let make =
        |position_ms: i64, furthest_ms: i64, viewed_at_ms: i64, source: WatchSource| WatchRecord {
            bvid: "BV1Xdnc6jEbL".to_string(),
            page_no: 1,
            author_mid: Some(42),
            title: "".to_string(),
            author: "".to_string(),
            cover_url: None,
            duration_ms: 600_000,
            position_ms,
            furthest_ms,
            source,
            viewed_at_ms,
            updated_at_ms: viewed_at_ms,
        };

    store
        .upsert_watch_records(&[
            WatchRecord {
                title: "网页里的标题".to_string(),
                author: "某 UP".to_string(),
                cover_url: Some("https://i0.hdslb.com/bfs/archive/x.jpg".to_string()),
                ..make(120_000, 120_000, 1_000, WatchSource::Web)
            },
            // 更早的软件内记录不应该覆盖网页端更新的位置。
            make(30_000, 200_000, 900, WatchSource::App),
        ])
        .unwrap();

    let records = store.list_watch_records(10).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].position_ms, 120_000);
    assert_eq!(records[0].furthest_ms, 200_000);
    assert_eq!(records[0].source, WatchSource::Web);
    assert_eq!(records[0].author, "某 UP");
    assert_eq!(
        records[0].cover_url.as_deref(),
        Some("https://i0.hdslb.com/bfs/archive/x.jpg")
    );

    // 更新的软件内进度接管位置，但标题/UP/封面沿用历史同步结果。
    store
        .upsert_watch_records(&[make(480_000, 480_000, 5_000, WatchSource::App)])
        .unwrap();
    let records = store.list_watch_records(10).unwrap();
    assert_eq!(records[0].position_ms, 480_000);
    assert_eq!(records[0].furthest_ms, 480_000);
    assert_eq!(records[0].source, WatchSource::App);
    assert_eq!(records[0].title, "网页里的标题");
    assert_eq!(records[0].author_mid, Some(42));

    assert_eq!(store.list_watch_records_by_mid(42, 10).unwrap().len(), 1);
    assert!(store.list_watch_records_by_mid(7, 10).unwrap().is_empty());
    store.integrity_check().unwrap();
}

#[test]
fn file_database_survives_reopen() {
    let dir = std::env::temp_dir().join(format!(
        "chaptune-storage-test-{}-{}",
        std::process::id(),
        now_ms()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.sqlite3");
    {
        let store = SqliteStore::open(&path).unwrap();
        store.upsert_resolved(&resolved(2)).unwrap();
        store.set_autoplay_next(false).unwrap();
    }
    {
        let store = SqliteStore::open(&path).unwrap();
        assert_eq!(store.get_video("v1").unwrap().unwrap().tracks.len(), 2);
        assert!(!store.get_settings().unwrap().autoplay_next);
        store.integrity_check().unwrap();
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

// D-01：完整性检查原先只在 trait 上，启动路径从不调用。现在下沉到构造入口，
// 任何调用方都拿不到一个损坏的库。
#[test]
fn open_rejects_a_database_holding_orphan_tracks() {
    let dir = std::env::temp_dir().join(format!(
        "chaptune-storage-orphan-{}-{}",
        std::process::id(),
        now_ms()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("orphan.sqlite3");

    {
        let store = SqliteStore::open(&path).unwrap();
        drop(store);
    }
    {
        // 关掉外键约束再写一条 video_id 指向不存在的行。打开、迁移都不会报错，
        // 只有 foreign_key_check 能发现这条孤儿曲目。
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        conn.execute(
            "INSERT INTO tracks
                 (id, video_id, source_video_id, page_no, cid, title,
                  start_ms, end_ms, order_index, strategy)
             VALUES ('t-orphan', 'ghost', 'BV1Xdnc6jEbL', 1, 1, '孤儿段', 0, 1000, 0, 'chapter')",
            [],
        )
        .unwrap();
    }

    let error = match SqliteStore::open(&path) {
        Ok(_) => panic!("带孤立曲目的库不应该被打开成功"),
        Err(error) => error,
    };
    assert_eq!(error.code, ErrorCode::StorageError);

    std::fs::remove_dir_all(&dir).unwrap();
}
