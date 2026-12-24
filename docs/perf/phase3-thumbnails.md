# Phase 3 — local thumbnails

Date: 2026-12-24. Scope: preview downloads/conversion, fallback rendering and
orphan cleanup for queue and history thumbnails. No schema migration in the
thumbnail commits; existing 0.6.3 databases open unchanged and legacy remote
thumbnail values are converted on first appearance. Runtime numbers below are
from a debug build (`/tmp/opencode/target-ci/debug/zylra`, `devUrl`
`http://localhost:1420`) on Linux Xvfb, driven by a Vite dev server; the
production probe build is not needed for this harness.

## What changed

- `src-tauri/src/thumbnails.rs` adds a shared two-worker scheduler
  (`MAX_CONCURRENT = 2`) with per-owner deduplication (`q<queue_id>` /
  `h<history_id>`) and a persistent done set so repeated list refreshes never
  enqueue the same owner twice. Only `https://` remote previews are scheduled
  (`needs_conversion`); local paths, `data:`, `blob:` and `asset:` values pass
  through untouched, and `http://` is rejected before any fetch.
- `fetch_remote_image` validates every hop: HTTPS only, DNS resolution must
  contain no local/private/link-local/CGNAT/multicast/documentation address
  (IPv4 and IPv6), resolved addresses are pinned, up to three redirects are
  re-validated, responses are capped at 5 MB and the fetch has a 10 s deadline.
  The user's configured proxy is used when present.
- Downloaded bytes are resized with the same ffmpeg scale filter as frame
  extraction (`scale=320:-2:force_original_aspect_ratio=decrease`, JPEG
  `-q:v 6`, 12 s timeout) into a temporary file, rejected if empty or over
  512 KB, then renamed atomically to `<app data>/thumbnails/q<queue_id>.jpg`
  for queue conversions (or `h<history_id>.jpg` for history-only rows). The
  local path is written back to the queue row and history row
  (`set_completed_thumbnail` / `set_history_thumbnail`), emitting
  `queue-changed` and `history-changed`; if the owning row disappeared during
  conversion the produced file is deleted.
- Remote URLs are scheduled from queue metadata, completion, queue list
  refresh and paged history loads (`list_history_page`).
- Rendering: `thumbnailSource` in `src/api.ts` returns an empty string for
  `http(s)://` values so the WebView never loads remote imagery; local paths
  go through Tauri `convertFileSrc` and `data:`/`blob:`/`asset:` pass through.
  The shared `src/components/Thumb.tsx` renders the provided fallback label
  when the source is empty or the image fails to load (`DownloadsView` flat
  `thumb-fallback` category label; `HistoryView` file-extension mark).
  List images carry explicit `width=320` / `height=180`, `loading="lazy"` and
  `decoding="async"` (`14df37a`); CSS sizes the visible box (74 px queue,
  94 px history in this run).
- Orphan cleanup in `src-tauri/src/db.rs`: `thumbnail_file_in_data_dir`
  restricts deletion to files directly under `<app data>/thumbnails/`;
  `cleanup_thumbnail_file` deletes a file only when no queue or history row
  references that value any more. It runs when deleting a queue item, clearing
  finished/queued items, deleting a history entry and clearing history.

## Acceptance

Raw result: `docs/perf/phase3-thumbnails.json` (`passed: true`). Harness:
`bench/phase3_thumbnails.py`.

Reproduce (Linux, Xvfb `:99` + openbox, xdotool, ffmpeg, debug binary):

```bash
# Debug build that loads devUrl http://localhost:1420 (the recorded run used
# /tmp/opencode/target-ci/debug/zylra; export ZYLRA_BIN to override).
cargo build --manifest-path src-tauri/Cargo.toml
ZYLRA_BIN=src-tauri/target/debug/zylra python3 bench/phase3_thumbnails.py \
  --json docs/perf/phase3-thumbnails.json
```

The harness starts Xvfb/openbox if needed and starts `npm run dev -- --host
127.0.0.1 --port 1420` itself when nothing answers on port 1420. If a server is
already listening on 1420 it is reused; a probe-enabled production preview
(`VITE_ZYLRA_PROBE=1 npm run build` + `npm run preview -- --host 127.0.0.1
--port 1420`) also works, but do not point it at a production preview built
without the probe flag: the rejection check reads `zylra.dev.cards.queue` /
`zylra.dev.images.queue` from the probe mirror.

| Criterion | Measured | Result |
| --- | --- | --- |
| Remote HTTPS preview converted locally and shared by queue + history | Source `https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg` 480×360, 21,011 B; stored `thumbnails/q1.jpg` 320×240, 7,684 B; expected height 240 (aspect preserved); queue and history rows both hold the same local path and the file exists | pass |
| Rejection of remote values the UI must not load | `http://i.ytimg.com/...`, `https://127.0.0.1/thumb.jpg`, `https://192.168.1.10/thumb.jpg`: queue and history rows keep the original value, no `q<id>.jpg` file is written, 3 queue cards render with **0** `<img>` elements (fallback shown); `remote_never_rendered: true`, `unconverted_and_no_files: true` | pass |

Harness result: **passed** (`conversion.passed` and `rejections.passed` both
true).

Notes on what this run proves and does not prove:

- The conversion row exercised a real network fetch of the recorded
  `source_url` and real ffmpeg resizing; the result JSON records the exact
  source and output dimensions/sizes.
- The rejection JSON records unchanged rows, no created files and zero
  rendered images for the three listed URL classes. No listener was running
  on those rejection hosts, so the JSON alone does not distinguish "rejected
  before connect" from "attempted and failed"; endpoint validation is covered
  by the Rust unit tests in `thumbnails.rs`
  (`rejects_non_https_and_local_or_private_hosts`,
  `classifies_public_and_private_addresses`,
  `only_https_remote_urls_are_scheduled`). Those tests were not re-run in this
  documentation pass.
- Orphan cleanup is covered by `db.rs` test
  `thumbnail_files_are_removed_when_the_last_owner_disappears` (shared file
  kept until the last owner disappears, history orphan removed, files outside
  `<data dir>/thumbnails/` untouched) and legacy base64 previews by
  `init_moves_legacy_base64_thumbnails_to_files`; neither is exercised by the
  runtime harness above.
- The runtime conversion test covers the queue conversion path (`q<id>.jpg`).
  The history-only `h<id>.jpg` path is covered by code/unit tests, not by this
  harness run.

## Test commands

```bash
cargo test --manifest-path src-tauri/Cargo.toml --lib thumbnails::tests
cargo test --manifest-path src-tauri/Cargo.toml --lib db::tests::thumbnail_files_are_removed_when_the_last_owner_disappears
cargo test --manifest-path src-tauri/Cargo.toml --lib db::tests::init_moves_legacy_base64_thumbnails_to_files
```

## Untested here

- Windows (WebView2) and macOS (WKWebView) were not run; all runtime evidence
  is Linux WebKitGTK on Xvfb.
- No real desktop GPU/Wayland session; software rendering only.
- Redirect re-validation, the 5 MB response cap, the 10 s/12 s timeouts,
  ffmpeg-missing/fallback behavior, IPv6/link-local/CGNAT rejection and
  DNS-rebinding cases were not exercised at runtime by this harness (unit
  tests cover endpoint classification only).
- Actual behavior when the remote fetch fails on a listed row (fallback stays
  until the next app start; failures are not retried in-session by design) was
  not measured at runtime.
