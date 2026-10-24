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
