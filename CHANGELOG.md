# Changelog

All notable changes to Zylra are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions use
[Semantic Versioning](https://semver.org/). The desktop app, browser extension
and native messaging host are versioned separately.

## [Unreleased] — Navy studio rebrand

### Changed

- **Desktop app identity**: the shipped palette is a navy-and-ice studio with
  a vivid sky-cyan signal — dark ground `#020E14`, cards `#06191F`, cyan
  `#36C1E5`, and light ground `#F4FAFC` with cyan `#0B6E8A` — plus the coral
  action signal (`#FF8F78`) for primary actions and a sky-cyan ramp
  (`#E9F8FD`–`#061B23`) for progress and telemetry, with diagonal background
  waves. Default theme is dark navy; the light theme is kept.
- **Single `coral` accent**: `data-accent="coral"` replaces the mint/amber
  palettes and the palette picker. Database migration v17 maps every legacy
  stored accent name (mint, amber, hum, brass, cobalt, folio, emerald, tenth,
  vermilion, argot, sky) to `coral` and resets the stored theme to `dark`
  once; the settings validator still accepts legacy names and stores `coral`.
- **Website**: the six-language marketing site ships dark navy and light ice
  themes (`?theme=`, `zylra-theme`) with a vivid sky-cyan accent (`#36C1E5`
  dark / `#0B6E8A` light), coral primary download CTAs, and a `#app` section
  with three live captures (queue, browser button, history) in alternating
  rows. The three captures include dark/light twins, the extension popup is a
  portrait card fitted to its frame, and the `#app` heading highlights its
  accent phrase in a cyan gradient. No palette picker.
- **Browser extension**: popup and options recoloured to the same sky-cyan
  palette with coral actions and matching light-mode values.
- **Installers**: desktop and CLI scripts (bash and PowerShell) print the
  wordmark in coral (`#FF8F78`, 256-colour 209) and the transfer bar in cyan
  (`#36C1E5`, 256-colour 80) instead of mint green; flags, detection and
  install behaviour are unchanged.
- **Brand assets**: brand marks, favicons, app/extension/Tauri icons, Open
  Graph images, screenshots and README images were regenerated on the
  sky-cyan palette.

## [Unreleased]

### Added

- **One-line desktop installers**: `https://zylra.aether-dz.cv/install.sh`
  (Linux x86_64 AppImage, macOS Apple silicon DMG) and
  `https://zylra.aether-dz.cv/install.ps1` (Windows x64 PowerShell) download
  the latest release for the current user, install it, add a launcher, and
  show the Zylra wordmark and a sixteen-cell transfer bar while it downloads.
  Options and behaviour are in `docs/install.md`; the website download section,
  READMEs and `llms.txt`/`llms-full.txt` document the commands.

### Changed

- **Desktop app accent**: mint replaces amber as the single shipped palette
  (`data-accent="mint"`, light mint-500 and dark mint-300). Database migration
  v17 maps every stored accent to `mint`; the settings validator still accepts
  legacy palette names and stores `mint`. The brand mark returns to its
  pre-amber version.
- **CLI installer colour**: the wordmark and transfer bar now use mint.
- **Website**: restores the "Signal on a neutral ground" design from the 0.7.0
  release commit (four switchable palettes with Hum mint as the default, hero
  dot field, ticker and numbered section pills), keeping the accessible mobile
  menu, the corrected help copy and the 0.7.0 facts in `llms.txt`.

## [0.7.0] - 2026-12-25

### Added

- **Linux memory saving mode** in Settings: a visible switch (on by default)
  that controls whether Zylra disables WebKitGTK's DMA-BUF renderer. Changing it
  takes effect after restart; `ZYLRA_ENABLE_DMABUF_RENDERER=1` and explicit
  WebKit renderer environment variables still win. Database migration v16 adds
  `settings.memory_saving_mode`; existing 0.6.3 databases migrate in place.
- **Browser download capture** (opt-in): the MV3 extension requests optional
  downloads/cookies/host permissions only when capture is enabled, passes
  cookies, referrer and user agent over protocol v2 (compatible with v1 hosts),
  and leaves the download in the browser if Zylra is closed or refuses it.
  Pasted links can choose a browser profile with `--cookies-from-browser`; the
  desktop app can ingest captured browser downloads.
- **Batch patterns and clipboard watch**: `[start-end]` URL patterns expand up
  to 200 links in one request; optional clipboard watching is off by default
  and only offers an explicit **Add** action, never a silent download.
- **Checksum verification**: MD5 (local RFC 1321 implementation), SHA-1 and
  SHA-256 checks before publication; mismatches remove the `.part` file and
  mark the row failed, completed rows show a verified badge.
- **`zylra-cli`**: standalone command-line client for the running app's
  authenticated loopback bridge (`add`, `list`, `status`, `pause`, `resume`,
  `retry`, `remove`, `version`, `--json`, `--launch`, `--port`, `--app-data`)
  with install scripts at `/cli/install.sh` and `/cli/install.ps1`.
- **Diagnostics log**: rotating log that redacts cookies, tokens and signed
  URLs, plus a **Copy diagnostics** action in Settings.
- **Window and tab persistence**: window position, size and the active tab are
  saved and restored across restarts.
- **Remote media thumbnails**: previews are fetched once, resized locally to
  about 160 px and cached under app data, with a fallback tile and orphan
  cleanup; the app CSP no longer allows remote `https:` images.
- **Resume and engine hardening**: adaptive connections start at four and ramp
  up to 16, opening `Range: bytes=0-` probe continues as the first segment,
  identical-file mirrors and expired-link replacement, free disk space check
  before reserving, `Last-Modified` persistence, and 64 KiB tail comparison
  when the server provides no validator.
- **Archive work**: streaming ZIP/7z/tar.gz archives size the LZMA2 dictionary
  by level; symlink and traversal entries are rejected; split archives are
  verified before publication.
- **Tests and CI**: Vitest coverage for the live store, lists and events;
  deterministic filename and `Content-Disposition` fuzzing in Rust and
  TypeScript; macOS in the CI matrix; GitHub Actions pinned by SHA.
- **Optional OS signing in CI**: the release workflow imports a Windows
  code-signing certificate and signs/notarizes macOS builds when the secrets in
  [`docs/release-signing.md`](docs/release-signing.md) are configured. Without
  those secrets the workflow still publishes unsigned bundles.

### Changed

- Progress is batched by one app-wide timer (up to twice per second, once when
  the window is unfocused, nothing without a window) and written to SQLite in
  one transaction every two seconds; the UI no longer polls every 1.2 s and
  history is keyset-paginated with SQL search.
- The queue and history lists are virtualized; secondary views (settings,
  history, extension, player) are lazy-loaded; only the active language
  dictionary is imported.
- `yt-dlp` concurrency is capped at 2 by default; cancellation kills the whole
  process tree; yt-dlp progress database writes are throttled and its probe
  pipe is drained with a bound.
- `concurrent_fragments` sweep (4/8/16) measured 3.06× and 1.70× speedups for
  16 over 4 and 8 on the same HLS fixture, so the default stays 16.
- The tokio runtime is bounded, `M_ARENA_MAX=2` is set on Linux, heap trimming
  runs after tasks and window destruction, and remaining blocking HTTP paths
  use async `reqwest`.
- Closing the window honors `minimize_to_tray`: with the setting off the app
  exits (asking first when downloads are active); tray menu, quit dialog and
  "Download complete" notifications are localized in all six UI languages.
- Installing the browser extension no longer writes a force-install policy by
  default; **Force-install policy (advanced)** is opt-in and **Remove policy**
  deletes it again. Store submission and uninstall notes are documented.
- App updates are installed only from the signed Tauri updater; the unsigned
  SHA256SUMS fallback was removed.
- The local bridge validates `Host` and `Origin`, uses a `0600` token file and
  caps request sizes.
- Large Rust and frontend files were split into modules without behavior
  changes (`commands/`, `ytdlp/`, `db/`, `ext_policy/`, `downloads/`).
- Release profile now uses `panic = "unwind"` with per-task isolation: a panic
  in a download, archive, yt-dlp or playlist-expansion worker is reported as
  that row's error instead of aborting the whole app.
- App version is 0.7.0. Browser extension remains 1.0.5; native messaging host
  remains 1.0.4.

### Fixed

- Durable positional writes sync data before saving offsets; resume validates
  size, ETag/Last-Modified with `If-Range` and checks `Content-Range`, avoiding
  mixed-version files.
- Host-aware retries reset on progress, use exponential backoff with jitter up
  to 30 s, and distinguish fatal errors from transient ones.
- Filename sanitization now handles trailing dots/spaces, reserved Windows
  device names (including non-ASCII prefix panics) and C0/C1 control characters.
- IDM start latency: removed the 6 s response-header abort, shared the pooled
  HTTP client between probe and download, and streamed the first progress
  update immediately while preserving resume and finalize checks.
- New UI copy is translated into all six interface languages (English, Arabic
  RTL, Russian, Simplified Chinese, French and Hindi), and the amber-only app
  palette passes the contrast checks.

### Measured in 0.7.0 (Linux x86_64, release build, Xvfb + software rendering)

- Memory, final 0.7.0 release binary (PSS medians, 20 samples at 0.5 s, single
  run): idle 213.85 MiB (Phase 0 224.4); hidden in tray 47.68 MiB with no
  WebKit renderer; 3 active direct downloads 231.88 MiB with UI CPU 21.4%
  (Phase 0 108.8%); 10,000 history rows 216.69 MiB vs 218.44 MiB empty
  (−1.75 MiB, within run noise); 3 queued yt-dlp jobs (2 active by cap)
  333.61 MiB; 256 MiB 7z archive 240.08 MiB (−26.7%). Close-to-tray after
  destroying the window: 116.14 MiB (app 90.82 + WebKitNetworkProcess 24.87 +
  host 0.45).
- The roadmap targets of −20% idle (≤179.5 MiB) and −30% active downloads
  (≤178.15 MiB) were not met (−4.7% and −8.9% vs Phase 0); the download UI
  CPU target (≤54.4%) was met at 21.4%. Details and per-process breakdowns
  are in `docs/perf/release-0.7.0-memory.json`, `docs/perf/stage4-unwind.md`
  and `docs/perf/stage3-memory.md`.
- Panic isolation (`panic = "unwind"` with per-task catch): release binary
  14,270,648 bytes vs 11,994,808 for the Stage 3 intermediate abort build
  (+2.28 MB, +19.0%), including 1,748,304 bytes of unwind tables
  (`.eh_frame`, `.eh_frame_hdr`, `.gcc_except_table`); the final memory run
  shows no regression. Unit tests cover panic payloads, async isolation and
  blocking `JoinError` paths; a production worker panic was not injected into
  the packaged binary.
- Real-binary DMA-BUF probe: 6/6 cases passed (default on sets
  `WEBKIT_DISABLE_DMABUF_RENDERER=1`, setting off leaves it unset,
  `ZYLRA_ENABLE_DMABUF_RENDERER=1` leaves it unset, explicit WebKit variables
  win); evidence in `docs/perf/dmabuf-setting-probe.json`.
- Feature measurements (single runs, 256 MiB checksum fixture etc.) are in
  `docs/perf/stage5/`; the 1-hour leak soak and 6-download scenario were not
  measured.

### Excluded

- Per owner decision, watch-while-downloading, multiple queues, FTP/FTPS and
  torrent support remain permanently out of scope; they have no code, UI,
  tests or measurements in this release.

## [0.6.3] - 2026-12-20

### Changed

- Linux: disable WebKitGTK's DMA-BUF renderer by default and fall back to
  software rendering; opt out with `ZYLRA_ENABLE_DMABUF_RENDERER=1` or an
  explicit WebKit renderer environment variable.
- Document the Linux memory behavior and bump the app to 0.6.3.
