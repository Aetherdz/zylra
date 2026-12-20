import { type CSSProperties, useEffect, useMemo, useState } from "react";
import DotField from "./DotField";
import { BrandMark } from "./BrandMark";
import { CountUp, SpotlightCard, TiltedPreview } from "./Motion";
import { applyDocumentSeo } from "./seo";

export type Lang = "en" | "ar";
type Theme = "light" | "dark";
type ThemePref = Theme | "system";
type Palette = "hum" | "folio" | "tenth" | "argot";

const PALETTES: { id: Palette; name: string }[] = [
  { id: "hum", name: "Hum" },
  { id: "folio", name: "Folio" },
  { id: "tenth", name: "Tenth" },
  { id: "argot", name: "Argot" },
];

interface ReleaseAsset {
  name: string;
  browser_download_url: string;
}

interface Release {
  tag_name: string;
  html_url: string;
  assets: ReleaseAsset[];
}

const en = {
  navLabel: "Sections",
  navHow: "How it works",
  navApp: "The app",
  navExtension: "Extension",
  navQuestions: "Questions",
  navDownload: "Download",

  themeLabel: "Theme",
  paletteLabel: "Palette",
  light: "Light",
  dark: "Dark",
  system: "System",
  langLabel: "Language",
  tickerLabel: "Highlights",

  heroEyebrow: "Desktop app · Linux, Windows, macOS",
  heroBadge: "Free",
  heroTitle1: "Every site.",
  heroTitle2: "One downloader.",
  heroLead:
    "Zylra is a download manager for your computer. It brings downloads from any site into one list, grabs big files in several pieces at once, and picks up where it stopped. No account, no cloud.",
  downloadFor: "Download for",
  addToBrowser: "Add to browser",
  heroPlatformNote: "Grab the installer from GitHub Releases and you are ready to go.",
  heroStat1: "connections per file",
  heroStat2: "accounts required",
  heroStat3: "folder on your computer",
  heroReleaseLabel: "In the app",
  heroReleaseState: "Preview",
  heroPlateTitle: "One queue.",
  heroSource: "Source on GitHub",
  heroLicenseNote: "MIT · free to use",
  repoAria: "Open Zylra on GitHub",
  repoStarsLabel: "GitHub stars",

  folioHow: "01 · How it works",
  benefitsTitle: "What it does, without the pitch.",
  benefitsLead: "Four things you will notice on the first large file.",
  benefit1Title: "Big files stop crawling.",
  benefit1Body:
    "A direct file is fetched over up to sixteen connections at once, so a slow server no longer means a slow afternoon.",
  benefit2Title: "One queue for everything.",
  benefit2Body:
    "Paste a link, import a list, or drop links on the window. They join the same queue, in the order you added them.",
  benefit3Title: "Resume is real.",
  benefit3Body:
    "Each part of a file keeps its place on disk. Close the app mid-transfer and it continues from the last byte it wrote, not zero.",
  benefit4Title: "Your disk is the cloud.",
  benefit4Body:
    "The list, history and settings live in one folder on your computer. No account, no sync, no tracking.",

  folioApp: "02 · The app",
  surfacesTitle: "Three screens. Nothing to learn.",
  surfacesLead: "The first download is the tutorial.",
  surface1Title: "Fig. 1 — The queue",
  surface1Body:
    "Every download in one list, in order. Each row shows the name, where it is going, how far along it is and how fast it is moving. Finished rows stay put, with open, reveal and play.",
  surface2Title: "Fig. 2 — The browser button",
  surface2Body:
    "On a page with a file or video, press Zylra. The popup shows what that page offers and waits for you. It never starts a download on its own.",
  surface3Title: "Fig. 3 — The history",
  surface3Body:
    "Every finished download stays in one local list. Search it by title, link or folder, then open the file, reveal it, copy its link or play a video in the built-in player. Clear history whenever you like; nothing leaves this computer.",
  surfaceLiveLink: "Open the real interface in your browser",

  folioExtension: "03 · Extension",
  extTitle: "A button, not a second downloader.",
  extLead:
    "The extension finds the link and hands it to Zylra on your computer. It never downloads anything itself.",
  matrixBrowser: "Browser",
  matrixBuild: "Build",
  matrixDownload: "Download",
  matrixChromium: "Chromium",
  matrixChromiumBrowsers: "Chrome, Edge, Brave, Opera, Vivaldi",
  matrixFirefox: "Firefox",
  matrixFirefoxBuild: "Firefox",
  matrixSafari: "Safari",
  matrixSafariNote: "Not supported. The desktop app still runs on macOS.",
  matrixNone: "—",
  extChromeZip: "Chromium zip",
  extFirefoxZip: "Firefox zip",
  extMatrixNote:
    "Opera always takes the zip. Firefox keeps a temporary add-on only until the browser closes.",
  extStep1Title: "Install the desktop app first.",
  extStep1Body:
    "The extension has nothing to talk to until Zylra is installed. Take the package for your system above, then come back.",
  extStep2Title: "Download the zip for your browser.",
  extStep2Body:
    "The Chromium zip covers Chrome, Edge, Brave, Opera and Vivaldi. Firefox takes its own file. Both are hosted here — no store, no review queue.",
  extStep3Title: "Load it in a Chromium browser.",
  extStep3Body:
    "Unzip the build. Open your browser's extensions page, turn on Developer mode, choose Load unpacked, and select the folder.",
  extStep4Title: "Load it in Firefox.",
  extStep4Body:
    "Unzip the build. Open the debugging page, choose Load Temporary Add-on, and pick manifest.json inside the folder. Firefox keeps it until the browser closes, so load it again after a restart.",
  extManagedTitle: "More than one machine.",
  extManagedLead:
    "A small script installs the app, registers the extension and approves it, so nobody has to load it by hand.",
  extManagedNote:
    "Asks for your password once on Linux and macOS. No administrator rights on Windows.",
  commandLabel: "Install script",
  extCopy: "Copy",
  extCopied: "Copied",

  folioDownload: "04 · Download",
  dlTitleA: "Download",
  dlTitleB: "Zylra",
  dlLead:
    "Installers for all three systems come from the same source. If the page guessed wrong, choose a package below.",
  dlAll: "All releases",
  dlNote:
    "Every installer is built from the same public source, and every release is free to use.",
  platformLinux: "Linux",
  platformWindows: "Windows",
  platformMac: "macOS",
  platformAppImage: "Linux AppImage",
  platformDeb: "Linux deb",
  platformUnknown: "your system",

  folioCompare: "05 · Compared",
  compareTitle: "Built in, or built for the job.",
  compareLead:
    "A browser saves a link. Zylra is built around the file after the click.",
  compareFeature: "What you get",
  compareBrowser: "Browser downloader",
  compareZylra: "Zylra",
  folioFaq: "06 · Questions",
  faqTitle: "Questions, answered plainly.",
  faqLead: "If yours is missing, the issues are open on GitHub.",
  faq1Q: "What does Zylra cost?",
  faq1A:
    "Nothing. It is open source under the MIT license, with no account, no trial and no paid tier.",
  faq2Q: "Where do my links and downloads go?",
  faq2A:
    "They stay on your computer. Downloads go from the website to your disk, and the queue, history and settings sit in one local folder. There is no sync and no analytics.",
  faq3Q: "Can I close the app during a download?",
  faq3A:
    "Yes. Each part of the file keeps its place on disk, and the next launch continues from there.",
  faq4Q: "What can I download?",
  faq4A:
    "Any file you have a link for, however large. On video pages you can pick the quality you want, and save audio, playlists or subtitles when they are offered.",
  faq5Q: "Which systems are supported?",
  faq5A:
    "Linux as .deb and AppImage, Windows as an installer, and macOS as a DMG. All three are built from the same source.",
  faq6Q: "Do I need the browser extension?",
  faq6A:
    "No. Paste a link into the app and it downloads. The extension saves you the copy and paste and lets you choose from what a page offers.",
  faq7Q: "How do I install the extension without a store?",
  faq7A:
    "Download the zip for your browser, unzip it, and load the folder from the browser's extensions page. Chromium browsers take the Chromium build; Firefox takes its own.",
  faq8Q: "Does it work in Safari?",
  faq8A:
    "No. The extension is built for Chromium and Firefox. The desktop app still runs on macOS, so you can paste a link into it.",

  footerTagline:
    "A download manager that runs on your computer. English and Arabic.",
  footerProduct: "Product",
  footerResources: "Resources",
  footerInstall: "Install",
  footerDocs: "Documentation",
  footerReleases: "Releases",
  footerLicenseLink: "License",
  footerIssues: "Issues",
  footerOpenSource: "Free and open source",
  footerRights: "Made for Linux, Windows and macOS.",
} as const;

