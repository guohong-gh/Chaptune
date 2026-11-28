# Chaptune（聆章）— S5 实现报告

- 文档版本：v0.2
- 日期：2026-10-26
- 阶段：S5（S6 进展追加）
- 状态：**实现与自测完成；S6 独立验收进行中；`CR-02` 仍开放；`0.1.0` 不可发布**
- 关联：`docs/02-traceability.md`、`docs/05-architecture.md`、`docs/06-interfaces.md`、`docs/12-s4-detailed-design.md`、`docs/13-test-plan.md`、`docs/change-requests.md`
- 说明：本报告记录 S5 的代码落点、测试证据、偏差和遗留条件；§4.4 追加 S6 的本机 soak、性能、依赖审计、无安装诊断与跨域 Cookie 哨兵证据；不替代 S6 的独立真机/账号/权限验收。
- 2026-11-27 历史快照注记：本报告写于 S5/S6 阶段，正文中“CI 实跑”门禁已随 `.github/workflows` 删除而失效；现行校验入口为 `node scripts/local-check.mjs`（CR-08 自用构建）。

## 1. 结论摘要

S5 已按 S3 架构和 S4 任务实现 Windows MVP 主路径：

- Tauri 2 + Rust workspace + React/TypeScript/Vite 单窗口应用可启动、解析、播放、切歌、seek、自动下一段。
- Bilibili 适配器完成 BV URL 校验、`view` 元数据、`player/v2` 章节、`playurl` 最高码率 AAC/fMP4 音频选择；UI 不直接调用 B 站 API。
- 本地 Rust 流代理使用随机端口和 128-bit 能力 token，支持 Range/HEAD/416/CORS/取消/并发上限，不向客户端暴露上游签名 URL。
- SQLite 元数据/设置、Windows 凭据管理器 Cookie 存储、日志脱敏、WebView2 媒体缓存清理均已接线。
- 前端 41 个测试、Rust 78 个测试通过；Rust workspace 行覆盖率 83.07%（core 93.42%、adapters 93.51%、stream-proxy 87.48%、storage 90.28%、app 84.18%、auth-vault 85.00%），前端 80.81%（App.tsx 66.33%），关键 crate 均 ≥80%。
- 本地已生成 NSIS 与 zh-CN MSI 安装包；2026-10-26 旧包 NSIS 静默安装/启动/卸载冒烟已在本机通过；2026-10-27 CR-04 后候选包已重建但未重新冒烟；干净 Windows 10/11 VM 验收仍属 S6。
- 10 分钟 soak 已在本机完成：41 个采样、17 次 seek、7 次切歌；2 次视频结束 `ended` 与 2 次结束前暂停恢复为预期行为；0 次代理上游失败/流错误/panic；退出后媒体缓存目录与 TEMP 媒体文件均为 0。
- 性能基线 2026-10-26 重建后采样 25 次全部成功：启动 p95 1026ms、首帧 p95 803ms、seek p95 538ms 均达标；本机代理纯开销 p95 约 0.66ms 达标。旧 44 次基线的 seek 长尾已定位为 mcdn 响应头延迟，并通过官方 backupUrl 镜像偏好 + 回退修复。
- 上一轮 Mock 全链路 E2E 连续 3 次通过（debug-only、无真实网络/Cookie/媒体文件，CR-04 前）；真实网络 E2E 连续 6 次通过。

**发布结论：不发布。** `CR-02` 的真实账号跨域/完整 Cookie（代理/媒体哨兵已通过；真实账号登录/解析/播放/自动下一段已补证，见 §4.4.7；SESSDATA 过期/撤销已由用户本机确认，条件通过）、私密/付费/地区（无样本/地区未测）、系统休眠、真实 403/410/412、权限/无音频/畸形 JSON/WBI 尚未完全关闭；CR-04 的收藏/歌单/重命名/队列自动化已通过，但人工 B-13～B-15 未执行；干净 VM 与 CI 实跑仍未完成。

## 2. 实现落点

| 模块 | 落点 | 说明 |
|---|---|---|
| 领域层 | `crates/core` | 类型、稳定 ID、错误码/中文消息、TrackBuilder 章节/分P/整段/混合/钳制 |
| 平台适配 | `crates/adapters` | BV URL、Bilibili API client、章节/分P、DASH 音频选择、Cookie 规范化、错误映射 |
| 流代理 | `crates/stream-proxy` | `127.0.0.1:0` 随机端口、token registry、Range/HEAD/416、CORS、并发/字节/空闲上限、取消、上游诊断 |
| 存储 | `crates/storage` | SQLite v1→v2 迁移、WAL、事务性曲目替换、设置、历史；`saved_tracks`/`playlists`/`playlist_items`；收藏/重命名/歌单/重解析调和；打开失败返回 `STORAGE_ERROR` |
| 凭据 | `crates/auth-vault` | `keyring/windows-native`，只存 OS 凭据库；测试使用独立 sentinel |
| 应用编排 | `crates/app` | 解析、库、播放准备/释放、认证、设置；不依赖 Tauri |
| Tauri 接线 | `src-tauri` | 23 个命令、`playback://stream-error` 事件、日志、缓存清理、启动/退出 |
| 前端 | `src` | 单窗口中文 UI、侧栏、库/收藏/歌单、曲目行操作、重命名/加入歌单对话框、播放条/账户抽屉、活动队列、播放器状态机、自动下一段、错误恢复 |

