# zylra-cli (`zy`)

`zylra-cli` is a small command-line client for the Zylra desktop app. `zy` is
the same program under a short name (`zylra` is taken by the GUI binary). It
talks to the same authenticated loopback bridge the browser extension uses,
over HTTP/1.1 on `127.0.0.1`. The desktop app keeps the only queue, database
and download engine; the CLI never downloads files itself and never talks to
the extension directly.

The CLI uses `crossterm`, `arboard`, `unicode-width` and `serde_json`; it does
not depend on the Tauri runtime. New entry points (`zy <url>`, `zy -b`, `zy -f`,
`zy`, `zy ext`) start the desktop app automatically. The classic commands
(`add`, `list`, `status`, `pause`, `resume`, `retry`, `remove`, `version`) keep
their existing behaviour and still need the app running (or `--launch`).

## Install

The desktop app's installers ship `zylra-cli` (and `zy`):

- **Debian (`.deb`):** installs `/usr/bin/zylra-cli` and creates
  `/usr/bin/zy -> zylra-cli` in `postinst` unless a different `zy` already
  exists; `postrm` removes that link only on `remove`/`purge`, not on upgrade.
- **Windows (NSIS):** installs `zylra-cli.exe` and `zy.exe` next to the app,
  and adds the install folder to the user PATH via `zylra-cli.exe __path add`
  (removing it with `__path remove` on uninstall). No administrator rights are
  needed and NSIS string limits are avoided.
- **macOS (`.dmg`) and AppImage:** no system changes are made; use the CLI
  installer below to get `zy` (and add its directory to PATH).

The standalone CLI installer installs into `~/.zylra/bin` on Linux/macOS or
`%USERPROFILE%\.zylra\bin` on Windows, and also creates `zy` (`zy.exe`) next
to `zylra-cli`. Installing the CLI does not require the desktop app; the app
must be present only when you run commands that talk to it. If a different
`zy` already exists it is never overwritten; a notice is printed instead. For
installing the desktop app with a one-line script, see [`install.md`](install.md).

Linux and macOS (requires bash and curl):

```bash
curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash
```

Windows (PowerShell 5 or newer):

```powershell
irm https://zylra.aether-dz.cv/cli/install.ps1 | iex
```

The installers download the release asset for the current OS and
architecture from GitHub Releases and install it as `zylra-cli`
(`zylra-cli.exe` on Windows):

| Platform | Release asset |
| --- | --- |
| Linux x86_64 | `zylra-cli-linux-x86_64` |
| Linux aarch64 | `zylra-cli-linux-aarch64` |
| macOS Intel (x86_64) | `zylra-cli-macos-x86_64` |
| macOS Apple silicon (aarch64) | `zylra-cli-macos-aarch64` |
| Windows x86_64 | `zylra-cli-windows-x86_64.exe` |

On an interactive terminal the installers print the Zylra wordmark in coral
(`#F28B72`) and a sixteen-cell transfer bar in cyan (`#63C6D6`) (one cell per
connection) while the CLI downloads; set `NO_COLOR` to turn colour off, and a
plain progress line is printed when the output is redirected.

Installer options:

- `--version <version>` / `-Version <version>` — install a specific release
  (the `v` prefix is optional; the default is the latest release).
- `--binary <path>` / `-Binary <path>` — install a local binary instead of
  downloading (useful offline or for a build from source).
- `--no-modify-path` / `-NoModifyPath` — do not edit shell startup files or
  the user PATH.
- `--uninstall` / `-Uninstall` — remove `zylra-cli`, our `zy` link/copy and the
  PATH entry added by the installer. It only removes `zy` when it is a symlink
  to `zylra-cli` or byte-identical to the installed binary, so a different `zy`
  is left alone. No download or network access is needed.
- `--help` / `-Help` — print usage.

The installers add the install directory to PATH: on Unix in `~/.bashrc`,
`~/.zshrc` or `~/.config/fish/config.fish` (detected from `$SHELL`, only when
the matching line is not already present; if no rc file is writable the
installer prints the manual `export PATH` line instead), and on Windows in the
current user's `Path` environment variable (registry `HKCU:\Environment`).
`ZYLRA_INSTALL_DIR` overrides the install directory; on Unix the installed
binary is briefly run with `--version` to show the installed version.

## Build and location

Build and stage the sidecar binary with:

```bash
node scripts/build-cli.mjs
```

The script runs `cargo build --release --manifest-path src-tauri/Cargo.toml
--bin zylra-cli`, resolves the host target triple via `rustc -vV` (override
with `ZYLRA_CLI_TRIPLE`), copies the result to
`src-tauri/binaries/zylra-cli-<triple>[.exe]`, marks it executable on Unix, and
removes stale `zylra-cli-*` files from that directory. It respects
`CARGO_TARGET_DIR` and otherwise uses `src-tauri/target`. It does not touch
`zylra-host-*` files.

The CLI's source lives in `src-tauri/src/bin/zylra-cli/main.rs` with modules
inside that directory. Never put module files directly in `src/bin/`: Cargo and
Tauri treat each file there as a separate binary, so a module would be bundled
as an extra executable. Tauri's bundler discovers `src/bin/zylra-cli/` as a
second binary next to the main `zylra` app and ships it in the `.deb` and NSIS
installers.

## Usage

```text
zylra-cli [GLOBAL OPTIONS] <COMMAND> [OPTIONS]
zylra-cli [GLOBAL OPTIONS] <url>...        Add and follow downloads
zylra-cli [GLOBAL OPTIONS] -b <url>...     Add without following progress
zylra-cli [GLOBAL OPTIONS] -f <file> [-b]  Add URLs from a links file
zylra-cli [GLOBAL OPTIONS] ext [--browser NAME]
zylra-cli                                 Interactive screen (in a terminal)
```

Global options may appear before or after the subcommand. Value options accept
both `--flag value` and `--flag=value`.

### Easy entry points

| Invocation | Behaviour |
| --- | --- |
| `zy URL [URL...]` | Start the app if needed, add each URL (one `add` call per URL), show progress until every item finishes. |
| `zy -b URL [URL...]` | Start the app if needed, then the same output and exit code as `add` (no progress UI). |
| `zy -f links.txt` | One URL per line; blank lines and `#` comments are skipped; bad lines are reported with 1-based line numbers; follow progress (`-b` works too). |
| `zy` (in a terminal) | Interactive screen. |
| `zy` (stdin or stdout not a terminal) | The classic usage error ``missing command (try `zylra-cli --help`)``, exit 2. |
| `zy ext [--browser NAME]` | Show the extension status, or set the extension up. |

URL mode applies when the first positional starts with `http://` or `https://`
(any case); the remaining positionals are additional URLs. The app accepts
only `http://` and `https://` URLs without embedded credentials and reports
anything else as invalid (the interactive screen and the links-file reader
reject such input locally too). A bare domain such as `example.com/a.zip` is
a usage error that suggests prefixing `https://`. Video links use the app's default quality and
never prompt for a quality choice. `--dir`, `--limit`, `--checksum`,
`--checksum-algo` and `--engine` work in URL and `-f` mode as they do for
`add`. With `--json`, URL mode behaves exactly like `add --json`: no progress
UI, one JSON summary on stdout.

### Classic commands

| Command | Description |
| --- | --- |
| `add <url>...` | Queue one or more URLs. Requires at least one URL. |
| `list` | List downloads in the queue. |
| `status <id>` | Show one download by id. |
| `pause <id>` | Pause a download. |
| `resume <id>` | Resume a paused download. |
| `retry <id>` | Retry a failed download. |
| `remove <id>` | Remove a download from the queue. |
| `version` | Print the running desktop app's version. |

`<id>` must be a positive integer. These commands keep their exact output,
flags and exit codes; they do not auto-start the app unless `--launch` is given.

### Add options

| Option | Meaning | RPC `options` key |
| --- | --- | --- |
| `--dir <path>` | Download directory | `downloadDir` |
| `--limit <rate>` | Rate limit, e.g. `500K` or `2M` | `rateLimit` |
| `--checksum <hex>` | Expected checksum | `expectedChecksum` |
| `--checksum-algo <algo>` | `auto`, `sha256`, `sha1`, or `md5` | `checksumAlgorithm` |
| `--engine <engine>` | `auto`, `idm`, or `ytdlp` | `engine` |

Only the options you pass are sent; unspecified keys are omitted so the app's
own defaults apply. `--checksum-algo` and `--engine` are validated locally and
invalid values exit with code 2 before any network call.

### Other options

