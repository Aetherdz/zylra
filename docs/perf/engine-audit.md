# Zylra download engine — audit (Phase 0, read-only)

Baseline commit: `8af07a3` (branch `fix/perf-repair-v2`). Every line below states
whether it was read from code (`file:item`) or not found.

## Engines

Two engines exist and the router picks one per URL
(`src-tauri/src/router.rs:classify`, default `auto`):

- `idm` — pure-Rust direct-file engine, `src-tauri/src/idm_engine.rs`.
  `commands.rs:run_idm` drives it. Used for URLs with a direct file extension or
  when the user picks "idm".
- `ytdlp` — external tool wrapper, `src-tauri/src/ytdlp.rs`. Used for a fixed
  list of media hosts (`MEDIA_HOSTS`). Spawns one `yt-dlp` child per job
  (`ytdlp.rs:run_ytdlp` via `Command::new`) and passes `--ffmpeg-location` to an
  app-managed `ffmpeg`. No `aria2` anywhere.

A third helper, `src-tauri/src/downloader.rs::download`, is a single-stream
`reqwest::blocking` downloader (fine for small/updater files) and is not the
main engine.

## idm engine (`src-tauri/src/idm_engine.rs`)

- **HTTP client and version**: `reqwest = "0.12"` (`0.12.28` in `Cargo.lock`),
  `default-features = false`, features `blocking`, `stream`, `rustls-tls`,
  `json`, `socks` (`src-tauri/Cargo.toml`). **HTTP/2 is not negotiated**: the
  `http2` feature is off and `h2` is absent from `Cargo.lock`; the client talks
  HTTP/1.1 only. Client knobs in `build_client_with_proxy`: connect timeout
  10 s, total request timeout 30 min, `pool_max_idle_per_host(32)`,
  `pool_idle_timeout(90 s)`, `tcp_nodelay(true)`, redirects limited to 10.
- **Splitting**: `plan_segments(total, connections)` — single segment when
  `total == 0`, `connections <= 1` or `total <= 2 MiB`; otherwise
  `chunk = max(1 MiB, total / (max(2, connections) * 2))`, i.e. about
  `2 × connections` chunks. Connections come from `QueueRow.connections`
  (clamped to `1..=16` in `commands.rs:run_idm`; settings default
  `idm_connections = 12`, `models.rs:Settings::defaults`). Worker count is
  `connections.max(2).min(chunk_count)`. **Adaptive tail**: `Shared::steal_work`
  splits the slowest active segment in half whenever a worker runs out of queue
  work, with `MIN_STEAL_BYTES = 256 KiB` (`download_chunk`,
  `LiveSegment::try_steal`). So the split is fixed initially and adaptive after.
- **Range probe**: `probe_direct_url` sends `GET` with `Range: bytes=0-0` (not
  HEAD), accepts ranges when the reply is `206` or `Accept-Ranges: bytes` plus a
  known content length; otherwise `accepts_ranges = false` and `download` falls
  back to `single_stream`. Probe answers are cached 10 minutes
  (`probe_or_start`, `PROBE_CACHE_TTL`); a failed probe falls back to
  `minimal_probe` and lets the response report its own length.
  `probe_or_start` is called from both the preview path and `run_idm`.
- **Resume metadata**: per-segment rows in SQLite (`db.rs:load_segments`,
  `replace_segments`, `update_segments`); written at most once per second from
  the progress callback and once on pause/completion
  (`commands.rs:run_idm`). Partial data lives in one sparse scratch file
  `<dest>.part.seg` next to the destination (`segment_store_path`), pre-sized
  with `set_len(total)` (`idm_engine::download`). Resume is valid only when the
  stored segment lengths sum to the remote total **and** the scratch file size
  equals the total; otherwise a fresh scratch file is created and offsets reset.
  A changed ETag invalidates stored segments in `run_idm`. Per-segment requests
  send `Range: bytes=start-end` and, when resuming, `If-Range: <etag>` if the
  stored ETag is quoted (`download_chunk`). A server that answers `200` instead
  of `206` throws `RangeUnsupported`, cleans up and falls back to
  `single_stream` (which itself resumes with `Range` and `If-Range`).
