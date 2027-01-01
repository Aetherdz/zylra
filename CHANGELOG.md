# Changelog

All notable changes to Zylra are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions use
[Semantic Versioning](https://semver.org/). The desktop app, browser extension
and native messaging host are versioned separately.

## [1.0.1] - 2027-01-01

### Changed

- **Benchmarks re-measured to 32 connections**: `bench/fragments_sweep.py`
  now sweeps 4, 8, 16 and 32 parallel fragments on the capped 40 s HLS fixture,
  and the READMEs, website benchmarks (six languages), chart SVG and
  `website/src/perfData.ts` carry the measured values. On 1.0.1 with yt-dlp
  2026.12.12 (three repeats per value, 12/12 runs passed): 4 fragments 6.29 s
  at 1.10 MiB/s, 8 fragments 3.50 s at 1.98 MiB/s, 16 fragments 2.06 s at
  3.36 MiB/s, 32 fragments 1.54 s at 4.48 MiB/s (4.08× the 4-fragment rate).
  Evidence: `docs/perf/stage3-fragments-speed.json`; the 0.7.0 app-mode sweep
  is archived at `docs/perf/stage3-fragments-speed-0.7.0.json`. The real
  engine (`bench/engine-bench`, 1 GiB at 2 MiB/s per connection, 80 ms
  latency) measured 8.38 / 16.69 / 32.73 / 57.94 MB/s at 4 / 8 / 16 / 32
  connections, every run SHA-256 verified:
  `docs/perf/engine-connections-1.0.1.json`.
- **Site and docs versions**: llms files, install-script examples, brand and
  social cards and `docs/packages.md` now refer to 1.0.1.

### Fixed

- **Duplicate language button**: the desktop sidebar had two controls that
  opened the same language menu (a globe icon and the language pill). The
  globe button is removed; the labelled language pill remains.

### Removed

- The unrelated `PONYTAIL-DEBT.md` file added in the previous contributor pull
  request.

- **Version note**: the desktop app is 1.0.1. The browser extension remains
  1.0.6 and the native messaging host stays 1.0.5.

## [1.0.0] - 2026-12-30

### Added

- **Packaging tooling**: `scripts/update-packages.mjs` regenerates manifest
  sources for **winget** (`packaging/winget`, package `Aetherdz.Zylra`),
  **Homebrew** (`packaging/homebrew/Casks/zylra.rb`) and **AUR**
  (`packaging/aur/zylra-bin/PKGBUILD` + `.SRCINFO`) from the published
  release, and `docs/packages.md` explains them. These channels are not
  published for 1.0.0; installs come from the release assets and the
  install scripts.
- **README demo**: a short GIF at the top of the README shows a browser
  hand-off into Zylra, where the queue downloads with automatic connections
  up to 32.
- **Community**: a short Roadmap section in the README,
  [`ROADMAP.md`](ROADMAP.md), [`CONTRIBUTING.md`](CONTRIBUTING.md), GitHub
  issue templates and starter `good first issue` tasks.

### Changed

- **Website header**: the top navigation includes **How it works** as in the
  design mockup, linking to the home page's How it works section in every
  language.

### Fixed

- **Host probe backoff test**: `failed_probe_doubles_host_probe_delay` now
  holds the four worker connections until the extra probe arrives, so the
  refusal is deterministic on fast machines and no longer fails CI
  intermittently.
- **README extension version**: the bundled browser extension is listed as
  1.0.6 in the English, Russian and Chinese READMEs.

- **Version note**: the desktop app is 1.0.0. The browser extension remains
  1.0.6 and the native messaging host stays 1.0.5.

## [0.9.4] - 2026-12-30

### Added

- **Automatic connections**: the Connections setting now defaults to Auto
  (`0`). Auto lets the segmented engine ramp from four up to 32 parallel
  HTTP Range connections per file and back off per host when a server
  pushes back; remembered host limits still apply. Manual values from 1 to
  32 remain available in Settings, the Add downloads composer and site
  profiles. Existing installs still on the old default of 12 move to Auto
  once (database schema v20); an explicit 12 chosen later stays manual.

### Fixed

- **AppImage environment leak**: the AppImage launcher exports its mount
  through `PYTHONHOME`, `PYTHONPATH`, `PATH`, `PERLLIB`,
  `GSETTINGS_SCHEMA_DIR`, `QT_PLUGIN_PATH` and GStreamer variables, which
  broke system Python tools such as a pip-installed `yt-dlp` spawned by the
  app (`Python path configuration: PYTHONHOME = '/tmp/.mount_.../usr/'`).
  The app now sanitizes its own environment once at startup — removing
  mount-prefixed values and mount entries from path lists — and external
  tool spawns strip the wider set of loader, plugin and path variables.
  `zy`, yt-dlp, ffmpeg and ffprobe now inherit the host environment.

### Changed

- **Connections copy**: product copy in all six app and site languages and
  the READMEs now says up to 32 connections; measured 0.7.0 benchmark
  figures stay unchanged.

- **Version note**: the desktop app is 0.9.4. The browser extension remains
  1.0.6 and the native messaging host stays 1.0.5.

## [0.9.3] - 2026-12-29

### Added

- **Website pages**: the site is now a set of separate prerendered pages in
  all six languages (42 pages): `/` (hero, how it works and the browser
  comparison), `/features/` (app views and benchmarks),
  `/browser-extension/`, `/download/`, `/command-line/`, `/faq/` and the
  unchanged `/windows-extension-help/`. The top navigation switches pages,
  and each page carries its own title, description, canonical, hreflang set,
  breadcrumb and (on the questions page) FAQ structured data. The sitemap,
  IndexNow list and `llms.txt` entry carry the new URLs.

### Changed

- **Add downloads composer**: Download sits beside the full-width link box
  again, 55 px tall and centred on the box (stacked full-width under
  520 px). The link badge and "Add downloads" heading sit 10 px clear of
  the box, and the hint row (one link per line plus the Ctrl V keys) sits
  under the box.
- **Insight rail**: the active-connections card is replaced by a compact
  Download progress card — combined percentage, a 5 px meter and one line
  with the active count and bytes left. Both rail cards keep their natural
  height in the two-column layout below 1320 px.

- **Version note**: the desktop app is 0.9.3. The browser extension remains
  1.0.6 and the native messaging host stays 1.0.5.

## [0.9.2] - 2026-12-29

### Changed

- **Add downloads composer**: the link box now spans the full composer width
  and rests taller (55 px, growing to 124 px before scrolling); Download,
  Paste, Import .txt and Link preview moved onto their own row underneath,
  with Link preview held to the far edge.
- **Insight rail returns**: the Downloads tab carries the side rail again
  beside the queue — storage usage with the percentage ring, meter and
  Manage storage shortcut, plus the active-connections card. Below 1320 px
  it folds into a two-column strip under the queue.
- **Fresh app captures**: hero, queue preview, social card and store
  screenshots were recaptured from the 0.9.2 studio.

### Fixed

- **Row action menu clipped**: the three-dot menu on a download row showed
  only its first item because each virtualized row is its own stacking
  context and the next row painted over the panel; the open row now lifts
  above its siblings and a viewport scrim closes the menu on an outside
  click.

- **Version note**: the desktop app is 0.9.2. The browser extension remains
  1.0.6 and the native messaging host stays 1.0.5.

## [0.9.1] - 2026-12-28

### Added

- **Sidebar collapse**: a chevron beside the sidebar brand collapses the
  navigation rail to 72 px and leaves icons only, with hover titles, compact
  badge counters and the way back. The choice persists under
  `zylra-sidebar-collapsed`, mirrors in right-to-left layouts and stays
  desktop-only so the mobile drawer is unchanged.
- **Title-bar minimize to tray**: the frameless minimize button now calls a
  `minimize_window` command that honours the `minimize_to_tray` setting when
  a tray exists and falls back to a normal minimize otherwise, instead of
  hiding the window through the webview API.

### Changed

- **Website**: rebuilt on the navy-cyan direction from the target mockups —
  the folded-ribbon header mark, a real 3D-tilted app window in the hero with
  light and dark captures, vivid cyan wave bands behind the hero and footer,
  one signal palette (ice `#F4FAFC` / navy-black `#061116` grounds, cyan
  `#0F7C9C` light / `#3FC7E8` dark, coral `#FF8F78` reserved for primary
  downloads), Instrument Sans and Alexandria type, fresh app and extension
  screenshots and translated hero and feature copy in all six languages.
  `website/DESIGN.md` and `scripts/check-contrast.mjs` describe and verify
  the palette; the Fraunces and Aref Ruqaa fonts and the four-palette switcher
  (`hum`, `folio`, `tenth`, `argot`) are gone.
- **Download studio layout**: the topbar scrolls with the page, the composer
  keeps a one-line height while empty, its actions sit on a single row and
  the queue cards use tighter spacing. The duplicate speed total was removed
  from the queue cards.
- **Browser extension popup**: light-mode header arrows are painted cyan on
  soft cyan discs while connected stays green and paused stays amber. The
  light and dark popup captures were refreshed and the 1.0.6 Chrome, Firefox
  and CRX archives rebuilt.

### Fixed

- **Floating Downloads heading**: the Studio topbar was still `position:
  sticky` with a transparent background, so the page title hovered over
  scrolled rows; it is now `relative` again.

- **Version note**: the desktop app is 0.9.1. The browser extension remains
  1.0.6 (rebuilt with brighter light-mode header arrows) and the native
  messaging host stays 1.0.5.

## [0.9.0] - 2026-12-28

### Added

- **Adaptive high-resolution playback**: the HTML5 player probes the first
  video stream once (codec, width, height) and only prepares a copy when
  needed. H.264 up to 1080p in a web container streams straight from disk;
  anything taller, or a non-H.264 codec, is transcoded once into a box capped
  at 1080p (720p on machines with four or fewer logical cores) with a
  `scale='min(1920,iw)':'min(<cap>,ih)'` filter, `superfast` preset, CRF 24
  and 160k AAC, so 4K sources decode at a resolution the webview can handle.
  The video element uses `preload="metadata"` and the buffering spinner only
  appears while playing.
- **Renewed extension signing key**: the Chromium extension ID is now
  `dhfhlcilgilbljmnfnoikfedcnmgopmn` (was `ddohmgenibpfpkokfihlndlbdmohchip`);
  the Edge ID `copoalgejiimjkgkfbomhcmlpjkipobb` and Firefox ID
  `zylra@zylra.app` are unchanged. Extension 1.0.6 Chromium/Firefox zips, the
  CRX, `updates.xml`, policy templates, native-host installers, help pages and
  installer scripts carry the new ID, and the WXT sources zip excludes
  `keys/**` so the private key never ships.
- **Braille installer banner**: the CLI installers (bash and PowerShell) print
  the folded-ribbon mark in teal with the coral download arrow instead of the
  old ASCII wordmark.

### Changed

- **Compact desktop layout**: the title bar uses an 18×22 window icon and
  drops the subtitle, the queue summary no longer repeats the total speed,
  the link bench grows from one line to two as links are pasted, and the
  virtualized queue list uses 84 px rows (8 px gap, 6 px compact). The
  sidebar, composer, window controls and queue cards were restyled for the
  denser studio layout.
- **Website**: returns to the editorial "Signal on a neutral ground" design
  from the 0.7.x branch — Fraunces and Aref Ruqaa display type, the "Free ·
  Desktop app" hero badge, italic gradient headline, the dark "One queue."
  hero plate with its queue preview, hero stats, highlights ticker, girih
  field and arabesque rule, the Benchmarks section, and the four-palette
  (Hum, Folio, Tenth, Argot) accent switcher stored under `zylra-palette` —
  now carrying the 0.9.0 copy, 0.9.0 screenshots and the 1.0.6 extension
  help text.
- **Brand assets**: site icons, logo, Open Graph images, README SVGs and the
  404 page follow the restored identity; docs and `llms.txt` /
  `llms-full.txt` describe 0.9.0 (extension 1.0.6, native host 1.0.5).

### Fixed

- **AppImage tool environment**: processes spawned for yt-dlp and its helpers
  drop leaked Python variables (`PYTHONHOME`, `PYTHONPATH`,
  `PYTHONSTARTUP`, `PYTHONUSERBASE`, `PYTHONEXECUTABLE`, `PYTHONNOUSERSITE`,
  `__PYVENV_LAUNCHER__`), and inside an AppImage also the runtime's
  `LD_LIBRARY_PATH`, `LD_PRELOAD` and GStreamer plugin paths, so external
  tools resolve the host's libraries instead of the read-only mount.
- **Player spinner**: seeking while paused no longer shows the buffering
  overlay.

- **Version note**: the desktop app is 0.9.0. The browser extension is 1.0.6
  (signed and published with the renewed key); the native messaging host
  stays 1.0.5.

## [0.8.0] - 2026-12-28

### Added

- **One-line desktop installers**: `https://zylra.aether-dz.cv/install.sh`
  (Linux x86_64 AppImage, macOS Apple silicon DMG) and
  `https://zylra.aether-dz.cv/install.ps1` (Windows x64 PowerShell) download
  the latest release for the current user, install it, add a launcher, and
  show the Zylra wordmark and a sixteen-cell transfer bar while it downloads.
  Options and behaviour are in `docs/install.md`; the website download section,
  READMEs and `llms.txt`/`llms-full.txt` document the commands.
- **Bundled `zy` CLI**: `zylra-cli` (short name `zy`) gains URL follow mode
  (`zy <url>` starts the app hidden and follows progress), batch files (`-f`),
  interactive paste screen, `--json` summaries, `zy ext` to set up the browser
  extension over RPC, and a Windows `__path` helper. The `.deb` postinst/postrm
  and NSIS installer hooks add `/usr/bin/zy` and the `zy` alias; both install
  scripts gain `--uninstall` and a PATH-safe `zy` entry.
- **Built-in HTML5 player only**: every queue and history item plays in the
  in-app HTML5 player with captions, auto-hiding controls, double-click
  fullscreen and an "Open with default player" fallback; the external mpv
  backend and its commands were dropped before release.
- **Extension TikTok support**: the extension recognizes TikTok reels, reads
  the active reel link from an already-open TikTok tab after a user gesture and
  normalizes shared links; popup, options and onboarding pickers are localized
  in all six languages.
- **Encrypted captured browser contexts**: browser download capture stores
  cookies, referrer and user agent encrypted at rest (AES-256-GCM, key file
  `0600`) and keeps them across restarts until the queue row is removed or the
  URL replaced; each request's cookies, referrer and user agent stay scoped to
  the captured origin.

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
  dark / `#0B6E8A` light), coral primary download CTAs, editorial display
  typography, hero waves, and a `#app` section with three live captures (queue,
  browser button, history) in alternating rows. The three captures include
  dark/light twins, the extension popup is a portrait card fitted to its frame,
  and the `#app` heading highlights its accent phrase in a cyan gradient. No
  palette picker.
