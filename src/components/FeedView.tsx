import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { commands, toAppError } from "../lib/api";
import type {
  AppError,
  FavoriteFolder,
  FeedPage,
  FeedPlayMeta,
  FollowingUser,
  PlaybackResume,
  WatchRecord,
} from "../types";

export type FeedMode = "follow" | "favorites" | "later" | "history";

export interface FeedViewProps {
  mode: FeedMode;
  authStored: boolean;
  signedIn: boolean;
  loginFailed: boolean;
  showCovers: boolean;
  onPlay: (
    sourceVideoId: string,
    resume?: PlaybackResume,
    meta?: FeedPlayMeta,
  ) => void;
  onError: (error: AppError) => void;
}

const COPY: Record<FeedMode, { eyebrow: string; title: string; hint: string }> = {
  follow: {
    eyebrow: "来源 · 关注",
    title: "关注的 UP",
    hint: "点一个 UP，读他最近一页投稿；再点任意一条直接开听。",
  },
  favorites: {
    eyebrow: "来源 · 收藏",
    title: "收藏夹",
    hint: "选一个收藏夹，挑一条来听。列表只读一页，翻页手动点。",
  },
  later: {
    eyebrow: "来源 · 稍后再看",
    title: "稍后再看",
    hint: "攒着没看的，现在听。",
  },
  history: {
    eyebrow: "来源 · 历史",
    title: "历史",
    hint: "网页端和软件内听过的会合并到这里，点一条从上次的位置接着听。",
  },
};

function durationText(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) {
    return "时长未知";
  }
  const total = Math.floor(ms / 1000);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  const pad = (value: number) => String(value).padStart(2, "0");
  return hours > 0
    ? `${hours}:${pad(minutes)}:${pad(seconds)}`
    : `${minutes}:${pad(seconds)}`;
}

/** 160 宽 webp 缩略图：只下载列表可见区所需的分辨率。 */
function thumb(url: string): string {
  return url.includes("@") ? url : `${url}@160w_100h_1c.webp`;
}

/** UP 头像按 40px 圆形展示，取 80px 方形缩略（2x）。 */
function avatarThumb(url: string): string {
  return url.includes("@") ? url : `${url}@80w_80h_1c.webp`;
}

/** 同一视频只看最近一次观看的哪一分P。 */
function collapseByBvid(records: WatchRecord[]): WatchRecord[] {
  const latest = new Map<string, WatchRecord>();
  for (const record of records) {
    const current = latest.get(record.bvid);
    if (!current || record.viewedAtMs > current.viewedAtMs) {
      latest.set(record.bvid, record);
    }
  }
  return [...latest.values()].sort((a, b) => b.viewedAtMs - a.viewedAtMs);
}

function latestRecordFor(
  bvid: string,
  records: WatchRecord[] | null,
): WatchRecord | undefined {
  if (!records) {
    return undefined;
  }
  let latest: WatchRecord | undefined;
  for (const record of records) {
    if (record.bvid !== bvid) {
      continue;
    }
    if (!latest || record.viewedAtMs > latest.viewedAtMs) {
      latest = record;
    }
  }
  return latest;
}

/** 历史按「今天 / 昨天 / 更早」分组，和网页端历史页一个读法。 */
function groupLabel(ms: number, now = Date.now()): string {
  const day = new Date(ms);
  const today = new Date(now);
  const startOfToday = new Date(
    today.getFullYear(),
    today.getMonth(),
    today.getDate(),
  ).getTime();
  if (day.getTime() >= startOfToday) {
    return "今天";
  }
  if (day.getTime() >= startOfToday - 24 * 60 * 60 * 1000) {
    return "昨天";
  }
  return "更早";
}

function groupedRecords(
  records: WatchRecord[],
): { label: string; items: WatchRecord[] }[] {
  const groups: { label: string; items: WatchRecord[] }[] = [];
  for (const record of collapseByBvid(records)) {
    const label = groupLabel(record.viewedAtMs);
    const group = groups.find((item) => item.label === label);
    if (group) {
      group.items.push(record);
    } else {
      groups.push({ label, items: [record] });
    }
  }
  return groups;
}

