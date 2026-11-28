import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type {
  AccountProfile,
  Playlist,
  PlaylistDetail,
  ResolvedVideo,
  SavedTrack,
  WatchRecord,
} from "./types";

const { commands, closeHandlers, topHandlers } = vi.hoisted(() => ({
  closeHandlers: [] as Array<() => void>,
  topHandlers: [] as Array<(enabled: boolean) => void>,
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
    getAccountProfile: vi.fn(),
    getResourceStats: vi.fn(),
    feedFavoriteFolders: vi.fn(),
    feedFavoriteItems: vi.fn(),
    feedFollowings: vi.fn(),
    feedSpaceVideos: vi.fn(),
    feedWatchLater: vi.fn(),
    feedHistory: vi.fn(),
    syncWatchHistory: vi.fn().mockResolvedValue({
      records: [],
      synced: false,
      syncedAtMs: null,
    }),
    listWatchRecords: vi.fn().mockResolvedValue([]),
    listWatchRecordsByMid: vi.fn().mockResolvedValue([]),
    recordPlaybackProgress: vi.fn().mockResolvedValue(undefined),
    setAlwaysOnTop: vi.fn().mockResolvedValue(true),
    hideMainWindow: vi.fn().mockResolvedValue(undefined),
    quitApp: vi.fn().mockResolvedValue(undefined),
  },
}));

