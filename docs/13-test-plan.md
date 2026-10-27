# Chaptune（聆章）— S4 测试计划

- 文档版本：v0.1（S4 基线候选）
- 日期：2026-10-24
- 阶段：S4
- 状态：**S4 门禁通过**（AI 自检 + QA 检查清单；见 `docs/14-s4-gate-review.md`）
- 关联：`docs/02-traceability.md`、`docs/12-s4-detailed-design.md`、`docs/11-ui-design.md`、`docs/09-nonfunctional-design.md`、CR-02
- 说明：本计划定义测试层级、用例、环境、数据、通过条件和 S6 验收门禁；不包含生产代码。真实网络测试使用公开/授权样本，不提交真实 Cookie/完整 URL。
- S6 执行台账（Excel）：`docs/evidence/s6-test-plan/聆章_S6测试计划_2026-10-27.xlsx`；该工作簿只列需要人工操作的用例，自动化测试由 AI 直接执行，结果见 `docs/15-s5-implementation-report.md` 与 `docs/evidence/`。

## 1. 测试目标与范围

### 1.1 目标

1. 证明 18 条 Must FR、16 条 Must NFR 全部有可执行测试并通过。
2. 证明音频只在内存/流式传输，不落盘（含 WebView2 缓存/临时目录）。
3. 证明 Cookie 只在 OS 凭据库，日志/DB/前端/错误无明文，跨域不泄漏。
4. 证明代理 Range/并发/内存/abort/SSRF 隔离符合 NFR-03/04。
5. 证明播放器 seek/endMs/切歌/自动下一首稳定。
6. 关闭 CR-02 条件，或明确阻止发布。

### 1.2 不在范围

- 视频画面/弹幕/评论/推荐/下载/离线缓存。
- 绕过付费/会员/地区/年龄限制。
- 多平台打包（macOS/Linux）、代码签名、公证、应用商店。
- 真实账号压力测试/批量抓取/风控对抗。

## 2. 测试层级

| 层级 | 工具 | 范围 | 执行 |
|---|---|---|---|
| Rust 单元 | `cargo test` | core/ids/track builder/error map/dash/url | 每个 PR |
| Rust 集成 | `cargo test --test ...` | adapter+mock API、proxy+mock CDN、storage 临时 DB、auth sentinel | 每个 PR/M5 |
| 前端单元/组件 | Vitest + Testing Library | 状态机/seek/end/UI/可访问性 | 每个 PR/M5 |
| E2E | tauri-driver + msedgedriver（P-13） | 导入 Cookie→解析→曲目→播放→切歌→重启 | M5/S6 |
| 真机手动 | Windows 10/11 + WebView2 | 真实网络/登录/受限样本/休眠/缓存扫描 | S6 |
| 静态/安全 | fmt/clippy/tsc/eslint/secret scan/cargo deny | 依赖/敏感信息/边界 | CI/S6 |
| 性能 | 脚本 + 参考机 | 启动/首帧/seek/代理开销 | S6 |

## 3. 环境与数据

### 3.1 环境

| 项 | 基线 |
|---|---|
| OS | Windows 11 Build 26300（开发）；S6 另需 Windows 10 21H2+ 与 Windows 11 x64 |
| WebView2 | 146.0.3856.109（开发基线；S6 记录实际版本） |
| Rust/Node | Rust stable 1.99+；Node 22.20+ |
| Tauri | 2.x |
| 网络 | 开发宽带；S6 记录上下行/延迟；性能参考 20Mbps |
| 测试视频 | `BV1Xdnc6jEbL`（单P 6章）、`BV1SknF6KE5g`（4P 无章节）、`BV1rfnF6sEnX`、`BV1d8411e7LV`；公开样本 |
| 登录样本 | 仅授权测试账号；SESSDATA 只经 `write-sessdata.cmd`/凭据库；不写入仓库 |

### 3.2 夹具

| 夹具 | 内容 | 用途 |
|---|---|---|
| `P-02-chapters.json` | 3 个单P章节样本（脱敏） | 章节解析/生成 |
| `P-10-metadata.json` | 多P/单P元数据 | 分P/时长 |
| `mixed-chapters.json`（S5 新建） | 多P：部分有章节/部分无/全无/仅1条/重叠/超时长 | D-01/AC-04 |
| `dash-audio.json`（S5 新建） | 3 条 AAC/fMP4 + 视频轨 | 只选音频 |
| `errors.json`（S5 新建） | -101/-352/-400/-404/未知码/权限 mock | 错误映射 |
| `proxy-mock`（S5） | 慢流/Range/403/410/412/416/429/5xx | 代理/过期 |
| `auth-sentinel` | `SESSDATA_TEST_SENTINEL` | 日志/存储/跨域 |

