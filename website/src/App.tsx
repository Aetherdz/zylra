import { useEffect, useMemo, useState } from "react";
import { BrandMark } from "./BrandMark";

type Lang = "en" | "ar";
type Theme = "light" | "dark";
type Accent = "emerald" | "sky" | "vermilion" | "cobalt";
type Shot = "dark" | "rtl" | "player" | "settings";

interface ReleaseAsset {
  name: string;
  browser_download_url: string;
}

interface Release {
  tag_name: string;
  html_url: string;
  assets: ReleaseAsset[];
}

const copy = {
  en: {
    navHow: "How it works",
    navEngine: "Engine",
    navInterface: "Interface",
    navExtension: "Extension",
    navDownload: "Download",
    navSource: "GitHub",
    themeLabel: "Theme",
    light: "Light",
    dark: "Dark",
    langLabel: "Language",

    heroMeta: "Version {version} · Linux, Windows and macOS",
    heroMetaFallback: "A desktop download manager for Linux, Windows and macOS",
    heroTitle: "Every download, engineered.",
    heroLead:
      "Zylra splits large files across 16 connections, hands video pages to yt-dlp, and keeps the whole queue on your machine. One quiet app, in English and Arabic.",
    downloadFor: "Download for",
    viewAll: "All releases",
    checkingRelease: "Checking the latest release…",
    latestRelease: "Latest release",
    heroNote: "Free and open source, MIT licensed.",

    statConnections: "parallel connections",
    statConcurrent: "downloads at once",
    statPlatforms: "desktop platforms",
    statLanguages: "languages, full RTL",

    howTitle: "Paste a link. That is the setup.",
    howLead:
      "No account, no companion service, no cloud round-trip. Zylra reads the link and routes it to the right engine on its own.",
    step1Title: "Paste or drop",
    step1Body:
      "Paste a batch of links, import a text file, or drop them on the window. Duplicates are caught before they reach the queue.",
    step2Title: "The link picks the engine",
    step2Body:
      "Direct files go to the multi-connection downloader. Video and audio pages go to yt-dlp at the quality you choose.",
    step3Title: "Watch it finish, or play it",
    step3Body:
      "Follow each connection, pause and resume across restarts, then play finished media inside Zylra.",

    engineTitle: "Two engines, one queue",
    engineLead:
      "Direct files and media pages behave differently, so Zylra treats them differently. You can still override the choice for a batch.",
    engine1Title: "Direct files, many connections",
    engine1Body:
      "Zylra asks the server how large the file is, splits it into chunks and pulls them in parallel. Resume, ETag checks and optional SHA-256 come with it.",
    engine1Point1: "1 to 16 connections, rebalanced while they run",
    engine1Point2: "Per-chunk part files, safe resume, no corrupt writes",
    engine1Point3: "A rate limit and a one-switch Turtle Mode",
    engine2Title: "Video and audio through yt-dlp",
    engine2Body:
      "A first-class yt-dlp integration with quality presets up to 4K, playlists, subtitles and SponsorBlock. Pausing stops the process group cleanly.",
    engine2Point1: "1 to 6 media downloads at the same time",
    engine2Point2: "Per-link quality, audio format, subtitles and trimming",
    engine2Point3: "yt-dlp, ffmpeg and Deno installed and kept current for you",

    interfaceTitle: "A quiet queue, not a dashboard",
    interfaceLead:
      "Built around the list of downloads. Four accents, light and dark, English and Arabic with a real right-to-left layout.",
    galleryLabel: "Screenshots",
    shotDark: "Downloads, dark",
    shotRtl: "Downloads, Arabic, light",
    shotPlayer: "Built-in player",
    shotSettings: "Settings and tools",
    tryTitle: "Try the real interface",
    tryLead:
      "The actual React interface in demo mode. No installer, no backend: switch views, open a download, watch the queue respond.",
    accentLabel: "Accent",

    extTitle: "It also lives in your browser",
    extLead:
      "Install the extension once and the page you are on becomes a download. The browser only sends the link; Zylra does the work with the same engines, on your machine.",
    extBrowsers: "Chrome · Edge · Brave · Opera · Vivaldi · Firefox",
    extStep1:
      "Open Zylra's Extension page and press Add to browser. It installs the extension, pins its icon, and opens the browser.",
    extStep2:
      "Zylra starts with your computer from then on, so the extension keeps working while the window stays closed.",
    extStep3: "Pick a video, press download, and it joins the same queue.",
    extChrome: "Chromium zip",
    extFirefox: "Firefox zip",
    extNote: "Local messaging only. No server, no account, and no access to tabs you did not choose.",
    extAutoTitle: "Or install from a terminal",
    extAutoLead:
      "Prefer the command line? This writes the same local policy from the website.",
    extAutoNote:
      "Asks for your password once on Linux and macOS. No administrator rights on Windows.",
    extCopy: "Copy command",
    extCopied: "Copied",
    extManual: "Or install the zip by hand",

    featTitle: "Small app, serious plumbing",
    featLead: "The parts you only notice when they are missing.",
    feat1Title: "Signed updates",
    feat1Body:
      "Every release is signed and verified before it installs. A failed check stops the update instead of running it.",
    feat2Title: "Real resume",
    feat2Body:
      "Close the app in the middle of a 12 GB file. Each connection resumes from its own offset on launch.",
    feat3Title: "Tools that stay current",
    feat3Body:
      "One button installs or updates yt-dlp, ffmpeg and Deno. The background check runs at launch and every six hours, and one switch turns it off.",
    feat4Title: "Finishes what it started",
    feat4Body:
      "If a cover image or subtitle step fails after the media is on disk, the finished file is kept and added to history.",
    feat5Title: "Built-in player",
    feat5Body:
      "Play finished video and audio inside Zylra, with speed control and remuxing for containers it does not natively read.",
    feat6Title: "Smart categories",
    feat6Body:
      "Finished files land in Videos, Audio, Programs, Documents, Archives or Images on their own.",
    feat7Title: "Turtle Mode",
    feat7Body:
      "One switch caps every transfer, so calls and shared Wi-Fi stop competing for bandwidth.",
    feat8Title: "Bilingual by design",
    feat8Body:
      "Every string ships in English and Arabic, with a right-to-left layout built from logical properties, not a mirrored hack.",

    specTitle: "What ships today",
    specLead: "No roadmap promises on this page. This is what the current build does.",
    specEngine: "Engines",
    specEngineValue: "Segmented HTTP downloader · yt-dlp",
    specConnections: "Connections",
    specConnectionsValue: "1 to 16 parallel range requests",
    specConcurrent: "Concurrent",
    specConcurrentValue: "1 to 6 downloads, separate cancel per item",
    specResume: "Resume",
    specResumeValue: "Per-chunk part files · yt-dlp -c",
    specFormats: "Formats",
    specFormatsValue: "Up to 4K · MP3, M4A, Opus, FLAC, WAV",
    specPlayer: "Player",
    specPlayerValue: "Built-in HTTP 206 range server",
    specExtension: "Extension",
    specExtensionValue: "Chrome, Edge, Brave, Opera, Vivaldi, Firefox",
    specStorage: "Storage",
    specStorageValue: "Local SQLite: queue, settings, history",
    specLanguages: "Languages",
    specLanguagesValue: "English and Arabic with full RTL",
    specPlatforms: "Platforms",
    specPlatformsValue: "Linux · Windows · macOS",
    specLicense: "License",
    specLicenseValue: "MIT",

    faqTitle: "Questions people ask first",
    faqLead: "Short answers, without the marketing.",
    faq1Q: "Does Zylra send my links anywhere?",
    faq1A:
      "No. The queue, history and settings live in one local SQLite file, and requests go from your computer straight to the host you asked for.",
    faq2Q: "Do I have to install yt-dlp or ffmpeg myself?",
    faq2A:
      "No. A missing binary is downloaded, checksum-verified and kept inside Zylra's data folder. Anything already on your PATH is detected and shown in Settings.",
    faq3Q: "What happens if a download is interrupted?",
    faq3A:
      "Part files stay on disk and the item is recovered at launch. Direct files resume chunk by chunk; media continues with yt-dlp -c.",
    faq4Q: "What does the extension ask for?",
    faq4A:
      "Native messaging, context menus, the active tab, storage and notifications. It cannot read your history and does not ask for access to every site.",

    dlTitle: "Download Zylra",
    dlLead:
      "Pick the package for your system. Linux ships as .deb and AppImage, Windows as an installer, macOS as a DMG.",
    dlAll: "See every release",
    dlNote: "Signed builds · checksums published with every release",
    platformLinux: "Linux",
    platformWindows: "Windows",
    platformMac: "macOS",
    platformUnknown: "your system",

    footerTagline: "A local-first download studio for Linux, Windows and macOS.",
    footerProduct: "Product",
    footerResources: "Resources",
    footerInstall: "Install",
    footerReleases: "Releases",
    footerDocs: "Documentation",
    footerLicenseLink: "License",
    footerIssues: "Issues",
    footerRights: "Built with Tauri, Rust and React.",
  },
  ar: {
    navHow: "كيف يعمل",
    navEngine: "المحرك",
    navInterface: "الواجهة",
    navExtension: "الإضافة",
    navDownload: "تحميل",
    navSource: "GitHub",
    themeLabel: "المظهر",
    light: "فاتح",
    dark: "داكن",
    langLabel: "اللغة",

    heroMeta: "الإصدار {version} · لينكس وويندوز وماك",
    heroMetaFallback: "مدير تنزيل مكتبي للينكس وويندوز وماك",
    heroTitle: "كل تنزيل، بهندسة.",
    heroLead:
      "يقسّم زيلرا الملفات الكبيرة على 16 اتصالاً، ويسلّم صفحات الفيديو إلى yt-dlp، ويُبقي القائمة كلها على جهازك. تطبيق واحد هادئ، بالعربية والإنجليزية.",
    downloadFor: "تحميل لـ",
    viewAll: "كل الإصدارات",
    checkingRelease: "جارٍ التحقق من أحدث إصدار…",
    latestRelease: "أحدث إصدار",
    heroNote: "مجاني ومفتوح المصدر برخصة MIT.",

    statConnections: "اتصال متوازٍ",
    statConcurrent: "تنزيلات في وقت واحد",
    statPlatforms: "أنظمة مكتبية",
    statLanguages: "لغتان بدعم RTL كامل",

    howTitle: "الصق رابطاً. هذا هو الإعداد.",
    howLead:
      "بلا حساب، بلا خدمة مرافقة، وبلا رحلة إلى السحابة. يقرأ زيلرا الرابط ويوجّهه إلى المحرك المناسب وحده.",
    step1Title: "الصق أو أفلت",
    step1Body:
      "الصق مجموعة روابط، أو استورد ملفاً نصياً، أو أفلتها على النافذة. تُكتشف التكرارات قبل أن تصل إلى القائمة.",
    step2Title: "الرابط يختار المحرك",
    step2Body:
      "الملفات المباشرة تذهب إلى المنزّل متعدد الاتصالات، وصفحات الفيديو والصوت تذهب إلى yt-dlp بالجودة التي تختارها.",
    step3Title: "تابع الانتهاء أو شغّل الملف",
    step3Body:
      "تابع كل اتصال، وأوقف واستأنف عبر إعادة التشغيل، ثم شغّل الوسائط المنتهية داخل زيلرا.",

    engineTitle: "محركان، قائمة واحدة",
    engineLead:
      "الملفات المباشرة وصفحات الوسائط تتصرف بشكل مختلف، لذا يعالجها زيلرا بشكل مختلف. ويمكنك تجاوز الاختيار لكل دفعة.",
    engine1Title: "ملفات مباشرة، اتصالات كثيرة",
    engine1Body:
      "يسأل زيلرا الخادم عن حجم الملف، ثم يقسّمه إلى أجزاء ويسحبها بالتوازي. الاستئناف والتحقق من ETag وSHA-256 الاختياري ضمن الأساس.",
    engine1Point1: "من 1 إلى 16 اتصالاً بإعادة توزيع أثناء العمل",
    engine1Point2: "ملف جزئي لكل قطعة، استئناف آمن بلا كتابات تالفة",
    engine1Point3: "حد سرعة ونمط سلحفاة بمفتاح واحد",
    engine2Title: "فيديو وصوت عبر yt-dlp",
    engine2Body:
      "تكامل كامل مع yt-dlp بإعدادات جودة حتى 4K، وقوائم تشغيل، وترجمات، وSponsorBlock. الإيقاف ينهي مجموعة العمليات بنظافة.",
    engine2Point1: "من 1 إلى 6 تنزيلات وسائط في الوقت نفسه",
    engine2Point2: "جودة وصيغة صوت وترجمة وقص لكل رابط",
    engine2Point3: "تثبيت وتحديث yt-dlp وffmpeg وDeno نيابةً عنك",

    interfaceTitle: "قائمة هادئة، لا لوحة قيادة",
    interfaceLead:
      "مبنية حول قائمة التنزيلات. أربعة ألوان، فاتح وداكن، وعربية وإنجليزية بتخطيط يمين-يسار حقيقي.",
    galleryLabel: "لقطات",
    shotDark: "التنزيلات، داكن",
    shotRtl: "التنزيلات، عربي، فاتح",
    shotPlayer: "المشغل المدمج",
    shotSettings: "الإعدادات والمكتبات",
    tryTitle: "جرّب الواجهة الحقيقية",
    tryLead:
      "واجهة React نفسها في وضع العرض: بلا تثبيت وبلا خادم. بدّل الصفحات وافتح تنزيلاً لترى القائمة تستجيب.",
    accentLabel: "اللون",

    extTitle: "تعيش في متصفحك أيضاً",
    extLead:
      "ثبّت الإضافة مرة واحدة ليصبح أي صفحة تنزيلاً. المتصفح يرسل الرابط فقط، وزيلرا ينفّذ بالمحركات نفسها على جهازك.",
    extBrowsers: "كروم · إيدج · برايف · أوبرا · فيفالدي · فايرفوكس",
    extStep1:
      "افتح صفحة الإضافة في زيلرا واضغط «أضفها إلى المتصفح». يثبّت الإضافة وأيقونتها ثم يفتح المتصفح.",
    extStep2:
      "بعدها يبدأ زيلرا مع تشغيل الجهاز، فتبقى الإضافة تعمل حتى والنافذة مغلقة.",
    extStep3: "اختر فيديو، اضغط تنزيل، ويدخل القائمة نفسها.",
    extChrome: "ملف كروم",
    extFirefox: "ملف فايرفوكس",
    extNote: "تواصل محلي فقط. بلا خادم، بلا حساب، وبلا وصول لتبويبات لم تخترها.",
    extAutoTitle: "أو ثبّتها من الطرفية",
    extAutoLead:
      "تفضل سطر الأوامر؟ هذا يكتب السياسة المحلية نفسها من الموقع.",
    extAutoNote: "يطلب كلمة المرور مرة واحدة على لينكس وماك. بلا صلاحيات مدير على ويندوز.",
    extCopy: "انسخ الأمر",
    extCopied: "تم النسخ",
    extManual: "أو ثبّت الملف يدوياً",

    featTitle: "تطبيق صغير، أساس متين",
    featLead: "الأجزاء التي لا تلاحظها إلا عند غيابها.",
    feat1Title: "تحديثات موقّعة",
    feat1Body:
      "كل إصدار موقّع ويُتحقق منه قبل التثبيت. فشل التحقق يوقف التحديث بدل تشغيله.",
    feat2Title: "استئناف حقيقي",
    feat2Body:
      "أغلق التطبيق في منتصف ملف بحجم 12 GB. كل اتصال يستأنف من موضعه عند التشغيل.",
    feat3Title: "مكتبات تبقى محدّثة",
    feat3Body:
      "زر واحد يثبّت أو يحدّث yt-dlp وffmpeg وDeno. الفحص التلقائي يعمل عند التشغيل وكل ست ساعات، ومفتاح واحد يوقفه.",
    feat4Title: "يُكمل ما بدأه",
    feat4Body:
      "إذا فشلت خطوة الغلاف أو الترجمة بعد وصول الوسائط إلى القرص، يُحفظ الملف المنتهي ويُضاف إلى السجل.",
    feat5Title: "مشغل مدمج",
    feat5Body:
      "شغّل الفيديو والصوت داخل زيلرا، بتحكم بالسرعة وإعادة تجهيز للحاويات غير المدعومة أصلاً.",
    feat6Title: "فئات ذكية",
    feat6Body:
      "الملفات المنتهية تصل وحدها إلى الفيديو أو الصوت أو البرامج أو المستندات أو المضغوط أو الصور.",
    feat7Title: "نمط السلحفاة",
    feat7Body:
      "مفتاح واحد يخفض كل التنزيلات، فتتوقف المكالمات وشبكة Wi-Fi المشتركة عن التنافس.",
    feat8Title: "ثنائي اللغة بالتصميم",
    feat8Body:
      "كل نص يأتي بالعربية والإنجليزية، بتخطيط RTL مبني على خصائص CSS منطقية لا على حيلة معكوسة.",

    specTitle: "ما يصل اليوم",
    specLead: "لا وعود خارطة طريق هنا. هذه قدرات البناء الحالي.",
    specEngine: "المحركات",
    specEngineValue: "منزّل HTTP مجزّأ · yt-dlp",
    specConnections: "الاتصالات",
    specConnectionsValue: "من 1 إلى 16 طلب نطاقات متوازٍ",
    specConcurrent: "التزامن",
    specConcurrentValue: "من 1 إلى 6 تنزيلات، إلغاء مستقل لكل عنصر",
    specResume: "الاستئناف",
    specResumeValue: "ملفات أجزاء لكل قطعة · yt-dlp -c",
    specFormats: "الصيغ",
    specFormatsValue: "حتى 4K · MP3 وM4A وOpus وFLAC وWAV",
    specPlayer: "المشغل",
    specPlayerValue: "خادم نطاقات HTTP 206 مدمج",
    specExtension: "الإضافة",
    specExtensionValue: "كروم وإيدج وبرايف وأوبرا وفيفالدي وفايرفوكس",
    specStorage: "التخزين",
    specStorageValue: "SQLite محلي: القائمة والإعدادات والسجل",
    specLanguages: "اللغات",
    specLanguagesValue: "العربية والإنجليزية بدعم RTL كامل",
    specPlatforms: "الأنظمة",
    specPlatformsValue: "لينكس · ويندوز · ماك",
    specLicense: "الرخصة",
    specLicenseValue: "MIT",

    faqTitle: "أسئلة تُطرح أولاً",
    faqLead: "أجوبة قصيرة، بلا تسويق.",
    faq1Q: "هل يرسل زيلرا روابطي إلى أي مكان؟",
    faq1A:
      "لا. القائمة والسجل والإعدادات في ملف SQLite محلي واحد، والطلبات تخرج من جهازك مباشرة إلى المضيف الذي طلبته.",
    faq2Q: "هل يجب أن أثبّت yt-dlp أو ffmpeg بنفسي؟",
    faq2A:
      "لا. الأداة الناقصة تُحمَّل ويُتحقق من بصمتها وتُحفظ داخل مجلد بيانات زيلرا. وأي نسخة موجودة في PATH تُكتشف وتظهر في الإعدادات.",
    faq3Q: "ماذا يحدث إذا انقطع التنزيل؟",
    faq3A:
      "تبقى ملفات الأجزاء على القرص ويُستعاد العنصر عند التشغيل. الملفات المباشرة تستأنف قطعة بقطعة، والوسائط تكمل عبر yt-dlp -c.",
    faq4Q: "ماذا تطلب الإضافة من المتصفح؟",
    faq4A:
      "Native Messaging وقوائم السياق والتبويب النشط والتخزين والإشعارات. لا تقرأ سجلك ولا تطلب الوصول إلى كل المواقع.",

    dlTitle: "نزّل زيلرا",
    dlLead:
      "اختر حزمة نظامك. لينكس بحزم .deb وAppImage، وويندوز بمثبّت، وماك بملف DMG.",
    dlAll: "كل الإصدارات",
    dlNote: "بناءات موقّعة · بصمات تُنشر مع كل إصدار",
    platformLinux: "لينكس",
    platformWindows: "ويندوز",
    platformMac: "ماك",
    platformUnknown: "نظامك",

    footerTagline: "استوديو تنزيل محلي أولاً للينكس وويندوز وماك.",
    footerProduct: "المنتج",
    footerResources: "المصادر",
    footerInstall: "التثبيت",
    footerReleases: "الإصدارات",
    footerDocs: "التوثيق",
    footerLicenseLink: "الرخصة",
    footerIssues: "المشاكل",
    footerRights: "مبني بـ Tauri وRust وReact.",
  },
} as const;

