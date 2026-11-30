# 聆章 Chaptune

聆章是一个 Windows 桌面音频播放器：把 Bilibili 视频的官方章节（没有章节时用分 P）转换成虚拟音轨，只播放你选中的那一段音频。它不下载视频、不导出音频，也不提供离线缓存。

> 当前版本：`0.1.0` 开发版。S5 实现与自测已完成，但 `CR-02` 的真实账号/权限/过期流等条件、以及 `CR-04` 的人工 B-13～B-15 尚未在 S6 关闭，因此 **`0.1.0` 暂不可发布**。

## 能做什么

- 输入完整的 Bilibili BV 链接，读取标题、时长、分 P 和官方章节。
- 按官方章节切分音轨；没有章节时按分 P 切分；两者都没有时保留整段视频。
- 只请求 DASH 音频轨，选择最高码率的 AAC/fMP4 音频，不请求视频媒体。
- 通过本机随机端口的 Rust 代理播放，支持 Range、拖动进度、HEAD 和 416。
- 自动下一段（默认开启并持久化）、上一段/下一段、播放/暂停、进度拖动。
- 本地收藏、歌单和分段重命名；只保存元数据，不下载音频/视频，不提供离线缓存。
- 账号态来源：关注 UP（含其空间视频）、收藏夹、稍后再看、历史；点条目直接开听，不切换视图。
- 运行状态：侧栏独立页面，每秒查看本进程树（含 WebView2）的 CPU、内存、磁盘读写、进程数与运行时长，带 60 秒趋势。
- 个人中心：侧栏头像卡一键进入，集中查看昵称/UID/头像/登录态/最近校验，四个账号来源的可用性与 Cookie 管理都在这一页；支持扫码登录与手动粘贴 Cookie；档案 5 分钟缓存，刷新失败保留上次结果。
- 副屏常驻：始终置顶开关、系统托盘（显示窗口 / 窗口置顶勾选 / 退出）、关窗隐藏、单实例锁；托盘勾选与界面开关双向同步。
- 列表封面可选（160w 缩略、可见区懒加载），关闭后不创建图片元素，降低常驻开销。
- 可选导入 Cookie 或 SESSDATA，仅保存在 Windows 凭据管理器；匿名可访问公开内容。
- 退出时清理 WebView2 的媒体缓存目录；日志自动脱敏，不记录 Cookie 或完整签名流地址。

## 环境要求

- Windows 10 21H2+ 或 Windows 11 x64。
- WebView2 Runtime（Windows 10/11 通常已安装）。
- 开发需要：Rust stable、Node.js 22+、npm。

## 开发与验证

```powershell
npm install
node scripts/local-check.mjs          # 全量：lint、测试、覆盖率（≥60%）、构建、fmt、clippy
node scripts/local-check.mjs quick    # 快速：lint、单测、fmt、clippy
```

前端覆盖率阈值在 `vite.config.ts` 中配置（语句/行 ≥60%）。Rust 覆盖率报告不在校验脚本中，需要时使用 `cargo-llvm-cov`：

```powershell
cargo llvm-cov --workspace --summary-only
```

最近一次完整结果（2026-10-27）：

| 范围 | 行覆盖率 | 目标 |
|---|---:|---:|
| Rust workspace | 83.07% | ≥70% |
| `chaptune-core` | 93.42% | ≥80% |
| `chaptune-adapters` | 93.51% | ≥80% |
| `chaptune-stream-proxy` | 87.48% | ≥80% |
| `chaptune-storage` | 90.28% | ≥80% |
| 前端 | 80.81% | ≥60% |

Rust Windows target 依赖审计（OSV API，2026-10-26）：323 个 crates.io 包，0 漏洞；全 target 图中的 Linux GTK/WebKitGTK 依赖有 2 个仅 Linux 告警，不进入 Windows 构建。无需安装 `cargo-audit`：

