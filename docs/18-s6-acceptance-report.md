# Chaptune（聆章）— S6 独立验收报告（草稿）

- 文档版本：v0.1（草稿）
- 日期：2026-11-04
- 阶段：S6
- 状态：**待完成；未经独立验收，不得作为发布依据**
- 关联：`docs/02-traceability.md`、`docs/13-test-plan.md`、`docs/15-s5-implementation-report.md`、`docs/change-requests.md`、`docs/16-s7-release-notes.md`、`docs/evidence/**`
- 说明：本文件只汇总**已存在**证据并注明来源；没有证据的条目一律写“未执行/缺证据”，不视为通过。S5 实现者自测与 AI 自动化结果只能作为证据，不能替代 S6 独立复核。

## 1. 验收结论

- **结论：不通过（未完成）。** 未进行 S6 独立复跑，`CR-02` 条件与 CR-04 人工 B-13～B-15 未关闭，干净 VM 未验收。
- `0.1.0` 不得发布、打 tag 或分发；发布门禁见 `docs/16-s7-release-notes.md` §4。
- 本报告通过条件：§4～§7 全部条目有独立执行记录与原始输出，QA 签字。

## 2. 证据来源

| 证据 | 文件 | 内容 | 判定 |
|---|---|---|---|
| Mock 全链路 E2E | `docs/evidence/s6-mock-e2e/summary.json` | 2026-10-26 连续 3 次通过；trackCount=3、seek/autoNext/结束关闭均 true；secretPatterns=0 | 通过（CR-04 前；CR-04 后未复跑） |
| Mock 无媒体扫描 | `docs/evidence/s6-mock-e2e/no-media-scan.json` | mediaFiles=[]、existingCacheDirs=[]、secretPatterns=[]、ok=true | 通过（范围有限） |
| CR-04 后无媒体扫描 | `docs/evidence/s6-cr04/no-media-scan-2026-10-27.json` | **ok=false**；命中 8 个无关 `mcvt-qmc-ref/*.ts` 文件；secretPatterns 为空 | **未通过，需复核排除项后重扫** |
| Range 矩阵 | `docs/evidence/s6-range-matrix/summary.json` | 2026-10-27 `cargo test -p chaptune-stream-proxy` 9/9 通过；200/206/416/HEAD 矩阵符合预期 | 通过（本机集成） |
| 性能 | `docs/evidence/s6-performance/summary.json` | 2026-10-26 release 25/25 成功；启动 p95 1026ms、首帧 803ms、seek 538ms、seek>2s 0 次 | 通过（本机，非参考机） |
| NSIS 安装 | `docs/evidence/s6-installer/nsis-smoke.json` | 2026-10-26 安装/启动/关闭/卸载通过；cacheDirsRemaining=0；SHA-256 已记录 | 通过（CR-04 前旧包） |
| MSI 安装 | `docs/evidence/s6-installer/msi-smoke.json` | 2026-10-27 per-user 安装/启动/卸载通过；默认 per-machine 返回 1603/1925 | 通过（需在发布说明注明安装方式） |
| 真实账号诊断 | `docs/evidence/s6-real-account/diagnostics-summary.json` | `nav` 先 -101 后 0/true；`view/player/playurl` 200/0；媒体 206 且客户端/上游均无 Cookie；状态 partial | 部分通过 |
| SESSDATA 撤销 | `docs/evidence/s6-real-account/sessdata-revocation.json` | 用户本机确认退出登录校验失败、重新登录后通过；缺错误码/截图 | 条件通过（缺正式记录） |
| 受限内容 | `docs/evidence/s6-real-account/restricted-content.json` | 私密/付费无样本、地区未测；`not-tested`、`cr02Closed=false` | 未执行 |
| 自动化测试与覆盖率 | `docs/15-s5-implementation-report.md` §1、§4 | 前端 41 测试、Rust 78 测试；Rust 行 83.07%、前端 80.81% | 通过（S5 自测） |
| 本地校验 | `scripts/local-check.mjs` | 2026-11-04 quick 分组 4/4 通过 | 通过（仅 quick） |

## 3. AC 验收矩阵

状态说明：**通过**＝有可核对的本机证据；**部分**＝只有自动化/实现者自测或范围不全；**未执行**＝缺证据；**未通过**＝证据明确失败。所有“通过/部分”均待 S6 独立复核。

