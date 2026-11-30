// 严重度归一、例外清单解析、门禁判定。
// 例外文件是受限 YAML 子集（见 .security/exceptions.yaml 注释），不引入依赖。

export const SEVERITY_SCORE = {
  critical: 9.5,
  high: 8,
  moderate: 5,
  low: 2,
  unknown: 4,
};

export function severityFromScore(score) {
  if (!Number.isFinite(score)) return "unknown";
  if (score >= 9) return "critical";
  if (score >= 7) return "high";
  if (score >= 4) return "moderate";
  return "low";
}

export function severityFromSemgrep(text) {
  switch (String(text).toUpperCase()) {
    case "ERROR":
      return "high";
    case "WARNING":
      return "moderate";
    default:
      return "low";
  }
}

export function severityFromOsv(text) {
  const value = String(text ?? "").toUpperCase();
  if (value === "CRITICAL") return "critical";
  if (value === "HIGH") return "high";
  if (value === "MODERATE" || value === "MEDIUM") return "moderate";
  if (value === "LOW") return "low";
  return "unknown";
}

export function makeFinding(input) {
  const severity = input.severity ?? "unknown";
  const score = Number.isFinite(input.score) ? input.score : (SEVERITY_SCORE[severity] ?? 4);
  const finding = {
    tool: input.tool,
    ruleId: input.ruleId,
    severity: severityFromScore(score),
    score,
    file: (input.file ?? "").replaceAll("\\", "/"),
    line: Number(input.line ?? 0),
    message: String(input.message ?? "").replace(/\s+/g, " ").trim(),
    aliases: input.aliases ?? [],
    fixAvailable: Boolean(input.fixAvailable),
    raw: input.raw,
  };
  finding.fingerprint = `${finding.tool}|${finding.ruleId}|${finding.file}|${finding.line}`;
  return finding;
}

// --- 例外清单 -------------------------------------------------------------

function unquote(value) {
  const text = value.trim();
  if (
    (text.startsWith('"') && text.endsWith('"')) ||
    (text.startsWith("'") && text.endsWith("'"))
  ) {
    return text.slice(1, -1);
  }
  return text;
}

/**
 * 解析 .security/exceptions.yaml 的受限子集。
 * @returns {{items: Array<{id: string, reason: string, owner: string, expires: string, scope?: string}>, errors: string[]}}
 */
export function parseExceptions(text) {
  const items = [];
  const errors = [];
  let current = null;
  let inBlock = false;

  const push = () => {
    if (!current) return;
    const missing = ["id", "reason", "owner", "expires"].filter((key) => !current[key]);
    if (missing.length > 0) {
      errors.push(`例外缺少字段 ${missing.join("/")}：${JSON.stringify(current)}`);
    } else if (!/^\d{4}-\d{2}-\d{2}$/.test(current.expires)) {
      errors.push(`例外 ${current.id} 的 expires 不是 YYYY-MM-DD：${current.expires}`);
    } else {
      items.push(current);
    }
    current = null;
  };

  for (const rawLine of String(text).split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith("#")) continue;

    if (line === "exceptions:" || line === "exceptions: []") {
      push();
      inBlock = line === "exceptions:";
      continue;
    }
    if (!inBlock) {
      errors.push(`例外文件出现未知顶层内容：${line}`);
      continue;
    }
    if (line.startsWith("- ")) {
      push();
      current = {};
      const rest = line.slice(2).trim();
      if (rest) {
        const index = rest.indexOf(":");
        if (index > 0) current[rest.slice(0, index).trim()] = unquote(rest.slice(index + 1));
      }
      continue;
    }
    if (!current) {
      errors.push(`例外文件出现游离字段：${line}`);
      continue;
    }
    const index = line.indexOf(":");
    if (index <= 0) {
      errors.push(`例外文件字段格式错误：${line}`);
      continue;
    }
    current[line.slice(0, index).trim()] = unquote(line.slice(index + 1));
  }
  push();
  return { items, errors };
}

function globToRegExp(pattern) {
  const source = String(pattern).replaceAll("\\", "/");
  let out = "^";
  for (let i = 0; i < source.length; i += 1) {
    const char = source[i];
    if (char === "*") {
      if (source[i + 1] === "*") {
        out += ".*";
        i += 1;
        if (source[i + 1] === "/") i += 1;
      } else {
        out += "[^/]*";
      }
    } else if ("+^${}()|[]\\.".includes(char)) {
      out += `\\${char}`;
    } else {
      out += char;
    }
  }
  return new RegExp(`${out}$`);
}

export function globMatch(pattern, file) {
  return globToRegExp(pattern).test(String(file).replaceAll("\\", "/"));
}

export function exceptionMatches(item, finding) {
  const idHit =
    item.id === "*" ||
    item.id === finding.ruleId ||
    (finding.aliases ?? []).includes(item.id);
  if (!idHit) return false;
  if (!item.scope) return true;
  return globMatch(item.scope, finding.file);
}

export function isExpired(item, today = new Date()) {
  return new Date(`${item.expires}T23:59:59`) < today;
}

/** 把例外应用到 findings 上，返回带 disposition 的副本 */
export function applyExceptions(findings, exceptions, today = new Date()) {
  return findings.map((finding) => {
    // secret 不设例外：只要泄露，唯一解法是改代码/换密钥
    if (finding.tool === "gitleaks") return { ...finding, disposition: "blocked" };
    const hit = exceptions.find((item) => exceptionMatches(item, finding) && !isExpired(item, today));
    return { ...finding, disposition: hit ? `excepted:${hit.id}` : "open" };
  });
}

export function isBlocking(stage, finding) {
  if (stage === "commit") return finding.tool === "gitleaks" || finding.ruleId === "secret-file-name";
  if (stage === "push") return finding.score >= 7;
  if (stage === "release") return finding.score >= 7;
  return false;
}
