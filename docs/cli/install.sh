#!/usr/bin/env bash
# Installs zylra-cli, the command-line client for the Zylra desktop app.
#
#   curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash
#   curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash -s -- --version 0.9.2
#
# The CLI is installed separately from the desktop app into
# $ZYLRA_INSTALL_DIR (default: ~/.zylra/bin). It talks to the running app
# over the local bridge: the zy entry points start the desktop app
# automatically when needed, while the classic commands need it running
# (or --launch).
#
# On a terminal the installer shows the Zylra Braille mark and a sixteen-cell
# transfer bar (one cell per download connection) while the binary downloads.
# Colour is skipped when NO_COLOR is set or the output is not a terminal.

set -euo pipefail

REPO="Aetherdz/zylra"
INSTALL_DIR="${ZYLRA_INSTALL_DIR:-$HOME/.zylra/bin}"
VERSION=""
BINARY=""
MODIFY_PATH=1
UNINSTALL=0

usage() {
  cat <<'EOF'
Install zylra-cli, the Zylra desktop app's command-line client.

Usage:
  install.sh [options]

Options:
  -v, --version <version>  Install a specific release (for example 0.9.2 or v0.9.2).
  -b, --binary <path>      Install a local zylra-cli binary instead of downloading.
      --no-modify-path     Do not add the install directory to PATH in your shell rc file.
      --uninstall          Remove the zylra-cli binary, our zy link/copy and PATH line.
  -h, --help               Show this help and exit.

Environment:
  ZYLRA_INSTALL_DIR        Install directory (default: $HOME/.zylra/bin).
  NO_COLOR                 Disable colour in the installer output.

The binary is installed as zylra-cli (zylra-cli.exe in Windows shells), with
a zy (zy.exe) alias next to it. The desktop app starts automatically for zy:
  zy https://example.com/file.zip
  zy
  zy ext
  zylra-cli --help
Docs: https://github.com/Aetherdz/zylra/blob/main/docs/cli.md
EOF
}

die() {
  printf 'zylra-cli installer: %s\n' "$*" >&2
  exit 1
}

require_value() {
  if [ "$2" -lt 2 ]; then
    die "option $1 requires a value (see --help)"
  fi
}

while [ $# -gt 0 ]; do
  case "$1" in
    -h|--help)
      usage
      exit 0
      ;;
    -v|--version)
      require_value "$1" $#
      VERSION="${2#v}"
      [ -n "$VERSION" ] || die "option $1 requires a value (see --help)"
      shift 2
      ;;
    --version=*)
      VERSION="${1#--version=}"
      VERSION="${VERSION#v}"
      [ -n "$VERSION" ] || die "option --version requires a value (see --help)"
      shift
      ;;
    -b|--binary)
      require_value "$1" $#
      BINARY="$2"
      shift 2
      ;;
    --binary=*)
      BINARY="${1#--binary=}"
      [ -n "$BINARY" ] || die "option --binary requires a value (see --help)"
      shift
      ;;
    --no-modify-path)
      MODIFY_PATH=0
      shift
      ;;
    --uninstall)
      UNINSTALL=1
      shift
      ;;
    --)
      shift
      if [ $# -gt 0 ]; then
        die "unexpected argument: $1"
      fi
      ;;
    *)
      die "unknown option: $1 (see --help)"
      ;;
  esac
done

if [ -n "$VERSION" ]; then
  case "$VERSION" in
    *[!0-9A-Za-z._-]*) die "invalid version: $VERSION" ;;
  esac
fi

# Uninstall (no network, no downloads) ---------------------------------------

