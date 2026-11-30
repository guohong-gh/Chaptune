import { useCallback, useEffect, useRef, useState } from "react";

import { AccountView } from "./components/AccountView";
import { AddToPlaylistDialog } from "./components/AddToPlaylistDialog";
import { CloseDialog } from "./components/CloseDialog";
import { ErrorBanner } from "./components/ErrorBanner";
import { FavoritesView } from "./components/FavoritesView";
import { FeedView, type FeedMode } from "./components/FeedView";
import { Header } from "./components/Header";
import { PlayerBar } from "./components/PlayerBar";
import { PlaylistIndex } from "./components/PlaylistIndex";
import { PlaylistView } from "./components/PlaylistView";
import { RenameDialog } from "./components/RenameDialog";
import { ResourceDashboard } from "./components/ResourceDashboard";
import { Sidebar } from "./components/Sidebar";
import { TrackList } from "./components/TrackList";
import {
  commands,
  listenCloseRequests,
  listenStreamErrors,
  listenTopChanges,
  toAppError,
} from "./lib/api";
import { deriveAccountLoginState } from "./lib/account";
import { clamp, strategySummary } from "./lib/format";
import { isPlaybackRate, type PlaybackRate } from "./lib/playback";
import { displayTitle, savedTrackToTrack } from "./lib/tracks";
import type {
  AccountProfile,
  AppError,
  AppView,
  AuthStatus,
  CloseAction,
  FeedPlayMeta,
  LibraryVideo,
  MoveDirection,
  PlaybackResume,
  PlaybackSource,
  Playlist,
  PlaylistDetail,
  ResolvedVideo,
  RuntimeConfig,
  SavedTrack,
  Settings,
  Track,
} from "./types";

type Busy =
  | "parse"
  | "library"
  | "auth"
  | "playback"
  | "favorites"
  | "playlist"
  | null;
type PlaybackPhase = "idle" | "loading" | "playing" | "paused" | "error";

/** 续播时把「整条视频的秒数」映射回某个章节/分P 段。 */
function pickResumeTrack(tracks: Track[], resume: PlaybackResume): Track | null {
  const samePage = tracks.filter((track) => track.pageNo === resume.pageNo);
  const containing = samePage.find(
    (track) => resume.positionMs >= track.startMs && resume.positionMs < track.endMs,
  );
  if (containing) {
    return containing;
  }
  if (samePage.length > 0) {
    return samePage[0];
  }
  return (
    tracks.find(
      (track) =>
        resume.positionMs >= track.startMs && resume.positionMs < track.endMs,
    ) ?? null
  );
}

type DialogState =
  | {
      kind: "add-to-playlist";
      trackId: string;
      trackTitle: string;
    }
  | {
      kind: "rename-track";
      trackId: string;
      currentTitle: string;
      originalTitle: string;
    }
  | {
      kind: "rename-playlist";
      playlistId: string;
      currentName: string;
    };

const STREAM_MESSAGES: Record<string, string> = {
  STREAM_EXPIRED: "音频流已过期，请重试",
  RANGE_NOT_SATISFIABLE: "音频范围请求失败，请重试",
  RATE_LIMITED: "请求过于频繁，请稍后重试",
  NETWORK_ERROR: "音频流连接中断，请重试",
};

const ALWAYS_ON_TOP_PREF = "chaptune.alwaysOnTop";
const SHOW_COVERS_PREF = "chaptune.showCovers";
const CLOSE_ACTION_PREF = "chaptune.closeAction";
const PLAYBACK_RATE_PREF = "chaptune.playbackRate";
const PLAYBACK_TRACE_KEY = "chaptune.playbackTrace";

/** 最近的播放事件（最多 40 条），用于复现“突然暂停”时定位触发来源。 */
function tracePlayback(event: string, currentTime: number | null): void {
  try {
    const raw = window.localStorage.getItem(PLAYBACK_TRACE_KEY);
    const list = raw ? (JSON.parse(raw) as Array<Record<string, unknown>>) : [];
    list.push({ at: Date.now(), event, t: currentTime });
    window.localStorage.setItem(
      PLAYBACK_TRACE_KEY,
      JSON.stringify(list.slice(-40)),
    );
  } catch {
    // 诊断记录失败不影响播放。
  }
}

/** 界面偏好只放 localStorage：既不进 SQLite，也不参与发布门禁。 */
function readBoolPref(key: string, fallback: boolean): boolean {
  try {
    const raw = window.localStorage.getItem(key);
    if (raw === "1") {
      return true;
    }
    if (raw === "0") {
      return false;
    }
  } catch {
    // localStorage 不可用时用默认值。
  }
  return fallback;
}

function writeBoolPref(key: string, value: boolean): void {
  try {
    window.localStorage.setItem(key, value ? "1" : "0");
  } catch {
    // 记录偏好失败不影响主流程。
  }
}

/** 关闭动作只认 tray / quit；没有记录时返回 null，表示每次都弹确认。 */
function readCloseAction(): CloseAction | null {
  try {
    const raw = window.localStorage.getItem(CLOSE_ACTION_PREF);
    return raw === "tray" || raw === "quit" ? raw : null;
  } catch {
    return null;
  }
}

function writeCloseAction(action: CloseAction): void {
  try {
    window.localStorage.setItem(CLOSE_ACTION_PREF, action);
  } catch {
    // 记不住就退回每次确认。
  }
}

function readPlaybackRate(): PlaybackRate {
  try {
    const raw = window.localStorage.getItem(PLAYBACK_RATE_PREF);
    const value = raw ? Number(raw) : Number.NaN;
    if (Number.isFinite(value) && isPlaybackRate(value)) {
      return value;
    }
  } catch {
    // localStorage 不可用时用 1 倍速。
  }
  return 1;
}

function writePlaybackRate(rate: PlaybackRate): void {
  try {
    window.localStorage.setItem(PLAYBACK_RATE_PREF, String(rate));
  } catch {
    // 记录偏好失败不影响播放。
  }
}

function streamError(code: string): AppError {
  return {
    code,
    message: STREAM_MESSAGES[code] ?? "音频流中断，请重试",
    retryable: true,
    retryAfterMs: null,
    traceId: "",
  };
}

