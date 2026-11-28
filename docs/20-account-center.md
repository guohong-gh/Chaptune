# 个人中心、扫码登录与托盘置顶状态（CR-09 / CR-10）实现记录

- 日期：2026-11-27
- 范围：`0.1.0` 自用构建（CR-08），不进入公开发布验收
- 状态：实现与自动化校验完成；真实扫码确认、托盘勾选态与真实账号头像待本机点验

## 1. 范围

纳入：

1. 侧栏顶部常驻账号卡，作为独立个人中心的入口。
2. `account` 视图：账号信息（头像、昵称、UID、登录态、最近校验时间）、账号态四个来源的可用性、Cookie 导入/校验/清除、隐私说明。
3. 托盘「窗口置顶」可勾选项，勾选即置顶中；tooltip 同步显示置顶中/未置顶；与界面开关双向同步。
4. 扫码登录（CR-10）：个人中心账号面板内申请二维码、轮询四种状态，成功后自动写入 Cookie 并刷新档案。

不做：OAuth/账号密码登录、账号切换、多账号、头像上传、收藏夹/历史编辑、推荐流。

## 2. 代码落点

| 层 | 文件 | 作用 |
|---|---|---|
| core | `crates/core/src/model.rs` | `AccountProfile`（stored / isLogin / checkedAtMs / nickname / mid / faceUrl / stale）；`QrLoginSession` / `QrLoginStatus` / `QrLoginPoll` |
| adapters | `crates/adapters/src/bilibili/auth.rs` | `account_profile` 复用 nav；`normalize_face_url` 升级 https；`-101` 视为未登录；`login_qrcode` / `poll_login_qrcode` / `cookie_from_login_url` |
| adapters | `crates/adapters/src/bilibili/api.rs` | passport 独立 host（`passport.bilibili.com`）与 `get_json_passport` |
| adapters | `crates/adapters/src/bilibili/mod.rs` | `SourceAdapter::account_profile` 默认 `SOURCE_UNSUPPORTED`；扫码两方法默认不支持 |
| app | `crates/app/src/service.rs` | `account_profile` 5 分钟缓存、无 Cookie 不发请求、失败回退 stale；导入/清除/校验时失效缓存；扫码确认后写 vault 并清档案缓存 |
| tauri | `src-tauri/src/commands.rs` | `get_account_profile`；`start_qr_login` / `poll_qr_login`；`set_always_on_top` 同步托盘 |
| tauri | `src-tauri/src/main.rs` | `CheckMenuItem`「窗口置顶」、`sync_tray_top`、`top_tooltip`；无托盘时静默跳过 |
| 前端 | `src/components/AccountView.tsx` | 个人中心页；头像失败回退首字母 |
| 前端 | `src/components/Sidebar.tsx` | 账号卡；未登录/登录失效文案区分 |
| 前端 | `src/components/QrLoginPanel.tsx` | SVG 二维码（`qrcode` 本地生成）、2 秒轮询、四种状态、过期刷新 |
| 前端 | `src/App.tsx` | `account` 视图；启动与进入个人中心时刷新档案，同时同步 `AuthStatus`；扫码确认后刷新 |
| 样式 | `src/styles.css` | `.sidebar-account*`、`.account-view`、`.account-hero`、`.account-source*`、`.auth-qr*` |

## 3. 数据与接口

`GET /x/web-interface/nav` 读取 `isLogin / mid / uname / face`：

- `face` 允许 `https://`、`http://`、`//` 三种写法，统一升级为 https；其他协议丢弃。
- `code=-101` 属于未登录，不是错误；5xx/网络失败仍返回 `NETWORK_ERROR`，界面与“未登录”区分。
- `AccountProfile` 只读 nav，不写数据库；Cookie 明文不出现在界面与日志。

缓存规则（`profile_cache_usable`）：

1. 无 Cookie：直接返回空档案，不发起网络。
2. 有缓存且 `checkedAtMs` 在 5 分钟内：直接返回。
3. 缓存过期：重新请求；成功覆盖缓存，失败时若存在旧值则返回旧值并置 `stale=true`，否则上报错误。
4. 导入 Cookie、清除 Cookie、手动校验登录：清空档案缓存，下一次进入个人中心重新拉取。

### 扫码登录（CR-10）

- `GET /x/passport-login/web/qrcode/generate?source=main-fe-header` 返回 `url` 与 `qrcode_key`；`url` 必须是 https。
- `GET /x/passport-login/web/qrcode/poll?qrcode_key=&source=` 按 `data.code` 映射：86101 未扫描、86090 已扫描待确认、0 成功、86038 已失效；数字与字符串两种写法都接受，其他值报 `API_CHANGED`。
- 成功时优先从轮询响应的 `Set-Cookie` 取 `SESSDATA`、`bili_jct`、`DedeUserID`、`DedeUserID__ckMd5`（保留 `%2C`，不做 URL 解码）；响应头没有凭据时回退 `data.url` 原始查询串。拼成 Cookie 写入 Windows 凭据库。
- `qrcode_key` 只允许 `[A-Za-z0-9_-]`、1～128 位；空值或非法字符在发请求前拒绝。
- 命令只返回 `{ status }`；Cookie 不跨 IPC，不写日志。
- 确认后立即清档案缓存、重新校验登录态，个人中心自动刷新昵称/UID/头像。

## 4. 省资源设计

