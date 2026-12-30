import type { Copy } from "./en";
import type { HelpCopy, LocaleMeta } from "./types";

export const zhCN: Copy = {
  navLabel: "页面导航",
  skipToContent: "跳到主要内容",
  navHow: "工作原理",
  navApp: "应用界面",
  navExtension: "浏览器扩展",
  navQuestions: "常见问题",
  navDownload: "下载",
  navCli: "CLI",
  navBench: "实测",
  menuOpen: "打开菜单",
  menuClose: "关闭菜单",

  themeLabel: "主题",
  light: "浅色",
  dark: "深色",
  system: "跟随系统",
  langLabel: "语言",
  tickerLabel: "亮点",

  heroEyebrow: "快速 · 安全 · 轻量",
  heroBadge: "开源",
  heroTitle1: "下载更快。",
  heroTitle2: "保存在你自己的磁盘上。",
  heroLead: "Zylra 是你电脑上的下载管理器。它把直链下载放进同一个队列，用最多 32 个连接抓取大文件，并从中断处继续。无需账号，不经过云端。",
  downloadFor: "下载适用于",
  addToBrowser: "添加到浏览器",
  heroSource: "在 GitHub 查看源码",
  heroLicenseNote: "MIT 许可",
  heroAppAlt: "Zylra 桌面应用及其下载队列",
  heroFeature1Title: "极速",
  heroFeature1Body: "多线程引擎",
  heroFeature2Title: "安全",
  heroFeature2Body: "数据始终属于你",
  heroFeature3Title: "可扩展",
  heroFeature3Body: "打造你的工作流",
  repoAria: "在 GitHub 上打开 Zylra",
  repoStarsLabel: "GitHub 星标",

  folioHow: "01 · 工作原理",  benefitsTitle: "大文件下载时会发生什么变化。",
  benefitsLead: "第一次下载大文件时，你会注意到这四点。",
  benefit1Title: "大文件不再龟速。",
  benefit1Body:
    "直链文件最多通过 32 个连接同时下载，服务器再慢，也不用等上一个下午。",
  benefit2Title: "所有下载共用一个队列。",
  benefit2Body:
    "粘贴链接、导入列表，或把链接拖进窗口。它们会按你添加的顺序进入同一个队列。",
  benefit3Title: "真正能断点续传。",
  benefit3Body:
    "文件的每个分块都会在磁盘上记录位置。传输中途关掉应用，下次会从最后写入的字节继续，而不是从零开始。",
  benefit4Title: "一切都在一个本地文件夹里。",
  benefit4Body: "队列、历史和设置都保存在电脑上的同一个文件夹里。无需账号，没有同步，不做追踪。",

  folioApp: "02 · 应用界面",
  surfacesTitle: "同一个队列的三种视图。",
  surfacesTitleAccent: "三种视图。",
  surfacesLead: "下载队列、浏览器按钮和历史记录。",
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
  extTitle: "扩展只负责把链接交出去。",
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
    "只需确认一次：Linux 和 macOS 上输入密码，Windows 上批准管理员权限。在未受管理的 Windows 电脑上，Zylra 还会准备好文件夹，供手动“加载已解压的扩展程序”一次。",
  extWindowsHelp: "Windows 提示“未写入”？查看修复方法",
  extPreviewAlt:
    "浏览器窗口中的 Zylra 扩展弹窗：找到的视频、画质与音轨选择，以及下方的下载队列。",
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
  dlScriptLabel: "脚本安装",
  dlScriptTitle: "一行命令安装。",
  dlScriptNote:
    "脚本会下载适合你系统的最新版本，安装到用户目录并创建启动器。更喜欢安装包？请使用上面的按钮。",
  dlPackagesLabel: "包管理器",
  dlPackagesTitle: "更喜欢包管理器？",
  dlPackagesNote:
    "在 Windows 上使用 winget、在 macOS 上使用 Homebrew、在 Arch Linux 上使用 AUR 来安装和更新 Zylra。所有清单位于仓库的 packaging/ 目录。",
  platformArch: "Arch Linux",
  platformLinux: "Linux",
  platformWindows: "Windows",
  platformMac: "macOS",
  platformAppImage: "Linux AppImage",
  platformDeb: "Linux deb",
  platformUnknown: "你的系统",

  folioCli: "05 · 命令行",
  cliTitle: "同一个队列，也能在终端里操作。",
  cliLead:
    "zylra-cli 是 Zylra 桌面应用的小型命令行客户端。它通过与浏览器扩展相同的本地桥接与运行中的应用通信——无需账号，也不是另一个下载器。",
  cliInstallLabel: "安装 zylra-cli",
  cliPlatformUnix: "Linux / macOS",
  cliCopy: "复制",
  cliCopied: "已复制",
  cliNote:
    "与桌面应用分开安装到 ~/.zylra/bin 并加入 PATH。桌面应用必须在运行，或传入 --launch 让 CLI 启动它。",
  cliExamplesTitle: "试一试",
  cliEx1Hint: "把链接加入队列",
  cliEx2Hint: "查看下载队列",
  cliEx3Hint: "机器可读的 JSON 输出",
  cliEx4Hint: "应用未运行则先启动，再添加链接",
  cliEx5Hint: "按 id 查看单个下载",
  cliDocsLink: "CLI 文档",
  cliPreviewAlt:
    "终端中的 zylra-cli 交互界面：Zylra 标志、0.9.3 版本、扩展已连接，以及三项带进度条的下载。",

  folioPerf: "06 · 实测",
  perfTitle: "先实测，再写下来。",
  perfLead:
    "在 0.7.0 发行版上真实运行。每个数字都链接到证据文件，包括局限说明。",
  perfMemoryTitle: "内存：Zylra 0.7.0 对比 Prism 1.4.3",
  perfMemoryLead:
    "比例集大小（PSS）中位数，单位 MiB——越低越好。同一台 Linux 虚拟机，软件渲染。",
  perfIdle: "空闲，窗口打开",
  perfHidden: "隐藏到托盘",
  perfDownloads: "三个下载进行中",
  perfMemoryNote:
    "Zylra 0.7.0：单次运行，20 个 PSS 采样。Prism 1.4.3：来自第 0 阶段基线的三次运行中位数。Zylra 空闲内存的 61% 来自 WebKitGTK 的渲染与网络进程。",
  perfSweepTitle: "媒体分片：4 → 8 → 16 个连接",
  perfSweepLead:
    "40 秒 HLS 测试文件，40 个分段，每个连接限速 300 KB/s。三次运行的中位数；柱子越高吞吐越高。",
  perfConn: "连接",
  perfSweepNote:
    "16 个连接用 2.06 秒完成同一文件，4 个连接需 6.30 秒（快 3.1 倍）。回环测试文件：唯一的限制是每连接 300 KB/s。",
  perfDeltaTitle: "0.6.3 → 0.7.0 内存，全部六个场景",
  perfHistory: "10,000 条历史记录",
  perfYtdlp: "yt-dlp 任务",
  perf7z: "7z 压缩包，256 MiB",
  perfEvidence: "证据",
  perfCaveat:
    "同一台 Linux 虚拟机（Ubuntu 24.04，2 vCPU，7.8 GiB，无 swap），Xvfb 1920×1080 + openbox，`WEBKIT_DISABLE_DMABUF_RENDERER=1` 软件渲染，WebKitGTK 2.52.6。Zylra 0.7.0：单次运行，20 个 PSS 采样；Prism：三次运行在这台共享虚拟机上波动约 ±60 MiB。历史记录：10,000 行为 216.69 MiB，空白标签页为 218.44 MiB（−1.75 MiB，在噪声范围内）。Windows 与 macOS 未测量。",

  folioCompare: "07 · 对比",
  compareTitle: "Zylra 与浏览器下载的区别。",
  compareLead: "浏览器保存链接。Zylra 关注点击之后文件本身如何下载。",
  compareFeature: "功能",
  compareBrowser: "浏览器下载器",
  compareZylra: "Zylra",
  folioFaq: "08 · 常见问题",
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
  footerHelp: "Windows 安装帮助",
  footerOpenSource: "免费且开源",
  footerRights: "Zylra 贡献者",
};

