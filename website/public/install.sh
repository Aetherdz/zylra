#!/usr/bin/env bash
# Installs the Zylra desktop app from the latest release.
#
#   curl -fsSL https://zylra.aether-dz.cv/install.sh | bash
#   curl -fsSL https://zylra.aether-dz.cv/install.sh | bash -s -- --version 0.7.0
#
# Linux: downloads the AppImage into ~/.local/bin/zylra (or $ZYLRA_INSTALL_DIR)
# and adds a desktop launcher and icon under ~/.local/share.
# macOS: downloads the DMG and copies Zylra.app to /Applications (or
# ~/Applications when /Applications is not writable).
# Windows: use install.ps1 in PowerShell instead.
#
# On a terminal the installer shows the Zylra wordmark and a sixteen-cell
# transfer bar while the package downloads. Colour is skipped when NO_COLOR
# is set or the output is not a terminal.

set -euo pipefail

REPO="Aetherdz/zylra"
SITE="https://zylra.aether-dz.cv"
VERSION=""
PACKAGE=""
MODIFY_PATH=1
DESKTOP_ENTRY=1

usage() {
  cat <<'EOF'
Install the Zylra desktop app for the current user.

Usage:
  install.sh [options]

Options:
  -v, --version <version>  Install a specific release (for example 0.7.0 or v0.7.0).
  -p, --package <path>     Install a local AppImage (Linux) or DMG (macOS) instead of downloading.
      --no-modify-path     Do not add the install directory to PATH in your shell rc file.
      --no-desktop-entry   Do not create the Linux desktop launcher and icon.
  -h, --help               Show this help and exit.

Environment:
  ZYLRA_INSTALL_DIR        Linux install directory (default: $HOME/.local/bin).
  ZYLRA_APP_DIR            macOS applications directory (default: /Applications, falling back to ~/Applications).
  NO_COLOR                 Disable colour in the installer output.

Published packages: Linux x86_64 AppImage, macOS Apple silicon DMG and Windows x64 installer.
The CLI is installed separately: https://zylra.aether-dz.cv/cli/install.sh
Docs: https://github.com/Aetherdz/zylra/blob/main/docs/install.md
EOF
}

die() {
  printf 'zylra installer: %s\n' "$*" >&2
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
    -p|--package)
      require_value "$1" $#
      PACKAGE="$2"
      shift 2
      ;;
    --package=*)
      PACKAGE="${1#--package=}"
      [ -n "$PACKAGE" ] || die "option --package requires a value (see --help)"
      shift
      ;;
    --no-modify-path)
      MODIFY_PATH=0
      shift
      ;;
    --no-desktop-entry)
      DESKTOP_ENTRY=0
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
TMP=""
CODE_FILE=""
WORK_DIR=""
APP_MOUNT=""

print_banner() {
  local art
  art='  █████ █   █ █     ████   ███
     █  █   █ █     █   █ █   █
    █    █ █  █     ████  █████
   █      █   █     █  █  █   █
  █████   █   █████ █   █ █   █'
  printf '\n%s%s\n%s\n' "$BOLD$ACCENT" "$art" "$RESET"
  printf '  %szylra installer%s  ·  %sEvery site. One downloader.%s\n\n' \
    "$BOLD" "$RESET" "$DIM" "$RESET"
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

download_package() {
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
    if [ -n "${VERSION:-}" ]; then label="v$VERSION"; else label="latest"; fi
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
    printf 'Downloading %s for Zylra\n' "$url"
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
  The release may not publish a package for this platform, or the version tag does not exist.
  Releases: https://github.com/${REPO}/releases
  Try --version <version>, or install a local package with --package <path>."
  elif [ "$code" = "403" ]; then
    die "GitHub returned HTTP 403 for ${URL} (rate limit or blocked request).
  Wait a moment and retry, or install a local package with --package <path>."
  else
    die "could not download ${URL} (curl exit ${status}${code:+, HTTP ${code}})
  Check your network connection, or install a local package with --package <path>."
  fi
}

cleanup() {
  if [ -n "$APP_MOUNT" ] && [ -d "$APP_MOUNT" ]; then
    hdiutil detach "$APP_MOUNT" -quiet 2>/dev/null || true
  fi
  if [ -n "$TMP" ] && [ -e "$TMP" ]; then
    rm -f "$TMP"
  fi
  if [ -n "$CODE_FILE" ] && [ -e "$CODE_FILE" ]; then
    rm -f "$CODE_FILE"
  fi
  if [ -n "$WORK_DIR" ] && [ -e "$WORK_DIR" ]; then
    rm -rf "$WORK_DIR"
  fi
}
trap cleanup EXIT

resolve_version() {
  [ -n "$VERSION" ] && return 0
  local effective="" api_version=""
  effective="$(curl -fsSIL --proto '=https' --tlsv1.2 --retry 2 --max-time 30 \
    -o /dev/null -w '%{url_effective}' "https://github.com/${REPO}/releases/latest" 2>/dev/null || true)"
  effective="${effective%/}"
  case "$effective" in
    */releases/tag/v*)
      VERSION="${effective##*/v}"
      ;;
  esac
  if [ -z "$VERSION" ]; then
    api_version="$(curl -fsSL --proto '=https' --tlsv1.2 --retry 2 --max-time 30 \
      "https://api.github.com/repos/${REPO}/releases/latest" 2>/dev/null \
      | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"v\{0,1\}\([^"]*\)".*/\1/p' | head -n 1 || true)"
    VERSION="$api_version"
  fi
  if [ -z "$VERSION" ]; then
    die "could not resolve the latest Zylra release (GitHub was unreachable). Pass --version <version>."
  fi
  case "$VERSION" in
    *[!0-9A-Za-z._-]*) die "invalid version resolved from GitHub: $VERSION" ;;
  esac
}

