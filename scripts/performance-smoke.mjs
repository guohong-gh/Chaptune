// Windows local performance smoke for Chaptune.
//
// Prerequisites (already present in the S5 development environment):
//   - tauri-driver listening on 127.0.0.1:4444
//   - msedgedriver on PATH or configured by tauri-driver
//   - a release build at target/release/chaptune.exe (recommended), or a debug
//     build plus a running Vite dev server
//
// Run:
//   $env:CHAPTUNE_APP = "target\release\chaptune.exe"
//   node scripts/performance-smoke.mjs
//
// Optional env:
//   TAURI_DRIVER_URL, CHAPTUNE_APP, CHAPTUNE_BV, PERF_OUT
//
// The probe is always muted. It closes the app through WM_CLOSE so normal
// shutdown/cache cleanup runs. It is a local baseline, not an S6
// reference-machine p95 sign-off.

import { execFileSync } from "node:child_process";
import { writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

const BASE = process.env.TAURI_DRIVER_URL ?? "http://127.0.0.1:4444";
const APP = path.resolve(process.env.CHAPTUNE_APP ?? "target/debug/chaptune.exe");
const BV = process.env.CHAPTUNE_BV ?? "BV1Xdnc6jEbL";
const OUT = process.env.PERF_OUT ?? path.join(tmpdir(), "chaptune-perf.json");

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
    return false;
  }
  for (let attempt = 0; attempt < 10; attempt += 1) {
    await sleep(1000);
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
    await sleep(250);
  }
  throw new Error(`timeout waiting for ${description}; last=${JSON.stringify(last)}`);
}

const result = {
  startedAt: new Date().toISOString(),
  app: APP,
  video: BV,
  metrics: {},
};

let sessionId;
try {
  await closeApp();
  const createStarted = performance.now();
  const created = await wd("POST", "/session", {
    capabilities: {
      alwaysMatch: {
        "tauri:options": { application: APP },
      },
    },
  });
  sessionId = created.sessionId;
  result.sessionId = sessionId;

  await waitFor(
    sessionId,
    "app ready",
    `return document.readyState === "complete" && document.body.innerText.includes("聆章")`,
  );
  await waitFor(
    sessionId,
    "runtime ready",
    `return document.body.innerText.includes("本地播放服务就绪")`,
  );
  result.metrics.startupMs = Math.round(performance.now() - createStarted);

  await execute(
    sessionId,
    `const input = document.querySelector("#video-url");
     if (!input) return "missing input";
     const button = input.closest("form")?.querySelector("button[type=submit]");
     window.__chaptunePerfParse = { start: performance.now(), busySeen: false, done: null };
     if (button) {
       const observer = new MutationObserver(() => {
         if (button.disabled) {
           window.__chaptunePerfParse.busySeen = true;
         } else if (window.__chaptunePerfParse.busySeen && window.__chaptunePerfParse.done === null) {
           window.__chaptunePerfParse.done = performance.now();
           observer.disconnect();
         }
       });
       observer.observe(button, { attributes: true, childList: true, subtree: true });
     }
     const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set;
     setter.call(input, "https://www.bilibili.com/video/${BV}");
     input.dispatchEvent(new Event("input", { bubbles: true }));
     const form = input.closest("form");
     if (!form) return "missing form";
     form.querySelector("button[type=submit]").click();
     return "submitted";`,
  );
  await waitFor(
    sessionId,
    "parse complete",
    `const p = window.__chaptunePerfParse;
     const button = document.querySelector(".url-form button[type=submit]");
     const elapsed = p ? performance.now() - p.start : 0;
     return !!p && (p.done !== null ||
       (!p.busySeen && elapsed > 1000 && button && !button.disabled));`,
    45000,
  );
  const trackCount = await waitFor(
    sessionId,
    "tracks",
    `return document.querySelectorAll(".track-row").length`,
    45000,
  );
  result.trackCount = trackCount;
  await sleep(300);
  const parseTiming = await execute(
    sessionId,
    `const p = window.__chaptunePerfParse;
     if (!p) return null;
     return { busySeen: p.busySeen, parseMs: p.done === null ? null : Math.round(p.done - p.start) };`,
  );
  result.parseTiming = parseTiming;
  if (parseTiming && typeof parseTiming.parseMs === "number") {
    result.metrics.parseMs = parseTiming.parseMs;
  }

  const playStarted = performance.now();
  await execute(
    sessionId,
    `const audio = document.querySelector("audio");
     if (audio) { audio.muted = true; audio.volume = 0; }
     const first = document.querySelector(".track-row");
     if (!first) return "missing track";
     first.click();
     return "clicked";`,
  );
  await waitFor(
    sessionId,
    "audio playing",
    `const a = document.querySelector("audio");
     return !!a && !a.paused && a.readyState >= 2 && a.currentTime > 0 && a.muted && a.volume === 0;`,
    30000,
  );
  result.metrics.firstFrameMs = Math.round(performance.now() - playStarted);

  const seekStarted = performance.now();
  const seekTarget = await execute(
    sessionId,
    `const a = document.querySelector("audio");
     if (!a) return null;
     const target = Math.min(20, Math.max(1, a.duration - 1));
     a.currentTime = target;
     return target;`,
  );
  await waitFor(
    sessionId,
    "seek ready",
    `const a = document.querySelector("audio");
     return !!a && !a.error && a.readyState >= 2 && a.currentTime >= 19.5;`,
    30000,
  );
  result.metrics.seekMs = Math.round(performance.now() - seekStarted);
  result.seekTarget = seekTarget;

  const source = await execute(
    sessionId,
    `const a = document.querySelector("audio");
     return a ? a.src : null;`,
  );
  if (source) {
    const rangeStarted = performance.now();
    try {
      const response = await fetch(source, {
        headers: { Range: "bytes=0-1023" },
      });
      const body = await response.arrayBuffer();
      result.metrics.proxyRangeMs = Math.round(performance.now() - rangeStarted);
      result.proxyRange = {
        status: response.status,
        contentRange: response.headers.get("content-range"),
        contentLength: response.headers.get("content-length"),
        bytes: body.byteLength,
      };
    } catch {
      // Never persist the signed media URL or a fetch error containing it.
      result.proxyRange = { error: "range_fetch_failed" };
    }
  }

  result.metrics.muted = await execute(
    sessionId,
    `const a = document.querySelector("audio");
     return !!a && a.muted === true && a.volume === 0;`,
  );

  result.closed = await closeApp();
  if (!result.closed) result.closeError = "chaptune process still running";

  result.finishedAt = new Date().toISOString();
  writeFileSync(OUT, JSON.stringify(result, null, 2));
  console.log(JSON.stringify(result, null, 2));
} catch (error) {
  result.error = String(error);
  result.closed = await closeApp();
  if (!result.closed) result.closeError = "chaptune process still running";
  writeFileSync(OUT, JSON.stringify(result, null, 2));
  console.error(JSON.stringify(result, null, 2));
  process.exitCode = 1;
}
