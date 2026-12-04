import { useEffect, useMemo, useState } from "react";
import { BrandMark } from "./BrandMark";

type Lang = "en" | "ar";
type Theme = "dark" | "light";
type Accent = "emerald" | "sky" | "vermilion" | "cobalt";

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
    navFeatures: "Engine",
    navInterface: "Interface",
    navDownload: "Download",
    navGithub: "GitHub",
    eyebrow: "v0.3.0 · MIT · Tauri 2 + Rust",
    heroTitle: "Every download, engineered.",
    heroLead:
      "Zylra splits direct files across up to 16 connections, hands media links to native yt-dlp, and stays out of the way. A local-first download studio that feels like a tool, not a webpage.",
    downloadFor: "Download for",
    otherPlatforms: "All platforms",
    viewSource: "View source",
    platformLinux: "Linux",
    platformWindows: "Windows",
    platformMac: "macOS",
    platformUnknown: "your platform",
    latest: "Latest release",
    fetching: "Checking the latest release…",
    fallback: "Open releases",
    metricConnections: "parallel connections",
    metricConcurrent: "concurrent downloads",
    metricAccents: "signal accents",
    metricLanguages: "languages, full RTL",
    engineEyebrow: "The engine",
    engineTitle: "Two engines. One queue.",
    engineLead:
      "Zylra reads the link, not a setting. Direct files go through a segmented Rust downloader. Media pages go to yt-dlp. You can override either, but you rarely need to.",
    idmTitle: "Segmented direct downloads",
    idmBody:
      "An HTTP range probe plans the file into chunks, then a worker pool pulls them over parallel connections. Resume, ETag validation and optional SHA-256 come standard.",
    idmPoint1: "1–16 connections with dynamic work distribution",
    idmPoint2: "Per-chunk part files, safe resume, no corrupt writes",
    idmPoint3: "Token-bucket rate limit and one-click Turtle Mode",
    ytdlpTitle: "Native media pipeline",
    ytdlpBody:
      "A first-class yt-dlp integration with 4K, 1440p, 1080p, 720p, MP3 and FLAC presets, playlists, subtitles and SponsorBlock. Processes are killed as a group on pause.",
    ytdlpPoint1: "1–6 concurrent media downloads",
    ytdlpPoint2: "Per-link video quality, audio format, subtitles & trim",
    ytdlpPoint3: "Auto-installed & updated yt-dlp, ffmpeg and deno",
    interfaceEyebrow: "The interface",
    interfaceTitle: "Studio carbon, signal emerald.",
    interfaceLead:
      "A dense, quiet interface built around the queue. Four accents, light and dark, English and Arabic — every state designed, not defaulted.",
    screenshotsLabel: "Captured from Zylra v0.3.0",
    shotDark: "Downloads (Dark · EN)",
    shotRtl: "Downloads (Light · Arabic RTL)",
    shotPlayer: "Built-in Rust Player",
    shotSettings: "Tools & Updater",
    accentLabel: "Accent",
    themeLabel: "Theme",
    light: "Light",
    dark: "Dark",
    langLabel: "Language",
    featureEyebrow: "What ships",
    featureTitle: "Small app. Serious plumbing.",
    feature1Title: "Signed self-updates",
    feature1Body:
      "A signed Tauri updater with a GitHub Releases fallback verifies every artifact before install and restarts into the new version.",
    feature2Title: "Real resume",
    feature2Body:
      "Pause a 12 GB ISO, close the app, reboot. Zylra keeps per-segment state in SQLite and picks up where each connection stopped.",
    feature3Title: "Smart categories",
    feature3Body:
      "Finished files land in Videos, Audio, Programs, Documents, Compressed or Images automatically — based on content type and extension.",
    feature4Title: "Turtle Mode",
    feature4Body:
      "One toggle drops every active download to a slower cap. Meetings, calls and shared Wi-Fi stop competing for bandwidth.",
    feature5Title: "Built-in Rust media player",
    feature5Body:
      "Play finished videos and audio directly inside Zylra over a token-gated Rust HTTP 206 range server, with speed control and FFmpeg remux fallback.",
    feature6Title: "Zero-setup dependencies",
    feature6Body:
      "Missing yt-dlp, ffmpeg or deno binaries are installed and SHA-256 verified into local app data automatically, and kept up to date on launch.",
    installEyebrow: "Get started",
    installTitle: "Install in one line.",
    installLead:
      "Download the package for your system, or build from source. Linux ships as .deb and AppImage, Windows as NSIS, macOS as DMG.",
    copy: "Copy",
    copied: "Copied",
    liveEyebrow: "Live preview",
    liveTitle: "The real interface, not a mockup.",
    liveBadge: "Interactive",
    liveNote:
      "This is the actual React interface running in demo mode — no installer, no backend. Scroll it, switch views and open a download to see the queue respond.",
    workEyebrow: "How it works",
    workTitle: "Three steps. No setup.",
    workLead:
      "No account, no companion service, no extension. Zylra is one desktop app with its own engine.",
    step1Title: "Paste or drop",
    step1Body:
      "Paste a batch of links, import a .txt list, or drag them onto the window. Duplicates are caught before they reach the queue.",
    step2Title: "The URL picks the engine",
    step2Body:
      "Direct files go to the segmented Rust engine, media pages go to native yt-dlp. You can override the choice per batch.",
    step3Title: "Download, then play",
    step3Body:
      "Watch per-segment progress, pause and resume across restarts, then play finished media inside Zylra.",
    specEyebrow: "Spec sheet",
    specTitle: "Everything that ships.",
    specLead:
      "No roadmap promises on this page — these are the capabilities implemented in the current build.",
    specEngine: "Engines",
    specEngineValue: "Segmented Rust engine · native yt-dlp",
    specConnections: "Connections",
    specConnectionsValue: "1–16 parallel range connections",
    specConcurrent: "Concurrent",
    specConcurrentValue: "1–6 downloads, separate cancel token",
    specResume: "Resume",
    specResumeValue: "Per-chunk part files · yt-dlp -c",
    specFormats: "Formats",
    specFormatsValue: "Up to 4K · MP3, M4A, Opus, FLAC, WAV",
    specPlayer: "Player",
    specPlayerValue: "Built-in HTTP 206 range server",
    specStorage: "Storage",
    specStorageValue: "Local SQLite · queue, settings, history",
    specLanguages: "Languages",
    specLanguagesValue: "English · العربية with full RTL",
    specPlatforms: "Platforms",
    specPlatformsValue: "Linux · Windows · macOS",
    specLicense: "License",
    specLicenseValue: "MIT",
    faqEyebrow: "Questions",
    faqTitle: "Short answers.",
    faqLead: "The things people ask before installing a download manager.",
    faq1Q: "Does Zylra send my links anywhere?",
    faq1A:
      "No. Queue, history and settings stay in a local SQLite file, and requests go from your machine straight to the host you asked for.",
    faq2Q: "Do I have to install yt-dlp or ffmpeg myself?",
    faq2A:
      "No. Missing binaries are downloaded, SHA-256 verified and kept current inside Zylra's app-data folder. A copy already on PATH is detected and reported in Settings.",
    faq3Q: "What happens if a download is interrupted?",
    faq3A:
      "Part files are kept and the item is recovered on launch. Direct files resume chunk by chunk; media continues with yt-dlp -c.",
    faq4Q: "Is the interface really bilingual?",
    faq4A:
      "Yes. Every string ships in English and Arabic, and the layout flips to RTL with logical CSS properties rather than a mirrored hack.",
    footerProduct: "Product",
    footerResources: "Resources",
    footerInstall: "Install",
    footerEngine: "Engine",
    footerInterface: "Interface",
    footerDownload: "Download",
    footerSource: "Source",
    footerLicenseLink: "MIT License",
    footerIssues: "Issues",
    footerRights: "Built with Tauri 2, Rust and React 19.",
    footerTagline: "A local-first download studio built with Tauri 2, Rust and React.",
    footerDocs: "Documentation",
    footerReleases: "Releases",
    footerLicense: "MIT License",
    mockTitle: "Downloads",
    mockSubtitle: "2 active · 1 done",
    mockAdd: "New download",
    mockUrl: "https://releases.ubuntu.com/24.04/ubuntu-24.04.iso",
    mockAddButton: "Download",
    mockRow1: "ubuntu-24.04-desktop-amd64.iso",
    mockRow1Meta: "releases.ubuntu.com · Programs",
    mockRow2: "Building a calm download manager",
    mockRow2Meta: "youtube.com · Videos",
    mockRow3: "design-system.fig",
    mockRow3Meta: "files.example.com · Documents",
    statusActive: "Downloading",
    statusDone: "Completed",
    speedTotal: "Total speed",
    engineBadgeIdm: "Multi-connection",
    engineBadgeYtdlp: "yt-dlp",
  },
  ar: {
    navFeatures: "المحرك",
    navInterface: "الواجهة",
    navDownload: "تحميل",
    navGithub: "GitHub",
    eyebrow: "v0.3.0 · MIT · Tauri 2 + Rust",
    heroTitle: "كل تنزيل، بهندسة.",
    heroLead:
      "يقسّم زيلرا الملفات المباشرة على حتى 16 اتصالًا، ويسلّم روابط الوسائط إلى yt-dlp الأصلي، ثم يبقى بعيدًا عن طريقك. استوديو تنزيل محلي أولًا يبدو كأداة، لا كصفحة ويب.",
    downloadFor: "تحميل لـ",
    otherPlatforms: "كل الأنظمة",
    viewSource: "عرض المصدر",
    platformLinux: "لينكس",
    platformWindows: "ويندوز",
    platformMac: "ماك",
    platformUnknown: "نظامك",
    latest: "أحدث إصدار",
    fetching: "جارٍ التحقق من أحدث إصدار…",
    fallback: "فتح الإصدارات",
    metricConnections: "اتصال متوازٍ",
    metricConcurrent: "تنزيل متزامن",
    metricAccents: "ألوان إشارة",
    metricLanguages: "لغتان بدعم RTL كامل",
    engineEyebrow: "المحرك",
    engineTitle: "محركان. قائمة واحدة.",
    engineLead:
      "يقرأ زيلرا الرابط، لا الإعداد. الملفات المباشرة تمر عبر منزّل Rust مجزّأ، وصفحات الوسائط تذهب إلى yt-dlp. يمكنك تجاوز أي منهما، لكنك نادرًا ما تحتاج.",
    idmTitle: "تنزيلات مباشرة مجزّأة",
    idmBody:
      "يفحص طلب النطاقات الملف ويخططه إلى أجزاء، ثم يسحبها فريق عمال عبر اتصالات متوازية. الاستئناف والتحقق من ETag وSHA-256 اختيارياً ضمن الأساسيات.",
    idmPoint1: "1–16 اتصالًا مع توزيع ديناميكي للعمل",
    idmPoint2: "ملف جزئي لكل قطعة، استئناف آمن دون كتابات تالفة",
    idmPoint3: "حد سرعة ونمط السلحفاة بضغطة واحدة",
    ytdlpTitle: "خط وسائط أصلي",
    ytdlpBody:
      "تكامل كامل مع yt-dlp بإعدادات 4K و1440p و1080p و720p وMP3 وFLAC، وقوائم تشغيل وترجمات وSponsorBlock. تُقتل العمليات كمجموعة عند الإيقاف.",
    ytdlpPoint1: "1–6 تنزيلات وسائط متزامنة",
    ytdlpPoint2: "اختيار الجودة والصوت والترجمة وقص المدة لكل رابط",
    ytdlpPoint3: "تثبيت وتحديث تلقائي لأدوات yt-dlp وffmpeg وdeno",
    interfaceEyebrow: "الواجهة",
    interfaceTitle: "كربون الاستوديو، زمرد الإشارة.",
    interfaceLead:
      "واجهة كثيفة وهادئة مبنية حول قائمة الانتظار. أربعة ألوان، فاتح وداكن، إنجليزي وعربي — كل حالة مصممة، لا افتراضية.",
    screenshotsLabel: "لقطات حقيقية من زيلرا v0.3.0",
    shotDark: "التنزيلات (داكن · EN)",
    shotRtl: "التنزيلات (فاتح · عربي RTL)",
    shotPlayer: "مشغل Rust المدمج",
    shotSettings: "المكتبات والتحديثات",
    accentLabel: "اللون",
    themeLabel: "المظهر",
    light: "فاتح",
    dark: "داكن",
    langLabel: "اللغة",
    featureEyebrow: "ما يصل معك",
    featureTitle: "تطبيق صغير. بنية جدية.",
    feature1Title: "تحديثات ذاتية موقّعة",
    feature1Body:
      "محدّث Tauri موقّع مع بديل GitHub Releases يتحقق من كل حزمة قبل التثبيت ويعيد التشغيل إلى الإصدار الجديد.",
    feature2Title: "استئناف حقيقي",
    feature2Body:
      "أوقف ملف ISO بحجم 12 GB، أغلق التطبيق، أعد التشغيل. يحفظ زيلرا حالة كل قطعة في SQLite ويكمل من حيث توقف كل اتصال.",
    feature3Title: "فئات ذكية",
    feature3Body:
      "تصل الملفات تلقائياً إلى الفيديو والصوت والبرامج والمستندات والمضغوط والصور — حسب نوع المحتوى والامتداد.",
    feature4Title: "نمط السلحفاة",
    feature4Body:
      "مفتاح واحد يخفض كل التنزيلات النشطة إلى حد أبطأ. الاجتماعات والمكالمات وشبكة Wi-Fi المشتركة تتوقف عن التنافس.",
    feature5Title: "مشغل وسائط مدمج بـ Rust",
    feature5Body:
      "شغّل الفيديو والصوت مباشرة داخل زيلرا عبر خادم Rust محلي بنطاقات HTTP 206 مع تحكم بالسرعة وتجهيز الحاويات عبر FFmpeg.",
    feature6Title: "مكتبات جاهزة تلقائياً",
    feature6Body:
      "أي أداة ناقصة مثل yt-dlp أو ffmpeg أو deno تُحمَّل وتُتحقَّق بصمتها SHA-256 تلقائياً عند الحاجة وتُحدَّث ذاتياً.",
    installEyebrow: "ابدأ",
    installTitle: "ثبّت بسطر واحد.",
    installLead:
      "نزّل حزمة نظامك، أو ابنِ من المصدر. لينكس بحزم .deb وAppImage، ويندوز NSIS، ماك DMG.",
    copy: "نسخ",
    copied: "تم النسخ",
    liveEyebrow: "معاينة حية",
    liveTitle: "الواجهة الحقيقية، لا نموذج مصطنع.",
    liveBadge: "تفاعلية",
    liveNote:
      "هذه واجهة React الفعلية تعمل في وضع العرض — بلا تثبيت وبلا خادم. مرّر داخلها، بدّل الصفحات، وافتح تنزيلاً لترى القائمة تستجيب.",
    workEyebrow: "كيف يعمل",
    workTitle: "ثلاث خطوات. بلا إعداد.",
    workLead:
      "لا حساب، لا خدمة مرافقة، لا إضافة. زيلرا تطبيق مكتبي واحد بمحركه الخاص.",
    step1Title: "الصق أو أفلت",
    step1Body:
      "الصق مجموعة روابط، استورد ملف .txt، أو أفلتها على النافذة. تُكتشف التكرارات قبل وصولها للقائمة.",
    step2Title: "الرابط يختار المحرك",
    step2Body:
      "الملفات المباشرة تذهب لمحرك Rust المجزّأ، وصفحات الوسائط إلى yt-dlp الأصلي. يمكنك تجاوز الاختيار لكل دفعة.",
    step3Title: "نزّل ثم شغّل",
    step3Body:
      "تابع تقدم كل قطعة، أوقف واستأنف عبر إعادة التشغيل، ثم شغّل ما نزّلته داخل زيلرا.",
    specEyebrow: "ورقة المواصفات",
    specTitle: "كل ما يصل معك.",
    specLead:
      "لا وعود خارطة طريق في هذه الصفحة — هذه القدرات منفّذة فعلاً في البناء الحالي.",
    specEngine: "المحركات",
    specEngineValue: "محرك Rust مجزّأ · yt-dlp أصلي",
    specConnections: "الاتصالات",
    specConnectionsValue: "1–16 اتصال نطاقات متوازٍ",
    specConcurrent: "التزامن",
    specConcurrentValue: "1–6 تنزيلات، رمز إلغاء مستقل",
    specResume: "الاستئناف",
    specResumeValue: "ملفات أجزاء لكل قطعة · yt-dlp -c",
    specFormats: "الصيغ",
    specFormatsValue: "حتى 4K · MP3 وM4A وOpus وFLAC وWAV",
    specPlayer: "المشغل",
    specPlayerValue: "خادم نطاقات HTTP 206 مدمج",
    specStorage: "التخزين",
    specStorageValue: "SQLite محلي · قائمة وإعدادات وسجل",
    specLanguages: "اللغات",
    specLanguagesValue: "English · العربية بدعم RTL كامل",
    specPlatforms: "الأنظمة",
    specPlatformsValue: "لينكس · ويندوز · ماك",
    specLicense: "الرخصة",
    specLicenseValue: "MIT",
    faqEyebrow: "أسئلة",
    faqTitle: "أجوبة قصيرة.",
    faqLead: "ما يسأله الناس قبل تثبيت مدير تنزيل.",
    faq1Q: "هل يرسل زيلرا روابطي إلى أي مكان؟",
    faq1A:
      "لا. القائمة والسجل والإعدادات تبقى في ملف SQLite محلي، والطلبات تخرج من جهازك مباشرة إلى المضيف الذي طلبته.",
    faq2Q: "هل يجب أن أثبّت yt-dlp أو ffmpeg بنفسي؟",
    faq2A:
      "لا. تُحمَّل المكتبات الناقصة وتُتحقَّق بصمة SHA-256 وتُحدَّث داخل مجلد بيانات زيلرا. وأي نسخة موجودة في PATH تُكتشف وتظهر في الإعدادات.",
    faq3Q: "ماذا يحدث إذا انقطع التنزيل؟",
    faq3A:
      "تُحفظ ملفات الأجزاء ويُستعاد العنصر عند التشغيل. الملفات المباشرة تستأنف قطعة بقطعة، والوسائط تكمل عبر yt-dlp -c.",
    faq4Q: "هل الواجهة ثنائية اللغة فعلاً؟",
    faq4A:
      "نعم. كل نص يأتي بالإنجليزية والعربية، والتصميم ينقلب إلى RTL بخصائص CSS منطقية لا بحيلة معكوسة.",
    footerProduct: "المنتج",
    footerResources: "المصادر",
    footerInstall: "التثبيت",
    footerEngine: "المحرك",
    footerInterface: "الواجهة",
    footerDownload: "تحميل",
    footerSource: "المصدر",
    footerLicenseLink: "رخصة MIT",
    footerIssues: "المشاكل",
    footerRights: "مبني بـ Tauri 2 وRust وReact 19.",
    footerTagline: "استوديو تنزيل محلي أولًا مبني بـ Tauri 2 وRust وReact.",
    footerDocs: "التوثيق",
    footerReleases: "الإصدارات",
    footerLicense: "رخصة MIT",
    mockTitle: "التنزيلات",
    mockSubtitle: "2 نشط · 1 مكتمل",
    mockAdd: "تنزيل جديد",
    mockUrl: "https://releases.ubuntu.com/24.04/ubuntu-24.04.iso",
    mockAddButton: "تحميل",
    mockRow1: "ubuntu-24.04-desktop-amd64.iso",
    mockRow1Meta: "releases.ubuntu.com · برامج",
    mockRow2: "Building a calm download manager",
    mockRow2Meta: "youtube.com · فيديو",
    mockRow3: "design-system.fig",
    mockRow3Meta: "files.example.com · مستندات",
    statusActive: "جارٍ التنزيل",
    statusDone: "مكتمل",
    speedTotal: "السرعة الإجمالية",
    engineBadgeIdm: "متعدد الاتصالات",
    engineBadgeYtdlp: "yt-dlp",
  },
} as const;

