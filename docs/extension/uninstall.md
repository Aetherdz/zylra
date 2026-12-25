# Uninstalling the browser extension

Uninstalling the Zylra desktop app does **not** automatically remove the
browser extension or a force-install policy that was opted into. Remove those
first, then uninstall the app.

The default **Add to browser** path writes no system policy. If you never
ticked **Force-install policy (advanced)** on Zylra → **Extension**, skip step
1.

## 1. Remove the policy (only if you opted in)

Open Zylra → **Extension** and press **Remove policy** (Arabic: إزالة السياسة)
before uninstalling the app. The action is idempotent: missing policy files or
keys are reported as absent, and it only deletes Zylra policy files/keys named
after this extension, never other browser policies or extensions.

- **Linux:** removes `zylra-extension.json` from the policy directories of
  detected Chromium browsers, including `/etc/opt/chrome/policies/managed`,
  `/etc/chromium/policies/managed`, `/etc/opt/edge/policies/managed`,
  `/etc/brave/policies/managed` and `/etc/opt/vivaldi/policies/managed` (plus
  alternate/snap directories when present). If a file is root-owned, Zylra asks
  once through `pkexec`. The website script
  `install-linux.sh --remove` removes the same policy file from the browsers it
  detects:
  `curl -fsSL https://zylra.aether-dz.cv/extension/install-linux.sh | bash -s -- --remove`.
- **Windows:** deletes
  `HKLM\Software\Policies\<browser>\ExtensionSettings\ddohmgenibpfpkokfihlndlbdmohchip`
  for Chrome, Edge, Brave, Vivaldi and Chromium when present, using one
  elevated `reg delete` (UAC). The website script
  `docs/extension/install-windows.ps1 -Remove` removes the same extension-id
  keys. `policy/windows-register.ps1 -Uninstall` is the managed-deployment
  counterpart: it clears the `ExtensionSettings` value in the Chrome, Edge,
  Chromium and Brave policy roots and removes native-host registry keys; review
  it before running on a machine that has other browser policies.
- **macOS:** deletes the staged profile file
  `<app-data>/zylra-extension.mobileconfig`. A configuration profile that was
  already installed must be removed manually from **System Settings → Privacy &
  Security → Profiles**. The website script `install-macos.sh --remove` tries
  `profiles remove -identifier app.zylra.extension`.
- **Firefox:** no policy is written by Zylra. Remove any
  `distribution/policies.json` entry you deployed separately.

## 2. Remove the extension from the browser

- Chromium browsers: open the browser's extensions page (`chrome://extensions`,
  `edge://extensions`, `brave://extensions`, `vivaldi://extensions`, or
  `chromium://extensions`), then remove Zylra.
- Firefox: open `about:addons` and remove Zylra. Temporary add-ons loaded from
  `about:debugging` disappear when Firefox exits.

If a force-install policy is still present, the extension can reappear on the
next browser start; complete step 1 first.

## 3. Remove native-host registrations and staged files

The Zylra app data directory is named `app.zylra.desktop`:

- Windows: `%APPDATA%\app.zylra.desktop`
- Linux: `${XDG_DATA_HOME:-$HOME/.local/share}/app.zylra.desktop`
- macOS: `~/Library/Application Support/app.zylra.desktop`

Remove:

- Staged unpacked extension: `<app-data>/extension-unpacked`.
- Host copy: `<app-data>/bin/zylra-host` (`zylra-host.exe` on Windows).
- Per-user native messaging manifests and registry values:
  - Linux/macOS: `NativeMessagingHosts/com.zylra.bridge.json` under each
    Chromium profile and `native-messaging-hosts/com.zylra.bridge.json` under
    each Firefox profile (including Snap/Flatpak profile paths); see
    `extension/README.md` for the install layout.
  - Windows: the manifests are
    `<app-data>\native-messaging\com.zylra.bridge.chromium.json` and
    `com.zylra.bridge.firefox.json`; the `HKCU\Software\<browser>\NativeMessagingHosts\com.zylra.bridge`
    registry values point at them.
- System-wide manifests deployed by your software tooling, such as
  `/etc/opt/chrome/native-messaging-hosts/com.zylra.bridge.json`,
  `/Library/Google/Chrome/NativeMessagingHosts/com.zylra.bridge.json`, the
  `HKLM\SOFTWARE\...\NativeMessagingHosts\com.zylra.bridge` keys and
  `/usr/lib/mozilla/native-messaging-hosts/com.zylra.bridge.json`. The full list
  is in [`policy/README.md`](../../policy/README.md).
- The managed Windows script's files when it was used:
  `HKLM\SOFTWARE\<browser>\NativeMessagingHosts\com.zylra.bridge` and
  `%ProgramData%\Zylra\com.zylra.bridge.json` (removed by
  `policy/windows-register.ps1 -Uninstall`).

Finally, uninstall Zylra. Deleting the app data directory afterwards also
removes staged files, the bridge token, settings, history and the local
database, if you do not want to keep them.