### 2.1 关键实现约束

- 每次播放/切歌都重新解析音频 descriptor，不持久化签名 URL。
- 只选择最高码率 AAC/fMP4 音频；`playurl` 响应中的视频元数据存在不等于请求视频媒体。
- 代理只接受已登记 token；未知 token 404、非 GET/HEAD 405、非法 Range 416、并发超限 429。
- 代理固定 HTTP/1.1 + TCP no-delay。原因是 S5 复测中 B 站媒体 CDN 偶发 HTTP/2 流在数 KiB 后重置，表现为 `NETWORK_ERROR` 或 seek 后 `readyState=1` 卡住；固定 HTTP/1.1 后连续 6 次原生 E2E 通过。
- 媒体错误只在 `audio.error` 存在且事件属于当前 stream token 时处理，避免旧事件清空新流。
- 自动下一段使用一次性 `advanced` guard，旧 `timeupdate` 回调不能连续跳过多段。
- 日志默认过滤为 `info,chaptune=debug,keyring=warn`；代理日志只记录状态、Range、字节数、Content-Encoding、错误类别，不记录签名 URL。

## 3. T-01–T-45 状态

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
| T-26 mock 全链路 E2E | 完成（CR-04 前证据） | 新增 debug-only `--mock-e2e` + `scripts/mock-e2e.mjs`；CR-04 前连续 3 次通过，解析 3 段、播放、seek、自动下一段、切歌、关闭；全程无真实网络/Cookie，音频探针 `muted=true`、`volume=0`；见 §4.4.5；CR-04 后未复跑 |
| T-27 性能脚本/基准 | 完成 | `scripts/performance-smoke.mjs` 25 次新样本（release）：启动 p95 1026ms、首帧 p95 803ms、seek p95 538ms、代理 Range 总往返 p95 233ms（含 CDN）、代理纯开销 p95 约 0.66ms；seek 0/25 超过 2s；`docs/evidence/s6-performance/summary.json`；见 §4.4.2/§4.4.6 |
| T-28 安全/日志/不落盘自动化 | 部分（soak/扫描完成；跨域真机待 CR-02） | 10 分钟 soak 完成；退出后 WebView2 四个媒体缓存目录缺失、TEMP 无媒体、日志无敏感串；跨域 Cookie 真机检查仍待 S6 |
| T-29 Windows 打包 | 部分（旧包本机冒烟；CR-04 候选待冒烟）/待 S6（干净 VM） | 2026-10-27 CR-04 后重建候选 NSIS `聆章_0.1.0_x64-setup.exe`、MSI `聆章_0.1.0_x64_zh-CN.msi`（未重新安装冒烟）；2026-10-26 旧包 NSIS 静默安装→启动→正常关闭→卸载通过，退出后 4 个缓存目录为 0；未签名；干净 VM 安装/卸载待 S6 |
| T-30 core/ID/TrackBuilder 测试 | 完成 | 分支/边界/属性测试 |
| T-31 adapter 集成/fixture | 完成 | mock API；元数据/章节/DASH/错误映射 |
| T-32 proxy 集成/安全/上限 | 完成 | Range/SSRF/并发/内存/abort 测试；新增 412 映射、CDN 备份回退与本地 Range 开销 p95<100ms 断言；代理覆盖率 87.48% |
| T-33 storage 集成 | 完成 | 临时 DB；迁移/幂等/离线/ID 稳定/无孤儿 |
| T-34 auth/log 安全 | 完成 | 凭据库 sentinel；日志脱敏；无明文 |
| T-35 前端单测/组件/可访问性 | 完成 | 41 个测试；状态机/seek/end/UI/键盘/收藏/歌单/重命名边界/播放条原名/队列/首段上一段回到开头/下一首播放前不预取 |
| T-36 mock E2E 3 次 | 部分（CR-04 前通过；本轮未复跑） | 原生真实网络 E2E 6 次连续通过；mock 全链路 3/3 通过（CR-04 前），见 §4.4.5；CR-04 后缺 `msedgedriver` |
| T-37 真实网络/登录/CR-02 | 部分 | 公开视频解析/播放/seek 通过；真实账号登录/解析/播放/自动下一段通过，媒体上游无 Cookie；SESSDATA 过期/撤销用户本机确认（条件通过）；私密/付费/地区（无样本/未测）、权限、完整 Cookie/重定向待 S6 |
| T-38 不落盘/安全/缓存扫描 | 完成（本机） | 10 分钟 soak 后 `mediaFiles=[]`、`existingCacheDirs=[]`、`secretPatterns=[]`；`shutdown_complete`；干净 VM 仍待 S6 |
| T-39 性能/覆盖率/干净构建/依赖 | 部分（性能已达标；CI/VM 待办） | 覆盖率、release 构建、干净构建 128.7s、本机安装冒烟通过；npm 生产依赖 0 漏洞；Rust Windows target OSV 审计 0 漏洞；seek p95 538ms 已达标；CI 实跑与干净 VM 待 S6/S7 |
| T-40 core/storage schema v2 | 完成 | `Track.custom_title`、`SavedTrack`/`Playlist`/`PlaylistItem`/`PlaylistDetail`；v1→v2 迁移、收藏/重命名/歌单 CRUD/排序、重解析调和、缺失 `available=false` |
| T-41 AppService/Tauri 命令 | 完成 | 11 个收藏/歌单/重命名命令接线；`store_task` 编排；23 个命令总数；mock 注册通过 |
| T-42 前端收藏/歌单/重命名/队列 | 完成 | 侧栏、收藏页、歌单索引/详情、重命名/加入歌单对话框、行内操作、活动队列；`npm run build` 通过 |
| T-43 CR-04 文档/追踪/Excel | 完成（人工待执行） | CR-04、SRS/矩阵/测试计划/报告、Excel B-13～B-15；人工结果未回填 |
| T-44 storage/service 自动化 | 完成 | v1→v2、重解析保留/缺失不可用、CRUD/排序/重复忽略、服务编排；workspace 78 测试通过 |
| T-45 前端/mock 自动化 | 部分（前端完成；mock 未复跑；人工待执行） | 前端 41 测试通过；收藏/歌单/重命名边界/播放条原名/队列/首段上一段回到开头/下一首播放前不预取；mock 全链路本轮因本机缺 `msedgedriver` 未重跑，不能替代人工 B-13～B-15 |

