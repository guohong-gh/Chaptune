# Changelog

All notable changes to Chaptune are documented here.

## [Unreleased]

### Added

- Windows desktop shell (Tauri 2 + React/TypeScript) with single-window Chinese UI.
- Bilibili BV URL parsing, metadata, official chapter and page fallback.
- Highest-bandwidth AAC/fMP4 DASH audio selection without requesting video media.
- Local random-port stream proxy with capability tokens, Range/HEAD/416, CORS, cancellation, first-byte timeout and upstream status events.
- SQLite metadata/settings with migrations, transactional track replacement and read-only `STORAGE_ERROR` fallback.
- Optional Cookie/SESSDATA storage in Windows Credential Manager, with redacted logs.
- Player state machine, seek, auto-next, previous/next, volume, persisted auto-next setting.
- WebView2 media-cache cleanup on startup and normal exit.
- Frontend and Rust unit/integration tests, coverage thresholds, local verification script, README and packaging configuration.
- Local NSIS and zh-CN MSI installers with unsigned-build notes.
- S5 implementation report with task/test evidence and CR-02 status.
- S6 local performance harness, 10-minute soak evidence, no-media scan, and dependency-audit notes.
- No-install diagnostics mode (`--diagnostics`, `scripts/run-diagnostics.cmd`, `scripts/show-diagnostics.cmd`) that logs hosts/status/Range/Cookie-presence booleans and nav `is_login` without Cookie values or signed URLs, plus a fake-Cookie cross-domain sentinel smoke script.
- Debug-only mock full-chain E2E (`--features mock-e2e`, `scripts/mock-e2e.mjs`) with in-memory store/vault, mock adapter, loopback silent WAV server, MIME propagation and 3-run evidence writer; no real network, Cookie or media file.
- Official `backupUrl` CDN preference when playurl `baseUrl` is mcdn, with ordered proxy fallback on 5xx/network failure to reduce seek tail latency.
- Local favorites, playlists, playlist reordering and segment display-name rename, backed by SQLite schema v2 metadata snapshots; reparse reconciliation preserves matches and marks missing segments unavailable.
- Queue-aware auto-next from the video, favorites or playlist view, without prefetching the next track.
- Account-scoped browse entries: following (user list, then their space videos), favorite folders, watch later and history; each paginated, click-to-play without leaving the current view; no recommendation feed.
- Always-on-top window with a sidebar toggle, system tray (show / toggle top / quit, double-click restore), hide-on-close and a single-instance lock.
- Optional lightweight covers (`@160w` thumbnails, lazy, toggleable) so the resident window stays cheap.
- Account center page opened from a sidebar avatar card: nickname, UID, avatar, login state, last check time, availability of the four account sources, and cookie management in one place; the profile is cached for five minutes and falls back to the last result when a refresh fails.
- Tray topmost state as a checkable menu item ("窗口置顶") with a tooltip that reports 置顶中 / 未置顶 and stays in sync with the in-app switch.
- Light visual refresh in the ElevenLabs key: pure-white surfaces, warm stone fills, 500-weight headings with negative tracking, pill buttons/inputs, near-zero shadows; teal is reserved for playing/active/available states and coral is demoted to a rare accent. Sidebar nav now scrolls internally and the parse-history list keeps a 140 px floor, so it is no longer crushed at a 760 px window height; the four account-source entries sit in a 2×2 grid.
- Close-request prompt ("收进托盘 / 退出程序 / 取消") with a remember-my-choice checkbox persisted in localStorage; the Rust window close handler forwards the request to the frontend, which decides whether to hide or exit.
- Playback-rate menu (0.5× / 1× / 1.25× / 1.5× / 2× / 2.5× / 3×) applied to the audio element and remembered across sessions.
- Range sliders fill the elapsed/lowered portion in teal instead of leaving the left side blank.
- Playback stall handling: `pause` / `playing` / `waiting` / `stalled` events now sync the UI phase, an unexpected pause is re-played once buffered, and a watchdog labels 3 s of no progress as "缓冲中…" and nudges the position after 8 s to re-trigger a Range request; the last 40 playback events are kept in `chaptune.playbackTrace` for diagnosis.
- New "CH." circular wordmark as the product logo: window/taskbar/tray icon set generated from a white-disc variant (`assets/logo-icon.png`) via `npx tauri icon`; the header badge drops the black tile entirely and renders only the cropped "CH." wordmark (`src/assets/logo.png`) as a transparent thin mark at 84% ink (#333 on white).
- Bilibili QR sign-in in the account center: passport `generate`/`poll`, four polling states (pending / scanned / expired / confirmed), https-only QR payloads, and automatic cookie write (`SESSDATA`/`bili_jct`/`DedeUserID`) into Windows Credential Manager without returning credentials over IPC; manual cookie import remains.
- Stream proxy read-ahead: each token keeps a 32 MB rolling byte window and, when the client's buffer cancels a response, prefetches the next 8 MB in the background so the following Range request is served locally without a CDN handshake; the audio element now uses `preload="auto"` so WebView2 buffers ahead.
- Cross-source watch history (CR-11): SQLite schema v3 adds `watch_records` keyed by bvid + page, merging Bilibili web history (recent 1–10 pages, one-hour throttle) with in-app playback progress; history view groups by 今天/昨天/更早, shows 「看到 12:34 / 共 43:21」 + progress bar + 网页端/软件内 tag, and resumes from the recorded position; UP space view shows 「听过 N 个」, per-item progress and a 「我听过的」 tab. Four new commands (`sync_watch_history`, `list_watch_records`, `list_watch_records_by_mid`, `record_playback_progress`); progress reports every 5 s and on pause/track-change/exit.
- Progress write-back to Bilibili (CR-12): `POST /x/v2/history/report` (`aid` + `cid` + `progress` + `csrf` from `bili_jct`) every 60 s while playing, plus an immediate flush on pause, track change and app exit (exit waits at most 5 s). Only forward progress is written: positions below the furthest recorded position (including the web-side maximum) are skipped. Failures are logged (`history_report_failed` / `history_report_skipped`) and never surface as a UI error; local watch records remain authoritative.
- Local resource dashboard (CR-13): a 「运行状态」 page in the sidebar samples the Chaptune process tree (main process plus WebView2 children) once a second through `sysinfo`: normalized CPU, working-set memory with system share, disk read/write rates, process count and uptime, plus 60-second sparklines. Page-hidden sampling is skipped, pause/resume is available, and command failures keep the last sample with a retry action. Network and GPU are explicitly out of scope.

### Fixed

- Opening a UP from the history view's 「按 UP 查看」 list changed the heading but kept rendering the global history list, so 「投稿 / 我听过的」 tabs appeared to do nothing. The history branch now yields to the UP space view whenever a user is selected.

- The stream proxy's activity guard was dropped the moment the handler returned, so the token counted as idle while its body was still streaming; the 30 s cleanup then cancelled it and the audio stopped every 80–90 s. The guard now lives as long as the response body.
- Old `timeupdate` handlers can no longer advance more than one track.
- Stale media error events no longer clear the newly active stream.
- Upstream `Retry-After` is forwarded on 429 responses.
- Stream-error handling releases the token and clears the media source.
- Empty `SESSDATA=` values are rejected instead of being stored as a credential.
- Media proxy uses HTTP/1.1 and TCP no-delay to avoid intermittent Bilibili CDN HTTP/2 stream resets/stalls.
- Streaming downloads no longer use a 120 s whole-request timeout: `reqwest` timeouts cover the full body, so a long stream was cut mid-playback and looked like a sudden pause; the client now only bounds per-read gaps (`read_timeout`), leaving slow connections to recover.
- Playback rate was display-only after a restart: `audio.load()` resets `playbackRate` to `defaultPlaybackRate`, so the remembered 1.5× showed in the UI while the stream played at 1×. The source effect now re-applies both `defaultPlaybackRate` and `playbackRate` before and after load and once more on `loadedmetadata`.
- Media proxy streamed a 400 MB audio file in 8 MB slices, re-handshaking the CDN (including a 10 s connect timeout on the primary host) every slice, which surfaced as mid-play stalls; the per-stream cap is now 64 MB (total 128 MB), the connect timeout is 4 s, and the last working upstream URL is tried first on reconnects.
- Proxy diagnostics record status, Range, byte counts, content encoding and error class without logging signed URLs.
- Seek p95 tail latency reduced by preferring official non-mcdn backup URLs and retrying an alternate candidate; 25-run local release baseline now has seek p95 538ms (0/25 over 2s).
- WebView2 cache cleanup now briefly retries transient file locks on exit, so `Code Cache` and `Media Cache` are removed after a normal close; the 2026-10-26 NSIS smoke left all four cache directories absent.
- Media scan no longer treats `.ts` as MPEG-TS, removing TypeScript false positives from the no-media evidence.
- Stream-budget test tolerates client-side chunk boundaries instead of asserting an exact forwarded byte count.
- QR sign-in reads credentials from the poll response `Set-Cookie` headers (falling back to the callback URL query) and accepts numeric or string `data.code`, so a confirmed scan no longer fails with `API_CHANGED`.
- Bilibili avatars and covers no longer fail with 403: WebView2 sent `Referer: http://tauri.localhost/`, so the page now declares `no-referrer` and `hdslb.com` images load.
- Following-list avatars request an 80×80 square thumbnail, and space submissions fall back to the `pic` field when `cover` is absent.

### Known limitations

- `CR-02` 未关闭条件、CR-04 人工 B-13～B-15 与发布阻塞项见 `docs/change-requests.md`。
- 干净 Windows 10/11 VM 的构建、安装与性能验证仍待完成；安装包未签名。
- Rust Windows target OSV 审计 0 漏洞；all-target 图仍有仅 Linux 的 GTK/WebKitGTK 告警，不进入 Windows 构建。
- 2026-11-27（CR-08 自用构建）：账号态六接口未用真实 Cookie 对线上冒烟；托盘/置顶/单实例交互未手工点验；`@160w_100h_1c.webp` 封面语法已验证（2026-11-28）；`msedgedriver` 缺失导致 mock E2E 未复跑。

## [0.1.0] - not released

S5 development baseline. No public release, tag or installer distribution is approved.
