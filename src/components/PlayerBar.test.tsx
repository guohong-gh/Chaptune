import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { Track } from "../types";
import { PlayerBar } from "./PlayerBar";

const track: Track = {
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
};

describe("PlayerBar", () => {
  it("renders the current track and controls", async () => {
    const onToggle = vi.fn();
    const onSeek = vi.fn();
    render(
      <PlayerBar
        track={track}
        playing
        loading={false}
        positionMs={10_000}
        durationMs={65_000}
        volume={0.8}
        autoNext
        rate={1}
        hasPrevious={false}
        hasNext
        onToggle={onToggle}
        onStop={vi.fn()}
        onSeek={onSeek}
        onVolume={vi.fn()}
        onAutoNext={vi.fn()}
        onRate={vi.fn()}
        onPrevious={vi.fn()}
        onNext={vi.fn()}
      />,
    );
    expect(screen.getByText("开场")).toBeInTheDocument();
    expect(screen.getByText("0:10")).toBeInTheDocument();
    expect(screen.getByText("1:05")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "暂停" }));
    expect(onToggle).toHaveBeenCalledOnce();
    await userEvent.click(screen.getByRole("button", { name: "下一段" }));
    expect(onToggle).toHaveBeenCalledOnce();
  });

  it("keeps the original title visible when a custom title is set", () => {
    render(
      <PlayerBar
        track={{ ...track, customTitle: "我的开场" }}
        playing={false}
        loading={false}
        positionMs={0}
        durationMs={65_000}
        volume={0.8}
        autoNext
        rate={1}
        hasPrevious={false}
        hasNext
        onToggle={vi.fn()}
        onStop={vi.fn()}
        onSeek={vi.fn()}
        onVolume={vi.fn()}
        onAutoNext={vi.fn()}
        onRate={vi.fn()}
        onPrevious={vi.fn()}
        onNext={vi.fn()}
      />,
    );
    expect(screen.getByText("我的开场")).toBeInTheDocument();
    expect(screen.getByText(/原名：开场/)).toBeInTheDocument();
  });

  it("disables playback without a track", () => {
    render(
      <PlayerBar
        track={null}
        playing={false}
        loading={false}
        positionMs={0}
        durationMs={0}
        volume={0.8}
        autoNext
        rate={1}
        hasPrevious={false}
        hasNext={false}
        onToggle={vi.fn()}
        onStop={vi.fn()}
        onSeek={vi.fn()}
        onVolume={vi.fn()}
        onAutoNext={vi.fn()}
        onRate={vi.fn()}
        onPrevious={vi.fn()}
        onNext={vi.fn()}
      />,
    );
    expect(screen.getByText("选择一段音频开始")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "播放" })).toBeDisabled();
  });

  it("chooses a playback rate from the menu", async () => {
    const onRate = vi.fn();
    render(
      <PlayerBar
        track={track}
        playing={false}
        loading={false}
        positionMs={0}
        durationMs={65_000}
        volume={0.8}
        autoNext
        rate={1}
        hasPrevious={false}
        hasNext
        onToggle={vi.fn()}
        onStop={vi.fn()}
        onSeek={vi.fn()}
        onVolume={vi.fn()}
        onAutoNext={vi.fn()}
        onRate={onRate}
        onPrevious={vi.fn()}
        onNext={vi.fn()}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "播放倍速" }));
    await userEvent.click(screen.getByRole("option", { name: "1.5×" }));
    expect(onRate).toHaveBeenCalledWith(1.5);
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
  });
});
