# 模块 J：供应链与构建配置 — 防御性代码审查报告

> 审查范围：依赖、配置、脚本；不审业务逻辑。只读审查，未修改任何源码。
> 采集时间：2026-11-30（Asia/Shanghai）。采集期间仓库处于主智能体变更中，基线漂移情况见 §5。

## 审查文件清单与实测行数

| 文件 | 实测行数 | 读取口径 |
|---|---|---|
| `Cargo.toml`（根 workspace） | 37 | 全读 |
| `crates/core/Cargo.toml` | 12 | 全读 |
| `crates/adapters/Cargo.toml` | 20 | 全读 |
| `crates/stream-proxy/Cargo.toml` | 19 | 全读 |
| `crates/storage/Cargo.toml` | 10 | 全读（采集时新增 `tracing` 依赖，见 §5） |
| `crates/auth-vault/Cargo.toml` | 9 | 全读 |
| `crates/app/Cargo.toml` | 16 | 全读 |
| `src-tauri/Cargo.toml` | 38 | 全读 |
| `Cargo.lock` | 5299 | 抽查 + 全量模式匹配，口径见 §5 |
| `package.json` | 42 | 全读 |
| `package-lock.json` | 5575 | 抽查 + 全量模式匹配，口径见 §5 |
| `src-tauri/tauri.conf.json` | 46 | 全读 |
| `src-tauri/capabilities/default.json` | 6 | 全读 |
| `src-tauri/build.rs` | 3 | 全读 |
| `.cargo/config.toml` | 11 | 全读 |
| `scripts/run-diagnostics.cmd` | 12 | 全读 |
| `scripts/show-diagnostics.cmd` | 3 | 全读 |
| `scripts/show-diagnostics.ps1` | 21 | 全读 |
| `scripts/local-check.mjs` | 57 | 全读 |
| `scripts/no-media-scan.ps1` | 95 | 全读 |
| `scripts/rust-osv-audit.mjs` | 108 | 全读 |
| `scripts/diagnostics-smoke.mjs` | 271 | 全读 |
| `scripts/performance-smoke.mjs` | 272 | 全读 |
| `scripts/mock-e2e.mjs` | 337 | 全读 |
| `start.bat` | 88 | 全读 |
| `.github/PULL_REQUEST_TEMPLATE.md` | 40 | 全读 |
| `.github/ISSUE_TEMPLATE/issue.md` | 39 | 全读 |
| `.gitignore` | 53 | 全读 |

行数以本次 `Get-Content` 实测为准；lock 文件的抽查口径见 §5。

### 0. 结论摘要

| S1 | S2 | S3 | S4 | 高置信 | 待确认 |
|---|---|---|---|---|---|
| 0 | 0 | 1 | 2 | 2 | 3 |

- 未发现硬编码真实凭据；范围内唯一硬编码值是测试用假哨兵 Cookie（见密钥检查）。
- Rust 侧无 git 源、无 `http://` registry、无空 checksum；npm 侧无 git/link 依赖，生产依赖 integrity 齐全。
- OSV 命令检出 4 个带 RUSTSEC 编号的包，但 advisory 摘要/严重性为空，影响面未核实，列入 §2 待确认，不在本节下结论。

#### 命令执行记录

| 命令 | 是否成功 | 输出要点 |
|---|---|---|
| `git status --porcelain`（基线快照） | 成功 | 基线：`M crates/stream-proxy/src/lib.rs`、`M crates/stream-proxy/src/tests.rs`、`?? docs/21-defensive-code-review-plan.md`、`?? docs/security/` |
| `cargo metadata --format-version 1 --locked` | 成功（EXIT=0） | `packages=501`；锁文件与清单同步，无 manifest/lock 不一致报错 |
| `npm audit --omit=dev --json` | 失败（EXIT=1） | 镜像 `registry.npmmirror.com` 返回 404：`/-/npm/v1/security/* not implemented yet`，审计端点未实现；未得到前端漏洞结论 |
| `node scripts/rust-osv-audit.mjs` | 成功（EXIT=0） | `platform=x86_64-pc-windows-msvc packages=338 vulnerable=4`：`chrono@0.4.45 RUSTSEC-2026-0543`、`cookie@0.18.2 RUSTSEC-2026-0594`、`libsqlite3-sys@0.30.1 RUSTSEC-2026-0459`、`url@2.5.8 RUSTSEC-2026-0592`；报告写入系统临时目录 `%TEMP%\chaptune-osv-rust.json` |
| `git status --porcelain`（跑完后快照） | 成功 | 相比基线新增 `M crates/adapters/src/bilibili/*`、`M src/components/QrLoginPanel.*`；判定为采集时仓库变更中，非本次命令写入；仓库内未产生新文件 |

