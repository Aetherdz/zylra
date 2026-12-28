# Zylra browser extension

## الخلاصة (عربي)

- إضافة متصفح كاملة بـ WXT + TypeScript لكروم وإيدج وبرايف وأوبرا وفيفالدي وفايرفوكس، بواجهة بست لغات منها العربية (RTL)، ويختار المستخدم لغتها من النافذة المنبثقة أو الإعدادات أو شاشة البداية.
- الإضافة لا تنزّل شيئًا بنفسها: ترسل ما تشاهده إلى تطبيق زيلرا المكتبي عبر Native Messaging، ثم قناة محلية خاصة داخل الجهاز، والتطبيق ينزّل بمحركه الحالي.
- جسر IPC داخل Tauri: سوكِت يونكس (0600) على لينكس/ماك، أنبوب مسمّى على ويندوز، ومصادقة برمز 64 حرفًا تُقارن بزمن ثابت.
- `zylra-host` برنامج وسيط صغير يمرّر المغلفات فقط، ويشغّل التطبيق إن كان مغلقًا، ولا يبني أوامر ولا يفتح shell.
- زر «تثبيت الجسر» داخل الإعدادات ينسخ ملف الجسر ويسجّله في كل المتصفحات المكتشفة: بلا طرفية وبلا صلاحيات مدير.
- زر «أضفها إلى المتصفح» لا يكتب سياسة نظام افتراضياً: يجهّز نسخة الإضافة المرفقة في `<app-data>/extension-unpacked` ويفتح صفحة الإضافات لتحميلها يدوياً عبر «Load unpacked». تفعيل «فرض سياسة التثبيت (متقدم)» اختياري ويكتب سياسة المتصفح للنظام، وزر «إزالة السياسة» يحذف سياسة زيلرا وحدها.
- التقاط تنزيلات المتصفح (تجربة): صلاحيات `downloads` و`cookies` والمواقع اختيارية ولا تُطلب إلا عند تفعيل «التقاط تنزيلات المتصفح». تمرّر الإضافة الكوكيز وReferer وUser-Agent إلى التطبيق، ولا تُلغي تنزيل المتصفح إلا بعد أن يؤكد التطبيق استلامه؛ إن كان التطبيق مغلقاً أو رفض الطلب يكمل المتصفح تنزيله. الكوكيز تبقى في ذاكرة التطبيق فقط ولا تُكتب في القاعدة أو السجلات.
- تيك توك: تتعرّف الإضافة روابط الفيديو والصور والبث المباشر والروابط المختصرة (`vm.`/`vt.`/`/t/`) وتزيل معاملات التتبّع، وفي صفحتي «لك» والملف الشخصي تقرأ الرابط الفعلي للريل المعروض في التبويب الحالي عبر `scripting` مع `activeTab` ثم ترسله للتطبيق. لا تُضاف صلاحيات مواقع دائمة.
- الجسر يُبنى ويُحزم مع التطبيق نفسه (Tauri sidecar) عبر `scripts/build-sidecar.mjs`، فيصل مع كل مثبّت deb/AppImage/NSIS/DMG ولا يحتاج المستخدم تنزيله منفصلًا.
- مسارَا توزيع جاهزان: فردي (ملفات zip وتحميل يدوي افتراضياً، وسياسة تثبيت اختيارية متقدمة) ومُدار (CRX/XPI + قوالب سياسات في `policy/`).
- التحقق: بناء الواجهة والإضافة والجسر، clippy بلا تحذيرات، اختبار بروتوكول ضد خادم حقيقي، واختبار تثبيت فعلي في Rust، وفحص بصري للبطاقة في متصفح حقيقي (فاتح/داكن، عربي RTL، عرضين).
- لم يُختبر هنا: نافذة Tauri الرسومية نفسها (لا شاشة) وتنزيل حقيقي من متصفح.

## What this is

