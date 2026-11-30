# 模块 D：本地存储（storage / SQLite）防御性代码审查报告

- 审查范围：`crates/storage/src/sqlite.rs`（实测 1158 行）、`crates/storage/src/lib.rs`（133 行）、`crates/storage/src/sqlite/tests.rs`（417 行）
- 判定依据：`docs/security/prompts/00-protocol.md`、`docs/09-nonfunctional-design.md` §1.1/§6/§7、`docs/07-data-model.md`
- 审查方式：静态只读；未运行 build / test / lint / format，未执行任何 git 写操作
- 依赖选型（已核 `Cargo.toml:27`、`crates/storage/Cargo.toml:9`）：`rusqlite 0.32`（`bundled`），非 `sqlx`

### 0. 结论摘要

| S1 | S2 | S3 | S4 | 高置信 | 待确认 |
|---|---|---|---|---|---|
| 0 | 0 | 1 | 4 | 3 | 2 |

**总体结论**：SQL 全部为静态字面量、值均经 `params!` 绑定，未发现标识符动态拼接；多写语句均包在事务内；DB 路径由 Tauri 平台层解析，不可被环境变量或用户输入重定向；连接以 `Mutex<Connection>` 持有、经 `spawn_blocking` 访问，未跨 `.await` 持锁。主要缺口：完整性检查方法已实现但生产启动路径与命令清单均未调用；v3 观看记录表未落入数据模型文档；观看记录的上游/直通字符串在三层均无长度上限。

#### 必须回答的问题逐条结论

| 编号 | 一句话结论 | 落在 §1/§2 的编号 |
|---|---|---|
| Q1 SQL 构造方式 | 未发现表名/列名/排序字段动态拼接；全仓库 `format!`/`+`/`push_str` 与 SQL 关键字同现检索仅命中静态 SQL 内算术表达式，无注入面 | 无条目（§4 偏差表：符合“不拼接 SQL”） |
| Q2 迁移 | 使用 `PRAGMA user_version`；v0→1 / 1→2 / 2→3 各包独立事务，DDL 失败回滚保留原库；`IF NOT EXISTS` + `ON CONFLICT DO NOTHING` 幂等；版本高于当前返回 `STORAGE_ERROR`，不自动删库重建 | 无条目；文档滞后见 D-02 |
| Q3 事务边界 | `upsert_resolved`、收藏/改名/歌单增删移、观看记录批量写入均在同一事务；删除歌单靠 FK `ON DELETE CASCADE` 单语句原子完成；未发现跨语句非事务多写 | 无条目 |
| Q4 输入上限 | 用户自建名称有上限：曲目改名 120 字符（存储层 `sqlite.rs:453`）、歌单名 80 字符（`sqlite.rs:1057`），前端 `maxLength` 同步；观看记录的 `title`/`author`/`cover_url` 命令层、服务层、存储层三层均无长度上限 | D-03 |
| Q5 DB 路径 | 路径为 `app_data_dir().join("chaptune.sqlite3")`，由 Tauri 平台层解析；无环境变量覆盖、无用户输入路径参数，不可被重定向到任意位置 | 无条目 |
| Q6 文件与并发 | `Mutex<Connection>`（`sqlite.rs:14`）；`busy_timeout` 5 秒（`sqlite.rs:29`）；所有存储调用经 `tokio::task::spawn_blocking` 执行（`service.rs:832-841`），锁守卫不跨 `.await`；单实例进程锁避免双进程抢同一 DB 文件 | 无条目 |
| Q7 WAL 残留 | 未发现退出时显式 `PRAGMA wal_checkpoint`；正常退出连接 drop 由 SQLite 走默认关闭流程，异常退出后 `-wal` 可能残留未回灌的明文元数据；主 DB 文件本身即本机明文，WAL 未新增敏感类别（无 Cookie/音频/流 URL） | §2 待确认 D-06 |
| Q8 损坏恢复 | `integrity_check` 已实现（`sqlite.rs:814-843`），但启动时未调用、也未注册为 Tauri 命令；DB 打不开/迁移失败时降级为 `UnavailableStore`，返回稳定 `STORAGE_ERROR`，不 panic、不静默重建；主动完整性检查这一设计响应未落地 | D-01 |

### 1. 发现清单

