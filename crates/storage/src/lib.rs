mod sqlite;

pub use sqlite::SqliteStore;

use chaptune_core::{
    AppError, ErrorCode, LibraryVideo, MetadataStore, MoveDirection, Playlist, PlaylistDetail,
    ResolvedVideo, SavedTrack, Settings, Track, VideoDetail, WatchRecord,
};

/// A store used when the on-disk database could not be opened. It keeps the
/// application shell usable while every metadata operation reports a stable
/// `STORAGE_ERROR` instead of silently pretending data was persisted.
pub struct UnavailableStore;

fn unavailable() -> AppError {
    AppError::new(ErrorCode::StorageError)
        .with_message("本地数据不可用，请检查数据目录或磁盘空间后重启应用")
}

impl MetadataStore for UnavailableStore {
    fn upsert_resolved(&self, _resolved: &ResolvedVideo) -> Result<(), AppError> {
        Err(unavailable())
    }

    fn list_videos(&self) -> Result<Vec<LibraryVideo>, AppError> {
        Err(unavailable())
    }

    fn get_video(&self, _video_id: &str) -> Result<Option<VideoDetail>, AppError> {
        Err(unavailable())
    }

    fn get_track(&self, _track_id: &str) -> Result<Option<Track>, AppError> {
        Err(unavailable())
    }

    fn get_settings(&self) -> Result<Settings, AppError> {
        Err(unavailable())
    }

    fn set_autoplay_next(&self, _enabled: bool) -> Result<Settings, AppError> {
        Err(unavailable())
    }

    fn list_favorites(&self) -> Result<Vec<SavedTrack>, AppError> {
        Err(unavailable())
    }

    fn set_favorite(&self, _track_id: &str, _favorite: bool) -> Result<SavedTrack, AppError> {
        Err(unavailable())
    }

    fn rename_track(&self, _track_id: &str, _title: Option<&str>) -> Result<SavedTrack, AppError> {
        Err(unavailable())
    }

    fn list_playlists(&self) -> Result<Vec<Playlist>, AppError> {
        Err(unavailable())
    }

    fn create_playlist(&self, _name: &str) -> Result<Playlist, AppError> {
        Err(unavailable())
    }

    fn rename_playlist(&self, _playlist_id: &str, _name: &str) -> Result<Playlist, AppError> {
        Err(unavailable())
    }

    fn delete_playlist(&self, _playlist_id: &str) -> Result<(), AppError> {
        Err(unavailable())
    }

    fn get_playlist(&self, _playlist_id: &str) -> Result<PlaylistDetail, AppError> {
        Err(unavailable())
    }

    fn add_to_playlist(
        &self,
        _playlist_id: &str,
        _track_id: &str,
    ) -> Result<PlaylistDetail, AppError> {
        Err(unavailable())
    }

    fn remove_from_playlist(
        &self,
        _playlist_id: &str,
        _track_id: &str,
    ) -> Result<PlaylistDetail, AppError> {
        Err(unavailable())
    }

    fn move_playlist_item(
        &self,
        _playlist_id: &str,
        _track_id: &str,
        _direction: MoveDirection,
    ) -> Result<PlaylistDetail, AppError> {
        Err(unavailable())
    }

    fn integrity_check(&self) -> Result<(), AppError> {
        Err(unavailable())
    }

    fn upsert_watch_records(&self, _records: &[WatchRecord]) -> Result<(), AppError> {
        Err(unavailable())
    }

    fn list_watch_records(&self, _limit: u32) -> Result<Vec<WatchRecord>, AppError> {
        Err(unavailable())
    }

    fn list_watch_records_by_mid(
        &self,
        _mid: i64,
        _limit: u32,
    ) -> Result<Vec<WatchRecord>, AppError> {
        Err(unavailable())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_store_reports_storage_error_for_every_operation() {
        let store = UnavailableStore;
        assert_eq!(
            store.list_videos().unwrap_err().code,
            ErrorCode::StorageError
        );
        assert_eq!(
            store.get_video("video").unwrap_err().code,
            ErrorCode::StorageError
        );
        assert_eq!(
            store.get_track("track").unwrap_err().code,
            ErrorCode::StorageError
        );
        assert_eq!(
            store.get_settings().unwrap_err().code,
            ErrorCode::StorageError
        );
        assert_eq!(
            store.set_autoplay_next(true).unwrap_err().code,
            ErrorCode::StorageError
        );
        assert_eq!(
            store.integrity_check().unwrap_err().code,
            ErrorCode::StorageError
        );
        assert!(store
            .list_videos()
            .unwrap_err()
            .message
            .contains("本地数据"));
    }
}
