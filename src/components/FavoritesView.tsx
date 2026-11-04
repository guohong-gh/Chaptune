import type { SavedTrack } from "../types";
import { SavedTrackList } from "./SavedTrackList";

interface FavoritesViewProps {
  favorites: SavedTrack[];
  currentTrackId: string | null;
  playing: boolean;
  onPlay: (track: SavedTrack, queue: SavedTrack[]) => void;
  onPlayAll: () => void;
  onToggleFavorite: (track: SavedTrack) => void;
  onAddToPlaylist: (track: SavedTrack) => void;
  onRename: (track: SavedTrack) => void;
}

export function FavoritesView({
  favorites,
  currentTrackId,
  playing,
  onPlay,
  onPlayAll,
  onToggleFavorite,
  onAddToPlaylist,
  onRename,
}: FavoritesViewProps) {
  const playableCount = favorites.filter((track) => track.available).length;
  return (
    <section className="library-view" aria-labelledby="favorites-heading">
      <div className="page-heading">
        <div>
          <p className="video-heading__eyebrow">我的音乐</p>
          <h2 id="favorites-heading">我的收藏</h2>
          <p className="video-heading__meta">
            {favorites.length} 个分段 · {playableCount} 个可播放
          </p>
        </div>
        <button
          type="button"
          className="primary-button"
          onClick={onPlayAll}
          disabled={playableCount === 0}
        >
          播放全部
        </button>
      </div>

      {favorites.length === 0 ? (
        <div className="empty-state empty-state--compact">
          <div className="empty-state__mark" aria-hidden="true">
            ♡
          </div>
          <h3>还没有收藏</h3>
          <p>在音频分段旁点一下心形，就能把这一章收进这里。</p>
        </div>
      ) : (
        <SavedTrackList
          tracks={favorites}
          currentTrackId={currentTrackId}
          playing={playing}
          emptyText="还没有收藏。"
          onPlay={onPlay}
          onToggleFavorite={onToggleFavorite}
          onAddToPlaylist={onAddToPlaylist}
          onRename={onRename}
        />
      )}
    </section>
  );
}