update_path_linux() {
  local shell_name rc_file path_line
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
    printf 'zylra installer: could not detect a supported shell (bash, zsh or fish); PATH was not modified.\n' >&2
    show_manual_path
  elif [ -f "$rc_file" ] && [ ! -w "$rc_file" ]; then
    printf 'zylra installer: %s is not writable; PATH was not modified.\n' "$rc_file" >&2
    show_manual_path
  elif grep -Fqx -- "$path_line" "$rc_file" 2>/dev/null; then
    printf 'PATH already includes %s in %s\n' "$INSTALL_DIR" "$rc_file"
  else
    mkdir -p "$(dirname "$rc_file")" 2>/dev/null || true
    if printf '\n# Added by the zylra installer\n%s\n' "$path_line" >> "$rc_file" 2>/dev/null; then
      printf 'Added %s to PATH in %s\n' "$INSTALL_DIR" "$rc_file"
    else
      printf 'zylra installer: could not write %s; PATH was not modified.\n' "$rc_file" >&2
      show_manual_path
    fi
  fi
}

install_linux() {
  mkdir -p "$INSTALL_DIR" || die "cannot create install directory: $INSTALL_DIR"
  [ -w "$INSTALL_DIR" ] || die "install directory is not writable: $INSTALL_DIR"
  TMP="$(mktemp "$INSTALL_DIR/.zylra.XXXXXX")" || die "cannot create a temporary file in $INSTALL_DIR"
  CODE_FILE="$TMP.code"

  if [ -n "$PACKAGE" ]; then
    printf '  %sInstalling from%s %s\n\n' "$BOLD" "$RESET" "$PACKAGE"
    cp "$PACKAGE" "$TMP" || die "cannot copy $PACKAGE"
  else
    if ! download_package "$URL" "$TMP" "$CODE_FILE"; then
      report_download_failure
    fi
    [ -s "$TMP" ] || die "downloaded file is empty: $URL"
  fi

  chmod 755 "$TMP" || die "cannot mark the AppImage executable"
  mv -f "$TMP" "$TARGET" || die "cannot move Zylra into place at $TARGET"
  TMP=""
  printf 'Installed Zylra to %s\n' "$TARGET"

  if [ "$DESKTOP_ENTRY" -eq 1 ]; then
    local data_home apps_dir icon_dir icon_path icon_tmp icon_ref desktop_file exec_path
    data_home="${XDG_DATA_HOME:-$HOME/.local/share}"
    apps_dir="$data_home/applications"
    icon_dir="$data_home/icons/hicolor/512x512/apps"
    icon_path="$icon_dir/zylra.png"
    if mkdir -p "$apps_dir" "$icon_dir" 2>/dev/null; then
      icon_ref="zylra"
      if [ -s "$icon_path" ]; then
        icon_ref="$icon_path"
      fi
      if command -v curl >/dev/null 2>&1; then
        icon_tmp="$icon_dir/.zylra-icon.$$"
        if curl -fsSL --proto '=https' --tlsv1.2 --max-time 30 \
          "$SITE/zylra-icon-512.png" -o "$icon_tmp" 2>/dev/null && [ -s "$icon_tmp" ]; then
          if mv -f "$icon_tmp" "$icon_path" 2>/dev/null; then
            icon_ref="$icon_path"
          else
            rm -f "$icon_tmp"
          fi
        else
          rm -f "$icon_tmp"
        fi
      fi
      desktop_file="$apps_dir/zylra.desktop"
      exec_path="${TARGET//%/%%}"
      cat > "$desktop_file" <<DESKTOP || true
[Desktop Entry]
Type=Application
Name=Zylra
Comment=Every site. One downloader.
Exec="$exec_path"
Icon=$icon_ref
Terminal=false
Categories=Network;FileTransfer;Utility;
Keywords=download;downloader;manager;
StartupNotify=true
DESKTOP
      chmod 644 "$desktop_file" 2>/dev/null || true
      if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "$apps_dir" >/dev/null 2>&1 || true
      fi
      printf 'Desktop launcher: %s\n' "$desktop_file"
    else
      printf 'zylra installer: could not create %s; skipped the desktop launcher.\n' "$apps_dir" >&2
    fi
  else
    printf 'Skipped the desktop launcher (--no-desktop-entry).\n'
  fi

  update_path_linux

  printf '\nZylra is installed. Open it from your applications menu or run:\n  %s\n\n' "$TARGET"
}

