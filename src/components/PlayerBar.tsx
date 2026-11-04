import type { Track } from "../types";
import { formatDuration } from "../lib/format";
import { displayTitle } from "../lib/tracks";

interface PlayerBarProps {
  track: Track | null;
  playing: boolean;
  loading: boolean;
  positionMs: number;
  durationMs: number;
  volume: number;
  autoNext: boolean;
  hasPrevious: boolean;
  hasNext: boolean;
  onToggle: () => void;
  onStop: () => void;
  onSeek: (positionMs: number) => void;
  onVolume: (volume: number) => void;
  onAutoNext: (enabled: boolean) => void;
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
  hasPrevious,
  hasNext,
  onToggle,
  onStop,
  onSeek,
  onVolume,
  onAutoNext,
  onPrevious,
  onNext,
}: PlayerBarProps) {
  const max = Math.max(durationMs, 1);
  const title = track ? displayTitle(track) : "选择一段音频开始";
  const originalTitle = track?.customTitle ? track.title : null;
  return (
    <footer className="player" aria-label="播放器">
      <div className="player__track">
        <span className="player__eyebrow">正在播放</span>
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
          />
          <span className="player__time">{formatDuration(durationMs)}</span>
        </div>
      </div>

      <div className="player__side">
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