A thin, local-only remote control. The browser sends an intent ("download this
page at 1080p"); the desktop app validates it, maps it to its own presets, and
runs the existing yt-dlp / ffmpeg / IDM engine. Nothing is downloaded inside the
browser, and the extension never sees a file path it did not ask for.

```
┌──────────────────┐  native messaging   ┌──────────────┐  local socket  ┌────────────────────┐
│ extension (MV3)  │ ──────────────────► │ zylra-host   │ ─────────────► │ Zylra desktop app  │
│ popup/options    │  u32 LE len + JSON  │ (short-lived)│  u32 LE + JSON │ IPC + engine + DB  │
│ background SW    │ ◄────────────────── │              │ ◄───────────── │ events + downloads │
└──────────────────┘                     └──────────────┘                └────────────────────┘
```

The host is a pipe, not a downloader. It never parses URLs, never builds
command lines, and never talks to the network.

Release bundles ship the host as a Tauri external binary: `tauri build` runs
`scripts/build-sidecar.mjs` first, which builds `native-host` and stages it as
`src-tauri/binaries/zylra-host-<target-triple>`. Tauri then installs it next to
the Zylra executable, which is the first place `ext_install` looks. Sources
(`native-host/install.sh`, `install.ps1`) remain for headless or development
setups.

## Files

| Path | Role |
| --- | --- |
| `extension/wxt.config.ts` | MV3 manifest for Chromium and Firefox, pinned extension key, least-privilege permissions |
| `extension/lib/protocol.ts` | Wire types shared with the host |
| `extension/lib/native.ts` | Port lifecycle, request/response correlation, timeouts, host-missing detection |
| `extension/lib/i18n.ts` | English + Arabic dictionaries, shared picker, RTL handling (Russian, Chinese, French and Hindi live in `extension/lib/locales/`) |
| `extension/lib/settings.ts` | Presets valid for the engine, playlist default, language, notifications, browser-capture settings |
| `extension/lib/capture.ts` | Pure capture decisions: URL/type/size/exclusion filters, cookie filtering and request shaping |
| `extension/lib/tiktok.ts` | TikTok URL recognition/normalization and active-reel extraction from feed/profile tabs |
| `extension/lib/messages.ts` | Typed popup ⇄ background contract |
| `extension/entrypoints/background.ts` | Context menus, keyboard command, notifications, request router |
| `extension/entrypoints/popup/*` | Probe, format/preset picker, playlist choice, live queue |
| `extension/entrypoints/options/*` | Defaults + diagnostics (host, app, protocol, last error) |
| `extension/entrypoints/onboarding/*` | Three-step connection guide shown on install |
| `extension/keys/extension-id.json` | Public key that pins the extension ID; the matching `zylra.pem` private key is gitignored and kept out of git as a local secret |
| `native-host/src/main.rs` | Native messaging ⇄ local socket bridge, launch-on-demand |
| `scripts/build-sidecar.mjs` | Builds `zylra-host` and stages it as `src-tauri/binaries/zylra-host-<triple>` so every installer ships it |
| `native-host/install.sh` | Headless host install for Linux/macOS (alternative to the in-app button) |
| `native-host/install.ps1` | Same for Windows via `HKCU` registry |
| `src-tauri/src/ext_bridge.rs` | IPC server, token auth, request dispatch, queue event pump |
| `src-tauri/src/ext_install.rs` | Finds the host binary, copies it, writes browser manifests / registry keys |
| `src-tauri/src/commands.rs` | `extension_status`, `install_extension_host`, shared internals reused by the bridge |
| `src/components/ExtensionView.tsx` | Dedicated in-app extension page: state, one-click registration, diagnostics |
| `src/components/ExtensionTeaser.tsx` | Compact pointer inside Settings that jumps to the extension page |
| `scripts/package-extension.sh` | Release artifacts: both zips, host binary, optional CRX, checksums |
| `policy/` | Managed-deployment templates (Chromium policies, Firefox policies, update manifest, Windows script) |

## Protocol

Both hops use the same envelope. Framing differs by hop:

- Browser ⇄ host: `u32` **native-endian** length + UTF-8 JSON (browser spec).
- Host ⇄ app: `u32` **little-endian** length + UTF-8 JSON, 4 MiB cap.

```jsonc
{ "v": 1, "id": "…", "type": "probe", "payload": { "url": "https://…" } }
```

`id` is present on requests and their responses, absent on events. Methods:

| Method | Payload | Result |
| --- | --- | --- |
| `hello` | `{ extVersion, browser, protocol, passive? }` (host adds `token`, `hostVersion`) | `{ appVersion, protocol: {min,max}, appRunning, hostVersion, appStarting? }` |
| `probe` | `{ url }` | `{ url, engine, title, extractor, thumbnail, duration, formats[] }` |
| `enqueue` | `{ url, preset, formatId?, audioFormatId?, playlist, title? }` | `{ jobId, duplicate }` |
| `capture` (v2) | `{ url, referrer?, userAgent?, cookie?, filename?, minSizeBytes? }` | `{ captured, reason?, jobId?, duplicate?, fileName?, sizeBytes?, message? }` |
| `cancel` | `{ jobId }` | `{}` |
| `listJobs` | — | `{ jobs: Job[] }` |
| `revealFile` | `{ jobId }` | `{}` |
| `openApp` | — | `{}` |

An optional `passive: true` on `hello` asks the host to connect only if the
desktop app is already reachable; it never launches the app. Background
auto-connect uses passive hellos on startup, install/startup events and a
one-minute alarm, while popup/options requests use active hellos (no `passive`
flag) that may launch the app and report `appStarting`.

Events pushed by the app: `jobUpdate`, `jobDone`, `jobError`; lifecycle events
from the host: `disconnected`.

### Protocol version 2

The wire envelope stays `v: 1`; the protocol version is negotiated in `hello`.
The extension offers `protocol: 2`, the host/app accept `1..=2` and answer
`protocol: { min: 1, max: 2 }`. An older host rejects the offer with
`PROTOCOL_UNSUPPORTED`, and the extension retries once with `protocol: 1`
without dropping the port; an older app advertises max `1` and the extension
falls back silently. Methods and fields added in v2 are only used once the
negotiated version is 2, so an old app and an old extension keep working
unchanged. `zylra-host 1.0.4` and later understand both versions.

### Browser capture (protocol v2)

Browser capture is opt-in and off by default. Enabling it in the extension
options asks for the optional `downloads` and `cookies` permissions plus the
`http://*/*` and `https://*/*` host patterns (Firefox below 128 keeps host
patterns in `optional_permissions`). Nothing is requested until the user flips
the switch, so a user who leaves capture off keeps the original minimal
permission set.

When a browser download starts, the background worker:

1. Applies the local filters: HTTP(S) URLs only (`blob:`/`data:` stay in the
   browser), skip downloads created by the extension itself, skip excluded
   sites/paths/file types (`*.iso` style patterns), skip `text/html` responses
   and skip files below the configured minimum size; the paused switch turns
   capture off without revoking anything.
2. Collects cookies matching the download URL and shapes `referrer`,
   `userAgent`, `cookie`, `filename` and `minSizeBytes` (all bounded and
   stripped of control characters) and sends a `capture` request with a
   passive hello so a closed app is never launched for a download.
3. Only when the app answers `{ captured: true }` (new job or an existing
   duplicate in the queue/history) does the extension cancel and erase the
   browser download. If the app is closed, slower than the deadline, an older
   protocol, or answers `{ captured: false }`, the browser download keeps
   running untouched.
4. A `text/html` / sign-in response (`reason: "html"` or `"auth"`) shows a
   localized notification asking the user to sign in and try again. No login
   page is ever saved as the download.

The app keeps the captured `Referer`, `User-Agent` and `Cookie` in memory for
the lifetime of the job only. The IDM engine sends them on the probe and every
transfer request through a dedicated non-pooled HTTP client, which does not
reuse the shared probe cache. `yt-dlp` receives `--referer`, `--user-agent`
and a `--cookies` temp file written `0600` inside the app-data folder and
deleted as soon as the child process exits. Redirects use reqwest's policy,
which strips `Cookie` on cross-origin hops. A capture that needs a fresh
session fails with the normal link-expired/auth error and the user captures
the link again from the browser. For links pasted by hand, the desktop
settings expose `--cookies-from-browser` (off by default) for yt-dlp instead.

The probe path uses the app's existing `probe_url_with_formats`, which runs with
`--no-playlist`, so it returns a single item. Playlist detection therefore
happens in the popup from the URL shape (`list=`, `/playlist`, `/sets/`,
`/album`); the engine makes the real decision when `allow_playlist` is set.

TikTok links are normalized before probing and enqueueing (tracking query
parameters, hash and trailing slash removed). On feed/profile pages the popup,
context menu and keyboard command use `activeTab` + `scripting` to ask the
active tab for the currently visible/playing reel link instead of sending the
feed URL; direct video/photo/live/short links are resolved without touching the
page. The injected function is self-contained and sends no page data anywhere
except the local native host.

Presets are validated twice (`validate::validate_preset`): `best`, `4k`, `1440p`,
`1080p`, `720p`, `480p`, `360p`, `audio_mp3`, `audio_flac`. The popup offers
`best`, `1080p`, `720p`, `audio_mp3`, `audio_flac` plus the exact format ids
returned by the probe.

## Security model

- **No network surface.** The app's loopback HTTP bridge is untouched and unused
  by the extension. The extension path is a filesystem socket / named pipe only.
- **Per-user, per-file token.** `<app-data>/extension_token` holds 32 random
  bytes as hex, written `0600`. The host injects it into `hello`; the app
  compares it in constant time before serving anything. It never reaches the
  webview.
- **Socket permissions.** Unix sockets are created `0600` inside the user's
  app-data directory. Windows uses a per-user pipe name derived from the
  app-data path (FNV-1a, identical in both binaries) plus the same token check.
- **Bounded frames.** 4 MiB host ⇄ app, 1 MiB toward the browser, enforced
  before allocation on both ends.
- **No command injection.** The host forwards JSON only. Presets and format ids
  are validated inside the app; yt-dlp is invoked with `--` before the URL and
  without a shell.
- **Least privilege.** Base permissions stay `nativeMessaging`, `contextMenus`,
  `activeTab`, `scripting`, `storage`, `notifications`, `alarms` (one-minute
  passive re-handshake), and one optional shortcut. `scripting` is used only
  after the user invokes the extension to read the active TikTok reel link from
  the current tab via `activeTab` (no host permissions, no remote code).
  `downloads`, `cookies` and host access are *optional* permissions requested
  only when the user enables browser capture; no `<all_urls>`, no `tabs`, no
  `webRequest`.
- **Capture secrets stay in memory.** Cookies received from the browser live in
  the desktop app's memory for the job only. They are never written to SQLite,
  logs, queue events or the webview, are not sent across cross-origin
  redirects, and the temporary `--cookies` file handed to yt-dlp is `0600` and
  removed after the task. Captured requests still go through the same local
  socket and token check as every other method; the extension only cancels a
  browser download after the app confirms it accepted the job.
- **Self-launch is a whitelist.** The host never accepts a path from the
  browser: it uses `<app-data>/extension_app_path` (written by the app on every
  start), `$ZYLRA_APP_PATH`, or fixed install locations, then PATH.
- **Install runs one known binary.** The in-app installer refuses a file that
  does not answer `zylra-host --version`, copies it into `<app-data>/bin`, and
  writes manifests that name only this extension id. It never elevates.

## Install

### Individual user (no store)

Open Zylra → **Extension**. Two buttons cover the setup:

- **Install bridge** copies `zylra-host` into `<app-data>/bin`, registers the
  native-messaging manifest for every browser it finds, and never elevates.
- **Add to browser** writes **no** policy by default. It registers the bridge
  for the selected browser, stages the bundled Chromium extension under
  `<app-data>/extension-unpacked` and opens the browser's extensions page.
  Enable **Developer mode**, choose **Load unpacked** and select that folder
  (the page shows the path with **Copy path** and **Show in folder**). No
  administrator approval is needed. Zylra starts hidden with the session by
  default, so the extension works without keeping the window open.

#### Advanced opt-in: force-install policy

Tick **Force-install policy (advanced)** on the Extension page before pressing
**Add to browser** to have Zylra write the system policy for the selected
Chromium browser:

- Linux writes `zylra-extension.json` into that browser's policy directories
  and may ask once through `pkexec`.
- Windows writes `HKLM\Software\Policies\<browser>\ExtensionSettings\dhfhlcilgilbljmnfnoikfedcnmgopmn`
  through one UAC `reg import`.
- macOS stages and opens a `.mobileconfig` configuration profile that must be
  approved in System Settings.

The policy points at `https://zylra.aether-dz.cv/extension/updates.xml` with
`toolbar_pin: force_pinned`. Chrome, Edge and Brave ignore a self-hosted
force-install policy on unmanaged Windows PCs; in that case Zylra stages the
unpacked folder and opens the extensions page for **Load unpacked** anyway.

Press **Remove policy** to delete the policy files/keys Zylra wrote. It is
idempotent and never touches other browser policies: Linux removes
`zylra-extension.json` from detected browser policy directories, Windows
removes the Zylra `ExtensionSettings\<id>` keys under `HKLM\Software\Policies`,
and macOS removes the staged `.mobileconfig` (an installed profile must be
removed manually in System Settings → Privacy & Security → Profiles). See
[`docs/extension/uninstall.md`](../docs/extension/uninstall.md) and
[`docs/extension/store-submission.md`](../docs/extension/store-submission.md).

#### Published policy scripts

The same policy is scriptable when the app cannot be opened (headless servers,
managed fleets). Run the Windows script from an elevated PowerShell:

```bash
curl -fsSL https://zylra.aether-dz.cv/extension/install-linux.sh | bash   # or install-windows.ps1 / install-macos.sh
```

The scripts live in `website/public/extension/`; `--remove` (Windows:
`-Remove`) undoes the policy. Managed deployment is described in
[`policy/README.md`](../policy/README.md).

Manual path, when you would rather stage it yourself:

```bash
cd extension && npm install && npm run build   # or use the release zip
```

1. `chrome://extensions` → Developer mode → **Load unpacked** →
   `extension/.output/chrome-mv3` (or the extracted release folder).
2. Open Zylra → **Extension** (sidebar) or the **Manage** row in Settings, then
   press **Install bridge**.
   That copies `zylra-host` and registers it with every browser found on the
   machine; restart the browser afterwards.
3. Open the Zylra icon on any video page.

Firefox: `about:debugging#/runtime/this-firefox` → **Load Temporary Add-on** →
`extension/.output/firefox-mv3/manifest.json`. Temporary add-ons disappear when
Firefox exits; a permanent install needs a signed XPI.

Chromium keeps the ID `dhfhlcilgilbljmnfnoikfedcnmgopmn` because the manifest
carries the pinned public key. The Edge Add-ons listing is a separate store
item with id `copoalgejiimjkgkfbomhcmlpjkipobb`; native host manifests allow
both Chromium origins. Firefox uses `zylra@zylra.app`.

### From a release archive

`./scripts/package-extension.sh` writes to `dist/extension/<version>/`:

- `zylra-extension-<version>-chrome.zip` and `…-firefox.zip`
- `zylra-host-<os>-<arch>` (the native host for the build machine)
- `policy/` (managed templates)
- `SHA256SUMS.txt`

`--crx` additionally packs a signed CRX with `extension/keys/zylra.pem`
through `scripts/pack-crx3.mjs`; no Chromium binary is required. `--release`
also verifies the CRX3 signature and pinned id, copies the CRX and both zips
into `docs/extension/` and `website/public/extension/`, and moves the three
`updates.xml` copies and `extension/release.json` to the built version.

### Managed fleets

See `policy/README.md`. The short version: host the CRX/XPI and `updates.xml`
over HTTPS, deliver `ExtensionSettings` by policy, and either press the in-app
button once per machine or ship a system-wide native host manifest. The
templates are ready; only the host name and version need editing.

## In-app bridge registration

`install_extension_host` (Settings card button) does four things:

1. Finds the host binary, in this order: `$ZYLRA_HOST_PATH`, the already
   installed copy, next to the app executable, `Contents/Resources` on macOS,
   repository target dirs during development, then PATH.
2. Confirms it answers `zylra-host --version`, then copies it to
   `<app-data>/bin/zylra-host` (`0755`).
3. Writes manifests — Chromium `NativeMessagingHosts/com.zylra.bridge.json`
   with `allowed_origins`, Firefox `native-messaging-hosts/…` with
   `allowed_extensions`. On Windows it writes the manifests under the app-data
   folder and points `HKCU\Software\<browser>\NativeMessagingHosts` at them.
4. Returns the browser list and any per-browser warning, which the card shows.

The Chromium manifest allows both the pinned CRX id and the Edge Add-ons id,
so an Edge store install reaches the same host. If no Chromium profile exists
yet, Chrome and Chromium are pre-registered so a later install needs no extra
step. If no browser at all is found, the command fails with a plain message
instead of pretending to succeed.

The background worker runs a passive `hello` on startup, install/update,
browser startup and a one-minute alarm. Passive hellos never launch the
desktop app; they connect as soon as an already-running app answers, so the
bridge recovers without clicking. Popup and options requests keep the active
`hello` that may launch the app.

## Verification performed

| Check | Command | Result |
| --- | --- | --- |
| Extension types | `npx tsc --noEmit` | pass |
| Chromium build + zip | `npx wxt zip` | pass, MV3 manifest inspected |
| Firefox build + zip | `npx wxt zip -b firefox --mv3` | pass, background as an event page |
| Native host build | `cargo build --release` in `native-host` | pass, `zylra-host 1.0.0` |
| Host protocol | fake app server over a real Unix socket | token injected, host version stamped, requests and events relayed both ways |
| Bridge install | `cargo test ext_install` with `ZYLRA_TEST_HOST` | pass: binary copied, Chromium + Firefox manifests written in a sandbox |
| App Rust | `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` | pass, no warnings |
| App frontend | `npm run typecheck && npm run build` | pass |
| Settings card layout | real Chromium: 1440 px and 1024 px, dark and light, EN and AR/RTL | buttons, grid and long paths verified; path cells pinned to LTR |
| Release packaging | `./scripts/package-extension.sh` | pass: zips, host binary, policy templates, checksums |

Not verified in this environment: the Tauri window itself (no display server)
and a real download started from a browser. Both builds, the protocol, the
install path and the card layout are green.

## Known limitations

- **Firefox MV3 background** is an event page, not a service worker. WXT emits
  `background.scripts`, which Firefox 121+ accepts.
- **Snap/Flatpak browsers** cannot read host manifests from outside their
  sandbox. The scripts also write into `~/snap/firefox/common/.mozilla` when it
  exists; Flatpak needs its own `--native-messaging-hosts` mount.
- **Unsigned installs are temporary on Firefox.** Release Firefox only loads
  signed XPIs; individual users get the temporary add-on path.
- **Playlist detection in the UI is heuristic.** The engine decides.
- **Multiple app instances**: the first instance binds the socket, a second
  instance logs and skips the bridge. A single-instance plugin is the long-term
  guard and is not wired in yet.
- **`extension/keys/zylra.pem` is the signing key.** It exists locally and is
  gitignored; keep a backup outside the repository. Losing it means a new
  extension id and re-registering every browser. Only the public half in
  `extension/keys/extension-id.json` belongs in git. The previous pinned key
  was lost and renewed for Zylra 0.9.0 / extension 1.0.6; the pinned Chromium
  id is now `dhfhlcilgilbljmnfnoikfedcnmgopmn`. Users still on the old key must
  reinstall the extension, and the update manifests carry the new `appid`.
- **The in-app button needs the host binary on disk.** Release archives place it
  next to the app; a source checkout finds it under `native-host/target`. If
  neither is true, the card offers a manual path.

## Distribution

Both paths are supported from the same artifacts, because they cost almost
nothing apart and cover different users:

1. **Individual (default)** — release zips plus the in-app button. The default
   button stages the unpacked build and opens **Load unpacked**; opting into
   **Force-install policy (advanced)** writes the policy, and **Remove policy**
   undoes it. No infrastructure.
2. **Managed** — the CRX/XPI, `updates.xml` and policy templates in `policy/`.
   Silent install on machines you control, with a documented signed-XPI caveat
   for Firefox release builds. Store packages and submission steps are in
   [`docs/extension/store-submission.md`](../docs/extension/store-submission.md).

Self-hosted CRX installs without a policy remain blocked by Chrome and Edge;
that is a browser decision, not a gap in this design.
