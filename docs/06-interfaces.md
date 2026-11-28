# Chaptune（聆章）— S3 接口与契约

- 文档版本：v0.1（S3 基线候选）
- 日期：2026-10-24
- 阶段：S3
- 状态：**S3 门禁通过**（AI 自检 + QA 检查清单；见 `docs/10-s3-gate-review.md`）
- 关联：`docs/05-architecture.md`、`docs/07-data-model.md`、`docs/08-sequences.md`
- 说明：以下为接口签名与行为契约，不是生产实现。所有外部字段以 S2 证据为限；未验证项见 CR-02。

## 1. 约定

- Rust 类型对前端序列化使用 `serde(rename_all = "camelCase")`；TS 类型字段同名。
- 时间统一为 Unix epoch 毫秒（`i64`），播放位置为毫秒；Bilibili 秒字段在适配器内转换。
- ID：
  - `video.id`：确定性 UUID v5，输入 `"{source}:{sourceVideoId}"`。
  - `track.id`：确定性 UUID v5，输入 `"{source}:{sourceVideoId}:{cid}:{strategy}:{startMs}:{endMs}"`；标题不参与。
- 敏感值类型：Cookie 使用 `secrecy::SecretString` 包装；`AudioStreamDescriptor` 不实现 `Serialize`，`Debug` 输出对 URL/头值脱敏，不跨 IPC 暴露上游 URL。
- 所有字符串输入在 IPC 边界做长度/字符校验；错误只返回稳定码、脱敏中文消息和 `traceId`，不返回原始响应/URL/Cookie。

## 2. 领域类型（`crates/core`）

```rust
pub const CHAPTER_END_TOLERANCE_MS: i64 = 2_000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Video {
    pub id: String,
    pub source: String,              // "bilibili"
    pub source_video_id: String,     // bvid
    pub title: String,
    pub duration_ms: i64,
    pub page_count: u32,
    pub fetched_at_ms: i64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TrackStrategy { Chapter, Page, Single }

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub video_id: String,
    pub source_video_id: String,     // bvid；供 resolveAudioStream 使用
    pub page_no: u32,                // 1-based
    pub cid: i64,
    pub title: String,
    pub custom_title: Option<String>,  // CR-04：只改显示名，原始 title 保留
    pub start_ms: i64,
    pub end_ms: i64,
    pub order_index: u32,            // 0-based
    pub strategy: TrackStrategy,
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
    pub title: String,                // 原始标题快照
    pub custom_title: Option<String>, // 显示名；空/None 时用 title
    pub start_ms: i64,
    pub end_ms: i64,
    pub order_index: u32,
    pub strategy: TrackStrategy,
    pub favorited: bool,
    pub available: bool,              // 当前 tracks 表中是否存在
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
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
pub enum MoveDirection { Up, Down }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedVideo {
    pub video: Video,
    pub tracks: Vec<Track>,
    pub warnings: Vec<ResolutionWarning>,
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
```

`AudioStreamDescriptor`（只在 Rust 内使用；不序列化）：

```rust
pub struct AudioStreamDescriptor {
    pub upstream_url: url::Url,
    pub fallback_urls: Vec<url::Url>, // 同一音频轨的备份 CDN；仅代理内部回退
    pub headers: http::HeaderMap,     // 只允许 Referer/User-Agent 等安全头
    pub mime_type: String,            // 规范化为 "audio/mp4"
    pub expires_at_ms: Option<i64>,   // 只有平台明确给出时才填；不从 URL 猜测
}
```

- `fallback_urls` 只在主 CDN 返回可重试错误时由代理内部尝试；不预取、不持久化、不写日志、不跨 IPC。

### 2.1 Track 生成输入与规则

```rust
pub struct ChapterSpan {
    pub start_ms: i64,
    pub end_ms: i64,
    pub title: String,
}

pub struct PlaybackUnit {
    pub page_no: u32,
    pub cid: i64,
    pub duration_ms: i64,
    pub title: String,                // pages[].part；缺失时由适配器填 "P{page}"
    pub chapters: Option<Vec<ChapterSpan>>, // None=字段缺失；Some=字段存在（可能非法）
}

pub struct TrackBuildInput {
    pub source: String,
    pub source_video_id: String,
    pub video_title: String,
    pub video_duration_ms: i64,
    pub units: Vec<PlaybackUnit>,
}

pub fn build_tracks(input: TrackBuildInput) -> Result<(Vec<Track>, Vec<ResolutionWarning>), AppError>;
```

规则（与 FR-04/D-01/D-06/D-07 一致）：

1. 单P：
   - `chapters` 经校验有 ≥2 条有效区间 → 每条生成 `chapter` Track。
   - 否则 → 1 条 `single` Track，标题=视频标题，start=0，end=视频时长。
2. 多P：
   - 对每个 P 独立探测。有 ≥2 条有效章节的 P → `chapter` Tracks。
   - 没有任何 P 有有效章节 → 每个 P 1 条 `page` Track，标题=分P标题，start=0，end=该P时长。
   - 部分 P 有章节 → 有章节的 P 用 `chapter`；无章节的 P 用 1 条 `single` Track（标题=分P标题，start=0，end=该P时长）。