- 夹具必须脱敏：无真实 Cookie、无完整签名 URL、无账号信息；query 移除/替换。
- 真实网络证据只记录 host/路径前缀/状态/字节数；不记录完整 URL。

## 4. 测试用例（TC）

### 4.1 主功能

| ID | 关联 AC | 层级 | 步骤/断言 | 阶段 |
|---|---|---|---|---|
| TC-01 | AC-01, AC-14 | E2E/真机 | Windows 10/11 启动构建产物；窗口标题“聆章”；非浏览器；库视图可交互 | S6 |
| TC-02 | AC-18 | 单元/组件 | 完整 BV URL/裸 BV/空白/大小写/非 B 站/http/b23/畸形 BV；合法提取；非法无网络；中文提示 | S5 |
| TC-03 | AC-01 | 集成/E2E | 多P无章节样本：曲目数=分P数；标题=part；start=0；end=时长±1s；顺序 | S5/S6 |
| TC-04 | AC-04 | 单元/集成 | fixture：单P章节/无章节/多P全无/混合/字段缺失/类型错误/重叠/仅1条/end超时长；断言 Track 数/标题/start/end/策略/顺序；D-01/D-06/D-07 | S5/S6 |
| TC-05 | AC-02 | 集成/E2E | 播放 60s + 3 seek + 2 切歌；上游只有音频 URL；无视频媒体请求；无下载入口 | S5/S6 |
| TC-06 | AC-03 | 前端单测/E2E | 5s 曲目或 endMs-2s；自动下一首开/关；末曲下一首停止；首曲上一首回开头；停止误差 ≤250ms | S5/S6 |
| TC-07 | AC-03, AC-11 | 集成/E2E | 切歌/停止/退出：旧 audio 清空；旧 token 释放；上游 abort；无重叠播放/继续下载 | S5/S6 |
| TC-08 | AC-05 | E2E/真机 | 解析→关闭→断网→重启；库/曲目/设置保留；播放报网络错误；无媒体文件 | S6 |
| TC-09 | AC-06 | 集成/静态 | 注入 SESSDATA/Cookie/完整 URL/Authorization 哨兵；执行解析/播放/失败/重试/切歌/重启；控制台/文件/前端 0 次 | S5/S6 |
| TC-10 | AC-07 | 静态/评审 | SourceAdapter 存在；UI 无 B 站 host/WBI/Cookie/DASH；proxy 无平台字段；storage 无 adapters；依赖无环 | S3/S6 |
| TC-11 | AC-08 | 文档/脚本 | Must 需求→AC→设计→任务→测试无空链；无孤儿；第三人可按图复现 | S4/S6 |
| TC-12 | AC-09 | 集成/真机 | 导入 sentinel/测试 Cookie；SQLite/配置/localStorage/日志/崩溃无明文；凭据库存在；重启可读；更新/清除；跨域不携带 | S5/S6 |
| TC-13 | AC-10 | 集成/E2E | mock：无权限/登录失效/风控/流过期/字段变化/无音频/超时；稳定错误码+中文+恢复；无 panic/白屏；重试≤1；不绕过 | S5/S6 |
| TC-14 | AC-11 | 集成/curl | 仅 127.0.0.1 随机端口；Range 0-/中段/后缀/越界/HEAD；206/416/Content-Range；未知 token/方法/任意 URL 4xx 无上游；5 路并发最多 4；慢流内存上限；断开 abort | S5/S6 |
| TC-15 | AC-12 | 集成/E2E | 同视频解析两次：无重复/孤儿；Track ID 稳定；设置重启保留；离线可读；`integrity_check` | S5/S6 |
| TC-16 | AC-13 | 性能 | 冷启动 5 次 p95≤3s；首帧 10 次 p95≤5s；seek 10 次 p95≤2s；代理开销≤100ms；记录环境 | S6 |
| TC-17 | AC-14 | 干净 VM/CI | README 构建+测试≤30min；CI fmt/clippy/tsc/eslint/secret scan 绿；贡献流程演练 | S7 |
| TC-18 | AC-15 | 审计/扫描 | 无下载/导出/离线入口；无文件写入 API/临时音频；10 分钟播放扫描 0 媒体；断网不能播放 | S5/S6 |
| TC-19 | AC-16 | 集成/网络 | 一次解析只一次序列；播放只当前曲目；不预取/批量/轮询；API 并发≤2；重试≤1 | S5/S6 |
| TC-20 | AC-17 | 组件/真机 | 播放/暂停/上下首/进度/选中/错误/中文；仅键盘完成主路径；焦点/标签/对比度 | S5/S6 |
| TC-21 | AC-19 | 网络捕获 | 启动/解析/播放/切歌/重启：外部 host 仅 B 站 API/CDN + 127.0.0.1；无遥测/广告/上传 | S6 |
| TC-22 | AC-20 | 静态 | core 无 adapters/storage/UI；adapters→core；proxy 无 adapters；storage 无 adapters/UI；平台代码 cfg/trait；无环 | S3/S6 |