- **Browser extension**: popup and options recoloured to the same sky-cyan
  palette with coral actions and matching light-mode values.
- **Installers**: desktop and CLI scripts (bash and PowerShell) print the
  wordmark in coral (`#FF8F78`, 256-colour 209) and the transfer bar in cyan
  (`#36C1E5`, 256-colour 80) instead of mint green; flags, detection and
  install behaviour are unchanged apart from the new `zy` and `--uninstall`
  support.
- **Brand assets**: brand marks, favicons, app/extension/Tauri icons, Open
  Graph images, screenshots and README images were regenerated on the
  sky-cyan palette with the folded-ribbon Z mark; the memory comparison chart
  is animated and the documentation palette copy matches.
- **App shell and UI**: frameless window chrome with custom window controls,
  a sidebar downloads badge, the ribbon logo, Inter and JetBrains Mono
  typography, a single-row queue toolbar, refined status pills, an area
  sparkline with wave bands, and platform brand marks for preview fallback,
  queue rows and history thumbnails.
- **Docs**: READMEs trimmed and updated with standalone CLI install commands;
  unsupported deep-link claims removed from the README translations.
- **Version note**: the desktop app is 0.8.0. The browser extension source is
  1.0.6 (zips rebuilt with the new palette and TikTok support); the published
  signed CRX and update manifests remain 1.0.5 until `extension/keys/zylra.pem`
  signs 1.0.6. The native messaging host is 1.0.5 so the app refreshes an older
  installed host at startup.

