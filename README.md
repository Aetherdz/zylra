<p align="center">
  <img src="docs/readme/zylra-mark.svg" width="96" alt="Zylra">
</p>

<h1 align="center">Zylra</h1>

<p align="center">
  <b>Every download, engineered.</b><br>
  The fast, local-first download studio for Linux, Windows and macOS.
</p>

<p align="center">
  <a href="https://github.com/Aetherdz/zylra/releases/latest"><img src="https://img.shields.io/github/v/release/Aetherdz/zylra?style=flat-square&label=release&color=3B82F6" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-10B981?style=flat-square" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS-0EA5E9?style=flat-square" alt="Linux, Windows and macOS">
  <a href="https://github.com/Aetherdz/zylra/actions/workflows/ci.yml"><img src="https://github.com/Aetherdz/zylra/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
</p>

<p align="center">
  <a href="https://github.com/Aetherdz/zylra/releases/latest"><b>Download</b></a> ·
  <a href="https://zylra.aether-dz.cv/"><b>Website</b></a> ·
  <a href="https://zylra.aether-dz.cv/#app"><b>Try the live demo</b></a> ·
  <a href="#browser-extension">Browser extension</a> ·
  <a href="#build-from-source">Build from source</a> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="README.ru.md">Русский</a>
</p>

<img src="docs/screenshots/zylra-downloads-dark.png" alt="Zylra downloads view" width="860" />

---

Zylra splits direct files across up to **16 parallel HTTP range connections**, routes media
pages to a native **yt-dlp** pipeline, and keeps the queue, history and settings in one local
SQLite file. Click a link in your browser and Zylra takes over; pick a format on a video page
and it downloads the quality you want or just the audio.

Free, open source, no ads, no accounts, no telemetry.

## Why Zylra

| | |
|---|---|
| **Up to 16 connections** | A direct file is probed, split into parts and fetched over 1–16 range connections. When a worker finishes early it takes half of the largest remaining part, so the slow tail gets split down instead of holding up the queue. |
| **Never start over** | Each part keeps its place in a sparse `.part.seg` file. Progress is checkpointed only after data is synced to disk, and resume checks size, ETag and Last-Modified with `If-Range`. If a server sends no validator, Zylra compares the last 64 KiB before continuing and tells you it could not verify the file. |
| **Server-aware** | A direct download starts at four connections and ramps up while accepted. When a server refuses extra connections (429/503, or 403 while other parts still progress), the engine puts the part back, lowers its worker count, honours `Retry-After` and remembers the host's limit. It later probes one extra connection after 20 seconds, backing off up to five minutes if refused. |
| **Lives in your browser** | A Manifest V3 extension for Chrome, Edge, Brave, Chromium and Vivaldi. It probes the page, sends the job to `zylra-host` over native messaging; the extension never downloads anything itself. Firefox loads as a temporary add-on. |
| **Video and music** | Native `yt-dlp` integration: 4K–360p presets, MP3/M4A/Opus/FLAC/WAV audio, playlists, subtitles, SponsorBlock, trimming, proxy and speed limits. |
| **Organised** | Queue, searchable history, built-in player, ZIP/7z/tar.gz packing with optional passwords and split archives, scheduled and rate-limited downloads. |
| **Your language** | English, Arabic (right to left), Russian, Simplified Chinese, French and Hindi. Five accent palettes, light and dark themes, keyboard shortcuts and deep links. |
| **Local-first** | No account, telemetry or cloud round-trip. The queue, history and settings stay in a local SQLite file, and the UI runs in the system webview — no Electron runtime. |

## Download