type Copy = Record<keyof (typeof copy)["en"], string>;

const REPO = "Aetherdz/zylra";
const RELEASES = `https://github.com/${REPO}/releases/latest`;
const API = `https://api.github.com/repos/${REPO}/releases/latest`;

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
    { label: "Windows (.exe)", pattern: /\.exe$/i },
    { label: "macOS (.dmg)", pattern: /\.dmg$/i },
    { label: "Linux (.AppImage)", pattern: /\.appimage$/i },
    { label: "Linux (.deb)", pattern: /\.deb$/i },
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

function useRelease() {
  const [release, setRelease] = useState<Release | null>(null);
  const [state, setState] = useState<"loading" | "ready" | "error">("loading");

  useEffect(() => {
    let cancelled = false;
    async function load() {
      try {
        const response = await fetch(API, {
          headers: { Accept: "application/vnd.github+json" },
        });
        if (!response.ok) throw new Error(`HTTP ${response.status}`);
        const data = (await response.json()) as Release;
        if (!cancelled) {
          setRelease(data);
          setState("ready");
        }
      } catch {
        if (!cancelled) setState("error");
      }
    }
    void load();
    return () => {
      cancelled = true;
    };
  }, []);

  return { release, state };
}

function SegmentViz({ count = 8 }: { count?: number }) {
  return (
    <div className="segment-viz" aria-hidden="true">
      {Array.from({ length: count }).map((_, index) => (
        <span
          key={index}
          style={{
            animationDelay: `${index * 0.18}s`,
            animationDuration: `${2.2 + (index % 3) * 0.4}s`,
          }}
        />
      ))}
    </div>
  );
}

