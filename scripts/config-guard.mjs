// 配置守卫：把「设计意图」变成可执行断言，避免同类问题再次回流。
//
// 覆盖四条（对应审查条目）：
//   1. F-01 / J-01：生产 CSP 不得出现 1420 开发源；devCsp 必须保留它们
//   2. A-06：前端源码不得再出现 dangerouslySetInnerHTML
//   3. F-08：capabilities 只开放 core:default
//
// 零依赖，读文件即可。由 scripts/local-check.mjs 调用。

import { readFileSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const repoRoot = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const problems = [];

function readJson(relative) {
  const absolute = path.join(repoRoot, relative);
  try {
    return JSON.parse(readFileSync(absolute, "utf8"));
  } catch (error) {
    problems.push(`${relative} 读取或解析失败：${error.message}`);
    return null;
  }
}

const config = readJson("src-tauri/tauri.conf.json");
if (config) {
  const security = config?.app?.security ?? {};
  const csp = typeof security.csp === "string" ? security.csp : "";
  const devCsp = typeof security.devCsp === "string" ? security.devCsp : "";

  if (csp.includes("1420")) {
    problems.push("生产 csp 仍含 1420 开发源（F-01/J-01 回流）");
  }
  for (const needle of [
    "http://127.0.0.1:1420",
    "http://localhost:1420",
    "ws://127.0.0.1:1420",
    "ws://localhost:1420",
  ]) {
    if (!devCsp.includes(needle)) {
      problems.push(`devCsp 缺少开发源 ${needle}（tauri dev 会白屏）`);
    }
  }
}

const capabilities = readJson("src-tauri/capabilities/default.json");
if (capabilities) {
  const permissions = Array.isArray(capabilities.permissions) ? capabilities.permissions : [];
  const extra = permissions.filter((permission) => permission !== "core:default");
  if (extra.length > 0) {
    problems.push(`capabilities 出现了 core:default 之外的权限：${extra.join(", ")}（F-08）`);
  }
}

const sourceDir = path.join(repoRoot, "src");
let offenders = [];
try {
  for (const entry of readdirSync(sourceDir, { recursive: true })) {
    const name = String(entry);
    if (!/\.(tsx?|jsx?)$/.test(name)) continue;
    const absolute = path.join(sourceDir, name);
    const text = readFileSync(absolute, "utf8");
    if (text.includes("dangerouslySetInnerHTML")) {
      offenders.push(path.relative(repoRoot, absolute));
    }
  }
} catch (error) {
  problems.push(`src 目录扫描失败：${error.message}`);
}
if (offenders.length > 0) {
  problems.push(`前端出现 dangerouslySetInnerHTML：${offenders.join(", ")}（A-06 回流）`);
}

if (problems.length > 0) {
  console.error("config guard failed:");
  for (const problem of problems) console.error(`  - ${problem}`);
  process.exit(1);
}

console.log("config guard passed: CSP 已按 dev/prod 分离，capabilities 仅 core:default，无 dangerouslySetInnerHTML");