type Copy = Record<keyof typeof en, string>;

const ar: Copy = {
  navLabel: "الأقسام",
  navHow: "كيف يعمل",
  navApp: "التطبيق",
  navExtension: "الإضافة",
  navQuestions: "أسئلة",
  navDownload: "تحميل",

  themeLabel: "المظهر",
  paletteLabel: "لوحة الألوان",
  light: "فاتح",
  dark: "داكن",
  system: "النظام",
  langLabel: "اللغة",
  tickerLabel: "أهم المزايا",

  heroEyebrow: "تطبيق لسطح المكتب · لينكس وويندوز وماك",
  heroBadge: "مجاني",
  heroTitle1: "كل المواقع.",
  heroTitle2: "برنامج تحميل واحد.",
  heroLead:
    "زيلرا مدير تنزيلات على حاسوبك. يجمع تنزيلات كل المواقع في قائمة واحدة، وينزّل الملفات الكبيرة على أجزاء في الوقت نفسه، ويكمل من حيث توقف. بلا حساب وبلا سحابة.",
  downloadFor: "نزّل نسخة",
  addToBrowser: "أضفها إلى المتصفح",
  heroPlatformNote: "خذ المثبّت من صفحة الإصدارات على GitHub وابدأ مباشرة.",
  heroStat1: "اتصالًا لكل ملف",
  heroStat2: "حساب مطلوب",
  heroStat3: "مجلد على حاسوبك",
  heroReleaseLabel: "داخل التطبيق",
  heroReleaseState: "معاينة",
  heroPlateTitle: "قائمة واحدة.",
  heroSource: "المصدر على GitHub",
  heroLicenseNote: "رخصة MIT · مجاني",
  repoAria: "افتح زيلرا على GitHub",
  repoStarsLabel: "نجوم GitHub",

  folioHow: "01 · كيف يعمل",
  benefitsTitle: "ما يفعله، بلا كلام زائد.",
  benefitsLead: "أربعة أشياء تلاحظها في أول ملف كبير.",
  benefit1Title: "الملفات الكبيرة تتوقف عن الزحف",
  benefit1Body:
    "ينزّل زيلرا الملف عبر عدة اتصالات في الوقت نفسه، فلا يعني الموقع البطيء أن ينتظرك الملف طويلاً.",
  benefit2Title: "قائمة واحدة لكل شيء",
  benefit2Body:
    "الصق رابطاً من أي تطبيق فيصل إلى القائمة نفسها. أوقف صفاً أو ألغِه أو دع القائمة كلها تكمل.",
  benefit3Title: "يتذكر من أين توقف",
  benefit3Body:
    "أغلق الحاسوب في منتصف ملف. افتحه مرة أخرى فيكمل كل تنزيل من الموضع الذي وصل إليه.",
  benefit4Title: "لا شيء يخرج من حاسوبك",
  benefit4Body:
    "بلا تسجيل ولا مزامنة ولا إحصاءات. روابطك وسجلك وإعداداتك في مجلد على قرصك.",

  folioApp: "02 · التطبيق",
  surfacesTitle: "ثلاث شاشات. بلا شيء تتعلمه.",
  surfacesLead: "أول تنزيل هو الشرح.",
  surface1Title: "شكل 1 — قائمة التنزيلات",
  surface1Body:
    "كل تنزيل في قائمة واحدة، بالترتيب الذي أضفته به. كل صف يعرض الاسم والمكان الذي سيصل إليه والمسافة المقطوعة والسرعة الآن. حين ينتهي الملف يبقى صفه في مكانه: افتحه أو أظهره في مدير الملفات أو شغّله في المشغّل المدمج، بلا بحث في مجلد التنزيلات.",
  surface2Title: "شكل 2 — زر المتصفح",
  surface2Body:
    "على صفحة فيها ملف أو فيديو، اضغط زيلرا. تعرض النافذة ما تحمله الصفحة وتنتظرك. لا تبدأ تنزيلاً من نفسها. يذهب الرابط مباشرة إلى التطبيق على الجهاز نفسه. لا شيء في المنتصف ولا حساب.",
  surface3Title: "شكل 3 — السجل",
  surface3Body:
    "كل تنزيل انتهى يبقى في قائمة محلية واحدة. ابحث فيه بالعنوان أو الرابط أو المجلد، ثم افتح الملف أو أظهره في مجلده أو انسخ رابطه أو شغّل الفيديو في المشغّل المدمج. امسح السجل متى شئت؛ لا شيء منه يغادر حاسوبك.",
  surfaceLiveLink: "افتح الواجهة الحقيقية في متصفحك",

  folioExtension: "03 · الإضافة",
  extTitle: "زر، لا برنامج تنزيل ثانٍ.",
  extLead:
    "الإضافة تجد الرابط وتسلّمه إلى زيلرا على حاسوبك. لا تنزّل شيئاً بنفسها.",
  matrixBrowser: "المتصفح",
  matrixBuild: "النسخة",
  matrixDownload: "التنزيل",
  matrixChromium: "كروم",
  matrixChromiumBrowsers: "كروم، إيدج، برايف، أوبرا، فيفالدي",
  matrixFirefox: "فايرفوكس",
  matrixFirefoxBuild: "فايرفوكس",
  matrixSafari: "سفاري",
  matrixSafariNote: "غير مدعوم. التطبيق المكتبي يعمل على ماك.",
  matrixNone: "—",
  extChromeZip: "ملف كروم",
  extFirefoxZip: "ملف فايرفوكس",
  extMatrixNote: "فايرفوكس له ملفه الخاص. وأوبرا تحتاج التثبيت اليدوي دائماً.",
  extStep1Title: "ثبّت التطبيق أولاً",
  extStep1Body:
    "الإضافة تحتاج زيلرا على جهازك. خذ حزمة نظامك من هذه الصفحة ثم عُد.",
  extStep2Title: "نزّل الملف المضغوط",
  extStep2Body:
    "ملف كروم يغطي كروم وإيدج وبرايف وأوبرا وفيفالدي. وفايرفوكس له الملف الآخر. الملفان على هذه الصفحة، لا في متجر.",
  extStep3Title: "أضفه في متصفح كروم",
  extStep3Body:
    "فكّ ضغط ملف كروم. افتح صفحة الإضافات في متصفحك، شغّل وضع المطوّر، اختر «تحميل إضافة غير مضغوطة» وحدّد المجلد.",
  extStep4Title: "أضفه في فايرفوكس",
  extStep4Body:
    "فكّ ضغط ملف فايرفوكس. افتح صفحة التصحيح، اختر «تحميل إضافة مؤقتة» وحدّد manifest.json داخل المجلد. يبقيها فايرفوكس حتى إغلاق المتصفح، فأضفه مرة أخرى بعد إعادة التشغيل.",
  extManagedTitle: "لأكثر من جهاز",
  extManagedLead:
    "برنامج صغير يثبّت التطبيق ويضيف الإضافة إلى المتصفح ويسمح بها، فلا يضطر أحد إلى تحميلها بيده.",
  extManagedNote:
    "يطلب كلمة المرور مرة واحدة على لينكس وماك. وبلا صلاحيات مدير على ويندوز.",
  commandLabel: "سكربت التثبيت",
  extCopy: "انسخ",
  extCopied: "تم النسخ",

  folioDownload: "04 · التنزيل",
  dlTitleA: "نزّل",
  dlTitleB: "زيلرا",
  dlLead:
    "حزم الأنظمة الثلاثة من المصدر نفسه. وإن أخطأت الصفحة في تخمين نظامك فاختر حزمة أدناه.",
  dlAll: "كل الإصدارات",
  dlNote: "كل مثبّت مبني من المصدر العام نفسه، وكل إصدار مجاني.",
  platformLinux: "لينكس",
  platformWindows: "ويندوز",
  platformMac: "ماك",
  platformAppImage: "لينكس AppImage",
  platformDeb: "لينكس deb",
  platformUnknown: "نظامك",

  folioCompare: "05 · مقارنة",
  compareTitle: "مدمج في المتصفح، أم مبني للمهمة.",
  compareLead: "المتصفح يحفظ رابطًا. زيلرا مبني حول الملف بعد النقر.",
  compareFeature: "ما تحصل عليه",
  compareBrowser: "تنزيل المتصفح",
  compareZylra: "زيلرا",
  folioFaq: "06 · الأسئلة",
  faqTitle: "أسئلة بأجوبة واضحة",
  faqLead: "وإن لم تجد سؤالك، فالمشاكل مفتوحة على GitHub.",
  faq1Q: "كم يكلّف زيلرا؟",
  faq1A:
    "لا شيء. مفتوح المصدر برخصة MIT، بلا حساب وبلا نسخة تجريبية وبلا نسخة مدفوعة.",
  faq2Q: "أين تذهب روابطي وتنزيلاتي؟",
  faq2A:
    "تبقى على حاسوبك. التنزيل يمرّ من الموقع إلى قرصك، والقائمة والسجل والإعدادات في مجلد محلي واحد. بلا مزامنة وبلا إحصاءات.",
  faq3Q: "هل أستطيع إغلاق التطبيق أثناء التنزيل؟",
  faq3A:
    "نعم. كل جزء من الملف يحفظ موضعه على القرص، والتشغيل التالي يكمل من هناك. لا تبدأ من الصفر.",
  faq4Q: "ماذا أستطيع أن أنزّل؟",
  faq4A:
    "أي ملف لديك رابطه، بأي حجم. وفي صفحات الفيديو تختار الجودة التي تريد، وتحفظ الصوت أو قوائم التشغيل أو الترجمات إن وُجدت.",
  faq5Q: "أي الأنظمة مدعومة؟",
  faq5A:
    "لينكس بحزم .deb وAppImage، وويندوز بمثبّت، وماك بملف DMG. والثلاثة مبنية من المصدر نفسه وفي الوقت نفسه.",
  faq6Q: "هل أحتاج إضافة المتصفح؟",
  faq6A:
    "لا. الصق الرابط في التطبيق وينزل. الإضافة توفّر عليك النسخ واللصق فقط، وتدعك تختار مما تعرضه الصفحة.",
  faq7Q: "كيف أثبّت الإضافة بلا متجر؟",
  faq7A:
    "نزّل الملف المضغوط لمتصفحك من هذه الصفحة، فكّ ضغطه، ثم حمّل المجلد من صفحة الإضافات في المتصفح. متصفحات كروم تأخذ ملف كروم، وفايرفوكس له ملفه.",
  faq8Q: "هل تعمل في سفاري؟",
  faq8A:
    "لا. الإضافة مبنية لكروم وفايرفوكس. والتطبيق المكتبي يعمل على ماك، فتستطيع لصق الرابط فيه.",

  footerTagline: "مدير تنزيلات يعمل على حاسوبك. بالعربية والإنجليزية.",
  footerProduct: "المنتج",
  footerResources: "المصادر",
  footerInstall: "التثبيت",
  footerDocs: "التوثيق",
  footerReleases: "الإصدارات",
  footerLicenseLink: "الرخصة",
  footerIssues: "المشاكل",
  footerOpenSource: "مجاني ومفتوح المصدر",
  footerRights: "مصنوع للينكس وويندوز وماك.",
};

