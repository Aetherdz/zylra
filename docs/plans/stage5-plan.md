# Stage 5 Implementation Plan — Features

Source roadmap: `work/roadmap-zylra.txt` (Stage 5). Torrent is excluded by owner
decision and is not part of this plan.

## Scope and order

Each feature ships with tests and a real memory measurement (release build,
`bench/stage3_memory.py` plus a targeted scenario), recorded under
`docs/perf/stage5/`. Features run strictly in roadmap order and start only
after Stage 4 passes.

1. Watch while downloading.
2. Multiple queues with scheduling, per-queue speed limits, and a post-completion action.
3. Batch pattern downloads and opt-in clipboard watching.
4. MD5 and SHA-1 verification in addition to SHA-256.
5. FTP and FTPS.
6. Command-line interface.

## Cross-cutting conventions

- No new crates unless a written note covers reason, memory, size, and license.
  - `sha1` (0.10.7) is already locked as a transitive dependency; making it direct adds no download.
  - MD5 has no crate in the lock file; `checksum.rs` implements RFC 1321 with a
    fixed 64 KiB block buffer and RFC 1321 test vectors (std only).
  - FTPS uses already-locked `tokio-rustls` / `rustls` (ring) / `webpki-roots`; no FTP crate.
  - CLI uses `std::net::TcpStream` and existing `serde_json`; no `clap`.
- New backend errors use `code: detail`; `src/errors.ts` looks up `error.<code>`,
  so every new code gets an `error.<code>` entry in all six locales.
- New UI strings go into all six dictionaries: `src/i18n.ts` (en/ar, RTL-safe)
  and `src/locales/{ru,zh-CN,fr,hi}.ts`. Run `scripts/test-i18n-fallback.mjs`.
- Background work emits only window-aware events (`crate::emit::emit_main*`).
- Database migrations: v15 for queues, v16 for opt-in `clipboard_watch`.
- Checksum storage reuses `expected_sha256` / `verified_sha256` columns as a
  generic digest slot; algorithm is inferred from digest length (64/40/32).

## 1. Watch while downloading

- `partial_media.rs`: tracker registry keyed by queue row id with durable
  ready ranges; serve only bytes in the contiguous prefix or suffix of a
  sparse `.part.seg`; never read holes.
- `idm_engine.rs`: when the destination is a playable non-remux media file and
  the total is above 8 MiB, schedule 2 MiB head and tail segments first
  (`media_priority`), keeping normal plans unchanged otherwise.
- `player.rs` + `commands.rs`: allow `prepare_media_playback` for
  `downloading`/`paused` IDM rows whose destination is directly playable
  (no ffmpeg remux while partial); `serve_media_stream` streams range
  requests against the tracker, waits for readiness with an idle timeout,
  and ends cleanly on pause/error/cancel/completion.
- `db.rs`: `get_media_candidate` covers active rows in addition to completed.
- UI: Watch button on active playable rows, a partial badge in
  `MediaPlayerModal`, localized `media.*` errors.
- Errors: `media.not_ready`, `media.partial_unsupported`, `media.unsupported_partial`.
- Edge cases tested: moov atom at end (suffix range), sparse holes untouched,
  pause/error cutoff, completion path switch, Range `bytes=a-b` / `a-` / `-n`,
  unsupported containers rejected instead of remuxing a partial file.
- Measure: core suite before/after plus an active 300 MiB download with partial
  playback (`docs/perf/stage5/1-watch-{before,after}.json`, `1-watch.md`).

## 2. Multiple queues

- Migration v15: `queues` table (`id`, `name`, `position`, `rate_limit`,
  `schedule_start_at`, `schedule_stop_at`, `post_action`, `post_action_arg`,
  timestamps), unique case-insensitive name index, default queue id 1, and
  `queue.queue_id INTEGER NOT NULL DEFAULT 1` plus index.
- `QueueRow` / `NewQueueItem` gain `queue_id`; update all struct literals.
- `queues.rs`: pure policy functions for schedule windows, effective rate
  (minimum non-zero of global/turtle, queue, row), post-action choice
  (`none | notify | quit_app | sleep | shutdown | start_queue`), and
  once-only drain firing rules (no paused rows, no active archive jobs, last
  transition must be `completed`; error/cancel suppresses sleep/shutdown).
- Scheduler: walk queues by `position, id`; skip before start; auto-pause the
  queue's rows at stop; keep global and yt-dlp concurrency caps.
- Per-queue rate handles stored in `AppState` and refreshed on settings/queue
  edits; IDM reads live values, yt-dlp receives the effective limit at spawn.
