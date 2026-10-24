# P-01 WBI 签名与风控 — 执行记录

- 状态：**通过（本次接口 WBI 非必需；算法正确性未证明）**
- 执行日期：2026-10-22
- 环境：Windows；Node.js v22.20.0；curl 8.21.0；Rust 1.99.1（后续探针）；WebView2 146.0.3856.109；未登录公开视频。
- 关联：FR-03、FR-06、FR-13、AC-10。
- 敏感信息：本文不含 Cookie、完整流 URL 或签名值。

## 1. 实际执行

| 实验 | 结果 |
|---|---|
| `GET /x/web-interface/nav` 未登录 | HTTP 200，业务 code `-101`（账号未登录）；仍返回 `wbi_img.img_url`/`sub_url` |
| `GET /x/player/v2?bvid&cid`（无 WBI） | code 0；返回 `view_points` 等字段 |
| `GET /x/player/wbi/v2?bvid&cid`（无签名） | code 0；同样返回 `view_points` |
| `GET /x/player/wbi/v2`（正确 WBI 签名） | code 0；结果与无签名一致 |
| `GET /x/player/playurl`（无 WBI） | code 0；返回 DASH，3 条音频 |
| `GET /x/player/wbi/playurl`（无签名） | code 0；返回 DASH，3 条音频 |
| `GET /x/player/wbi/playurl`（正确 WBI 签名） | code 0；结果一致 |
| `GET /x/player/wbi/playurl`（伪造 `wts=1&w_rid=000...`） | code 0；仍返回 DASH，3 条音频 |
| `GET /x/player/wbi/v2`（伪造 `wts=1&w_rid=000...`） | code 0；仍返回 `view_points` |
| 连续快速采样排行榜接口 | 后续请求返回 HTTP 200 + 业务 code `-352`；间隔 0.9–1.2s 的单个 view/player 请求仍为 code 0 |

WBI 算法按公开 mixin-key 表做了一次一次性实现：`img_key + sub_key` 取 32 位 mixin key，参数排序、过滤 `!'()*`、加 `wts`、MD5 得到 `w_rid`。签名请求返回 code 0，**无签名请求同样返回 code 0**；进一步用伪造 `wts=1&w_rid=000...` 请求 `wbi/playurl` 与 `wbi/v2`，仍返回 code 0 和正常数据。因此本次接口并未强制校验 `w_rid`，无法证明算法被服务端接受；不把“算法已验证正确”写成事实。

## 2. 结论

- 对本次选定的 `view`、`player/v2`、`player/playurl` 接口，**WBI 签名不是必需**；正确签名、无签名、伪造签名均返回 code 0。结论限定在本次公开视频/未登录请求。
- 风控/频控确实存在：快速连续请求会返回 `-352`；`nav` 未登录返回 `-101`。两者均不能当作“视频无权限”处理。
- 不能据此断言所有账号/地区/接口都不需要 WBI；该结论仅覆盖本次公开视频与未登录请求。
- 生产实现应先走无签名路径；遇到 `-352`/`-412` 等风控信号时，按“签名/风控失败”处理，最多刷新密钥/退避重试一次，不做高频重试。
- `-412`、`v_voucher` 本次未实际触发，标记 `[未验证]`；错误映射需在 P-11 补充。

## 3. 对 S1/S3 的影响

- 不需要为 MVP 引入复杂的 WBI 依赖；保留适配器内部的“可选签名/刷新”钩子即可。
- 必须实现请求间隔/并发限制与 `-352`/`-101` 的区分；这支持 NFR-14、FR-13。
- 如果后续真实账号/地区出现必须签名的接口，按 CR 增加，不改变当前 Adapter 边界。