export const zhCNTicker: string[] = [
  "所有网站，一个队列",
  "大文件最多分 32 段同时下载",
  "从断点继续下载",
  "无需账号，没有云端",
  "适用于 Linux、Windows 和 macOS",
  "Chrome 和 Firefox 浏览器扩展",
  "免费且开源",
];

export const zhCNCompare: Array<[string, string, string]> = [
  ["重启后续传", "有时", "从最后一个字节"],
  ["每文件连接数", "一个", "最多 32 个"],
  ["所有下载统一排队", "否", "是"],
  ["抓取页面视频", "仅链接", "自动找到媒体"],
  ["粘贴链接列表", "否", "是"],
    ["源代码", "随浏览器提供", "MIT"],
  ];

export const zhCNMeta: LocaleMeta = {
  title: "Zylra — 快速、私密的 Windows、Linux 与 macOS 下载管理器",
  description:
    "免费开源的 Windows、Linux 和 macOS 下载管理器。每文件最多 32 个连接，重启后续传，支持 yt-dlp 视频下载，以及 Chrome 和 Firefox 扩展。无需账号，无遥测。",
  ogAlt: "Zylra — 快速、私密的 Windows、Linux 与 macOS 下载管理器",
  ogLocale: "zh_CN",
  keywords:
    "Zylra, 下载管理器, 下载工具, 下载加速, yt-dlp 图形界面, 视频下载, Chrome 扩展, Firefox 扩展, Windows 下载器, Linux 下载器, macOS 下载器, 开源",
};
export const zhCNHelp: HelpCopy = {
  crumbHome: "首页",
  crumbExtension: "扩展",
  crumbHelp: "Windows 安装帮助",
  eyebrow: "Windows · 扩展安装",
  title: "Windows 提示“未写入”？扩展安装报错的原因与修复",
  lead: "在 Windows 上，Zylra 0.6.0 尝试把扩展添加到 Brave、Chrome 或 Edge 时停在“未写入”。Zylra 0.6.1 会在 Windows 允许的位置写入策略，并在个人电脑上准备好文件夹，供一次性“加载已解压的扩展程序”。",
  updated: "适用于 Zylra 0.6.1 及更高版本 · 扩展 1.0.6",
  shotAlt:
    "Zylra 0.6.0 在 Windows 上的浏览器安装卡片：Brave、未写入、HKCU 下的注册表路径，以及“无法写入注册表项”的提示。",
  shotCaption: "Zylra 0.6.0 在 Windows 上使用 Brave 时收到的报错卡片。",
  shotBadge: "反馈 · 0.6.0",
  whyTitle: "为什么卡片显示“未写入”",
  whyLead:
    "两条不同的 Windows 规则挡在前面。0.6.0 撞上了第一条；第二条至今仍适用于每台未受管理的个人电脑。",
  reason1Title: "Software\\Policies 受系统保护",
  reason1Body:
    "Zylra 0.6.0 在没有提权的情况下尝试把扩展策略写入 HKCU\\Software\\Policies。Windows 只允许管理员和 SYSTEM 写入 Software\\Policies 之下，HKCU 与 HKLM 都一样。写入被拒绝，卡片只显示了笼统的注册表错误，而不是真正原因。",
  reason2Title: "个人电脑忽略自托管的强制安装策略",
  reason2Body:
    "Chrome、Edge 和 Brave 只会在受管理设备上执行商店外扩展的强制安装策略：已加入 Active Directory 或 Azure AD、受 MDM 管理，或已注册 Chrome Enterprise Core。在普通家用电脑上，策略会被读取后跳过，所以扩展不会自行安装。",
  fixTitle: "Zylra 0.6.1 的做法",
  fixLead:
    "写入策略时请求一次管理员批准，并回读每一项写入的值。如果浏览器仍未加载扩展，应用会准备好已发布的 Chromium 版本供手动加载，这一步不需要任何额外权限。",
  step1Title: "更新桌面应用",
  step1Body: "从下载区安装 Zylra 0.6.1 或更新版本。扩展仍是 1.0.6，只有桌面应用有变化。",
  step2Title: "先安装桥接",
  step2Body:
    "在 Zylra 中打开“扩展”，点击“安装桥接”。它会把 zylra-host.exe 复制到用户文件夹，并为检测到的每个浏览器注册本机消息宿主。这一步从不需要管理员权限。",
  step3Title: "添加到浏览器，并批准一次 UAC",
  step3Body:
    "选择浏览器并点击“添加到浏览器”。Windows 会弹出一次管理员批准提示。Zylra 将策略导入 HKLM\\Software\\Policies\\<browser>\\ExtensionSettings，并回读全部三个值以确认写入成功。如果取消提示，卡片现在会说明已取消，而不是给出笼统错误。",
  step4Title: "受管理电脑：重启浏览器",
  step4Body:
    "浏览器下次启动时会按策略安装并固定扩展。磁盘上的浏览器配置证实扩展存在后，卡片会变为“已安装 · v1.0.6”。",
  step5Title: "个人电脑：手动“加载已解压的扩展程序”一次",
  step5Body:
    "如果几秒后扩展仍未出现，Zylra 会把内置的 Chromium 版本解压到 %APPDATA%\\app.zylra.desktop\\extension-unpacked，并打开浏览器的扩展页面。开启开发者模式，点击“加载已解压的扩展程序”（Load unpacked），选择卡片上显示的文件夹；旁边有“复制路径”和“在文件夹中显示”。解压后的副本在重启后仍会保持加载。",
  afterLabel: "更新之后",
  afterNote: "更新后：策略已核验，需要时手动加载文件夹已准备好。",
  cardTitle: "浏览器安装",
  cardBrowser: "Brave",
  cardStatus: "策略已写入，尚未生效",
  cardButton: "打开 Brave",
  cardElevated: "为写入系统策略，已请求一次管理员批准。",
  cardUnpackedTitle: "手动加载随附的扩展程序",
  cardUnpackedHint: "开发者模式 → 加载已解压的扩展程序 → 选择此文件夹：",
  stillTitle: "如果卡片仍显示错误",
  still1: "请批准 UAC 提示。若已取消，卡片现在会写明；再次点击“添加到浏览器”。",
  still2:
    "安全软件或组策略可能拦截 reg.exe 或策略注册表项。请允许提权的注册表导入，或将 HKLM\\Software\\Policies\\...\\ExtensionSettings 加入白名单后重试。",
  still3:
    "在受管理机群中，或以管理员身份打开 PowerShell，运行已发布的脚本即可写入相同策略并打开浏览器：",
  scriptLabel: "Windows 安装脚本（管理员 PowerShell）",
  docsLink: "完整 Windows 安装说明",
  ctaDownload: "下载 Zylra",
  ctaExtension: "返回扩展设置",
};

export const zhCNHelpMeta: LocaleMeta = {
  title: "Zylra Windows：“未写入”扩展错误的原因与修复",
  description:
    "为什么 Zylra 0.6.0 在 Windows 上显示“无法写入注册表项”，以及 Zylra 0.6.1 及更高版本如何写入浏览器策略并准备一次性手动加载。",
  ogAlt: "Zylra — Windows 扩展安装错误与修复",
  ogLocale: "zh_CN",
  keywords:
    "Zylra Windows 扩展, 未写入, 无法写入注册表项, 扩展安装, 加载已解压的扩展程序, Chrome 策略, Edge 策略, Brave 策略, HKLM Software Policies, Zylra 0.6.1",
};
