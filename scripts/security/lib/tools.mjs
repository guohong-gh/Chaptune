// 安全工具定位：优先 .security/bin（版本锁定、gitignore），再回落到 PATH。
// 工具缺失不报错，返回 available=false + 安装指引，由调用方决定跳过还是失败。

import path from "node:path";
import { existsSync } from "node:fs";
import { localBinDir, run, securityDir } from "./util.mjs";

const exe = (name) => (process.platform === "win32" ? `${name}.exe` : name);

function fromLocalBin(name) {
  const candidate = path.join(localBinDir, exe(name));
  return existsSync(candidate) ? candidate : null;
}

function probe(command, args) {
  const result = run(command, args, { timeout: 20000 });
  if (result.missing || result.status !== 0) return null;
  return (result.stdout || result.stderr).trim().split(/\r?\n/)[0];
}

/**
 * @returns {{available: boolean, command: string, baseArgs: string[], version: string|null, source: string, install: string}}
 */
export function resolveTool(spec) {
  const local = fromLocalBin(spec.name);
  if (local) {
    const version = probe(local, spec.versionArgs ?? ["--version"]);
    if (version) {
      return {
        available: true,
        command: local,
        baseArgs: [],
        version,
        source: "local",
        install: spec.install,
      };
    }
  }

  const version = probe(spec.command ?? spec.name, spec.versionArgs ?? ["--version"]);
  if (version) {
    return {
      available: true,
      command: spec.command ?? spec.name,
      baseArgs: [],
      version,
      source: "path",
      install: spec.install,
    };
  }

  for (const extra of spec.extra ?? []) {
    const candidate = path.isAbsolute(extra.command)
      ? extra.command
      : path.join(securityDir, extra.command);
    if (!existsSync(candidate)) continue;
    const extraVersion = probe(candidate, [...(extra.baseArgs ?? []), ...(spec.versionArgs ?? ["--version"])]);
    if (extraVersion) {
      return {
        available: true,
        command: candidate,
        baseArgs: extra.baseArgs ?? [],
        version: extraVersion,
        source: "project",
        install: spec.install,
      };
    }
  }

  if (spec.fallbackCommand) {
    const fallbackVersion = probe(spec.fallbackCommand, [...(spec.fallbackArgs ?? []), "--version"]);
    if (fallbackVersion) {
      return {
        available: true,
        command: spec.fallbackCommand,
        baseArgs: spec.fallbackArgs ?? [],
        version: fallbackVersion,
        source: "fallback",
        install: spec.install,
      };
    }
  }

  return {
    available: false,
    command: spec.command ?? spec.name,
    baseArgs: spec.fallbackArgs ?? [],
    version: null,
    source: "missing",
    install: spec.install,
  };
}

export const TOOL_SPECS = {
  gitleaks: {
    name: "gitleaks",
    versionArgs: ["version"],
    install:
      "下载 gitleaks >= 8.19 的 windows_x64 压缩包解压到 .security/bin/（或 winget install gitleaks）",
  },
  semgrep: {
    name: "semgrep",
    versionArgs: ["--version"],
    fallbackCommand: "python",
    fallbackArgs: ["-m", "semgrep"],
    extra: [
      { command: "venv/Scripts/semgrep.exe" },
      { command: "venv/Scripts/python.exe", baseArgs: ["-m", "semgrep"] },
      { command: "venv/bin/semgrep" },
      { command: "venv/bin/python", baseArgs: ["-m", "semgrep"] },
    ],
    install: "python -m pip install --user semgrep（或 pipx install semgrep）",
  },
  codeql: {
    name: "codeql",
    versionArgs: ["version", "--format=terse"],
    extra: [{ command: "bin/codeql/codeql.exe" }, { command: "bin/codeql/codeql" }],
    install:
      "下载 CodeQL CLI bundle 解压到 .security/bin/codeql/（约 1GB；开源仓库免费，闭源/商用需 GHAS）",
  },
  osvScanner: {
    name: "osv-scanner",
    versionArgs: ["--version"],
    install: "下载 osv-scanner release 到 .security/bin/（可选，缺失时用 OSV API 直连）",
  },
  cargoDeny: {
    name: "cargo-deny",
    versionArgs: ["--version"],
    install: "cargo install cargo-deny --locked（可选，夜间任务用）",
  },
  syft: {
    name: "syft",
    versionArgs: ["version"],
    install: "下载 syft release 到 .security/bin/（可选，生成 CycloneDX SBOM）",
  },
};

export function resolveAll(keys = Object.keys(TOOL_SPECS)) {
  const tools = {};
  for (const key of keys) {
    const spec = TOOL_SPECS[key];
    if (spec) tools[key] = resolveTool(spec);
  }
  return tools;
}
