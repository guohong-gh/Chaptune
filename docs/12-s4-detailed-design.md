# Chaptune（聆章）— S4 详细设计与任务计划

- 文档版本：v0.1（S4 基线候选）
- 日期：2026-10-24
- 阶段：S4
- 状态：**S4 门禁通过**（AI 自检 + QA 检查清单；见 `docs/14-s4-gate-review.md`）
- 关联：`docs/05-architecture.md`、`docs/06-interfaces.md`、`docs/07-data-model.md`、`docs/08-sequences.md`、`docs/09-nonfunctional-design.md`、`docs/11-ui-design.md`、`docs/13-test-plan.md`
- 说明：本文件把 S3 设计落到模块、任务、里程碑和 DoD；不包含生产代码。S5 才实现。

## 1. 仓库结构（目标）

```text
chaptune/
├─ Cargo.toml                     # workspace
├─ crates/
│  ├─ core/                       # 领域类型/错误/Track 生成/ID
│  ├─ adapters/                   # SourceAdapter + Bilibili
│  ├─ stream-proxy/               # 通用本地流代理
│  ├─ storage/                    # SQLite
│  ├─ auth-vault/                 # OS 凭据库
│  └─ app/                        # 用例编排
├─ src-tauri/                     # Tauri 壳/命令/事件/日志/路径
├─ src/                           # React/TS/Vite
├─ tests/fixtures/                # 脱敏夹具
├─ docs/
├─ spikes/                        # S2 一次性探针（S5 前可归档/删除）
├─ package.json
├─ vite.config.ts
├─ tsconfig.json
├─ .github/workflows/ci.yml
├─ README.md
├─ CHANGELOG.md
└─ LICENSE
```

### 1.1 依赖/版本策略

- 以 S5 生成的 `Cargo.lock`/`package-lock.json` 为准；只使用稳定版本。
- 主要依赖：Tauri 2、Rust stable、Tokio、Serde、Reqwest（rustls、stream）、Axum、rusqlite（bundled）、keyring（windows-native）、secrecy、tracing、uuid、url、rand、base64。
- 前端：React、TypeScript、Vite、Zustand、Vitest、Testing Library、ESLint、Prettier；不引入 UI 组件库/远程字体/埋点 SDK。
- 版本一致性：`0.1.0` 同步于 `package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json`。

## 2. 模块详细设计

### 2.1 `core`

| 文件 | 内容 |
|---|---|
| `model.rs` | Video/Track/ResolvedVideo/Warning/PlaybackUnit/ChapterSpan/Settings |
| `error.rs` | `AppError`/`ErrorCode`/构造器/中文消息表（脱敏） |
| `ids.rs` | UUID v5 命名空间/`video_id`/`track_id` |
| `track_builder.rs` | 章节校验/fallback/排序/ID/警告 |
| `traits.rs` | `CookieProvider`/`CredentialStore`/`MetadataStore`（或 storage 定义） |

约束：不依赖 Tauri/Windows/adapters/storage；纯函数可单测。

### 2.2 `adapters`

| 文件 | 内容 |
|---|---|
| `bilibili/url.rs` | BV/URL 校验、`p` 忽略、b23 拒绝 |
| `bilibili/api.rs` | Reqwest client、并发信号量、重试、Cookie 注入、超时、无重定向 |
| `bilibili/metadata.rs` | `view` → Video/PlaybackUnit |
| `bilibili/chapters.rs` | `player/v2` → ChapterSpan；type=2/秒→ms |
| `bilibili/dash.rs` | `playurl` → 只选 audio；mime/codec/bandwidth |
| `bilibili/error_map.rs` | HTTP/code → ErrorCode；未知码 `PLATFORM_ERROR` |
| `bilibili/mod.rs` | `BilibiliAdapter` 实现 SourceAdapter |

约束：不写文件；不请求 video；不把 Cookie/URL 放 Debug/日志；API 并发 2；重试 1。

