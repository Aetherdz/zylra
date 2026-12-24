<div align="center">
  <img src="docs/readme/zylra-banner.svg" alt="Zylra —— 为下载而设计的桌面工作台" width="100%" />
</div>

<div align="center">
  <a href="https://github.com/Aetherdz/zylra/releases/latest"><img src="https://img.shields.io/github/v/release/Aetherdz/zylra?style=flat-square&label=release&color=3B82F6" alt="最新版本" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-10B981?style=flat-square" alt="MIT 许可证" /></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS-0EA5E9?style=flat-square" alt="Linux、Windows 与 macOS" />
  <img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2" />
  <img src="https://img.shields.io/badge/Rust-1.77%2B-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.77+" />
  <img src="https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=06121F" alt="React 19" />
  <a href="https://github.com/Aetherdz/zylra/actions/workflows/ci.yml"><img src="https://github.com/Aetherdz/zylra/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI" /></a>
</div>

<p align="center">
  <strong>快速、本地优先的桌面下载工作台。</strong><br />
  面向直链文件的多连接 Rust 引擎。面向媒体页面的原生 <code>yt-dlp</code>。统一于一个安静的队列。
</p>

<p align="center">
  <a href="README.md">English</a> · <strong>简体中文</strong> · <a href="README.ru.md">Русский</a>
</p>

<p align="center">
  <a href="https://github.com/Aetherdz/zylra/releases/latest"><b>下载</b></a> ·
  <a href="https://zylra.aether-dz.cv/"><b>网站</b></a> ·
  <a href="https://zylra.aether-dz.cv/#app"><b>在线演示</b></a> ·
  <a href="#install">安装</a> ·
  <a href="#build-from-source">构建</a>
</p>

<p align="center">
  <a href="#why">为什么选择 Zylra</a> · <a href="#whats-new">0.6.3 更新</a> · <a href="#compare">对比</a> ·
  <a href="#screenshots">截图</a> · <a href="#install">安装</a> ·
  <a href="#build-from-source">构建</a> · <a href="#security-model">安全</a>
</p>

<img src="docs/screenshots/zylra-downloads-dark.png" alt="Zylra 下载界面" width="100%" />

---

<a id="why"></a>
## 为什么选择 Zylra

Zylra 会先读懂链接，而不是先向你提问。原生 Rust 引擎把直链文件拆分到多条
HTTP Range 连接上；媒体页面则通过安全的参数数组交给 `yt-dlp`。两条路径都会
把结构化进度送入由 SQLite 支撑的同一个队列，历史记录和设置也保存在该文件中。
中断的下载会从各自的分块 `.part` 文件或 `yt-dlp -c` 断点继续，而不是从零开始；若服务器拒绝过期的续传 Range（HTTP 416），Zylra 会丢弃被拒绝的部分数据并从零重试一次。

没有 Electron 外壳，没有 Python 旁路进程，也没有账号、遥测或云端往返。
应用与扩展界面提供英语、阿拉伯语（RTL）、俄语、简体中文、法语和印地语；本文档提供英语、中文和俄语版本。

<a id="whats-new"></a>
## 0.6.3 更新内容

- **降低 Linux 内存占用。** Zylra 现在默认禁用 WebKitGTK 的 DMA-BUF 渲染器并回退到软件渲染。在 Ubuntu 24.04 与 WebKitGTK 2.52.6 上的本地测试中，Zylra 及其 WebKit 进程的常驻内存合计从约 685 MiB 降至约 451 MiB（约减少三分之一），界面和本地视频播放仍然正常。如需硬件加速合成或视频，请以 `ZYLRA_ENABLE_DMABUF_RENDERER=1` 启动 Zylra；显式设置的 WebKitGTK 渲染器环境变量（例如 `WEBKIT_DISABLE_DMABUF_RENDERER` 或 `WEBKIT_DMABUF_RENDERER_FORCE_SHM`）同样会被遵循。

## 0.6.2 更新内容

