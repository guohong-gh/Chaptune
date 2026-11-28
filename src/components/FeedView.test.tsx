import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type {
  FavoriteFolder,
  FeedPage,
  FollowingPage,
  WatchRecord,
} from "../types";

const { commands } = vi.hoisted(() => ({
  commands: {
    feedFollowings: vi.fn(),
    feedFavoriteFolders: vi.fn(),
    feedFavoriteItems: vi.fn(),
    feedSpaceVideos: vi.fn(),
    feedWatchLater: vi.fn(),
    feedHistory: vi.fn(),
    syncWatchHistory: vi.fn(),
    listWatchRecords: vi.fn(),
    listWatchRecordsByMid: vi.fn(),
  },
}));

vi.mock("../lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/api")>();
  return { ...actual, commands };
});

import { FeedView, type FeedViewProps } from "./FeedView";

const emptyPage: FeedPage = { items: [], hasMore: false, cursor: null };

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}

function renderView(overrides: Partial<FeedViewProps> = {}) {
  const onPlay = vi.fn();
  const onError = vi.fn();
  const result = render(
    <FeedView
      mode="later"
      authStored
      signedIn
      loginFailed={false}
      showCovers
      onPlay={onPlay}
      onError={onError}
      {...overrides}
    />,
  );
  return {
    onPlay,
    onError,
    container: result.container,
    rerender: result.rerender,
  };
}

beforeEach(() => {
  vi.clearAllMocks();
  commands.feedWatchLater.mockResolvedValue(emptyPage);
  commands.feedHistory.mockResolvedValue(emptyPage);
  commands.feedFollowings.mockResolvedValue({
    users: [],
    hasMore: false,
  } satisfies FollowingPage);
  commands.feedFavoriteFolders.mockResolvedValue([]);
  commands.listWatchRecords.mockResolvedValue([]);
  commands.listWatchRecordsByMid.mockResolvedValue([]);
  commands.syncWatchHistory.mockResolvedValue({
    records: [],
    synced: false,
    syncedAtMs: null,
  });
});

