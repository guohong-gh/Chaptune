export type TrackStrategy = "chapter" | "page" | "single";

/** 关闭窗口时记住的动作；未设置时每次都弹确认。 */
export type CloseAction = "tray" | "quit";

export type AppView =
  | "library"
  | "favorites"
  | "playlists"
  | "follow"
  | "feed-favorites"
  | "later"
  | "history"
  | "account"
  | "resources";

export interface Video {
  id: string;
  source: string;
  sourceVideoId: string;
  title: string;
  durationMs: number;
  pageCount: number;
  fetchedAtMs: number;
}

export interface Track {
  id: string;
  videoId: string;
  sourceVideoId: string;
  pageNo: number;
  cid: number;
  title: string;
  customTitle?: string | null;
  startMs: number;
  endMs: number;
  orderIndex: number;
  strategy: TrackStrategy;
}

export interface ResolutionWarning {
  code: string;
  pageNo: number | null;
}

export interface ResolvedVideo {
  video: Video;
  tracks: Track[];
  warnings: ResolutionWarning[];
}

export interface LibraryVideo {
  video: Video;
  trackCount: number;
}

export interface VideoDetail {
  video: Video;
  tracks: Track[];
}

export interface SavedTrack {
  trackId: string;
  videoId: string;
  sourceVideoId: string;
  videoTitle: string;
  pageNo: number;
  cid: number;
  title: string;
  customTitle: string | null;
  startMs: number;
  endMs: number;
  orderIndex: number;
  strategy: TrackStrategy;
  favorited: boolean;
  available: boolean;
  createdAtMs: number;
  updatedAtMs: number;
}

export interface Playlist {
  id: string;
  name: string;
  itemCount: number;
  createdAtMs: number;
  updatedAtMs: number;
}

export interface PlaylistItem {
  track: SavedTrack;
  position: number;
}

export interface PlaylistDetail {
  playlist: Playlist;
  items: PlaylistItem[];
}

export type MoveDirection = "up" | "down";

export interface PlaybackSource {
  trackId: string;
  streamToken: string;
  streamUrl: string;
  mimeType: string;
  startMs: number;
  endMs: number;
  expiresAtMs: number | null;
}

export interface RuntimeConfig {
  appVersion: string;
  platform: string;
  proxyBaseUrl: string | null;
  proxyAvailable: boolean;
}

/** 聆章主进程及其子进程的一次资源采样。 */
export interface ResourceStats {
  sampledAtMs: number;
  cpuPercent: number;
  mainCpuPercent: number;
  childCpuPercent: number;
  memoryBytes: number;
  mainMemoryBytes: number;
  childMemoryBytes: number;
  systemMemoryBytes: number;
  processCount: number;
  childProcessCount: number;
  webviewProcessCount: number;
  diskReadBytesPerSec: number;
  diskWriteBytesPerSec: number;
  uptimeSecs: number;
}

export interface Settings {
  autoplayNext: boolean;
}

export interface AuthStatus {
  stored: boolean;
  isLogin: boolean | null;
  checkedAtMs: number | null;
}

export interface AuthCheck {
  isLogin: boolean;
  checkedAtMs: number;
}

/** 个人中心的账号档案；stale 表示刷新失败、展示的是上一次结果。 */
export interface AccountProfile {
  stored: boolean;
  isLogin: boolean | null;
  checkedAtMs: number | null;
  nickname: string | null;
  mid: number | null;
  faceUrl: string | null;
  stale: boolean;
}

export type QrLoginStatus = "pending" | "scanned" | "confirmed" | "expired";

export interface QrLoginSession {
  url: string;
  qrcodeKey: string;
}

export interface QrLoginPoll {
  status: QrLoginStatus;
}

export interface AppError {
  code: string;
  message: string;
  retryable: boolean;
  retryAfterMs: number | null;
  traceId: string;
}

export interface StreamErrorPayload {
  token: string;
  code: string;
  upstreamStatus: number | null;
}

/** 账号态来源里的一条视频，只够“点开去听”。 */
export interface FeedVideo {
  sourceVideoId: string;
  title: string;
  author: string;
  durationMs: number;
  coverUrl: string | null;
  publishedAtMs: number | null;
  /** 仅历史流携带：看到的位置（毫秒）。 */
  progressMs?: number | null;
  /** 仅历史流携带：多分 P 视频的 P 序号。 */
  pageNo?: number | null;
  /** 仅历史流携带：UP 主 mid，用于按 UP 归集。 */
  authorMid?: number | null;
}

/** 观看记录来源：B 站网页端 / 软件内播放。 */
export type WatchSource = "web" | "app";

/** 跨端统一的观看记录，同一 bvid + 分P 只有一条。 */
export interface WatchRecord {
  bvid: string;
  pageNo: number;
  authorMid: number | null;
  title: string;
  author: string;
  coverUrl: string | null;
  durationMs: number;
  positionMs: number;
  furthestMs: number;
  source: WatchSource;
  viewedAtMs: number;
  updatedAtMs: number;
}

/** 历史同步结果；synced=false 表示命中 1 小时节流，返回的是本地缓存。 */
export interface WatchSync {
  records: WatchRecord[];
  synced: boolean;
  syncedAtMs: number | null;
}

/** 从列表点进播放时要恢复的位置。 */
export interface PlaybackResume {
  pageNo: number;
  positionMs: number;
}

/** 从来源列表进入播放时携带的 UP/封面元数据，用于补齐应用内观看记录。 */
export interface FeedPlayMeta {
  authorMid?: number | null;
  author?: string;
  coverUrl?: string | null;
}

export interface FeedPage {
  items: FeedVideo[];
  hasMore: boolean;
  cursor: string | null;
}

export interface FavoriteFolder {
  mediaId: number;
  title: string;
  mediaCount: number;
}

export interface FollowingUser {
  mid: number;
  name: string;
  faceUrl: string | null;
}

export interface FollowingPage {
  users: FollowingUser[];
  hasMore: boolean;
}
