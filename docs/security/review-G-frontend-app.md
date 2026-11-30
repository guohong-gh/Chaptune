# 模块 G：前端壳层与状态 — 防御性代码审查报告

> 审查对象：Chaptune（聆章）前端壳层（App / lib / types / main）。静态只读，未运行 build/test/lint/format，未执行 git 写操作。
> 基线说明：主智能体正在修改 `crates/stream-proxy`、`crates/adapters`、`crates/storage`，本报告不评判这三个 crate 的实现；引用其接口只按签名，标注「基线可能变动」。`src-tauri/src/main.rs` 完整性检查部分未审。

## 审查文件清单与实测行数

| 文件 | 实测行数（本次 Read） | 覆盖情况 |
|---|---|---|
| `src/App.tsx` | 1873 | 分段读完全部 1–1873 行 |
| `src/App.test.tsx` | 1043 | 读完全部 1–1043 行；仅核查异常路径覆盖，未做逐行健壮性审查 |
| `src/main.tsx` | 11 | 全覆盖 |
| `src/types.ts` | 263 | 全覆盖（类型声明，无逻辑） |
| `src/lib/api.ts` | 182 | 全覆盖 |
| `src/lib/format.ts` | 60 | 全覆盖 |
| `src/lib/tracks.ts` | 22 | 全覆盖 |
| `src/lib/playback.ts` | 9 | 全覆盖（仅速率档位常量与类型守卫） |
| `src/lib/account.ts` | 27 | 补读：`App.tsx:24` 导入，提示词范围未列 |
| `src/components/ErrorBanner.tsx` | 42 | 交叉读取，仅判断错误渲染归属；组件结论归模块 I |
| `src-tauri/src/commands.rs` | 374 | 全文读取，用于问题 6 的 Rust 侧校验对照 |

范围内未读文件：`src/lib/api.test.ts`（31 行）、`src/lib/format.test.ts`（50 行），提示词范围未列，未读。

### 0. 结论摘要

| S1 | S2 | S3 | S4 | 高置信 | 待确认 |
|---|---|---|---|---|---|
| 0 | 0 | 4 | 4 | 5 | 3 |

壳层未发现未授权可触发的安全缺陷。播放地址仅来自 `prepare_playback` 返回的 token URL；壳层无 HTML 注入/eval/远程脚本；监听器与定时器在范围内基本均有清理（一处一次性 setTimeout 未跟踪，已记 G-06）。主要缺口集中在命令层对自由文本字段（歌单名、分段标题、上报字符串）缺少长度/形状校验（G-01～G-04），服务层是否已兜底未核。

### 1. 发现清单

