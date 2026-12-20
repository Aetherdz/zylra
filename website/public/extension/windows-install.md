# Windows installation and managed deployment

Zylra supports Chrome, Edge, Brave, Vivaldi and Firefox on Windows. Opera is
supported through the manual zip load only; no Opera registry key is written
(the `HKCU\Software\Opera Software\Opera Stable\NativeMessagingHosts` location
could not be confirmed against Opera's own documentation, so it is not
promised).

The screenshot-led walkthrough of the Zylra 0.6.0 "Not written" error and this
fix is at <https://zylra.aether-dz.cv/windows-extension-help/> (Arabic, Russian,
Chinese, French and Hindi under `/ar/`, `/ru/`, `/zh/`, `/fr/`, `/hi/`).

## Individual users

1. Install Zylra and open **Extension** in the sidebar.
2. Press **Install bridge**. Zylra copies `zylra-host.exe` into its per-user
   data folder and writes the native-messaging manifest for every browser it
   finds. The bridge registration needs no administrator rights.
3. Press **Add to browser** on the Extension card. Windows asks for
   Administrator approval once (UAC). The browser policy lives under
   `HKLM\Software\Policies\<browser>\ExtensionSettings\<id>`;
   `Software\Policies` is owned by Administrators under `HKCU` just as under
   `HKLM`, so a standard process cannot write it. Zylra imports one `.reg`
   file with the pinned id, the signed update URL and
   `toolbar_pin: force_pinned`, then reads every value back before reporting
   it as written. Cancelling the prompt leaves the card at **Not written**
   with the reason.
4. On a personal PC that is not joined to Active Directory or Azure AD, not
   MDM-managed and not enrolled in Chrome Enterprise Core, Chrome, Edge and
   Brave deliberately ignore a self-hosted force-install policy. Zylra detects
   that the extension has not appeared, extracts the bundled Chromium build
   into its app data folder (`%APPDATA%\app.zylra.desktop\extension-unpacked`)
   and opens the browser's extensions page. Turn on **Developer mode**, click
   **Load unpacked** and choose that folder — the card shows the path with
   **Copy path** and **Show in folder** buttons. This needs no administrator
   rights and the unpacked copy stays loaded across restarts.
5. On a managed device the policy installs and pins the extension on the next
   browser start; the card shows **Installed · v1.0.5** once the browser
   profile on disk proves it.

The published Chromium zip (`zylra-extension-1.0.5-chrome.zip`) is also on the
website and in the release assets for loading by hand at any time.

### Code signing and security suites (Imp 9)

`zylra-host.exe` is currently unsigned, and the policy write is an elevated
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
  path on Windows as well.

## Managed fleets

- Chromium: `policy/windows-register.ps1` writes the system-wide `HKLM` policy
  and native host registry key. Chrome, Edge and Brave honor a self-hosted
  force-install policy only on managed devices (Active Directory / Azure AD
  joined, MDM-enrolled or Chrome Enterprise Core), so deploy it through your
  device management or run the script from an elevated shell on those
  machines. On unmanaged PCs the in-app button stages the unpacked folder (or
  extract the published zip) and the user loads it once in developer mode.
- Update manifests (`docs/extension/updates.xml`, `policy/updates.xml`) are
  generated from `extension/release.json` via
  `node scripts/check-extension-release.mjs --write-updates`. That command
  refuses to move them unless the signed CRX for the published version exists
  and its CRX3 header matches `extension/keys/extension-id.json`.
