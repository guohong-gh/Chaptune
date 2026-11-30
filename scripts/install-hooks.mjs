// 安装 Git hooks 与本地基线。
//
//   node scripts/install-hooks.mjs             # 只挂 hooks
//   node scripts/install-hooks.mjs --baseline  # 额外生成 gitleaks 历史基线
//
// 用 core.hooksPath 而不是 husky：.git/hooks 不入库，且不需要 npm install 才能生效。

import { existsSync, mkdirSync } from "node:fs";
import path from "node:path";
import { repoRoot, run } from "./security/lib/util.mjs";

const hooksDir = path.join(repoRoot, ".githooks");
const baselinePath = path.join(repoRoot, ".security", "baseline", "gitleaks-baseline.json");

if (!existsSync(hooksDir)) {
  console.error(`找不到 ${hooksDir}`);
  process.exit(1);
}

const setPath = run("git", ["config", "core.hooksPath", ".githooks"]);
if (!setPath.ok) {
  console.error("git config core.hooksPath 设置失败：", setPath.stderr);
  process.exit(1);
}
console.log("已设置 core.hooksPath = .githooks");
console.log("  pre-commit → node scripts/security/scan.mjs --stage=commit");
console.log("  pre-push   → node scripts/security/scan.mjs --stage=push");

if (process.argv.includes("--baseline")) {
  const tool = run(path.join(repoRoot, ".security", "bin", "gitleaks.exe"), ["version"]);
  const command = tool.ok ? path.join(repoRoot, ".security", "bin", "gitleaks.exe") : "gitleaks";
  mkdirSync(path.dirname(baselinePath), { recursive: true });
  console.log("\n生成 gitleaks 历史基线（首次会扫全部提交，稍慢）…");
  const result = run(
    command,
    [
      "git",
      "--log-opts=--all",
      "--config",
      path.join(repoRoot, ".gitleaks.toml"),
      "--report-format",
      "json",
      "--report-path",
      baselinePath,
      "--redact",
      "--no-banner",
      "--exit-code",
      "0",
    ],
    { timeout: 30 * 60 * 1000 },
  );
  if (!result.ok) {
    console.error("基线生成失败：", (result.stderr || result.stdout).slice(0, 500));
    process.exit(1);
  }
  console.log(`基线已写入 ${path.relative(repoRoot, baselinePath)}`);
  console.log("历史命中会被基线屏蔽；但请人工过一遍，真实密钥应改代码/换密钥，而不是留在基线里。");
}