| 编号 | 级别 | 类别 | 位置 | 问题 | 原文摘录（≤3 行，用 `<br>` 分行） | 触发条件 | 影响 | 建议修复 | 置信度 |
|---|---|---|---|---|---|---|---|---|---|
| G-01 | S3 | 纵深防御缺失（输入校验） | `src-tauri/src/commands.rs:105-110`；调用点 `src/App.tsx:1363`、`src/lib/api.ts:48-49` | `create_playlist` 的 `name` 在命令层无长度/空白/字符校验，直接透传 service；前端长度限制在组件侧（模块 H/I），命令层未复核 | `pub async fn create_playlist(`<br>`    state: State<'_, AppState>,`<br>`    name: String,` | 用户在新建歌单对话框输入任意长度或异常字符组合；前端组件校验被绕过或缺失时，命令层不拦截 | 不越权、不执行代码；若 service 层也未校验，超长/异常名称进入本地存储。属纵深防御缺口 | 命令层对 `name` 做长度上限（与前端 80 字符一致）与纯空白校验 | 中 |
| G-02 | S3 | 纵深防御缺失（输入校验） | `src-tauri/src/commands.rs:90-97`；调用点 `src/App.tsx:1306`、`src/lib/api.ts:45-46` | `rename_track` 仅对 `track_id` 调 `require_id`，`title: Option<String>` 在命令层无长度/形状校验，直传 service | `pub async fn rename_track(`<br>`    track_id: String,`<br>`    title: Option<String>,` | 用户重命名分段输入任意文本；前端 hint 为 120 字符（`App.tsx:1845`），命令层未复核 | 标题回显在列表/播放栏，JSX 文本插值已转义，无 HTML 注入；异常长标题可能写入本地记录 | 命令层对 `title` 做长度上限与字符集兜底校验 | 中 |
| G-03 | S3 | 纵深防御缺失（输入校验） | `src-tauri/src/commands.rs:113-120`；调用点 `src/App.tsx:1384-1387`、`src/lib/api.ts:50-51` | `rename_playlist` 仅对 `playlist_id` 调 `require_id`，`name: String` 命令层无校验 | `pub async fn rename_playlist(`<br>`    playlist_id: String,`<br>`    name: String,` | 用户重命名歌单输入任意文本；前端组件长度限制（`App.tsx:1856`，80 字符）不在命令层兜底 | 同 G-01：异常名称进入本地存储的纵深防御缺口 | 命令层对 `name` 做长度上限与空白校验 | 中 |
| G-04 | S3 | 纵深防御缺失（输入校验） | `src-tauri/src/commands.rs:314-327`；调用点 `src/App.tsx:520-533`、`src/lib/api.ts:96-121` | `record_playback_progress` 的 `bvid`/`title`/`author`/`cover_url` 字符串字段在命令层无长度/形状校验；数值字段由 Rust 类型反序列化约束 | `bvid: String,`<br>`title: String,`<br>`author: Option<String>,` | 上报数据来自服务端响应元数据、track 标题（含用户自定义标题）与 feed 元数据；非自由文本直输 | 异常长字段写入本地观看记录，并可能由 service 回传 B 站历史接口；命令层无上限兜底 | 命令层对字符串字段设长度上限；`cover_url` 做协议/域名白名单复核 | 中 |
| G-05 | S4 | 一致性（标识未校验） | `src-tauri/src/commands.rs:40-45`、`48-53`、`56-59`、`224-229` | `get_video`/`prepare_playback`/`release_stream`/`poll_qr_login` 的 id/token/qrcode_key 未走 `require_id`；与其他标识类命令（如 `set_favorite` `commands.rs:85`）不一致 | `pub fn release_stream(state: State<'_, AppState>, token: String) -> Result<(), AppError> {` | 这些标识均由服务端下发、前端 ref/state 持有；壳层 UI 没有入口让用户直接填入任意值 | 当前不可被外部构造利用；命令层缺少形状/长度一致性校验 | 对标识参数统一复用 `require_id` 或等价校验 | 高 |
| G-06 | S4 | 资源清理（定时器未跟踪） | `src/App.tsx:641-660`；effect cleanup `src/App.tsx:735-751` | `onMediaPause` 内的 250ms `window.setTimeout` 未保存句柄，cleanup 中没有 `clearTimeout`；回调靠 `cancelled`/`advanced`/`isActiveSource()` 早退 | `window.setTimeout(() => {`<br>`  if (cancelled \|\| advanced \|\| !isActiveSource()) {`<br>`    return;` | 暂停事件后 250ms 内切歌或组件卸载；定时器仍会触发一次 | 一次性短定时器，回调早退不污染状态；极端残留一个空跑回调 | 保存 timeout 句柄并在 cleanup 中 `clearTimeout` | 高 |
| G-07 | S4 | 状态膨胀（ref 只增不删） | `src/App.tsx:246`、`src/App.tsx:966` | `feedMetaRef` 按 `sourceVideoId` 追加元数据，全生命周期无淘汰/清除；`videoDurationsRef`/`videoTitlesRef` 有 effect 重建（`App.tsx:268-281`），该 ref 没有 | `feedMetaRef.current[sourceVideoId] = meta;` | 会话内连续播放多条来源视频；条目随播放历史累积 | 纯内存映射，不持久化；条目大小为作者/封面元数据，膨胀速度受播放条数约束 | 退出视图或切换账号时清理对应条目，或加上限淘汰 | 高 |
| G-08 | S4 | 敏感值落盘（诊断残留） | `src/App.tsx:107`、`src/App.tsx:110-122` | `chaptune.playbackTrace` 诊断数组持久化在 localStorage，无清除入口；上限 40 条，内容为事件名/时间戳/播放位置 | `list.push({ at: Date.now(), event, t: currentTime });`<br>`window.localStorage.setItem(`<br>`  PLAYBACK_TRACE_KEY, JSON.stringify(list.slice(-40)),` | 应用每次播放暂停/可见性变化都追加；卸载/重置不自动清空 | 已核对写入点（`App.tsx:314-317,627,639,652,657,667,674,721`），不含 cookie/token/URL/标题；属诊断数据残留 | 提供诊断清除入口，或在退出时清空该键 | 高 |

