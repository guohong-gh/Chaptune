# Chaptune（聆章）— S3 非功能设计

- 文档版本：v0.1（S3 基线候选）
- 日期：2026-10-24
- 阶段：S3
- 状态：**S3 门禁通过**（AI 自检 + QA 检查清单；见 `docs/10-s3-gate-review.md`）
- 关联：`docs/05-architecture.md`、`docs/06-interfaces.md`、`docs/07-data-model.md`、NFR-01～NFR-20
- 说明：本文件定义安全、日志、不落盘、代理、性能、可测试性、CI、平台与可访问性设计；不包含生产代码。

## 1. 安全设计

### 1.1 威胁模型（MVP）

| 威胁 | 影响 | 设计响应 |
|---|---|---|
| 本地恶意进程访问代理 | 读取音频流/消耗资源 | 仅 loopback；128-bit 能力 token；只 GET/HEAD；并发/内存上限 |
| 前端被注入/误用代理 | SSRF/开放代理 | 前端不能传目标 URL；只能拿注册 token；代理不解析用户 URL |
| Cookie 泄漏到日志/DB/前端 | 账号被盗 | OS 凭据库；不写 DB/日志/前端持久化；统一脱敏；测试哨兵 |
| Cookie 发往非 B 站域 | 跨域泄漏 | 只对 `api.bilibili.com` 注入；关闭重定向；媒体头禁止 Cookie |
| 下载/离线缓存音频 | 违反硬约束/版权风险 | 无下载入口；代理 no-store；WebView2 缓存清理；S6 扫描 |
| 绕过权限/付费/地区 | 合规风险 | 只透传用户可见响应；403/权限错误提示；不换号/不伪造 |
| 恶意 API 响应/超大字段 | 内存/UI DoS | 响应大小上限、字段类型校验、标题长度限制、错误脱敏 |
| 代理 416/429/5xx | 播放失败/资源耗尽 | 透传/映射；不无限重试；并发信号量 |
| SQLite 损坏/注入 | 数据丢失 | 参数化查询；事务；完整性检查；不拼接 SQL |

### 1.2 凭据生命周期

1. 用户输入 → 前端只在内存持有输入框值；提交后立即清空。
2. `normalize_credential` 校验 → `SecretCookie`。
3. `KeyringVault::set_cookie` 写入 Windows Credential Manager；不写文件。
4. 适配器每次 API 请求通过 `CookieProvider` 读取；只在构造 `Cookie` 头时 `expose()`。
5. 请求结束丢弃；不缓存到全局字符串（或使用 `SecretString`，不 Debug）。
6. 用户清除 → `delete_credential`；验证 `status=absent`。
7. 应用退出不删除（用户选择保留登录）；测试/探针后必须删除。

### 1.3 Cookie 注入边界

- 允许 host：`api.bilibili.com`（精确）。
- 禁止 host：`www.bilibili.com`、`*.bilivideo.com`、`*.bilivideo.cn`、任何第三方。
- `reqwest` 关闭自动重定向；若未来开启，必须重新验证跨域（CR-02）。
- 媒体代理的 `UpstreamDescriptor.headers` 禁止 `Cookie`/`Authorization`；代理注册时拒绝。
- 日志只记录 `cookie_present: bool`，不记录值/长度/前缀。

### 1.4 本地代理安全

