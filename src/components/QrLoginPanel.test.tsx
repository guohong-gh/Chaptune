import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

vi.mock("qrcode", () => ({
  toString: vi
    .fn()
    .mockResolvedValue('<svg xmlns="http://www.w3.org/2000/svg"></svg>'),
}));

import { QrLoginPanel } from "./QrLoginPanel";

const session = {
  url: "https://passport.bilibili.com/h5-app/passport/login/scan?qrcode_key=k1",
  qrcodeKey: "k1",
};

describe("QrLoginPanel", () => {
  it("starts a session and renders the QR code", async () => {
    const start = vi.fn().mockResolvedValue(session);
    render(
      <QrLoginPanel
        start={start}
        poll={vi.fn().mockResolvedValue({ status: "pending" })}
        onConfirmed={vi.fn()}
        pollIntervalMs={10}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "扫码登录" }));
    expect(start).toHaveBeenCalledOnce();
    expect(
      await screen.findByRole("img", { name: "B 站登录二维码" }),
    ).toBeInTheDocument();
  });

  it("walks pending to scanned to confirmed and refreshes the account", async () => {
    const onConfirmed = vi.fn();
    const poll = vi
      .fn()
      .mockResolvedValueOnce({ status: "pending" })
      .mockResolvedValueOnce({ status: "scanned" })
      .mockResolvedValueOnce({ status: "confirmed" });
    render(
      <QrLoginPanel
        start={vi.fn().mockResolvedValue(session)}
        poll={poll}
        onConfirmed={onConfirmed}
        pollIntervalMs={10}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "扫码登录" }));
    await waitFor(() =>
      expect(screen.getByText("请使用 B 站手机 App 扫码")).toBeInTheDocument(),
    );
    await waitFor(() =>
      expect(screen.getByText("已扫码，请在手机上确认")).toBeInTheDocument(),
    );
    await waitFor(() => expect(onConfirmed).toHaveBeenCalledOnce());
    expect(
      screen.getByText("登录成功，正在刷新账号信息…"),
    ).toBeInTheDocument();
  });

  it("shows an expired code and offers a refresh", async () => {
    const start = vi.fn().mockResolvedValue(session);
    render(
      <QrLoginPanel
        start={start}
        poll={vi.fn().mockResolvedValue({ status: "expired" })}
        onConfirmed={vi.fn()}
        pollIntervalMs={10}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "扫码登录" }));
    await waitFor(() =>
      expect(screen.getByText("二维码已失效，请刷新后重试")).toBeInTheDocument(),
    );
    await userEvent.click(screen.getByRole("button", { name: "刷新二维码" }));
    expect(start).toHaveBeenCalledTimes(2);
  });

  it("reports a failure to fetch the code", async () => {
    const start = vi.fn().mockRejectedValue(new Error("网络不可用"));
    render(
      <QrLoginPanel
        start={start}
        poll={vi.fn()}
        onConfirmed={vi.fn()}
        pollIntervalMs={10}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "扫码登录" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("网络不可用");
  });
});