### 4.2 CR-02 条件

| ID | 条件 | 层级 | 步骤/通过条件 | 阶段 |
|---|---|---|---|---|
| TC-23 | P-09 过期/跨域/权限 | 集成/真机 | 测试账号注销/等待失效→`-101`→`AUTH_EXPIRED`；受控重定向不携带 Cookie；私有/付费/地区样本提示 `ACCESS_DENIED`，不绕过 | S6 |
| TC-24 | P-05 系统休眠/恢复 | 真机 | 播放中休眠≥1min→恢复；audio/代理/token 状态可恢复或明确报错；无崩溃/重复播放 | S6 |
| TC-25 | P-06 真实 403/410/412 | 集成/真机 | mock + 真实过期流；停止播放→`STREAM_EXPIRED`→手动重试一次；失败不循环；旧 token 释放 | S5/S6 |
| TC-26 | P-11 权限/无音频/畸形 JSON/WBI | 集成/真机 | 受控响应：权限/无音频/字段缺失/非 JSON/-412；稳定错误码；无原始响应；不请求视频 | S5/S6 |
| TC-27 | P-07 soak | 真机 | 10 分钟播放/seek/切歌；应用数据/TEMP/WebView2 缓存无媒体文件/签名 | S6 |
| TC-28 | 覆盖率 | CI | Rust 行≥70%；核心模块≥80%；前端≥60%；关键分支显式覆盖 | S6 |
| TC-29 | E2E 3 次 | E2E | mock 全链路连续 3 次通过；Windows 10/11 各 1 次真实网络冒烟 | S6 |
| TC-30 | 干净构建/依赖 | 干净 VM/CI | 构建+测试≤30min；高危漏洞 0 或已豁免；secret scan 0 | S7 |

## 5. 需求覆盖检查

- AC-01～AC-20 均至少映射一个 TC（§4.1）。
- 每个 Must FR/NFR 至少有一个实现任务（T-xx）和一个测试任务（T-xx），见 `docs/12-s4-detailed-design.md` §5。
- S6 追踪矩阵终版必须追加 TC ID/结果/证据；不得留空。
- 关键分支（日志/不落盘/Range/endMs/认证/代理隔离）必须有显式测试，即使覆盖率达标。

## 6. 通过/失败判定

### 6.1 通过

- 所有 Must AC 通过；无阻塞/严重缺陷。
- QG-01～QG-13 达标；QG-14（S7）有明确计划。
- CR-02 条件全部关闭；否则 `0.1.0` 不发布。
- 日志哨兵 0；媒体文件/签名 0；Range 矩阵 100%；代理隔离 100%。
- 真实网络/登录样本证据已保存（脱敏）。

### 6.2 失败/阻塞

- 任一 Must AC 失败且无批准 CR。
- 出现明文 Cookie/完整签名 URL/音频文件。
- 代理可被任意 URL 利用/绑定非 loopback。
- 权限绕过/视频流请求。
- 真实网络核心路径不可用且无替代。

### 6.3 缺陷分级

