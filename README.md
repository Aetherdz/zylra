# ⚡ Zylra

**A fast, local-first desktop download manager.**

Zylra pairs a native **Tauri 2 + Rust** backend with a focused **React 19 +
TypeScript** interface. Direct files run through a multi-connection segmented
engine; media links run through native `yt-dlp`. Queue, settings, history and
per-segment progress live in a local SQLite database.

> **Status:** `0.2.0`. The Rust engine, migration path, updater logic and
> frontend are covered by `cargo fmt`, `clippy -D warnings`, unit tests and a
> production frontend build. See [Verification status](#verification-status).

```
   ╔═══════════════════════════════════════════════╗
   ║   Z Y L R A   ·   download studio             ║
   ╚═══════════════════════════════════════════════╝
```

## What's new in 0.2.0

- **Multi-connection engine:** HTTP range probing, 1–16 connections, dynamic
  work distribution, resumable per-chunk part files, ETag validation and
  optional SHA-256.
- **Parallel queue:** 1–6 downloads run at once, each with its own cancel
  token, across both engines.
- **Smart routing:** media hosts go to `yt-dlp`; direct files go to the
  segmented engine; the choice can be overridden per batch.
- **Signed app updater & startup modal:** `tauri-plugin-updater` with a GitHub
  Releases fallback, `.deb` hand-off, checksum verification, and an automatic
  launch `UpdateModal`.
- **Auto-managed tools:** missing `yt-dlp`, `ffmpeg`, and `deno` binaries are
  automatically installed (SHA-256 verified) and kept up to date inside Zylra's
  local app-data folder.
- **Video & audio format selector:** pick 4K/1440p/1080p/720p/480p/360p, exact
  inspected stream IDs, or audio formats (`MP3`, `M4A`, `Opus`, `FLAC`, `WAV`).
- **Built-in Rust media player:** stream finished downloads directly inside
  Zylra over an authenticated `HTTP 206 Range` server with `ffmpeg` remux
  support for `.mkv` and other containers.
- **Redesigned interface:** Studio Carbon + Signal Emerald, four live accents,
  light/dark/system themes, animated per-segment telemetry and a rebuilt
  bilingual layout.
- **Rebuilt website:** `website/` builds to `docs/` with an OS-aware download
  button, real screenshots, and a live interface preview.

## Why Zylra

- **Native, not a web wrapper.** Rust spawns `yt-dlp` directly with argument
  arrays — no shell strings, no Python backend.
- **Resumable by design.** Interrupted downloads keep their `.part` files and
  resume with HTTP `Range` / `yt-dlp -c`.
- **Bilingual.** Full English and Arabic dictionaries with proper RTL layout.
- **Local-first.** SQLite queue, settings and history live on your machine.

## Key features

These are the features actually implemented in this repository:

- **Persistent queue** in SQLite via bundled `rusqlite` (queue, settings,
  history) with versioned migrations. Interrupted items are recovered on
  startup.
- **Searchable history** served by SQLite from the Rust backend (title, URL,
  extractor, video ID or file path).
- **Batch input:** add one or many URLs, paste a bulk list, or import a `.txt`
  file (one URL per line, up to 200 per batch).
- **Presets & custom format picker:** Best, 4K, 1440p, 1080p, 720p, 480p,
  360p, MP3 and FLAC, plus per-link video resolution and audio track/codec
  selection (`MP3`, `M4A`, `Opus`, `FLAC`, `WAV`, or inspected track IDs).
- **Two download engines:** a segmented Rust engine for direct HTTP(S) files
  and `yt-dlp` for media, routed automatically from the URL.
- **Built-in Rust media player:** stream finished video and audio directly
  inside Zylra via an authenticated loopback `HTTP 206 Range` server, with
  playback speed controls (`0.75x`–`2.0x`), keyboard shortcuts, and fast
  `ffmpeg` container remuxing for formats such as `.mkv`.
- **Automatic tool provisioning & updates:** missing `yt-dlp`, `ffmpeg`, and
  `deno` binaries are downloaded, SHA-256 verified, and extracted into
  Zylra's local data directory automatically — and kept up to date on launch.
- **Native downloading:** `yt-dlp` with `--concurrent-fragments`, `.part`
  files, kill-and-resume via `-c`, retry, remove and clear-finished controls.
- **Structured progress:** `--newline` plus a machine-readable
  `--progress-template`, with UTF-8 Python I/O forced for reliable parsing of
  percent, speed, ETA and fragment `n/m`.
- **Duplicate detection** by extractor + video ID, with a URL fallback when
  metadata cannot be probed.
- **Safe filename templates:** placeholders such as `%(title)s`, illegal
  character removal, length limits and path-traversal protection.
- **SponsorBlock:** enable/disable, mark or remove mode, validated categories.
- **Trimming:** download sections with validated start/end times.
- **Proxy and speed limit:** optional proxy URL and `--limit-rate`, validated
  in Rust.
- **Tool detection:** PATH-first lookup for `yt-dlp`, `ffmpeg` and Deno, with
  paths and versions reported in Settings. Deno is a first-class detected tool
  for YouTube JS challenges.
- **Built-in yt-dlp updater:** fetch release metadata, download over HTTPS with
  resume, verify the official SHA-256 checksum, keep a backup and replace only
  Zylra's managed copy — never a binary found on `PATH`.
- **Real resumable HTTP downloader** in Rust: range probing, per-chunk
  `.part` files, concatenation, SHA-256 verification and end-to-end tests
  against a local range server.
- **English + Arabic UI** with full dictionaries and RTL layout using logical
  CSS.

### Deferred / not implemented

Deferred by design: custom keyboard accelerators, batch converter, auto-sync,
browser extension and a clipboard watcher. Explicitly cut: live-chat archive,
mirror fallbacks, French/Spanish localization, BitTorrent/FTP/Debrid and a live
web studio.

## Interface

Real screenshots captured from the packaged Linux build (`v0.2.0`):

| Downloads (Dark · English) | Downloads (Light · Arabic RTL) |
| --- | --- |
| ![Zylra Downloads Dark](docs/screenshots/zylra-downloads-dark.png) | ![Zylra Downloads Arabic RTL](docs/screenshots/zylra-downloads-rtl.png) |

| Built-in Rust Media Player | Settings & Managed Tools |
| --- | --- |
| ![Zylra Built-in Player](docs/screenshots/zylra-player.png) | ![Zylra Settings](docs/screenshots/zylra-settings.png) |

The website in [`website/`](website/) (built to [`docs/`](docs/)) also includes a
live, interactive preview of the interface. The app itself ships:

- **Downloads:** bulk URL input, link inspection with per-link video/audio
  format selection, engine and preset controls, live per-segment bars, speed
  sparklines, and per-item play/open/reveal/pause/resume/retry/remove actions.
- **Built-in player:** play finished audio and video directly inside Zylra over
  a token-gated Rust HTTP range server.
- **History:** completed items with local search, copy, and direct playback.
- **Settings:** folder picker, theme and accent controls, connection and
  concurrency sliders, Turtle Mode speed, proxy, rate limits, behavior toggles,
  automatic tool installer/updater (`yt-dlp`, `ffmpeg`, `deno`), and the signed
  app updater with launch modal (`UpdateModal`).

## Installation

Download the latest release for your platform from
[GitHub Releases](https://github.com/Aetherdz/zylra/releases/latest). The release
workflow publishes Linux `.deb`/`.AppImage`, Windows NSIS `.exe`, macOS `.dmg`,
signed updater metadata (`latest.json`) and `SHA256SUMS`.

```sh
# Debian / Ubuntu (replace with the current version)
sudo dpkg -i Zylra_<version>_amd64.deb

# AppImage
chmod +x Zylra_<version>_amd64.AppImage
./Zylra_<version>_amd64.AppImage
```

The website source in [`website/`](website/) builds to [`docs/`](docs/) and is
deployed by `.github/workflows/pages.yml`.

## Build from source

### Prerequisites

- **Rust** (stable) and **Cargo**
- **Node.js** 18+ and **npm**
- **Tauri 2 system dependencies** for your OS — on Ubuntu 22.04+:

  ```sh
  sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev \
    libayatana-appindicator3-dev librsvg2-dev build-essential
  ```

- **`yt-dlp`** on `PATH` (or let Zylra use a managed copy), plus `ffmpeg` and
  optionally `deno` for best results.

### Build

```sh
npm install
npm run build        # type-check TypeScript and build the frontend

cd src-tauri
cargo build          # or: cargo build --release
```

### Run the desktop app

```sh
npm install
npm run tauri dev
```

### Package a desktop bundle

```sh
npm run tauri build
```

`tauri.conf.json` uses `"targets": "all"`, so the bundle formats depend on the
host OS. Linux can produce `.deb` and `.AppImage`; Windows produces `.exe`/MSI;
macOS produces `.dmg`/`.app` — each only on a matching host or CI runner.

## Usage

1. Open the **Downloads** tab and paste one or more HTTP(S) URLs (one per line),
   or import a `.txt` file.
2. Pick an engine (**Auto**, multi-connection or `yt-dlp`) and a preset.
3. Start the queue. Direct files are split across connections by the Rust
   engine; media links launch `yt-dlp` with a safe argument array. Both stream
   structured progress back into the UI.
4. **Pause** kills the process but keeps the `.part` file; **Resume** continues
   from where it stopped.
5. Review finished items in **History**, and configure defaults, tools and the
   `yt-dlp` updater in **Settings**. Switch between English and Arabic at any
   time; the Arabic UI lays out right-to-left.

## Security model

- `yt-dlp` is an external binary; it is never bundled as source in this repo.
- Downloads are spawned with `std::process::Command` and an argument array. No
  shell command string is built, and every URL is placed after `--`.
- `file://` and non-HTTP(S) URLs are rejected. `zylra://add?url=...` and
  `zylra://download?url=...` deep links are validated before use (OS-level
  protocol registration is not part of this MVP).
- All user inputs (preset, template, trim times, proxy, rate limit,
  SponsorBlock categories, ids, download folder) are validated in Rust.
- The Tauri capability grants core window controls plus only the dialog,
  opener, notification, process and updater plugins the interface actually
  uses. It grants no shell or filesystem plugin access.
- File writes are limited to the chosen download folder (sanitized filenames)
  and Zylra's app-data directory (database, managed binary, backups, `.part`
  files).

## Development

Keep build output out of the repo (useful on small disks):

```sh
export CARGO_TARGET_DIR=/tmp/zylra-target
export CARGO_HOME=/tmp/cargo-home
export NPM_CONFIG_CACHE=/tmp/npm-cache
```

Frontend:

```sh
npm install
npm run build        # tsc --noEmit && vite build
npm run typecheck
```

Backend checks and tests:

```sh
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Resumable-downloader smoke test (local HTTP `Range` server, no network):

```sh
cargo run --example smoke_download
```

### Updater signing key

Local and CI builds need the private key that matches the public key in
`src-tauri/tauri.conf.json`:

```sh
export TAURI_SIGNING_PRIVATE_KEY="$PWD/.updater-key"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""
npm run tauri build
```

For GitHub Actions, store the full contents of `.updater-key` in the
`TAURI_SIGNING_PRIVATE_KEY` repository secret. Never commit the private key;
`.updater-key*` is already ignored.

## Verification status

Snapshot of what has been verified for `0.2.0`.

**Tested here:**

- `cargo fmt --check`
- `cargo clippy --all-targets -- -D warnings`
- `cargo test` — 57 passed, 0 failed (including segmented downloads, pause and
  resume, migration V2, router, updater parsing and validation)
- Frontend `npm run typecheck && npm run build`
- Website `cd website && npm run build` → `docs/`
- A Linux `.deb` bundle build through `npm run tauri build -- --bundles deb`

**Not yet verified here:**

- Live `yt-dlp` extractor runs against external sites.
- Windows and macOS runtime behavior; CI builds those installers.
- A manual click-through of the packaged GUI on every desktop environment.

## Licensing

Zylra is released under the **MIT License** — see [`LICENSE`](LICENSE). It is a
clean-room implementation; no GPL-3.0 or reference-project source was copied.
Direct dependency licenses are listed in
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md), and the clean-room
licensing decision is recorded in [`docs/LICENSING.md`](docs/LICENSING.md).

## Links

- Repository: <https://github.com/Aetherdz/zylra>
- Releases: <https://github.com/Aetherdz/zylra/releases>