export const copy: Record<Lang, Copy> = { en, ar };

const TICKER: Record<Lang, string[]> = {
  en: [
    "Every site in one queue",
    "Big files fetched in up to 16 parts",
    "Picks up where it stopped",
    "No account, no cloud",
    "For Linux, Windows and macOS",
    "Browser add-on for Chrome and Firefox",
    "Free and open source",
  ],
  ar: [
    "كل المواقع في قائمة واحدة",
    "الملفات الكبيرة على 16 جزءًا",
    "يكمل من حيث توقف",
    "بلا حساب وبلا سحابة",
    "لينكس وويندوز وماك",
    "إضافة للمتصفح لكروم وفايرفوكس",
    "مجاني ومفتوح المصدر",
  ],
};

const INSTALL_COMMANDS = {
  linux: "curl -fsSL https://zylra.aether-dz.cv/extension/install-linux.sh | bash",
  windows: "irm https://zylra.aether-dz.cv/extension/install-windows.ps1 | iex",
  macos: "curl -fsSL https://zylra.aether-dz.cv/extension/install-macos.sh | bash",
} as const;

const BASE = import.meta.env.BASE_URL;
// The live demo is built by `npm run build:site` into <site>/app/. A host that
// only builds this package (the Vercel project) has no copy, so it falls back
// to the GitHub Pages build instead of embedding a 404.
const DEMO =
  import.meta.env.VITE_DEMO_URL ??
  (BASE === "/" ? "https://aetherdz.github.io/zylra/app/" : `${BASE}app/`);

const REPO = "Aetherdz/zylra";
const REPO_URL = `https://github.com/${REPO}`;
const RELEASES = `https://github.com/${REPO}/releases/latest`;
const API = `https://api.github.com/repos/${REPO}/releases/latest`;
const REPO_API = `https://api.github.com/repos/${REPO}`;
const STATS_KEY = "zylra-repo-stats";
const STATS_TTL = 30 * 60 * 1000;

const CHROMIUM_PATHS = [
  "chrome://extensions",
  "edge://extensions",
  "brave://extensions",
  "opera://extensions",
  "vivaldi://extensions",
] as const;

const FIREFOX_PATH = "about:debugging#/runtime/this-firefox";

const SECTION_IDS = ["how", "app", "extension", "download", "faq"] as const;
type SectionId = (typeof SECTION_IDS)[number];

const COMPARE: Record<Lang, Array<[string, string, string]>> = {
  en: [
    ["Resume after a restart", "Sometimes", "From the last byte"],
    ["Connections per file", "One", "Up to sixteen"],
    ["One queue for everything", "No", "Yes"],
    ["Grabs video on a page", "Link only", "Finds the media"],
    ["Paste a list of links", "No", "Yes"],
    ["Source code", "Closed", "MIT"],
  ],
  ar: [
    ["الاستكمال بعد إعادة التشغيل", "أحيانًا", "من آخر بايت"],
    ["الاتصالات لكل ملف", "اتصال واحد", "حتى ستة عشر"],
    ["قائمة واحدة لكل شيء", "لا", "نعم"],
    ["التقاط فيديو من صفحة", "الرابط فقط", "يجد الوسائط"],
    ["استيراد قائمة روابط", "لا", "نعم"],
    ["الشيفرة المصدرية", "مغلقة", "MIT"],
  ],
};

const NAV: Array<{ id: SectionId; key: keyof Copy }> = [
  { id: "how", key: "navHow" },
  { id: "app", key: "navApp" },
  { id: "extension", key: "navExtension" },
  { id: "faq", key: "navQuestions" },
];

/* Real captures of the desktop app and the extension popup. Each screen has a
   light and a dark capture taken from the live demo and the built extension. */
const SURFACE_PREVIEWS = [
  {
    light: "screenshots/preview-queue-light.webp",
    dark: "screenshots/preview-queue-dark.webp",
    width: 1600,
    height: 1000,
    popup: false,
  },
  {
    light: "screenshots/preview-popup-light.webp",
    dark: "screenshots/preview-popup-dark.webp",
    width: 768,
    height: 1160,
    popup: true,
  },
  {
    light: "screenshots/preview-history-light.webp",
    dark: "screenshots/preview-history-dark.webp",
    width: 1600,
    height: 1000,
    popup: false,
  },
] as const;

