import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  AppError,
  AuthCheck,
  AuthStatus,
  LibraryVideo,
  PlaybackSource,
  ResolvedVideo,
  RuntimeConfig,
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