vi.mock("./lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./lib/api")>();
  return {
    ...actual,
    commands,
    listenStreamErrors: vi.fn().mockResolvedValue(() => undefined),
    listenCloseRequests: vi.fn((handler: () => void) => {
      closeHandlers.push(handler);
      return Promise.resolve(() => undefined);
    }),
    listenTopChanges: vi.fn((handler: (enabled: boolean) => void) => {
      topHandlers.push(handler);
      return Promise.resolve(() => undefined);
    }),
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

function resolvedFor(
  bvid: string,
  trackId: string,
  title: string,
): ResolvedVideo {
  return {
    video: {
      ...resolved.video,
      id: `v-${bvid}`,
      sourceVideoId: bvid,
      title,
    },
    tracks: [
      {
        ...resolved.tracks[0],
        id: trackId,
        videoId: `v-${bvid}`,
        sourceVideoId: bvid,
        title,
      },
    ],
    warnings: [],
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}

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

const watchRecord: WatchRecord = {
  bvid: "BV1Xdnc6jEbL",
  pageNo: 1,
  authorMid: 42,
  title: "测试视频",
  author: "UP",
  coverUrl: null,
  durationMs: 130_000,
  positionMs: 35_000,
  furthestMs: 35_000,
  source: "web",
  viewedAtMs: 1_700_000_000_000,
  updatedAtMs: 1_700_000_000_000,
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
  closeHandlers.length = 0;
  topHandlers.length = 0;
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
  commands.getAccountProfile.mockResolvedValue({
    stored: false,
    isLogin: null,
    checkedAtMs: null,
    nickname: null,
    mid: null,
    faceUrl: null,
    stale: false,
  });
  commands.getResourceStats.mockResolvedValue({
    sampledAtMs: 1_764_000_000_000,
    cpuPercent: 1.2,
    mainCpuPercent: 0.1,
    childCpuPercent: 1.1,
    memoryBytes: 495 * 1024 * 1024,
    mainMemoryBytes: 63 * 1024 * 1024,
    childMemoryBytes: 432 * 1024 * 1024,
    systemMemoryBytes: 16 * 1024 * 1024 * 1024,
    processCount: 8,
    childProcessCount: 7,
    webviewProcessCount: 6,
    diskReadBytesPerSec: 889 * 1024,
    diskWriteBytesPerSec: 889 * 1024,
    uptimeSecs: 25,
  });
});

describe("App", () => {
  it("loads runtime, settings, auth and profile on startup", async () => {
    render(<App />);
    expect(await screen.findByText("本地播放服务就绪")).toBeInTheDocument();
    expect(screen.getByText("未登录 B 站")).toBeInTheDocument();
    expect(commands.getSettings).toHaveBeenCalledOnce();
    await waitFor(() =>
      expect(commands.getAccountProfile).toHaveBeenCalledOnce(),
    );
  });

  it("ignores a stale account profile that resolves after the cookie is cleared", async () => {
    const staleProfile = deferred<AccountProfile>();
    const oldProfile: AccountProfile = {
      stored: true,
      isLogin: true,
      checkedAtMs: 1,
      nickname: "旧账号",
      mid: 42,
      faceUrl: null,
      stale: false,
    };
    commands.getAuthStatus.mockResolvedValue({
      stored: true,
      isLogin: true,
      checkedAtMs: 1,
    });
    commands.getAccountProfile.mockReturnValue(staleProfile.promise);
    commands.clearCookie.mockResolvedValue({
      stored: false,
      isLogin: null,
      checkedAtMs: null,
    });

    const user = userEvent.setup();
    render(<App />);
    await screen.findByText("本地播放服务就绪");
    await waitFor(() =>
      expect(commands.getAccountProfile).toHaveBeenCalledOnce(),
    );

    await user.click(
      screen.getByRole("button", { name: "打开个人中心" }),
    );
    await screen.findByRole("heading", { name: "个人中心" });
    await user.click(screen.getByRole("button", { name: "清除" }));
    await waitFor(() => expect(commands.clearCookie).toHaveBeenCalledOnce());

    await act(async () => {
      staleProfile.resolve(oldProfile);
    });
    await waitFor(() => {
      expect(screen.queryByText("旧账号")).not.toBeInTheDocument();
      expect(screen.getAllByText("未登录 B 站").length).toBeGreaterThan(0);
    });
  });

  it("asks how to close the window and hides to tray", async () => {
    render(<App />);
    await screen.findByText("本地播放服务就绪");
    act(() => {
      closeHandlers.forEach((handler) => handler());
    });
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("关闭聆章");
    await userEvent.click(
      within(dialog).getByRole("button", { name: "收进托盘" }),
    );
    await waitFor(() => expect(commands.hideMainWindow).toHaveBeenCalledOnce());
    expect(commands.quitApp).not.toHaveBeenCalled();
  });

  it("honours a remembered close choice without prompting", async () => {
    window.localStorage.setItem("chaptune.closeAction", "quit");
    render(<App />);
    await screen.findByText("本地播放服务就绪");
    act(() => {
      closeHandlers.forEach((handler) => handler());
    });
    await waitFor(() => expect(commands.quitApp).toHaveBeenCalledOnce());
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    window.localStorage.removeItem("chaptune.closeAction");
  });

  it("opens the account center from the sidebar card", async () => {
    render(<App />);
    await userEvent.click(
      screen.getByRole("button", { name: "打开个人中心" }),
    );
    expect(
      await screen.findByRole("heading", { name: "个人中心" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText("未导入 Cookie，匿名访问公开内容"),
    ).toBeInTheDocument();
  });

  it("opens the resource dashboard from the sidebar", async () => {
    render(<App />);
    await screen.findByText("本地播放服务就绪");
    await userEvent.click(
      screen.getByRole("button", { name: /运行状态/ }),
    );
    expect(
      await screen.findByRole("heading", { name: "运行状态" }),
    ).toBeInTheDocument();
    expect(await screen.findByText("进程树")).toBeInTheDocument();
    expect(await screen.findByText("495 MB")).toBeInTheDocument();
    expect(commands.getResourceStats).toHaveBeenCalled();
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

  it("resumes a feed item from its recorded position", async () => {
    const play = vi
      .spyOn(HTMLMediaElement.prototype, "play")
      .mockResolvedValue(undefined);
    const load = vi
      .spyOn(HTMLMediaElement.prototype, "load")
      .mockImplementation(() => undefined);

    commands.getAuthStatus.mockResolvedValue({
      stored: true,
      isLogin: true,
      checkedAtMs: 1,
    });
    commands.getAccountProfile.mockResolvedValue({
      stored: true,
      isLogin: true,
      checkedAtMs: 1,
      nickname: "测试账号",
      mid: 42,
      faceUrl: null,
      stale: false,
    });
    commands.listWatchRecords.mockResolvedValue([watchRecord]);
    commands.syncWatchHistory.mockResolvedValue({
      records: [watchRecord],
      synced: true,
      syncedAtMs: 1,
    });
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
    await screen.findByText("本地播放服务就绪");
    await userEvent.click(screen.getByRole("button", { name: "历史" }));
    const item = await screen.findByRole("button", { name: /测试视频/ });
    await userEvent.click(item);

    await waitFor(() =>
      expect(commands.preparePlayback).toHaveBeenCalledWith("t1"),
    );
    const audio = document.querySelector("audio");
    expect(audio).not.toBeNull();
    await waitFor(() => expect(audio!.src).toContain("token"));
    await act(async () => {
      audio!.dispatchEvent(new Event("loadedmetadata"));
    });
    expect(audio!.currentTime).toBe(35);

    act(() => audio!.dispatchEvent(new Event("timeupdate")));
    await waitFor(() =>
      expect(commands.recordPlaybackProgress).toHaveBeenCalledWith(
        expect.objectContaining({
          bvid: "BV1Xdnc6jEbL",
          authorMid: 42,
          author: "UP",
        }),
      ),
    );

    play.mockRestore();
    load.mockRestore();
  });

  it("ignores a stale feed parse after a newer item starts", async () => {
    const play = vi
      .spyOn(HTMLMediaElement.prototype, "play")
      .mockResolvedValue(undefined);
    const load = vi
      .spyOn(HTMLMediaElement.prototype, "load")
      .mockImplementation(() => undefined);
    const recordA: WatchRecord = {
      ...watchRecord,
      bvid: "BV1Xdnc6jEbA",
      title: "视频 A",
      viewedAtMs: 2,
    };
    const recordB: WatchRecord = {
      ...watchRecord,
      bvid: "BV1Xdnc6jEbB",
      title: "视频 B",
      viewedAtMs: 1,
    };
    commands.listWatchRecords.mockResolvedValue([recordA, recordB]);
    const first = deferred<ResolvedVideo>();
    const second = deferred<ResolvedVideo>();
    commands.parseVideo.mockImplementation((input: string) =>
      input === recordA.bvid ? first.promise : second.promise,
    );
    commands.preparePlayback.mockImplementation(async (trackId: string) => ({
      trackId,
      streamToken: `token-${trackId}`,
      streamUrl: `http://127.0.0.1:1234/stream/token-${trackId}`,
      mimeType: "audio/mp4",
      startMs: 0,
      endMs: 65_000,
      expiresAtMs: null,
    }));

    render(<App />);
    await screen.findByText("本地播放服务就绪");
    await userEvent.click(screen.getByRole("button", { name: "历史" }));
    await userEvent.click(
      await screen.findByRole("button", { name: /视频 A/ }),
    );
    await userEvent.click(screen.getByRole("button", { name: /视频 B/ }));

    await act(async () => {
      second.resolve(resolvedFor(recordB.bvid, "tB", "视频 B"));
      await new Promise((done) => setTimeout(done, 0));
    });
    await waitFor(() =>
      expect(commands.preparePlayback).toHaveBeenCalledWith("tB"),
    );

    await act(async () => {
      first.resolve(resolvedFor(recordA.bvid, "tA", "视频 A"));
      await new Promise((done) => setTimeout(done, 0));
    });
    expect(commands.preparePlayback).not.toHaveBeenCalledWith("tA");

    play.mockRestore();
    load.mockRestore();
  });

  it("syncs topmost state from a tray change", async () => {
    window.localStorage.removeItem("chaptune.alwaysOnTop");
    render(<App />);
    await screen.findByText("本地播放服务就绪");
    await waitFor(() => expect(topHandlers).toHaveLength(1));

    act(() => topHandlers.forEach((handler) => handler(false)));

    await waitFor(() =>
      expect(commands.setAlwaysOnTop).toHaveBeenLastCalledWith(false),
    );
    expect(window.localStorage.getItem("chaptune.alwaysOnTop")).toBe("0");
    window.localStorage.removeItem("chaptune.alwaysOnTop");
  });

  it("reports cid with a normal tick and flushes when the audio pauses", async () => {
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
    act(() => {
      audio!.dispatchEvent(new Event("loadedmetadata"));
      Object.defineProperty(audio!, "currentTime", {
        configurable: true,
        writable: true,
        value: 12,
      });
      audio!.dispatchEvent(new Event("timeupdate"));
    });

    await waitFor(() =>
      expect(commands.recordPlaybackProgress).toHaveBeenCalledWith(
        expect.objectContaining({
          bvid: "BV1Xdnc6jEbL",
          pageNo: 1,
          cid: 1,
          positionMs: 12_000,
          flush: false,
        }),
      ),
    );

    act(() => audio!.dispatchEvent(new Event("pause")));
    await waitFor(() =>
      expect(commands.recordPlaybackProgress).toHaveBeenCalledWith(
        expect.objectContaining({ cid: 1, flush: true }),
      ),
    );

    play.mockRestore();
    pause.mockRestore();
    load.mockRestore();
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
      screen.getByRole("button", { name: "刷新解析记录" }),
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

