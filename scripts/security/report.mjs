// 指标看板：从 security/reports/*.jsonl 与 .security/triage.yaml 算七项指标。
//
//   node scripts/security/report.mjs            # 最近 30 天
//   node scripts/security/report.mjs --days=90

import { existsSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { parseArgs, reportsDir, repoRoot } from "./lib/util.mjs";

function readJsonl(file) {
  if (!existsSync(file)) return [];
  return readFileSync(file, "utf8")
    .split(/\r?\n/)
    .filter(Boolean)
    .map((line) => {
      try {
        return JSON.parse(line);
      } catch {
        return null;
      }
    })
    .filter(Boolean);
}

function parseTriage() {
  const file = path.join(repoRoot, ".security", "triage.yaml");
  if (!existsSync(file)) return [];
  const items = [];
  let current = null;
  for (const raw of readFileSync(file, "utf8").split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#") || line === "triage:" || line === "triage: []") continue;
    if (line.startsWith("- ")) {
      if (current) items.push(current);
      current = {};
      const rest = line.slice(2).trim();
      const index = rest.indexOf(":");
      if (index > 0) current[rest.slice(0, index).trim()] = rest.slice(index + 1).trim().replace(/^"|"$/g, "");
      continue;
    }
    if (!current) continue;
    const index = line.indexOf(":");
    if (index > 0) current[line.slice(0, index).trim()] = line.slice(index + 1).trim().replace(/^"|"$/g, "");
  }
  if (current) items.push(current);
  return items;
}

function day(iso) {
  return String(iso).slice(0, 10);
}

function pct(numerator, denominator) {
  if (denominator === 0) return "n/a";
  return `${((numerator / denominator) * 100).toFixed(1)}%`;
}

const args = parseArgs(process.argv.slice(2));
const days = Number(args.days ?? 30);
const since = Date.now() - days * 86400000;

const runs = readJsonl(path.join(reportsDir, "runs.jsonl")).filter(
  (item) => new Date(item.at).getTime() >= since,
);
const findings = readJsonl(path.join(reportsDir, "findings.jsonl")).filter(
  (item) => new Date(item.at).getTime() >= since,
);
const triage = parseTriage();

// 1. 阻塞次数
const blockedRuns = runs.filter((item) => item.verdict === "blocked");

// 2. 误报率
const triaged = triage.filter((item) => item.status);
const falsePositives = triaged.filter((item) => item.status === "false-positive");

// 3. 夜间任务成功率
const nightly = runs.filter((item) => item.stage === "nightly");
const nightlyOk = nightly.filter((item) => item.verdict === "ok");

// 4. 积压趋势：按首次出现日期累计未 triage 的 fingerprint
const firstSeen = new Map();
for (const finding of findings) {
  const key = finding.fingerprint;
  if (!key) continue;
  const date = day(finding.at);
  if (!firstSeen.has(key) || firstSeen.get(key) > date) firstSeen.set(key, date);
}
const fpSet = new Set(triaged.filter((item) => item.status === "false-positive").map((item) => item.fingerprint));
const backlog = [...firstSeen.entries()].filter(([key]) => !fpSet.has(key));
const backlogByDay = new Map();
for (const [, date] of backlog) backlogByDay.set(date, (backlogByDay.get(date) ?? 0) + 1);
const trend = [...backlogByDay.entries()].sort(([a], [b]) => a.localeCompare(b)).slice(-14);

// 5. 规则命中率
const ruleStats = new Map();
for (const finding of findings) {
  const rule = `${finding.tool}/${finding.ruleId}`;
  const stat = ruleStats.get(rule) ?? { hits: 0, tp: 0, fp: 0 };
  stat.hits += 1;
  ruleStats.set(rule, stat);
}
for (const item of triaged) {
  if (!item.fingerprint) continue;
  const finding = findings.find((entry) => entry.fingerprint === item.fingerprint);
  if (!finding) continue;
  const rule = `${finding.tool}/${finding.ruleId}`;
  const stat = ruleStats.get(rule) ?? { hits: 0, tp: 0, fp: 0 };
  if (item.status === "false-positive") stat.fp += 1;
  else stat.tp += 1;
  ruleStats.set(rule, stat);
}

// 6. MTTR：triage.at - 首次出现
const mttrDays = [];
for (const item of triaged) {
  if (!item.fingerprint || !item.at) continue;
  const first = firstSeen.get(item.fingerprint);
  if (!first) continue;
  const delta = (new Date(item.at) - new Date(first)) / 86400000;
  if (Number.isFinite(delta) && delta >= 0) mttrDays.push(delta);
}
const mttr = mttrDays.length > 0 ? (mttrDays.reduce((a, b) => a + b, 0) / mttrDays.length).toFixed(1) : "n/a";

// 7. 绕过：例外条数（--no-verify 无法从仓库侧检测，只能靠夜间全量兜底）
const exceptionFile = path.join(repoRoot, ".security", "exceptions.yaml");
let exceptionCount = 0;
if (existsSync(exceptionFile)) {
  exceptionCount = (readFileSync(exceptionFile, "utf8").match(/^\s*-\s+id:/gm) ?? []).length;
}

const lines = [
  `# 安全扫描指标（最近 ${days} 天）`,
  "",
  `生成时间：${new Date().toISOString()}`,
  "",
  "| 指标 | 数值 |",
  "|---|---|",
  `| PR / 推送阻塞次数 | ${blockedRuns.length} |`,
  `| 误报率 | ${pct(falsePositives.length, triaged.length)}（${falsePositives.length}/${triaged.length} 已 triage） |`,
  `| 夜间任务成功率 | ${pct(nightlyOk.length, nightly.length)}（${nightly.length} 次） |`,
  `| 未处理告警（去重后） | ${backlog.length} |`,
  `| 平均修复时长 MTTR | ${mttr} 天 |`,
  `| 生效例外 | ${exceptionCount} |`,
  "",
  "## 积压趋势（按首次出现日）",
  "",
  "| 日期 | 新增去重告警 |",
  "|---|---:|",
  ...trend.map(([date, count]) => `| ${date} | ${count} |`),
  "",
  "## 规则命中",
  "",
  "| 规则 | 命中 | 有效 | 误报 | 精确率 |",
  "|---|---:|---:|---:|---:|",
  ...[...ruleStats.entries()]
    .sort((a, b) => b[1].hits - a[1].hits)
    .slice(0, 30)
    .map(
      ([rule, stat]) =>
        `| ${rule} | ${stat.hits} | ${stat.tp} | ${stat.fp} | ${pct(stat.tp, stat.tp + stat.fp)} |`,
    ),
  "",
  "> 绕过次数只能统计例外条数；`--no-verify` 仓库侧不可见，靠夜间全量兜底。",
  "",
];

const output = path.join(reportsDir, `report-${new Date().toISOString().slice(0, 10)}.md`);
writeFileSync(output, lines.join("\n"));

console.log(lines.join("\n"));
console.log(`\n报告：${path.relative(repoRoot, output).replaceAll("\\", "/")}`);
