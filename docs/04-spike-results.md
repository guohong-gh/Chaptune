# Chaptune（聆章）— S2 探针结果汇总

- 日期：2026-10-24
- 状态：**S2 条件通过（CR-02）— 允许进入 S3**；P-09 真实登录核心已通过；过期/跨域/权限细分、P-05 系统休眠、P-06 真实 403/410/412 转入 S5/S6 必测，S6 前未关闭则不得发布。
- 关联：`docs/03-spike-plan.md`、`docs/01-requirements.md`、`docs/02-traceability.md`、`docs/change-requests.md`
- 说明：本文件只汇总可行性证据，不包含生产代码或 S3 架构。

## 1. 环境

| 项目 | 实际值 |
|---|---|
| OS | Windows 11 Build 26300（64 位） |
| Rust | 1.99.1 |
| Node.js / npm | 22.20.0 / 10.9.3 |
| Tauri | 2.12.5 |
| WebView2 | 146.0.3856.109 |
| msedgedriver | 146.0.3856.109 |
| tauri-driver | 2.1.0 |
| 测试视频 | `BV1Xdnc6jEbL`（单P，6 章，427s）；`BV1SknF6KE5g`（4P）；以及其他公开样本 |

## 2. 探针结论

| ID | 级别 | 结论 | 证据 | 未验证/限制 |
|---|---|---|---|---|
| P-01 | BLOCK | **通过（范围限定）** | 无签名、正确签名、伪造 `w_rid` 的 `view`/`player/v2`/`playurl` 均 code 0；`-352` 风控可复现；`nav` 未登录 `-101` | 本次接口不校验 WBI；算法正确性未证明；`-412`/`v_voucher` 未触发；仅公开视频/未登录 |
| P-02 | BLOCK | **通过** | 3 个单P样本 `view_points`：6/5/7 段，`type=2`，秒单位，首段 0、末段=总时长、无重叠 | 多P混合章节 `[未验证]`；不阻塞 MVP 单P章节 |
| P-03 | BLOCK | **通过** | `dash.audio` 3 条 AAC/fMP4（30216/30232/30280），`mp4a.40.2`，`audio/mp4`；头部 `ftypiso5...moov` | 仅 1 视频/1 码率矩阵；S4 扩展 |
| P-04 | BLOCK | **通过** | WebView2 10/10 seek，最大误差 0.162959s（<1s）；`play()` resolved；duration 426.248707 | 1 视频/1 轨道；未用合成夹具 |
| P-05 | BLOCK | **有条件通过（核心 + 旧流 + 最小化/失焦/恢复）** | 100/100 seek；60s 连续播放；清空 `src` 后 readyState=0；慢流清理触发 `client_abort`（121,075B）；最小化与失焦后继续播放、恢复无错误；静音 | 系统休眠/恢复未测；不同 cid 切歌未测 |
| P-06 | BLOCK | **有条件通过** | Range 0-/中段 206；非法/后缀 416；HEAD 200；无/错 Referer 仍 206；Content-Type 为 octet-stream | 真实 403/410/412 未验证；过期不能靠 URL 参数判断 |
| P-07 | BLOCK | **通过** | 实验组（no-store）60s 静音+10 seek：118 文件无媒体签名；允许缓存组也无媒体签名；1MiB 标记文件正向验证缓存扫描有效；TEMP 无 B 站音频 | 1 视频/1 轨道/60s；S6 soak 复测 |
| P-08 | BLOCK | **通过（8787/8795/7974 随机+注入）** | Tauri origin `http://tauri.localhost/`；音频加载/播放/seek；无 CSP/CORS/mixed-content 错误；WebView2 Range 206；随机端口 7974 由 Rust `eval` 注入后 10/10 seek | 代理重启后 URL 更新、去掉 CORS、生产 CSP 最小化未验证（S4） |
| P-09 | BLOCK | **有条件通过（真实登录核心通过）** | `keyring/windows-native` 跨进程凭据库通过；真实 SESSDATA 使 `nav.isLogin=true`，`view`/`player/v2`/`playurl` 均 code 0；夹具 `fixtures/P-09-auth.json`；测试后删除凭据 | 过期/撤销、跨域 Cookie、私有/付费/地区权限、完整 Cookie 未验证；默认 features 必须显式启用 |
| P-10 | BLOCK | **通过** | 4/4 样本（3 多P + 1 单P），分P时长合计与总时长差值均为 0；字段齐全 | 缺失字段/异常结构 `[未验证]`；S4 fixture 覆盖 |
| P-11 | IMPORTANT | **部分通过** | `-101`、`-352`、`-400`、`-404`、416 已观察；映射表已建 | 私有/付费/地区、403/410/412、无音频轨、malformed JSON 未验证 |
| P-12 | BLOCK | **通过** | 10 并发→4×200+6×429；RSS 6.0→7.7→7.5 MiB；客户端断开释放上游；无临时文件 | 未真正填满单流 8MiB；30s 空闲回收未测 |
| P-13 | IMPORTANT | **通过** | 3/3 WebDriver 会话；标题/元素/点击成功；启动约 0.8–1.0s | 未做音频/网络断言；CI 未验证 |

