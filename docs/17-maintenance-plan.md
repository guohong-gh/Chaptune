# Chaptune（聆章）— S7 维护计划

- 文档版本：v0.1
- 日期：2026-11-04
- 阶段：S7
- 状态：**生效；`0.1.0` 发布受 `docs/16-s7-release-notes.md` §4 阻塞项约束**
- 关联：`docs/00-project-process.md`、`docs/change-requests.md`、`docs/02-traceability.md`、`CONTRIBUTING.md`、`CHANGELOG.md`
- 说明：本文件定义发布后的版本、依赖、缺陷与文档维护方式；不重复 `CONTRIBUTING.md` 的贡献流程与 `README.md` 的环境说明。

## 1. 责任与范围

- 发布负责人 REL 负责版本号、CHANGELOG、发布物、发布说明与维护节奏；QA 负责回归证据；PO 负责许可证、账号与范围决策。
- 维护范围：Windows MVP（Windows 10 21H2+ / Windows 11 x64、WebView2、Tauri 2）。
- 不维护范围：macOS/Linux 安装包、代码签名/公证、下载/导出/离线缓存能力。

## 2. 版本与发布维护

- 版本唯一来源：根 `Cargo.toml` 的 `[workspace.package]`；同步到 `package.json` 与 `src-tauri/tauri.conf.json`。
- 采用 SemVer 2.0.0；`1.0.0` 之前破坏性变更与功能变更升 MINOR，修复升 PATCH。
- 分支与合并沿用 `docs/00-project-process.md` §3.1；发布候选使用 `release/vX.Y.Z` 分支。
- 每次发布前执行 `node scripts/local-check.mjs` 全量校验并保存输出；本仓库不接入自动 CI，不用“CI 绿”作为发布依据。
- `CHANGELOG.md` 按 Keep a Changelog 维护；发布时将 `[Unreleased]` 移入带日期的版本段，禁止伪造发布日期。
- 发布门禁与阻塞项以 `docs/16-s7-release-notes.md` §4 为准；新增或豁免条件必须走 `docs/change-requests.md`。

## 3. 依赖与安全维护

- 每次依赖升级后运行全量校验；涉及播放链路、代理、存储或凭据的升级需补充回归测试。
- 建议每月执行一次依赖与漏洞检查（Should）：
  - Rust：`node scripts/rust-osv-audit.mjs`；必要时 `node scripts/rust-osv-audit.mjs --all-targets`。
  - 前端：`npm audit`。
  - 密钥扫描：发布候选前人工执行；仓库与构建日志不得出现 Cookie、SESSDATA、签名 URL。
- 高危/严重漏洞在发布前必须修复或有 PO 批准的书面豁免；豁免记录写入 `docs/change-requests.md`。
- 依赖许可证保持 OSI 兼容；新增依赖需在 PR 说明用途与许可证。

## 4. 缺陷与问题处理

- 缺陷通过仓库 issue 登记，附复现步骤、环境、日志（脱敏后）与关联 FR/NFR/AC。
- 分级：阻塞/严重（崩溃、白屏、凭据泄漏、音频落盘、无法播放）优先修复并阻止发布；一般缺陷进入下一补丁版本；体验优化按优先级排期。
- 安全类问题不在公开 issue 中贴敏感细节；修复与披露顺序由 PO 决定。
- 同一根因的重复问题合并处理；修复需附回归测试，并更新 `CHANGELOG.md`。

## 5. 兼容性与外部接口维护

- Bilibili 接口、WBI 风控、DASH 音频结构或 CDN 行为变化时，优先在 `crates/adapters` 内修复，不把平台细节扩散到 UI/存储/代理。
- 变更后用 mock 全链路 E2E 与真实网络冒烟复核；真实账号相关条件仍按 CR-02 的证据要求执行。
- 固定使用 HTTP/1.1 媒体代理的决策如需调整，须先复测 seek 与流稳定性，并记录原因。
- 平台相关实现保持在 `auth-vault`/Tauri 壳的 `cfg` 边界内；`core`/`storage` 公共接口不得引入 Windows 类型。

## 6. 文档与追踪维护

- 行为变更必须同步更新 `CHANGELOG.md`、`docs/02-traceability.md` 与相关设计/测试文档。
- 需求、验收标准、架构或安全实现方式变更必须新增 CR 记录，未批准不得实施。
- 每季度复核一次本维护计划与 `docs/16-s7-release-notes.md` 的阻塞项状态；`0.1.0` 发布后补充实际发布日与产物校验值。