### 2. 待确认

| 编号 | 位置 | 疑问 | 验证方法 |
|---|---|---|---|
| T-1 | `src-tauri/src/commands.rs:90-97,105-110,113-120,314-327` | service 层是否对歌单名、分段标题、进度上报字符串字段做长度/字符/域名校验？命令层未见校验，service 层情况未核（`crates/adapters`/`crates/storage` 基线可能变动） | 由对应模块读 service 写入与历史上报路径；补跑边界长度用例 |
| T-2 | `src/App.tsx:110-122` | playbackTrace 的 `event` 字符串全集是否始终固定枚举？当前 shell 内写入点均为固定事件名 + `document.visibilityState`，未含标题/URL；后续若新增事件类型需复查 | 核对所有 `tracePlayback(` 调用点的实参取值域 |
| T-3 | `src-tauri/src/commands.rs:40-59,224-229` | 未走 `require_id` 的标识参数，service 层是否按本地存在性查询并对未知 id/token 返回错误，而非透传底层存储 | 读 service 对应查询路径（归属其他模块）；构造未知 id 观察返回 |

### 3. 冗余与死代码

| 位置 | 类型（未使用导出 / 死分支 / 重复实现 / 冗余依赖） | 依据 |
|---|---|---|
| `src/lib/tracks.ts:8` | 已使用导出 | `savedTrackToTrack` 被 `App.tsx:1533,1548,1563` 调用 |
| `src/lib/format.ts:3,18,22,33,43,57` | 已使用导出 | `clamp` 用于 `App.tsx:508,513,578,984`；`strategySummary` 用于 `App.tsx:1648`；其余函数在组件侧引用，shell 调用点已核 |
| `src/lib/playback.ts:6` | 已使用导出 | `isPlaybackRate` 用于 `App.tsx:170`；`PlaybackRate` 类型用于 `App.tsx:227,242,301` |
| `src/lib/account.ts:13` | 已使用导出 | `deriveAccountLoginState` 用于 `App.tsx:203` |
| `src/App.tsx` 全文件 | 未发现死分支 | 所有 `useCallback`/handler 均有渲染层或 effect 引用；`resolved.warnings`（`App.tsx:1658`）在解析路径有赋值（`App.tsx:1065`） |

组件侧导出与未使用依赖未扫描，归属模块 H/I。

### 4. 与威胁模型的偏差

