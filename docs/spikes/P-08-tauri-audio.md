# P-08 Tauri 2 播放 localhost HTTP 音频 — 执行记录

- 状态：**通过（固定 8787 / 变更 8795 / 随机端口 7974 + 动态注入）**
- 执行日期：2026-10-22
- 环境：Windows 11 Build 26300；Tauri 2.12.5；WebView2 146.0.3856.109；Rust 1.99.1；Node.js 22.20.0。
- 关联：FR-08、FR-09、AC-02。
- 安全：页面静音；不保存音频。

## 1. 实测

- Tauri 页面实际 origin：`http://tauri.localhost/`（由 WebView2 CDP 读取，不是猜测）。
- CSP 配置：`media-src http://127.0.0.1:* blob:`；`connect-src http://127.0.0.1:* https://api.bilibili.com`。
- 本地代理：`http://127.0.0.1:8787/audio`，返回 `audio/mp4`、`Cache-Control: no-store`、`Accept-Ranges`。
- 结果：
  - `<audio>` 成功加载 `loadedmetadata`，`duration=426.248707`；
  - `play()` resolved，`readyState=4`；
  - 10 次 seek 成功（见 P-04/P-05）；
  - 未出现 CSP、CORS 或 mixed-content 阻塞错误；
  - WebView2 发出了 Range 请求，代理返回 206；日志中观察到 `bytes=65536-`、`bytes=8224768-`、`bytes=9109504-` 等范围。
- 代理返回了 `Access-Control-Allow-Origin: *`；未测试“去掉 CORS 头是否仍可播放”。
- 端口变更对照：将代理端口改为 `8795`、页面 `audio.src` 改为 `http://127.0.0.1:8795/audio` 后重新构建并运行，`ok=true`、10/10 seek、`play=resolved`、`duration=426.248707`；证明 Tauri/WebView2/CSP 不依赖固定 8787。
- 随机端口 + 动态注入对照：Node 代理以 `PORT=0` 监听，系统分配 `7974` 并写入 `src-tauri/port.txt`；Tauri `setup` 读取该文件，通过 `WebviewWindow::eval` 注入 `window.__CHAPTUNE_PROXY_PORT__=7974`；页面等待该值后拼接 `http://127.0.0.1:7974/audio`。结果：`ok=true`、10/10 seek、`play=resolved`、`duration=426.248707`，`steps[0].src` 为 `http://127.0.0.1:7974/audio`。证明“随机端口 + 动态注入”在 Tauri/WebView2 中可行。

## 2. 结论

- **P-08 核心通过**：Tauri 2/WebView2 可以从 `http://127.0.0.1:<port>` 加载并播放 Bilibili AAC/fMP4；Audio 元素的跨源媒体加载不被 CORS 阻塞（本次带 CORS 头）。
- 未验证项：代理重启后的 URL 更新、去掉 CORS 头的行为、生产 CSP 最小化。
- 生产实现必须每次启动随机选择端口，并只把该端口写入 CSP/播放器 URL；不能硬编码 8787。本次 `port.txt`/`eval` 仅为 spike，不是生产注入方案。

## 3. 对 S3 的影响

- 保留本地 HTTP 代理 + `<audio>` 方案；CSP 需同时允许 `media-src` 与 `connect-src` 的 localhost 端口。
- 端口分配、URL 注入与代理重启处理应在 Rust 侧完成，前端不拼接 Bilibili URL。
