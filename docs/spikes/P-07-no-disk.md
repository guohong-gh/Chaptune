# P-07 WebView2 媒体磁盘缓存与“音频不落盘” — 执行记录

- 状态：**通过**
- 执行日期：2026-10-22
- 环境：Windows 11 Build 26300；Tauri 2.12.5；WebView2 146.0.3856.109；Node.js 22.20.0。
- 关联：NFR-16、AC-02、AC-05、AC-15。
- 安全：所有播放均强制静音；不把 Bilibili 音频写入仓库；测试用 WebView2 数据目录在取证后删除。

## 1. 目的与方法

验证 `<audio>` + 本地 HTTP 代理播放 Bilibili AAC/fMP4 时，WebView2 是否把音频负载写入磁盘。

- 用户数据目录：`%LOCALAPPDATA%\com.chaptune.probe\EBWebView`（每次实验前删除，建立干净基线）。
- 代理：`Cache-Control: no-store, no-cache, must-revalidate` + `Pragma: no-cache`。
- 实验：播放真实音频 60s（静音）、执行 10 次 seek；停止应用后递归扫描用户数据目录。
- 扫描签名：`ftyp`、`moov`、`mdat`、`mp4a`、`bilivideo`、`mcdn`、`audio/mp4`。
- 检测有效性：另行用 WebView2 `fetch` 一个 1 MiB 的本地合成标记文件（`Cache-Control: public, max-age=3600`），确认缓存扫描能命中。

## 2. 结果

### 实验组：no-store

- 扫描 118 个文件，上述媒体签名命中 **0**。
- `Default\Cache\Cache_Data` 实际文件：`data_0` 45,056B；`data_1` 270,336B；`data_2` 8,192B；`data_3` 8,192B；`index` 524,656B。
- 这些文件不含 `ftyp`/`moov`/`mdat`/`mp4a`/`bilivideo`/`mcdn`。
- 60s 播放期间 `currentTime=59.968203`，`error=null`；10/10 seek 成功。

### 对照组：允许缓存

- 代理改为 `Cache-Control: public, max-age=3600`，同样播放/seek 后扫描 117 个文件。
- 媒体签名命中仍为 **0**；`Cache_Data` 文件规模与实验组相近。
- 说明在该 WebView2/媒体元素路径下，即使允许缓存，音频负载也未以可识别的 fMP4 形式落入 HTTP 磁盘缓存；不能把“no-store 有效”单独说成唯一原因。

### 检测有效性验证

- WebView2 通过 `fetch` 获取 1 MiB 本地标记文件（非音频，内容为 `CHAPTUNE_CACHE_MARKER_20261022` + 填充字节，`Cache-Control: public`）。
- 停止应用后，在 `Default\Cache\Cache_Data\f_000003`（134,929B）与 `f_000004`（1,048,576B）中命中标记：
  - `f_000004` 大小等于标记文件；
  - 偏移 0 即标记字符串。
- 证明扫描路径与二进制搜索能够发现 WebView2 写入磁盘的缓存负载；因此实验组的“0 命中”不是扫描器失效造成的。

### 系统临时目录

- 对 `%TEMP%` 与 `C:\Windows\Temp` 近 20 分钟文件扫描 `moov`/`mp4a`/`bilivideo`/`mcdn`：
  - 仅命中 OpenCode 浏览器 netlog 中的审计查询字符串（`...query=ftyp%2Fmoov%2Fmdat%2Fmp4a%2Fbilivideo...`）及本地代理 URL；
  - 未发现 `ftypiso5` 原始容器签名、音频负载或 B 站 CDN 媒体内容；
  - 未发现 Bilibili 音频文件。

## 3. 结论

- **P-07 通过**：在本次 WebView2 146 + Tauri 2 + 本地代理测试中，未发现 Bilibili 音频负载落盘；实验组和允许缓存组均无媒体签名。
- 扫描器已用可缓存的 1 MiB 标记文件做正向验证，具备发现磁盘缓存的能力。
- 测试后已删除 WebView2 测试数据目录；仓库与临时目录未保留 Bilibili 音频文件。
- 局限：只测 1 个视频/1 条 AAC 轨道、60s；未覆盖 WebView2 崩溃恢复、磁盘缓存淘汰、长时 soak。S6 应重复并扩大到不同码率/清晰度。

## 4. 对 S3 的影响

- 代理必须继续返回 `Cache-Control: no-store`/`Pragma: no-cache`，但不得把该头当作唯一保证；播放器退出/切歌时清理 `src`。
- 不应启用 WebView2 的持久化媒体缓存；用户数据目录应可清理。
- 若后续 WebView2 版本行为变化，必须以同样的“签名扫描 + 正向标记”方法复测；若发现音频落盘，停止并回 S1/CR。
