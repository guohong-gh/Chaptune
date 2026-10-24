import type { Track } from "../types";
import { formatRange, strategyLabel } from "../lib/format";

interface TrackListProps {
  tracks: Track[];
  currentTrackId: string | null;
  playing: boolean;
  onPlay: (track: Track) => void;
}

export function TrackList({
  tracks,
  currentTrackId,
  playing,
  onPlay,
}: TrackListProps) {
  if (tracks.length === 0) {
    return (
      <div className="empty-small">
        <p>这个视频没有可播放的音频分段。</p>
      </div>
    );
  }

  return (
    <ol className="track-list" aria-label="音频分段">
      {tracks.map((track, index) => {
        const active = track.id === currentTrackId;
        return (
          <li key={track.id}>
            <button
              type="button"
              className={`track-row ${active ? "track-row--active" : ""}`}
              onClick={() => onPlay(track)}
              aria-label={`播放 ${track.title}`}
            >
              <span className="track-row__index">
                {active && playing ? "♪" : String(index + 1).padStart(2, "0")}
              </span>
              <span className="track-row__main">
                <span className="track-row__title">{track.title}</span>
                <span className="track-row__meta">
                  P{track.pageNo} · {formatRange(track.startMs, track.endMs)}
                </span>
              </span>
              <span className="track-row__badge">
                {strategyLabel(track.strategy)}
              </span>
            </button>
          </li>
        );
      })}
    </ol>
  );
}
