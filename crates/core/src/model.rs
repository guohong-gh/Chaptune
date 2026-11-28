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

/// 个人中心展示的账号档案。`stored` 与 `stale` 由服务层填充，
/// adapter 只负责网络能拿到的身份字段。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountProfile {
    pub stored: bool,
    pub is_login: Option<bool>,
    pub checked_at_ms: Option<i64>,
    pub nickname: Option<String>,
    pub mid: Option<i64>,
    pub face_url: Option<String>,
    pub stale: bool,
}

/// 扫码登录：申请到的二维码链接与轮询用的 key。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QrLoginSession {
    pub url: String,
    pub qrcode_key: String,
}

/// 扫码轮询状态；`confirmed` 时由服务层写入 Cookie，不把凭据下发前端。
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QrLoginStatus {
    Pending,
    Scanned,
    Confirmed,
    Expired,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QrLoginPoll {
    pub status: QrLoginStatus,
}

/// 账号态来源里的一条视频。只保留“能点开去听”所需的字段，
/// 不携带简介、分区等与听音频无关的数据。
///
/// 进度三件套只有历史流会给：`progress_ms` 是看到的位置，`page_no` 是
/// 多分 P 视频的 P 序号，`author_mid` 用于按 UP 归集观看记录。其他来源
/// 一律为 `None`，账号列表的展示逻辑不依赖它们。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedVideo {
    pub source_video_id: String,
    pub title: String,
    pub author: String,
    pub duration_ms: i64,
    pub cover_url: Option<String>,
    pub published_at_ms: Option<i64>,
    #[serde(default)]
    pub progress_ms: Option<i64>,
    #[serde(default)]
    pub page_no: Option<u32>,
    #[serde(default)]
    pub author_mid: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeedPage {
    pub items: Vec<FeedVideo>,
    pub has_more: bool,
    /// 仅历史列表使用：下一页游标，原样回传。
    pub cursor: Option<String>,
}

impl FeedPage {
    pub fn empty() -> Self {
        Self {
            items: Vec::new(),
            has_more: false,
            cursor: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteFolder {
    pub media_id: i64,
    pub title: String,
    pub media_count: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FollowingUser {
    pub mid: i64,
    pub name: String,
    pub face_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FollowingPage {
    pub users: Vec<FollowingUser>,
    pub has_more: bool,
}

impl FollowingPage {
    pub fn empty() -> Self {
        Self {
            users: Vec::new(),
            has_more: false,
        }
    }
}

/// 观看记录的来源：B 站网页端的历史，还是本应用内的播放。
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WatchSource {
    Web,
    App,
}

impl WatchSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::App => "app",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "web" => Self::Web,
            _ => Self::App,
        }
    }
}

/// 一条跨端观看记录：同一个视频（分 P 维度）只有一条，网页端和软件内
/// 的进度合并保存在这里。`position_ms` 是最近一次看到的位置，
/// `furthest_ms` 是听到过的最远位置，避免回看时进度倒退。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WatchRecord {
    pub bvid: String,
    pub page_no: u32,
    pub author_mid: Option<i64>,
    pub title: String,
    pub author: String,
    pub cover_url: Option<String>,
    pub duration_ms: i64,
    pub position_ms: i64,
    pub furthest_ms: i64,
    pub source: WatchSource,
    pub viewed_at_ms: i64,
    pub updated_at_ms: i64,
}

/// 一次历史同步的结果：`synced=false` 表示命中了节流窗口，返回的是本地缓存。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WatchSync {
    pub records: Vec<WatchRecord>,
    pub synced: bool,
    pub synced_at_ms: Option<i64>,
}
