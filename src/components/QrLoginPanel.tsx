import { useEffect, useRef, useState } from "react";
import * as QRCode from "qrcode";

import { toAppError } from "../lib/api";
import type { QrLoginPoll, QrLoginSession } from "../types";

export interface QrLoginPanelProps {
  start: () => Promise<QrLoginSession>;
  poll: (qrcodeKey: string) => Promise<QrLoginPoll>;
  onConfirmed: () => Promise<void> | void;
  /** 轮询间隔，测试里调小；默认 2 秒。 */
  pollIntervalMs?: number;
}

type Phase = "idle" | "loading" | "ready" | "confirmed" | "expired" | "error";

const DEFAULT_INTERVAL_MS = 2000;

export function QrLoginPanel({
  start,
  poll,
  onConfirmed,
  pollIntervalMs = DEFAULT_INTERVAL_MS,
}: QrLoginPanelProps) {
  const [phase, setPhase] = useState<Phase>("idle");
  const [qrImage, setQrImage] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [qrcodeKey, setQrcodeKey] = useState<string | null>(null);
  const confirmedRef = useRef(onConfirmed);

  useEffect(() => {
    confirmedRef.current = onConfirmed;
  }, [onConfirmed]);

  useEffect(() => {
    if (!qrcodeKey) {
      return;
    }
    let cancelled = false;
    let timer: number | undefined;

    async function tick() {
      try {
        const result = await poll(qrcodeKey as string);
        if (cancelled) {
          return;
        }
        if (result.status === "confirmed") {
          setPhase("confirmed");
          setMessage("登录成功，正在刷新账号信息…");
          setQrcodeKey(null);
          await confirmedRef.current();
          return;
        }
        if (result.status === "expired") {
          setPhase("expired");
          setMessage("二维码已失效，请刷新后重试");
          setQrcodeKey(null);
          return;
        }
        setMessage(
          result.status === "scanned"
            ? "已扫码，请在手机上确认"
            : "请使用 B 站手机 App 扫码",
        );
        timer = window.setTimeout(() => {
          void tick();
        }, pollIntervalMs);
      } catch (cause) {
        if (cancelled) {
          return;
        }
        setPhase("error");
        setMessage(toAppError(cause).message);
        setQrcodeKey(null);
      }
    }

    void tick();
    return () => {
      cancelled = true;
      if (timer !== undefined) {
        window.clearTimeout(timer);
      }
    };
  }, [qrcodeKey, poll, pollIntervalMs]);

  async function begin() {
    setPhase("loading");
    setQrImage(null);
    setMessage(null);
    try {
      const session = await start();
      // 只取 data URL 交给 <img>：二维码内容来自上游，绝不作为 markup 注入。
      const dataUrl = await QRCode.toDataURL(session.url, {
        margin: 1,
        width: 180,
        errorCorrectionLevel: "M",
      });
      setQrImage(dataUrl);
      setPhase("ready");
      setMessage("请使用 B 站手机 App 扫码");
      setQrcodeKey(session.qrcodeKey);
    } catch (cause) {
      setPhase("error");
      setMessage(toAppError(cause).message);
    }
  }

  const loading = phase === "loading";
  const showCode = Boolean(qrImage) && (phase === "ready" || phase === "confirmed");
  const buttonLabel = loading
    ? "正在生成…"
    : phase === "ready" || phase === "confirmed"
      ? "重新生成二维码"
      : "扫码登录";

  return (
    <section className="auth-qr" aria-labelledby="auth-qr-heading">
      <div className="auth-qr__heading">
        <div>
          <h3 id="auth-qr-heading">扫码登录</h3>
          <p className="panel__hint">
            用手机 B 站 App 扫码，确认后自动写入账号
          </p>
        </div>
      </div>

      {showCode ? (
        <div className="auth-qr__code">
          <img src={qrImage as string} alt="B 站登录二维码" width={180} height={180} />
        </div>
      ) : null}

      {message ? (
        phase === "error" ? (
          <p className="field-error" role="alert">
            {message}
          </p>
        ) : (
          <p className={`auth-qr__state auth-qr__state--${phase}`} role="status">
            {message}
          </p>
        )
      ) : null}

      <div className="auth-qr__actions">
        {phase === "expired" ? (
          <button type="button" className="button button--ghost" onClick={() => void begin()}>
            刷新二维码
          </button>
        ) : (
          <button
            type="button"
            className="button"
            onClick={() => void begin()}
            disabled={loading}
          >
            {buttonLabel}
          </button>
        )}
      </div>
    </section>
  );
}