if [ "$UNINSTALL" -eq 1 ]; then
  OS_RAW="$(uname -s 2>/dev/null || echo unknown)"
  case "$OS_RAW" in
    Linux*) OS="linux" ;;
    Darwin*) OS="macos" ;;
    MINGW*|MSYS*|CYGWIN*) OS="windows" ;;
    *) OS="unsupported" ;;
  esac
  if [ "$OS" = "windows" ]; then
    BIN_NAME="zylra-cli.exe"
    ZY_NAME="zy.exe"
  else
    BIN_NAME="zylra-cli"
    ZY_NAME="zy"
  fi
  TARGET="$INSTALL_DIR/$BIN_NAME"
  ZY="$INSTALL_DIR/$ZY_NAME"
  removed=0

  if [ -L "$ZY" ]; then
    link="$(readlink "$ZY" 2>/dev/null || true)"
    if [ "$link" = "$BIN_NAME" ] || [ "$link" = "$TARGET" ]; then
      rm -f "$ZY" && printf 'Removed %s\n' "$ZY"
      removed=1
    else
      printf 'zy already exists (%s) and was left unchanged\n' "$ZY"
    fi
  elif [ -e "$ZY" ]; then
    if [ -f "$TARGET" ] && cmp -s "$ZY" "$TARGET"; then
      rm -f "$ZY" && printf 'Removed %s\n' "$ZY"
      removed=1
    else
      printf 'zy already exists (%s) and was left unchanged\n' "$ZY"
    fi
  fi

  if [ -e "$TARGET" ] || [ -L "$TARGET" ]; then
    rm -f "$TARGET" && printf 'Removed %s\n' "$TARGET"
    removed=1
  fi

  remove_path_line() {
    local rc=$1 line=$2 tmp
    [ -f "$rc" ] && [ -w "$rc" ] || return 0
    if ! grep -Fqx -- "$line" "$rc" 2>/dev/null; then
      return 0
    fi
    tmp="$(mktemp "${rc}.zylra.XXXXXX")" || return 0
    if grep -Fxv -- "$line" "$rc" > "$tmp"; then :; fi
    if cmp -s "$rc" "$tmp"; then
      rm -f "$tmp"
      return 0
    fi
    # Rewrite in place so the rc file keeps its permissions and inode.
    if cat "$tmp" > "$rc" 2>/dev/null; then
      rm -f "$tmp"
      printf 'Removed PATH line from %s\n' "$rc"
    else
      rm -f "$tmp"
    fi
  }

  bash_line="export PATH=\"$INSTALL_DIR:\$PATH\""
  remove_path_line "$HOME/.bashrc" "$bash_line"
  remove_path_line "$HOME/.zshrc" "$bash_line"
  remove_path_line "$HOME/.config/fish/config.fish" "fish_add_path \"$INSTALL_DIR\""

  if [ "$removed" -eq 0 ]; then
    printf 'zylra-cli was not installed in %s\n' "$INSTALL_DIR"
  fi
  exit 0
fi

# Presentation ---------------------------------------------------------------

INTERACTIVE=0
if [ -t 1 ] && [ "${TERM:-dumb}" != "dumb" ]; then
  INTERACTIVE=1
fi

ACCENT=""
BAR=""
DIM=""
BOLD=""
RESET=""
if [ "$INTERACTIVE" -eq 1 ] && [ -z "${NO_COLOR:-}" ]; then
  if [ "${COLORTERM:-}" = "truecolor" ] || [ "${COLORTERM:-}" = "24bit" ]; then
    ACCENT=$'\033[38;2;242;139;114m'
    BAR=$'\033[38;2;99;198;214m'
  else
    ACCENT=$'\033[38;5;209m'
    BAR=$'\033[38;5;80m'
  fi
  DIM=$'\033[2m'
  BOLD=$'\033[1m'
  RESET=$'\033[0m'
fi

BAR_CELLS=16
FAIL_CODE=""
FAIL_CURL=0

print_banner() {
  # Folded-ribbon mark from src-tauri/src/bin/zylra-cli/logo.rs: 10 lines,
  # 21 terminal cells. Each line is "ribbon|arrow"; the ribbon is teal and the
  # download arrow is coral. With colours off the escapes are empty, so the
  # plain Braille mark still prints with no ANSI sequences.
  local teal arrow
  printf '\n'
  while IFS='|' read -r teal arrow; do
    if [ -n "$arrow" ]; then
      printf '%s%s%s%s%s\n' "$BAR" "$teal" "$ACCENT" "$arrow" "$RESET"
    else
      printf '%s%s%s\n' "$BAR" "$teal" "$RESET"
    fi
  done <<'EOF'
⠈⠛⠿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⡿⠃|
    ⠉⠛⠿⣿⣿⣿⣿⣿⣿⣿⣿⡿⠋|
        ⠉⢻⣿⣿⣿⡿⠋ ⡠⠂|
        ⢠⣾⣿⡿⠋ ⣠⠞|
       ⣠⣿⡿⠋ ⣠⡾⠃|
      ⣰⣿⠟⠁⣠⣾⠟⠁   |⣴⡇
    ⢀⣼⠟⠁⣠⣾⡿⠋    |⢸⣿⡇
   ⢀⠞⠁⢀⣴⣿⣿⡁   |⣀⣀⣸⣿⣇⣀⡀
   ⠁⢀⣴⣿⣿⣿⣿⣿⣶⣄⡀|⠈⠻⣿⣿⣿⠟⠁
   ⣴⣿⣿⣿⣿⣿⣿⣿⣿⣿⣿⣶⡄|⠘⠿⠃
EOF
  printf '\n  %szylra-cli installer%s  ·  %sEvery site. One downloader.%s\n\n' \
    "$BOLD" "$RESET" "$DIM" "$RESET"
}

