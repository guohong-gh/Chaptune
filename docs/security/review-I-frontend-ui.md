# 模块 I：播放 / 账户 / 对话框组件 — 防御性代码审查报告

- 审查范围：见 `docs/security/prompts/09-I-frontend-ui.md`（`src/components/` 下 9 个组件及其测试 fixture）。
- 审查方式：静态只读；未执行 build/test/lint/format，未做任何 git 写操作，未安装工具，未输出可执行载荷。
- 判定标准：`docs/security/prompts/00-protocol.md`（本轮修订版，§1 含独立「原文摘录」列，§5 逐文件覆盖声明）。
- 边界：`src/App.tsx`、`src/lib/*` 属模块 G；`FeedView`/`TrackList`/`PlaylistView`/`PlaylistIndex`/`FavoritesView`/`Library`/`Sidebar` 属模块 H；本报告不在 G/H 范围文件内立条目。`crates/stream-proxy`、`crates/adapters`、`crates/storage` 实现不评判，引用 `crates/storage` 的校验声明处均标注「基线可能变动」；`src-tauri/src/main.rs` 完整性检查部分未审。

## 审查文件清单与实测行数

行数均以本次 Read 结果为准（提示词预扫行数仅作交叉校验，未抄入本报告）。

| 文件 | 实测行数 | 读取情况 |
|---|---|---|
| `src/components/PlayerBar.tsx` | 225 | 全文读完（1–225） |
| `src/components/AccountView.tsx` | 175 | 全文读完（1–175） |
| `src/components/SavedTrackList.tsx` | 151 | 全文读完（1–151） |
| `src/components/RenameDialog.tsx` | 104 | 全文读完（1–104） |
| `src/components/AddToPlaylistDialog.tsx` | 105 | 全文读完（1–105） |
| `src/components/CloseDialog.tsx` | 65 | 全文读完（1–65） |
| `src/components/ErrorBanner.tsx` | 41 | 全文读完（1–41） |
| `src/components/Header.tsx` | 68 | 全文读完（1–68） |
| `src/components/ResourceDashboard.tsx` | 369 | 全文读完（1–369） |
| `src/components/AccountView.test.tsx` | 152 | 全文读完，仅核对 fixture |
| `src/components/RenameDialog.test.tsx` | 47 | 全文读完，仅核对 fixture |
| `src/components/SavedTrackList.test.tsx` | 127 | 全文读完，仅核对 fixture |
| `src/components/PlayerBar.test.tsx` | 139 | 全文读完，仅核对 fixture |
| `src/components/CloseDialog.test.tsx` | 31 | 全文读完，仅核对 fixture |
| `src/components/ErrorBanner.test.tsx` | 40 | 全文读完，仅核对 fixture |
| `src/components/ResourceDashboard.test.tsx` | 89 | 全文读完，仅核对 fixture |

范围内不存在 `AddToPlaylistDialog.test.tsx`、`Header.test.tsx`（Glob `src/components/*.test.tsx` 已确认）。

### 0. 结论摘要

| S1 | S2 | S3 | S4 | 高置信 | 待确认 |
|---|---|---|---|---|---|
| 0 | 0 | 1 | 6 | 5 | 4 |

未发现未授权即可触发或直接导致凭据泄漏 / 任意代码执行 / 用户数据外泄的问题（S1/S2 为 0）。范围内外部字符串均走 React 文本插值（自动转义），grep 未命中 `dangerouslySetInnerHTML` / `innerHTML` / `eval(` / `new Function` / `localStorage` / `sessionStorage` / `document.cookie`。主要缺口集中在：三个模态对话框的焦点管理（无焦点陷阱、无 Esc 关闭、无关闭后焦点归位、其中两个无自动聚焦）；名称输入三层均未过滤 C0 控制字符；错误横幅原样展示 `error.message`，组件层无脱敏；播放控件在非 loading 态无连点防抖。所有后端命令幂等性、父层状态重置、后端错误映射分别归属模块 E/G/F，本报告只做归属引用，不下结论。

#### 必答问题逐条结论

