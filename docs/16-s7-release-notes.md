# Chaptune（聆章）— S7 发布说明

- 文档版本：v0.2（CR-08 自用构建）
- 日期：2026-11-04；2026-11-27（CR-08：`0.1.0` 改为本机自用构建，见 §8）
- 阶段：S7
- 状态：**待发布（BLOCKED）；`0.1.0` 按 CR-08 为本机自用构建：不发布、不打 tag、不对外分发**
- 关联：`CHANGELOG.md`、`docs/change-requests.md`、`docs/02-traceability.md`、`docs/13-test-plan.md`、`README.md`、`CONTRIBUTING.md`
- 说明：本文件定义 `0.1.0` 的发布内容、验证方式与发布门禁；发布状态以 `docs/change-requests.md` 与 S6 验收证据为准。

## 1. 发布结论

- 目标版本：`0.1.0`（Windows MVP）。
- 当前结论：**不发布**。`CHANGELOG.md` 保持 `[Unreleased]`，`[0.1.0]` 标注 not released，不填写发布日期。
- 只有 §4 的全部阻塞项关闭、并由 REL 与 QA 复核后，才允许进入 §5 的发布步骤。

## 2. 发布范围

`0.1.0` 的用户可见内容以 `CHANGELOG.md` 的 `[Unreleased]` 为准，摘要：

- Bilibili BV 链接解析、官方章节优先、无章节按分 P 回退、单 P 整段。
- 只请求 DASH 音频轨，经 `127.0.0.1` 随机端口本地代理流式播放，支持 Range/seek/自动下一段。
- 本地收藏、歌单、分段显示名重命名与队列感知的自动下一段；只保存元数据，不落盘音频/视频。
- 可选 Cookie/SESSDATA 存入 Windows 凭据管理器；日志脱敏、WebView2 媒体缓存清理。

不包含：下载/导出/离线缓存、b23.tv 短链、跨重启恢复播放进度、macOS/Linux 安装包、代码签名与公证。

## 3. 验证方式

本仓库不接入自动 CI。发布候选必须在本机执行完整校验并保留输出：

```powershell
node scripts/local-check.mjs          # 全量：lint、测试、覆盖率（≥60%）、构建、fmt、clippy、cargo test
```

- Rust 覆盖率报告按需用 `cargo-llvm-cov` 生成；阈值口径见 `docs/00-project-process.md` §4。
- 依赖审计与密钥扫描为 Should，可按需执行；不作为发布门禁，但高危漏洞仍需处置后才能发布。
- 安装包构建与安装验收步骤见 §5；干净 VM 验收记录是发布证据的一部分。

## 4. 发布阻塞项

> 2026-11-27 注：`0.1.0` 已按 `CR-08` 改为本机自用构建（见 §8）。下表门禁保持“未关闭”，不执行 §5 发布步骤，也不得据本文件宣称可发布。

| 阻塞项 | 来源 | 当前状态 | 关闭条件 |
|---|---|---|---|
| 真实登录过期/撤销、真实账号完整 Cookie/跨域复核、系统休眠/恢复、真实 403/410/412、权限/无音频/畸形 JSON/WBI 映射 | CR-02 条件 | 部分条件通过与局部补证，仍待 S6 独立复核 | 逐项在 S6 复测并留证据，不得口头豁免 |
| 私密/付费/地区限制的替代验证或范围决定 | CR-03（未提交候选） | 无样本，未决定 | 提交并批准 CR-03，或补真实样本完成验证 |
| 人工 B-13～B-15（收藏/歌单/重命名/队列） | CR-04 | 自动化通过；人工未执行 | 按 `docs/13-test-plan.md` 人工用例执行并记录 |
| CR-04 之后的 mock 全链路 E2E | CR-04 / S6 | 本机缺 `msedgedriver`，未复跑 | 复跑 `node scripts/mock-e2e.mjs` 连续 3 次通过 |
| 干净 Windows 10/11 VM 构建、安装、启动、卸载 | QG-11/QG-14 | 未执行 | 干净 VM 走查记录，构建+测试 ≤30 分钟 |
| 安装包冒烟 | 发布门禁 | NSIS/MSI 已生成；CR-04 候选包未重新冒烟 | 重新安装/启动/卸载冒烟通过 |
| 参考机性能验收 | NFR-05/QG-09 | 仅本机基线，未在参考机复测 | 参考机记录 p95，环境可追溯 |
| 安装包签名 | 本期范围 | 未签名 | 不阻塞 MVP，但发布说明必须明确 SmartScreen 提示与分发限制 |

