# zylra-cli

`zylra-cli` is a small standalone command-line client for the Zylra desktop
app. It talks to the same authenticated loopback bridge the browser extension
uses, over HTTP/1.1 on `127.0.0.1`, and requires the desktop app to be running
(or started with `--launch`).

The binary uses only the Rust standard library and `serde_json`; it does not
depend on the Tauri runtime and starts in a few milliseconds.

## Install

`zylra-cli` is installed separately from the desktop app, with its own
installer and directory (`~/.zylra/bin`; on Windows
`%USERPROFILE%\.zylra\bin`). The desktop app's installer does not bundle the
CLI. To install the desktop app itself with a one-line script, see
[`install.md`](install.md).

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
- `--help` / `-Help` — print usage.

The installers add the install directory to PATH: on Unix in `~/.bashrc`,
`~/.zshrc` or `~/.config/fish/config.fish` (detected from `$SHELL`, only when
the matching line is not already present; if no rc file is writable the
installer prints the manual `export PATH` line instead), and on Windows in the
current user's `Path` environment variable (registry `HKCU:\Environment`).
`ZYLRA_INSTALL_DIR` overrides the install directory; on Unix the installed
binary is briefly run with `--version` to show the installed version. After
installing, the desktop app must be running, or use `--launch` so the CLI
starts it.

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

The CLI is standalone and is not part of the desktop bundle; the desktop app's
installer does not ship `zylra-cli`.

## Usage

```text
zylra-cli [GLOBAL OPTIONS] <COMMAND> [OPTIONS]
```

Global options may appear before or after the subcommand. Value options accept
both `--flag value` and `--flag=value`.

### Commands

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

`<id>` must be a positive integer.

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

### Global options

| Option | Meaning |
| --- | --- |
| `--json` | Print results as JSON (see below). |
| `--port <u16>` | Override the bridge port; the token is still read from app data. |
| `--app-data <dir>` | Override the app data directory. |
| `--launch` | Start the desktop app if the bridge is not reachable, then continue. |
| `-h`, `--help` | Print help and exit 0. |
| `-V`, `--version` | Print `zylra-cli <version>` and exit 0. |

Use `--` to end option parsing when an add URL begins with `-`.

### App data directory

Without `--app-data`, the CLI looks for `bridge_port` and `bridge_token` in
Tauri's app data directory for identifier `app.zylra.desktop`:

- Linux: `$XDG_DATA_HOME/app.zylra.desktop` or
  `$HOME/.local/share/app.zylra.desktop`
- macOS: `$HOME/Library/Application Support/app.zylra.desktop`
- Windows: `%APPDATA%\app.zylra.desktop`

`bridge_port` contains the plain decimal port the app bound. `bridge_token`
contains the bearer token. The token is never printed, logged, or included in
error output.

## `--json` output

On success one JSON value is written to stdout followed by a newline:

| Command | JSON output |
| --- | --- |
| `add` | The RPC `AddSummary` object: `{"added":N,"duplicates":N,"invalid":N,"results":[{"url":...,"status":...,"message":...,"id":...,"code":...}]}`. |
| `list` | The RPC result object: `{"items":[DownloadItem...]}`. |
| `status <id>` | The `DownloadItem` object, or `null` when no item has that id. |
| `pause` / `resume` / `retry` / `remove` | `{}`. |
| `version` | `{"version":"<app version>"}`. |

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
| `0` | Success (including help and local `--version`). | — |
| `2` | Usage or argument error: unknown command/option, missing value, bad id, bad `--checksum-algo`/`--engine`, invalid port. | `cli.invalid_argument: ...` |
| `3` | App not running or bridge unreachable: missing `bridge_port`/`bridge_token`, connection refused, failed or timed-out `--launch`. | `cli.app_not_running: ...` |
| `4` | The RPC bridge returned an error: HTTP auth/status error, `{"ok":false,"error":"..."}`, or non-2xx response. | Server error string passed through. |
| `5` | I/O or transport failure after a connection exists: send/read failure, oversized or malformed response, non-HTTP/1.1 response, missing `Content-Length`, any `Transfer-Encoding`, truncated body, invalid response JSON. | `cli.transport_failed: ...` |

## `--launch`

When `--launch` is given, the CLI first tries to reach the bridge using the
discovered port/token and a `health` call. If the files are missing, the
connection is refused, or health fails to connect, it searches for the desktop
binary (`zylra`, `zylra.exe` on Windows) in this order:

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
needs `zylra` on `PATH` or a sibling link next to `zylra-cli`. The app is
spawned detached with no arguments, then the CLI polls every 100 ms for up to
20 seconds until `bridge_port`/`bridge_token` exist and a `health` call returns
`{"status":"ok"}`. If the binary cannot be spawned or startup times out, the
CLI exits with code 3 (`cli.app_not_running`). Errors that mean the app is
running but rejected the request (for example RPC/auth errors) are not retried
by spawning another instance.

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
`--launch` polling.

### Methods used

| Method | Params | Result |
| --- | --- | --- |
| `health` | `{}` | `{"version":"<app version>","status":"ok"}` |
| `version` | `{}` | `{"version":"<app version>"}` |
| `add` | `{"urls":["..."],"options":{...}}` | `AddSummary` object |
| `list` | `{}` | `{"items":[DownloadItem...]}` |
| `status` | `{"id":N}` | `{"item":DownloadItem|null}` |
| `pause`, `resume`, `retry`, `remove` | `{"id":N}` | `{}` |

## Examples

```bash
# Show the running app version (human output)
zylra-cli version

# Queue a URL with a rate limit and sha256 checksum
zylra-cli add https://example.com/archive.zip --limit 2M \
  --checksum ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad \
  --checksum-algo sha256

# Machine-readable queue listing
zylra-cli --json list

# Inspect one download
zylra-cli status 12

# Pause/resume/remove by id
zylra-cli pause 12
zylra-cli resume 12
zylra-cli remove 12

# Start the desktop app if needed, then add a URL
zylra-cli --launch add https://example.com/file.bin --dir /srv/downloads

# Use a non-default app data dir and port override
zylra-cli --app-data /tmp/zylra-data --port 47654 list

# JSON error on stderr with exit code 3 when the app is not running
zylra-cli --json list; echo "exit=$?"
```

## Limitations

- The multiple-queues feature is permanently excluded from Zylra by owner
  decision, so the `queues` subcommands (`queues list|create|update|delete`),
  `--queue`, and related RPC methods are not part of the CLI. The CLI only
  operates on the default download queue.
- The CLI is a client only: it does not download files itself, and it requires
  the desktop app to be running (or startable with `--launch`).
- `--launch` expects the desktop binary to be named `zylra` (`zylra.exe` on
  Windows) and finds it next to `zylra-cli`, on `PATH`, or in the platform
  standard locations; an AppImage or other binary in an arbitrary directory
  needs a `PATH` entry or sibling link.