function AppMock({ t }: { t: Copy }) {
  return (
    <div className="app-mock" aria-hidden="true">
      <div className="mock-sidebar">
        <div className="mock-brand">
          <span className="mock-logo">
            <BrandMark size={26} />
          </span>
          <div>
            <strong>Zylra</strong>
            <small>Download studio</small>
          </div>
        </div>
        <div className="mock-nav">
          <span className="active">Downloads</span>
          <span>History</span>
          <span>Settings</span>
        </div>
        <div className="mock-speed">
          <small>{t.speedTotal}</small>
          <strong>42.8 MB/s</strong>
          <span className="mock-turtle">Turtle Mode</span>
        </div>
      </div>
      <div className="mock-main">
        <div className="mock-head">
          <div>
            <strong>{t.mockTitle}</strong>
            <small>{t.mockSubtitle}</small>
          </div>
          <span className="mock-pill">{t.mockAdd}</span>
        </div>
        <div className="mock-composer">
          <code>{t.mockUrl}</code>
          <span>{t.mockAddButton}</span>
        </div>

        <div className="mock-row">
          <div className="mock-file idm">ISO</div>
          <div className="mock-row-body">
            <div className="mock-row-top">
              <strong>{t.mockRow1}</strong>
              <em className="mock-badge">{t.engineBadgeIdm}</em>
            </div>
            <small>{t.mockRow1Meta}</small>
            <div className="mock-progress">
              <span style={{ width: "72%" }} />
            </div>
            <SegmentViz count={8} />
            <div className="mock-meta">
              <span>4.1 GB / 5.7 GB</span>
              <span className="mock-speed-text">38.4 MB/s</span>
              <span>8 connections</span>
            </div>
          </div>
        </div>

        <div className="mock-row">
          <div className="mock-file media">YT</div>
          <div className="mock-row-body">
            <div className="mock-row-top">
              <strong>{t.mockRow2}</strong>
              <em className="mock-badge">{t.engineBadgeYtdlp}</em>
            </div>
            <small>{t.mockRow2Meta}</small>
            <div className="mock-progress">
              <span style={{ width: "38%" }} />
            </div>
            <div className="mock-meta">
              <span>184 MB / 486 MB</span>
              <span className="mock-speed-text">4.4 MB/s</span>
              <span>ETA 01:08</span>
            </div>
          </div>
        </div>

        <div className="mock-row done">
          <div className="mock-file doc">FIG</div>
          <div className="mock-row-body">
            <div className="mock-row-top">
              <strong>{t.mockRow3}</strong>
              <em className="mock-badge done">{t.statusDone}</em>
            </div>
            <small>{t.mockRow3Meta}</small>
            <div className="mock-progress">
              <span style={{ width: "100%" }} />
            </div>
            <div className="mock-meta">
              <span>24.8 MB</span>
              <span>SHA-256 verified</span>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

function query(name: string): string | null {
  try {
    return new URLSearchParams(window.location.search).get(name);
  } catch {
    return null;
  }
}

export default function App() {
  const [lang, setLang] = useState<Lang>(() => {
    const forced = query("lang");
    if (forced === "ar" || forced === "en") return forced;
    return window.localStorage.getItem("zylra-site-lang") === "ar" ? "ar" : "en";
  });
  const [theme, setTheme] = useState<Theme>(() => {
    const forced = query("theme");
    if (forced === "light" || forced === "dark") return forced;
    return window.localStorage.getItem("zylra-site-theme") === "light" ? "light" : "dark";
  });
  const [accent, setAccent] = useState<Accent>(() => {
    const forced = query("accent");
    const value = forced ?? window.localStorage.getItem("zylra-site-accent");
    return value === "sky" || value === "vermilion" || value === "cobalt"
      ? value
      : "emerald";
  });
  const [copied, setCopied] = useState(false);
  const [activeShot, setActiveShot] = useState<"dark" | "rtl" | "player" | "settings">("dark");
  const platform = useMemo(detectPlatform, []);
  const { release, state } = useRelease();
  const t = copy[lang];

  useEffect(() => {
    document.documentElement.dir = lang === "ar" ? "rtl" : "ltr";
    document.documentElement.lang = lang;
    window.localStorage.setItem("zylra-site-lang", lang);
  }, [lang]);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    window.localStorage.setItem("zylra-site-theme", theme);
  }, [theme]);

  useEffect(() => {
    document.documentElement.dataset.accent = accent;
    window.localStorage.setItem("zylra-site-accent", accent);
  }, [accent]);

  const asset = pickAsset(release, platform);
  const allAssets = listPlatformAssets(release);
  const platformLabel =
    platform === "linux"
      ? t.platformLinux
      : platform === "windows"
        ? t.platformWindows
        : platform === "macos"
          ? t.platformMac
          : t.platformUnknown;

  const downloadHref = asset?.url ?? release?.html_url ?? RELEASES;
  const version = release?.tag_name ?? "v0.3.0";

  const assetName =
    asset?.name ??
    (platform === "windows"
      ? `Zylra_${version.replace(/^v/, "")}_x64-setup.exe`
      : platform === "macos"
        ? `Zylra_${version.replace(/^v/, "")}_aarch64.dmg`
        : `Zylra_${version.replace(/^v/, "")}_amd64.deb`);

  const installCommand =
    platform === "windows"
      ? `.\\${assetName}`
      : platform === "macos"
        ? `open ${assetName}`
        : assetName.toLowerCase().endsWith(".appimage")
          ? `chmod +x ${assetName} && ./${assetName}`
          : `sudo dpkg -i ${assetName}`;

  const copyCommand = async () => {
    try {
      await navigator.clipboard.writeText(installCommand);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      setCopied(false);
    }
  };

  return (
    <div className="site">
      <header className="site-nav">
        <a className="site-brand" href="#top" aria-label="Zylra">
          <span className="site-mark">
            <BrandMark size={34} />
          </span>
          <span className="site-wordmark">Zylra</span>
        </a>
        <nav>
          <a href="#engine">{t.navFeatures}</a>
          <a href="#interface">{t.navInterface}</a>
          <a href="#download">{t.navDownload}</a>
          <a href={`https://github.com/${REPO}`} target="_blank" rel="noreferrer">
            {t.navGithub}
          </a>
        </nav>
        <div className="nav-controls">
          <button
            type="button"
            className="nav-toggle"
            onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
            aria-label={t.themeLabel}
            title={t.themeLabel}
          >
            {theme === "dark" ? (
              <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round"><path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8Z" /></svg>
            ) : (
              <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round"><circle cx="12" cy="12" r="4" /><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" /></svg>
            )}
          </button>
          <button
            type="button"
            className="nav-lang"
            onClick={() => setLang(lang === "en" ? "ar" : "en")}
            aria-label={t.langLabel}
          >
            {lang === "en" ? "العربية" : "EN"}
          </button>
        </div>
      </header>

      <main id="top">
        <section className="hero">
          <div className="hero-copy">
            <span className="pill">{t.eyebrow}</span>
            <h1>{t.heroTitle}</h1>
            <p className="lead">{t.heroLead}</p>
            <div className="hero-actions">
              <a className="btn-download" href={downloadHref} target="_blank" rel="noreferrer">
                <span>
                  {t.downloadFor} {platformLabel}
                </span>
                <small>
                  {asset?.name ??
                    (state === "loading"
                      ? t.fetching
                      : state === "error"
                        ? t.fallback
                        : `${version} · ${t.otherPlatforms}`)}
                </small>
              </a>
              <a
                className="btn-secondary"
                href={`https://github.com/${REPO}`}
                target="_blank"
                rel="noreferrer"
              >
                {t.viewSource}
              </a>
            </div>
            <div className="hero-release">
              <span className="live-dot" />
              {state === "ready" && release ? (
                <span>
                  {t.latest}: <strong>{release.tag_name}</strong>
                </span>
              ) : (
                <span>{state === "loading" ? t.fetching : t.fallback}</span>
              )}
            </div>
          </div>

          <div className="hero-visual">
            <AppMock t={t} />
          </div>
        </section>

        <section className="metrics">
          <div>
            <strong>16</strong>
            <span>{t.metricConnections}</span>
          </div>
          <div>
            <strong>6</strong>
            <span>{t.metricConcurrent}</span>
          </div>
          <div>
            <strong>4</strong>
            <span>{t.metricAccents}</span>
          </div>
          <div>
            <strong>2</strong>
            <span>{t.metricLanguages}</span>
          </div>
        </section>

        <section className="section steps" id="how">
          <div className="section-head">
            <span className="eyebrow">{t.workEyebrow}</span>
            <h2>{t.workTitle}</h2>
            <p>{t.workLead}</p>
          </div>
          <ol className="steps-grid">
            {[
              { n: "01", hue: "blue", title: t.step1Title, body: t.step1Body },
              { n: "02", hue: "violet", title: t.step2Title, body: t.step2Body },
              { n: "03", hue: "mint", title: t.step3Title, body: t.step3Body },
            ].map((step) => (
              <li key={step.n} className={`step-card ${step.hue}`}>
                <span className="step-number">{step.n}</span>
                <h3>{step.title}</h3>
                <p>{step.body}</p>
              </li>
            ))}
          </ol>
        </section>

        <section className="section engine" id="engine">
          <div className="section-head">
            <span className="eyebrow">{t.engineEyebrow}</span>
            <h2>{t.engineTitle}</h2>
            <p>{t.engineLead}</p>
          </div>

          <div className="engine-grid">
            <article className="engine-card">
              <div className="engine-top">
                <span className="engine-number">01</span>
                <SegmentViz count={10} />
              </div>
              <h3>{t.idmTitle}</h3>
              <p>{t.idmBody}</p>
              <ul>
                <li>{t.idmPoint1}</li>
                <li>{t.idmPoint2}</li>
                <li>{t.idmPoint3}</li>
              </ul>
              <code className="engine-code">GET Range: bytes=0-1048575 · × 16</code>
            </article>

            <article className="engine-card">
              <div className="engine-top">
                <span className="engine-number">02</span>
                <div className="fmt-chips">
                  <span>4K</span>
                  <span>1080p</span>
                  <span>MP3</span>
                  <span>FLAC</span>
                </div>
              </div>
              <h3>{t.ytdlpTitle}</h3>
              <p>{t.ytdlpBody}</p>
              <ul>
                <li>{t.ytdlpPoint1}</li>
                <li>{t.ytdlpPoint2}</li>
                <li>{t.ytdlpPoint3}</li>
              </ul>
              <code className="engine-code">yt-dlp -f bv*[height&lt;=2160]+ba/b --write-subs</code>
            </article>
          </div>
        </section>

        <section className="section interface" id="interface">
          <div className="section-head">
            <span className="eyebrow">{t.interfaceEyebrow}</span>
            <h2>{t.interfaceTitle}</h2>
            <p>{t.interfaceLead}</p>
          </div>

          <div className="skin-panel">
            <div className="skin-controls">
              <div className="skin-group">
                <span className="eyebrow">{t.accentLabel}</span>
                <div className="swatches">
                  {(["emerald", "sky", "vermilion", "cobalt"] as Accent[]).map((value) => (
                    <button
                      key={value}
                      type="button"
                      className={accent === value ? "swatch active" : "swatch"}
                      data-swatch={value}
                      onClick={() => setAccent(value)}
                      aria-label={value}
                    >
                      <span />
                    </button>
                  ))}
                </div>
              </div>
              <div className="skin-group">
                <span className="eyebrow">{t.themeLabel}</span>
                <div className="toggle-row">
                  <button
                    type="button"
                    className={theme === "dark" ? "active" : ""}
                    onClick={() => setTheme("dark")}
                  >
                    {t.dark}
                  </button>
                  <button
                    type="button"
                    className={theme === "light" ? "active" : ""}
                    onClick={() => setTheme("light")}
                  >
                    {t.light}
                  </button>
                </div>
              </div>
              <div className="skin-group">
                <span className="eyebrow">{t.langLabel}</span>
                <div className="toggle-row">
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
            </div>
            <div className="skin-preview">
              <AppMock t={t} />
            </div>
          </div>

          <div className="shots-gallery">
            <div className="shots-head">
              <span className="eyebrow">{t.screenshotsLabel}</span>
              <div className="shots-tabs">
                {(
                  [
                    ["dark", t.shotDark, "/zylra/screenshots/zylra-downloads-dark.png"],
                    ["rtl", t.shotRtl, "/zylra/screenshots/zylra-downloads-rtl.png"],
                    ["player", t.shotPlayer, "/zylra/screenshots/zylra-player.png"],
                    ["settings", t.shotSettings, "/zylra/screenshots/zylra-settings.png"],
                  ] as const
                ).map(([key, label]) => (
                  <button
                    key={key}
                    type="button"
                    className={activeShot === key ? "active" : ""}
                    onClick={() => setActiveShot(key)}
                  >
                    {label}
                  </button>
                ))}
              </div>
            </div>
            <figure className="shot-frame">
              <img
                src={
                  activeShot === "dark"
                    ? "/zylra/screenshots/zylra-downloads-dark.png"
                    : activeShot === "rtl"
                      ? "/zylra/screenshots/zylra-downloads-rtl.png"
                      : activeShot === "player"
                        ? "/zylra/screenshots/zylra-player.png"
                        : "/zylra/screenshots/zylra-settings.png"
                }
                alt={
                  activeShot === "dark"
                    ? t.shotDark
                    : activeShot === "rtl"
                      ? t.shotRtl
                      : activeShot === "player"
                        ? t.shotPlayer
                        : t.shotSettings
                }
                loading="lazy"
              />
            </figure>
          </div>

          <div className="live-demo">
            <div className="live-head">
              <div>
                <span className="eyebrow">{t.liveEyebrow}</span>
                <h3>{t.liveTitle}</h3>
              </div>
              <span className="live-pill">
                <i />
                {t.liveBadge}
              </span>
            </div>
            <div className="live-frame">
              <div className="live-chrome" aria-hidden="true">
                <span />
                <span />
                <span />
                <em>zylra — live</em>
              </div>
              <iframe
                key={`${theme}-${lang}-${accent}`}
                src={`/zylra/app/?demo&theme=${theme}&lang=${lang}&accent=${accent}`}
                title={t.liveTitle}
                loading="lazy"
              />
            </div>
            <p className="live-note">{t.liveNote}</p>
          </div>
        </section>

        <section className="section features">
          <div className="section-head">
            <span className="eyebrow">{t.featureEyebrow}</span>
            <h2>{t.featureTitle}</h2>
          </div>
          <div className="feature-grid">
            {[
              ["01", t.feature1Title, t.feature1Body],
              ["02", t.feature2Title, t.feature2Body],
              ["03", t.feature3Title, t.feature3Body],
              ["04", t.feature4Title, t.feature4Body],
              ["05", t.feature5Title, t.feature5Body],
              ["06", t.feature6Title, t.feature6Body],
            ].map(([index, title, body]) => (
              <article key={index} className="feature-card">
                <span className="feature-index">{index}</span>
                <h3>{title}</h3>
                <p>{body}</p>
              </article>
            ))}
          </div>
        </section>

        <section className="section spec" id="spec">
          <div className="spec-layout">
            <div className="section-head spec-intro">
              <span className="eyebrow">{t.specEyebrow}</span>
              <h2>{t.specTitle}</h2>
              <p>{t.specLead}</p>
            </div>
            <dl className="spec-table">
              {([
                ["blue", t.specEngine, t.specEngineValue],
                ["mint", t.specConnections, t.specConnectionsValue],
                ["violet", t.specConcurrent, t.specConcurrentValue],
                ["amber", t.specResume, t.specResumeValue],
                ["rose", t.specFormats, t.specFormatsValue],
                ["cyan", t.specPlayer, t.specPlayerValue],
                ["blue", t.specStorage, t.specStorageValue],
                ["violet", t.specLanguages, t.specLanguagesValue],
                ["mint", t.specPlatforms, t.specPlatformsValue],
                ["amber", t.specLicense, t.specLicenseValue],
              ] as const).map(([hue, label, value]) => (
                <div className={`spec-row ${hue}`} key={label}>
                  <dt>
                    <i />
                    {label}
                  </dt>
                  <dd>{value}</dd>
                </div>
              ))}
            </dl>
          </div>
        </section>

        <section className="section faq" id="faq">
          <div className="section-head">
            <span className="eyebrow">{t.faqEyebrow}</span>
            <h2>{t.faqTitle}</h2>
            <p>{t.faqLead}</p>
          </div>
          <div className="faq-list">
            {([
              [t.faq1Q, t.faq1A],
              [t.faq2Q, t.faq2A],
              [t.faq3Q, t.faq3A],
              [t.faq4Q, t.faq4A],
            ] as const).map(([question, answer]) => (
              <details className="faq-item" key={question}>
                <summary>{question}</summary>
                <p>{answer}</p>
              </details>
            ))}
          </div>
        </section>

        <section className="section install" id="download">
          <div className="install-copy">
            <span className="eyebrow">{t.installEyebrow}</span>
            <h2>{t.installTitle}</h2>
            <p>{t.installLead}</p>
            <div className="install-actions">
              <a className="btn-download" href={downloadHref} target="_blank" rel="noreferrer">
                <span>
                  {t.downloadFor} {platformLabel}
                </span>
                <small>{asset?.name ?? version}</small>
              </a>
              <a className="btn-secondary" href={RELEASES} target="_blank" rel="noreferrer">
                {t.otherPlatforms}
              </a>
            </div>
            {allAssets.length > 0 && (
              <div className="platform-links">
                {allAssets.map((item) => (
                  <a
                    key={item.name}
                    className="platform-pill"
                    href={item.url}
                    target="_blank"
                    rel="noreferrer"
                    title={item.name}
                  >
                    {item.label}
                  </a>
                ))}
              </div>
            )}
          </div>
          <div className="terminal">
            <div className="terminal-head">
              <span className="terminal-dots">
                <i /><i /><i />
              </span>
              <span>{t.installTitle}</span>
              <button type="button" className="copy-button" onClick={() => void copyCommand()}>
                {copied ? t.copied : t.copy}
              </button>
            </div>
            <code className="terminal-line">
              <span className="prompt">$</span> {installCommand}
            </code>
          </div>
        </section>
      </main>

      <footer className="site-footer">
        <div className="footer-top">
          <div className="footer-brand">
            <BrandMark size={44} />
            <div>
              <strong>Zylra</strong>
              <p>{t.footerTagline}</p>
            </div>
          </div>
          <div className="footer-cols">
            <div className="footer-col">
              <span className="footer-title">{t.footerProduct}</span>
              <a href="#how">{t.workEyebrow}</a>
              <a href="#engine">{t.footerEngine}</a>
              <a href="#interface">{t.footerInterface}</a>
              <a href="#download">{t.footerDownload}</a>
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
              <a href={RELEASES} target="_blank" rel="noreferrer">{t.platformLinux}</a>
              <a href={RELEASES} target="_blank" rel="noreferrer">{t.platformWindows}</a>
              <a href={RELEASES} target="_blank" rel="noreferrer">{t.platformMac}</a>
            </div>
          </div>
        </div>
        <div className="footer-bottom">
          <span>© {new Date().getFullYear()} Zylra · MIT</span>
          <span>{t.footerRights}</span>
        </div>
      </footer>
    </div>
  );
}
