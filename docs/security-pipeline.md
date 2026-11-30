# 安全扫描流水线

四条门禁共用一套脚本，入口只有一个：

```powershell
node scripts/security/scan.mjs --stage=commit    # pre-commit
node scripts/security/scan.mjs --stage=push      # pre-push / CI
node scripts/security/scan.mjs --stage=nightly   # 全量（手动或计划任务）
node scripts/security/scan.mjs --stage=release   # 发布前
node scripts/security/scan.mjs --stage=selftest  # 规则自检
```

`--strict` 让工具缺失直接失败；`--skip=codeql,clippy` 跳过指定步骤；`--base=<sha>` 指定增量基线（CI 用）。

## 分层

| 层 | 触发 | 内容 | 实测耗时 |
|---|---|---|---|
| L0 | pre-commit | 暂存区文件名/大小检查、config-guard、gitleaks staged | ≈1s |
| L1 | pre-push | gitleaks 提交范围、Semgrep 增量（变更文件清单）、依赖 diff、tsc、eslint | ≈25s |
| L2 | 夜间计划任务 | gitleaks 全历史、Semgrep 全量、依赖全量 + OSV、CodeQL、cargo-deny、clippy、SBOM | 视工具安装情况 5–30min |
| L3 | 发布 | 聚合 `state.json`，套例外清单，按严重度判定 | <1s |

为什么 L0 不跑 Semgrep：单次 Semgrep 启动 1–2s，插件化后每次提交都要等；把增量留到 push 是刻意取舍。

### 增量扫描怎么选文件

不用 Semgrep 的 `--baseline-commit`，而是自己算清单：

```text
git diff --name-only --diff-filter=ACMR <merge-base(origin/main, HEAD)>
+ git ls-files --others --exclude-standard
```

原因：`--baseline-commit` 看不到未跟踪的新文件。实测过一次 `src/__security_probe.tsx` 里的 `dangerouslySetInnerHTML` 在 push 阶段漏报，换成文件清单后才拦住。清单会过滤 `.trae/`、`spikes/`、`scripts/security/samples/`、`target/`，只保留 ts/tsx/js/jsx/mjs/cjs/rs/json；超过 150 个文件时回退全量，避免 Windows 命令行过长。

## 安装

必需：

```powershell
# gitleaks >= 8.19（本仓库用 [[allowlists]] 新语法）
# 下载 windows_x64 压缩包，解压到 .security/bin/
# 或 winget install gitleaks

# semgrep（项目内 venv，不污染全局）
python -m venv .security/venv
.\.security\venv\Scripts\python.exe -m pip install semgrep
```

可选（缺失即跳过，不阻塞）：

| 工具 | 用途 | 安装 |
|---|---|---|
| CodeQL CLI | JS/TS 全量数据流 | 解压到 `.security/bin/codeql/`（约 1GB） |
| cargo-deny | Rust 供应链 | `cargo install cargo-deny --locked` |
| osv-scanner | 依赖交叉校验 | 解压到 `.security/bin/` |
| syft | CycloneDX SBOM | 解压到 `.security/bin/` |

Hook 安装（改的是本地 git 配置，不入库）：

```powershell
node scripts/install-hooks.mjs             # core.hooksPath=.githooks
node scripts/install-hooks.mjs --baseline  # 额外生成 gitleaks 历史基线
```

`.githooks` 能被 Git for Windows 直接执行；如果以后在 Linux/macOS 克隆，需要 `git update-index --chmod=+x .githooks/pre-commit .githooks/pre-push`。

## 报告与状态

- 每次运行：`security/reports/<时间戳>-<阶段>/`（`findings.json`、`summary.md`、`raw/`），已 gitignore。
- 历史：`security/reports/findings.jsonl`、`runs.jsonl`。
- 聚合：`.security/state.json`，保存每个工具最近一次真实结果，release gate 只读它。commit 阶段不写 state（只扫了暂存区，不能覆盖全量结论）。
- 指标：`node scripts/security/report.mjs --days=30`，输出 `security/reports/report-<日期>.md`。

## 规则与门禁

自建规则在 `.semgrep.yml`：

| 规则 | 严重度 | 说明 |
|---|---|---|
| `chaptune.ts-dangerous-html` | ERROR | dangerouslySetInnerHTML / innerHTML / eval / new Function |
| `chaptune.ts-dynamic-invoke` | ERROR | `invoke(\`...${x}\`)` 或拼接命令名 |
| `chaptune.rust-process-spawn` | WARNING | 非字面量程序名的进程启动 |
| `chaptune.rust-path-from-format` | WARNING | `format!` 拼路径 |
| `chaptune.rust-secret-logging` | ERROR | 日志宏里出现 cookie/token/secret |
| `chaptune.tauri-csp-unsafe` | WARNING | CSP 的 script-src 允许 unsafe-inline/通配、或 unsafe-eval |

registry 规则集：`p/typescript`、`p/react`、`p/owasp-top-ten`（首次需联网拉取，失败自动降级为仅本地规则并在报告里注明）。

