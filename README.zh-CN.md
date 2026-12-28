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

<img src="docs/screenshots/zylra-downloads-dark.png" alt="Zylra 下载界面" width="100%" />

**简要说明。** Zylra 先读懂链接：直链文件交给 Rust 引擎，拆分为 1–16 条 HTTP Range 连接
——任务从四条开始，每 150 毫秒增加一条，直至你设定的数量——媒体页面则交给原生 `yt-dlp`
管线。两者都向同一个 SQLite 队列汇报状态，队列旁边还有可搜索的历史记录、内置播放器和
归档工具。基于 Tauri 2 + React 19，使用系统 webview：没有 Electron 运行时，没有账号，
没有遥测，MIT 许可。也可以在终端通过独立的 `zylra-cli` 控制同一队列：Linux 和 macOS 运行
`curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash`，Windows PowerShell 运行
`irm https://zylra.aether-dz.cv/cli/install.ps1 | iex`（[详见](#cli)）。

## 为什么选择 Zylra

| | |
| --- | --- |
| **1–16 条 Range 连接** | 有界探测把直链文件拆成多个分块。任务从四条连接开始，每 150 毫秒增加一条，直至设定数量——12 条连接的任务约 1.2 秒即可达到全速——当某个工作线程提前完成时，它会接手最大剩余分块的一半，因此较慢的尾部会继续被拆分，而不会拖住整个队列。遇到 429/503、403 和 `Retry-After` 时引擎会退让。 |
| **会自我校验的续传** | 各分块把偏移量保存在稀疏的 `.part.seg` 文件中，只有数据同步之后才提交。续传时通过 `If-Range` 校验大小、ETag 和 Last-Modified；若没有验证器，Zylra 会比较最后 64 KiB 并告知无法验证该文件。 |
| **原生处理媒体页面** | 集成 `yt-dlp`：4K–360p 预设，MP3/M4A/Opus/FLAC/WAV 音频，播放列表、字幕、SponsorBlock、裁剪、代理和限速。 |
| **批量、剪贴板、校验和** | `[start-end]` URL 模式最多可展开 200 条链接。可选的剪贴板监听（默认关闭）会发现新链接并提供明确的 **Add** 按钮——绝不静默下载。可选的 MD5、SHA-1 或 SHA-256 校验会把完成项标记为已验证。 |
| **队列、历史、播放器、归档** | 持久队列支持按主机区分的重试，可搜索的历史记录，带 remux 缓存的回环流式播放器（支持 MKV/AVI/FLV/WMV/TS），以及支持可选密码和分卷的流式 ZIP/7z/tar.gz 归档。计划任务和限速均为内置。 |
| **浏览器与终端** | 面向 Chrome、Edge、Brave、Chromium 和 Vivaldi 的 MV3 扩展（Firefox 作为临时附加组件）可把链接发送给应用；独立的 `zylra-cli` 可在终端中控制队列。 |
| **本地优先，属于你** | 队列、历史和设置保存在同一个本地 SQLite 文件中。六种界面语言（含阿拉伯语 RTL）、默认近黑青绿色深色主题（珊瑚色操作强调、青色进度）、浅色主题和键盘快捷键。 |

<a id="compare"></a>
## Zylra 对比

Zylra 并不打算替代所有下载工具。它是一个桌面队列，用于处理直链文件和媒体页面——不是
浏览器会话，也不是一堆一次性脚本。浏览器和命令行的行为会因厂商、版本和配置而异；下表
描述的是常见默认情况。

| | **Zylra** | **典型浏览器内置下载器** | **原生 `yt-dlp` 命令行** |
| --- | --- | --- | --- |
| 界面 | 桌面应用：队列、历史、播放器、设置 | 浏览器内的面板或下载栏 | 终端 |
| 直链文件 | 分段引擎，1–16 条 Range 连接，按分块续传 | 通常为单连接；能否续传取决于浏览器和服务器 | 并非通用文件下载器 |
| 媒体页面 | 交给 `yt-dlp`：预设、播放列表、字幕、SponsorBlock | 保存链接或单一流；格式控制能力各异 | 丰富的原生格式与提取器控制 |
| 跨重启队列 | 基于 SQLite；已保存的分块在重启后继续 | 通常局限于浏览器会话 | 依赖脚本或外部工具 |
| 浏览器交接 | 通过本地桥的 MV3 扩展 | 内置于浏览器 | 把 URL 复制到命令中 |
| 隐私 | 无账号、遥测或云端往返；文件留在本地 | 取决于浏览器厂商的同步与遥测设置 | 本地运行；网络行为取决于参数和目标站点 |
| 平台 | Linux、Windows、macOS | 浏览器支持的平台 | Python 或独立二进制，加 `ffmpeg` |
| 自动化 | GUI 预设、扩展、`zylra-cli` | 受限于浏览器自身行为 | 可完整脚本化 |
| 许可证 | MIT | 因厂商而异 | Unlicense |

## 速度实测

<img src="docs/readme/ytdlp-fragments.svg" alt="限速链路上的 yt-dlp 并发分片：4 个分片 6.30 秒、1.10 MiB/s，8 个分片 3.51 秒、1.97 MiB/s，16 个分片 2.06 秒、3.36 MiB/s" width="860" />

`yt-dlp` 以 `--concurrent-fragments` 运行（默认 16）。在本地 40 秒 HLS 样本上，每条连接限速
300 KB/s，中位吞吐量从 4 个分片时的 **1.10 MiB/s** 升至 16 个分片时的 **3.36 MiB/s**——
**快 3.06 倍**，9/9 次运行通过，每个取值重复 3 次。服务器观察到的连接数与设置完全一致。
扫描方法与局限见 [`docs/perf/stage3-memory.md`](docs/perf/stage3-memory.md) §2。

<a id="memory"></a>
## 内存实测

<img src="docs/readme/memory-comparison.svg" alt="内存中位数（PSS，MiB）：Zylra 0.7.0 对比 Prism 1.4.3 —— 空闲 213.9 对 273.2，隐藏到托盘 47.7 对 154.6，三个活跃下载 231.9 对 305.8" width="860" />

中位比例集大小（PSS），数值越低越好。Zylra 0.7.0 发布版，单次运行、20 个采样、间隔 0.5 秒；
Prism Download Manager 1.4.3 取自未改动的 Phase 0 基线，三次运行的中位数。同一台 Linux
虚拟机：Xvfb、软件渲染、WebKitGTK 2.52.6。

| 场景 | Zylra 0.7.0 | Prism 1.4.3 | 相对 Prism |
| --- | ---: | ---: | ---: |
| 窗口打开，空闲 | 213.85 MiB | 273.2 MiB | −21.7% |
| 隐藏到托盘（`--hidden`） | 47.68 MiB | 154.6 MiB | −69.2% |
| 三个活跃下载 | 231.88 MiB | 305.8 MiB | −24.2% |

<details>
<summary><strong>0.7.0 对比 0.6.3、CPU、注意事项与来源</strong></summary>

| 场景 | 0.6.3（Phase 0） | 0.7.0 | 变化 | 目标 |
| --- | ---: | ---: | ---: | --- |
| 窗口打开，空闲 | 224.4 MiB | 213.85 MiB | −4.70% | −20%：**未达成** |
| 隐藏到托盘 | 49.5 MiB | 47.68 MiB | −3.68% | 无渲染进程：达成 |
| 三个活跃下载（UI CPU） | 254.5 MiB，108.8% | 231.88 MiB，21.4% | −8.89%，−80.3% | 内存 −30% **未达成**；CPU 达成 |
| 10,000 条历史记录（Phase 0：DOM） | 955.7 MiB | 216.69 MiB，空标签页 218.44 MiB | −1.75 MiB | 比空标签页 ≤ +30 MiB：达成 |
| 3 个并发 yt-dlp 任务（2 个活跃） | 369.5 MiB | 333.61 MiB | −9.71% | 无 3.5 目标 |
| 256 MiB 文件的 7z 压缩 | 327.6 MiB | 240.08 MiB | −26.72% | 无 3.5 目标 |

- 空闲内存的 61%（213.85 MiB 中的 130.35 MiB）来自软件渲染下的 WebKitGTK 渲染与网络进程；
  Rust/GTK 应用本身为 82.75 MiB。−20% 的空闲目标比实测中位数低 34.35 MiB，需要在 WebKit
  内部削减才能达到。
- 三个活跃下载比空闲多 18.03 MiB；−30% 的目标（178.15 MiB）低于空闲下限，仅靠下载路径的
  改动无法达到。
- 1 小时泄漏测试和 6 个下载的泄漏排查未测量。`panic = "unwind"` 用于隔离工作线程
  panic，使 Linux 二进制相对 Stage 3 中间构建增加 2.28 MB（+19.0%）；该差值也包含 Linux
  内存节省模式设置。
- 进度数据来自单独的 debug 构建探测（追踪仅存在于开发模式，该次运行未重新构建发布版
  二进制）：三个活跃下载时每秒 1.1 个更新批次，空闲时没有批次，客户端也没有 IPC 轮询。

来源：[`docs/perf/release-0.7.0-memory.json`](docs/perf/release-0.7.0-memory.json)、
[`docs/perf/stage4-unwind.md`](docs/perf/stage4-unwind.md)、
[`docs/perf/memory-baseline.md`](docs/perf/memory-baseline.md)、
[`docs/perf/stage3-memory.md`](docs/perf/stage3-memory.md)、
[`docs/perf/phase1-progress.md`](docs/perf/phase1-progress.md)。
</details>

## 安装

用一行命令安装桌面应用（Linux x86_64 AppImage、macOS Apple silicon DMG、Windows x64）：

```bash
# Linux / macOS
curl -fsSL https://zylra.aether-dz.cv/install.sh | bash
# Windows (PowerShell 5+)
irm https://zylra.aether-dz.cv/install.ps1 | iex
```

脚本会选取最新版本，为当前用户安装并创建启动器；选项见
[`docs/install.md`](docs/install.md)。更喜欢安装包？请从
**[GitHub Releases](https://github.com/Aetherdz/zylra/releases/latest)** 下载：

| 平台 | 安装包 | 安装方式 |
| --- | --- | --- |
| Debian / Ubuntu | `.deb` | `sudo dpkg -i Zylra_<version>_amd64.deb` |
| 任意 Linux | `.AppImage` | `chmod +x Zylra_<version>_<arch>.AppImage && ./Zylra_<version>_<arch>.AppImage` |
| Windows | NSIS `.exe` | 运行 `Zylra_<version>_x64-setup.exe` |
| macOS | `.dmg` | 打开磁盘映像，将 Zylra 拖入“应用程序” |

每个发行版同时发布签名的更新器元数据（`latest.json`）和覆盖应用安装包及
`zylra-cli` 二进制的 `SHA256SUMS`。位于 [`website/`](website) 的网站线上地址为
[zylra.aether-dz.cv](https://zylra.aether-dz.cv/)。0.7.0 的变更见
[`CHANGELOG.md`](CHANGELOG.md)。

<a id="cli"></a>
## 命令行客户端

`zylra-cli`（短名 `zy`）与正在运行的应用的认证回环桥通信。它随桌面应用一起提供：
`.deb` 会安装 `/usr/bin/zy -> zylra-cli`，Windows 安装程序会把 `zy.exe` 安装到
`zylra-cli.exe` 旁边并把该目录加入 PATH。在 macOS 和 AppImage 上请使用下面的独立 CLI
安装脚本；它也会在 `zylra-cli` 旁边创建 `zy`（不会覆盖其他 `zy`），并支持 `--uninstall` /
`-Uninstall`。

```bash
# Linux / macOS — 独立 CLI 安装脚本
curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash
# Windows (PowerShell 5+)
irm https://zylra.aether-dz.cv/cli/install.ps1 | iex

# 简单模式：桌面应用会自动（隐藏）启动
zy https://example.com/file.zip
zy                       # 交互式粘贴一个或多个链接
zy -b https://example.com/file.zip
zy -f links.txt          # 每行一个 URL；跳过 # 注释和空行
zy --json https://example.com/file.zip
zy ext                   # 设置浏览器扩展
zy ext --browser Brave
```

经典命令（`add`、`list`、`status`、`pause`、`resume`、`retry`、`remove`、`version`）
保持原有的输出、JSON 约定和退出码，并且除非传入 `--launch`，否则仍要求应用正在运行：

```bash
zylra-cli add https://example.com/file.zip --checksum <hex>
zylra-cli list
zylra-cli --json status 12
zylra-cli --launch add https://example.com/archive.tar.gz
```

全局选项包括 `--json`、`--launch`、`--port` 和 `--app-data`；URL 和 `-f` 模式还接受
`--dir`、`--limit`、`--checksum`、`--checksum-algo` 和 `--engine`。退出码：`0` 成功，
`1` 至少一个被跟踪项失败/取消/已移除/无效、`zy ext` 未能完成或 `-f` 中存在无效行（经典
`add` 保留原有退出码），`2` 用法错误，`3` 应用未运行/无法启动，`4` RPC 错误，
`5` 传输错误。安装脚本选项、进度显示和 JSON 约定见 [`docs/cli.md`](docs/cli.md)。

<a id="browser-extension"></a>
## 浏览器扩展

在终端运行 `zy ext [--browser NAME]`（或在 `zy` 交互界面输入 `ext`）进行设置，也可以在
应用里打开 **Extension** → **Add to browser**。无需端口、令牌、配对码或管理员权限：应用仅为
选定的一个 Chromium 浏览器注册 native messaging 宿主（默认浏览器——默认 Chrome，无 Chrome
时为 Brave——或 `--browser NAME`），把随附的扩展（1.0.5，原生宿主 1.0.4）暂存到应用数据
目录，把解压后的扩展路径复制到剪贴板，并打开该浏览器的扩展程序页面供一次性
**Load unpacked** 使用（启用 **Developer mode**，点击 **Load unpacked**，粘贴文件夹路径）。
随后 `zy ext` 等待浏览器连接并打印 `√ Browser connected`。勾选应用里的
**Force-install policy (advanced)** 则会改为写入系统策略（会请求一次管理员批准）；
**Remove policy** 可再次将其移除。默认路径不写入任何浏览器策略。

扩展自身从不下载任何内容，也不发起 HTTP 请求：它只探测页面或视频，并通过 native
messaging 把任务交给 `zylra-host`。捕获功能为主动开启，仅在被启用时才请求可选的下载、
Cookie 和主机权限；Cookie 仅在任务期间保留在应用内存中，跨源重定向时会被清除，绝不
会写入数据库或日志。

手动安装、Firefox、受管机群、商店提交和卸载：
[`extension/README.md`](extension/README.md)、[`policy/README.md`](policy/README.md)、
[`docs/extension/store-submission.md`](docs/extension/store-submission.md)、
[`docs/extension/uninstall.md`](docs/extension/uninstall.md)。

<a id="how-it-works"></a>
## 架构

```mermaid
flowchart LR
  A["URL 批次<br/>粘贴 · .txt · 拖放"] --> B{"URL 路由器"}
  E["浏览器扩展<br/>弹窗 · 右键菜单"] --> H["zylra-host<br/>native messaging"]
  H -->|"本地套接字 / 命名管道"| I["应用命令层"]
  B -->|"直链 HTTP 文件"| C["分段 Rust 引擎<br/>1–16 条 Range 连接"]
  B -->|"媒体页面"| D["原生 yt-dlp<br/>视频 + 音频 · 字幕"]
  C --> Q[("SQLite<br/>队列 · 历史 · 设置")]
  D --> Q
  I --> Q
  Q --> F["React 19 界面<br/>进度 · 历史 · 播放器"]
  R["zylra-cli"] -->|"回环 POST /rpc"| I
```

| 路径 | 职责 |
| --- | --- |
| `src-tauri/src/idm_engine.rs` | Range 探测、分块调度、工作线程池、续传、验证器、按服务器区分的重试 |
| `src-tauri/src/ytdlp.rs` | `yt-dlp` 管线：格式、进度、播放列表、字幕、工具更新 |
| `src-tauri/src/downloader.rs`, `commands.rs` | 队列编排、批量模式、校验和、并发限制、取消 |
| `src-tauri/src/db.rs`, `progress.rs` | SQLite 结构、迁移、批量进度枢纽、历史与设置 |
| `src-tauri/src/bridge.rs`, `ext_bridge.rs`, `ext_install.rs`, `ext_policy.rs` | 回环 RPC 与扩展 IPC；宿主注册和可选策略 |
| `src-tauri/src/player.rs`, `archive.rs`, `validate.rs` | 播放器 Range 服务器与 remux、流式归档、输入校验 |
| `extension/`, `native-host/`, `src/`, `website/` | MV3 扩展、`zylra-host`、React 19 界面、网站与在线演示 |

<a id="build-from-source"></a>
## 从源码构建

```bash
git clone https://github.com/Aetherdz/zylra.git
cd zylra
npm install
npm run build            # type-check + production frontend
npm run tauri build      # bundle for the host OS
node scripts/build-cli.mjs   # optional: build the standalone zylra-cli binary
```

前置条件：Rust stable（MSRV 1.77）、Node.js 20.19+ 或 22.12+ 及 npm（CI 使用 Node 22），
以及 Tauri 2 系统库。在 Ubuntu 22.04+ 上：

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libsoup-3.0-dev build-essential patchelf
```

`npm run tauri dev` 以热重载方式运行。网站和内嵌的界面演示通过
`cd website && npm ci && cd ..`，然后 `npm run build:site` 构建。发布构建在
`.github/workflows/release.yml` 中生成 Linux 的 `.deb`/`.AppImage`、Windows 的 NSIS
`.exe` 和 macOS 的 `.dmg`，并同时构建和附加适用于 Linux、macOS 和 Windows 的 `zylra-cli`。

<details>
<summary><strong>更新器签名密钥</strong></summary>

构建需要与 `src-tauri/tauri.conf.json` 中公钥配对的私钥：

```bash
export TAURI_SIGNING_PRIVATE_KEY="$PWD/.updater-key"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""
npm run tauri build
```

在 GitHub Actions 中，请把私钥存入 `TAURI_SIGNING_PRIVATE_KEY` 仓库 Secret。
`.updater-key*` 已被 git 忽略。

Windows 和 macOS 的操作系统代码签名使用可选的仓库密钥，配置后会自动启用；密钥列表、
购买清单和验证命令见 [`docs/release-signing.md`](docs/release-signing.md)。
</details>

## 安全模型

- `yt-dlp`、`ffmpeg` 和 `deno` 是由应用管理的外部工具，绝不以源码形式打包。进程以
  参数数组启动，不使用 shell 字符串；URL 放在 `--` 之后。
- 仅接受 HTTP(S) URL；所有用户输入均在 Rust 中校验。
- 扩展从不发起 HTTP 请求。它通过按用户隔离的套接字或命名管道以及 `0600` 权限的令牌
  连接应用；除非显式启用浏览器捕获，否则不请求 Cookie、标签页访问或 `<all_urls>`。
- 归档密码仅用于当前添加请求，绝不会存入队列。已有文件绝不会被覆盖；分卷归档在发布前
  会经过校验。
- Tauri 能力仅授予界面实际使用的窗口、对话框、opener、通知、进程和更新器插件——没有
  shell 或文件系统插件权限。应用更新仅来自签名的更新器；日志会隐去 Cookie、令牌和
  签名 URL。

## 常见问题

<details>
<summary><b>它真的免费吗？</b></summary>

是的。MIT 许可，没有广告、试用期、账号或遥测。扩展只与你自己的电脑上的应用通信。
</details>

<details>
<summary><b>Windows 或 macOS 提示安装程序不安全。</b></summary>

仅当仓库中配置了代码签名密钥时，发布安装包才会使用付费的操作系统证书签名
（见 [`docs/release-signing.md`](docs/release-signing.md)）；否则安装包未签名。
每个发行版都由 GitHub Actions 从本仓库构建，并附带 `SHA256SUMS` 用于校验文件。
未签名的 macOS 版本首次启动时可能需要前往
*系统设置 → 隐私与安全性 → 仍要打开*。
</details>

<details>
<summary><b>可以从哪些网站下载视频？我需要安装扩展吗？</b></summary>

所有受 [yt-dlp](https://github.com/yt-dlp/yt-dlp) 支持的网站，Zylra 会安装并持续更新
`yt-dlp` 和 `ffmpeg`。扩展是可选的：把链接粘贴到 Zylra 中无需扩展也能工作。请仅下载
你有权下载的内容。
</details>

## 参与贡献

欢迎提交错误报告、想法和 pull request。请在 issue 中写明复现步骤、平台和 Zylra 版本；
用户可见的字符串需覆盖全部六种界面语言。CI 在每次 push 和 pull request 时运行 Rust
格式化、clippy 与测试，前端类型检查/构建/测试，对比度、i18n 回退和扩展发布检查。

## 许可证

[MIT](LICENSE)。直接依赖的许可证列于
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md)；净室决策记录在
[`docs/LICENSING.md`](docs/LICENSING.md)。

Zylra 是一个独立项目，与 Internet Download Manager 或任何其他下载管理器无关，也
并非源自它们；所有名称均为其各自所有者的商标。

<div align="center">
  <br />
  <a href="https://zylra.aether-dz.cv/"><img src="docs/readme/zylra-lockup.svg" alt="Zylra" width="240" /></a>
  <br /><br />
  <sub><a href="https://zylra.aether-dz.cv/">zylra.aether-dz.cv</a> · MIT · 使用 Tauri 2、Rust 与 React 19 构建</sub>
</div>