3. 章节有效性：
   - `start_ms >= 0`、`end_ms > start_ms`、`end_ms <= page_duration_ms + 2000`。
   - 排序后不得重叠；重叠视为整组非法，回退（不猜测/不拼接）。
   - 标题 `content` 为空/纯空白视为该章节非法；剩余不足 2 条则回退。
   - `end_ms > page_duration_ms` 时钳制到 page duration；钳制后仍 `end > start`。
   - 不要求首段从 0 开始、不要求末段等于总时长；缺口不生成填充 Track（D-06）。
4. 所有 Track 按播放顺序生成：多P先按 `page_no`，同P内按 `start_ms`；`order_index` 连续。
5. 章节探测失败（网络/结构）不阻塞整个视频：该P回退为 `single`，记录 `CHAPTER_PROBE_FAILED` warning；核心字段（标题/时长/cid）失败才返回 `API_CHANGED`。

## 3. SourceAdapter（`crates/adapters`）

```rust
#[async_trait::async_trait]
pub trait SourceAdapter: Send + Sync {
    fn id(&self) -> &'static str; // "bilibili"
    fn can_handle(&self, input: &str) -> bool;

    async fn resolve_video(&self, input: &str) -> Result<ResolvedVideo, AppError>;
    async fn resolve_audio_stream(&self, track: &Track)
        -> Result<AudioStreamDescriptor, AppError>;

    /// 校验并规范化用户输入（SESSDATA 或完整 Cookie）；不记录/不打印。
    fn normalize_credential(&self, input: &str) -> Result<SecretCookie, AppError>;

    /// 只读检查登录态；Bilibili 调用 nav。
    async fn check_auth(&self) -> Result<AuthCheck, AppError>;
}
```

- `resolve_video` 只做元数据/章节，不请求音频 URL。
- `resolve_audio_stream` 每次调用都实时请求 playurl；不得读缓存 URL。
- `can_handle` 只做本地语法判断；非法输入不得触发网络。
- `normalize_credential` 只做格式校验；真实有效性由 `check_auth` 判断。
- 适配器内部可以有 `BilibiliApi`、`BilibiliUrl`、`DashSelector`、`ErrorMapper`、`RequestSigner`，但这些类型不得出现在 core/proxy/UI。

### 3.1 Bilibili API 契约（仅已观察部分）

| 用途 | 请求 | 关键字段 | 证据 |
|---|---|---|---|
| 视频/分P | `GET https://api.bilibili.com/x/web-interface/view?bvid={bvid}` | `data.title`、`duration`（秒）、`pages[].cid/page/part/duration` | P-10 |
| 章节 | `GET https://api.bilibili.com/x/player/v2?bvid={bvid}&cid={cid}` | `data.view_points[].type/from/to/content` | P-02 |
| 音频 | `GET https://api.bilibili.com/x/player/playurl?bvid={bvid}&cid={cid}&fnval=16&fnver=0` | `data.dash.audio[]` | P-03 |
| 登录态 | `GET https://api.bilibili.com/x/web-interface/nav` | `data.isLogin`、`code` | P-09/P-11 |

- 只使用 HTTPS；`reqwest` 关闭重定向（`Policy::none()`）；若未来需要重定向，必须重新做跨域验证（CR-02）。
- 默认请求头：`User-Agent`（正常桌面浏览器标识 + `Chaptune/0.1.0`）、`Referer: https://www.bilibili.com/`、`Accept: application/json`。
- Cookie 只在 `api.bilibili.com` 请求注入；不注入 `www.bilibili.com`、CDN 或任何第三方域。
- API 并发信号量=2；一次解析序列最多占用 2 个并发。重试最多 1 次，退避 ≥1s；4xx 权限/认证错误不自动重试。
- WBI：P-01 未证明签名必需；S3 只保留 `RequestSigner` 钩子，默认 `NoopSigner`。若出现 `-412` 且存在可用 signer，刷新一次并重试一次；否则 `SIGNATURE_FAILED`。不得硬编码未验证算法。
- 不请求 `dash.video[]` 的任何媒体 URL；playurl 响应中出现视频轨道元数据不算失败（D-04）。

### 3.2 音频选轨

1. 读 `data.dash.audio`；缺失/非数组：
   - 若响应是权限/登录错误 → 走错误映射；
   - 否则 `NO_AUDIO_TRACK` 或 `API_CHANGED`（结构变化）。
2. 过滤 `mimeType == "audio/mp4"` 且 `codecs` 以 `mp4a` 开头的项；按 `bandwidth` 降序。
3. 选最高可用；若最高失败（403/410），D-10 只重新解析一次，不自行无限降级。
4. 读取 `baseUrl`（兼容字段名以 P-03 实际为准；S5 只对已观察字段做映射）；URL 必须 `https`、无 userinfo/fragment。
5. `headers` 只含 `Referer`/`User-Agent`；断言不含 `Cookie`/`Authorization`。
6. `mime_type` 规范化为 `audio/mp4`（P-06：CDN 返回 `application/octet-stream`，前端不依赖该头）。

### 3.3 输入校验