release 阈值：CodeQL `security-severity ≥ 7.0`、Semgrep ERROR、依赖 Critical/High **且有修复版本**、任意 secret 命中。secret 不设例外。

## 例外流程

`.security/exceptions.yaml`：

```yaml
exceptions:
  - id: chaptune.ts-dynamic-invoke
    reason: 命令名来自常量表，规则误报
    owner: 黄国泓
    expires: 2026-12-31
    scope: src/features/**
```

- `id` 可以是规则 id、CVE/GHSA（匹配 findings 的 aliases），或 `*`。
- `expires` 到期后自动重新阻塞；`scope` 是文件 glob。
- 缺字段或日期格式错误的条目会被拒绝并计入 gate 错误（直接阻塞），避免"写了就算豁免"。

## GitHub Actions（远端 CI）

`.github/workflows/security.yml`，触发条件：

- push 到 `main`
- `pull_request`
- 手动 `workflow_dispatch`（`stage` 选 `push` 增量 / `nightly` 全量）

跑的内容：gitleaks（下载 8.30.1）、Semgrep（venv 装 1.187.0，只扫变更文件）、依赖 OSV、tsc、eslint、config-guard。**不跑 CodeQL**（按约定留本地手动）、不跑 clippy（需要 GTK 等系统依赖）、不跑 syft。

增量基线由 workflow 传入：PR 用 `github.event.pull_request.base.sha`，push 用 `github.event.before`；脚本据此 `git diff` 并加上未跟踪文件。`fetch-depth: 0` 是必需的，浅克隆拿不到 base commit。

报告作为 artifact `security-report` 保留 7 天。私有仓库消耗 Actions 分钟数，公开仓库免费。

要让门禁真正挡住合并，还需要在 GitHub 仓库 Settings → Branches 把 `security scan` 设为 required status check；只建 workflow 不设保护，红灯也能 merge。

## CodeQL（手动，VS Code）

不进 CI、不定时。装 GitHub 官方扩展 `github.vscode-codeql`，命令面板：

1. `CodeQL: Download CodeQL CLI`（或指定已有 CLI）
2. `CodeQL: Create Database from Folder` → 仓库根目录，语言 `javascript-typescript`
3. 在 CodeQL 视图选 `codeql/javascript-queries` 的 `security-extended` 运行

限制：Rust 不支持；私有/商用仓库需 GHAS 授权；结果只存在本地 UI，不写进 `state.json` / 报告，release gate 也不依赖它。

## 夜间任务（可选，Windows 计划任务）

```powershell
# 示例：每天 03:30，路径按实际仓库位置改
schtasks /Create /TN "Chaptune Security Nightly" /SC DAILY /ST 03:30 ^
  /TR "cmd /c cd /d F:\vibeCoding\Chaptune && node scripts/security/scan.mjs --stage=nightly >> security\reports\nightly.log 2>&1" /F
```

只跑只读扫描，不触发 Tauri 构建，避免 MSVC 环境问题。

## 指标定义

| 指标 | 口径 |
|---|---|
| 阻塞次数 | `runs.jsonl` 中 verdict=blocked 的运行数 |
| 误报率 | triage 中 false-positive / 已 triage |
| 夜间成功率 | nightly 且 verdict=ok / nightly 总数 |
| 积压 | 去重 fingerprint 中未被 triage 为误报的数量 |
| 规则命中率 | 每条规则：有效 / (有效 + 误报)，需要人工 triage |
| MTTR | triage 时间 − 首次出现时间 |
| 绕过 | 仅能统计生效例外数；`--no-verify` 仓库侧不可见，靠夜间全量兜底 |

## 已知限制

1. **Rust 是半盲区**：CodeQL 不支持 Rust；Semgrep OSS 的 Rust 只有模式级匹配，跨函数污点基本没有。`#[tauri::command]` + `pattern-inside` 在 OSS 引擎不生效，命令注入面靠 `rust-process-spawn` 人工 review + clippy + OSV 兜底。
2. **Semgrep 解析 TSX 泛型会部分失败**：`src/App.test.tsx` 等 3 个文件报 `>()` unexpected（`vi.mock<...>` 形态）。这些文件仍会被扫描，但结果可能不完整；报告里会显示解析错误数。
3. **CodeQL 只覆盖 JS/TS**：`crates/*` 与 `src-tauri` 不在其范围内；许可上开源仓库可用，闭源/商用需 GHAS。
4. **`.trae/` 不扫**：那是技能框架的脚本，不是应用代码；已从 Semgrep 和 ESLint 排除。
5. **Semgrep 耗时**：registry 规则集首次要下载并缓存；缓存后全量约 45–60s，增量（几十个变更文件）约 10–15s。

## 与 config-guard 的分工

`scripts/config-guard.mjs` 是硬编码断言（CSP 不得含 1420、capabilities 仅 core:default、前端不得出现 dangerouslySetInnerHTML），跑在 `local-check.mjs` 和 pre-commit 里。Semgrep 规则是第二层：覆盖 `src/` 之外的文件、innerHTML/eval 等其他 sink、以及 registry 的通用漏洞模式。两者重叠的部分保留，因为触发时机和扫描范围不同。
