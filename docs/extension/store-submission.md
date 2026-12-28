# Store packages and submission

The browser extension can be distributed without a store: the Zylra desktop
app stages the bundled Chromium build for **Load unpacked** by default, and
managed fleets use the policy templates in [`policy/README.md`](../../policy/README.md).
Store packages are optional, and **uploading or publishing is a manual owner
action**: nothing in this repository or its scripts uploads to a store.

## Versions and artifacts

- Source and published version: **1.0.6** (`extension/package.json`,
  `extension/release.json` `source` and `published`). The update manifests
  advertise 1.0.6 and the signed 1.0.6 CRX is published. `source` may run ahead
  of `published` while a later release is being prepared; the update manifests
  always advertise `published`.
- Build and package with `./scripts/package-extension.sh` (or `npm run zip`
  from `extension/`). The build runs `npx wxt zip` and
  `npx wxt zip -b firefox --mv3`.

  Output under `dist/extension/1.0.6/`:

  - `zylra-extension-1.0.6-chrome.zip` — Chromium MV3 package (Chrome, Edge,
    Brave, Opera, Vivaldi, Chromium)
  - `zylra-extension-1.0.6-firefox.zip` — Firefox MV3 package (Firefox 121+)
  - `zylra-host-<os>-<arch>`, `policy/`, `README.txt`, `SHA256SUMS.txt`

- `--crx` additionally packs a signed `zylra-extension-<version>.crx` with the
  private key `extension/keys/zylra.pem` and `scripts/pack-crx3.mjs`. `--release`
  requires that key and a verified CRX3 signature, copies the CRX and both zips
  into `docs/extension/` and `website/public/extension/`, updates
  `extension/release.json` `published`, and rewrites the update manifests.
- A real signed CRX is packed with `extension/keys/zylra.pem`, which exists
  locally and is gitignored. Keep a backup outside the repository: the public
  half is in `extension/keys/extension-id.json` and pins the Chromium id
  `dhfhlcilgilbljmnfnoikfedcnmgopmn`. The previous pinned key was lost and
  renewed for Zylra 0.9.0 / extension 1.0.6, so the update-manifest `appid` and
  native-host `allowed_origins` changed; users still on the old key must
  reinstall the extension. A signed XPI is produced by Mozilla AMO after
  upload; store accounts are required for either store.
- Release consistency guard:

  ```bash
  node scripts/check-extension-release.mjs
  node scripts/check-extension-release.mjs --write-updates
  ```

  The plain check validates version agreement, update manifests, the published
  CRX against the pinned id, and the published zips. `--write-updates` only
  rewrites `updates.xml` (three copies) when `published == source` and a
  matching signed CRX exists.

## Chrome Web Store (Chromium package)

1. In the Chrome Web Store developer dashboard, create the item and upload
   `dist/extension/1.0.6/zylra-extension-1.0.6-chrome.zip`.
2. Fill in **Privacy practices** and permission justifications:
   - `nativeMessaging` — talks only to the local Zylra native host
     `com.zylra.bridge`, which is installed by the Zylra desktop app (or by the
     app's **Install bridge** button / system manifest). No remote server is
     involved.
   - `contextMenus` — adds page, video and link actions to the browser context
     menu.
   - `activeTab` — reads the current page URL/title only after the user invokes
     the extension (popup, context menu or keyboard shortcut).
   - `scripting` — injects a self-contained reader into the already-open
     TikTok tab after that same user gesture to find the active reel link on
     feed/profile pages. No host permissions, no remote code, no page data
     leaves the device.
   - `storage` — stores extension preferences, recent items and a short-lived
     probe cache locally.
   - `notifications` — reports job status, capture prompts and errors.
   - `alarms` — periodic passive re-handshake with the local host (one-minute
     alarm); no network traffic.
   - Optional `downloads`, `cookies` and `http://*/*` / `https://*/*` host
     permissions are requested **only when the user enables browser capture**
     in the extension options. They are not requested at install time; capture
     metadata is sent to the local desktop app and cookies stay in its memory.
   Single-purpose description: send the page or video being viewed to the local
   Zylra desktop downloader, with optional browser capture for that purpose.
3. Add listing assets (screenshots, icon, description) and localized copy
   matching `extension/public/_locales/`.
4. Reviewer notes: the extension is local-only, makes no direct internet
   requests, and requires the Zylra desktop app plus its native messaging host
   (`com.zylra.bridge`). Firefox users get a separate AMO package; Chromium
   and Edge share the Chromium package. Opera is loaded manually from the zip.
5. Submit for review. After approval, the owner publishes the item, then records
   (copies) the listing URL and update URL for release notes and store
   references. Store installs update through the store; the self-hosted
   `https://zylra.aether-dz.cv/extension/updates.xml` remains for policy/managed
   deployments.

Notes:

- Native host manifests allow both the pinned Chromium id
  (`dhfhlcilgilbljmnfnoikfedcnmgopmn`) and the Edge Add-ons id
  (`copoalgejiimjkgkfbomhcmlpjkipobb`).
- Do not upload generated `dist/` files or bump versions without re-running
  `node scripts/check-extension-release.mjs`.

## Firefox Add-ons (AMO)

1. In the AMO developer hub, upload
   `dist/extension/1.0.6/zylra-extension-1.0.6-firefox.zip`.
2. Confirm the manifest metadata:
   - Gecko id: `zylra@zylra.app`
   - `strict_min_version`: `121.0`
   - `browser_specific_settings.gecko.data_collection_permissions.required`:
     `["none"]`
   - No `key` in the Firefox manifest; the id comes from `gecko.id`.
3. Permissions and review notes:
   - Base permissions match Chromium (`nativeMessaging`, `contextMenus`,
     `activeTab`, `scripting`, `storage`, `notifications`, `alarms`).
   - Optional permissions `downloads`, `cookies`, `http://*/*` and
     `https://*/*` are requested only when browser capture is enabled (host
     patterns sit in `optional_permissions` on Firefox for compatibility with
     older versions).
   - The native messaging host `com.zylra.bridge` is installed by the Zylra
     desktop app. Its Firefox manifest uses `allowed_extensions:
     ["zylra@zylra.app"]`; see `policy/README.md` for manifest locations.
4. Complete the listing and submit for review. AMO signs the add-on and
   produces the distributable XPI. For managed deployment, install that signed
   XPI (`install_url` in a Firefox `ExtensionSettings` policy) or use the AMO
   listing; see `policy/README.md` and `policy/firefox-policies.json`.
5. Firefox release builds only install Mozilla-signed add-ons, so before an AMO
   listing exists (or for individual users not using AMO) the temporary add-on
   path on `about:debugging` remains. A temporary add-on is removed when Firefox
   exits.

## Ownership and uninstall

- The repository owner owns both store accounts, uploads the packages, answers
  store review questions and publishes the listings. Keep `extension/keys/zylra.pem`
  backed up privately (it is gitignored); losing it changes the Chromium id and
  breaks existing native host manifests.
- Uninstalling the desktop app does not remove the browser extension or an
  installed policy. See [`docs/extension/uninstall.md`](uninstall.md).
