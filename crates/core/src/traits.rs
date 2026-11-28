use crate::model::{
    AuthCheck, AuthStatus, CredentialStatus, LibraryVideo, MoveDirection, Playlist, PlaylistDetail,
    ResolvedVideo, SavedTrack, Settings, Track, VideoDetail, WatchRecord,
};
use crate::AppError;
use secrecy::SecretString;

#[derive(Clone)]
pub struct SecretCookie(SecretString);

impl SecretCookie {
    pub fn new(value: String) -> Self {
        Self(SecretString::from(value))
    }

    pub fn expose(&self) -> &str {
        use secrecy::ExposeSecret;
        self.0.expose_secret()
    }
}

impl std::fmt::Debug for SecretCookie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretCookie(<redacted>)")
    }
}

pub trait CookieProvider: Send + Sync {
    fn cookie(&self) -> Result<Option<SecretCookie>, AppError>;
}

pub trait CredentialStore: CookieProvider {
    fn status(&self) -> Result<CredentialStatus, AppError>;
    fn set_cookie(&self, cookie: SecretCookie) -> Result<(), AppError>;
    fn clear(&self) -> Result<(), AppError>;
}

pub trait MetadataStore: Send + Sync {
    fn upsert_resolved(&self, resolved: &ResolvedVideo) -> Result<(), AppError>;
    fn list_videos(&self) -> Result<Vec<LibraryVideo>, AppError>;
    fn get_video(&self, video_id: &str) -> Result<Option<VideoDetail>, AppError>;
    fn get_track(&self, track_id: &str) -> Result<Option<Track>, AppError>;
    fn get_settings(&self) -> Result<Settings, AppError>;
    fn set_autoplay_next(&self, enabled: bool) -> Result<Settings, AppError>;
    fn list_favorites(&self) -> Result<Vec<SavedTrack>, AppError>;
    fn set_favorite(&self, track_id: &str, favorite: bool) -> Result<SavedTrack, AppError>;
    fn rename_track(&self, track_id: &str, title: Option<&str>) -> Result<SavedTrack, AppError>;
    fn list_playlists(&self) -> Result<Vec<Playlist>, AppError>;
    fn create_playlist(&self, name: &str) -> Result<Playlist, AppError>;
    fn rename_playlist(&self, playlist_id: &str, name: &str) -> Result<Playlist, AppError>;
    fn delete_playlist(&self, playlist_id: &str) -> Result<(), AppError>;
    fn get_playlist(&self, playlist_id: &str) -> Result<PlaylistDetail, AppError>;
    fn add_to_playlist(
        &self,
        playlist_id: &str,
        track_id: &str,
    ) -> Result<PlaylistDetail, AppError>;
    fn remove_from_playlist(
        &self,
        playlist_id: &str,
        track_id: &str,
    ) -> Result<PlaylistDetail, AppError>;
    fn move_playlist_item(
        &self,
        playlist_id: &str,
        track_id: &str,
        direction: MoveDirection,
    ) -> Result<PlaylistDetail, AppError>;

    /// 批量合并观看记录：同一 `bvid + page_no` 逐字段取新，`furthest_ms` 取大。
    fn upsert_watch_records(&self, records: &[WatchRecord]) -> Result<(), AppError>;
    /// 全量观看记录，按最近观看时间倒序。
    fn list_watch_records(&self, limit: u32) -> Result<Vec<WatchRecord>, AppError>;
    /// 某个 UP 下的观看记录，按最近观看时间倒序。
    fn list_watch_records_by_mid(&self, mid: i64, limit: u32)
        -> Result<Vec<WatchRecord>, AppError>;
    fn integrity_check(&self) -> Result<(), AppError>;
}

pub trait AuthChecker: Send + Sync {
    fn auth_status(&self) -> Result<AuthStatus, AppError>;
    fn check_auth(&self) -> Result<AuthCheck, AppError>;
}