### 2.3 `stream-proxy`

| 文件 | 内容 |
|---|---|
| `registry.rs` | token→UpstreamDescriptor；TTL/释放；无持久化 |
| `server.rs` | Axum 路由 `/stream/{token}`；GET/HEAD；CORS；错误映射 |
| `upstream.rs` | Reqwest 流式请求；Range；安全头；abort |
| `limits.rs` | 4 路/8 MiB/32 MiB/30s；64 KiB chunk |
| `lib.rs` | `StreamProxy::start`/`ProxyHandle` |

约束：不依赖 adapters；不出现 Bilibili 字段；不写文件；只 loopback。

### 2.4 `storage`

| 文件 | 内容 |
|---|---|
| `migrations.rs` | `user_version`；v0→v1；失败回滚 |
| `sqlite.rs` | 打开/PRAGMA/查询/事务/完整性 |
| `lib.rs` | `SqliteStore` 实现 MetadataStore |

约束：参数化 SQL；无敏感列；WAL；busy_timeout；事务短。

### 2.5 `auth-vault`

| 文件 | 内容 |
|---|---|
| `keyring_vault.rs` | keyring Entry；windows-native；set/get/delete/status |
| `lib.rs` | `KeyringVault` 实现 CredentialStore/CookieProvider |

约束：不写文件/日志；SecretString；错误映射；测试用 sentinel。

### 2.6 `app`

| 文件 | 内容 |
|---|---|
| `service.rs` | parse/library/playback/settings/auth 用例 |
| `auth.rs` | 导入/清除/检查/状态；Cookie 规范化调用 adapter |
| `playback.rs` | prepare/release；descriptor 校验；过期重解析一次 |
| `events.rs` | 代理状态→错误事件；Tauri 事件适配 |

约束：无 Tauri 类型；依赖 trait；可在无窗口环境测试。

### 2.7 `src-tauri`

| 文件 | 内容 |
|---|---|
| `main.rs` | Tauri builder/窗口/生命周期 |
| `commands.rs` | 12 个命令；参数校验；AppError 序列化 |
| `state.rs` | AppService/Proxy/Config 状态 |
| `logging.rs` | tracing/脱敏/滚动/panic hook |
| `paths.rs` | app_data/app_local/log 路径 |
| `lifecycle.rs` | 启动/退出/缓存清理 |

约束：薄壳；不写业务；不直接 SQL/Bilibili；CSP/capabilities 最小化。

### 2.8 前端

```text
src/
├─ main.tsx / App.tsx
├─ lib/ipc.ts / contracts.ts / format.ts
├─ store/appStore.ts / playerStore.ts / authStore.ts
├─ features/library/ ParseBar.tsx LibraryList.tsx TrackList.tsx
├─ features/player/ PlayerBar.tsx useAudioPlayer.ts playerMachine.ts seek.ts
├─ features/auth/ AuthDrawer.tsx
├─ features/settings/ SettingsDrawer.tsx
├─ components/ AppShell.tsx ErrorBanner.tsx EmptyState.tsx Loading.tsx
└─ styles/ tokens.css app.css
```

- 组件只调用 store actions；store 调用 `ipc.ts`；不直接 `invoke`。
- 播放器状态机纯函数 + `useAudioPlayer` 副作用；`SeekStrategy` 可替换。
- 无 `<video>`、无下载/导出、无 Bilibili host。

## 3. 实施顺序与里程碑

