#!/usr/bin/env bash
# Registers the Zylra native messaging host for every browser profile that
# belongs to the current user. No administrator rights are needed.
#
#   ./native-host/install.sh                     # build, then install
#   ./native-host/install.sh --host-binary PATH  # install a prebuilt binary
#   ./native-host/install.sh --skip-build        # reuse an existing build
#   ./native-host/install.sh --uninstall
#
# The host binary and the manifests live under the Zylra app-data folder, so the
# registration keeps working after the repository is moved or deleted.

set -euo pipefail

HOST_NAME="com.zylra.bridge"
CHROME_EXTENSION_ID="ddohmgenibpfpkokfihlndlbdmohchip"
EDGE_EXTENSION_ID="copoalgejiimjkgkfbomhcmlpjkipobb"
GECKO_ID="zylra@zylra.app"

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd -- "$script_dir/.." && pwd)"

host_binary=""
skip_build=0
uninstall=0

usage() {
  sed -n '2,12p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --host-binary)
      host_binary="${2:-}"
      shift 2
      ;;
    --skip-build)
      skip_build=1
      shift
      ;;
    --uninstall)
      uninstall=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

case "$(uname -s)" in
  Darwin) platform="macos" ;;
  Linux) platform="linux" ;;
  *)
    echo "This script supports Linux and macOS. On Windows run install.ps1." >&2
    exit 1
    ;;
esac

if [[ "$platform" == "macos" ]]; then
  data_dir="$HOME/Library/Application Support/app.zylra.desktop"
  browser_roots=(
    "$HOME/Library/Application Support/Google/Chrome"
    "$HOME/Library/Application Support/Chromium"
    "$HOME/Library/Application Support/Microsoft Edge"
    "$HOME/Library/Application Support/BraveSoftware/Brave-Browser"
    "$HOME/Library/Application Support/Vivaldi"
    "$HOME/Library/Application Support/com.operasoftware.Opera"
  )
  firefox_roots=("$HOME/Library/Application Support/Mozilla")
else
  data_dir="${XDG_DATA_HOME:-$HOME/.local/share}/app.zylra.desktop"
  browser_roots=(
    "$HOME/.config/google-chrome"
    "$HOME/.config/chromium"
    "$HOME/.config/microsoft-edge"
    "$HOME/.config/BraveSoftware/Brave-Browser"
    "$HOME/.config/vivaldi"
    "$HOME/.config/opera"
  )
  firefox_roots=(
    "$HOME/.mozilla"
    "$HOME/snap/firefox/common/.mozilla"
  )
fi

installed_bin="$data_dir/bin/zylra-host"

unregister() {
  local removed=0
  for root in "${browser_roots[@]}"; do
    local manifest="$root/NativeMessagingHosts/$HOST_NAME.json"
    if [[ -f "$manifest" ]]; then
      rm -f "$manifest"
      removed=$((removed + 1))
    fi
  done
  for root in "${firefox_roots[@]}"; do
    local manifest="$root/native-messaging-hosts/$HOST_NAME.json"
    if [[ -f "$manifest" ]]; then
      rm -f "$manifest"
      removed=$((removed + 1))
    fi
  done
  rm -f "$installed_bin"
  echo "Removed $removed manifest(s) and the installed host binary."
}

if [[ $uninstall -eq 1 ]]; then
  unregister
  exit 0
fi

if [[ -z "$host_binary" ]]; then
  if [[ $skip_build -eq 0 ]]; then
    command -v cargo >/dev/null 2>&1 || {
      echo "cargo was not found. Install Rust, or pass --host-binary PATH." >&2
      exit 1
    }
    echo "Building zylra-host (release)…"
    (cd "$repo_root/native-host" && cargo build --release)
  fi
  target_dir="${CARGO_TARGET_DIR:-$repo_root/native-host/target}"
  host_binary="$target_dir/release/zylra-host"
fi

if [[ ! -x "$host_binary" ]]; then
  echo "Host binary not found or not executable: $host_binary" >&2
  exit 1
fi

mkdir -p "$data_dir/bin"
install -m 0755 "$host_binary" "$installed_bin"
echo "Installed host binary: $installed_bin"

json_escape() {
  printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g'
}

write_chrome_manifest() {
  local dir="$1"
  mkdir -p "$dir"
  cat >"$dir/$HOST_NAME.json" <<JSON
{
  "name": "$HOST_NAME",
  "description": "Zylra desktop downloader bridge",
  "path": "$(json_escape "$installed_bin")",
  "type": "stdio",
  "allowed_origins": [
    "chrome-extension://$CHROME_EXTENSION_ID/",
    "chrome-extension://$EDGE_EXTENSION_ID/"
  ]
}
JSON
}

write_firefox_manifest() {
  local dir="$1"
  mkdir -p "$dir"
  cat >"$dir/$HOST_NAME.json" <<JSON
{
  "name": "$HOST_NAME",
  "description": "Zylra desktop downloader bridge",
  "path": "$(json_escape "$installed_bin")",
  "type": "stdio",
  "allowed_extensions": ["$GECKO_ID"]
}
JSON
}

configured=0
found_chromium=0
for root in "${browser_roots[@]}"; do
  if [[ -d "$root" ]]; then
    write_chrome_manifest "$root/NativeMessagingHosts"
    echo "  Chromium profile: $root"
    configured=$((configured + 1))
    found_chromium=1
  fi
done

if [[ $found_chromium -eq 0 ]]; then
  # Nothing detected yet: register for the two most common locations so a later
  # browser install just works.
  for root in "${browser_roots[@]:0:2}"; do
    write_chrome_manifest "$root/NativeMessagingHosts"
    echo "  Chromium profile (pre-registered): $root"
    configured=$((configured + 1))
  done
fi

for root in "${firefox_roots[@]}"; do
  if [[ -d "$root" ]]; then
    write_firefox_manifest "$root/native-messaging-hosts"
    echo "  Firefox profile: $root"
    configured=$((configured + 1))
  fi
done

echo
if [[ $configured -eq 0 ]]; then
  echo "No browser profile was found. Install a browser and run this script again." >&2
  exit 1
fi
echo "Registered $HOST_NAME for $configured location(s)."
echo "Extension ID (Chromium): chrome-extension://$CHROME_EXTENSION_ID/"
echo "Extension ID (Firefox):  $GECKO_ID"
echo
echo "Next: load the unpacked extension from extension/.output/chrome-mv3 (or the"
echo "Firefox build from extension/.output/firefox-mv3), then open the Zylra icon"
echo "on any page."
