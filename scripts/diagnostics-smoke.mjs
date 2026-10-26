// No-install runtime check for Cookie scoping and the diagnostic log.
//
// Prerequisites (already present in the S5 development environment):
//   - tauri-driver listening on 127.0.0.1:4444
//   - msedgedriver available to tauri-driver
//   - a release build at target/release/chaptune.exe
//
// Run:
//   $env:CHAPTUNE_APP = "target\release\chaptune.exe"
//   node scripts/diagnostics-smoke.mjs
//
// This script imports a fixed fake sentinel Cookie, never a real account
// Cookie. It aborts if the app already has a stored Cookie, so it cannot
// overwrite or clear a real credential. It checks that the API requests carry
// the fake Cookie while the media upstream request does not, then clears the
// fake Cookie. It prints only host/status/boolean diagnostic lines, never the
// Cookie value or a signed media URL.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import path from "node:path";

const BASE = process.env.TAURI_DRIVER_URL ?? "http://127.0.0.1:4444";
const APP = path.resolve(process.env.CHAPTUNE_APP ?? "target/release/chaptune.exe");
const BV = process.env.CHAPTUNE_BV ?? "BV1Xdnc6jEbL";
const FAKE_COOKIE = "SESSDATA=diagnostic-sentinel-20261026";
const SLEEP_MS = 250;

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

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
  return wd("POST", `/session/${sessionId}/execute/sync`, { script, args: [] });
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

function closeApp() {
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
    // The app may already be closed.
  }
}

async function clearFakeCookie(sessionId) {
  if (!sessionId) return;
  try {
    await execute(
      sessionId,
      `const clear = [...document.querySelectorAll("button")].find((b) => b.textContent.trim() === "清除");
       if (clear && !clear.disabled) clear.click();
       return "clear-requested";`,
    );
    await sleep(1000);
  } catch {
    // Best effort; the app close path also clears process state.
  }
}

let sessionId;
let importedFakeCookie = false;
const startedAt = new Date().toISOString();
try {
  closeApp();
  await sleep(1000);
  const created = await wd("POST", "/session", {
    capabilities: {
      alwaysMatch: {
        "tauri:options": {
          application: APP,
          args: ["--diagnostics"],
        },
      },
    },
  });
  sessionId = created.sessionId;

  await waitFor(
    sessionId,
    "app ready",
    `return document.readyState === "complete" && document.body.innerText.includes("聆章")`,
  );
  await waitFor(
    sessionId,
    "auth status",
    `const text = document.body.innerText;
     return text.includes("未导入 Cookie") || text.includes("已登录 B 站账号") || text.includes("Cookie 已保存");`,
  );

  const authText = await execute(sessionId, "return document.body.innerText");
  if (!authText.includes("未导入 Cookie")) {
    throw new Error(
      "检测到应用里已有 Cookie。请先在应用里点击“清除”，再运行本测试；本测试不会覆盖或清除真实 Cookie。",
    );
  }

  importedFakeCookie = true;
  await execute(
    sessionId,
    `const area = document.querySelector("#cookie-input");
     if (!area) return "missing cookie input";
     const setter = Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype, "value").set;
     setter.call(area, ${JSON.stringify(FAKE_COOKIE)});
     area.dispatchEvent(new Event("input", { bubbles: true }));
     area.closest("form").querySelector("button[type=submit]").click();
     return "submitted";`,
  );
  await waitFor(
    sessionId,
    "fake cookie saved",
    `return document.body.innerText.includes("Cookie 已保存")`,
  );

  await execute(
    sessionId,
    `const input = document.querySelector("#video-url");
     const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set;
     setter.call(input, "https://www.bilibili.com/video/${BV}");
     input.dispatchEvent(new Event("input", { bubbles: true }));
     input.closest("form").querySelector("button[type=submit]").click();
     return "submitted";`,
  );
  await waitFor(
    sessionId,
    "tracks",
    `return document.querySelectorAll(".track-row").length > 0`,
    45000,
  );
  await execute(
    sessionId,
    `const audio = document.querySelector("audio");
     if (audio) { audio.muted = true; audio.volume = 0; }
     document.querySelector(".track-row").click();
     return "clicked";`,
  );
  await waitFor(
    sessionId,
    "muted audio playing",
    `const a = document.querySelector("audio");
     return !!a && a.muted && !a.paused && a.readyState >= 2 && a.currentTime > 0;`,
    30000,
  );

  await clearFakeCookie(sessionId);
  await waitFor(
    sessionId,
    "fake cookie cleared",
    `return document.body.innerText.includes("未导入 Cookie")`,
    15000,
  );
  importedFakeCookie = false;
} catch (error) {
  console.error(String(error));
  process.exitCode = 1;
} finally {
  if (importedFakeCookie) {
    await clearFakeCookie(sessionId);
  }
  // Close through WM_CLOSE first so the normal shutdown/cache-cleanup path
  // runs; the WebDriver DELETE endpoint can bypass that path.
  closeApp();
  await sleep(2000);
  if (sessionId) {
    try {
      await wd("DELETE", `/session/${sessionId}`);
    } catch {
      // The session may already be gone.
    }
  }
  await sleep(1000);
}

const logPath = path.join(
  process.env.APPDATA,
  "com.chaptune.app",
  "logs",
  "chaptune.log",
);
let lines = [];
try {
  lines = readFileSync(logPath, "utf8")
    .split(/\r?\n/)
    .filter((line) => line >= startedAt)
    .filter(
      (line) =>
        line.includes('event="diag_api_') || line.includes('event="diag_media_'),
    );
} catch (error) {
  console.error(`无法读取诊断日志：${logPath} (${String(error)})`);
  process.exitCode = 1;
}

console.log("--- diagnostic lines ---");
for (const line of lines) console.log(line);

const apiWithCookie = lines.filter(
  (line) => line.includes("diag_api_") && line.includes("cookie_present=true"),
);
const mediaWithUpstreamCookie = lines.filter(
  (line) => line.includes("diag_media_") && line.includes("upstream_cookie_present=true"),
);
const mediaWithClientCookie = lines.filter(
  (line) => line.includes("diag_media_") && line.includes("client_cookie_present=true"),
);
const mediaSeen = lines.some((line) => line.includes("diag_media_"));
const secretLeak = lines.some(
  (line) =>
    line.includes("SESSDATA") ||
    line.includes("diagnostic-sentinel-20261026") ||
    line.includes("bili_jct"),
);
const ok =
  apiWithCookie.length > 0 &&
  mediaSeen &&
  mediaWithUpstreamCookie.length === 0 &&
  mediaWithClientCookie.length === 0 &&
  !secretLeak;

console.log("--- assertions ---");
console.log(
  JSON.stringify(
    {
      apiCookieTrue: apiWithCookie.length > 0,
      mediaSeen,
      mediaUpstreamCookieFalse: mediaWithUpstreamCookie.length === 0,
      mediaClientCookieFalse: mediaWithClientCookie.length === 0,
      noSecretInDiagnosticLines: !secretLeak,
      lineCount: lines.length,
      ok,
    },
    null,
    2,
  ),
);
if (!ok) process.exitCode = 1;