| Q 编号 | 一句话结论 | 落在 §1/§2 的哪个编号 |
|---|---|---|
| Q1 输入校验 | 长度上限与空白校验：前端 + `crates/storage` 双层兜底（track 名 120 字符、歌单名 80 字符）；`commands.rs` 命令层对名称本身无校验。控制字符（换行/回车/NUL 等）三层均无过滤。 | §1 I-05；§2 C-02 |
| Q2 对话框行为 | 三个对话框均无 Esc 关闭、无焦点陷阱、无关闭后焦点归位；仅 `RenameDialog` 打开时自动聚焦。逐项状态见下方「对话框行为逐项表」。 | §1 I-01、I-02、I-03、I-04 |
| Q3 错误展示 | `ErrorBanner` 原样渲染 `error.message` / `error.code`，`traceId` 截断 8 位；组件层不做 URL/路径/SQL 脱敏。原始错误串是否含上游细节取决于后端映射（模块 F）与 `lib/api` 归一化（模块 G），本模块未闭合。 | §1 I-06；§2 C-01 |
| Q4 ResourceDashboard | 数据来自 `commands.getResourceStats()`；`ResourceStats` 类型无进程名字段，前端只展示聚合数值与进程计数，不展示其他进程名；1 秒采样，页面隐藏跳过、卸载清定时器、在飞去重、历史截断 60 条。后端采集实现属模块 F。 | 无独立条目；见 §4 与 §5 |
| Q5 PlayerBar 连点/音量 | 前端仅有 `!track \|\| loading` 禁用；非 loading 态快速连点会重复触发父层 handler，组件内无防抖/在飞去重。重复 `prepare_playback` 的后端幂等性属模块 E（基线可能变动）。音量为受控 prop，组件层不持久化；`Settings` 类型无 volume 字段；无静音控件。 | §1 I-07；§5 |
| Q6 AccountView | 展示头像 URL、昵称、UID、最近校验时间；头像加载失败回退字母。组件本身不持有账号态/凭据，退出清理依赖父层 `onClear` 链路（模块 G）。 | §2 C-03、C-04 |
| Q7 SavedTrackList | 纯展示组件，无 `useState`/本地乐观状态；收藏、重命名、移除、排序全部委托 props。乐观更新与失败回滚在父层（模块 G/H），本组件层不是 UI 与 DB 不一致的来源。 | 无独立条目；见 §5 |

##### 对话框行为逐项表（问题 2）

| 对话框 | Esc 关闭 | 焦点陷阱 | 打开自动聚焦 | 关闭后焦点归位 |
|---|---|---|---|---|
| `RenameDialog.tsx` | 无（组件内无 keydown/Escape 监听；`src/` 全局 grep `keydown`/`Escape`/`onKeyDown` 0 命中） | 无（无 Tab 循环、无背景 `inert`、无焦点容器约束） | 有（`autoFocus`，`RenameDialog.tsx:82`） | 无（未记录触发元素、关闭后未 `focus()` 回去） |
| `AddToPlaylistDialog.tsx` | 无 | 无 | 无（输入框 `AddToPlaylistDialog.tsx:87-95` 无 `autoFocus`） | 无 |
| `CloseDialog.tsx` | 无 | 无 | 无（首个可聚焦元素为复选框，`CloseDialog.tsx:36-40`） | 无 |

### 1. 发现清单