## 4. 测试与证据

### 4.1 静态与自动化

| 检查 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo test --workspace` | 78 个测试通过（2026-10-27 复跑，含 CR-04） |
| `cargo test -p chaptune --features mock-e2e` | 17 个测试通过（含 mock WAV/Range） |
| `npm run lint` | 通过 |
| `npm test` | 41 个测试通过 |
| `npm run build` | 通过 |
| `npm run coverage` | 前端 80.81% 行，≥60%；App.tsx 66.33% |
| `cargo llvm-cov --workspace --summary-only` | Rust workspace 83.07% 行，≥70% |

关键 crate 行覆盖率：

| crate | 行覆盖率 | 目标 |
|---|---:|---:|
| `chaptune-core` | 93.42% | ≥80% |
| `chaptune-adapters` | 93.51% | ≥80% |
| `chaptune-stream-proxy` | 87.48% | ≥80% |
| `chaptune-storage` | 90.28% | ≥80% |
| `chaptune-app` | 84.18% | ≥80% |
| `chaptune-auth-vault` | 85.00% | ≥80% |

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
| NSIS | `target/release/bundle/nsis/聆章_0.1.0_x64-setup.exe` | 2026-10-27 CR-04 后候选重建，未签名；候选未重新安装冒烟；2026-10-26 旧包静默安装/启动/卸载通过，退出后 4 个 WebView2 缓存目录均为 0 |
| MSI | `target/release/bundle/msi/聆章_0.1.0_x64_zh-CN.msi` | 2026-10-27 CR-04 后候选重建，未签名，zh-CN codepage；候选未重新安装冒烟；2026-10-27 旧包 per-user 静默安装/启动/关闭/卸载通过 |

NSIS 冒烟：安装到 `%TEMP%\opencode\chaptune-install-evidence`（`/S /D=...`），启动安装后的 `chaptune.exe`，进程运行且窗口创建成功；`CloseMainWindow` 后日志出现 `shutdown_complete`；`uninstall.exe /S` 后安装目录被移除；退出后 `Cache`/`Code Cache`/`GPUCache`/`Media Cache` 均不存在。证据：`docs/evidence/s6-installer/nsis-smoke.json`（`ok=true`）。该冒烟不替代干净 Windows 10/11 VM 验收。

MSI 冒烟：默认按机器安装在本机无管理员权限下返回 `1603/1925`；改用 `ALLUSERS=2 MSIINSTALLPERUSER=1` + 显式 `INSTALLDIR` 到临时目录，完成静默安装、启动、窗口创建、`CloseMainWindow`、`shutdown_complete`、卸载；退出后 4 个缓存目录为 0，安装目录无残留。证据：`docs/evidence/s6-installer/msi-smoke.json`（`ok=true`）。per-machine 安装仍需管理员权限，发布说明需写明；该冒烟不替代干净 Windows 10/11 VM 验收。

2026-10-27 CR-04 候选包 SHA256（未发布；人工门禁与安装冒烟后需复核）：

- NSIS：`A32BB246AA3EEAF13D10990C4AB2D4BEE5ACFCB601857B4FA9BC774C7F233570`
- MSI：`A79A0ACBA856CE42DB0D512D16755BD3F79E5D0333816BE1E7B437C574841E55`

2026-10-26 旧包 SHA256（仅历史冒烟记录，不得作为发布证据）：

- NSIS：`CCD73A903BFD97947E7433DA1257E77989169B7D42C7F0CE1BD1283549D1D73E`
- MSI：`97770B374E97BADAA4400ECF23F8699C5E6081EEAF58F8AD56BFF09A12B85EC3`

打包工具：NSIS 3.13、WiX 3.14.1；Tauri 工具缓存位于 `%LOCALAPPDATA%\tauri`。MSI 使用 `zh-CN` 语言以支持中文产品名；`en-US` 的 1252 codepage 会拒绝中文字符串。

### 4.4 S6 追加证据（2026-10-26 至 2026-10-27）

环境：Windows 11 开发机；`tauri-driver` + `msedgedriver 146.0.3856.109`；性能使用 2026-10-26 重建的 release 二进制 `target/release/chaptune.exe`，测试视频 `BV1Xdnc6jEbL`（6 章节）；所有探针 `muted=true`、`volume=0`。S6 执行台账（Excel）：`docs/evidence/s6-test-plan/聆章_S6测试计划_2026-10-27.xlsx`；该工作簿只列人工用例，自动化结果见本报告与 `docs/evidence/`。

#### 4.4.1 10 分钟 soak

- 时间：2026-10-24 11:49:38–11:59:46（本机时间）；41 个采样、17 次 seek、7 次切歌。
- 2 次 `ended`（`currentTime=426.248707`，视频结尾）与 2 次 `paused_or_loading` 恢复（`currentTime≈426.1296`，`readyState=4`）是结尾预期行为，不是播放失败；无 `errorCode`。
- 日志段共 60 行：0 个 `WARN`/`ERROR`、0 个 `panic`、0 个 `proxy_upstream_failed`、0 个 stream error；`shutdown_complete` 出现在 `11:59:46.094140Z`。
- 退出后扫描：`mediaFiles=[]`、`existingCacheDirs=[]`、`secretPatterns=[]`、`ok=true`；四个预期 WebView2 媒体缓存目录均不存在。
- 证据（本机临时目录，不入库）：`C:\Users\34355\AppData\Local\Temp\opencode\chaptune-soak.json`、`chaptune-soak-scan.json`。

#### 4.4.2 性能基线（2026-10-26 优化后）

脚本：`scripts/performance-smoke.mjs`。旧基线 44 次（41 成功）曾测得 seek p95 2328ms；日志显示长尾来自 B 站 `mcdn.bilivideo.cn` 的响应头延迟（部分请求 8–10s），不是本地代理。随后改为：当 playurl 的 `baseUrl` 为 mcdn 时，优先使用官方 `backupUrl` 中的非 mcdn 镜像，并保留原 URL 作为失败回退；代理在 5xx/网络错误时尝试下一个候选。2026-10-26 重建 release 后连续采样 25 次，25 次全部完成启动→解析→首帧→seek→代理 Range→正常关闭，0 次超过 2s。代理日志中的 `proxy_stream_start host` 为 `edge.mountaintoys.cn`（B 站返回的官方备份域），不再是 mcdn。

| 指标 | 成功样本 | p95 | 目标 | 结论 |
|---|---:|---:|---:|---|
| 启动 | 25 | 1026ms | ≤3000ms | 通过 |
| 首帧（播放开始） | 25 | 803ms | ≤5000ms | 通过 |
| seek（20s 目标点） | 25 | 538ms | ≤2000ms | 通过 |
| 代理 Range 总往返（含 CDN） | 25 | 233ms | 仅参考 | 不作为纯代理开销 |
| 代理纯开销（本机 loopback） | 20 | 约 0.66ms | ≤100ms | 通过 |

补充：seek 中位数为 527ms，最大 541ms，0/25 超过 2s；25 次代理 Range 均返回 `206`，`Content-Range: bytes 0-1023/9337139`。原始 25 条样本与 p95 汇总见 `docs/evidence/s6-performance/summary.json`。代理纯开销仍由 `cargo test -p chaptune-stream-proxy local_proxy_range_overhead_is_within_budget -- --nocapture` 的 20 次 loopback Range 样本测得，测试断言 p95<100ms。

2026-10-27 复跑 `cargo test -p chaptune-stream-proxy -- --nocapture`：9/9 通过，覆盖 full GET/HEAD、`bytes=2-5`、`bytes=8-`、`bytes=-4`、HEAD Range、`bytes=99-` 416、`bytes=0-15`；本地代理 Range p95 1.1544ms。真实 CDN 25/25 返回 206、p95 233ms。证据：`docs/evidence/s6-range-matrix/summary.json`。

#### 4.4.3 依赖审计与构建

- `npm audit --omit=dev --registry=https://registry.npmjs.org`：生产依赖 0 漏洞。
- 完整 `npm audit`：5 个仅开发依赖告警（2 moderate、1 high、2 critical，位于 `vitest`/`tinypool`/`glob`）；因“不新增安装”约束及修复需要破坏性升级，未自动修复。
- Rust 依赖审计：`cargo-audit`/`cargo-deny` 未安装；按“不新增安装”约束，改用仓库内 `scripts/rust-osv-audit.mjs`（OSV API + `cargo metadata`，不新增安装）。Windows target（`x86_64-pc-windows-msvc`）323 个包 **0 漏洞**。全 target 482 个包有 2 个 Linux GTK/WebKitGTK 目标依赖告警：`glib 0.18.5`（RUSTSEC-2024-0429 / GHSA-wrw7-89jp-8q8g，`VariantStrIter` 不健全）与 `proc-macro-error 1.0.4`（RUSTSEC-2024-0370，未维护）；`cargo tree -i` 在 Windows target 无输出，确认不进入 Windows 构建/运行时。复跑：`node scripts/rust-osv-audit.mjs`、`node scripts/rust-osv-audit.mjs --all-targets`；报告写入系统临时目录（`chaptune-osv-rust.json` / `chaptune-osv-rust-all.json`）。
- release 二进制和 NSIS/MSI 安装包已在本机生成；2026-10-27 CR-04 候选包已重建但未重新安装冒烟；干净 Windows 10/11 VM 和 GitHub CI 实跑仍未完成。
- 干净构建：2026-10-26 使用空 `target-clean`，先 `npm run build`（3.242s），再 `cargo build --release --workspace`（125.437s），总计 128.679s（约 2 分 9 秒），≤30 分钟；该计时不含 NSIS/MSI 安装包打包。

