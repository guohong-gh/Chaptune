# Chaptune（聆章）— S3 数据模型

- 文档版本：v0.1（S3 基线候选）
- 日期：2026-10-24
- 阶段：S3
- 状态：**S3 门禁通过**（AI 自检 + QA 检查清单；见 `docs/10-s3-gate-review.md`）
- 关联：`docs/05-architecture.md`、`docs/06-interfaces.md`、FR-11、FR-15、NFR-15、AC-05、AC-12
- 说明：本文件定义 SQLite 结构、迁移、事务和 ID 规则，不包含实现代码。数据库中不得出现 Cookie、SESSDATA、流 URL、签名 query 或音频数据。

## 1. 存储边界

| 存储 | 内容 | 禁止 |
|---|---|---|
| SQLite `chaptune.sqlite3` | videos、tracks、settings | Cookie、流 URL、音频/视频字节、完整签名 URL、日志 |
| Windows Credential Manager | 一个 Bilibili Cookie 条目 | 其他业务数据 |
| 日志文件 | 脱敏事件/错误/计数 | Cookie、Authorization、完整 URL/query |
| WebView2 用户数据 | 页面缓存/媒体缓存 | 音频负载（S6 扫描验证） |
| 内存 | 当前 AudioStreamDescriptor、代理 token、播放状态 | 持久化 |

- DB 路径：`{app_data_dir}/chaptune.sqlite3`；WAL/SHM 同目录。
- 日志路径：`{app_log_dir}/chaptune.log`（滚动）；与 DB 分离。
- WebView2 用户数据：`{app_local_data_dir}/EBWebView`；与 DB/日志分离，便于缓存清理。
- 所有路径由 Tauri 平台层解析；`core`/`storage` 不直接使用 Windows API。

## 2. 逻辑模型

```text
videos 1 ──── N tracks
videos 1 ──── N saved_tracks（快照，不随 tracks 删除）
playlists 1 ──── N playlist_items N ──── 1 saved_tracks
settings（独立 key/value）
```

- 一个视频（source + source_video_id）唯一。
- 一个视频的曲目在每次成功解析后整体替换；`saved_tracks` 是收藏/重命名/歌单使用的元数据快照，不随 `tracks` 删除而消失。
- `saved_tracks.available` 不是列，而是查询时用 `EXISTS (SELECT 1 FROM tracks ...)` 计算；缺失分段仍显示，只标记不可用。
- 设置是全局单用户；MVP 无多用户/多配置。
- 不建 pages 表：分P信息已编码在 tracks 的 `page_no`/`cid`/`title`/`start_ms`/`end_ms` 中；库视图不需要额外分P元数据。
- 不存播放进度（本期不做跨重启进度恢复）。
- 收藏/歌单/显示名只存元数据，不存音频/视频/流 URL/Cookie。

## 3. Schema v1（DDL 基线）

```sql
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;
PRAGMA synchronous = NORMAL;

CREATE TABLE IF NOT EXISTS videos (
    id               TEXT    PRIMARY KEY NOT NULL,
    source           TEXT    NOT NULL,
    source_video_id  TEXT    NOT NULL,
    title            TEXT    NOT NULL,
    duration_ms      INTEGER NOT NULL CHECK (duration_ms > 0),
    page_count       INTEGER NOT NULL CHECK (page_count >= 1),
    fetched_at_ms    INTEGER NOT NULL,
    created_at_ms    INTEGER NOT NULL,
    updated_at_ms    INTEGER NOT NULL,
    UNIQUE (source, source_video_id)
);

CREATE TABLE IF NOT EXISTS tracks (
    id               TEXT    PRIMARY KEY NOT NULL,
    video_id         TEXT    NOT NULL REFERENCES videos(id) ON DELETE CASCADE,
    source_video_id  TEXT    NOT NULL,
    page_no          INTEGER NOT NULL CHECK (page_no >= 1),
    cid              INTEGER NOT NULL,
    title            TEXT    NOT NULL,
    start_ms         INTEGER NOT NULL CHECK (start_ms >= 0),
    end_ms           INTEGER NOT NULL CHECK (end_ms > start_ms),
    order_index      INTEGER NOT NULL CHECK (order_index >= 0),
    strategy         TEXT    NOT NULL CHECK (strategy IN ('chapter', 'page', 'single')),
    UNIQUE (video_id, order_index)
);

CREATE INDEX IF NOT EXISTS idx_videos_fetched_at
    ON videos (fetched_at_ms DESC);

CREATE INDEX IF NOT EXISTS idx_tracks_video_order
    ON tracks (video_id, order_index);

CREATE INDEX IF NOT EXISTS idx_tracks_video_page
    ON tracks (video_id, page_no, start_ms);

CREATE TABLE IF NOT EXISTS settings (
    key            TEXT PRIMARY KEY NOT NULL,
    value          TEXT NOT NULL,
    updated_at_ms  INTEGER NOT NULL
);

INSERT INTO settings (key, value, updated_at_ms)
VALUES ('autoplay_next', 'true', unixepoch('subsec') * 1000)
ON CONFLICT(key) DO NOTHING;

PRAGMA user_version = 1;
```