type Copy = Record<keyof (typeof copy)["en"], string>;

const INSTALL_COMMANDS = {
  linux: "curl -fsSL https://zylra.aetherdz.cv/extension/install-linux.sh | bash",
  windows: "irm https://zylra.aetherdz.cv/extension/install-windows.ps1 | iex",
  macos: "curl -fsSL https://zylra.aetherdz.cv/extension/install-macos.sh | bash",
} as const;

const BASE = import.meta.env.BASE_URL;
// The live demo is built by `npm run build:site` into <site>/app/. A host that
// only builds this package (the Vercel project) has no copy, so it falls back
// to the GitHub Pages build instead of embedding a 404.
const DEMO =
  import.meta.env.VITE_DEMO_URL ??
  (BASE === "/" ? "https://aetherdz.github.io/zylra/app/" : `${BASE}app/`);

const REPO = "Aetherdz/zylra";
const RELEASES = `https://github.com/${REPO}/releases/latest`;
const API = `https://api.github.com/repos/${REPO}/releases/latest`;

const SHOTS: Array<{ key: Shot; file: string }> = [
  { key: "dark", file: "zylra-downloads-dark.png" },
  { key: "rtl", file: "zylra-downloads-rtl.png" },
  { key: "player", file: "zylra-player.png" },
  { key: "settings", file: "zylra-settings.png" },
];

