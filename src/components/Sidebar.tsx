import type { AppView, LibraryVideo, Playlist } from "../types";
import { Library } from "./Library";

interface SidebarProps {
  view: AppView;
  favoriteCount: number;
  library: LibraryVideo[];
  libraryLoading: boolean;
  selectedVideoId: string | null;
  playlists: Playlist[];
  selectedPlaylistId: string | null;
  onView: (view: AppView) => void;
  onSelectVideo: (videoId: string) => void;
  onRefreshLibrary: () => void;
  onSelectPlaylist: (playlistId: string) => void;
  onNewPlaylist: () => void;
}

export function Sidebar({
  view,
  favoriteCount,
  library,
  libraryLoading,
  selectedVideoId,
  playlists,
  selectedPlaylistId,
  onView,
  onSelectVideo,
  onRefreshLibrary,
  onSelectPlaylist,
  onNewPlaylist,
}: SidebarProps) {
  return (
    <aside className="sidebar" aria-label="资料库">
      <nav className="sidebar-nav" aria-label="主导航">
        <button
          type="button"
          className={`sidebar-nav__item ${view === "library" ? "sidebar-nav__item--active" : ""}`}
          onClick={() => onView("library")}
          aria-current={view === "library" ? "page" : undefined}
        >
          <span>最近解析</span>
        </button>
        <button
          type="button"
          className={`sidebar-nav__item ${view === "favorites" ? "sidebar-nav__item--active" : ""}`}
          onClick={() => onView("favorites")}
          aria-current={view === "favorites" ? "page" : undefined}
        >
          <span>我的收藏</span>
          <span className="sidebar-nav__count">{favoriteCount}</span>
        </button>
        <button
          type="button"
          className={`sidebar-nav__item ${view === "playlists" ? "sidebar-nav__item--active" : ""}`}
          onClick={() => onView("playlists")}
          aria-current={view === "playlists" ? "page" : undefined}
        >
          <span>歌单</span>
          <span className="sidebar-nav__count">{playlists.length}</span>
        </button>
      </nav>

      {view === "library" ? (
        <Library
          videos={library}
          selectedId={selectedVideoId}
          loading={libraryLoading}
          onSelect={onSelectVideo}
          onRefresh={onRefreshLibrary}
        />
      ) : null}

      {view === "playlists" ? (
        <section
          className="sidebar-playlists"
          aria-labelledby="sidebar-playlists-heading"
        >
          <div className="sidebar-section-heading">
            <h2 id="sidebar-playlists-heading">我的歌单</h2>
            <button
              type="button"
              className="icon-button"
              aria-label="新建歌单"
              onClick={onNewPlaylist}
            >
              ＋
            </button>
          </div>
          {playlists.length === 0 ? (
            <div className="empty-small">
              <p>还没有歌单。</p>
              <p>在右侧创建一个歌单。</p>
            </div>
          ) : (
            <ul className="playlist-nav-list">
              {playlists.map((playlist) => {
                const selected = playlist.id === selectedPlaylistId;
                return (
                  <li key={playlist.id}>
                    <button
                      type="button"
                      className={`playlist-nav-item ${selected ? "playlist-nav-item--active" : ""}`}
                      onClick={() => onSelectPlaylist(playlist.id)}
                      aria-current={selected ? "true" : undefined}
                    >
                      <span className="playlist-nav-item__name">
                        {playlist.name}
                      </span>
                      <span className="playlist-nav-item__count">
                        {playlist.itemCount}
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </section>
      ) : null}
    </aside>
  );
}
