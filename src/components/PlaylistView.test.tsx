import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { PlaylistDetail, SavedTrack } from "../types";
import { PlaylistView } from "./PlaylistView";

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
    favorited: false,
    available: true,
    createdAtMs: 1,
    updatedAtMs: 1,
    ...overrides,
  };
}

const detail: PlaylistDetail = {
  playlist: {
    id: "pl1",
    name: "通勤",
    itemCount: 2,
    createdAtMs: 1,
    updatedAtMs: 1,
  },
  items: [
    { track: savedTrack("t1", "开场"), position: 0 },
    { track: savedTrack("t2", "第二段"), position: 1 },
  ],
};

describe("PlaylistView", () => {
  it("plays all and exposes playlist and item actions", async () => {
    const onPlayAll = vi.fn();
    const onRenamePlaylist = vi.fn();
    const onDeletePlaylist = vi.fn();
    const onMoveDown = vi.fn();
    const onRemove = vi.fn();
    render(
      <PlaylistView
        detail={detail}
        currentTrackId={null}
        playing={false}
        onBack={() => undefined}
        onPlayAll={onPlayAll}
        onPlay={() => undefined}
        onToggleFavorite={() => undefined}
        onAddToPlaylist={() => undefined}
        onRenameTrack={() => undefined}
        onRenamePlaylist={onRenamePlaylist}
        onDeletePlaylist={onDeletePlaylist}
        onMoveUp={() => undefined}
        onMoveDown={onMoveDown}
        onRemove={onRemove}
      />,
    );

    expect(
      screen.getByRole("heading", { name: "通勤" }),
    ).toBeInTheDocument();
    expect(screen.getByText("2 个分段 · 2 个可播放")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "播放全部" }));
    await userEvent.click(screen.getByRole("button", { name: "重命名" }));
    await userEvent.click(screen.getByRole("button", { name: "删除歌单" }));
    await userEvent.click(screen.getByRole("button", { name: "下移 开场" }));
    await userEvent.click(
      screen.getByRole("button", { name: "从歌单移除 第二段" }),
    );

    expect(onPlayAll).toHaveBeenCalledOnce();
    expect(onRenamePlaylist).toHaveBeenCalledOnce();
    expect(onDeletePlaylist).toHaveBeenCalledOnce();
    expect(onMoveDown).toHaveBeenCalledWith(detail.items[0].track);
    expect(onRemove).toHaveBeenCalledWith(detail.items[1].track);
  });
});
