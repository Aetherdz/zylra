#!/usr/bin/env bash
# Installs zylra-cli, the command-line client for the Zylra desktop app.
#
#   curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash
#   curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash -s -- --version 0.7.0
#
# The CLI is installed separately from the desktop app into
# $ZYLRA_INSTALL_DIR (default: ~/.zylra/bin). It talks to the running app
# over the local bridge, so the desktop app must be running (or the CLI can
# start it with --launch).

set -euo pipefail

REPO="Aetherdz/zylra"
INSTALL_DIR="${ZYLRA_INSTALL_DIR:-$HOME/.zylra/bin}"
VERSION=""
BINARY=""
MODIFY_PATH=1

usage() {
  cat <<'EOF'
Install zylra-cli, the Zylra desktop app's command-line client.

Usage:
  install.sh [options]

Options:
  -v, --version <version>  Install a specific release (for example 0.7.0 or v0.7.0).
  -b, --binary <path>      Install a local zylra-cli binary instead of downloading.
      --no-modify-path     Do not add the install directory to PATH in your shell rc file.
  -h, --help               Show this help and exit.

Environment:
  ZYLRA_INSTALL_DIR        Install directory (default: $HOME/.zylra/bin).

The binary is installed as zylra-cli (zylra-cli.exe in Windows shells).
The desktop app must be running, or pass --launch to start it:
  zylra-cli --help
  zylra-cli add https://example.com/file.zip
  zylra-cli --launch add https://example.com/file.zip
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
cleanup() {
  if [ -n "${TMP:-}" ] && [ -e "$TMP" ]; then
    rm -f "$TMP"
  fi
}
trap cleanup EXIT

if [ -n "$BINARY" ]; then
  cp "$BINARY" "$TMP" || die "cannot copy $BINARY"
else
  printf 'Downloading %s\n' "$URL"
  if ! curl -fsSL --proto '=https' --tlsv1.2 --retry 2 -o "$TMP" "$URL"; then
    die "download failed: $URL"
  fi
  [ -s "$TMP" ] || die "downloaded file is empty: $URL"
fi

chmod 755 "$TMP" || die "cannot mark the CLI executable"
mv -f "$TMP" "$TARGET" || die "cannot move the CLI into place at $TARGET"
TMP=""

printf 'Installed zylra-cli to %s\n' "$TARGET"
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
The desktop app must be running, or pass --launch to let the CLI start it.

Next steps:
  zylra-cli --help
  zylra-cli add https://example.com/file.zip
  zylra-cli --json list
  zylra-cli --launch add https://example.com/file.zip
  zylra-cli status 1

Docs: https://github.com/Aetherdz/zylra/blob/main/docs/cli.md
EOF