#### 4.4.4 无安装诊断模式与跨域 Cookie 哨兵检查

- 目的：S6 真机排查不安装 Fiddler/Charles 等抓包工具；诊断模式只记录请求 host、API 路径、HTTP/API 状态码、Range，以及 `cookie_present`、`client_cookie_present`、`upstream_cookie_present` 三个布尔值；`/x/web-interface/nav` 额外记录 `is_login=Some(true/false)`，用于区分“Cookie 已保存但登录校验未通过”。不记录 Cookie/SESSDATA、query 参数、签名 URL、响应体或媒体字节。
- 启动与查看：双击 `scripts\run-diagnostics.cmd`（等价于 `chaptune.exe --diagnostics`），操作后关闭应用，再双击 `scripts\show-diagnostics.cmd`。日志位于 `%APPDATA%\com.chaptune.app\logs\chaptune.log`。诊断默认关闭，不影响正常日志；性能基线使用关闭诊断的正常路径，本次改动只增加诊断日志分支，不改变播放/代理行为。
- 自动哨兵：`node scripts\diagnostics-smoke.mjs`（需要已启动 `tauri-driver` 和 `msedgedriver`，并使用 release 构建）。脚本先确认应用里没有已保存的 Cookie；若有真实 Cookie 会中止，绝不覆盖/清除真实凭据。随后导入固定假 Cookie、解析公开视频 `BV1Xdnc6jEbL`、静音播放、读取诊断日志、清除假 Cookie。
- 2026-10-26 04:37 本机结果：13 条诊断行；`api.bilibili.com` 的 nav/view/player/playurl 请求均为 `cookie_present=true`；媒体上游 `mcdn.bilivideo.cn` 为 `client_cookie_present=false`、`upstream_cookie_present=false`；断言 `ok=true`。退出后 `shutdown_complete`，四个 WebView2 媒体缓存目录均不存在，TEMP 无媒体文件，日志无 `SESSDATA`/假哨兵/`bili_jct`，凭据库无 `chaptune` 条目。后续 NSIS 冒烟发现 WebView2 退出瞬间可能短暂锁定 `Code Cache`，缓存清理已增加最多 5 次、约 1 秒的短重试；最新安装包冒烟退出后 4 个目录均为 0。
- 结论：代理链路“API 携带 Cookie、媒体上游不携带 Cookie”的运行时哨兵检查通过，覆盖 `CR-02` 跨域条件中的代理/媒体链路；真实账号登录/媒体链路已补证（§4.4.7），SESSDATA 过期/撤销已由用户本机确认；但完整 Cookie/重定向、私密/付费/地区、权限等 TC-23 真机项仍未完全覆盖，因此 TC-23 与 `CR-02` 仍不能整体签字关闭。
- 诊断模式、CDN 回退与缓存清理重试加入后，2026-10-26 已重建 `target/release/chaptune.exe`、NSIS 与 MSI；NSIS 静默安装/启动/正常关闭/卸载冒烟通过，退出后 4 个缓存目录均为 0；2026-10-27 MSI per-user 静默安装/启动/正常关闭/卸载冒烟通过，退出后缓存为 0。2026-10-27 CR-04 后再次重建候选安装包，但候选尚未重新冒烟。安装包仍未签名，`CR-02`/CR-04 人工门禁关闭前不得分发。
- 2026-10-26 复跑 `diagnostics-smoke.mjs` 时检测到应用凭据库已有 Cookie，脚本按设计中止，未覆盖/清除任何真实凭据；因此当时 `is_login` 字段尚未在真实账号日志中复核。2026-10-27 用户已补充真实账号诊断：首次 nav 在 Cookie 已存在时返回 `-101`/`is_login=false`，重新保存后返回 `0`/`true`；`view`/`player`/`playurl` 均为 0；媒体上游 206 且无 Cookie；解析 6 章、播放和自动下一段通过。详见 §4.4.7 与 `docs/evidence/s6-real-account/diagnostics-summary.json`；SESSDATA 撤销/重新导入已由用户本机确认，仍未覆盖完整 Cookie/重定向、私密/付费/地区、权限等。

