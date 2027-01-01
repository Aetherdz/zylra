<div align="center">
  <img src="docs/readme/zylra-banner.svg" alt="Zylra — every download, engineered" width="100%" />
</div>

<div align="center">
  <a href="https://github.com/Aetherdz/zylra/releases/latest"><img src="https://img.shields.io/github/v/release/Aetherdz/zylra?style=flat-square&label=release&color=F28B72" alt="Latest release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-10B981?style=flat-square" alt="MIT license" /></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS-0EA5E9?style=flat-square" alt="Linux, Windows and macOS" />
  <img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2" />
  <img src="https://img.shields.io/badge/Rust-1.77%2B-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.77+" />
  <img src="https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=06121F" alt="React 19" />
  <a href="https://github.com/Aetherdz/zylra/actions/workflows/ci.yml"><img src="https://github.com/Aetherdz/zylra/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI" /></a>
</div>

<p align="center">
  <strong>Every download, engineered.</strong><br />
  A local-first download studio: direct files over up to 32 Rust connections, media pages through
  native <code>yt-dlp</code>, one SQLite queue on your own disk.
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.ru.md">Русский</a>
</p>

<p align="center">
  <a href="https://github.com/Aetherdz/zylra/releases/latest"><b>Download</b></a> ·
  <a href="https://zylra.aether-dz.cv/"><b>Website</b></a> ·
  <a href="https://zylra.aether-dz.cv/#app"><b>Live demo</b></a> ·
  <a href="#compare">Compare</a> ·
  <a href="#cli">CLI</a> ·
  <a href="#build-from-source">Build from source</a>
</p>

<p align="center">
  <sub><b>32</b> parallel connections · <b>2</b> engines, one queue · <b>6</b> UI languages · <b>0</b> accounts or telemetry · <b>MIT</b></sub>
</p>

<img src="docs/readme/demo.gif" alt="A browser download handed to Zylra, which downloads it with automatic connections up to 32" width="100%" />

<p align="center">
  <sub>A browser hand-off lands in Zylra's queue; the segmented engine ramps to 32 connections while it downloads.</sub>
</p>

**The short version.** Zylra puts direct files and media pages in one local queue. Direct
links go through a segmented Rust engine with resumable parts; media pages go through native
`yt-dlp`. Tauri 2 + React 19 on the system webview, SQLite history, a built-in player, archive
tools, six UI languages, MIT. No account and no telemetry. A separate `zylra-cli` (`zy`)
drives the same queue from a terminal.

<details>
<summary><b>Contents</b></summary>

