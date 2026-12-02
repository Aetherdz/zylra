# ⚡ Zylra

**A fast, modern, cross-platform yt-dlp download studio.**

Zylra is a clean-room desktop app for managing `yt-dlp` downloads. It pairs a
native **Tauri 2 + Rust** backend with a lightweight **React 19 + TypeScript**
frontend, and keeps your queue, settings and history in a local SQLite
database.

> **Status:** early MVP (`0.1.0`). The backend is unit-tested and the download
> engine has a real end-to-end smoke test, but the packaged desktop GUI has not
> been manually verified on a graphical session, and `yt-dlp` has not been run
> against live sites here. See [Verification status](#verification-status).

```
   ╔═══════════════════════════════════════════════╗
   ║   Z Y L R A   ·   yt-dlp download studio      ║
   ╚═══════════════════════════════════════════════╝
```

## Why Zylra

- **Native, not a web wrapper.** Rust spawns `yt-dlp` directly with argument
  arrays — no shell strings, no Python backend.
- **Resumable by design.** Interrupted downloads keep their `.part` files and
  resume with HTTP `Range` / `yt-dlp -c`.
- **Bilingual.** Full English and Arabic dictionaries with proper RTL layout.
- **Local-first.** SQLite queue, settings and history live on your machine.

## Key features (MVP)

These are the features actually implemented in this repository:

- **Persistent queue** in SQLite via bundled `rusqlite` (queue, settings,
  history) with versioned migrations. Interrupted items are recovered on
  startup.
- **Searchable history** served by SQLite from the Rust backend (title, URL,
  extractor, video ID or file path).
- **Batch input:** add one or many URLs, paste a bulk list, or import a `.txt`
  file (one URL per line, up to 200 per batch).
- **Presets:** Best, Audio only, 720p and 1080p.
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
- **Real resumable HTTP downloader** in Rust: HTTP `Range`, `.part` file,
  SHA-256 verification, covered by unit tests and a smoke example.
- **English + Arabic UI** with full dictionaries and RTL layout using logical
  CSS.

### Deferred / not implemented

Deferred by design: custom keyboard accelerators, batch converter, auto-sync,
browser extension. Explicitly cut: clipboard watcher, live-chat archive, mirror
fallbacks, French/Spanish localization, BitTorrent/FTP/Debrid and a live web
studio.

## Previews

No screenshots have been captured for this MVP yet. The desktop UI is described
here honestly rather than shown with fabricated images:

- **Downloads tab:** URL input and bulk add, a queue table with preset, status,
  percent, speed, ETA and per-item pause/resume/retry/remove actions.
- **History tab:** completed items with a SQLite-backed search box (title, URL,
  extractor, video ID or path) and a clear-history action.
- **Settings tab:** download folder, language toggle (EN/عربي), preset,
  filename template, concurrency, SponsorBlock, proxy, rate limit and detected
  tools (paths + versions), plus the `yt-dlp` update flow.

When real screenshots exist they will be added here.

## Installation

### Linux — v0.1.0

These are the real artifacts built from this repository and attached to the
[v0.1.0 GitHub Release](https://github.com/Aetherdz/zylra/releases/tag/v0.1.0).
Hashes were produced from the uploaded files with `sha256sum`.

| Asset | Size | SHA-256 |
| --- | --- | --- |
| [`Zylra_0.1.0_amd64.deb`](https://github.com/Aetherdz/zylra/releases/download/v0.1.0/Zylra_0.1.0_amd64.deb) | 3,161,572 bytes | `64416f827518b5fd393efb48b12b676b98c6e0edf7e14163042d7a2bb06d274e` |
| [`Zylra_0.1.0_amd64.AppImage`](https://github.com/Aetherdz/zylra/releases/download/v0.1.0/Zylra_0.1.0_amd64.AppImage) | 81,844,728 bytes | `16a074fe373ef9db4d8e2e271b20143fcc0e7bdf3358babd542b921c81daa7b4` |

```sh
# Debian / Ubuntu
sudo dpkg -i Zylra_0.1.0_amd64.deb

# Or AppImage
chmod +x Zylra_0.1.0_amd64.AppImage
./Zylra_0.1.0_amd64.AppImage
```

The two assets above were built on an **Ubuntu 24.04** host. CI also builds
Linux on `ubuntu-22.04`. **Windows `.exe`, macOS `.dmg` and the CI Linux
bundles are workflow artifacts, not release assets.** The GitHub Actions matrix
(`ubuntu-22.04`, `windows-latest`, `macos-latest`) produces them; no `.exe`/`.dmg`
release download is claimed.

See [`docs/index.html`](docs/index.html) for the in-repo download page (a static
file; it is not automatically deployed as a public website).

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
2. Pick a **preset** (Best, Audio only, 720p, 1080p).
3. Start the queue. Zylra launches `yt-dlp` with a safe argument array and
   streams structured progress back into the UI.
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
- The Tauri capability grants only `core:default` to the main window — no
  shell, filesystem, HTTP-plugin or dialog permissions.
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

## Verification status

This is an honest snapshot of what has and has not been verified.

**Tested here:**

- `cargo fmt --check`
- `cargo clippy --all-targets -- -D warnings`
- `cargo test` — 38 passed, 0 failed
- Frontend `npm ci` + `npm run build`
- `src-tauri/examples/smoke_download.rs`: a local `Range` server exercises the
  resumable downloader, confirms `resumed=true`, 1,048,576 bytes and SHA-256
  `9ed3c0131c71a9ac2351637b6401f73e384ade31ed8e6fe955f11071350a276c`,
  re-checked with the external `sha256sum` command.
- Linux Tauri bundling with
  `npm run tauri build -- --bundles deb,appimage`, producing the two v0.1.0
  assets listed above.
- A manual local run of the official `yt-dlp 2026.11.23` Linux binary against
  an HTTP file using the app's argument set, confirming `ZYLRAPROG` progress
  markers are emitted. Live-site extractors were not exercised.

**Not yet verified:**

- The packaged **Rust/Tauri GUI** on a real graphical session.
- **Real `yt-dlp` runs against live sites** (network, extractor and format
  behavior).
- **Windows and macOS** binaries. Only the Linux artifacts above were built
  here; the CI matrix builds `.exe`/`.dmg` as workflow artifacts, not release
  assets.
- macOS and Windows runtime behavior.

## Licensing

Zylra is released under the **MIT License** — see [`LICENSE`](LICENSE). It is a
clean-room implementation; no GPL-3.0 or reference-project source was copied.
Direct dependency licenses are listed in
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md), and the clean-room
licensing decision is recorded in [`docs/LICENSING.md`](docs/LICENSING.md).

## Links

- Repository: <https://github.com/Aetherdz/zylra>
- Releases: <https://github.com/Aetherdz/zylra/releases>
