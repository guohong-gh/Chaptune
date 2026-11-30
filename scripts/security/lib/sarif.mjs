// 各工具输出 → 统一 findings 结构。

import { makeFinding, severityFromSemgrep } from "./policy.mjs";

export function fromSemgrepResults(results) {
  return (results ?? []).map((result) =>
    makeFinding({
      tool: "semgrep",
      ruleId: result.check_id ?? "semgrep",
      severity: severityFromSemgrep(result.extra?.severity),
      file: result.path ?? "",
      line: result.start?.line ?? 0,
      message: result.extra?.message ?? "",
      raw: result.extra?.metadata?.cwe,
    }),
  );
}

export function fromGitleaks(leaks) {
  return (leaks ?? []).map((leak) =>
    makeFinding({
      tool: "gitleaks",
      ruleId: leak.RuleID ?? "gitleaks",
      severity: "critical",
      file: leak.File ?? "",
      line: leak.StartLine ?? 0,
      message: `${leak.Description ?? "疑似密钥"}（报告已脱敏，不要粘贴真实值）`,
    }),
  );
}

export function fromCodeqlSarif(sarif) {
  const findings = [];
  for (const sarifRun of sarif?.runs ?? []) {
    const rules = sarifRun.tool?.driver?.rules ?? [];
    for (const result of sarifRun.results ?? []) {
      const rule = rules[result.ruleIndex ?? -1] ?? rules.find((item) => item.id === result.ruleId);
      const rawScore = Number(
        rule?.properties?.["security-severity"] ?? result.properties?.["security-severity"],
      );
      const level = result.level ?? rule?.defaultConfiguration?.level ?? "warning";
      const score =
        Number.isFinite(rawScore) && rawScore > 0
          ? rawScore
          : level === "error"
            ? 8
            : level === "warning"
              ? 5
              : 2;
      const location = result.locations?.[0]?.physicalLocation;
      const uri = location?.artifactLocation?.uri ?? "";
      findings.push(
        makeFinding({
          tool: "codeql",
          ruleId: result.ruleId ?? rule?.id ?? "codeql",
          score,
          file: decodeURIComponent(uri.replace(/^file:\/\//, "")),
          line: location?.region?.startLine ?? 0,
          message: result.message?.text ?? rule?.shortDescription?.text ?? "",
        }),
      );
    }
  }
  return findings;
}