说明：

- `unixepoch('subsec')` 需要 SQLite 3.42+；`rusqlite` bundled 版本在 S5 锁定并测试；若不支持，迁移用 Rust 生成时间戳参数。
- `CHECK` 约束是最后防线；应用层仍必须校验。
- 视频 ID 不变；v1 的 `tracks.id` 也不作为可更新键。v2 的 `saved_tracks.track_id` 在重解析调和时允许更新，`playlist_items` 使用 `ON UPDATE CASCADE` 跟随。
- `tracks.source_video_id` 冗余存储 bvid，便于 `resolveAudioStream(track)` 不依赖 join；不存完整 URL。
- `strategy` 与 `TrackStrategy` 的 `snake_case` 序列化一致。

### 3.1 Schema v2（CR-04 收藏/歌单/重命名）

v1 → v2 迁移在事务中创建以下表，并保持既有 videos/tracks/settings 不变：

```sql
CREATE TABLE IF NOT EXISTS saved_tracks (
    track_id          TEXT    PRIMARY KEY NOT NULL,
    video_id          TEXT    NOT NULL,
    source_video_id   TEXT    NOT NULL,
    video_title       TEXT    NOT NULL,
    page_no           INTEGER NOT NULL CHECK (page_no >= 1),
    cid               INTEGER NOT NULL,
    title             TEXT    NOT NULL,
    custom_title      TEXT,
    start_ms          INTEGER NOT NULL CHECK (start_ms >= 0),
    end_ms            INTEGER NOT NULL CHECK (end_ms > start_ms),
    order_index       INTEGER NOT NULL CHECK (order_index >= 0),
    strategy          TEXT    NOT NULL CHECK (strategy IN ('chapter', 'page', 'single')),
    favorited_at_ms   INTEGER,
    created_at_ms     INTEGER NOT NULL,
    updated_at_ms     INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_saved_tracks_favorite
    ON saved_tracks (favorited_at_ms DESC);

CREATE TABLE IF NOT EXISTS playlists (
    id               TEXT    PRIMARY KEY NOT NULL,
    name             TEXT    NOT NULL,
    created_at_ms    INTEGER NOT NULL,
    updated_at_ms    INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS playlist_items (
    playlist_id      TEXT    NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    track_id         TEXT    NOT NULL REFERENCES saved_tracks(track_id)
                             ON UPDATE CASCADE ON DELETE CASCADE,
    position         INTEGER NOT NULL CHECK (position >= 0),
    added_at_ms      INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, track_id)
);

CREATE INDEX IF NOT EXISTS idx_playlist_items_order
    ON playlist_items (playlist_id, position, added_at_ms);

PRAGMA user_version = 2;
```

说明：

- `saved_tracks` 与 `tracks` 没有外键：重解析删除旧 `tracks` 时，收藏/歌单快照必须保留；`available` 由查询时 `EXISTS` 计算。
- `saved_tracks.title` 是原始标题快照；`custom_title` 是显示名。`get_video`/`get_track` 通过 `LEFT JOIN saved_tracks` 返回 `custom_title`。
- 重解析调和匹配键为 `source_video_id + cid + start_ms + strategy`；命中时更新 `track_id`，`playlist_items` 的 `ON UPDATE CASCADE` 跟随。
- 匹配不到时保留旧 `saved_tracks`/`playlist_items`，UI 显示“不可用”，不静默删除。
- 歌单成员以 `(playlist_id, track_id)` 为主键，重复添加由 `INSERT ... ON CONFLICT DO NOTHING` 忽略。
- 删除歌单级联删除成员；删除成员后 `position` 允许空洞，读取按 `position, added_at_ms` 排序。

### 3.2 Schema v3（观看记录）