| 编号 | 级别 | 类别 | 位置 | 问题 | 触发条件 | 影响 | 建议修复 | 置信度 |
|---|---|---|---|---|---|---|---|---|
| D-01 | S3 | 设计偏离 / 健壮性 | `crates/storage/src/sqlite.rs:814`；生产调用点缺失：`src-tauri/src/main.rs:220`、`src-tauri/src/main.rs:321` | `integrity_check`（含 `PRAGMA integrity_check` 与 `PRAGMA foreign_key_check`）方法已在存储层实现，但启动打开 DB 后未调用，`invoke_handler` 命令清单中也未注册该命令；全仓库 grep 显示它只出现在 storage 单元测试、service 测试 mock 与 `UnavailableStore` 对称实现中。设计文档要求“启动/诊断命令”执行完整性检查。<br>原文（`sqlite.rs:814`、`sqlite.rs:820`）：<br>`fn integrity_check(&self) -> Result<(), AppError> {`<br>`.query_row("PRAGMA integrity_check", [], |row| row.get(0))` | DB 文件已发生页损坏、存在孤儿外键行（磁盘错误、异常断电、手工改库等）后再次启动应用；在某次读写报错之前，系统不会主动发现不一致。 | 偏离 `docs/07-data-model.md` §7 与 `docs/09-nonfunctional-design.md` §1.1“完整性检查”响应；损坏 DB 只能等到某条 SQL 失败时才暴露，期间可能读到部分不一致或孤立数据。本机可用性/一致性问题，不构成未授权数据外泄。 | 在启动路径打开成功后、注册命令前调用一次 `integrity_check`；或将其暴露为诊断命令；检查失败按既有 `STORAGE_ERROR` 降级，不删库。 | 高 |
| D-02 | S4 | 设计偏离 | `crates/storage/src/sqlite.rs:154` | v3 迁移创建的 `watch_records` 表（含 `cover_url` 列）未在 `docs/07-data-model.md` 中声明：该文档 grep `watch`/`cover_url` 零命中，Schema 基线只到 v2（`saved_tracks`/`playlists`/`playlist_items`）。 | 后续维护者按数据模型文档核对表结构、敏感列边界时，看不到观看记录表及其字段归属。<br>原文（`sqlite.rs:154`）：<br>`"CREATE TABLE IF NOT EXISTS watch_records (` | 实现与设计文档脱节；`cover_url` 持久化是否属于 §8“禁止完整签名 URL/流 URL”的允许范围未被设计确认，敏感列静态核对缺一项基线。 | 在 `docs/07-data-model.md` 补齐 v3 `watch_records` 的表结构、字段约束与 `cover_url` 归类（图床图片 URL，非流地址）。 | 高 |
| D-03 | S4 | 健壮性（纵深防御缺失） | 命令层 `src-tauri/src/commands.rs:319`；服务层 `crates/app/src/service.rs:602`；存储层 `crates/storage/src/sqlite.rs:746` | 观看记录的 `title`、`author`、`cover_url` 三个字符串在命令层无长度/格式校验，服务层仅 `trim` 后直接组 `WatchRecord`，存储层参数化插入 DB；三层均无字符数上限。对照：用户自建名称有上限——曲目改名 120 字符（`sqlite.rs:453`）、歌单名 80 字符（`sqlite.rs:1057`），前端 `maxLength` 分别为 120（`src/components/RenameDialog.tsx:21`、`:81`）与 80（`src/App.tsx:1856`、`src/components/AddToPlaylistDialog.tsx:93`、`src/components/PlaylistIndex.tsx:55`）。<br>原文（`sqlite.rs:723`、`sqlite.rs:726`）：<br>`"INSERT INTO watch_records`<br>`VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)` | 异常/恶意上游响应回传超长标题、作者名或封面地址；或 WebView 内代码经 IPC 直接调用 `record_playback_progress` 传入超长字符串（正常流程数据来自 adapter，见 `src/App.tsx:521-528`）。 | 单行与 DB 总量膨胀；前端观看记录列表渲染大字符串时可能出现卡顿。本机、低直接利用性；若假定 WebView 可被注入，该缺口可串联为 UI/存储 DoS，应升级为 S3 复测。 | 在服务层或存储层对这三个字符串设置字符数上限并截断/拒绝；`cover_url` 直通路径复用 adapter 侧的 https 白名单校验（见 `crates/adapters/src/bilibili/feed.rs:434`）。 | 中 |
| D-04 | S4 | 健壮性（错误被吞） | `crates/storage/src/sqlite.rs:1144` | 原始 rusqlite 错误对象被显式丢弃，所有 SQL/锁/IO 错误统一映射为 `StorageError`，不保留错误类别或位置信息。<br>原文（`sqlite.rs:1145`）：<br>`let _ = error;` | 任意 SQL 执行失败（磁盘满、约束冲突、schema 不匹配、锁中毒等）。 | 后端日志与返回中无法区分失败根因，排障只能看到稳定错误码；不违反“不记录原始消息/路径”的脱敏要求（修复时仍只保留错误类别/阶段，不回传原始 message）。 | `storage_error` 内提取 rusqlite 错误类别（如 `Error::SqliteFailure` 的错误码）写入结构化日志字段，原始 Display 不入返回消息。 | 高 |
| D-05 | S4 | 健壮性（容错回退） | `crates/storage/src/sqlite.rs:880` | `parse_strategy` 对 DB 中三种枚举值以外的未知 `strategy` 字符串静默回退为 `TrackStrategy::Single`，读路径不报错。<br>原文（`sqlite.rs:883`、`sqlite.rs:884`）：<br>`"page" => TrackStrategy::Page,`<br>`_ => TrackStrategy::Single,` | DB 中 `strategy` 列出现非 `chapter`/`page`/`single` 的值（手工改库、历史脏数据、未来枚举漂移）。 | 曲目策略被静默误分类，章节/分 P 选择可能出错而无任何告警；问题被掩盖在读取阶段。 | 未知值返回 `AppError`（或在映射层记一条降级日志），不静默落到 `Single`。 | 中 |