- 裸 BV：`^BV[0-9A-Za-z]{10}$`。
- 完整 URL：`https`，host 仅 `www.bilibili.com` 或 `bilibili.com`；path 匹配 `/video/{BV...}`；允许 query/fragment；`p` 参数忽略（D-09）。
- `b23.tv`：`UNSUPPORTED_URL`，提示“请使用包含 BV 号的完整链接”（D-08）。
- 非 Bilibili、空输入、http、带 userinfo、畸形 BV：`INVALID_URL`，不发网络请求。
- 输入长度上限 2048 字符；Cookie 输入上限 16 KiB；拒绝 CR/LF/NUL。

### 3.4 账号态列表接口（CR-07）

只读、分页（20 条/页），需要有效 Cookie；未登录时映射 `AUTH_REQUIRED`。

| 用途 | 路径 | 关键参数 | 读取字段 |
|---|---|---|---|
| 收藏夹列表 | `GET /x/v3/fav/folder/created/list-all` | `up_mid`（来自会话） | `data.list[].id/title/media_count` |
| 收藏夹内容 | `GET /x/v3/fav/resource/list` | `media_id`, `pn`, `ps=20`, `platform=web`, `order=mctime`, `type=0` | `data.medias[]`、`data.has_more` |
| 关注 UP | `GET /x/relation/followings` | `vmid`, `pn`, `ps=20`, `order=desc`, `order_type=attention` | `data.list[].mid/uname/face`、`data.total` |
| UP 空间视频 | `GET /x/space/wbi/arc/search` | `mid`, `pn`, `ps=20` + WBI | `data.list.vlist[]`、`data.page.count` |
| 稍后再看 | `GET /x/v2/history/toview` | 无（Cookie 鉴权） | `data.list[].bvid/title/cover/duration/owner.name` |
| 历史 | `GET /x/web-interface/history/cursor` | `max`, `view_at`, `business`（可空） | `data.list[].history.bvid`、`data.cursor` |

约定：

1. **WBI**：`img_url`/`sub_url` 取文件名主干（限 hex、≤64 字符）拼 mixin key；参数按 key 排序，值先滤 `!'()*` 再 percent-encode（保留 `A-Za-z0-9-_.~`）；`wts` 参与签名，`w_rid = md5(query + mixin_key)`。
2. **会话缓存**：`mid` 与 WBI key 缓存 300s，导入/清除 Cookie 时失效；一次用户动作只发一次列表请求。
3. **字段白名单**：`FeedVideo` 只保留 `bvid/title/author/durationMs/coverUrl/publishedAtMs`；无 `bvid` 的条目丢弃。
4. **封面/头像**：只接受 `*.hdslb.com` 的 https，`http://` 自动升级，其余丢弃；封面叠加 `@160w_100h_1c.webp`、UP 头像叠加 `@80w_80h_1c.webp` 缩略。WebView 页面声明 `no-referrer`，否则 hdslb 对 `http://tauri.localhost/` 返回 403。
5. **游标**：历史接口的 `cursor` 以 JSON 字符串原样回传，不解释内部字段。
6. 不做收藏夹编辑、关注/取关、删除历史；推荐流、分区、榜单不提供（`SourceUnsupported`）。
7. **账号档案（CR-09）**：复用 `GET /x/web-interface/nav` 读取 `isLogin/mid/uname/face`；`face` 统一升级 https，非 https/协议相对地址丢弃；`-101` 视为“未登录”而不是错误，网络失败仍上报。`AccountProfile` 字段：`stored / isLogin / checkedAtMs / nickname / mid / faceUrl / stale`（camelCase）；5 分钟缓存，无 Cookie 不发起请求，刷新失败回退上次成功结果并标记 `stale`。
8. **扫码登录（CR-10）**：`GET https://passport.bilibili.com/x/passport-login/web/qrcode/generate?source=main-fe-header` 返回 `url`（必须 https）与 `qrcode_key`；`GET .../qrcode/poll?qrcode_key=&source=` 按 `data.code` 映射 86101 未扫描、86090 已扫描待确认、0 成功、86038 已失效（数字与字符串两种写法都接受）。成功后优先从轮询响应的 `Set-Cookie` 取 `SESSDATA`、`bili_jct`、`DedeUserID`、`DedeUserID__ckMd5` 拼 Cookie；响应头缺失时回退 `data.url` 的原始查询串（保留 `%2C`，不解码）。`qrcode_key` 只允许 1～128 位 `[A-Za-z0-9_-]`。凭据只进 Windows 凭据库，命令只返回 `QrLoginPoll { status }`。

## 4. 凭据与认证（`crates/auth-vault` + `crates/app`）

```rust
pub struct SecretCookie(secrecy::SecretString);
impl SecretCookie {
    pub fn expose(&self) -> &str; // 只在构造请求头时调用
}

pub trait CookieProvider: Send + Sync {
    fn cookie(&self) -> Result<Option<SecretCookie>, AppError>;
}

pub trait CredentialStore: CookieProvider {
    fn status(&self) -> Result<CredentialStatus, AppError>;
    fn set_cookie(&self, cookie: SecretCookie) -> Result<(), AppError>;
    fn clear(&self) -> Result<(), AppError>;
}

pub struct CredentialStatus { pub stored: bool }
pub struct AuthCheck { pub is_login: bool, pub checked_at_ms: i64 }
pub struct AuthStatus {
    pub stored: bool,
    pub is_login: Option<bool>,
    pub checked_at_ms: Option<i64>,
}
```

