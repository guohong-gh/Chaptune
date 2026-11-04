import { useCallback, useEffect, useRef, useState } from "react";

import { AddToPlaylistDialog } from "./components/AddToPlaylistDialog";
import { AuthPanel } from "./components/AuthPanel";
import { ErrorBanner } from "./components/ErrorBanner";
import { FavoritesView } from "./components/FavoritesView";
import { Header } from "./components/Header";
import { PlayerBar } from "./components/PlayerBar";
import { PlaylistIndex } from "./components/PlaylistIndex";
import { PlaylistView } from "./components/PlaylistView";
import { RenameDialog } from "./components/RenameDialog";
import { Sidebar } from "./components/Sidebar";
import { TrackList } from "./components/TrackList";
import { commands, listenStreamErrors, toAppError } from "./lib/api";
import { clamp, strategySummary } from "./lib/format";
import { displayTitle, savedTrackToTrack } from "./lib/tracks";
import type {
  AppError,
  AppView,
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

  const [currentTrack, setCurrentTrack] = useState<Track | null>(null);
  const [source, setSource] = useState<PlaybackSource | null>(null);
  const [phase, setPhase] = useState<PlaybackPhase>("idle");
  const [positionMs, setPositionMs] = useState(0);
  const [durationMs, setDurationMs] = useState(0);
  const [volume, setVolume] = useState(0.8);
  const [queue, setQueue] = useState<Track[]>([]);

  const audioRef = useRef<HTMLAudioElement | null>(null);
  const sourceRef = useRef<PlaybackSource | null>(null);
  const currentTrackRef = useRef<Track | null>(null);
  const queueRef = useRef<Track[]>([]);
  const autoNextRef = useRef(true);
  const playRequestRef = useRef(0);
  const pendingSeekRef = useRef(0);
  const playTrackRef = useRef<
    (track: Track, seekMs?: number, nextQueue?: Track[]) => void
  >(() => {});
  const stopPlaybackRef = useRef<() => void>(() => {});

  useEffect(() => {
    queueRef.current = queue;
  }, [queue]);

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

  function handleView(nextView: AppView) {
    setView(nextView);
    setError(null);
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
          favoriteCount={favorites.length}
          library={library}
          libraryLoading={busy === "library"}
          selectedVideoId={selectedVideoId}
          playlists={playlists}
          selectedPlaylistId={selectedPlaylistId}
          onView={handleView}
          onSelectVideo={(videoId) => void selectVideo(videoId)}
          onRefreshLibrary={() => void refreshLibrary()}
          onSelectPlaylist={openPlaylist}
          onNewPlaylist={() => {
            setView("playlists");
            setSelectedPlaylistId(null);
            setPlaylistDetail(null);
          }}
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
        hasPrevious={hasPrevious}
        hasNext={hasNext}
        onToggle={handleTogglePlayback}
        onStop={stopPlaybackRef.current}
        onSeek={handleSeek}
        onVolume={setVolume}
        onAutoNext={(enabled) => void handleAutoNext(enabled)}
        onPrevious={playPrevious}
        onNext={playNext}
      />

      <audio ref={audioRef} className="hidden-audio" preload="metadata" />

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
