# خطة تطوير وإعادة بناء Zylra — الإصدار `v0.2.0`

## 1. الهدف العام (Goal Description)

تحويل **Zylra** (`aetherdz/zylra`) من مجرد واجهة أولية لـ `yt-dlp` بتصميم تقليدي (AI Slop) إلى **مدير تحميلات مكتبي هجين فائق السرعة (Unified Hybrid Download Studio)** يجمع بين:
1. **محرك تسريع تحميل مدمج بـ Rust (IDM-Style Multi-Segment Engine)**: تقسيم الملفات المباشرة إلى 1–16 اتصالاً متوازياً مع Work-Stealing، استئناف آمن، والتحقق من SHA-256.
2. **محرك `yt-dlp` محسّن ومتوازي**: تشغيل عدة تنزيلات معاً، دعم 4K/FLAC والترجمات وقوائم التشغيل، وإنهاء نظيف لمجموعات العمليات.
3. **نظام تحديث ذاتي لتطبيق Zylra نفسه بضغطة زر (App Self-Updater)**: عند نشر أي إصدار جديد على GitHub Releases، يظهر إشعار داخل التطبيق ويستطيع المستخدم التحديث وإعادة التشغيل بضغطة زر.
4. **واجهة مستخدم حية ومصممة بعناية (Anti-AI-Slop Kinetic UI)**: تخلص كامل من القالب الكحلي/البنفسجي ومن `<select>` المكسور على Linux، مع مخطط سرعة حي (Sparkline)، شريط أجزاء متعدد الاتصالات، ومعاينة فورية بالصور المصغرة للفيديوهات.
5. **إعادة بناء الموقع الرسمي (`website/` → `docs/`)**: كود مصدري نظيف يبني مباشرة إلى `docs/` لـ GitHub Pages، متطابق تماماً مع هوية التطبيق، وبلقطات شاشة حقيقية بدلاً من الصور المولدة بالذكاء الاصطناعي (6MB).

---

## 2. قرارات التصميم والهوية البصرية (معتمدة في الخطة)

> [!IMPORTANT]
> **وداعاً للتصميم الميت والـ AI Slop البنفسجي:**
> تم اعتماد هوية **Studio Carbon + Signal Emerald** لأنها تجمع بين الفخامة، الوضوح العالي، وإحساس السرعة والتدفق الحقيقي لمدير التحميلات (مع توفير 4 ألوان Accent قابلة للتبديل الفوري داخل الإعدادات).

- **الأسطح (Surfaces)**:
  - **Dark Mode**: فحمي دافئ عميق (`#0A0C0F` خلفية، `#111419` بطاقات، `#181C23` تفاعل، حدود `1px solid #232832`).
  - **Light Mode**: أبيض معماري نظيف (`#F6F7F9` خلفية، `#FFFFFF` بطاقات، حدود `#E2E6EC`).
- **الألوان الحية (Semantic Kinetic Palette)**:
  - **اللون الرئيسي (الافتراضي — Signal Emerald)**: `#10B981` / `#059669` للتدفق، التقدم، والأزرار الأساسية (إحساس سرعة وصحة الشبكة مثل أدوات التحميل الاحترافية).
  - **لون الاتصالات الثانوية (Telemetry Sky)**: `#0EA5E9` للخطوط الثانوية في شريط الأجزاء وشارات محرك IDM.
  - **لون الإيقاف / Turtle Mode**: `#F59E0B` (Amber).
  - **لون الأخطاء**: `#F43F5E` (Rose).
  - **مبدّل الألوان في الإعدادات (Live Accent Switcher)**: يتيح للمستخدم التبديل بضغطة واحدة بين: `Emerald` (افتراضي)، `Sky`، `Vermilion` (برتقالي-مرجاني طاقي)، `Cobalt`.
- **الخطوط**: `Plus Jakarta Sans` (EN) + `IBM Plex Sans Arabic` (AR RTL) + `JetBrains Mono` مع `tabular-nums` لمنع اهتزاز الأرقام أثناء تغير السرعة.

---

## 3. المعمارية الجديدة (Architecture Overview)

