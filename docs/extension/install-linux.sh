#!/usr/bin/env bash
# Installs the Zylra browser extension into every Chromium browser found on
# this machine, then opens the browser. Chrome and Edge refuse an off-store
# .crx unless a policy force-installs it, which is what this does.
#
#   curl -fsSL https://zylra.aether-dz.cv/extension/install-linux.sh | bash
#   curl -fsSL https://zylra.aether-dz.cv/extension/install-linux.sh | bash -s -- --remove
#
# The policy only names the pinned Zylra extension id and its update manifest;
# it cannot install anything else, and --remove deletes the two files again.

set -euo pipefail

EXT_ID="ddohmgenibpfpkokfihlndlbdmohchip"
UPDATE_URL="https://zylra.aether-dz.cv/extension/updates.xml"
FILE_NAME="zylra-extension.json"

read -r -d '' POLICY <<JSON || true
{
  "ExtensionSettings": {
    "${EXT_ID}": {
      "installation_mode": "force_installed",
      "update_url": "${UPDATE_URL}",
      "toolbar_pin": "force_pinned"
    }
  }
}
JSON

remove=0
[[ "${1:-}" == "--remove" ]] && remove=1

# Only touch directories that belong to a browser actually installed here.
dirs=()
if command -v google-chrome >/dev/null 2>&1 || command -v google-chrome-stable >/dev/null 2>&1; then
  dirs+=("/etc/opt/chrome/policies/managed")
fi
if command -v microsoft-edge >/dev/null 2>&1 || command -v microsoft-edge-stable >/dev/null 2>&1; then
  dirs+=("/etc/opt/edge/policies/managed")
fi
if command -v chromium >/dev/null 2>&1 || command -v chromium-browser >/dev/null 2>&1; then
  dirs+=("/etc/chromium/policies/managed")
fi
if command -v brave-browser >/dev/null 2>&1; then
  dirs+=("/etc/brave/policies/managed")
fi

if [[ ${#dirs[@]} -eq 0 ]]; then
  echo "No Chrome, Edge, Chromium or Brave binary found in PATH."
  echo "Install one of them, then run this again."
  exit 1
fi

echo "Browsers found for: ${dirs[*]}"
sudo -v

if [[ $remove -eq 1 ]]; then
  for dir in "${dirs[@]}"; do
    sudo rm -f "$dir/$FILE_NAME"
  done
  echo "Removed the Zylra extension policy. Restart the browser to apply it."
  exit 0
fi

for dir in "${dirs[@]}"; do
  sudo mkdir -p "$dir"
  printf '%s\n' "$POLICY" | sudo tee "$dir/$FILE_NAME" >/dev/null
  sudo chmod 0644 "$dir/$FILE_NAME"
  echo "Wrote $dir/$FILE_NAME"
done

echo
echo "Chrome reads this policy at startup and installs the extension silently."
echo "If the browser is already open, close it and open it again."

launch=""
for candidate in google-chrome google-chrome-stable microsoft-edge microsoft-edge-stable chromium brave-browser; do
  if command -v "$candidate" >/dev/null 2>&1; then
    launch="$candidate"
    break
  fi
done

if pgrep -u "$USER" -f "(chrome|msedge|chromium|brave)" >/dev/null 2>&1; then
  echo "A Chromium browser is running; restart it and the extension will appear."
else
  echo "Opening $launch…"
  setsid "$launch" >/dev/null 2>&1 &
fi

echo
echo "Last step: open Zylra → Extension → Install bridge, so the extension can"
echo "reach the desktop app. Without it the extension loads but cannot download."
