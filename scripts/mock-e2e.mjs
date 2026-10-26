// Network-free full-chain E2E for S6 (T-36).
//
// Prerequisites (already present in the S5/S6 development environment):
//   - tauri-driver listening on 127.0.0.1:4444
//   - msedgedriver available to tauri-driver
//   - Vite dev server on 127.0.0.1:1420
//   - debug build with the mock feature:
//       cargo build -p chaptune --features mock-e2e
//
// Run:
//   node scripts/mock-e2e.mjs
//
// Optional env: TAURI_DRIVER_URL, CHAPTUNE_APP, MOCK_E2E_OUT, MOCK_E2E_RUNS.
//
// The app is started with --mock-e2e. That mode uses an in-memory store, an
// in-memory vault, a local mock adapter, and a generated silent WAV served from
// a loopback port. No Bilibili API, Cookie, signed URL, or media file is used.
// The probe keeps the audio element muted and volume=0.

import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";

const BASE = process.env.TAURI_DRIVER_URL ?? "http://127.0.0.1:4444";
const APP = path.resolve(process.env.CHAPTUNE_APP ?? "target/debug/chaptune.exe");
const OUT = path.resolve(
  process.env.MOCK_E2E_OUT ?? path.join("docs", "evidence", "s6-mock-e2e"),
);
const RUNS = Number(process.env.MOCK_E2E_RUNS ?? "3");
const SLEEP_MS = 250;

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function chaptuneProcessCount() {
  try {
    const output = execFileSync(
      "powershell.exe",
      ["-NoProfile", "-Command", "@(Get-Process chaptune -ErrorAction SilentlyContinue).Count"],
      { encoding: "utf8", timeout: 10000 },
    );
    return Number(output.trim());
  } catch {
    return -1;
  }
}

async function closeApp() {
  if (chaptuneProcessCount() === 0) return true;
  try {
    execFileSync(
      "powershell.exe",
      [
        "-NoProfile",
        "-Command",
        "$p = Get-Process chaptune -ErrorAction SilentlyContinue | Select-Object -First 1; if ($p) { $p.CloseMainWindow() | Out-Null }",
      ],
      { timeout: 10000 },
    );
  } catch {
    // PowerShell returns exit code 1 when Get-Process finds nothing. The
    // process-count loop below is the source of truth.
  }
  for (let attempt = 0; attempt < 15; attempt += 1) {
    await sleep(500);
    if (chaptuneProcessCount() === 0) return true;
  }
  return false;
}

