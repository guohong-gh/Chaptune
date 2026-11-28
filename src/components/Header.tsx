import type { FormEvent } from "react";

import logoUrl from "../assets/logo.png";
import type { RuntimeConfig } from "../types";

interface HeaderProps {
  input: string;
  busy: boolean;
  runtime: RuntimeConfig | null;
  onInput: (value: string) => void;
  onParse: () => void;
}

export function Header({ input, busy, runtime, onInput, onParse }: HeaderProps) {
  function handleSubmit(event: FormEvent) {
    event.preventDefault();
    onParse();
  }

  return (
    <header className="app-header">
      <div className="brand">
        <div className="brand__mark" aria-hidden="true">
          <img src={logoUrl} alt="" />
        </div>
        <div>
          <h1>聆章</h1>
          <p>只听想听的那一章</p>
        </div>
      </div>

      <form className="url-form" onSubmit={handleSubmit}>
        <label className="sr-only" htmlFor="video-url">
          B 站视频链接
        </label>
        <input
          id="video-url"
          className="text-input"
          type="text"
          value={input}
          onChange={(event) => onInput(event.target.value)}
          placeholder="粘贴 B 站视频链接，例如 https://www.bilibili.com/video/BV..."
          autoComplete="off"
          spellCheck={false}
          disabled={busy}
        />
        <button type="submit" className="button button--accent" disabled={busy}>
          {busy ? "解析中…" : "解析"}
        </button>
      </form>

      <div className="runtime-badge" title={runtime?.proxyBaseUrl ?? "本地播放服务"}>
        <span
          className={`status-dot ${
            runtime?.proxyAvailable ? "status-dot--on" : "status-dot--off"
          }`}
        />
        <span>
          {runtime
            ? runtime.proxyAvailable
              ? "本地播放服务就绪"
              : "本地播放服务不可用"
            : "连接中…"}
        </span>
      </div>
    </header>
  );
}
