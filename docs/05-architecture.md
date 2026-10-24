# Chaptune（聆章）— S3 架构设计

- 文档版本：v0.1（S3 基线候选）
- 日期：2026-10-24
- 阶段：S3
- 状态：**S3 门禁通过**（AI 自检 + QA 检查清单；见 `docs/10-s3-gate-review.md`）
- 输入：`docs/01-requirements.md`（S1 基线）、`docs/02-traceability.md`、`docs/04-spike-results.md`（S2 条件通过）、`docs/change-requests.md`（CR-02）
- 说明：本文件只做架构与接口边界设计，不包含生产实现代码。所有外部系统行为以 S2 证据为限；未验证项按 CR-02 转入 S5/S6，不得写成已验证。

## 1. 设计目标与硬约束

### 1.1 目标

1. 把 Bilibili 视频的官方章节或分P呈现为虚拟曲目，只流式播放选中曲目的音频。
2. Windows 10/11 桌面优先；Tauri 2 + Rust + React/TypeScript/Vite。
3. 平台逻辑全部在适配器内；UI 不直接调用 Bilibili API；代理、存储、UI 不感知 Bilibili 字段。
4. 音频只在内存与流式传输中存在；不生成音频/视频文件，包括 WebView2 媒体缓存。
5. 凭据只在 Windows 安全存储；日志、SQLite、前端持久化、错误信息中不得出现 SESSDATA/Cookie/完整签名 URL。
6. 所有 Must 需求可追踪到设计落点、任务、测试；S3 不写代码，S5 才实现。

### 1.2 不可协商约束

| 约束 | 设计响应 |
|---|---|
| 只播放音频 | playurl 只选 `dash.audio[]`；代理只登记音频 URL；不创建 `<video>` |
| 不落盘 | 代理 no-store、流式转发；WebView2 缓存清理与 S6 扫描；无下载/导出入口 |
| 不绕过权限 | 只透传用户账户可见的响应；403/付费/地区/会员错误转为提示，不换号/不伪造 |
| 凭据不泄漏 | OS 凭据库；Cookie 只注入 Bilibili API host；媒体代理不携带 Cookie；日志统一脱敏 |
| 本地代理不可成为开放代理 | 随机端口、仅 loopback、能力 token、只 GET/HEAD、只访问已登记 URL |
| 请求纪律 | 一次用户动作一次解析；API 并发 ≤2；重试 ≤1 且退避 ≥1s；不预取下一首 |

## 2. 系统上下文

```mermaid
flowchart LR
  U[用户] --> UI[React UI<br/>WebView2]
  UI -->|Tauri command / event| APP[Tauri 壳 + 应用服务]
  APP --> AD[BilibiliAdapter<br/>SourceAdapter]
  APP --> ST[SQLite 元数据/设置]
  APP --> AV[Windows 凭据库<br/>keyring windows-native]
  APP --> PX[本地流代理<br/>127.0.0.1:随机端口]
  AD -->|HTTPS API| BAPI[Bilibili API]
  PX -->|HTTPS Range| BCDN[Bilibili 音频 CDN]
  UI -->|audio src| PX
  UI -.->|不直接访问| BAPI
  UI -.->|不直接访问| BCDN
```

- WebView2 只加载本地 Tauri 页面；音频 `<audio>` 指向 `http://127.0.0.1:{随机端口}/stream/{token}`。
- 代理只接受应用登记的不透明 token；不接受客户端传入的目标 URL。
- Cookie 只由适配器在 Bilibili API 请求中注入；媒体代理请求只带 Referer/User-Agent，不带 Cookie。

## 3. 模块与依赖方向

### 3.1 模块清单

