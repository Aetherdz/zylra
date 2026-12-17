# Windows installation and managed deployment

Zylra supports Chrome, Edge, Brave, Vivaldi and Firefox on Windows. Opera is
supported through the manual zip load only; no Opera registry key is written
(the `HKCU\Software\Opera Software\Opera Stable\NativeMessagingHosts` location
could not be confirmed against Opera's own documentation, so it is not
promised).

## Individual users

1. Install Zylra and open **Extension** in the sidebar.
2. Press **Install bridge**. Zylra copies `zylra-host.exe` into its per-user
   data folder and writes the native-messaging manifest for every browser it
   finds. No administrator rights are needed.
3. Load the Chromium zip from the release page via `chrome://extensions` →
   Developer mode → **Load unpacked** (or install the signed CRX through the
   policy below).

### Code signing and security suites (Imp 9)

`zylra-host.exe` is currently unsigned, and the in-app policy path writes a
per-user `ExtensionSettings` value that some endpoint-security products treat
as suspicious. Consequences:

- SmartScreen or an antivirus suite may warn on first launch or block
  `zylra-host.exe`.
- A security suite can block the policy registry write; the Extension card then
  reports the `reg.exe` error instead of "written" (D5).

If a trusted security suite blocks the host or the policy key, add only the
specific Zylra executable or the `HKCU\Software\Policies\...\ExtensionSettings`
key in that product's management console. Zylra never adds antivirus or
firewall exclusions automatically and never asks for administrator rights for
per-user registration.

## Firefox stays manual (Imp 1)

There is no Mozilla-signed XPI release yet. Firefox release builds only install
signed XPIs through policy, so:

- Individual users load the Firefox zip through `about:debugging#/runtime/this-firefox`
  → **Load Temporary Add-on** → select `manifest.json` inside the extracted
  Firefox zip. Temporary add-ons are removed when Firefox exits.
- `policy/firefox-policies.json` deliberately uses `installation_mode: allowed`
  and no `install_url`; it does not force-install an unsigned XPI.
- A permanent, policy-installable Firefox release needs either an AMO listing
  or a Mozilla-signed XPI; until then managed fleets use the temporary add-on
  path on Windows as well.

## Managed fleets

- Chromium: `policy/windows-register.ps1` writes the system-wide `HKLM` policy
  and native host registry key. On unmanaged Windows machines without Active
  Directory / Azure AD join or Chrome Enterprise Core enrollment, Chrome's
  documentation limits force-installing off-store extensions, so the per-user
  in-app path is the reliable route there.
- Update manifests (`docs/extension/updates.xml`, `policy/updates.xml`) are
  generated from `extension/release.json` via
  `node scripts/check-extension-release.mjs --write-updates`. That command
  refuses to move them unless the signed CRX for the published version exists
  and its CRX3 header matches `extension/keys/extension-id.json`.