# Create the short `zy` alias next to zylra-cli. Never overwrite a different
# zy: only replace a symlink to zylra-cli or a byte-identical copy.
install_zy() {
  local target=$1 zy=$2 bin_name=$3 os=$4
  local link
  if [ -L "$zy" ]; then
    link="$(readlink "$zy" 2>/dev/null || true)"
    if [ "$link" != "$bin_name" ] && [ "$link" != "$target" ]; then
      printf 'zy already exists (%s) and was left unchanged\n' "$zy"
      return 0
    fi
  elif [ -e "$zy" ]; then
    if ! cmp -s "$zy" "$target"; then
      printf 'zy already exists (%s) and was left unchanged\n' "$zy"
      return 0
    fi
  fi

  if [ "$os" != "windows" ]; then
    if ln -sfn "$bin_name" "$zy" 2>/dev/null; then
      printf 'Installed zy (short name for zylra-cli)\n'
      return 0
    fi
  fi
  if cp -f "$target" "$zy" 2>/dev/null; then
    printf 'Installed zy (short name for zylra-cli)\n'
  else
    printf 'zylra-cli installer: could not create %s\n' "$zy" >&2
  fi
}

fmt_bytes() {
  local b=${1:-0}
  if [ "$b" -ge 1048576 ]; then
    printf '%d.%d MB' $((b / 1048576)) $(((b % 1048576) * 10 / 1048576))
  elif [ "$b" -ge 1024 ]; then
    printf '%d.%d KB' $((b / 1024)) $(((b % 1024) * 10 / 1024))
  else
    printf '%d B' "$b"
  fi
}

current_size() {
  local s=0
  if [ -f "$1" ]; then
    s="$(wc -c < "$1" 2>/dev/null | tr -d '[:space:]')" || s=0
  fi
  case "$s" in
    ''|*[!0-9]*) s=0 ;;
  esac
  printf '%s' "$s"
}

# Renders one frame of the sixteen-cell transfer bar on the current line.
# With a known Content-Length the cells fill left to right; otherwise a
# four-cell window sweeps across while bytes accumulate.
draw_download_bar() {
  local size=$1 total=$2 tick=$3 final=${4:-0}
  local i cells="" filled=0 start=0 pct=0 info=""
  if [ "$total" -gt 0 ]; then
    filled=$((size * BAR_CELLS / total))
    [ "$filled" -gt "$BAR_CELLS" ] && filled=$BAR_CELLS
    [ "$final" -eq 1 ] && filled=$BAR_CELLS
    pct=$((filled * 100 / BAR_CELLS))
    for ((i = 0; i < BAR_CELLS; i++)); do
      if [ "$i" -lt "$filled" ]; then
        cells="${cells}${BAR}■"
      else
        cells="${cells}${DIM}□"
      fi
    done
    info="$(printf '%3d%%  %s / %s' "$pct" "$(fmt_bytes "$size")" "$(fmt_bytes "$total")")"
  else
    if [ "$final" -eq 1 ]; then
      for ((i = 0; i < BAR_CELLS; i++)); do
        cells="${cells}${BAR}■"
      done
    else
      start=$((tick % (BAR_CELLS + 4)))
      for ((i = 0; i < BAR_CELLS; i++)); do
        if ((i >= start - 3 && i <= start)); then
          cells="${cells}${BAR}■"
        else
          cells="${cells}${DIM}□"
        fi
      done
    fi
    info="$(fmt_bytes "$size")"
  fi
  printf '\r  %s[%s%s%s]%s  %s\033[K' "$DIM" "$RESET" "$cells" "$DIM" "$RESET" "$info"
}