| 威胁模型条目（引 docs/09 §1 原句） | 实现现状 | 判定 |
|---|---|---|
| §1.1「前端不能传目标 URL；只能拿注册 token」（`docs/09-nonfunctional-design.md:17`） | `<audio>` 的 src 唯一赋值点为 `App.tsx:731` `audio.src = source.streamUrl;`，值来自 `prepare_playback` 返回（`App.tsx:835-841`、`api.ts:36-37`）；shell 内无前端拼接的媒体 URL，无 `hdslb.com` 媒体地址赋值 | 符合 |
| §1.1「Cookie ……不写 DB/日志/前端持久化」（`docs/09-nonfunctional-design.md:18`） | shell 内无 `document.cookie`、`sessionStorage`、`indexedDB`；`localStorage` 键仅为界面偏好与播放诊断（见 §5 附表 B）；cookie 字符串仅经 `invoke("import_cookie")` 传递（`App.tsx:1200`、`api.ts:71-72`），前端不落地 | 符合（前端侧；Rust 凭据存储归属其他模块） |
| §1.5「前端不启用 `dangerouslySetInnerHTML`；错误/标题按文本渲染」（`docs/09-nonfunctional-design.md:74`） | 范围内文件无 `dangerouslySetInnerHTML`/`innerHTML`/`insertAdjacentHTML`/`outerHTML`/`document.write`；标题、notice、错误均为 JSX 文本插值。全仓唯一危险 API 命中在 `src/components/QrLoginPanel.tsx:134`，属模块 I 范围，本模块不判定 | 符合（shell 范围）；范围外交由模块 I/A |
| §1.5「不使用 `unsafe-eval`；不加载远程脚本/字体/图片」（`docs/09-nonfunctional-design.md:72`） | shell 内无 `eval(`/`new Function`；无远程脚本/字体引用；`console.*` 全仓检索为 0 命中。CSP 实际下发配置属 Rust/构建侧，未核 | 部分符合（前端代码侧符合；CSP 未验证） |
| §1.1「恶意 API 响应/超大字段 → 响应大小上限、字段类型校验、标题长度限制」（`docs/09-nonfunctional-design.md:22`） | shell 将后端返回的 library/favorites/playlists/resolved/playlistDetail 整份镜像进 state，前端侧无列表条数或标题长度的二次上限兜底；`feedMetaRef` 条目只增不删（G-07） | 部分偏差：前端未做二次兜底，依赖后端响应上限（后端归属其他模块，基线可能变动） |

### 5. 本次未覆盖

**逐文件覆盖与未读说明**

- `src/App.tsx`：已读 1–1873 行，全文覆盖；问题 3/4 的穷举结论基于该全文。
- `src/App.test.tsx`：已读 1–1043 行。已见异常路径用例：结构化解析错误（700–718）、媒体错误并释放活动流（720–779）、过期 profile 丢弃（283–327）、过期 feed 解析丢弃（483–542）；未见 `preparePlayback`/`listLibrary`/`importCookie` 拒绝路径的用例。按协议不报测试覆盖率缺陷，仅记录事实。
- `src/main.tsx`：1–11 行全覆盖；仅 `createRoot` + `StrictMode` 挂载，无监听器/定时器。
- `src/types.ts`：1–263 行全覆盖；纯类型声明，无可执行逻辑。
- `src/lib/api.ts`：1–182 行全覆盖；`invoke` 封装与三个 `listen*` 事件封装均已核。
- `src/lib/format.ts`：1–60 行全覆盖；数值/日期格式化，`Number.isFinite` 兜底。
- `src/lib/tracks.ts`：1–22 行全覆盖；标题选取与 SavedTrack→Track 映射，无状态/网络逻辑。
- `src/lib/playback.ts`：1–9 行全覆盖；仅速率档位常量 `[0.5, 1, 1.25, 1.5, 2, 2.5, 3]` 与 `isPlaybackRate` 类型守卫，无播放控制逻辑。
- `src/lib/account.ts`：1–27 行补读（`App.tsx:24` 依赖）；纯账号态派生函数。
- `src/lib/api.test.ts`（31 行）、`src/lib/format.test.ts`（50 行）：未读，提示词范围未列。
- `src/components/**`：属模块 H/I，本模块不立编号、不下结论。范围外命中汇总：`QrLoginPanel.tsx:134` `dangerouslySetInnerHTML`（交模块 I/A）；`PlayerBar.tsx:76-77` `pointerdown` 监听与清理；`QrLoginPanel.tsx:66/83` `setTimeout`/`clearTimeout`；`ResourceDashboard.tsx:188/194` `setInterval`/`clearInterval`；`hdslb.com` 封面 URL 仅出现在 `AccountView.test.tsx`、`FeedView.test.tsx` 测试夹具。
- `crates/stream-proxy`、`crates/adapters`、`crates/storage`：实现未读，接口只按签名引用，基线可能变动。
- `src-tauri/src/main.rs`：完整性检查部分属待改区，未审。