- `TcpListener::bind("127.0.0.1:0")`；不绑定 `0.0.0.0`/IPv6。
- token：uuid v4（122 位 CSPRNG 随机）的小写 hex，32 字符；注册表内存；不持久化；不写日志。
- 路径白名单：`/stream/{token}`；其他 404；方法白名单 GET/HEAD；其他 405。
- 上游 URL 只来自适配器；`https`、无 userinfo/fragment；代理不跟随重定向。
- 请求头上限（建议 16 KiB）；URL 长度上限；拒绝超大 Range/非法头。
- 响应头白名单：`Content-Type`、`Content-Length`、`Content-Range`、`Accept-Ranges`、`Last-Modified`、`ETag`；剥离 `Set-Cookie`、`Location`、`Content-Disposition`。
- CORS：只允许 Tauri origin；不使用 `*`；不启用 credentials。
- 并发 4、单流 64 MiB、总 128 MiB、空闲 30s；超限 429/拒绝，不无限排队。
  （单流上限从早期的 8 MiB 放宽：单个音频流常 300–400 MB，8 MiB 会让 WebView 每 8 MB 被掐断一次、表现为播放中途卡住。上限的作用是兜底防滥用，不是限制正常播放。）
- 客户端断开/释放 → abort 上游；退出 shutdown 全部。

### 1.5 WebView2 / CSP

生产 CSP（Tauri 2，Windows）：

```text
default-src 'self';
script-src 'self';
style-src 'self' 'unsafe-inline';
img-src 'self' data:;
media-src 'self' http://127.0.0.1:*;
connect-src ipc: http://ipc.localhost http://127.0.0.1:*;
object-src 'none';
base-uri 'none';
frame-ancestors 'none';
```

- 不使用 `unsafe-eval`；不使用远程脚本/字体/图片。
- 开发模式单独允许 Vite dev server（`http://localhost:1420`），生产 CSP 收紧。
- 前端不启用 `dangerouslySetInnerHTML`；错误/标题按文本渲染。
- Tauri capabilities 只暴露本文命令；不启用 shell/fs/http/dialog 等非必要插件。
- 代理 CORS 允许 `http://tauri.localhost`/`https://tauri.localhost`；P-08 已观察 Tauri origin。

## 2. 日志与可观测性

### 2.1 日志目标

| 目标 | 设计 |
|---|---|
| 可诊断 | 事件名、错误码、阶段、host、路径前缀、Range、耗时、字节数、并发数、策略 |
| 不泄漏 | 统一脱敏；不记录 header/query/Cookie/完整 URL；panic hook 脱敏 |
| 可轮转 | 5 个文件 × 5 MiB，保留 7 天；可配置但需测试 |
| 可测试 | 注入哨兵；自动断言 0 次出现；日志文件扫描 |

### 2.2 事件字段

允许：

```text
event, level, timestamp, trace_id, error_code, phase,
host, path_prefix, http_status, range, bytes, duration_ms,
strategy, page_no, track_id, proxy_concurrency, retry_count,
cookie_present, auth_is_login
```

禁止：

```text
Cookie, SESSDATA, Authorization, full_url, query, signature,
w_rid, wts, deadline, upsig, token, upstream_url, response_body
```

- `track_id` 是 UUID，不含敏感信息；`trace_id` 随机。
- 标题只记录长度/是否有值，不记录全文。
- 错误只记录 code/HTTP 状态/阶段/trace_id；不记录原始 `message`/HTML。
- `host` 只记录注册/请求 host；`path_prefix` 固定为 `/x/web-interface/view`、`/x/player/v2`、`/x/player/playurl`、`/x/web-interface/nav` 或 `/stream`。

### 2.3 脱敏层

- 所有日志经过 `RedactionLayer`/`MakeWriter` 包装，而不是只靠调用方自觉。
- 规则（大小写不敏感）：
  - `SESSDATA=...`、`bili_jct=...`、`Cookie: ...`、`Authorization: ...` → `<redacted>`。
  - 任意 `https?://...` 带 query → `scheme://host/path`（丢弃 query/fragment）。
  - `w_rid`、`wts`、`deadline`、`upsig`、`sign`、`token` 参数 → `<redacted>`。
  - `SESSDATA_TEST_SENTINEL` 等测试哨兵 → `<redacted>`。
- 结构化字段与消息文本都经过同一脱敏函数；`Debug` 输出不得直接进日志。
- panic hook：记录 `event=panic`、位置、脱敏消息；不打印参数/完整 backtrace 中的敏感值。
- 前端：不 `console.log` 原始错误/URL/Cookie；只记录 `code`/`traceId`；生产关闭 debug 日志。