| 里程碑 | 目标 | 任务 | 退出条件 |
|---|---|---|---|
| M1 基础 | 可启动空窗口；DB/日志/路径/核心类型就绪 | T-01–T-06 | `cargo test`/`npm test` 基础通过；窗口标题正确 |
| M2 适配器 | 解析公开视频并生成曲目（无播放） | T-07–T-12 | fixture + 真实公开样本解析；无音频请求 |
| M3 代理/播放 | mock 全链路播放/seek/切歌/自动下一首 | T-13–T-24 | mock E2E 3 次通过；无媒体文件 |
| M4 加固 | 登录/设置/错误/日志/CI/文档/打包 | T-25–T-29 | 安全/日志/不落盘测试通过；安装包可启动 |
| M5 验收 | 测试任务/真实网络/S6 准备 | T-30–T-39 | 覆盖率/性能/CR-02 清单就绪 |
| M6 CR-04 基础版 | 收藏/歌单/重命名/队列 | T-40–T-45 | 自动化通过；人工 B-13～B-15 待 S6 |

- 每个任务完成即跑相关测试；M5 是正式独立测试阶段，不把测试全部拖到最后。
- 里程碑内任务可并行，但依赖不得成环；S5 每个 PR 只做一个 T-xx。

## 4. 任务清单（T-xx）

### 4.1 实现任务