| 编号 | 级别 | 类别 | 位置 | 问题 | 原文摘录（≤3 行，用 `<br>` 分行） | 触发条件 | 影响 | 建议修复 | 置信度 |
|---|---|---|---|---|---|---|---|---|---|
| I-01 | S3 | 健壮性 / 可访问性 | `src/components/RenameDialog.tsx:52-58`；`src/components/AddToPlaylistDialog.tsx:38-44`；`src/components/CloseDialog.tsx:14-20` | 三个模态对话框均无焦点陷阱：`role="dialog"` + `aria-modal="true"` 已声明，但焦点可通过 Tab/Shift+Tab 逃逸到背景页面控件，背景未置为 `inert`。 | `RenameDialog.tsx:55-57`<br>`role="dialog"`<br>`aria-modal="true"`<br>`aria-labelledby="rename-dialog-title"` | 对话框打开后用键盘 Tab 遍历，或鼠标点击背景区域；焦点离开 dialog 节点。 | 键盘 / 读屏用户焦点逃逸到不可见背景控件；按提示词口径，焦点陷阱缺失在桌面应用记 S3（纵深防御 / 可访问性缺口，当前不可直接利用）。 | 在 dialog 容器内实现 Tab 焦点循环（首/尾可聚焦元素回绕），打开时将背景标记 `inert` 或禁用背景控件；与 I-02/I-03 一并补。 | 高 |
| I-02 | S4 | 可访问性 | `src/components/RenameDialog.tsx:52`；`src/components/AddToPlaylistDialog.tsx:38`；`src/components/CloseDialog.tsx:14` | 三个对话框均未绑定 Esc 键关闭处理；`src/` 内 grep `keydown`/`Escape`/`onKeyDown`/`addEventListener("key` 0 命中。 | `CloseDialog.tsx:14`<br>`<div className="modal-backdrop" role="presentation">` | 对话框打开时按 Esc。 | 与常见模态交互不一致；不影响数据安全，记 S4。 | 在 dialog 层（或统一 modal 封装）监听 `Escape` 触发 `onClose`，`busy` 期间与现有取消按钮同样禁用。 | 高 |
| I-03 | S4 | 可访问性 | `src/components/RenameDialog.tsx:61-69`；`src/components/AddToPlaylistDialog.tsx:50-58`；`src/components/CloseDialog.tsx:23-30` | 对话框关闭后焦点未归位到触发元素：组件未记录打开前的触发按钮引用，关闭回调只卸载 dialog，无 `focus()` 还原。 | `RenameDialog.tsx:65`<br>`onClick={onClose}`<br>`disabled={busy}` | 从列表行按钮打开对话框，保存/取消/× 关闭后继续键盘操作。 | 焦点落在 body 或已卸载节点上，键盘用户需重新定位；记 S4。 | 打开时记录 `document.activeElement`，关闭后在 effect 中还原焦点。 | 高 |
| I-04 | S4 | 可访问性 | `src/components/AddToPlaylistDialog.tsx:87-95`；`src/components/CloseDialog.tsx:36-40` | `AddToPlaylistDialog` 输入框与 `CloseDialog` 均无打开自动聚焦；仅 `RenameDialog` 有 `autoFocus`。 | `AddToPlaylistDialog.tsx:88-91`<br>`id="new-playlist-name"`<br>`className="text-input"`<br>`value={name}` | 对话框打开后直接键盘输入。 | 新建歌单时首击需先点输入框；退出确认对话框首焦点落在复选框而非主操作；记 S4。 | 对主要输入框加 `autoFocus`，或在 dialog 挂载 effect 中聚焦首个可交互元素。 | 高 |
| I-05 | S4 | 防御性编程 | 前端：`src/components/RenameDialog.tsx:79`；`src/components/AddToPlaylistDialog.tsx:91`。命令层：`src-tauri/src/commands.rs:90-97`、`105-110`、`113-120`。存储层（基线可能变动）：`crates/storage/src/sqlite.rs:447-456`、`1058-1068` | 名称输入三层均未过滤 C0 控制字符（`\n`、`\r`、`\0` 及其他控制符）：前端 `onChange` 原样存入 state；命令层透传；存储层只做 trim + 空白拒绝 + 字符数上限。长度与空白已有兜底（见下），控制字符无任何一层拦截。 | `RenameDialog.tsx:79`<br>`onChange={(event) => setValue(event.target.value)}`<br>`sqlite.rs:1063`<br>`if name.chars().count() > 80 {` | 粘贴或输入法带入含换行/回车/NUL/其他 C0 控制符的曲目名或歌单名后保存。 | 控制字符入库并在后续 UI 文本中产生不可见字符、异常折行或截断显示；SQL 均为 `params![]` 绑定参数（`sqlite.rs:468-473`），不构成 SQL 注入。NUL 在 SQLite 绑定参数中的实际存储/显示行为未实测，见 C-02。 | 在存储层校验处剔除或拒绝 C0 控制字符（保留正常空格/中文）；前端可同步做输入过滤。 | 中 |
| I-06 | S4 | 信息展示 / 防御性编程 | `src/components/ErrorBanner.tsx:16-19` | 错误横幅原样渲染 `error.message`，组件层不做上游 URL、本地路径、SQL 错误文本的脱敏；`traceId` 已截断 8 位。 | `ErrorBanner.tsx:16`<br>`<strong>{error.message}</strong>`<br>`ErrorBanner.tsx:19`<br>`{error.traceId ? ` · ${error.traceId.slice(0, 8)}` : ""}` | 后端/IPC 返回的 `AppError.message` 携带上游 URL、本机路径、数据库错误串或其他内部细节时，横幅直接展示给本机用户。 | 内部实现细节可能暴露给用户；是否实际泄漏取决于后端错误映射（模块 F）与 `lib/api.ts:148-181` 归一化（模块 G），本模块数据流未闭合，见 C-01。 | 组件层对 message 不做二次改写；若上游存在原始错误串出口，应在 F/G 层映射为用户可读文案，横幅只消费归一化后的 message。 | 中 |
| I-07 | S4 | 健壮性 | `src/components/PlayerBar.tsx:118-135` | 播放/暂停/上一段/下一段按钮除 `disabled` 外无点击防抖或在飞去重：播放按钮仅在 `!track \|\| loading` 时禁用，非 loading 态快速连点会重复调用父层 `onToggle`/`onPrevious`/`onNext`。 | `PlayerBar.tsx:122-123`<br>`onClick={onToggle}`<br>`disabled={!track \|\| loading}` | 曲目已加载、非 loading 状态下快速连点播放/暂停或切歌按钮。 | 前端重复触发父层 handler；是否重复申请播放凭证、造成 token 泄漏取决于后端 `prepare_playback` 幂等性（模块 E，基线可能变动），本模块只记录前端事实，不下结论。 | 组件层可在 busy/loading 期间禁用切歌与播放按钮，或对 handler 做短窗口去重；后端幂等性由模块 E 核验。 | 高 |

