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

<img src="docs/screenshots/zylra-downloads-dark.png" alt="Zylra downloads view" width="100%" />

**The short version.** Zylra reads the link first: direct files go to a Rust engine that splits
them across 1–16 HTTP Range connections — it starts at four and adds one every 150 ms up to the
count you set — and media pages go to a native `yt-dlp` pipeline. Both report into one SQLite
queue, with searchable history, a built-in player and archive tools beside it. Tauri 2 + React 19
on the system webview: no Electron runtime, no account, no telemetry, MIT licensed. A separate
`zylra-cli` drives the same queue from a terminal:
`curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash` on Linux and macOS, or
`irm https://zylra.aether-dz.cv/cli/install.ps1 | iex` in Windows PowerShell ([details](#cli)).

## Why Zylra

| | |
| --- | --- |
| **1–16 Range connections** | A bounded probe splits a direct file into parts. A job starts at four connections and adds one every 150 ms up to the count you set — a 12-connection job reaches full speed in about 1.2 s — and a worker that finishes early takes half of the largest remaining part, so the slow tail gets split instead of holding up the queue. It backs off on 429/503, 403 and `Retry-After`. |
| **Resume that checks itself** | Parts keep their offsets in a sparse `.part.seg` file, committed only after data is synced. Resume validates size, ETag and Last-Modified with `If-Range`; without a validator Zylra compares the last 64 KiB and tells you it could not verify the file. |
| **Media pages, natively** | `yt-dlp` integration: 4K–360p presets, MP3/M4A/Opus/FLAC/WAV audio, playlists, subtitles, SponsorBlock, trimming, proxy and rate limits. |
| **Batch, clipboard, checksums** | `[start-end]` URL patterns expand up to 200 links. Optional clipboard watch (off by default) notices a new link and offers an explicit **Add** — never a silent download. Optional MD5, SHA-1 or SHA-256 verification marks completed items as verified. |
| **Queue, history, player, archives** | Persistent queue with per-host-aware retries, searchable history, a loopback-streamed player with remux cache for MKV/AVI/FLV/WMV/TS, and streaming ZIP/7z/tar.gz archives with optional passwords and splitting. Scheduling and rate limits are built in. |
| **Browser and terminal** | MV3 extension for Chrome, Edge, Brave, Chromium and Vivaldi (Firefox as a temporary add-on) sends links to the app; a separate `zylra-cli` controls the queue from a terminal. |
| **Local-first and yours** | Queue, history and settings live in one local SQLite file. Six UI languages including Arabic (RTL), a near-black teal dark default with a coral action signal and cyan progress, a light theme and keyboard shortcuts. |

<a id="compare"></a>
## Zylra compared

A desktop queue for direct files and media pages — not a replacement for every downloader, and
not a browser session or a folder of one-off scripts. Browser and CLI behaviour varies by vendor,
version and settings; the table describes typical defaults.

| | **Zylra** | **Typical browser downloader** | **Plain `yt-dlp` CLI** |
| --- | --- | --- | --- |
| Interface | Desktop app: queue, history, player, settings | Panel or shelf inside the browser | Terminal |
| Direct files | Segmented engine, 1–16 Range connections, part-level resume | Usually one connection; resume depends on browser and server | Not a general-purpose file downloader |
| Media pages | Hands to `yt-dlp`: presets, playlists, subtitles, SponsorBlock | Saves the link or one stream; format control varies | Broad native format and extractor control |
| Queue across restarts | SQLite-backed; saved parts resume after a restart | Typically tied to the browser session | Manual scripts or external tools |
| Hand-off from browser | MV3 extension over a local bridge | Built into the browser | Copy URL into a command |
| Privacy | No account, telemetry or cloud calls; files stay local | Depends on browser sync and vendor telemetry | Local; network depends on flags and site |
| Platforms | Linux, Windows, macOS | Anywhere the browser runs | Python or standalone binary plus `ffmpeg` |
| Automation | GUI presets, extension, `zylra-cli` | Limited to browser behavior | Fully scriptable |
| License | MIT | Varies | Unlicense |

## Speed, measured

<img src="docs/readme/ytdlp-fragments.svg" alt="yt-dlp concurrent fragments on a capped link: 4 fragments 6.30 s at 1.10 MiB/s, 8 fragments 3.51 s at 1.97 MiB/s, 16 fragments 2.06 s at 3.36 MiB/s" width="860" />

`yt-dlp` runs with `--concurrent-fragments` (default 16). On a local 40 s HLS fixture capped
at 300 KB/s per connection, median throughput rose from **1.10 MiB/s** at 4 fragments to
**3.36 MiB/s** at 16 — **3.06× faster**, 9 of 9 runs passed, 3 repeats per value. Connections
observed by the server matched the setting exactly. Sweep and limits:
[`docs/perf/stage3-memory.md`](docs/perf/stage3-memory.md) §2.

<a id="memory"></a>
## Memory, measured

<img src="docs/readme/memory-comparison.svg" alt="Median memory (PSS, MiB): Zylra 0.7.0 vs Prism 1.4.3 — 213.9 vs 273.2 idle, 47.7 vs 154.6 hidden in tray, 231.9 vs 305.8 with three active downloads" width="860" />

Median proportional set size (PSS), lower is better. Zylra 0.7.0 release build, one run of
20 samples at 0.5 s; Prism Download Manager 1.4.3 from the unchanged Phase 0 baseline, median
of three runs. Same Linux VM, Xvfb, software rendering, WebKitGTK 2.52.6.

| Scenario | Zylra 0.7.0 | Prism 1.4.3 | vs Prism |
| --- | ---: | ---: | ---: |
| Window open, idle | 213.85 MiB | 273.2 MiB | −21.7% |
| Hidden in tray (`--hidden`) | 47.68 MiB | 154.6 MiB | −69.2% |
| 3 downloads active | 231.88 MiB | 305.8 MiB | −24.2% |

<details>
<summary><strong>0.7.0 vs 0.6.3, CPU, caveats and sources</strong></summary>

| Scenario | 0.6.3 (Phase 0) | 0.7.0 | Delta | Target |
| --- | ---: | ---: | ---: | --- |
| Window open, idle | 224.4 MiB | 213.85 MiB | −4.70% | −20%: **not met** |
| Hidden in tray | 49.5 MiB | 47.68 MiB | −3.68% | no renderer process: met |
| 3 downloads active (UI CPU) | 254.5 MiB, 108.8% | 231.88 MiB, 21.4% | −8.89%, −80.3% | memory −30% **not met**; CPU met |
| 10,000 history rows (Phase 0: DOM) | 955.7 MiB | 216.69 MiB vs 218.44 MiB empty | −1.75 MiB | ≤ +30 MiB over empty tab: met |
| 3 concurrent yt-dlp jobs (2 active) | 369.5 MiB | 333.61 MiB | −9.71% | no 3.5 target |
| 7z of a 256 MiB file | 327.6 MiB | 240.08 MiB | −26.72% | no 3.5 target |

- 61% of idle memory (130.35 of 213.85 MiB) is WebKitGTK's renderer and network processes under
  software rendering; the Rust/GTK app is 82.75 MiB. The −20% idle target sits 34.35 MiB below
  the measured median and would require cutting inside WebKit.
- 3 active downloads add 18.03 MiB over idle; the −30% target (178.15 MiB) is below the idle
  floor, so download-path changes alone cannot reach it.
- The 1-hour leak soak and the 6-download leak hunt were not measured. `panic = "unwind"` for
  per-worker panic isolation grows the Linux binary by 2.28 MB (+19.0%) versus the Stage 3
  intermediate build; this delta also includes the Linux Memory saving mode setting.
- A separate debug-build probe of the progress hub (dev-only trace; the release binary was not
  rebuilt for it) measured 1.1 update batches per second with three active downloads and none
  while idle, with zero client IPC polling calls.

Sources: [`docs/perf/release-0.7.0-memory.json`](docs/perf/release-0.7.0-memory.json),
[`docs/perf/stage4-unwind.md`](docs/perf/stage4-unwind.md),
[`docs/perf/memory-baseline.md`](docs/perf/memory-baseline.md),
[`docs/perf/stage3-memory.md`](docs/perf/stage3-memory.md),
[`docs/perf/phase1-progress.md`](docs/perf/phase1-progress.md).
</details>

## Install

Install the desktop app with one command (Linux x86_64 AppImage, macOS Apple
silicon DMG, Windows x64):

```bash
# Linux / macOS
curl -fsSL https://zylra.aether-dz.cv/install.sh | bash
# Windows (PowerShell 5+)
irm https://zylra.aether-dz.cv/install.ps1 | iex
```

The script picks the latest release, installs it for the current user and adds a launcher;
options are in [`docs/install.md`](docs/install.md). Prefer a package? Download it from
**[GitHub Releases](https://github.com/Aetherdz/zylra/releases/latest)**:

| Platform | Package | Install |
| --- | --- | --- |
| Debian / Ubuntu | `.deb` | `sudo dpkg -i Zylra_<version>_amd64.deb` |
| Any Linux | `.AppImage` | `chmod +x Zylra_<version>_<arch>.AppImage && ./Zylra_<version>_<arch>.AppImage` |
| Windows | NSIS `.exe` | Run `Zylra_<version>_x64-setup.exe` |
| macOS | `.dmg` | Open the image and drag Zylra to Applications |

Every release also publishes signed updater metadata (`latest.json`) and `SHA256SUMS` covering
the app packages and the `zylra-cli` binaries. The website in
[`website/`](website) is served at [zylra.aether-dz.cv](https://zylra.aether-dz.cv/).
See [`CHANGELOG.md`](CHANGELOG.md) for what changed in 0.7.0.

<a id="cli"></a>
## Command-line client

`zylra-cli` (short name `zy`) talks to the running app's authenticated loopback bridge.
It ships with the desktop app: the `.deb` installs `/usr/bin/zy -> zylra-cli`, and the
Windows installer installs `zy.exe` next to `zylra-cli.exe` and adds that folder to your
PATH. On macOS and AppImage, use the standalone CLI installer below; it also creates `zy`
next to `zylra-cli` (never overwriting a different `zy`) and supports `--uninstall` /
`-Uninstall`.

```bash
# Linux / macOS standalone CLI installer
curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash
# Windows (PowerShell 5+)
irm https://zylra.aether-dz.cv/cli/install.ps1 | iex

# Easy mode: the desktop app starts automatically (hidden)
zy https://example.com/file.zip
zy                       # paste one or more links interactively
zy -b https://example.com/file.zip
zy -f links.txt          # one URL per line; # comments and blank lines skipped
zy --json https://example.com/file.zip
zy ext                   # set up the browser extension
zy ext --browser Brave
```

Classic commands (`add`, `list`, `status`, `pause`, `resume`, `retry`, `remove`, `version`)
keep their existing output, JSON contract and exit codes, and still require the app to be
running unless you pass `--launch`:

```bash
zylra-cli add https://example.com/file.zip --checksum <hex>
zylra-cli list
zylra-cli --json status 12
zylra-cli --launch add https://example.com/archive.tar.gz
```

Global options include `--json`, `--launch`, `--port` and `--app-data`; URL and `-f` modes
also accept `--dir`, `--limit`, `--checksum`, `--checksum-algo` and `--engine`. Exit codes are
`0` ok, `1` at least one followed item failed/canceled/removed/invalid or `zy ext` did not
finish (and bad `-f` lines; classic `add` keeps its original exit codes), `2` usage, `3` app
not running/cannot start, `4` RPC error, `5` transport. Installer options, progress display
and the JSON contract are in [`docs/cli.md`](docs/cli.md).

<a id="browser-extension"></a>
## Browser extension

Set it up from the terminal with `zy ext [--browser NAME]` (or type `ext` on the interactive
`zy` screen), or in the app with **Extension** → **Add to browser**. No port, token, pairing
code or administrator rights are needed: the app registers the native messaging host for one
chosen Chromium browser (your default browser — Chrome by default, Brave when Chrome is absent
— or `--browser NAME`), stages the bundled extension (1.0.5, native host 1.0.4) under the app
data folder, copies the unpacked extension path to your clipboard and opens that browser's
extensions page for a one-time **Load unpacked** (enable **Developer mode**, click
**Load unpacked**, paste the folder path). `zy ext` then waits for the browser to connect and
prints `√ Browser connected`. Ticking **Force-install policy (advanced)** in the app writes a
system policy instead (asks for administrator approval once); **Remove policy** removes it
again. The default path writes no browser policy.

The extension never downloads anything or makes HTTP requests: it probes the page or video and
sends the job to `zylra-host` over native messaging. Capture is opt-in and requests optional
downloads, cookies and host permissions only when enabled; cookies stay in app memory for the
job, are stripped on cross-origin redirects and are never written to the database or logs.

Manual install, Firefox, managed fleets, store submission and uninstall:
[`extension/README.md`](extension/README.md), [`policy/README.md`](policy/README.md),
[`docs/extension/store-submission.md`](docs/extension/store-submission.md),
[`docs/extension/uninstall.md`](docs/extension/uninstall.md).

<a id="how-it-works"></a>
## Architecture

```mermaid
flowchart LR
  A["URL batch<br/>paste · .txt · drag-and-drop"] --> B{"URL router"}
  E["Browser extension<br/>popup · context menu"] --> H["zylra-host<br/>native messaging"]
  H -->|"local socket / named pipe"| I["App command layer"]
  B -->|"direct HTTP file"| C["Rust segmented engine<br/>1–16 Range connections"]
  B -->|"media page"| D["Native yt-dlp<br/>video + audio · subtitles"]
  C --> Q[("SQLite<br/>queue · history · settings")]
  D --> Q
  I --> Q
  Q --> F["React 19 interface<br/>progress · history · player"]
  R["zylra-cli"] -->|"loopback POST /rpc"| I
```

| Path | Responsibility |
| --- | --- |
| `src-tauri/src/idm_engine.rs` | Range probing, segment scheduling, worker pool, resume, validators, server-aware retry |
| `src-tauri/src/ytdlp.rs` | `yt-dlp` pipeline: formats, progress, playlists, subtitles, tool updates |
| `src-tauri/src/downloader.rs`, `commands.rs` | Queue orchestration, batch patterns, checksums, concurrency limits, cancellation |
| `src-tauri/src/db.rs`, `progress.rs` | SQLite schema, migrations, batched progress hub, history and settings |
| `src-tauri/src/bridge.rs`, `ext_bridge.rs`, `ext_install.rs`, `ext_policy.rs` | Loopback RPC and extension IPC; host registration and optional policy |
| `src-tauri/src/player.rs`, `archive.rs`, `validate.rs` | Player Range server and remux, streaming archives, input validation |
| `extension/`, `native-host/`, `src/`, `website/` | MV3 extension, `zylra-host`, React 19 UI, site and live demo |

<a id="build-from-source"></a>
## Build from source

```bash
git clone https://github.com/Aetherdz/zylra.git
cd zylra
npm install
npm run build            # type-check + production frontend
npm run tauri build      # bundle for the host OS
node scripts/build-cli.mjs   # optional: build the standalone zylra-cli binary
```

Prerequisites: Rust stable (MSRV 1.77), Node.js 20.19+ or 22.12+ and npm (CI uses Node 22),
and Tauri 2 system libraries. On Ubuntu 22.04+:

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libsoup-3.0-dev build-essential patchelf
```

`npm run tauri dev` runs with hot reload. The website and embedded interface demo build with
`cd website && npm ci && cd ..`, then `npm run build:site`. Release builds `.deb`/`.AppImage` on
Linux, an NSIS `.exe` on Windows and a `.dmg` on macOS in `.github/workflows/release.yml`,
which also builds and attaches `zylra-cli` for Linux, macOS and Windows.

<details>
<summary><strong>Updater signing key</strong></summary>

Builds need the private key matching the public key in `src-tauri/tauri.conf.json`:

```bash
export TAURI_SIGNING_PRIVATE_KEY="$PWD/.updater-key"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""
npm run tauri build
```

Store the private key in the `TAURI_SIGNING_PRIVATE_KEY` repository secret for GitHub Actions.
`.updater-key*` is ignored by git.

Windows and macOS OS code signing use optional repository secrets and activate
automatically when they are present; the secret list, purchase checklist and
verification commands are in [`docs/release-signing.md`](docs/release-signing.md).
</details>

## Security model

- `yt-dlp`, `ffmpeg` and `deno` are external tools managed by the app, never bundled as source.
  Processes spawn with an argument array and no shell string; URLs go after `--`.
- Only HTTP(S) URLs are accepted; every user input is validated in Rust.
- The extension never makes HTTP requests. It reaches the app through a per-user socket or
  named pipe with a `0600` token, and asks for no cookies, tab access or `<all_urls>` unless
  browser capture is explicitly enabled.
- Archive passwords are used only for the current add request and never stored in the queue.
  Existing files are never overwritten; split archives are verified before publication.
- The Tauri capability grants only the window, dialog, opener, notification, process and
  updater plugins the interface uses — no shell or filesystem plugin access. App updates come
  only from the signed updater; logs redact cookies, tokens and signed URLs.

## FAQ

<details>
<summary><b>Is it really free?</b></summary>

Yes. MIT-licensed, no ads, no trial, no account, no telemetry. The extension talks only to the
app on your own computer.
</details>

<details>
<summary><b>Windows or macOS says the installer is unsafe.</b></summary>

Release installers are signed with a paid OS certificate only when the repository
code-signing secrets are configured ([`docs/release-signing.md`](docs/release-signing.md));
otherwise they are unsigned. Every release is built by GitHub Actions from this repository
and ships `SHA256SUMS` to verify the file. On unsigned macOS builds you may need
*System Settings → Privacy & Security → Open Anyway* on first launch.
</details>

<details>
<summary><b>Which sites can it download video from? And do I need the extension?</b></summary>

Every site supported by [yt-dlp](https://github.com/yt-dlp/yt-dlp), which Zylra installs and
keeps up to date together with `ffmpeg`. The extension is optional: pasting a link into Zylra
works without it. Please download only content you have the right to download.
</details>

## Contributing

Bug reports, ideas and pull requests are welcome. Open an issue with steps to reproduce, the
platform and Zylra version; keep user-visible strings in all six UI languages. CI runs Rust
formatting, clippy and tests, frontend typecheck/build/tests, contrast, i18n fallback and
extension release checks on every push and pull request.

## License

[MIT](LICENSE). Direct dependency licenses are in
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md); the clean-room decision is recorded in
[`docs/LICENSING.md`](docs/LICENSING.md).

Zylra is an independent project, not affiliated with or derived from Internet Download Manager
or any other download manager; all names are trademarks of their respective owners.

<div align="center">
  <br />
  <a href="https://zylra.aether-dz.cv/"><img src="docs/readme/zylra-lockup.svg" alt="Zylra" width="240" /></a>
  <br /><br />
  <sub><a href="https://zylra.aether-dz.cv/">zylra.aether-dz.cv</a> · MIT · Built with Tauri 2, Rust and React 19</sub>
</div>