- **Write path**: each worker opens the scratch file (`OpenOptions::write`),
  seeks to its segment start and `write_all`s each network chunk
  (`download_chunk`: `tokio::fs::OpenOptions`, `seek`, `write_all`). Writes go
  through `tokio::fs` (blocking pool), not `spawn_blocking`-free syscalls.
  No explicit user-space buffer size: chunks arrive as hyper yields them. No
  per-chunk `flush` (only at chunk end) and one `sync_all()` on the whole
  scratch file before the final rename (`idm_engine::download`). The file is
  preallocated with `set_len(total)` in the destination folder, so completion
  is an atomic rename on the same volume. There is **no channel** between
  readers and the writer; workers write directly to disjoint offsets. On-disk
  `.part.N` files are legacy cleanup only (`cleanup_segment_parts`).
- **Progress cadence and IPC**: `spawn_reporter` emits `IdmProgress` every
  250 ms (4/s) including a `segments` telemetry vec. The `run_idm` callback
  writes SQLite progress on every tick, emits the Tauri event
  `download-progress` with `DownloadTelemetry` every tick, and persists
  segments at most once per second. So engine → frontend is 4 events/s per job
  (under the 10/s target).
- **Retry / backoff**: 3 attempts per chunk with `400 ms × attempt²` sleep, no
  jitter (`commands.rs` worker loop in `idm_engine::download`); after 3 failures
  `abort` is set and all workers stop. Resume of a failed segment continues from
  its last written byte because `reserved`/`downloaded` track bytes already
  written. Connection reuse: pooled keep-alive within one `download()` call
  (`pool_max_idle_per_host 32`, 90 s idle), **but** `download()` builds a new
  `Client` on every call, so a second small file in the same session opens new
  TCP/TLS connections. No separate DNS cache beyond the pool. Proxy: settings
  `proxy` string passed to `reqwest::Proxy::all`. Inline hashing: optional
  SHA-256 runs **after** completion (`finalize` → `sha256_file` in
  `spawn_blocking`) as a full extra read of the file before rename.
- **External tool wrapping**: idm does not wrap any external tool. ytdlp wraps
  `yt-dlp` with `--concurrent-fragments` (settings `concurrent_fragments`,
  default 16), `--retries 10`, `--fragment-retries 10`, `--buffer-size 1M`,
  `--socket-timeout 15`, `--throttled-rate 100K`, `--no-check-formats`,
  `--continue`, and optional `--ffmpeg-location` / `--js-runtimes deno`
  (`ytdlp.rs:build_download_args_with_tools`). One process per download; no
  per-fragment process spawn. No re-encode flags are added for the default
  merge path.

## What the Phase 2 hypotheses can build on

1. Parallel ranged segments — already present (up to 16, 2×connections chunks,
   work stealing at 256 KiB).
2. HTTP/2 multiplexing — not negotiated (HTTP/1.1 only); per-segment connection
   requirement is already met.
3. Long-tail stealing — present; minimum steal size 256 KiB (hypothesis ~1 MiB
   can be tested).
4. First request as probe — present (`bytes=0-0` GET in preview + 10 min cache).
5. Write path — preallocate + same-volume rename + bounded memory present;
   per-chunk open/seek and the full read-after-write SHA-256 pass are candidates.
6. Reuse — per-call `Client::new` loses keep-alive across files; candidate.
7. Resume — present per segment with `If-Range`; backoff has no jitter; fixed
   3 attempts and 12 s total poll budget are candidates.
8. UI/IPC — 4 events/s/job; DB write per tick; candidates for coalescing.
9. External tools — concurrent fragments already configured.
10. Cold start — pipe polling interval is 250 ms (`main.rs:connect_with_launch`);
    measured in Phase 0 baseline.