### Fixed

- **Publishing and queue state**: finished downloads publish through an
  exclusive-copy fallback when hard links are unavailable (exFAT/FAT32) and
  keep numbered collision retries; duplicate URL detection ignores completed
  or history files deleted from disk; browser capture is kept in the browser
  when the URL is already active.
- **Resume and engine**: retry re-queues failed or canceled jobs without
  discarding saved progress or segment plans (only restart-from-zero resets
  them); stray range replies are retried instead of wiping progress; resumed
  200 responses with unknown length restart cleanly; partial files are kept on
  checksum read errors; mid-transfer 403 mirror failover is classified; raw
  UTF-8 header values are preserved when parsing file names.
- **Rate, limits and progress**: per-download proxy and speed limit are honored
  for direct jobs; one global rate budget is shared across jobs; rate sleeps
  and stalled reads are cancellable; the whole-job retry budget resets when
  segments progress; connect failures are treated as transient; speed is
  smoothed over a window with an ETA.
- **Capture safety**: HTML responses are rejected for captured jobs, including
  mid-transfer, with `download.html_page` while preserving loaded partial data.
- **Storage and validation**: segment sets are replaced transactionally on plan
  changes; file names are truncated by bytes with reserved suffixes and the
  fuzz limits aligned.
- **Bridge and host**: the native host authenticates the app connection before
  forwarding jobs; the Windows named pipe restricts its DACL and verifies the
  pipe owner; Windows elevated extension-policy commands are self-contained.
- **Platform**: opening files on Windows uses `ShellExecuteW` instead of
  `cmd.exe`; the macOS ffmpeg build is pinned with a verified SHA-256.
- **Platform builds**: Windows named-pipe ACL sizing, extension unpack staging
  and CLI color-mode expectations follow the platform default, and the CLI
  test server switches accepted sockets back to blocking mode so macOS
  verification reads whole requests.
- **UI details**: dynamic titles and file names get `dir=auto`; preview probe
  failures no longer raise an error toast; Escape is captured for open Picker
  menus so dialogs and the player modal stay open; duplicate starting/error
  labels and audio-only fullscreen hints are removed; Instagram brand marks
  use unique gradient ids.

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