- 未导入 Cookie 时零请求、零网络等待。
- 档案缓存 5 分钟，反复切视图不会重复打 nav。
- 头像只在个人中心与侧栏卡各一张，使用原图 URL，不额外请求缩略；加载失败不重试，直接回退首字母圆形。
- 不在启动阶段阻塞：`get_account_profile` 是启动数据之后的独立异步调用，不进入 `Promise.all` 的等待链。
- 托盘状态更新是纯本地操作（勾选 + tooltip），不发请求。
- 扫码二维码只在点击后申请；轮询 2 秒一次，确认/失效后立刻停止，未打开个人中心时不发任何扫码请求。

## 5. 交互

1. 侧栏账号卡：头像/首字 + 昵称或「未登录 B 站 / 登录已失效」+ 状态点；点击切到 `account`，当前项高亮。
2. 个人中心首屏：头像、昵称、UID、徽标、最近校验时间；匿名时第二行提示「登录后显示昵称与 UID」。
3. 来源可用性：登录后四行标「可用」，否则「需登录」；不提供同步/编辑入口。
4. 账号面板：沿用原 `AuthPanel`，导入/校验/清除；导入成功后自动刷新档案并同步登录态。
5. 刷新失败：页面顶部显示「显示的是上次结果，刚刚刷新失败，稍后再试。」，昵称与头像保留。
6. 托盘：右键菜单「显示窗口 / 窗口置顶（勾选）/ 退出」；勾选与 tooltip 跟随窗口真实状态；界面开关切换后托盘立即更新。
7. 扫码登录：点「扫码登录」显示二维码；手机扫码后状态变「已扫码，请在手机上确认」；确认成功后提示「登录成功，正在刷新账号信息…」，昵称/UID/头像与来源可用性自动更新；过期显示「刷新二维码」。
8. 手动粘贴 Cookie 表单保留在扫码区块下方，两套入口互不影响。

## 6. 验收证据（2026-11-27）

| 项 | 结果 |
|---|---|
| `npx tsc -b` | 通过 |
| `npx vitest run` | 14 文件 56 项通过（`AccountView.test.tsx` 5 项、`QrLoginPanel.test.tsx` 4 项、App 入口用例） |
| `npm run lint` | 通过 |
| `npm run build` | 通过；`dist/assets/index-yEYC4pLI.js` 304.32 kB / gzip 95.33 kB，CSS 23.65 kB |
| `cargo fmt --all` | 通过 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 通过 |
| `cargo test --workspace` | 通过；`src-tauri` bin 测试含 `tests::tooltip_reports_topmost_state` |
| `node scripts/local-check.mjs` | 7/7 PASS（lint、前端测试、覆盖率 ≥60%、构建、fmt、clippy、cargo test） |
| 置顶链路实测 | 初始 `WS_EX_TOPMOST=True`；界面开关关闭 → `False`；再开 → `True` |
| 页面实测 | `readyState=complete`；侧栏账号卡、个人中心、四来源徽标、账号面板、`get_account_profile` 200 均可见 |
| 扫码实测 | debug exe 点「扫码登录」后 passport `generate` 成功，SVG 二维码渲染，状态「请使用 B 站手机 App 扫码」，按钮变「重新生成二维码」 |
| 扫码链路复测（修复后） | 2026-11-27 晚重启 debug exe：二维码正常渲染，连续轮询 5 秒无错误；`cargo test` adapters 51 项含新增 `Set-Cookie` 兜底与字符串状态码用例 |
| 扫码真机登录 | 2026-11-28 用户手机扫码确认成功：账号「涓滴满宇」UID 481347170，个人中心显示已登录、四个来源「可用」 |
| 头像/封面实测（修复后） | 关注列表 20/20 头像（`@80w_80h_1c` 80×80）加载；侧栏与个人中心头像 500px 加载；某 UP 投稿 20/20 封面（`@160w_100h_1c` 160×100）加载 |

## 7. 未验证项

- 真实有效 Cookie 下的昵称、UID、头像展示（当前本机 Cookie 已被 B 站判为未登录，页面显示「登录已失效」）。
- 托盘菜单勾选态的肉眼确认（代码路径与窗口状态已实测，菜单项本身未截图）。
- 头像图床 403/防盗链场景仅有前端 `onError` 兜底，未构造真实失败。
- 托盘 tooltip 在 Windows 通知区域的换行/截断表现未逐字核对。
- 真实扫码：手机实际扫描、确认与 Cookie 落库后的昵称/UID/头像刷新需用户本人操作，AI 未代做。
- 头像/封面：已确认 `hdslb.com` 对 `Referer: http://tauri.localhost/` 返回 403，页面声明 `no-referrer` 后恢复；其他图床或防盗链策略未验证。
- passport 域可能对 UA/Referer 或频率做风控；当前只验证了一次 `generate` 成功。
- 二维码自然过期（86038）只有单测 fixture，未等真实 3 分钟过期。

## 8. 自测路径

1. `npm run tauri dev` 或双击 `target\debug\chaptune.exe`。
2. 点侧栏顶部账号卡 → 个人中心；确认四个来源徽标与账号面板。
3. 粘贴有效 Cookie 保存 → 昵称/UID/头像出现，来源变「可用」。
4. 或点「扫码登录」→ 手机 B 站 App 扫码 → 手机确认 → 页面提示成功并自动刷新账号信息。
5. 点「校验登录」→ 最近校验时间刷新。
5. 点「清除」→ 页面回到未登录态，侧栏卡同步。
6. 右键托盘图标：确认「窗口置顶」勾选与 tooltip；切换后回界面看开关是否同步。
7. 关闭窗口 → 收进托盘；双击托盘恢复。
