import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type {
  Playlist,
  PlaylistDetail,
  ResolvedVideo,
  SavedTrack,
} from "./types";

const { commands } = vi.hoisted(() => ({
  commands: {
    runtime: vi.fn(),
    parseVideo: vi.fn(),
    listLibrary: vi.fn(),
    getVideo: vi.fn(),
    preparePlayback: vi.fn(),
    releaseStream: vi.fn().mockResolvedValue(undefined),
    getSettings: vi.fn(),
    setAutoplayNext: vi.fn(),
    listFavorites: vi.fn(),
    setFavorite: vi.fn(),
    renameTrack: vi.fn(),
    listPlaylists: vi.fn(),
    createPlaylist: vi.fn(),
    renamePlaylist: vi.fn(),
    deletePlaylist: vi.fn(),
    getPlaylist: vi.fn(),
    addToPlaylist: vi.fn(),
    removeFromPlaylist: vi.fn(),
    movePlaylistItem: vi.fn(),
    getAuthStatus: vi.fn(),
    importCookie: vi.fn(),
    clearCookie: vi.fn(),
    checkAuth: vi.fn(),
  },
}));

vi.mock("./lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./lib/api")>();
  return {
    ...actual,
    commands,
    listenStreamErrors: vi.fn().mockResolvedValue(() => undefined),
  };
});

import App from "./App";

const resolved: ResolvedVideo = {
  video: {
    id: "v1",
    source: "bilibili",
    sourceVideoId: "BV1Xdnc6jEbL",
    title: "测试视频",
    durationMs: 130_000,
    pageCount: 1,
    fetchedAtMs: Date.now(),
  },
  tracks: [
    {
      id: "t1",
      videoId: "v1",
      sourceVideoId: "BV1Xdnc6jEbL",
      pageNo: 1,
      cid: 1,
      title: "开场",
      startMs: 0,
      endMs: 65_000,
      orderIndex: 0,
      strategy: "chapter",
    },
    {
      id: "t2",
      videoId: "v1",
      sourceVideoId: "BV1Xdnc6jEbL",
      pageNo: 1,
      cid: 1,
      title: "第二段",
      startMs: 65_000,
      endMs: 130_000,
      orderIndex: 1,
      strategy: "chapter",
    },
    {
      id: "t3",
      videoId: "v1",
      sourceVideoId: "BV1Xdnc6jEbL",
      pageNo: 1,
      cid: 1,
      title: "第三段",
      startMs: 130_000,
      endMs: 195_000,
      orderIndex: 2,
      strategy: "chapter",
    },
  ],
  warnings: [],
};

const savedTrack: SavedTrack = {
  trackId: "t1",
  videoId: "v1",
  sourceVideoId: "BV1Xdnc6jEbL",
  videoTitle: "测试视频",
  pageNo: 1,
  cid: 1,
  title: "开场",
  customTitle: null,
  startMs: 0,
  endMs: 65_000,
  orderIndex: 0,
  strategy: "chapter",
  favorited: true,
  available: true,
  createdAtMs: 1,
  updatedAtMs: 1,
};

const savedTrack2: SavedTrack = {
  ...savedTrack,
  trackId: "t2",
  title: "第二段",
  startMs: 65_000,
  endMs: 130_000,
  orderIndex: 1,
};

const playlist: Playlist = {
  id: "pl1",
  name: "通勤",
  itemCount: 0,
  createdAtMs: 1,
  updatedAtMs: 1,
};

const playlistDetail: PlaylistDetail = {
  playlist: { ...playlist, itemCount: 1 },
  items: [{ track: savedTrack, position: 0 }],
};

beforeEach(() => {
  vi.clearAllMocks();
  commands.runtime.mockResolvedValue({
    appVersion: "0.1.0",
    platform: "windows",
    proxyBaseUrl: "http://127.0.0.1:1234",
    proxyAvailable: true,
  });
  commands.listLibrary.mockResolvedValue([]);
  commands.getVideo.mockResolvedValue({
    video: resolved.video,
    tracks: resolved.tracks,
  });
  commands.getSettings.mockResolvedValue({ autoplayNext: true });
  commands.listFavorites.mockResolvedValue([]);
  commands.listPlaylists.mockResolvedValue([]);
  commands.getAuthStatus.mockResolvedValue({
    stored: false,
    isLogin: null,
    checkedAtMs: null,
  });
});

