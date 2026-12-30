import type { HelpCopy, LocaleMeta } from "./types";

export const en = {
  navLabel: "Sections",
  skipToContent: "Skip to content",
  navHow: "How it works",
  navApp: "The app",
  navExtension: "Extension",
  navQuestions: "Questions",
  navDownload: "Download",
  navCli: "CLI",
  navBench: "Benchmarks",
  menuOpen: "Open menu",
  menuClose: "Close menu",

  themeLabel: "Theme",
  light: "Light",
  dark: "Dark",
  system: "System",
  langLabel: "Language",
  tickerLabel: "Highlights",

  heroEyebrow: "Fast · Secure · Lightweight",
  heroBadge: "Open Source",
  heroTitle1: "Fast downloads.",
  heroTitle2: "Keep on your own disk.",
  heroLead: "Zylra is a download manager for your computer. It keeps direct downloads in one queue, fetches large files over up to thirty-two connections, and picks up where it stopped. No account, no cloud.",
  downloadFor: "Download for",
  addToBrowser: "Add to browser",
  heroSource: "Source on GitHub",
  heroLicenseNote: "MIT License",
  heroAppAlt: "The Zylra desktop app showing the download queue",
  heroFeature1Title: "Ultra Fast",
  heroFeature1Body: "Multi-threaded engine",
  heroFeature2Title: "Secure",
  heroFeature2Body: "Your data stays yours",
  heroFeature3Title: "Extensible",
  heroFeature3Body: "Build your workflow",
  repoAria: "Open Zylra on GitHub",
  repoStarsLabel: "GitHub stars",

  folioHow: "01 · How it works",  benefitsTitle: "What changes on a large file.",
  benefitsLead: "Four things you will notice the first time a big download runs.",
  benefit1Title: "Big files stop crawling.",
  benefit1Body:
    "A direct file is fetched over up to thirty-two connections at once, so a slow server no longer means a slow afternoon.",
  benefit2Title: "One queue for everything.",
  benefit2Body:
    "Paste a link, import a list, or drop links on the window. They join the same queue, in the order you added them.",
  benefit3Title: "Resume is real.",
  benefit3Body:
    "Each part of a file keeps its place on disk. Close the app mid-transfer and it continues from the last byte it wrote, not zero.",
  benefit4Title: "Everything stays in one local folder.",
  benefit4Body: "The queue, history and settings live in a single folder on your computer. No account, no sync, no tracking.",

  folioApp: "02 · The app",
  surfacesTitle: "Three views of one queue.",
  surfacesTitleAccent: "one queue.",
  surfacesLead: "The queue, the browser button and the history.",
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
  extTitle: "The extension only hands over a link.",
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
    "Asks for approval once — your password on Linux and macOS, Administrator approval on Windows. On unmanaged Windows PCs, Zylra also prepares the folder for a one-time Load unpacked.",
  extWindowsHelp: "Windows said “Not written”? Read the fix",
  extPreviewAlt:
    "The Zylra extension popup in a browser window: the video it found, the quality and audio track pickers, and the queue below.",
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
  dlScriptLabel: "Install with a script",
  dlScriptTitle: "Install with one command.",
  dlScriptNote:
    "The script pulls the latest release for your system, installs it in your user folder and creates a launcher. Prefer a package? Use the buttons above.",
  dlPackagesLabel: "Package managers",
  dlPackagesTitle: "Prefer a package manager?",
  dlPackagesNote:
    "Install and update Zylra through winget on Windows, Homebrew on macOS or the AUR on Arch Linux. Every manifest lives in the repository under packaging/.",
  platformArch: "Arch Linux",
  platformLinux: "Linux",
  platformWindows: "Windows",
  platformMac: "macOS",
  platformAppImage: "Linux AppImage",
  platformDeb: "Linux deb",
  platformUnknown: "your system",

  folioCli: "05 · Command line",
  cliTitle: "The same queue, from your terminal.",
  cliLead:
    "zylra-cli is a small command-line client for the Zylra desktop app. It talks to the running app over the same local bridge as the browser extension — no account, no second downloader.",
  cliInstallLabel: "Install zylra-cli",
  cliPlatformUnix: "Linux / macOS",
  cliCopy: "Copy",
  cliCopied: "Copied",
  cliNote:
    "Installs separately from the desktop app to ~/.zylra/bin and adds it to PATH. The app must be running, or pass --launch so the CLI starts it.",
  cliExamplesTitle: "Try it",
  cliEx1Hint: "Queue a link",
  cliEx2Hint: "Show the download queue",
  cliEx3Hint: "Machine-readable JSON output",
  cliEx4Hint: "Start the app if it is closed, then queue a link",
  cliEx5Hint: "Inspect one download by id",
  cliDocsLink: "CLI documentation",
  cliPreviewAlt:
    "The zylra-cli interactive screen in a terminal: the Zylra logo, version 0.9.3, browser extension connected, and three downloads with progress bars.",

  folioPerf: "06 · Benchmarks",
  perfTitle: "Measured, then written down.",
  perfLead:
    "Real runs on the 0.7.0 release build. Every number links to its evidence file, caveats included.",
  perfMemoryTitle: "Memory: Zylra 0.7.0 vs Prism 1.4.3",
  perfMemoryLead:
    "Median proportional set size (PSS), MiB — lower is better. Same Linux VM, software rendering.",
  perfIdle: "Idle, window open",
  perfHidden: "Hidden in tray",
  perfDownloads: "Three downloads active",
  perfMemoryNote:
    "Zylra 0.7.0: single run, 20 PSS samples. Prism 1.4.3: median of three runs from the Phase 0 baseline. 61% of Zylra's idle memory is WebKitGTK's renderer and network processes.",
  perfSweepTitle: "Media fragments: 4 → 8 → 16 connections",
  perfSweepLead:
    "40 s HLS fixture, 40 segments, 300 KB/s cap per connection. Median of three runs; taller bars mean more throughput.",
  perfConn: "conn",
  perfSweepNote:
    "16 connections finished the same fixture in 2.06 s instead of 6.30 s at 4 (3.1× faster). Loopback fixture: the 300 KB/s cap is the only limit.",
  perfDeltaTitle: "0.6.3 → 0.7.0 memory, all six scenarios",
  perfHistory: "10,000 history rows",
  perfYtdlp: "yt-dlp job",
  perf7z: "7z archive, 256 MiB",
  perfEvidence: "Evidence",
  perfCaveat:
    "One Linux VM (Ubuntu 24.04, 2 vCPU, 7.8 GiB, no swap), Xvfb 1920×1080 + openbox, `WEBKIT_DISABLE_DMABUF_RENDERER=1` software rendering, WebKitGTK 2.52.6. Zylra 0.7.0: one run, 20 PSS samples; Prism: three runs that spread ±~60 MiB on this shared VM. History: 10,000 rows measures 216.69 MiB against 218.44 MiB empty (−1.75 MiB, within noise). Windows and macOS were not measured.",

  folioCompare: "07 · Compared",
  compareTitle: "Where Zylra differs from the browser.",
  compareLead: "The browser saves the link. Zylra is built around what happens to the file after that.",
  compareFeature: "What you get",
  compareBrowser: "Browser downloader",
  compareZylra: "Zylra",
  folioFaq: "08 · Questions",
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
  footerHelp: "Windows install help",
  footerOpenSource: "Free and open source",
  footerRights: "Zylra contributors",
} as const;

