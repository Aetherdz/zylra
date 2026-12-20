import type { Copy } from "./en";
import type { LocaleMeta } from "./types";

export const zhCN: Copy = {
  navLabel: "页面导航",
  skipToContent: "跳到主要内容",
  navHow: "工作原理",
  navApp: "应用界面",
  navExtension: "浏览器扩展",
  navQuestions: "常见问题",
  navDownload: "下载",

  themeLabel: "主题",
  paletteLabel: "配色",
  light: "浅色",
  dark: "深色",
  system: "跟随系统",
  langLabel: "语言",
  tickerLabel: "亮点",

  heroEyebrow: "桌面应用 · Linux、Windows、macOS",
  heroBadge: "免费",
  heroTitle1: "所有网站。",
  heroTitle2: "一个下载器。",
  heroLead:
    "Zylra 是你电脑上的下载管理器。它把来自任何网站的下载汇集到一个列表，用多个连接同时抓取大文件，并从中断处接着下载。无需账号，不依赖云端。",
  downloadFor: "下载适用于",
  addToBrowser: "添加到浏览器",
  heroPlatformNote: "从 GitHub Releases 获取安装包即可开始。",
  heroStat1: "每文件连接数",
  heroStat2: "所需账号",
  heroStat3: "电脑上的文件夹",
  heroReleaseLabel: "应用内",
  heroReleaseState: "预览",
  heroPlateTitle: "一个队列。",
  heroSource: "在 GitHub 查看源码",
  heroLicenseNote: "MIT · 免费使用",
  repoAria: "在 GitHub 上打开 Zylra",
  repoStarsLabel: "GitHub 星标",

  folioHow: "01 · 工作原理",
  benefitsTitle: "它能做什么，实话实说。",
  benefitsLead: "第一次下载大文件时，你会注意到这四点。",
  benefit1Title: "大文件不再龟速。",
  benefit1Body:
    "直链文件最多通过十六个连接同时下载，服务器再慢，也不用等上一个下午。",
  benefit2Title: "所有下载共用一个队列。",
  benefit2Body:
    "粘贴链接、导入列表，或把链接拖进窗口。它们会按你添加的顺序进入同一个队列。",
  benefit3Title: "真正能断点续传。",
  benefit3Body:
    "文件的每个分块都会在磁盘上记录位置。传输中途关掉应用，下次会从最后写入的字节继续，而不是从零开始。",
  benefit4Title: "你的磁盘就是云端。",
  benefit4Body:
    "列表、历史和设置都放在你电脑上的一个文件夹里。无需账号，没有同步，也不做追踪。",

  folioApp: "02 · 应用界面",
  surfacesTitle: "三个界面，无需学习。",
  surfacesLead: "第一次下载就是教程。",
  surface1Title: "图 1 — 下载队列",
  surface1Body:
    "所有下载按顺序排在一个列表里。每一行显示文件名、保存位置、进度和速度。已完成的下载会留在原地，可打开、在文件夹中显示或播放。",
  surface2Title: "图 2 — 浏览器按钮",
  surface2Body:
    "在含有文件或视频的页面上，点击 Zylra 按钮。弹窗会显示该页面提供的内容，等你选择。它绝不会自行开始下载。",
  surface3Title: "图 3 — 下载历史",
  surface3Body:
    "每个完成的下载都会留在本地列表中。可按标题、链接或文件夹搜索，然后打开文件、在文件夹中显示、复制链接，或用内置播放器播放视频。随时可以清空历史；任何数据都不会离开这台电脑。",
  surfaceLiveLink: "在浏览器中打开真实界面",

  folioExtension: "03 · 浏览器扩展",
  extTitle: "一个按钮，而不是第二个下载器。",
  extLead:
    "扩展负责找到链接，并交给你电脑上的 Zylra。它本身从不下载任何东西。",
  matrixBrowser: "浏览器",
  matrixBuild: "版本",
  matrixDownload: "下载",
  matrixChromium: "Chromium",
  matrixChromiumBrowsers: "Chrome、Edge、Brave、Opera、Vivaldi",
  matrixFirefox: "Firefox",
  matrixFirefoxBuild: "Firefox",
  matrixSafari: "Safari",
  matrixSafariNote: "不支持。桌面应用仍可在 macOS 上运行。",
  matrixNone: "—",
  extChromeZip: "Chromium 压缩包",
  extFirefoxZip: "Firefox 压缩包",
  extMatrixNote:
    "Opera 始终使用该压缩包。Firefox 的临时附加组件只保留到浏览器关闭。",
  extStep1Title: "先安装桌面应用。",
  extStep1Body:
    "没装 Zylra，扩展就没有可以通信的对象。先取上面对应系统的安装包，装好再回来。",
  extStep2Title: "下载对应浏览器的压缩包。",
  extStep2Body:
    "Chromium 压缩包适用于 Chrome、Edge、Brave、Opera 和 Vivaldi。Firefox 使用自己的文件。两者都托管在这里——没有应用商店，也不用排队审核。",
  extStep3Title: "在 Chromium 浏览器中加载。",
  extStep3Body:
    "解压压缩包。打开浏览器的扩展程序页面，开启开发者模式，选择“加载已解压的扩展程序”，然后选中该文件夹。",
  extStep4Title: "在 Firefox 中加载。",
  extStep4Body:
    "解压压缩包。打开调试页面，选择“临时载入附加组件”，然后选中文件夹里的 manifest.json。Firefox 只保留到浏览器关闭，重启后需要重新加载。",
  extManagedTitle: "多台电脑。",
  extManagedLead:
    "一个小脚本就能安装应用、注册扩展并自动授权，无需任何人手动加载。",
  extManagedNote:
    "在 Linux 和 macOS 上会询问一次密码。Windows 上无需管理员权限。",
  commandLabel: "安装脚本",
  extCopy: "复制",
  extCopied: "已复制",

  folioDownload: "04 · 下载",
  dlTitleA: "下载",
  dlTitleB: "Zylra",
  dlLead:
    "三个系统的安装包来自同一份源码。如果页面判断错了，请在下方另选安装包。",
  dlAll: "所有版本",
  dlNote: "所有安装包都由同一份公开源码构建，任何版本都可免费使用。",
  platformLinux: "Linux",
  platformWindows: "Windows",
  platformMac: "macOS",
  platformAppImage: "Linux AppImage",
  platformDeb: "Linux deb",
  platformUnknown: "你的系统",

  folioCompare: "05 · 对比",
  compareTitle: "浏览器自带的，还是为任务打造的。",
  compareLead: "浏览器保存的是一个链接。Zylra 围绕点击之后的文件而设计。",
  compareFeature: "功能",
  compareBrowser: "浏览器下载器",
  compareZylra: "Zylra",
  folioFaq: "06 · 常见问题",
  faqTitle: "常见问题，直截了当。",
  faqLead: "如果没有找到你的问题，可以到 GitHub 提交 issue。",
  faq1Q: "Zylra 收费吗？",
  faq1A: "完全免费。它基于 MIT 许可证开源，无需账号，没有试用期，也没有付费版本。",
  faq2Q: "我的链接和下载内容会去哪里？",
  faq2A:
    "它们留在你的电脑上。下载直接从网站写到你的磁盘，队列、历史和设置都在本地的一个文件夹里。没有同步，也不做数据统计。",
  faq3Q: "下载过程中可以关闭应用吗？",
  faq3A:
    "可以。文件的每一部分都会在磁盘上保留位置，下次启动时会从那里继续。",
  faq4Q: "我能下载什么？",
  faq4A:
    "任何你有链接的文件，无论多大。在视频页面上，你可以选择想要的质量，并在支持时保存音频、播放列表或字幕。",
  faq5Q: "支持哪些系统？",
  faq5A:
    "Linux 提供 .deb 和 AppImage，Windows 提供安装程序，macOS 提供 DMG。三者都由同一份源码构建。",
  faq6Q: "需要浏览器扩展吗？",
  faq6A:
    "不需要。把链接粘贴进应用就能下载。扩展只是省去复制粘贴，并让你从页面提供的内容中选择。",
  faq7Q: "如何不通过应用商店安装扩展？",
  faq7A:
    "下载对应浏览器的压缩包，解压，然后从浏览器的扩展程序页面加载该文件夹。Chromium 浏览器使用 Chromium 版本，Firefox 使用自己的版本。",
  faq8Q: "支持 Safari 吗？",
  faq8A:
    "不支持。扩展只针对 Chromium 和 Firefox 构建。桌面应用仍可在 macOS 上运行，你可以把链接粘贴进去。",

  footerTagline: "在你的电脑上运行的下载管理器。提供六种语言版本。",
  footerProduct: "产品",
  footerResources: "资源",
  footerInstall: "安装",
  footerDocs: "文档",
  footerReleases: "版本发布",
  footerLicenseLink: "许可证",
  footerIssues: "问题反馈",
  footerOpenSource: "免费且开源",
  footerRights: "为 Linux、Windows 和 macOS 打造。",
};