```powershell
node scripts/rust-osv-audit.mjs
node scripts/rust-osv-audit.mjs --all-targets
```

性能冒烟（需要本机已启动 `tauri-driver`）。推荐使用已构建的 release 二进制；debug 二进制需要同时运行 Vite 开发服务器：

```powershell
$env:CHAPTUNE_APP = "target\release\chaptune.exe"
node scripts/performance-smoke.mjs
```

该脚本测量本机启动、解析、首帧、seek 和代理 Range 往返，并强制 `muted=true`、`volume=0`；输出到临时目录，不记录签名 URL。它不替代 S6 参考机 p95 验收。2026-10-26 优化后的本机 25 次基线：启动 p95 1026ms、首帧 p95 803ms、seek p95 538ms、代理纯开销 p95 约 0.66ms；seek 0/25 超过 2s。当 B 站 playurl 返回 mcdn 主地址时，应用优先使用官方 backupUrl 镜像并保留回退；详见 `docs/15-s5-implementation-report.md` §4.4.2/§4.4.6。

10 分钟 soak 后可扫描媒体文件、WebView2 媒体缓存目录和日志敏感串：

```powershell
powershell -NoProfile -File scripts/no-media-scan.ps1 -Since (Get-Date).AddMinutes(-15)
```

### 无安装诊断模式

如果只想在本机排查，不想安装 Fiddler/Charles 等抓包工具，可以双击 `scripts\run-diagnostics.cmd` 启动应用，按正常流程操作后关闭应用，再双击 `scripts\show-diagnostics.cmd` 查看摘要。诊断模式只记录请求域名、API 路径、HTTP/API 状态码、Range、“是否携带 Cookie”的布尔值，以及 nav 接口的 `is_login`；不会记录 Cookie/SESSDATA、签名查询参数或完整媒体 URL。

跨域 Cookie 的自动哨兵检查（使用固定假 Cookie，不会使用真实账号）：

```powershell
$env:CHAPTUNE_APP = "target\release\chaptune.exe"
node scripts\diagnostics-smoke.mjs
```

该脚本会先确认应用里没有已保存的 Cookie；如果已有真实 Cookie，会中止，避免覆盖或清除它。通过时会看到 API 请求 `cookie_present=true`、媒体上游 `upstream_cookie_present=false`，随后清除假 Cookie。详细证据见 `docs/15-s5-implementation-report.md` §4.4.4。

### Mock 全链路 E2E（无真实网络/Cookie）

用于在没有真实 B 站网络和真实账号的情况下验证完整链路。需要先启动 `tauri-driver`、`msedgedriver` 和 Vite 开发服务器：

```powershell
cargo build -p chaptune --features mock-e2e
node scripts/mock-e2e.mjs
```

该模式只在 debug 构建中提供 `--mock-e2e`，使用内存 store/vault、mock adapter 和内存 WAV；不会访问 B 站、不会读取真实 Cookie、不会写音频文件，探针保持 `muted=true`/`volume=0`。连续 3 次通过后会在 `docs/evidence/s6-mock-e2e/` 写入脱敏摘要和截图。详见 `docs/15-s5-implementation-report.md` §4.4.5。

### 安全扫描（secret / SAST / 依赖）

```powershell
node scripts/install-hooks.mjs   # 挂 pre-commit / pre-push（core.hooksPath=.githooks）
node scripts/security/scan.mjs --stage=commit
node scripts/security/scan.mjs --stage=push
node scripts/security/scan.mjs --stage=release
```

分层设计、工具安装、例外流程与指标口径见 `docs/security-pipeline.md`。GitHub Actions 在 push / PR 时跑同一套脚本；CodeQL 不在 CI 里，按文档在本地 VS Code 手动跑。扫描报告写在 `security/reports/`（已 gitignore）。

## 本地运行

开发模式需要两个进程：

```powershell
npm run dev
# 另开一个终端
npm run tauri dev
```

构建未打包的可执行文件：

