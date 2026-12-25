# Browser extension policy and managed deployment (no store)

The product has three install paths that share the same artifacts:

| Audience | How the extension arrives | How the host is registered |
| --- | --- | --- |
| An individual user (default) | Zylra → **Extension** → **Add to browser** writes **no** policy. The app stages the bundled Chromium build under `<app-data>/extension-unpacked` and opens the chosen browser's extensions page for a one-time **Load unpacked**. No admin rights are requested. | Same in-app action registers the bridge for that browser, or press **Install bridge** for every browser |
| An individual user opting into a policy | Tick **Force-install policy (advanced)** first. The app writes the policy for the chosen browser (Linux: `zylra-extension.json` in browser policy dirs, may ask `pkexec`; Windows: `HKLM\Software\Policies\<browser>\ExtensionSettings\<id>` through one UAC prompt; macOS: a staged `.mobileconfig` profile requiring manual approval). | Press **Install bridge** on Zylra → **Extension** |
| A managed fleet | Browser policy pushes a signed CRX/XPI | Same in-app button, or a system-wide manifest placed by your software deployment tool |

Nothing on any path requires publishing to a store. The default individual
path is manual loading; the force-install policy is an explicit advanced
opt-in, and **Remove policy** removes the policy files/keys Zylra wrote
(idempotent; only Zylra policy targets, never other browser policies).

The policy itself names only the pinned extension id and the update manifest:

```json
{
  "ExtensionSettings": {
    "ddohmgenibpfpkokfihlndlbdmohchip": {
      "installation_mode": "force_installed",
      "update_url": "https://zylra.aether-dz.cv/extension/updates.xml",
      "toolbar_pin": "force_pinned"
    }
  }
}
```

Chrome, Edge and Brave still ignore a self-hosted force-install policy on
unmanaged PCs (not joined to Active Directory/Azure AD, not MDM-managed, not
enrolled in Chrome Enterprise Core). Even after opting in, the app stages the
bundled build under `<app-data>/extension-unpacked` and opens the extensions
page so the user can load it manually when the policy is not picked up.

## Removing a force-install policy

Press **Remove policy** on Zylra → **Extension** before uninstalling the app:

- Linux: removes `zylra-extension.json` from the policy directories of detected
  Chromium browsers (elevated through `pkexec` if root-owned).
- Windows: deletes the Zylra
  `HKLM\Software\Policies\<browser>\ExtensionSettings\ddohmgenibpfpkokfihlndlbdmohchip`
  keys for Chrome, Edge, Brave, Vivaldi and Chromium through one elevated
  command (UAC) when present.
- macOS: removes the staged `<app-data>/zylra-extension.mobileconfig`. If the
  configuration profile was installed, remove it manually in **System Settings
  → Privacy & Security → Profiles**.

The website policy scripts also support removal: `install-linux.sh --remove`,
`install-windows.ps1 -Remove`, `install-macos.sh --remove`, and
`windows-register.ps1 -Uninstall` for the managed deployment. See
[`docs/extension/uninstall.md`](../docs/extension/uninstall.md) for the full
sequence, including native host cleanup.

## What a managed deployment needs

1. **A signed CRX packed with the pinned key** — `./scripts/package-extension.sh --crx`
   produces `dist/extension/<version>/zylra-extension-<version>.crx`. Packing
   must use `extension/keys/zylra.pem`, otherwise the extension id changes and
   the native host manifest stops matching. The private key is gitignored and
   not present in this checkout; store/managed signing is an owner action.
2. **An HTTPS location** for the CRX, the XPI and `updates.xml`. Zylra hosts
   them at `https://zylra.aether-dz.cv/extension/`, from
   `website/public/extension/` in this repository.
3. **A policy** that names the id. The templates in this folder are the
   canonical copies; the published installers are
   `website/public/extension/install-linux.sh`, `install-windows.ps1` and
   `install-macos.sh`.

### Scripts for an individual or headless user

These published scripts write the same force-install policy. They are for
managed/headless machines or users who want the force-install path without the
in-app checkbox; they are not the default **Add to browser** behavior.

```bash
# Linux — writes /etc/opt/{chrome,edge} and /etc/{chromium,brave} policies
curl -fsSL https://zylra.aether-dz.cv/extension/install-linux.sh | bash
curl -fsSL https://zylra.aether-dz.cv/extension/install-linux.sh | bash -s -- --remove
```

```powershell
# Windows — elevated PowerShell (Run as administrator): writes HKLM policy
irm https://zylra.aether-dz.cv/extension/install-windows.ps1 | iex
# Remove the Zylra policy keys:
# powershell -ExecutionPolicy Bypass -File install-windows.ps1 -Remove
```

```bash
# macOS — writes and opens a configuration profile
curl -fsSL https://zylra.aether-dz.cv/extension/install-macos.sh | bash
# Remove the profile (identifier app.zylra.extension):
# bash install-macos.sh --remove
```

Firefox is the exception: a release build installs only a Mozilla-signed XPI,
so the policy path needs an AMO listing or a Developer Edition/ESR image. For
individual users without an AMO listing, the temporary add-on path
(`about:debugging`) remains.

### Chromium (Chrome, Edge, Brave, Vivaldi, Chromium)

* Linux: copy `chromium-policy.json` to
  `/etc/opt/chrome/policies/managed/zylra.json` (Edge:
  `/etc/opt/edge/policies/managed/zylra.json`, Chromium:
  `/etc/chromium/policies/managed/zylra.json`, Brave:
  `/etc/brave/policies/managed/zylra.json`, Vivaldi:
  `/etc/opt/vivaldi/policies/managed/zylra.json`). The published
  `install-linux.sh` covers Chrome, Edge, Chromium and Brave; the in-app policy
  write uses `zylra-extension.json` in the detected browser's directories.
* Windows: run `windows-register.ps1 -UpdateUrl https://…/updates.xml
  -HostBinary C:\Program Files\Zylra\zylra-host.exe` from an elevated shell.
  `install-windows.ps1` does the policy-only equivalent under
  `HKLM\SOFTWARE\Policies\...\ExtensionSettings` for Chrome, Edge, Brave,
  Vivaldi and Chromium. `windows-register.ps1 -Uninstall` removes the
  `ExtensionSettings` value it manages and its native-host keys.
* macOS: deliver the same JSON as the `ExtensionSettings` key of a
  configuration profile for `com.google.Chrome` (and `com.microsoft.Edge`,
  `com.brave.Browser`, `com.vivaldi.Vivaldi`).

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
`xpiforceresigned` disabled. Store submission steps are in
[`docs/extension/store-submission.md`](../docs/extension/store-submission.md).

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