**未验证假设**

- 假设 service 层已对自由文本字段与列表规模做后端兜底；若后端同样缺失，G-01～G-04 的实际严重度需上调重估。
- 假设 `prepare_playback` 返回的 `streamUrl` 经后端注册为 loopback 代理地址；前端未校验协议/host，该校验归属代理/适配器模块。
- 假设 CSP 按 §1.5 配置下发；本模块未读 Tauri 配置文件。

**未跑命令**

- 未运行 build、test、lint、format；未执行任何改变仓库状态的命令；未联网检索 CVE。
- 基线说明：本报告按审查当时的工作区状态采集行号与内容。此后主智能体已修复 B-01/B-03/B-04/C-01/A-02/D-01，并调整了 docs/07、docs/09 的口径，crates/stream-proxy / crates/adapters / crates/storage 及相关文档的行号可能与当前工作区不一致；本报告不对齐重编，也不据此改判任何条目。

### 附表 A：监听器 / 定时器 / RAF 穷举（问题 3、4）

范围内（`App.tsx`/`api.ts`/`main.tsx`/`lib/*`/`types.ts`）逐处列出；RAF 全仓范围内 0 命中。

| # | 位置 | 类型 | 挂载点 | cleanup 情况 | 依据行号 |
|---|---|---|---|---|---|
| A1 | `src/App.tsx:318` | `document.addEventListener("visibilitychange", …)` | effect `[]` | 已清理：`document.removeEventListener` | 挂载 318；清理 324；effect 311–329 |
| A2 | `src/App.tsx:320` | `addEventListener("freeze", …)`（document 生命周期） | effect `[]` | 已清理：`removeEventListener("freeze")` | 挂载 320；清理 325 |
| A3 | `src/App.tsx:321` | `addEventListener("resume", …)`（document 生命周期） | effect `[]` | 已清理：`removeEventListener("resume")` | 挂载 321；清理 326 |
| A4 | `src/App.tsx:322` | `window.addEventListener("pagehide", …)` | effect `[]` | 已清理：`window.removeEventListener` | 挂载 322；清理 327 |
| A5 | `src/App.tsx:334` | Tauri 事件 `listenCloseRequests` | effect `[]` | 已清理：`unlisten?.()`；`disposed` 标志处理晚 resolved | 订阅 334；unlisten 349；cleanup 354–357 |
| A6 | `src/App.tsx:428` | Tauri 事件 `listenStreamErrors` | effect `[]` | 已清理：`unlisten?.()`；`disposed` 标志兜底 | 订阅 428；unlisten 446；cleanup 453–456 |
| A7 | `src/App.tsx:677` | `audio.addEventListener("loadedmetadata", …)` | effect `[source]` | 已清理：`removeEventListener` | 挂载 677；清理 737 |
| A8 | `src/App.tsx:678` | `audio.addEventListener("timeupdate", …)` | effect `[source]` | 已清理 | 挂载 678；清理 738 |
| A9 | `src/App.tsx:679` | `audio.addEventListener("ended", …)` | effect `[source]` | 已清理 | 挂载 679；清理 739 |
| A10 | `src/App.tsx:680` | `audio.addEventListener("error", …)` | effect `[source]` | 已清理 | 挂载 680；清理 740 |
| A11 | `src/App.tsx:681` | `audio.addEventListener("playing", …)` | effect `[source]` | 已清理 | 挂载 681；清理 741 |
| A12 | `src/App.tsx:682` | `audio.addEventListener("pause", …)` | effect `[source]` | 已清理 | 挂载 682；清理 742 |
| A13 | `src/App.tsx:683` | `audio.addEventListener("waiting", …)` | effect `[source]` | 已清理 | 挂载 683；清理 743 |
| A14 | `src/App.tsx:684` | `audio.addEventListener("stalled", …)` | effect `[source]` | 已清理 | 挂载 684；清理 744 |
| A15 | `src/App.tsx:641` | `window.setTimeout(…, 250)`（暂停后续播尝试） | `onMediaPause` 回调内 | **未清理**：句柄未保存，cleanup 无 `clearTimeout`；回调以 `cancelled`/`advanced`/`isActiveSource()` 早退（G-06） | 挂载 641–660；cleanup 735–751 |
| A16 | `src/App.tsx:692` | `window.setInterval(…, 1000)`（卡顿看门狗） | effect `[source]` | 已清理：`window.clearInterval(stallWatchdog)` | 挂载 692；清理 745 |
| A17 | `src/App.tsx:758` | `window.setTimeout(…, 3500)`（notice 自动关闭） | effect `[notice]` | 已清理：`window.clearTimeout(timer)` | 挂载 758；清理 759 |
| A18 | `src/App.tsx:770` | Tauri 事件 `listenTopChanges` | effect `[]` | 已清理：`unlisten?.()`；`disposed` 标志兜底 | 订阅 770；unlisten 779；cleanup 783–786 |
| A19 | `src/lib/api.ts:131` | `listen("playback://stream-error", …)` | 封装函数，UnlistenFn 返回给调用方 | 清理责任在 App 侧（A6） | 128–134 |
| A20 | `src/lib/api.ts:138` | `listen("close-requested", …)` | 封装函数 | 清理责任在 App 侧（A5） | 137–139 |
| A21 | `src/lib/api.ts:145` | `listen<boolean>("top-changed", …)` | 封装函数 | 清理责任在 App 侧（A18） | 142–146 |
| A22 | `src/App.tsx:1408` | `window.confirm(…)` | 删除歌单确认对话框 | 非监听器/定时器，无清理义务；原生同步对话框 | 1407–1412 |