### 1. 发现清单

| 编号 | 级别 | 类别 | 位置 | 问题 | 原文摘录（≤3 行，用 `<br>` 分行） | 触发条件 | 影响 | 建议修复 | 置信度 |
|---|---|---|---|---|---|---|---|---|---|
| J-01 | S3 | 纵深防御 / 构建配置 | `src-tauri/tauri.conf.json:26` | 生产用 CSP 的 `connect-src` 残留开发期 Vite HMR 源（`localhost:1420` 与两个 `ws://` 1420 端口）。本文件只有一份静态 CSP，未见 dev/prod 分离配置，这些源会随生产包进入打包产物。 | `connect-src ipc: http://ipc.localhost http://127.0.0.1:* http://localhost:1420 ws://localhost:1420 ws://127.0.0.1:1420;` | 页面已被注入可执行脚本（前提缺陷）后，可借这些放行项向本机 1420 端口建立 HTTP/WebSocket 连接；单独存在时无 Vite dev server 监听，不可直接利用。 | 放宽了生产环境对 loopback 1420 开发端口的连接限制，属纵深防御缺口；与生产应收紧的 CSP 意图不一致。 | 构建产物所用 CSP 中移除 `http://localhost:1420`、`ws://localhost:1420`、`ws://127.0.0.1:1420`；若需 dev/prod 分离，按 Tauri v2 配置机制拆分 CSP。 | 中 |
| J-02 | S4 | 冗余依赖 | `crates/core/Cargo.toml:8`、`crates/core/Cargo.toml:11` | `chaptune-core` 声明了 `async-trait` 与 `thiserror`，但 core 源码全目录 grep 零引用；错误类型 `AppError` 手动实现 `std::error::Error`，trait 均为同步普通 trait。 | `async-trait.workspace = true`<br>`thiserror.workspace = true`<br>`impl std::fmt::Display for AppError { … }`（`error.rs:101`） | 不触发运行时问题；仅增加不必要的编译依赖与编译面。 | 无关依赖进入 core 的依赖树，供应链跟踪面略微扩大。 | 确认无跨 crate 重导出需求后，从 core 清单移除这两项声明。 | 高 |
| J-03 | S4 | 供应链信任点 | `.cargo/config.toml:1-5`；`package-lock.json:38` 等 399 条 | Cargo 侧用第三方镜像 `rsproxy.cn` 整体替换 `crates-io`；npm 侧 399 条 `resolved` 全部指向第三方镜像 `registry.npmmirror.com`。两者均为供应链信任点；现有完整性保护为锁文件内 checksum/integrity 校验，未配置注册表签名或额外完整性策略。 | `[source.crates-io]`<br>`replace-with = "rsproxy-sparse"`<br>`registry = "sparse+https://rsproxy.cn/index/"` | 镜像节点被污染或中间人替换包体时，默认仅依赖锁文件校验和拦截；锁文件缺失或被一并篡改时无第二层完整性保护。 | 供应链信任集中在第三方镜像；当前锁文件 checksum/integrity 齐全（见 §3 核验记录），未发现被篡改迹象。 | 保持锁文件入库与 checksum 校验；如团队对镜像信任有顾虑，可在发布构建前用官方 registry 复校一次 checksum。 | 高 |

### 2. 待确认