| ID | 里程碑 | 任务 | 依赖 | 主要产出/DoD | 需求 |
|---|---|---|---|---|---|
| T-01 | M1 | 初始化 workspace/Tauri 2/React/Vite/TS；窗口标题“聆章”；基础脚本 | 无 | 可启动空窗口；`fmt/clippy/tsc` 通过；版本 0.1.0 | FR-01, NFR-08/10/13 |
| T-02 | M1 | 日志/脱敏/滚动/panic hook | T-01 | 5×5 MiB/7 天；哨兵 0 次；轮转测试 | FR-14, NFR-02/12 |
| T-03 | M1 | 路径/运行时配置/代理 base URL 命令 | T-01 | app_data/app_local/log；`get_runtime_config` | FR-01/08 |
| T-04 | M1 | SQLite schema/迁移/事务/完整性 | T-01 | v1 迁移；幂等；无敏感列；临时 DB 测试 | FR-11, NFR-15/17 |
| T-05 | M1 | core 类型/错误/ID/中文消息 | T-01 | 类型/枚举/ID 稳定；单测 | FR-03/04/13, NFR-10 |
| T-06 | M1 | TrackBuilder：章节/分P/单曲/混合/钳制 | T-05 | fixture 全分支；无填充 Track | FR-04 |
| T-07 | M2 | Bilibili URL/BV 校验 | T-05 | 合法/非法/b23；无网络 | FR-02 |
| T-08 | M2 | API client：并发/重试/Cookie/无重定向/超时 | T-05,T-07 | 2 并发；1 次重试；Cookie 只 API host | FR-03/17, NFR-14 |
| T-09 | M2 | `view` 元数据/分P映射 | T-08 | 4/4 fixture；核心字段校验 | FR-03 |
| T-10 | M2 | `player/v2` 章节映射/探测失败降级 | T-08 | type=2/秒→ms；warning；不阻塞 | FR-04 |
| T-11 | M2 | `playurl` 音频选轨/descriptor | T-08 | 只 audio；最高 AAC；无视频请求 | FR-06/07 |
| T-12 | M2 | 错误映射/中文提示 | T-05,T-08 | 表驱动；未知码；不泄漏 | FR-13, NFR-06 |
| T-13 | M3 | 代理 registry/server/token/CORS | T-01 | 随机端口；未知 token 404；方法 405 | FR-08, NFR-03 |
| T-14 | M3 | 代理 Range/HEAD/416/并发/内存/abort | T-13 | Range 矩阵；4 路/8/32 MiB；30s；abort | FR-08, NFR-04/16 |
| T-15 | M3 | KeyringVault（windows-native） | T-01,T-05 | 跨进程 set/get/update/delete；sentinel | FR-12, NFR-01 |
| T-16 | M3 | AppService parse/library/persist | T-04,T-06,T-09,T-10,T-12 | 解析+事务；离线库；无音频请求 | FR-03/04/11/17 |
| T-17 | M3 | AppService prepare/release/过期重解析 | T-11,T-13,T-14,T-16 | 每次解析；descriptor 校验；token；一次重试 | FR-06/07/08 |
| T-18 | M3 | Tauri commands/events/错误序列化 | T-15,T-16,T-17 | 12 命令；stream-error；无敏感字段 | FR-12/13, NFR-06 |
| T-19 | M3 | 前端 shell/store/IPC/UI tokens | T-01,T-18 | 顶栏/库/播放条骨架；无直接 invoke | FR-05/09 |
| T-20 | M3 | 库/解析/曲目列表 UI | T-16,T-19 | 加载/空/错误/选中；中文；键盘 | FR-02/05, NFR-09/20 |
| T-21 | M3 | 播放器状态机/seek/end/auto-next/切歌 | T-17,T-19 | 状态表；50ms；旧流释放；fake audio 测试 | FR-09/10 |
| T-22 | M3 | 账户抽屉/导入/验证/清除 | T-15,T-18,T-19 | password 输入；不回显；状态 | FR-12, NFR-01 |
| T-23 | M3 | 设置/自动下一首持久化 | T-04,T-18,T-19 | 默认 true；重启保留；立即生效 | FR-10, FR-11 |
| T-24 | M3 | 错误 UX/无下载入口/缓存清理 | T-12,T-14,T-19,T-21 | 错误码中文；无下载；退出清理 | FR-13/16, NFR-16 |
| T-25 | M4 | CI/README/CHANGELOG/LICENSE/贡献文档 | T-01 | Windows CI；fmt/clippy/test/tsc/eslint；文档 | FR-18, NFR-13/18 |
| T-26 | M4 | mock 全链路 E2E（tauri-driver） | T-20,T-21,T-23,T-24 | 3 次通过；截图/日志 | FR-01/05/09, NFR-11 |
| T-27 | M4 | 性能脚本/基准 | T-17,T-21 | 启动/首帧/seek/代理开销；记录环境 | NFR-05 |
| T-28 | M4 | 安全/日志/不落盘自动化 | T-02,T-15,T-24 | 哨兵 0；缓存扫描；跨域测试 | FR-14, NFR-01/02/16 |
| T-29 | M4 | Windows 打包/安装/启动检查 | T-18,T-25,T-26 | NSIS/MSI；无签名说明；启动冒烟 | FR-01, NFR-08 |
| T-40 | M6 | core/storage schema v2：收藏/歌单/重命名/重解析调和 | T-04,T-05 | `Track.custom_title`、`SavedTrack`/`Playlist`/`PlaylistItem`；v1→v2；CRUD/排序；缺失 `available=false` | FR-19/20/21, NFR-15/16 |
| T-41 | M6 | AppService 与 Tauri 命令接线 | T-18,T-40 | 收藏/重命名/歌单 CRUD/排序命令；服务编排；mock 注册 | FR-19/20/21 |
| T-42 | M6 | 前端侧栏/收藏/歌单/对话框/队列 | T-19,T-21,T-41 | 视图切换；行内操作；播放全部；活动队列；不可用状态 | FR-19/20/21/22 |
| T-43 | M6 | CR-04 文档/追踪/Excel 回写 | T-40–T-42 | SRS/矩阵/测试计划/报告/人工 B-13～B-15 | FR-19/20/21/22, NFR-11 |

### 4.2 测试任务

