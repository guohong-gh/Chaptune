# 模块 J：供应链与构建配置

> 先完整阅读并遵守 `docs/security/prompts/00-protocol.md`。

## 与你其他模块不同的规则

本模块不审业务逻辑，只审**依赖、配置、脚本**。而且：

- **禁止凭记忆断言 CVE 编号**。你不掌握 2026 年的漏洞库。凡是涉及具体 CVE 的结论，只能来自下面允许的命令输出，否则一律进"待确认"。
- 允许执行的只读命令（零安装，不改仓库）：
  - `node scripts/rust-osv-audit.mjs`（仓库自带，走 OSV 查 Cargo.lock）
  - `npm audit --omit=dev --json`（若有网络）
  - `cargo metadata --format-version 1 --locked`（只读）
- 上述命令失败（无网络/无 node）就跳过，并在第 5 节写明"未执行，原因 X"。

## 审查范围

- 全部 `Cargo.toml`（根 + 6 个 crate + `src-tauri`）、`Cargo.lock`
- `package.json`、`package-lock.json`
- `src-tauri/tauri.conf.json`、`src-tauri/capabilities/default.json`、`src-tauri/build.rs`
- `.cargo/config.toml`
- `scripts/*.mjs`、`scripts/*.ps1`、`scripts/*.cmd`
- `start.bat`、`.github/**`
- `.gitignore`

## 必须回答的问题

1. **feature 最小化**：`tauri` 是否只开了 `tray-icon`？`reqwest` 是否 `default-features = false` + `rustls-tls`（不用系统 OpenSSL）？`rusqlite` 的 `bundled` 意味着 SQLite 源码随 crate 编译——记下 `Cargo.lock` 里的实际版本，作为后续 CVE 跟踪锚点。有没有 crate 开了用不到的 feature？
2. **依赖可信度**：`Cargo.lock` / `package-lock.json` 里是否有来自 git 源的依赖、来自 `http://`（非 https）registry 的包、或版本号与 `Cargo.toml` 声明严重不符的？逐个列出。
3. **镜像源**：`.cargo/config.toml` 用 `rsproxy.cn` 替换了 `crates-io`。这是第三方镜像 = 供应链信任点。记录：替换范围、是否覆盖了 source 校验、有无 `[source]` 完整性保护。
4. **构建脚本**：`build.rs` 做了什么？是否执行外部命令、读环境变量、写文件？
5. **批处理与脚本注入面**：`start.bat` 是否有未加引号的变量展开（路径含空格或 `&` 会怎样）？`scripts/*.mjs` 里的 `execSync` / `spawn` 是否拼接了外部输入？`no-media-scan.ps1` 是否会遍历/修改仓库文件？
6. **不再需要的开发依赖**：`package.json` 的 devDependencies 里是否有当前源码已不再 import 的（用 Grep 验证每个包名的实际引用）？`Cargo.toml` 里是否有声明但代码未使用的 crate（用 Grep 验证 `use chaptune_*` / `::` 引用）？
7. **CSP 与构建模式**：`tauri.conf.json` 的 CSP 是否把开发期源（`localhost:1420`、`ws://`）带进了生产；`beforeBuildCommand` 是否会在构建时带上 `mock-e2e` feature。
8. **忽略规则**：`.gitignore` 是否覆盖了 `*.sqlite3`、`*.log`、`.env*`、`*.pem`、`*.key`？有没有明显该忽略但没忽略的（例如扫描报告目录、本地凭据文件）。

## 密钥检查（本模块兼做）

在 `scripts/`、`start.bat`、`.github/`、`.cargo/` 中检索硬编码的 token / cookie / secret / password / AK / SK。命中就记 S1 或 S2，并注明"是否已进 git 历史"（用 `git log --oneline -- <file>` 判断）。

## 报告

写入 `docs/security/review-J-supply-chain.md`。第 0 节摘要后追加一张"命令执行记录"表：命令 / 是否成功 / 输出要点。