- Commands: `list_queues`, `create_queue`, `update_queue`, `delete_queue`
  (default locked, non-empty rejected), `DownloadOptions.queue_id`; new
  `queues-changed` event. UI: queue list/tabs, create/edit/delete modal
  (name, rate, local start/stop datetime, post action with confirmation),
  queue selector in the add form, queue badge on rows.
- Errors: `queue.invalid`, `queue.not_found`, `queue.duplicate`,
  `queue.not_empty`, `queue.default_locked`, `queue.action_failed`.
- Measure: core suite plus three queues with different limits
  (`docs/perf/stage5/2-queues-{before,after}.json`, `2-queues.md`).

## 3. Batch patterns and clipboard watching

- `batch.rs`: pure expansion of bracket groups `\[(\d+)-(\d+)\]` in
  path/query only (IPv6 host brackets untouched), ascending inclusive,
  zero-padding to start token width, deterministic Cartesian product, cap
  200 URLs (`url.too_many`), invalid ranges `url.pattern_invalid`, every
  expanded URL validated with `validate_url`.
- `add_urls_inner` expands each raw input before duplicate/engine handling and
  reports per-URL results consistent with current `AddSummary`.
- Clipboard watch: migration v16 sets legacy `settings.clipboard_watch=0`;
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

## 5. FTP and FTPS

- `ftp_engine.rs`: async control/data sockets over tokio; bounded multi-line
  reply parser; CR/LF/NUL rejection in user/path commands; UTF-8 best effort;
  passive `EPSV` then `PASV`, connecting to the control peer address (no
  bounce); `TYPE I`; optional `SIZE`/`MDTM`; resume with `REST` and restart
  from 0 when the server rejects REST or the remote file changed; 64 KiB
  streaming buffer; progress throttled through `ProgressHub`.
- Explicit FTPS only (`ftps://` or `AUTH TLS`): rustls config from the locked
  ring provider with `webpki-roots`; `PBSZ 0` + `PROT P`; clear
  `ftp.tls_failed` when the server requires unsupported session reuse.
  Implicit FTPS and proxies return explicit errors (`ftp.proxy_unsupported`).
- Integration: `validate_url` accepts `ftp`/`ftps` with safe forms (no
  embedded password, no control chars); router maps FTP schemes to engine
  `ftp`; `DownloadOptions.ftp_password` kept in memory only (never DB/logs),
  `set_ftp_password` command for post-restart prompts; shared destination
  allocation, pause/cancel, checksum verification, and cleanup; redact
  `PASS`/passwords in the logger.
- Errors: `ftp.auth_required`, `ftp.auth_failed`, `ftp.not_found`,
  `ftp.unavailable`, `ftp.tls_failed`, `ftp.protocol_error`,
  `ftp.proxy_unsupported`.
- Tests: in-module mock plain FTP and FTPS servers (test-only self-signed
  fixture) covering login, EPSV/PASV, SIZE/MDTM, RETR, REST resume/restart,
  wrong password, cancellation, TLS control+data.
- UI: detect FTP URLs, masked memory-only password field, hide incompatible
  engine options, prompt on `ftp.auth_required`.
- Measure: core suite plus a local mock FTP/FTPS 256 MiB transfer; record
  platform limitations honestly (`docs/perf/stage5/5-ftp-{before,after}.json`,
  `5-ftp.md`).

## 6. Command-line interface

- Loopback RPC: extend the existing authenticated bridge with `POST /rpc`
  (Bearer token, Host allowlist, no `Origin`, JSON content-type, body-size
  cap, method allowlist: health/version, add, list, status, pause, resume,
  retry, remove, queues.*). Write `<app-data>/bridge_port` after bind; stale
  files verified through `/health`.
- `src-tauri/src/bin/zylra-cli.rs`: separate console binary (std +
  `serde_json`), handwritten arg parser, commands `add`, `list`, `status`,
  `pause`, `resume`, `remove`, `queues list|create|update|delete`, `version`;
  flags `--json`, `--help`, `--version`, `--port`, `--app-data`, `--launch`,
  `--queue`, `--limit`, `--dir`, `--checksum`, `--checksum-algo`, `--engine`,
  `--ftp-password-stdin` (never argv). Exit codes: 0 ok, 2 usage, 3 app not
  running, 4 RPC error, 5 I/O. HTTP/1.1 over `TcpStream` with timeouts and a
  32 MiB response cap.
- Packaging: `scripts/build-cli.mjs` stages `zylra-cli-<triple>`; add to
  `bundle.externalBin`; `docs/cli.md` with usage and limitations.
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

## Torrent

Excluded. No schema, UI, dependency, test, or measurement for Torrent in
Stage 5. Any future Torrent work requires a new owner decision and plan.
