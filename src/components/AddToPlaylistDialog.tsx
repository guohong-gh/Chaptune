import { useRef, useState, type FormEvent } from "react";

import { useFocusTrap } from "../lib/useFocusTrap";
import type { Playlist } from "../types";

interface AddToPlaylistDialogProps {
  trackTitle: string;
  playlists: Playlist[];
  busy: boolean;
  onAdd: (playlistId: string) => Promise<void>;
  onCreate: (name: string) => Promise<void>;
  onClose: () => void;
}

export function AddToPlaylistDialog({
  trackTitle,
  playlists,
  busy,
  onAdd,
  onCreate,
  onClose,
}: AddToPlaylistDialogProps) {
  const [name, setName] = useState("");
  const [localError, setLocalError] = useState<string | null>(null);
  const dialogRef = useRef<HTMLDivElement>(null);
  useFocusTrap(dialogRef, onClose);

  async function handleCreate(event: FormEvent) {
    event.preventDefault();
    const trimmed = name.trim();
    if (!trimmed) {
      setLocalError("请先给新歌单起个名字");
      return;
    }
    setLocalError(null);
    await onCreate(trimmed);
    setName("");
  }

  return (
    <div className="modal-backdrop" role="presentation">
      <div
        ref={dialogRef}
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="add-playlist-title"
        tabIndex={-1}
      >
        <div className="modal__heading">
          <div>
            <h2 id="add-playlist-title">添加到歌单</h2>
            <p className="modal__subtitle">{trackTitle}</p>
          </div>
          <button
            type="button"
            className="icon-button"
            aria-label="关闭"
            onClick={onClose}
            disabled={busy}
          >
            ×
          </button>
        </div>

        {playlists.length === 0 ? (
          <p className="field-hint">还没有歌单，先创建一个。</p>
        ) : (
          <ul className="modal-playlist-list" aria-label="选择歌单">
            {playlists.map((playlist) => (
              <li key={playlist.id}>
                <button
                  type="button"
                  className="modal-playlist-item"
                  onClick={() => void onAdd(playlist.id)}
                  disabled={busy}
                  aria-label={`加入歌单 ${playlist.name}`}
                >
                  <span>{playlist.name}</span>
                  <span>{playlist.itemCount} 段</span>
                </button>
              </li>
            ))}
          </ul>
        )}

        <form className="modal-create-form" onSubmit={handleCreate}>
          <label className="field-label" htmlFor="new-playlist-name">
            新建歌单并加入
          </label>
          <div className="modal-create-form__row">
            <input
              id="new-playlist-name"
              className="text-input"
              value={name}
              onChange={(event) => setName(event.target.value)}
              placeholder="歌单名称"
              maxLength={80}
              disabled={busy}
            />
            <button type="submit" className="primary-button" disabled={busy}>
              创建并加入
            </button>
          </div>
          {localError ? <p className="form-error">{localError}</p> : null}
        </form>
      </div>
    </div>
  );
}
