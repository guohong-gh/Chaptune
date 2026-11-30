// 规则与策略自检：样例必须命中、例外解析必须正确。
// 由 `node scripts/security/scan.mjs --stage=selftest` 调用。

import { existsSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import {
  globMatch,
  isExpired,
  parseExceptions,
  severityFromSemgrep,
  severityFromOsv,
} from "./lib/policy.mjs";
import { repoRoot, run } from "./lib/util.mjs";

const EXPECTED_SEMGREP_RULES = [
  "chaptune.ts-dangerous-html",
  "chaptune.ts-dynamic-invoke",
  "chaptune.rust-process-spawn",
  "chaptune.rust-path-from-format",
  "chaptune.rust-secret-logging",
  "chaptune.tauri-csp-unsafe",
];

export async function runSelfTest(tools) {
  const checks = [];
  const check = (name, ok, detail, skipped = false) => {
    checks.push({ name, ok, detail, skipped });
  };

  // --- 策略层 -------------------------------------------------------------
  const valid = parseExceptions(
    [
      "exceptions:",
      "  - id: demo.rule",
      '    reason: "临时豁免"',
      "    owner: dev",
      "    expires: 2099-01-01",
      "    scope: src/**",
    ].join("\n"),
  );
  check(
    "policy/exceptions-valid",
    valid.items.length === 1 && valid.errors.length === 0,
    `items=${valid.items.length} errors=${valid.errors.length}`,
  );

  const incomplete = parseExceptions(
    ["exceptions:", "  - id: demo.rule", "    reason: 缺 owner", "    expires: 2099-01-01"].join("\n"),
  );
  check("policy/exceptions-required-fields", incomplete.errors.length === 1, incomplete.errors[0]);

  check("policy/expired", isExpired({ expires: "2000-01-01" }) === true);
  check(
    "policy/glob",
    globMatch("src/**", "src/a/b.tsx") && globMatch("**/tauri.conf.json", "src-tauri/tauri.conf.json") && !globMatch("src/*.ts", "src/a/b.ts"),
  );
  check("policy/severity-semgrep", severityFromSemgrep("ERROR") === "high");
  check("policy/severity-osv", severityFromOsv("CRITICAL") === "critical");

  // --- Semgrep 样例 -------------------------------------------------------
  const semgrep = tools.semgrep;
  if (!semgrep?.available) {
    check("semgrep/samples", false, semgrep?.install ?? "semgrep 未安装", true);
  } else {
    const output = path.join(tmpdir(), "chaptune-selftest-semgrep.json");
    const result = run(
      semgrep.command,
      [
        ...semgrep.baseArgs,
        "scan",
        "--config",
        path.join(repoRoot, ".semgrep.yml"),
        "--json",
        "--output",
        output,
        "--metrics=off",
        "--quiet",
        "--disable-version-check",
        "scripts/security/samples",
      ],
      { timeout: 5 * 60 * 1000 },
    );

    if (!existsSync(output)) {
      check("semgrep/samples", false, `semgrep 未产出结果：${(result.stderr || result.stdout).slice(0, 300)}`);
    } else {
      const payload = JSON.parse(readFileSync(output, "utf8"));
      const hitRules = new Set((payload.results ?? []).map((item) => item.check_id));
      for (const rule of EXPECTED_SEMGREP_RULES) {
        check(`semgrep/${rule}`, hitRules.has(rule), hitRules.has(rule) ? "命中" : "样例未命中");
      }
      if ((payload.errors ?? []).length > 0) {
        check("semgrep/parse-errors", false, `${payload.errors.length} 个解析错误`);
      }
    }
  }

  // --- gitleaks 配置 ------------------------------------------------------
  const gitleaks = tools.gitleaks;
  if (!gitleaks?.available) {
    check("gitleaks/config", false, gitleaks?.install ?? "gitleaks 未安装", true);
  } else {
    const output = path.join(tmpdir(), "chaptune-selftest-gitleaks.json");
    const result = run(
      gitleaks.command,
      [
        ...gitleaks.baseArgs,
        "dir",
        "scripts/security/samples",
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
      ],
      { timeout: 2 * 60 * 1000 },
    );
    let leaks = null;
    if (existsSync(output)) {
      const payload = JSON.parse(readFileSync(output, "utf8"));
      leaks = Array.isArray(payload) ? payload : [];
    }
    check(
      "gitleaks/config",
      result.ok && Array.isArray(leaks) && leaks.length === 0,
      leaks === null ? (result.stderr || result.stdout).slice(0, 200) : `${leaks.length} 条（应为 0）`,
    );
  }

  return { checks };
}