- Windows 实现：`keyring = { version = "3", features = ["windows-native"] }`；service `com.chaptune.credentials`，user `bilibili-cookie`。
- 只存一个 Cookie 条目；`set_cookie` 覆盖旧值；`clear` 删除；删除后读取必须返回 `None`。
- `normalize_credential`：
  - 输入含 `=`：按完整 Cookie 处理，必须含 `SESSDATA=`（大小写不敏感），原样保存（去除首尾空白）；
  - 输入不含 `=` 且匹配 `^[A-Za-z0-9%._~-]+$`：规范化为 `SESSDATA=<input>`；
  - 其他：`INVALID_COOKIE`；不回显输入。
- `check_auth` 调用 nav：`isLogin=true` → 已登录；`-101` → 未登录/失效；网络错误 → `NETWORK_ERROR`，不自动清除已存 Cookie。
- 登录状态只在内存/命令返回；不写 SQLite、localStorage/sessionStorage、日志。
- 非 Windows 平台后续用 `apple-native`/`sync-secret-service`，本期不打包；core 不出现 Windows 类型。

## 5. 存储（`crates/storage`）

```rust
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
    fn add_to_playlist(&self, playlist_id: &str, track_id: &str) -> Result<PlaylistDetail, AppError>;
    fn remove_from_playlist(&self, playlist_id: &str, track_id: &str) -> Result<PlaylistDetail, AppError>;
    fn move_playlist_item(
        &self,
        playlist_id: &str,
        track_id: &str,
        direction: MoveDirection,
    ) -> Result<PlaylistDetail, AppError>;
    fn integrity_check(&self) -> Result<(), AppError>;
}

pub struct LibraryVideo { pub video: Video, pub track_count: u32 }
pub struct VideoDetail { pub video: Video, pub tracks: Vec<Track> }
pub struct Settings { pub autoplay_next: bool }
```

- 同步 trait；`app` 用 `spawn_blocking` 调用，避免阻塞 Tokio worker。
- `upsert_resolved` 单事务：upsert video → 删除该 video 旧 tracks → 插入新 tracks → commit；失败回滚。
- 任何方法不得读写音频/流 URL/Cookie；不得把完整 URL 作为列或索引。
- 具体 schema/迁移/事务见 `docs/07-data-model.md`。

## 6. 本地流代理（`crates/stream-proxy`）

```rust
pub struct ProxyLimits {
    pub max_concurrent: usize,        // 4
    pub per_stream_bytes: usize,      // 8 MiB
    pub total_bytes: usize,           // 32 MiB
    pub idle_timeout: Duration,       // 30s
    pub connect_timeout: Duration,    // 10s
    pub first_byte_timeout: Duration, // 15s
    pub chunk_size: usize,            // 64 KiB
}

pub struct StreamProxy;
impl StreamProxy {
    pub async fn start(
        limits: ProxyLimits,
        status_sink: Arc<dyn UpstreamStatusSink>,
    ) -> Result<ProxyHandle, ProxyError>;
}

pub struct ProxyHandle { /* base_url, registry, shutdown */ }
impl ProxyHandle {
    pub fn base_url(&self) -> &url::Url;
    pub fn register(&self, upstream: UpstreamDescriptor)
        -> Result<StreamTicket, ProxyError>;
    pub fn release(&self, token: &str); // 幂等
    pub async fn shutdown(&self);
}

pub struct UpstreamDescriptor {
    pub url: url::Url,                // 只由适配器提供；https；无 userinfo/fragment
    pub fallback_urls: Vec<url::Url>, // 主 URL 失败时的备份；不写日志
    pub headers: http::HeaderMap,     // 禁止 Cookie/Authorization
    pub mime_type: String,            // 规范化为 "audio/mp4"
    pub expires_at_ms: Option<i64>,
}

pub struct StreamTicket {
    pub token: String,                // 128-bit 随机，base64url；不持久化
    pub url: String,                  // http://127.0.0.1:{port}/stream/{token}
    pub expires_at_ms: Option<i64>,
}

pub trait UpstreamStatusSink: Send + Sync {
    fn on_status(&self, event: UpstreamStatusEvent);
}

pub struct UpstreamStatusEvent {
    pub token: String,
    pub status: u16,                  // 403/404/410/412/416/429/5xx
    pub kind: UpstreamStatusKind,
}

pub enum UpstreamStatusKind {
    ExpiredOrForbidden,
    NotFound,
    RangeNotSatisfiable,
    RateLimited,
    UpstreamServerError,
}
```

### 6.1 HTTP 契约

