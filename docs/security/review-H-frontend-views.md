# 模块 H：浏览与列表视图 — 防御性代码审查报告

- 审查范围：见 `docs/security/prompts/08-H-frontend-views.md`（`src/components/` 下 7 个浏览/列表组件及其测试 fixture）。
- 审查方式：静态只读；未执行 build/test/lint/format，未做任何 git 写操作，未安装工具。
- 判定标准：`docs/security/prompts/00-protocol.md`（本轮修订版）。

## 审查文件清单与实测行数

行数均以本次 Read 结果为准（提示词预扫行数仅作交叉校验，未抄入本报告）。

| 文件 | 实测行数 | 读取情况 |
|---|---|---|
| `src/components/FeedView.tsx` | 973 | 全文读完（1–973） |
| `src/components/TrackList.tsx` | 110 | 全文读完（1–110） |
| `src/components/PlaylistView.tsx` | 95 | 全文读完（1–95） |
| `src/components/PlaylistIndex.tsx` | 95 | 全文读完（1–95） |
| `src/components/FavoritesView.tsx` | 68 | 全文读完（1–68） |
| `src/components/Library.tsx` | 65 | 全文读完（1–65） |
| `src/components/Sidebar.tsx` | 264 | 全文读完（1–264） |
| `src/components/FeedView.test.tsx` | 458 | 全文读完（1–458），仅核对 fixture |
| `src/components/TrackList.test.tsx` | 95 | 全文读完（1–95），仅核对 fixture |
| `src/components/PlaylistView.test.tsx` | 93 | 全文读完（1–93），仅核对 fixture |
| `src/components/PlaylistIndex.test.tsx` | 55 | 全文读完（1–55），仅核对 fixture |

范围内不存在 `FavoritesView.test.tsx`、`Library.test.tsx`、`Sidebar.test.tsx`（Glob 已确认）。

### 0. 结论摘要

| S1 | S2 | S3 | S4 | 高置信 | 待确认 |
|---|---|---|---|---|---|
| 0 | 0 | 0 | 5 | 3 | 5 |

未发现未授权即可触发或直接导致凭据泄漏 / 任意代码执行 / 用户数据外泄的问题（S1/S2 为 0）。范围内所有外部字符串均走 React 文本插值（自动转义），未发现 `dangerouslySetInnerHTML` / `innerHTML` / `eval` / `href` 出口；封面与头像 `<img src>` 在前端无 scheme/host 白名单兜底，但 CSP `img-src` 已显式限定来源域，img 上下文不执行脚本。主要问题为列表 key 混入 index、无虚拟化与客户端条数封顶、本地记录请求失败被静默吞掉、失败态与空态文案未区分等 S4 级健壮性 / 一致性缺口。

#### 必答问题逐条结论

| Q 编号 | 一句话结论 | 落在 §1/§2 的哪个编号 |
|---|---|---|
| Q1 外部数据渲染 | 标题 / UP 名 / 收藏夹名 / 昵称 / 封面 URL 全部来自上游响应；文本字段均以 React 文本节点渲染（转义），封面 / 头像走 `<img src>`。前端组件内**未做协议（scheme）或 host 校验**；`javascript:` 在 img 上下文不被执行且不在 CSP 放行集，`data:` 被 CSP 显式放行会内联渲染，非 https / 其他 host 被 CSP 拦截为破图。上游 URL 是否合法属适配层（`crates/adapters`，正在修改，不评判）。逐位置穷举见下表「Q1 外部字符串渲染位置穷举表」。 | §1 H-01；§2 待确认-3、4、5 |
| Q2 列表标识 | 范围内其余 key 均为稳定 id（`mid` / `mediaId` / `bvid-pageNo` / `track.id` / `playlist.id` / `video.id` / 静态 `view`）；仅 `FeedView.tsx:882` 的 key 为 `sourceVideoId-index` 混入 index。条目内无本地播放态，active 判定由父级 `currentTrackId` 传入（模块 G），套错播放状态的链条未在本模块闭合。 | §1 H-02 |
| Q3 超长列表 | 7 个组件均无虚拟化；本地观看记录单次上限 200 条，远端分页由适配器单页大小与 `hasMore` 决定，前端追加累积无客户端条数封顶。适配器单页条数 / 总上限基线可能变动，待确认。 | §1 H-03；§2 待确认-1 |
| Q4 错误态信息泄漏 | 范围内组件不直接渲染 `AppError.message`：FeedView 把 `toAppError(cause)` 经 `onError` 回调上交父级；`PlaylistIndex` 本地错误为固定中文文案。错误原始串（路径 / URL / SQL）是否上屏属 `ErrorBanner`（模块 I）职责，本模块未闭合。 | §2 待确认-2 |
| Q5 空态与加载态 | 加载中有独立「正在读取…」分支；但二级列表请求失败时同时置空 `feed` 并渲染通用空态文案，失败与空态在列表文案上未区分，仅靠全局错误横幅区分。 | §1 H-05 |
| Q6 卸载后更新 | FeedView 用请求代际号 `feedRequestRef` + `isCurrent()` 守卫所有在途请求，卸载 cleanup 代际号 +1；未使用 `AbortController`，但代际守卫等效阻止了卸载后落状态。其余 6 个组件无异步请求。 | §1 无条目；一致 |
| Q7 搜索 / 筛选输入 | 范围内唯一文本输入为 `PlaylistIndex` 新歌单名称：`maxLength={80}`、提交前 `trim()`，作为 IPC 参数上交；无搜索框、无 URL 拼接、无防抖需求（表单提交触发）。Sidebar 两个复选框只传布尔值。 | §1 无条目；一致 |

