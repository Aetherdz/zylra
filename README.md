<div align="center">
  <img src="docs/readme/zylra-banner.svg" alt="Zylra — every download, engineered" width="100%" />
</div>

<div align="center">
  <a href="https://github.com/Aetherdz/zylra/releases/latest"><img src="https://img.shields.io/github/v/release/Aetherdz/zylra?style=flat-square&label=release&color=3B82F6" alt="Latest release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-10B981?style=flat-square" alt="MIT license" /></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS-0EA5E9?style=flat-square" alt="Linux, Windows and macOS" />
  <img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2" />
  <img src="https://img.shields.io/badge/Rust-1.77%2B-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.77+" />
  <img src="https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=06121F" alt="React 19" />
  <a href="https://github.com/Aetherdz/zylra/actions/workflows/ci.yml"><img src="https://github.com/Aetherdz/zylra/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI" /></a>
</div>

<p align="center">
  <strong>A fast, local-first download studio for the desktop.</strong><br />
  Multi-connection Rust engine for direct files. Native <code>yt-dlp</code> for media. One quiet queue.
</p>

<p align="center">
  <strong>English</strong> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.ru.md">Русский</a>
</p>

<p align="center">
  <a href="#why">Why Zylra</a> · <a href="#whats-new">0.6.3</a> · <a href="#compare">Compare</a> ·
  <a href="#screenshots">Screenshots</a> · <a href="#install">Install</a> ·
  <a href="#build-from-source">Build</a> · <a href="#security-model">Security</a>
</p>

<img src="docs/screenshots/zylra-downloads-dark.png" alt="Zylra downloads view" width="100%" />

---

<a id="why"></a>
## Why Zylra

Zylra reads the link instead of asking a question. A native Rust engine splits
direct files across HTTP range connections; media pages go to `yt-dlp` through
a safe argument array. Both feed structured progress into one SQLite-backed
queue, history and settings file. An interrupted download resumes from its
per-chunk `.part` files or `yt-dlp -c`, not from zero; if a server rejects a
stale resume range (HTTP 416), Zylra discards the rejected partial data and
retries once from zero.

No Electron shell, no Python sidecar, no account, telemetry or cloud round-trip.
The app and extension UI ship in English, Arabic (RTL), Russian, Simplified Chinese,
French and Hindi; these docs in English, Chinese and Russian.

<a id="whats-new"></a>
## What's new in 0.6.3

- **Lower memory use on Linux.** Zylra now disables WebKitGTK's DMA-BUF renderer by default and falls back to software rendering. In local testing on Ubuntu 24.04 with WebKitGTK 2.52.6, the combined resident memory of Zylra and its WebKit processes fell from about 685 MiB to about 451 MiB (roughly a third); the interface and local video playback still worked. If you need hardware-accelerated compositing or video, launch Zylra with `ZYLRA_ENABLE_DMABUF_RENDERER=1`; explicit WebKitGTK renderer variables (such as `WEBKIT_DISABLE_DMABUF_RENDERER` or `WEBKIT_DMABUF_RENDERER_FORCE_SHM`) are also respected.

## What's new in 0.6.2

- **Re-adding the extension no longer disables the installed copy.** Chromium keeps an installed extension in a `<version>_0` folder such as `1.0.5_0`. The `_0` suffix was read as an older version, so every **Add to browser** deleted the working folder and asked for approval again: with the browser open it only opened the extensions page, and after a restart the extension was disabled. Zylra now strips that suffix when comparing versions, keeps the live `1.0.5_0` folder, and on Linux skips rewriting the policy when the current copy and a matching policy file are already in place: no `pkexec` prompt and, with the browser open, no extra window.
- **Extension controls line up.** The browser picker, **Add to browser** and **Refresh** share one 30 px height, and **Refresh** stays beside **Add to browser** instead of dropping alone onto a second line.

## What's new in 0.6.1