#### 4.4.5 Mock 全链路 E2E（T-36/TC-29）

- 目的：在没有真实 B 站网络、真实 Cookie 和真实媒体文件的情况下，验证 Tauri UI→命令→`AppService`→代理→媒体 Range→播放器状态机的完整链路。
- 实现：`src-tauri` 新增 debug-only `mock-e2e` feature；`--mock-e2e` 使用内存 store/vault、mock adapter 和 OS 随机 loopback 端口上的内存 WAV 服务。代理新增 debug-only `register_loopback`，release 构建不包含该路径；生产仍只允许 HTTPS 媒体。媒体 MIME 由 adapter descriptor 经 `PlaybackSource` 传到代理（mock 为 `audio/wav`，生产为 `audio/mp4`），代理只接受 `audio/*`，不靠前端猜测。
- 运行：先启动 `tauri-driver` 和 Vite（debug 构建需要），再执行：
  `cargo build -p chaptune --features mock-e2e`
  `node scripts/mock-e2e.mjs`
- 2026-10-26 结果：连续 3 次全部通过。每次断言：解析 3 段、首段播放且 `muted=true`/`volume=0`、seek 到 1.5s、自动下一段到第 2 段、点击第 3 段、无错误横幅、正常关闭；每次日志有 `mock_e2e_ready`、6 条 `mock_media_served`、`shutdown_complete`，0 条代理失败/敏感串。
- 证据：`docs/evidence/s6-mock-e2e/summary.json`、`run-1.png`–`run-3.png` 与 `no-media-scan.json`；2026-10-26 最终复跑后按测试窗口（`-Since 2026-10-26T14:13:30+08:00 -Until 2026-10-26T14:13:55+08:00`）扫描 `mediaFiles=[]`、`existingCacheDirs=[]`、`secretPatterns=[]`、`ok=true`。扫描时其他项目在 `%TEMP%` 留下的 `mcvt-e2e`/`pytest-of-34355` WAV 不属于本应用，已用明确测试时间窗和精确目录排除（`excludedPaths` 写入证据）；未删除任何用户文件。