| 编号 | 位置 | 疑问 | 验证方法 |
|---|---|---|---|
| J-待-01 | `Cargo.lock`（OSV 输出） | 4 个包命中 RUSTSEC 编号，但 OSV 响应中 `summary`、`aliases`、`severity` 均为空，无法从命令输出判断影响面与受触达路径：`chrono 0.4.45 RUSTSEC-2026-0543`（传递，`serde_with` 依赖链）；`cookie 0.18.2 RUSTSEC-2026-0594`（传递，`tauri` / `tauri-runtime` / `wry`）；`libsqlite3-sys 0.30.1 RUSTSEC-2026-0459`（`rusqlite` bundled 直接链）；`url 2.5.8 RUSTSEC-2026-0592`（workspace 直接依赖）。 | 逐条打开 `https://osv.dev/vulnerability/<RUSTSEC-ID>` 查阅 affected versions、patch 版本与触发条件；本模块禁止凭记忆断言 CVE 影响，故未在 §1 定级。 |
| J-待-02 | `src-tauri/Cargo.toml:29` | mock-e2e feature 启用的可选 `http` 依赖，在 `mock_e2e.rs` 中未见直接 `http::` 路径引用（类型经 `axum::http` 重导出使用）；是否为未使用声明，需编译期未使用依赖告警确认。 | 在允许跑构建的环境执行 `cargo build -p chaptune --features mock-e2e`，观察是否有未使用 crate 告警；未跑构建（硬约束），本次不下结论。 |
| J-待-03 | `src-tauri/tauri.conf.json:26` | Tauri v2 是否在生产打包时自动剥离 dev 专属 CSP 条目，本次未读框架代码/文档核实；J-01 依据的是“本文件只有一份静态 CSP”这一现状。 | 检查打包产物实际生效的 CSP（WebView 内读取 `document.execCommand` 或调试日志），确认 dev HMR 源是否进入生产视图。 |

### 3. 冗余与死代码

| 位置 | 类型（未使用导出 / 死分支 / 重复实现 / 冗余依赖） | 依据 |
|---|---|---|
| `crates/core/Cargo.toml:8` | 冗余依赖（`async-trait`） | 全 core 目录 grep `async_trait` 零命中；`traits.rs:28-83` 四个 trait 均为同步普通 trait，无 `#[async_trait]`。 |
| `crates/core/Cargo.toml:11` | 冗余依赖（`thiserror`） | 全 core 目录 grep `thiserror` 零命中；`error.rs:107` 为 `impl std::error::Error for AppError {}` 手动实现，无 `#[derive(thiserror::Error)]`。 |
| 前端 `package.json` devDependencies | 未发现冗余 | 逐项 grep 核验：`@eslint/js`/`globals`/`typescript-eslint` 见于 `eslint.config.js:1-3`；`@testing-library/react`/`user-event`/`jest-dom` 见于各 `*.test.tsx` 与 `src/test/setup.ts:1`；`@vitejs/plugin-react` 见于 `vite.config.ts:2`；`jsdom` 见于 `vite.config.ts:13`；`@vitest/coverage-v8` 对应 `vite.config.ts:18` provider v8；`vite`/`vitest`/`eslint`/`typescript` 对应脚本与工具链；`@types/*` 为类型包；`@tauri-apps/cli` 为 CLI 工具不经 import。 |
| 其余 Cargo 声明 | 未发现冗余 | 按 crate 逐一 grep `use` / 宏引用：`adapters`（async-trait、core、futures-util、http、reqwest、serde、serde_json、tokio、tracing、url；dev axum）、`stream-proxy`（async-stream、axum、bytes、futures-util、http、reqwest、thiserror、tokio、tokio-util、tracing、url、uuid）、`storage`（core、rusqlite、tracing）、`auth-vault`（core、keyring）、`app`（adapters、core、stream-proxy、tokio、tracing；dev async-trait、storage）、`src-tauri`（regex、serde、serde_json、sysinfo、tauri、tokio、tracing、tracing-subscriber，mock-e2e 可选集见 J-待-02）均有引用。 |

### 4. 与威胁模型的偏差

| 威胁模型条目（引 docs/09 §1.1 原句） | 实现现状 | 判定 |
|---|---|---|
| capabilities 只保留 `core:default` | `capabilities/default.json:5` `"permissions": ["core:default"]`，无其他权限条目。 | 一致 |
| 不启用 `unsafe-eval`；不加载远程脚本与字体 | CSP `script-src 'self'`，无 `'unsafe-eval'`、无远程 script/font 源；`style-src 'self' 'unsafe-inline'` 仅放行内联样式，非脚本执行能力。 | 一致 |
| 前端不能传目标 URL，只拿后端注册的 token | 本模块未发现配置层放开前端直连远程媒体源；`media-src 'self' http://127.0.0.1:*`、`connect-src http://127.0.0.1:*` 仅指向 loopback，符合流代理只绑 loopback 的设计。 | 一致 |
| 生产环境应收紧的连接面 | 生产 CSP 残留 `localhost:1420` / `ws://127.0.0.1:1420` 等开发期 HMR 源（J-01）。 | 偏差（S3） |