- **重新添加扩展不再破坏已安装的副本。** Chromium 将已安装的扩展放在 `<版本>_0` 文件夹中，例如 `1.0.5_0`。`_0` 后缀之前被误判为更旧的版本，导致每次 **Add to browser** 都会删掉正在使用的文件夹并再次请求授权：浏览器已打开时只会打开扩展程序页面，重启后扩展则被禁用。现在 Zylra 在比较版本时会去掉该后缀，保留正在使用的 `1.0.5_0` 文件夹，并在 Linux 上于当前副本和匹配的策略文件都已就位时跳过重写策略：不再请求 `pkexec`，浏览器已打开时也不会多开窗口。
- **扩展页控件对齐。** 浏览器选择框、**Add to browser** 与 **Refresh** 统一为 30 px 高度，**Refresh** 与 **Add to browser** 并排显示，不再单独换到第二行。

## 0.6.1 更新内容

- **修复 Windows 上“未写入”的扩展安装错误。** Zylra 0.6.0 曾尝试把浏览器策略写入 `HKCU\Software\Policies`，而 Windows 只为管理员和 SYSTEM 保留该位置，因此写入被拒绝。0.6.1 通过 UAC 请求一次管理员批准，把策略导入 `HKLM\Software\Policies\<browser>\ExtensionSettings`（固定的扩展 ID、已签名的更新地址和 `toolbar_pin: force_pinned`），并回读全部三个值后才报告写入成功。取消提示时会明确说明批准已取消，而不是只显示笼统的注册表错误。扩展仍是 1.0.5，只有桌面应用有变化。
- **未受管理电脑上的一次性“加载已解压的扩展程序”。** 除非电脑加入 Active Directory 或 Azure AD、由 MDM 管理或注册到 Chrome Enterprise Core，否则 Chrome、Edge 和 Brave 会忽略自行托管的强制安装策略。等待后扩展仍未出现时，0.6.1 会把随应用附带的 Chromium 构建解压到 `%APPDATA%\app.zylra.desktop\extension-unpacked`，打开浏览器的扩展程序页面，并显示该文件夹以及 **复制路径**、**在文件夹中显示** 按钮，供一次性 **加载已解压的扩展程序** 使用。
- **Windows 安装脚本改用 HKLM。** `install-windows.ps1` 现在写入计算机级策略（`HKLM\SOFTWARE\Policies\...`，覆盖 Vivaldi 和 Chromium），并要求在提升权限的 PowerShell 中运行。
- **侧边栏和主题按钮适配窗口。** 在较矮的窗口中，侧边栏会收紧间距，而不再出现侧边滚动条，因此即使窗口高度降到 600px 的最小值，底部控件仍保持可见。浅色和深色主题按钮现在平均分配底部整行宽度，而不再只是两个小方块。

## 0.6.0 更新内容

- **从被拒绝的分段中恢复。** 当过期的不完整文件让服务器返回 HTTP 416 时，Zylra 会删除被拒绝的部分数据，并从零重试一次传输，而不是反复发送同一个无效 Range。若再次被拒绝，则停止并给出带代码的 `download.range_rejected` 错误，让队列清楚说明原因。
- **从零重新开始。** 失败、已取消和已暂停的下载现在在菜单中提供 **从零重新开始** 操作。确认后会停止工作线程、删除残留的 `.part`、`.part.seg` 和分段文件、清除已保存的分段，并重新排队传输。
- **六种界面语言。** 应用与浏览器扩展界面现已支持英语、阿拉伯语（RTL）、俄语、简体中文、法语和印地语。全新安装默认使用英语，并记住你选择的语言；扩展仍保留 **跟随浏览器**，并可针对全部六种语言检测浏览器区域设置。本说明文档仍提供英语、中文和俄语版本。
- **更完整的内置播放器。** 已完成的音频和视频通过带认证的本地回环 Range 服务器播放，支持缓冲进度拖动、封面或海报、全屏、记住播放位置，以及扩展快捷键（播放/暂停、±5/±10 秒跳转、音量、倍速、0–9 按比例跳转）。MKV、AVI、FLV、WMV 和 TS 文件由 `ffmpeg` 重新封装到上限 512 MB 的缓存中——H.264 视频和 AAC 音频直接复制，其他编解码器转码为 MP4——并显示实时进度、支持取消。同目录的 `.srt`/`.vtt` 外挂字幕会作为可选字幕轨显示，设置中可清除播放缓存。
- **任何系统都能清晰显示文字。** 界面内置自托管的 Noto Sans SC、天城文和西里尔文回退字体，中文、印地语和俄语标签不再依赖系统字体；Amber 配色的进度条改用其青绿色强调色以提升对比度；主题只保留浅色和深色两个选项，不再单独提供跟随系统（历史保存的 `system` 值会在加载时解析为浅色或深色）。

