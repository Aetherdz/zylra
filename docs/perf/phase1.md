# Phase 1 — start latency (control plane)

Branch `fix/perf-repair-v2`, baseline `9334c87` (Phase 0), host `1.0.3`,
extension `1.0.3`. Linux x86_64 + Wine 9.0 for the cross-compiled `.exe`.
**Wine timings are not Windows timings.** Brave was not available in this
environment; D11 did not add a ping/alarm and does not rely on port keepalive
for correctness.

Reproduce with `bench/gate1.sh` (results written to `/tmp/opencode/gate1-*.json`;
recorded snapshots are `docs/perf/phase1-*.json`).

## What changed

- **D2** — `native-host`: `ensure_writer_now` makes one non-blocking pipe
  attempt; on failure it launches once (`maybe_launch`, records `launched_at`)
  and answers `hello` itself with `appRunning:false`, `appStarting:true`,
  `hostVersion`, `protocol` (no token leak). Windows `ERROR_PIPE_BUSY` gets one
  `WaitNamedPipeW` ≤ 250 ms; the single-instance mutex
  (`app.zylra.desktop-sim`, checked via `OpenMutexW`) marks an already-running
  app as starting. A genuinely closed app has no fixed sleep (1.6–2.4 ms on
  Linux, 54 ms under Wine). `ensure_writer` polls every 25 ms for the first 2 s,
  then every 250 ms up to 12 s. Extension: popup/options show "starting…" and
  re-send `hello` every 500 ms for ≤ 15 s on the live port; additive
  `appStarting:boolean` in the hello payload.
- **D6** — `BRIDGE_HINTS` + table-driven `classifyHostError`: not found / not
  registered / not installed / no such app → `missing`; access forbidden →
  `forbidden` (its own state, `hostForbidden`); failed to start / error when
  communicating / native host exited → `unknown`, port kept, wording
  "the bridge did not answer — reinstall the bridge".
- **D7** — `attach()` clears `hello`/appRunning on `appClosed` and
  `disconnected` envelopes before notifying listeners; next request
  re-handshakes (background re-broadcasts status).
- **D8** — host writer generation counter; a stale reader's EOF only clears its
  own generation and emits nothing.
- **D9** — `read_message` rejects `length == 0 || length > MAX_APP_FRAME`
  (4 MiB) before allocation; baseline aborts on a 4 GiB prefix (see
  `phase1-fail-before.txt`).
- **D10** — host per-request deadlines (hello 3 s, probe 20 s, enqueue 20 s,
  other jobs 12 s) with a 50 ms watchdog emitting stable code `APP_TIMEOUT`,
  abandoning the stuck writer so the next frame opens a fresh connection. Unix
  writes use a socket write timeout; Windows runs the write on a worker thread
  bounded by the deadline (overlapped I/O out of scope; not claimed as
  cancellation under Wine).
- **Imp 2** — app replies over `MAX_TO_BROWSER` (1 MiB) yield a `TOO_LARGE`
  error frame carrying the request id.
- **Imp 4** — `hello` stays inline on the stdin loop; other frames go to one
  FIFO worker behind a bounded (64) queue, preserving "download all" order.
- **Imp 5** — `NativeClient` generation token so `drop()` racing `open()` can
  never clobber the new port/hello.
- **D11 (reduced)** — last `status()` persisted in `browser.storage.session`
  for instant paint; queue is never persisted as job ids (popup asks the app
  via `listJobs`); `onDisconnect` reconnects lazily on the next request with
  no eager reconnect loop. No ping/alarm/alarms permission, no WebSocket.
- **Prerequisites assumed by the prompt** (the prompt's "already done" table
  was absent from this checkout: host was 1.0.1, extension 1.0.2) — hello
  self-answer, error classes/classification, port-identity guard, re-handshake,
  15 s hello / 25 s probe timeouts, background status fields
  `{connected, hostPresent, appRunning, hostMissing, hostVersion, appVersion,
  protocol, lastError}` + forbidden/starting, `reconnect` request, options real
  "Check again", popup `APP_UNAVAILABLE` notice, 3.2 s toast, 2 s queue poll
  while visible were implemented here. The `ext_install` / `ext_policy` /
  `ExtensionView` items from that table belong to D3/D15 (Phase 3) and Imp 8
  (Phase 4) and were left for those phases.