- [What's new in 1.0.1](#whats-new)
- [What it does](#features)
- [Inside the app](#screenshots)
- [Install](#install)
- [Command-line client](#cli)
- [Browser extension](#browser-extension)
- [How it fits together](#architecture)
- [Benchmarks](#benchmarks)
- [Zylra compared](#compare)
- [Security model](#security)
- [Build from source](#build-from-source)
- [FAQ](#faq)
- [Roadmap](#roadmap)
- [Contributing](#contributing)
- [License](#license)

</details>

<a id="whats-new"></a>
## What's new in 1.0.1

**1.0.1 is the first patch on the 1.0 line**:

- **One language button.** The sidebar had two controls that opened the same language menu
  (a globe icon and the language pill); the globe button is removed, leaving the labelled
  pill.
- **32-connection benchmarks.** The media-fragment sweep now measures 4, 8, 16 and 32
  parallel fragments on the same capped fixture: 1.54 s at 4.48 MiB/s with 32 fragments,
  4.08× the four-fragment rate. The real engine was also re-measured on a 1 GiB file:
  57.94 MB/s at 32 connections, 6.9× the 4-connection rate, output hash matching. The
  chart, evidence JSON and site numbers are updated.
- **Repository cleanup.** Removes the unrelated `PONYTAIL-DEBT.md` file added by a
  contributor pull request.

**1.0.0 was the first stable release**, wrapping the 0.9 line as one supported build for Linux,
Windows and macOS:

- **Automatic connections up to 32.** Direct files ramp from four to 32 parallel HTTP Range
  connections and back off per host; manual 1–32 stays available.
- **A terminal on the same queue.** `zylra-cli` (`zy`) adds URL mode, `--json` output and
  `zy ext` for one-command browser setup.
- **One-line installers.** `install.sh` and `install.ps1` for the app; matching scripts for the
  CLI; `.deb`, `.AppImage`, NSIS `.exe` and macOS Apple-silicon `.dmg` assets on
  [GitHub Releases](https://github.com/Aetherdz/zylra/releases/latest).
- **Adaptive playback.** The built-in HTML5 player streams H.264 up to 1080p from disk and
  prepares higher resolutions once.
- **Release and community groundwork.** Prepared winget, Homebrew and AUR manifests
  (unpublished; [`docs/packages.md`](docs/packages.md)), [`ROADMAP.md`](ROADMAP.md),
  [`CONTRIBUTING.md`](CONTRIBUTING.md), issue templates and the demo above. Full detail in
  [`CHANGELOG.md`](CHANGELOG.md).

<a id="features"></a>
## What it does

<table>
  <tr>
    <td width="50%" valign="top">
      <b>Segmented downloads</b><br />
      Automatic 1–32 HTTP Range connections: auto ramps to 32 and backs off per host. Bounded probe, <code>If-Range</code> resume and host-aware retries.
    </td>
    <td width="50%" valign="top">
      <b>Media pages</b><br />
      Native <code>yt-dlp</code> with 4K–360p presets, audio formats, playlists, subtitles, SponsorBlock, trimming, proxy and rate limits. Zylra installs it with <code>ffmpeg</code> and <code>deno</code> and keeps them updated.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <b>Queue and archives</b><br />
      Persistent SQLite queue, searchable history, clipboard watch (off by default), checksums, streaming ZIP/7z/tar.gz archives, scheduling and speed limits.
    </td>
    <td width="50%" valign="top">
      <b>Player</b><br />
      Built-in HTML5 player for downloaded audio and video, with subtitles, speed, volume, adaptive 1080p playback and an open-in-default-player fallback.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <b>Browser and terminal</b><br />
      MV3 extension for Chrome, Edge, Brave, Opera and Vivaldi (Firefox as a temporary add-on), plus <code>zylra-cli</code> (<code>zy</code>) on the same queue.
    </td>
    <td width="50%" valign="top">
      <b>Local by design</b><br />
      One local SQLite file, six UI languages including Arabic (RTL), dark and light themes, keyboard shortcuts. No account and no telemetry.
    </td>
  </tr>
</table>

<a id="screenshots"></a>
## Inside the app

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/screenshots/zylra-downloads-dark.png"><img src="docs/screenshots/zylra-downloads-dark.png" alt="Zylra Downloads view: the add-downloads composer above a queue with two active downloads and one queued file, next to a storage and progress rail" width="100%" /></a>
      <sub><b>Downloads</b> — one composer, one queue; storage, speed and progress in the side rail.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/screenshots/zylra-history.png"><img src="docs/screenshots/zylra-history.png" alt="Zylra History view: a searchable list of finished downloads with open, show in folder, copy link, file and delete actions" width="100%" /></a>
      <sub><b>History</b> — every finished file, searchable, with open, reveal and copy-link actions.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/screenshots/zylra-settings.png"><img src="docs/screenshots/zylra-settings.png" alt="Zylra Settings view: appearance, language, download folder and behaviour options in simple and advanced modes" width="100%" /></a>
      <sub><b>Settings</b> — theme, six languages, folders and background behaviour in simple and advanced modes.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/screenshots/zylra-downloads-rtl.png"><img src="docs/screenshots/zylra-downloads-rtl.png" alt="Zylra Downloads view in Arabic, mirrored right to left, with the same queue, storage rail and actions" width="100%" /></a>
      <sub><b>Arabic, right to left</b> — the same queue mirrored, one of six UI languages.</sub>
    </td>
  </tr>
</table>

<a id="install"></a>
## Install

One command installs the latest desktop app for the current user and adds a launcher
(Linux x86_64 AppImage, macOS Apple-silicon DMG, Windows x64):

```bash
# Linux / macOS
curl -fsSL https://zylra.aether-dz.cv/install.sh | bash
# Windows (PowerShell 5+)
irm https://zylra.aether-dz.cv/install.ps1 | iex
```

The script installs the latest release for the current user and adds a launcher; options are
in [`docs/install.md`](docs/install.md). Packages are also on
**[GitHub Releases](https://github.com/Aetherdz/zylra/releases/latest)**, with `SHA256SUMS`
and signed updater metadata (`latest.json`):

| Platform | Package | Install |
| --- | --- | --- |
| Debian / Ubuntu | `.deb` | `sudo dpkg -i Zylra_<version>_amd64.deb` |
| Any Linux | `.AppImage` | `chmod +x Zylra_<version>_<arch>.AppImage && ./Zylra_<version>_<arch>.AppImage` |
| Windows | NSIS `.exe` | Run `Zylra_<version>_x64-setup.exe` |
| macOS (Apple silicon) | `.dmg` | Open the image and drag Zylra to Applications |

macOS Intel and Linux ARM desktop builds are not part of the 1.0.1 release; the CLI does ship
for Linux aarch64 and macOS Intel as well. Winget, Homebrew and AUR manifests are prepared
under `packaging/` and not published yet — see [`docs/packages.md`](docs/packages.md).

<a id="cli"></a>
## Command-line client

`zylra-cli` (short name `zy`) controls the same queue from a terminal. It can be installed on
its own; the desktop app does not need to be installed first:

```bash
# Linux / macOS standalone CLI installer (~/.zylra/bin)
curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash
# Windows (PowerShell 5+)
irm https://zylra.aether-dz.cv/cli/install.ps1 | iex
```

The `.deb` and Windows installer also ship `zy`; on macOS and AppImage use the script above.
The script never overwrites a different `zy` and supports `--uninstall` / `-Uninstall`. URL
mode starts the desktop app hidden when it is not running:

```bash
zy https://example.com/file.zip      # add and follow progress
zy -b https://example.com/file.zip   # add without following
zy -f links.txt                      # one URL per line (# comments skipped)
zy --json https://example.com/file.zip
zy ext [--browser Brave]             # set up the browser extension
```

Classic commands (`add`, `list`, `status`, `pause`, `resume`, `retry`, `remove`, `version`)
keep their output, JSON and exit codes and still need the app running (`--launch` starts it).
Installer options, exit codes and the JSON contract are in [`docs/cli.md`](docs/cli.md).

<a id="browser-extension"></a>
## Browser extension

Run `zy ext [--browser NAME]` (or **Extension** → **Add to browser** in the app). No port,
token, pairing code or admin rights are needed: the app registers the native messaging host
for one Chromium browser, stages the bundled extension (1.0.6, host 1.0.5) and opens that
browser's extensions page for a one-time **Load unpacked** (enable **Developer mode**, click
**Load unpacked**, paste the path copied to your clipboard). The optional **Force-install
policy (advanced)** in the app writes a system policy instead. The extension never downloads
anything or makes HTTP requests.

Manual install, Firefox, managed fleets and uninstall: [`extension/README.md`](extension/README.md),
[`policy/README.md`](policy/README.md), [`docs/extension/uninstall.md`](docs/extension/uninstall.md).

<a id="architecture"></a>
## How it fits together

<img src="docs/readme/zylra-architecture.svg" alt="Zylra architecture: the browser extension reaches the app through zylra-host over native messaging and a per-user socket; zylra-cli uses an authenticated loopback bridge; the app validates each link and routes direct files to the segmented Rust engine and media pages to native yt-dlp, all recorded in one SQLite queue" width="100%" />

| Piece | Job |
| --- | --- |
| Browser extension (MV3) | Sends the page or link you pick. It never downloads and never makes HTTP requests. |
| `zylra-host` | Native-messaging bridge between browser and app; framed JSON over a per-user socket or named pipe, starts the app when needed, never parses URLs. |
| `zylra-cli` (`zy`) | Terminal client on the app's authenticated loopback bridge (`127.0.0.1`, bearer token); the app still owns the only queue and engine. |
| Command layer | Validates HTTP(S) input and maps extension intents to presets. |
| Segmented Rust engine | Probes, splits and fetches direct files over 1–32 Range connections with `If-Range` resume and host-aware retries. |
| Native `yt-dlp` pipeline | Resolves media pages, formats, playlists and subtitles; `ffmpeg` merges and remuxes, `deno` runs yt-dlp's JavaScript challenges. |
| SQLite + React 19 UI | One local database for queue, history and settings; the system-webview interface shows the queue, history and player. |

<a id="benchmarks"></a>
## Benchmarks

Every figure below is a published measurement on one Linux VM, linked to its source JSON and
method notes: memory on the **0.7.0** release build, media fragments re-measured on **1.0.1**.

### Media fragments

<img src="docs/readme/ytdlp-fragments.svg" alt="yt-dlp concurrent fragments on a capped link: 4 fragments 6.29 s at 1.10 MiB/s, 8 fragments 3.50 s at 1.98 MiB/s, 16 fragments 2.06 s at 3.36 MiB/s, 32 fragments 1.54 s at 4.48 MiB/s" width="860" />

`yt-dlp --concurrent-fragments` on a capped 40 s HLS fixture: 1.10 MiB/s at 4 fragments,
1.98 at 8, 3.36 at 16 and 4.48 at 32 (4.08× faster than 4). Measured on 1.0.1 with yt-dlp
2026.12.12, three repeats per value, 12/12 runs passed. Limits:
[`docs/perf/stage3-memory.md`](docs/perf/stage3-memory.md) §2.

<a id="memory"></a>
### Memory

<img src="docs/readme/memory-comparison.svg" alt="Median memory (PSS, MiB): Zylra 0.7.0 vs Prism 1.4.3 — 213.9 vs 273.2 idle, 47.7 vs 154.6 hidden in tray, 231.9 vs 305.8 with three active downloads" width="860" />

Median PSS on one Linux VM (Xvfb, software rendering, WebKitGTK 2.52.6): 213.9 MiB idle vs
Prism 1.4.3's 273.2 (−21.7%), 47.7 vs 154.6 hidden in tray (−69.2%), 231.9 vs 305.8 with
three downloads (−24.2%). Sources and caveats:
[`docs/perf/release-0.7.0-memory.json`](docs/perf/release-0.7.0-memory.json),
[`docs/perf/stage4-unwind.md`](docs/perf/stage4-unwind.md),
[`docs/perf/memory-baseline.md`](docs/perf/memory-baseline.md).

### Direct engine connections

`bench/engine-bench` compiles the real `idm_engine.rs` headlessly. A 1 GiB file through
`bench/server.py` with 2 MiB/s per connection and 80 ms added latency: 8.38 MB/s at 4
connections, 16.69 at 8, 32.73 at 16 and 57.94 at 32 (6.9× the 4-connection rate, 86% of the
67.11 MB/s aggregate cap), all four runs matching the source SHA-256. Method and rows:
[`docs/perf/engine-connections-1.0.1.json`](docs/perf/engine-connections-1.0.1.json).

<a id="compare"></a>
## Zylra compared

| | **Zylra** | **Typical browser downloader** | **Plain `yt-dlp` CLI** |
| --- | --- | --- | --- |
| Interface | Desktop app: queue, history, player | Browser panel or shelf | Terminal |
| Direct files | Segmented engine, auto 1–32 Range connections | Usually one connection | Not a general-purpose downloader |
| Media pages | `yt-dlp`: presets, playlists, subtitles | Saves the link or one stream | Broad format control |
| Across restarts | SQLite queue with resumable parts | Tied to the browser session | Manual scripts |
| Browser hand-off | MV3 extension over a local bridge | Built in | Copy the URL |
| Privacy | No account, telemetry or cloud sync | Depends on the browser | Local; depends on flags and site |
| License | MIT | Varies | Unlicense |

<a id="security"></a>
## Security model

- Only HTTP(S) URLs; all user input is validated in Rust. `yt-dlp`, `ffmpeg` and `deno` run
  with an argument array and no shell string.
- The extension makes no HTTP requests and reaches the app through a per-user socket or named
  pipe with a `0600` token. Archive passwords are never stored.
- The Tauri capability grants only the window, dialog, opener, notification, process and
  updater plugins the interface uses — no shell plugin and no raw filesystem access from the
  webview. Logs redact cookies, tokens and signed URLs.

Report vulnerabilities privately through [`SECURITY.md`](SECURITY.md).

<a id="build-from-source"></a>
## Build from source

```bash
git clone https://github.com/Aetherdz/zylra.git
cd zylra
npm install
npm run build                # type-check + production frontend
npm run tauri build          # bundle for the host OS
node scripts/build-cli.mjs   # optional: standalone zylra-cli binary
```

Needs Rust stable (MSRV 1.77), Node.js 20.19+ or 22.12+ and Tauri 2 system libraries. On
Ubuntu 22.04+:

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libsoup-3.0-dev build-essential patchelf
```

`npm run tauri dev` runs with hot reload. The website and demo build with
`cd website && npm ci && cd ..`, then `npm run build:site`. Release builds (`.deb`/`.AppImage`,
NSIS `.exe`, `.dmg`) live in `.github/workflows/release.yml`; updater and OS signing keys are
described in [`docs/release-signing.md`](docs/release-signing.md). The full check suite is in
[`CONTRIBUTING.md`](CONTRIBUTING.md).

<a id="faq"></a>
## FAQ

<details>
<summary><b>Is it really free? Do I need the extension?</b></summary>

Yes: MIT, no ads, trial, account or telemetry. The extension is optional — pasting a link
into Zylra works without it. Download only content you have the right to download.
</details>

<details>
<summary><b>Does it really resume if I close the app mid-download?</b></summary>

Yes. Each part of a file keeps its place on disk and the queue lives in a local SQLite file;
opening the app again continues from the last written byte, validated with `If-Range`.
</details>

<details>
<summary><b>Windows or macOS says the installer is unsafe.</b></summary>

Installers are signed only when the repository code-signing secrets are configured
([`docs/release-signing.md`](docs/release-signing.md)); otherwise they are unsigned and ship
`SHA256SUMS`. On unsigned macOS builds use *System Settings → Privacy & Security → Open Anyway*
on first launch.
</details>

<details>
<summary><b>Which sites can it download video from?</b></summary>

Every site supported by [yt-dlp](https://github.com/yt-dlp/yt-dlp), which Zylra installs and
keeps up to date together with `ffmpeg`.
</details>

<details>
<summary><b>Is there a winget, Homebrew or AUR package?</b></summary>

Not yet. The manifests are prepared under `packaging/` but not published; until then use
the one-line installers or the release assets. Status: [`docs/packages.md`](docs/packages.md).
</details>

<details>
<summary><b>Does Zylra upload anything?</b></summary>

Downloads go from the source server to your disk. There is no account, telemetry or cloud
sync; update checks go to GitHub Releases and can be turned off in Settings.
</details>

<a id="roadmap"></a>
## Roadmap

Zylra 1.0.1 is the current stable desktop release. The near-term work is tracked in
[`ROADMAP.md`](ROADMAP.md): prepared package channels, signed installers, playlist and batch
ergonomics, player improvements, accessibility, and translations. Issues tagged
[`good first issue`](https://github.com/Aetherdz/zylra/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22)
are scoped so a first pull request can land in one sitting; [`CONTRIBUTING.md`](CONTRIBUTING.md)
lists the build and verification commands.

<a id="contributing"></a>
## Contributing

Bug reports, ideas and pull requests are welcome; keep user-visible strings in all six UI
languages. CI runs Rust fmt, clippy and tests, frontend typecheck/build/tests, contrast, i18n
fallback and extension release checks on every push and pull request. See
[`CONTRIBUTING.md`](CONTRIBUTING.md) and the [roadmap](ROADMAP.md).

<a id="license"></a>
## License

[MIT](LICENSE). Direct dependency licenses are in
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md); the clean-room decision is recorded in
[`docs/LICENSING.md`](docs/LICENSING.md). Zylra is an independent project, not affiliated with
or derived from Internet Download Manager or any other download manager; all names are
trademarks of their respective owners.

<div align="center">
  <br />
  <a href="https://zylra.aether-dz.cv/"><img src="docs/readme/zylra-mark.svg" alt="Zylra" width="44" /></a>
  <br /><br />
  <sub><a href="https://zylra.aether-dz.cv/">zylra.aether-dz.cv</a> · MIT · Built with Tauri 2, Rust and React 19</sub>
</div>