- **Fixes the Windows “Not written” extension install.** Zylra 0.6.0 tried to write the browser policy under `HKCU\Software\Policies`, which Windows reserves for Administrators and SYSTEM, so the write was denied. 0.6.1 asks for Administrator approval once through UAC, imports the policy into `HKLM\Software\Policies\<browser>\ExtensionSettings` (pinned extension id, signed update URL and `toolbar_pin: force_pinned`) and reads all three values back before reporting it as written. Cancelling the prompt now says the approval was cancelled instead of showing the generic registry error. The extension stays at 1.0.5 — only the desktop app changed.
- **One-time Load unpacked on unmanaged PCs.** Chrome, Edge and Brave ignore a self-hosted force-install policy unless the PC is Active Directory or Azure AD joined, MDM-managed or enrolled in Chrome Enterprise Core. When the extension does not appear after the wait, 0.6.1 unpacks its bundled Chromium build to `%APPDATA%\app.zylra.desktop\extension-unpacked`, opens the browser's extensions page and shows the folder with **Copy path** and **Show in folder** for a one-time **Load unpacked**.
- **Windows install script moved to HKLM.** `install-windows.ps1` now writes the machine policy (`HKLM\SOFTWARE\Policies\...`, including Vivaldi and Chromium) and refuses to run outside an elevated PowerShell.
- **Sidebar and theme controls fit the window.** On short windows the sidebar now tightens its spacing instead of growing a side scrollbar, so the footer controls stay visible down to the 600px minimum window height. The light and dark theme buttons now split the footer row evenly instead of sitting as two small squares.

## What's new in 0.6.0

- **Recovers from rejected ranges.** When a stale partial file makes a server answer HTTP 416, Zylra deletes the rejected partial data and retries the transfer once from zero instead of repeating the same invalid range. A second rejection stops with the tagged `download.range_rejected` error so the queue explains what happened.
- **Restart from zero.** Failed, canceled and paused downloads now have a **Restart from zero** action in their menu. After confirmation it stops any worker, removes leftover `.part`, `.part.seg` and segment files, clears the saved segments and queues a fresh transfer.
- **Six interface languages.** The app and browser extension UI now ship in English, Arabic (RTL), Russian, Simplified Chinese, French and Hindi. A fresh install starts in English and remembers the language you choose; the extension also keeps **Follow browser** and detects the browser locale for all six languages. These READMEs remain in English, Chinese and Russian.
- **A richer built-in player.** Finished audio and video stream through the authenticated loopback range server with buffered seeking, cover art or poster, fullscreen, resume-position memory and expanded shortcuts (play/pause, ±5/±10 s seek, volume, speed and 0–9 jumps). MKV, AVI, FLV, WMV and TS files are remuxed with `ffmpeg` into a cache capped at 512 MB—H.264 video and AAC audio are copied, other codecs are transcoded to MP4—with a live progress overlay and cancel. Sidecar `.srt`/`.vtt` subtitles render as selectable tracks, and Settings can clear the playback cache.
- **Readable text on every system.** The UI bundles self-hosted Noto Sans SC, Devanagari and Cyrillic fallback fonts so Chinese, Hindi and Russian labels no longer depend on OS fonts, the amber palette's progress bars now use its teal accent for contrast, and Theme offers Light and Dark without a separate System option (stored legacy `system` values resolve once to Light or Dark).

<a id="compare"></a>
## How it compares

Zylra is not a replacement for every downloader. It is a desktop queue for direct
files and media pages, without a browser session or a folder of one-off scripts.
Browser and CLI behavior varies by vendor, version and configuration; the table
describes common defaults.

### Zylra, a browser downloader, and plain yt-dlp

| | **Zylra** | **Typical browser downloader** | **Plain `yt-dlp` CLI** |
| --- | --- | --- | --- |
| Interface | Desktop app with queue, history, player and settings | Panel or shelf inside the browser | Terminal |
| Direct files | Segmented engine, 1–16 range connections, per-chunk resume | Usually one connection; resume depends on the browser and server | Not a general-purpose file downloader |
| Media pages | Routes to `yt-dlp` with presets, playlists, subtitles and SponsorBlock | Saves the link or a single stream; format control varies | Native, extensive format and extractor control |
| Queue across restarts | SQLite-backed; interrupted items recover on launch | Usually session-scoped | Manual scripts or external tooling |
| Browser hand-off | MV3 extension over local native messaging | Built into the browser | Copy the URL into a command |
| Privacy | No account, telemetry or cloud round-trip; files stay local | Depends on the browser vendor's sync and telemetry settings | Local; network behavior depends on flags and site |
| Platforms | Linux, Windows, macOS | Wherever the browser runs | Python or a standalone binary, plus `ffmpeg`, on any supported OS |
| Automation | GUI presets, extension, deep links | Limited to browser behavior | Fully scriptable |
| License | MIT | Varies by vendor | Unlicense |