install_macos() {
  local dmg app_src app_dir dest candidate
  WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/zylra-install.XXXXXX")" || die "cannot create a temporary directory"
  if [ -n "$PACKAGE" ]; then
    dmg="$WORK_DIR/$(basename "$PACKAGE")"
    printf '  %sInstalling from%s %s\n\n' "$BOLD" "$RESET" "$PACKAGE"
    cp "$PACKAGE" "$dmg" || die "cannot copy $PACKAGE"
  else
    dmg="$WORK_DIR/$ASSET"
    if ! download_package "$URL" "$dmg" "$WORK_DIR/download.code"; then
      report_download_failure
    fi
    [ -s "$dmg" ] || die "downloaded file is empty: $URL"
  fi

  command -v hdiutil >/dev/null 2>&1 || die "hdiutil is required to open the DMG"
  APP_MOUNT="$WORK_DIR/mount"
  mkdir -p "$APP_MOUNT" || die "cannot create a mount point"
  hdiutil attach -nobrowse -readonly -quiet -mountpoint "$APP_MOUNT" "$dmg" || die "cannot mount $dmg"

  app_src=""
  for candidate in "$APP_MOUNT"/*.app; do
    if [ -d "$candidate" ]; then
      app_src="$candidate"
      break
    fi
  done
  [ -n "$app_src" ] || die "no .app bundle found in the DMG"

  app_dir="${ZYLRA_APP_DIR:-/Applications}"
  if [ ! -w "$app_dir" ]; then
    app_dir="$HOME/Applications"
    mkdir -p "$app_dir" || die "cannot create $app_dir"
  fi
  dest="$app_dir/Zylra.app"
  if [ -e "$dest" ]; then
    rm -rf "$dest" || die "cannot replace $dest"
  fi
  if command -v ditto >/dev/null 2>&1; then
    ditto "$app_src" "$dest" || die "cannot copy Zylra.app to $dest"
  else
    cp -R "$app_src" "$dest" || die "cannot copy Zylra.app to $dest"
  fi
  xattr -dr com.apple.quarantine "$dest" 2>/dev/null || true
  hdiutil detach "$APP_MOUNT" -quiet 2>/dev/null || true
  APP_MOUNT=""
  printf 'Installed Zylra to %s\n' "$dest"
  printf '\nOpen Zylra from Applications or with:\n  open "%s"\n\n' "$dest"
}

print_banner

if [ -n "$PACKAGE" ]; then
  [ -f "$PACKAGE" ] || die "package not found: $PACKAGE"
  [ -r "$PACKAGE" ] || die "package is not readable: $PACKAGE"
  [ -s "$PACKAGE" ] || die "package is empty: $PACKAGE"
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
  die "run install.ps1 in PowerShell instead: irm ${SITE}/install.ps1 | iex"
fi

if [ -n "$PACKAGE" ]; then
  :
else
  command -v curl >/dev/null 2>&1 || die "curl is required to download Zylra (or pass --package <path>)"
fi

case "$OS-$ARCH" in
  linux-x86_64)
    INSTALL_DIR="${ZYLRA_INSTALL_DIR:-$HOME/.local/bin}"
    TARGET="$INSTALL_DIR/zylra"
    if [ -z "$PACKAGE" ]; then
      resolve_version
      ASSET="Zylra_${VERSION}_amd64.AppImage"
      URL="https://github.com/${REPO}/releases/download/v${VERSION}/${ASSET}"
    fi
    install_linux
    ;;
  macos-aarch64)
    if [ -z "$PACKAGE" ]; then
      resolve_version
      ASSET="Zylra_${VERSION}_aarch64.dmg"
      URL="https://github.com/${REPO}/releases/download/v${VERSION}/${ASSET}"
    fi
    install_macos
    ;;
  linux-*|macos-*)
    die "unsupported platform: ${OS_RAW} ${ARCH_RAW} (published: Linux x86_64 AppImage and macOS Apple silicon DMG)"
    ;;
  *)
    die "unsupported platform: ${OS_RAW} ${ARCH_RAW} (supported: Linux x86_64, macOS Apple silicon, Windows x64 PowerShell)"
    ;;
esac