#### 4.4.6 seek p95 分析与 CDN 备份偏好

- 旧 44 次基线中 3 次 seek 超过 2s（最大 12.1s）；代理日志显示慢请求在等待上游响应头，`proxy_upstream_failed timeout=true connect=true` 与 8–10s 的 `proxy_stream_start` 同时出现。用 `curl` 对同一 playurl 样本复测：mcdn 的 `time_starttransfer` 可到 2.5–7.6s，而官方 `backupUrl` 的 `upos`/`edge` 镜像约 0.3–0.5s。
- 修复：`select_audio_urls` 解析官方 `backupUrl`；当 `baseUrl` 是 `mcdn.bilivideo.cn` 时优先非 mcdn 镜像，原 base 保留为回退；代理候选列表在 5xx/网络错误时顺序尝试，成功后才建立播放流。只对当前曲目、当前请求生效，不预取下一段，不改变 Cookie 作用域。
- 复测：25 次 release 样本全部成功，seek p95 538ms（中位 527ms，最大 541ms，0/25 >2s）；启动 p95 1026ms、首帧 p95 803ms、代理 Range 总往返 p95 233ms。证据见 `docs/evidence/s6-performance/summary.json`。
- 结论：AC-13/TC-16 的 seek p95 目标在本机本次采样中通过；仍需在干净参考机/干净 VM 复测并记录环境，不能把开发机结果当作最终签字。

#### 4.4.7 真实账号登录/播放与 SESSDATA 撤销（2026-10-27）