| AC | 主题 | 已有证据 | 状态 | 缺口 |
|---|---|---|---|---|
| AC-01 | 桌面启动与多P曲目列表 | `s6-real-account/diagnostics-summary.json`（6 曲目）、安装冒烟、`docs/15` §1 | 部分 | 干净 VM 启动；Windows 10/11 各 1 次真机 |
| AC-02 | 只请求音频、不生成文件 | `docs/15`、mock E2E、mock no-media scan | 部分 | CR-04 后无媒体扫描未通过 |
| AC-03 | endMs、切歌与自动下一首 | mock E2E 3 次、`docs/15` 前端测试 | 通过（自动） | S6 独立复跑；真实账号 seek 未确认 |
| AC-04 | 章节优先与 fallback | `docs/15` Rust 78 测试、`docs/13` TC-04 | 部分 | 真实多P/混合样本真机 |
| AC-05 | 重启保留、无音频文件 | 无 | **未执行** | 断网重启、离线库、文件扫描 |
| AC-06 | 日志脱敏 | mock E2E secretPatterns=0、`docs/15` 日志断言 | 部分 | CR-04 后全链路日志复扫；真实账号日志未收集 |
| AC-07 | SourceAdapter 边界 | `docs/15`、S3 评审 | 部分 | S6 静态复检 |
| AC-08 | 验收方法完备性 | `docs/02` 矩阵 | 部分 | S6 终版矩阵与空链审计未完成 |
| AC-09 | Cookie 安全存储 | `docs/15`、真实账号诊断（媒体无 Cookie） | 部分 | 完整 Cookie 跨域/重定向复核 |
| AC-10 | 异常错误处理 | `docs/15` 单元/集成 | 部分 | 真实权限/无音频/畸形 JSON/WBI 样本 |
| AC-11 | 流代理 Range/隔离/上限 | `s6-range-matrix/summary.json` 9/9 | 通过 | S6 独立复跑 + 网络监听记录 |
| AC-12 | 元数据幂等、设置持久化与离线库 | `docs/15` storage 测试 | 部分 | 离线 E2E、重启持久化真机 |
| AC-13 | 性能目标 | `s6-performance/summary.json` 25 次 | 部分 | 参考机记录；环境配置需附 |
| AC-14 | 文档、干净构建与本地校验 | `local-check.mjs` quick、README/CONTRIBUTING | 部分 | 干净 VM 走查；full 分组未跑 |
| AC-15 | 无下载/导出/离线音频 | mock no-media scan、`docs/15` soak | 部分 | CR-04 后扫描 ok=false，需复核重扫 |
| AC-16 | 请求纪律与无预取 | `docs/15` mock 计数 | 部分 | S6 网络请求独立统计 |
| AC-17 | UI/键盘/可访问性 | `docs/15` 组件测试 | 部分 | 仅键盘主路径、对比度人工检查 |
| AC-18 | URL 输入校验 | `docs/15` 单元测试 | 部分 | S6 独立复跑 |
| AC-19 | 隐私与网络出口 | 真实账号诊断（仅 B 站 + 127.0.0.1） | 部分 | 启动/切歌/重启完整网络捕获 |
| AC-20 | 跨平台边界与依赖方向 | `docs/15` 静态测试 | 部分 | S6 静态复检 |
| AC-21 | 本地收藏与重解析保留 | CR-04 自动化、`docs/13` TC-31 | 部分 | 人工 B-13 未执行 |
| AC-22 | 歌单 CRUD/排序/播放全部 | CR-04 自动化、TC-32 | 部分 | 人工 B-14 未执行 |
| AC-23 | 分段显示名重命名 | CR-04 自动化、TC-33 | 部分 | 人工 B-15 未执行 |
| AC-24 | 活动队列自动下一首 | CR-04 自动化、TC-34 | 部分 | 人工 B-14 未执行 |

## 4. CR-02 条件关闭矩阵

与 `docs/13-test-plan.md` 的条件关闭表对齐；任一行“阻止发布”即不得发布。

