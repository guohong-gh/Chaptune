import type { PlaylistDetail, SavedTrack } from "../types";
import { SavedTrackList } from "./SavedTrackList";

interface PlaylistViewProps {
  detail: PlaylistDetail;
  currentTrackId: string | null;
  playing: boolean;
  onBack: () => void;
  onPlayAll: () => void;
  onPlay: (track: SavedTrack, queue: SavedTrack[]) => void;
  onToggleFavorite: (track: SavedTrack) => void;
  onAddToPlaylist: (track: SavedTrack) => void;
  onRenameTrack: (track: SavedTrack) => void;
  onRenamePlaylist: () => void;
  onDeletePlaylist: () => void;
  onMoveUp: (track: SavedTrack) => void;
  onMoveDown: (track: SavedTrack) => void;
  onRemove: (track: SavedTrack) => void;
}

export function PlaylistView({
  detail,
  currentTrackId,
  playing,
  onBack,
  onPlayAll,
  onPlay,
  onToggleFavorite,
  onAddToPlaylist,
  onRenameTrack,
  onRenamePlaylist,
  onDeletePlaylist,
  onMoveUp,
  onMoveDown,
  onRemove,
}: PlaylistViewProps) {
  const playableCount = detail.items.filter(
    (item) => item.track.available,
  ).length;
  return (
    <section className="library-view" aria-labelledby="playlist-heading">
      <button type="button" className="back-button" onClick={onBack}>
        ← 返回歌单
      </button>

      <div className="page-heading">
        <div>
          <p className="video-heading__eyebrow">我的歌单</p>
          <h2 id="playlist-heading">{detail.playlist.name}</h2>
          <p className="video-heading__meta">
            {detail.items.length} 个分段 · {playableCount} 个可播放
          </p>
        </div>
        <div className="page-heading__actions">
          <button
            type="button"
            className="primary-button"
            onClick={onPlayAll}
            disabled={playableCount === 0}
          >
            播放全部
          </button>
          <button
            type="button"
            className="secondary-button"
            onClick={onRenamePlaylist}
          >
            重命名
          </button>
          <button
            type="button"
            className="secondary-button secondary-button--danger"
            onClick={onDeletePlaylist}
          >
            删除歌单
          </button>
        </div>
      </div>

      <SavedTrackList
        tracks={detail.items.map((item) => item.track)}
        currentTrackId={currentTrackId}
        playing={playing}
        emptyText="这个歌单还是空的。去最近解析或收藏里添加章节。"
        onPlay={onPlay}
        onToggleFavorite={onToggleFavorite}
        onAddToPlaylist={onAddToPlaylist}
        onRename={onRenameTrack}
        onMoveUp={onMoveUp}
        onMoveDown={onMoveDown}
        onRemove={onRemove}
      />
    </section>
  );
}