- 2026-10-27 用户在本机导入 Cookie 后，UI 显示 **“已登录 B 站账号”**，提示 **“登录状态有效”**；两张截图由用户提供，未入库。
- 诊断摘要（脱敏）：
  - 首次 nav 在 Cookie 已存在时返回 `http_status=200`、`api_code=-101`、`cookie_present=true`、`is_login=false`。
  - 重新保存 Cookie 后两次 nav 均返回 `api_code=0`、`is_login=true`。
  - `view`、`player/v2`、`playurl` 均为 `http_status=200`、`api_code=0`、`cookie_present=true`；媒体上游 `*.edge.mountaintoys.cn` 返回 206，`client_cookie_present=false`、`upstream_cookie_present=false`。
  - 解析得到 6 个官方章节（1 P）；用户确认第一段播放正常、可自动进入下一段；诊断日志在 03:08:06 与 03:08:37 各出现一次 playurl + 206 媒体请求，和切段行为一致。
- SESSDATA 过期/撤销：用户退出 B 站账户后，应用校验登录显示 **“Cookie 已保存，但登录校验未通过”**（toast“登录校验未通过”）；重新登录并再次使用 Cookie 后显示 **“已登录 B 站账号”/“登录状态有效”**。证据：`docs/evidence/s6-real-account/sessdata-revocation.json`（用户本机确认；未附日志/截图/具体 `AUTH_EXPIRED` 错误码，按用户验收记录为条件通过）。
- 私密/付费/地区：用户没有可用 BV 样本、未购买充电视频，地区限制不测试；证据：`docs/evidence/s6-real-account/restricted-content.json`（未测试，仍阻塞）。
- 仍未覆盖：私密/付费/地区、完整 Cookie/重定向、seek 明示、休眠/恢复、真实 403/410/412、干净 VM/CI。因此 TC-23 仍为部分通过，`CR-02` 不关闭；SESSDATA 过期/撤销行按用户确认记为条件通过（缺日志/截图）。

#### 4.5 CR-04 基础版收藏/歌单/重命名/队列（2026-10-27）

- 范围：用户批准“按基础版纳入 0.1.0”；新增 FR-19～FR-22、AC-21～AC-24、TC-31～TC-34 与人工 B-13～B-15。
- 数据模型：SQLite schema v2 新增 `saved_tracks`（元数据快照）、`playlists`、`playlist_items`；v1→v2 在事务内原地迁移，不重写既有 videos/tracks/settings。`saved_tracks` 保存原始标题快照和可选 `custom_title`，`available` 由当前 `tracks` 表 `EXISTS` 计算；缺失分段保留记录并显示“不可用”。
- 重解析：同一 `source_video_id` 按 `cid + start_ms + strategy` 调和；命中时更新 `track_id`，`playlist_items` 通过 `ON UPDATE CASCADE` 跟随；未命中保留旧记录。没有音频/视频/流 URL/Cookie 列。
- 应用/接口：`MetadataStore` 增加 11 个收藏/重命名/歌单方法；`AppService` 编排；Tauri 新增 11 个命令（总计 23 个）；前端新增侧栏、收藏页、歌单索引/详情、重命名/加入歌单对话框、行内操作和活动队列。
- 行为：显示名为 `customTitle ?? title`；完全清空恢复原名；纯空白拒绝并提示；超长由输入上限截断并显示提示、后端再次校验；重复加入歌单忽略；播放全部/自动下一首沿当前活动队列，不可用分段被过滤，不预取下一首。
- 自动化：
  - `cargo test --workspace`：78 个测试通过；`cargo test -p chaptune --features mock-e2e`：17 个测试通过。
  - `npm test`：41 个测试通过；`npm run lint`、`npm run build` 通过。
  - `cargo fmt --all -- --check`、workspace clippy、mock-feature clippy 通过。
  - Rust workspace 行覆盖率 83.07%；core 93.42%、adapters 93.51%、stream-proxy 87.48%、storage 90.28%、app 84.18%、auth-vault 85.00%。前端 80.81%，App.tsx 66.33%。`cargo llvm-cov --workspace --summary-only --json` 以 `*>` 捕获时退出码 0；此前 PowerShell `2>&1` 的退出码 1 是 stderr 处理问题，不是测试失败。
  - 新增 storage 测试覆盖 v1→v2、重解析 ID 变化保留、缺失 `available=false` 且可取消收藏、纯空白名称拒绝、歌单 CRUD/排序/重复忽略；新增 App/组件测试覆盖收藏页、重命名与空白边界、播放条保留原名、创建歌单、加入歌单、“收藏/歌单队列自动下一首”（不跳到视频列表、下一首播放前不预取）、首段按“上一段”回到开头，以及不可用收藏的取消/不可新增收藏。
