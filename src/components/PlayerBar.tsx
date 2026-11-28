import { useEffect, useRef, useState, type CSSProperties } from "react";

import type { Track } from "../types";
import { formatDuration } from "../lib/format";
import { PLAYBACK_RATES, type PlaybackRate } from "../lib/playback";
import { displayTitle } from "../lib/tracks";

interface PlayerBarProps {
  track: Track | null;
  playing: boolean;
  loading: boolean;
  positionMs: number;
  durationMs: number;
  volume: number;
  autoNext: boolean;
  rate: PlaybackRate;
  buffering?: boolean;
  hasPrevious: boolean;
  hasNext: boolean;
  onToggle: () => void;
  onStop: () => void;
  onSeek: (positionMs: number) => void;
  onVolume: (volume: number) => void;
  onAutoNext: (enabled: boolean) => void;
  onRate: (rate: PlaybackRate) => void;
  onPrevious: () => void;
  onNext: () => void;
}

function PlayIcon({ playing }: { playing: boolean }) {
  return playing ? (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <rect x="6" y="5" width="4" height="14" rx="1" />
      <rect x="14" y="5" width="4" height="14" rx="1" />
    </svg>
  ) : (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path d="M8 5.5v13a1 1 0 0 0 1.5.9l10-6.5a1 1 0 0 0 0-1.8l-10-6.5A1 1 0 0 0 8 5.5Z" />
    </svg>
  );
}

export function PlayerBar({
  track,
  playing,
  loading,
  positionMs,
  durationMs,
  volume,
  autoNext,
  rate,
  buffering = false,
  hasPrevious,
  hasNext,
  onToggle,
  onStop,
  onSeek,
  onVolume,
  onAutoNext,
  onRate,
  onPrevious,
  onNext,
}: PlayerBarProps) {
  const [rateOpen, setRateOpen] = useState(false);
  const rateRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!rateOpen) {
      return;
    }
    function handlePointerDown(event: PointerEvent) {
      if (rateRef.current && !rateRef.current.contains(event.target as Node)) {
        setRateOpen(false);
      }
    }
    document.addEventListener("pointerdown", handlePointerDown);
    return () => document.removeEventListener("pointerdown", handlePointerDown);
  }, [rateOpen]);

  const max = Math.max(durationMs, 1);
  const progressPercent =
    durationMs > 0 ? (Math.min(positionMs, durationMs) / durationMs) * 100 : 0;
  const timelineStyle = { "--fill": `${progressPercent}%` } as CSSProperties;
  const volumeStyle = { "--fill": `${Math.round(volume * 100)}%` } as CSSProperties;
  const title = track ? displayTitle(track) : "选择一段音频开始";
  const originalTitle = track?.customTitle ? track.title : null;
  return (
    <footer className="player" aria-label="播放器">
      <div className="player__track">
        <span
          className={`player__eyebrow${buffering ? " player__eyebrow--buffering" : ""}`}
          aria-live="polite"
        >
          {buffering ? "缓冲中…" : "正在播放"}
        </span>
        <strong className="player__title" title={title}>
          {title}
        </strong>
        {track ? (
          <span className="player__sub" title={originalTitle ?? undefined}>
            P{track.pageNo} · {formatDuration(track.endMs - track.startMs)}
            {originalTitle ? ` · 原名：${originalTitle}` : ""}
          </span>
        ) : null}
      </div>

      <div className="player__center">
        <div className="player__controls">
          <button
            type="button"
            className="icon-button"
            aria-label="上一段"
            onClick={onPrevious}
            disabled={!hasPrevious}
          >
            ⏮
          </button>
          <button
            type="button"
            className="play-button"
            aria-label={playing ? "暂停" : "播放"}
            onClick={onToggle}
            disabled={!track || loading}
          >
            {loading ? <span className="spinner" /> : <PlayIcon playing={playing} />}
          </button>
          <button
            type="button"
            className="icon-button"
            aria-label="下一段"
            onClick={onNext}
            disabled={!hasNext}
          >
            ⏭
          </button>
          <button
            type="button"
            className="icon-button"
            aria-label="停止播放"
            onClick={onStop}
            disabled={!track}
          >
            ■
          </button>
        </div>
        <div className="player__timeline">
          <span className="player__time">{formatDuration(positionMs)}</span>
          <input
            className="range"
            type="range"
            min={0}
            max={max}
            step={250}
            value={Math.min(positionMs, max)}
            onChange={(event) => onSeek(Number(event.target.value))}
            disabled={!track || loading}
            aria-label="播放进度"
            style={timelineStyle}
          />
          <span className="player__time">{formatDuration(durationMs)}</span>
        </div>
      </div>

      <div className="player__side">
        <div className="rate-control" ref={rateRef}>
          <button
            type="button"
            className="button button--ghost button--small rate-control__trigger"
            aria-haspopup="listbox"
            aria-expanded={rateOpen}
            aria-label="播放倍速"
            onClick={() => setRateOpen((open) => !open)}
          >
            {rate}×
          </button>
          {rateOpen ? (
            <ul className="rate-menu" role="listbox" aria-label="播放倍速档位">
              {PLAYBACK_RATES.map((option) => (
                <li key={option}>
                  <button
                    type="button"
                    role="option"
                    aria-selected={option === rate}
                    className={`rate-menu__item ${
                      option === rate ? "rate-menu__item--active" : ""
                    }`}
                    onClick={() => {
                      onRate(option);
                      setRateOpen(false);
                    }}
                  >
                    {option}×
                  </button>
                </li>
              ))}
            </ul>
          ) : null}
        </div>
        <label className="volume-control">
          <span aria-hidden="true">音量</span>
          <input
            className="range range--volume"
            type="range"
            min={0}
            max={1}
            step={0.05}
            value={volume}
            onChange={(event) => onVolume(Number(event.target.value))}
            aria-label="音量"
            style={volumeStyle}
          />
        </label>
        <label className="toggle">
          <input
            type="checkbox"
            checked={autoNext}
            onChange={(event) => onAutoNext(event.target.checked)}
          />
          <span>自动下一段</span>
        </label>
      </div>
    </footer>
  );
}