| 项 | 规则 |
|---|---|
| 监听 | 仅 `127.0.0.1`，端口 `0` 由 OS 分配；不得绑定 `0.0.0.0`/IPv6 |
| 路径 | 仅 `GET/HEAD /stream/{token}`；未知路径 404；其他方法 405 |
| token | 128-bit 随机；注册表内存；未知/已释放 404；不写日志 |
| 上游 | 只访问 `register` 的 HTTPS URL；不跟随重定向；不读取用户 URL |
| 请求头 | 透传 `Range`；注入注册的 Referer/UA；拒绝 `Cookie`/`Authorization` 注册 |
| 响应 | 透传 200/206/416；`Content-Range`/`Content-Length`/`Accept-Ranges`；`Content-Type` 规范化为 `audio/mp4`；加 `Cache-Control: no-store`、`Pragma: no-cache` |
| 安全头 | 剥离 `Set-Cookie`、`Content-Disposition`、`Location`；不返回上游 `Server` 细节 |
| CORS | 仅允许 Tauri origin（`http://tauri.localhost` / `https://tauri.localhost`）；不使用 `*`；不启用 credentials |
| 并发 | 信号量 4；无许可返回 429 + `Retry-After: 1`；不排队无限等待 |
| 内存 | 流式 `Body`；chunk 64 KiB；不整段读入；单流/总预算硬上限 |
| 空闲 | 无活动连接 30s 回收；活动流不回收；切歌/退出立即 abort |
| 错误 | 403/410/412 → `ExpiredOrForbidden`；404 → `NotFound`；416 → `RangeNotSatisfiable`；429 → `RateLimited`；5xx → `UpstreamServerError`；通知 app |
| HEAD | 转发 HEAD；不返回 body；保留 `Content-Length`/`Content-Range`/`Accept-Ranges` |

- 后缀 Range（`bytes=-1024`）按上游 416 透传，不自行拼接（P-06）。
- `Content-Type` 上游为 `application/octet-stream`；代理规范化为 `audio/mp4`，前端不依赖上游头。
- 代理不实现 Bilibili 错误码；`app` 把 `UpstreamStatusEvent` 映射为 `STREAM_EXPIRED`/`RATE_LIMITED`/`PROXY_ERROR`。

## 7. 应用服务与 Tauri 命令

### 7.1 `AppService` 用例

```rust
pub struct AppService { /* adapter, store, vault, proxy, settings */ }

impl AppService {
    pub async fn parse_video(&self, input: &str) -> Result<ResolvedVideo, AppError>;
    pub async fn list_library(&self) -> Result<Vec<LibraryVideo>, AppError>;
    pub async fn get_video(&self, video_id: &str) -> Result<VideoDetail, AppError>;
    pub async fn prepare_playback(&self, track_id: &str) -> Result<PlaybackSource, AppError>;
    pub fn release_stream(&self, token: &str);
    pub async fn get_settings(&self) -> Result<Settings, AppError>;
    pub async fn set_autoplay_next(&self, enabled: bool) -> Result<Settings, AppError>;
    pub async fn list_favorites(&self) -> Result<Vec<SavedTrack>, AppError>;
    pub async fn set_favorite(&self, track_id: &str, favorite: bool) -> Result<SavedTrack, AppError>;
    pub async fn rename_track(&self, track_id: &str, title: Option<&str>) -> Result<SavedTrack, AppError>;
    pub async fn list_playlists(&self) -> Result<Vec<Playlist>, AppError>;
    pub async fn create_playlist(&self, name: &str) -> Result<Playlist, AppError>;
    pub async fn rename_playlist(&self, playlist_id: &str, name: &str) -> Result<Playlist, AppError>;
    pub async fn delete_playlist(&self, playlist_id: &str) -> Result<(), AppError>;
    pub async fn get_playlist(&self, playlist_id: &str) -> Result<PlaylistDetail, AppError>;
    pub async fn add_to_playlist(&self, playlist_id: &str, track_id: &str) -> Result<PlaylistDetail, AppError>;
    pub async fn remove_from_playlist(&self, playlist_id: &str, track_id: &str) -> Result<PlaylistDetail, AppError>;
    pub async fn move_playlist_item(
        &self,
        playlist_id: &str,
        track_id: &str,
        direction: MoveDirection,
    ) -> Result<PlaylistDetail, AppError>;
    pub async fn auth_status(&self) -> Result<AuthStatus, AppError>;
    pub async fn import_cookie(&self, input: &str) -> Result<AuthStatus, AppError>;
    pub async fn clear_cookie(&self) -> Result<AuthStatus, AppError>;
    pub async fn check_auth(&self) -> Result<AuthCheck, AppError>;
    pub async fn account_profile(&self) -> Result<AccountProfile, AppError>;
    pub async fn login_qrcode(&self) -> Result<QrLoginSession, AppError>;
    pub async fn poll_login_qrcode(&self, qrcode_key: &str) -> Result<QrLoginPollResult, AppError>;
}
```

`prepare_playback` 步骤：

1. `get_track`；不存在 → `STORAGE_ERROR`（或 `NOT_FOUND`；前端提示曲目已变化）。
2. 调 `resolve_audio_stream(track)`。
3. 若 `expires_at_ms` 已过期：重新解析一次；仍过期 → `STREAM_EXPIRED`。
4. 校验 descriptor：https、无 Cookie/Authorization、mimeType `audio/mp4`。
5. `proxy.register`；失败 → `PROXY_ERROR`/`STREAM_EXPIRED`。
6. 返回 `PlaybackSource`；不持久化 URL/token。

