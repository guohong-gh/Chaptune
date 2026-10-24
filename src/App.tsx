import { useCallback, useEffect, useRef, useState } from "react";

import { AuthPanel } from "./components/AuthPanel";
import { ErrorBanner } from "./components/ErrorBanner";
import { Header } from "./components/Header";
import { Library } from "./components/Library";
import { PlayerBar } from "./components/PlayerBar";
import { TrackList } from "./components/TrackList";
import { commands, listenStreamErrors, toAppError } from "./lib/api";
import { clamp, strategySummary } from "./lib/format";
import type {
  AppError,
  AuthStatus,
  LibraryVideo,
  PlaybackSource,
  ResolvedVideo,
  RuntimeConfig,
  Settings,
  Track,
} from "./types";

type Busy = "parse" | "library" | "auth" | "playback" | null;
type PlaybackPhase = "idle" | "loading" | "playing" | "paused" | "error";

const STREAM_MESSAGES: Record<string, string> = {
  STREAM_EXPIRED: "音频流已过期，请重试",
  RANGE_NOT_SATISFIABLE: "音频范围请求失败，请重试",
  RATE_LIMITED: "请求过于频繁，请稍后重试",
  NETWORK_ERROR: "音频流连接中断，请重试",
};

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
  const [resolved, setResolved] = useState<ResolvedVideo | null>(null);
  const [selectedVideoId, setSelectedVideoId] = useState<string | null>(null);
  const [input, setInput] = useState("");
  const [busy, setBusy] = useState<Busy>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const [currentTrack, setCurrentTrack] = useState<Track | null>(null);
  const [source, setSource] = useState<PlaybackSource | null>(null);
  const [phase, setPhase] = useState<PlaybackPhase>("idle");
  const [positionMs, setPositionMs] = useState(0);
  const [durationMs, setDurationMs] = useState(0);
  const [volume, setVolume] = useState(0.8);

  const audioRef = useRef<HTMLAudioElement | null>(null);
  const sourceRef = useRef<PlaybackSource | null>(null);
  const currentTrackRef = useRef<Track | null>(null);
  const tracksRef = useRef<Track[]>([]);
  const autoNextRef = useRef(true);
  const playRequestRef = useRef(0);
  const pendingSeekRef = useRef(0);
  const playTrackRef = useRef<(track: Track, seekMs?: number) => void>(() => {});
  const stopPlaybackRef = useRef<() => void>(() => {});

  useEffect(() => {
    tracksRef.current = resolved?.tracks ?? [];
  }, [resolved]);

  useEffect(() => {
    currentTrackRef.current = currentTrack;
  }, [currentTrack]);

  useEffect(() => {
    autoNextRef.current = settings.autoplayNext;
  }, [settings]);

  useEffect(() => {
    if (audioRef.current) {
      audioRef.current.volume = volume;
    }
  }, [volume]);

  useEffect(() => {
    let active = true;
    void (async () => {
      try {
        const [runtimeConfig, videos, loadedSettings, authStatus] =
          await Promise.all([
            commands.runtime(),
            commands.listLibrary(),
            commands.getSettings(),
            commands.getAuthStatus(),
          ]);
        if (!active) {
          return;
        }
        setRuntime(runtimeConfig);
        setLibrary(videos);
        setSettings(loadedSettings);
        autoNextRef.current = loadedSettings.autoplayNext;
        setAuth(authStatus);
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
    setPhase("loading");

    const isActiveSource = () =>
      sourceRef.current?.streamToken === source.streamToken;

    const onLoaded = () => {
      if (cancelled || !isActiveSource()) {
        return;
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
      if (!advanced && audio.currentTime >= endSec - 0.08) {
        advanced = true;
        audio.pause();
        const tracks = tracksRef.current;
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
      const tracks = tracksRef.current;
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

    audio.addEventListener("loadedmetadata", onLoaded);
    audio.addEventListener("timeupdate", onTimeUpdate);
    audio.addEventListener("ended", onEnded);
    audio.addEventListener("error", onError);
    audio.src = source.streamUrl;
    audio.load();

    return () => {
      cancelled = true;
      audio.removeEventListener("loadedmetadata", onLoaded);
      audio.removeEventListener("timeupdate", onTimeUpdate);
      audio.removeEventListener("ended", onEnded);
      audio.removeEventListener("error", onError);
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
    setPhase("idle");
    setPositionMs(0);
    setDurationMs(0);
    setError(null);
  }, []);
  stopPlaybackRef.current = stopPlayback;

  const playTrack = useCallback(
    async (track: Track, seekMs = 0) => {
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
  playTrackRef.current = (track, seekMs) => {
    void playTrack(track, seekMs);
  };

  const selectVideo = useCallback(
    async (videoId: string) => {
      stopPlayback();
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
    if (!selectedVideoId && library.length > 0 && !busy) {
      void selectVideo(library[0].video.id);
    }
  }, [busy, library, selectVideo, selectedVideoId]);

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

  async function handleParse() {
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
    setBusy("parse");
    setError(null);
    try {
      const result = await commands.parseVideo(value);
      setResolved(result);
      setSelectedVideoId(result.video.id);
      setNotice(
        result.warnings.length > 0
          ? "解析完成；部分章节不可用，已自动回退"
          : "解析完成",
      );
      try {
        setLibrary(await commands.listLibrary());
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
        audio.currentTime =
          (currentTrack.startMs + clamped) / 1000;
      } catch {
        // Ignore transient seek errors; the next timeupdate will resync.
      }
    }
  }

  function currentIndex(): number {
    if (!currentTrack) {
      return -1;
    }
    return (resolved?.tracks ?? []).findIndex(
      (track) => track.id === currentTrack.id,
    );
  }

  function playPrevious() {
    const tracks = resolved?.tracks ?? [];
    const index = currentIndex();
    if (index > 0) {
      void playTrack(tracks[index - 1]);
    }
  }

  function playNext() {
    const tracks = resolved?.tracks ?? [];
    const index = currentIndex();
    if (index >= 0 && index + 1 < tracks.length) {
      void playTrack(tracks[index + 1]);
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

  async function handleImportCookie(cookie: string) {
    setBusy("auth");
    setError(null);
    try {
      const status = await commands.importCookie(cookie);
      setAuth(status);
      setNotice(
        status.isLogin === false
          ? "Cookie 已保存，但登录校验未通过"
          : "Cookie 已保存",
      );
    } catch (cause) {
      setError(toAppError(cause));
      throw cause;
    } finally {
      setBusy(null);
    }
  }

  async function handleClearCookie() {
    setBusy("auth");
    setError(null);
    try {
      setAuth(await commands.clearCookie());
      setNotice("Cookie 已清除");
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setBusy(null);
    }
  }

  async function handleCheckAuth() {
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
    } catch (cause) {
      setError(toAppError(cause));
    } finally {
      setBusy(null);
    }
  }

  const index = currentIndex();
  const tracks = resolved?.tracks ?? [];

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
        <Library
          videos={library}
          selectedId={selectedVideoId}
          loading={busy === "library"}
          onSelect={(videoId) => void selectVideo(videoId)}
          onRefresh={() => void refreshLibrary()}
        />

        <main className="main-panel">
          <ErrorBanner
            error={error}
            onRetry={() => {
              if (currentTrack) {
                void playTrack(currentTrack, positionMs);
              } else if (input.trim()) {
                void handleParse();
              }
            }}
            onClose={() => setError(null)}
          />

          {resolved ? (
            <>
              <section className="video-heading">
                <div>
                  <p className="video-heading__eyebrow">
                    {resolved.video.sourceVideoId} ·{" "}
                    {resolved.video.pageCount} 个分 P
                  </p>
                  <h2>{resolved.video.title}</h2>
                  <p className="video-heading__meta">
                    {strategySummary(resolved.tracks)} · {resolved.tracks.length}{" "}
                    段音频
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
                  onPlay={(track) => void playTrack(track)}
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
          )}

          <AuthPanel
            auth={auth}
            busy={busy === "auth"}
            onImport={handleImportCookie}
            onClear={handleClearCookie}
            onCheck={handleCheckAuth}
          />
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
        hasPrevious={index > 0}
        hasNext={index >= 0 && index + 1 < tracks.length}
        onToggle={handleTogglePlayback}
        onStop={stopPlaybackRef.current}
        onSeek={handleSeek}
        onVolume={setVolume}
        onAutoNext={(enabled) => void handleAutoNext(enabled)}
        onPrevious={playPrevious}
        onNext={playNext}
      />

      <audio ref={audioRef} className="hidden-audio" preload="metadata" />

      {notice ? (
        <div className="toast" role="status">
          {notice}
        </div>
      ) : null}
    </div>
  );
}