| Option | Meaning |
| --- | --- |
| `--json` | Print results as JSON (see below). |
| `--port <u16>` | Override the bridge port; the token is still read from app data. |
| `--app-data <dir>` | Override the app data directory. |
| `--launch` | Start the desktop app if the bridge is not reachable (classic commands only). |
| `-b` | Batch mode: add URLs without following progress. |
| `-f <file>` | Read URLs from a links file, one per line. |
| `--browser <name>` | Choose a browser for `zy ext` (for example `Chrome`, `Edge`, `Brave`). |
| `-h`, `--help` | Print help and exit 0. |
| `-V`, `--version` | Print `zylra-cli <version>` and exit 0. |

Use `--` to end option parsing when an add URL begins with `-`.

### Starting the app

URL, `-b`, `-f`, interactive and `ext` modes start the desktop app
automatically using `--hidden`, so no window appears while downloading from
the terminal. `Starting Zylra…` is printed to stderr while waiting. The app's
single-instance callback does not focus the window when the second launch
carries `--hidden`.

On Linux with neither `DISPLAY` nor `WAYLAND_DISPLAY` set and the app not
running, the CLI fails immediately with a clear message and exit code 3 rather
than waiting for a timeout. If the desktop binary cannot be found, the CLI
says Zylra is not installed and points to
<https://zylra.aether-dz.cv>.

### Following progress

In URL and `-f` (non-`-b`, non-`--json`) mode:

- Each URL is sent as its own `add` request, so each gets its own `batchId`.
  `status(id)` is read right after adding; if that placeholder id is already
  gone on the first read, the CLI says the playlist was added, points to
  `zy list`, and stops watching that URL.
- Every item sharing the watched `batchId` is followed, which covers playlist
  expansion (the app deletes the `expanding` placeholder id and inserts new
  items with the same `batchId`).
- A duplicate is resolved by finding queue items with the same `url`: an
  unfinished one is followed; a completed one prints
  `already downloaded: <path>`; one no longer in the queue prints
  `already downloaded`.
- One-shot mode polls every 500 ms, using `status` per id for up to 8 watched
  items and one `list` otherwise. When a watched placeholder disappears, a
  `list` call picks up its children.
- Transport errors are retried for up to 30 s; then the CLI reports that the
  connection was lost, that downloads may still be running in Zylra, and exits
  with code 5.
- Terminal states are `completed`, `error`, `canceled`, and removal from the
  queue. `paused` is not terminal: it is displayed and the CLI keeps waiting.
- Display: `queued`/`scheduled` show `waiting`, `expanding` shows
  `reading playlist…`, `downloading` shows a bar, percent, speed and ETA,
  `completed` shows `done` plus the path, and `error` shows `failed: <error>`.
  Speed uses `speedBps` when above 0, otherwise `speed`; when `totalBytes` is
  0, downloaded bytes are shown without a bar. Names use `title`, else the
  file name from `filePath`, else the last URL segment, truncated by display
  width (never by bytes).
- Ctrl+C in one-shot mode just ends the CLI (no raw mode or custom handler);
  the app keeps downloading. When stdin/stdout are not a terminal there is no
  logo, no ANSI codes and no redrawing — one line is printed per status change.
- Exit code 0 means every followed item succeeded; exit code 1 means at least
  one item failed, was canceled or removed, or was invalid (including bad
  lines in `-f` mode).
- `-b` and `--json` do not follow progress and keep the `add` exit code: the
  request failed only on an error (exit 2–5); among `-f -b` / `-f --json`
  runs, bad lines make the exit code 1 while valid URLs are still added in one
  batch. Invalid URLs inside an `AddSummary` are reported in the output but do
  not change the exit code, exactly like classic `add`.

### Interactive screen

Running `zy` with no arguments when both stdin and stdout are terminals opens
the interactive screen (no alternate screen, so scrollback survives):

1. Braille logo derived from `brand/zylra-mark.svg` (42 x 40 dots, coloured
   with the SVG gradients), with three lines beside it:
   `Zylra <app version>`, the extension status line, and
   `Downloads keep running after you quit`.
2. `Paste one or more links and press Enter. Esc quits.`
3. Live list of every unfinished item in the queue (from the CLI, the app or
   the browser extension) plus items that finished during the session, with
   `+N more` when it does not fit.
4. Input line `› `.

Status rows look like:

