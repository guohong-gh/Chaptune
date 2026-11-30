// Local verification entry point (no automatic CI).
//
// Run:
//   node scripts/local-check.mjs          # full (default)
//   node scripts/local-check.mjs quick    # lint + unit tests + fmt + clippy
//
// Steps run serially from the repository root. Every step is executed even
// after a failure; the summary lists the failed steps and the process exits
// non-zero when any step fails.

import { spawnSync } from "node:child_process";

const STEPS = [
  { name: "config guard", command: "node scripts/config-guard.mjs" },
  { name: "frontend lint", command: "npm run lint" },
  { name: "frontend test", command: "npm test" },
  { name: "frontend coverage (>=60%)", command: "npm run coverage", group: "full" },
  { name: "frontend build", command: "npm run build", group: "full" },
  { name: "rust fmt", command: "cargo fmt --all -- --check" },
  {
    name: "rust clippy",
    command: "cargo clippy --workspace --all-targets -- -D warnings",
  },
  { name: "rust test", command: "cargo test --workspace", group: "full" },
];

const group = process.argv[2] ?? "full";
if (!["quick", "full"].includes(group)) {
  console.error(`unknown group "${group}"; expected quick or full`);
  process.exit(2);
}

const selected = STEPS.filter((step) => step.group !== "full" || group === "full");

const results = [];
for (const [index, step] of selected.entries()) {
  console.log(`\n[${index + 1}/${selected.length}] ${step.name}: ${step.command}`);
  const startedAt = Date.now();
  const result = spawnSync(step.command, {
    shell: true,
    stdio: "inherit",
  });
  const ok = result.status === 0;
  results.push({ name: step.name, ok, ms: Date.now() - startedAt });
  console.log(`[${index + 1}/${selected.length}] ${ok ? "PASS" : "FAIL"} ${step.name}`);
}

const failed = results.filter((result) => !result.ok);
console.log(`\n${group} check summary:`);
for (const result of results) {
  console.log(`  ${result.ok ? "PASS" : "FAIL"}  ${result.name} (${result.ms} ms)`);
}
if (failed.length > 0) {
  console.error(`\nfailed steps: ${failed.map((result) => result.name).join(", ")}`);
  process.exitCode = 1;
} else {
  console.log("\nall steps passed");
}