`PlaybackSource`：

```rust
#[derive(Serialize)]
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
```

### 7.2 Tauri commands

| 命令 | 入参 | 返回 | 备注 |
|---|---|---|---|
| `get_runtime_config` | 无 | `RuntimeConfig` | 启动时调用；不含秘密 |
| `get_resource_stats` | 无 | `ResourceStats` | 读取后台最近一次采样（每秒一次），不阻塞页面；只统计聆章主进程及其后代进程 |
| `parse_video` | `{ input: string }` | `ResolvedVideo` | 校验+解析+持久化 |
| `list_library` | 无 | `LibraryVideo[]` | 离线可用 |
| `get_video` | `{ videoId: string }` | `VideoDetail` | 离线可用 |
| `prepare_playback` | `{ trackId: string }` | `PlaybackSource` | 每次重新解析 |
| `release_stream` | `{ token: string }` | `null` | 幂等 |
| `get_settings` | 无 | `Settings` | |
| `set_autoplay_next` | `{ enabled: boolean }` | `Settings` | 立即生效 |
| `list_favorites` | 无 | `SavedTrack[]` | 只读 SQLite，不访问 B 站 |
| `set_favorite` | `{ trackId: string, favorite: boolean }` | `SavedTrack` | 收藏/取消收藏 |
| `rename_track` | `{ trackId: string, title: string \| null }` | `SavedTrack` | 只改显示名；null/空恢复原名 |
| `list_playlists` | 无 | `Playlist[]` | 含 itemCount |
| `create_playlist` | `{ name: string }` | `Playlist` | 名称 trim/长度校验 |
| `rename_playlist` | `{ playlistId: string, name: string }` | `Playlist` | |
| `delete_playlist` | `{ playlistId: string }` | `null` | 级联删除成员 |
| `get_playlist` | `{ playlistId: string }` | `PlaylistDetail` | 缺失分段 `available=false` |
| `add_to_playlist` | `{ playlistId: string, trackId: string }` | `PlaylistDetail` | 重复添加忽略 |
| `remove_from_playlist` | `{ playlistId: string, trackId: string }` | `PlaylistDetail` | |
| `move_playlist_item` | `{ playlistId: string, trackId: string, direction: "up" \| "down" }` | `PlaylistDetail` | 越界 no-op |
| `get_auth_status` | 无 | `AuthStatus` | 不发起网络 |
| `import_cookie` | `{ cookie: string }` | `AuthStatus` | 存储后可选 check |
| `clear_cookie` | 无 | `AuthStatus` | 删除凭据 |
| `check_auth` | 无 | `AuthCheck` | nav 只读检查 |
| `get_account_profile` | 无 | `AccountProfile` | 5 分钟缓存；无 Cookie 不发请求；失败回退上次结果并标 `stale` |
| `start_qr_login` | 无 | `QrLoginSession` | passport 申请二维码；只接受 https 链接 |
| `poll_qr_login` | `qrcodeKey` | `QrLoginPoll` | 四种状态；确认后写入凭据库并清档案缓存，不返回 Cookie |
| `feed_favorite_folders` | 无 | `FavoriteFolder[]` | 只读；需有效 Cookie |
| `feed_favorite_items` | `{ mediaId: number, page: number }` | `FeedPage` | 每页 20 条 |
| `feed_followings` | `{ page: number }` | `FollowingPage` | 关注 UP 列表 |
| `feed_space_videos` | `{ mid: number, page: number }` | `FeedPage` | 需 WBI 签名 |
| `feed_watch_later` | 无 | `FeedPage` | 稍后再看 |
| `feed_history` | `{ cursor: string \| null }` | `FeedPage` | 游标原样回传 |
| `sync_watch_history` | `{ pages?: number, force?: boolean }` | `WatchSync` | 拉最近 1–10 页历史并入本地观看记录；1 小时节流，`force` 供手动刷新 |
| `list_watch_records` | `{ limit?: number }` | `WatchRecord[]` | 按最近观看时间倒序，最多 200 条 |
| `list_watch_records_by_mid` | `{ mid: number, limit?: number }` | `WatchRecord[]` | UP 维度归集，用于空间页「我听过的」 |
| `record_playback_progress` | `{ bvid, pageNo, cid, title, positionMs, furthestMs, durationMs, flush?: boolean }` | `null` | 播放中每 5 秒落本地；`flush=true`（暂停/切歌/退出）立即回写 B 站，否则最多 60 秒一次；只进不退 |
| `set_always_on_top` | `{ enabled: boolean }` | `boolean` | 后端直接设置窗口 |
| `hide_main_window` | 无 | `null` | 收进托盘 |

`RuntimeConfig`：

```rust
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeConfig {
    pub app_version: String,
    pub platform: String,             // "windows"
    pub proxy_base_url: Option<String>,
    pub proxy_available: bool,
}
```

`ResourceStats`（`src-tauri/src/resources.rs`，每秒由后台线程刷新，命令只读缓存）：

