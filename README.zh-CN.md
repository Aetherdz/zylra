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
  <strong>每一处下载，皆经打磨。</strong><br />
  本地优先的下载工作台：直链文件经由最多 32 条 Rust 连接，
  媒体页面交给原生 <code>yt-dlp</code>，一个属于你自己磁盘的 SQLite 队列。
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.ru.md">Русский</a>
</p>

<p align="center">
  <a href="https://github.com/Aetherdz/zylra/releases/latest"><b>下载</b></a> ·
  <a href="https://zylra.aether-dz.cv/"><b>网站</b></a> ·
  <a href="https://zylra.aether-dz.cv/#app"><b>在线演示</b></a> ·
  <a href="#compare">对比</a> ·
  <a href="#cli">CLI</a> ·
  <a href="#build-from-source">从源码构建</a>
</p>

<p align="center">
  <sub><b>32</b> 条并行连接 · <b>2</b> 个引擎，同一队列 · <b>6</b> 种界面语言 · <b>0</b> 个账号或遥测 · <b>MIT</b></sub>
</p>

<img src="docs/readme/demo.gif" alt="浏览器中的下载交给 Zylra，由它以最多 32 条自动连接开始下载" width="100%" />

<p align="center">
  <sub>浏览器交来的下载进入 Zylra 的队列；分段引擎在下载过程中把连接数自动拉到 32 条。</sub>
</p>

**简要说明。** Zylra 把直链文件和媒体页面放进同一个本地队列。直链文件经由分段 Rust
引擎处理，分块可续传；媒体页面交给原生 `yt-dlp`。Tauri 2 + React 19 基于系统 webview，
配有 SQLite 历史、内置播放器、归档工具、六种界面语言，MIT 许可。没有账号，也没有遥测。
独立的 `zylra-cli`（`zy`）可在终端驱动同一队列。

<details>
<summary><b>目录</b></summary>

