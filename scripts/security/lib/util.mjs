// 安全扫描脚本的公共设施：路径、进程、参数、颜色。
// 零依赖，只用 Node 内置模块。

import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "..",
  "..",
  "..",
);

export const securityDir = path.join(repoRoot, ".security");
export const reportsDir = path.join(repoRoot, "security", "reports");
export const localBinDir = path.join(securityDir, "bin");

const useColor = process.stdout.isTTY && !process.env.NO_COLOR;
const paint = (code) => (text) => (useColor ? `\u001b[${code}m${text}\u001b[0m` : String(text));

export const color = {
  red: paint(31),
  green: paint(32),
  yellow: paint(33),
  cyan: paint(36),
  dim: paint(2),
  bold: paint(1),
};

export function parseArgs(argv) {
  const parsed = { _: [] };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (!arg.startsWith("--")) {
      parsed._.push(arg);
      continue;
    }
    const eq = arg.indexOf("=");
    if (eq > 0) {
      parsed[arg.slice(2, eq)] = arg.slice(eq + 1);
      continue;
    }
    const key = arg.slice(2);
    const next = argv[i + 1];
    if (next !== undefined && !next.startsWith("--")) {
      parsed[key] = next;
      i += 1;
    } else {
      parsed[key] = true;
    }
  }
  return parsed;
}

export function run(command, args = [], options = {}) {
  const result = spawnSync(command, args, {
    cwd: options.cwd ?? repoRoot,
    encoding: "utf8",
    timeout: options.timeout ?? 0,
    windowsHide: true,
    maxBuffer: options.maxBuffer ?? 256 * 1024 * 1024,
    env: { ...process.env, ...(options.env ?? {}) },
    shell: false,
  });
  return {
    ok: result.status === 0,
    status: result.status,
    stdout: result.stdout ?? "",
    stderr: result.stderr ?? "",
    missing: result.error?.code === "ENOENT",
    error: result.error,
  };
}

export function ensureDir(dir) {
  mkdirSync(dir, { recursive: true });
  return dir;
}

export function tail(text, lines = 12) {
  return String(text).trimEnd().split(/\r?\n/).slice(-lines).join("\n");
}

export function relative(file) {
  if (!file) return "";
  const absolute = path.isAbsolute(file) ? file : path.join(repoRoot, file);
  return path.relative(repoRoot, absolute).replaceAll("\\", "/");
}

export function fileExists(file) {
  return existsSync(file);
}

export function printBanner(title) {
  console.log(`\n${color.bold("== " + title + " ==")}`);
}

export function formatMs(ms) {
  if (ms < 1000) return `${ms}ms`;
  if (ms < 60000) return `${(ms / 1000).toFixed(1)}s`;
  return `${Math.floor(ms / 60000)}m${Math.round((ms % 60000) / 1000)}s`;
}