### 4b. 必答问题答复

**Q1. feature 最小化**

- `tauri` 仅开 `tray-icon`：`src-tauri/Cargo.toml:34` `tauri = { version = "2", features = ["tray-icon"] }`，无其他 feature。
- `reqwest`：根 `Cargo.toml:26` `default-features = false`，features 仅 `["json", "stream", "rustls-tls"]`；`Cargo.lock` 全量 grep 无 `native-tls` / `openssl-sys` / `openssl`，在位的是 `rustls`、`hyper-rustls`、`webpki-roots`、`ring`，未走系统 OpenSSL。
- `rusqlite` bundled 锚点：`rusqlite 0.32.1`（`Cargo.lock:3018-3019`），`libsqlite3-sys 0.30.1`（`Cargo.lock:2044-2045`），SQLite 源码随 crate 编译；该版本已被 OSV 报 RUSTSEC-2026-0459，详见 J-待-01。
- 其他 feature：`tokio` 为 `rt-multi-thread/macros/net/time/sync`；`tracing-subscriber` 为 `env-filter/fmt`；`keyring` 为 `windows-native`；`uuid` workspace 声明 `v5`，core 与 stream-proxy 本地覆盖 `v4`（`ids.rs` 同时使用 `new_v4`/`new_v5`，features 为并集）。未发现明显用不到的 feature。

**Q2. 依赖可信度**

- Cargo：`Cargo.lock` 内全量 `source =` 均为 `registry+https://github.com/rust-lang/crates.io-index`；grep `git+`、`registry+http://`、`sparse+http://`、空 `checksum` 均为 0 命中。
- npm：`package-lock.json` 399 条 `resolved` 全部 `https://registry.npmmirror.com`；无 `git:`、`from:`、`link: true`；4 个生产依赖（`@tauri-apps/api 2.12.4`、`qrcode 1.5.4`、`react 19.3.1`、`react-dom 19.3.1`）integrity 齐全，无空 integrity。
- 版本与声明兼容：`tauri 2.12.5`、`reqwest 0.12.28`、`rusqlite 0.32.1`、`keyring 3.6.3`、`sysinfo 0.33.1`、`regex 1.13.1`、`async-stream 0.3.6`、`uuid 1.29.0`；`react/react-dom 19.3.1` 满足 `^19.1.0`。
- 双版本说明：`reqwest` 同时存在 `0.12.28`（直接依赖，`Cargo.lock:2929`）与 `0.13.5`（传递，`Cargo.lock:2971`，被 `tauri` 块 `:3718` 引用）；属框架传递副本，非清单声明不符。

**Q3. 镜像源**

- 替换范围：`.cargo/config.toml:1-2` `[source.crates-io] replace-with = "rsproxy-sparse"`，整体替换 crates-io；`:4-5` 指向 `sparse+https://rsproxy.cn/index/`；`:7-8` 另注册 `[registries.rsproxy]`。
- 完整性保护：锁文件保留 sha256 `checksum`（抽样核对存在），Cargo 默认按锁文件校验；配置中无 vendor 目录、无指纹/校验放宽、未配置注册表签名白名单。
- 该 `.cargo/` 目录被 `.gitignore:45` 忽略，`git ls-files .cargo` 为空——镜像配置仅本地生效，未进版本库。
- npm 侧无 `.npmrc` 文件；镜像来源固化在 `package-lock.json` 的 `resolved` 字段。

**Q4. 构建脚本**

`src-tauri/build.rs:1-3` 仅 `tauri_build::build()`；不执行外部命令、不读环境变量、不写文件。

**Q5. 批处理与脚本注入面**

