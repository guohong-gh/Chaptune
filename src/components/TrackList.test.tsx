import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { Track } from "../types";
import { TrackList } from "./TrackList";

const tracks: Track[] = [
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
];

describe("TrackList", () => {
  it("renders tracks and calls onPlay", async () => {
    const onPlay = vi.fn();
    render(
      <TrackList
        tracks={tracks}
        currentTrackId="t1"
        playing
        onPlay={onPlay}
      />,
    );
    expect(screen.getByText("开场")).toBeInTheDocument();
    expect(screen.getByText("第二段")).toBeInTheDocument();
    expect(screen.getByText("♪")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "播放 第二段" }));
    expect(onPlay).toHaveBeenCalledWith(tracks[1]);
  });

  it("shows custom titles and row actions", async () => {
    const onToggleFavorite = vi.fn();
    const onAddToPlaylist = vi.fn();
    const onRename = vi.fn();
    render(
      <TrackList
        tracks={[{ ...tracks[0], customTitle: "我的开场" }]}
        currentTrackId={null}
        playing={false}
        favoriteIds={new Set(["t1"])}
        onPlay={() => undefined}
        onToggleFavorite={onToggleFavorite}
        onAddToPlaylist={onAddToPlaylist}
        onRename={onRename}
      />,
    );

    expect(screen.getByText("我的开场")).toBeInTheDocument();
    expect(screen.getByText("原名：开场")).toBeInTheDocument();
    await userEvent.click(
      screen.getByRole("button", { name: "取消收藏 我的开场" }),
    );
    await userEvent.click(
      screen.getByRole("button", { name: "添加到歌单 我的开场" }),
    );
    await userEvent.click(
      screen.getByRole("button", { name: "重命名 我的开场" }),
    );
    expect(onToggleFavorite).toHaveBeenCalledWith({
      ...tracks[0],
      customTitle: "我的开场",
    });
    expect(onAddToPlaylist).toHaveBeenCalled();
    expect(onRename).toHaveBeenCalled();
  });

  it("shows an empty state", () => {
    render(
      <TrackList tracks={[]} currentTrackId={null} playing={false} onPlay={() => undefined} />,
    );
    expect(screen.getByText(/没有可播放/)).toBeInTheDocument();
  });
});
