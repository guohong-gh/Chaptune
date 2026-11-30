#!/usr/bin/env node
// Chaptune 安全扫描入口。
//
//   node scripts/security/scan.mjs --stage=commit    # pre-commit：暂存区 secret + 配置守卫
//   node scripts/security/scan.mjs --stage=push      # pre-push：Semgrep 增量 + secret + 依赖 diff
//   node scripts/security/scan.mjs --stage=nightly   # 计划任务：全量 SAST / 依赖 / SBOM
//   node scripts/security/scan.mjs --stage=release   # 发布门禁：聚合 state.json 判定
//   node scripts/security/scan.mjs --stage=selftest  # 规则自检（样例必须命中）
//
// 选项：--strict（工具缺失即失败） --skip=codeql,clippy（跳过指定步骤）

import { existsSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import {
  color,
  formatMs,
  parseArgs,
  repoRoot,
  run,
  securityDir,
  tail,
} from "./lib/util.mjs";
import { resolveAll } from "./lib/tools.mjs";
import { addStep, finishRun, startRun } from "./lib/store.mjs";
import { isBlocking, makeFinding } from "./lib/policy.mjs";
import { fromCodeqlSarif, fromGitleaks, fromSemgrepResults } from "./lib/sarif.mjs";
import { auditPackages, npmPackages, rustPackages, summarize } from "./lib/deps.mjs";
import { evaluateGate } from "./gate.mjs";
import { runSelfTest } from "./selftest.mjs";

const STAGES = ["commit", "push", "nightly", "release", "selftest"];
const STAGE_TOOLS = {
  commit: ["gitleaks"],
  push: ["gitleaks", "semgrep"],
  nightly: ["gitleaks", "semgrep", "codeql", "osvScanner", "cargoDeny", "syft"],
  release: [],
  selftest: ["gitleaks", "semgrep"],
};
const REQUIRED_BY_STAGE = {
  commit: ["gitleaks"],
  push: ["gitleaks", "semgrep"],
  nightly: ["gitleaks", "semgrep"],
  release: [],
  selftest: ["semgrep"],
};

let skip = new Set();
let tools = {};
let baseOverride = null;

function git(args_) {
  const result = run("git", args_, { timeout: 60000 });
  return result.ok ? result.stdout.trim() : "";
}

function upstreamRef() {
  for (const ref of ["origin/main", "origin/master"]) {
    if (git(["rev-parse", "--verify", "--quiet", ref])) return ref;
  }
  return null;
}

function mergeBase() {
  const ref = upstreamRef();
  if (ref) {
    const base = git(["merge-base", ref, "HEAD"]);
    if (base) return base;
  }
  const previous = git(["rev-parse", "--verify", "--quiet", "HEAD~1"]);
  return previous || null;
}

// CI 里由 workflow 传 --base（PR 的 base sha / push 的 before sha），
// 本地跑则回落到 origin/main 的 merge-base。
function effectiveBase() {
  if (baseOverride) {
    const valid = git(["rev-parse", "--verify", "--quiet", `${baseOverride}^{commit}`]);
    if (valid) return baseOverride;
  }
  return mergeBase();
}

async function step(ctx, spec, fn) {
  const label = spec.tool ? `${spec.name} ${color.dim(`(${spec.tool})`)}` : spec.name;
  if (skip.has(spec.name) || (spec.skipKey && skip.has(spec.skipKey))) {
    addStep(ctx, {
      name: spec.name,
      tool: spec.tool ?? null,
      stateKey: spec.stateKey ?? null,
      status: "skip",
      ms: 0,
      findings: 0,
      note: "--skip",
    });
    console.log(`${color.yellow("SKIP")} ${label} ${color.dim("--skip")}`);
    return;
  }

  const startedAt = Date.now();
  let outcome;
  try {
    outcome = (await fn()) ?? { status: "ok" };
  } catch (error) {
    outcome = { status: "fail", note: error?.stack ?? String(error) };
  }
  const ms = Date.now() - startedAt;
  const findings = outcome.findings ?? [];
  addStep(ctx, {
    name: spec.name,
    tool: spec.tool ?? null,
    stateKey: spec.stateKey ?? null,
    status: outcome.status ?? "ok",
    ms,
    findings: findings.length,
    note: outcome.note,
  });
  ctx.findings.push(...findings);

  const icon =
    outcome.status === "ok"
      ? color.green("PASS")
      : outcome.status === "skip"
        ? color.yellow("SKIP")
        : outcome.status === "warn"
          ? color.yellow("WARN")
          : color.red("FAIL");
  console.log(
    `${icon} ${label} ${color.dim(formatMs(ms))}${outcome.note ? ` ${color.dim(`- ${outcome.note}`)}` : ""}`,
  );
  for (const finding of findings.slice(0, 6)) {
    const location = finding.file ? `${finding.file}:${finding.line}` : "-";
    console.log(`  ${color.dim("·")} [${finding.severity}] ${finding.ruleId} @ ${location}`);
    if (finding.message) console.log(`    ${color.dim(finding.message.slice(0, 180))}`);
  }
  if (findings.length > 6) console.log(`  ${color.dim(`… 另有 ${findings.length - 6} 条，见 ${ctx.dir}`)}`);
}

// --- L0 -------------------------------------------------------------------

const SECRET_FILE_RULES = [
  {
    test: (file, base) => base === ".env" || /^\.env\.(local|production|prod|development|dev|test)$/.test(base),
    score: 9.5,
    message: "环境变量文件不得入库（.env.example 除外）",
  },
  {
    test: (file, base) => /\.(pem|key|pfx|p12|jks|keystore)$/i.test(base),
    score: 9.5,
    message: "私钥/证书文件不得入库",
  },
  {
    test: (file, base) => /^id_(rsa|dsa|ecdsa|ed25519)$/.test(base),
    score: 9.5,
    message: "SSH 私钥不得入库",
  },
  {
    test: (file, base) => /^credentials(\.(json|ya?ml|toml))?$/i.test(base),
    score: 9,
    message: "凭证文件不得入库",
  },
  {
    test: (file, base) => base === ".npmrc" || file.replaceAll("\\", "/").endsWith(".cargo/credentials.toml"),
    score: 8.5,
    message: "包管理器凭证文件不得入库",
  },
  {
    test: (file, base) => /^secrets?\.(json|ya?ml|toml)$/i.test(base),
    score: 9,
    message: "secrets 文件不得入库",
  },
];

function checkStagedFiles() {
  const files = git(["diff", "--cached", "--name-only", "--diff-filter=ACMR"])
    .split(/\r?\n/)
    .filter(Boolean);
  if (files.length === 0) return { status: "skip", note: "没有暂存文件" };

  const findings = [];
  for (const file of files) {
    const base = path.basename(file);
    if (base === ".env.example") continue;
    for (const rule of SECRET_FILE_RULES) {
      if (!rule.test(file, base)) continue;
      findings.push(
        makeFinding({
          tool: "repo",
          ruleId: "secret-file-name",
          score: rule.score,
          file,
          line: 0,
          message: rule.message,
        }),
      );
    }
    try {
      const size = statSync(path.join(repoRoot, file)).size;
      if (size > 5 * 1024 * 1024) {
        findings.push(
          makeFinding({
            tool: "repo",
            ruleId: "large-file",
            severity: "moderate",
            file,
            line: 0,
            message: `文件 ${(size / 1024 / 1024).toFixed(1)}MB，确认不是误提交的产物`,
          }),
        );
      }
    } catch {
      // 暂存后删除的文件，忽略
    }
  }
  return {
    status: findings.some((finding) => finding.score >= 7) ? "warn" : "ok",
    findings,
    note: `${files.length} 个暂存文件`,
  };
}

function configGuard() {
  const script = path.join(repoRoot, "scripts", "config-guard.mjs");
  if (!existsSync(script)) return { status: "skip", note: "config-guard 不存在" };
  const result = run("node", [script], { timeout: 60000 });
  if (result.ok) return { status: "ok" };
  return {
    status: "fail",
    note: "配置守卫失败",
    findings: [
      makeFinding({
        tool: "repo",
        ruleId: "config-guard",
        severity: "high",
        file: "src-tauri/tauri.conf.json",
        line: 0,
        message: tail(result.stderr || result.stdout, 10),
      }),
    ],
  };
}

// --- secret ---------------------------------------------------------------

function gitleaksScan(ctx, mode) {
  const tool = tools.gitleaks;
  if (!tool.available) return { status: "skip", note: tool.install };

  const output = path.join(ctx.dir, "raw", `gitleaks-${mode}.json`);
  const common = [
    "--config",
    path.join(repoRoot, ".gitleaks.toml"),
    "--report-format",
    "json",
    "--report-path",
    output,
    "--redact",
    "--no-banner",
    "--exit-code",
    "0",
  ];

  let commandArgs;
  let note;
  if (mode === "staged") {
    commandArgs = ["git", "--staged"];
    note = "暂存区";
  } else if (mode === "range") {
    const base = effectiveBase();
    const range = base ? `${base}..HEAD` : "HEAD";
    commandArgs = ["git", `--log-opts=${range}`];
    note = `提交范围 ${range}`;
  } else {
    const baseline = path.join(securityDir, "baseline", "gitleaks-baseline.json");
    commandArgs = ["git", "--log-opts=--all"];
    if (existsSync(baseline)) commandArgs.push("--baseline-path", baseline);
    note = existsSync(baseline) ? "全历史 + 基线" : "全历史（无基线）";
  }

  const result = run(tool.command, [...tool.baseArgs, ...commandArgs, ...common], {
    timeout: 15 * 60 * 1000,
  });
  if (!existsSync(output)) {
    return { status: "fail", note: tail(result.stderr || result.stdout, 8) || "gitleaks 未产出报告" };
  }
  const payload = JSON.parse(readFileSync(output, "utf8"));
  const findings = fromGitleaks(Array.isArray(payload) ? payload : []);
  return { status: findings.length > 0 ? "warn" : "ok", findings, note };
}

// --- SAST -----------------------------------------------------------------

const SEMGREP_TARGET = /\.(?:[cm]?[jt]sx?|rs|json)$/i;
const SEMGREP_EXCLUDE = [
  /^scripts\/security\/samples\//,
  /^\.security\//,
  /^\.trae\//,
  /^spikes\//,
  /^security\/reports\//,
  /(?:^|\/)target\//,
];

function changedFiles(base) {
  const files = new Set();
  if (base) {
    for (const line of git(["diff", "--name-only", "--diff-filter=ACMR", base]).split(/\r?\n/)) {
      if (line) files.add(line);
    }
  }
  for (const line of git(["ls-files", "--others", "--exclude-standard"]).split(/\r?\n/)) {
    if (line) files.add(line);
  }
  return [...files].filter(
    (file) =>
      SEMGREP_TARGET.test(file) && !SEMGREP_EXCLUDE.some((pattern) => pattern.test(file.replaceAll("\\", "/"))),
  );
}

function semgrepScan(ctx, { diff = false } = {}) {
  const tool = tools.semgrep;
  if (!tool.available) return { status: "skip", note: tool.install };

  // 增量用「变更文件清单」而不是 --baseline-commit：
  // 后者看不到未跟踪的新文件（实测漏报过一次 dangerouslySetInnerHTML）。
  let targets = ["."];
  let fallbackFull = false;
  if (diff) {
    const baseline = effectiveBase();
    targets = changedFiles(baseline);
    if (targets.length === 0) return { status: "skip", note: "相对基线没有代码变更" };
    // Windows 命令行有长度上限，变更文件过多时退回全量
    if (targets.length > 150) {
      targets = ["."];
      fallbackFull = true;
    }
  }

  const output = path.join(ctx.dir, "raw", `semgrep-${diff ? "diff" : "full"}.json`);
  const shared = [
    ...tool.baseArgs,
    "scan",
    "--json",
    "--output",
    output,
    "--metrics=off",
    "--quiet",
    "--disable-version-check",
    "--exclude",
    "scripts/security/samples",
    "--exclude",
    ".security",
    "--exclude",
    ".trae",
    "--exclude",
    "spikes",
    "--exclude",
    "security/reports",
    "--exclude",
    "src-tauri/target",
    "--exclude",
    "target",
    "--timeout",
    "30",
  ];

  const localConfig = path.join(repoRoot, ".semgrep.yml");
  const registry = ["p/typescript", "p/react", "p/owasp-top-ten"];
  let note = diff
    ? `${fallbackFull ? "变更文件过多，本次全量" : `${targets.length} 个变更文件`} · 本地规则 + 3 个 registry 规则集`
    : "全仓库 · 本地规则 + 3 个 registry 规则集";
  let result = run(
    tool.command,
    [...shared, "--config", localConfig, ...registry.flatMap((item) => ["--config", item]), ...targets],
    { timeout: 20 * 60 * 1000 },
  );

  if (!existsSync(output)) {
    result = run(tool.command, [...shared, "--config", localConfig, ...targets], {
      timeout: 20 * 60 * 1000,
    });
    note = "registry 规则集拉取失败，本次仅本地规则（检查网络后重跑）";
  }
  if (!existsSync(output)) {
    return { status: "fail", note: tail(result.stderr || result.stdout, 8) || "semgrep 未产出 JSON" };
  }

  const payload = JSON.parse(readFileSync(output, "utf8"));
  const findings = fromSemgrepResults(payload.results ?? []);
  if ((payload.errors ?? []).length > 0) note += `；${payload.errors.length} 个文件解析错误`;
  return { status: findings.length > 0 ? "warn" : "ok", findings, note };
}

function codeqlScan(ctx) {
  const tool = tools.codeql;
  if (!tool.available) return { status: "skip", note: tool.install };

  const dbDir = path.join(securityDir, "codeql", "db-js");
  const sarifPath = path.join(ctx.dir, "raw", "codeql.sarif");
  const create = run(
    tool.command,
    [
      ...tool.baseArgs,
      "database",
      "create",
      dbDir,
      "--language=javascript-typescript",
      "--source-root",
      repoRoot,
      "--overwrite",
      "--quiet",
    ],
    { timeout: 40 * 60 * 1000 },
  );
  if (!create.ok) {
    return { status: "fail", note: `database create 失败：${tail(create.stderr || create.stdout, 8)}` };
  }

  const analyze = run(
    tool.command,
    [
      ...tool.baseArgs,
      "database",
      "analyze",
      dbDir,
      "codeql/javascript-queries:codeql-suites/javascript-security-extended.qls",
      "--format=sarif-latest",
      "--output",
      sarifPath,
      "--download",
      "--quiet",
    ],
    { timeout: 60 * 60 * 1000 },
  );
  if (!analyze.ok || !existsSync(sarifPath)) {
    return { status: "fail", note: `analyze 失败：${tail(analyze.stderr || analyze.stdout, 8)}` };
  }

  const findings = fromCodeqlSarif(JSON.parse(readFileSync(sarifPath, "utf8")));
  return { status: findings.length > 0 ? "warn" : "ok", findings, note: `${findings.length} 条` };
}

// --- 依赖 -----------------------------------------------------------------

async function depsScan(ctx, { diffOnly = false } = {}) {
  if (diffOnly) {
    const base = mergeBase();
    if (base) {
      const changed = git(["diff", "--name-only", base, "--", "package-lock.json", "Cargo.lock"]);
      if (!changed) return { status: "skip", note: "lockfile 相对基线未变化" };
    }
  }

  const npm = npmPackages();
  const rust = rustPackages();
  const packages = [...npm, ...rust.packages];
  if (packages.length === 0) return { status: "skip", note: "没有可审计的依赖" };

  const findings = await auditPackages(packages);
  const note = `${summarize(packages)}${rust.error ? "；cargo metadata 失败，Rust 侧未审计" : ""}`;
  return { status: findings.length > 0 ? "warn" : "ok", findings, note };
}

function cargoDenyScan() {
  const tool = tools.cargoDeny;
  if (!tool.available) return { status: "skip", note: tool.install };
  const result = run(tool.command, [...tool.baseArgs, "check", "advisories", "licenses"], {
    timeout: 20 * 60 * 1000,
  });
  if (result.ok) return { status: "ok" };
  return {
    status: "warn",
    note: "cargo-deny 有告警（粗粒度，详见 stdout）",
    findings: [
      makeFinding({
        tool: "cargo-deny",
        ruleId: "cargo-deny/check",
        severity: "moderate",
        file: "Cargo.lock",
        line: 0,
        message: tail(result.stdout || result.stderr, 12),
      }),
    ],
  };
}

function clippyScan() {
  const result = run(
    "cargo",
    ["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
    { timeout: 30 * 60 * 1000 },
  );
  if (result.ok) return { status: "ok" };
  return {
    status: "warn",
    note: "clippy 有告警",
    findings: [
      makeFinding({
        tool: "clippy",
        ruleId: "clippy/warnings",
        severity: "moderate",
        file: "Cargo.toml",
        line: 0,
        message: tail(result.stderr || result.stdout, 12),
      }),
    ],
  };
}

function sbomScan(ctx) {
  const tool = tools.syft;
  if (!tool.available) return { status: "skip", note: tool.install };
  const output = path.join(ctx.dir, "raw", "sbom.cyclonedx.json");
  const result = run(tool.command, [...tool.baseArgs, "dir:.", "-o", `cyclonedx-json=${output}`, "-q"], {
    timeout: 10 * 60 * 1000,
  });
  if (!result.ok) return { status: "fail", note: tail(result.stderr || result.stdout, 6) };
  return { status: "ok", note: "SBOM 已生成" };
}

// --- 质量 -----------------------------------------------------------------

function typecheckScan() {
  const tsc = path.join(repoRoot, "node_modules", "typescript", "bin", "tsc");
  if (!existsSync(tsc)) return { status: "skip", note: "typescript 未安装，先 npm install" };
  const result = run("node", [tsc, "-p", "tsconfig.json", "--noEmit"], { timeout: 5 * 60 * 1000 });
  if (result.ok) return { status: "ok" };
  return {
    status: "warn",
    note: "tsc --noEmit 失败",
    findings: [
      makeFinding({
        tool: "quality",
        ruleId: "typecheck",
        severity: "high",
        file: "tsconfig.json",
        line: 0,
        message: tail(result.stdout || result.stderr, 12),
      }),
    ],
  };
}

function lintScan() {
  const eslint = path.join(repoRoot, "node_modules", "eslint", "bin", "eslint.js");
  if (!existsSync(eslint)) return { status: "skip", note: "eslint 未安装，先 npm install" };
  const result = run("node", [eslint, "."], { timeout: 5 * 60 * 1000 });
  if (result.ok) return { status: "ok" };
  return {
    status: "warn",
    note: "eslint 失败",
    findings: [
      makeFinding({
        tool: "quality",
        ruleId: "eslint",
        severity: "high",
        file: "eslint.config.js",
        line: 0,
        message: tail(result.stdout || result.stderr, 12),
      }),
    ],
  };
}

// --- 阶段 -----------------------------------------------------------------

async function stageCommit(ctx) {
  await step(ctx, { name: "staged-files", tool: "repo" }, checkStagedFiles);
  await step(ctx, { name: "config-guard", tool: "repo" }, configGuard);
  await step(ctx, { name: "gitleaks-staged", tool: "gitleaks", stateKey: "gitleaks" }, () =>
    gitleaksScan(ctx, "staged"),
  );
}

async function stagePush(ctx) {
  await step(ctx, { name: "gitleaks-range", tool: "gitleaks", stateKey: "gitleaks" }, () =>
    gitleaksScan(ctx, "range"),
  );
  await step(ctx, { name: "semgrep-diff", tool: "semgrep", stateKey: "semgrep" }, () =>
    semgrepScan(ctx, { diff: true }),
  );
  await step(ctx, { name: "deps-diff", tool: "deps", stateKey: "deps" }, () =>
    depsScan(ctx, { diffOnly: true }),
  );
  await step(ctx, { name: "typecheck", tool: "quality" }, typecheckScan);
  await step(ctx, { name: "eslint", tool: "quality" }, lintScan);
}

async function stageNightly(ctx) {
  await step(ctx, { name: "gitleaks-history", tool: "gitleaks", stateKey: "gitleaks" }, () =>
    gitleaksScan(ctx, "history"),
  );
  await step(ctx, { name: "semgrep-full", tool: "semgrep", stateKey: "semgrep" }, () =>
    semgrepScan(ctx, {}),
  );
  await step(ctx, { name: "deps-full", tool: "deps", stateKey: "deps" }, () => depsScan(ctx, {}));
  await step(ctx, { name: "codeql", tool: "codeql", stateKey: "codeql", skipKey: "codeql" }, () =>
    codeqlScan(ctx),
  );
  await step(ctx, { name: "cargo-deny", tool: "cargo-deny", skipKey: "cargo-deny" }, cargoDenyScan);
  await step(ctx, { name: "clippy", tool: "clippy", skipKey: "clippy" }, clippyScan);
  await step(ctx, { name: "sbom", tool: "syft", skipKey: "syft" }, () => sbomScan(ctx));
}

function stageRelease(ctx) {
  const gate = evaluateGate();
  ctx.findings.push(...gate.findings);

  for (const finding of gate.blocked) {
    const location = finding.file ? `${finding.file}:${finding.line}` : "-";
    console.log(
      `${color.red("BLOCK")} [${finding.severity}] ${finding.tool}/${finding.ruleId} @ ${location}`,
    );
    if (finding.message) console.log(`  ${color.dim(finding.message.slice(0, 180))}`);
  }
  for (const key of gate.missing) console.log(`${color.red("BLOCK")} 缺少 ${key} 的扫描结果（先跑 --stage=nightly）`);
  for (const item of gate.expired) console.log(`${color.yellow("WARN")} 例外已过期：${item}`);
  for (const item of gate.stale) console.log(`${color.yellow("WARN")} 结果偏旧：${item}`);

  const blocked = gate.blocked.length > 0 || gate.missing.length > 0 || gate.errors.length > 0;
  addStep(ctx, {
    name: "gate",
    tool: "gate",
    status: blocked ? "fail" : "ok",
    ms: 0,
    findings: gate.blocked.length,
    note: `${gate.excepted.length} 条例外生效`,
  });
  return { blocked, blockedFindings: gate.blocked };
}

function stageSelftest(ctx) {
  return runSelfTest(tools).then((result) => {
    const findings = result.checks
      .filter((check) => !check.ok && !check.skipped)
      .map((check) =>
        makeFinding({
          tool: "selftest",
          ruleId: check.name,
          severity: "critical",
          file: "scripts/security",
          line: 0,
          message: check.detail ?? "自检失败",
        }),
      );
    for (const check of result.checks) {
      const icon = check.skipped ? "SKIP" : check.ok ? "PASS" : "FAIL";
      console.log(`  ${icon} ${check.name}${check.detail ? color.dim(` - ${check.detail}`) : ""}`);
    }
    addStep(ctx, {
      name: "selftest",
      tool: "selftest",
      status: findings.length > 0 ? "fail" : "ok",
      ms: 0,
      findings: findings.length,
      note: `${result.checks.length} 项`,
    });
    ctx.findings.push(...findings);
  });
}

// --- 入口 -----------------------------------------------------------------

async function main() {
  const args = parseArgs(process.argv.slice(2));
  const stage = String(args.stage ?? "push");
  if (!STAGES.includes(stage)) {
    console.error(`未知阶段 "${stage}"，可选：${STAGES.join(" / ")}`);
    return 2;
  }
  skip = new Set(
    String(args.skip ?? "")
      .split(",")
      .map((item) => item.trim())
      .filter(Boolean),
  );
  const strict = Boolean(args.strict);
  const rawBase = typeof args.base === "string" ? args.base.trim() : "";
  baseOverride = rawBase && !/^0+$/.test(rawBase) ? rawBase : null;
  tools = resolveAll(STAGE_TOOLS[stage]);

  const ctx = startRun(stage);
  console.log(`\n${color.bold(`Chaptune 安全扫描 · ${stage}`)}`);
  const toolLine = Object.entries(tools)
    .map(([key, tool]) => (tool.available ? `${key} ${tool.version}` : `${key} ${color.yellow("缺失")}`))
    .join(" · ");
  if (toolLine) console.log(color.dim(`工具：${toolLine}`));
  console.log(color.dim(`报告：${ctx.dir}\n`));

  if (stage === "commit") await stageCommit(ctx);
  else if (stage === "push") await stagePush(ctx);
  else if (stage === "nightly") await stageNightly(ctx);
  else if (stage === "selftest") await stageSelftest(ctx);

  let blocked = false;
  let releaseBlockedFindings = [];
  if (stage === "release") {
    const release = stageRelease(ctx);
    blocked = release.blocked;
    releaseBlockedFindings = release.blockedFindings;
  }

  const blockingFindings =
    stage === "release" ? releaseBlockedFindings : ctx.findings.filter((finding) => isBlocking(stage, finding));
  const failedSteps = ctx.steps.filter((item) => item.status === "fail");
  const missingRequired = REQUIRED_BY_STAGE[stage].filter((key) => !tools[key]?.available);

  if (missingRequired.length > 0) {
    console.log(`\n${color.yellow("注意")} 缺少必需工具：${missingRequired.join(", ")}（对应检查未执行）`);
  }

  if (stage !== "release") {
    blocked = blockingFindings.length > 0 || failedSteps.length > 0 || (strict && missingRequired.length > 0);
  }

  const verdict = blocked ? "blocked" : failedSteps.length > 0 ? "failed" : "ok";
  finishRun(ctx, { verdict, blocking: blockingFindings });

  const total = ctx.findings.length;
  console.log(
    `\n${blocked ? color.red("结果：BLOCKED") : color.green("结果：PASS")}  ` +
      `${color.dim(`${total} 条发现 / ${blockingFindings.length} 条阻塞 / ${formatMs(Date.now() - ctx.startedAt.getTime())}`)}`,
  );
  console.log(color.dim(`报告：${path.relative(repoRoot, ctx.dir).replaceAll("\\", "/")}/summary.md\n`));

  return blocked || failedSteps.length > 0 ? 1 : 0;
}

main()
  .then((code) => {
    process.exitCode = code;
  })
  .catch((error) => {
    console.error(error);
    process.exitCode = 2;
  });
