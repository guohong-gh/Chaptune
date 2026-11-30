import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { RenameDialog } from "./RenameDialog";

function renderDialog(allowEmpty: boolean, onSave = vi.fn()) {
  render(
    <RenameDialog
      title="重命名"
      label="名称"
      initialValue=""
      allowEmpty={allowEmpty}
      busy={false}
      onSave={onSave}
      onClose={vi.fn()}
    />,
  );
  return onSave;
}

describe("RenameDialog", () => {
  it("resets a track title only for truly empty input", async () => {
    const onSave = renderDialog(true);

    await userEvent.type(screen.getByLabelText("名称"), "   ");
    await userEvent.click(screen.getByRole("button", { name: "保存" }));
    expect(onSave).not.toHaveBeenCalled();
    expect(screen.getByText("名称不能只有空白")).toBeInTheDocument();

    await userEvent.clear(screen.getByLabelText("名称"));
    await userEvent.click(screen.getByRole("button", { name: "保存" }));
    expect(onSave).toHaveBeenCalledWith(null);
  });

  it("rejects empty and whitespace-only playlist names", async () => {
    const onSave = renderDialog(false);

    await userEvent.click(screen.getByRole("button", { name: "保存" }));
    expect(screen.getByText("名称不能为空")).toBeInTheDocument();

    await userEvent.type(screen.getByLabelText("名称"), "   ");
    await userEvent.click(screen.getByRole("button", { name: "保存" }));
    expect(screen.getByText("名称不能只有空白")).toBeInTheDocument();
    expect(onSave).not.toHaveBeenCalled();
  });

  it("keeps Tab inside the dialog and closes on Escape", async () => {
    const onClose = vi.fn();
    render(
      <RenameDialog
        title="重命名"
        label="名称"
        initialValue="片头"
        allowEmpty={false}
        busy={false}
        onSave={vi.fn()}
        onClose={onClose}
      />,
    );

    screen.getByRole("button", { name: "保存" }).focus();
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "关闭" })).toHaveFocus();

    await userEvent.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