- [1.0.1 有哪些新内容](#whats-new)
- [它能做什么](#features)
- [应用内一览](#screenshots)
- [安装](#install)
- [命令行客户端](#cli)
- [浏览器扩展](#browser-extension)
- [各部分如何协同](#architecture)
- [性能实测](#benchmarks)
- [Zylra 对比](#compare)
- [安全模型](#security)
- [从源码构建](#build-from-source)
- [常见问题](#faq)
- [路线图](#roadmap)
- [参与贡献](#contributing)
- [许可证](#license)

</details>

<a id="whats-new"></a>
## 1.0.1 有哪些新内容

**1.0.1 是 1.0 系列的首个补丁版本**：

- **只保留一个语言按钮。** 侧栏原本有两个控件打开同一个语言菜单（地球图标和语言胶囊）；
  地球按钮已移除，只保留带标签的胶囊。
- **32 连接基准测试。** 媒体分片扫描现在在同一限速文件上测量 4、8、16、32 个并行分片：
  32 个分片 1.54 秒、4.48 MiB/s，是 4 个分片速度的 4.08 倍。真实引擎也在 1 GiB 文件上
  重新测量：32 连接 57.94 MB/s，是 4 连接的 6.9 倍，输出哈希一致。图表、证据 JSON 与
  网站数字均已更新。
- **仓库清理。** 移除贡献者 PR 中添加的无关文件 `PONYTAIL-DEBT.md`。

**1.0.0 是首个稳定版本**，把 0.9 系列整合为 Linux、Windows 与 macOS 上的一套受支持构建：

- **自动连接最高 32 条。** 直链文件从 4 条逐步升至 32 条并行 HTTP Range
  连接，并按主机回落；手动 1–32 条仍然可用。
- **同一队列上的终端。** `zylra-cli`（`zy`）新增 URL 模式、`--json` 输出，以及
  一条命令完成浏览器配置的 `zy ext`。
- **一行安装脚本。** 应用使用 `install.sh` 与 `install.ps1`；CLI 有对应的脚本；
  [GitHub Releases](https://github.com/Aetherdz/zylra/releases/latest) 上提供 `.deb`、`.AppImage`、
  NSIS `.exe` 与 macOS Apple 芯片 `.dmg` 资产。
- **自适应播放。** 内置 HTML5 播放器从磁盘流式播放最高 1080p 的 H.264，并
  一次性准备好更高分辨率。
- **发布与社区基础工作。** 已备好 winget、Homebrew 与 AUR 清单
  （尚未发布；[`docs/packages.md`](docs/packages.md)）、[`ROADMAP.md`](ROADMAP.md)、
  [`CONTRIBUTING.md`](CONTRIBUTING.md)、issue 模板以及上面的演示。完整细节见
  [`CHANGELOG.md`](CHANGELOG.md)。

<a id="features"></a>
## 它能做什么

<table>
  <tr>
    <td width="50%" valign="top">
      <b>分段下载</b><br />
      自动 1–32 条 HTTP Range 连接：自动升至 32 条并按主机回落。有界探测、<code>If-Range</code> 续传与按主机区分的重试。
    </td>
    <td width="50%" valign="top">
      <b>媒体页面</b><br />
      原生 <code>yt-dlp</code>，含 4K–360p 预设、音频格式、播放列表、字幕、SponsorBlock、裁剪、代理与限速。Zylra 会连同 <code>ffmpeg</code> 和 <code>deno</code> 一起安装，并保持更新。
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <b>队列与归档</b><br />
      持久 SQLite 队列、可搜索历史、剪贴板监听（默认关闭）、校验和、流式 ZIP/7z/tar.gz 归档、计划任务与限速。
    </td>
    <td width="50%" valign="top">
      <b>播放器</b><br />
      内置 HTML5 播放器用于已下载的音频与视频，支持字幕、速度、音量、自适应 1080p 播放，并可回退到系统默认播放器打开。
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <b>浏览器与终端</b><br />
      面向 Chrome、Edge、Brave、Opera 和 Vivaldi 的 MV3 扩展（Firefox 作为临时附加组件），以及在同一队列上的 <code>zylra-cli</code>（<code>zy</code>）。
    </td>
    <td width="50%" valign="top">
      <b>本地优先的设计</b><br />
      单个本地 SQLite 文件、六种界面语言（含阿拉伯语 RTL）、深色与浅色主题、键盘快捷键。无账号、无遥测。
    </td>
  </tr>
</table>

<a id="screenshots"></a>
## 应用内一览

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/screenshots/zylra-downloads-dark.png"><img src="docs/screenshots/zylra-downloads-dark.png" alt="Zylra 下载视图：上方是添加下载的输入区，下方是含两个进行中下载与一个排队文件的队列，右侧是存储与进度侧栏" width="100%" /></a>
      <sub><b>下载</b> — 一个输入区，一个队列；存储、速度与进度都在侧栏。</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/screenshots/zylra-history.png"><img src="docs/screenshots/zylra-history.png" alt="Zylra 历史视图：已完成下载的可搜索列表，带打开、在文件夹中显示、复制链接、文件与删除操作" width="100%" /></a>
      <sub><b>历史</b> — 每个已完成的文件都可搜索，带打开、定位与复制链接操作。</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/screenshots/zylra-settings.png"><img src="docs/screenshots/zylra-settings.png" alt="Zylra 设置视图：外观、语言、下载文件夹与行为选项，提供简单和高级两种模式" width="100%" /></a>
      <sub><b>设置</b> — 主题、六种语言、文件夹与后台行为，分简单和高级模式。</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/screenshots/zylra-downloads-rtl.png"><img src="docs/screenshots/zylra-downloads-rtl.png" alt="阿拉伯语下的 Zylra 下载视图，整体从右到左镜像，队列、存储侧栏与操作保持一致" width="100%" /></a>
      <sub><b>阿拉伯语，从右到左</b> — 同一队列的镜像布局，六种界面语言之一。</sub>
    </td>
  </tr>
</table>

<a id="install"></a>
## 安装

一行命令为当前用户安装最新的桌面应用，并添加启动器
（Linux x86_64 AppImage、macOS Apple 芯片 DMG、Windows x64）：

```bash
# Linux / macOS
curl -fsSL https://zylra.aether-dz.cv/install.sh | bash
# Windows (PowerShell 5+)
irm https://zylra.aether-dz.cv/install.ps1 | iex
```

脚本会为当前用户安装最新版本并添加启动器；选项见
[`docs/install.md`](docs/install.md)。安装包也发布在
**[GitHub Releases](https://github.com/Aetherdz/zylra/releases/latest)**，并附带 `SHA256SUMS`
与已签名的更新器元数据（`latest.json`）：

| 平台 | 安装包 | 安装方式 |
| --- | --- | --- |
| Debian / Ubuntu | `.deb` | `sudo dpkg -i Zylra_<version>_amd64.deb` |
| 任意 Linux | `.AppImage` | `chmod +x Zylra_<version>_<arch>.AppImage && ./Zylra_<version>_<arch>.AppImage` |
| Windows | NSIS `.exe` | 运行 `Zylra_<version>_x64-setup.exe` |
| macOS（Apple 芯片） | `.dmg` | 打开磁盘映像，将 Zylra 拖入“应用程序” |

macOS Intel 与 Linux ARM 桌面构建不属于 1.0.1 版本；CLI 则同样提供 Linux aarch64 与
macOS Intel 版本。winget、Homebrew 与 AUR 清单已备在 `packaging/` 下，但尚未发布——
详见 [`docs/packages.md`](docs/packages.md)。

<a id="cli"></a>
## 命令行客户端

`zylra-cli`（短名 `zy`）从终端控制同一队列。它可以单独安装，无需先安装桌面应用：

```bash
# Linux / macOS standalone CLI installer (~/.zylra/bin)
curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash
# Windows (PowerShell 5+)
irm https://zylra.aether-dz.cv/cli/install.ps1 | iex
```

`.deb` 和 Windows 安装程序也包含 `zy`；macOS 和 AppImage 请使用上面的脚本。脚本绝不会
覆盖已有的其他 `zy`，并支持 `--uninstall` / `-Uninstall`。URL 模式会在桌面应用未运行时
以隐藏方式启动它：

```bash
zy https://example.com/file.zip      # add and follow progress
zy -b https://example.com/file.zip   # add without following
zy -f links.txt                      # one URL per line (# comments skipped)
zy --json https://example.com/file.zip
zy ext [--browser Brave]             # set up the browser extension
```

经典命令（`add`、`list`、`status`、`pause`、`resume`、`retry`、`remove`、`version`）
保持原有输出、JSON 与退出码，并且仍需要应用处于运行状态（`--launch` 可启动应用）。
安装脚本选项、退出码与 JSON 约定见 [`docs/cli.md`](docs/cli.md)。

<a id="browser-extension"></a>
## 浏览器扩展

运行 `zy ext [--browser NAME]`（或在应用中选择 **Extension** → **Add to browser**）。无需
端口、令牌、配对码或管理员权限：应用会为一个 Chromium 浏览器注册 native messaging
宿主，暂存随附的扩展（1.0.6，宿主 1.0.5），并打开该浏览器的扩展程序页面，供一次性
**Load unpacked** 使用（启用 **Developer mode**，点击 **Load unpacked**，粘贴复制到剪贴板
的路径）。应用中的可选 **Force-install policy (advanced)** 则改为写入系统策略。扩展自身
从不下载任何内容，也不发起 HTTP 请求。

手动安装、Firefox、受管机群与卸载：
[`extension/README.md`](extension/README.md)、[`policy/README.md`](policy/README.md)、
[`docs/extension/uninstall.md`](docs/extension/uninstall.md)。

<a id="architecture"></a>
## 各部分如何协同

<img src="docs/readme/zylra-architecture.svg" alt="Zylra 架构：浏览器扩展经 native messaging 与按用户隔离的套接字，通过 zylra-host 连接到应用；zylra-cli 使用经身份验证的回环桥；应用校验每个链接，把直链文件交给分段 Rust 引擎、媒体页面交给原生 yt-dlp，全部记录在同一个 SQLite 队列中" width="100%" />

| 组件 | 职责 |
| --- | --- |
| 浏览器扩展（MV3） | 发送你选中的页面或链接。它从不下载，也从不发起 HTTP 请求。 |
| `zylra-host` | 浏览器与应用之间的 native messaging 桥；通过按用户隔离的套接字或命名管道传输带帧的 JSON，在需要时启动应用，从不解析 URL。 |
| `zylra-cli`（`zy`） | 基于应用经身份验证的回环桥（`127.0.0.1`，Bearer 令牌）的终端客户端；队列与引擎仍只由应用独占。 |
| 命令层 | 校验 HTTP(S) 输入，并把扩展的意图映射为预设。 |
| 分段 Rust 引擎 | 探测、切分，并通过 1–32 条 Range 连接获取直链文件，支持 `If-Range` 续传与按主机区分的重试。 |
| 原生 `yt-dlp` 管线 | 解析媒体页面、格式、播放列表与字幕；`ffmpeg` 负责合并与重封装，`deno` 运行 yt-dlp 的 JavaScript 挑战。 |
| SQLite + React 19 界面 | 一个本地数据库保存队列、历史与设置；系统 webview 界面展示队列、历史和播放器。 |

<a id="benchmarks"></a>
## 性能实测

以下每项数据都是同一台 Linux 虚拟机上的公开实测结果，并链接到来源 JSON 与方法说明：
内存在 **0.7.0** 发布构建上测量，媒体分片在 **1.0.1** 上重新测量。

### 媒体分片

<img src="docs/readme/ytdlp-fragments.svg" alt="限速链路上的 yt-dlp 并发分片：4 个分片 6.29 秒、1.10 MiB/s，8 个分片 3.50 秒、1.98 MiB/s，16 个分片 2.06 秒、3.36 MiB/s，32 个分片 1.54 秒、4.48 MiB/s" width="860" />

`yt-dlp --concurrent-fragments` 在限速的 40 秒 HLS 样本上：4 个分片 1.10 MiB/s，8 个分片
1.98，16 个分片 3.36，32 个分片 4.48（比 4 个分片快 4.08 倍）。在 1.0.1 上使用 yt-dlp
2026.12.12 测量，每个取值三次重复，12/12 次运行通过。限制说明见
[`docs/perf/stage3-memory.md`](docs/perf/stage3-memory.md) §2。

<a id="memory"></a>
### 内存占用

<img src="docs/readme/memory-comparison.svg" alt="内存中位数（PSS，MiB）：Zylra 0.7.0 对比 Prism 1.4.3 —— 空闲 213.9 对 273.2，隐藏到托盘 47.7 对 154.6，三个活跃下载 231.9 对 305.8" width="860" />

同一台 Linux 虚拟机（Xvfb、软件渲染、WebKitGTK 2.52.6）上的 PSS 中位数：空闲 213.9 MiB
对 Prism 1.4.3 的 273.2（−21.7%），隐藏到托盘 47.7 对 154.6（−69.2%），三个活跃下载
231.9 对 305.8（−24.2%）。来源与注意事项：
[`docs/perf/release-0.7.0-memory.json`](docs/perf/release-0.7.0-memory.json)、
[`docs/perf/stage4-unwind.md`](docs/perf/stage4-unwind.md)、
[`docs/perf/memory-baseline.md`](docs/perf/memory-baseline.md)。

### 直连引擎连接

`bench/engine-bench` 无需 Tauri 即可编译真实的 `idm_engine.rs`。通过 `bench/server.py`
下载 1 GiB 文件，每连接 2 MiB/s 并附加 80 ms 延迟：4 连接 8.38 MB/s，8 连接 16.69，
16 连接 32.73，32 连接 57.94（是 4 连接的 6.9 倍，达到 67.11 MB/s 总上限的 86%）；
四次运行的输出均与源文件 SHA-256 一致。方法与数据：
[`docs/perf/engine-connections-1.0.1.json`](docs/perf/engine-connections-1.0.1.json)。

<a id="compare"></a>
## Zylra 对比

| | **Zylra** | **普通浏览器下载器** | **原生 `yt-dlp` 命令行** |
| --- | --- | --- | --- |
| 界面 | 桌面应用：队列、历史、播放器 | 浏览器面板或侧栏 | 终端 |
| 直链文件 | 分段引擎，自动 1–32 条 Range 连接 | 通常单连接 | 并非通用下载器 |
| 媒体页面 | `yt-dlp`：预设、播放列表、字幕 | 保存链接或单一流 | 丰富的格式控制 |
| 重启之后 | SQLite 队列，分块可续传 | 局限于浏览器会话 | 依赖手动脚本 |
| 浏览器交接 | 通过本地桥的 MV3 扩展 | 内置于浏览器 | 复制 URL |
| 隐私 | 无账号、遥测或云端同步 | 取决于浏览器 | 本地运行，取决于参数与站点 |
| 许可证 | MIT | 因厂商而异 | Unlicense |

<a id="security"></a>
## 安全模型

- 仅接受 HTTP(S) URL；所有用户输入均在 Rust 中校验。`yt-dlp`、`ffmpeg` 和 `deno` 以参数
  数组启动，不使用 shell 字符串。
- 扩展不发起 HTTP 请求，通过按用户隔离的套接字或命名管道，使用 `0600` 令牌连接到应用。
  归档密码绝不保存。
- Tauri 能力仅授予界面使用的窗口、对话框、opener、通知、进程和更新器插件——没有 shell
  插件，webview 也无法直接访问文件系统。日志会隐去 Cookie、令牌与签名 URL。

请通过 [`SECURITY.md`](SECURITY.md) 私下报告漏洞。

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
[`docs/release-signing.md`](docs/release-signing.md)。完整的检查套件见
[`CONTRIBUTING.md`](CONTRIBUTING.md)。

<a id="faq"></a>
## 常见问题

<details>
<summary><b>它真的免费吗？需要安装扩展吗？</b></summary>

是的：MIT 许可，没有广告、试用期、账号或遥测。扩展是可选的——把链接粘贴到 Zylra 就能用。
请仅下载你有权下载的内容。
</details>

<details>
<summary><b>下载中途关闭应用，真的能续传吗？</b></summary>

能。文件的每个分块都在磁盘上保留自己的位置，队列也存放在本地 SQLite 文件中；再次打开
应用会从最后写入的字节继续，并用 `If-Range` 校验。
</details>

<details>
<summary><b>Windows 或 macOS 提示安装程序不安全。</b></summary>

仅当仓库中配置了代码签名密钥时，安装程序才会签名
（[`docs/release-signing.md`](docs/release-signing.md)）；否则为未签名并附带 `SHA256SUMS`。
未签名的 macOS 版本首次启动时，请使用 *系统设置 → 隐私与安全性 → 仍要打开*。
</details>

<details>
<summary><b>可以从哪些网站下载视频？</b></summary>

所有受 [yt-dlp](https://github.com/yt-dlp/yt-dlp) 支持的网站；Zylra 会连同 `ffmpeg` 一起
安装并保持更新。
</details>

<details>
<summary><b>有 winget、Homebrew 或 AUR 包吗？</b></summary>

目前还没有。清单已备在 `packaging/` 下但尚未发布；在此之前请使用一行安装脚本或发布
资产。状态见 [`docs/packages.md`](docs/packages.md)。
</details>

<details>
<summary><b>Zylra 会上传任何东西吗？</b></summary>

下载只从源服务器流向你的磁盘。没有账号、遥测或云端同步；检查更新会访问 GitHub Releases，
可在设置中关闭。
</details>

<a id="roadmap"></a>
## 路线图

Zylra 1.0.1 是当前的稳定桌面版本。近期工作记录在 [`ROADMAP.md`](ROADMAP.md)：已备好的包管理渠道、
签名安装程序、播放列表与批量下载体验、播放器改进、无障碍与翻译。带
[`good first issue`](https://github.com/Aetherdz/zylra/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22)
标签的 issue 范围经过控制，第一个 pull request 一次坐下就能完成；[`CONTRIBUTING.md`](CONTRIBUTING.md)
列出了构建与验证命令。

<a id="contributing"></a>
## 参与贡献

欢迎提交错误报告、想法和 pull request；用户可见的字符串需覆盖全部六种界面语言。CI 在每次
push 和 pull request 时运行 Rust fmt、clippy 与测试，前端类型检查/构建/测试，对比度、i18n
回退和扩展发布检查。详见 [`CONTRIBUTING.md`](CONTRIBUTING.md) 与[路线图](ROADMAP.md)。

<a id="license"></a>
## 许可证

[MIT](LICENSE)。直接依赖的许可证列于
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md)；净室决策记录在
[`docs/LICENSING.md`](docs/LICENSING.md)。Zylra 是一个独立项目，与 Internet Download
Manager 或任何其他下载管理器无关，也并非源自它们；所有名称均为其各自所有者的商标。

<div align="center">
  <br />
  <a href="https://zylra.aether-dz.cv/"><img src="docs/readme/zylra-mark.svg" alt="Zylra" width="44" /></a>
  <br /><br />
  <sub><a href="https://zylra.aether-dz.cv/">zylra.aether-dz.cv</a> · MIT · 使用 Tauri 2、Rust 与 React 19 构建</sub>
</div>