### 2.4 轮转与保留

- 自定义 `RollingFileWriter`：单文件 5 MiB，最多 5 个，按天检查保留 7 天；启动/写入时清理过期文件。
- 写入失败不得导致应用崩溃；降级为控制台 + 内存计数，记录一次 warning。
- 日志目录 `{app_log_dir}`；文件名 `chaptune.log`、`chaptune.1.log`…；不写音频。
- 测试：写满触发轮转；超过 7 天文件被清理；哨兵不出现。

### 2.5 指标（本地，不上传）

- 内存计数器：API 请求数/重试数、代理活跃/拒绝数、字节数、错误码计数。
- 可选日志摘要；不接遥测/分析/第三方崩溃上报（NFR-07）。
- S6 可导出脱敏诊断摘要（事件/计数/版本），不含 URL/Cookie。

## 3. 不落盘（No Audio at Rest）

### 3.1 分层防线

| 层 | 措施 |
|---|---|
| 适配器 | 不写文件；不把响应体保存；只解析 JSON 元数据 |
| 代理 | 流式转发；不创建临时文件；`Cache-Control: no-store`/`Pragma: no-cache` |
| WebView2 | 应用专属用户数据目录；媒体响应 no-store；退出/启动清理缓存 |
| 应用 | 无下载/导出/离线缓存入口；无 `Content-Disposition` |
| 测试 | 播放前后扫描应用数据、TEMP、WebView2 缓存；媒体签名检测 |

### 3.2 WebView2 缓存清理

- 用户数据目录：`{app_local_data_dir}/EBWebView`（由 Tauri/WebView2 使用）。
- 清理目标（存在才删）：`Default/Cache`、`Default/Code Cache`、`Default/GPUCache`、`Default/Media Cache`（如存在）。
- 时机：优雅退出后；下次启动可重试；清理失败只 warning，不阻止退出。
- 不删除：`Local Storage`、`IndexedDB`、DB、日志、用户文件。
- 清理是 defense-in-depth；**不能替代** no-store；S6 必须做 10 分钟播放/seek/切歌扫描。
- P-07 已观察 no-store 组 118 个缓存文件无媒体签名；允许缓存组也无；S6 soak 复测。

### 3.3 静态与运行时检查

- 静态：`stream-proxy`/`adapters` 不得出现 `File::create`、`std::fs::write`、`tempfile`、`Content-Disposition`。
- 运行时：代理响应头断言 no-store；文件系统快照前后差异；媒体签名扫描（`ftyp`、`moov`、ADTS 同步字）。
- 断网播放已解析曲目：必须失败，不得使用本地音频缓存（AC-15）。

## 4. 本地流代理设计

### 4.1 并发与内存

- 全局信号量 4；获取失败立即 429 + `Retry-After: 1`，不无限排队。
- 流式 chunk 64 KiB；单流/总预算用于限制内部队列，不把完整响应读入内存。
- 每流最多一个在途 chunk；客户端慢时背压到上游；不额外缓存。
- 空闲 30s 回收；活动连接不回收；释放/断开立即 abort。
- 退出：shutdown 广播，abort 所有上游，清空注册表。

### 4.2 Range 与响应

- 透传 `Range`；上游 206/416 原样；`Content-Range`/`Content-Length`/`Accept-Ranges` 保留。
- 后缀/越界 Range 按上游 416，不自行拼接（P-06）。
- `HEAD` 转发，不返回 body；保留长度/范围头。
- `Content-Type` 规范化为 `audio/mp4`；上游 `application/octet-stream` 不改前端判断。
- 响应加 `Cache-Control: no-store`、`Pragma: no-cache`；不返回 `Content-Disposition`。
- 403/410/412/404/416/429/5xx → `UpstreamStatusSink`；app 映射错误事件。
- 5xx 对前端返回 502（不暴露上游细节）；403/410/412/416/429 可透传状态。