```rust
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceStats {
    pub sampled_at_ms: u64,
    pub cpu_percent: f32,           // 主 + 子进程合计，除以逻辑核心数，0–100
    pub main_cpu_percent: f32,
    pub child_cpu_percent: f32,
    pub memory_bytes: u64,          // 工作集合计
    pub main_memory_bytes: u64,
    pub child_memory_bytes: u64,
    pub system_memory_bytes: u64,
    pub process_count: u32,         // 主进程 + 后代
    pub child_process_count: u32,
    pub webview_process_count: u32,
    pub disk_read_bytes_per_sec: u64,
    pub disk_write_bytes_per_sec: u64,
    pub uptime_secs: u64,
}
```

### 7.3 Tauri events

| 事件 | 载荷 | 触发 |
|---|---|---|
| `playback://stream-error` | `{ token: string, code: ErrorCode, upstreamStatus?: number }` | 代理收到 403/404/410/412/416/429/5xx |
| `playback://auth-changed` | `{ stored: boolean }` | 导入/清除成功（可选；前端也可用命令返回） |

- 事件载荷不含上游 URL/Cookie/query。
- 前端收到 `stream-error` 后：停止 audio、清空 src、释放 token、显示错误；不自动无限重试。

## 8. 错误码与映射

```rust
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidUrl, UnsupportedUrl, VideoNotFound, AccessDenied,
    AuthRequired, AuthExpired, InvalidCookie,
    SignatureFailed, RiskControl, RateLimited,
    StreamExpired, NoAudioTrack, ApiChanged,
    NetworkError, ProxyError, StorageError, CredentialStoreError,
    PlaybackError, RangeNotSatisfiable, PlatformError, InvalidInput,
    PlaylistNotFound, SourceUnsupported, InternalError,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,        // 脱敏中文
    pub retryable: bool,
    pub retry_after_ms: Option<u64>,
    pub trace_id: String,       // 随机；日志可关联；不含敏感值
}
```

| 条件 | 错误码 | 重试 | 中文提示（示例） |
|---|---|---|---|
| 空/畸形/非 B 站 URL | `INVALID_URL` | 否 | 请输入包含 BV 号的 Bilibili 视频链接 |
| `b23.tv` | `UNSUPPORTED_URL` | 否 | 请使用包含 BV 号的完整链接 |
| `-400` / `-404` | `VIDEO_NOT_FOUND` | 否 | 视频不存在或链接有误 |
| HTTP 403 / 已知权限码 | `ACCESS_DENIED` | 否 | 无权访问该内容，请确认账号权限 |
| `-101` 且未存 Cookie | `AUTH_REQUIRED` | 否 | 该内容需要登录，请导入 Cookie |
| `-101` 且已存 Cookie | `AUTH_EXPIRED` | 否 | 登录已失效，请重新导入 Cookie |
| Cookie 格式非法 | `INVALID_COOKIE` | 否 | Cookie 格式不正确 |
| `-412` / 签名失败 | `SIGNATURE_FAILED` | 是（最多 1 次） | 请求校验失败，请稍后重试 |
| `-352` | `RISK_CONTROL` | 是（退避后手动） | 请求被风控拦截，请稍后重试 |
| HTTP 429 | `RATE_LIMITED` | 是（按 `Retry-After`） | 请求过于频繁，请稍后重试 |
| CDN 403/410/412 | `STREAM_EXPIRED` | 是（手动重试 1 次） | 音频流已过期，请重试 |
| 代理 416 | `RANGE_NOT_SATISFIABLE` | 是（重新解析） | 音频范围请求失败，请重试 |
| 无 `dash.audio` 可用轨 | `NO_AUDIO_TRACK` | 否 | 没有可播放的音频轨道 |
| 字段缺失/结构变化 | `API_CHANGED` | 否 | 接口结构变化，请稍后重试或更新 |
| 超时/DNS/5xx | `NETWORK_ERROR` | 是 | 网络异常，请检查连接后重试 |
| 代理注册/启动失败 | `PROXY_ERROR` | 是 | 本地播放服务不可用 |
| SQLite/迁移失败 | `STORAGE_ERROR` | 否 | 本地数据读取失败 |
| 凭据库失败 | `CREDENTIAL_STORE_ERROR` | 否 | 系统凭据库不可用 |
| 播放器 seek/加载失败 | `PLAYBACK_ERROR` | 是 | 播放失败，请重试 |
| 未识别平台码 | `PLATFORM_ERROR` | 否 | B 站返回未识别错误（诊断号） |
| 来源不支持（推荐/分区/榜单等） | `SOURCE_UNSUPPORTED` | 否 | 当前内容来源不支持该功能 |
| 兜底 | `INTERNAL_ERROR` | 否 | 发生内部错误（诊断号） |

说明：

- P-11 曾建议 `-352` → `RATE_LIMITED`；S3 细化为 `RISK_CONTROL`（P-01 显示为风控校验失败），HTTP 429 才用 `RATE_LIMITED`。两者都不自动循环重试。
- 权限/付费/地区真实码未验证（CR-02）；未知码不得猜测成 `ACCESS_DENIED`，落 `PLATFORM_ERROR`，S6 补测后回写。
- `AppError.message` 由后端生成中文；前端可按 `code` 覆盖更具体文案；不得展示原始 `message`/HTML。

