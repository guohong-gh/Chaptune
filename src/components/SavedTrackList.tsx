import type { SavedTrack } from "../types";
import { formatRange, strategyLabel } from "../lib/format";
import { displayTitle } from "../lib/tracks";

interface SavedTrackListProps {
  tracks: SavedTrack[];
  currentTrackId: string | null;
  playing: boolean;
  emptyText?: string;
  onPlay: (track: SavedTrack, queue: SavedTrack[]) => void;
  onToggleFavorite: (track: SavedTrack) => void;
  onAddToPlaylist: (track: SavedTrack) => void;
  onRename: (track: SavedTrack) => void;
  onMoveUp?: (track: SavedTrack) => void;
  onMoveDown?: (track: SavedTrack) => void;
  onRemove?: (track: SavedTrack) => void;
}

export function SavedTrackList({
  tracks,
  currentTrackId,
  playing,
  emptyText = "这里还没有音频分段。",
  onPlay,
  onToggleFavorite,
  onAddToPlaylist,
  onRename,
  onMoveUp,
  onMoveDown,
  onRemove,
}: SavedTrackListProps) {
  if (tracks.length === 0) {
    return (
      <div className="empty-small">
        <p>{emptyText}</p>
      </div>
    );
  }

  const playable = tracks.filter((track) => track.available);

  return (
    <ol className="track-list saved-track-list" aria-label="音频分段">
      {tracks.map((track, index) => {
        const active = track.trackId === currentTrackId;
        const title = displayTitle(track);
        const unavailable = !track.available;
        return (
          <li
            key={track.trackId}
            className={`track-row ${active ? "track-row--active" : ""} ${
              unavailable ? "track-row--unavailable" : ""
            }`}
          >
            <button
              type="button"
              className="track-row__play"
              onClick={() => onPlay(track, playable)}
              aria-label={`播放 ${title}`}
              disabled={unavailable}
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
                  {track.videoTitle} · P{track.pageNo} ·{" "}
                  {formatRange(track.startMs, track.endMs)}
                </span>
                {unavailable ? (
                  <span className="track-row__unavailable">
                    不可用，请重新解析原视频
                  </span>
                ) : null}
              </span>
              <span className="track-row__badge">
                {strategyLabel(track.strategy)}
              </span>
            </button>
            <div className="track-row__actions">
              <button
                type="button"
                className={`icon-button track-action ${track.favorited ? "track-action--on" : ""}`}
                aria-label={`${track.favorited ? "取消收藏" : "收藏"} ${title}`}
                aria-pressed={track.favorited}
                onClick={() => onToggleFavorite(track)}
                disabled={unavailable && !track.favorited}
              >
                {track.favorited ? "♥" : "♡"}
              </button>
              <button
                type="button"
                className="icon-button track-action"
                aria-label={`添加到歌单 ${title}`}
                onClick={() => onAddToPlaylist(track)}
                disabled={unavailable}
              >
                ＋
              </button>
              <button
                type="button"
                className="icon-button track-action"
                aria-label={`重命名 ${title}`}
                onClick={() => onRename(track)}
                disabled={unavailable}
              >
                ✎
              </button>
              {onMoveUp ? (
                <button
                  type="button"
                  className="icon-button track-action"
                  aria-label={`上移 ${title}`}
                  onClick={() => onMoveUp(track)}
                  disabled={index === 0}
                >
                  ↑
                </button>
              ) : null}
              {onMoveDown ? (
                <button
                  type="button"
                  className="icon-button track-action"
                  aria-label={`下移 ${title}`}
                  onClick={() => onMoveDown(track)}
                  disabled={index === tracks.length - 1}
                >
                  ↓
                </button>
              ) : null}
              {onRemove ? (
                <button
                  type="button"
                  className="icon-button track-action track-action--danger"
                  aria-label={`从歌单移除 ${title}`}
                  onClick={() => onRemove(track)}
                >
                  ×
                </button>
              ) : null}
            </div>
          </li>
        );
      })}
    </ol>
  );
}