#### Q1 外部字符串渲染位置穷举表

> 「校验」列指本模块组件内是否对该字段做过协议 / host / 长度 / 转义校验；React 文本插值的自动转义不计为业务校验。字段来源类型对照 `src/types.ts:188-258`（`FeedVideo` / `WatchRecord` / `FavoriteFolder` / `FollowingUser` / `AccountProfile` / `Playlist` / `Track` / `SavedTrack`）。

| 文件:行 | 字段来源 | 渲染方式 | 是否经校验 |
|---|---|---|---|
| FeedView.tsx:518 | `record.author`（计算进 `historyUps[].name`，兜底 `UID ${authorMid}`） | 文本，经 664 行按钮渲染 | 组件内无校验 |
| FeedView.tsx:558 | `selectedFolder.title`（进 `headingMeta`） | 文本，经 604 / 606 行渲染 | 组件内无校验 |
| FeedView.tsx:604 | `selectedUser.name` / `selectedFolder.title` | `<h2>` 文本节点 | 组件内无校验 |
| FeedView.tsx:664 | `user.name` | 按钮文本节点 | 组件内无校验 |
| FeedView.tsx:708 | `user.faceUrl` → `avatarThumb()` | `<img src>`（头像） | 组件内无 scheme/host 校验 |
| FeedView.tsx:721 | `user.name` | 文本节点 | 组件内无校验 |
| FeedView.tsx:723 | `user.mid` | 数字插值（`UID {mid}`） | 数字类型 |
| FeedView.tsx:766 | `folder.title` | 文本节点 | 组件内无校验 |
| FeedView.tsx:786 | `group.label`（组件内固定串「今天/昨天/更早」） | `aria-label` 插值 | 内部常量 |
| FeedView.tsx:797 | `record.coverUrl` → `thumb()` | `<img src>`（封面） | 组件内无 scheme/host 校验 |
| FeedView.tsx:807 | `record.title` | 文本节点 | 组件内无校验 |
| FeedView.tsx:810 | `record.author` | 文本节点 | 组件内无校验 |
| FeedView.tsx:844 | `record.coverUrl` → `thumb()` | `<img src>`（封面） | 组件内无 scheme/host 校验 |
| FeedView.tsx:853 | `record.title` | 文本节点 | 组件内无校验 |
| FeedView.tsx:855 | `record.author` | 文本节点 | 组件内无校验 |
| FeedView.tsx:908 | `item.coverUrl` → `thumb()` | `<img src>`（封面） | 组件内无 scheme/host 校验 |
| FeedView.tsx:917 | `item.title` | 文本节点 | 组件内无校验 |
| FeedView.tsx:919 | `item.author` | 文本节点 | 组件内无校验 |
| FeedView.tsx:927-932 | `item.title` / `item.author` / `item.coverUrl` 组装进临时 record | 本分支不直接渲染这三字段；`renderProgress` 只用进度 / 时长 / 来源，随后随 `onPlay` meta 上交父级 | 不适用 |
| TrackList.tsx:38,52 | `displayTitle(track)`（`track.title` / `track.customTitle`） | `aria-label` 插值 | 组件内无校验；`displayTitle` 定义在 `src/lib/tracks.ts:3`（模块 G，未评判实现） |
| TrackList.tsx:58 | 同上 `title` | 文本节点 | 同上 |
| TrackList.tsx:60 | `track.title`（原名） | 文本节点（`原名：{track.title}`） | 组件内无校验 |
| TrackList.tsx:63 | `track.startMs` / `track.endMs` | `formatRange` 数字区间 | 数字派生 |
| TrackList.tsx:67 | `track.strategy` | `strategyLabel` 内部映射文案 | 内部映射 |
| TrackList.tsx:76 | 同上 `title` | `aria-label` 插值 | 同 38 行 |
| TrackList.tsx:87 | 同上 `title` | `aria-label` 插值 | 同 38 行 |
| TrackList.tsx:97 | 同上 `title` | `aria-label` 插值 | 同 38 行 |
| PlaylistView.tsx:49 | `detail.playlist.name` | `<h2>` 文本节点 | 组件内无校验 |
| PlaylistView.tsx:51 | `detail.items.length` / `playableCount` | 数字插值 | 数字派生 |
| PlaylistView.tsx:81 | `item.track`（SavedTrack 标题等） | 渲染委托 `SavedTrackList`（范围外组件，见 §5） | 本组件未直接渲染 |
| PlaylistIndex.tsx:53 | `name`（用户自输，受控 state） | `<input value>` | `maxLength={80}`；提交前 `trim()` |
| PlaylistIndex.tsx:29 | `trimmed`（用户自输） | 作为 `onCreate` IPC 参数上交 | 仅空串拦截；长度上限由输入框 `maxLength` 兜底 |
| PlaylistIndex.tsx:79 | `playlist.name` | `aria-label` 插值 | 组件内无校验 |
| PlaylistIndex.tsx:84 | `playlist.name` | 文本节点 | 组件内无校验 |
| PlaylistIndex.tsx:86 | `playlist.itemCount` | 数字插值 | 数字派生 |
| PlaylistIndex.tsx:60 | `localError`（组件内固定中文串） | 文本节点 | 内部常量 |
| FavoritesView.tsx:33 | `favorites.length` / `playableCount` | 数字插值 | 数字派生 |
| FavoritesView.tsx:55-56 | `favorites`（SavedTrack 标题等） | 渲染委托 `SavedTrackList`（范围外组件，见 §5） | 本组件未直接渲染 |
| Library.tsx:50 | `item.video.title` | 文本节点 | 组件内无校验 |
| Library.tsx:53 | `item.video.fetchedAtMs` | `formatDate` 数字派生 | 数字派生 |
| Library.tsx:47 | `item.video.id` | `onSelect` 处理器参数（本地 DB id） | id 字段 |
| Sidebar.tsx:97 | `profile.faceUrl` | `<img src>`（头像，原样直传，无后缀拼接） | 组件内无 scheme/host 校验；`onError` 失败回退文字占位（99 行） |
| Sidebar.tsx:70,106 | `profile.nickname`（兜底「B 站账号」） | `displayName` 文本节点 | 组件内无校验 |
| Sidebar.tsx:81 | `profile.nickname.slice(0, 1)` | 头像占位文本节点 | 组件内无校验 |
| Sidebar.tsx:109 | `profile.mid` | 数字插值（`UID {mid}`） | 数字类型 |
| Sidebar.tsx:222 | `playlist.name` | 文本节点 | 组件内无校验 |
| Sidebar.tsx:225 | `playlist.itemCount` | 数字插值 | 数字派生 |