function detectPlatform(): "linux" | "windows" | "macos" | "unknown" {
  if (typeof navigator === "undefined") return "unknown";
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

type PlatformAssetKind = "windows" | "macos" | "appimage" | "deb";

const ASSET_FORMAT: Record<PlatformAssetKind, string> = {
  windows: ".exe",
  macos: ".dmg",
  appimage: ".AppImage",
  deb: ".deb",
};

function listPlatformAssets(
  release: Release | null,
): Array<{ kind: PlatformAssetKind; name: string; url: string }> {
  if (!release) return [];
  const assets = release.assets.filter(
    (asset) => !/sha256|sig|latest\.json/i.test(asset.name),
  );
  const targets: Array<{ kind: PlatformAssetKind; pattern: RegExp }> = [
    { kind: "windows", pattern: /\.exe$/i },
    { kind: "macos", pattern: /\.dmg$/i },
    { kind: "appimage", pattern: /\.appimage$/i },
    { kind: "deb", pattern: /\.deb$/i },
  ];
  const out: Array<{ kind: PlatformAssetKind; name: string; url: string }> = [];
  for (const target of targets) {
    const found = assets.find((asset) => target.pattern.test(asset.name));
    if (found) {
      out.push({
        kind: target.kind,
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

interface RepoStats {
  stars: number;
  at: number;
}

function readRepoStats(): RepoStats | null {
  try {
    const raw = window.localStorage.getItem(STATS_KEY);
    if (!raw) return null;
    const value = JSON.parse(raw) as Partial<RepoStats>;
    if (typeof value?.stars !== "number" || !Number.isFinite(value.stars)) {
      return null;
    }
    return { stars: value.stars, at: typeof value.at === "number" ? value.at : 0 };
  } catch {
    return null;
  }
}

/* Live star counter. Cached for half an hour so repeat visits do not spend the
   unauthenticated GitHub quota; a failed fetch keeps the last cached number. */
function useRepoStats(): number | null {
  const [stars, setStars] = useState<number | null>(
    () => readRepoStats()?.stars ?? null,
  );

  useEffect(() => {
    const cached = readRepoStats();
    if (cached && Date.now() - cached.at < STATS_TTL) {
      setStars(cached.stars);
      return;
    }
    const controller = new AbortController();
    async function load() {
      try {
        const response = await fetch(REPO_API, {
          headers: { Accept: "application/vnd.github+json" },
          signal: controller.signal,
        });
        if (!response.ok) throw new Error(`HTTP ${response.status}`);
        const data = (await response.json()) as { stargazers_count?: unknown };
        if (typeof data?.stargazers_count !== "number") return;
        if (controller.signal.aborted) return;
        const next: RepoStats = {
          stars: data.stargazers_count,
          at: Date.now(),
        };
        setStars(next.stars);
        try {
          window.localStorage.setItem(STATS_KEY, JSON.stringify(next));
        } catch {
          // Private mode can block storage; the live number still renders.
        }
      } catch {
        // Keep a stale cached count if there is one; otherwise show no count.
      }
    }
    void load();
    return () => controller.abort();
  }, []);

  return stars;
}

function formatStars(value: number): string {
  if (value < 1000) return String(value);
  return new Intl.NumberFormat("en", {
    notation: "compact",
    maximumFractionDigits: 1,
  })
    .format(value)
    .replace("K", "k")
    .replace("M", "m");
}

function useScrolled(): boolean {
  const [scrolled, setScrolled] = useState(false);
  useEffect(() => {
    const onScroll = () => setScrolled(window.scrollY > 8);
    onScroll();
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => window.removeEventListener("scroll", onScroll);
  }, []);
  return scrolled;
}

function useScrollProgress(): number {
  const [progress, setProgress] = useState(0);
  useEffect(() => {
    let frame = 0;
    const update = () => {
      frame = 0;
      const root = document.documentElement;
      const max = root.scrollHeight - window.innerHeight;
      setProgress(max > 0 ? Math.min(1, Math.max(0, window.scrollY / max)) : 0);
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(update);
    };
    update();
    window.addEventListener("scroll", schedule, { passive: true });
    window.addEventListener("resize", schedule);
    return () => {
      if (frame) cancelAnimationFrame(frame);
      window.removeEventListener("scroll", schedule);
      window.removeEventListener("resize", schedule);
    };
  }, []);
  return progress;
}

function useActiveSection(ids: readonly string[]): string {
  const [active, setActive] = useState<string>(ids[0] ?? "");
  useEffect(() => {
    const nodes = ids
      .map((id) => document.getElementById(id))
      .filter((node): node is HTMLElement => Boolean(node));
    if (!nodes.length || !("IntersectionObserver" in window)) return;
    const visible = new Set<string>();
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) visible.add(entry.target.id);
          else visible.delete(entry.target.id);
        }
        const first = ids.find((id) => visible.has(id));
        if (first) setActive(first);
      },
      { rootMargin: "-18% 0px -70% 0px", threshold: 0 },
    );
    nodes.forEach((node) => observer.observe(node));
    return () => observer.disconnect();
  }, [ids]);
  return active;
}

function useReveal(resetKey?: string): void {
  useEffect(() => {
    const nodes = Array.from(document.querySelectorAll<HTMLElement>("[data-reveal]"));
    const reduce =
      window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches ?? false;
    if (reduce || !("IntersectionObserver" in window)) {
      nodes.forEach((node) => node.classList.add("is-in"));
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (!entry.isIntersecting) continue;
          entry.target.classList.add("is-in");
          observer.unobserve(entry.target);
        }
      },
      { threshold: 0.08, rootMargin: "0px 0px -6% 0px" },
    );
    nodes.forEach((node) => observer.observe(node));
    return () => observer.disconnect();
  }, [resetKey]);
}

/* The prerendered pages live at / (English) and /ar/ (Arabic); ?lang= still
   wins for previews and the demo iframe. */
function initialLangFromLocation(): Lang {
  if (typeof window === "undefined") return "en";
  const query = new URLSearchParams(window.location.search).get("lang");
  if (query === "ar" || query === "en") return query;
  return /\/ar\/?$/.test(window.location.pathname) ? "ar" : "en";
}

function storedTheme(): ThemePref | null {
  if (typeof window === "undefined") return null;
  const value = new URLSearchParams(window.location.search).get("theme");
  if (value === "light" || value === "dark" || value === "system") return value;
  try {
    const saved = window.localStorage.getItem("zylra-theme");
    if (saved === "light" || saved === "dark" || saved === "system") return saved;
  } catch {
    // Storage can be unavailable; fall through to the system preference.
  }
  return null;
}

function initialThemePref(): ThemePref {
  return storedTheme() ?? "light";
}

function storedPalette(): Palette {
  if (typeof window === "undefined") return "hum";
  const query = new URLSearchParams(window.location.search).get("palette");
  if (query === "hum" || query === "folio" || query === "tenth" || query === "argot") {
    return query;
  }
  try {
    const saved = window.localStorage.getItem("zylra-palette");
    if (saved === "hum" || saved === "folio" || saved === "tenth" || saved === "argot") {
      return saved;
    }
  } catch {
    // Storage can be unavailable; the default palette still applies.
  }
  return "hum";
}

function resolveTheme(pref: ThemePref): Theme {
  if (pref !== "system") return pref;
  if (typeof window === "undefined") return "light";
  return window.matchMedia?.("(prefers-color-scheme: dark)")?.matches ? "dark" : "light";
}

function DownloadGlyph({ size = 15 }: { size?: number }) {
  return (
    <svg viewBox="0 0 24 24" width={size} height={size} fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M12 3.8v10.4" />
      <path d="m7.8 10.4 4.2 4.2 4.2-4.2" />
      <path d="M4.8 18.4h14.4" />
    </svg>
  );
}

function ArrowGlyph() {
  return (
    <svg className="arrow" viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M3 8h9.5" />
      <path d="m9.2 4.2 4 3.8-4 3.8" />
    </svg>
  );
}

function CopyGlyph() {
  return (
    <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="8.5" y="8.5" width="11" height="11" rx="0" />
      <path d="M15.5 8.5v-2a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2" />
    </svg>
  );
}

function CheckGlyph() {
  return (
    <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="m5 12.5 4.5 4.5L19 7" />
    </svg>
  );
}

function GitHubGlyph({ size = 15 }: { size?: number }) {
  return (
    <svg viewBox="0 0 16 16" width={size} height={size} aria-hidden="true">
      <path
        fill="currentColor"
        d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82a7.4 7.4 0 0 1 2-.27c.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8Z"
      />
    </svg>
  );
}

