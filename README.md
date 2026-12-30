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
  <strong>Local-first download studio for direct files and media pages.</strong><br />
  Segmented Rust engine · native <code>yt-dlp</code> · one SQLite queue.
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

<img src="docs/readme/demo.gif" alt="A browser download handed to Zylra, which downloads it with automatic connections up to 32" width="100%" />

**The short version.** Zylra puts direct files and media pages in one local queue. Direct
links go through a segmented Rust engine with resumable parts; media pages go through native
`yt-dlp`. Tauri 2 + React 19 on the system webview, SQLite history, a built-in player, archive
tools, six UI languages, MIT. No account and no telemetry. A separate `zylra-cli` (`zy`)
drives the same queue from a terminal.

<a id="features"></a>
## What it does

| | |
| --- | --- |
| **Segmented downloads** | Automatic 1–32 HTTP Range connections (auto ramps to 32 and backs off per host), bounded probe, `If-Range` resume and host-aware retries. |
| **Media pages** | Native `yt-dlp` with 4K–360p presets, audio formats, playlists, subtitles, SponsorBlock, trimming, proxy and rate limits. |
| **Queue and archives** | Persistent SQLite queue, searchable history, clipboard watch (off by default), checksums, streaming ZIP/7z/tar.gz archives, scheduling and speed limits. |
| **Player** | Built-in HTML5 player for downloaded audio and video, with subtitles, speed, volume and an open-in-default-player fallback. |
| **Browser and terminal** | MV3 extension for Chrome, Edge, Brave, Chromium and Vivaldi (Firefox as a temporary add-on), plus `zylra-cli`. |
| **Local by design** | One local SQLite file, six UI languages including Arabic (RTL), dark and light themes, keyboard shortcuts. |

## Install

One command for the desktop app (Linux x86_64 AppImage, macOS Apple silicon DMG, Windows x64):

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
| macOS | `.dmg` | Open the image and drag Zylra to Applications |

Or use a package manager; every manifest is kept in [`packaging/`](packaging/) and
documented in [`docs/packages.md`](docs/packages.md):

| Platform | Manager | Install |
| --- | --- | --- |
| Windows | winget | `winget install --id Aetherdz.Zylra -e` |
| macOS | Homebrew | `brew install --cask aetherdz/tap/zylra` |
| Arch Linux | AUR | `yay -S zylra-bin` |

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

## Benchmarks

<img src="docs/readme/ytdlp-fragments.svg" alt="yt-dlp concurrent fragments on a capped link: 4 fragments 6.30 s at 1.10 MiB/s, 8 fragments 3.51 s at 1.97 MiB/s, 16 fragments 2.06 s at 3.36 MiB/s" width="860" />

`yt-dlp --concurrent-fragments` on a capped 40 s HLS fixture: 1.10 MiB/s at 4 fragments,
1.97 at 8 and 3.36 at 16 (3.06× faster). Limits:
[`docs/perf/stage3-memory.md`](docs/perf/stage3-memory.md) §2.

<a id="memory"></a>
<img src="docs/readme/memory-comparison.svg" alt="Median memory (PSS, MiB): Zylra 0.7.0 vs Prism 1.4.3 — 213.9 vs 273.2 idle, 47.7 vs 154.6 hidden in tray, 231.9 vs 305.8 with three active downloads" width="860" />

Median PSS on one Linux VM (Xvfb, software rendering, WebKitGTK 2.52.6): 213.9 MiB idle vs
Prism 1.4.3's 273.2 (−21.7%), 47.7 vs 154.6 hidden in tray (−69.2%), 231.9 vs 305.8 with
three downloads (−24.2%). Sources and caveats:
[`docs/perf/release-0.7.0-memory.json`](docs/perf/release-0.7.0-memory.json),
[`docs/perf/stage4-unwind.md`](docs/perf/stage4-unwind.md),
[`docs/perf/memory-baseline.md`](docs/perf/memory-baseline.md).

<a id="compare"></a>
## Zylra compared

| | **Zylra** | **Typical browser downloader** | **Plain `yt-dlp` CLI** |
| --- | --- | --- | --- |
| Interface | Desktop app: queue, history, player | Browser panel or shelf | Terminal |
| Direct files | Segmented engine, auto 1–32 Range connections | Usually one connection | Not a general-purpose downloader |
| Media pages | `yt-dlp`: presets, playlists, subtitles | Saves the link or one stream | Broad format control |
| Across restarts | SQLite queue with resumable parts | Tied to the browser session | Manual scripts |
| Browser hand-off | MV3 extension over a local bridge | Built in | Copy the URL |
| Privacy | No account, telemetry or cloud calls | Depends on the browser | Local; depends on flags and site |
| License | MIT | Varies | Unlicense |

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
described in [`docs/release-signing.md`](docs/release-signing.md).

## Security model

- Only HTTP(S) URLs; all user input is validated in Rust. `yt-dlp`, `ffmpeg` and `deno` run
  with an argument array and no shell string.
- The extension makes no HTTP requests and reaches the app through a per-user socket or named
  pipe with a `0600` token. Archive passwords are never stored.
- The Tauri capability grants only the window, dialog, opener, notification, process and
  updater plugins the interface uses — no shell or filesystem access. Logs redact cookies,
  tokens and signed URLs.

## FAQ

<details>
<summary><b>Is it really free? Do I need the extension?</b></summary>

Yes: MIT, no ads, trial, account or telemetry. The extension is optional — pasting a link
into Zylra works without it. Download only content you have the right to download.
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

## Roadmap

Zylra 1.0.0 is the stable desktop release. The near-term work is tracked in
[`ROADMAP.md`](ROADMAP.md): more package channels and signed installers, playlist and batch
ergonomics, player improvements, accessibility, and translations. Issues tagged
[`good first issue`](https://github.com/Aetherdz/zylra/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22)
are scoped so a first pull request can land in one sitting; [`CONTRIBUTING.md`](CONTRIBUTING.md)
lists the build and verification commands.

## Contributing

Bug reports, ideas and pull requests are welcome; keep user-visible strings in all six UI
languages. CI runs Rust fmt, clippy and tests, frontend typecheck/build/tests, contrast, i18n
fallback and extension release checks on every push and pull request. See
[`CONTRIBUTING.md`](CONTRIBUTING.md) and the [roadmap](ROADMAP.md).

## License

[MIT](LICENSE). Direct dependency licenses are in
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md); the clean-room decision is recorded in
[`docs/LICENSING.md`](docs/LICENSING.md). Zylra is an independent project, not affiliated with
or derived from Internet Download Manager or any other download manager; all names are
trademarks of their respective owners.

<div align="center">
  <br />
  <a href="https://zylra.aether-dz.cv/"><img src="docs/readme/zylra-lockup.svg" alt="Zylra" width="240" /></a>
  <br /><br />
  <sub><a href="https://zylra.aether-dz.cv/">zylra.aether-dz.cv</a> · MIT · Built with Tauri 2, Rust and React 19</sub>
</div>