### 2. 待确认

| 编号 | 位置 | 疑问 | 验证方法 |
|---|---|---|---|
| C-01 | `src/components/ErrorBanner.tsx:16`；`src/lib/api.ts:148-181`（模块 G）；后端错误映射（模块 F） | `error.message` 是否会携带上游完整 URL、本机文件路径、SQLite 错误文本或堆栈片段直达横幅？`toAppError` 对非结构化错误直接取 `error.message`（`lib/api.ts:168`），但上游构造路径未在本模块读取。 | 跟踪后端 service/适配器/流代理抛出的 `AppError` message 构造与归一化链路（模块 F、G）；构造一次网络失败 / 解析失败 / 存储失败场景，观察横幅实际文本是否含 URL、路径或 SQL 片段。 |
| C-02 | `crates/storage/src/sqlite.rs:447-456`、`1058-1068`（基线可能变动） | 含 `\0` 或其他 C0 控制符的名称经绑定参数写入 SQLite 后，读取与前端渲染的实际表现（截断、保留、乱码）未实测。 | 在存储测试侧写入含 NUL/换行的名称，回读并经前端文本节点渲染，观察显示结果；本模块未跑测试。 |
| C-03 | `src/components/AccountView.tsx:163-172`；`src/App.tsx` 退出登录链路（模块 G） | 退出登录后父层是否重置 `profile`/`auth` 前端状态，使昵称、UID、头像不残留？`AccountView` 自身无本地账号字段，仅持有 `avatarFailed` 本地标志（`AccountView.tsx:73`、`87-89`）。 | 核验 `onClear` 调用后父层 state 的重置路径（模块 G）；本模块未在 G 文件立条目。 |
| C-04 | `src/components/AccountView.tsx:96-100`；`docs/09-nonfunctional-design.md:65` | 头像 `<img src={faceUrl}>` 加载外部 B 站 CDN 地址；§1.5 CSP 写 `img-src 'self' data:`，生产 CSP 是否放行 `i0.hdslb.com`（或经代理）未核验。§11 声明外部 host 仅 Bilibili API/CDN，域名归属一致。 | 核验 Tauri/WebView2 生产 CSP 配置与头像请求出口（模块 G / 部署层）；确认外链头像是否被 CSP 拦截为破图。 |