进度与倍速核对（问题 4）：`queueRef`/`currentTrackRef`/`autoNextRef`/`rateRef`/`phaseRef` 与 state 双向同步（`App.tsx:260,264,284,301,305`），回调内读 ref 而非首次渲染闭包 state；`onTimeUpdate`/`onEnded` 以 `isActiveSource()`（542–543）比对 streamToken 防过期回调；`advanced` 标志防止 `timeupdate` 与 `ended` 重复推进（581,595）；倍速在 effect（293–298）、换源（539–540）、`loadedmetadata` 兜底（550–552）与手动切换（1177–1180）四处回写，未观察到进度漂移缺陷。

### 附表 B：敏感值落盘检索（问题 5）

| 位置 | 存储 | 键 | 写入内容 | 是否敏感 | 依据 |
|---|---|---|---|---|---|
| `src/App.tsx:112-118` | `window.localStorage` | `chaptune.playbackTrace` | 最近 40 条 `{ at, event, t: currentTime }`；事件名/时间戳/播放位置 | 否（未含 cookie/token/账号/URL/标题）；无清除入口（G-08） | 键 107；读写 110–122 |
| `src/App.tsx:127-142` | `window.localStorage` | `chaptune.alwaysOnTop` | `"1"`/`"0"` 布尔偏好 | 否 | 键 103；读写 125–146 |
| `src/App.tsx:127-142` | `window.localStorage` | `chaptune.showCovers` | `"1"`/`"0"` 布尔偏好 | 否 | 键 104；读写 125–146 |
| `src/App.tsx:151-160` | `window.localStorage` | `chaptune.closeAction` | `"tray"`/`"quit"` 枚举 | 否 | 键 105；读写 149–164 |
| `src/App.tsx:168-181` | `window.localStorage` | `chaptune.playbackRate` | 速率数值字符串，经 `isPlaybackRate` 守卫 | 否 | 键 106；读写 166–185 |