export const zhCNTicker: string[] = [
  "所有网站，一个队列",
  "大文件最多分 16 段同时下载",
  "从断点继续下载",
  "无需账号，没有云端",
  "适用于 Linux、Windows 和 macOS",
  "Chrome 和 Firefox 浏览器扩展",
  "免费且开源",
];

export const zhCNCompare: Array<[string, string, string]> = [
  ["重启后续传", "有时", "从最后一个字节"],
  ["每文件连接数", "一个", "最多十六个"],
  ["所有下载统一排队", "否", "是"],
  ["抓取页面视频", "仅链接", "自动找到媒体"],
  ["粘贴链接列表", "否", "是"],
  ["源代码", "闭源", "MIT"],
];

export const zhCNMeta: LocaleMeta = {
  title: "Zylra — 快速、私密的 Windows、Linux 与 macOS 下载管理器",
  description:
    "免费开源的 Windows、Linux 和 macOS 下载管理器。每文件最多 16 个连接，重启后续传，支持 yt-dlp 视频下载，以及 Chrome 和 Firefox 扩展。无需账号，无遥测。",
  ogAlt: "Zylra — 快速、私密的 Windows、Linux 与 macOS 下载管理器",
  ogLocale: "zh_CN",
  keywords:
    "Zylra, 下载管理器, 下载工具, 下载加速, yt-dlp 图形界面, 视频下载, Chrome 扩展, Firefox 扩展, Windows 下载器, Linux 下载器, macOS 下载器, 开源",
};
