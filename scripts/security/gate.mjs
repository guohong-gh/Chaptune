// release gate：聚合 state.json 里各工具的最新结果，套例外清单，按严重度判定。

import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { applyExceptions, parseExceptions } from "./lib/policy.mjs";
import { readState } from "./lib/store.mjs";
import { securityDir } from "./lib/util.mjs";

export const EXCEPTIONS_PATH = path.join(securityDir, "exceptions.yaml");
export const REQUIRED_TOOLS = ["gitleaks", "semgrep", "deps"];

export function loadExceptions() {
  if (!existsSync(EXCEPTIONS_PATH)) return { items: [], errors: [] };
  return parseExceptions(readFileSync(EXCEPTIONS_PATH, "utf8"));
}

export function evaluateGate({ requiredTools = REQUIRED_TOOLS, maxAgeDays = 7, today = new Date() } = {}) {
  const state = readState();
  const { items, errors } = loadExceptions();
  const missing = [];
  const stale = [];
  const notes = [...errors];
  const collected = [];

  for (const key of requiredTools) {
    const entry = state.tools[key];
    if (!entry) {
      missing.push(key);
      continue;
    }
    const ageDays = (today - new Date(entry.at)) / 86400000;
    if (ageDays > maxAgeDays) stale.push(`${key}（${ageDays.toFixed(1)} 天前）`);
    collected.push(...(entry.findings ?? []));
  }
  for (const [key, entry] of Object.entries(state.tools)) {
    if (requiredTools.includes(key)) continue;
    collected.push(...(entry.findings ?? []));
  }

  const seen = new Set();
  const unique = [];
  for (const finding of collected) {
    if (seen.has(finding.fingerprint)) continue;
    seen.add(finding.fingerprint);
    unique.push(finding);
  }

  const findings = applyExceptions(unique, items, today);
  const blocked = findings.filter(
    (finding) => finding.disposition === "blocked" || (finding.disposition === "open" && finding.score >= 7),
  );
  const excepted = findings.filter((finding) => finding.disposition.startsWith("excepted"));
  const expired = items
    .filter((item) => new Date(`${item.expires}T23:59:59`) < today)
    .map((item) => `${item.id}（${item.expires} 到期）`);

  return { findings, blocked, excepted, missing, stale, expired, notes, errors, exceptions: items };
}