download_cli() {
  local url=$1 dest=$2 code_file=$3
  local meta status_line total=0 status=0 size=0 tick=0 pid label
  local curl_args=(--proto '=https' --tlsv1.2 --retry 2)

  meta="$(curl -sSIL "${curl_args[@]}" --max-time 20 -D - -o /dev/null \
    -w '\nXZY_STATUS:%{http_code}\n' "$url" 2>/dev/null || true)"
  status_line="$(printf '%s\n' "$meta" | awk -F: '/^XZY_STATUS:/{gsub(/[^0-9]/, "", $2); v = $2} END{print v}')"
  total="$(printf '%s\n' "$meta" | tr -d '\r' | awk 'tolower($1) == "content-length:" {v = $2} END{print v}')"
  case "$total" in
    ''|*[!0-9]*) total=0 ;;
  esac
  if [ "$status_line" = "404" ]; then
    FAIL_CODE=404
    FAIL_CURL=22
    return 1
  fi

  if [ "$INTERACTIVE" -eq 1 ]; then
    if [ -n "$VERSION" ]; then label="v$VERSION"; else label="latest"; fi
    printf '  %sDownloading%s %s  %s%s%s\n\n' "$BOLD" "$RESET" "$ASSET" "$DIM" "$label" "$RESET"
    curl -fsSL "${curl_args[@]}" -o "$dest" -w '%{http_code}' "$url" >"$code_file" 2>/dev/null &
    pid=$!
    while kill -0 "$pid" 2>/dev/null; do
      size="$(current_size "$dest")"
      draw_download_bar "$size" "$total" "$tick" 0
      tick=$((tick + 1))
      sleep 0.1
    done
    if wait "$pid"; then status=0; else status=$?; fi
    size="$(current_size "$dest")"
    if [ "$status" -eq 0 ]; then
      draw_download_bar "$size" "$total" 0 1
      printf '\033[K\n'
    else
      printf '\033[K\n'
      FAIL_CODE="$(tr -dc '0-9' < "$code_file" 2>/dev/null || true)"
      FAIL_CURL="$status"
      return 1
    fi
  else
    printf 'Downloading %s for zylra-cli\n' "$url"
    if curl -fsSL "${curl_args[@]}" -o "$dest" -w '%{http_code}' "$url" >"$code_file" 2>/dev/null; then
      status=0
    else
      status=$?
      FAIL_CODE="$(tr -dc '0-9' < "$code_file" 2>/dev/null || true)"
      FAIL_CURL="$status"
      return 1
    fi
  fi
  [ -s "$dest" ] || return 1
  return 0
}

report_download_failure() {
  local code="${FAIL_CODE:-}" status="${FAIL_CURL:-1}"
  if [ "$code" = "404" ]; then
    die "no ${ASSET} asset in this release (HTTP 404): ${URL}
  The release may not publish CLI binaries yet, or the version tag does not exist.
  Releases: https://github.com/${REPO}/releases
  Try --version <version>, or install a local build with --binary <path>."
  elif [ "$code" = "403" ]; then
    die "GitHub returned HTTP 403 for ${URL} (rate limit or blocked request).
  Wait a moment and retry, or install a local build with --binary <path>."
  else
    die "could not download ${URL} (curl exit ${status}${code:+, HTTP ${code}})
  Check your network connection, or install a local build with --binary <path>."
  fi
}

print_banner

OS_RAW="$(uname -s 2>/dev/null || echo unknown)"
case "$OS_RAW" in
  Linux*) OS="linux" ;;
  Darwin*) OS="macos" ;;
  MINGW*|MSYS*|CYGWIN*) OS="windows" ;;
  *) OS="unsupported" ;;
esac

ARCH_RAW="$(uname -m 2>/dev/null || echo unknown)"
case "$ARCH_RAW" in
  x86_64|amd64|AMD64) ARCH="x86_64" ;;
  aarch64|arm64|ARM64) ARCH="aarch64" ;;
  *) ARCH="unsupported" ;;
esac

if [ "$OS" = "windows" ]; then
  BIN_NAME="zylra-cli.exe"
else
  BIN_NAME="zylra-cli"
fi

if [ -n "$BINARY" ]; then
  [ -f "$BINARY" ] || die "binary not found: $BINARY"
  [ -r "$BINARY" ] || die "binary is not readable: $BINARY"
  [ -s "$BINARY" ] || die "binary is empty: $BINARY"
else
  case "$OS-$ARCH" in
    linux-x86_64) ASSET="zylra-cli-linux-x86_64" ;;
    linux-aarch64) ASSET="zylra-cli-linux-aarch64" ;;
    macos-x86_64) ASSET="zylra-cli-macos-x86_64" ;;
    macos-aarch64) ASSET="zylra-cli-macos-aarch64" ;;
    windows-x86_64) ASSET="zylra-cli-windows-x86_64.exe" ;;
    *)
      die "unsupported platform: ${OS_RAW} ${ARCH_RAW} (supported: Linux/macOS x86_64 or aarch64, Windows x86_64 shells)"
      ;;
  esac
  command -v curl >/dev/null 2>&1 || die "curl is required to download zylra-cli (or pass --binary <path>)"

  if [ -n "$VERSION" ]; then
    URL="https://github.com/${REPO}/releases/download/v${VERSION}/${ASSET}"
  else
    URL="https://github.com/${REPO}/releases/latest/download/${ASSET}"
  fi