function detectPlatform(): "linux" | "windows" | "macos" | "unknown" {
  const value = navigator.userAgent.toLowerCase();
  if (value.includes("win")) return "windows";
  if (value.includes("mac")) return "macos";
  if (value.includes("linux") || value.includes("x11")) return "linux";
  return "unknown";
}

function pickAsset(
  release: Release | null,
  platform: "linux" | "windows" | "macos" | "unknown",
): { name: string; url: string } | null {
  if (!release) return null;
  const assets = release.assets.filter(
    (asset) => !/sha256|sig|latest\.json/i.test(asset.name),
  );
  const order: RegExp[] =
    platform === "windows"
      ? [/\.exe$/i, /\.msi$/i]
      : platform === "macos"
        ? [/\.dmg$/i, /\.app\.tar\.gz$/i]
        : platform === "linux"
          ? [/\.appimage$/i, /\.deb$/i, /\.rpm$/i]
          : [/\.appimage$/i, /\.exe$/i, /\.dmg$/i];
  for (const pattern of order) {
    const found = assets.find((asset) => pattern.test(asset.name));
    if (found) return { name: found.name, url: found.browser_download_url };
  }
  return null;
}

function listPlatformAssets(
  release: Release | null,
): Array<{ label: string; name: string; url: string }> {
  if (!release) return [];
  const assets = release.assets.filter(
    (asset) => !/sha256|sig|latest\.json/i.test(asset.name),
  );
  const targets: Array<{ label: string; pattern: RegExp }> = [
    { label: "Windows", pattern: /\.exe$/i },
    { label: "macOS", pattern: /\.dmg$/i },
    { label: "Linux · AppImage", pattern: /\.appimage$/i },
    { label: "Linux · deb", pattern: /\.deb$/i },
  ];
  const out: Array<{ label: string; name: string; url: string }> = [];
  for (const target of targets) {
    const found = assets.find((asset) => target.pattern.test(asset.name));
    if (found) {
      out.push({
        label: target.label,
        name: found.name,
        url: found.browser_download_url,
      });
    }
  }
  return out;
}

