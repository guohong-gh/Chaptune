import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  AccountProfile,
  AppError,
  AuthCheck,
  AuthStatus,
  FavoriteFolder,
  FeedPage,
  FollowingPage,
  LibraryVideo,
  MoveDirection,
  PlaybackSource,
  Playlist,
  PlaylistDetail,
  QrLoginPoll,
  QrLoginSession,
  ResolvedVideo,
  ResourceStats,
  RuntimeConfig,
  SavedTrack,
  Settings,
  StreamErrorPayload,
  VideoDetail,
  WatchRecord,
  WatchSync,
} from "../types";

export const commands = {
  runtime: () => invoke<RuntimeConfig>("get_runtime_config"),
  getResourceStats: () => invoke<ResourceStats>("get_resource_stats"),
  parseVideo: (input: string) => invoke<ResolvedVideo>("parse_video", { input }),
  listLibrary: () => invoke<LibraryVideo[]>("list_library"),
  getVideo: (videoId: string) => invoke<VideoDetail>("get_video", { videoId }),
  preparePlayback: (trackId: string) =>
    invoke<PlaybackSource>("prepare_playback", { trackId }),
  releaseStream: (token: string) => invoke<void>("release_stream", { token }),
  getSettings: () => invoke<Settings>("get_settings"),
  setAutoplayNext: (enabled: boolean) =>
    invoke<Settings>("set_autoplay_next", { enabled }),
  listFavorites: () => invoke<SavedTrack[]>("list_favorites"),
  setFavorite: (trackId: string, favorite: boolean) =>
    invoke<SavedTrack>("set_favorite", { trackId, favorite }),
  renameTrack: (trackId: string, title: string | null) =>
    invoke<SavedTrack>("rename_track", { trackId, title }),
  listPlaylists: () => invoke<Playlist[]>("list_playlists"),
  createPlaylist: (name: string) =>
    invoke<Playlist>("create_playlist", { name }),
  renamePlaylist: (playlistId: string, name: string) =>
    invoke<Playlist>("rename_playlist", { playlistId, name }),
  deletePlaylist: (playlistId: string) =>
    invoke<void>("delete_playlist", { playlistId }),
  getPlaylist: (playlistId: string) =>
    invoke<PlaylistDetail>("get_playlist", { playlistId }),
  addToPlaylist: (playlistId: string, trackId: string) =>
    invoke<PlaylistDetail>("add_to_playlist", { playlistId, trackId }),
  removeFromPlaylist: (playlistId: string, trackId: string) =>
    invoke<PlaylistDetail>("remove_from_playlist", { playlistId, trackId }),
  movePlaylistItem: (
    playlistId: string,
    trackId: string,
    direction: MoveDirection,
  ) =>
    invoke<PlaylistDetail>("move_playlist_item", {
      playlistId,
      trackId,
      direction,
    }),
  getAuthStatus: () => invoke<AuthStatus>("get_auth_status"),
  importCookie: (cookie: string, replaceExisting = false) =>
    invoke<AuthStatus>("import_cookie", { cookie, replaceExisting }),
  clearCookie: () => invoke<AuthStatus>("clear_cookie"),
  checkAuth: () => invoke<AuthCheck>("check_auth"),
  getAccountProfile: () => invoke<AccountProfile>("get_account_profile"),
  startQrLogin: () => invoke<QrLoginSession>("start_qr_login"),
  pollQrLogin: (qrcodeKey: string) =>
    invoke<QrLoginPoll>("poll_qr_login", { qrcodeKey }),
  feedFavoriteFolders: () =>
    invoke<FavoriteFolder[]>("feed_favorite_folders"),
  feedFavoriteItems: (mediaId: number, page: number) =>
    invoke<FeedPage>("feed_favorite_items", { mediaId, page }),
  feedFollowings: (page: number) =>
    invoke<FollowingPage>("feed_followings", { page }),
  feedSpaceVideos: (mid: number, page: number) =>
    invoke<FeedPage>("feed_space_videos", { mid, page }),
  feedWatchLater: () => invoke<FeedPage>("feed_watch_later"),
  feedHistory: (cursor: string | null) =>
    invoke<FeedPage>("feed_history", { cursor }),
  syncWatchHistory: (pages = 10, force = false) =>
    invoke<WatchSync>("sync_watch_history", { pages, force }),
  listWatchRecords: (limit = 200) =>
    invoke<WatchRecord[]>("list_watch_records", { limit }),
  listWatchRecordsByMid: (mid: number, limit = 200) =>
    invoke<WatchRecord[]>("list_watch_records_by_mid", { mid, limit }),
  recordPlaybackProgress: (input: {
    bvid: string;
    pageNo: number;
    cid: number;
    title: string;
    authorMid?: number | null;
    author?: string;
    coverUrl?: string | null;
    positionMs: number;
    furthestMs: number;
    durationMs: number;
    flush?: boolean;
  }) =>
    invoke<void>("record_playback_progress", {
      bvid: input.bvid,
      pageNo: input.pageNo,
      cid: input.cid,
      title: input.title,
      authorMid: input.authorMid ?? null,
      author: input.author ?? "",
      coverUrl: input.coverUrl ?? null,
      positionMs: Math.round(input.positionMs),
      furthestMs: Math.round(input.furthestMs),
      durationMs: Math.round(input.durationMs),
      flush: input.flush ?? false,
    }),
  setAlwaysOnTop: (enabled: boolean) =>
    invoke<boolean>("set_always_on_top", { enabled }),
  hideMainWindow: () => invoke<void>("hide_main_window"),
  quitApp: () => invoke<void>("quit_app"),
};

export function listenStreamErrors(
  handler: (payload: StreamErrorPayload) => void,
): Promise<UnlistenFn> {
  return listen<StreamErrorPayload>("playback://stream-error", (event) =>
    handler(event.payload),
  );
}

/** 窗口被要求关闭时由 Rust 转发过来，收进托盘 / 退出 / 弹确认由前端决定。 */
export function listenCloseRequests(handler: () => void): Promise<UnlistenFn> {
  return listen("close-requested", () => handler());
}

/** 托盘或界面改变置顶后由 Rust 广播，前端据此同步开关和持久化偏好。 */
export function listenTopChanges(
  handler: (enabled: boolean) => void,
): Promise<UnlistenFn> {
  return listen<boolean>("top-changed", (event) => handler(event.payload));
}

export function toAppError(error: unknown): AppError {
  if (
    typeof error === "object" &&
    error !== null &&
    "code" in error &&
    "message" in error
  ) {
    const value = error as Partial<AppError>;
    return {
      code: String(value.code ?? "INTERNAL_ERROR"),
      message: String(value.message ?? "发生未知错误"),
      retryable: Boolean(value.retryable),
      retryAfterMs:
        typeof value.retryAfterMs === "number" ? value.retryAfterMs : null,
      traceId: String(value.traceId ?? ""),
    };
  }
  if (error instanceof Error) {
    return {
      code: "INTERNAL_ERROR",
      message: error.message || "发生未知错误",
      retryable: false,
      retryAfterMs: null,
      traceId: "",
    };
  }
  return {
    code: "INTERNAL_ERROR",
    message: "发生未知错误",
    retryable: false,
    retryAfterMs: null,
    traceId: "",
  };
}
