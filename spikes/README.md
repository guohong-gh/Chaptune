# S2 一次性 Spike 说明

本目录只放 S2 可行性验证代码，**不是生产代码**，也不构成 S3 架构。S3 开始前可归档或删除。

## 目录

| 目录 | 用途 | 关键产物 |
|---|---|---|
| `tauri-audio-probe/` | Tauri 2 + WebView2 播放/seek 探针，本地 Node Range 代理 | `dist/index.html`、`proxy.mjs`、`src-tauri/`、`autotest-result.json` |
| `proxy-limits/` | Rust 有界流式代理/并发上限探针，合成 100 MiB 数据 | `src/main.rs`、`mock-upstream.mjs` |
| `vault-probe/` | Windows 系统凭据库写入/读取/删除哨兵 | `src/main.rs` |
| `tauri-driver/` | P-13 的 msedgedriver 下载/解压目录（可删除） | `146/msedgedriver.exe` |
| `cargo-mirror.toml` | 仅用于 `cargo install tauri-driver` 的镜像配置 | — |

## 安全规则

- **不要取消静音**：`tauri-audio-probe` 的页面在 `autoTest()` 开头强制 `muted=true`、`volume=0`；任何新增播放测试也必须保持静音。
- 不保存 Bilibili 音频响应体；代理只做流式转发。
- 不把真实 Cookie/SESSDATA、完整签名 URL 写入脚本、日志、夹具或截图。
- 测试后删除 WebView2 用户数据目录 `%LOCALAPPDATA%\com.chaptune.probe\EBWebView`；确认临时目录没有 B 站媒体文件。
- `vault-probe` 只使用哨兵值；不要改成真实凭据。

## 复跑摘要

### P-04/P-05/P-08

```powershell
# 1) 启动代理（默认 no-store；不要取消页面静音）
cd spikes/tauri-audio-probe
node proxy.mjs

# 2) 另开终端启动结果接收（可选，用于自动测试 JSON）
node result-server.mjs

# 3) 启动 Tauri spike；页面自动静音测试
cd src-tauri
.\target\debug\tauri-audio-probe.exe
```

### P-07 不落盘

- 先删除 `%LOCALAPPDATA%\com.chaptune.probe\EBWebView` 建立基线。
- 默认代理为 no-store；对照组设置 `$env:PROBE_CACHE='1'` 后重启代理。
- 播放/seek 后停止应用，扫描 `EBWebView` 与系统临时目录的媒体签名。
- 正向验证：用 `cache-marker-server.mjs` 提供 1 MiB 标记文件，WebView2 `fetch` 后应在 `Cache_Data` 命中标记。
- 具体结果见 `docs/spikes/P-07-no-disk.md`。

### P-12 代理上限

```powershell
cd spikes/proxy-limits
node mock-upstream.mjs
.\target\debug\proxy-limits-probe.exe
# 另开客户端并发请求 127.0.0.1:8790
```

### P-09 凭据库

```powershell
cd spikes/vault-probe
.\target\debug\vault-probe.exe
```

只写入/读取/更新/删除哨兵；`keyring` 必须显式启用 `windows-native`；默认 features 会退化为内存 mock，不能用于验收。

### P-09 真实认证（安全输入）

真实 SESSDATA **不要粘贴到聊天、提交到仓库或写入普通文件**。在用户自己的终端运行：

```powershell
# 方式一：双击 write-sessdata.cmd
# 方式二：在终端运行
cd F:\vibeCoding\Chaptune\spikes\auth-probe
.\target\release\auth-probe.exe write
# 出现隐藏输入提示后粘贴 SESSDATA，回车；不会回显
```

写入 Windows Credential Manager（service=`com.chaptune.probe`，user=`bili-test-sessdata`）。随后由代理执行：

```powershell
.\target\release\auth-probe.exe probe
```

只输出 `nav.isLogin`、视频/章节/音频轨道计数，不输出 Cookie/SESSDATA/流 URL。**2026-10-24 已用测试 SESSDATA 执行：`nav.isLogin=true`，`view`/`player/v2`/`playurl` 均 code 0；随后已运行 `auth-probe.exe delete`，当前 `status=absent`。** 过期/撤销、跨域和权限细分仍未验证；不得把凭据写入普通文件。

### P-13 E2E

- 需要 `tauri-driver`（本次 2.1.0）与匹配 WebView2 的 `msedgedriver`（本次 146.0.3856.109）。
- 驱动二进制不入库；`spikes/tauri-driver/edgedriver.zip` 与解压目录可删除，按 P-13 文档版本重新下载。
- 结果见 `docs/spikes/P-13-e2e.md`。

## 可删除产物

以下内容不是证据，可安全删除以节省空间：

- `**/target/`、`**/node_modules/`
- `spikes/tauri-driver/edgedriver.zip`、`spikes/tauri-driver/146/`
- `**/*.log`（构建/安装日志）
- `%LOCALAPPDATA%\com.chaptune.probe\EBWebView`

保留 `docs/spikes/*.md`、夹具 JSON 和源码；如果删除 spike 源码，应在 S2 结果中注明不可复跑。
