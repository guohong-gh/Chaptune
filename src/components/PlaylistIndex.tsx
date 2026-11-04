import { useState, type FormEvent } from "react";

import type { Playlist } from "../types";

interface PlaylistIndexProps {
  playlists: Playlist[];
  busy: boolean;
  onCreate: (name: string) => Promise<void>;
  onOpen: (playlistId: string) => void;
}

export function PlaylistIndex({
  playlists,
  busy,
  onCreate,
  onOpen,
}: PlaylistIndexProps) {
  const [name, setName] = useState("");
  const [localError, setLocalError] = useState<string | null>(null);

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    const trimmed = name.trim();
    if (!trimmed) {
      setLocalError("请先给歌单起个名字");
      return;
    }
    setLocalError(null);
    await onCreate(trimmed);
    setName("");
  }

  return (
    <section className="library-view" aria-labelledby="playlists-heading">
      <div className="page-heading">
        <div>
          <p className="video-heading__eyebrow">我的音乐</p>
          <h2 id="playlists-heading">歌单</h2>
          <p className="video-heading__meta">
            把不同视频里的章节收进同一个歌单，按顺序连着听。
          </p>
        </div>
      </div>

      <form className="create-playlist-form" onSubmit={handleSubmit}>
        <label className="sr-only" htmlFor="playlist-name">
          新歌单名称
        </label>
        <input
          id="playlist-name"
          className="text-input"
          value={name}
          onChange={(event) => setName(event.target.value)}
          placeholder="新歌单名称"
          maxLength={80}
        />
        <button type="submit" className="primary-button" disabled={busy}>
          创建歌单
        </button>
        {localError ? <span className="form-error">{localError}</span> : null}
      </form>

      {playlists.length === 0 ? (
        <div className="empty-state empty-state--compact">
          <div className="empty-state__mark" aria-hidden="true">
            ♪
          </div>
          <h3>还没有歌单</h3>
          <p>创建一个歌单，再把喜欢的章节加进去。</p>
        </div>
      ) : (
        <ul className="playlist-grid" aria-label="歌单列表">
          {playlists.map((playlist) => (
            <li key={playlist.id}>
              <button
                type="button"
                className="playlist-card"
                onClick={() => onOpen(playlist.id)}
                aria-label={`打开歌单 ${playlist.name}`}
              >
                <span className="playlist-card__mark" aria-hidden="true">
                  ♪
                </span>
                <span className="playlist-card__name">{playlist.name}</span>
                <span className="playlist-card__meta">
                  {playlist.itemCount} 个分段
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
