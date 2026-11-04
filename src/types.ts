export type TrackStrategy = "chapter" | "page" | "single";

export type AppView = "library" | "favorites" | "playlists";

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