| 模块/目录 | 职责 | 允许依赖 | 禁止 |
|---|---|---|---|
| `crates/core` | 领域类型、错误码、Track 生成规则、平台无关 trait | 仅通用库 | adapters/storage/proxy/UI/Tauri/Windows API |
| `crates/adapters` | `SourceAdapter` 定义、Bilibili URL/API/DASH/错误映射 | `core` | storage/UI/Tauri；不得写文件 |
| `crates/stream-proxy` | 通用本地 HTTP 流代理、Range、并发/内存上限、能力 token | 通用 HTTP/异步库 | `adapters`、Bilibili 字段、SQLite、UI |
| `crates/storage` | SQLite schema/迁移/事务/查询 | `core` | `adapters`、UI、平台 SDK |
| `crates/auth-vault` | OS 凭据库实现（Windows keyring） | `core` trait + `keyring` | `adapters`、storage、UI |
| `crates/app` | 用例编排、事务边界、代理注册、错误映射、设置 | `core` + 上述实现 crate | Tauri 类型（保持可单测） |
| `src-tauri` | Tauri 窗口、命令/事件、运行时配置、日志、生命周期、路径 | `app` | Bilibili 业务逻辑、SQL、代理内部 |
| `src`（前端） | 视图、播放器状态机、IPC 客户端、中文文案 | Tauri IPC / 浏览器 API | Bilibili host、WBI、Cookie、DASH、SQL |

### 3.2 依赖图

```text
core
├── adapters
├── storage
├── auth-vault
└── app ──> adapters, storage, auth-vault, stream-proxy
                     ▲
stream-proxy ────────┘（仅通用接口；app 负责错误映射）
src-tauri ──> app
src (TS) ──> Tauri commands/events only
```

规则：

1. `core` 不依赖任何本项目 crate；不出现 Windows 类型。
2. `adapters`、`storage`、`auth-vault` 之间不得互相依赖。
3. `stream-proxy` 不依赖 `adapters`；不出现 `bilibili`、`bvid`、`cid`、`dash` 等标识。
4. `src-tauri` 只做壳与 IPC 适配；业务用例在 `app`，可在无 Tauri 环境下测试。
5. 前端不得 import Rust crate；只通过 `src/lib/ipc.ts` 的类型化命令/事件。
6. 依赖图必须无环；S5 用 `cargo tree`/静态检查验证（AC-07/AC-20）。

### 3.3 运行时组件

| 组件 | 生命周期 | 关键状态 |
|---|---|---|
| `AppService` | 应用启动到退出 | adapter、store、vault、proxy handle、settings |
| `BilibiliAdapter` | 应用启动到退出 | API client、CookieProvider、可选 signer |
| `SqliteStore` | 启动打开/迁移，退出关闭 | `Mutex<Connection>`；WAL |
| `KeyringVault` | 启动到退出 | 只存一个 Bilibili Cookie 条目 |
| `StreamProxy` | 启动绑定随机端口，退出 shutdown | token 注册表、并发信号量、清理任务 |
| 前端播放器 | 单窗口 | 当前 track/token/audio 状态机 |

## 4. 启动、关闭与失败降级

### 4.1 启动顺序

1. 解析应用路径：`app_data_dir`（DB/日志）、`app_local_data_dir`（WebView2 用户数据）。
2. 初始化日志：控制台 + 滚动文件 + 脱敏层；安装 panic hook（脱敏）。
3. 打开 SQLite，执行迁移；失败则进入“只读错误”状态，窗口仍可打开并显示 `STORAGE_ERROR`。
4. 初始化 `KeyringVault`；不可用时登录功能禁用，匿名解析仍可用（如果网络/API 允许）。
5. 启动 `StreamProxy`：`TcpListener::bind("127.0.0.1:0")`；失败则播放禁用，库视图仍可用，显示 `PROXY_ERROR`。
6. 构建 `AppService`，注册 Tauri state；打开主窗口。
7. 前端启动后调用 `get_runtime_config` 获取代理 base URL 和可用性；读取库/设置；不自动发起 Bilibili 请求。

### 4.2 关闭顺序

1. 前端停止 audio、清空 src、释放当前 token（best effort）。
2. Tauri `ExitRequested`：`StreamProxy::shutdown()` 中止所有上游连接、清空 token。
3. 关闭 SQLite（WAL checkpoint）。
4. 清理 WebView2 媒体缓存目录（best effort；失败记录并在下次启动重试）。
5. 关闭日志 writer。

### 4.3 降级

| 失败 | 行为 |
|---|---|
| SQLite 打开/迁移失败 | 窗口可开；库/设置不可用；错误 `STORAGE_ERROR`；不自动删库 |
| 凭据库不可用 | 匿名可用；导入/登录按钮禁用；错误 `CREDENTIAL_STORE_ERROR` |
| 代理启动失败 | 解析/库可用；播放禁用；错误 `PROXY_ERROR` |
| 网络不可用 | 已存库可读；解析/播放报 `NETWORK_ERROR`；不清空数据 |
| WebView2 缓存清理失败 | 记录 warning；不阻止退出；S6 扫描确认无媒体 |