async function wd(method, requestPath, body) {
  const response = await fetch(`${BASE}${requestPath}`, {
    method,
    headers: { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const text = await response.text();
  let payload;
  try {
    payload = text ? JSON.parse(text) : {};
  } catch {
    payload = { raw: text };
  }
  if (!response.ok) {
    throw new Error(`${method} ${requestPath} -> ${response.status}: ${text}`);
  }
  return payload.value;
}

async function execute(sessionId, script) {
  return wd("POST", `/session/${sessionId}/execute/sync`, {
    script,
    args: [],
  });
}

async function waitFor(sessionId, description, script, timeoutMs = 30000) {
  const deadline = Date.now() + timeoutMs;
  let last;
  while (Date.now() < deadline) {
    last = await execute(sessionId, script);
    if (last) return last;
    await sleep(SLEEP_MS);
  }
  throw new Error(`timeout waiting for ${description}; last=${JSON.stringify(last)}`);
}

async function screenshot(sessionId) {
  const value = await wd("GET", `/session/${sessionId}/screenshot`);
  if (typeof value !== "string") throw new Error("screenshot payload missing");
  return Buffer.from(value, "base64");
}

function logLinesSince(startedAt) {
  const logPath = path.join(
    process.env.APPDATA ?? "",
    "com.chaptune.app",
    "logs",
    "chaptune.log",
  );
  try {
    return readFileSync(logPath, "utf8")
      .split(/\r?\n/)
      .filter((line) => line >= startedAt);
  } catch {
    return [];
  }
}

async function runOnce(runNumber) {
  const startedAt = new Date().toISOString();
  const result = {
    run: runNumber,
    startedAt,
    ok: false,
  };
  let sessionId;
  try {
    if ((await closeApp()) === false) {
      throw new Error("could not close a previous chaptune process");
    }
    const created = await wd("POST", "/session", {
      capabilities: {
        alwaysMatch: {
          "tauri:options": {
            application: APP,
            args: ["--mock-e2e"],
          },
        },
      },
    });
    sessionId = created.sessionId;
    result.sessionId = sessionId;

    await waitFor(
      sessionId,
      "app ready",
      `return document.readyState === "complete" && !!document.querySelector("#video-url");`,
    );
    await waitFor(
      sessionId,
      "mock runtime",
      `const text = document.body.innerText;
       return text.includes("本地播放服务就绪") || text.includes("本地播放服务不可用");`,
    );
    result.proxyAvailable = await execute(
      sessionId,
      `const dot = document.querySelector(".status-dot");
       return !!dot && dot.classList.contains("status-dot--on");`,
    );
    if (!result.proxyAvailable) throw new Error("local proxy is not available");

    await execute(
      sessionId,
      `const input = document.querySelector("#video-url");
       const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set;
       setter.call(input, "https://www.bilibili.com/video/BV1MOCK");
       input.dispatchEvent(new Event("input", { bubbles: true }));
       input.closest("form").querySelector("button[type=submit]").click();
       return "submitted";`,
    );
    result.trackCount = await waitFor(
      sessionId,
      "mock tracks",
      `return document.querySelectorAll(".track-row").length === 3 ? 3 : 0;`,
      15000,
    );
    if (await execute(sessionId, `return !!document.querySelector(".error-banner");`)) {
      throw new Error("parse error banner appeared");
    }

    await execute(
      sessionId,
      `const audio = document.querySelector("audio");
       if (audio) { audio.muted = true; audio.volume = 0; }
       document.querySelector(".track-row").click();
       return "clicked";`,
    );
    result.firstPlay = await waitFor(
      sessionId,
      "first track playing muted",
      `const a = document.querySelector("audio");
       const active = document.querySelector(".track-row--active");
       return !!a && !!active && a.muted === true && a.volume === 0 &&
         !a.paused && a.readyState >= 2 && a.currentTime > 0;`,
      20000,
    );
    if (await execute(sessionId, `return !!document.querySelector(".error-banner");`)) {
      throw new Error("playback error banner appeared");
    }

    await execute(
      sessionId,
      `const a = document.querySelector("audio");
       if (!a) return "missing";
       a.currentTime = 1.5;
       return a.currentTime;`,
    );
    result.seek = await waitFor(
      sessionId,
      "seek ready",
      `const a = document.querySelector("audio");
       return !!a && !a.error && a.readyState >= 2 && a.currentTime >= 1.4;`,
      15000,
    );

    result.autoNext = await waitFor(
      sessionId,
      "auto-next to second track",
      `const rows = document.querySelectorAll(".track-row");
       const a = document.querySelector("audio");
       return rows.length === 3 &&
         rows[1].classList.contains("track-row--active") &&
         !!a && !a.paused && a.currentTime >= 3.0;`,
      20000,
    );

    await execute(
      sessionId,
      `const rows = document.querySelectorAll(".track-row");
       if (rows.length < 3) return "missing";
       rows[2].click();
       return "clicked";`,
    );
    result.thirdTrack = await waitFor(
      sessionId,
      "third track playing muted",
      `const rows = document.querySelectorAll(".track-row");
       const a = document.querySelector("audio");
       return rows.length === 3 &&
         rows[2].classList.contains("track-row--active") &&
         !!a && a.muted === true && a.volume === 0 &&
         !a.paused && a.readyState >= 2 && a.currentTime >= 6.0;`,
      20000,
    );
    result.muted = await execute(
      sessionId,
      `const a = document.querySelector("audio");
       return !!a && a.muted === true && a.volume === 0;`,
    );
    result.errorBanner = await execute(
      sessionId,
      `return !!document.querySelector(".error-banner");`,
    );

    mkdirSync(OUT, { recursive: true });
    writeFileSync(path.join(OUT, `run-${runNumber}.png`), await screenshot(sessionId));
    result.closed = await closeApp();
    if (!result.closed) throw new Error("chaptune process still running after close");
    await sleep(1000);
    const lines = logLinesSince(startedAt);
    result.mockReady = lines.some((line) => line.includes('event="mock_e2e_ready"'));
    result.mockMediaServed = lines.filter((line) =>
      line.includes('event="mock_media_served"'),
    ).length;
    result.shutdownComplete = lines.some((line) =>
      line.includes('event="shutdown_complete"'),
    );
    result.proxyFailures = lines.filter(
      (line) =>
        line.includes('event="proxy_upstream_failed"') ||
        line.includes('event="proxy_body_error"'),
    ).length;
    result.secretPatterns = lines.filter(
      (line) =>
        line.includes("SESSDATA") ||
        line.includes("bili_jct") ||
        line.includes("Authorization"),
    ).length;
    result.logLineCount = lines.length;
    result.ok =
      result.trackCount === 3 &&
      result.firstPlay === true &&
      result.seek === true &&
      result.autoNext === true &&
      result.thirdTrack === true &&
      result.muted === true &&
      result.errorBanner === false &&
      result.mockReady === true &&
      result.mockMediaServed >= 1 &&
      result.shutdownComplete === true &&
      result.proxyFailures === 0 &&
      result.secretPatterns === 0;
    return result;
  } catch (error) {
    result.error = String(error);
    result.closed = await closeApp();
    return result;
  } finally {
    if (sessionId) {
      try {
        await wd("DELETE", `/session/${sessionId}`);
      } catch {
        // The app may already be gone after WM_CLOSE.
      }
    }
  }
}

const results = [];
for (let run = 1; run <= RUNS; run += 1) {
  const result = await runOnce(run);
  results.push(result);
  console.log(JSON.stringify(result));
  if (!result.ok) break;
}
mkdirSync(OUT, { recursive: true });
const summary = {
  startedAt: new Date().toISOString(),
  app: APP,
  runs: results,
  passed: results.filter((result) => result.ok).length,
  expected: RUNS,
  ok: results.length === RUNS && results.every((result) => result.ok),
};
writeFileSync(path.join(OUT, "summary.json"), JSON.stringify(summary, null, 2));
console.log(JSON.stringify(summary, null, 2));
if (!summary.ok) process.exitCode = 1;