function extensionAssets(release: Release | null): { chrome?: string; firefox?: string } {
  if (!release) return {};
  const find = (pattern: RegExp) =>
    release.assets.find((asset) => pattern.test(asset.name))?.browser_download_url;
  return {
    chrome: find(/extension.*chrom(e|ium).*\.zip$/i),
    firefox: find(/extension.*firefox.*\.zip$/i),
  };
}

function useRelease() {
  const [release, setRelease] = useState<Release | null>(null);

  useEffect(() => {
    let cancelled = false;
    async function load() {
      try {
        const response = await fetch(API, {
          headers: { Accept: "application/vnd.github+json" },
        });
        if (!response.ok) throw new Error(`HTTP ${response.status}`);
        const data = (await response.json()) as Release;
        if (!cancelled) setRelease(data);
      } catch {
        // The page still works without the API: links fall back to /releases.
      }
    }
    void load();
    return () => {
      cancelled = true;
    };
  }, []);

  return release;
}

function initial<K extends string>(key: string, allowed: readonly K[], fallback: K): K {
  if (typeof window === "undefined") return fallback;
  const value = new URLSearchParams(window.location.search).get(key);
  return allowed.includes(value as K) ? (value as K) : fallback;
}

export default function App() {
  const [lang, setLang] = useState<Lang>(() => initial("lang", ["en", "ar"], "en"));
  const [theme, setTheme] = useState<Theme>(() => initial("theme", ["light", "dark"], "light"));
  const [accent, setAccent] = useState<Accent>(() =>
    initial("accent", ["emerald", "sky", "vermilion", "cobalt"], "emerald"),
  );
  const [shot, setShot] = useState<Shot>("dark");
  const [copied, setCopied] = useState(false);
  const [installOs, setInstallOs] = useState<"linux" | "windows" | "macos">(() => {
    const detected = detectPlatform();
    return detected === "windows" || detected === "macos" ? detected : "linux";
  });
  const release = useRelease();
  const platform = useMemo(detectPlatform, []);
  const t: Copy = copy[lang] as Copy;

  useEffect(() => {
    const root = document.documentElement;
    root.lang = lang;
    root.dir = lang === "ar" ? "rtl" : "ltr";
    root.dataset.theme = theme;
    root.dataset.accent = accent;
  }, [lang, theme, accent]);

  const version = (release?.tag_name ?? "").replace(/^v/, "");
  const heroMeta = version
    ? t.heroMeta.replace("{version}", version)
    : t.heroMetaFallback;
  const asset = pickAsset(release, platform);
  const platformLabel =
    platform === "windows"
      ? t.platformWindows
      : platform === "macos"
        ? t.platformMac
        : platform === "linux"
          ? t.platformLinux
          : t.platformUnknown;
  const platforms = listPlatformAssets(release);
  const ext = extensionAssets(release);

  const shotLabels: Record<Shot, string> = {
    dark: t.shotDark,
    rtl: t.shotRtl,
    player: t.shotPlayer,
    settings: t.shotSettings,
  };
  const activeShot = SHOTS.find((entry) => entry.key === shot) ?? SHOTS[0];

  return (
    <div className="site">
      <a className="skip-link" href="#main">
        {lang === "ar" ? "تجاوز إلى المحتوى" : "Skip to content"}
      </a>

      <header className="site-header">
        <div className="wrap header-inner">
          <a className="brand" href="#top" aria-label="Zylra">
            <BrandMark size={30} />
            <span>Zylra</span>
          </a>

          <nav className="nav-links" aria-label="Sections">
            <a href="#how">{t.navHow}</a>
            <a href="#engine">{t.navEngine}</a>
            <a href="#interface">{t.navInterface}</a>
            <a href="#extension">{t.navExtension}</a>
            <a href="#download">{t.navDownload}</a>
          </nav>

          <div className="header-controls">
            <button
              type="button"
              className="icon-btn"
              onClick={() => setTheme(theme === "light" ? "dark" : "light")}
              aria-label={`${t.themeLabel}: ${theme === "light" ? t.light : t.dark}`}
              title={`${t.themeLabel}: ${theme === "light" ? t.light : t.dark}`}
            >
              {theme === "light" ? (
                <svg viewBox="0 0 24 24" width="17" height="17" aria-hidden="true">
                  <path
                    d="M12 4.5v-2M12 21.5v-2M4.5 12h-2M21.5 12h-2M6.7 6.7 5.3 5.3M18.7 18.7l-1.4-1.4M17.3 6.7l1.4-1.4M5.3 18.7l1.4-1.4"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="1.6"
                    strokeLinecap="round"
                  />
                  <circle cx="12" cy="12" r="4" fill="none" stroke="currentColor" strokeWidth="1.6" />
                </svg>
              ) : (
                <svg viewBox="0 0 24 24" width="17" height="17" aria-hidden="true">
                  <path
                    d="M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5Z"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="1.6"
                    strokeLinejoin="round"
                  />
                </svg>
              )}
            </button>
            <div className="lang-toggle" role="group" aria-label={t.langLabel}>
              <button
                type="button"
                className={lang === "en" ? "active" : ""}
                onClick={() => setLang("en")}
              >
                EN
              </button>
              <button
                type="button"
                className={lang === "ar" ? "active" : ""}
                onClick={() => setLang("ar")}
              >
                ع
              </button>
            </div>
            <a
              className="icon-btn"
              href={`https://github.com/${REPO}`}
              target="_blank"
              rel="noreferrer"
              aria-label={t.navSource}
              title={t.navSource}
            >
              <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
                <path
                  fill="currentColor"
                  d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82a7.4 7.4 0 0 1 2-.27c.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8Z"
                />
              </svg>
            </a>
          </div>
        </div>
      </header>

      <main id="main">
        <section className="hero" id="top">
          <div className="wrap hero-grid">
            <div className="hero-copy">
              <p className="hero-meta">{heroMeta}</p>
              <h1>{t.heroTitle}</h1>
              <p className="hero-lead">{t.heroLead}</p>
              <div className="hero-actions">
                <a className="btn btn-solid" href={asset?.url ?? RELEASES} target="_blank" rel="noreferrer">
                  {t.downloadFor} {platformLabel}
                </a>
                <a className="btn btn-ghost" href={RELEASES} target="_blank" rel="noreferrer">
                  {t.viewAll}
                </a>
              </div>
              <p className="hero-note">
                {asset ? (
                  <>
                    <span className="file" dir="ltr">{asset.name}</span> · {t.heroNote}
                  </>
                ) : release ? (
                  <>
                    {t.latestRelease} <span dir="ltr">{release.tag_name}</span> · {t.heroNote}
                  </>
                ) : (
                  t.heroNote
                )}
              </p>
            </div>

            <div className="hero-visual">
              <img
                src={`${BASE}screenshots/${SHOTS[0].file}`}
                alt={t.shotDark}
                width={2360}
                height={1600}
                loading="eager"
              />
            </div>
          </div>

          <div className="wrap stats">
            <div>
              <strong>16</strong>
              <span>{t.statConnections}</span>
            </div>
            <div>
              <strong>6</strong>
              <span>{t.statConcurrent}</span>
            </div>
            <div>
              <strong>3</strong>
              <span>{t.statPlatforms}</span>
            </div>
            <div>
              <strong>2</strong>
              <span>{t.statLanguages}</span>
            </div>
          </div>
        </section>

        <section className="section" id="how">
          <div className="wrap">
            <div className="section-head">
              <h2 className="section-title">{t.howTitle}</h2>
              <p className="section-lead">{t.howLead}</p>
            </div>
            <ol className="steps">
              {[
                [t.step1Title, t.step1Body],
                [t.step2Title, t.step2Body],
                [t.step3Title, t.step3Body],
              ].map(([title, body], index) => (
                <li className="step" key={title}>
                  <span className="step-index">0{index + 1}</span>
                  <h3>{title}</h3>
                  <p>{body}</p>
                </li>
              ))}
            </ol>
          </div>
        </section>

        <section className="section" id="engine">
          <div className="wrap">
            <div className="section-head">
              <h2 className="section-title">{t.engineTitle}</h2>
              <p className="section-lead">{t.engineLead}</p>
            </div>
            <div className="engines">
              <article className="engine">
                <span className="engine-tag">01</span>
                <h3>{t.engine1Title}</h3>
                <p>{t.engine1Body}</p>
                <ul>
                  <li>{t.engine1Point1}</li>
                  <li>{t.engine1Point2}</li>
                  <li>{t.engine1Point3}</li>
                </ul>
              </article>
              <article className="engine">
                <span className="engine-tag">02</span>
                <h3>{t.engine2Title}</h3>
                <p>{t.engine2Body}</p>
                <ul>
                  <li>{t.engine2Point1}</li>
                  <li>{t.engine2Point2}</li>
                  <li>{t.engine2Point3}</li>
                </ul>
              </article>
            </div>
          </div>
        </section>

        <section className="section" id="interface">
          <div className="wrap">
            <div className="section-head">
              <h2 className="section-title">{t.interfaceTitle}</h2>
              <p className="section-lead">{t.interfaceLead}</p>
            </div>

            <div className="gallery">
              <div className="gallery-tabs" role="tablist" aria-label={t.galleryLabel}>
                {SHOTS.map((entry) => (
                  <button
                    key={entry.key}
                    type="button"
                    role="tab"
                    aria-selected={shot === entry.key}
                    className={shot === entry.key ? "active" : ""}
                    onClick={() => setShot(entry.key)}
                  >
                    {shotLabels[entry.key]}
                  </button>
                ))}
              </div>
              <figure className="shot-frame">
                <img
                  key={activeShot.key}
                  src={`${BASE}screenshots/${activeShot.file}`}
                  alt={shotLabels[activeShot.key]}
                  width={2360}
                  height={1600}
                  loading="lazy"
                />
              </figure>
            </div>

            <div className="skin">
              <div className="skin-row">
                <span className="skin-label">{t.accentLabel}</span>
                <div className="swatches">
                  {(["emerald", "sky", "vermilion", "cobalt"] as Accent[]).map((value) => (
                    <button
                      key={value}
                      type="button"
                      className={accent === value ? "swatch active" : "swatch"}
                      data-swatch={value}
                      onClick={() => setAccent(value)}
                      aria-label={value}
                      aria-pressed={accent === value}
                    />
                  ))}
                </div>
                <span className="skin-label">{t.themeLabel}</span>
                <div className="segmented">
                  <button
                    type="button"
                    className={theme === "light" ? "active" : ""}
                    onClick={() => setTheme("light")}
                  >
                    {t.light}
                  </button>
                  <button
                    type="button"
                    className={theme === "dark" ? "active" : ""}
                    onClick={() => setTheme("dark")}
                  >
                    {t.dark}
                  </button>
                </div>
                <span className="skin-label">{t.langLabel}</span>
                <div className="segmented">
                  <button
                    type="button"
                    className={lang === "en" ? "active" : ""}
                    onClick={() => setLang("en")}
                  >
                    English
                  </button>
                  <button
                    type="button"
                    className={lang === "ar" ? "active" : ""}
                    onClick={() => setLang("ar")}
                  >
                    العربية
                  </button>
                </div>
              </div>

              <div className="try-head">
                <h3>{t.tryTitle}</h3>
                <p>{t.tryLead}</p>
              </div>
              <div className="live-frame">
                <iframe
                  key={`${theme}-${lang}-${accent}`}
                  src={`${DEMO}?demo&theme=${theme}&lang=${lang}&accent=${accent}`}
                  title={t.tryTitle}
                  loading="lazy"
                />
              </div>
            </div>
          </div>
        </section>

        <section className="section" id="extension">
          <div className="wrap extension-grid">
            <div>
              <h2 className="section-title">{t.extTitle}</h2>
              <p className="section-lead">{t.extLead}</p>
              <p className="ext-browsers">{t.extBrowsers}</p>
            </div>
            <ol className="ext-steps">
              <li>
                <span className="step-index">01</span>
                <p>{t.extStep1}</p>
              </li>
              <li>
                <span className="step-index">02</span>
                <p>{t.extStep2}</p>
              </li>
              <li>
                <span className="step-index">03</span>
                <p>{t.extStep3}</p>
              </li>
            </ol>
          </div>

          <div className="wrap">
                <div className="install-box">
                  <h3>{t.extAutoTitle}</h3>
                  <p className="install-lead">{t.extAutoLead}</p>

                  <div className="os-tabs" role="tablist" aria-label={t.extAutoTitle}>
                    {(["linux", "windows", "macos"] as const).map((value) => (
                      <button
                        key={value}
                        type="button"
                        role="tab"
                        aria-selected={installOs === value}
                        className={installOs === value ? "active" : ""}
                        onClick={() => {
                          setInstallOs(value);
                          setCopied(false);
                        }}
                      >
                        {value === "linux"
                          ? t.platformLinux
                          : value === "windows"
                            ? t.platformWindows
                            : t.platformMac}
                      </button>
                    ))}
                  </div>

                  <div className="cmd-row">
                    <code dir="ltr">{INSTALL_COMMANDS[installOs]}</code>
                    <button
                      type="button"
                      className="copy-btn"
                      onClick={() => {
                        void navigator.clipboard
                          ?.writeText(INSTALL_COMMANDS[installOs])
                          .then(() => setCopied(true))
                          .catch(() => setCopied(false));
                      }}
                    >
                      {copied ? t.extCopied : t.extCopy}
                    </button>
                  </div>

                  <p className="install-note">{t.extAutoNote}</p>
                  <p className="install-note">{t.extNote}</p>

                  <p className="manual-links">
                    <span>{t.extManual}</span>
                    <a href={ext.chrome ?? RELEASES} target="_blank" rel="noreferrer">
                      {t.extChrome}
                    </a>
                    <a href={ext.firefox ?? RELEASES} target="_blank" rel="noreferrer">
                      {t.extFirefox}
                    </a>
                  </p>
                </div>
          </div>
        </section>

        <section className="section" id="features">
          <div className="wrap">
            <div className="section-head">
              <h2 className="section-title">{t.featTitle}</h2>
              <p className="section-lead">{t.featLead}</p>
            </div>
            <div className="features">
              {[
                [t.feat1Title, t.feat1Body],
                [t.feat2Title, t.feat2Body],
                [t.feat3Title, t.feat3Body],
                [t.feat4Title, t.feat4Body],
                [t.feat5Title, t.feat5Body],
                [t.feat6Title, t.feat6Body],
                [t.feat7Title, t.feat7Body],
                [t.feat8Title, t.feat8Body],
              ].map(([title, body]) => (
                <article className="feature" key={title}>
                  <h3>{title}</h3>
                  <p>{body}</p>
                </article>
              ))}
            </div>
          </div>
        </section>

        <section className="section" id="spec">
          <div className="wrap spec-grid">
            <div className="section-head">
              <h2 className="section-title">{t.specTitle}</h2>
              <p className="section-lead">{t.specLead}</p>
            </div>
            <dl className="spec-list">
              {(
                [
                  [t.specEngine, t.specEngineValue],
                  [t.specConnections, t.specConnectionsValue],
                  [t.specConcurrent, t.specConcurrentValue],
                  [t.specResume, t.specResumeValue],
                  [t.specFormats, t.specFormatsValue],
                  [t.specPlayer, t.specPlayerValue],
                  [t.specExtension, t.specExtensionValue],
                  [t.specStorage, t.specStorageValue],
                  [t.specLanguages, t.specLanguagesValue],
                  [t.specPlatforms, t.specPlatformsValue],
                  [t.specLicense, t.specLicenseValue],
                ] as const
              ).map(([label, value]) => (
                <div className="spec-row" key={label}>
                  <dt>{label}</dt>
                  <dd>{value}</dd>
                </div>
              ))}
            </dl>
          </div>
        </section>

        <section className="section" id="faq">
          <div className="wrap faq-grid">
            <div className="section-head">
              <h2 className="section-title">{t.faqTitle}</h2>
              <p className="section-lead">{t.faqLead}</p>
            </div>
            <div className="faq-list">
              {[
                [t.faq1Q, t.faq1A],
                [t.faq2Q, t.faq2A],
                [t.faq3Q, t.faq3A],
                [t.faq4Q, t.faq4A],
              ].map(([question, answer]) => (
                <details key={question}>
                  <summary>{question}</summary>
                  <p>{answer}</p>
                </details>
              ))}
            </div>
          </div>
        </section>

        <section className="section download" id="download">
          <div className="wrap download-grid">
            <div>
              <h2 className="section-title">{t.dlTitle}</h2>
              <p className="section-lead">{t.dlLead}</p>
              <div className="hero-actions">
                <a className="btn btn-solid" href={asset?.url ?? RELEASES} target="_blank" rel="noreferrer">
                  {t.downloadFor} {platformLabel}
                </a>
                <a className="btn btn-ghost" href={RELEASES} target="_blank" rel="noreferrer">
                  {t.dlAll}
                </a>
              </div>
              <p className="fine-print">{t.dlNote}</p>
            </div>
            <div className="platforms">
              {platforms.length > 0 ? (
                platforms.map((item) => (
                  <a key={item.name} className="platform" href={item.url} target="_blank" rel="noreferrer">
                    <span>{item.label}</span>
                    <small>{item.name}</small>
                  </a>
                ))
              ) : (
                <a className="platform" href={RELEASES} target="_blank" rel="noreferrer">
                  <span>{t.dlAll}</span>
                  <small>github.com/{REPO}/releases</small>
                </a>
              )}
            </div>
          </div>
        </section>
      </main>

      <footer className="site-footer">
        <div className="wrap footer-grid">
          <div className="footer-brand">
            <BrandMark size={34} />
            <div>
              <strong>Zylra</strong>
              <p>{t.footerTagline}</p>
            </div>
          </div>
          <div className="footer-col">
            <span className="footer-title">{t.footerProduct}</span>
            <a href="#how">{t.navHow}</a>
            <a href="#engine">{t.navEngine}</a>
            <a href="#interface">{t.navInterface}</a>
            <a href="#extension">{t.navExtension}</a>
          </div>
          <div className="footer-col">
            <span className="footer-title">{t.footerResources}</span>
            <a href={`https://github.com/${REPO}#readme`} target="_blank" rel="noreferrer">
              {t.footerDocs}
            </a>
            <a href={RELEASES} target="_blank" rel="noreferrer">
              {t.footerReleases}
            </a>
            <a href={`https://github.com/${REPO}/blob/main/LICENSE`} target="_blank" rel="noreferrer">
              {t.footerLicenseLink}
            </a>
            <a href={`https://github.com/${REPO}/issues`} target="_blank" rel="noreferrer">
              {t.footerIssues}
            </a>
          </div>
          <div className="footer-col">
            <span className="footer-title">{t.footerInstall}</span>
            <a href={RELEASES} target="_blank" rel="noreferrer">
              {t.platformLinux}
            </a>
            <a href={RELEASES} target="_blank" rel="noreferrer">
              {t.platformWindows}
            </a>
            <a href={RELEASES} target="_blank" rel="noreferrer">
              {t.platformMac}
            </a>
          </div>
        </div>
        <div className="wrap footer-bottom">
          <span>© {new Date().getFullYear()} Zylra · MIT</span>
          <span>{t.footerRights}</span>
        </div>
      </footer>
    </div>
  );
}