- **Persistent-port audit** — the only native-messaging call in the extension
  is `browser.runtime.connectNative(HOST_NAME)` at `extension/lib/native.ts`
  (one persistent port); no `sendNativeMessage` anywhere in `extension/`,
  `native-host/`, or `src-tauri/`. No eager connect on worker start.

## Tests

- Host (`cargo test`, 8 tests): D9 length guard (4 GiB prefix), D8 stale reader
  EOF, D10 expiry + `APP_TIMEOUT` + writer abandon + never-reading app, D2
  self-answer starting/closed/no-token, generations + `launched_at`, Imp 2
  `TOO_LARGE` with request id.
- Extension (`npm test`, 9 tests, `extension/tests/run.sh` compiles the real
  `lib/native.ts` to CommonJS with the existing `tsc` — no new shipped deps):
  D6 table-driven classification and three error states, D7 `appClosed` reset,
  D2 re-handshake on live port, Imp 5 drop/open race, D11 lazy reconnect.
- Fail-before evidence: `docs/perf/phase1-fail-before.txt` (baseline host
  aborts allocating 0xFFFFFFFF bytes; baseline extension probes violate D2,
  D6, D7, Imp 5; baseline harness produced `NO_FRAME_25S` for D10 and ignored
  oversize for Imp 2).

## Before / after

Linux control plane (Phase 0 baseline vs Phase 1, p50 unless noted):

| Metric | Baseline | Phase 1 | Target | Result |
| --- | ---: | ---: | --- | --- |
| hello, app up | 2.4 ms p50 / 2.7 p95 | 3.4 ms p50 / 6.2 p95 (20 runs) | ≤ 100 ms p95 | met (noise-level) |
| add-job round trip | 2.2 ms p50 | 2.7 ms p50 / 6.1 p95 | ≤ 150 ms | met |
| hello, app closed | 12013 ms | 2.4 ms (1.6–2.4) | ≤ 100 ms, never closed while starting | met |
| cold start, pipe after 800 ms | 1004.5 ms | 904.7 ms p50 (860–940; 860.9 in gate1) | boot + ≤ 100 ms own polling | met (~100–144 ms polling vs 204 ms) |
| pipe after 0 / 300 / 900 ms | 253.6 / 505.3 / 1004.3 ms | 3.7–12.4 / 4.2 / 3.7 ms (returns appStarting) | never reports closed | met |
| hello during slow launch | queued (serial) | 1.8–2.9 ms (`appStarting:true`) | ≤ 100 ms | met |
| hung app | NO_FRAME_25S | 3044.6 ms (`APP_TIMEOUT`), next hello 1.7 ms | stable error before deadline | met |

D2 startup-chain checks (`gate1_hello_starting_*`, 3 runs each): a launch we
triggered never reports closed (`saw_closed: false`) for pipe delay 0/300/900 ms;
connected at ~506 / ~508 / ~1006 ms (0.9 s boot + ~100 ms detect).
`gate1_closed_hello`: 1.7 ms, `appRunning:false, appStarting:false` for both
runs. `gate1_hung_once`: first frame `APP_TIMEOUT` at 3039 ms, second `hello`
served in 1.7 ms on a fresh connection.

Wine `.exe` (Wine 9.0, **not Windows timings**):

| Metric | Baseline | Phase 1 |
| --- | ---: | ---: |
| hello, app up | 58.4 ms p50 / 73.5 p95 | 58.5 ms p50 / 67.2 p95 (20 runs; max 334.8 ms outlier) |
| hello, app closed | 12092 ms | 54.0 ms p50 / 57.2 p95, `hostVersion:"1.0.3"`, `appRunning:false, appStarting:false` |
| hung app | no frame in 25 s | 3061.6 ms p50, code `APP_TIMEOUT` |

## Gate commands

- `cd native-host && cargo test && cargo build --target x86_64-pc-windows-gnu`
  — 8 passed, 0 failed; Windows build clean (no warnings).
- `cd extension && npx tsc --noEmit && npx wxt build` — clean; `npm test` 9
  passed.
- `cd ~/zylra && npx tsc --noEmit` — clean.
- `bench/gate1.sh` — all of the above plus control-plane Linux and Wine runs.
- Extension manifest: version `1.0.3`, pinned key unchanged (id
  `ddohmgenibpfpkokfihlndlbdmohchip`), permissions unchanged
  (`nativeMessaging`, `contextMenus`, `activeTab`, `storage`, `notifications`).
  Zips rebuilt in `docs/extension/zylra-extension-1.0.3-{chrome,firefox}.zip`;
  neither `updates.xml` was touched.
