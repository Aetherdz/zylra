<div align="center">
  <img src="docs/readme/zylra-banner.svg" alt="Zylra —— 每一处下载，皆经打磨" width="100%" />
</div>

<div align="center">
  <a href="https://github.com/Aetherdz/zylra/releases/latest"><img src="https://img.shields.io/github/v/release/Aetherdz/zylra?style=flat-square&label=release&color=F28B72" alt="最新版本" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-10B981?style=flat-square" alt="MIT 许可证" /></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS-0EA5E9?style=flat-square" alt="Linux、Windows 与 macOS" />
  <img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2" />
  <img src="https://img.shields.io/badge/Rust-1.77%2B-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.77+" />
  <img src="https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=06121F" alt="React 19" />
  <a href="https://github.com/Aetherdz/zylra/actions/workflows/ci.yml"><img src="https://github.com/Aetherdz/zylra/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI" /></a>
</div>

<p align="center">
  <strong>面向直链文件与媒体页面的本地优先下载工作台。</strong><br />
  分段式 Rust 引擎 · 原生 <code>yt-dlp</code> · 一个 SQLite 队列。
</p>

<p align="center">
  <a href="README.md">English</a> · <strong>简体中文</strong> · <a href="README.ru.md">Русский</a>
</p>

<p align="center">
  <a href="https://github.com/Aetherdz/zylra/releases/latest"><b>下载</b></a> ·
  <a href="https://zylra.aether-dz.cv/"><b>网站</b></a> ·
  <a href="https://zylra.aether-dz.cv/#app"><b>在线演示</b></a> ·
  <a href="#compare">对比</a> ·
  <a href="#cli">CLI</a> ·
  <a href="#build-from-source">从源码构建</a>
</p>

<img src="docs/readme/demo.gif" alt="浏览器中的下载交给 Zylra，以自动连接（最高 32）开始下载" width="100%" />

**简要说明。** Zylra 把直链文件和媒体页面放进同一个本地队列。直链由可续传的分段 Rust
引擎处理，媒体页面交给原生 `yt-dlp`。Tauri 2 + React 19 基于系统 webview，配有 SQLite
历史、内置播放器、归档工具、六种界面语言，MIT 许可；没有账号，没有遥测。独立的
`zylra-cli`（`zy`）可在终端控制同一队列。

<a id="features"></a>
## 功能

| | |
| --- | --- |
| **分段下载** | 自动 1–32 条 HTTP Range 连接（自动最高 32 并随服务器回落）、有界探测、`If-Range` 续传和按主机区分的重试。 |
| **媒体页面** | 原生 `yt-dlp`：4K–360p 预设、音频格式、播放列表、字幕、SponsorBlock、裁剪、代理和限速。 |
| **队列与归档** | 持久 SQLite 队列、可搜索历史、剪贴板监听（默认关闭）、校验和、流式 ZIP/7z/tar.gz 归档、计划任务与限速。 |
| **播放器** | 内置 HTML5 播放器播放已下载的音视频，支持字幕、速度、音量，并可回退到系统默认播放器打开。 |
| **浏览器与终端** | 面向 Chrome、Edge、Brave、Chromium 和 Vivaldi 的 MV3 扩展（Firefox 作为临时附加组件），以及 `zylra-cli`。 |
| **本地优先** | 单个本地 SQLite 文件、六种界面语言（含阿拉伯语 RTL）、深色与浅色主题、键盘快捷键。 |

## 安装

一行命令安装桌面应用（Linux x86_64 AppImage、macOS Apple silicon DMG、Windows x64）：

```bash
# Linux / macOS
curl -fsSL https://zylra.aether-dz.cv/install.sh | bash
# Windows (PowerShell 5+)
irm https://zylra.aether-dz.cv/install.ps1 | iex
```