```mermaid
flowchart TD
    User["لصق رابط / سحب وإفلات / .txt / zylra:// / Local Bridge"] --> Router["Smart URL Router (Rust)"]
    Router -->|"YouTube, TikTok, X, 1800+ Sites"| YTDLP["yt-dlp Async Worker Pool\n(1-6 Concurrent + Kill Process Group)"]
    Router -->|"Direct HTTP/HTTPS Files\n(ISO, ZIP, EXE, MP4, PDF...)"| IDM["Rust IDM Multi-Segment Engine\n(Tokio + Reqwest 1-16x Connections)"]
    IDM -->|"HEAD Probe: Accept-Ranges + ETag"| Chunks["Dynamic Work-Stealing Chunks\n(Positioned Write + SQLite Checkpoints)"]
    IDM -->|"No Range Support"| Single["Single-Stream Resumable Fallback"]
    YTDLP --> DB[("SQLite WAL\nqueue + segments + history + settings")]
    Chunks --> DB
    Single --> DB
    DB --> Events["Throttled Tauri Events (200ms)\n+ Live Speed Sparkline Telemetry"]
    Events --> UI["React 19 Desktop Studio\n(Sidebar + Omnibar + Segment Bars + Inspector)"]

    GH["GitHub Releases\n(latest.json + Signed Bundles + SHA256SUMS)"] --> Updater["Zylra App Self-Updater\n(tauri-plugin-updater + .deb fallback)"]
    Updater --> UI
```

---

## 4. الأخطاء الحرجة التي سيتم إصلاحها من `v0.1.0`

1. **تحميل واحد فقط بالتتابع (`src-tauri/src/lib.rs`, `commands.rs`)**: استبدال `running: Option<i64>` و`thread::sleep(500ms)` بـ Async Tokio Scheduler مع `Semaphore` يدعم 1–6 تحميلات متوازية.
2. **مجلد التنزيل الافتراضي الخاطئ (`src-tauri/src/lib.rs:31`)**: التغيير من `app_data_dir/Downloads` إلى مجلد التنزيلات القياسي للنظام `app.path().download_dir()` (`~/Downloads`).
3. **تجمد الواجهة عند إضافة عدة روابط (`commands.rs:190-228`)**: تحويل فحص الميتاداتا إلى مهام خلفية غير حاجبة (Async Background Probe).
4. **غياب اختيار المجلد وفتح الملفات**: إضافة `tauri-plugin-dialog` و`tauri-plugin-opener`.
5. **تعارض `queue_identity_idx` في SQLite (`db.rs:87-89`)**: معالجة آمنة لتحديث الميتاداتا ومنع الفشل الصامت.
6. **عمليات `ffmpeg` اليتيمة عند الإيقاف المؤقت (`commands.rs:328`)**: إنهاء مجموعة العمليات (`killpg` على Unix).
7. **تلف عنصر `<select>` على Linux و`window.confirm()` البدائي**: استبدالها بمكونات مخصصة بالكامل (`SelectMenu`, `ConfirmDialog`).
8. **عدم نشر ملفات البناء في GitHub Releases (`release.yml`)**: أتمتة التوقيع والرفع وتوليد `latest.json` و`SHA256SUMS`.

---

## 5. التغييرات المقترحة بالتفصيل (Proposed Changes)

### المكوّن 1: الخلفية + محرك تسريع التحميل بـ Rust (IDM) + التحديث التلقائي (`src-tauri/`)

#### [MODIFY] `src-tauri/Cargo.toml`
- إضافة الاعتماديات:
  - `tokio = { version = "1", features = ["rt-multi-thread", "macros", "sync", "time", "fs", "io-util", "net"] }`
  - `reqwest = { version = "0.12", default-features = false, features = ["stream", "rustls-tls", "json", "socks"] }`
  - `futures-util = "0.3"`
  - `tauri-plugin-dialog = "2"`, `tauri-plugin-opener = "2"`, `tauri-plugin-notification = "2"`
  - `tauri-plugin-updater = "2"`, `tauri-plugin-process = "2"`
  - `semver = "1"`
  - `libc = "0.2"` (تحت `[target.'cfg(unix)'.dependencies]`)

#### [MODIFY] `src-tauri/capabilities/default.json` & `src-tauri/tauri.conf.json`
- إضافة أقل الصلاحيات المطلوبة للإضافات (`dialog:allow-open`, `opener:allow-open-path`, `opener:allow-reveal-item-in-dir`, `notification:default`, `updater:default`, `process:allow-restart`).
- تحديث `version` إلى `0.2.0` وإضافة إعداد `plugins.updater` المرتبط بـ `https://github.com/Aetherdz/zylra/releases/latest/download/latest.json` مع `createUpdaterArtifacts: true`.
- إعداد System Tray (تصغير لشريط النظام + قائمة: فتح، إيقاف الكل، استئناف الكل، خروج).

