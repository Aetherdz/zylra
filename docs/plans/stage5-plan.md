# Stage 5 Implementation Plan — Features

Source roadmap: `work/roadmap-zylra.txt` (Stage 5).

Owner decision (permanent): roadmap features 1 (watch while downloading),
2 (multiple queues), 5 (FTP/FTPS), and Torrent are excluded from Zylra. They
have no code, schema, UI, dependency, test, or measurement and are not part of
this plan. Any future work on them requires a new owner decision and plan.

## Scope and order

Only three Stage 5 features remain in scope. Each feature ships with tests and
a real memory measurement (release build, `bench/stage3_memory.py` plus a
targeted scenario), recorded under `docs/perf/stage5/`. Features start only
after Stage 4 passes.

3. Batch pattern downloads and opt-in clipboard watching.
4. MD5 and SHA-1 verification in addition to SHA-256.
6. Command-line interface.

## Cross-cutting conventions

- No new crates unless a written note covers reason, memory, size, and license.
  - `sha1` (0.10.7) is already locked as a transitive dependency; making it direct adds no download.
  - MD5 has no crate in the lock file; `checksum.rs` implements RFC 1321 with a
    fixed 64 KiB block buffer and RFC 1321 test vectors (std only).
  - CLI uses `std::net::TcpStream` and existing `serde_json`; no `clap`.
- New backend errors use `code: detail`; `src/errors.ts` looks up `error.<code>`,
  so every new code gets an `error.<code>` entry in all six locales.
- New UI strings go into all six dictionaries: `src/i18n.ts` (en/ar, RTL-safe)
  and `src/locales/{ru,zh-CN,fr,hi}.ts`. Run `scripts/test-i18n-fallback.mjs`.
- Background work emits only window-aware events (`crate::emit::emit_main*`).
- Database migration: v15 resets legacy `clipboard_watch` to opt-in `0`.
- Checksum storage reuses `expected_sha256` / `verified_sha256` columns as a
  generic digest slot; algorithm is inferred from digest length (64/40/32).

## 3. Batch patterns and clipboard watching

- `batch.rs`: pure expansion of bracket groups `\[(\d+)-(\d+)\]` in
  path/query only (IPv6 host brackets untouched), ascending inclusive,
  zero-padding to start token width, deterministic Cartesian product, cap
  200 URLs (`url.too_many`), invalid ranges `url.pattern_invalid`, every
  expanded URL validated with `validate_url`.
- `add_urls_inner` expands each raw input before duplicate/engine handling and
  reports per-URL results consistent with current `AddSummary`.
- Clipboard watch: migration v15 sets legacy `settings.clipboard_watch=0`;
  add `clipboard_watch` to `Settings` and read/write paths (default false).
  Frontend polls only while enabled, document visible, and focused
  (`useVisibleInterval`, about 1.5 s); only single http/https URLs up to
  8192 chars; dedupe; show a toast with an explicit Add action instead of
  downloading silently; permission denial shows `clipboardUnavailable`.
- UI: pattern count preview and hint in the add form, clipboard toggle in
  Settings with localized copy.
- Measure: core suite plus 200-row pattern add idle/download and disabled
  clipboard idle check (`docs/perf/stage5/3-batch-{before,after}.json`,
  `3-batch.md`).

## 4. MD5 / SHA-1 / SHA-256 verification

- `checksum.rs`: `ChecksumAlgorithm { Sha256, Sha1, Md5 }`;
  `parse_expected(raw, hint)` trims, lowercases, validates hex, infers by
  length (64/40/32) and rejects hint mismatches (`checksum.invalid`);
  streaming `hash_file` with a 64 KiB buffer (no allocation by file size).
  MD5 is implemented locally per RFC 1321 and verified with standard vectors.
- `idm_engine.rs`: typed `expected_checksum` in `IdmRequest`; `finalize`
  verifies in `spawn_blocking`, deletes `.part` on mismatch.
- `commands.rs`: `DownloadOptions.expected_checksum` and
  `checksum_algorithm`; normalize/store in the legacy digest columns; store
  verified digest on completion. yt-dlp completion verifies after the final
  path is known; mismatch marks error `checksum.mismatch` without history or
  notification.
- Errors: `checksum.invalid`, `checksum.mismatch`; UI: optional checksum
  field with algorithm selector (Auto/SHA-256/SHA-1/MD5), client-side format
  hint, verified badge/tooltip on rows.
- Measure: core suite plus a 256 MiB download with SHA-1/SHA-256 versus no
  checksum, recording elapsed time and peak memory; binary size delta for the
  local MD5 implementation is zero new crates
  (`docs/perf/stage5/4-checksum-{before,after}.json`, `4-checksum.md`).

## 6. Command-line interface

- Loopback RPC: extend the existing authenticated bridge with `POST /rpc`
  (Bearer token, Host allowlist, no `Origin`, JSON content-type, body-size
  cap, method allowlist: health/version, add, list, status, pause, resume,
  retry, remove). Write `<app-data>/bridge_port` after bind; stale
  files verified through `/health`.
- `src-tauri/src/bin/zylra-cli.rs`: separate console binary (std +
  `serde_json`), handwritten arg parser, commands `add`, `list`, `status`,
  `pause`, `resume`, `retry`, `remove`, `version`; flags `--json`, `--help`,
  `--version`, `--port`, `--app-data`, `--launch`, `--limit`, `--dir`,
  `--checksum`, `--checksum-algo`, `--engine`. Exit codes: 0 ok, 2 usage,
  3 app not running, 4 RPC error, 5 I/O. HTTP/1.1 over `TcpStream` with
  timeouts and a 32 MiB response cap.
- Packaging: the CLI is standalone, installed separately by
  `docs/cli/install.sh` / `install.ps1` into `~/.zylra/bin`
  (`%USERPROFILE%\.zylra\bin` on Windows); not bundled (`bundle.externalBin`
  stays `zylra-host` only). `scripts/build-cli.mjs` stages the binary; the
  release workflow publishes `zylra-cli-*` assets and `SHA256SUMS` includes
  them. `docs/cli.md` with usage and limitations.
- Errors: `cli.app_not_running`, `cli.invalid_argument`, `cli.transport_failed`.
- Measure: core suite plus CLI binary size and short-lived CLI process memory,
  kept separate from app PSS (`docs/perf/stage5/6-cli-{before,after}.json`,
  `6-cli.md`).

## Verification per feature

```bash
cd /home/zaikabdou1/work/zylra
npm run typecheck
npm run build
npm run test
npm run test:contrast
node scripts/test-i18n-fallback.mjs
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

Memory runs use the release binary built from the current source, with the
frontend built first and the sidecar staged. Never fabricate or edit measured
numbers; failed scenarios stay `passed: false` with a reason.

## Excluded by owner decision (permanent)

- 1. Watch while downloading.
- 2. Multiple queues (scheduling, per-queue limits, post-completion actions).
- 5. FTP and FTPS.
- Torrent.

No schema, UI, dependency, test, or measurement for these items. Do not add
them to the CLI (`queues` subcommands, `--queue`, `--ftp-password-stdin`), the
database, or the UI. Any future work requires a new owner decision and plan.
