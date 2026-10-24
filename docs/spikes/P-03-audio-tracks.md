# P-03 playurl 音频轨道结构 — 执行记录

- 状态：**通过（结构与音视频区分）；WebView2 播放/seek 已由 P-04/P-05/P-08 验证**
- 执行日期：2026-10-22
- 环境：Windows；Node.js v22.20.0；未登录公开视频。
- 关联：FR-07、AC-02。
- 敏感信息：不记录完整流 URL/签名，仅记录 host、字段、状态与容器签名。

## 1. 实际执行

样本：`BV1Xdnc6jEbL`，cid 42895607731，总时长 427s。

请求：

- `GET /x/player/playurl?bvid=...&cid=...&fnval=16&fnver=0&fourk=1`
- 同一请求 `fnval=4048`

结果：

| 项目 | fnval=16 | fnval=4048 |
|---|---|---|
| HTTP / code | 200 / 0 | 200 / 0 |
| `dash.audio` 数量 | 3 | 3 |
| `dash.video` 数量 | 4 | 6 |
| 音频 id | 30216 / 30280 / 30232 | 30216 / 30232 / 30280 |
| codec | `mp4a.40.2` | `mp4a.40.2` |
| mimeType | `audio/mp4` | `audio/mp4` |
| bandwidth | 约 65.6 / 175.2 / 96.5 kbps | 同左 |
| `segment_base` | `initialization=0-836`，`index_range=837-1896` | 同左 |
| 视频 codec 示例 | `avc1.64001F`，`video/mp4` | 同左 |

对选中的 30280 音频 URL 请求 `Range: bytes=0-4095`：

- HTTP 206；响应头 `Content-Type: application/octet-stream`。
- 前 64 字节：`ftypiso5 ... iso5iso6mp41dash ... moov ...`；检测到 `ftyp`/`moov`，未在头部检测到 `mdat`。
- 说明音频是 fragmented MP4（fMP4），moov 位于头部；可作为 WebView2 播放候选。

## 2. 结论

- `dash.audio[]` 与 `dash.video[]` 可可靠区分；只选择 `dash.audio[]` 即可避免请求视频媒体 URL。
- 30280 为最高码率 AAC/fMP4，30232 次之，30216 最低；MVP 可优先 30280，失败再降级。
- `Content-Type` 为 `application/octet-stream`，前端不能依赖该头判断格式；应以 mimeType/codec/容器签名为准。
- WebView2 已在 P-04/P-05/P-08 中实际播放并 seek 该 fMP4（静音测试），10/10 与 100/100 seek 均通过；MVP 可采用 `<audio>` 直接播放，不需要 MSE 重封装。

## 3. 对 S1/S3 的影响

- FR-07 可实现为“只遍历 `dash.audio`，按 codec/mimeType 过滤 AAC/fMP4，选择最高可用带宽；忽略 `dash.video`”。
- 代理应把 `Content-Type` 规范化为 `audio/mp4`（或透传但前端不依赖），并保留 `Accept-Ranges`/`Content-Range`。
- P-04/P-05 已验证 fMP4 的 seek；不触发内存重封装/MSE 的 CR。仍需 S4 用多码率/多视频矩阵复核。
