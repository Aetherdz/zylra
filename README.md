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
  <img src="https://img.shields.io/badge/tests-57%20passing-10B981?style=flat-square" alt="57 tests passing" />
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

## What's new in 0.3.0

- **New brand set** — the original mark rebuilt on clean vector geometry, with a
  matching wordmark, 16–1024 px icons, an `.ico`, a social card and README art.
- **Redesigned interface** — a rebuilt button system, a paste action in the link
  composer, category-coloured download cards and engine-coloured badges.
- **Rebuilt website** — a full colour system across every section, a spec sheet,
  FAQ, structured footer and a live in-browser demo of the real interface.
- **Redesigned README** — banner, badges, screenshot gallery, architecture and
  verification tables.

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
  downloaded, SHA-256 verified and kept current inside Zylra's data folder.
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

## Interface

Every screenshot is captured from the `v0.3.0` interface. The site also embeds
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
- **Settings** — folder picker, theme and accent controls, connection and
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
`SHA256SUMS`. The **website** in [`website/`](website) builds to [`docs/`](docs)
and is deployed by `.github/workflows/pages.yml`.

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
| `src/components/*` | React 19 views for downloads, history, settings and the player. |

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

Snapshot for `0.4.0`. This release adds archive packaging, batch/site profiles,
scheduling and keyboard shortcuts; run the checks below against the current
checkout before publishing.

| Check | Result |
| --- | :---: |
| `cargo fmt --check` | ✅ |
| `cargo clippy --all-targets -- -D warnings` | ✅ |
| `cargo test` | run before release |
| `npm run typecheck && npm run build` | run before release |
| `npm run build:site` (`docs/` + live demo) | ✅ |
| Linux `.deb` bundle | ✅ |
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
- [ ] Browser extension and batch converter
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
