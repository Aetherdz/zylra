<div align="center">
  <img src="docs/readme/banner.svg" alt="Zylra — every download, engineered" width="100%" />
</div>

<div align="center">
  <a href="https://github.com/Aetherdz/zylra/releases/latest"><img src="https://img.shields.io/github/v/release/Aetherdz/zylra?style=flat-square&label=release&color=3B82F6" alt="Latest release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-10B981?style=flat-square" alt="MIT license" /></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS-0EA5E9?style=flat-square" alt="Linux, Windows and macOS" />
  <img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2" />
  <img src="https://img.shields.io/badge/Rust-1.77%2B-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.77+" />
  <img src="https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=06121F" alt="React 19" />
  <img src="https://img.shields.io/badge/tests-130%20passing-10B981?style=flat-square" alt="130 tests passing" />
</div>

<p align="center">
  <strong>A fast, local-first download studio for the desktop.</strong><br />
  Multi-connection Rust engine for direct files. Native <code>yt-dlp</code> for media. One quiet queue.
</p>

<p align="center">
  <a href="#install"><strong>Install</strong></a> ·
  <a href="#interface">Screenshots</a> ·
  <a href="#build-from-source">Build from source</a> ·
  <a href="#security-model">Security</a> ·
  <a href="https://aetherdz.github.io/zylra/">Website</a>
</p>

<img src="docs/screenshots/zylra-downloads-dark.png" alt="Zylra downloads view" width="100%" />

---

## What Zylra is

Zylra reads the link instead of asking you a question. Direct files are split
across a pool of HTTP range connections by a native Rust engine. Media pages are
handed to `yt-dlp` with a safe argument array. Both streams report structured
progress into the same queue, and the queue survives restarts in SQLite.

No Electron shell. No Python sidecar. No account, telemetry or cloud round-trip.

|  |  |
| --- | --- |
| **Two engines** | Segmented HTTP downloader and `yt-dlp`, routed from the URL — overridable per batch. |
| **True resume** | Per-chunk `.part` files plus `yt-dlp -c`, so an interrupted download continues instead of restarting. |
| **Local-first** | Queue, history and settings live in one SQLite file on your disk. |
| **Bilingual** | Complete English and Arabic dictionaries with a real RTL layout. |

## What's new in 0.5.0

- **Browser extension** — a Manifest V3 extension for Chrome, Edge, Brave,
  Opera, Vivaldi and Firefox, with English and Arabic UI. It never downloads
  anything itself: it detects the page or video, lets you pick a quality, and
  hands the job to the app over a local native-messaging bridge.
- **No setup in the browser** — one button in Zylra finds the host binary,
  installs it, and writes the manifests for every browser it can see, on
  Linux, macOS and Windows.
- **Finish-line tolerant** — when `yt-dlp` fails on a cover image, subtitle or
  metadata step after the media is already on disk, the finished file is kept,
  marked complete and added to history instead of being thrown away.
- **Faster downloads** — larger read buffers, longer retry budgets, 16
  parallel fragments by default and a warm connection pool for the segmented
  engine.
- **Tools take care of themselves** — one button installs or updates `yt-dlp`,
  `ffmpeg` and `deno`, a switch turns the automatic refresh off, and the app
  checks at launch and every six hours while it runs.
- **No console flashes on Windows** — the browser bridge runs without a
  console window, and the app starts its helpers hidden.
- **New website** — the marketing site is a cool-neutral product page: one
  indigo signal, a floating navigation bar, a dark release plate with a live
  queue inside it, and a plain comparison against the browser downloader. All
  type is self-hosted, and English and Arabic share one voice.

The 0.4.0 archive work remains:

- **Archive packaging** — finished downloads can be packed into zip, 7z or tar
  with verification before publication.
- **Batch profiles** — per-site defaults and reusable presets.
- **Scheduling** — start and stop windows for the queue.

The 0.2.0 engine work remains the foundation:

- **Multi-connection engine** — HTTP range probing, 1–16 connections, dynamic
  work distribution, resumable part files, ETag validation and optional SHA-256.
- **Parallel queue** — 1–6 downloads at once, each with its own cancel token,
  across both engines.
