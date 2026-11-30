import { useState, type FormEvent } from "react";

import type { AuthStatus, QrLoginPoll, QrLoginSession } from "../types";
import { QrLoginPanel } from "./QrLoginPanel";

interface AuthPanelProps {
  auth: AuthStatus | null;
  busy: boolean;
  onImport: (cookie: string, replaceExisting: boolean) => Promise<void>;
  onClear: () => Promise<void>;
  onCheck: () => Promise<void>;
  onStartQr?: () => Promise<QrLoginSession>;
  onPollQr?: (qrcodeKey: string) => Promise<QrLoginPoll>;
  onQrConfirmed?: () => Promise<void> | void;
}

function statusText(auth: AuthStatus | null): string {
  if (!auth?.stored) {
    return "未导入 Cookie，匿名访问公开内容";
  }
  if (auth.isLogin === true) {
    return "已登录 B 站账号";
  }
  if (auth.isLogin === false) {
    return "Cookie 已保存，但登录校验未通过";
  }
  return "Cookie 已保存，尚未校验";
}

export function AuthPanel({
  auth,
  busy,
  onImport,
  onClear,
  onCheck,
  onStartQr,
  onPollQr,
  onQrConfirmed,
}: AuthPanelProps) {
  const [value, setValue] = useState("");
  const [localError, setLocalError] = useState<string | null>(null);
  // 已存过凭据时，先把待覆盖的 Cookie 挂在这里等确认；确认/取消后立刻释放。
  const [pendingOverwrite, setPendingOverwrite] = useState<string | null>(null);

  async function importCookie(cookie: string, replaceExisting: boolean) {
    setLocalError(null);
    // 提交瞬间就把明文从 React state 里撤掉：失败也不回填。
    // 保留明文等用户"改一改"的便利，不值得让 Cookie 长期驻留在输入框里。
    setValue("");
    try {
      await onImport(cookie, replaceExisting);
    } catch {
      // 父组件负责展示结构化错误，这里不再把明文放回输入框。
    }
  }

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    const trimmed = value.trim();
    if (!trimmed) {
      setLocalError("请粘贴 Cookie 或 SESSDATA");
      return;
    }
    if (auth?.stored) {
      // 覆盖既有登录态是破坏性操作，先收起明文，等用户点确认。
      setLocalError(null);
      setPendingOverwrite(trimmed);
      setValue("");
      return;
    }
    await importCookie(trimmed, false);
  }

  async function confirmOverwrite() {
    const cookie = pendingOverwrite;
    if (!cookie) {
      return;
    }
    setPendingOverwrite(null);
    await importCookie(cookie, true);
  }

  return (
    <section className="panel auth-panel" aria-labelledby="auth-heading">
      <div className="panel__heading">
        <div>
          <h2 id="auth-heading">账号</h2>
          <p className="panel__hint">{statusText(auth)}</p>
        </div>
        <span className={`status-dot ${auth?.stored ? "status-dot--on" : ""}`} />
      </div>

      {onStartQr && onPollQr && onQrConfirmed ? (
        <QrLoginPanel
          start={onStartQr}
          poll={onPollQr}
          onConfirmed={onQrConfirmed}
        />
      ) : null}

      <form className="auth-form" onSubmit={handleSubmit}>
        <label className="field-label" htmlFor="cookie-input">
          B 站 Cookie 或 SESSDATA
        </label>
        <textarea
          id="cookie-input"
          className="text-input text-input--area"
          value={value}
          onChange={(event) => setValue(event.target.value)}
          placeholder="SESSDATA=... 或仅粘贴 SESSDATA 的值"
          rows={3}
          spellCheck={false}
          autoComplete="off"
        />
        {localError ? <p className="field-error">{localError}</p> : null}
        {pendingOverwrite ? (
          <div className="auth-confirm" role="alert">
            <p className="field-hint">已保存过 Cookie，导入会覆盖当前登录状态。</p>
            <div className="auth-form__actions">
              <button
                type="button"
                className="button button--danger-ghost"
                onClick={() => void confirmOverwrite()}
                disabled={busy}
              >
                确认覆盖
              </button>
              <button
                type="button"
                className="button button--ghost"
                onClick={() => setPendingOverwrite(null)}
                disabled={busy}
              >
                取消
              </button>
            </div>
          </div>
        ) : null}
        <div className="auth-form__actions">
          <button type="submit" className="button" disabled={busy}>
            {busy ? "处理中…" : "保存 Cookie"}
          </button>
          <button
            type="button"
            className="button button--ghost"
            onClick={() => void onCheck()}
            disabled={busy || !auth?.stored}
          >
            校验登录
          </button>
          <button
            type="button"
            className="button button--danger-ghost"
            onClick={() => void onClear()}
            disabled={busy || !auth?.stored}
          >
            清除
          </button>
        </div>
      </form>

      <p className="security-note">
        仅保存在 Windows 凭据管理器，不写入数据库、日志或播放缓存。
      </p>
      <p className="panel__hint">
        只填 SESSDATA 可以登录并读取账号内容，但无法把播放进度回写到 B
        站；需要完整 Cookie（含 bili_jct）。
      </p>
    </section>
  );
}
