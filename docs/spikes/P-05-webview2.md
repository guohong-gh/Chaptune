# P-05 Windows WebView2 currentTime/自动播放/清理稳定性 — 执行记录

- 状态：**通过（核心能力 + 旧流中止 + 最小化/失焦/恢复）；系统休眠仍有残留项**
- 执行日期：2026-10-22
- 环境：Windows 11 Build 26300；Tauri 2.12.5；WebView2 146.0.3856.109；Node.js 22.20.0。
- 关联：FR-09、AC-03。
- 安全：页面强制 `muted=true`、`volume=0`；没有可听声音；未保存音频。

## 1. 实测

### 100 次 seek 循环

在同一 AAC/fMP4 音频上执行 100 次目标 seek（`target=(i*37)%426`），逐次等待 `seeked`：

- 成功 100/100；
- 误差最大值 0（探针记录中 `seeked` 后 `currentTime` 与目标值一致，按 1.5s 阈值判定全部通过）；
- 无 `error` 事件，末态 `readyState=4`；
- 单次 `seeked` 约 200–600ms（含 40ms 固定等待）。

### 60s 连续播放

- `audio.muted=true`、`volume=0`；
- 从 0 开始播放 60s 后 `currentTime=59.968203`；
- `paused=false`、`readyState=4`、`error=null`；
- 无卡死或静音异常。

### 自动播放

- 页面程序化调用 `audio.play()`，promise resolved；WebView2 未抛出 `NotAllowedError`。
- 生产仍应由用户点击触发播放；不能依赖“程序化自动播放总是允许”。

### 清理

执行 `audio.pause(); audio.removeAttribute('src'); audio.load();` 后：

- `src=""`；
- `readyState=0`；
- `networkState=0`；
- `duration=null`；
- `error=null`。

未观察到不可恢复错误。

### 旧流中止

- 代理增加 `?slow=1` 慢速模式（每 64 KiB 延迟 30ms），在 WebView2 加载过程中清空 `audio.src` 并 `load()`。
- 代理日志记录：`{"event":"client_abort","slow":true,"bytes":121075}`；清空后 `src=""`、`readyState=0`、`networkState=0`、`duration=null`、`error=null`。
- 自动 seek 测试中也观察到多次 `client_abort`（非慢速模式，字节数 252,128–7,962,624），说明旧连接会随 seek/清空而中止。
- 结论：旧流中止在代理侧可观察，未发现不可恢复错误。

### 最小化/恢复

- 在静音播放中通过 Win32 `ShowWindow(hwnd, SW_MINIMIZE)` 最小化 2s，再 `SW_RESTORE` 恢复。
- 最小化前 `currentTime=1.455086`、`paused=false`；最小化 2s 后 `currentTime=11.747128`、`paused=false`、`readyState=4`、`error=null`；恢复 2s 后 `currentTime=22.708427`、`paused=false`、`error=null`。
- 结论：最小化/恢复不会暂停或破坏当前音频；`document.visibilityState` 仍为 `visible`，因此这不是完整的失焦/页面可见性测试。

### 失焦/恢复

- 播放中启动 Notepad，并用 `SetForegroundWindow` 把焦点切到 Notepad 2s。
- 失焦期间 `currentTime=18.762261`、`paused=false`、`readyState=4`、`error=null`；恢复应用到前台 2s 后 `currentTime=28.863119`、`paused=false`、`error=null`。
- 结论：应用失焦/恢复不会暂停或破坏当前音频；`document.visibilityState` 仍为 `visible`，因此不是页面可见性 API 的完整验证。

### 未覆盖/残留

- 系统休眠/恢复未实际执行，`[未验证]`；最小化与失焦/恢复已通过。
- 100 次循环为同一视频/同一轨道；未覆盖切歌到不同 cid 的真实旧流竞争。
- 代理的 `client_abort` 是 Node 探针日志，不是生产 Rust 代理的指标；S4 需在生产代理上打点。

## 2. 结论

- **P-05 核心通过**：100/100 seek、60s 连续播放、暂停清空 `src`、旧流中止、最小化/恢复、失焦/恢复均稳定；Tauri/WebView2 的 `currentTime` 可用于曲目内定位。
- 仍有一个 BLOCK 相关残留：系统休眠/恢复。它不改变 MVP 的 `<audio>` 方案，但 S4 必须补齐，且 S6 做 soak。
- 由于 P-05 是 BLOCK，严格门禁下建议按“有条件通过：系统休眠补测”记录，不把未测项写成已验证。

## 3. 对 S3 的影响

- 播放器状态机应包含：`loadedmetadata` → `canplay` → play → seek；切歌时先暂停并清空源，再设置新源。
- 使用 `waiting`/`stalled` 超时和一次重试；不要假设 seek 永远在 500ms 内完成。