```text
↓ ubuntu-24.04-desktop-amd64.iso   ████████████░░░░░░░░   61%  12.4 MB/s  03:12
○ linux-course                     reading playlist…
√ report.pdf                       done  ~/Downloads/report.pdf
× setup.exe                        failed: HTTP 403 Forbidden
```

The queue is refreshed with one `list` call per second on a worker thread so a
slow or hung app never freezes typing. Enter submits one or more URLs separated
by spaces or newlines; non-URL text gets a one-line error. If the input is
empty and the clipboard holds a URL not yet added in this session, the prompt
offers `Enter: download the link in your clipboard (…)`. The clipboard is read
only at startup, after a submit, and on Enter with empty input; non-URL
clipboard text is never printed, stored or sent.

Commands: `ext` (extension setup), `q`, Esc, Ctrl+C, Ctrl+D on an empty line
(quit), Ctrl+U (clear the input line). On quit the CLI prints how many
downloads are still running. Terminal state is restored on every exit path,
including errors and panics. On Windows only `KeyEventKind::Press` is acted on
so pasted characters are not doubled; bracketed paste is enabled where
supported. Narrow terminals (< 60 columns) show `Z↓ Zylra <version>` instead
of the logo; `NO_COLOR` disables colour, and truecolor or the nearest
256-colour is used otherwise. With `TERM=dumb` (or if raw mode cannot be
enabled) the screen falls back to a plain line-mode loop: compact header, no
colour or redraw, one line per status change, and line-by-line input (`q`,
`ext`, URLs, or empty Enter for the clipboard).

### Browser extension (`zy ext`)

`zy ext [--browser NAME]` starts the app if needed and uses the authenticated
RPC methods `ext_status` and `ext_setup`:

1. If a browser extension is connected, say so and exit 0.
2. If an extension is installed but not connected, ask the user to open the
   browser and wait up to 60 s; if still not connected, continue to setup.
3. Call `ext_setup` (default browser unless `--browser` is given), copy
   `unpackedPath` to the clipboard and print it, and show the browser's
   extensions page (`chrome://extensions`, or the Edge/Brave equivalent) with
   instructions to turn on **Developer mode**, click **Load unpacked**, and
   paste the folder path (Windows: the dialog's address bar; macOS:
   Cmd+Shift+G; Linux: Ctrl+L). Setup never writes browser policies
   (`force_policy` is always false) and never needs administrator rights.
4. Wait up to 5 minutes for `connected`, then print
   `√ Browser connected`. Ctrl+C skips the wait.

`hostError` and `warnings` are shown. If no supported browser is found, the
CLI says so. The interactive screen's extension status line is
`● Browser extension connected`, `○ Extension installed. Open your browser.`
or `○ Browser extension not set up. Type ext and press Enter.`; changes while
the screen is open are reported in the live region. Against an older app that
does not implement `ext_status`/`ext_setup` (`unknown method`), the CLI says
the app needs updating and hides the status line.

`zy ext` exits `0` when the extension is connected or when Ctrl+C skips the
wait, `1` when no supported browser/extension folder was found or the browser
is still not connected after five minutes, `3` when the app cannot be reached
or started, and `4` when the RPC method is unknown or fails.

## `--json` output

On success one JSON value is written to stdout followed by a newline:

| Command | JSON output |
| --- | --- |
| `add`, `zy -b URL...`, `zy -f links.txt -b`, `zy --json -f links.txt` | The RPC `AddSummary` object: `{"added":N,"duplicates":N,"invalid":N,"results":[{"url":...,"status":...,"message":...,"id":...,"code":...}]}`. |
| `list` | The RPC result object: `{"items":[DownloadItem...]}`. |
| `status <id>` | The `DownloadItem` object, or `null` when no item has that id. |
| `pause` / `resume` / `retry` / `remove` | `{}`. |
| `version` | `{"version":"<app version>"}`. |

`zy --json <url>` behaves exactly like `zylra-cli --json add <url>` (plus
auto-start): one `AddSummary` on stdout, no progress UI.

On any error with `--json`, stdout stays empty and stderr receives one JSON
object:

```json
{"ok":false,"error":"cli.app_not_running: ..."}
```

The `error` string is the same text printed on stderr without `--json`: usage,
not-running, and transport errors carry their `cli.*` code prefix; RPC errors
are passed through from the server unchanged.