fi

mkdir -p "$INSTALL_DIR" || die "cannot create install directory: $INSTALL_DIR"
[ -w "$INSTALL_DIR" ] || die "install directory is not writable: $INSTALL_DIR"
TARGET="$INSTALL_DIR/$BIN_NAME"
TMP="$(mktemp "$INSTALL_DIR/.zylra-cli.XXXXXX")" || die "cannot create a temporary file in $INSTALL_DIR"
CODE_FILE="$TMP.code"
cleanup() {
  if [ -n "${TMP:-}" ] && [ -e "$TMP" ]; then
    rm -f "$TMP"
  fi
  if [ -n "${CODE_FILE:-}" ] && [ -e "$CODE_FILE" ]; then
    rm -f "$CODE_FILE"
  fi
}
trap cleanup EXIT

if [ -n "$BINARY" ]; then
  printf '  %sInstalling from%s %s\n\n' "$BOLD" "$RESET" "$BINARY"
  cp "$BINARY" "$TMP" || die "cannot copy $BINARY"
else
  if ! download_cli "$URL" "$TMP" "$CODE_FILE"; then
    report_download_failure
  fi
  [ -s "$TMP" ] || die "downloaded file is empty: $URL"
fi

chmod 755 "$TMP" || die "cannot mark the CLI executable"
mv -f "$TMP" "$TARGET" || die "cannot move the CLI into place at $TARGET"
TMP=""

printf 'Installed zylra-cli to %s\n' "$TARGET"
if [ "$OS" = "windows" ]; then
  ZY_NAME="zy.exe"
else
  ZY_NAME="zy"
fi
install_zy "$TARGET" "$INSTALL_DIR/$ZY_NAME" "$BIN_NAME" "$OS"
"$TARGET" --version || true

shell_name="$(basename "${SHELL:-}")"
rc_file=""
path_line=""
case "$shell_name" in
  zsh)
    rc_file="$HOME/.zshrc"
    path_line="export PATH=\"$INSTALL_DIR:\$PATH\""
    ;;
  bash)
    rc_file="$HOME/.bashrc"
    path_line="export PATH=\"$INSTALL_DIR:\$PATH\""
    ;;
  fish)
    rc_file="$HOME/.config/fish/config.fish"
    path_line="fish_add_path \"$INSTALL_DIR\""
    ;;
esac

show_manual_path() {
  printf 'Add %s to your PATH manually:\n' "$INSTALL_DIR"
  case "$shell_name" in
    fish) printf '  fish_add_path "%s"\n' "$INSTALL_DIR" ;;
    *) printf '  export PATH="%s:$PATH"\n' "$INSTALL_DIR" ;;
  esac
}

if [ "$MODIFY_PATH" -eq 0 ]; then
  printf 'Skipped PATH update (--no-modify-path).\n'
  show_manual_path
elif [ -z "$rc_file" ]; then
  printf 'zylra-cli installer: could not detect a supported shell (bash, zsh or fish); PATH was not modified.\n' >&2
  show_manual_path
elif [ -f "$rc_file" ] && [ ! -w "$rc_file" ]; then
  printf 'zylra-cli installer: %s is not writable; PATH was not modified.\n' "$rc_file" >&2
  show_manual_path
elif grep -Fqx -- "$path_line" "$rc_file" 2>/dev/null; then
  printf 'PATH already includes %s in %s\n' "$INSTALL_DIR" "$rc_file"
else
  mkdir -p "$(dirname "$rc_file")" 2>/dev/null || true
  if printf '\n# Added by the zylra-cli installer\n%s\n' "$path_line" >> "$rc_file" 2>/dev/null; then
    printf 'Added %s to PATH in %s\n' "$INSTALL_DIR" "$rc_file"
  else
    printf 'zylra-cli installer: could not write %s; PATH was not modified.\n' "$rc_file" >&2
    show_manual_path
  fi
fi

cat <<'EOF'

zylra-cli is installed separately from the Zylra desktop app.
Use zy to download right away: the desktop app starts automatically.

Next steps:
  zy https://example.com/file.zip
  zy                      paste links interactively
  zy -b https://example.com/file.zip
  zy -f links.txt
  zy ext                  set up the browser extension
  zylra-cli --help

Docs: https://github.com/Aetherdz/zylra/blob/main/docs/cli.md
EOF
