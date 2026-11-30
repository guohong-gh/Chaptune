# 模块 F：Tauri 宿主与 IPC

> 先完整阅读并遵守 `docs/security/prompts/00-protocol.md`。

## 先读

1. `docs/09-nonfunctional-design.md` §1.5（WebView2 / CSP）、§2（日志与脱敏）。
2. `src-tauri/tauri.conf.json`、`src-tauri/capabilities/default.json`。

## 审查范围

- `src-tauri/src/commands.rs`（全部 `#[tauri::command]`）
- `src-tauri/src/main.rs`
- `src-tauri/src/logging.rs`
- `src-tauri/src/resources.rs`
- `src-tauri/src/state.rs`、`cache.rs`、`mock_e2e.rs`
- `src-tauri/tauri.conf.json`、`src-tauri/capabilities/default.json`

## 关键前提（写进你的分析，不要当结论）

Tauri 2 中，**自定义 `#[tauri::command]` 不受 capability 权限系统约束**——capability 管的是插件命令。这意味着：前端 WebView 只要能执行任意脚本（XSS、被注入的第三方资源、开发服务器被劫持），就能调到全部自定义命令。因此本模块的核心不是"哪个命令没授权"，而是**每个命令被恶意调用时的破坏力**。

## 必须回答的问题

1. **命令清单与破坏力排序**：列出全部命令，按"被恶意调用的破坏力"从高到低排。重点看：能否读写任意文件路径、能否发起任意网络请求、能否删除本地数据、能否读到凭据、能否改变认证状态。
2. **参数校验位置**：`require_id` 这类校验覆盖了哪些命令？有没有命令直接接受字符串然后拼进路径、URL 或 SQL？
3. **mock-e2e**：`mock-e2e` feature 是否会进正式构建（检查 `Cargo.toml` 的 default feature、`tauri.conf.json` 的 `beforeBuildCommand`、`.github` 与 `start.bat` 的构建参数）？若进了，`mock_e2e.rs` 里的 axum 服务监听什么地址、有无鉴权、暴露哪些路由？
4. **日志脱敏**：`logging.rs` 是"白名单只记允许字段"还是"黑名单过滤已知敏感词"？URL 的 query 串是否被整体记录（`?bvid=` 无害，但若 query 里带签名或 token 呢）？header 是否被记录？
5. **resources.rs**：`sysinfo` 采样线程在什么时机 spawn？窗口关闭再打开、或 `start()` 被多次调用时，线程会不会重复创建（泄漏）？`collect_tree` 的递归对环与深度的处理是否完备？
6. **窗口与导航**：是否设置了导航白名单（`on_navigation`）？外部链接是否会被 WebView 直接打开？单实例插件是否启用？
7. **CSP**：`tauri.conf.json` 的 `csp` 里同时包含 `http://localhost:1420`、`ws://localhost:1420`、`ws://127.0.0.1:1420`——这是开发期放行。生产包是否也会带上？若带上，允许连到本机 1420 的实际风险是什么（本地其他服务冒名）？
8. **`additionalBrowserArgs`**：`--disable-features=CalculateNativeWinOcclusion` 是否会削弱 WebView2 的隔离或使窗口在遮挡时仍渲染（资源消耗）？
9. **`capabilities/default.json`**：`core:default` 具体包含哪些权限？其中有没有本项目不需要的（如 `core:window:allow-*` 中可关闭/移动窗口的、`core:webview:allow-*`）？

## 报告

写入 `docs/security/review-F-tauri-host.md`。§1 发现清单里，命令破坏力排序单独用一张表放在 §0 之后。