| 级别 | 定义 | 处理 |
|---|---|---|
| Blocker | 安全/不落盘/无法启动/数据丢失 | 立即停止发布 |
| Critical | 主成功路径不可用/权限绕过 | 修复后重测 |
| Major | 关键异常路径错误/性能严重不达标 | 修复或 CR |
| Minor | 文案/布局/非关键体验 | 可排期，不阻塞 |

## 7. CR-02 关闭矩阵（S6 必须逐项签字）

| 条件 | 证据 | 关闭标准 | 未关闭 |
|---|---|---|---|
| SESSDATA 过期/撤销 | TC-23 日志/脱敏截图 | `AUTH_EXPIRED` 提示；可重新导入 | 条件通过（用户确认；缺日志/截图） |
| 跨域 Cookie | TC-23 重定向/代理测试 | 非 B 站域 Cookie 0 | 阻止发布 |
| 私有/付费/地区 | TC-23/26 真机 | `ACCESS_DENIED`；不绕过 | 阻止发布（无样本；需 CR） |
| P-05 休眠 | TC-24 真机 | 恢复可播放或明确错误；无崩溃 | 阻止发布 |
| P-06 403/410/412 | TC-25 mock+真实 | `STREAM_EXPIRED` + 一次重试 | 阻止发布 |
| P-11 权限/无音频/畸形 | TC-26 | 稳定错误；无视频请求 | 阻止发布 |
| P-07 soak | TC-27 | 0 媒体文件/签名 | 阻止发布 |

执行注记（2026-10-27）：跨域 Cookie 的代理/媒体链路已用固定假 Cookie 做运行时哨兵检查并通过（API `cookie_present=true`，媒体上游 `upstream_cookie_present=false`；见 `docs/15-s5-implementation-report.md` §4.4.4）。真实账号补充诊断：首次 nav 在 Cookie 已存在时返回 `api_code=-101`/`is_login=false`，重新保存 Cookie 后返回 `0`/`true`；view/player/playurl 均为 0；媒体上游 206 且 `client_cookie_present=false`、`upstream_cookie_present=false`；解析 6 章，播放/自动下一段通过（`docs/15` §4.4.7、`docs/evidence/s6-real-account/diagnostics-summary.json`）。SESSDATA 过期/撤销已由用户本机确认：退出 B 站账户后 UI 显示“Cookie 已保存，但登录校验未通过”，重新登录后显示“已登录 B 站账号/登录状态有效”（无日志/截图，`docs/evidence/s6-real-account/sessdata-revocation.json`）。仍不签字：完整 Cookie/重定向、私密/付费/地区（用户无样本、未购买充电视频、地区不测）、seek 明示、休眠/恢复、真实 403/410/412、干净 VM/CI。

补充（2026-10-27）：私密/付费/地区限制未测试（用户无可用 BV、未购买充电视频、地区限制不测）；该行仍阻止发布。按 `docs/change-requests.md` 的未决 CR 候选，需新 CR 决定替代验证或范围豁免，或补真实样本；不得口头豁免。

补充（2026-10-26）：TC-26 的 403/410/412、无音频、畸形/超大 JSON、WBI `-412` 映射已有单元/fixture 覆盖；真实权限/无音频/畸形响应样本仍待真机，因此 P-11 行仍不签字关闭。

## 8. 测试数据与证据管理

- 真实 Cookie 只在测试机凭据库；测试后 `auth-probe delete`/应用清除；不进入仓库/聊天/日志。
- 完整签名 URL 不落盘/不截图；只记录 host/路径前缀/状态/字节数。
- 录屏/截图避开账户信息；如需登录态，使用测试账号并脱敏。
- 证据目录（S6）：`docs/test-evidence/`（脱敏）；不提交大二进制/音频。
- 测试失败保留脱敏日志/错误码/traceId；不保留原始响应体。

## 9. S4 测试计划门禁自检

| 检查 | 结果 |
|---|---|
| AC-01～AC-20 全部有 TC | 通过 |
| CR-02 条件全部有 TC/关闭标准 | 通过 |
| 自动化 + 真机/手动两层 | 通过 |
| 安全/不落盘/日志/代理显式测试 | 通过 |
| 夹具脱敏规则 | 通过 |
| 每个 Must 有实现+测试任务 | 通过（交叉引用 §5） |
| 失败/缺陷/发布门禁 | 通过 |

**S4 测试计划结论：基线通过；S5 按任务补测试，S6 独立执行并关闭 CR-02。**