| 条件 | 证据 | 状态 | 关闭判定 |
|---|---|---|---|
| SESSDATA 过期/撤销 | `sessdata-revocation.json`（用户确认，缺错误码/截图） | 条件通过 | 需补 `AUTH_EXPIRED` 日志或截图后复核 |
| 跨域 Cookie/完整 Cookie | `diagnostics-summary.json`（媒体客户端与上游均无 Cookie） | 部分 | 完整 Cookie 集与重定向路径未验；阻止发布 |
| 私有/付费/地区 | `restricted-content.json`：`not-tested` | **未执行** | 阻止发布；需 CR-03 或真实样本 |
| 系统休眠/恢复 | 无 | **未执行** | 阻止发布（真机） |
| 真实 403/410/412 | 仅 fixture/单元覆盖（`docs/13` 注记） | 部分 | 真实过期流未验；阻止发布 |
| P-11 权限/无音频/畸形/WBI | 仅自动化映射覆盖 | 部分 | 真实受控响应未验；阻止发布 |
| P-07 10 分钟不落盘 | `docs/15` soak；mock 扫描通过 | 部分 | CR-04 后扫描 ok=false；阻止发布直到复核 |

## 5. CR-04 人工用例

| 用例 | 内容 | 状态 | 证据 |
|---|---|---|---|
| B-13 | 收藏/取消收藏、重启持久化、重解析保留、缺失“不可用” | **未执行** | 缺证据 |
| B-14 | 歌单 CRUD/排序/播放全部、队列自动下一首 | **未执行** | 缺证据 |
| B-15 | 分段重命名、原名可追溯、空名恢复 | **未执行** | 缺证据 |

## 6. 质量门禁（QG）

| QG | 目标 | 已有证据 | 状态 |
|---|---|---|---|
| QG-01 | Must 需求验证覆盖 100% | `docs/02` 矩阵草案 | 部分（终版未完成） |
| QG-02 | Rust 行 ≥70%，关键 crate ≥80% | `docs/15`：83.07%/93.42%/93.51%/87.48%/90.28% | 通过（本机） |
| QG-03 | 前端 ≥60% | `docs/15`：80.81% | 通过（本机） |
| QG-04 | mock E2E 3 次 + Win10/11 各 1 次真实网络 | mock 3 次通过；真实网络 6 次仅本机一套 | 部分 |
| QG-05 | 日志敏感串 0 | mock E2E + 单元断言 | 部分（CR-04 后未复扫） |
| QG-06 | 媒体文件/签名 0 | mock 扫描 ok；CR-04 扫描 ok=false | **未通过，需复核** |
| QG-07 | Range 矩阵、仅 127.0.0.1、任意 URL 拒绝 | `s6-range-matrix` 9/9 | 通过（本机） |
| QG-08 | 错误码稳定、panic 0 | `docs/15` 单元/集成 | 部分 |
| QG-09 | 性能 p95 | `s6-performance` 25/25 | 部分（参考机缺） |
| QG-10 | fmt/clippy/tsc/eslint 通过 | `local-check.mjs` quick | 通过（quick 范围） |
| QG-11 | 干净环境 ≤30 分钟 | 无 | **未执行** |
| QG-12 | 依赖漏洞/密钥 | `docs/15` OSV 0 漏洞（Windows target） | 部分（Should 项未系统执行） |
| QG-13 | 缺陷门禁 | 无缺陷清单 | **未执行** |
| QG-14 | 文档可复现 | README/CONTRIBUTING/`docs/16`/`docs/17` | 部分（干净 VM 缺） |

## 7. 未关闭项汇总

必须真机/真账号补充：

1. 干净 Windows 10/11 VM 构建、安装、启动、卸载与 ≤30 分钟走查。
2. 人工 B-13～B-15。
3. 私有/付费/地区样本，或 CR-03 批准的替代验证/范围豁免。
4. 系统休眠/恢复。
5. 真实过期流 403/410/412 与真实权限/无音频/畸形 JSON/WBI 响应。
6. 完整 Cookie 集与跨域重定向复核；SESSDATA 撤销的正式错误码/截图。
7. CR-04 后 mock E2E 复跑（连续 3 次）与无媒体扫描重扫（先复核 `mcvt-qmc-ref/*.ts` 排除项）。
8. 参考机性能记录；Windows 10/11 各 1 次真实网络冒烟。
9. 缺陷清单与 S6 追踪矩阵终版。

## 8. 独立验收执行记录（待填）

| 日期 | 执行人/角色 | 环境 | 命令/用例 | 结果 | 原始输出位置 | 复核人 |
|---|---|---|---|---|---|---|
| 未执行 | — | — | — | — | — | — |
