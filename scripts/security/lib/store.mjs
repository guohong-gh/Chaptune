// 运行记录与状态：每次扫描一个目录，state.json 保存各工具最新结果供 release gate 聚合。

import { appendFileSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { ensureDir, reportsDir, securityDir } from "./util.mjs";

export const statePath = path.join(securityDir, "state.json");
export const runsPath = path.join(reportsDir, "runs.jsonl");
export const findingsPath = path.join(reportsDir, "findings.jsonl");

export function localStamp(date = new Date()) {
  const pad = (n) => String(n).padStart(2, "0");
  return [
    date.getFullYear(),
    pad(date.getMonth() + 1),
    pad(date.getDate()),
  ].join("-") + "T" + [pad(date.getHours()), pad(date.getMinutes()), pad(date.getSeconds())].join("-") +
    "-" + String(date.getMilliseconds()).padStart(3, "0");
}

export function startRun(stage) {
  const startedAt = new Date();
  const runId = `${localStamp(startedAt)}-${stage}`;
  const dir = ensureDir(path.join(reportsDir, runId));
  ensureDir(path.join(dir, "raw"));
  ensureDir(reportsDir);
  return { runId, dir, stage, startedAt, steps: [], findings: [] };
}

export function addStep(run, step) {
  run.steps.push(step);
}

export function readState() {
  if (!existsSync(statePath)) return { updatedAt: null, tools: {} };
  try {
    return JSON.parse(readFileSync(statePath, "utf8"));
  } catch {
    return { updatedAt: null, tools: {} };
  }
}

function renderSummary(run, verdict, blocking) {
  const lines = [
    `# 安全扫描 ${run.runId}`,
    "",
    `- 阶段：${run.stage}`,
    `- 开始：${run.startedAt.toISOString()}`,
    `- 结论：${verdict}`,
    `- 阻塞项：${blocking.length}`,
    "",
    "| 步骤 | 工具 | 状态 | 耗时 | 发现 |",
    "|---|---|---|---:|---:|",
  ];
  for (const step of run.steps) {
    lines.push(
      `| ${step.name} | ${step.tool ?? "-"} | ${step.status} | ${step.ms ?? 0}ms | ${step.findings ?? 0} |`,
    );
  }
  if (run.findings.length > 0) {
    lines.push("", "## 发现", "", "| 严重度 | 工具 | 规则 | 位置 | 说明 |", "|---|---|---|---|---|");
    for (const finding of run.findings.slice(0, 200)) {
      const location = finding.file ? `${finding.file}:${finding.line}` : "-";
      lines.push(
        `| ${finding.severity} | ${finding.tool} | ${finding.ruleId} | ${location} | ${finding.message.replaceAll("|", "\\|").slice(0, 160)} |`,
      );
    }
  }
  return lines.join("\n") + "\n";
}

export function finishRun(run, { verdict, blocking, notes = [] }) {
  const finishedAt = new Date();
  const payload = {
    runId: run.runId,
    stage: run.stage,
    startedAt: run.startedAt.toISOString(),
    finishedAt: finishedAt.toISOString(),
    durationMs: finishedAt - run.startedAt,
    verdict,
    steps: run.steps,
    notes,
    findings: run.findings,
  };
  writeFileSync(path.join(run.dir, "findings.json"), JSON.stringify(payload, null, 2));
  writeFileSync(path.join(run.dir, "summary.md"), renderSummary(run, verdict, blocking));

  const stamp = finishedAt.toISOString();
  if (run.findings.length > 0) {
    appendFileSync(
      findingsPath,
      run.findings
        .map((finding) => JSON.stringify({ ...finding, runId: run.runId, stage: run.stage, at: stamp }))
        .join("\n") + "\n",
    );
  }
  appendFileSync(
    runsPath,
    JSON.stringify({
      runId: run.runId,
      stage: run.stage,
      at: stamp,
      durationMs: payload.durationMs,
      verdict,
      findings: run.findings.length,
      blocking: blocking.length,
      steps: run.steps.map((step) => ({ name: step.name, status: step.status })),
    }) + "\n",
  );

  // 只有真正跑过的工具才覆盖 state，跳过的保留旧结果。
  // commit 阶段只扫了暂存区，不能拿它覆盖全量结果。
  if (run.stage === "commit") return payload;

  const state = readState();
  const updated = { ...state, updatedAt: stamp, tools: { ...state.tools } };
  for (const step of run.steps) {
    if (!step.stateKey || step.status === "skip") continue;
    updated.tools[step.stateKey] = {
      runId: run.runId,
      stage: run.stage,
      at: stamp,
      findings: run.findings.filter((finding) => finding.tool === step.stateKey),
    };
  }
  writeFileSync(statePath, JSON.stringify(updated, null, 2));

  return payload;
}
