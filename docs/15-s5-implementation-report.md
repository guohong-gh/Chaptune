# Chaptune（聆章）— S5 实现报告

- 文档版本：v0.1
- 日期：2026-10-24
- 阶段：S5
- 状态：**实现与自测完成；S6 独立验收未完成；`CR-02` 仍开放；`0.1.0` 不可发布**
- 关联：`docs/02-traceability.md`、`docs/05-architecture.md`、`docs/06-interfaces.md`、`docs/12-s4-detailed-design.md`、`docs/13-test-plan.md`、`docs/change-requests.md`
- 说明：本报告记录 S5 的代码落点、测试证据、偏差和遗留条件；不替代 S6 的独立真机/账号/权限验收。

## 1. 结论摘要

S5 已按 S3 架构和 S4 任务实现 Windows MVP 主路径：

- Tauri 2 + Rust workspace + React/TypeScript/Vite 单窗口应用可启动、解析、播放、切歌、seek、自动下一段。
- Bilibili 适配器完成 BV URL 校验、`view` 元数据、`player/v2` 章节、`playurl` 最高码率 AAC/fMP4 音频选择；UI 不直接调用 B 站 API。
- 本地 Rust 流代理使用随机端口和 128-bit 能力 token，支持 Range/HEAD/416/CORS/取消/并发上限，不向客户端暴露上游签名 URL。
- SQLite 元数据/设置、Windows 凭据管理器 Cookie 存储、日志脱敏、WebView2 媒体缓存清理均已接线。
- 前端 24 个测试、Rust 65 个测试通过；Rust workspace 行覆盖率 86.00%，前端 81.38%，关键 crate 均 ≥80%。
- 本地已生成 NSIS 与 zh-CN MSI 安装包；NSIS 静默安装/启动/卸载冒烟已在本机通过；干净 Windows 10/11 VM 验收仍属 S6。

**发布结论：不发布。** `CR-02` 的真实登录过期、跨域 Cookie、私密/付费/地区、系统休眠、真实 403/410/412、权限/无音频/畸形 JSON/WBI、10 分钟不落盘 soak 尚未关闭。

## 2. 实现落点

| 模块 | 落点 | 说明 |
|---|---|---|
| 领域层 | `crates/core` | 类型、稳定 ID、错误码/中文消息、TrackBuilder 章节/分P/整段/混合/钳制 |
| 平台适配 | `crates/adapters` | BV URL、Bilibili API client、章节/分P、DASH 音频选择、Cookie 规范化、错误映射 |
| 流代理 | `crates/stream-proxy` | `127.0.0.1:0` 随机端口、token registry、Range/HEAD/416、CORS、并发/字节/空闲上限、取消、上游诊断 |
| 存储 | `crates/storage` | SQLite v1 迁移、WAL、事务性曲目替换、设置、历史；打开失败返回 `STORAGE_ERROR` |
| 凭据 | `crates/auth-vault` | `keyring/windows-native`，只存 OS 凭据库；测试使用独立 sentinel |
| 应用编排 | `crates/app` | 解析、库、播放准备/释放、认证、设置；不依赖 Tauri |
| Tauri 接线 | `src-tauri` | 12 个命令、`playback://stream-error` 事件、日志、缓存清理、启动/退出 |
| 前端 | `src` | 单窗口中文 UI、库/曲目/播放条/账户抽屉、播放器状态机、自动下一段、错误恢复 |

### 2.1 关键实现约束

- 每次播放/切歌都重新解析音频 descriptor，不持久化签名 URL。
- 只选择最高码率 AAC/fMP4 音频；`playurl` 响应中的视频元数据存在不等于请求视频媒体。
- 代理只接受已登记 token；未知 token 404、非 GET/HEAD 405、非法 Range 416、并发超限 429。
- 代理固定 HTTP/1.1 + TCP no-delay。原因是 S5 复测中 B 站媒体 CDN 偶发 HTTP/2 流在数 KiB 后重置，表现为 `NETWORK_ERROR` 或 seek 后 `readyState=1` 卡住；固定 HTTP/1.1 后连续 6 次原生 E2E 通过。
- 媒体错误只在 `audio.error` 存在且事件属于当前 stream token 时处理，避免旧事件清空新流。
- 自动下一段使用一次性 `advanced` guard，旧 `timeupdate` 回调不能连续跳过多段。
- 日志默认过滤为 `info,chaptune=debug,keyring=warn`；代理日志只记录状态、Range、字节数、Content-Encoding、错误类别，不记录签名 URL。