export type Copy = Record<keyof typeof en, string>;

export const enTicker: string[] = [
    "Every site in one queue",
    "Big files fetched in up to 32 parts",
    "Picks up where it stopped",
    "No account, no cloud",
    "For Linux, Windows and macOS",
    "Browser add-on for Chrome and Firefox",
    "Free and open source",
  ];

export const enCompare: Array<[string, string, string]> = [
    ["Resume after a restart", "Sometimes", "From the last byte"],
    ["Connections per file", "One", "Up to thirty-two"],
    ["One queue for everything", "No", "Yes"],
    ["Grabs video on a page", "Link only", "Finds the media"],
    ["Paste a list of links", "No", "Yes"],
    ["Source code", "Bundled with the browser", "MIT"],
  ];

export const enMeta: LocaleMeta = {
  title: "Zylra — Fast, private download manager for Windows, Linux & macOS",
  description:
    "Free, open-source download manager for Windows, Linux and macOS. Up to 32 connections per file, resume after a restart, yt-dlp video, and a Chrome & Firefox extension. No account, no telemetry.",
  ogAlt: "Zylra — a fast, private download manager for Windows, Linux and macOS",
  ogLocale: "en_US",
  keywords:
    "Zylra, download manager, download accelerator, yt-dlp GUI, video downloader, Chrome extension, Firefox extension, Windows download manager, Linux download manager, macOS download manager, open source",
};

