import type { LocaleMeta } from "./types";

export const en = {
  navLabel: "Sections",
  skipToContent: "Skip to content",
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
    "A download manager that runs on your computer. Available in six languages.",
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

export type Copy = Record<keyof typeof en, string>;

export const enTicker: string[] = [
    "Every site in one queue",
    "Big files fetched in up to 16 parts",
    "Picks up where it stopped",
    "No account, no cloud",
    "For Linux, Windows and macOS",
    "Browser add-on for Chrome and Firefox",
    "Free and open source",
  ];

export const enCompare: Array<[string, string, string]> = [
    ["Resume after a restart", "Sometimes", "From the last byte"],
    ["Connections per file", "One", "Up to sixteen"],
    ["One queue for everything", "No", "Yes"],
    ["Grabs video on a page", "Link only", "Finds the media"],
    ["Paste a list of links", "No", "Yes"],
    ["Source code", "Closed", "MIT"],
  ];

export const enMeta: LocaleMeta = {
  title: "Zylra — Fast, private download manager for Windows, Linux & macOS",
  description:
    "Free, open-source download manager for Windows, Linux and macOS. Up to 16 connections per file, resume after a restart, yt-dlp video, and a Chrome & Firefox extension. No account, no telemetry.",
  ogAlt: "Zylra — a fast, private download manager for Windows, Linux and macOS",
  ogLocale: "en_US",
  keywords:
    "Zylra, download manager, download accelerator, yt-dlp GUI, video downloader, Chrome extension, Firefox extension, Windows download manager, Linux download manager, macOS download manager, open source",
};