## 3. T-01–T-39 状态

状态口径：**完成** = 代码/测试/文档已落并有本地证据；**部分** = 主路径完成但 DoD 中仍有 S6 项；**待 S6** = 依赖真实账号/真机/性能/独立复核。

| 任务 | 状态 | 证据/说明 |
|---|---|---|
| T-01 workspace/Tauri/React | 完成 | `Cargo.toml`、`package.json`、`src-tauri/tauri.conf.json`；版本 0.1.0；启动 E2E |
| T-02 日志/脱敏/滚动/panic | 完成 | `src-tauri/src/logging.rs` 15 个测试；5×5 MiB/7 天；日志哨兵 0 |
| T-03 路径/运行时配置 | 完成 | `get_runtime_config`；随机端口；app_data/app_local/log |
| T-04 SQLite schema/迁移 | 完成 | `crates/storage` 迁移/幂等/事务/完整性测试 |
| T-05 core 类型/错误/ID | 完成 | `crates/core`；稳定 UUID v5；中文错误消息 |
| T-06 TrackBuilder | 完成 | 章节/分P/整段/混合/钳制 fixture；无填充 Track |
| T-07 URL/BV 校验 | 完成 | 合法/非法/b23/大小写/空白测试；无网络 |
| T-08 API client | 完成 | 并发 2、一次重试、超时、Cookie 仅 API host、无重定向 |
| T-09 `view` 元数据 | 完成 | 4/4 元数据 fixture；核心字段校验 |
| T-10 章节映射/降级 | 完成 | `type=2` 秒→ms；探测失败 warning 不阻塞 |
| T-11 `playurl` 选轨 | 完成 | 只 audio；最高 AAC；descriptor 校验 |
| T-12 错误映射 | 完成 | 表驱动；未知码；中文提示；不泄漏原始响应 |
| T-13 代理 registry/server/token | 完成 | 随机端口；未知 token 404；方法 405 |
| T-14 Range/HEAD/416/并发/abort | 完成 | Range 矩阵、HEAD、416、5 路并发、内存/取消测试；真实 Range/416 通过 |
| T-15 KeyringVault | 完成 | `windows-native`；跨进程 set/get/update/delete sentinel |
| T-16 解析/库/持久化 | 完成 | 解析+事务；离线库；无音频请求 |
| T-17 prepare/release/过期重解析 | 完成 | 每次解析；token；D-10 一次重试路径 |
| T-18 commands/events/错误序列化 | 完成 | 12 命令；`playback://stream-error`；无敏感字段 |
| T-19 前端 shell/IPC | 完成 | 单窗口、中文 UI、无直接 B 站 API |
| T-20 库/解析/曲目 UI | 完成 | 加载/空/错误/选中；键盘可达性测试 |
| T-21 播放器状态机 | 完成 | seek/end/auto-next/切歌；旧流释放；fake audio 测试 |
| T-22 账户抽屉 | 完成 | password 输入、不回显、导入/验证/清除 |
| T-23 设置持久化 | 完成 | 自动下一段默认 true；重启保留 |
| T-24 错误 UX/缓存清理 | 完成 | 错误码中文；无下载入口；启动/退出清理 |
| T-25 CI/文档/许可证 | 完成 | `.github/workflows/ci.yml`、README、CHANGELOG、CONTRIBUTING、MIT；CI 尚未在 GitHub 实跑 |
| T-26 mock 全链路 E2E | 部分 | 原生 tauri-driver 真实网络 E2E 连续 6 次通过；未实现 mock 全链路 3 次 |
| T-27 性能脚本/基准 | 待 S6 | 尚无启动/首帧/seek/代理开销 p95 脚本与参考机记录 |
| T-28 安全/日志/不落盘自动化 | 部分 | 哨兵/缓存/短时扫描通过；10 分钟 soak 与跨域自动化待 S6 |
| T-29 Windows 打包 | 完成（本机安装冒烟）/待 S6（干净 VM） | NSIS `聆章_0.1.0_x64-setup.exe`、MSI `聆章_0.1.0_x64_zh-CN.msi` 已生成；NSIS 静默安装→启动→正常关闭→卸载通过；未签名；干净 VM 安装/卸载待 S6 |
| T-30 core/ID/TrackBuilder 测试 | 完成 | 分支/边界/属性测试 |
| T-31 adapter 集成/fixture | 完成 | mock API；元数据/章节/DASH/错误映射 |
| T-32 proxy 集成/安全/上限 | 完成 | Range/SSRF/并发/内存/abort 测试 |
| T-33 storage 集成 | 完成 | 临时 DB；迁移/幂等/离线/ID 稳定/无孤儿 |
| T-34 auth/log 安全 | 完成 | 凭据库 sentinel；日志脱敏；无明文 |
| T-35 前端单测/组件/可访问性 | 完成 | 24 个测试；状态机/seek/end/UI/键盘 |
| T-36 mock E2E 3 次 | 部分 | 原生真实网络 E2E 6 次连续通过；mock 3 次待 S6 |
| T-37 真实网络/登录/CR-02 | 部分 | 公开视频解析/播放/seek 通过；登录过期/权限/地区/完整 Cookie 待 S6 |
| T-38 不落盘/安全/缓存扫描 | 部分 | 短时扫描 0 媒体/0 签名；10 分钟 soak 待 S6 |
| T-39 性能/覆盖率/干净构建/依赖 | 部分 | 覆盖率与 release 构建通过；性能 p95、CI 绿、依赖审计待 S6/S7 |