### Platform and package support

| Platform | Packages | In-app browser setup | Notes |
| --- | --- | --- | --- |
| Linux | `.deb`, `.AppImage` | Yes, one selected Chromium browser | The policy write may ask for authorization once through `pkexec`. |
| Windows | NSIS `.exe` | Yes, one selected Chromium browser | Policy written under `HKLM` with one UAC prompt; unmanaged PCs get the staged folder for `Load unpacked`. |
| macOS | `.dmg`, `.app` | Yes, one selected Chromium browser | Chrome and Edge read the configuration profile after approval. |
| Chrome, Edge, Brave, Chromium, Vivaldi | MV3 extension | Yes, policy for the one selected browser | Chrome is the default; Brave is the fallback when Chrome is absent. |
| Opera | MV3 extension | Manual ZIP | Opera is not part of the in-app policy flow. |
| Firefox | MV3 extension | Manual temporary add-on | A permanent install needs a Mozilla-signed XPI. |

### Engine routing

| Input | Engine | What happens |
| --- | --- | --- |
| Direct HTTP(S) file | Segmented Rust engine | A bounded range probe plans chunks; 1–16 connections download them with per-chunk `.part` files, ETag validation and optional SHA-256. |
| Media page or supported host | Native `yt-dlp` | Formats are inspected, video and audio are downloaded and merged; playlists, subtitles, SponsorBlock, trim, proxy and rate limits are available. |
| Explicit override | Selected engine | **Auto route** can be replaced per batch with **Multi-connection** or **yt-dlp**. |

<a id="screenshots"></a>
## Screenshots

