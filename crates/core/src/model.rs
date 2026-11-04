use serde::{Deserialize, Serialize};

pub const CHAPTER_END_TOLERANCE_MS: i64 = 2_000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Video {
    pub id: String,
    pub source: String,
    pub source_video_id: String,
    pub title: String,
    pub duration_ms: i64,
    pub page_count: u32,
    pub fetched_at_ms: i64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TrackStrategy {
    Chapter,
    Page,
    Single,
}

impl TrackStrategy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Chapter => "chapter",
            Self::Page => "page",
            Self::Single => "single",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub video_id: String,
    pub source_video_id: String,
    pub page_no: u32,
    pub cid: i64,
    pub title: String,
    #[serde(default)]
    pub custom_title: Option<String>,
    pub start_ms: i64,
    pub end_ms: i64,
    pub order_index: u32,
    pub strategy: TrackStrategy,
}

impl Track {
    pub fn display_title(&self) -> &str {
        self.custom_title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or(&self.title)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolutionWarning {
    pub code: WarningCode,
    pub page_no: Option<u32>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WarningCode {
    ChapterProbeFailed,
    ChaptersInvalidFallback,
    PageTitleMissing,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedVideo {
    pub video: Video,
    pub tracks: Vec<Track>,
    pub warnings: Vec<ResolutionWarning>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub autoplay_next: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            autoplay_next: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryVideo {
    pub video: Video,
    pub track_count: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoDetail {
    pub video: Video,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SavedTrack {
    pub track_id: String,
    pub video_id: String,
    pub source_video_id: String,
    pub video_title: String,
    pub page_no: u32,
    pub cid: i64,
    pub title: String,
    pub custom_title: Option<String>,
    pub start_ms: i64,
    pub end_ms: i64,
    pub order_index: u32,
    pub strategy: TrackStrategy,
    pub favorited: bool,
    pub available: bool,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

impl SavedTrack {
    pub fn display_title(&self) -> &str {
        self.custom_title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or(&self.title)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub item_count: u32,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistItem {
    pub track: SavedTrack,
    pub position: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDetail {
    pub playlist: Playlist,
    pub items: Vec<PlaylistItem>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MoveDirection {
    Up,
    Down,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackSource {
    pub track_id: String,
    pub stream_token: String,
    pub stream_url: String,
    pub mime_type: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub expires_at_ms: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeConfig {
    pub app_version: String,
    pub platform: String,
    pub proxy_base_url: Option<String>,
    pub proxy_available: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CredentialStatus {
    pub stored: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    pub stored: bool,
    pub is_login: Option<bool>,
    pub checked_at_ms: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AuthCheck {
    pub is_login: bool,
    pub checked_at_ms: i64,
}