describe("FeedView", () => {
  it("asks for a cookie before touching account endpoints", () => {
    renderView({ authStored: false, signedIn: false });
    expect(screen.getByText("需要先导入 Cookie")).toBeInTheDocument();
    expect(commands.feedWatchLater).not.toHaveBeenCalled();
  });

  it("shows a pending-login prompt before the cookie is verified", () => {
    renderView({ authStored: true, signedIn: false, loginFailed: false });
    expect(screen.getByText("Cookie 待校验")).toBeInTheDocument();
    expect(
      screen.getByText("Cookie 已保存，待校验登录状态，校验通过后可读取账号来源。"),
    ).toBeInTheDocument();
    expect(commands.feedWatchLater).not.toHaveBeenCalled();
  });

  it("shows an expired-login prompt instead of touching account endpoints", () => {
    renderView({ authStored: true, signedIn: false, loginFailed: true });
    expect(screen.getByText("登录已失效")).toBeInTheDocument();
    expect(
      screen.getByText("Cookie 已保存，但登录校验未通过，请重新导入或校验登录。"),
    ).toBeInTheDocument();
    expect(commands.feedWatchLater).not.toHaveBeenCalled();
  });

  it("lists followed users, opens one and plays a video", async () => {
    commands.feedFollowings.mockResolvedValue({
      users: [{ mid: 42, name: "某 UP", faceUrl: null }],
      hasMore: false,
    } satisfies FollowingPage);
    commands.feedSpaceVideos.mockResolvedValue({
      items: [
        {
          sourceVideoId: "BV1Xdnc6jEbL",
          title: "新投稿",
          author: "某 UP",
          durationMs: 90_000,
          coverUrl: null,
          publishedAtMs: null,
        },
      ],
      hasMore: false,
      cursor: null,
    } satisfies FeedPage);

    const user = userEvent.setup();
    const { onPlay } = renderView({ mode: "follow", showCovers: false });

    await user.click(await screen.findByText("某 UP"));
    await waitFor(() => {
      expect(commands.feedSpaceVideos).toHaveBeenCalledWith(42, 1);
    });
    await user.click(await screen.findByText("新投稿"));
    expect(onPlay).toHaveBeenCalledWith("BV1Xdnc6jEbL", undefined, {
      authorMid: null,
      author: "某 UP",
      coverUrl: null,
    });
    expect(screen.getByText(/1:30/)).toBeInTheDocument();
  });

  it("opens a favorite folder and renders its items with 160w covers", async () => {
    commands.feedFavoriteFolders.mockResolvedValue([
      { mediaId: 7, title: "时政", mediaCount: 2 },
    ]);
    commands.feedFavoriteItems.mockResolvedValue({
      items: [
        {
          sourceVideoId: "BV1Xdnc6jEbL",
          title: "收藏的一条",
          author: "UP",
          durationMs: 754_000,
          coverUrl: "https://i0.hdslb.com/bfs/archive/x.jpg",
          publishedAtMs: null,
        },
      ],
      hasMore: false,
      cursor: null,
    } satisfies FeedPage);

    const user = userEvent.setup();
    const { container } = renderView({ mode: "favorites" });

    await user.click(await screen.findByText("时政"));
    await waitFor(() => {
      expect(commands.feedFavoriteItems).toHaveBeenCalledWith(7, 1);
    });
    expect(await screen.findByText("收藏的一条")).toBeInTheDocument();
    const cover = container.querySelector("img");
    expect(cover?.getAttribute("src")).toBe(
      "https://i0.hdslb.com/bfs/archive/x.jpg@160w_100h_1c.webp",
    );
  });

  it("merges web and app history with progress and resumes on click", async () => {
    const now = Date.now();
    const webRecord: WatchRecord = {
      bvid: "BV1Xdnc6jEbL",
      pageNo: 1,
      authorMid: 42,
      title: "网页看过",
      author: "某 UP",
      coverUrl: null,
      durationMs: 60_000,
      positionMs: 30_000,
      furthestMs: 30_000,
      source: "web",
      viewedAtMs: now,
      updatedAtMs: now,
    };
    const appRecord: WatchRecord = {
      ...webRecord,
      bvid: "BV1Xdnc6jEbQ",
      title: "软件听过",
      source: "app",
      durationMs: 120_000,
      positionMs: 90_000,
      furthestMs: 90_000,
      viewedAtMs: now - 26 * 60 * 60 * 1000,
    };
    commands.listWatchRecords.mockResolvedValue([webRecord, appRecord]);
    commands.listWatchRecordsByMid.mockResolvedValue([webRecord, appRecord]);
    commands.feedSpaceVideos.mockResolvedValue({
      items: [
        {
          sourceVideoId: "BV1Xdnc6jEbP",
          title: "空间投稿",
          author: "某 UP",
          durationMs: 120_000,
          coverUrl: null,
          publishedAtMs: null,
        },
      ],
      hasMore: false,
      cursor: null,
    } satisfies FeedPage);
    commands.syncWatchHistory.mockResolvedValue({
      records: [webRecord, appRecord],
      synced: true,
      syncedAtMs: now,
    });

    const user = userEvent.setup();
    const { onPlay } = renderView({ mode: "history", showCovers: false });

    expect(await screen.findByText("今天")).toBeInTheDocument();
    expect(screen.getByText("昨天")).toBeInTheDocument();
    expect(screen.getByText(/看到 0:30 \/ 共 1:00/)).toBeInTheDocument();
    expect(screen.getByText(/看到 1:30 \/ 共 2:00/)).toBeInTheDocument();
    expect(screen.getAllByText("网页端").length).toBeGreaterThan(0);
    expect(screen.getAllByText("软件内").length).toBeGreaterThan(0);

    await user.click(screen.getByText("软件听过"));
    expect(onPlay).toHaveBeenCalledWith(
      "BV1Xdnc6jEbQ",
      {
        pageNo: 1,
        positionMs: 90_000,
      },
      {
        authorMid: 42,
        author: "某 UP",
        coverUrl: null,
      },
    );

    // 历史页直接按 UP 打开空间页，不要求先关注这个 UP。
    await user.click(screen.getByText("某 UP · 2"));
    await waitFor(() => {
      expect(commands.feedSpaceVideos).toHaveBeenCalledWith(42, 1);
      expect(commands.listWatchRecordsByMid).toHaveBeenCalledWith(42, 200);
    });
    expect(await screen.findByText("听过 2 个 · 最近 今天")).toBeInTheDocument();
    expect(await screen.findByText("空间投稿")).toBeInTheDocument();
    expect(screen.queryByText("软件听过")).not.toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: "我听过的 · 2" }));
    expect(await screen.findByText("网页看过")).toBeInTheDocument();
  });

  it("keeps local UP history when the space request fails", async () => {
    const record: WatchRecord = {
      bvid: "BV1Xdnc6jEbL",
      pageNo: 1,
      authorMid: 42,
      title: "网页看过",
      author: "某 UP",
      coverUrl: null,
      durationMs: 60_000,
      positionMs: 30_000,
      furthestMs: 30_000,
      source: "web",
      viewedAtMs: Date.now(),
      updatedAtMs: Date.now(),
    };
    commands.feedFollowings.mockResolvedValue({
      users: [{ mid: 42, name: "某 UP", faceUrl: null }],
      hasMore: false,
    } satisfies FollowingPage);
    commands.listWatchRecordsByMid.mockResolvedValue([record]);
    commands.feedSpaceVideos.mockRejectedValue({
      code: "AUTH_REQUIRED",
      message: "该内容需要登录，请导入 Cookie",
      retryable: false,
      retryAfterMs: null,
      traceId: "t",
    });

    const user = userEvent.setup();
    const { onError } = renderView({ mode: "follow", showCovers: false });

    await user.click(await screen.findByText("某 UP"));
    await waitFor(() => {
      expect(onError).toHaveBeenCalledWith(
        expect.objectContaining({ code: "AUTH_REQUIRED" }),
      );
    });
    await user.click(screen.getByRole("tab", { name: "我听过的 · 1" }));
    expect(await screen.findByText("网页看过")).toBeInTheDocument();
  });

  it("ignores a stale user response after returning to the list", async () => {
    const first = deferred<FeedPage>();
    const second = deferred<FeedPage>();
    commands.feedFollowings.mockResolvedValue({
      users: [
        { mid: 1, name: "UP A", faceUrl: null },
        { mid: 2, name: "UP B", faceUrl: null },
      ],
      hasMore: false,
    } satisfies FollowingPage);
    commands.feedSpaceVideos.mockImplementation((mid: number) =>
      mid === 1 ? first.promise : second.promise,
    );

    const user = userEvent.setup();
    renderView({ mode: "follow", showCovers: false });

    await user.click(await screen.findByText("UP A"));
    await user.click(screen.getByRole("button", { name: "返回" }));
    await user.click(await screen.findByText("UP B"));

    await act(async () => {
      second.resolve({
        items: [
          {
            sourceVideoId: "BV1Xdnc6jEbB",
            title: "B 的投稿",
            author: "UP B",
            durationMs: 60_000,
            coverUrl: null,
            publishedAtMs: null,
          },
        ],
        hasMore: false,
        cursor: null,
      });
    });
    expect(await screen.findByText("B 的投稿")).toBeInTheDocument();

    await act(async () => {
      first.resolve({
        items: [
          {
            sourceVideoId: "BV1Xdnc6jEbA",
            title: "A 的投稿",
            author: "UP A",
            durationMs: 60_000,
            coverUrl: null,
            publishedAtMs: null,
          },
        ],
        hasMore: false,
        cursor: null,
      });
    });
    await waitFor(() =>
      expect(screen.queryByText("A 的投稿")).not.toBeInTheDocument(),
    );
  });

  it("keeps a stale root response from clearing the new tab loading state", async () => {
    const staleFollow = deferred<FollowingPage>();
    const folders = deferred<FavoriteFolder[]>();
    commands.feedFollowings.mockReturnValue(staleFollow.promise);
    commands.feedFavoriteFolders.mockReturnValue(folders.promise);

    const view = renderView({ mode: "follow", showCovers: false });
    view.rerender(
      <FeedView
        mode="favorites"
        authStored
        signedIn
        loginFailed={false}
        showCovers={false}
        onPlay={view.onPlay}
        onError={view.onError}
      />,
    );

    await waitFor(() => {
      expect(commands.feedFavoriteFolders).toHaveBeenCalledOnce();
    });
    await act(async () => {
      staleFollow.resolve({ users: [], hasMore: false });
    });
    expect(screen.getByText("正在读取…")).toBeInTheDocument();
    expect(
      screen.queryByText("账号里还没有创建的收藏夹。"),
    ).not.toBeInTheDocument();

    await act(async () => {
      folders.resolve([]);
    });
    expect(
      await screen.findByText("账号里还没有创建的收藏夹。"),
    ).toBeInTheDocument();
  });

  it("opens the local watched tab when a logged-out user clicks an UP chip", async () => {
    const record: WatchRecord = {
      bvid: "BV1Xdnc6jEbL",
      pageNo: 1,
      authorMid: 42,
      title: "网页看过",
      author: "某 UP",
      coverUrl: null,
      durationMs: 60_000,
      positionMs: 30_000,
      furthestMs: 30_000,
      source: "web",
      viewedAtMs: Date.now(),
      updatedAtMs: Date.now(),
    };
    commands.listWatchRecords.mockResolvedValue([record]);
    commands.listWatchRecordsByMid.mockResolvedValue([record]);

    const user = userEvent.setup();
    renderView({
      mode: "history",
      authStored: false,
      signedIn: false,
      showCovers: false,
    });

    await user.click(await screen.findByText("某 UP · 1"));
    await waitFor(() => {
      expect(commands.listWatchRecordsByMid).toHaveBeenCalledWith(42, 200);
    });
    expect(commands.feedSpaceVideos).not.toHaveBeenCalled();
    expect(commands.syncWatchHistory).not.toHaveBeenCalled();
    expect(
      await screen.findByText("听过 1 个 · 最近 今天"),
    ).toBeInTheDocument();
    expect(await screen.findByText("网页看过")).toBeInTheDocument();
    expect(
      screen.getByRole("tab", { name: "投稿" }),
    ).toBeDisabled();
  });

  it("reports endpoint failures through onError", async () => {
    commands.feedWatchLater.mockRejectedValue({
      code: "AUTH_REQUIRED",
      message: "该内容需要登录，请导入 Cookie",
      retryable: false,
      retryAfterMs: null,
      traceId: "t",
    });
    const { onError } = renderView({ mode: "later" });
    await waitFor(() => {
      expect(onError).toHaveBeenCalledWith(
        expect.objectContaining({ code: "AUTH_REQUIRED" }),
      );
    });
  });
});