function StarGlyph({ size = 12 }: { size?: number }) {
  return (
    <svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true">
      <path
        fill="currentColor"
        d="M12 2.4l2.9 5.9 6.5.95-4.7 4.6 1.1 6.5L12 17.3l-5.8 3.05 1.1-6.5-4.7-4.6 6.5-.95L12 2.4Z"
      />
    </svg>
  );
}

function ThemeGlyph({ pref }: { pref: ThemePref }) {
  if (pref === "light") {
    return (
      <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" aria-hidden="true">
        <circle cx="12" cy="12" r="4" />
        <path d="M12 3.2v2M12 18.8v2M3.2 12h2M18.8 12h2M5.8 5.8l1.4 1.4M16.8 16.8l1.4 1.4M18.2 5.8l-1.4 1.4M7.2 16.8l-1.4 1.4" />
      </svg>
    );
  }
  if (pref === "dark") {
    return (
      <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" aria-hidden="true">
        <path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5Z" strokeLinejoin="round" />
      </svg>
    );
  }
  return (
    <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="3.5" y="4.5" width="17" height="11.5" />
      <path d="M9 20h6M12 16v4" />
    </svg>
  );
}

type GlyphName =
  | "bolt"
  | "queue"
  | "resume"
  | "lock"
  | "window"
  | "cursor"
  | "grid"
  | "puzzle"
  | "terminal"
  | "download"
  | "sparkles"
  | "heart"
  | "check";

function Glyph({ name, size = 16 }: { name: GlyphName; size?: number }) {
  const common = {
    className: "glyph",
    width: size,
    height: size,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.7,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
    "aria-hidden": true,
  };
  switch (name) {
    case "bolt":
      return (
        <svg {...common}>
          <path d="M13 2.5 5 13.5h6l-1 8 8-11h-6l1-8Z" />
        </svg>
      );
    case "queue":
      return (
        <svg {...common}>
          <rect x="3.5" y="4" width="17" height="4.5" rx="1.6" />
          <rect x="3.5" y="10" width="17" height="4.5" rx="1.6" />
          <rect x="3.5" y="16" width="11.5" height="4.5" rx="1.6" />
        </svg>
      );
    case "resume":
      return (
        <svg {...common}>
          <path d="M3.5 12a8.5 8.5 0 1 0 2.8-6.3" />
          <path d="M3.5 4.5V9h4.5" />
          <path d="m10.5 9 5 3-5 3V9Z" />
        </svg>
      );
    case "lock":
      return (
        <svg {...common}>
          <rect x="5" y="10.5" width="14" height="10.5" rx="2.2" />
          <path d="M8 10.5V7.5a4 4 0 0 1 8 0v3M12 14.5v2.5" />
        </svg>
      );
    case "window":
      return (
        <svg {...common}>
          <rect x="3" y="4" width="18" height="16" rx="2.6" />
          <path d="M3 9h18M12 12.5v4M9.5 14.5 12 12.5l2.5 2" />
        </svg>
      );
    case "cursor":
      return (
        <svg {...common}>
          <path d="m5 3.5 13.5 6-5.8 1.9-2 5.8L5 3.5Z" />
          <path d="m14 14 5 5" />
        </svg>
      );
    case "grid":
      return (
        <svg {...common}>
          <rect x="4" y="4" width="7" height="7" rx="1.8" />
          <rect x="13" y="4" width="7" height="7" rx="1.8" />
          <rect x="4" y="13" width="7" height="7" rx="1.8" />
          <rect x="13" y="13" width="7" height="7" rx="1.8" />
        </svg>
      );
    case "puzzle":
      return (
        <svg {...common}>
          <path d="M9.5 4a2 2 0 1 1 4 0V5h4.5v4.5h-1a2 2 0 1 0 0 4h1V18H13.5v-1a2 2 0 1 0-4 0v1H5v-4.5h1a2 2 0 1 0 0-4H5V5h4.5V4Z" />
        </svg>
      );
    case "terminal":
      return (
        <svg {...common}>
          <rect x="3" y="4.5" width="18" height="15" rx="2.4" />
          <path d="m7 10 3 2.5L7 15M12.5 15H17" />
        </svg>
      );
    case "download":
      return (
        <svg {...common}>
          <path d="M12 3.5v11" />
          <path d="m7.5 10.5 4.5 4.5 4.5-4.5" />
          <path d="M4.5 19.5h15" />
        </svg>
      );
    case "sparkles":
      return (
        <svg {...common}>
          <path d="M12 3.5 13.7 9l5.3 1.7-5.3 1.7L12 17.5l-1.7-5.1L5 10.7 10.3 9 12 3.5Z" />
          <path d="M19 15.5v4M17 17.5h4" />
        </svg>
      );
    case "heart":
      return (
        <svg {...common}>
          <path d="M12 20s-7.5-4.4-7.5-9.6A4.3 4.3 0 0 1 12 7.7a4.3 4.3 0 0 1 7.5 2.7C19.5 15.6 12 20 12 20Z" />
        </svg>
      );
    case "check":
      return (
        <svg {...common}>
          <circle cx="12" cy="12" r="8.5" />
          <path d="m8.5 12.2 2.4 2.4 4.6-4.8" />
        </svg>
      );
    default:
      return null;
  }
}

function ShellCommand({ command }: { command: string }) {
  const parts = command.split("/");
  return (
    <code dir="ltr">
      {parts.map((part, index) => (
        <span key={`${index}-${part}`}>
          {index > 0 ? (
            <>
              /<wbr />
            </>
          ) : null}
          {part}
        </span>
      ))}
    </code>
  );
}

function SurfacePreview({
  index,
  theme,
  alt,
}: {
  index: number;
  theme: Theme;
  alt: string;
}) {
  const shot = SURFACE_PREVIEWS[index];
  return (
    <figure className={`preview-stage${shot.popup ? " preview-stage--popup" : ""}`}>
      <img
        className="preview-shot"
        src={`${BASE}${theme === "dark" ? shot.dark : shot.light}`}
        width={shot.width}
        height={shot.height}
        alt={alt}
        loading="lazy"
        decoding="async"
      />
    </figure>
  );
}

