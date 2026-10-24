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

  it("shows an empty state", () => {
    render(
      <TrackList tracks={[]} currentTrackId={null} playing={false} onPlay={() => undefined} />,
    );
    expect(screen.getByText(/没有可播放/)).toBeInTheDocument();
  });
});