<a id="compare"></a>
## 对比

Zylra 并不打算替代所有下载工具。它是一个桌面队列，让你无需依赖浏览器会话或
一堆一次性脚本，就能在同一处处理直链文件和媒体页面。浏览器和命令行的行为会
因厂商、版本和配置而异；下表描述的是常见默认情况。

### Zylra、浏览器内置下载器与原生 yt-dlp 命令行

| | **Zylra** | **典型浏览器内置下载器** | **原生 `yt-dlp` 命令行** |
| --- | --- | --- | --- |
| 界面 | 桌面应用，含队列、历史、播放器和设置 | 浏览器内的面板或下载栏 | 终端 |
| 直链文件 | 分段引擎，1–16 条 Range 连接，按分块续传 | 通常为单连接；能否续传取决于浏览器和服务器 | 并非通用文件下载器 |
| 媒体页面 | 路由到 `yt-dlp`，支持预设、播放列表、字幕和 SponsorBlock | 保存链接或单一流；格式控制能力各异 | 原生的、细粒度的格式与提取器控制 |
| 跨重启队列 | SQLite 持久化；中断项在启动时恢复 | 通常局限于浏览器会话 | 依赖脚本或外部工具 |
| 浏览器交接 | 通过本地 native messaging 的 MV3 扩展 | 内置于浏览器 | 把 URL 复制到命令中 |
| 隐私 | 无账号、遥测或云端往返；文件留在本地 | 取决于浏览器厂商的同步与遥测设置 | 本地运行；网络行为取决于参数和目标站点 |
| 平台 | Linux、Windows、macOS | 浏览器支持的平台 | 任何受支持操作系统上的 Python 或独立二进制，加 `ffmpeg` |
| 自动化 | GUI 预设、扩展、深链接 | 受限于浏览器自身行为 | 可完整脚本化 |
| 许可证 | MIT | 因厂商而异 | Unlicense |

### 平台与安装包支持

| 平台 | 安装包 | 应用内浏览器配置 | 说明 |
| --- | --- | --- | --- |
| Linux | `.deb`、`.AppImage` | 支持，仅针对所选的单个 Chromium 浏览器 | 写入策略时可能通过 `pkexec` 请求一次授权。 |
| Windows | NSIS `.exe` | 支持，仅针对所选的单个 Chromium 浏览器 | 通过一次 UAC 提示写入 `HKLM` 策略；未受管理的电脑会准备好文件夹供“加载已解压的扩展程序”使用。 |
| macOS | `.dmg`、`.app` | 支持，仅针对所选的单个 Chromium 浏览器 | Chrome 和 Edge 会在批准后读取配置描述文件。 |
| Chrome、Edge、Brave、Chromium、Vivaldi | MV3 扩展 | 支持，为所选浏览器写入策略 | 默认使用 Chrome；Chrome 不存在时回退到 Brave。 |
| Opera | MV3 扩展 | 手动安装 ZIP | Opera 不在应用内策略流程中。 |
| Firefox | MV3 扩展 | 手动加载临时附加组件 | 永久安装需要 Mozilla 签名的 XPI。 |

### 引擎路由

| 输入 | 引擎 | 行为 |
| --- | --- | --- |
| 直链 HTTP(S) 文件 | 分段 Rust 引擎 | 通过有界 Range 探测规划分块；1–16 条连接下载，使用分块 `.part` 文件、ETag 校验和可选 SHA-256。 |
| 媒体页面或受支持的站点 | 原生 `yt-dlp` | 检查格式，下载并合并视频与音频；支持播放列表、字幕、SponsorBlock、裁剪、代理和限速。 |
| 显式覆盖 | 所选引擎 | 可在每个批次把 **Auto route** 替换为 **Multi-connection** 或 **yt-dlp**。 |

