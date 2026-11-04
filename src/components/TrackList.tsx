import type { Track } from "../types";
import { formatRange, strategyLabel } from "../lib/format";
import { displayTitle } from "../lib/tracks";

interface TrackListProps {
  tracks: Track[];
  currentTrackId: string | null;
  playing: boolean;
  favoriteIds?: ReadonlySet<string>;
  onPlay: (track: Track) => void;
  onToggleFavorite?: (track: Track) => void;
  onAddToPlaylist?: (track: Track) => void;
  onRename?: (track: Track) => void;
}

export function TrackList({
  tracks,
  currentTrackId,
  playing,
  favoriteIds = new Set<string>(),
  onPlay,
  onToggleFavorite,
  onAddToPlaylist,
  onRename,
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
        const title = displayTitle(track);
        const favorite = favoriteIds.has(track.id);
        const hasActions = Boolean(
          onToggleFavorite || onAddToPlaylist || onRename,
        );
        return (
          <li
            key={track.id}
            className={`track-row ${active ? "track-row--active" : ""}`}
          >
            <button
              type="button"
              className="track-row__play"
              onClick={() => onPlay(track)}
              aria-label={`播放 ${title}`}
            >
              <span className="track-row__index">
                {active && playing ? "♪" : String(index + 1).padStart(2, "0")}
              </span>
              <span className="track-row__main">
                <span className="track-row__title">{title}</span>
                {track.customTitle ? (
                  <span className="track-row__original">原名：{track.title}</span>
                ) : null}
                <span className="track-row__meta">
                  {formatRange(track.startMs, track.endMs)}
                </span>
              </span>
              <span className="track-row__badge">
                {strategyLabel(track.strategy)}
              </span>
            </button>
            {hasActions ? (
              <div className="track-row__actions">
                {onToggleFavorite ? (
                  <button
                    type="button"
                    className={`icon-button track-action ${favorite ? "track-action--on" : ""}`}
                    aria-label={`${favorite ? "取消收藏" : "收藏"} ${title}`}
                    aria-pressed={favorite}
                    onClick={() => onToggleFavorite(track)}
                  >
                    {favorite ? "♥" : "♡"}
                  </button>
                ) : null}
                {onAddToPlaylist ? (
                  <button
                    type="button"
                    className="icon-button track-action"
                    aria-label={`添加到歌单 ${title}`}
                    onClick={() => onAddToPlaylist(track)}
                  >
                    ＋
                  </button>
                ) : null}
                {onRename ? (
                  <button
                    type="button"
                    className="icon-button track-action"
                    aria-label={`重命名 ${title}`}
                    onClick={() => onRename(track)}
                  >
                    ✎
                  </button>
                ) : null}
              </div>
            ) : null}
          </li>
        );
      })}
    </ol>
  );
}