## 3. 关键结论

- **媒体链路可行**：Bilibili AAC/fMP4 可经本地 HTTP 代理在 Tauri 2/WebView2 146 中播放和 seek；不需要 MSE/内存重封装作为 MVP 基线。
- **不落盘可行**：本次测试未发现音频负载进入 WebView2 磁盘缓存或系统临时目录；扫描器已用可缓存标记文件做正向验证。
- **章节/分P可行**：官方 `view_points` 与 `pages[]` 均可用；单P章节、多P无章节路径有真实样本。
- **资源上限可行**：流式转发可保持有界内存，4 路并发/429 拒绝策略有效。
- **E2E 可行**：Windows 本地可用 `tauri-driver + msedgedriver` 驱动 Tauri 应用。
- **认证核心可行**：真实 SESSDATA 单独即可让 `nav` 返回登录态，公开样本的 `view`/`player/v2`/`playurl` 正常；过期/跨域/权限细分仍需 S5/S6 或补测。

## 4. S2 门禁判定

| 门禁项 | 结果 |
|---|---|
| BLOCK 全部通过或有条件+已批准 CR | **条件满足（CR-02 已批准）**：P-09/P-05/P-06/P-11 剩余项转入 S5/S6，S6 前必须关闭 |
| 执行记录完整 | 基本满足；P-09 核心已记录，过期/跨域/权限仍为空白 |
| 外部事实已验证或有计划 | 大部分已验证；权限/过期/风控挑战仍有空白 |
| 失败回写/CR | CR-01（匿名 MVP）被拒绝；CR-02（剩余条件转入 S5/S6）已批准 |
| 证据安全 | 未发现真实 Cookie/完整签名 URL/B 站音频进入仓库；测试缓存已清理 |
| 第二人可复现 | 文档有命令/环境/结果；部分一次性脚本依赖本地工具 |

**结论：S2 条件关闭，允许进入 S3。P-09 真实登录核心已通过；剩余条件由 CR-02 接受并转入 S5/S6，S6 前未关闭则不得发布 0.1.0。CR-01（匿名 MVP）已被用户拒绝，登录功能保留。**

## 5. CR-02 接受的剩余条件（S4/S6 必测）

1. **P-09 剩余条件**：SESSDATA 过期/撤销、私有/付费/地区权限、跨域 Cookie 不泄漏；跨域在 S5/S6 生产代理 host 白名单/重定向路径验证。
2. **P-06 条件项**：真实 403/410/412 与过期流；代理透传 + 重新解析一次作为兜底，不得无限重试。
3. **P-05 系统休眠/恢复**：S4/S6 补测；最小化、失焦/恢复、旧流中止已通过。
4. **P-11 权限类错误**：S5/S6 用 mock + 真实受限样本补测；不得绕过限制，只验证提示与恢复。
5. **S6 soak**：P-07 需在更长播放、更多码率/视频上复测“不落盘”。
6. **发布门禁**：以上任一项在 S6 未关闭，阻止 `0.1.0` 发布；不得静默豁免。

## 6. 产物

- 探针记录：`docs/spikes/P-01-wbi.md` … `P-13-e2e.md`
- 脱敏夹具：`docs/spikes/fixtures/P-02-chapters.json`、`P-10-metadata.json`、`P-09-auth.json`
- 一次性 spike：`spikes/tauri-audio-probe/`、`spikes/proxy-limits/`、`spikes/vault-probe/`、`spikes/auth-probe/`
- 决策记录：`docs/change-requests.md`（CR-01 已拒绝；CR-02 已批准）
- 说明：`spikes/README.md`；spike 代码不是生产代码，可在 S3 前删除或归档。
