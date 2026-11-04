import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { Playlist } from "../types";
import { PlaylistIndex } from "./PlaylistIndex";

const playlist: Playlist = {
  id: "pl1",
  name: "通勤",
  itemCount: 2,
  createdAtMs: 1,
  updatedAtMs: 1,
};

describe("PlaylistIndex", () => {
  it("creates a trimmed playlist and opens an existing one", async () => {
    const onCreate = vi.fn().mockResolvedValue(undefined);
    const onOpen = vi.fn();
    render(
      <PlaylistIndex
        playlists={[playlist]}
        busy={false}
        onCreate={onCreate}
        onOpen={onOpen}
      />,
    );

    await userEvent.type(screen.getByLabelText("新歌单名称"), "  夜路  ");
    await userEvent.click(screen.getByRole("button", { name: "创建歌单" }));
    await waitFor(() => expect(onCreate).toHaveBeenCalledWith("夜路"));

    await userEvent.click(
      screen.getByRole("button", { name: "打开歌单 通勤" }),
    );
    expect(onOpen).toHaveBeenCalledWith("pl1");
  });

  it("shows the empty state and refuses a blank name", async () => {
    const onCreate = vi.fn();
    render(
      <PlaylistIndex
        playlists={[]}
        busy={false}
        onCreate={onCreate}
        onOpen={() => undefined}
      />,
    );

    expect(screen.getByText("还没有歌单")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "创建歌单" }));
    expect(screen.getByText("请先给歌单起个名字")).toBeInTheDocument();
    expect(onCreate).not.toHaveBeenCalled();
  });
});
