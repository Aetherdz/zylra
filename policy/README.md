# Managed deployment (no store)

The product has two install paths that share the same artifacts:

| Audience | How the extension arrives | How the host is registered |
| --- | --- | --- |
| An individual user | Zylra's **Add to browser** writes the policy for the chosen browser (elevated once on Linux and Windows, a configuration profile on macOS). On unmanaged Windows the app also stages the published zip for `Load unpacked`; the zip works by hand everywhere | Press **Install bridge** on Zylra → **Extension** |
| A managed fleet | Browser policy pushes a signed CRX/XPI | Same in-app button, or a system-wide manifest placed by your software deployment tool |

Nothing on either path requires publishing to a store. Open Zylra →
**Extension** → **Add to browser** to let the desktop app write the policy
itself. On Windows that needs one UAC approval because `Software\Policies` is
owned by Administrators under `HKCU` as well as `HKLM`; Chrome, Edge and Brave
still ignore a self-hosted force-install policy on unmanaged PCs, so the app
unpacks its bundled build into the app data folder and opens the browser's
extensions page for a one-time **Load unpacked**. The commands below are for
headless hosts and managed fleets.

## What a managed deployment needs

1. **A signed CRX packed with the pinned key** — `./scripts/package-extension.sh --crx`
   produces `dist/extension/<version>/zylra-extension-<version>.crx`. Packing
   must use `extension/keys/zylra.pem`, otherwise the extension id changes and
   the native host manifest stops matching.
2. **An HTTPS location** for the CRX, the XPI and `updates.xml`. Zylra hosts
   them at `https://zylra.aether-dz.cv/extension/`, from
   `website/public/extension/` in this repository.
3. **A policy** that names the id. The templates in this folder are the
   canonical copies; the published installers are
   `website/public/extension/install-linux.sh`, `install-windows.ps1` and
   `install-macos.sh`.

### One command for an individual user

The website offers a copy button for these, which is the shortest path that
still works without a store:

```bash
# Linux — writes /etc/opt/{chrome,edge} and /etc/{chromium,brave} policies
curl -fsSL https://zylra.aether-dz.cv/extension/install-linux.sh | bash
curl -fsSL https://zylra.aether-dz.cv/extension/install-linux.sh | bash -s -- --remove
```

```powershell
# Windows — elevated PowerShell (Run as administrator): writes HKLM policy
irm https://zylra.aether-dz.cv/extension/install-windows.ps1 | iex
```

```bash
# macOS — writes and opens a configuration profile
curl -fsSL https://zylra.aether-dz.cv/extension/install-macos.sh | bash
```

Firefox is the exception: a release build installs only a Mozilla-signed XPI,
so the policy path needs an AMO listing or a Developer Edition/ESR image.

### Chromium (Chrome, Edge, Brave, Chromium)

* Linux: copy `chromium-policy.json` to
  `/etc/opt/chrome/policies/managed/zylra.json` (Edge:
  `/etc/opt/edge/policies/managed/zylra.json`, Chromium:
  `/etc/chromium/policies/managed/zylra.json`).
* Windows: run `windows-register.ps1 -UpdateUrl https://…/updates.xml
  -HostBinary C:\Program Files\Zylra\zylra-host.exe` from an elevated shell.
  `install-windows.ps1` does the policy-only equivalent under
  `HKLM\SOFTWARE\Policies\...\ExtensionSettings`.
* macOS: deliver the same JSON as the `ExtensionSettings` key of a
  configuration profile for `com.google.Chrome` (and `com.microsoft.Edge`).

Self-hosted CRX is accepted only because the policy force-installs it; an
off-store CRX installed by hand is rejected by Chrome and Edge. On Windows,
Chrome, Edge and Brave only honor that policy when the PC is domain/Azure AD
joined, MDM-managed or enrolled in Chrome Enterprise Core. On unmanaged PCs,
extract the published Chromium zip and use `<browser>://extensions` →
Developer mode → **Load unpacked** (the in-app button stages the folder).

### Firefox

Copy `firefox-policies.json` to `distribution/policies.json` next to the
`firefox` binary (Windows/Linux) or
`/Applications/Firefox.app/Contents/Resources/distribution/policies.json`.

Firefox release builds only install **signed** XPIs. There is no signed XPI
yet, so `firefox-policies.json` uses `installation_mode: "allowed"` and no
`install_url`; it does not force-install an unsigned add-on. Use the temporary
add-on path on `about:debugging` for individual users (see
`docs/extension/windows-install.md`). A forced policy install would need an AMO
listing or Mozilla-signed XPI — or a Firefox Developer Edition/ESR image with
`xpiforceresigned` disabled.

## System-wide native host (optional)

When the host binary lives in a shared location, skip the in-app copy and place
a manifest instead:

* Chromium on Linux: `/etc/opt/chrome/native-messaging-hosts/com.zylra.bridge.json`
  using `linux-native-host.json` with the real binary path.
* Chromium on macOS:
  `/Library/Google/Chrome/NativeMessagingHosts/com.zylra.bridge.json`.
* Chromium on Windows: registry
  `HKLM\SOFTWARE\Google\Chrome\NativeMessagingHosts\com.zylra.bridge` with the
  manifest path as the default value (`windows-register.ps1` does this).
* Firefox: `/usr/lib/mozilla/native-messaging-hosts/com.zylra.bridge.json` with
  `allowed_extensions: ["zylra@zylra.app"]` instead of `allowed_origins`.
* Chromium manifests allow both the pinned CRX id and the Edge Add-ons store
  id (`copoalgejiimjkgkfbomhcmlpjkipobb`), so an Edge store install reaches the
  same native host.

The in-app button still wins when present: it copies the binary into the user's
app-data folder and writes user-level manifests, which is what a non-managed
machine needs.

## Verifying a rollout

1. Open `chrome://policy` and confirm `ExtensionSettings` is applied without
   errors, and the extension shows as installed by policy.
2. Open the extension popup: it should show the video title, not
   "Zylra desktop app not found".
3. Press **Install bridge** once per machine (or ship the system manifest), then
   reload the popup.
4. Zylra → **Extension** shows **Connected** while a browser is attached, plus the
   private channel path for diagnostics.