存在任一未关闭项时，不得将 `CHANGELOG.md` 的 `[0.1.0]` 改为已发布，不得创建 `v0.1.0` tag。

## 5. 发布步骤（仅在第 4 节全部关闭后执行）

1. 合并所有发布相关 PR；确认 `scripts/local-check.mjs` 全量通过，保存汇总输出。
2. 核对版本一致性：根 `Cargo.toml` 的 `[workspace.package]`、`package.json`、`src-tauri/tauri.conf.json` 均为 `0.1.0`。
3. 将 `CHANGELOG.md` 的 `[Unreleased]` 内容移入 `[0.1.0] - <发布日>`；保留已知限制与升级注意事项。
4. 构建安装包并执行安装/启动/卸载冒烟，记录产物与 SHA-256。
5. 创建附注 tag `v0.1.0`，tag 内容引用 CHANGELOG 与本文件；按 §4 复核后分发。
6. 在发布说明中明确：未签名、仅 Windows、`CR-02`/CR-03/CR-04 的关闭证据链接。

## 6. 安装与升级注意

- 仅支持 Windows 10 21H2+ / Windows 11 x64，需要 WebView2 Runtime。
- 安装包未签名，Windows SmartScreen 可能提示；MVP 不含代码签名或公证。
- 使用过 S5/S6 开发版数据库的用户升级到 `0.1.0` 时，SQLite schema 由 v1 原地迁移到 v2，不丢失既有视频/曲目/设置；升级前建议备份 `%APPDATA%\com.chaptune.app`。
- 卸载不会删除用户数据库与凭据；凭据需在应用内清除或从 Windows 凭据管理器删除。

## 7. 已知限制

见 `CHANGELOG.md` 的 Known limitations 与 `docs/change-requests.md` 的未决 CR 候选；两者是发布限制的唯一来源，本文件不重复展开。

自用构建（CR-08）额外保留以下未验证项，未经用户在本机确认前不得视为通过：

- 账号态六接口（关注列表、UP 空间视频、收藏夹列表/内容、稍后再看、历史）只在 fixture/mock 层验证，未用真实 Cookie 对线上接口冒烟；WBI 签名是否被现网接受未知。
- 托盘菜单、双击恢复、置顶开关在真实窗口中的行为未手工点验；单实例提示仅在代码层实现。
- 封面缩略图 `@160w_100h_1c.webp` 已验证（2026-11-28）；早期裂图是 WebView2 Referer 触发 hdslb 403，已由页面 `no-referrer` 修复。

## 8. 自用构建（CR-08，2026-11-27）

- 定位：`0.1.0` 仅本人 Windows 本机自用，不对外分发；不执行 §5，不改 `CHANGELOG.md` 为已发布，不打 tag。
- 验收口径：`node scripts/local-check.mjs` 全量通过（lint、前端测试、覆盖率 ≥60%、构建、fmt、clippy `-D warnings`、`cargo test --workspace`），并保留本轮针对性证据。
- 本轮证据：
  - `docs/evidence/s6-cr04/no-media-scan-2026-11-27.json`（`ok=true`：`mediaFiles=[]`、`existingCacheDirs=[]`、无敏感串）；
  - 前端覆盖率 80.57%（语句/行），生产构建产物 `dist/assets/index-*.js` 271.90 kB / gzip 83.44 kB；
  - 变更范围与验证矩阵见 `docs/19-feed-desktop-implementation.md`。
- §4 门禁未关闭：真实 Cookie 冒烟、干净 VM、人工 B-13～B-15、mock E2E 复跑（缺 `msedgedriver`）仍为待办；自用构建不因此宣称“发布通过”。