Without `--json` the CLI prints short human-readable output: a summary plus
per-result lines for `add`, columns (`ID`, `STATUS`, `PERCENT`, `TITLE/URL`)
for `list`, labelled fields for `status`, a one-line confirmation for queue
mutations, and the bare version for `version`. Help, local `--version`, and
successful results go to stdout; errors go to stderr.

## Exit codes

| Code | Meaning | Error prefix / text |
| --- | --- | --- |
| `0` | Success (including help, local `--version`, and classic `add` / `zy -b` / URL `--json` requests whose `AddSummary` reports invalid or duplicate URLs; those are reported in the output). | — |
| `1` | Follow modes (`zy URL...` without `--json`, `zy -f` without `-b`/`--json`): at least one item failed, was canceled or removed, or was invalid; `zy -f -b` / `zy --json -f`: at least one bad line in the links file; `zy ext`: no supported browser or extension folder, or not connected within five minutes. | — |
| `2` | Usage or argument error: unknown command/option, missing value, bad id, bad `--checksum-algo`/`--engine`, invalid port, `__path` on non-Windows. | `cli.invalid_argument: ...` |
| `3` | App not running or bridge unreachable: missing `bridge_port`/`bridge_token`, connection refused, no display on Linux, failed or timed-out auto-start / `--launch`, app not installed. | `cli.app_not_running: ...` |
| `4` | The RPC bridge returned an error: HTTP auth/status error, `{"ok":false,"error":"..."}`, or non-2xx response. | Server error string passed through. |
| `5` | I/O or transport failure after a connection exists: send/read failure, oversized or malformed response, non-HTTP/1.1 response, missing `Content-Length`, any `Transfer-Encoding`, truncated body, invalid response JSON, connection lost while following progress. | `cli.transport_failed: ...` |

## `--launch`

When `--launch` is given on a classic command, the CLI first tries to reach
the bridge using the discovered port/token and a `health` call. If the files
are missing, the connection is refused, or health fails to connect, it searches
for the desktop binary (`zylra`, `zylra.exe` on Windows) in this order:

1. Next to the CLI executable. On Unix it also tries stripping `-cli` from
   the executable name when that sibling exists.
2. Each non-empty `PATH` directory.
3. Platform standard locations:
   - Linux: `$HOME/.local/bin`, `/usr/local/bin`, `/usr/bin`, `/opt/zylra`
   - macOS: `/Applications/Zylra.app/Contents/MacOS`,
     `$HOME/Applications/Zylra.app/Contents/MacOS`, `/opt/homebrew/bin`,
     `/usr/local/bin`, `/usr/bin` (both `zylra` and `Zylra` are checked)
   - Windows: `%LOCALAPPDATA%\Zylra`, `%LOCALAPPDATA%\Programs\Zylra`,
     `%PROGRAMFILES%\Zylra`, `%PROGRAMFILES(X86)%\Zylra`

Duplicate candidates are skipped. An AppImage in an arbitrary directory still
needs `zylra` on `PATH` or a sibling link next to `zylra-cli`. Classic
`--launch` spawns the app detached with no arguments, then polls every 100 ms
for up to 20 seconds until `bridge_port`/`bridge_token` exist and a `health`
call returns `{"status":"ok"}`. If the binary cannot be spawned or startup
times out, the CLI exits with code 3 (`cli.app_not_running`). Errors that mean
the app is running but rejected the request (for example RPC/auth errors) are
not retried by spawning another instance. The new easy entry points use the
same binary search with `--hidden` instead.

## RPC wire contract

The bridge listens on `127.0.0.1:<port>` and accepts `POST /rpc`. Requests are
HTTP/1.1 JSON:

```http
POST /rpc HTTP/1.1
Host: 127.0.0.1:<port>
Authorization: Bearer <token>
Content-Type: application/json
Content-Length: <n>
Connection: close

{"method":"<name>","params":{...}}
```

The CLI always sends exactly `Host: 127.0.0.1:<port>` (never `localhost`),
never sends an `Origin` header, and expects the app to enforce the same
loopback Host allowlist, bearer token check, and absence/pinning of `Origin`
that the extension bridge uses. Request bodies are capped at 1 MiB
(1,048,576 bytes) by both the CLI and the bridge. The bridge requires
`Content-Type: application/json` (parameters such as `; charset=utf-8` are
allowed) on `POST /rpc` and `POST /add`; a missing, duplicate, or non-JSON
header is rejected with `415 Unsupported Media Type` (for `/rpc` using the
`{"ok":false,"error":"..."}` envelope). Responses are expected as:

