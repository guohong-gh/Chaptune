import type { LibraryVideo } from "../types";
import { formatDate } from "../lib/format";

interface LibraryProps {
  videos: LibraryVideo[];
  selectedId: string | null;
  loading: boolean;
  onSelect: (videoId: string) => void;
  onRefresh: () => void;
}

export function Library({
  videos,
  selectedId,
  loading,
  onSelect,
  onRefresh,
}: LibraryProps) {
  return (
    <section className="library" aria-labelledby="library-heading">
      <div className="library__heading">
        <h2 id="library-heading">最近解析</h2>
        <button
          type="button"
          className="icon-button"
          aria-label="刷新最近解析"
          onClick={onRefresh}
          disabled={loading}
        >
          ↻
        </button>
      </div>
      {videos.length === 0 ? (
        <div className="empty-small">
          <p>还没有解析过视频。</p>
          <p>粘贴一个 B 站视频链接开始。</p>
        </div>
      ) : (
        <ul className="library-list">
          {videos.map((item) => {
            const selected = item.video.id === selectedId;
            return (
              <li key={item.video.id}>
                <button
                  type="button"
                  className={`library-item ${selected ? "library-item--active" : ""}`}
                  onClick={() => onSelect(item.video.id)}
                  aria-current={selected ? "true" : undefined}
                >
                  <span className="library-item__title">{item.video.title}</span>
                  <span className="library-item__meta">
                    {item.trackCount} 段
                    {formatDate(item.video.fetchedAtMs)
                      ? ` · ${formatDate(item.video.fetchedAtMs)}`
                      : ""}
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
