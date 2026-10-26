// Audit crates.io dependencies against the OSV database without installing
// cargo-audit or cargo-deny.
//
// Usage:
//   node scripts/rust-osv-audit.mjs
//   node scripts/rust-osv-audit.mjs --all-targets
//   node scripts/rust-osv-audit.mjs --platform x86_64-pc-windows-msvc
//
// The default is the Windows MVP target. Reports are written to the system
// temporary directory; only crate names/versions and advisory metadata are
// included, never cookies, tokens or signed media URLs.

import { execFileSync } from "node:child_process";
import { writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

const args = process.argv.slice(2);
const allTargets = args.includes("--all-targets");
const platformIndex = args.indexOf("--platform");
const platform = allTargets
  ? null
  : platformIndex >= 0
    ? args[platformIndex + 1]
    : "x86_64-pc-windows-msvc";

if (platformIndex >= 0 && !args[platformIndex + 1]) {
  console.error("--platform requires a target triple");
  process.exit(2);
}

const metadataArgs = ["metadata", "--format-version", "1", "--locked"];
if (platform) metadataArgs.push("--filter-platform", platform);

const metadata = JSON.parse(
  execFileSync("cargo", metadataArgs, {
    cwd: process.cwd(),
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  }),
);

const seen = new Set();
const packages = [];
for (const pkg of metadata.packages) {
  if (!pkg.source || !pkg.source.includes("crates.io-index")) continue;
  const key = `${pkg.name}@${pkg.version}`;
  if (seen.has(key)) continue;
  seen.add(key);
  packages.push({ name: pkg.name, version: pkg.version });
}

const vulnerabilities = [];
for (let i = 0; i < packages.length; i += 100) {
  const batch = packages.slice(i, i + 100);
  const response = await fetch("https://api.osv.dev/v1/querybatch", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      queries: batch.map((pkg) => ({
        package: { name: pkg.name, ecosystem: "crates.io" },
        version: pkg.version,
      })),
    }),
  });
  if (!response.ok) {
    throw new Error(
      `OSV querybatch failed: ${response.status} ${await response.text()}`,
    );
  }
  const payload = await response.json();
  payload.results.forEach((result, index) => {
    if (!result.vulns?.length) return;
    vulnerabilities.push({
      package: batch[index],
      vulns: result.vulns.map((vuln) => ({
        id: vuln.id,
        summary: vuln.summary ?? "",
        aliases: vuln.aliases ?? [],
        severity: vuln.database_specific?.severity ?? null,
      })),
    });
  });
}

const report = {
  checkedAt: new Date().toISOString(),
  ecosystem: "crates.io",
  platform,
  packagesChecked: packages.length,
  vulnerablePackages: vulnerabilities.length,
  vulnerabilities,
};
const output = path.join(
  tmpdir(),
  platform ? "chaptune-osv-rust.json" : "chaptune-osv-rust-all.json",
);
writeFileSync(output, JSON.stringify(report, null, 2));

console.log(
  `Rust OSV audit: platform=${platform ?? "all targets"} packages=${packages.length} vulnerable=${vulnerabilities.length}`,
);
for (const item of vulnerabilities) {
  console.log(
    `- ${item.package.name}@${item.package.version}: ${item.vulns.map((vuln) => vuln.id).join(", ")}`,
  );
}
console.log(`report=${output}`);