#### [NEW] `src-tauri/src/idm_engine.rs` — محرك تسريع التحميل متعدد الاتصالات (IDM Core)
- **فحص الرابط (`probe_direct_url`)**: طلب `HEAD` (أو `Range: bytes=0-0`) لكشف `Content-Length`, `Accept-Ranges`, `ETag`, `Last-Modified`, `Content-Type`, و`Content-Disposition`.
- **التقسيم المتوازي (`SegmentedDownloader`)**: تقسيم الملف إلى `1..=16` اتصالاً متوازياً (افتراضياً 8) مع كتابة متوازية آمنة عند الإزاحة المحددة في `.part` وحفظ التقدم لكل مقطع في SQLite (`download_segments`).
- **Dynamic Work-Stealing**: عندما ينتهي اتصال من مقطعه، يقسم أكبر مقطع متبقٍ (> 512KB) ويساعد في تسريعه.
- **محدد السرعة الفوري (Token-Bucket)**: يدعم حد السرعة ووضع السلحفاة (Turtle Mode) لحظياً دون إيقاف التحميل.
- **الاستئناف والتحقق**: التحقق من `ETag` عند الاستئناف، والتحقق الاختياري من `SHA-256` قبل نقل الملف النهائي.
- **Fallback تلقائي**: التحميل بتيار واحد عند عدم دعم الخادم لـ `Accept-Ranges`.

#### [NEW] `src-tauri/src/router.rs`
- الموجّه الذكي للروابط (`auto` | `idm` | `ytdlp`) + التصنيف التلقائي الاختياري للمجلدات (`Videos/`, `Audio/`, `Compressed/`, `Programs/`, `Documents/`).

#### [NEW] `src-tauri/src/app_updater.rs` — نظام التحديث التلقائي لتطبيق Zylra
- فحص أحدث إصدار من GitHub Releases (`latest.json` + GitHub Releases API كـ fallback) ومقارنة الإصدار بـ `semver`.
- إرجاع بيانات التحديث للواجهة: `currentVersion`, `latestVersion`, `updateAvailable`, `releaseNotes`, `publishedAt`, `canAutoInstall`, `assetUrl`, `assetName`.
- **عند ضغط المستخدم على زر "تحديث الآن"**:
  - **Windows (`.exe` NSIS) / macOS (`.app.tar.gz`) / Linux (`.AppImage`)**: تنزيل التحديث الموقّع عبر `tauri-plugin-updater` مع بث نسبة التقدم للواجهة، التحقق من التوقيع، التثبيت، وإعادة تشغيل Zylra تلقائياً عبر `app.restart()`.
  - **Linux (`.deb`)**: تنزيل الحزمة عبر محرك Rust + التحقق من `SHA256SUMS` + فتحها في مثبت النظام أو إظهارها مع أمر التثبيت الجاهز.

#### [NEW] `src-tauri/src/bridge.rs`
- جسر HTTP محلي على `127.0.0.1` محمي بـ Bearer Token لاستقبال الروابط من إضافة المتصفح المستقبلية (`v0.3.0`).

#### [MODIFY] `src-tauri/src/db.rs`, `models.rs`, `lib.rs`, `commands.rs`, `ytdlp.rs`
- **Migration V2** آمنة ومتوافقة مع قواعد بيانات `v0.1.0`:
  - حقول جديدة في `queue`: `engine`, `thumbnail_url`, `total_bytes`, `downloaded_bytes`, `connections`, `expected_sha256`, `verified_sha256`, `allow_playlist`, `download_subtitles`, `subtitle_langs`, `category`.
  - جدول جديد `download_segments` لحفظ مقاطع IDM.
  - إعدادات جديدة في `settings`: `theme`, `accent`, `max_concurrent_downloads`, `idm_connections`, `smart_categories`, `turtle_mode`, `turtle_rate_limit`, `minimize_to_tray`, `notify_on_complete`, `auto_check_app_updates`, `clipboard_watch`.
- ترقية `ytdlp.rs`: دعم `4k`, `1440p`, `1080p`, `720p`, `audio_mp3`, `audio_flac`، خيار قوائم التشغيل (`--yes-playlist`)، والترجمات (`--write-subs --embed-subs`).
- إضافة أوامر Tauri الجديدة: `pause_all`, `resume_all`, `toggle_turtle_mode`, `pick_download_folder`, `open_downloaded_file`, `reveal_in_folder`, `probe_url_preview`, `check_app_update`, `install_app_update`, `get_telemetry`.

---

### المكوّن 2: إعادة تصميم واجهة التطبيق الحية (`src/`)

#### [MODIFY] `src/styles.css` & `index.html`
- إزالة التصميم الكحلي/البنفسجي بالكامل وبناء نظام Tokens لـ `Studio Carbon + Signal Emerald` + الوضع الفاتح + 4 ألوان Accent قابلة للتبديل.
- خطوط `Plus Jakarta Sans` + `IBM Plex Sans Arabic` + `JetBrains Mono` (`tabular-nums`).

