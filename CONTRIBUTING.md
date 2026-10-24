# Contributing

## Before you start

- Read `docs/00-project-process.md` and the current stage documents in `docs/`.
- The current MVP is Windows-only. Do not add macOS/Linux installers or platform-specific assumptions to `core`.
- Do not add download, export, offline-audio, permission-bypass, paid-content bypass, region-bypass or batch-scraping features.
- Do not commit real cookies, signed stream URLs, audio/video files, WebView2 caches, local databases or logs.

## Development checks

Run from the repository root:

```powershell
npm install
npm run lint
npm test
npm run coverage
npm run build

cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo llvm-cov --workspace --summary-only
```

`cargo-llvm-cov` and the `llvm-tools-preview` Rust component are required for coverage. CI installs them explicitly.

## Change rules

- Requirement or acceptance-criteria changes need a `CR-xx` entry in `docs/change-requests.md` and project-owner approval.
- Architecture/interface/data-schema/security changes need an architecture review note before implementation.
- Keep commits focused on one T-xx task. Include tests and documentation with the task.
- Preserve the `STORAGE_ERROR` read-only behavior when the database cannot be opened; never silently fall back to an in-memory store in production.
- Keep media probes muted (`muted=true`, `volume=0`); never run audible probes in automated tests.
- Log event names in English; user-facing UI text in Simplified Chinese.
- Redact Cookie, `Authorization`, `deadline`, `upsig`, `w_rid` and full signed media URLs from logs.

## Release status

`0.1.0` is not releasable while any `CR-02` condition in `docs/change-requests.md` remains open. Do not create a release tag or publish installers before S6 closes those conditions.