### 4.3 安全

- 只 loopback；随机端口；token 128-bit；未知 token 404；方法 405。
- 不跟随重定向；只 https 上游；无 userinfo/fragment。
- 注册时拒绝 Cookie/Authorization；响应剥离 Set-Cookie/Location。
- CORS 仅 Tauri origin；不启用 credentials。
- 请求头/URL 长度限制；超限 400/414；不解析用户目标 URL。

## 5. 性能设计

| 指标 | 目标 | 设计 |
|---|---|---|
| 冷启动到可交互 | ≤3s p95（5 次） | 启动不请求网络；迁移轻量；库查询索引；代理绑定快 |
| 点击到首帧音频 | ≤5s p95（10 次，20Mbps） | 一次 playurl；不预取；代理直通；`<audio>` 直接播放 |
| seek 生效 | ≤2s p95（10 次） | `DirectCurrentTimeSeek`；Range 206；P-04 误差 0.163s |
| 代理首字节开销 | ≤100ms p95（本地 mock） | 流式转发；无整段缓冲；连接复用；chunk 64 KiB |
| 内存 | 有界 | 4 路/64 MiB/128 MiB；单 token 缓存窗口 16 MiB × 最多 8 条 = 128 MiB 上界；不缓存完整响应 |
| 日志 | 有界 | 5×5 MiB/7 天；异步 writer |

- 启动顺序：日志 → DB → vault → proxy → 窗口；网络延迟不阻塞启动。
- 解析：API 并发 2；一次用户动作一次序列；章节探测失败局部降级。
- 播放：每次解析流；不后台刷新；不预取；不轮询。
- 性能测试记录机器/网络/WebView2/样本；不达标重测 3 次并记录分布（QG-09）。

## 6. 可靠性、错误与恢复

- 所有 Tauri 命令返回 `Result<T, AppError>`；前端无未处理 Promise rejection。
- 错误码稳定；中文提示；`traceId` 可诊断；原始响应不展示。
- 重试：网络/5xx 最多 1 次、退避 ≥1s；认证/权限/字段变化不自动重试；流过期只手动一次。
- 代理/DB/凭据库失败降级，不崩溃/白屏；库视图优先可用。
- SQLite 事务回滚；迁移失败不删库；完整性检查。
- 网络中断：库保留；播放报 `NETWORK_ERROR`；恢复后可重试。
- 旧流中止：切歌/停止/退出立即 abort；不重叠播放。
- 播放器 seek 超时 2s → `PLAYBACK_ERROR`；不无限等待。

## 7. 可测试性与质量

### 7.1 接缝

| 接缝 | 测试替身 |
|---|---|
| `SourceAdapter` | mock adapter（固定 ResolvedVideo/错误） |
| `MetadataStore` | 临时 SQLite（真实迁移） |
| `CredentialStore` | in-memory sentinel vault |
| `StreamProxy` 上游 | mock HTTP server（Range/403/410/412/429/慢流） |
| `Clock`/TTL | 注入时间或 `tokio::time::pause` |
| 前端播放器 | fake audio + fake timers；纯状态机 |
| Tauri IPC | contract tests/类型快照 |

### 7.2 覆盖率与测试层级

- Rust 行覆盖 ≥70%；core/adapters/stream-proxy/storage 关键模块 ≥80%。
- 前端播放器/状态/关键组件 ≥60%。
- 关键错误分支、日志脱敏、Range、endMs 边界必须有显式测试，不能只靠总覆盖率。
- 单元：URL/章节/DASH/错误映射/状态机/脱敏。
- 集成：adapter+mock API、proxy+mock CDN、storage+临时 DB、auth sentinel。
- E2E：tauri-driver + msedgedriver（P-13 已通过）；mock 全链路 3 次 + 真机冒烟。
- 真实网络：S6 用公开样本 + 登录样本；受限样本按 CR-02 补测。