Views of the app UI and extension popup. The website embeds the real React UI
in demo mode at [zylra.aether-dz.cv](https://zylra.aether-dz.cv/#app).

| Downloads — dark, English | Downloads — light, Arabic RTL |
| :---: | :---: |
| [<img src="docs/screenshots/zylra-downloads-dark.png" alt="Downloads, dark theme" />](docs/screenshots/zylra-downloads-dark.png)<br/><sub>Two engines, one queue: segmented HTTP and yt-dlp with per-segment progress.</sub> | [<img src="docs/screenshots/zylra-downloads-rtl.png" alt="Downloads, Arabic RTL" />](docs/screenshots/zylra-downloads-rtl.png)<br/><sub>The same queue in Arabic, with a full right-to-left layout.</sub> |

| History | Settings |
| :---: | :---: |
| [<img src="docs/screenshots/zylra-history.png" alt="Download history" />](docs/screenshots/zylra-history.png)<br/><sub>Finished downloads stay one click away from playing, opening or revealing the file.</sub> | [<img src="docs/screenshots/zylra-settings.png" alt="Settings" />](docs/screenshots/zylra-settings.png)<br/><sub>Folders, theme, connections, network limits, tools and updates.</sub> |

<p align="center">
  <a href="docs/screenshots/preview-popup-dark.webp"><img src="docs/screenshots/preview-popup-dark.webp" alt="Extension popup" width="360" /></a><br/>
  <sub>Extension popup: probe the page, choose a preset and send the job to the app.</sub>
</p>

<a id="features"></a>
## Features

| Area | What you get |
| --- | --- |
| **Download engine** | HTTP range probing, 1–16 connections, dynamic chunk distribution, resumable `.part` files, ETag validation, optional SHA-256, Turtle Mode and a configurable speed cap. |
| **Media pipeline** | `yt-dlp` integration with format inspection, 4K–360p presets, MP3/M4A/Opus/FLAC/WAV audio, playlists, subtitles, SponsorBlock, trimming, proxy and rate limits. |
| **Queue and history** | Persistent SQLite queue with 1–6 parallel downloads, cancellation, retry, duplicate detection and searchable history. |
| **Browser extension** | Manifest V3 popup, context menu, keyboard shortcut and onboarding. It never downloads anything itself: it probes the page, sends a job to `zylra-host` over native messaging, and the app downloads over local IPC. |
| **Built-in player** | Finished audio and video play inside Zylra through an authenticated loopback HTTP 206 range server with buffered seeking, poster or cover art, fullscreen, resume positions and keyboard shortcuts. MKV/AVI/FLV/WMV/TS files remux via `ffmpeg` into a 512 MB cache with progress and cancel; sidecar SRT/VTT subtitles become selectable tracks. |
| **Packaging** | Finished downloads can be packed into ZIP, 7z or tar.gz with streaming compression, optional password protection for ZIP and 7z, integrity checks and split archives. |
| **Tools and updates** | One button installs or updates `yt-dlp`, `ffmpeg` and `deno`; a signed updater checks GitHub Releases and verifies checksums. |
| **Interface** | React 19 desktop UI with five switchable palettes (Amber default), light and dark themes, six UI languages (English, Arabic RTL, Russian, Simplified Chinese, French and Hindi), keyboard shortcuts and deep links. |
| **Privacy and footprint** | No account, telemetry or cloud round-trip. The queue, history and settings stay in a local SQLite file; the app uses the system webview, not an Electron runtime. |

<a id="install"></a>
## Install

Grab the package for your platform from
**[GitHub Releases](https://github.com/Aetherdz/zylra/releases/latest)**.

| Platform | Package | Install |
| --- | --- | --- |
| Debian / Ubuntu | `.deb` | `sudo dpkg -i Zylra_<version>_amd64.deb` |
| Any Linux | `.AppImage` | `chmod +x Zylra_<version>_amd64.AppImage && ./Zylra_<version>_amd64.AppImage` |
| Windows | NSIS `.exe` | Run the installer |
| macOS | `.dmg` | Open the disk image and drag Zylra to Applications |

Releases also publish signed updater metadata (`latest.json`) and `SHA256SUMS`.
The site in [`website/`](website) runs at [zylra.aether-dz.cv](https://zylra.aether-dz.cv/);
a copy is deployed to GitHub Pages by `.github/workflows/pages.yml`.

### Browser extension

Open Zylra → **Extension** → **Add to browser**. App `0.6.3` · extension `1.0.5` · native host `1.0.4`.

- The app selects exactly one browser and opens only that one. Chrome is the default even when Brave or another Chromium browser is installed; Brave is used only when Chrome is absent. When more than one Chromium browser is available, the app shows an optional picker.
- **Install bridge** registers `zylra-host` for every browser it finds without administrator rights. **Add to browser** writes the `ExtensionSettings` policy that force-installs and pins the signed CRX, then opens that browser: one `pkexec` prompt on Linux, one UAC prompt on Windows (`HKLM\Software\Policies\...`, read back to verify), a configuration profile on macOS. No other browser is configured, launched or kept running.
- When the browser ignores the policy — Chrome, Edge and Brave only honor a self-hosted force-install on managed Windows PCs — Zylra stages its bundled Chromium build in the app data folder, opens the browser's extensions page and shows the folder for a one-time **Load unpacked**.
- Zylra can start hidden with the computer (Settings → **Start with the computer**), so the extension keeps working while the window stays closed.
- The extension never downloads anything itself. It probes the page or video, sends the job to `zylra-host` over native messaging, and the app downloads over a local socket or named pipe. The browser writes no download file.

<details>
<summary><strong>Manual install and managed deployments</strong></summary>

**Chromium (manual):** unzip the release, open `chrome://extensions`, enable Developer mode, choose **Load unpacked**, and select the folder. Press **Install bridge** on Zylra's Extension page.

**Firefox (manual):** open `about:debugging#/runtime/this-firefox`, choose **Load Temporary Add-on**, and select `manifest.json`. Firefox removes temporary add-ons on exit; permanent installs need a Mozilla-signed XPI.

**Managed fleets:** [`policy/README.md`](policy/README.md) documents templates and the published installers (`install-linux.sh`, `install-windows.ps1`, `install-macos.sh`), which write policy for every detected Chromium browser — separate from the in-app one-browser setup. Run `install-windows.ps1` from an elevated PowerShell; it writes the policy under `HKLM`.

</details>

<a id="build-from-source"></a>
## Build from source

```bash
git clone https://github.com/Aetherdz/zylra.git
cd zylra
npm install
npm run build            # type-check + production frontend
npm run tauri build      # bundle for the host OS
```

**Prerequisites:** Rust stable and Cargo (MSRV 1.77); Node.js 20.19+ or 22.12+ and
npm (CI uses Node 22); Tauri 2 system libraries. On Ubuntu 22.04+:

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libsoup-3.0-dev build-essential patchelf
```

Use `npm run tauri dev` for hot reload. `tauri.conf.json` runs `npm run build && node scripts/build-sidecar.mjs` before bundling, so the native messaging host ships next to the app in every installer. Release CI builds `.deb`/`.AppImage` on Linux, NSIS on Windows, and `.dmg`/`.app` on macOS.

The site and interface demo build with `cd website && npm ci && cd ..`, then `npm run build:site` (outputs to `docs/`).

<details>
<summary><strong>Updater signing key</strong></summary>

Builds need the private key matching the public key in `src-tauri/tauri.conf.json`:

```bash
export TAURI_SIGNING_PRIVATE_KEY="$PWD/.updater-key"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""
npm run tauri build
```

Store the full key in the `TAURI_SIGNING_PRIVATE_KEY` repository secret for GitHub Actions. `.updater-key*` is ignored by git.

</details>

<a id="architecture"></a>
## Architecture

| Path | Responsibility |
| --- | --- |
| `src-tauri/src/router.rs` | URL classification between the segmented engine and `yt-dlp`. |
| `src-tauri/src/idm_engine.rs` | Range probing, chunk planning, worker pool, resume, ETag, SHA-256. |
| `src-tauri/src/ytdlp.rs` | Process spawning, progress parsing, format inspection, tool updates. |
| `src-tauri/src/downloader.rs` | Queue orchestration, concurrency limits, cancellation. |
| `src-tauri/src/player.rs` | Token-gated loopback HTTP range server and remux hand-off. |
| `src-tauri/src/archive.rs` | Streaming ZIP, 7z and tar.gz packaging with verification. |
| `src-tauri/src/db.rs` | SQLite schema, versioned migrations, queue and history queries. |
| `src-tauri/src/validate.rs` | Every user input validated in Rust before use. |
| `src-tauri/src/ext_bridge.rs` | Local IPC for the extension: Unix socket / named pipe, token auth, queue events. |
| `src-tauri/src/ext_install.rs` | Registration of the native-messaging host for the selected browser. |
| `src-tauri/src/ext_policy.rs` | One-browser policy install for the signed CRX; Chrome default, Brave fallback. |
| `src-tauri/src/app_updater.rs` | Signed updater flow, GitHub Releases fallback, checksum checks. |
| `extension/` | MV3 extension (WXT + TypeScript), UI in English, Arabic, Russian, Simplified Chinese, French and Hindi. |
| `native-host/` | `zylra-host`, the native messaging bridge; headless installers. |
| `src/components/*` | React 19 views for downloads, history, settings and the player. |

```mermaid
flowchart LR
  A["URL batch<br/>paste · .txt · drop"] --> B{"URL router"}
  E["Browser extension<br/>popup · context menu"] --> H["zylra-host<br/>native messaging"]
  H -->|"local socket / named pipe"| I["App IPC and command layer"]
  B -->|"direct HTTP file"| C["Segmented Rust engine<br/>1–16 range connections"]
  B -->|"media page"| D["Native yt-dlp<br/>video + audio · subtitles"]
  C --> Q[("SQLite<br/>queue · history · settings")]
  D --> Q
  I --> Q
  Q --> F["React 19 interface<br/>live progress · history · player"]
```

The extension architecture, protocol and install paths are documented in [`extension/README.md`](extension/README.md).

<a id="security-model"></a>
## Security model

- `yt-dlp` is an external binary and is never bundled as source in this repo.
- Processes are spawned with `std::process::Command` and an argument array. No shell string is built, and every URL is placed after `--`.
- `file://` and non-HTTP(S) URLs are rejected. `zylra://add?url=…` and `zylra://download?url=…` deep links are validated before use.
- User inputs — preset, template, trim times, proxy, rate limit, SponsorBlock categories, ids and download folder — are validated in Rust.
- Archive passwords are used only for the current add request; queue metadata stores no password and cannot restore one after restart.
- The extension never talks HTTP. It reaches the app through a per-user socket or named pipe, authenticated by a `0600` token; it requests no cookies, no tab access and no `<all_urls>` permission.
- The in-app extension setup writes a managed policy for exactly one selected Chromium browser and opens only that browser. It does not configure other browser profiles.
- Archive paths are rendered as a single sanitized filename inside the chosen download folder; existing names are never overwritten. Split archives are verified by joining their temporary parts before publication, and originals are retained for split outputs.
- The Tauri capability grants window controls plus only the dialog, opener, notification, process and updater plugins the interface uses — no shell or filesystem plugin access. File writes are limited to the download folder (sanitized names) and Zylra's app-data directory.

<a id="verification"></a>
## Verification

CI runs on pushes and pull requests to `main`. Release builds run formatting,
lint, Rust tests, frontend and website builds before packaging signed bundles
on `v*` tags. The commands below are defined in the repository.

| Check | Command | Where |
| --- | --- | --- |
| Rust formatting | `cargo fmt --manifest-path src-tauri/Cargo.toml --check` | CI + local |
| Rust lint | `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | CI + local |
| Rust tests | `cargo test --manifest-path src-tauri/Cargo.toml` | CI + local |
| Windows app tests | `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Windows CI |
| Windows host tests | `cargo test --manifest-path native-host/Cargo.toml` | Windows CI |
| Frontend typecheck + build | `npm run typecheck && npm run build` | CI + local |
| Theme contrast | `npm run test:contrast` | CI + local |
| i18n fallback | `node scripts/test-i18n-fallback.mjs` | CI + local |
| Extension release consistency | `node scripts/check-extension-release.mjs` | CI + local |
| Extension build | `cd extension && npm ci && npm run build` | Local |
| Website + demo build | `npm run build:site` | CI + local |
| Signed bundles | `.github/workflows/release.yml` on `v*` tags | Release CI |

<a id="roadmap"></a>
## Roadmap

- [x] Segmented multi-connection engine with resume
- [x] Native `yt-dlp` pipeline with format inspection
- [x] Signed updater and managed tool installation
- [x] Built-in range-server media player
- [x] English, Arabic (RTL), Russian, Chinese, French and Hindi
- [ ] Automatic clipboard watcher
- [x] Browser extension with a native bridge
- [ ] Batch converter
- [x] Global keyboard accelerators

<a id="licensing"></a>
## Licensing and credits

Zylra is released under the **MIT License** — see [`LICENSE`](LICENSE). It is a
clean-room implementation; no GPL-3.0 or reference-project source was copied.
Direct dependency licenses are in [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md);
the clean-room decision is recorded in [`docs/LICENSING.md`](docs/LICENSING.md).

Built with [Tauri 2](https://tauri.app/), [Rust](https://www.rust-lang.org/) and
[React 19](https://react.dev/); the MV3 extension uses WXT and TypeScript.
Media extraction uses [yt-dlp](https://github.com/yt-dlp/yt-dlp); `ffmpeg` and
Deno are external tools managed by the app. None are bundled as source here.

<div align="center">
  <br />
  <a href="https://github.com/Aetherdz/zylra"><img src="docs/readme/zylra-lockup.svg" alt="Zylra" width="260" /></a>
  <br /><br />
  <sub><a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.ru.md">Русский</a></sub><br />
  <sub>Built with Tauri 2, Rust and React 19 · MIT</sub>
</div>
