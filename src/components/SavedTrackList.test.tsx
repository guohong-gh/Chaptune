import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { SavedTrack } from "../types";
import { SavedTrackList } from "./SavedTrackList";

function savedTrack(
  trackId: string,
  title: string,
  overrides: Partial<SavedTrack> = {},
): SavedTrack {
  return {
    trackId,
    videoId: "v1",
    sourceVideoId: "BV1Xdnc6jEbL",
    videoTitle: "测试视频",
    pageNo: 1,
    cid: 1,
    title,
    customTitle: null,
    startMs: 0,
    endMs: 65_000,
    orderIndex: 0,
    strategy: "chapter",
    favorited: true,
    available: true,
    createdAtMs: 1,
    updatedAtMs: 1,
    ...overrides,
  };
}

describe("SavedTrackList", () => {
  it("plays available tracks with the visible queue", async () => {
    const first = savedTrack("t1", "开场");
    const second = savedTrack("t2", "第二段");
    const onPlay = vi.fn();
    render(
      <SavedTrackList
        tracks={[first, second]}
        currentTrackId="t1"
        playing
        onPlay={onPlay}
        onToggleFavorite={() => undefined}
        onAddToPlaylist={() => undefined}
        onRename={() => undefined}
      />,
    );

    expect(screen.getByText("开场")).toBeInTheDocument();
    expect(screen.getByText("♪")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "播放 第二段" }));
    expect(onPlay).toHaveBeenCalledWith(second, [first, second]);
  });

  it("allows removing an unavailable favorite but cannot favorite one", () => {
    const favorite = savedTrack("t1", "收藏缺失", { available: false });
    const missing = savedTrack("t2", "未收藏缺失", {
      available: false,
      favorited: false,
    });
    render(
      <SavedTrackList
        tracks={[favorite, missing]}
        currentTrackId={null}
        playing={false}
        onPlay={() => undefined}
        onToggleFavorite={() => undefined}
        onAddToPlaylist={() => undefined}
        onRename={() => undefined}
      />,
    );

    expect(
      screen.getByRole("button", { name: "取消收藏 收藏缺失" }),
    ).toBeEnabled();
    expect(
      screen.getByRole("button", { name: "收藏 未收藏缺失" }),
    ).toBeDisabled();
  });

  it("shows custom titles, unavailable tracks and row actions", async () => {
    const track = savedTrack("t1", "开场", {
      customTitle: "我的开场",
      available: false,
    });
    const onPlay = vi.fn();
    const onToggleFavorite = vi.fn();
    const onAddToPlaylist = vi.fn();
    const onRename = vi.fn();
    const onRemove = vi.fn();

    render(
      <SavedTrackList
        tracks={[track]}
        currentTrackId={null}
        playing={false}
        onPlay={onPlay}
        onToggleFavorite={onToggleFavorite}
        onAddToPlaylist={onAddToPlaylist}
        onRename={onRename}
        onRemove={onRemove}
      />,
    );

    expect(screen.getByText("我的开场")).toBeInTheDocument();
    expect(screen.getByText("原名：开场")).toBeInTheDocument();
    expect(screen.getByText(/不可用/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "播放 我的开场" })).toBeDisabled();
    expect(
      screen.getByRole("button", { name: "添加到歌单 我的开场" }),
    ).toBeDisabled();
    expect(screen.getByRole("button", { name: "重命名 我的开场" })).toBeDisabled();

    await userEvent.click(
      screen.getByRole("button", { name: "取消收藏 我的开场" }),
    );
    await userEvent.click(
      screen.getByRole("button", { name: "从歌单移除 我的开场" }),
    );
    expect(onToggleFavorite).toHaveBeenCalledWith(track);
    expect(onAddToPlaylist).not.toHaveBeenCalled();
    expect(onRename).not.toHaveBeenCalled();
    expect(onRemove).toHaveBeenCalledWith(track);
  });
});