```json
{"ok":true,"result":<value>}
```

or

```json
{"ok":false,"error":"code: detail"}
```

with HTTP 200 for success and 4xx/5xx for errors. The client requires an
HTTP/1.1 response (any other status-line version is a transport failure),
parses headers case-insensitively, requires `Content-Length`, rejects any
`Transfer-Encoding` header (including `chunked`, `identity`, or an empty
value) as a transport failure, reads the exact body length, and enforces a
32 MiB cap over headers and body while reading. Timeouts: ~5 s connect and
~120 s read/write for normal commands; ~2 s for health probes during
auto-start / `--launch` polling.

### Methods used

| Method | Params | Result |
| --- | --- | --- |
| `health` | `{}` | `{"version":"<app version>","status":"ok"}` |
| `version` | `{}` | `{"version":"<app version>"}` |
| `add` | `{"urls":["..."],"options":{...}}` | `AddSummary` object |
| `list` | `{}` | `{"items":[DownloadItem...]}` |
| `status` | `{"id":N}` | `{"item":DownloadItem\|null}` |
| `pause`, `resume`, `retry`, `remove` | `{"id":N}` | `{}` |
| `ext_status` | `{}` | Extension status (`connected`, `clients`, `installed`, `availableBrowsers`, `defaultBrowser`, `hostInstalled`, `latestExtensionVersion`, …) |
| `ext_setup` | `{}` or `{"browser":"NAME"}` | `{host, hostError, policy:{browsers, elevated, launched, updated, pageOpened, unpackedPath, warnings}}` |

`ext_status` and `ext_setup` require the same bearer-token authentication as
other RPC methods; `ext_setup` always uses `force_policy: false` regardless of
request parameters.

## Security

Titles, display names and error messages come from remote servers. Before
printing them (in `list`, `status`, progress output and the interactive
screen), the CLI strips all control characters (including ESC) and Unicode
bidi controls U+202A–U+202E and U+2066–U+2069, so a malicious title cannot
forge terminal output or reorder text. The bridge token is never printed,
logged, or included in error output. Only `http://` and `https://` URLs
without embedded credentials are accepted: the interactive input and the
links-file reader enforce this locally, and the app's `add` handler reports
anything else as invalid.

## Examples

```bash
# Download by typing a URL; the app starts hidden if needed
zy https://example.com/file.zip

# Multiple links, or a links file (blank lines and # comments are skipped)
zy https://example.com/a.zip https://example.com/b.iso
zy -f links.txt

# Batch (same output/exit as add --json / add human) or JSON summary
zy -b https://example.com/a.zip
zy --json https://example.com/a.zip

# Interactive screen, and browser extension setup
zy
zy ext
zy ext --browser Brave

# Classic client commands (app must be running unless --launch is passed)
zylra-cli version
zylra-cli add https://example.com/archive.zip --limit 2M \
  --checksum ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad \
  --checksum-algo sha256
zylra-cli --json list
zylra-cli status 12
zylra-cli pause 12
zylra-cli resume 12
zylra-cli remove 12
zylra-cli --launch add https://example.com/file.bin --dir /srv/downloads
zylra-cli --app-data /tmp/zylra-data --port 47654 list
zylra-cli --json list; echo "exit=$?"
```

## Limitations

- The multiple-queues feature is permanently excluded from Zylra by owner
  decision, so the `queues` subcommands (`queues list|create|update|delete`),
  `--queue`, and related RPC methods are not part of the CLI. The CLI only
  operates on the default download queue.
- The CLI is a client only: it does not download files itself. Classic
  commands require the desktop app to be running (or `--launch`); the new
  `zy` entry points start it automatically with `--hidden`.
- Auto-start expects the desktop binary to be named `zylra` (`zylra.exe` on
  Windows) and finds it next to `zylra-cli`, on `PATH`, or in the platform
  standard locations; an AppImage or other binary in an arbitrary directory
  needs a `PATH` entry or sibling link.
- macOS (`.dmg`) and AppImage installs do not create `zy` or modify PATH; run
  `install.sh` for the standalone CLI.