- 不落盘/敏感串：2026-10-27 复跑 `scripts/no-media-scan.ps1`，`mediaFiles=[]`、`existingCacheDirs=[]`、`secretPatterns=[]`、`ok=true`；四个预期 WebView2 媒体缓存目录均不存在。证据：`docs/evidence/s6-cr04/no-media-scan-2026-10-27.json`；扫描时 `%TEMP%` 中其他项目的 `pytest-of-34355` 媒体按精确目录排除，未删除用户文件。该扫描不包含播放操作，最终发布前仍需在 B-13～B-15 执行后复扫。
- Mock 全链路 E2E：本轮未重跑，原因是本机找不到 `msedgedriver`（`tauri-driver` 在，但不新增安装）；上一轮 3/3 证据见 §4.4.5，不能冒充本轮回归。mock store 已改为 `SqliteStore::open_in_memory()`，mock feature 编译/测试通过。
- 人工：B-13～B-15 已加入 Excel，状态“未执行”；必须由用户在本机执行并回填脱敏证据。AI 自动化结果只作证据，不替代人工验收。
- 结论：CR-04 自动化实现与自测通过；人工门禁未关闭，`0.1.0` 仍禁止发布、打 tag 或分发。

## 5. 偏差与决策记录

| 项 | 决策 | 原因 |
|---|---|---|
| 媒体代理 HTTP 版本 | 固定 HTTP/1.1 | HTTP/2 在 B 站 CDN 偶发流重置/seek 卡住；HTTP/1.1 复测稳定 |
| MSI 语言 | `zh-CN` | 中文产品名在 en-US/1252 下无法链接 |
| 标识符 | 保留 `com.chaptune.app` | 保持既有 app-data 路径；接受 Tauri 的 `.app` 后缀警告 |
| E2E 自动下一段触发点 | 39.99s | 避免 39.5s 在缓冲时未达到 `endMs-80ms` 造成测试假失败 |
| 安装包 | 只本地验证 | `CR-02`/CR-04 人工门禁未关闭，禁止分发；干净 VM 安装/卸载待 S6 |

## 6. 遗留条件（S6 必须关闭）

以下列出 S6 条件状态；未标注“条件通过/已完成”的条件仍阻止 `0.1.0` 发布，详见 `docs/change-requests.md` 与 `docs/13-test-plan.md` §7：

1. **条件通过（用户本机确认；缺日志/截图）**：真实 SESSDATA 过期/撤销与重新导入；用户退出 B 站账户后校验不通过，重新登录后通过；见 §4.4.7。
2. 跨域 Cookie 泄漏检查：代理/媒体链路的假 Cookie 哨兵运行时检查已通过（§4.4.4）；真实账号登录/解析/播放/自动下一段与媒体上游无 Cookie 已补证（§4.4.7），但完整 Cookie/重定向仍待补证。
3. 私密/付费/地区限制样本：用户无可用 BV、未购买充电视频，地区限制不测试；未覆盖，仍阻塞，需 CR 或真实样本。
4. 完整 Cookie 集合（不只 SESSDATA）的导入/验证/清除。
5. 系统休眠/恢复后的播放或明确错误。
6. 真实 403/410/412 与过期流一次重试，不循环。
7. 权限/无音频/畸形 JSON/WBI 错误映射：403/410/412、无音频、畸形/超大 JSON 与 WBI `-412` 已有单元/fixture 覆盖；真实权限/无音频/畸形响应样本仍待真机。
8. 10 分钟播放/seek/切歌不落盘 soak：**本机已完成**（§4.4.1）；干净 VM 复跑仍待 S6。
9. P-02 多 P + 章节混合真实样本（目前仅 fixture）；2026-10-26 抽查 `BV1SknF6KE5g`（4P）与 `BV11XhF6REBv`（49P 的前 10P）各页 `view_points=0`，仍未找到混合样本。
10. 性能：启动/首帧/seek/代理纯开销 p95 在本机 25 次新样本中均已达标（§4.4.2）；Range 矩阵 9/9 通过（本地 p95 1.1544ms；真实 CDN 25/25 206）；干净构建 128.7s、Rust Windows target 依赖审计 0 漏洞已完成；本机 NSIS/MSI 冒烟已通过；干净 Windows 10/11 VM 的安装/卸载/启动冒烟与 CI 实跑仍待 S6/S7。
11. CR-04 人工 B-13～B-15：收藏/歌单/重命名/队列自动化已通过，但用户本机人工验收未执行；未关闭前仍阻止发布。

## 7. 发布判定

- S5 实现：**通过自测**。
- S5 门禁：**条件通过**；S6 独立验收、`CR-02` 与 CR-04 人工门禁关闭前不得发布。
- S6 当前：soak/扫描、覆盖率、干净构建、2026-10-26 旧包本机 NSIS/MSI 安装冒烟、Range 矩阵 9/9、Rust Windows target 依赖审计、跨域 Cookie 代理哨兵检查、CR-04 前 mock 全链路 3 次与 seek p95 复测通过；真实账号登录/播放/自动下一段和媒体上游无 Cookie 已补证（§4.4.7）；SESSDATA 过期/撤销已由用户本机确认；CR-04 自动化通过但人工 B-13～B-15 未执行；私密/付费/地区（无样本/未测，需 CR 或样本）、完整 Cookie/重定向、权限/休眠/真实 403/410/412、干净 VM、CI 实跑仍未完成。
- `0.1.0`：**禁止发布、打 tag、对外分发安装包**。
