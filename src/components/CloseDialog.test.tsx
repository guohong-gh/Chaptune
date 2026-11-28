import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { CloseDialog } from "./CloseDialog";

describe("CloseDialog", () => {
  it("chooses tray without remembering by default", async () => {
    const onChoose = vi.fn();
    render(<CloseDialog onChoose={onChoose} onCancel={vi.fn()} />);
    await userEvent.click(screen.getByRole("button", { name: "收进托盘" }));
    expect(onChoose).toHaveBeenCalledWith("tray", false);
  });

  it("passes the remember flag when checked", async () => {
    const onChoose = vi.fn();
    render(<CloseDialog onChoose={onChoose} onCancel={vi.fn()} />);
    await userEvent.click(screen.getByRole("checkbox", { name: /记住我的选择/ }));
    await userEvent.click(screen.getByRole("button", { name: "退出程序" }));
    expect(onChoose).toHaveBeenCalledWith("quit", true);
  });

  it("cancels without choosing", async () => {
    const onCancel = vi.fn();
    const onChoose = vi.fn();
    render(<CloseDialog onChoose={onChoose} onCancel={onCancel} />);
    await userEvent.click(screen.getByRole("button", { name: "取消" }));
    expect(onCancel).toHaveBeenCalledOnce();
    expect(onChoose).not.toHaveBeenCalled();
  });
});
