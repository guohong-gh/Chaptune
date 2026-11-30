import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { AddToPlaylistDialog } from "./AddToPlaylistDialog";

describe("AddToPlaylistDialog", () => {
  it("keeps Tab inside the dialog and closes on Escape", async () => {
    const onClose = vi.fn();
    render(
      <AddToPlaylistDialog
        trackTitle="片头"
        playlists={[
          {
            id: "p1",
            name: "深夜歌单",
            itemCount: 2,
            createdAtMs: 0,
            updatedAtMs: 0,
          },
        ]}
        busy={false}
        onAdd={vi.fn()}
        onCreate={vi.fn()}
        onClose={onClose}
      />,
    );

    screen.getByRole("button", { name: "创建并加入" }).focus();
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "关闭" })).toHaveFocus();

    await userEvent.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