### 7.3 日志/安全测试

- 注入 `SESSDATA_TEST_SENTINEL`、`Cookie: ...`、完整签名 URL、Authorization；执行解析/播放/失败/重试/切歌/重启；断言控制台/文件/前端 0 次。
- 静态扫描：repo 无真实 Cookie/完整 URL；日志格式无敏感字段。
- 凭据库：写入/跨进程读取/更新/删除；重启可读；删除后 absent。
- 跨域：代理/适配器重定向测试断言不携带 Cookie（S5/S6）。

## 8. CI/CD 与构建

- 本仓库不接入自动 CI，本地一键校验脚本 `scripts/local-check.mjs` 串行执行并汇总结果：
  - 前端：`npm run lint`、`npm test`、`npm run coverage`（语句/行 ≥60%）、`npm run build`
  - Rust：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`
- 可选（Should，脚本不强制）：Prettier、secret scanning、`cargo deny`/`npm audit`。
- 版本一致性：版本在根 `Cargo.toml` 的 `[workspace.package]` 维护，与 `package.json`、`tauri.conf.json` 同步。
- 干净构建 ≤30 分钟（QG-11）；README 步骤可复现。
- 不接遥测/第三方崩溃上报；依赖许可证 OSI。

## 9. 平台与可移植性

- Windows 10 21H2+/11 x64；WebView2 Runtime；Tauri 2。
- `auth-vault` Windows 实现用 `keyring/windows-native`；其他平台后续 `apple-native`/`sync-secret-service`。
- 路径/窗口/凭据库在平台层；core 无 Windows 类型。
- `stream-proxy` 通用；`adapters` 只 Bilibili；未来平台新增 adapter，不改 proxy/storage/UI 契约。
- 不交付浏览器版；不做 macOS/Linux 安装包（NFR-08/NFR-19）。

## 10. 可访问性与本地化

- 核心操作键盘可达：URL 输入、解析、曲目选择、播放/暂停、上一首/下一首、设置。
- 焦点可见；按钮/输入有 `aria-label`/`label`；错误用 `role=alert`；进度用 `aria-valuenow`。
- 对比度满足 WCAG 2.1 AA 基本要求（Should；S6 记录）。
- 所有用户可见文案简体中文；错误码/日志事件名英文。
- 标题过长用 CSS 省略/换行，不破坏布局；不把标题当 HTML。

## 11. 隐私与网络出口

- 外部 host 仅 Bilibili API/CDN；本地仅 127.0.0.1；无遥测/分析/广告/第三方崩溃上报。
- 不上传音频/曲目/账号数据；日志本地。
- 依赖审计确认无埋点 SDK；S6 网络捕获验证（AC-19）。
- 系统代理：默认不主动使用第三方代理；若用户环境需要代理，MVP 不承诺；不得把 Cookie 发给代理外的第三方。

## 12. CR-02 条件的非功能落点

| 条件 | S5 设计/测试 | S6 验收 |
|---|---|---|
| SESSDATA 过期/撤销 | mock `-101` 分支；真实过期样本补测 | AC-09/AC-10 |
| 跨域 Cookie | 代理/适配器重定向单测；host 白名单静态检查 | 真实/受控重定向 |
| 私有/付费/地区权限 | mock 错误码；UI 提示；不绕过 | 真实受限样本 |
| 系统休眠/恢复 | 播放器状态机/可见性处理 | 真机休眠 |
| CDN 403/410/412 | mock CDN + 代理事件 | 真实过期流/受控样本 |
| P-07 soak | 10 分钟播放/seek/切歌 | 文件/缓存扫描 |
| P-11 字段变化 | fixture/故障注入 | 真实/受控响应 |

- 任何一项未关闭，S6 不得判 `0.1.0` 通过；不得静默降级/口头豁免。