- `start.bat`：`set "EXE=target\debug\chaptune.exe"` 赋值带引号；`if exist "%EXE%"`、`start "" "%EXE%"` 均加引号；`%~1` 仅参与 `if /I` 字符串比较，未拼入命令行；未见未加引号的变量展开。
- `run-diagnostics.cmd:3,10`：`%APP%` 引号包裹，`start "" "%APP%" --diagnostics`。
- `show-diagnostics.cmd:2`：`-File "%~dp0show-diagnostics.ps1"` 引号包裹。
- `*.mjs`：`execFileSync` 均为数组 argv（`powershell.exe` + 固定 `-Command` 字符串），外部输入未拼接进 shell；`local-check.mjs:38` `spawnSync(step.command, { shell: true })` 的命令来自内置 `STEPS` 常量，无外部输入；`CHAPTUNE_APP`/`TAURI_DRIVER_URL`/`CHAPTUNE_BV`/`PERF_OUT`/`MOCK_E2E_OUT` 等环境变量作为程序参数或 fetch URL 使用，不经 shell 求值。
- `no-media-scan.ps1`：遍历 `$env:TEMP`、`%APPDATA%\com.chaptune.app`、`%LOCALAPPDATA%\com.chaptune.app`，仅取 `FullName/Length/LastWriteTime` 元数据，不修改、不删除仓库文件；结果写 `$env:TEMP\chaptune-no-media-scan.json`。
- 写仓库内目录的脚本：`mock-e2e.mjs:26-27` 默认输出到 `docs/evidence/s6-mock-e2e`（可由 `MOCK_E2E_OUT` 覆盖），属脚本既定行为；本次审查未执行该脚本。

**Q6. 不再需要的开发依赖**

- 前端：见 §3 核验记录，17 个 devDependencies 均有配置/测试/工具链引用，未发现已不再 import 的包。
- Rust：仅 core 的 `async-trait`、`thiserror` 未使用（J-02）；其余声明 crate 均有引用。

**Q7. CSP 与构建模式**

- CSP 开发期源残留：见 J-01。
- `beforeBuildCommand`：`tauri.conf.json:9` 为 `npm run build`（前端 `tsc -b && vite build`，`package.json:8`），未携带 `mock-e2e` feature；`mock-e2e` 是 Cargo feature，仅手动 `cargo build -p chaptune --features mock-e2e` 启用（`mock-e2e.mjs:8` 注释）；`tauri.conf.json` 无 `features` 字段，`package.json` 的 `tauri` 脚本无 feature 参数。
- CI：`.github/` 下仅有 `PULL_REQUEST_TEMPLATE.md` 与 `ISSUE_TEMPLATE/issue.md`，无任何 workflow；“CI 是否带 mock-e2e feature”不成立——无 CI。

**Q8. 忽略规则**

- 已覆盖：`*.sqlite3`、`*.sqlite3-wal`、`*.sqlite3-shm`、`*.log`、`logs/`、`.env`、`.env.*`（`!.env.example` 例外）、`*.pem`、`*.key`、`*.pfx`、`.cargo/`、`target/`、`node_modules/`、`dist/`、`coverage/`、`EBWebView/`。
- 缺口观察：未见 `*.db` / `*.sqlite` 规则（当前存储仅使用 `.sqlite3` 扩展名，暂不构成实际泄漏面）；`docs/evidence/` 为有意提交的验收证据目录（含截图、summary.json、实测记录），未被忽略，是否纳入忽略由产品决策，本模块不判缺陷。

**密钥检查**

- 检索范围：`scripts/`、`start.bat`、`.github/`、`.cargo/`，关键词 `token|secret|password|api-key|SESSDATA|bili_jct|Authorization|access-key|private-key`。
- 唯一硬编码值：`scripts/diagnostics-smoke.mjs:26` `const FAKE_COOKIE = "SESSDATA=diagnostic-sentinel-20261026";`。脚本头注释（`:12-17`）明确为固定假哨兵，不使用真实账号 Cookie；该文件已进入 git 历史（提交 `1a01a5a`，`git log --oneline -- scripts/diagnostics-smoke.mjs`），但值为测试占位符，非真实凭据。
- 其余命中均为脱敏检测关键词本身：`no-media-scan.ps1:56-65` 正则/关键词表、`mock-e2e.mjs:283-288` 泄漏断言、`diagnostics-smoke.mjs:242-246` 泄漏断言、`show-diagnostics.ps1:21` 提示文案、`.github` 模板自查勾选项；无真实 AK/SK/密码/Token。
- `.cargo/config.toml`、`start.bat` 零命中。

### 5. 本次未覆盖