### 2. 待确认

| 编号 | 位置 | 疑问 | 验证方法 |
|---|---|---|---|
| D-06 | `crates/storage/src/sqlite.rs`（无 `wal_checkpoint` 调用）；退出流程 `src-tauri/src/main.rs:385-392` | 退出时是否存在未回灌 WAL：正常退出连接 drop 时 SQLite 的默认 checkpoint 行为是否覆盖本应用；异常退出（强杀/断电）后 `-wal` 是否保留未回灌的标题、歌单名、观看记录明文。主 DB 本身为本机明文（`docs/07-data-model.md` §8 允许），需确认 WAL 残留不超出同一明文保护边界。 | 只读静态无法证实运行时行为：可在受控临时目录打开文件 DB、写入若干记录后分别走正常退出与强杀，检查 `-wal`/`-shm` 是否存在及是否含可读明文；核对 rusqlite 0.32 bundled 在最后连接 close 时的默认 checkpoint 模式。本审查未运行任何上述验证。 |
| D-07 | `crates/app/src/service.rs:605`；直通路径 `src-tauri/src/commands.rs:322` | `record_playback_progress` 直通路径的 `cover_url` 只做 trim/空过滤，未做 scheme 白名单；adapter feed 路径有 https 校验（`feed.rs:434-449`）。需确认前端传入的 `coverUrl` 是否始终来自 adapter 元数据（`src/App.tsx:528`），以及 WebView 注入场景下该 IPC 是否可被直接构造任意 URL。 | 追踪 `watchMeta.coverUrl` 的赋值来源链路到 adapter 响应解析处；若存在非 adapter 来源，在 service 层补 https scheme 校验；核对前端 `<img src>` 渲染处是否经过 URL 净化。 |

### 3. 冗余与死代码

| 位置 | 类型（未使用导出 / 死分支 / 重复实现 / 冗余依赖） | 依据 |
|---|---|---|
| — | 未发现明确死分支、未使用导出或冗余依赖 | `SqliteStore::open_in_memory` 被 `src-tauri/src/mock_e2e.rs:266` 使用；`UnavailableStore` 被 `main.rs:227` 使用；`integrity_check` 虽生产路径未调用，但属于 `crates/core/src/traits.rs:77` 定义的 `MetadataStore` trait 契约，且 `lib.rs:102` 有对称实现，不计死代码。生产代码路径（`sqlite.rs`/`lib.rs`）未出现 `unsafe`；`unwrap`/`expect` 仅存在于 `#[cfg(test)]` 的 `tests.rs`。 |

### 4. 与威胁模型的偏差