- **Smart routing** — media hosts go to `yt-dlp`, direct files go to the
  segmented engine, and the choice can be overridden.
- **Signed updater** — `tauri-plugin-updater` with a GitHub Releases fallback,
  checksum verification and a launch-time update modal.
- **Self-provisioning tools** — missing `yt-dlp`, `ffmpeg` and `deno` binaries are
  downloaded, SHA-256 verified and kept current inside Zylra's data folder. One
  button installs and updates all three; the background refresh runs at launch
  and every six hours, and a single switch turns it off.
- **Finish-line tolerant** — when yt-dlp fails on a thumbnail or subtitle step
  after the media is on disk, the finished file is kept and added to history
  instead of being thrown away.
- **Format picker** — 4K/1440p/1080p/720p/480p/360p, inspected stream IDs, or
  audio as MP3, M4A, Opus, FLAC or WAV.
- **Built-in media player** — finished downloads stream through an authenticated
  `HTTP 206 Range` server, with `ffmpeg` remux support for `.mkv` and friends.

## Two engines, one queue

```mermaid
flowchart LR
  A[URL batch<br/>paste, .txt, drop] --> B{URL router}
  B -->|direct HTTP file| C[Segmented Rust engine<br/>1–16 range connections]
  B -->|media page| D[Native yt-dlp<br/>fragments, formats, subs]
  C --> E[(SQLite<br/>queue · settings · history)]
  D --> E
  E --> F[React 19 interface<br/>live telemetry · history · player]
```

## Features

| | |
| --- | --- |
| **Persistent queue** | `rusqlite` with versioned migrations; interrupted items are recovered on launch. |
| **Searchable history** | SQLite-backed search on title, URL, extractor, video ID or file path. |
| **Batch input** | Paste many links, import a `.txt` list, or drop links anywhere in the window. |
| **Presets** | Best, 4K, 1440p, 1080p, 720p, 480p, 360p, MP3 and FLAC — plus per-link format choice. |
| **Playlists & subtitles** | Opt-in playlist expansion with subtitle language selection. |
| **SponsorBlock** | Mark or remove validated categories. |
| **Trimming** | Download only a section with validated start and end times. |
| **Proxy & rate limit** | Optional proxy URL and `--limit-rate`, validated in Rust. |
| **Duplicate detection** | Extractor + video ID, with a URL fallback when metadata is unavailable. |
| **Safe filenames** | Template placeholders, illegal-character removal, traversal protection. |
| **Turtle Mode** | One switch caps every active transfer for calls and shared Wi-Fi. |
| **Smart categories** | Finished files land in Videos, Audio, Programs, Documents, Archives or Images. |
| **Browser extension** | Send the page or video you are watching from Chrome, Edge, Brave, Opera, Vivaldi or Firefox; Zylra downloads it with the same engine. |

## Interface