<a id="screenshots"></a>
## 截图

应用界面与扩展弹窗一览。网站以演示模式内嵌了真实的 React 界面：
[zylra.aether-dz.cv](https://zylra.aether-dz.cv/#app)。

| 下载 — 深色，英语 | 下载 — 浅色，阿拉伯语 RTL |
| :---: | :---: |
| [<img src="docs/screenshots/zylra-downloads-dark.png" alt="下载界面，深色主题" />](docs/screenshots/zylra-downloads-dark.png)<br/><sub>两个引擎共用一个队列：分段 HTTP 与 yt-dlp，按分块显示进度。</sub> | [<img src="docs/screenshots/zylra-downloads-rtl.png" alt="下载界面，阿拉伯语 RTL" />](docs/screenshots/zylra-downloads-rtl.png)<br/><sub>同一个队列的阿拉伯语界面，完整的从右到左布局。</sub> |

| 历史记录 | 设置 |
| :---: | :---: |
| [<img src="docs/screenshots/zylra-history.png" alt="下载历史" />](docs/screenshots/zylra-history.png)<br/><sub>已完成的下载可以一键播放、打开或在文件夹中显示。</sub> | [<img src="docs/screenshots/zylra-settings.png" alt="设置" />](docs/screenshots/zylra-settings.png)<br/><sub>下载目录、主题、连接数、网络限速、工具与更新。</sub> |

<p align="center">
  <a href="docs/screenshots/preview-popup-dark.webp"><img src="docs/screenshots/preview-popup-dark.webp" alt="扩展弹窗" width="360" /></a><br/>
  <sub>扩展弹窗：探测页面、选择预设，然后把任务交给应用。</sub>
</p>

<a id="features"></a>
## 功能

| 模块 | 内容 |
| --- | --- |
| **下载引擎** | HTTP Range 探测、1–16 条连接、动态分块调度、可续传的 `.part` 文件、ETag 校验、可选 SHA-256、Turtle Mode 与可配置的全局速度上限。 |
| **媒体管线** | 集成 `yt-dlp`，支持格式检查、4K–360p 预设、MP3/M4A/Opus/FLAC/WAV 音频、播放列表、字幕、SponsorBlock、裁剪、代理和限速。 |
| **队列与历史** | SQLite 持久化队列，支持 1–6 个并行下载、取消、重试、重复检测和可搜索的历史记录。 |
| **浏览器扩展** | Manifest V3 弹窗、右键菜单、键盘快捷键和引导页。它自身不下载任何内容：只探测页面，通过 native messaging 把任务交给 `zylra-host`，再由应用通过本地 IPC 下载。 |
| **内置播放器** | 已完成的音频和视频通过带认证的本地回环 HTTP 206 Range 服务器在 Zylra 内播放，支持缓冲拖动、海报或封面、全屏、记住播放位置和键盘快捷键。MKV/AVI/FLV/WMV/TS 文件通过 `ffmpeg` 重新封装到上限 512 MB 的缓存并显示进度、支持取消；同目录 SRT/VTT 字幕会作为可选字幕轨加载。 |
| **打包** | 已完成的下载可打包为 ZIP、7z 或 tar.gz，支持流式压缩、ZIP 与 7z 的可选密码保护、完整性校验和分卷归档。 |
| **工具与更新** | 一键安装或更新 `yt-dlp`、`ffmpeg` 和 `deno`；签名更新器检查 GitHub Releases 并校验校验和。 |
| **界面** | React 19 桌面界面，提供五套可切换配色（默认 Amber）、浅色与深色主题、六种界面语言（英语、阿拉伯语 RTL、俄语、简体中文、法语、印地语）、键盘快捷键与深链接。 |
| **隐私与资源占用** | 无账号、遥测或云端往返。队列、历史和设置保存在本地 SQLite 文件中；应用使用系统 WebView，而不是 Electron 运行时。 |

<a id="install"></a>
## 安装

从 **[GitHub Releases](https://github.com/Aetherdz/zylra/releases/latest)**
获取适用于你平台的安装包。

| 平台 | 安装包 | 安装方式 |
| --- | --- | --- |
| Debian / Ubuntu | `.deb` | `sudo dpkg -i Zylra_<version>_amd64.deb` |
| 任意 Linux | `.AppImage` | `chmod +x Zylra_<version>_amd64.AppImage && ./Zylra_<version>_amd64.AppImage` |
| Windows | NSIS `.exe` | 运行安装程序 |
| macOS | `.dmg` | 打开磁盘映像，将 Zylra 拖入“应用程序” |

发行版同时发布签名的更新器元数据（`latest.json`）和 `SHA256SUMS`。网站源码位于
[`website/`](website)，线上地址为 [zylra.aether-dz.cv](https://zylra.aether-dz.cv/)；
同一构建的副本由 `.github/workflows/pages.yml` 部署到 GitHub Pages。

### 浏览器扩展

打开 Zylra → **Extension** → **Add to browser**。应用 `0.6.3` · 扩展 `1.0.5` · 原生宿主 `1.0.4`。

- 应用只会选择一个浏览器，也只打开这一个。即使安装了 Brave 或其他 Chromium 浏览器，默认仍是 Chrome；仅当 Chrome 不存在时才使用 Brave。可用 Chromium 浏览器多于一个时，应用会显示可选的选择器。
- **Install bridge** 会为检测到的每个浏览器注册 `zylra-host`，无需管理员权限。**Add to browser** 写入 `ExtensionSettings` 策略，强制安装并固定已签名的 CRX，然后打开该浏览器：Linux 弹出一次 `pkexec` 授权提示，Windows 弹出一次 UAC 提示（写入 `HKLM\Software\Policies\...` 并回读校验），macOS 打开一份配置描述文件。不会配置、启动或保留其他浏览器进程。
- 当浏览器忽略策略时（Chrome、Edge 和 Brave 只在受管理的 Windows 电脑上才接受自行托管的强制安装），Zylra 会把随附的 Chromium 构建解压到应用数据目录，打开浏览器的扩展程序页面，并显示该文件夹，供一次性 **加载已解压的扩展程序** 使用。
- Zylra 可以选择随计算机启动并隐藏窗口（Settings → **Start with the computer**），这样即使窗口关闭，扩展仍可工作。
- 扩展自身不下载任何内容。它探测页面或视频，通过 native messaging 将任务交给 `zylra-host`，应用再通过本地套接字或命名管道下载。浏览器不会写出下载文件。

<details>
<summary><strong>手动安装与受管部署</strong></summary>

**Chromium（手动）：** 解压发行包，打开 `chrome://extensions`，启用开发者模式，选择 **Load unpacked** 并选中该文件夹。然后在 Zylra 的 Extension 页面按 **Install bridge**。

**Firefox（手动）：** 打开 `about:debugging#/runtime/this-firefox`，选择 **Load Temporary Add-on**，再选中 `manifest.json`。Firefox 退出时会移除临时附加组件；永久安装需要 Mozilla 签名的 XPI。

**受管机群：** [`policy/README.md`](policy/README.md) 提供策略模板和已发布的安装脚本（`install-linux.sh`、`install-windows.ps1`、`install-macos.sh`），它们会为检测到的每个 Chromium 浏览器写入策略，与应用内单浏览器流程相互独立。`install-windows.ps1` 需在提升权限的 PowerShell 中运行，它会把策略写入 `HKLM`。

</details>

<a id="build-from-source"></a>
## 从源码构建

```bash
git clone https://github.com/Aetherdz/zylra.git
cd zylra
npm install
npm run build            # 类型检查 + 生产前端
npm run tauri build      # 为当前系统打包
```

**前置条件：** Rust stable 与 Cargo（MSRV 1.77）；Node.js 20.19+ 或 22.12+ 及 npm
（CI 使用 Node 22）；Tauri 2 系统库。在 Ubuntu 22.04+ 上：

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libsoup-3.0-dev build-essential patchelf
```

开发时使用 `npm run tauri dev` 进行热重载。`tauri.conf.json` 会在打包前执行 `npm run build && node scripts/build-sidecar.mjs`，因此每次安装都会把 native messaging 宿主与应用放在同目录。发布 CI 在 Linux 上构建 `.deb`/`.AppImage`，在 Windows 上构建 NSIS 安装包，在 macOS 上构建 `.dmg`/`.app`。

营销站点和界面演示的构建方式是：先执行 `cd website && npm ci && cd ..`，再执行 `npm run build:site`（输出到 `docs/`）。

<details>
<summary><strong>更新器签名密钥</strong></summary>

构建需要与 `src-tauri/tauri.conf.json` 中公钥配对的私钥：

```bash
export TAURI_SIGNING_PRIVATE_KEY="$PWD/.updater-key"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""
npm run tauri build
```

在 GitHub Actions 中，把完整密钥存入 `TAURI_SIGNING_PRIVATE_KEY` 仓库 Secret。`.updater-key*` 已被 git 忽略。

</details>

<a id="architecture"></a>
## 架构

| 路径 | 职责 |
| --- | --- |
| `src-tauri/src/router.rs` | 在分段引擎与 `yt-dlp` 之间对 URL 分类。 |
| `src-tauri/src/idm_engine.rs` | Range 探测、分块规划、工作线程池、续传、ETag、SHA-256。 |
| `src-tauri/src/ytdlp.rs` | 进程启动、进度解析、格式检查、工具更新。 |
| `src-tauri/src/downloader.rs` | 队列编排、并发限制、取消。 |
| `src-tauri/src/player.rs` | 带令牌校验的本地回环 HTTP Range 服务器与 remux 交接。 |
| `src-tauri/src/archive.rs` | 流式 ZIP、7z 与 tar.gz 打包及校验。 |
| `src-tauri/src/db.rs` | SQLite 结构、版本化迁移、队列与历史查询。 |
| `src-tauri/src/validate.rs` | 所有用户输入在使用前均由 Rust 校验。 |
| `src-tauri/src/ext_bridge.rs` | 扩展的本地 IPC：Unix 套接字/命名管道、令牌认证、队列事件。 |
| `src-tauri/src/ext_install.rs` | 为所选浏览器注册 native messaging 宿主。 |
| `src-tauri/src/ext_policy.rs` | 为已签名 CRX 写入单浏览器策略；Chrome 优先，Brave 回退。 |
| `src-tauri/src/app_updater.rs` | 签名更新流程、GitHub Releases 回退、校验和检查。 |
| `extension/` | MV3 扩展（WXT + TypeScript），界面支持英语、阿拉伯语、俄语、简体中文、法语和印地语。 |
| `native-host/` | `zylra-host`，native messaging 桥接程序；无界面安装脚本。 |
| `src/components/*` | 下载、历史、设置和播放器的 React 19 视图。 |

```mermaid
flowchart LR
  A["URL 批次<br/>粘贴 · .txt · 拖放"] --> B{"URL 路由器"}
  E["浏览器扩展<br/>弹窗 · 右键菜单"] --> H["zylra-host<br/>native messaging"]
  H -->|"本地套接字 / 命名管道"| I["应用 IPC 与命令层"]
  B -->|"直链 HTTP 文件"| C["分段 Rust 引擎<br/>1–16 条 Range 连接"]
  B -->|"媒体页面"| D["原生 yt-dlp<br/>视频 + 音频 · 字幕"]
  C --> Q[("SQLite<br/>队列 · 历史 · 设置")]
  D --> Q
  I --> Q
  Q --> F["React 19 界面<br/>实时进度 · 历史 · 播放器"]
```

扩展架构、协议和安装路径详见 [`extension/README.md`](extension/README.md)。

<a id="security-model"></a>
## 安全模型

- `yt-dlp` 是外部二进制文件，绝不会以源码形式打包进本仓库。
- 进程通过 `std::process::Command` 和参数数组启动。不拼接 shell 字符串，所有 URL 都放在 `--` 之后。
- 拒绝 `file://` 和非 HTTP(S) URL。`zylra://add?url=…` 与 `zylra://download?url=…` 深链接在使用前会经过校验。
- 用户输入（预设、模板、裁剪时间、代理、限速、SponsorBlock 分类、ID 和下载目录）均在 Rust 中校验。
- 归档密码只用于当前添加请求；队列元数据不会保存密码，也不会在重启后恢复密码。
- 浏览器扩展从不发起 HTTP 请求。它通过按用户隔离的套接字或命名管道连接应用，并使用 `0600` 权限的令牌认证；不请求 Cookie、标签页访问或 `<all_urls>` 权限。
- 应用内扩展安装只为所选的单个 Chromium 浏览器写入受管策略并只打开该浏览器，不会配置其他浏览器配置文件。
- 归档路径会渲染为所选下载目录内的单个净化文件名；不会覆盖已有名称。分卷归档在发布前会合并临时分卷进行校验；分卷输出会保留原始文件。
- Tauri 能力仅授予窗口控制，以及界面实际使用的对话框、opener、通知、进程和更新器插件——没有 shell 或文件系统插件权限。文件写入仅限下载目录（使用净化文件名）和 Zylra 的应用数据目录。

<a id="verification"></a>
## 验证

CI 会在推送到 `main` 以及对 `main` 的拉取请求时运行。发布构建在 `v*` 标签上
打包签名产物前，会执行格式化、lint、Rust 测试、前端与网站构建。下表命令均
定义在仓库中。

| 检查项 | 命令 | 运行位置 |
| --- | --- | --- |
| Rust 格式化 | `cargo fmt --manifest-path src-tauri/Cargo.toml --check` | CI + 本地 |
| Rust lint | `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | CI + 本地 |
| Rust 测试 | `cargo test --manifest-path src-tauri/Cargo.toml` | CI + 本地 |
| Windows 应用测试 | `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Windows CI |
| Windows 宿主测试 | `cargo test --manifest-path native-host/Cargo.toml` | Windows CI |
| 前端类型检查 + 构建 | `npm run typecheck && npm run build` | CI + 本地 |
| 主题对比度 | `npm run test:contrast` | CI + 本地 |
| i18n 回退 | `node scripts/test-i18n-fallback.mjs` | CI + 本地 |
| 扩展发布一致性 | `node scripts/check-extension-release.mjs` | CI + 本地 |
| 扩展构建 | `cd extension && npm ci && npm run build` | 本地 |
| 网站 + 演示构建 | `npm run build:site` | CI + 本地 |
| 签名安装包 | `.github/workflows/release.yml`（`v*` 标签） | 发布 CI |

<a id="roadmap"></a>
## 路线图

- [x] 带续传的分段多连接下载引擎
- [x] 原生 `yt-dlp` 管线与格式检查
- [x] 签名更新器与托管工具安装
- [x] 内置 Range 服务器媒体播放器
- [x] 英语、阿拉伯语（RTL）、俄语、中文、法语和印地语
- [ ] 自动剪贴板监听
- [x] 带原生桥接的浏览器扩展
- [ ] 批量转换器
- [x] 全局键盘快捷键

<a id="licensing"></a>
## 许可与致谢

Zylra 以 **MIT 许可证** 发布——见 [`LICENSE`](LICENSE)。本项目为净室实现，
未复制任何 GPL-3.0 或参考项目的源码。直接依赖的许可证列于
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md)，净室决策记录在
[`docs/LICENSING.md`](docs/LICENSING.md)。

使用 [Tauri 2](https://tauri.app/)、[Rust](https://www.rust-lang.org/) 和
[React 19](https://react.dev/) 构建；MV3 扩展使用 WXT 与 TypeScript。媒体提取
由 [yt-dlp](https://github.com/yt-dlp/yt-dlp) 完成；`ffmpeg` 和 Deno 是由应用
管理的外部工具。上述工具均未以源码形式打包在本仓库中。

<div align="center">
  <br />
  <a href="https://github.com/Aetherdz/zylra"><img src="docs/readme/zylra-lockup.svg" alt="Zylra" width="260" /></a>
  <br /><br />
  <sub><a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.ru.md">Русский</a></sub><br />
  <sub>使用 Tauri 2、Rust 与 React 19 构建 · MIT</sub>
</div>