describe("App", () => {
  it("loads runtime, settings and auth on startup", async () => {
    render(<App />);
    expect(await screen.findByText("本地播放服务就绪")).toBeInTheDocument();
    expect(
      screen.getByText("未导入 Cookie，匿名访问公开内容"),
    ).toBeInTheDocument();
    expect(commands.getSettings).toHaveBeenCalledOnce();
  });

  it("parses a video and starts a track", async () => {
    commands.parseVideo.mockResolvedValue(resolved);
    commands.preparePlayback.mockResolvedValue({
      trackId: "t1",
      streamToken: "token",
      streamUrl: "http://127.0.0.1:1234/stream/token",
      mimeType: "audio/mp4",
      startMs: 0,
      endMs: 65_000,
      expiresAtMs: null,
    });

    render(<App />);
    const input = screen.getByLabelText("B 站视频链接");
    await userEvent.type(input, "https://www.bilibili.com/video/BV1Xdnc6jEbL");
    await userEvent.click(screen.getByRole("button", { name: "解析" }));

    expect(await screen.findByText("测试视频")).toBeInTheDocument();
    expect(screen.getByText("开场")).toBeInTheDocument();
    expect(commands.parseVideo).toHaveBeenCalledWith(
      "https://www.bilibili.com/video/BV1Xdnc6jEbL",
    );

    await userEvent.click(screen.getByRole("button", { name: "播放 开场" }));
    await waitFor(() =>
      expect(commands.preparePlayback).toHaveBeenCalledWith("t1"),
    );
  });

  it("seeks to the start when previous is pressed on the first track", async () => {
    const play = vi
      .spyOn(HTMLMediaElement.prototype, "play")
      .mockResolvedValue(undefined);
    const pause = vi
      .spyOn(HTMLMediaElement.prototype, "pause")
      .mockImplementation(() => undefined);
    const load = vi
      .spyOn(HTMLMediaElement.prototype, "load")
      .mockImplementation(() => undefined);
    commands.parseVideo.mockResolvedValue(resolved);
    commands.preparePlayback.mockResolvedValue({
      trackId: "t1",
      streamToken: "token",
      streamUrl: "http://127.0.0.1:1234/stream/token",
      mimeType: "audio/mp4",
      startMs: 0,
      endMs: 65_000,
      expiresAtMs: null,
    });

    render(<App />);
    await userEvent.type(
      screen.getByLabelText("B 站视频链接"),
      "https://www.bilibili.com/video/BV1Xdnc6jEbL",
    );
    await userEvent.click(screen.getByRole("button", { name: "解析" }));
    await screen.findByText("测试视频");
    await userEvent.click(screen.getByRole("button", { name: "播放 开场" }));

    const audio = document.querySelector("audio");
    expect(audio).not.toBeNull();
    await waitFor(() => expect(audio!.src).toContain("token"));
    Object.defineProperty(audio!, "currentTime", {
      configurable: true,
      writable: true,
      value: 20,
    });
    await userEvent.click(screen.getByRole("button", { name: "上一段" }));
    expect(audio!.currentTime).toBe(0);

    play.mockRestore();
    pause.mockRestore();
    load.mockRestore();
  });

  it("loads a persisted library, selects it, refreshes, and saves autoplay", async () => {
    commands.listLibrary.mockResolvedValue([
      { video: resolved.video, trackCount: resolved.tracks.length },
    ]);
    commands.getVideo.mockResolvedValue({
      video: resolved.video,
      tracks: resolved.tracks,
    });
    commands.setAutoplayNext.mockResolvedValue({ autoplayNext: false });

    render(<App />);
    await waitFor(() => expect(commands.getVideo).toHaveBeenCalledWith("v1"));
    expect(await screen.findByText("音频分段")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /测试视频/ }),
    ).toBeInTheDocument();

    await userEvent.click(
      screen.getByRole("button", { name: "刷新最近解析" }),
    );
    await waitFor(() => expect(commands.listLibrary).toHaveBeenCalledTimes(2));

    await userEvent.click(screen.getByLabelText("自动下一段"));
    await waitFor(() =>
      expect(commands.setAutoplayNext).toHaveBeenCalledWith(false),
    );
  });

  it("shows a structured parse error", async () => {
    commands.parseVideo.mockRejectedValue({
      code: "AUTH_REQUIRED",
      message: "该内容需要登录，请导入 Cookie",
      retryable: false,
      retryAfterMs: null,
      traceId: "trace-1",
    });
    render(<App />);
    await userEvent.type(
      screen.getByLabelText("B 站视频链接"),
      "https://www.bilibili.com/video/BV1Xdnc6jEbL",
    );
    await userEvent.click(screen.getByRole("button", { name: "解析" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "该内容需要登录，请导入 Cookie",
    );
    expect(screen.getByRole("alert")).toHaveTextContent("AUTH_REQUIRED");
  });

  it("ignores stale media errors and clears the active stream on real errors", async () => {
    const play = vi
      .spyOn(HTMLMediaElement.prototype, "play")
      .mockResolvedValue(undefined);
    const pause = vi
      .spyOn(HTMLMediaElement.prototype, "pause")
      .mockImplementation(() => undefined);
    const load = vi
      .spyOn(HTMLMediaElement.prototype, "load")
      .mockImplementation(() => undefined);
    commands.parseVideo.mockResolvedValue(resolved);
    commands.preparePlayback.mockResolvedValue({
      trackId: "t1",
      streamToken: "token-t1",
      streamUrl: "http://127.0.0.1:1234/stream/token-t1",
      mimeType: "audio/mp4",
      startMs: 0,
      endMs: 65_000,
      expiresAtMs: null,
    });

    render(<App />);
    await userEvent.type(
      screen.getByLabelText("B 站视频链接"),
      "https://www.bilibili.com/video/BV1Xdnc6jEbL",
    );
    await userEvent.click(screen.getByRole("button", { name: "解析" }));
    await screen.findByText("测试视频");
    await userEvent.click(screen.getByRole("button", { name: "播放 开场" }));
    await waitFor(() =>
      expect(commands.preparePlayback).toHaveBeenCalledWith("t1"),
    );

    const audio = document.querySelector("audio");
    expect(audio).not.toBeNull();
    await waitFor(() => expect(audio!.src).toContain("token-t1"));
    expect(commands.preparePlayback).not.toHaveBeenCalledWith("t2");

    await act(async () => {
      fireEvent.error(audio!);
    });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();

    Object.defineProperty(audio!, "error", {
      configurable: true,
      value: { code: 2, message: "network" },
    });
    await act(async () => {
      fireEvent.error(audio!);
    });

    await waitFor(() =>
      expect(commands.releaseStream).toHaveBeenCalledWith("token-t1"),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent("NETWORK_ERROR");

    play.mockRestore();
    pause.mockRestore();
    load.mockRestore();
  });

  it("advances exactly one track when the old timeupdate fires again", async () => {
    const play = vi
      .spyOn(HTMLMediaElement.prototype, "play")
      .mockResolvedValue(undefined);
    const pause = vi
      .spyOn(HTMLMediaElement.prototype, "pause")
      .mockImplementation(() => undefined);
    const load = vi
      .spyOn(HTMLMediaElement.prototype, "load")
      .mockImplementation(() => undefined);
    commands.parseVideo.mockResolvedValue(resolved);
    commands.preparePlayback.mockImplementation(async (trackId: string) => ({
      trackId,
      streamToken: `token-${trackId}`,
      streamUrl: `http://127.0.0.1:1234/stream/token-${trackId}`,
      mimeType: "audio/mp4",
      startMs: trackId === "t2" ? 65_000 : 0,
      endMs: trackId === "t2" ? 130_000 : 65_000,
      expiresAtMs: null,
    }));

    render(<App />);
    await userEvent.type(
      screen.getByLabelText("B 站视频链接"),
      "https://www.bilibili.com/video/BV1Xdnc6jEbL",
    );
    await userEvent.click(screen.getByRole("button", { name: "解析" }));
    await screen.findByText("测试视频");
    await userEvent.click(screen.getByRole("button", { name: "播放 开场" }));
    await waitFor(() =>
      expect(commands.preparePlayback).toHaveBeenCalledWith("t1"),
    );

    const audio = document.querySelector("audio");
    expect(audio).not.toBeNull();
    await waitFor(() => expect(audio!.src).toContain("token-t1"));
    expect(commands.preparePlayback).not.toHaveBeenCalledWith("t2");
    Object.defineProperty(audio!, "currentTime", {
      configurable: true,
      writable: true,
      value: 64.95,
    });
    await act(async () => {
      fireEvent.timeUpdate(audio!);
      fireEvent.timeUpdate(audio!);
    });

    await waitFor(() =>
      expect(commands.preparePlayback).toHaveBeenCalledWith("t2"),
    );
    expect(commands.preparePlayback).not.toHaveBeenCalledWith("t3");

    play.mockRestore();
    pause.mockRestore();
    load.mockRestore();
  });

  it("favorites a track and shows it in the favorites view", async () => {
    commands.listLibrary.mockResolvedValue([
      { video: resolved.video, trackCount: resolved.tracks.length },
    ]);
    commands.setFavorite.mockResolvedValue(savedTrack);

    render(<App />);
    await screen.findByText("音频分段");
    await userEvent.click(screen.getByRole("button", { name: "收藏 开场" }));
    await waitFor(() =>
      expect(commands.setFavorite).toHaveBeenCalledWith("t1", true),
    );

    commands.listFavorites.mockResolvedValue([savedTrack]);
    await userEvent.click(screen.getByRole("button", { name: /我的收藏/ }));
    expect(
      await screen.findByRole("heading", { name: "我的收藏" }),
    ).toBeInTheDocument();
    expect(screen.getByText(/测试视频 · P1/)).toBeInTheDocument();
  });

  it("advances through the active favorites queue, not the video list", async () => {
    const play = vi
      .spyOn(HTMLMediaElement.prototype, "play")
      .mockResolvedValue(undefined);
    const pause = vi
      .spyOn(HTMLMediaElement.prototype, "pause")
      .mockImplementation(() => undefined);
    const load = vi
      .spyOn(HTMLMediaElement.prototype, "load")
      .mockImplementation(() => undefined);
    commands.listFavorites.mockResolvedValue([savedTrack, savedTrack2]);
    commands.preparePlayback.mockImplementation(async (trackId: string) => ({
      trackId,
      streamToken: `token-${trackId}`,
      streamUrl: `http://127.0.0.1:1234/stream/token-${trackId}`,
      mimeType: "audio/mp4",
      startMs: trackId === "t2" ? 65_000 : 0,
      endMs: trackId === "t2" ? 130_000 : 65_000,
      expiresAtMs: null,
    }));

    render(<App />);
    await userEvent.click(screen.getByRole("button", { name: /我的收藏/ }));
    await userEvent.click(screen.getByRole("button", { name: "播放全部" }));
    await waitFor(() =>
      expect(commands.preparePlayback).toHaveBeenCalledWith("t1"),
    );

    const audio = document.querySelector("audio");
    expect(audio).not.toBeNull();
    await waitFor(() => expect(audio!.src).toContain("token-t1"));
    expect(commands.preparePlayback).not.toHaveBeenCalledWith("t2");
    Object.defineProperty(audio!, "currentTime", {
      configurable: true,
      writable: true,
      value: 64.95,
    });
    await act(async () => {
      fireEvent.timeUpdate(audio!);
    });

    await waitFor(() =>
      expect(commands.preparePlayback).toHaveBeenCalledWith("t2"),
    );
    expect(commands.preparePlayback).not.toHaveBeenCalledWith("t3");

    play.mockRestore();
    pause.mockRestore();
    load.mockRestore();
  });

  it("advances through the active playlist queue, not the video list", async () => {
    const play = vi
      .spyOn(HTMLMediaElement.prototype, "play")
      .mockResolvedValue(undefined);
    const pause = vi
      .spyOn(HTMLMediaElement.prototype, "pause")
      .mockImplementation(() => undefined);
    const load = vi
      .spyOn(HTMLMediaElement.prototype, "load")
      .mockImplementation(() => undefined);
    commands.listPlaylists.mockResolvedValue([
      { ...playlist, itemCount: 2 },
    ]);
    commands.getPlaylist.mockResolvedValue({
      playlist: { ...playlist, itemCount: 2 },
      items: [
        { track: savedTrack, position: 0 },
        { track: savedTrack2, position: 1 },
      ],
    });
    commands.preparePlayback.mockImplementation(async (trackId: string) => ({
      trackId,
      streamToken: `token-${trackId}`,
      streamUrl: `http://127.0.0.1:1234/stream/token-${trackId}`,
      mimeType: "audio/mp4",
      startMs: trackId === "t2" ? 65_000 : 0,
      endMs: trackId === "t2" ? 130_000 : 65_000,
      expiresAtMs: null,
    }));

    render(<App />);
    await userEvent.click(screen.getByRole("button", { name: /歌单/ }));
    await userEvent.click(
      screen.getByRole("button", { name: "打开歌单 通勤" }),
    );
    await userEvent.click(screen.getByRole("button", { name: "播放全部" }));
    await waitFor(() =>
      expect(commands.preparePlayback).toHaveBeenCalledWith("t1"),
    );

    const audio = document.querySelector("audio");
    expect(audio).not.toBeNull();
    await waitFor(() => expect(audio!.src).toContain("token-t1"));
    expect(commands.preparePlayback).not.toHaveBeenCalledWith("t2");
    Object.defineProperty(audio!, "currentTime", {
      configurable: true,
      writable: true,
      value: 64.95,
    });
    await act(async () => {
      fireEvent.timeUpdate(audio!);
    });

    await waitFor(() =>
      expect(commands.preparePlayback).toHaveBeenCalledWith("t2"),
    );
    expect(commands.preparePlayback).not.toHaveBeenCalledWith("t3");

    play.mockRestore();
    pause.mockRestore();
    load.mockRestore();
  });

  it("renames a track and keeps the original title visible", async () => {
    commands.listLibrary.mockResolvedValue([
      { video: resolved.video, trackCount: resolved.tracks.length },
    ]);
    commands.renameTrack.mockResolvedValue({
      ...savedTrack,
      customTitle: "我的开场",
    });

    render(<App />);
    await screen.findByText("音频分段");
    await userEvent.click(
      screen.getByRole("button", { name: "重命名 开场" }),
    );
    const input = screen.getByLabelText("音频名称");
    await userEvent.clear(input);
    await userEvent.type(input, "我的开场");
    await userEvent.click(screen.getByRole("button", { name: "保存" }));

    await waitFor(() =>
      expect(commands.renameTrack).toHaveBeenCalledWith("t1", "我的开场"),
    );
    expect(await screen.findByText("我的开场")).toBeInTheDocument();
    expect(screen.getByText("原名：开场")).toBeInTheDocument();
  });

  it("creates a playlist from the playlist index", async () => {
    commands.listPlaylists.mockResolvedValue([playlist]);
    commands.createPlaylist.mockResolvedValue(playlist);
    commands.getPlaylist.mockResolvedValue({
      playlist: { ...playlist, itemCount: 0 },
      items: [],
    });

    render(<App />);
    await userEvent.click(screen.getByRole("button", { name: /歌单/ }));
    await userEvent.type(screen.getByLabelText("新歌单名称"), "通勤");
    await userEvent.click(screen.getByRole("button", { name: "创建歌单" }));

    await waitFor(() =>
      expect(commands.createPlaylist).toHaveBeenCalledWith("通勤"),
    );
    expect(
      await screen.findByRole("heading", { name: "通勤" }),
    ).toBeInTheDocument();
  });

  it("adds a track to an existing playlist from the track menu", async () => {
    commands.listLibrary.mockResolvedValue([
      { video: resolved.video, trackCount: resolved.tracks.length },
    ]);
    commands.listPlaylists.mockResolvedValue([playlist]);
    commands.addToPlaylist.mockResolvedValue(playlistDetail);

    render(<App />);
    await screen.findByText("音频分段");
    await userEvent.click(
      screen.getByRole("button", { name: "添加到歌单 开场" }),
    );
    await userEvent.click(
      screen.getByRole("button", { name: "加入歌单 通勤" }),
    );

    await waitFor(() =>
      expect(commands.addToPlaylist).toHaveBeenCalledWith("pl1", "t1"),
    );
    expect(await screen.findByText("已加入歌单")).toBeInTheDocument();
  });
});