```sql
CREATE TABLE IF NOT EXISTS watch_records (
    bvid             TEXT    NOT NULL,
    page_no          INTEGER NOT NULL CHECK (page_no >= 1),
    author_mid       INTEGER,
    title            TEXT    NOT NULL,
    author           TEXT    NOT NULL,
    cover_url        TEXT,
    duration_ms      INTEGER NOT NULL CHECK (duration_ms >= 0),
    position_ms      INTEGER NOT NULL CHECK (position_ms >= 0),
    furthest_ms      INTEGER NOT NULL CHECK (furthest_ms >= 0),
    source           TEXT    NOT NULL,
    viewed_at_ms     INTEGER NOT NULL,
    updated_at_ms    INTEGER NOT NULL,
    PRIMARY KEY (bvid, page_no)
);

CREATE INDEX IF NOT EXISTS idx_watch_records_viewed
    ON watch_records (viewed_at_ms DESC);
CREATE INDEX IF NOT EXISTS idx_watch_records_mid
    ON watch_records (author_mid, viewed_at_ms DESC);

PRAGMA user_version = 3;
```

说明：

- 主键 `(bvid, page_no)`：同一视频的不同分 P 各自一条记录。
- `title` / `author` / `cover_url` 是上游快照。`cover_url` 是图床图片地址，不属于 §8 禁止的"完整签名流地址"。
- v2 → v3 只新增表与索引，不改动既有表。

## 4. ID 规则

### 4.1 命名空间

```text
CHAPTUNE_VIDEO_NS = 6f2f0f3a-...（固定 UUID，S5 写入常量）
CHAPTUNE_TRACK_NS = 9a4c7d1e-...（固定 UUID，S5 写入常量）
```

- 命名空间是项目常量，不随版本变化；变更需 CR。
- 使用 `uuid` crate v5（SHA-1）生成；输入为 UTF-8 字符串。

### 4.2 Video ID

```text
video_id = UUIDv5(CHAPTUNE_VIDEO_NS, "{source}:{source_video_id}")
示例：bilibili:BV1Xdnc6jEbL
```

- 同一平台同一 bvid 永远得到同一 ID。
- 若未来支持多平台，source 前缀避免冲突。

### 4.3 Track ID

```text
track_id = UUIDv5(
  CHAPTUNE_TRACK_NS,
  "{source}:{source_video_id}:{cid}:{strategy}:{start_ms}:{end_ms}"
)
```

- 标题不参与：章节标题变化不改变 ID。
- 章节边界/时长变化会改变 ID；这是内容变化，不是重复解析抖动。
- `strategy` 参与：同一 cid 的 page/single/chapter 不冲突。
- 同一视频内 `order_index` 唯一；重复解析后顺序变化但 ID 不变。
- 旧 Track 在事务内删除；新 Track 插入；播放中的旧 ID 若消失，前端清空选中并提示。

## 5. 迁移策略

- 使用 `PRAGMA user_version` 管理版本；v0 → v1 创建表/索引/默认设置；v1 → v2 创建 `saved_tracks`/`playlists`/`playlist_items`，不重写既有 videos/tracks/settings。
- 迁移在启动时、单连接内执行；每个迁移包在事务中（SQLite 部分 DDL 可事务）。
- 迁移失败：回滚、保留原 DB、返回 `STORAGE_ERROR`；不自动删除/重建。
- 迁移前可选做 SQLite backup（S5 决定；若做，备份文件不含音频，仅是元数据）。
- 新版本只允许向前迁移；降级不支持，启动时检测 `user_version > CURRENT` → `STORAGE_ERROR`，提示使用较新版本。
- 每次 schema 变更必须：更新本文、增加迁移、增加 storage 测试、更新追踪矩阵；破坏性变更走 CR。

## 6. 事务与幂等

### 6.1 `upsert_resolved`

```text
BEGIN IMMEDIATE;
  INSERT INTO videos (...) VALUES (...)
  ON CONFLICT(source, source_video_id) DO UPDATE SET
    title = excluded.title,
    duration_ms = excluded.duration_ms,
    page_count = excluded.page_count,
    fetched_at_ms = excluded.fetched_at_ms,
    updated_at_ms = excluded.updated_at_ms;
  -- 读取/确认 video.id（由确定性 UUID 生成，冲突时校验一致）
  DELETE FROM tracks WHERE video_id = ?;
  INSERT INTO tracks (...) VALUES (...);  -- 按 order_index
  -- 调和 saved_tracks：source_video_id + cid + start_ms + strategy
  -- 命中则更新 track_id（playlist_items ON UPDATE CASCADE）；未命中保留并显示不可用
COMMIT;
```

- 任一步失败 → `ROLLBACK`；旧视频/旧曲目保持原样。
- 解析失败发生在事务之前：不写库。
- 重复解析同一内容：video 行更新 `fetched_at_ms`，tracks 删除后以相同 ID 重插；无重复/孤儿。
- 事务期间其他读连接在 WAL 下可读旧快照；不阻塞库视图。
- 不在事务内做网络请求；先解析完成，再短事务写入。