### 3. 冗余与死代码

| 位置 | 类型（未使用导出 / 死分支 / 重复实现 / 冗余依赖） | 依据 |
|---|---|---|
| 范围内 9 个组件 | 未发现可确认的死分支 / 未使用导出 / 重复实现 | 全文 Read 后未命中恒真恒假判断；`PlayerBar` 内部 `PlayIcon`（`PlayerBar.tsx:30-41`）被本文件使用。跨文件导出是否被 G/H 引用未逐一核对（边界外），不在此下结论。 |

### 4. 与威胁模型的偏差

| 威胁模型条目（引 docs/09 §1.1 原句） | 实现现状 | 判定 |
|---|---|---|
| §1.1「恶意 API 响应/超大字段 → 响应大小上限、字段类型校验、标题长度限制、错误脱敏」 | 标题长度：前端 `RenameDialog` `maxLength=120`（`RenameDialog.tsx:21,81`）、`AddToPlaylistDialog` `maxLength=80`（`AddToPlaylistDialog.tsx:93`）；存储层兜底 120 / 80 字符（`sqlite.rs:453`、`1063`，基线可能变动）。错误脱敏：横幅组件层未做（I-06），上游脱敏归属 F/G，未闭合。 | 部分符合；长度限制已落地，错误脱敏待 C-01 核验 |
| §1.5「前端不启用 `dangerouslySetInnerHTML`；错误/标题按文本渲染」 | 范围内 grep 无 `dangerouslySetInnerHTML`/`innerHTML`；标题、昵称、歌单名、错误文本均以 React 文本节点插值渲染。 | 符合 |
| §1.5 CSP「`img-src 'self' data:`；不加载远程脚本/字体/图片」 | `AccountView.tsx:97` 直接以 `profile.faceUrl` 作为 `<img src>`，地址来自后端账号资料（B 站 CDN）；生产 CSP 是否放行该 host 未核验（C-04）。 | 待核验 |
| §1.1「前端被注入/误用代理 → 前端不能传目标 URL；只能拿注册 token」 | `Header` 输入框仅把字符串交给 `parse_video`（`Header.tsx:36-46`）；`PlayerBar` 与三个对话框无 URL 提交出口；URL 长度/格式兜底在 `commands.rs:27-29`（trim、空或 `>2048` 拒绝）。 | 符合 |
| §10「核心操作键盘可达；焦点可见；按钮/输入有 `aria-label`/`label`；错误用 `role=alert`」 | 控件 `aria-label` 齐备；`ErrorBanner` 用 `role="alert"`（`ErrorBanner.tsx:14`）；但对话框焦点管理缺口见 I-01～I-04。§10 未显式要求焦点陷阱/Esc，故按提示词口径分级，不记为文档违背。 | 部分符合 |

### 5. 本次未覆盖

逐文件说明未读内容、停止位置、未验证假设与未跑命令。