## 4. 测试与证据

### 4.1 静态与自动化

| 检查 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo test --workspace` | 65 个测试通过 |
| `npm run lint` | 通过 |
| `npm test` | 24 个测试通过 |
| `npm run build` | 通过 |
| `npm run coverage` | 前端 81.38% 行，≥60% |
| `cargo llvm-cov --workspace --summary-only` | Rust workspace 86.00% 行，≥70% |

关键 crate 行覆盖率：

| crate | 行覆盖率 | 目标 |
|---|---:|---:|
| `chaptune-core` | 94.49% | ≥80% |
| `chaptune-adapters` | 96.46% | ≥80% |
| `chaptune-stream-proxy` | 86.65% | ≥80% |
| `chaptune-storage` | 92.45% | ≥80% |

### 4.2 原生 E2E

环境：Windows 11 开发机、WebView2、`tauri-driver` + `msedgedriver`，测试视频 `BV1Xdnc6jEbL`（单 P、6 个官方章节），探针静音（`muted=true`、`volume=0`）。

连续 6 次通过步骤：

1. 启动应用，窗口标题“聆章”。
2. 输入 BV 链接并解析，得到 6 条章节音轨。
3. 播放第一条 `热梗是压缩包`；随机端口代理返回 200/206；`readyState=4`。
4. 在章节边界触发自动下一段，进入 `极度省力的“压缩包”`。
5. seek 到 70s；`currentTime` 达到目标且 `readyState≥2`。
6. 代理 Range 请求返回 `206`，`Content-Range: bytes 0-1023/9337139`、`Content-Length: 1024`、`Accept-Ranges: bytes`、`Content-Type: audio/mp4`。
7. 不可满足 Range 返回 `416`。
8. 截图并关闭窗口。

补充证据：

- 静音探针确认 `muted=true`、`volume=0`；没有可听播放。
- 正常 `CloseMainWindow` 后日志出现 `event="shutdown_complete"`。
- 退出后 `Default/Cache`、`Default/Code Cache`、`Default/GPUCache`、`Default/Media Cache` 均不存在。
- `%TEMP%` 未发现 `.mp4/.m4a/.aac/.mp3/.webm/.m4s` 媒体文件。
- 新日志段无 `SESSDATA`、`bili_jct`、`Authorization`、`deadline=`、`upsig=`、`w_rid=`、`token=` 或完整签名 URL；无依赖 TRACE 行。
- 截图：`C:\Users\34355\AppData\Local\Temp\opencode\chaptune-s5-e2e.png`（本机证据，不入库）。

### 4.3 打包

| 产物 | 路径 | 状态 |
|---|---|---|
| NSIS | `target/release/bundle/nsis/聆章_0.1.0_x64-setup.exe` | 已生成，未签名；本机静默安装/启动/卸载通过 |
| MSI | `target/release/bundle/msi/聆章_0.1.0_x64_zh-CN.msi` | 已生成，未签名，zh-CN codepage |

NSIS 冒烟：安装到 `%TEMP%\opencode\chaptune-install`（`/S /D=...`），启动安装后的 `chaptune.exe`，进程运行且窗口创建成功；`CloseMainWindow` 后日志出现 `shutdown_complete`；`uninstall.exe /S` 后安装目录被移除。该冒烟不替代干净 Windows 10/11 VM 验收。

SHA256：

- NSIS：`94DB378E87387247BA7A5B89DB49769979FF2D0B6A91A05D41C5E24C489788FB`
- MSI：`14E23B9376BCBEB442A99DDBFE0048D1BFA205F930B9A600B7F0B77B25D54ECA`

打包工具：NSIS 3.13、WiX 3.14.1；Tauri 工具缓存位于 `%LOCALAPPDATA%\tauri`。MSI 使用 `zh-CN` 语言以支持中文产品名；`en-US` 的 1252 codepage 会拒绝中文字符串。

## 5. 偏差与决策记录

| 项 | 决策 | 原因 |
|---|---|---|
| 媒体代理 HTTP 版本 | 固定 HTTP/1.1 | HTTP/2 在 B 站 CDN 偶发流重置/seek 卡住；HTTP/1.1 复测稳定 |
| MSI 语言 | `zh-CN` | 中文产品名在 en-US/1252 下无法链接 |
| 标识符 | 保留 `com.chaptune.app` | 保持既有 app-data 路径；接受 Tauri 的 `.app` 后缀警告 |
| E2E 自动下一段触发点 | 39.99s | 避免 39.5s 在缓冲时未达到 `endMs-80ms` 造成测试假失败 |
| 安装包 | 只本地验证 | `CR-02` 未关闭，禁止分发；干净 VM 安装/卸载待 S6 |

## 6. 遗留条件（S6 必须关闭）

以下条件仍阻止 `0.1.0` 发布，详见 `docs/change-requests.md` 与 `docs/13-test-plan.md` §7：

1. 真实 SESSDATA 过期/撤销与重新导入。
2. 跨域 Cookie 泄漏检查。
3. 私密/付费/地区限制样本，确认 `ACCESS_DENIED` 且不绕过。
4. 完整 Cookie 集合（不只 SESSDATA）的导入/验证/清除。
5. 系统休眠/恢复后的播放或明确错误。
6. 真实 403/410/412 与过期流一次重试，不循环。
7. 权限/无音频/畸形 JSON/WBI 错误映射。
8. 10 分钟播放/seek/切歌不落盘 soak。
9. P-02 多 P + 章节混合真实样本（目前仅 fixture）。
10. 干净 Windows 10/11 VM 的安装/卸载/启动冒烟（本机冒烟已通过）、性能 p95、CI 实跑与依赖审计。

## 7. 发布判定

- S5 实现：**通过自测**。
- S5 门禁：**条件通过**；S6 独立验收与 `CR-02` 关闭前不得发布。
- `0.1.0`：**禁止发布、打 tag、对外分发安装包**。