#### [NEW] مكونات الواجهة الجديدة (`src/components/`)
- `Sidebar.tsx`: شريط جانبي (220px، متوافق RTL/LTR) مع الفلاتر + مخطط السرعة الحي + حالة الأدوات + شارة توفر تحديث للتطبيق.
- `Omnibar.tsx`: شريط لصق ذكي مضغوط في الأعلى + زر لصق من الحافظة + معاينة فورية غنية بالصورة المصغرة للفيديو أو معلومات الملف المباشر + زر Drawer للدفعات والخيارات المتقدمة.
- `SegmentBar.tsx`: شريط تقدم IDM مقسم حياً إلى 8–16 قطعة تتحرك فعلياً مع الاتصالات.
- `SpeedSparkline.tsx`: مخطط SVG حي للسرعة خلال آخر 60 ثانية + Peak Speed.
- `QueueRow.tsx` & `InspectorDrawer.tsx`: صفوف تحميل واضحة ومضغوطة + Inspector جانبي يعرض سرعة وحالة كل اتصال.
- `SelectMenu.tsx` & `ConfirmDialog.tsx`: بدائل أنيقة مخصصة لـ `<select>` و`window.confirm()`.
- `UpdateModal.tsx`: نافذة التحديث التلقائي للتطبيق (ملاحظات الإصدار، شريط التقدم، زر **"تحديث وإعادة التشغيل"**).
- `DropOverlay.tsx`: طبقة سحب وإفلات على كامل النافذة.
- `StatusBar.tsx`: شريط سفلي نحيف (السرعة الكلية، Turtle Mode، Pause/Resume All، مجلد التنزيل).

#### [MODIFY] `src/App.tsx`, `DownloadsView.tsx`, `HistoryView.tsx`, `SettingsView.tsx`, `i18n.ts`, `api.ts`, `types.ts`
- ربط كل المكونات الجديدة، اختصارات `Ctrl+V` / `Ctrl+K`، قسم تحديثات التطبيق في الإعدادات، وتحديث القاموسين EN وAR بالكامل.

---

### المكوّن 3: إعادة بناء الموقع الرسمي (`website/` → `docs/`)

#### [NEW] `website/` (مشروع Vite + React + TypeScript مستقل)
- يبني مباشرة إلى `../docs` مع `base: "/zylra/"` لـ GitHub Pages.
- حذف الـ 6MB من الصور المولدة بالذكاء الاصطناعي في `docs/src/assets/images/`.
- تصميم مطابق لهوية التطبيق (`Studio Carbon + Signal Emerald`، Dark/Light، EN/AR RTL) مع:
  - لقطات شاشة حقيقية للتطبيق الجديد.
  - زر تحميل ذكي يكتشف نظام الزائر ويجلب أحدث إصدار تلقائياً من GitHub Releases.
  - عرض تفاعلي حي لشريط أجزاء IDM ومحرك `yt-dlp`.

---

### المكوّن 4: أتمتة البناء والتحديثات التلقائية (`.github/workflows/`)

#### [MODIFY] `.github/workflows/release.yml`
- فحوصات مسبقة (`cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, `npm run typecheck`, `npm run build`).
- بناء وتوقيع حزم Linux (`.deb`, `.AppImage`), Windows (`.exe` NSIS), macOS (`.dmg`) عبر `tauri-apps/tauri-action@v0`.
- توليد `latest.json` و`SHA256SUMS` ونشر GitHub Release تلقائياً عند كل tag `v*` — بحيث يظهر التحديث فوراً لجميع المستخدمين داخل التطبيق بضغطة زر.

#### [NEW] `.github/workflows/pages.yml`
- نشر `website/` → `docs/` تلقائياً على GitHub Pages.

---

## 6. خطة التحقق والاختبار (Verification Plan)

1. **Rust Tests**: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (بما فيها اختبارات محرك IDM: 8× segments، Work-Stealing، استئناف، Fallback، ETag، SHA-256، و`app_updater` وMigration V2).
2. **Frontend & Website**: `npm run typecheck && npm run build` للتطبيق، و`cd website && npm run build` للموقع.
3. **Visual Audit**: فحص بصري عبر المتصفح في الأوضاع الأربعة (Dark/Light × EN/AR RTL) والتقاط لقطات شاشة حقيقية للموقع و`README.md`.
4. **Bundle Build**: `npm run tauri build -- --bundles deb,appimage` والتحقق من سلامة الحزم.

---

## 7. ملاحظات تقنية قبل التنفيذ
- **توقيع التحديثات التلقائية**: بعد التنفيذ، تحتاج خطوة واحدة فقط لمرة واحدة: توليد مفتاح التوقيع (`npx tauri signer generate`) وإضافة `TAURI_SIGNING_PRIVATE_KEY` في إعدادات GitHub Secrets ليصبح التحديث التلقائي الموقّع يعمل فور دفع أي Tag جديد (مع وجود fallback جاهز يقرأ GitHub Releases API حتى قبل ضبط المفتاح).
- **بيئة Cloud Shell**: استخدام `CARGO_TARGET_DIR=/tmp/zylra-target` للحفاظ على مساحة القرص.
