import { useEffect, useState } from "react";

import type {
  AccountProfile,
  AuthStatus,
  QrLoginPoll,
  QrLoginSession,
} from "../types";
import { deriveAccountLoginState } from "../lib/account";
import { AuthPanel } from "./AuthPanel";

export interface AccountViewProps {
  auth: AuthStatus | null;
  profile: AccountProfile | null;
  busy: boolean;
  onImport: (cookie: string, replaceExisting: boolean) => Promise<void>;
  onClear: () => Promise<void>;
  onCheck: () => Promise<void>;
  onStartQr?: () => Promise<QrLoginSession>;
  onPollQr?: (qrcodeKey: string) => Promise<QrLoginPoll>;
  onQrConfirmed?: () => Promise<void> | void;
}

const SOURCES = [
  { label: "关注", hint: "关注 UP 的最新投稿" },
  { label: "收藏夹", hint: "你收藏的视频合集" },
  { label: "稍后再看", hint: "B 站稍后再看列表" },
  { label: "历史", hint: "最近的观看记录" },
] as const;

function avatarLetter(profile: AccountProfile | null): string {
  const name = profile?.nickname?.trim();
  return name ? name.slice(0, 1) : "聆";
}

function statusLabel(
  signedIn: boolean,
  stored: boolean,
  loginFailed: boolean,
): string {
  if (signedIn) {
    return "已登录";
  }
  if (loginFailed) {
    return stored ? "登录已失效" : "未登录";
  }
  return stored ? "待校验" : "未登录";
}

function formatCheckedAt(ms: number | null): string {
  if (!ms) {
    return "尚未校验";
  }
  const date = new Date(ms);
  const day = `${date.getFullYear()}/${date.getMonth() + 1}/${date.getDate()}`;
  const time = `${String(date.getHours()).padStart(2, "0")}:${String(
    date.getMinutes(),
  ).padStart(2, "0")}`;
  return `${day} ${time}`;
}

export function AccountView({
  auth,
  profile,
  busy,
  onImport,
  onClear,
  onCheck,
  onStartQr,
  onPollQr,
  onQrConfirmed,
}: AccountViewProps) {
  const [avatarFailed, setAvatarFailed] = useState(false);
  const { stored, signedIn, loginFailed } = deriveAccountLoginState(
    auth,
    profile,
  );
  const faceUrl = signedIn ? (profile?.faceUrl ?? null) : null;
  const nickname = signedIn
    ? (profile?.nickname ?? "B 站账号")
    : loginFailed && stored
      ? "登录已失效"
      : stored
        ? "Cookie 已保存，待校验"
        : "未登录 B 站";

  useEffect(() => {
    setAvatarFailed(false);
  }, [faceUrl]);

  return (
    <div className="account-view">
      <section className="account-hero" aria-labelledby="account-heading">
        <div className="account-avatar">
          {faceUrl && !avatarFailed ? (
            <img
              src={faceUrl}
              alt="B 站头像"
              onError={() => setAvatarFailed(true)}
            />
          ) : (
            <span aria-hidden="true">
              {avatarLetter(signedIn ? profile : null)}
            </span>
          )}
        </div>
        <div className="account-identity">
          <h2 id="account-heading">个人中心</h2>
          <p className="account-name">{nickname}</p>
          <p className="account-meta">
            {signedIn && profile?.mid
              ? `UID ${profile.mid}`
              : signedIn
                ? "暂未读取到账号信息"
                : "登录后显示昵称与 UID"}
            <span
              className={`account-badge ${signedIn ? "account-badge--on" : ""}`}
            >
              {statusLabel(signedIn, stored, loginFailed)}
            </span>
          </p>
          <p className="account-checked">
            最近校验：
            {formatCheckedAt(
              signedIn
                ? (profile?.checkedAtMs ?? null)
                : (auth?.checkedAtMs ?? null),
            )}
          </p>
        </div>
      </section>

      {signedIn && profile?.stale ? (
        <p className="account-stale" role="status">
          显示的是上次结果，刚刚刷新失败，稍后再试。
        </p>
      ) : null}

      <section className="account-sources" aria-labelledby="account-sources-heading">
        <div className="section-heading">
          <h3 id="account-sources-heading">账号态来源</h3>
          <span>{signedIn ? "四个来源都可读取" : "登录后才可读取"}</span>
        </div>
        <ul>
          {SOURCES.map((source) => (
            <li key={source.label} className="account-source">
              <div>
                <p className="account-source__label">{source.label}</p>
                <p className="account-source__hint">{source.hint}</p>
              </div>
              <span
                className={`account-source__state ${
                  signedIn ? "account-source__state--on" : ""
                }`}
              >
                {signedIn ? "可用" : "需登录"}
              </span>
            </li>
          ))}
        </ul>
      </section>

      <AuthPanel
        auth={auth}
        busy={busy}
        onImport={onImport}
        onClear={onClear}
        onCheck={onCheck}
        onStartQr={onStartQr}
        onPollQr={onPollQr}
        onQrConfirmed={onQrConfirmed}
      />
    </div>
  );
}