- `src/components/PlayerBar.tsx`（225 行，全文读完）：未核验父层 `handleTogglePlayback` 内部是否另有防抖（`src/App.tsx:1090-1112`，模块 G，仅引用未审）；后端 `prepare_playback` 重复调用是否幂等、凭证是否泄漏属模块 E，本报告未下结论（基线可能变动）；音量持久化链路未在组件内核验，`Settings` 类型仅含 `autoplayNext`（`src/types.ts:136-138`），App 层音量为内存 state（`src/App.tsx:236`，模块 G）。
- `src/components/AccountView.tsx`（175 行，全文读完）：退出登录后父层是否重置账号态未核验（C-03，模块 G）；头像外链的 CSP 放行未核验（C-04）；`AuthPanel` 子组件（`AccountView.tsx:163` 引入）不在本模块 9 个文件范围内，未读其内部实现与凭据输入处理。
- `src/components/SavedTrackList.tsx`（151 行，全文读完）：本组件无本地 state；收藏/重命名/移除/排序的乐观更新、失败回滚在父层（模块 G 的 `App.tsx:1257-1286` 为 await 成功后才写 state，失败仅 `setError`，无预更新；模块 H 视图未读）。未在 H 范围文件立条目。
- `src/components/RenameDialog.tsx`（104 行，全文读完）：`onSave` 抛出后的父层错误处理与对话框关闭行为属模块 G，未核验。
- `src/components/AddToPlaylistDialog.tsx`（105 行，全文读完）：无对应 `.test.tsx`（Glob 确认）；`onAdd`/`onCreate` 父层错误处理属模块 G。
- `src/components/CloseDialog.tsx`（65 行，全文读完）：`onChoose` 后托盘/退出的系统行为属模块 F/G，未核验；条件表达式中未出现需转义的管道符。
- `src/components/ErrorBanner.tsx`（41 行，全文读完）：`AppError.message` 上游构造与脱敏归属模块 F/G，未闭合（C-01）。
- `src/components/Header.tsx`（68 行，全文读完）：无对应 `.test.tsx`（Glob 确认）；输入框前端无 `maxLength`，长度兜底在后端 `commands.rs:27-29`；URL 解析与 SSRF 边界属适配器/流代理模块（C/B，正在修改，不评判）。
- `src/components/ResourceDashboard.tsx`（369 行，全文读完）：后端采集实现（`src-tauri/src/resources.rs`、`commands.rs:18-20` 的 `state.resources.snapshot()`）属模块 F，只引行号不评判；`ResourceStats` 字段见 `src/types.ts:119-134`，无进程名字段。离开页面后的采样停止：组件卸载清理 interval（`ResourceDashboard.tsx:193-195`）与 `mountedRef` 防护（137-141、151、171、176）已读到；后端在页面不可见/卸载后是否仍采样，属 F 范围。
- 测试 fixture 核对：7 个范围内 `.test.tsx` 全文读完；fixture 均为合成占位——昵称「聆章测试」、UID `12345`、占位 BV `BV1Xdnc6jEbL`、占位头像 `a.jpg`/`b.jpg`、traceId `1234567890`、合成内存/CPU 数值；未发现真实 Cookie、`SESSDATA`、`bili_jct`、token、密码或真实账号凭据。
- 未跑命令：未执行 build / test / lint / format / 类型检查；未运行任何后端命令；未做 git 写操作；未安装依赖或工具。
- 范围外命中归属（未立 I- 条目）：`src/App.tsx` 对话框状态机、音量 state、收藏 handler、播放 phase 均为模块 G；`FeedView`/`TrackList`/`PlaylistView`/`PlaylistIndex`/`FavoritesView`/`Library`/`Sidebar` 为模块 H；`crates/stream-proxy`、`crates/adapters`、`crates/storage` 实现不评判；`src-tauri/src/main.rs` 完整性检查部分未审。
- 基线说明：本报告按审查当时的工作区状态采集行号与内容。此后主智能体已修复 B-01/B-03/B-04/C-01/A-02/D-01，并调整了 docs/07、docs/09 的口径，crates/stream-proxy / crates/adapters / crates/storage 及相关文档的行号可能与当前工作区不一致；本报告不对齐重编，也不据此改判任何条目。

### 收尾自检

- [x] 每条 S1/S2 都有 `路径:行号` 和原样摘录（本模块 S1/S2 为 0；S3/S4 条目均带位置与摘录）
- [x] 没有一条是纯风格问题
- [x] 没有把设计意图白名单里的行为当漏洞
- [x] 第 5 节不为空，逐文件写明覆盖情况
- [x] 所有行号都来自实际 Read 到的内容，没有估算