function progressPercent(positionMs: number, durationMs: number): number {
  if (durationMs <= 0) {
    return 0;
  }
  return Math.max(0, Math.min(100, (positionMs / durationMs) * 100));
}

function progressText(record: WatchRecord): string {
  if (record.positionMs <= 0) {
    return "看过了";
  }
  if (record.durationMs > 0) {
    return `看到 ${durationText(record.positionMs)} / 共 ${durationText(record.durationMs)}`;
  }
  return `看到 ${durationText(record.positionMs)}`;
}

function sourceText(record: WatchRecord): string {
  return record.source === "app" ? "软件内" : "网页端";
}

export function FeedView({
  mode,
  authStored,
  signedIn,
  loginFailed,
  showCovers,
  onPlay,
  onError,
}: FeedViewProps) {
  const [loading, setLoading] = useState(false);
  const [folders, setFolders] = useState<FavoriteFolder[] | null>(null);
  const [selectedFolder, setSelectedFolder] = useState<FavoriteFolder | null>(
    null,
  );
  const [users, setUsers] = useState<FollowingUser[] | null>(null);
  const [selectedUser, setSelectedUser] = useState<FollowingUser | null>(null);
  const [feed, setFeed] = useState<FeedPage | null>(null);
  const [feedPage, setFeedPage] = useState(1);
  const [feedHasMore, setFeedHasMore] = useState(false);
  const [usersPage, setUsersPage] = useState(1);
  const [usersHasMore, setUsersHasMore] = useState(false);
  const [records, setRecords] = useState<WatchRecord[] | null>(null);
  const [upRecords, setUpRecords] = useState<WatchRecord[] | null>(null);
  const [spaceTab, setSpaceTab] = useState<"videos" | "watched">("videos");
  const [syncNote, setSyncNote] = useState<string | null>(null);

  const onErrorRef = useRef(onError);
  onErrorRef.current = onError;
  const feedRequestRef = useRef(0);

  const reset = useCallback(() => {
    feedRequestRef.current += 1;
    setLoading(false);
    setFolders(null);
    setSelectedFolder(null);
    setUsers(null);
    setSelectedUser(null);
    setFeed(null);
    setFeedPage(1);
    setFeedHasMore(false);
    setUsersPage(1);
    setUsersHasMore(false);
    setRecords(null);
    setUpRecords(null);
    setSpaceTab("videos");
    setSyncNote(null);
  }, []);

  const loadLocalRecords = useCallback(async (): Promise<WatchRecord[]> => {
    try {
      return await commands.listWatchRecords(200);
    } catch {
      return [];
    }
  }, []);

  const loadRoot = useCallback(async () => {
    const requestId = ++feedRequestRef.current;
    const isCurrent = () => requestId === feedRequestRef.current;
    setLoading(true);
    try {
      if (mode === "follow") {
        const data = await commands.feedFollowings(1);
        if (!isCurrent()) {
          return;
        }
        setUsers(data.users);
        setUsersHasMore(data.hasMore);
        setUsersPage(1);
        const local = await loadLocalRecords();
        if (!isCurrent()) {
          return;
        }
        setRecords(local);
      } else if (mode === "favorites") {
        const loadedFolders = await commands.feedFavoriteFolders();
        if (!isCurrent()) {
          return;
        }
        setFolders(loadedFolders);
        const local = await loadLocalRecords();
        if (!isCurrent()) {
          return;
        }
        setRecords(local);
      } else if (mode === "later") {
        const data = await commands.feedWatchLater();
        if (!isCurrent()) {
          return;
        }
        setFeed(data);
        setFeedHasMore(data.hasMore);
        const local = await loadLocalRecords();
        if (!isCurrent()) {
          return;
        }
        setRecords(local);
      } else {
        // 历史页以本地合并记录为准：网页端历史同步进来，软件内播放补进来。
        const local = await loadLocalRecords();
        if (!isCurrent()) {
          return;
        }
        setRecords(local);
        setSyncNote(null);
        if (signedIn) {
          try {
            const sync = await commands.syncWatchHistory(10, false);
            if (!isCurrent()) {
              return;
            }
            setRecords(sync.records);
            setSyncNote(sync.synced ? null : "1 小时内已同步过，显示缓存");
          } catch {
            if (!isCurrent()) {
              return;
            }
            setSyncNote("网页端历史同步失败，先显示本地记录");
          }
        }
      }
    } catch (cause) {
      if (isCurrent()) {
        onErrorRef.current(toAppError(cause));
      }
    } finally {
      if (isCurrent()) {
        setLoading(false);
      }
    }
  }, [signedIn, loadLocalRecords, mode]);

  useEffect(() => {
    reset();
    if (signedIn || mode === "history") {
      void loadRoot();
    }
  }, [signedIn, loadRoot, reset, mode]);

  // 组件卸载或切标签时让所有在途请求失效，避免它们再写状态或弹全局错误。
  useEffect(() => {
    return () => {
      feedRequestRef.current += 1;
    };
  }, []);

  async function forceSyncHistory() {
    const requestId = ++feedRequestRef.current;
    const isCurrent = () => requestId === feedRequestRef.current;
    if (!signedIn) {
      const local = await loadLocalRecords();
      if (isCurrent()) {
        setRecords(local);
      }
      return;
    }
    setLoading(true);
    setSyncNote(null);
    try {
      const sync = await commands.syncWatchHistory(10, true);
      if (!isCurrent()) {
        return;
      }
      setRecords(sync.records);
      setSyncNote(sync.synced ? null : "已是最新，显示缓存");
    } catch (cause) {
      if (isCurrent()) {
        setSyncNote("网页端历史同步失败，先显示本地记录");
        onErrorRef.current(toAppError(cause));
      }
    } finally {
      if (isCurrent()) {
        setLoading(false);
      }
    }
  }

  async function openUser(
    user: FollowingUser,
    initialTab: "videos" | "watched" = "videos",
  ) {
    const requestId = ++feedRequestRef.current;
    setSelectedUser(user);
    setSpaceTab(initialTab);
    setFeed(null);
    setUpRecords(null);
    setFeedPage(1);
    setFeedHasMore(false);
    setLoading(true);
    try {
      if (initialTab === "watched") {
        const watch = await commands.listWatchRecordsByMid(user.mid, 200);
        if (requestId !== feedRequestRef.current) {
          return;
        }
        setUpRecords(watch);
        return;
      }
      const [space, watch] = await Promise.allSettled([
        commands.feedSpaceVideos(user.mid, 1),
        commands.listWatchRecordsByMid(user.mid, 200),
      ]);
      if (requestId !== feedRequestRef.current) {
        return;
      }
      setUpRecords(watch.status === "fulfilled" ? watch.value : []);
      if (space.status === "rejected") {
        onErrorRef.current(toAppError(space.reason));
        setFeed({ items: [], hasMore: false, cursor: null });
        return;
      }
      setFeed(space.value);
      setFeedHasMore(space.value.hasMore);
    } catch (cause) {
      if (requestId === feedRequestRef.current) {
        onErrorRef.current(toAppError(cause));
        if (initialTab === "videos") {
          setFeed({ items: [], hasMore: false, cursor: null });
        }
      }
    } finally {
      if (requestId === feedRequestRef.current) {
        setLoading(false);
      }
    }
  }

  async function openFolder(folder: FavoriteFolder) {
    const requestId = ++feedRequestRef.current;
    setSelectedFolder(folder);
    setFeed(null);
    setFeedPage(1);
    setFeedHasMore(false);
    setLoading(true);
    try {
      const data = await commands.feedFavoriteItems(folder.mediaId, 1);
      if (requestId !== feedRequestRef.current) {
        return;
      }
      setFeed(data);
      setFeedHasMore(data.hasMore);
    } catch (cause) {
      if (requestId === feedRequestRef.current) {
        onErrorRef.current(toAppError(cause));
        setFeed({ items: [], hasMore: false, cursor: null });
      }
    } finally {
      if (requestId === feedRequestRef.current) {
        setLoading(false);
      }
    }
  }

  async function loadMoreFeed() {
    if (!feed) {
      return;
    }
    const requestId = feedRequestRef.current;
    const feedSnapshot = feed;
    const page = feedPage + 1;
    setLoading(true);
    try {
      let next: FeedPage | null = null;
      if (selectedUser) {
        next = await commands.feedSpaceVideos(selectedUser.mid, page);
      } else if (mode === "favorites" && selectedFolder) {
        next = await commands.feedFavoriteItems(selectedFolder.mediaId, page);
      }
      if (!next || requestId !== feedRequestRef.current) {
        return;
      }
      setFeed({
        items: [...feedSnapshot.items, ...next.items],
        hasMore: next.hasMore,
        cursor: next.cursor,
      });
      setFeedHasMore(next.hasMore);
      setFeedPage(page);
    } catch (cause) {
      if (requestId === feedRequestRef.current) {
        onErrorRef.current(toAppError(cause));
      }
    } finally {
      if (requestId === feedRequestRef.current) {
        setLoading(false);
      }
    }
  }

  async function loadMoreUsers() {
    const requestId = ++feedRequestRef.current;
    const nextPage = usersPage + 1;
    setLoading(true);
    try {
      const data = await commands.feedFollowings(nextPage);
      if (requestId !== feedRequestRef.current) {
        return;
      }
      setUsers([...(users ?? []), ...data.users]);
      setUsersHasMore(data.hasMore);
      setUsersPage(nextPage);
    } catch (cause) {
      if (requestId === feedRequestRef.current) {
        onErrorRef.current(toAppError(cause));
      }
    } finally {
      if (requestId === feedRequestRef.current) {
        setLoading(false);
      }
    }
  }

  function goBack() {
    feedRequestRef.current += 1;
    setLoading(false);
    if (selectedUser) {
      setSelectedUser(null);
      setFeed(null);
      setUpRecords(null);
      return;
    }
    if (selectedFolder) {
      setSelectedFolder(null);
      setFeed(null);
    }
  }

  const watchedUsers = useMemo(() => {
    const counts = new Map<number, number>();
    for (const record of collapseByBvid(records ?? [])) {
      if (record.authorMid !== null) {
        counts.set(record.authorMid, (counts.get(record.authorMid) ?? 0) + 1);
      }
    }
    return counts;
  }, [records]);

  const upWatched = useMemo(
    () => collapseByBvid(upRecords ?? []),
    [upRecords],
  );

  const historyGroups = useMemo(
    () => groupedRecords(records ?? []),
    [records],
  );

  const historyUps = useMemo(() => {
    const grouped = new Map<number, { mid: number; name: string; count: number }>();
    for (const record of collapseByBvid(records ?? [])) {
      if (record.authorMid === null || record.authorMid <= 0) {
        continue;
      }
      const item = grouped.get(record.authorMid) ?? {
        mid: record.authorMid,
        name: record.author || `UID ${record.authorMid}`,
        count: 0,
      };
      item.count += 1;
      grouped.set(record.authorMid, item);
    }
    return [...grouped.values()].sort((a, b) => b.count - a.count);
  }, [records]);

  function openAuthor(mid: number, name: string) {
    // 未登录时没有权限读投稿列表，直接打开本地「我听过的」，不要先请求再失败。
    openUser(
      { mid, name, faceUrl: null },
      signedIn ? "videos" : "watched",
    );
  }

  const copy = COPY[mode];
  const loginInvalid = authStored && loginFailed;
  const loginPending = authStored && !signedIn && !loginFailed;
  const inSecondLevel = Boolean(selectedUser || selectedFolder);
  const hasContent = selectedUser
    ? spaceTab === "watched"
      ? upRecords !== null
      : feed !== null
    : mode === "follow"
      ? users !== null
      : mode === "favorites"
        ? selectedFolder
          ? feed !== null
          : folders !== null
        : mode === "history"
          ? records !== null
          : feed !== null;

  const headingMeta = selectedUser
    ? upWatched.length > 0
      ? `听过 ${upWatched.length} 个 · 最近 ${groupLabel(upWatched[0].viewedAtMs)}`
      : "最近投稿"
    : selectedFolder
      ? `${selectedFolder.title} · ${selectedFolder.mediaCount} 条`
      : mode === "history"
        ? `${collapseByBvid(records ?? []).length} 条记录 · 网页端 + 软件内${syncNote ? ` · ${syncNote}` : ""}`
        : copy.hint;

  function playRecord(record: WatchRecord) {
    onPlay(
      record.bvid,
      {
        pageNo: record.pageNo,
        positionMs: record.positionMs,
      },
      {
        authorMid: record.authorMid,
        author: record.author,
        coverUrl: record.coverUrl,
      },
    );
  }

  function renderProgress(record: WatchRecord | undefined, durationMs: number) {
    if (!record) {
      return null;
    }
    const percent = progressPercent(record.positionMs, durationMs || record.durationMs);
    return (
      <span className="feed-item__progress">
        <span className="feed-item__bar" aria-hidden="true">
          <span style={{ width: `${percent}%` }} />
        </span>
        <span className="feed-item__progress-text">
          {progressText({ ...record, durationMs: durationMs || record.durationMs })}
        </span>
        <span className="feed-item__source">{sourceText(record)}</span>
      </span>
    );
  }

  return (
    <section className="feed-view" aria-labelledby="feed-heading">
      <div className="feed-heading">
        <div>
          <p className="feed-heading__eyebrow">
            {inSecondLevel ? "来源 · 二级列表" : copy.eyebrow}
          </p>
          <h2 id="feed-heading">
            {selectedUser?.name ?? selectedFolder?.title ?? copy.title}
          </h2>
          <p className="feed-heading__meta">{headingMeta}</p>
        </div>
        {inSecondLevel ? (
          <button
            type="button"
            className="button button--ghost button--small"
            onClick={goBack}
          >
            返回
          </button>
        ) : (
          <button
            type="button"
            className="button button--ghost button--small"
            onClick={() =>
              mode === "history" ? void forceSyncHistory() : void loadRoot()
            }
            disabled={loading || (!signedIn && mode !== "history")}
          >
            刷新
          </button>
        )}
      </div>

      {selectedUser ? (
        <div className="feed-tabs" role="tablist" aria-label="UP 视图">
          <button
            type="button"
            role="tab"
            aria-selected={spaceTab === "videos"}
            className={`feed-tab${spaceTab === "videos" ? " feed-tab--active" : ""}`}
            disabled={!signedIn}
            onClick={() => setSpaceTab("videos")}
          >
            投稿
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={spaceTab === "watched"}
            className={`feed-tab${spaceTab === "watched" ? " feed-tab--active" : ""}`}
            onClick={() => setSpaceTab("watched")}
          >
            我听过的{upWatched.length > 0 ? ` · ${upWatched.length}` : ""}
          </button>
        </div>
      ) : null}

      {mode === "history" && !selectedUser && historyUps.length > 0 ? (
        <div className="feed-ups" aria-label="按 UP 查看">
          <span className="feed-ups__label">按 UP 查看</span>
          {historyUps.map((user) => (
            <button
              key={user.mid}
              type="button"
              className="feed-ups__chip"
              onClick={() => openAuthor(user.mid, user.name)}
            >
              {user.name} · {user.count}
            </button>
          ))}
        </div>
      ) : null}

      {!signedIn && (mode !== "history" || (records?.length ?? 0) === 0) ? (
        <div className="empty-state empty-state--compact">
          <h3>
            {loginInvalid
              ? "登录已失效"
              : loginPending
                ? "Cookie 待校验"
                : "需要先导入 Cookie"}
          </h3>
          <p>
            {loginInvalid
              ? "Cookie 已保存，但登录校验未通过，请重新导入或校验登录。"
              : loginPending
                ? "Cookie 已保存，待校验登录状态，校验通过后可读取账号来源。"
                : "关注、收藏夹、稍后再看和历史都在账号里，导入 Cookie 后即可读取。"}
          </p>
          <p className="empty-state__hint">
            只在 Windows 凭据管理器保存，列表数据不落盘。
          </p>
        </div>
      ) : loading && !hasContent ? (
        <p className="feed-note">正在读取…</p>
      ) : mode === "follow" && !selectedUser ? (
        <>
          {users && users.length > 0 ? (
            <ul className="feed-list" aria-label="关注的 UP">
              {users.map((user) => {
                const watched = watchedUsers.get(user.mid) ?? 0;
                return (
                  <li key={user.mid}>
                    <button
                      type="button"
                      className="feed-item feed-item--user"
                      onClick={() => void openUser(user)}
                    >
                      {showCovers && user.faceUrl ? (
                        <img
                          className="feed-item__avatar"
                          src={avatarThumb(user.faceUrl)}
                          alt=""
                          width={40}
                          height={40}
                          loading="lazy"
                          decoding="async"
                        />
                      ) : (
                        <span className="feed-item__avatar feed-item__avatar--empty">
                          UP
                        </span>
                      )}
                      <span className="feed-item__text">
                        <span className="feed-item__title">{user.name}</span>
                        <span className="feed-item__meta">
                          UID {user.mid} ·{" "}
                          {watched > 0 ? `听过 ${watched} 个` : "看最近投稿"}
                        </span>
                      </span>
                      <span className="feed-item__action">打开</span>
                    </button>
                  </li>
                );
              })}
            </ul>
          ) : (
            <p className="feed-note">
              还没有关注任何 UP，或者接口没有返回数据。
            </p>
          )}
          {usersHasMore ? (
            <div className="feed-more">
              <button
                type="button"
                className="button button--ghost button--small"
                onClick={() => void loadMoreUsers()}
                disabled={loading}
              >
                加载更多 UP
              </button>
            </div>
          ) : null}
        </>
      ) : mode === "favorites" && !selectedFolder ? (
        <>
          {folders && folders.length > 0 ? (
            <ul className="feed-list" aria-label="收藏夹">
              {folders.map((folder) => (
                <li key={folder.mediaId}>
                  <button
                    type="button"
                    className="feed-item feed-item--user"
                    onClick={() => void openFolder(folder)}
                  >
                    <span className="feed-item__avatar feed-item__avatar--empty">
                      夹
                    </span>
                    <span className="feed-item__text">
                      <span className="feed-item__title">{folder.title}</span>
                      <span className="feed-item__meta">
                        {folder.mediaCount} 条收藏
                      </span>
                    </span>
                    <span className="feed-item__action">打开</span>
                  </button>
                </li>
              ))}
            </ul>
          ) : (
            <p className="feed-note">账号里还没有创建的收藏夹。</p>
          )}
        </>
      ) : mode === "history" && !selectedUser ? (
        <>
          {historyGroups.length > 0 ? (
            historyGroups.map((group) => (
              <div key={group.label}>
                <p className="feed-group">{group.label}</p>
                <ul className="feed-list" aria-label={`${group.label}的历史`}>
                  {group.items.map((record) => (
                    <li key={`${record.bvid}-${record.pageNo}`}>
                      <button
                        type="button"
                        className="feed-item"
                        onClick={() => playRecord(record)}
                      >
                        {showCovers && record.coverUrl ? (
                          <img
                            className="feed-item__cover"
                            src={thumb(record.coverUrl)}
                            alt=""
                            width={96}
                            height={54}
                            loading="lazy"
                            decoding="async"
                          />
                        ) : null}
                        <span className="feed-item__text">
                          <span className="feed-item__title">
                            {record.title}
                          </span>
                          <span className="feed-item__meta">
                            {record.author || "未知 UP"} ·{" "}
                            {durationText(record.durationMs)}
                          </span>
                          {renderProgress(record, record.durationMs)}
                        </span>
                        <span className="feed-item__action">
                          {record.positionMs > 0 ? "继续" : "播放"}
                        </span>
                      </button>
                    </li>
                  ))}
                </ul>
              </div>
            ))
          ) : (
            <p className="feed-note">
              还没有观看记录。在 B 站网页端看过、或在这里听过之后就会出现在这里。
            </p>
          )}
        </>
      ) : selectedUser && spaceTab === "watched" ? (
        <>
          {upWatched.length > 0 ? (
            <ul className="feed-list" aria-label="我听过的">
              {upWatched.map((record) => (
                <li key={`${record.bvid}-${record.pageNo}`}>
                  <button
                    type="button"
                    className="feed-item"
                    onClick={() => playRecord(record)}
                  >
                    {showCovers && record.coverUrl ? (
                      <img
                        className="feed-item__cover"
                        src={thumb(record.coverUrl)}
                        alt=""
                        width={96}
                        height={54}
                        loading="lazy"
                        decoding="async"
                      />
                    ) : null}
                    <span className="feed-item__text">
                      <span className="feed-item__title">{record.title}</span>
                      <span className="feed-item__meta">
                        {record.author || "未知 UP"} ·{" "}
                        {durationText(record.durationMs)}
                      </span>
                      {renderProgress(record, record.durationMs)}
                    </span>
                    <span className="feed-item__action">
                      {record.positionMs > 0 ? "继续" : "播放"}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          ) : (
            <p className="feed-note">
              他在你的观看记录里还没有条目。等网页端历史同步到，或在这里听过一次就会出现。
            </p>
          )}
        </>
      ) : (
        <>
          {feed && feed.items.length > 0 ? (
            <ul className="feed-list" aria-label={copy.title}>
              {feed.items.map((item, index) => {
                const record = latestRecordFor(item.sourceVideoId, records);
                const durationMs = item.durationMs || record?.durationMs || 0;
                const positionMs = record?.positionMs ?? item.progressMs ?? 0;
                return (
                  <li key={`${item.sourceVideoId}-${index}`}>
                    <button
                      type="button"
                      className="feed-item"
                      onClick={() =>
                        onPlay(
                          item.sourceVideoId,
                          record
                            ? {
                                pageNo: record.pageNo,
                                positionMs: record.positionMs,
                              }
                            : item.pageNo && positionMs > 0
                              ? { pageNo: item.pageNo, positionMs }
                              : undefined,
                          {
                            authorMid: record?.authorMid ?? item.authorMid ?? null,
                            author: record?.author || item.author,
                            coverUrl: record?.coverUrl ?? item.coverUrl,
                          },
                        )
                      }
                    >
                      {showCovers && item.coverUrl ? (
                        <img
                          className="feed-item__cover"
                          src={thumb(item.coverUrl)}
                          alt=""
                          width={96}
                          height={54}
                          loading="lazy"
                          decoding="async"
                        />
                      ) : null}
                      <span className="feed-item__text">
                        <span className="feed-item__title">{item.title}</span>
                        <span className="feed-item__meta">
                          {item.author || "未知 UP"} ·{" "}
                          {durationText(item.durationMs)}
                        </span>
                        {record
                          ? renderProgress(record, durationMs)
                          : positionMs > 0
                            ? renderProgress(
                                {
                                  bvid: item.sourceVideoId,
                                  pageNo: item.pageNo ?? 1,
                                  authorMid: item.authorMid ?? null,
                                  title: item.title,
                                  author: item.author,
                                  coverUrl: item.coverUrl,
                                  durationMs,
                                  positionMs,
                                  furthestMs: positionMs,
                                  source: "web",
                                  viewedAtMs: item.publishedAtMs ?? 0,
                                  updatedAtMs: item.publishedAtMs ?? 0,
                                },
                                durationMs,
                              )
                            : null}
                      </span>
                      <span className="feed-item__action">
                        {positionMs > 0 ? "继续" : "播放"}
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
          ) : (
            <p className="feed-note">
              这里还没有内容。换一页、换一个来源，或者去 B 站先收藏几条。
            </p>
          )}
          {feedHasMore ? (
            <div className="feed-more">
              <button
                type="button"
                className="button button--ghost button--small"
                onClick={() => void loadMoreFeed()}
                disabled={loading}
              >
                再来一页
              </button>
            </div>
          ) : null}
        </>
      )}
    </section>
  );
}