export default function App() {
  const [runtime, setRuntime] = useState<RuntimeConfig | null>(null);
  const [library, setLibrary] = useState<LibraryVideo[]>([]);
  const [settings, setSettings] = useState<Settings>({ autoplayNext: true });
  const [auth, setAuth] = useState<AuthStatus | null>(null);
  const [profile, setProfile] = useState<AccountProfile | null>(null);
  const accountLogin = deriveAccountLoginState(auth, profile);
  const [resolved, setResolved] = useState<ResolvedVideo | null>(null);
  const [selectedVideoId, setSelectedVideoId] = useState<string | null>(null);
  const [input, setInput] = useState("");
  const [busy, setBusy] = useState<Busy>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [view, setView] = useState<AppView>("library");
  const [favorites, setFavorites] = useState<SavedTrack[]>([]);
  const [playlists, setPlaylists] = useState<Playlist[]>([]);
  const [selectedPlaylistId, setSelectedPlaylistId] = useState<string | null>(
    null,
  );
  const [playlistDetail, setPlaylistDetail] = useState<PlaylistDetail | null>(
    null,
  );
  const [dialog, setDialog] = useState<DialogState | null>(null);
  const [dialogBusy, setDialogBusy] = useState(false);
  const [alwaysOnTop, setAlwaysOnTop] = useState(() =>
    readBoolPref(ALWAYS_ON_TOP_PREF, true),
  );
  const [showCovers, setShowCovers] = useState(() =>
    readBoolPref(SHOW_COVERS_PREF, true),
  );
  const [playbackRate, setPlaybackRate] = useState<PlaybackRate>(readPlaybackRate);
  const [closePrompt, setClosePrompt] = useState(false);

  const [currentTrack, setCurrentTrack] = useState<Track | null>(null);
  const [source, setSource] = useState<PlaybackSource | null>(null);
  const [phase, setPhase] = useState<PlaybackPhase>("idle");
  const [buffering, setBuffering] = useState(false);
  const [positionMs, setPositionMs] = useState(0);
  const [durationMs, setDurationMs] = useState(0);
  const [volume, setVolume] = useState(0.8);
  const [queue, setQueue] = useState<Track[]>([]);

  const audioRef = useRef<HTMLAudioElement | null>(null);
  const sourceRef = useRef<PlaybackSource | null>(null);
  const phaseRef = useRef<PlaybackPhase>("idle");
  const rateRef = useRef<PlaybackRate>(playbackRate);
  const currentTrackRef = useRef<Track | null>(null);
  const videoDurationsRef = useRef<Record<string, number>>({});
  const videoTitlesRef = useRef<Record<string, string>>({});
  const feedMetaRef = useRef<Record<string, FeedPlayMeta>>({});
  const queueRef = useRef<Track[]>([]);
  const autoNextRef = useRef(true);
  const playRequestRef = useRef(0);
  const feedPlayRequestRef = useRef(0);
  const profileRequestRef = useRef(0);
  const pendingSeekRef = useRef(0);
  const playTrackRef = useRef<
    (track: Track, seekMs?: number, nextQueue?: Track[]) => void
  >(() => {});
  const stopPlaybackRef = useRef<() => void>(() => {});
  const watchSyncStartedRef = useRef(false);

  useEffect(() => {
    queueRef.current = queue;
  }, [queue]);

  useEffect(() => {
    currentTrackRef.current = currentTrack;
  }, [currentTrack]);

  // 进度上报需要整条视频的总时长，章节分段只知道自己那一段。
  useEffect(() => {
    const durations: Record<string, number> = {};
    const titles: Record<string, string> = {};
    for (const item of library) {
      durations[item.video.sourceVideoId] = item.video.durationMs;
      titles[item.video.sourceVideoId] = item.video.title;
    }
    if (resolved) {
      durations[resolved.video.sourceVideoId] = resolved.video.durationMs;
      titles[resolved.video.sourceVideoId] = resolved.video.title;
    }
    videoDurationsRef.current = durations;
    videoTitlesRef.current = titles;
  }, [library, resolved]);

  useEffect(() => {
    autoNextRef.current = settings.autoplayNext;
  }, [settings]);

  useEffect(() => {
    if (audioRef.current) {
      audioRef.current.volume = volume;
    }
  }, [volume]);

  useEffect(() => {
    if (audioRef.current) {
      audioRef.current.defaultPlaybackRate = playbackRate;
      audioRef.current.playbackRate = playbackRate;
    }
  }, [playbackRate]);

  useEffect(() => {
    rateRef.current = playbackRate;
  }, [playbackRate]);

  useEffect(() => {
    phaseRef.current = phase;
  }, [phase]);

  // 诊断：WebView2 遮挡/页面冻结会把媒体管线挂起，且不触发任何媒体事件，
  // 表现为“播放中自动暂停”。把页面可见性与生命周期记进 playbackTrace，
  // 下次复现时可直接判定是否走了这条路径。
  useEffect(() => {
    const at = () => audioRef.current?.currentTime ?? null;
    const onVisibility = () =>
      tracePlayback(`visibility-${document.visibilityState}`, at());
    const onFreeze = () => tracePlayback("page-freeze", at());
    const onResume = () => tracePlayback("page-resume", at());
    const onPageHide = () => tracePlayback("pagehide", at());
    document.addEventListener("visibilitychange", onVisibility);
    const lifecycle = document as EventTarget;
    lifecycle.addEventListener("freeze", onFreeze);
    lifecycle.addEventListener("resume", onResume);
    window.addEventListener("pagehide", onPageHide);
    return () => {
      document.removeEventListener("visibilitychange", onVisibility);
      lifecycle.removeEventListener("freeze", onFreeze);
      lifecycle.removeEventListener("resume", onResume);
      window.removeEventListener("pagehide", onPageHide);
    };
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void listenCloseRequests(() => {
      const action = readCloseAction();
      if (action === "quit") {
        void commands.quitApp();
        return;
      }
      if (action === "tray") {
        void commands.hideMainWindow();
        return;
      }
      setClosePrompt(true);
    }).then((stop) => {
      if (disposed) {
        stop();
      } else {
        unlisten = stop;
      }
    }).catch(() => {
      // 监听失败时保留窗口默认关闭兜底，避免未处理 Promise rejection。
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    let active = true;
    void (async () => {
      try {
        const [
          runtimeConfig,
          videos,
          loadedSettings,
          authStatus,
          loadedFavorites,
          loadedPlaylists,
        ] = await Promise.all([
          commands.runtime(),
          commands.listLibrary(),
          commands.getSettings(),
          commands.getAuthStatus(),
          commands.listFavorites(),
          commands.listPlaylists(),
        ]);
        if (!active) {
          return;
        }
        setRuntime(runtimeConfig);
        setLibrary(videos);
        setSettings(loadedSettings);
        autoNextRef.current = loadedSettings.autoplayNext;
        setAuth(authStatus);
        setFavorites(loadedFavorites);
        setPlaylists(loadedPlaylists);
        const profileRequest = ++profileRequestRef.current;
        void commands
          .getAccountProfile()
          .then((loadedProfile) => {
            if (!active || profileRequest !== profileRequestRef.current) {
              return;
            }
            setProfile(loadedProfile);
            setAuth({
              stored: loadedProfile.stored,
              isLogin: loadedProfile.isLogin,
              checkedAtMs: loadedProfile.checkedAtMs,
            });
          })
          .catch(() => undefined);
      } catch (cause) {
        if (active) {
          setError(toAppError(cause));
        }
      }
    })();
    return () => {
      active = false;
    };
  }, []);

  // 启动时同步一次 B 站历史，让「看过哪些、看到哪」在离线打开时也有数据。
  // 后端有 1 小时节流，重复启动不会反复打网络。
  useEffect(() => {
    if (watchSyncStartedRef.current || !auth?.isLogin) {
      return;
    }
    watchSyncStartedRef.current = true;
    void commands.syncWatchHistory(10, false).catch(() => undefined);
  }, [auth?.isLogin]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listenStreamErrors((payload) => {
      if (payload.token !== sourceRef.current?.streamToken) {
        return;
      }
      audioRef.current?.pause();
      const token = sourceRef.current?.streamToken;
      if (token) {
        void commands.releaseStream(token);
      }
      sourceRef.current = null;
      setSource(null);
      setPhase("error");
      setError(streamError(payload.code));
    })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {
        // Event listening is optional for playback; the command error path
        // still reports failures.
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    return () => {
      playRequestRef.current += 1;
      const token = sourceRef.current?.streamToken;
      if (token) {
        void commands.releaseStream(token);
      }
    };
  }, []);

  useEffect(() => {
    if (!source) {
      return;
    }
    const audio = audioRef.current;
    if (!audio) {
      return;
    }
    let cancelled = false;
    let advanced = false;
    const sourceTrackId = source.trackId;
    const startSec = source.startMs / 1000;
    const endSec = source.endMs / 1000;
    const totalMs = Math.max(0, source.endMs - source.startMs);
    setDurationMs(totalMs);

    // 观看进度上报：每 5 秒、暂停、播完、切歌/退出各写一次。
    // 存的是整条视频的绝对毫秒，章节分段会叠加自己的起点。
    const watchTrack = currentTrackRef.current;
    const watchBvid = watchTrack?.sourceVideoId ?? null;
    const watchPageNo = watchTrack?.pageNo ?? 1;
    const watchCid = watchTrack?.cid ?? 0;
    const watchTitle = watchTrack
      ? (videoTitlesRef.current[watchTrack.sourceVideoId] ??
        displayTitle(watchTrack))
      : "";
    const watchMeta = watchBvid ? feedMetaRef.current[watchBvid] : undefined;
    const videoDurationMs = watchBvid
      ? (videoDurationsRef.current[watchBvid] ?? 0)
      : 0;
    // 多分P 的进度是按「这一 P」算的；章节分段才需要整条视频的时长。
    const watchDurationMs = watchTrack
      ? watchTrack.strategy === "chapter"
        ? videoDurationMs || watchTrack.endMs
        : watchTrack.endMs
      : videoDurationMs;
    const watchStartMs = source.startMs;
    let lastReportedMs = Number.NEGATIVE_INFINITY;
    let furthestWatchMs =
      watchStartMs + clamp(pendingSeekRef.current, 0, totalMs);
    const reportWatch = (force: boolean) => {
      if (!watchBvid) {
        return;
      }
      const relative = clamp((audio.currentTime - startSec) * 1000, 0, totalMs);
      if (!force && Math.abs(relative - lastReportedMs) < 5000) {
        return;
      }
      lastReportedMs = relative;
      const absolute = watchStartMs + relative;
      furthestWatchMs = Math.max(furthestWatchMs, absolute);
      void commands
        .recordPlaybackProgress({
          bvid: watchBvid,
          pageNo: watchPageNo,
          cid: watchCid,
          title: watchTitle,
          authorMid: watchMeta?.authorMid ?? null,
          author: watchMeta?.author ?? "",
          coverUrl: watchMeta?.coverUrl ?? null,
          positionMs: absolute,
          furthestMs: furthestWatchMs,
          durationMs: watchDurationMs,
          flush: force,
        })
        .catch(() => undefined);
    };
    setPhase("loading");
    // audio.load() 会把 playbackRate 重置回 defaultPlaybackRate，
    // 所以换源时必须把当前倍速重新写回，否则记忆的 1.5× 只留在界面上。
    audio.defaultPlaybackRate = rateRef.current;
    audio.playbackRate = rateRef.current;

    const isActiveSource = () =>
      sourceRef.current?.streamToken === source.streamToken;

    const onLoaded = () => {
      if (cancelled || !isActiveSource()) {
        return;
      }
      // 加载完成后兜底一次：部分 WebView 会在资源选定后把倍速打回 1。
      if (audio.playbackRate !== rateRef.current) {
        audio.playbackRate = rateRef.current;
      }
      const requested = startSec + pendingSeekRef.current / 1000;
      try {
        audio.currentTime = Math.max(0, requested);
      } catch {
        // Some streams reject seeking before the first frame; starting at 0
        // is still a valid fallback for a single-track video.
      }
      void audio
        .play()
        .then(() => {
          if (!cancelled) {
            setPhase("playing");
          }
        })
        .catch(() => {
          if (!cancelled) {
            setPhase("paused");
          }
        });
    };

    const onTimeUpdate = () => {
      if (cancelled || !isActiveSource()) {
        return;
      }
      const relative = clamp((audio.currentTime - startSec) * 1000, 0, totalMs);
      setPositionMs(relative);
      reportWatch(false);
      if (!advanced && audio.currentTime >= endSec - 0.08) {
        advanced = true;
        audio.pause();
        const tracks = queueRef.current;
        const index = tracks.findIndex((item) => item.id === sourceTrackId);
        if (autoNextRef.current && index >= 0 && index + 1 < tracks.length) {
          playTrackRef.current(tracks[index + 1]);
        } else {
          setPhase("paused");
        }
      }
    };

    const onEnded = () => {
      if (cancelled || advanced || !isActiveSource()) {
        return;
      }
      advanced = true;
      reportWatch(true);
      const tracks = queueRef.current;
      const index = tracks.findIndex((item) => item.id === sourceTrackId);
      if (autoNextRef.current && index >= 0 && index + 1 < tracks.length) {
        playTrackRef.current(tracks[index + 1]);
      } else {
        setPhase("paused");
      }
    };

    const onError = () => {
      if (cancelled || !audio.error || !isActiveSource()) {
        return;
      }
      const token = sourceRef.current?.streamToken;
      if (token) {
        void commands.releaseStream(token);
      }
      sourceRef.current = null;
      setSource(null);
      setPhase("error");
      setError(streamError("NETWORK_ERROR"));
    };

    const onPlaying = () => {
      if (cancelled || !isActiveSource()) {
        return;
      }
      tracePlayback("playing", audio.currentTime);
      if (phaseRef.current !== "playing") {
        setPhase("playing");
      }
    };

    // 外部的 pause（系统锁屏、音频设备切换、WebView 降级）不会走本应用的
    // 暂停分支，界面会误以为还在播。这里记录并在确认不是用户暂停后尝试续播。
    const onMediaPause = () => {
      if (cancelled || advanced || !isActiveSource()) {
        return;
      }
      tracePlayback("pause", audio.currentTime);
      reportWatch(true);
      window.setTimeout(() => {
        if (cancelled || advanced || !isActiveSource()) {
          return;
        }
        if (!audio.paused || phaseRef.current !== "playing") {
          return;
        }
        if (audio.readyState < 2 || !audio.currentSrc) {
          setPhase("paused");
          return;
        }
        tracePlayback("resume-attempt", audio.currentTime);
        void audio
          .play()
          .then(() => tracePlayback("resumed", audio.currentTime))
          .catch(() => {
            tracePlayback("resume-failed", audio.currentTime);
            setPhase("paused");
          });
      }, 250);
    };

    const onWaiting = () => {
      if (cancelled || !isActiveSource()) {
        return;
      }
      tracePlayback("waiting", audio.currentTime);
    };

    const onStalled = () => {
      if (cancelled || !isActiveSource()) {
        return;
      }
      tracePlayback("stalled", audio.currentTime);
    };

    audio.addEventListener("loadedmetadata", onLoaded);
    audio.addEventListener("timeupdate", onTimeUpdate);
    audio.addEventListener("ended", onEnded);
    audio.addEventListener("error", onError);
    audio.addEventListener("playing", onPlaying);
    audio.addEventListener("pause", onMediaPause);
    audio.addEventListener("waiting", onWaiting);
    audio.addEventListener("stalled", onStalled);

    // 卡顿看门狗：上游 CDN 偶发超时会把音频停在原地，但 phase 仍是 playing、
    // 按钮仍显示“暂停”，看起来就像自己暂停了。这里 3 秒没前进显示“缓冲中”，
    // 8 秒还没动就微移一下位置，重新触发一次 Range 请求把数据接上。
    let stallAnchorTime = audio.currentTime;
    let stallAnchorAt = performance.now();
    let stallVisible = false;
    const stallWatchdog = window.setInterval(() => {
      if (cancelled || !isActiveSource()) {
        return;
      }
      if (audio.paused || advanced) {
        stallAnchorTime = audio.currentTime;
        stallAnchorAt = performance.now();
        if (stallVisible) {
          stallVisible = false;
          setBuffering(false);
        }
        return;
      }
      if (Math.abs(audio.currentTime - stallAnchorTime) > 0.05) {
        stallAnchorTime = audio.currentTime;
        stallAnchorAt = performance.now();
        if (stallVisible) {
          stallVisible = false;
          setBuffering(false);
        }
        return;
      }
      const stalledMs = performance.now() - stallAnchorAt;
      if (!stallVisible && stalledMs > 3000) {
        stallVisible = true;
        setBuffering(true);
      }
      if (stalledMs > 8000) {
        stallAnchorAt = performance.now();
        tracePlayback("stall-reconnect", audio.currentTime);
        try {
          audio.currentTime = audio.currentTime + 0.03;
        } catch {
          // 定位失败就不动位置，只靠下面的 play()
        }
        void audio.play().catch(() => undefined);
      }
    }, 1000);

    audio.src = source.streamUrl;
    audio.playbackRate = rateRef.current;
    audio.load();

    return () => {
      cancelled = true;
      audio.removeEventListener("loadedmetadata", onLoaded);
      audio.removeEventListener("timeupdate", onTimeUpdate);
      audio.removeEventListener("ended", onEnded);
      audio.removeEventListener("error", onError);
      audio.removeEventListener("playing", onPlaying);
      audio.removeEventListener("pause", onMediaPause);
      audio.removeEventListener("waiting", onWaiting);
      audio.removeEventListener("stalled", onStalled);
      window.clearInterval(stallWatchdog);
      setBuffering(false);
      reportWatch(true);
      audio.pause();
      audio.removeAttribute("src");
      audio.load();
    };
  }, [source]);

  useEffect(() => {
    if (!notice) {
      return;
    }
    const timer = window.setTimeout(() => setNotice(null), 3500);
    return () => window.clearTimeout(timer);
  }, [notice]);

  useEffect(() => {
    writeBoolPref(ALWAYS_ON_TOP_PREF, alwaysOnTop);
    void commands.setAlwaysOnTop(alwaysOnTop).catch(() => undefined);
  }, [alwaysOnTop]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listenTopChanges((enabled) => {
      if (!disposed) {
        setAlwaysOnTop(enabled);
      }
    })
      .then((stop) => {
        if (disposed) {
          stop();
        } else {
          unlisten = stop;
        }
      })
      .catch(() => undefined);
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    writeBoolPref(SHOW_COVERS_PREF, showCovers);
  }, [showCovers]);

  const stopPlayback = useCallback(() => {
    playRequestRef.current += 1;
    const token = sourceRef.current?.streamToken;
    if (token) {
      void commands.releaseStream(token);
    }
    sourceRef.current = null;
    setSource(null);
    setCurrentTrack(null);
    currentTrackRef.current = null;
    queueRef.current = [];
    setQueue([]);
    setPhase("idle");
    setPositionMs(0);
    setDurationMs(0);
    setError(null);
  }, []);
  stopPlaybackRef.current = stopPlayback;

  const playTrack = useCallback(
    async (track: Track, seekMs = 0, nextQueue?: Track[]) => {
      if (nextQueue) {
        queueRef.current = nextQueue;
        setQueue(nextQueue);
      }
      const requestId = playRequestRef.current + 1;
      playRequestRef.current = requestId;
      const previous = sourceRef.current?.streamToken;
      if (previous) {
        void commands.releaseStream(previous);
      }
      sourceRef.current = null;
      setSource(null);
      setCurrentTrack(track);
      currentTrackRef.current = track;
      pendingSeekRef.current = seekMs;
      setPositionMs(seekMs);
      setDurationMs(Math.max(0, track.endMs - track.startMs));
      setPhase("loading");
      setError(null);
      setBusy("playback");
      try {
        const result = await commands.preparePlayback(track.id);
        if (requestId !== playRequestRef.current) {
          void commands.releaseStream(result.streamToken);
          return;
        }
        sourceRef.current = result;
        setSource(result);
      } catch (cause) {
        if (requestId === playRequestRef.current) {
          setPhase("error");
          setError(toAppError(cause));
        }
      } finally {
        if (requestId === playRequestRef.current) {
          setBusy(null);
        }
      }
    },
    [],
  );
  playTrackRef.current = (track, seekMs, nextQueue) => {
    void playTrack(track, seekMs, nextQueue);
  };

  const loadPlaylist = useCallback(async (playlistId: string) => {
    setBusy("playlist");
    setError(null);
    try {
      setPlaylistDetail(await commands.getPlaylist(playlistId));
    } catch (cause) {
      setPlaylistDetail(null);
      setError(toAppError(cause));
    } finally {
      setBusy(null);
    }
  }, []);

  const openPlaylist = useCallback(
    (playlistId: string) => {
      setView("playlists");
      setSelectedPlaylistId(playlistId);
      void loadPlaylist(playlistId);
    },
    [loadPlaylist],
  );

  const selectVideo = useCallback(
    async (videoId: string) => {
      feedPlayRequestRef.current += 1;
      stopPlayback();
      setView("library");
      setSelectedVideoId(videoId);
      setBusy("library");
      setError(null);
      try {
        const detail = await commands.getVideo(videoId);
        setResolved({
          video: detail.video,
          tracks: detail.tracks,
          warnings: [],
        });
      } catch (cause) {
        setError(toAppError(cause));
      } finally {
        setBusy(null);
      }
    },
    [stopPlayback],
  );

  useEffect(() => {
    if (
      view === "library" &&
      !selectedVideoId &&
      library.length > 0 &&
      !busy
    ) {
      void selectVideo(library[0].video.id);
    }
  }, [busy, library, selectVideo, selectedVideoId, view]);

  async function refreshLibrary() {
    setBusy("library");
    try {
      const videos = await commands.listLibrary();
      setLibrary(videos);
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setBusy(null);
    }
  }

  async function refreshFavorites() {
    try {
      setFavorites(await commands.listFavorites());
    } catch (cause) {
      setError(toAppError(cause));
    }
  }

  async function refreshPlaylists() {
    try {
      setPlaylists(await commands.listPlaylists());
    } catch (cause) {
      setError(toAppError(cause));
    }
  }

  const handleFeedError = useCallback((value: AppError) => {
    setError(value);
  }, []);

  /**
   * 来源列表点一条就直接开听：解析后播放第一段，并把它写进「最近解析」。
   * 不切视图，这样换 UP / 换收藏夹的路径不会被打断。
   */
  async function handleFeedPlay(
    sourceVideoId: string,
    resume?: PlaybackResume,
    meta?: FeedPlayMeta,
  ) {
    const requestId = ++feedPlayRequestRef.current;
    setBusy("parse");
    setError(null);
    try {
      const result = await commands.parseVideo(sourceVideoId);
      if (requestId !== feedPlayRequestRef.current) {
        return;
      }
      if (meta) {
        feedMetaRef.current[sourceVideoId] = meta;
      }
      setResolved(result);
      setSelectedVideoId(result.video.id);
      setLibrary((current) => {
        const rest = current.filter((item) => item.video.id !== result.video.id);
        return [
          { video: result.video, trackCount: result.tracks.length },
          ...rest,
        ];
      });
      if (result.tracks.length === 0) {
        setNotice("该视频没有可播放的音频分段");
        return;
      }
      const track = (resume && pickResumeTrack(result.tracks, resume)) ??
        result.tracks[0];
      const seekMs = resume
        ? clamp(
            resume.positionMs - track.startMs,
            0,
            Math.max(0, track.endMs - track.startMs),
          )
        : 0;
      setNotice(`正在播放：${displayTitle(track)}`);
      await playTrack(track, seekMs, result.tracks);
    } catch (cause) {
      if (requestId === feedPlayRequestRef.current) {
        setError(toAppError(cause));
      }
    } finally {
      if (requestId === feedPlayRequestRef.current) {
        setBusy(null);
      }
    }
  }

  async function refreshProfile() {
    const requestId = ++profileRequestRef.current;
    try {
      const loaded = await commands.getAccountProfile();
      if (requestId !== profileRequestRef.current) {
        return;
      }
      setProfile(loaded);
      setAuth({
        stored: loaded.stored,
        isLogin: loaded.isLogin,
        checkedAtMs: loaded.checkedAtMs,
      });
    } catch (cause) {
      if (requestId === profileRequestRef.current) {
        setError(toAppError(cause));
      }
    }
  }

  function handleView(nextView: AppView) {
    setView(nextView);
    setError(null);
    if (nextView === "account") {
      void refreshProfile();
    }
    if (nextView === "favorites") {
      void refreshFavorites();
    }
    if (nextView === "playlists") {
      void refreshPlaylists();
      if (selectedPlaylistId) {
        void loadPlaylist(selectedPlaylistId);
      } else {
        setPlaylistDetail(null);
      }
    }
  }

  async function handleParse() {
    feedPlayRequestRef.current += 1;
    const value = input.trim();
    if (!value) {
      setError({
        code: "INVALID_URL",
        message: "请输入包含 BV 号的 B 站视频链接",
        retryable: false,
        retryAfterMs: null,
        traceId: "",
      });
      return;
    }
    stopPlayback();
    setView("library");
    setBusy("parse");
    setError(null);
    try {
      const result = await commands.parseVideo(value);
      const detail = await commands.getVideo(result.video.id);
      setResolved({
        video: detail.video,
        tracks: detail.tracks,
        warnings: result.warnings,
      });
      setSelectedVideoId(result.video.id);
      setNotice(
        result.warnings.length > 0
          ? "解析完成；部分章节不可用，已自动回退"
          : "解析完成",
      );
      try {
        setLibrary(await commands.listLibrary());
        setFavorites(await commands.listFavorites());
        setPlaylists(await commands.listPlaylists());
        if (selectedPlaylistId) {
          setPlaylistDetail(await commands.getPlaylist(selectedPlaylistId));
        }
      } catch {
        // The parsed result is still usable even if the sidebar refresh fails.
      }
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setBusy(null);
    }
  }

  function handleTogglePlayback() {
    const audio = audioRef.current;
    if (!audio || !currentTrack) {
      return;
    }
    if (phase === "error") {
      void playTrack(currentTrack, positionMs);
      return;
    }
    if (audio.paused) {
      if (!sourceRef.current) {
        void playTrack(currentTrack, positionMs);
        return;
      }
      void audio
        .play()
        .then(() => setPhase("playing"))
        .catch(() => setPhase("paused"));
    } else {
      audio.pause();
      setPhase("paused");
    }
  }

  function handleSeek(nextMs: number) {
    if (!sourceRef.current || !currentTrack) {
      return;
    }
    const total = Math.max(0, currentTrack.endMs - currentTrack.startMs);
    const clamped = clamp(nextMs, 0, total);
    setPositionMs(clamped);
    const audio = audioRef.current;
    if (audio) {
      try {
        audio.currentTime = (currentTrack.startMs + clamped) / 1000;
      } catch {
        // Ignore transient seek errors; the next timeupdate will resync.
      }
    }
  }

  function currentIndex(): number {
    if (!currentTrack) {
      return -1;
    }
    return queue.findIndex((track) => track.id === currentTrack.id);
  }

  function playPrevious() {
    const index = currentIndex();
    if (index > 0) {
      void playTrack(queue[index - 1]);
    } else if (index === 0 && currentTrack) {
      if (sourceRef.current) {
        handleSeek(0);
      } else {
        void playTrack(currentTrack, 0);
      }
    }
  }

  function playNext() {
    const index = currentIndex();
    if (index >= 0 && index + 1 < queue.length) {
      void playTrack(queue[index + 1]);
    }
  }

  async function handleAutoNext(enabled: boolean) {
    const previous = settings.autoplayNext;
    setSettings({ autoplayNext: enabled });
    autoNextRef.current = enabled;
    try {
      const updated = await commands.setAutoplayNext(enabled);
      setSettings(updated);
      autoNextRef.current = updated.autoplayNext;
    } catch (cause) {
      setSettings({ autoplayNext: previous });
      autoNextRef.current = previous;
      setError(toAppError(cause));
    }
  }

  function handlePlaybackRate(rate: PlaybackRate) {
    setPlaybackRate(rate);
    writePlaybackRate(rate);
    rateRef.current = rate;
    if (audioRef.current) {
      audioRef.current.defaultPlaybackRate = rate;
      audioRef.current.playbackRate = rate;
    }
  }

  function handleCloseChoice(action: CloseAction, remember: boolean) {
    setClosePrompt(false);
    if (remember) {
      writeCloseAction(action);
    }
    if (action === "quit") {
      void commands.quitApp();
      return;
    }
    void commands.hideMainWindow();
  }

  async function handleImportCookie(cookie: string, replaceExisting: boolean) {
    profileRequestRef.current += 1;
    setBusy("auth");
    setError(null);
    try {
      const status = await commands.importCookie(cookie, replaceExisting);
      setAuth(status);
      setNotice(
        status.isLogin === false
          ? "Cookie 已保存，但登录校验未通过"
          : "Cookie 已保存",
      );
      void refreshProfile();
    } catch (cause) {
      setError(toAppError(cause));
      throw cause;
    } finally {
      setBusy(null);
    }
  }

  async function handleClearCookie() {
    profileRequestRef.current += 1;
    setBusy("auth");
    setError(null);
    try {
      setAuth(await commands.clearCookie());
      setProfile(null);
      setNotice("Cookie 已清除");
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setBusy(null);
    }
  }

  async function handleCheckAuth() {
    profileRequestRef.current += 1;
    setBusy("auth");
    setError(null);
    try {
      const check = await commands.checkAuth();
      setAuth({
        stored: true,
        isLogin: check.isLogin,
        checkedAtMs: check.checkedAtMs,
      });
      setNotice(check.isLogin ? "登录状态有效" : "登录校验未通过");
      void refreshProfile();
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setBusy(null);
    }
  }

  async function handleQrConfirmed() {
    profileRequestRef.current += 1;
    setNotice("扫码登录成功");
    await refreshProfile();
  }

  async function handleToggleFavorite(trackId: string) {
    const favorite = favorites.some((track) => track.trackId === trackId);
    setBusy("favorites");
    setError(null);
    try {
      const saved = await commands.setFavorite(trackId, !favorite);
      setFavorites((previous) =>
        favorite
          ? previous.filter((track) => track.trackId !== trackId)
          : [saved, ...previous.filter((track) => track.trackId !== trackId)],
      );
      setPlaylistDetail((previous) =>
        previous
          ? {
              ...previous,
              items: previous.items.map((item) =>
                item.track.trackId === trackId
                  ? { ...item, track: { ...item.track, ...saved } }
                  : item,
              ),
            }
          : previous,
      );
      setNotice(favorite ? "已取消收藏" : "已收藏");
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setBusy(null);
    }
  }

  function openRenameTrack(track: Track | SavedTrack) {
    const trackId = "trackId" in track ? track.trackId : track.id;
    const customTitle = track.customTitle ?? "";
    setDialog({
      kind: "rename-track",
      trackId,
      currentTitle: customTitle,
      originalTitle: track.title,
    });
  }

  async function handleRenameTrack(value: string | null) {
    if (!dialog || dialog.kind !== "rename-track") {
      return;
    }
    setDialogBusy(true);
    setError(null);
    try {
      const saved = await commands.renameTrack(dialog.trackId, value);
      setResolved((previous) =>
        previous
          ? {
              ...previous,
              tracks: previous.tracks.map((track) =>
                track.id === saved.trackId
                  ? { ...track, customTitle: saved.customTitle }
                  : track,
              ),
            }
          : previous,
      );
      setFavorites((previous) =>
        previous.map((track) =>
          track.trackId === saved.trackId ? saved : track,
        ),
      );
      setPlaylistDetail((previous) =>
        previous
          ? {
              ...previous,
              items: previous.items.map((item) =>
                item.track.trackId === saved.trackId
                  ? { ...item, track: saved }
                  : item,
              ),
            }
          : previous,
      );
      setCurrentTrack((previous) =>
        previous && previous.id === saved.trackId
          ? { ...previous, customTitle: saved.customTitle }
          : previous,
      );
      setQueue((previous) => {
        const next = previous.map((track) =>
          track.id === saved.trackId
            ? { ...track, customTitle: saved.customTitle }
            : track,
        );
        queueRef.current = next;
        return next;
      });
      setDialog(null);
      setNotice(value ? "已重命名" : "已恢复原名");
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setDialogBusy(false);
    }
  }

  async function handleCreatePlaylist(name: string) {
    setBusy("playlist");
    setError(null);
    try {
      const playlist = await commands.createPlaylist(name);
      const detail = await commands.getPlaylist(playlist.id);
      setPlaylists(await commands.listPlaylists());
      setSelectedPlaylistId(playlist.id);
      setPlaylistDetail(detail);
      setView("playlists");
      setNotice("歌单已创建");
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setBusy(null);
    }
  }

  async function handleRenamePlaylist(value: string | null) {
    if (!dialog || dialog.kind !== "rename-playlist") {
      return;
    }
    setDialogBusy(true);
    setError(null);
    try {
      const playlist = await commands.renamePlaylist(
        dialog.playlistId,
        value ?? dialog.currentName,
      );
      setPlaylists(await commands.listPlaylists());
      setPlaylistDetail((previous) =>
        previous && previous.playlist.id === playlist.id
          ? { ...previous, playlist }
          : previous,
      );
      setDialog(null);
      setNotice("歌单已重命名");
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setDialogBusy(false);
    }
  }

  async function handleDeletePlaylist() {
    if (!playlistDetail) {
      return;
    }
    if (
      !window.confirm(
        `删除歌单「${playlistDetail.playlist.name}」？歌单里的收藏不会被删除。`,
      )
    ) {
      return;
    }
    setBusy("playlist");
    setError(null);
    try {
      await commands.deletePlaylist(playlistDetail.playlist.id);
      setPlaylists(await commands.listPlaylists());
      setSelectedPlaylistId(null);
      setPlaylistDetail(null);
      setNotice("歌单已删除");
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setBusy(null);
    }
  }

  function openAddToPlaylist(trackId: string, trackTitle: string) {
    setDialog({ kind: "add-to-playlist", trackId, trackTitle });
  }

  async function handleAddToPlaylist(playlistId: string) {
    if (!dialog || dialog.kind !== "add-to-playlist") {
      return;
    }
    setDialogBusy(true);
    setError(null);
    try {
      const detail = await commands.addToPlaylist(
        playlistId,
        dialog.trackId,
      );
      setPlaylists(await commands.listPlaylists());
      if (playlistDetail?.playlist.id === playlistId) {
        setPlaylistDetail(detail);
      }
      setDialog(null);
      setNotice("已加入歌单");
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setDialogBusy(false);
    }
  }

  async function handleCreatePlaylistAndAdd(name: string) {
    if (!dialog || dialog.kind !== "add-to-playlist") {
      return;
    }
    setDialogBusy(true);
    setError(null);
    try {
      const playlist = await commands.createPlaylist(name);
      const detail = await commands.addToPlaylist(
        playlist.id,
        dialog.trackId,
      );
      setPlaylists(await commands.listPlaylists());
      setSelectedPlaylistId(playlist.id);
      setPlaylistDetail(detail);
      setView("playlists");
      setDialog(null);
      setNotice(`已创建歌单「${playlist.name}」并加入`);
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setDialogBusy(false);
    }
  }

  async function handleRemoveFromPlaylist(track: SavedTrack) {
    if (!playlistDetail) {
      return;
    }
    setBusy("playlist");
    setError(null);
    try {
      const detail = await commands.removeFromPlaylist(
        playlistDetail.playlist.id,
        track.trackId,
      );
      setPlaylistDetail(detail);
      setPlaylists(await commands.listPlaylists());
      setNotice("已从歌单移除");
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setBusy(null);
    }
  }

  async function handleMovePlaylistItem(
    track: SavedTrack,
    direction: MoveDirection,
  ) {
    if (!playlistDetail) {
      return;
    }
    setBusy("playlist");
    setError(null);
    try {
      const detail = await commands.movePlaylistItem(
        playlistDetail.playlist.id,
        track.trackId,
        direction,
      );
      setPlaylistDetail(detail);
      setPlaylists(await commands.listPlaylists());
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setBusy(null);
    }
  }

  function handlePlaySavedTrack(track: SavedTrack, nextQueue: SavedTrack[]) {
    if (!track.available) {
      setNotice("该分段不可用，请重新解析原视频");
      return;
    }
    const playable = nextQueue.filter((item) => item.available);
    const tracks = playable.map(savedTrackToTrack);
    const current = tracks.find((item) => item.id === track.trackId);
    if (!current) {
      setNotice("该分段不可用，请重新解析原视频");
      return;
    }
    void playTrack(current, 0, tracks);
  }

  function handlePlayAllFavorites() {
    const playable = favorites.filter((track) => track.available);
    if (playable.length === 0) {
      setNotice("收藏里没有可播放的分段");
      return;
    }
    const tracks = playable.map(savedTrackToTrack);
    void playTrack(tracks[0], 0, tracks);
  }

  function handlePlayAllPlaylist() {
    if (!playlistDetail) {
      return;
    }
    const playable = playlistDetail.items
      .map((item) => item.track)
      .filter((track) => track.available);
    if (playable.length === 0) {
      setNotice("歌单里没有可播放的分段");
      return;
    }
    const tracks = playable.map(savedTrackToTrack);
    void playTrack(tracks[0], 0, tracks);
  }

  const favoriteIds = new Set(favorites.map((track) => track.trackId));
  const index = currentIndex();
  const hasPrevious = index >= 0;
  const hasNext = index >= 0 && index + 1 < queue.length;
  const tracks = resolved?.tracks ?? [];
  const feedMode: FeedMode | null =
    view === "follow"
      ? "follow"
      : view === "feed-favorites"
        ? "favorites"
        : view === "later"
          ? "later"
          : view === "history"
            ? "history"
            : null;

  return (
    <div className="app-shell">
      <Header
        input={input}
        busy={busy === "parse"}
        runtime={runtime}
        onInput={setInput}
        onParse={() => void handleParse()}
      />

      <div className="content-grid">
        <Sidebar
          view={view}
          auth={auth}
          profile={profile}
          favoriteCount={favorites.length}
          library={library}
          libraryLoading={busy === "library"}
          selectedVideoId={selectedVideoId}
          playlists={playlists}
          selectedPlaylistId={selectedPlaylistId}
          alwaysOnTop={alwaysOnTop}
          showCovers={showCovers}
          onView={handleView}
          onSelectVideo={(videoId) => void selectVideo(videoId)}
          onRefreshLibrary={() => void refreshLibrary()}
          onSelectPlaylist={openPlaylist}
          onNewPlaylist={() => {
            setView("playlists");
            setSelectedPlaylistId(null);
            setPlaylistDetail(null);
          }}
          onToggleAlwaysOnTop={setAlwaysOnTop}
          onToggleCovers={setShowCovers}
          onHideWindow={() => void commands.hideMainWindow()}
        />

        <main className="main-panel">
          <ErrorBanner
            error={error}
            onRetry={() => {
              if (currentTrack) {
                void playTrack(currentTrack, positionMs);
              } else if (view === "playlists" && selectedPlaylistId) {
                void loadPlaylist(selectedPlaylistId);
              } else if (view === "favorites") {
                void refreshFavorites();
              } else if (input.trim()) {
                void handleParse();
              }
            }}
            onClose={() => setError(null)}
          />

          {view === "library" ? (
            resolved ? (
              <>
                <section className="video-heading">
                  <div>
                    <p className="video-heading__eyebrow">
                      {resolved.video.sourceVideoId} ·{" "}
                      {resolved.video.pageCount} 个分 P
                    </p>
                    <h2>{resolved.video.title}</h2>
                    <p className="video-heading__meta">
                      {strategySummary(resolved.tracks)} ·{" "}
                      {resolved.tracks.length} 段音频
                    </p>
                  </div>
                  <div className="video-heading__mark" aria-hidden="true">
                    {resolved.tracks.length}
                    <span>段</span>
                  </div>
                </section>

                {resolved.warnings.length > 0 ? (
                  <div className="warning-strip">
                    部分分 P 没有可用的官方章节，已按分 P 或整段回退。
                  </div>
                ) : null}

                <section aria-labelledby="tracks-heading">
                  <div className="section-heading">
                    <h3 id="tracks-heading">音频分段</h3>
                    <span>点击任意一段播放</span>
                  </div>
                  <TrackList
                    tracks={resolved.tracks}
                    currentTrackId={currentTrack?.id ?? null}
                    playing={phase === "playing"}
                    favoriteIds={favoriteIds}
                    onPlay={(track) => void playTrack(track, 0, tracks)}
                    onToggleFavorite={(track) =>
                      void handleToggleFavorite(track.id)
                    }
                    onAddToPlaylist={(track) =>
                      openAddToPlaylist(track.id, displayTitle(track))
                    }
                    onRename={openRenameTrack}
                  />
                </section>
              </>
            ) : (
              <section className="empty-state">
                <div className="empty-state__mark" aria-hidden="true">
                  聆
                </div>
                <h2>把视频拆成可以单独听的章节</h2>
                <p>
                  粘贴 B 站视频链接，聆章会读取官方章节或分 P，只播放你选中的那一段音频。
                </p>
                <p className="empty-state__hint">
                  不会下载视频，不会保存音频文件。
                </p>
              </section>
            )
          ) : null}

          {view === "favorites" ? (
            <FavoritesView
              favorites={favorites}
              currentTrackId={currentTrack?.id ?? null}
              playing={phase === "playing"}
              onPlay={handlePlaySavedTrack}
              onPlayAll={handlePlayAllFavorites}
              onToggleFavorite={(track) =>
                void handleToggleFavorite(track.trackId)
              }
              onAddToPlaylist={(track) =>
                openAddToPlaylist(track.trackId, displayTitle(track))
              }
              onRename={openRenameTrack}
            />
          ) : null}

          {feedMode ? (
            <FeedView
              mode={feedMode}
              authStored={accountLogin.stored}
              signedIn={accountLogin.signedIn}
              loginFailed={accountLogin.loginFailed}
              showCovers={showCovers}
              onPlay={(sourceVideoId, resume, meta) =>
                void handleFeedPlay(sourceVideoId, resume, meta)
              }
              onError={handleFeedError}
            />
          ) : null}

          {view === "playlists" ? (
            playlistDetail ? (
              <PlaylistView
                detail={playlistDetail}
                currentTrackId={currentTrack?.id ?? null}
                playing={phase === "playing"}
                onBack={() => {
                  setSelectedPlaylistId(null);
                  setPlaylistDetail(null);
                }}
                onPlayAll={handlePlayAllPlaylist}
                onPlay={handlePlaySavedTrack}
                onToggleFavorite={(track) =>
                  void handleToggleFavorite(track.trackId)
                }
                onAddToPlaylist={(track) =>
                  openAddToPlaylist(track.trackId, displayTitle(track))
                }
                onRenameTrack={openRenameTrack}
                onRenamePlaylist={() =>
                  setDialog({
                    kind: "rename-playlist",
                    playlistId: playlistDetail.playlist.id,
                    currentName: playlistDetail.playlist.name,
                  })
                }
                onDeletePlaylist={() => void handleDeletePlaylist()}
                onMoveUp={(track) =>
                  void handleMovePlaylistItem(track, "up")
                }
                onMoveDown={(track) =>
                  void handleMovePlaylistItem(track, "down")
                }
                onRemove={(track) => void handleRemoveFromPlaylist(track)}
              />
            ) : (
              <PlaylistIndex
                playlists={playlists}
                busy={busy === "playlist"}
                onCreate={handleCreatePlaylist}
                onOpen={openPlaylist}
              />
            )
          ) : null}

          {view === "account" ? (
            <AccountView
              auth={auth}
              profile={profile}
              busy={busy === "auth"}
              onImport={handleImportCookie}
              onClear={handleClearCookie}
              onCheck={handleCheckAuth}
              onStartQr={commands.startQrLogin}
              onPollQr={commands.pollQrLogin}
              onQrConfirmed={handleQrConfirmed}
            />
          ) : null}

          {view === "resources" ? <ResourceDashboard /> : null}
        </main>
      </div>

      <PlayerBar
        track={currentTrack}
        playing={phase === "playing"}
        loading={phase === "loading" || busy === "playback"}
        positionMs={positionMs}
        durationMs={durationMs}
        volume={volume}
        autoNext={settings.autoplayNext}
        rate={playbackRate}
        buffering={buffering}
        hasPrevious={hasPrevious}
        hasNext={hasNext}
        onToggle={handleTogglePlayback}
        onStop={stopPlaybackRef.current}
        onSeek={handleSeek}
        onVolume={setVolume}
        onAutoNext={(enabled) => void handleAutoNext(enabled)}
        onRate={handlePlaybackRate}
        onPrevious={playPrevious}
        onNext={playNext}
      />

      <audio ref={audioRef} className="hidden-audio" preload="auto" />

      {closePrompt ? (
        <CloseDialog
          onChoose={handleCloseChoice}
          onCancel={() => setClosePrompt(false)}
        />
      ) : null}

      {dialog?.kind === "add-to-playlist" ? (
        <AddToPlaylistDialog
          trackTitle={dialog.trackTitle}
          playlists={playlists}
          busy={dialogBusy}
          onAdd={handleAddToPlaylist}
          onCreate={handleCreatePlaylistAndAdd}
          onClose={() => setDialog(null)}
        />
      ) : null}

      {dialog?.kind === "rename-track" ? (
        <RenameDialog
          title="重命名音频"
          label="音频名称"
          initialValue={dialog.currentTitle}
          placeholder={dialog.originalTitle}
          allowEmpty
          busy={dialogBusy}
          hint="留空可恢复 B 站原标题 · 最多 120 个字符"
          onSave={handleRenameTrack}
          onClose={() => setDialog(null)}
        />
      ) : null}

      {dialog?.kind === "rename-playlist" ? (
        <RenameDialog
          title="重命名歌单"
          label="歌单名称"
          initialValue={dialog.currentName}
          maxLength={80}
          allowEmpty={false}
          busy={dialogBusy}
          hint="最多 80 个字符"
          onSave={handleRenamePlaylist}
          onClose={() => setDialog(null)}
        />
      ) : null}

      {notice ? (
        <div className="toast" role="status">
          {notice}
        </div>
      ) : null}
    </div>
  );
}
