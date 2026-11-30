// 依赖漏洞：npm lockfile + cargo metadata → OSV querybatch。
// 不依赖 osv-scanner 二进制；装了 osv-scanner 时由 scan.mjs 额外做交叉校验。

import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { makeFinding, severityFromOsv } from "./policy.mjs";
import { repoRoot, run } from "./util.mjs";

export function npmPackages() {
  const lockPath = path.join(repoRoot, "package-lock.json");
  if (!existsSync(lockPath)) return [];
  const lock = JSON.parse(readFileSync(lockPath, "utf8"));
  const seen = new Set();
  const packages = [];

  const add = (name, version, dev) => {
    if (!name || !version) return;
    const key = `${name}@${version}`;
    if (seen.has(key)) return;
    seen.add(key);
    packages.push({ name, version, dev: Boolean(dev), ecosystem: "npm" });
  };

  if (lock.packages) {
    const marker = "node_modules/";
    for (const [key, value] of Object.entries(lock.packages)) {
      if (!key || value?.link || !value?.version) continue;
      const index = key.lastIndexOf(marker);
      if (index < 0) continue;
      add(value.name ?? key.slice(index + marker.length), value.version, value.dev);
    }
  } else if (lock.dependencies) {
    const walk = (deps, dev) => {
      for (const [name, value] of Object.entries(deps ?? {})) {
        if (!value?.version) continue;
        add(name, value.version, dev);
        walk(value.dependencies, dev);
      }
    };
    walk(lock.dependencies, false);
  }
  return packages;
}

export function rustPackages() {
  const result = run(
    "cargo",
    [
      "metadata",
      "--format-version",
      "1",
      "--locked",
      "--filter-platform",
      "x86_64-pc-windows-msvc",
    ],
    { timeout: 180000 },
  );
  if (!result.ok) {
    return { packages: [], error: (result.stderr || result.stdout || "cargo metadata 失败").trim() };
  }
  const metadata = JSON.parse(result.stdout);
  const seen = new Set();
  const packages = [];
  for (const pkg of metadata.packages ?? []) {
    if (!pkg.source || !pkg.source.includes("crates.io-index")) continue;
    const key = `${pkg.name}@${pkg.version}`;
    if (seen.has(key)) continue;
    seen.add(key);
    packages.push({ name: pkg.name, version: pkg.version, ecosystem: "crates.io" });
  }
  return { packages, error: null };
}

function fixedVersion(vuln) {
  for (const affected of vuln.affected ?? []) {
    for (const range of affected.ranges ?? []) {
      for (const event of range.events ?? []) {
        if (event.fixed) return event.fixed;
      }
    }
  }
  return null;
}

function vulnerabilitySeverity(vuln) {
  const direct = vuln.database_specific?.severity;
  if (direct) return direct;
  for (const affected of vuln.affected ?? []) {
    if (affected.database_specific?.severity) return affected.database_specific.severity;
  }
  return "UNKNOWN";
}

function toFinding(vuln, pkg) {
  const fixed = fixedVersion(vuln);
  return makeFinding({
    tool: "deps",
    ruleId: vuln.id,
    severity: severityFromOsv(vulnerabilitySeverity(vuln)),
    file: pkg.ecosystem === "npm" ? "package-lock.json" : "Cargo.lock",
    line: 0,
    message: `${pkg.name}@${pkg.version}：${vuln.summary ?? "已知漏洞"}${fixed ? `（修复版本 ${fixed}）` : "（暂无修复版本）"}`,
    aliases: vuln.aliases ?? [],
    fixAvailable: Boolean(fixed),
  });
}

export async function auditPackages(packages, { batchSize = 100, timeoutMs = 30000 } = {}) {
  const findings = [];
  for (let index = 0; index < packages.length; index += batchSize) {
    const batch = packages.slice(index, index + batchSize);
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), timeoutMs);
    let payload;
    try {
      const response = await fetch("https://api.osv.dev/v1/querybatch", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          queries: batch.map((pkg) => ({
            package: { name: pkg.name, ecosystem: pkg.ecosystem },
            version: pkg.version,
          })),
        }),
        signal: controller.signal,
      });
      if (!response.ok) {
        throw new Error(`OSV ${response.status}: ${(await response.text()).slice(0, 200)}`);
      }
      payload = await response.json();
    } finally {
      clearTimeout(timer);
    }
    payload.results?.forEach((result, offset) => {
      for (const vuln of result.vulns ?? []) findings.push(toFinding(vuln, batch[offset]));
    });
  }
  return findings;
}

export function summarize(packages) {
  const npm = packages.filter((pkg) => pkg.ecosystem === "npm").length;
  const rust = packages.filter((pkg) => pkg.ecosystem === "crates.io").length;
  return `npm ${npm} 个包，crates ${rust} 个包`;
}