补充：类型定义中不存在「简介 / description」字段（`FeedVideo` / `WatchRecord` 无 desc 字段，`types.ts:188-220`），范围内无简介渲染位置。

### 1. 发现清单

| 编号 | 级别 | 类别 | 位置 | 问题 | 原文摘录（≤3 行，用 `<br>` 分行） | 触发条件 | 影响 | 建议修复 | 置信度 |
|---|---|---|---|---|---|---|---|---|---|
| H-01 | S4 | 纵深防御 / 输入校验 | `src/components/FeedView.tsx:68-75,708,797,844,908`；`src/components/Sidebar.tsx:97` | 封面 / 头像 URL 在前端无 scheme 或 host 白名单兜底：`thumb` / `avatarThumb` 只按是否含 `@` 决定后缀拼接，Sidebar 头像原样直传。按 scheme 分行为：`javascript:` 在 `<img src>` 上下文现代 WebView 不执行且不在 CSP 放行集，表现为破图；`data:` 被生产 CSP `img-src` 显式放行，前端不剥离即内联渲染；非 https / 其他 host 被 CSP 拦截为破图。上游 URL 是否合法属适配层（`crates/adapters`，正在修改，本报告不评判其实现）。 | 摘录（FeedView.tsx:68-70,73-75）：<br>`` function thumb(url: string): string { ``<br>``   return url.includes("@") ? url : `${url}@160w_100h_1c.webp`; ``<br>`` function avatarThumb(url: string): string { ``<br>摘录（Sidebar.tsx:96-98）：<br>`` <img ``<br>``   src={faceUrl} ``<br>``   alt="" `` | 适配器下发的封面 / 头像字段为 `javascript:` / `data:` / 非 https / 非 hdslb host 的地址（上游响应被篡改或适配器校验缺位的场景）。 | 当前不可直接利用：img 上下文不执行脚本（`script-src 'self'`），非白名单 host 由 CSP 二次拦截；残余面是 `data:` 图片可被内联渲染、缺前端 scheme 兜底。若未来 CSP 放宽或 WebView 行为变化，前端无第二层拦截。 | 在前端出口对 URL 做最小 scheme 白名单（仅放行 `https:`）与 host 对照，非法地址回退占位图；与适配器侧 URL 规范化双保险。 | 高（代码路径已完整读到；WebView 对 `javascript:` img 的实际行为未真机验证，见待确认-4） |
| H-02 | S4 | 健壮性 / 列表 key | `src/components/FeedView.tsx:882` | 投稿列表项 key 把稳定 id `sourceVideoId` 与数组 `index` 混用；同列表其余 5 处 key 均为稳定 id。分页追加或同页出现重复 `sourceVideoId` 时，index 后缀使 React 按位置复用节点。 | 摘录（FeedView.tsx:877,882）：<br>`` {feed.items.map((item, index) => { ``<br>`` <li key={`${item.sourceVideoId}-${index}`}> `` | 同一 `feed.items` 发生头部插入 / 重排，或上游同页返回两条相同 `sourceVideoId`。 | 条目内无本地播放态（active 由父级传入的 `currentTrackId` 判定，属模块 G），「把 A 的播放状态套到 B 上」的链条未在本模块闭合；当前主要影响 React 节点复用正确性与 diff 效率。 | key 直接使用稳定的 `item.sourceVideoId`（必要时同 id 再补分 P 序号），去掉 index。 | 高 |
| H-03 | S4 | 健壮性 / 资源边界 | `src/components/FeedView.tsx:434-438,461`；对照 213,354,363 | 列表无虚拟化；「再来一页 / 加载更多」把下一页 `items` 直接追加进同一 state，前端无客户端条数封顶。本地观看记录单次拉取上限 200（`listWatchRecords(200)` / `listWatchRecordsByMid(mid, 200)`）；远端分页条数由适配器单页大小与 `hasMore` 决定（基线可能变动，本模块未读适配器实现）。 | 摘录（FeedView.tsx:434-436）：<br>`setFeed({`<br>`  items: [...feedSnapshot.items, ...next.items],`<br>`  hasMore: next.hasMore,` | 用户连续点击分页按钮，上游持续返回 `hasMore: true`。 | DOM 行数随页数线性增长，无虚拟化下长列表渲染与内存压力上升；是否会放大到不可用取决于适配器单页条数与总记录量（待确认-1）。 | 前端设客户端累计条数上限，超限停止追加；长列表接入虚拟化。 | 中 |
| H-04 | S4 | 健壮性 / 错误吞没 | `src/components/FeedView.tsx:211-217,361-368` | 本地观看记录请求失败被 `catch` 静默吞为空数组；UP 空间的「我听过的」记录走 `Promise.allSettled`，拒绝时也静默置空 `[]`，均不触发 `onError`。 | 摘录（FeedView.tsx:213-216）：<br>`return await commands.listWatchRecords(200);`<br>`} catch {`<br>`  return [];`<br>摘录（FeedView.tsx:368）：<br>`setUpRecords(watch.status === "fulfilled" ? watch.value : []);` | 本地记录 IPC 失败，或按 mid 查记录的请求被拒绝。 | 本地历史 / UP 听过记录在失败时表现为「空列表」，不进入全局错误提示；用户无法区分「真的没有记录」与「读取失败」。 | 被吞的本地记录失败至少计入 `syncNote` 类提示或上交 `onError`，与真空态区分。 | 高 |
| H-05 | S4 | 一致性 / 空态与失败态 | `src/components/FeedView.tsx:369-372,379-381,405-407,953-955,734-736` | 二级列表请求失败后，组件先触发全局 `onError`，同时把 `feed` 置为 `{ items: [], hasMore: false }`；列表区随后渲染通用空态文案（「这里还没有内容…」/「还没有关注任何 UP，或者接口没有返回数据」），失败与真空态在列表文案上未区分。 | 摘录（FeedView.tsx:370-372）：<br>`onErrorRef.current(toAppError(space.reason));`<br>`setFeed({ items: [], hasMore: false, cursor: null });`<br>摘录（FeedView.tsx:953-955）：<br>`这里还没有内容。换一页、换一个来源，或者去 B 站先收藏几条。` | 打开 UP 空间 / 收藏夹时远端请求失败，且全局错误横幅未持续可见（横幅渲染属模块 I，待确认-2）。 | 用户在列表区看到「无内容」口径，可能误以为来源本身为空；失败信息依赖父级横幅承载。 | 失败分支保留 `error` 标记，列表区渲染失败重试文案而非通用空态。 | 中 |

### 2. 待确认

| 编号 | 位置 | 疑问 | 验证方法 |
|---|---|---|---|
| 待确认-1 | `src/components/FeedView.tsx:416-450,452-473`；适配器分页命令（`crates/adapters`，基线可能变动） | 远端各列表单页条数、是否有服务端总条数 / 总页数上限；前端追加累积在最坏情况下能到多少条 DOM 行。本次未读适配器分页实现，未跑压测。 | 读适配器 feed/收藏/稍后再看/空间投稿命令的分页参数与返回上限；受控环境连续翻页观察前端 state 数组长度与 DOM 节点数。 |
| 待确认-2 | `src/lib/api.ts:148-181`；`src/components/ErrorBanner.tsx`（模块 I 范围） | `toAppError` 保留后端 `message` 与 `traceId`（`api.ts:158,162,168`）；错误横幅是否把 `message` 原文（可能含路径 / URL / 上游错误片段）上屏，本模块未读 `ErrorBanner` 实现。 | 由模块 I 核对 `ErrorBanner` 渲染来源：按 `code` 映射文案还是直出 `message`；构造含路径 / URL 的后端错误串观察界面。 |
| 待确认-3 | `src/components/SavedTrackList.tsx`（范围外，被 `PlaylistView.tsx:80` / `FavoritesView.tsx:55` 复用） | SavedTrack 标题、原名、封面在该组件内的渲染方式、key 取值与是否有 `<img>`；本次只读了前 40 行确认委托关系，未读完全文（共 151 行）。 | 由归属模块通读 `SavedTrackList.tsx` 全文，按本报告 Q1 同款穷举表核对文本 / img / aria-label 出口。 |
| 待确认-4 | `src/components/FeedView.tsx:708,797,844,908`；`src/components/Sidebar.tsx:97` | WebView2 对 `<img src="javascript:...">` / `data:...` 的实际拦截与渲染行为未真机验证；本报告依据 CSP 放行集与浏览器通用行为推断（img 上下文不执行脚本）。 | 受控环境在 WebView2 内分别注入 `javascript:`、`data:image/svg+xml,...`、`http://`、非 hdslb `https://` 头像 / 封面地址，观察加载结果与控制台 CSP 拦截记录。 |
| 待确认-5 | 适配器下发的封面 / 头像 host 集合（`crates/adapters`，基线可能变动） | 实际下发地址是否全部落在 `https://*.hdslb.com`；若存在其他图片 CDN host，会被生产 CSP `img-src` 拦截为破图。CSP 配置归属模块 C，本模块只记录前端观察。 | 核对适配器 URL 规范化的 host 白名单；抽样真实响应封面 / 头像域名，与 `tauri.conf.json:26` 的 `img-src` 对照。 |

### 3. 冗余与死代码

| 位置 | 类型（未使用导出 / 死分支 / 重复实现 / 冗余依赖） | 依据 |
|---|---|---|
| — | — | 范围内 7 个组件的导出均被父级引用，未发现未使用导出、死分支或重复实现。`thumb`（FeedView.tsx:68-70）与 `avatarThumb`（73-75）后缀拼接结构相似，但尺寸参数与用途不同（封面 160w / 头像 80w），不计为重复实现。 |

### 4. 与威胁模型的偏差

| 威胁模型条目（引 docs/09 §1.1 原句） | 实现现状 | 判定 |
|---|---|---|
| §1.5：「前端不启用 `dangerouslySetInnerHTML`；错误/标题按文本渲染」 | 范围内 Grep 无 `dangerouslySetInnerHTML` / `innerHTML` / `outerHTML` / `eval(` / `href`；外部字符串均走 React 文本节点或 `aria-label` 插值（自动转义）；唯一 `<img>` 出口见 H-01。 | 一致，无偏差 |
| §1.5（设计 CSP 文本）：`img-src 'self' data:;`；「不使用 `unsafe-eval`；不加载远程脚本与字体。」 | 实际 `src-tauri/tauri.conf.json:26` 的 `img-src` 为 `'self' data: https://*.hdslb.com`，即放行远程 hdslb 图片域；组件实际渲染远程封面 / 头像（FeedView.tsx:708,797,844,908；Sidebar.tsx:97）。CSP 配置归属模块 C，本模块仅记录观察，不评判其取舍。 | 偏差观察：设计文档 CSP 文案与生产配置不一致；远程图片为应用功能所需（封面 / 头像），与「不加载远程图片」字面口径有出入 |
| §1.1：「恶意 API 响应/超大字段 → 响应大小上限、字段类型校验、标题长度限制、错误脱敏」 | 范围内组件未对 `title` / `author` / `nickname` / `playlist.name` 做长度截断或前端上限；长度校验若存在，位置应在适配器 / storage 层（`crates/adapters`、`crates/storage`，正在修改，基线可能变动），本模块未闭合。 | 待确认：前端未见标题长度限制，校验位置不在本模块 |
| §1.1：「前端被注入/误用代理 → SSRF/开放代理；前端不能传目标 URL；只能拿注册 token」 | 范围内无把用户输入或上游 URL 拼接进请求 / 代理参数的位置；IPC 参数为 mid / mediaId / 页码 / 歌单名 / track id / 布尔开关（FeedView.tsx:354,362,398,427,429；PlaylistIndex.tsx:29；Sidebar.tsx:242,250）。 | 一致，无偏差 |

### 5. 本次未覆盖

**范围内文件读取情况：**

- `FeedView.tsx`：全文 1–973 行读完。
- `TrackList.tsx`：全文 1–110 行读完。
- `PlaylistView.tsx`：全文 1–95 行读完。
- `PlaylistIndex.tsx`：全文 1–95 行读完。
- `FavoritesView.tsx`：全文 1–68 行读完。
- `Library.tsx`：全文 1–65 行读完。
- `Sidebar.tsx`：全文 1–264 行读完。
- 四个测试文件（`FeedView.test.tsx` 458 行、`TrackList.test.tsx` 95 行、`PlaylistView.test.tsx` 93 行、`PlaylistIndex.test.tsx` 55 行）：全文读完，仅核对 fixture，未评审测试断言质量。

**范围外、为闭合数据流只读打开过的文件：**

- `src/lib/api.ts:140-181`：核对 `toAppError` 归一化签名与 `AppError` 字段（`code` / `message` / `retryable` / `retryAfterMs` / `traceId`）；该文件整体属模块 G，未评判其其余实现。
- `src/types.ts:186-260`：核对 `FeedVideo` / `WatchRecord` / `FavoriteFolder` / `FollowingUser` 字段来源与可空性。
- `src/lib/tracks.ts:3`：仅记录 `displayTitle` 导出签名；实现属模块 G，未读未评判。
- `src-tauri/tauri.conf.json:26`：仅引用生产 CSP `img-src` 字符串原文；CSP 与 capabilities 配置归属模块 C，未评判其余 CSP 指令。
- `src/components/SavedTrackList.tsx:1-40`：确认 `PlaylistView` / `FavoritesView` 把曲目渲染委托给该组件；未读 41–151 行（见待确认-3）。

**未读的文件 / 模块：**

- 模块 G 范围：`src/App.tsx`、`src/lib/*`（除上述签名引用外）。
- 模块 I 范围：`PlayerBar.tsx`、`AccountView.tsx`、各 `*Dialog`、`ErrorBanner.tsx`、`Header.tsx`、`ResourceDashboard.tsx`、`AuthPanel.tsx`、`QrLoginPanel.tsx`。
- 正在被主智能体修改、按边界不评判实现：`crates/stream-proxy`、`crates/adapters`、`crates/storage`；`src-tauri/src/main.rs` 完整性检查部分（待改区）未审。
- `crates/adapters` / `crates/storage` 的命令签名仅按需引用，基线可能变动，未在本报告对其校验逻辑下判断。
- 范围内无测试的组件（`FavoritesView` / `Library` / `Sidebar`）未通过测试 fixture 交叉验证。

**已核对的测试 fixture：**

- `FeedView.test.tsx`：fixture 使用占位 UP 名「某 UP」、占位 BV 号 `BV1Xdnc6jEbL`、占位封面路径 `https://i0.hdslb.com/bfs/archive/x.jpg`、占位 `traceId: "t"`；未发现真实 Cookie、SESSDATA、token 或真实账号标识。
- `TrackList.test.tsx`：占位 id `t1` / `v1`、占位标题「开场」「第二段」；无凭据。
- `PlaylistView.test.tsx`：占位歌单 `pl1` / 名称「通勤」；无凭据。
- `PlaylistIndex.test.tsx`：占位歌单 `pl1` / 名称「通勤」；无凭据。
- 范围外测试（`AccountView.test.tsx`、`AuthPanel.test.tsx`、`QrLoginPanel.test.tsx` 等）未在本模块评审；其中 `AuthPanel.test.tsx:21` 的 `SESSDATA=abc` 为占位串，归属模块 A。

**未验证的假设：**

- 适配器单页条数与远端列表总上限（待确认-1）。
- 错误横幅是否直出 `AppError.message` 原文（待确认-2）。
- `SavedTrackList` 内部渲染与 key 取值（待确认-3）。
- WebView2 对 `javascript:` / `data:` / 非白名单 host 图片的实际拦截行为（待确认-4）。
- 适配器下发图片 host 是否全部为 `*.hdslb.com`（待确认-5）。

**未跑的命令：** 未运行 `npm run lint/test/build`、未运行任何 `cargo` 命令、未执行 git 写操作、未安装工具、未真机访问 B 站接口或在 WebView2 内实测图片加载。

- 基线说明：本报告按审查当时的工作区状态采集行号与内容。此后主智能体已修复 B-01/B-03/B-04/C-01/A-02/D-01，并调整了 docs/07、docs/09 的口径，crates/stream-proxy / crates/adapters / crates/storage 及相关文档的行号可能与当前工作区不一致；本报告不对齐重编，也不据此改判任何条目。

- 行数复核：报告头 7 个组件的行数已用 Read 逐一读到文件末尾确认，含空行口径；编排方下发的预扫数字采用不计空行的 `Measure-Object -Line` 口径，系统性偏小，未采用。

### 收尾自检

- [x] 每条 S1/S2 都有 `路径:行号` 和原样摘录（本模块 S1/S2 为 0；S4 条目均带位置与摘录）
- [x] 没有一条是纯风格问题
- [x] 没有把设计意图白名单里的行为（前端不传目标 URL、无下载导出、Cookie 不进前端持久化）当漏洞
- [x] 第 5 节不为空
- [x] 所有行号都来自实际 Read 到的内容，没有估算
