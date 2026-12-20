#!/usr/bin/env bash
# Installs the Zylra browser extension for Chrome, Edge and Brave on macOS.
#
# Chrome on macOS reads policies only from a configuration profile, so this
# script writes one and opens it. macOS then asks you to approve the profile in
# System Settings; after that the browser installs the extension on next start.
#
#   bash install-macos.sh            # install the profile
#   bash install-macos.sh --remove   # remove it again
#
# An off-store .crx is rejected unless a profile force-installs it; this is
# that profile, and it names only the pinned Zylra extension id.

set -euo pipefail

EXT_ID="ddohmgenibpfpkokfihlndlbdmohchip"
UPDATE_URL="https://zylra.aether-dz.cv/extension/updates.xml"
PROFILE_ID="app.zylra.extension"
OUT="${TMPDIR:-/tmp}/zylra-extension.mobileconfig"

uuid() { uuidgen 2>/dev/null || python3 -c "import uuid;print(uuid.uuid4())"; }

if [[ "${1:-}" == "--remove" ]]; then
  if sudo profiles remove -identifier "$PROFILE_ID" 2>/dev/null; then
    echo "Removed the Zylra profile. Restart the browser."
  else
    echo "No profile named $PROFILE_ID is installed."
    echo "If one is listed under System Settings → General → Device Management, remove it there."
  fi
  exit 0
fi

payload() {
  local browser="$1" domain="$2" uuid
  uuid="$(uuid)"
  cat <<XML
    <dict>
      <key>PayloadType</key><string>com.apple.ManagedClient.preferences</string>
      <key>PayloadIdentifier</key><string>${PROFILE_ID}.${browser}</string>
      <key>PayloadUUID</key><string>${uuid}</string>
      <key>PayloadVersion</key><integer>1</integer>
      <key>PayloadDisplayName</key><string>Zylra extension for ${browser}</string>
      <key>PayloadContent</key>
      <dict>
        <key>${domain}</key>
        <dict>
          <key>Forced</key>
          <array>
            <dict>
              <key>mcx_preference_settings</key>
              <dict>
                <key>ExtensionSettings</key>
                <dict>
                  <key>${EXT_ID}</key>
                  <dict>
                    <key>installation_mode</key><string>force_installed</string>
                    <key>update_url</key><string>${UPDATE_URL}</string>
                    <key>toolbar_pin</key><string>force_pinned</string>
                  </dict>
                </dict>
              </dict>
            </dict>
          </array>
        </dict>
      </dict>
    </dict>
XML
}

cat >"$OUT" <<XML
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>PayloadType</key><string>Configuration</string>
  <key>PayloadIdentifier</key><string>${PROFILE_ID}</string>
  <key>PayloadUUID</key><string>$(uuid)</string>
  <key>PayloadVersion</key><integer>1</integer>
  <key>PayloadDisplayName</key><string>Zylra browser extension</string>
  <key>PayloadOrganization</key><string>Zylra</string>
  <key>PayloadDescription</key><string>Installs the Zylra extension in Chrome, Edge and Brave.</string>
  <key>PayloadContent</key>
  <array>
$(payload chrome com.google.Chrome)
$(payload edge com.microsoft.Edge)
$(payload brave com.brave.Browser)
  </array>
</dict>
</plist>
XML

command -v plutil >/dev/null 2>&1 && plutil -lint "$OUT" >/dev/null

echo "Profile written to $OUT"
echo "Opening it. Approve it in System Settings → General → Device Management,"
echo "then quit and reopen the browser."
command -v open >/dev/null 2>&1 && open "$OUT"

echo
echo "Last step: open Zylra → Extension → Install bridge, so the extension can"
echo "reach the desktop app. Without it the extension loads but cannot download."
