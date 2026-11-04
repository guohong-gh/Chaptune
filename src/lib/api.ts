import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  AppError,
  AuthCheck,
  AuthStatus,
  LibraryVideo,
  MoveDirection,
  PlaybackSource,
  Playlist,
  PlaylistDetail,
  ResolvedVideo,
  RuntimeConfig,
  SavedTrack,
  Settings,
  StreamErrorPayload,
  VideoDetail,
} from "../types";

export const commands = {
  runtime: () => invoke<RuntimeConfig>("get_runtime_config"),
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
  importCookie: (cookie: string) =>
    invoke<AuthStatus>("import_cookie", { cookie }),
  clearCookie: () => invoke<AuthStatus>("clear_cookie"),
  checkAuth: () => invoke<AuthCheck>("check_auth"),
};

export function listenStreamErrors(
  handler: (payload: StreamErrorPayload) => void,
): Promise<UnlistenFn> {
  return listen<StreamErrorPayload>("playback://stream-error", (event) =>
    handler(event.payload),
  );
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