export default function App({ initialLang }: { initialLang?: Lang } = {}) {
  const [lang, setLang] = useState<Lang>(() => initialLang ?? initialLangFromLocation());
  const [themePref, setThemePref] = useState<ThemePref>(initialThemePref);
  const [theme, setTheme] = useState<Theme>(() => resolveTheme(initialThemePref()));
  const [palette, setPalette] = useState<Palette>(storedPalette);
  const [copied, setCopied] = useState(false);
  const [installOs, setInstallOs] = useState<"linux" | "windows" | "macos">(() => {
    const detected = detectPlatform();
    return detected === "windows" || detected === "macos" ? detected : "linux";
  });
  const release = useRelease();
  const stars = useRepoStats();
  const platform = useMemo(detectPlatform, []);
  const t: Copy = copy[lang];
  const scrolled = useScrolled();
  const progress = useScrollProgress();
  const active = useActiveSection(SECTION_IDS);
  useReveal(lang);

  useEffect(() => {
    applyDocumentSeo(lang, copy[lang]);
  }, [lang]);

  const switchLang = (next: Lang) => {
    setLang(next);
    const path = window.location.pathname;
    const isArabicPath = /\/ar\/?$/.test(path);
    let nextPath = path;
    if (next === "ar" && !isArabicPath) {
      nextPath = `${path.endsWith("/") ? path : `${path}/`}ar/`;
    } else if (next === "en" && isArabicPath) {
      nextPath = path.replace(/\/ar\/?$/, "/");
    }
    if (nextPath !== path) {
      window.history.replaceState(
        null,
        "",
        `${nextPath}${window.location.search}${window.location.hash}`,
      );
    }
  };

  useEffect(() => {
    const root = document.documentElement;
    root.dataset.accent = palette;
    try {
      window.localStorage.setItem("zylra-palette", palette);
    } catch {
      // Storage can be unavailable; the palette still applies for this visit.
    }
  }, [palette]);

  useEffect(() => {
    const root = document.documentElement;
    const media = window.matchMedia?.("(prefers-color-scheme: dark)");
    const apply = () => {
      const next = resolveTheme(themePref);
      setTheme(next);
      root.dataset.theme = next;
      try {
        window.localStorage.setItem("zylra-theme", themePref);
      } catch {
        // Storage can be unavailable; the preference still applies for this visit.
      }
    };
    apply();
    if (themePref === "system" && media) {
      media.addEventListener("change", apply);
      return () => media.removeEventListener("change", apply);
    }
  }, [themePref]);

  useEffect(() => {
    if (!copied) return;
    const id = window.setTimeout(() => setCopied(false), 2000);
    return () => window.clearTimeout(id);
  }, [copied]);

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
  const chromeZip = ext.chrome ?? `${BASE}extension/zylra-extension-1.0.5-chrome.zip`;
  const firefoxZip = ext.firefox ?? `${BASE}extension/zylra-extension-1.0.5-firefox.zip`;
  const demoHref = `${DEMO}?demo&theme=${theme}&lang=${lang}`;
  const themeLabel =
    themePref === "light" ? t.light : themePref === "dark" ? t.dark : t.system;

  const benefits: Array<[string, string]> = [
    [t.benefit1Title, t.benefit1Body],
    [t.benefit2Title, t.benefit2Body],
    [t.benefit3Title, t.benefit3Body],
    [t.benefit4Title, t.benefit4Body],
  ];

  const surfaces: Array<[string, string]> = [
    [t.surface1Title, t.surface1Body],
    [t.surface2Title, t.surface2Body],
    [t.surface3Title, t.surface3Body],
  ];

  const benefitIcons: GlyphName[] = ["bolt", "queue", "resume", "lock"];
  const surfaceIcons: GlyphName[] = ["window", "cursor", "grid"];

  const steps: Array<[string, string]> = [
    [t.extStep1Title, t.extStep1Body],
    [t.extStep2Title, t.extStep2Body],
    [t.extStep3Title, t.extStep3Body],
    [t.extStep4Title, t.extStep4Body],
  ];

  const faqs: Array<[string, string]> = [
    [t.faq1Q, t.faq1A],
    [t.faq2Q, t.faq2A],
    [t.faq3Q, t.faq3A],
    [t.faq4Q, t.faq4A],
    [t.faq5Q, t.faq5A],
    [t.faq6Q, t.faq6A],
    [t.faq7Q, t.faq7A],
    [t.faq8Q, t.faq8A],
  ];

  function cycleTheme() {
    setThemePref((pref) =>
      pref === "light" ? "dark" : pref === "dark" ? "system" : "light",
    );
  }

  return (
    <div className="site">
      <a className="skip-link" href="#main">
        {lang === "ar" ? "تجاوز إلى المحتوى" : "Skip to content"}
      </a>

      <div className="rail" aria-hidden="true">
        <div className="rail-fill" style={{ transform: `scaleX(${progress})` }} />
      </div>

      <header className={`site-header${scrolled ? " is-scrolled" : ""}`}>
        <div className="wrap header-inner">
          <a className="brand" href="#top" aria-label="Zylra">
            <BrandMark size={34} className="brand-mark" title={null} />
            <span className="brand-name">Zylra</span>
          </a>

          <nav className="nav-links" aria-label={t.navLabel}>
            {NAV.map((item) => (
              <a
                key={item.id}
                href={`#${item.id}`}
                aria-current={active === item.id ? "true" : undefined}
              >
                {t[item.key]}
              </a>
            ))}
          </nav>

          <div className="header-controls">
            <a
              className="header-github"
              href={REPO_URL}
              target="_blank"
              rel="noreferrer"
              aria-label={
                stars !== null
                  ? `${t.repoAria} — ${t.repoStarsLabel}: ${stars}`
                  : t.repoAria
              }
              title={
                stars !== null
                  ? `${t.repoStarsLabel}: ${stars}`
                  : t.repoAria
              }
            >
              <GitHubGlyph size={15} />
              <span className="header-github-label">GitHub</span>
              {stars !== null ? (
                <span className="github-stars" dir="ltr">
                  <StarGlyph size={11} />
                  {formatStars(stars)}
                </span>
              ) : null}
            </a>

            <div className="palette-toggle" role="group" aria-label={t.paletteLabel}>
              {PALETTES.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  className={palette === item.id ? "active" : ""}
                  data-palette={item.id}
                  onClick={() => setPalette(item.id)}
                  aria-label={`${t.paletteLabel}: ${item.name}`}
                  aria-pressed={palette === item.id}
                  title={item.name}
                >
                  <span />
                </button>
              ))}
            </div>

            <button
              type="button"
              className="icon-btn"
              onClick={cycleTheme}
              aria-label={`${t.themeLabel}: ${themeLabel}`}
              title={`${t.themeLabel}: ${themeLabel}`}
            >
              <ThemeGlyph pref={themePref} />
            </button>

            <div className="lang-toggle" role="group" aria-label={t.langLabel}>
              <button
                type="button"
                className={lang === "en" ? "active" : ""}
                onClick={() => switchLang("en")}
                aria-pressed={lang === "en"}
              >
                EN
              </button>
              <span className="lang-divider" aria-hidden="true">
                │
              </span>
              <button
                type="button"
                className={lang === "ar" ? "active" : ""}
                onClick={() => switchLang("ar")}
                aria-pressed={lang === "ar"}
              >
                ع
              </button>
            </div>

            <a className="header-cta" href="#download" aria-label={t.navDownload}>
              <DownloadGlyph size={14} />
              <span>{t.navDownload}</span>
            </a>
          </div>
        </div>
      </header>

      <main id="main">
        <section className="hero" id="top">
          <div className="hero-bg" aria-hidden="true">
            <span className="hero-blob hero-blob--a" />
            <span className="hero-blob hero-blob--b" />
            <span className="hero-blob hero-blob--c" />
            <DotField />
          </div>

          <div className="wrap hero-inner">
            <div className="hero-copy">
              <a className="eyebrow announce" href="#download">
                <span className="ping" aria-hidden="true" />
                <span className="announce-badge">{t.heroBadge}</span>
                <span className="announce-text">{t.heroEyebrow}</span>
                <span className="announce-arrow" aria-hidden="true">
                  <ArrowGlyph />
                </span>
              </a>

              <h1>
                <span>{t.heroTitle1}</span>
                <span className="hero-accent-line">{t.heroTitle2}</span>
              </h1>

              <p className="hero-lead">{t.heroLead}</p>

              <div className="hero-actions">
                <a
                  className="btn-primary"
                  href={asset?.url ?? RELEASES}
                  target="_blank"
                  rel="noreferrer"
                >
                  <span className="btn-icon">
                    <DownloadGlyph />
                  </span>
                  <span className="btn-label">
                    {t.downloadFor} {platformLabel}
                  </span>
                  <span className="btn-arrow">
                    <ArrowGlyph />
                  </span>
                </a>
                <a className="btn-secondary" href="#extension">
                  <span className="btn-disc">
                    <ArrowGlyph />
                  </span>
                  <span>{t.addToBrowser}</span>
                </a>
              </div>

              <div className="hero-trust">
                <a
                  href={REPO_URL}
                  target="_blank"
                  rel="noreferrer"
                  aria-label={
                    stars !== null
                      ? `${t.repoAria} — ${t.repoStarsLabel}: ${stars}`
                      : t.repoAria
                  }
                >
                  <GitHubGlyph size={14} />
                  {t.heroSource}
                  {stars !== null ? (
                    <span className="trust-stars" dir="ltr">
                      <StarGlyph size={11} />
                      {formatStars(stars)}
                    </span>
                  ) : null}
                  <span className="ext-arrow" aria-hidden="true">
                    <ArrowGlyph />
                  </span>
                </a>
                <span className="trust-sep" aria-hidden="true" />
                <span className="trust-note">{t.heroLicenseNote}</span>
              </div>

              <p className="hero-note">{t.heroPlatformNote}</p>

              <dl className="hero-stats">
                <div>
                  <dt className="mono" dir="ltr">
                    <CountUp to={16} />
                  </dt>
                  <dd>{t.heroStat1}</dd>
                </div>
                <div>
                  <dt className="mono" dir="ltr">
                    <CountUp to={0} />
                  </dt>
                  <dd>{t.heroStat2}</dd>
                </div>
                <div>
                  <dt className="mono" dir="ltr">
                    <CountUp to={1} />
                  </dt>
                  <dd>{t.heroStat3}</dd>
                </div>
              </dl>
            </div>

            <div className="hero-plate">
              <SpotlightCard className="plate">
                <span className="plate-sheen shimmer" aria-hidden="true" />
                <div className="plate-head">
                  <p className="plate-label">{t.heroReleaseLabel}</p>
                  <span className="plate-state">
                    <i aria-hidden="true" />
                    {t.heroReleaseState}
                  </span>
                </div>
                <p className="plate-title">{t.heroPlateTitle}</p>

                <div className="plate-queue" aria-hidden="true">
                  <div className="pq">
                    <div className="pq-top">
                      <span className="pq-name" dir="ltr">
                        archive.tar.zst
                      </span>
                      <span className="pq-pct" dir="ltr">
                        72%
                      </span>
                    </div>
                    <div className="pq-track">
                      <i style={{ width: "72%", "--i": 0 } as CSSProperties} />
                    </div>
                    <div className="pq-meta">
                      <span dir="ltr">8.4 MB/s</span>
                      <span dir="ltr">2.1 GB</span>
                    </div>
                  </div>
                  <div className="pq">
                    <div className="pq-top">
                      <span className="pq-name" dir="ltr">
                        training-set.zip
                      </span>
                      <span className="pq-pct" dir="ltr">
                        46%
                      </span>
                    </div>
                    <div className="pq-track">
                      <i style={{ width: "46%", "--i": 1 } as CSSProperties} />
                    </div>
                    <div className="pq-meta">
                      <span dir="ltr">5.1 MB/s</span>
                      <span dir="ltr">890 MB</span>
                    </div>
                  </div>
                </div>

                <dl className="plate-list">
                  <div className="plate-row">
                    <dt>{t.platformLinux}</dt>
                    <dd className="mono" dir="ltr">
                      .deb · AppImage
                    </dd>
                  </div>
                  <div className="plate-row">
                    <dt>{t.platformWindows}</dt>
                    <dd className="mono" dir="ltr">
                      .exe
                    </dd>
                  </div>
                  <div className="plate-row">
                    <dt>{t.platformMac}</dt>
                    <dd className="mono" dir="ltr">
                      .dmg
                    </dd>
                  </div>
                </dl>
                <div className="plate-foot">
                  <a href={REPO_URL} target="_blank" rel="noreferrer">
                    <GitHubGlyph size={14} />
                    {t.heroSource}
                  </a>
                  <span>{t.heroLicenseNote}</span>
                </div>
              </SpotlightCard>
            </div>
          </div>
        </section>

        <div className="ticker-band">
          <div className="wrap">
            <div className="ticker-shell">
              <div className="ticker-track">
                {[0, 1].map((group) => (
                  <ul
                    className="ticker-group"
                    key={group}
                    role="list"
                    aria-hidden={group === 1 ? "true" : undefined}
                    aria-label={group === 0 ? t.tickerLabel : undefined}
                  >
                    {TICKER[lang].map((item, index) => (
                      <li key={item}>
                        <span
                          className={`ticker-star ticker-star--${(index % 3) + 1}`}
                          aria-hidden="true"
                        >
                          ✦
                        </span>
                        {item}
                      </li>
                    ))}
                  </ul>
                ))}
              </div>
            </div>
          </div>
        </div>

        <section className="section" id="how" aria-labelledby="how-title">
          <div className="wrap">
            <header className="section-head" data-reveal>
              <span className="pill">
                <Glyph name="bolt" />
                {t.folioHow}
              </span>
              <h2 id="how-title">{t.benefitsTitle}</h2>
              <p className="section-subline">{t.benefitsLead}</p>
            </header>

            <div className="spec-grid">
              {benefits.map(([title, body], index) => (
                <SpotlightCard
                  className="spec-card"
                  key={title}
                  data-reveal
                  style={{ "--d": `${index * 80}ms` } as CSSProperties}
                >
                  <span className="spec-num mono" dir="ltr">
                    {String(index + 1).padStart(2, "0")}
                  </span>
                  <span className="icon-chip">
                    <Glyph name={benefitIcons[index]} size={20} />
                  </span>
                  <h3>{title}</h3>
                  <p>{body}</p>
                </SpotlightCard>
              ))}
            </div>
          </div>
        </section>

        <section className="section" id="app" aria-labelledby="app-title">
          <div className="wrap">
            <div className="panel" data-reveal>
              <header className="panel-head">
                <span className="pill">
                  <Glyph name="window" />
                  {t.folioApp}
                </span>
                <h2 id="app-title">{t.surfacesTitle}</h2>
                <p className="panel-lead">{t.surfacesLead}</p>
              </header>

              <div className="feature-rows">
                {surfaces.map(([title, body], index) => (
                  <article
                    className={`feature-row${index % 2 === 1 ? " is-reverse" : ""}`}
                    key={title}
                    data-reveal
                    style={{ "--d": `${index * 70}ms` } as CSSProperties}
                  >
                    <div className="feature-copy">
                      <span className="icon-chip">
                        <Glyph name={surfaceIcons[index]} size={20} />
                      </span>
                      <h3>{title}</h3>
                      <p>{body}</p>
                    </div>
                    <div className="preview-wrap">
                      <TiltedPreview
                        className="preview"
                        baseRotateY={index % 2 === 1 ? 5 : -5}
                        baseRotateX={2}
                      >
                        <SurfacePreview index={index} theme={theme} alt={title} />
                      </TiltedPreview>
                    </div>
                  </article>
                ))}
              </div>

              <div className="panel-foot">
                <a
                  className="btn-primary btn-compact"
                  href={demoHref}
                  target="_blank"
                  rel="noreferrer"
                >
                  <span className="btn-label">{t.surfaceLiveLink}</span>
                  <span className="btn-arrow">
                    <ArrowGlyph />
                  </span>
                </a>
              </div>
            </div>
          </div>
        </section>

        <section className="section" id="extension" aria-labelledby="extension-title">
          <div className="wrap">
            <div className="panel" data-reveal>
              <header className="panel-head">
                <span className="pill">
                  <Glyph name="puzzle" />
                  {t.folioExtension}
                </span>
                <h2 id="extension-title">{t.extTitle}</h2>
                <p className="panel-lead">{t.extLead}</p>
              </header>

              <div className="ext-body">
                <ol className="steps">
                  {steps.map(([title, body], index) => (
                    <li key={title}>
                      <span className="step-num mono" dir="ltr">
                        {String(index + 1).padStart(2, "0")}
                      </span>
                      <div>
                        <h3>{title}</h3>
                        <p>{body}</p>
                        {index === 2 ? (
                          <ul className="path-line" dir="ltr">
                            {CHROMIUM_PATHS.map((path) => (
                              <li key={path}>
                                <code>{path}</code>
                              </li>
                            ))}
                          </ul>
                        ) : null}
                        {index === 3 ? (
                          <ul className="path-line" dir="ltr">
                            <li>
                              <code>{FIREFOX_PATH}</code>
                            </li>
                          </ul>
                        ) : null}
                      </div>
                    </li>
                  ))}
                </ol>

                <div className="matrix-wrap">
                  <table className="matrix">
                    <thead>
                      <tr>
                        <th scope="col">{t.matrixBrowser}</th>
                        <th scope="col">{t.matrixBuild}</th>
                        <th scope="col">{t.matrixDownload}</th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr>
                        <th scope="row">{t.matrixChromium}</th>
                        <td data-label={t.matrixBuild}>
                          {t.matrixChromiumBrowsers}
                        </td>
                        <td data-label={t.matrixDownload}>
                          <a
                            className="btn-small"
                            href={chromeZip}
                            target="_blank"
                            rel="noreferrer"
                          >
                            {t.extChromeZip}
                            <DownloadGlyph size={12} />
                          </a>
                        </td>
                      </tr>
                      <tr>
                        <th scope="row">{t.matrixFirefox}</th>
                        <td data-label={t.matrixBuild}>
                          {t.matrixFirefoxBuild}
                        </td>
                        <td data-label={t.matrixDownload}>
                          <a
                            className="btn-small"
                            href={firefoxZip}
                            target="_blank"
                            rel="noreferrer"
                          >
                            {t.extFirefoxZip}
                            <DownloadGlyph size={12} />
                          </a>
                        </td>
                      </tr>
                      <tr>
                        <th scope="row">{t.matrixSafari}</th>
                        <td data-label={t.matrixBuild}>{t.matrixSafariNote}</td>
                        <td className="matrix-none" data-label={t.matrixDownload}>
                          {t.matrixNone}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                  <p className="matrix-note">{t.extMatrixNote}</p>
                </div>
              </div>

              <SpotlightCard className="managed" data-reveal>
                <div className="managed-copy">
                  <span className="icon-chip">
                    <Glyph name="terminal" size={20} />
                  </span>
                  <h3>{t.extManagedTitle}</h3>
                  <p>{t.extManagedLead}</p>
                  <p className="managed-note">{t.extManagedNote}</p>
                </div>

                <div className="command">
                  <div className="command-head">
                    <span className="command-label">{t.commandLabel}</span>
                    <div className="os-tabs" role="group" aria-label={t.commandLabel}>
                      {(["linux", "windows", "macos"] as const).map((value) => (
                        <button
                          key={value}
                          type="button"
                          aria-pressed={installOs === value}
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
                  </div>
                  <div className="command-row">
                    <span className="prompt" aria-hidden="true">
                      $
                    </span>
                    <ShellCommand command={INSTALL_COMMANDS[installOs]} />
                    <button
                      type="button"
                      className={`copy-btn${copied ? " is-copied" : ""}`}
                      onClick={() => {
                        void navigator.clipboard
                          ?.writeText(INSTALL_COMMANDS[installOs])
                          .then(() => setCopied(true))
                          .catch(() => setCopied(false));
                      }}
                    >
                      {copied ? <CheckGlyph /> : <CopyGlyph />}
                      <span>{copied ? t.extCopied : t.extCopy}</span>
                    </button>
                    <span className="sr-only" aria-live="polite">
                      {copied ? t.extCopied : ""}
                    </span>
                  </div>
                </div>
              </SpotlightCard>
            </div>
          </div>
        </section>

        <section className="section" id="download" aria-labelledby="download-title">
          <div className="wrap">
            <div className="panel" data-reveal>
              <header className="panel-head">
                <span className="pill">
                  <Glyph name="download" />
                  {t.folioDownload}
                </span>
                <h2 id="download-title">
                  {t.dlTitleA}{" "}
                  <span className="accent-red">{t.dlTitleB}</span>
                </h2>
                <p className="panel-lead">{t.dlLead}</p>
              </header>

              <div className="download-body">
                <div className="download-actions">
                  <a
                    className="btn-primary"
                    href={asset?.url ?? RELEASES}
                    target="_blank"
                    rel="noreferrer"
                  >
                    <span className="btn-icon">
                      <DownloadGlyph />
                    </span>
                    <span className="btn-label">
                      {t.downloadFor} {platformLabel}
                    </span>
                    <span className="btn-arrow">
                      <ArrowGlyph />
                    </span>
                  </a>
                  <a
                    className="text-link"
                    href={RELEASES}
                    target="_blank"
                    rel="noreferrer"
                  >
                    {t.dlAll}
                    <ArrowGlyph />
                  </a>
                </div>

                <p className="fine-print">{t.dlNote}</p>

                <ul className="platform-list">
                  {platforms.length > 0 ? (
                    platforms.map((item) => (
                      <li key={item.name}>
                        <a href={item.url} target="_blank" rel="noreferrer">
                          <span className="platform-label">
                            {item.kind === "windows"
                              ? t.platformWindows
                              : item.kind === "macos"
                                ? t.platformMac
                                : item.kind === "appimage"
                                  ? t.platformAppImage
                                  : t.platformDeb}
                          </span>
                          <span className="platform-name mono" dir="ltr">
                            {ASSET_FORMAT[item.kind]}
                          </span>
                        </a>
                      </li>
                    ))
                  ) : (
                    <li>
                      <a href={RELEASES} target="_blank" rel="noreferrer">
                        <span className="platform-label">{t.dlAll}</span>
                        <span className="platform-name mono" dir="ltr">
                          github.com/{REPO}/releases
                        </span>
                      </a>
                    </li>
                  )}
                </ul>
              </div>
            </div>
          </div>
        </section>

        <section className="section" id="compare" aria-labelledby="compare-title">
          <div className="wrap">
            <div className="panel" data-reveal>
              <header className="panel-head">
                <span className="pill">
                  <Glyph name="check" />
                  {t.folioCompare}
                </span>
                <h2 id="compare-title">{t.compareTitle}</h2>
                <p className="panel-lead">{t.compareLead}</p>
              </header>

              <div className="compare-wrap">
                <table className="compare">
                  <thead>
                    <tr>
                      <th scope="col">{t.compareFeature}</th>
                      <th scope="col">{t.compareBrowser}</th>
                      <th scope="col" className="is-zylra">
                        {t.compareZylra}
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {COMPARE[lang].map(([feature, browser, zylra]) => (
                      <tr key={feature}>
                        <th scope="row">{feature}</th>
                        <td data-label={t.compareBrowser}>
                          <span>{browser}</span>
                        </td>
                        <td className="is-zylra" data-label={t.compareZylra}>
                          <span className="cmp-val">
                            <span className="cmp-mark" aria-hidden="true">
                              ✓
                            </span>
                            {zylra}
                          </span>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          </div>
        </section>

        <section className="section" id="faq" aria-labelledby="faq-title">
          <div className="wrap">
            <div className="panel" data-reveal>
              <header className="panel-head">
                <span className="pill">
                  <Glyph name="heart" />
                  {t.folioFaq}
                </span>
                <h2 id="faq-title">{t.faqTitle}</h2>
                <p className="panel-lead">{t.faqLead}</p>
              </header>

              <div className="faq-list">
                {faqs.map(([question, answer], index) => (
                  <details key={question}>
                    <summary>
                      <span className="faq-num mono" dir="ltr">
                        {String(index + 1).padStart(2, "0")}
                      </span>
                      <span className="faq-q">{question}</span>
                      <span className="faq-plus" aria-hidden="true">
                        +
                      </span>
                    </summary>
                    <div className="faq-a">
                      <p>{answer}</p>
                    </div>
                  </details>
                ))}
              </div>
            </div>
          </div>
        </section>
      </main>

      <footer className="site-footer">
        <div className="wrap footer-grid">
          <div className="footer-brand">
            <BrandMark size={36} className="brand-mark" title={null} />
            <div>
              <strong>Zylra</strong>
              <p>{t.footerTagline}</p>
              <a
                className="text-link footer-source"
                href={REPO_URL}
                target="_blank"
                rel="noreferrer"
                aria-label={
                  stars !== null
                    ? `${t.repoAria} — ${t.repoStarsLabel}: ${stars}`
                    : t.repoAria
                }
              >
                <GitHubGlyph size={14} />
                {t.heroSource}
                {stars !== null ? (
                  <span className="trust-stars" dir="ltr">
                    <StarGlyph size={11} />
                    {formatStars(stars)}
                  </span>
                ) : null}
              </a>
            </div>
          </div>

          <div className="footer-col footer-product">
            <span className="footer-title">{t.footerProduct}</span>
            <a href="#how">{t.navHow}</a>
            <a href="#app">{t.navApp}</a>
            <a href="#extension">{t.navExtension}</a>
            <a href="#download">{t.navDownload}</a>
          </div>

          <div className="footer-col footer-resources">
            <span className="footer-title">{t.footerResources}</span>
            <a href={`${REPO_URL}#readme`} target="_blank" rel="noreferrer">
              {t.footerDocs}
            </a>
            <a href={RELEASES} target="_blank" rel="noreferrer">
              {t.footerReleases}
            </a>
            <a
              href={`${REPO_URL}/blob/main/LICENSE`}
              target="_blank"
              rel="noreferrer"
            >
              {t.footerLicenseLink}
            </a>
            <a href={`${REPO_URL}/issues`} target="_blank" rel="noreferrer">
              {t.footerIssues}
            </a>
          </div>

          <div className="footer-col footer-install">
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
          <span>
            © {new Date().getFullYear()} Zylra · {t.footerRights}
          </span>
          <span className="footer-meta">{t.footerOpenSource}</span>
        </div>

        <div className="footer-wordmark" aria-hidden="true">
          Zylra
        </div>
      </footer>
    </div>
  );
}