```powershell
npm run tauri build -- --no-bundle
```

生成 Windows 安装包（本机已缓存 NSIS 3.13 与 WiX 3.14 工具）：

```powershell
npm run tauri build -- --bundles nsis
npm run tauri build -- --bundles msi
```

本地构建产物：

- `target/release/bundle/nsis/聆章_0.1.0_x64-setup.exe`
- `target/release/bundle/msi/聆章_0.1.0_x64_zh-CN.msi`

安装包未签名，Windows SmartScreen 可能提示；MVP 不包含代码签名或公证。安装包只用于本地 S5 验证，`CR-02` 关闭前不得对外分发。

## 项目结构

```text
crates/core          领域类型、错误、ID、TrackBuilder
crates/adapters      Bilibili API/URL/Cookie 适配器（UI 不直接调用 B 站）
crates/stream-proxy  127.0.0.1 随机端口流代理、能力 token、Range/CORS/取消
crates/storage       SQLite 元数据、设置、迁移
crates/auth-vault    Windows 凭据管理器封装
crates/app           解析/库/播放准备/认证/设置编排
src-tauri            Tauri 命令、事件、日志、缓存清理、启动接线
src                   React + TypeScript 前端
docs                 需求、架构、设计、测试计划与阶段记录
scripts              本地性能冒烟、诊断模式、依赖审计与不落盘扫描脚本（性能/诊断冒烟依赖已安装的 tauri-driver）
spikes               S2 一次性探针，不进入生产代码
```

S5 实现、测试与打包证据见 `docs/15-s5-implementation-report.md`。

## 安全与隐私边界

- Cookie 只注入 `api.bilibili.com`，不会发给 CDN 或写入数据库、日志、播放缓存。2026-10-26 的假 Cookie 哨兵运行时检查显示：API 请求携带 Cookie，媒体上游不携带（见 `docs/15-s5-implementation-report.md` §4.4.4）。
- 音频只以流形式经过本机代理，不写入项目目录、系统临时目录或 WebView2 媒体缓存。
- 日志过滤默认不输出依赖的 TRACE/DEBUG 细节；Cookie、`Authorization`、签名查询参数会被脱敏。
- 不支持绕过付费、权限、地区限制，不支持批量抓取、下载、导出或离线音频。
- 不处理 `b23.tv` 短链；请粘贴包含 BV 号的完整链接。

## 当前限制与发布状态

- 仅 Windows MVP；macOS/Linux 只保留接口和 `cfg` 边界。
- 真实登录过期/撤销、真实账号完整 Cookie/跨域复核、私密/付费/地区限制、真实 403/410/412、系统睡眠恢复等 `CR-02` 条件仍待 S6 独立复核；代理链路的假 Cookie 哨兵检查已通过。
- 收藏/歌单/重命名/队列的自动化测试通过，但人工 B-13～B-15 尚未执行；CR-04 后 mock 全链路因本机缺 `msedgedriver` 未复跑。
- 媒体代理固定使用 HTTP/1.1，以避开 B 站 CDN 偶发的 HTTP/2 流重置；极慢网络下自动下一段仍可能需要更长缓冲，UI 会保持播放状态并等待数据。
- 本地已生成未签名 NSIS/MSI 安装包；2026-10-26 旧包 NSIS 静默安装/启动/卸载冒烟已通过；2026-10-27 CR-04 候选包已重建但未重新冒烟；尚未在干净 Windows 10/11 虚拟机执行安装验收。
- `0.1.0` 在 `CR-02` 条件与 CR-04 人工 B-13～B-15 全部关闭前不得发布、打 tag 或对外分发。
- 2026-11-27（CR-08）：`0.1.0` 定位为本机自用构建，不执行公开发布；账号态六接口未用真实 Cookie 冒烟，托盘/置顶交互未手工点验，封面缩略图语法未实测。

## 许可

MIT，见 [LICENSE](LICENSE)。