脚本会为当前用户安装最新版本并创建启动器；选项见
[`docs/install.md`](docs/install.md)。安装包也发布在
**[GitHub Releases](https://github.com/Aetherdz/zylra/releases/latest)**，并附带
`SHA256SUMS` 与签名的更新器元数据（`latest.json`）：

| 平台 | 安装包 | 安装方式 |
| --- | --- | --- |
| Debian / Ubuntu | `.deb` | `sudo dpkg -i Zylra_<version>_amd64.deb` |
| 任意 Linux | `.AppImage` | `chmod +x Zylra_<version>_<arch>.AppImage && ./Zylra_<version>_<arch>.AppImage` |
| Windows | NSIS `.exe` | 运行 `Zylra_<version>_x64-setup.exe` |
| macOS | `.dmg` | 打开磁盘映像，将 Zylra 拖入“应用程序” |

也可以使用包管理器安装；所有清单保存在 [`packaging/`](packaging/) 中，说明见
[`docs/packages.md`](docs/packages.md)：

| 平台 | 管理器 | 安装 |
| --- | --- | --- |
| Windows | winget | `winget install --id Aetherdz.Zylra -e` |
| macOS | Homebrew | `brew install --cask aetherdz/tap/zylra` |
| Arch Linux | AUR | `yay -S zylra-bin` |

<a id="cli"></a>
## 命令行客户端

`zylra-cli`（短名 `zy`）可从终端控制同一队列。它可以单独安装，无需先安装桌面应用：

```bash
# Linux / macOS：独立 CLI 安装脚本（~/.zylra/bin）
curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash
# Windows (PowerShell 5+)
irm https://zylra.aether-dz.cv/cli/install.ps1 | iex
```

`.deb` 和 Windows 安装程序也包含 `zy`；macOS 和 AppImage 请使用上面的脚本。脚本绝不会
覆盖已有的其他 `zy`，并支持 `--uninstall` / `-Uninstall`。URL 模式会在应用未运行时以
隐藏方式自动启动桌面应用：

```bash
zy https://example.com/file.zip      # 添加并跟踪进度
zy -b https://example.com/file.zip   # 仅添加，不跟踪进度
zy -f links.txt                      # 每行一个 URL（跳过 # 注释）
zy --json https://example.com/file.zip
zy ext [--browser Brave]             # 设置浏览器扩展
```

经典命令（`add`、`list`、`status`、`pause`、`resume`、`retry`、`remove`、`version`）
保持原有输出、JSON 和退出码，并仍要求应用正在运行（`--launch` 可启动应用）。安装脚本
选项、退出码和 JSON 约定见 [`docs/cli.md`](docs/cli.md)。

<a id="browser-extension"></a>
## 浏览器扩展

运行 `zy ext [--browser NAME]`，或在应用中打开 **Extension** → **Add to browser**。无需
端口、令牌、配对码或管理员权限：应用仅为选定的一个 Chromium 浏览器注册 native messaging
宿主，暂存随附的扩展（1.0.6，原生宿主 1.0.5），并打开该浏览器的扩展程序页面供一次性
**Load unpacked** 使用（启用 **Developer mode**，点击 **Load unpacked**，粘贴已复制的
路径）。应用里的 **Force-install policy (advanced)** 为可选项，会改为写入系统策略。
扩展自身从不下载任何内容，也不发起 HTTP 请求。

手动安装、Firefox、受管机群与卸载：
[`extension/README.md`](extension/README.md)、[`policy/README.md`](policy/README.md)、
[`docs/extension/uninstall.md`](docs/extension/uninstall.md)。

## 性能实测

<img src="docs/readme/ytdlp-fragments.svg" alt="限速链路上的 yt-dlp 并发分片：4 个分片 6.30 秒、1.10 MiB/s，8 个分片 3.51 秒、1.97 MiB/s，16 个分片 2.06 秒、3.36 MiB/s" width="860" />

`yt-dlp --concurrent-fragments` 在限速 300 KB/s 每连接的 40 秒本地 HLS 样本上：4 个分片
1.10 MiB/s，8 个分片 1.97 MiB/s，16 个分片 3.36 MiB/s（快 3.06 倍）。详见
[`docs/perf/stage3-memory.md`](docs/perf/stage3-memory.md) §2。

<a id="memory"></a>
<img src="docs/readme/memory-comparison.svg" alt="内存中位数（PSS，MiB）：Zylra 0.7.0 对比 Prism 1.4.3 —— 空闲 213.9 对 273.2，隐藏到托盘 47.7 对 154.6，三个活跃下载 231.9 对 305.8" width="860" />

同一台 Linux 虚拟机（Xvfb、软件渲染、WebKitGTK 2.52.6）上的 PSS 中位数：空闲 213.9 MiB
对 Prism 1.4.3 的 273.2（−21.7%），隐藏到托盘 47.7 对 154.6（−69.2%），三个活跃下载
231.9 对 305.8（−24.2%）。来源与注意事项：
[`docs/perf/release-0.7.0-memory.json`](docs/perf/release-0.7.0-memory.json)、
[`docs/perf/stage4-unwind.md`](docs/perf/stage4-unwind.md)、
[`docs/perf/memory-baseline.md`](docs/perf/memory-baseline.md)。

<a id="compare"></a>
## Zylra 对比

| | **Zylra** | **典型浏览器内置下载器** | **原生 `yt-dlp` 命令行** |
| --- | --- | --- | --- |
| 界面 | 桌面应用：队列、历史、播放器 | 浏览器面板 | 终端 |
| 直链文件 | 分段引擎，自动 1–32 条 Range 连接 | 通常单连接 | 并非通用下载器 |
| 媒体页面 | `yt-dlp`：预设、播放列表、字幕 | 保存链接或单一流 | 丰富的格式控制 |
| 重启之后 | SQLite 队列，分块可续传 | 局限于浏览器会话 | 依赖手动脚本 |
| 浏览器交接 | 通过本地桥的 MV3 扩展 | 内置于浏览器 | 复制 URL |
| 隐私 | 无账号、遥测或云端往返 | 取决于浏览器 | 本地运行，取决于参数和站点 |
| 许可证 | MIT | 因厂商而异 | Unlicense |

<a id="build-from-source"></a>
## 从源码构建

```bash
git clone https://github.com/Aetherdz/zylra.git
cd zylra
npm install
npm run build                # type-check + production frontend
npm run tauri build          # bundle for the host OS
node scripts/build-cli.mjs   # optional: standalone zylra-cli binary
```

需要 Rust stable（MSRV 1.77）、Node.js 20.19+ 或 22.12+ 以及 Tauri 2 系统库。在
Ubuntu 22.04+ 上：

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libsoup-3.0-dev build-essential patchelf
```

`npm run tauri dev` 以热重载方式运行。网站和演示通过 `cd website && npm ci && cd ..`，然后
`npm run build:site` 构建。发布构建（`.deb`/`.AppImage`、NSIS `.exe`、`.dmg`）位于
`.github/workflows/release.yml`；更新器与操作系统签名密钥见
[`docs/release-signing.md`](docs/release-signing.md)。

## 安全模型

- 仅接受 HTTP(S) URL；所有用户输入均在 Rust 中校验。`yt-dlp`、`ffmpeg` 和 `deno` 以参数
  数组启动，不使用 shell 字符串。
- 扩展不发起 HTTP 请求，通过按用户隔离的套接字或命名管道与 `0600` 令牌连接应用。归档
  密码绝不保存。
- Tauri 能力仅授予界面使用的窗口、对话框、opener、通知、进程和更新器插件，没有 shell
  或文件系统权限。日志会隐去 Cookie、令牌和签名 URL。

## 常见问题

<details>
<summary><b>它真的免费吗？必须安装扩展吗？</b></summary>

是的：MIT 许可，没有广告、试用期、账号或遥测。扩展是可选的，把链接粘贴到 Zylra 即可
使用。请仅下载你有权下载的内容。
</details>

<details>
<summary><b>Windows 或 macOS 提示安装程序不安全。</b></summary>

仅当仓库中配置了代码签名密钥时安装包才会签名（见
[`docs/release-signing.md`](docs/release-signing.md)）；否则为未签名并附带
`SHA256SUMS`。未签名的 macOS 版本首次启动时请前往
*系统设置 → 隐私与安全性 → 仍要打开*。
</details>

<details>
<summary><b>可以从哪些网站下载视频？</b></summary>

所有受 [yt-dlp](https://github.com/yt-dlp/yt-dlp) 支持的网站，Zylra 会与 `ffmpeg` 一起
安装并持续更新。
</details>

## 路线图

Zylra 1.0.0 是桌面应用的稳定版本。近期计划见 [`ROADMAP.md`](ROADMAP.md)：更多包管理渠道和
签名安装程序、播放列表与批量下载体验、播放器改进、无障碍与翻译。带
[`good first issue`](https://github.com/Aetherdz/zylra/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22)
标签的任务范围较小，适合作为第一个 pull request；构建和验证命令见
[`CONTRIBUTING.md`](CONTRIBUTING.md)。

## 参与贡献

欢迎提交错误报告、想法和 pull request；用户可见的字符串需覆盖全部六种界面语言。CI 在
每次 push 和 pull request 时运行 Rust fmt、clippy 与测试，前端类型检查/构建/测试，对比度、
i18n 回退和扩展发布检查。详见 [`CONTRIBUTING.md`](CONTRIBUTING.md) 与[路线图](ROADMAP.md)。

## 许可证

[MIT](LICENSE)。直接依赖的许可证列于
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md)；净室决策记录在
[`docs/LICENSING.md`](docs/LICENSING.md)。Zylra 是一个独立项目，与 Internet Download
Manager 或任何其他下载管理器无关，也并非源自它们；所有名称均为其各自所有者的商标。

<div align="center">
  <br />
  <a href="https://zylra.aether-dz.cv/"><img src="docs/readme/zylra-lockup.svg" alt="Zylra" width="240" /></a>
  <br /><br />
  <sub><a href="https://zylra.aether-dz.cv/">zylra.aether-dz.cv</a> · MIT · 使用 Tauri 2、Rust 与 React 19 构建</sub>
</div>