- `sessionStorage`：范围内 0 命中。
- `document.cookie`：范围内 0 命中。
- `indexedDB`：范围内 0 命中。
- Cookie 本身：仅以字符串参数经 `invoke("import_cookie")` 传递（`App.tsx:1200`、`api.ts:71-72`），前端不持久化；Rust 侧存储归属其他模块。

### 附表 C：IPC 调用面与 Rust 侧校验对照（问题 6）

`api.ts:30-125` 共封装 35 个命令。参数来源标注：**直输**＝输入框/对话框文本；**服务端下发**＝来自 Rust 返回值或列表项；**无参**。Rust 行号均来自本次读取的 `src-tauri/src/commands.rs` 全文。

| 前端封装（`api.ts`） | 命令名 | 参数来源 | Rust 侧校验（`commands.rs` 行号） | 判定 |
|---|---|---|---|---|
| `runtime` 31 | `get_runtime_config` | 无参 | 13–15，无参数 | 无需校验 |
| `getResourceStats` 32 | `get_resource_stats` | 无参 | 18–20 | 无需校验 |
| `parseVideo` 33 | `parse_video` | 直输：链接/BV 号文本（`App.tsx:1060`） | 27–30：trim、空值、`len() > 2048` → `InvalidUrl`；其余解析交 service | 命令层有长度/空值校验 |
| `listLibrary` 34 | `list_library` | 无参 | 35–37 | 无需校验 |
| `getVideo` 35 | `get_video` | 服务端下发：library 列表项 id | 40–45：`video_id: String` 无 `require_id`（G-05，T-3） | 命令层未校验形状 |
| `preparePlayback` 36-37 | `prepare_playback` | 服务端下发：track id | 48–53：`track_id: String` 无 `require_id`（G-05） | 命令层未校验形状 |
| `releaseStream` 38 | `release_stream` | 服务端下发：`sourceRef` 内 token | 56–59：`token: String` 无校验（G-05） | 命令层未校验形状 |
| `getSettings` 39 | `get_settings` | 无参 | 62–64 | 无需校验 |
| `setAutoplayNext` 40-41 | `set_autoplay_next` | UI 开关布尔 | 67–71：`enabled: bool`，类型反序列化约束 | 类型校验 |
| `listFavorites` 42 | `list_favorites` | 无参 | 75–77 | 无需校验 |
| `setFavorite` 43-44 | `set_favorite` | track id（列表项）+ 布尔 | 80–86：`require_id(&track_id)`（85）；`favorite: bool` | id 已校验 |
| `renameTrack` 45-46 | `rename_track` | track id + **直输标题** | 90–97：`require_id(&track_id)`（95）；`title` 无校验（G-02） | 标题命令层未校验 |
| `listPlaylists` 47 | `list_playlists` | 无参 | 100–102 | 无需校验 |
| `createPlaylist` 48-49 | `create_playlist` | **直输歌单名** | 105–110：无校验（G-01） | 命令层未校验 |
| `renamePlaylist` 50-51 | `rename_playlist` | playlist id + **直输歌单名** | 113–120：`require_id(&playlist_id)`（118）；`name` 无校验（G-03） | 名称命令层未校验 |
| `deletePlaylist` 52-53 | `delete_playlist` | playlist id（列表项） | 123–128：`require_id`（127） | id 已校验 |
| `getPlaylist` 54-55 | `get_playlist` | playlist id（列表项） | 132–137：`require_id`（136） | id 已校验 |
| `addToPlaylist` 56-57 | `add_to_playlist` | playlist id + track id（列表项） | 141–148：双 `require_id`（146–147） | id 已校验 |
| `removeFromPlaylist` 58-59 | `remove_from_playlist` | 同上 | 152–158：双 `require_id`（157–158） | id 已校验 |
| `movePlaylistItem` 60-69 | `move_playlist_item` | 双 id + `direction` 枚举 | 166–173：双 `require_id`；`direction: MoveDirection` 由 Tauri 反序列化枚举约束 | id 已校验；枚举类型校验 |
| `getAuthStatus` 70 | `get_auth_status` | 无参 | 188–190 | 无需校验 |
| `importCookie` 71-72 | `import_cookie` | **直输 cookie 文本**（粘贴框，组件归属模块 I） | 193–199：`cookie.len() > 16 * 1024` → `InvalidCookie`；形状归一化交 service | 命令层有长度上限 |
| `clearCookie` 73 | `clear_cookie` | 无参 | 204–206 | 无需校验 |
| `checkAuth` 74 | `check_auth` | 无参 | 209–211 | 无需校验 |
| `getAccountProfile` 75 | `get_account_profile` | 无参 | 214–216 | 无需校验 |
| `startQrLogin` 76 | `start_qr_login` | 无参 | 219–221 | 无需校验 |
| `pollQrLogin` 77-78 | `poll_qr_login` | 服务端下发：`qrcodeKey`（start 返回值） | 224–228：`qrcode_key: String` 无校验（G-05） | 命令层未校验形状 |
| `feedFavoriteFolders` 79-80 | `feed_favorite_folders` | 无参 | 232–235 | 无需校验 |
| `feedFavoriteItems` 81-82 | `feed_favorite_items` | `mediaId`（收藏夹列表项）+ 页码 | 239–244：`media_id: i64`、`page: u32` 类型约束；无页码上界 | 类型校验，页码未限界 |
| `feedFollowings` 83-84 | `feed_followings` | 页码 | 248–252：`page: u32`；无页码上界 | 类型校验，页码未限界 |
| `feedSpaceVideos` 85-86 | `feed_space_videos` | `mid`（UP 列表项）+ 页码 | 256–261：`mid: i64`、`page: u32`；无页码上界 | 类型校验 |
| `feedWatchLater` 87 | `feed_watch_later` | 无参 | 265–267 | 无需校验 |
| `feedHistory` 88-89 | `feed_history` | 服务端下发：cursor（上一页返回值） | 270–274：`cursor: Option<String>` 无长度校验 | 命令层未校验 |
| `syncWatchHistory` 90-91 | `sync_watch_history` | 内部默认值（pages=10, force=false） | 279–286：`Option<u32>`/`Option<bool>`，默认值兜底；无 pages 上界 | 类型校验，页数未限界 |
| `listWatchRecords` 92-93 | `list_watch_records` | 内部默认值（limit=200） | 291–295：`limit: Option<u32>`，默认 200；无显式上界 clamp | 类型校验，limit 未限界 |
| `listWatchRecordsByMid` 94-95 | `list_watch_records_by_mid` | `mid`（列表项）+ limit 默认 200 | 299–306：`mid: i64`、`limit: Option<u32>`；limit 未限界 | 类型校验 |
| `recordPlaybackProgress` 96-121 | `record_playback_progress` | track 元数据 + 位置数值；title/author/coverUrl 来自响应或自定义标题 | 314–327：数值 `u32`/`i64` 类型约束；字符串字段无长度校验（G-04） | 字符串命令层未校验 |
| `setAlwaysOnTop` 122-123 | `set_always_on_top` | UI 开关布尔 | 348：`enabled: bool` | 类型校验 |
| `hideMainWindow` 124 | `hide_main_window` | 无参 | 360–366 | 无需校验 |
| `quitApp` 125 | `quit_app` | 无参 | 371–373 | 无需校验 |

### 收尾自检

- [x] 每条 S1/S2 都有 `路径:行号` 和原样摘录（本模块无 S1/S2；S3/S4 条目均附位置与摘录）
- [x] 没有一条是纯风格问题
- [x] 没有把设计意图白名单里的行为当漏洞
- [x] 第 5 节不为空，逐文件写明覆盖/未读/假设/未跑命令
- [x] 所有行号来自实际 Read 到的内容，未估算