- **`Cargo.lock`（5299 行）**：未逐行全读。口径：全量 grep `source =`、`git+`、`registry+http://`、`sparse+http://`、空 `checksum`（均 0 异常）；定向读取/定位直接依赖与关键传递依赖块：文件头 `1-8`、`chaptune-*` `498-527`、`chrono 535`、`cookie 557`、`keyring 1968`、`libsqlite3-sys 2044`、`regex 2900`、`reqwest 2929/2970`、`ring 3004`、`rusqlite 3018`、`rustls 3047`、`sysinfo 3605`、`tauri 3689`、`tauri-runtime 3804`、`url 4350`、`wry 5122`、尾部 `4788-4797`；其余传递依赖的包名/版本未逐一核对。
- **`package-lock.json`（5575 行）**：未逐行全读。口径：读取 `1-45` 行；全量 grep `resolved` host（399 条全部 `registry.npmmirror.com`）、`git:`/`from:`/`link:`/空 `integrity`（0 命中）；定向核对 4 个生产依赖块的版本与 integrity；devDependencies 的传递依赖树未逐一核对。
- **未读文件**：`spikes/` 下 4 个探测 crate（`tauri-audio-probe`、`proxy-limits`、`vault-probe`、`auth-probe`）的 `Cargo.toml` 与各自 `.cargo/config.toml`——它们不在根 workspace `members` 内，不进入发布构建；`src-tauri/gen/schemas/*.json` 为生成产物，未审。
- **未验证假设**：
  - 假设 Tauri v2 单份 `tauri.conf.json` 的 CSP 同时作用于 dev 与 prod（J-待-03）；未读框架代码确认。
  - 假设 core 的 `async-trait`/`thiserror` 未被下游经重导出方式间接需要；未跑 `cargo build` 观察未使用依赖告警。
- **未跑的命令及原因**：
  - 未跑 `cargo build/test/clippy/fmt`、`npm run build/test/lint`（只读硬约束）。
  - `npm audit --omit=dev --json` 已尝试但失败：镜像端点 404 未实现，前端依赖漏洞面未覆盖。
  - 未联网逐条打开 RUSTSEC advisory 详情（仅使用允许命令输出的编号，影响面留待 J-待-01）。
- **采集时仓库处于变更中**：基线 `git status` 仅显示 `stream-proxy` 两个文件改动；命令跑完后快照新增 `crates/adapters/src/bilibili/api.rs`、`api/tests.rs`、`auth.rs`、`feed.rs`、`url.rs` 与 `src/components/QrLoginPanel.tsx`、`QrLoginPanel.test.tsx` 改动；最终快照又出现 `M Cargo.lock`、`M crates/storage/Cargo.toml`、`M crates/storage/src/sqlite.rs`、`M crates/adapters/src/bilibili/report.rs`、`M docs/07-data-model.md`、`M docs/09-nonfunctional-design.md`、`M src/components/AuthPanel.tsx`。`crates/storage/Cargo.toml` 在首轮读取后新增 `tracing.workspace = true`（现 `:10`，`sqlite.rs:888` 已使用 `tracing::warn!`）。以上按基线变动记录，未判为“依赖与声明不符”缺陷；`cargo metadata --locked` 在采集当时退出码 0、锁与清单同步，`Cargo.lock` 的后续改动未重新核验。本次审查未对 `crates/stream-proxy`、`crates/adapters`、`crates/storage` 的实现代码做逻辑审查；`src-tauri/src/main.rs` 的完整性检查部分按边界排除未读。
- **其他未覆盖**：`docs/evidence/` 内 JSON/截图是否含敏感信息属日志/隐私模块范围，本模块未核查；未做任何 git 写操作。
- 基线说明：本报告按审查当时的工作区状态采集行号与内容。此后主智能体已修复 B-01/B-03/B-04/C-01/A-02/D-01，并调整了 docs/07、docs/09 的口径，crates/stream-proxy / crates/adapters / crates/storage 及相关文档的行号可能与当前工作区不一致；本报告不对齐重编，也不据此改判任何条目。

### 收尾自检

- [x] 每条 S1/S2 都有 `路径:行号` 和原样摘录（本报告无 S1/S2）
- [x] 没有一条是纯风格问题
- [x] 没有把设计意图白名单里的行为当漏洞
- [x] 第 5 节不为空
- [x] 所有行号都来自实际 Read 到的内容，没有估算
- [x] CVE/RUSTSEC 编号仅来自 `node scripts/rust-osv-audit.mjs` 输出，影响面未凭记忆断言
