import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { AuthPanel } from "./AuthPanel";

describe("AuthPanel", () => {
  it("saves a trimmed cookie and clears the input", async () => {
    const onImport = vi.fn().mockResolvedValue(undefined);
    render(
      <AuthPanel
        auth={{ stored: false, isLogin: null, checkedAtMs: null }}
        busy={false}
        onImport={onImport}
        onClear={vi.fn()}
        onCheck={vi.fn()}
      />,
    );
    expect(screen.getByText(/未导入 Cookie/)).toBeInTheDocument();
    const input = screen.getByLabelText("B 站 Cookie 或 SESSDATA");
    await userEvent.type(input, "  SESSDATA=abc  ");
    await userEvent.click(screen.getByRole("button", { name: "保存 Cookie" }));
    expect(onImport).toHaveBeenCalledWith("SESSDATA=abc", false);
    expect(input).toHaveValue("");
  });

  it("asks before overwriting a saved cookie", async () => {
    const onImport = vi.fn().mockResolvedValue(undefined);
    render(
      <AuthPanel
        auth={{ stored: true, isLogin: true, checkedAtMs: 1 }}
        busy={false}
        onImport={onImport}
        onClear={vi.fn()}
        onCheck={vi.fn()}
      />,
    );
    const input = screen.getByLabelText("B 站 Cookie 或 SESSDATA");
    await userEvent.type(input, "SESSDATA=new");
    await userEvent.click(screen.getByRole("button", { name: "保存 Cookie" }));

    expect(onImport).not.toHaveBeenCalled();
    expect(input).toHaveValue("");
    expect(screen.getByText(/导入会覆盖当前登录状态/)).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "确认覆盖" }));
    expect(onImport).toHaveBeenCalledWith("SESSDATA=new", true);
    expect(screen.queryByText(/导入会覆盖当前登录状态/)).not.toBeInTheDocument();
  });

  it("shows login status and validates", async () => {
    const onCheck = vi.fn().mockResolvedValue(undefined);
    render(
      <AuthPanel
        auth={{ stored: true, isLogin: true, checkedAtMs: 123 }}
        busy={false}
        onImport={vi.fn()}
        onClear={vi.fn()}
        onCheck={onCheck}
      />,
    );
    expect(screen.getByText("已登录 B 站账号")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "校验登录" }));
    expect(onCheck).toHaveBeenCalledOnce();
  });

  it("requires a value before saving", async () => {
    const onImport = vi.fn();
    render(
      <AuthPanel
        auth={null}
        busy={false}
        onImport={onImport}
        onClear={vi.fn()}
        onCheck={vi.fn()}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "保存 Cookie" }));
    expect(onImport).not.toHaveBeenCalled();
    expect(screen.getByText("请粘贴 Cookie 或 SESSDATA")).toBeInTheDocument();
  });
});