| 威胁模型条目（引 docs/09 §1.1 原句） | 实现现状 | 判定 |
|---|---|---|
| “SQLite 损坏/注入 | 数据丢失 | 参数化查询；事务；完整性检查；不拼接 SQL”（`docs/09-nonfunctional-design.md:24`） | 参数化：全部 SQL 值经 `params!` 绑定，未发现拼接；事务：多写语句均在事务内；不拼接 SQL：成立；完整性检查：方法已实现但启动路径与命令清单均未调用（见 D-01） | 部分偏离：三项响应落地，“完整性检查”未在生产路径执行 |
| “恶意 API 响应/超大字段 | 内存/UI DoS | 响应大小上限、字段类型校验、标题长度限制、错误脱敏”（`docs/09-nonfunctional-design.md:22`） | 用户自建名称有 120/80 字符上限；观看记录持久化的 `title`/`author`/`cover_url` 无长度上限（见 D-03） | 部分偏离：上游来源字段的标题长度限制未覆盖到 DB 持久化层 |
| `docs/07-data-model.md` §3 Schema v1/v2：CHECK、UNIQUE、外键与索引声明 | 建表语句与文档基线逐项核对：`videos.duration_ms > 0`、`page_count >= 1`；`tracks` 各项 CHECK、`UNIQUE(video_id, order_index)`；`saved_tracks`/`playlists`/`playlist_items` 约束、`ON DELETE CASCADE`、`ON UPDATE CASCADE` 均一致；`PRAGMA foreign_keys = ON`、`journal_mode = WAL`、`synchronous = NORMAL`、`busy_timeout = 5000` 与文档 §3 基线一致 | 符合；v3 `watch_records` 表未入文档（见 D-02） |
| `docs/07-data-model.md` §8：“表中无 cookie、sessdata、authorization、stream_url、audio、token 列” | 已核对 `sqlite.rs` 全部建表 DDL，无上述敏感列；`cover_url` 为图床图片 URL，归类待文档补齐（见 D-02） | 符合（文档归类缺口见 D-02） |
| `docs/07-data-model.md` §5：“迁移失败：回滚、保留原 DB、返回 STORAGE_ERROR；不自动删除/重建” | 三个迁移段均在 `conn.transaction()` 内执行，失败时事务 drop 回滚；`UnavailableStore` 降级路径不删库；版本高于当前返回升级提示（`sqlite.rs:52-55`） | 符合 |

### 5. 本次未覆盖

**范围外只读打开的文件及原因**（为闭合数据流，按提示词允许只读打开）：

- `src-tauri/src/main.rs`：确认 DB 路径来源、启动是否调用完整性检查、命令注册清单、退出清理流程。
- `src-tauri/src/commands.rs`：确认 `rename_track`/`create_playlist`/`rename_playlist`/`record_playback_progress` 入参校验与 `require_id` 长度限制（`commands.rs:180-185`，ID 上限 128）。
- `crates/app/src/service.rs`：确认存储调用均经 `spawn_blocking`（`store_task`，`:832-841`）、观看记录字段在服务层的处理（`:602-605`）。
- `crates/adapters/src/bilibili/feed.rs`：仅读取 `cover_url` scheme 校验片段（`:434-449`），未通读整个 adapter。
- 前端 `src/App.tsx`、`src/components/RenameDialog.tsx`、`AddToPlaylistDialog.tsx`、`PlaylistIndex.tsx`、`src/lib/api.ts`：核对 `maxLength` 与 IPC 调用参数。
- `crates/core/src/model.rs`、`crates/core/src/traits.rs`：grep 核对字段结构与 trait 方法签名；`Cargo.toml`（workspace）、`crates/storage/Cargo.toml`：核对 rusqlite 选型。

**没读 / 未验证的假设**：

- 未通读 `crates/adapters` 全部解析代码：上游响应中视频标题、曲目标题是否在 adapter 层做长度/字段校验，本次未逐行核实；D-03 的上游来源部分按“未在 adapter 见到明确上限”记为中置信。
- 未验证 rusqlite 0.32 bundled 在最后连接关闭时的默认 WAL checkpoint 行为（D-06）；未做文件系统快照对比 `-wal`/`-shm` 残留内容。
- 未核对 `docs/06-interfaces.md` 中命令契约与 storage 接口的一致性；未审 WebView2 本地存储（LocalStorage / IndexedDB），属其他模块范围。
- `sqlite.rs` 实测 1158 行，与提示词所述 1107 行有出入；本报告行号均来自实际 Read 内容。

**没跑的命令**：未运行 `cargo build` / `cargo test` / `cargo clippy` / `cargo fmt` / `npm` 任何命令；未执行任何写库、写文件（除本报告外）或 git 写操作。

### 收尾自检

- [x] 每条 S1/S2 都有 `路径:行号` 和原样摘录（本模块无 S1/S2；S3 的 D-01 具备位置、触发条件、影响与置信度）
- [x] 没有一条是纯风格问题
- [x] 没有把设计意图白名单里的行为当漏洞（本机明文存储、无音频落盘、降级不删库等均按设计允许处理）
- [x] 第 5 节不为空
- [x] 所有行号都来自实际 Read 到的内容，没有估算
- [x] 所有“前端已限制长度”的结论均带前端 `路径:行号`；未带前端依据的条目按“未限制”记录（D-03）
- [x] 同根因条目已合并，未重复罗列
