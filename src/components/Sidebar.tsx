import { useEffect, useState } from "react";

import type {
  AccountProfile,
  AppView,
  AuthStatus,
  LibraryVideo,
  Playlist,
} from "../types";
import { deriveAccountLoginState } from "../lib/account";
import { Library } from "./Library";

interface SidebarProps {
  view: AppView;
  auth: AuthStatus | null;
  profile: AccountProfile | null;
  favoriteCount: number;
  library: LibraryVideo[];
  libraryLoading: boolean;
  selectedVideoId: string | null;
  playlists: Playlist[];
  selectedPlaylistId: string | null;
  alwaysOnTop: boolean;
  showCovers: boolean;
  onView: (view: AppView) => void;
  onSelectVideo: (videoId: string) => void;
  onRefreshLibrary: () => void;
  onSelectPlaylist: (playlistId: string) => void;
  onNewPlaylist: () => void;
  onToggleAlwaysOnTop: (enabled: boolean) => void;
  onToggleCovers: (enabled: boolean) => void;
  onHideWindow: () => void;
}

const ACCOUNT_VIEWS: Array<{ view: AppView; label: string }> = [
  { view: "follow", label: "关注" },
  { view: "feed-favorites", label: "收藏夹" },
  { view: "later", label: "稍后再看" },
  { view: "history", label: "历史" },
];

export function Sidebar({
  view,
  auth,
  profile,
  favoriteCount,
  library,
  libraryLoading,
  selectedVideoId,
  playlists,
  selectedPlaylistId,
  alwaysOnTop,
  showCovers,
  onView,
  onSelectVideo,
  onRefreshLibrary,
  onSelectPlaylist,
  onNewPlaylist,
  onToggleAlwaysOnTop,
  onToggleCovers,
  onHideWindow,
}: SidebarProps) {
  const [avatarFailed, setAvatarFailed] = useState(false);
  const { stored, signedIn, loginFailed } = deriveAccountLoginState(
    auth,
    profile,
  );
  const faceUrl = signedIn ? (profile?.faceUrl ?? null) : null;
  const displayName = signedIn
    ? (profile?.nickname ?? "B 站账号")
    : loginFailed && stored
      ? "登录已失效"
      : stored
        ? "Cookie 已保存，待校验"
        : "未登录 B 站";

  useEffect(() => {
    setAvatarFailed(false);
  }, [faceUrl]);
  const avatarText =
    signedIn && profile?.nickname ? profile.nickname.slice(0, 1) : "聆";

  return (
    <aside className="sidebar" aria-label="资料库">
      <button
        type="button"
        className={`sidebar-account ${
          view === "account" ? "sidebar-account--active" : ""
        }`}
        onClick={() => onView("account")}
        aria-label="打开个人中心"
        aria-current={view === "account" ? "page" : undefined}
      >
        <span className="sidebar-account__avatar">
          {faceUrl && !avatarFailed ? (
            <img
              src={faceUrl}
              alt=""
              onError={() => setAvatarFailed(true)}
            />
          ) : (
            <span aria-hidden="true">{avatarText}</span>
          )}
        </span>
        <span className="sidebar-account__meta">
          <span className="sidebar-account__name">{displayName}</span>
          <span className="sidebar-account__state">
            {signedIn
              ? `UID ${profile?.mid ?? "-"}`
              : loginFailed && stored
                ? "导入新的 Cookie 重新登录"
                : stored
                  ? "Cookie 已保存，待校验"
                  : "导入 Cookie 后可读账号来源"}
          </span>
        </span>
        <span
          className={`status-dot ${signedIn ? "status-dot--on" : ""}`}
          aria-hidden="true"
        />
      </button>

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

        <p className="sidebar-nav__label">应用</p>
        <button
          type="button"
          className={`sidebar-nav__item ${view === "resources" ? "sidebar-nav__item--active" : ""}`}
          onClick={() => onView("resources")}
          aria-current={view === "resources" ? "page" : undefined}
        >
          <span>运行状态</span>
          <span className="sidebar-nav__badge">实时</span>
        </button>

        <p className="sidebar-nav__label">B 站账号</p>
        <div className="sidebar-nav__grid">
          {ACCOUNT_VIEWS.map((entry) => (
            <button
              key={entry.view}
              type="button"
              className={`sidebar-nav__item ${view === entry.view ? "sidebar-nav__item--active" : ""}`}
              onClick={() => onView(entry.view)}
              aria-current={view === entry.view ? "page" : undefined}
            >
              <span>{entry.label}</span>
            </button>
          ))}
        </div>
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

      <section className="sidebar-footer" aria-label="窗口设置">
        <p className="sidebar-footer__label">窗口</p>
        <label className="switch-row">
          <input
            type="checkbox"
            checked={alwaysOnTop}
            onChange={(event) => onToggleAlwaysOnTop(event.target.checked)}
          />
          <span>副屏常驻置顶</span>
        </label>
        <label className="switch-row">
          <input
            type="checkbox"
            checked={showCovers}
            onChange={(event) => onToggleCovers(event.target.checked)}
          />
          <span>列表封面（省资源可关）</span>
        </label>
        <button
          type="button"
          className="button button--ghost button--small"
          onClick={onHideWindow}
        >
          收进托盘
        </button>
      </section>
    </aside>
  );
}