Grab the package for your system from the **[latest release](https://github.com/Aetherdz/zylra/releases/latest)**:

| System | File |
|---|---|
| **Windows** 10 / 11 | NSIS installer (`.exe`) |
| **macOS** | `.dmg` (drag Zylra to Applications) |
| **Ubuntu / Debian / Mint** | `Zylra_<version>_amd64.deb` |
| **Any Linux** | `Zylra_<version>_amd64.AppImage` |

Every release also publishes signed updater metadata (`latest.json`) and `SHA256SUMS`.

## Browser extension

Open Zylra → **Extension** → **Add to browser**. By default no browser policy is written:
the app registers the local bridge for the chosen Chromium browser (Chrome by default,
Brave when Chrome is absent), stages the bundled extension under the app data folder
(`extension-unpacked`) and opens that browser's extensions page for a one-time **Load
unpacked** in Developer mode. Tick **Force-install policy (advanced)** first if you want
the app to write a system policy (asks for administrator approval once); **Remove policy**
removes it again. The default path needs no administrator rights.

Manual install, Firefox, managed-fleet scripts, store submission and uninstall:
[`extension/README.md`](extension/README.md), [`policy/README.md`](policy/README.md),
[`docs/extension/store-submission.md`](docs/extension/store-submission.md) and
[`docs/extension/uninstall.md`](docs/extension/uninstall.md).

Browser capture is opt-in: enabling it asks for the optional downloads, cookies and host
permissions, passes the browser's Referer, User-Agent and cookies to the engine (in memory only)
so signed-in or referer-checked links work, and leaves the browser download untouched unless
the app confirms it accepted the job.

## Screenshots

| Downloads — dark | Downloads — Arabic, RTL |
| :---: | :---: |
| [<img src="docs/screenshots/zylra-downloads-dark.png" alt="Downloads, dark theme">](docs/screenshots/zylra-downloads-dark.png) | [<img src="docs/screenshots/zylra-downloads-rtl.png" alt="Downloads, Arabic RTL">](docs/screenshots/zylra-downloads-rtl.png) |
| **History** | **Settings** |
| [<img src="docs/screenshots/zylra-history.png" alt="Download history">](docs/screenshots/zylra-history.png) | [<img src="docs/screenshots/zylra-settings.png" alt="Settings">](docs/screenshots/zylra-settings.png) |

<p align="center">
  <a href="docs/screenshots/preview-popup-dark.webp"><img src="docs/screenshots/preview-popup-dark.webp" alt="Extension popup" width="320"></a><br>
  <sub>Extension popup: probe the page, choose a preset and send the job to the app.</sub>
</p>

## How it works

- **Dynamic segmentation.** A bounded range probe checks length, ranges and validators. Every
  worker streams one segment, and an idle worker steals the tail of the largest segment so all
  connections stay busy until the last byte.
- **Server-aware.** A server that answers 429/503 (or 403 while other parts progress) settles
  the worker count for that host, and the job resumes from the parts already on disk instead of
  failing. Later jobs start low, ramp while accepted and probe one extra connection after a
  longer delay.
- **Straight to disk.** Data is written at its final offset inside one sparse scratch file, so
  there is no slow merging pass at the end; the finished file is published with an atomic link
  and an existing destination is never overwritten.
- **Crash-safe.** Offsets are committed only after the bytes are flushed and synced, checked
  every two seconds. Resume validates `Content-Range` and the file validator, restarts from zero
  when the remote file changed, and compares the tail when no validator was sent.
- **Batched progress.** Engines feed one shared progress hub; a single 500 ms timer emits one
  `progress-batch` of changed items and parks completely when nothing is downloading. Progress
  is flushed to SQLite every two seconds in one transaction, and the queue reloads only on
  structural changes. Acceptance: [`docs/perf/phase1-progress.md`](docs/perf/phase1-progress.md).
- **Rust + Tauri.** A Rust engine (tokio, rustls), a React 19 interface in a Tauri 2 shell with
  the system webview. Memory measurements and methodology: [`docs/perf/memory-baseline.md`](docs/perf/memory-baseline.md).

```text
src-tauri/src/idm_engine.rs   segmented HTTP engine: probe, workers, retry, resume, validators
src-tauri/src/ytdlp.rs        yt-dlp pipeline: presets, formats, progress, tool updates
src-tauri/src/downloader.rs   queue orchestration, concurrency limits, cancellation
src-tauri/src/player.rs       token-gated loopback range server and remux hand-off
src-tauri/src/archive.rs      streaming ZIP, 7z and tar.gz packaging
src-tauri/src/db.rs           SQLite schema, migrations, queue and history
src-tauri/src/ext_bridge.rs   local IPC for the extension; native-host bridge in native-host/
src/                          React 19 UI (downloads, history, settings, player)
extension/                    MV3 browser extension (WXT + TypeScript)
native-host/                  zylra-host native messaging bridge
website/                      zylra.aether-dz.cv site and live demo
```

## Build from source

```bash
git clone https://github.com/Aetherdz/zylra.git
cd zylra
npm install
npm run build            # type-check + production frontend
npm run tauri build      # bundle for the host OS
```

Prerequisites: Rust stable (MSRV 1.77), Node.js 20.19+ or 22.12+ and npm (CI uses Node 22),
and Tauri 2 system libraries. On Ubuntu 22.04+:

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libsoup-3.0-dev build-essential patchelf
```

Use `npm run tauri dev` for hot reload. Releases build `.deb`/`.AppImage` on Linux, NSIS on
Windows and `.dmg`/`.app` on macOS from the same source in `.github/workflows/release.yml`.
The website and embedded interface demo build with `cd website && npm ci && cd ..`, then
`npm run build:site`.

<details>
<summary><b>Updater signing key</b></summary>

Builds need the private key matching the public key in `src-tauri/tauri.conf.json`:

```bash
export TAURI_SIGNING_PRIVATE_KEY="$PWD/.updater-key"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""
npm run tauri build
```

Store the private key in the `TAURI_SIGNING_PRIVATE_KEY` repository secret for GitHub Actions.
`.updater-key*` is ignored by git.
</details>

## Security model

- `yt-dlp`, `ffmpeg` and `deno` are external tools managed by the app, never bundled as source.
- Processes are spawned with an argument array and no shell string; URLs go after `--`.
- Non-HTTP(S) URLs are rejected; deep links and every user input are validated in Rust.
- The extension never makes HTTP requests. It reaches the app through a per-user socket or named
  pipe with a `0600` token. It asks for no cookies, tab access or `<all_urls>` permission unless
  you explicitly enable browser capture; those permissions are optional and requested only at
  that moment. Capture cookies stay in app memory for the job, are stripped on cross-origin
  redirects, and are never written to the database or logs.
- Archive passwords are used only for the current add request and are never stored in the queue.
  Existing files are never overwritten; split archives are verified before publication.
- The Tauri capability grants only the window, dialog, opener, notification, process and updater
  plugins the interface uses — no shell or filesystem plugin access.

## FAQ

<details><summary><b>Is it really free?</b></summary>

Yes. MIT-licensed, no ads, no trial, no account, no telemetry. The extension talks only to the
app on your own computer.
</details>

<details><summary><b>Windows or macOS says the installer is unsafe.</b></summary>

The installers are not signed with a paid OS certificate. Every release is built by GitHub
Actions from this repository and ships `SHA256SUMS` to verify the file. macOS may need
*System Settings → Privacy & Security → Open Anyway* on first launch.
</details>

<details><summary><b>Which sites can it download video from?</b></summary>

Every site supported by [yt-dlp](https://github.com/yt-dlp/yt-dlp), which Zylra installs and
keeps up to date together with `ffmpeg`. Please download only content you have the right to
download.
</details>

<details><summary><b>Do I need the browser extension?</b></summary>

No. Paste a link into Zylra and it downloads. The extension saves the copy and paste and lets
you choose from what a page offers.
</details>

<details><summary><b>How do I install the extension without a store?</b></summary>

Open Zylra → **Extension** → **Add to browser**, or unzip the release build and load the folder
from your browser's extensions page. Chromium browsers take the Chromium build; Firefox release
builds only install signed add-ons, so use AMO or keep it as a temporary add-on until Firefox
closes. Opera always loads the ZIP manually. Uninstalling the app leaves the extension and any
opt-in force policy in place; press **Remove policy** first (see
[`docs/extension/uninstall.md`](docs/extension/uninstall.md)).
</details>

<details><summary><b>Which systems are supported?</b></summary>

Linux as `.deb` and `.AppImage`, Windows as an NSIS installer, and macOS as a `.dmg`. All three
are built from the same source in this repository. CI runs formatting, clippy, Rust tests,
frontend typecheck and build, contrast, i18n fallback and extension release checks on every
push and pull request.
</details>

<details><summary><b>Why does Zylra use so much less RAM than an Electron app?</b></summary>

It uses the system webview (WebKitGTK on Linux, WebView2 on Windows, WKWebView on macOS)
instead of bundling a browser runtime, and Zylra 0.6.3 disables WebKitGTK's DMA-BUF renderer by
default on Linux. Set `ZYLRA_ENABLE_DMABUF_RENDERER=1` if you need hardware-accelerated
compositing.
</details>

## Contributing

Bug reports, ideas and pull requests are welcome. Open an issue with steps to reproduce, the
platform and Zylra version; keep user-visible strings in all six UI languages.

## License

[MIT](LICENSE). Direct dependency licenses are in [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md);
the clean-room decision is recorded in [`docs/LICENSING.md`](docs/LICENSING.md).

Zylra is an independent project, not affiliated with or derived from Internet Download Manager
or any other download manager; all names are trademarks of their respective owners.

<div align="center">
  <br>
  <a href="https://zylra.aether-dz.cv/"><img src="docs/readme/zylra-lockup.svg" alt="Zylra" width="220"></a>
  <br><br>
  <sub><a href="https://zylra.aether-dz.cv/">zylra.aether-dz.cv</a> · MIT · Built with Tauri 2, Rust and React 19</sub>
</div>
