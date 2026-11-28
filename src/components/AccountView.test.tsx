import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import type { AccountProfile, AuthStatus } from "../types";

import { AccountView, type AccountViewProps } from "./AccountView";

const loggedInAuth: AuthStatus = {
  stored: true,
  isLogin: true,
  checkedAtMs: 1_700_000_000_000,
};

const loggedInProfile: AccountProfile = {
  stored: true,
  isLogin: true,
  checkedAtMs: 1_700_000_000_000,
  nickname: "聆章测试",
  mid: 12345,
  faceUrl: "https://i0.hdslb.com/bfs/face/a.jpg",
  stale: false,
};

const anonymousAuth: AuthStatus = {
  stored: false,
  isLogin: null,
  checkedAtMs: null,
};

const anonymousProfile: AccountProfile = {
  stored: false,
  isLogin: null,
  checkedAtMs: null,
  nickname: null,
  mid: null,
  faceUrl: null,
  stale: false,
};

function renderView(overrides: Partial<AccountViewProps> = {}) {
  const onImport = vi.fn().mockResolvedValue(undefined);
  const onClear = vi.fn().mockResolvedValue(undefined);
  const onCheck = vi.fn().mockResolvedValue(undefined);
  const result = render(
    <AccountView
      auth={loggedInAuth}
      profile={loggedInProfile}
      busy={false}
      onImport={onImport}
      onClear={onClear}
      onCheck={onCheck}
      {...overrides}
    />,
  );
  return { onImport, onClear, onCheck, rerender: result.rerender };
}

describe("AccountView", () => {
  it("shows nickname, uid and avatar for a signed-in account", () => {
    renderView();
    expect(screen.getByText("聆章测试")).toBeInTheDocument();
    expect(screen.getByText("UID 12345")).toBeInTheDocument();
    expect(screen.getByAltText("B 站头像")).toHaveAttribute(
      "src",
      "https://i0.hdslb.com/bfs/face/a.jpg",
    );
  });

  it("falls back to a letter avatar when the image fails to load", () => {
    renderView();
    fireEvent.error(screen.getByAltText("B 站头像"));
    expect(screen.queryByAltText("B 站头像")).not.toBeInTheDocument();
    expect(screen.getByText("聆")).toBeInTheDocument();
  });

  it("marks all four account sources as available when signed in", () => {
    renderView();
    for (const source of ["关注", "收藏夹", "稍后再看", "历史"]) {
      expect(screen.getByText(source)).toBeInTheDocument();
    }
    expect(screen.getAllByText("可用")).toHaveLength(4);
  });

  it("asks for a cookie and marks sources as login-required when anonymous", () => {
    renderView({ auth: anonymousAuth, profile: anonymousProfile });
    expect(screen.getByText("未登录 B 站")).toBeInTheDocument();
    expect(screen.getAllByText("需登录")).toHaveLength(4);
    expect(
      screen.getByText("未导入 Cookie，匿名访问公开内容"),
    ).toBeInTheDocument();
  });

  it("shows pending verification instead of logged out when the profile is missing", () => {
    renderView({
      auth: { stored: true, isLogin: null, checkedAtMs: null },
      profile: null,
    });
    expect(screen.getByText("Cookie 已保存，待校验")).toBeInTheDocument();
    expect(screen.queryByText("未登录 B 站")).not.toBeInTheDocument();
    expect(screen.getByText("待校验")).toBeInTheDocument();
  });

  it("uses logged-in auth when the profile has not loaded yet", () => {
    renderView({ auth: loggedInAuth, profile: null });
    expect(screen.getByText("B 站账号")).toBeInTheDocument();
    expect(screen.getByText("已登录")).toBeInTheDocument();
  });

  it("does not let a stale profile override an invalid auth state", () => {
    renderView({
      auth: { stored: true, isLogin: false, checkedAtMs: 123 },
      profile: loggedInProfile,
    });
    expect(screen.getAllByText("登录已失效")).toHaveLength(2);
    expect(screen.queryByText("B 站账号")).not.toBeInTheDocument();
    expect(screen.queryByText(/UID 12345/)).not.toBeInTheDocument();
    expect(screen.queryByAltText("B 站头像")).not.toBeInTheDocument();
  });

  it("resets the avatar failure state when a new face URL arrives", () => {
    const view = renderView();
    fireEvent.error(screen.getByAltText("B 站头像"));
    expect(screen.queryByAltText("B 站头像")).not.toBeInTheDocument();

    view.rerender(
      <AccountView
        auth={loggedInAuth}
        profile={{
          ...loggedInProfile,
          faceUrl: "https://i0.hdslb.com/bfs/face/b.jpg",
        }}
        busy={false}
        onImport={view.onImport}
        onClear={view.onClear}
        onCheck={view.onCheck}
      />,
    );

    expect(screen.getByAltText("B 站头像")).toHaveAttribute(
      "src",
      "https://i0.hdslb.com/bfs/face/b.jpg",
    );
  });

  it("warns when the profile is stale but keeps the last known identity", () => {
    renderView({ profile: { ...loggedInProfile, stale: true } });
    expect(screen.getByRole("status")).toHaveTextContent(
      "显示的是上次结果",
    );
    expect(screen.getByText("聆章测试")).toBeInTheDocument();
  });
});