## 5. 关键设计决策（ADR 摘要）

### ADR-01 模块边界：core / adapters / proxy / storage / auth / app / shell

- **决定**：按 §3 分层；Bilibili 专有逻辑只在 `adapters`；代理通用；UI 只走 IPC。
- **理由**：满足 FR-15/NFR-10/AC-07/AC-20；便于 mock 与后续平台。
- **代价**：类型转换与 trait 对象增加少量样板。
- **验证**：S3 依赖图评审；S5/S6 静态检查。

### ADR-02 本地代理使用能力 token，而不是把目标 URL 暴露给前端

- **决定**：`register(upstream)` 返回随机 128-bit token；URL 为 `/stream/{token}`；注册表只在内存。
- **理由**：防止开放代理/SSRF；前端无法构造任意上游 URL；token 不可持久化。
- **代价**：切歌/重试要重新注册；token 失效需重新解析。
- **验证**：AC-11；S5 集成测试。

### ADR-03 随机端口 + `get_runtime_config` 命令

- **决定**：代理绑定 `127.0.0.1:0`；Tauri 命令返回 `proxyBaseUrl`/可用性；前端启动时读取。
- **依据**：P-08 已证明随机端口 `7974` + Rust 注入可播放/seek；本设计用命令替代 `eval`，S5 复测 CSP/CORS。
- **理由**：避免硬编码端口；不把端口写进前端构建产物；命令可测试。
- **验证**：AC-01/AC-11；S5 E2E。

### ADR-04 稳定 Track ID：确定性 UUID v5

- **决定**：`track_id = UUIDv5(CHAPTUNE_TRACK_NS, "{source}:{bvid}:{cid}:{strategy}:{start_ms}:{end_ms}")`；标题不参与。
- **理由**：同一内容重复解析 ID 稳定；标题变化不导致播放状态错乱；cid 避免同名分P冲突。
- **边界**：章节边界/时长变化会产生新 ID，这是内容变化，不是重复解析抖动。
- **验证**：AC-12；S5 storage 测试。

### ADR-05 只请求音频：playurl 选轨规则

- **决定**：只读 `dash.audio[]`；过滤 `mimeType` 为 `audio/mp4` 且 codec 以 `mp4a` 开头；按 bandwidth 降序选最高可用；无可用轨返回 `NO_AUDIO_TRACK`；绝不请求 `dash.video[]`。
- **依据**：P-03 的 30216/30232/30280 三条 AAC/fMP4。
- **未验证**：更多码率/会员轨；S4/S6 扩展。
- **验证**：AC-02；S5 请求断言。

### ADR-06 凭据：Windows Credential Manager，显式 `windows-native`

- **决定**：`keyring = { version = "3", features = ["windows-native"] }`；service `com.chaptune.credentials`，user `bilibili-cookie`；存原始 Cookie 字符串；内存用 `secrecy::SecretString`。
- **依据**：P-09 跨进程写入/读取/更新/删除通过；默认 features 会退化为内存 mock。
- **禁止**：SQLite/配置/日志/前端 localStorage/崩溃信息。
- **验证**：AC-09；S5/S6。

### ADR-07 不落盘：no-store + 流式 + 缓存清理 + S6 扫描

- **决定**：代理响应加 `Cache-Control: no-store`/`Pragma: no-cache`；不写任何音频临时文件；WebView2 使用应用专属用户数据目录，退出/启动清理媒体缓存；S6 做文件系统与媒体签名扫描。
- **依据**：P-07 no-store 组与允许缓存组均未发现 B 站音频；标记检测有效。
- **限制**：清理是 defense-in-depth，不能替代 no-store；S6 soak 必须复测。
- **验证**：AC-02/05/15；S6。

### ADR-08 错误：稳定错误码 + 中文提示 + 可执行恢复

- **决定**：后端 `AppError { code, message, retryable, retryAfterMs?, detail? }`；`code` 为稳定枚举；`message` 为脱敏中文；`detail` 只允许非敏感诊断。
- **理由**：AC-10/QG-08；前端可映射/测试；不泄漏原始响应。
- **验证**：S5 故障注入；S6 真机。