export const enHelp: HelpCopy = {
  crumbHome: "Home",
  crumbExtension: "Extension",
  crumbHelp: "Windows install help",
  eyebrow: "Windows · Extension install",
  title: "Fix “the registry key could not be written” on Windows",
  lead: "On Windows, Zylra 0.6.0 stopped at “Not written” when it tried to add the extension to Brave, Chrome or Edge. Zylra 0.6.1 writes the policy where Windows allows it and, on a personal PC, prepares the folder for a one-time Load unpacked.",
  updated: "Applies to Zylra 0.6.1 and later · Extension 1.0.6",
  shotAlt:
    "The Browser install card in Zylra 0.6.0 on Windows: Brave, Not written, the registry path under HKCU and the message the registry key could not be written.",
  shotCaption: "The card reported on Windows with Brave in Zylra 0.6.0.",
  shotBadge: "Reported · 0.6.0",
  whyTitle: "Why the card said “Not written”",
  whyLead:
    "Two separate Windows rules stood in the way. Version 0.6.0 hit the first one; the second still applies to every unmanaged PC.",
  reason1Title: "Software\\Policies is protected",
  reason1Body:
    "Zylra 0.6.0 tried to write the extension policy under HKCU\\Software\\Policies without elevation. Windows lets only Administrators and SYSTEM write below Software\\Policies, under HKCU as well as HKLM. The write was denied, and the card showed the generic registry error instead of the real one.",
  reason2Title: "Personal PCs ignore self-hosted force-install",
  reason2Body:
    "Chrome, Edge and Brave honor a force-install policy for an extension outside their store only on managed devices: Active Directory or Azure AD joined, MDM-managed, or enrolled in Chrome Enterprise Core. On an ordinary home PC the policy is read and skipped, so the extension never installs by itself.",
  fixTitle: "What Zylra 0.6.1 does instead",
  fixLead:
    "The policy write asks for Administrator approval once and verifies every value it wrote. When the browser still does not pick the extension up, the app stages the published Chromium build for a manual load that needs no further rights.",
  step1Title: "Update the desktop app",
  step1Body:
    "Install Zylra 0.6.1 or newer from the download section. The extension stays at 1.0.6 — only the desktop app changed.",
  step2Title: "Register the bridge first",
  step2Body:
    "Open Extension in Zylra and press Install bridge. It copies zylra-host.exe into your user folder and registers native messaging for every browser it finds. This step never asks for administrator rights.",
  step3Title: "Add to browser, then approve UAC once",
  step3Body:
    "Pick the browser and press Add to browser. Windows shows one Administrator approval prompt. Zylra imports the policy into HKLM\\Software\\Policies\\<browser>\\ExtensionSettings and reads all three values back to prove they landed. Cancelling the prompt now reports that it was cancelled instead of a generic error.",
  step4Title: "Managed PC: restart the browser",
  step4Body:
    "The policy installs and pins the extension at the next browser start. The card switches to Installed · v1.0.6 once the profile on disk proves the extension is there.",
  step5Title: "Personal PC: Load unpacked once",
  step5Body:
    "If the extension has not appeared after a few seconds, Zylra unpacks its bundled Chromium build into %APPDATA%\\app.zylra.desktop\\extension-unpacked and opens the browser's extensions page. Turn on Developer mode, choose Load unpacked, and select the folder shown on the card. Copy path and Show in folder are right beside it. The unpacked copy stays loaded across restarts.",
  afterLabel: "After the update",
  afterNote:
    "After updating: the policy is verified, and the manual-load folder is ready when the browser needs it.",
  cardTitle: "Browser install",
  cardBrowser: "Brave",
  cardStatus: "Policy written, not picked up yet",
  cardButton: "Open Brave",
  cardElevated: "Administrator approval was requested once for the system policy.",
  cardUnpackedTitle: "Load the bundled extension manually",
  cardUnpackedHint: "Developer mode → Load unpacked → choose this folder:",
  stillTitle: "If the card still reports an error",
  still1:
    "Approve the UAC prompt. If it was cancelled, the card now says so; press Add to browser again.",
  still2:
    "A security suite or Group Policy can block reg.exe or the policy key. Allow the elevated registry import, or whitelist HKLM\\Software\\Policies\\...\\ExtensionSettings, then retry.",
  still3:
    "On a managed fleet, or from an elevated PowerShell, the published script writes the same policy and opens the browser:",
  scriptLabel: "Windows install script (elevated PowerShell)",
  docsLink: "Full Windows install notes",
  ctaDownload: "Download Zylra",
  ctaExtension: "Back to the extension setup",
};

export const enHelpMeta: LocaleMeta = {
  title: "Zylra on Windows: fix the “Not written” extension error",
  description:
    "Why Zylra 0.6.0 showed “the registry key could not be written” on Windows, and how 0.6.1 and later write the browser policy and prepare a one-time Load unpacked.",
  ogAlt: "Zylra — the Windows extension install error and its fix",
  ogLocale: "en_US",
  keywords:
    "Zylra Windows extension, registry key could not be written, Not written, Browser install, Load unpacked, Chrome policy, Edge policy, Brave policy, HKLM Software Policies, Zylra 0.6.1",
};
