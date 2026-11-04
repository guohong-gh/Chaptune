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
- Frontend and Rust unit/integration tests, coverage thresholds, Windows CI, README and packaging configuration.
- Local NSIS and zh-CN MSI installers with unsigned-build notes.
- S5 implementation report with task/test evidence and CR-02 status.
- S6 local performance harness, 10-minute soak evidence, no-media scan, and dependency-audit notes.
- No-install diagnostics mode (`--diagnostics`, `scripts/run-diagnostics.cmd`, `scripts/show-diagnostics.cmd`) that logs hosts/status/Range/Cookie-presence booleans and nav `is_login` without Cookie values or signed URLs, plus a fake-Cookie cross-domain sentinel smoke script.
- Debug-only mock full-chain E2E (`--features mock-e2e`, `scripts/mock-e2e.mjs`) with in-memory store/vault, mock adapter, loopback silent WAV server, MIME propagation and 3-run evidence writer; no real network, Cookie or media file.
- Official `backupUrl` CDN preference when playurl `baseUrl` is mcdn, with ordered proxy fallback on 5xx/network failure to reduce seek tail latency.
- Local favorites, playlists, playlist reordering and segment display-name rename, backed by SQLite schema v2 metadata snapshots; reparse reconciliation preserves matches and marks missing segments unavailable.
- Queue-aware auto-next from the video, favorites or playlist view, without prefetching the next track.

### Fixed

- Old `timeupdate` handlers can no longer advance more than one track.
- Stale media error events no longer clear the newly active stream.
- Upstream `Retry-After` is forwarded on 429 responses.
- Stream-error handling releases the token and clears the media source.
- Empty `SESSDATA=` values are rejected instead of being stored as a credential.
- Media proxy uses HTTP/1.1 and TCP no-delay to avoid intermittent Bilibili CDN HTTP/2 stream resets/stalls.
- Proxy diagnostics record status, Range, byte counts, content encoding and error class without logging signed URLs.
- Seek p95 tail latency reduced by preferring official non-mcdn backup URLs and retrying an alternate candidate; 25-run local release baseline now has seek p95 538ms (0/25 over 2s).
- WebView2 cache cleanup now briefly retries transient file locks on exit, so `Code Cache` and `Media Cache` are removed after a normal close; the 2026-10-26 NSIS smoke left all four cache directories absent.

### Known limitations

- `CR-02` conditions are still open: real expired/revoked login, real-account full-Cookie/cross-domain checks (the proxy/media sentinel check passed), private/paid/region permission cases, system sleep/restore, real 403/410/412, and permission/no-audio/malformed-JSON/WBI mappings.
- The 10-minute no-media soak passed locally; clean Windows 10/11 VM verification is still pending.
- Local 25-run performance baseline passes startup/first-frame/seek/proxy-overhead p95; clean reference-machine/VM performance verification is still pending.
- Rust Windows target OSV audit found 0 vulnerabilities; the all-target graph still contains Linux-only GTK/WebKitGTK advisories (`glib`, `proc-macro-error`) that are not built on Windows.
- Installers are unsigned; the 2026-10-26 package passed local NSIS install/start/uninstall smoke. The 2026-10-27 CR-04 candidate was rebuilt but not re-smoked, and clean Windows 10/11 VM verification is still pending.
- CR-04 automation passes, but manual B-13–B-15 are pending; the mock full-chain E2E was not rerun after CR-04 because `msedgedriver` is unavailable locally.
- `0.1.0` must not be released until `CR-02` closes in S6, CR-04 manual B-13–B-15 pass, and all Must acceptance criteria pass.

## [0.1.0] - not released

S5 development baseline. No public release, tag or installer distribution is approved.