### 6.2 设置

- `autoplay_next`：`INSERT ... ON CONFLICT(key) DO UPDATE SET value=?, updated_at_ms=?`。
- 读取缺失时返回默认 `true`，并可选补写；迁移已插入默认值。
- 设置写入失败 → `STORAGE_ERROR`，前端回滚乐观更新。

### 6.3 读取

- `list_videos`：

```sql
SELECT v.*, COUNT(t.id) AS track_count
FROM videos v
LEFT JOIN tracks t ON t.video_id = v.id
GROUP BY v.id
ORDER BY v.fetched_at_ms DESC, v.id ASC;
```

- `get_video`：先查 videos，再按 `order_index` 查 tracks，并 `LEFT JOIN saved_tracks` 取 `custom_title`；无视频返回 `None`。
- `get_track`：按主键查 tracks，并 `LEFT JOIN saved_tracks` 取 `custom_title`；用于播放前校验。
- `list_favorites`：查 `saved_tracks WHERE favorited_at_ms IS NOT NULL`，用 `EXISTS` 计算 `available`，按收藏时间倒序。
- `get_playlist`：查 playlist + `playlist_items`，成员按 `position, added_at_ms` 排序，并计算每个成员的 `available`。
- 离线启动只执行读查询，不发网络。

## 7. 完整性、损坏与恢复

| 检查 | 时机 | 失败行为 |
|---|---|---|
| `PRAGMA integrity_check` | 启动/诊断命令 | 返回 `STORAGE_ERROR`；不自动删库 |
| `PRAGMA foreign_key_check` | 启动/测试 | 有孤儿 → `STORAGE_ERROR`；记录数量，不记录内容 |
| `user_version` | 启动 | 高于当前 → 提示升级应用；低于当前 → 迁移 |
| 写事务 | 解析/设置 | 回滚；保留旧数据 |
| DB 文件不可写 | 启动/写入 | `STORAGE_ERROR`；库视图只读（若可读） |

- 不在错误信息中输出 DB 路径中的用户名？路径可能含用户名；日志可记录应用数据目录的相对标识，错误消息只显示“本地数据读取失败”。诊断日志可记录路径，但路径不是凭据；如担心隐私，S5 统一用 `app_data_dir` 标识。
- 不提供“自动清空数据库”按钮；用户可手动备份/删除文件（README 说明）。

## 8. 数据安全与隐私

- 表中无 `cookie`、`sessdata`、`authorization`、`stream_url`、`audio`、`token` 列；S5 静态检查 `PRAGMA table_info`。
- 日志不写 SQL 参数中的标题全文？标题是公开内容，可记录长度/ID，不记录全文；错误日志不记录完整响应。
- bvid/标题/曲目是公开元数据；本地存储不加密（MVP），但不得上传。
- 备份/导出 DB 不包含凭据；若未来增加导出，必须重新评估。
- 删除视频功能不在 MVP；若未来增加，`ON DELETE CASCADE` 保证无孤儿。
- SQLite 文件权限依赖 Windows 用户目录 ACL；不额外加密。

## 9. 测试矩阵（S5 落地）

| 测试 | 断言 |
|---|---|
| 迁移 v0→v1 | 表/索引/默认设置存在；`user_version=1`；重复打开幂等 |
| 重复解析 | videos 1 行；tracks 数不变；Track ID 稳定；无孤儿 |
| 解析内容变化 | 旧 tracks 删除；新 tracks 插入；无重复；事务回滚保留旧数据 |
| 章节标题变化 | Track ID 不变；标题更新 |
| 章节边界变化 | 旧 ID 删除；新 ID 插入；无孤儿 |
| 设置 | 默认 true；切换 false；重启保留；非法值回退默认 |
| 离线 | 无网络读取视频/曲目；不发起请求 |
| 完整性 | `integrity_check`/`foreign_key_check` 通过；损坏 DB 返回 `STORAGE_ERROR` |
| 敏感列 | `PRAGMA table_info` 无 cookie/url/token 列 |
| 并发 | 读连接在写事务期间可读旧快照；busy_timeout 生效 |

## 10. 对追踪矩阵的落点

- FR-11 / NFR-15 / AC-05 / AC-12：本文 §3–§7。
- FR-15 / NFR-10 / AC-07 / AC-20：storage 不依赖 adapters/UI；schema 无平台字段。
- NFR-16 / AC-15：表中无音频/URL；DB 扫描纳入 S6。
- FR-10 / AC-03：settings 持久化；自动下一首默认值。
