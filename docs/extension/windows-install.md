# Windows installation and managed deployment

Zylra supports Chrome, Edge, Brave, Vivaldi and Firefox on Windows. Opera is
supported through the manual zip load only; no Opera registry key is written
(the `HKCU\Software\Opera Software\Opera Stable\NativeMessagingHosts` location
could not be confirmed against Opera's own documentation, so it is not
promised).

The historical screenshot-led walkthrough of the Zylra 0.6.0 "Not written"
error is at <https://zylra.aether-dz.cv/windows-extension-help/> (Arabic,
Russian, Chinese, French and Hindi under `/ar/`, `/ru/`, `/zh/`, `/fr/`,
`/hi/`).

## Individual users

### Default: manual load (no policy, no administrator rights)

1. Install Zylra and open **Extension** in the sidebar.
2. Press **Install bridge**. Zylra copies `zylra-host.exe` into its per-user
   data folder and writes the native-messaging manifests for every browser it
   finds. The bridge registration needs no administrator rights.
3. Press **Add to browser**. By default Zylra writes **no** policy and asks for
   **no** UAC approval. It extracts the bundled Chromium build into
   `%APPDATA%\app.zylra.desktop\extension-unpacked`, opens the chosen browser's
   extensions page and shows the folder path with **Copy path** and **Show in
   folder** buttons. Turn on **Developer mode**, click **Load unpacked** and
   choose that folder. The unpacked copy stays loaded across restarts.
4. The same action also registers the bridge for the selected browser, so the
   extension can reach the desktop app once loaded.

The published Chromium zip (`zylra-extension-1.0.6-chrome.zip`) is also on the
website and in the release assets for loading by hand at any time.

### Advanced opt-in: force-install policy

Tick **Force-install policy (advanced)** on the Extension page before pressing
**Add to browser** only if you want the system-wide policy:

1. Windows asks for Administrator approval once (UAC). The policy lives under
   `HKLM\Software\Policies\<browser>\ExtensionSettings\dhfhlcilgilbljmnfnoikfedcnmgopmn`;
   `Software\Policies` is owned by Administrators under `HKCU` just as under
   `HKLM`, so a standard process cannot write it. Zylra imports one `.reg`
   file with the pinned id, the signed update URL
   (`https://zylra.aether-dz.cv/extension/updates.xml`) and
   `toolbar_pin: force_pinned`, then reads every value back before reporting
   it as written. Cancelling the prompt leaves the card at **Not written**
   with the reason.
2. On a personal PC that is not joined to Active Directory or Azure AD, not
   MDM-managed and not enrolled in Chrome Enterprise Core, Chrome, Edge and
   Brave deliberately ignore a self-hosted force-install policy. Zylra detects
   that the extension has not appeared, stages the unpacked folder at
   `%APPDATA%\app.zylra.desktop\extension-unpacked` and opens the browser's
   extensions page for the one-time **Load unpacked** step above.
3. On a managed device the policy installs and pins the extension on the next
   browser start; the card shows **Installed · v1.0.6** once the browser
   profile on disk proves it.
4. Press **Remove policy** on the same page to delete the Zylra keys under
   `HKLM\Software\Policies\<browser>\ExtensionSettings\dhfhlcilgilbljmnfnoikfedcnmgopmn`
   (one UAC prompt when elevation is needed). It is idempotent and removes only
   the Zylra extension-id keys, never other browser policies. See
   [`docs/extension/uninstall.md`](uninstall.md) for the full uninstall order.

### Code signing and security suites (Imp 9)

`zylra-host.exe` is currently unsigned. The default manual load needs no
elevation at all; the advanced force-install opt-in performs an elevated
`reg.exe import` into `HKLM\Software\Policies\...`. Consequences:

- SmartScreen or an antivirus suite may warn on first launch or block
  `zylra-host.exe`.
- A security suite or Group Policy can block the elevated registry import; the
  Extension card then reports the `reg.exe` error instead of "written" (D5),
  and the staged **Load unpacked** folder is still prepared.

If a trusted security suite blocks the host or the policy key, add only the
specific Zylra executable or the `HKLM\Software\Policies\...\ExtensionSettings`
key in that product's management console. Zylra never adds antivirus or
firewall exclusions automatically. The bridge itself writes only per-user
`HKCU\Software\<browser>\NativeMessagingHosts` keys and never asks for
administrator rights.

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
  path on Windows as well. Store steps are in
  [`docs/extension/store-submission.md`](store-submission.md).

## Managed fleets

- Chromium: `policy/windows-register.ps1` writes the system-wide `HKLM` policy
  and native host registry key. Chrome, Edge and Brave honor a self-hosted
  force-install policy only on managed devices (Active Directory / Azure AD
  joined, MDM-enrolled or Chrome Enterprise Core), so deploy it through your
  device management or run the script from an elevated shell on those
  machines. On unmanaged PCs the in-app button stages the unpacked folder (or
  extract the published zip) and the user loads it once in developer mode.
  `policy/windows-register.ps1 -Uninstall` clears the managed policy value and
  removes the host keys it created.
- Update manifests (`docs/extension/updates.xml`, `policy/updates.xml`) are
  generated from `extension/release.json` via
  `node scripts/check-extension-release.mjs --write-updates`. That command
  refuses to move them unless the signed CRX for the published version exists
  and its CRX3 header matches `extension/keys/extension-id.json`.
- A signed CRX is packed with `extension/keys/zylra.pem`, which exists locally
  and is gitignored (back it up privately), plus a store or managed deployment
  owner. The previous pinned key was lost and renewed for Zylra 0.9.0 /
  extension 1.0.6; the pinned Chromium id is now
  `dhfhlcilgilbljmnfnoikfedcnmgopmn`, the update manifests use that new
  `appid`, and users still on the old key must reinstall. See
  [`docs/extension/store-submission.md`](store-submission.md).
