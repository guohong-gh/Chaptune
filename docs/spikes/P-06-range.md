# P-06 CDN Range/Referer/过期行为 — 执行记录

- 状态：**有条件通过**
- 执行日期：2026-10-22
- 环境：Windows；Node.js v22.20.0；公开视频 `BV1Xdnc6jEbL`，音频 30280。
- 关联：FR-08、AC-11。
- 敏感信息：不记录完整 URL/签名，仅记录 host、状态与头。

## 1. 实际执行

对选中的音频 URL（host 为 `*.mcdn.bilivideo.cn:8082`）执行：

| 请求 | 结果 |
|---|---|
| `Range: bytes=0-1023` | HTTP 206；`Content-Range: bytes 0-1023/9337139`；`Content-Length: 1024`；`Accept-Ranges: bytes` |
| `Range: bytes=100000-100999` | HTTP 206；`Content-Range: bytes 100000-100999/9337139`；1000 字节 |
| `Range: bytes=-1024`（后缀范围） | HTTP **416**；无 `Content-Range` |
| `Range: bytes=999999999-` | HTTP **416** |
| `HEAD` | HTTP 200；`Content-Range: bytes 0-9337138/9337139`；`Content-Length: 9337139`；`Accept-Ranges: bytes` |
| 不发送 Referer | HTTP 206，正常返回 1024 字节 |
| 发送错误 Referer（example.com） | HTTP 206，正常返回 1024 字节 |
| 删除 `deadline` 参数 | HTTP 206 |
| 删除 `upsig` 参数 | HTTP 206 |
| 将 `deadline` 改为 1（过去时间） | HTTP 206 |
| 将 `upsig` 改为全 0 | HTTP 206 |

未执行/未观察到：真实 412、真实过期后的 403/410；任意非 B 站 host 的请求因 DNS/连接超时失败，不能作为有效结论。

## 2. 结论

- **Range 基础能力通过**：`0-`、中段返回 206 与正确 `Content-Range`；代理可以按 Range 流式转发。
- **后缀 Range 不支持**：`bytes=-1024` 返回 416；前端/代理不能假设所有 Range 形式都可用。
- **Referer 不是该 CDN 的硬要求**：无 Referer/错误 Referer 仍 206；但仍应按 B 站正常客户端注入 Referer/UA，不能依赖“无需 Referer”。
- **过期参数未在该 CDN 上强制校验**：删除/篡改 `deadline`/`upsig` 仍返回 206，说明不能只靠 URL 参数判断过期；必须以每次播放重新解析 + 403/410 兜底为准。
- **Content-Type 为 `application/octet-stream`**，不是 `audio/mp4`；代理应规范化。
- **412/403 过期路径 `[未验证]`**：需要在 S4/S6 用 mock 或真实过期样本覆盖；P-11 继续。

## 3. 对 S1/S3 的影响

- FR-08 代理必须支持：GET/HEAD、206、416、`Content-Range`、`Accept-Ranges`、`Content-Length`；对后缀 Range 按上游 416 透传，不自行拼接。
- FR-06 不能依赖 `expiresAt` 判断唯一过期；每次播放重新解析，播放中 403/410 时停止并提示重试。
- 代理不能把 Referer 当作唯一防盗链手段；按适配器给出的 headers 注入，且不向非 B 站域转发 Cookie。
- P-04/P-08 已实际验证 WebView2 对 `application/octet-stream` + fMP4 的播放/seek；代理应把 `Content-Type` 规范化为 `audio/mp4`。