### ADR-09 播放器状态机与可替换 seek 策略

- **决定**：前端显式状态机（idle/resolving/loading/playing/paused/ended/error）；`SeekStrategy` 接口默认 `DirectCurrentTimeSeek`；endMs 用 50ms 定时器 + `timeupdate` 双保险。
- **理由**：FR-09 要求 seek 可替换；AC-03 要求 ≤250ms 边界；便于单测。
- **验证**：S5 Vitest + S6 E2E。

### ADR-10 SQLite：WAL、事务性整表替换 Track、无敏感列

- **决定**：`videos`/`tracks`/`settings` 三表；解析事务内 upsert video、delete 该 video 的旧 tracks、插入新 tracks；WAL + foreign_keys；迁移用 `PRAGMA user_version`。
- **理由**：幂等、无孤儿、ID 稳定；简单可靠。
- **验证**：AC-12；S5 storage 集成测试。

## 6. 错误模型（摘要）

完整签名见 `docs/06-interfaces.md`。稳定错误码：

`INVALID_URL`、`UNSUPPORTED_URL`、`VIDEO_NOT_FOUND`、`ACCESS_DENIED`、`AUTH_REQUIRED`、`AUTH_EXPIRED`、`SIGNATURE_FAILED`、`RISK_CONTROL`、`STREAM_EXPIRED`、`NO_AUDIO_TRACK`、`API_CHANGED`、`NETWORK_ERROR`、`RATE_LIMITED`、`PROXY_ERROR`、`STORAGE_ERROR`、`CREDENTIAL_STORE_ERROR`、`PLAYBACK_ERROR`、`INVALID_COOKIE`、`PLATFORM_ERROR`、`INTERNAL_ERROR`。

- 已知观察：`-101`（未登录）、`-352`（风控）、`-400`、`-404`、Range `416`、并发 `429`（P-01/P-11/P-12）。
- 权限/付费/地区、真实 `403/410/412`、WBI 挑战：按 CR-02 在 S5/S6 补测；未知码不臆造语义，落 `PLATFORM_ERROR` 并保留数字码。
- 错误信息不得包含 Cookie、完整 URL、签名 query、原始大段响应。

## 7. 安全边界

| 边界 | 规则 |
|---|---|
| WebView2 → Tauri | 只暴露白名单命令；无 shell/fs/http 插件；CSP 最小化 |
| UI → 代理 | 只拿到 `127.0.0.1` token URL；不能传任意目标 URL |
| 代理 → CDN | 只 GET/HEAD；只访问注册的 HTTPS URL；不跟随重定向；剥离 Set-Cookie/Content-Disposition |
| 适配器 → API | Cookie 只注入 `api.bilibili.com`；HTTPS；禁止重定向；日志只记 host/路径前缀 |
| 适配器 → 媒体 | `AudioStreamDescriptor` 不含 Cookie/Authorization；只带 Referer/UA |
| 存储 | 无 Cookie/流 URL 列；DB 文件权限随用户；不写音频 |
| 日志 | 统一脱敏；不记录 header/query；panic hook 脱敏 |

## 8. S3 门禁自检

| 门禁项 | 证据 | 结果 |
|---|---|---|
| 架构、模块边界、依赖方向完整 | 本文 §3；`docs/06-interfaces.md` | 通过（自检） |
| SourceAdapter/代理/存储/认证接口有签名与错误分支 | `docs/06-interfaces.md` | 通过（自检） |
| 数据模型、迁移、事务、ID 稳定性 | `docs/07-data-model.md` | 通过（自检） |
| 主/异常时序完整 | `docs/08-sequences.md` | 通过（自检） |
| 非功能（安全/日志/不落盘/代理/性能/可测试性） | `docs/09-nonfunctional-design.md` | 通过（自检） |
| 每个 Must 需求有设计落点 | `docs/02-traceability.md` §7 | 通过（自检） |
| 未验证外部事实有明确验证计划 | CR-02 + S4/S6 清单 | 通过（条件） |
| 无生产代码 | 本阶段只写文档 | 通过 |

**S3 结论：设计基线通过（AI 自检 + QA 检查清单）；进入 S4。**