| ID | 里程碑 | 任务 | 依赖 | 主要产出 | 覆盖 |
|---|---|---|---|---|---|
| T-30 | M5 | core/ID/TrackBuilder 单测 | T-05,T-06 | 分支/边界/属性测试 | FR-04, NFR-10/11 |
| T-31 | M5 | adapter 集成/fixture/错误映射 | T-07–T-12 | mock API；4/4 元数据；章节；DASH；错误 | FR-02/03/04/06/07/13 |
| T-32 | M5 | proxy 集成：Range/安全/上限/abort | T-13,T-14 | curl/集成；SSRF；并发；内存 | FR-08/16, NFR-03/04 |
| T-33 | M5 | storage 集成：迁移/幂等/离线 | T-04,T-16 | 临时 DB；ID 稳定；无孤儿 | FR-11, NFR-15/17 |
| T-34 | M5 | auth/log 安全测试 | T-02,T-15,T-22 | 凭据库；哨兵；跨域 | FR-12/14, NFR-01/02 |
| T-35 | M5 | 前端单测/组件/可访问性 | T-19–T-24 | 状态机/seek/end/UI；键盘 | FR-05/09/10/13, NFR-09/20 |
| T-36 | M5 | mock 全链路 E2E 3 次 | T-26 | 3 次通过；录屏/日志 | FR-01/05/09/12 |
| T-37 | M5/S6 | 真实网络/公开+登录样本/CR-02 | T-36 | 解析/播放/seek/登录；条件清单 | AC-01/09/10 |
| T-38 | M5/S6 | 不落盘/安全/缓存扫描 | T-28,T-36 | 10 分钟扫描；0 媒体；0 泄漏 | FR-16, NFR-16 |
| T-39 | M5/S6 | 性能/覆盖率/干净构建/依赖审计 | T-25,T-27,T-29 | p95；覆盖率；≤30min；CI 绿 | NFR-05/11/13/18 |
| T-44 | M6 | storage/service 收藏/歌单/重命名测试 | T-40,T-41 | v1→v2；重解析保留/缺失；CRUD/排序/重复；服务编排 | FR-19/20/21, NFR-15/16 |
| T-45 | M6 | 前端/mock 队列与交互测试 | T-42 | 收藏/歌单/重命名/加入歌单/队列；mock E2E | FR-19/20/21/22, NFR-11/14 |

### 4.3 任务依赖检查

- 依赖图无环：M1 → M2 → M3 → M4 → M5 → M6（CR-04）；测试任务只依赖实现任务。
- 每个 Must FR/NFR 至少一个实现任务和一个测试任务（见 §5）。
- 任务大小：一个 T-xx 一个 PR；超过 3 天的任务拆分（S5 执行时调整需记录）。
- 每个任务 DoD：代码 + 测试 + 文档/矩阵 + 无敏感信息 + 无音频落盘 + 非实现者复核（可用新会话）。

## 5. 需求 → 任务映射

### 5.1 功能需求

| FR | 实现任务 | 测试任务 |
|---|---|---|
| FR-01 | T-01, T-19, T-29 | T-35, T-36, T-39 |
| FR-02 | T-07, T-20 | T-31, T-35 |
| FR-03 | T-08, T-09, T-16 | T-31, T-33 |
| FR-04 | T-06, T-10, T-16 | T-30, T-31 |
| FR-05 | T-19, T-20 | T-35, T-36 |
| FR-06 | T-11, T-17, T-24 | T-31, T-32, T-37 |
| FR-07 | T-11, T-17 | T-31, T-32 |
| FR-08 | T-13, T-14, T-18 | T-32 |
| FR-09 | T-21 | T-35, T-36 |
| FR-10 | T-23 | T-33, T-35 |
| FR-11 | T-04, T-16 | T-33 |
| FR-12 | T-15, T-22 | T-34, T-37 |
| FR-13 | T-12, T-24 | T-31, T-35 |
| FR-14 | T-02 | T-34 |
| FR-15 | T-01, T-08, T-13 | T-30, T-31, T-32, T-33 |
| FR-16 | T-14, T-24 | T-32, T-38 |
| FR-17 | T-08, T-17 | T-31, T-36 |
| FR-18 | T-25 | T-39 |
| FR-19 | T-40, T-41, T-42 | T-44, T-45 |
| FR-20 | T-40, T-41, T-42 | T-44, T-45 |
| FR-21 | T-40, T-41, T-42 | T-44, T-45 |
| FR-22 | T-42 | T-45 |