Every screenshot is captured from the current interface. The site also embeds
the real React UI in demo mode at
[aetherdz.github.io/zylra](https://aetherdz.github.io/zylra/#interface) — no
installer and no backend.

| Downloads — dark, English | Downloads — light, Arabic RTL |
| :---: | :---: |
| [<img src="docs/screenshots/zylra-downloads-dark.png" alt="Downloads, dark theme" />](docs/screenshots/zylra-downloads-dark.png) | [<img src="docs/screenshots/zylra-downloads-rtl.png" alt="Downloads, Arabic RTL" />](docs/screenshots/zylra-downloads-rtl.png) |

| Built-in Rust player | Settings, tools and updater |
| :---: | :---: |
| [<img src="docs/screenshots/zylra-player.png" alt="Built-in media player" />](docs/screenshots/zylra-player.png) | [<img src="docs/screenshots/zylra-settings.png" alt="Settings" />](docs/screenshots/zylra-settings.png) |

The site in [`website/`](website) builds to [`docs/`](docs) and ships an
interactive preview of the interface at
[aetherdz.github.io/zylra](https://aetherdz.github.io/zylra/).

<details>
<summary><strong>What the app includes</strong></summary>

- **Downloads** — batch input, link inspection, per-link video and audio format
  selection, engine and preset controls, live per-segment bars, speed sparklines,
  and per-item play, open, reveal, pause, resume, retry and remove actions.
- **Player** — audio and video play inside Zylra over a token-gated range server,
  with playback speed and keyboard shortcuts.
- **History** — completed items with local search, copy and direct playback.
- **Settings** — folder picker, theme and palette controls, connection and
  concurrency sliders, Turtle Mode, proxy, rate limits, tool installer and
  updater, and the signed app updater.

</details>

## Install

Grab the package for your platform from
**[GitHub Releases](https://github.com/Aetherdz/zylra/releases/latest)**.

| Platform | Package | Command |
| --- | --- | --- |
| Debian / Ubuntu | `.deb` | `sudo dpkg -i Zylra_<version>_amd64.deb` |
| Any Linux | `.AppImage` | `chmod +x Zylra_<version>_amd64.AppImage && ./Zylra_<version>_amd64.AppImage` |
| Windows | NSIS `.exe` | Run the installer |
| macOS | `.dmg` | Open and drag Zylra to Applications |

Releases also publish signed updater metadata (`latest.json`) and
`SHA256SUMS`. The **website** in [`website/`](website) is served at
[zylra.aetherdz.cv](https://zylra.aetherdz.cv/) from the Vercel project, and a
copy of the same build is published to GitHub Pages by
`.github/workflows/pages.yml`.

### Browser extension

Open Zylra → **Extension** → **Add to browser**. The app registers the local
bridge, writes the `ExtensionSettings` policy that installs and pins the signed
CRX for every Chromium browser it finds, and opens the browser. Zylra starts
hidden with the computer by default (Settings → **Start with the computer**), so
the extension keeps working while the window stays closed.

The website keeps the same policy as copy-paste scripts for headless installs
and managed fleets. They install the signed CRX from
`https://zylra.aetherdz.cv/extension/` and keep it updated through
`updates.xml`:

```bash
# Linux: writes /etc/opt/{chrome,edge} and /etc/{chromium,brave} policies
curl -fsSL https://zylra.aetherdz.cv/extension/install-linux.sh | bash
```

```powershell
# Windows: HKCU only, no administrator rights
irm https://zylra.aetherdz.cv/extension/install-windows.ps1 | iex
```

```bash
# macOS: writes and opens a configuration profile
curl -fsSL https://zylra.aetherdz.cv/extension/install-macos.sh | bash
```

Firefox release builds accept only a Mozilla-signed XPI, so that path is
AMO-only; `--remove` on any script above undoes the policy.

## Build from source

```bash
git clone https://github.com/Aetherdz/zylra.git
cd zylra
npm install
npm run build            # type-check + production frontend
cd src-tauri && cargo build --release
```

**Prerequisites**

- Rust stable and Cargo (MSRV 1.77)
- Node.js 18+ and npm
- Tauri 2 system libraries — on Ubuntu 22.04+:

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev \
  libayatana-appindicator3-dev librsvg2-dev build-essential
```

**Run and package**

```bash
npm run tauri dev        # desktop app with hot reload
npm run tauri build      # bundle for the host OS
```

The marketing site and its embedded interface demo build with:

```bash
npm run build:site       # website + live demo → docs/
```

`tauri.conf.json` uses `"targets": "all"`, so the output formats follow the host:
`.deb`/`.AppImage` on Linux, `.exe`/MSI on Windows, `.dmg`/`.app` on macOS.

<details>
<summary><strong>Updater signing key</strong></summary>

Local and CI builds need the private key matching the public key in
`src-tauri/tauri.conf.json`:

```bash
export TAURI_SIGNING_PRIVATE_KEY="$PWD/.updater-key"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""
npm run tauri build
```

Store the full key in the `TAURI_SIGNING_PRIVATE_KEY` repository secret for
GitHub Actions. `.updater-key*` is ignored by git.

</details>

## Architecture

| Path | Responsibility |
| --- | --- |
| `src-tauri/src/router.rs` | URL classification between the segmented engine and `yt-dlp`. |
| `src-tauri/src/idm_engine.rs` | Range probing, chunk planning, worker pool, resume, ETag, SHA-256. |
| `src-tauri/src/ytdlp.rs` | Process spawning, progress parsing, format inspection, tool updates. |
| `src-tauri/src/downloader.rs` | Queue orchestration, concurrency limits, cancellation. |
| `src-tauri/src/player.rs` | Token-gated loopback HTTP range server and remux hand-off. |
| `src-tauri/src/db.rs` | SQLite schema, versioned migrations, queue and history queries. |
| `src-tauri/src/validate.rs` | Every user input validated in Rust before use. |
| `src-tauri/src/ext_bridge.rs` | Local IPC for the browser extension: Unix socket / named pipe, token auth, queue events. |
| `src-tauri/src/ext_install.rs` | One-click registration of the native messaging host for every installed browser. |
| `extension/` | MV3 extension (WXT + TypeScript), English and Arabic UI. |
| `native-host/` | `zylra-host`, the native messaging bridge; headless installers. |
| `src/components/*` | React 19 views for downloads, history, settings and the player. |

The extension architecture, protocol and install paths are documented in
[`extension/README.md`](extension/README.md).

## Security model

- `yt-dlp` is an external binary and is never bundled as source in this repo.
- Processes are spawned with `std::process::Command` and an argument array. No
  shell string is built, and every URL is placed after `--`.
- `file://` and non-HTTP(S) URLs are rejected. `zylra://add?url=…` and
  `zylra://download?url=…` deep links are validated before use.
- User inputs — preset, template, trim times, proxy, rate limit, SponsorBlock
  categories, ids and download folder — are validated in Rust.
- Archive passwords are used only for the current add request; queue metadata
  deliberately stores no password and cannot restore one after restart.
- The browser extension never talks HTTP. It reaches the app through a per-user
  socket or named pipe, authenticated by a `0600` token; it requests no cookies,
  no tab access and no `<all_urls>` permission.
- Archive paths are rendered as a single sanitized filename inside the chosen
  download folder. Existing archive names are never overwritten.
- Split archives are verified by joining their temporary parts before
  publication; originals are retained for split outputs to avoid breaking
  access when only the first part is opened.
- The Tauri capability grants window controls plus only the dialog, opener,
  notification, process and updater plugins the interface uses. No shell or
  filesystem plugin access.
- File writes are limited to the chosen download folder (sanitized names) and
  Zylra's app-data directory.

## Verification status

Snapshot for `0.5.8`. Palettes rest on shared neutral light and dark planes
with flat, vivid accents (Hum, Folio, Tenth, Argot). Settings split into a
persisted Simple view for appearance, download folder and everyday behavior
and an Advanced view for defaults, media, packaging, profiles, network and
tools. Downloads gained a compact insight rail with storage usage read through
a native `disk_usage` command, the sidebar carries the faceted total-speed
plate, and the queue-filter tiles are restyled. This release ships extension
`1.0.4` and host `1.0.4`; run the checks below against the current checkout
before publishing.

The 0.5.7 release added the download composer quick add row with Auto, Audio
only and Mute modes, clipboard paste shortcuts, and an opt-in paste-to-start
choice that accepts only one valid link and offers undo. Backend errors share
one stable code set with English and Arabic wording in both the app and the
browser extension. Video codec (H.264 or AV1) and container (MP4, MKV or WebM)
preferences sit beside ready-made filename styles with a live preview, embed
metadata and cover-art options, and Mute mode removes the audio track with
ffmpeg after download. That release shipped extension `1.0.4` and host `1.0.4`.

The 0.5.6 release rebuilt the website around four vivid palettes (Hum, Folio,
Tenth, Argot) with a highlights ticker, a compact side preview of the app, and
a mobile layout that stacks the comparison table and extension matrix without
sideways scrolling; its copy stays plain in English and Arabic and prints no
version number or checksum wording. On Linux, the signed in-app updater
installs `.deb` and `.rpm` packages through `pkexec` and the desktop
authorization dialog on a background thread, reports authorization,
installation and restart stages in the update dialog, and no longer falls back
to a zenity/kdialog password prompt or terminal `sudo`. That release shipped
extension `1.0.3` and host `1.0.3`.

The 0.5.5 release fixed single-stream and range-less downloads, shared one
connection for small files, and preserved the resumable on-disk format; transfer
hashes matched in every benchmark scenario and resume succeeded after either
the server or the app was killed. It shipped extension `1.0.3` and host
`1.0.3`, with extension status polls using a cache instead of spawning helpers
and the popup stopping its polling when idle or hidden; a Windows CI job runs
the native tests and clippy, and the Windows control-plane benchmark runs by
workflow dispatch.

The 0.5.4 release removed the console window that Windows showed while the
extension was in use. The native-messaging host builds as a GUI-subsystem
binary (no console can ever appear), the app hides every helper it starts
(`tasklist`, `reg`), and the app refreshes the registered host at launch when
it ships a newer one, so an app update fixes the bridge without reinstalling
the extension. It replaces a host that Windows may still hold open by renaming
the old image aside and copying the new one in. That release shipped extension
`1.0.2` and host `1.0.1`.

The 0.5.3 work made "Add to browser" verifiable: it asks
each detected browser which managed-policy directory it actually reads (so
Chrome for Testing, snap and custom builds stop silently ignoring the policy),
writes the policy there, then confirms the install by finding the extension
version in that browser's profile. A browser that is already open picks the
policy up in about a second, so no restart is required on Linux or Windows. It
ships extension `1.0.2`; run the checks below against the current checkout
before publishing.

Downloads also start sooner: a link is probed with one bounded range request
(6 s cap) instead of a HEAD plus a second request, the answer is remembered for
ten minutes, and the probe key ignores tracking parameters and `youtu.be`
shortcuts, so the preview and the transfer share one result. A host that never
answers no longer blocks the start: the transfer begins on a single stream and
reports its own size. The interface ships four switchable palettes — Hum
(soft grey with magenta, the default), Folio (warm paper with emerald), Tenth
(plum with gold) and Argot (monochrome ink with a spectrum) — each in light and
dark planes. Light is the default and the theme choice is remembered.

| Check | Result |
| --- | :---: |
| `cargo fmt --check` | ✅ |
| `cargo clippy --all-targets -- -D warnings` | ✅ |
| `cargo test` (113 passed, 1 ignored) | ✅ |
| `npm run test:contrast` (4 palettes, dark and light themes) | ✅ |
| `node scripts/test-i18n-fallback.mjs` | ✅ |
| `node scripts/check-extension-release.mjs` (signed CRX3) | ✅ |
| Policy install end to end (`ext_policy` ignored test, real Chrome) | ✅ |
| `npm run typecheck && npm run build` | ✅ |
| `cargo test ext_install` (host discovery + manifests) | ✅ |
| Extension build (`wxt build` + signed CRX3 pack) | ✅ |
| Windows cross-check + clippy (`cargo check`/`clippy --target x86_64-pc-windows-gnu`) | ✅ |
| `npm run build:site` (`docs/` + live demo) | ✅ |
| Resume after killed server/app (`bench/resume_test.py`) | ✅ |
| Linux `.deb` bundle | CI |
| Live `yt-dlp` extractor runs against external sites | — |
| Windows and macOS runtime behavior | CI only |
| Full manual GUI pass on every desktop | — |

## Roadmap

- [x] Segmented multi-connection engine with resume
- [x] Native `yt-dlp` pipeline with format inspection
- [x] Signed updater and managed tool installation
- [x] Built-in range-server media player
- [x] English and Arabic with RTL layout
- [ ] Automatic clipboard watcher
- [x] Browser extension with a native bridge
- [ ] Batch converter
- [x] Global keyboard accelerators

## Licensing

Zylra is released under the **MIT License** — see [`LICENSE`](LICENSE). It is a
clean-room implementation; no GPL-3.0 or reference-project source was copied.
Dependency licenses are listed in [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md),
and the clean-room decision is recorded in [`docs/LICENSING.md`](docs/LICENSING.md).

<div align="center">
  <br />
  <a href="https://github.com/Aetherdz/zylra"><img src="docs/readme/lockup.svg" alt="Zylra" width="260" /></a>
  <br /><br />
  <sub>Built with Tauri 2, Rust and React 19 · MIT</sub>
</div>