## 9. 前端契约

### 9.1 IPC 客户端

```ts
export type ErrorCode =
  | "INVALID_URL" | "UNSUPPORTED_URL" | "VIDEO_NOT_FOUND" | "ACCESS_DENIED"
  | "AUTH_REQUIRED" | "AUTH_EXPIRED" | "INVALID_COOKIE"
  | "SIGNATURE_FAILED" | "RISK_CONTROL" | "RATE_LIMITED"
  | "STREAM_EXPIRED" | "NO_AUDIO_TRACK" | "API_CHANGED"
  | "NETWORK_ERROR" | "PROXY_ERROR" | "STORAGE_ERROR" | "CREDENTIAL_STORE_ERROR"
  | "PLAYBACK_ERROR" | "RANGE_NOT_SATISFIABLE" | "PLATFORM_ERROR"
  | "INVALID_INPUT" | "PLAYLIST_NOT_FOUND" | "SOURCE_UNSUPPORTED" | "INTERNAL_ERROR";

export interface AppError { code: ErrorCode; message: string; retryable: boolean; retryAfterMs?: number; traceId: string; }

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T>;
```

- 只允许 `src/lib/ipc.ts` 调用 `invoke`；组件不直接 `invoke`。
- 错误统一归一化为 `AppError`；未知异常 → `INTERNAL_ERROR` + 本地 trace。
- 不把 `AppError` 原始对象 `console.log`；只记录 code/traceId。

### 9.2 播放器状态机

```ts
type PlayerState =
  | { kind: "idle" }
  | { kind: "resolving"; trackId: string }
  | { kind: "loading"; trackId: string; token: string }
  | { kind: "playing"; trackId: string; token: string }
  | { kind: "paused"; trackId: string; token: string }
  | { kind: "ended"; trackId: string }
  | { kind: "error"; trackId?: string; error: AppError };
```

| 当前 | 事件 | 下一状态 | 副作用 |
|---|---|---|---|
| idle/ended/error | 选择曲目 | resolving | 释放旧 token/audio；`prepare_playback` |
| resolving | 成功 | loading | 设置 `audio.src`；等待 metadata |
| resolving | 失败 | error | 显示错误；不重试 |
| loading | metadata | loading | `SeekStrategy.seek(startMs/1000)` |
| loading | seek 成功 + play 成功 | playing | 启动 50ms 边界检查 |
| playing | pause | paused | `audio.pause()`；保留 token |
| paused | play | playing | 恢复；若 token 404 → 重新解析一次 |
| playing/paused | endMs | ended | 停止；自动下一首开 → 选择下一首；否则 idle |
| playing/paused | 切歌/停止 | resolving/idle | 释放旧 token；清空 src |
| playing | 流错误事件/audio error | error | 释放 token；显示 `STREAM_EXPIRED` 等 |
| error | 重试 | resolving | 只重新解析一次；失败保持 error |

- `SeekStrategy`：

```ts
export interface SeekStrategy {
  seek(audio: HTMLAudioElement, timeSec: number): Promise<void>;
}
```

默认 `DirectCurrentTimeSeek`：设置 `currentTime`，等待 `seeked`；2s 超时 → `PLAYBACK_ERROR`。后续可替换为 MSE/其他策略，不改状态机。

- 边界：`endMs` 用 50ms 定时器 + `timeupdate` 双保险；到点误差目标 ≤250ms；切歌/停止先释放。
- 自动下一首：设置持久化；末曲停止；关闭时到点停止。
- 不预取下一首；不创建 `<video>`；不调用 Bilibili API。

### 9.3 UI 组件边界

| 组件 | 职责 | 不负责 |
|---|---|---|
| `AppShell` | 布局、视图切换、全局错误 | 业务解析/播放 |
| `ParseBar` | URL 输入、校验提示、触发 `parse_video` | 网络/适配器 |
| `LibraryView` | 视频/曲目列表、选中 | 流解析 |
| `PlayerBar` | 播放控制、进度、自动下一首 | 代理/URL 构造 |
| `AuthPanel` | Cookie 输入、状态、清除/验证 | 日志/持久化明文 |
| `SettingsPanel` | 设置 | DB |
| `ErrorBanner` | 错误码→中文、重试/诊断号 | 原始响应 |

## 10. 契约测试（S5 落地）

1. Rust `serde` 快照：`Video/Track/PlaybackSource/AppError` 的 camelCase 字段与 TS 类型一致。
2. `ErrorMapper` 表驱动测试：已知码、未知码、HTTP 状态、无 Cookie/有 Cookie 分支。
3. `build_tracks` fixture：单P章节/单P无章节/多P全无章节/多P混合/非法章节/缺口/钳制。
4. 代理契约：GET/HEAD/Range/416/429/token/SSRF/跨域/CORS/内存上限。
5. 前端状态机：fake timers + fake audio；seek/end/切歌/重试/自动下一首。
6. 日志：注入 `SESSDATA_TEST_SENTINEL`、`Cookie:`、完整签名 URL，断言 0 次出现。