### 5.2 非功能需求

| NFR | 实现任务 | 测试任务 |
|---|---|---|
| NFR-01 | T-15, T-22 | T-34 |
| NFR-02 | T-02 | T-34 |
| NFR-03 | T-13, T-14 | T-32 |
| NFR-04 | T-14 | T-32, T-39 |
| NFR-05 | T-27 | T-39 |
| NFR-06 | T-12, T-24 | T-31, T-35 |
| NFR-07 | T-25, T-28 | T-37, T-38 |
| NFR-08 | T-01, T-29 | T-36, T-39 |
| NFR-09 | T-19, T-20 | T-35 |
| NFR-10 | T-01, T-08, T-13 | T-30, T-31, T-32, T-33 |
| NFR-11 | T-30–T-45 | T-30–T-45 |
| NFR-12 | T-02 | T-34 |
| NFR-13 | T-25 | T-39 |
| NFR-14 | T-08, T-17, T-42 | T-31, T-36, T-45 |
| NFR-15 | T-04, T-16, T-40 | T-33, T-44 |
| NFR-16 | T-14, T-24, T-40 | T-38, T-44 |
| NFR-17 | T-04, T-16 | T-33, T-36 |
| NFR-18 | T-25 | T-39 |
| NFR-19 | T-01, T-15 | T-30, T-34 |
| NFR-20 | T-19, T-20 | T-35 |

## 6. 风险与缓解

| 风险 | 影响 | 缓解 | 触发/回退 |
|---|---|---|---|
| B 站字段/错误码变化 | 解析/播放失败 | fixture + 真实样本；集中映射；`API_CHANGED` | S6 发现 → 修 adapter，必要时 CR |
| WBI/风控挑战 | API 不可用 | 可选 signer；不伪造；退避 | 真实 -412 → 补测/CR |
| 多P混合章节无真实样本 | 回退错误 | fixture 覆盖 D-01；S6 真实复核 | 找不到样本 → 记录限制，不阻塞单P |
| WebView2 缓存落盘 | 违反硬约束 | no-store + 清理 + S6 扫描 | 发现媒体 → 阻止发布，修清理/缓存策略 |
| 代理内存/abort 不稳 | 资源泄漏 | 流式/信号量/abort 测试 | P-12 复测失败 → 降低并发/CR |
| 凭据库不可用 | 登录失败 | 明确错误；匿名可用；DPAPI 备选需 CR | 失败 → 不降级明文 |
| Tauri E2E 驱动不稳 | 验收阻塞 | P-13 已通过；保留脚本化手动备选（CR） | 失败 → CR 替代 |
| 性能不达标 | 体验差 | 启动不联网/不预取/流式 | 复测 3 次；必要时优化/CR |
| 范围蔓延 | 延期 | §7 不做清单；CR | 新需求 → CR |

## 7. S4 门禁自检

| 检查 | 证据 | 结果 |
|---|---|---|
| 模块详细设计到文件/职责 | §2 | 通过 |
| 任务 T-xx 有依赖/DoD/需求 | §4 | 通过 |
| 每个 Must 有实现+测试任务 | §5 | 通过 |
| 任务依赖无环 | §4.3 | 通过 |
| 测试计划覆盖 AC/CR-02 | `docs/13-test-plan.md` | 通过 |
| CR-04 任务/接口/数据/UI 落点 | T-40～T-45；`docs/06` §2/§5/§7；`docs/07` §3.1；`docs/11` §5.6～§5.8 | 通过（人工 B-13～B-15 待 S6） |
| UI 轻量设计完成 | `docs/11-ui-design.md` | 通过 |
| 无生产代码 | 本阶段只有文档 | 通过 |

**S4 结论：详细设计/任务/测试计划通过（AI 自检 + QA 检查清单）；进入 S5（按 T-xx 实现）。**
