<div align="center">
  <img src="docs/readme/zylra-banner.svg" alt="Zylra — каждая загрузка продумана" width="100%" />
</div>

<div align="center">
  <a href="https://github.com/Aetherdz/zylra/releases/latest"><img src="https://img.shields.io/github/v/release/Aetherdz/zylra?style=flat-square&label=release&color=F28B72" alt="Последний релиз" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-10B981?style=flat-square" alt="Лицензия MIT" /></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS-0EA5E9?style=flat-square" alt="Linux, Windows и macOS" />
  <img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2" />
  <img src="https://img.shields.io/badge/Rust-1.77%2B-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.77+" />
  <img src="https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=06121F" alt="React 19" />
  <a href="https://github.com/Aetherdz/zylra/actions/workflows/ci.yml"><img src="https://github.com/Aetherdz/zylra/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI" /></a>
</div>

<p align="center">
  <strong>Локальная студия загрузок для прямых файлов и медиастраниц.</strong><br />
  Сегментный движок на Rust · нативный <code>yt-dlp</code> · одна очередь SQLite.
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <strong>Русский</strong>
</p>

<p align="center">
  <a href="https://github.com/Aetherdz/zylra/releases/latest"><b>Скачать</b></a> ·
  <a href="https://zylra.aether-dz.cv/"><b>Сайт</b></a> ·
  <a href="https://zylra.aether-dz.cv/#app"><b>Живое демо</b></a> ·
  <a href="#compare">Сравнение</a> ·
  <a href="#cli">CLI</a> ·
  <a href="#build-from-source">Сборка из исходников</a>
</p>

<img src="docs/readme/demo.gif" alt="Загрузка из браузера передаётся в Zylra, где файл скачивается с автоматическим числом соединений до 32" width="100%" />

**Коротко.** Zylra собирает прямые файлы и медиастраницы в одну локальную очередь. Прямые
ссылки обрабатывает сегментный движок на Rust с возобновляемыми частями, медиастраницы —
нативный `yt-dlp`. Tauri 2 + React 19 на системном webview, история в SQLite, встроенный
плеер, архивы, шесть языков интерфейса, лицензия MIT. Без аккаунта и телеметрии. Отдельный
`zylra-cli` (`zy`) управляет той же очередью из терминала.

<a id="features"></a>
## Что умеет

| | |
| --- | --- |
| **Сегментные загрузки** | Автоматические 1–32 HTTP Range-соединения (авто растёт до 32 и снижается под ограничения хоста), ограниченное зондирование, продолжение через `If-Range` и повторы с учётом хоста. |
| **Медиастраницы** | Нативный `yt-dlp`: пресеты 4K–360p, аудиоформаты, плейлисты, субтитры, SponsorBlock, обрезка, прокси и лимиты скорости. |
| **Очередь и архивы** | Постоянная очередь SQLite, история с поиском, буфер обмена (выключен по умолчанию), контрольные суммы, потоковые архивы ZIP/7z/tar.gz, планирование и лимиты скорости. |
| **Плеер** | Встроенный HTML5-плеер для скачанных аудио и видео: субтитры, скорость, громкость и запасное открытие в системном плеере. |
| **Браузер и терминал** | MV3-расширение для Chrome, Edge, Brave, Chromium и Vivaldi (Firefox — как временное дополнение) и `zylra-cli`. |
| **Локально по умолчанию** | Один локальный файл SQLite, шесть языков интерфейса включая арабский (RTL), тёмная и светлая темы, горячие клавиши. |

## Установка

Одна команда для настольного приложения (Linux x86_64 AppImage, macOS Apple silicon DMG,
Windows x64):

```bash
# Linux / macOS
curl -fsSL https://zylra.aether-dz.cv/install.sh | bash
# Windows (PowerShell 5+)
irm https://zylra.aether-dz.cv/install.ps1 | iex
```

Скрипт устанавливает последний релиз для текущего пользователя и добавляет ярлык; параметры
описаны в [`docs/install.md`](docs/install.md). Пакеты также лежат в
**[GitHub Releases](https://github.com/Aetherdz/zylra/releases/latest)** вместе с `SHA256SUMS`
и подписанными метаданными обновлений (`latest.json`):

| Платформа | Пакет | Установка |
| --- | --- | --- |
| Debian / Ubuntu | `.deb` | `sudo dpkg -i Zylra_<version>_amd64.deb` |
| Любой Linux | `.AppImage` | `chmod +x Zylra_<version>_<arch>.AppImage && ./Zylra_<version>_<arch>.AppImage` |
| Windows | NSIS `.exe` | Запустите `Zylra_<version>_x64-setup.exe` |
| macOS | `.dmg` | Откройте образ диска и перетащите Zylra в «Программы» |

Или установите через пакетный менеджер; все манифесты лежат в [`packaging/`](packaging/) и
описаны в [`docs/packages.md`](docs/packages.md):

| Платформа | Менеджер | Установка |
| --- | --- | --- |
| Windows | winget | `winget install --id Aetherdz.Zylra -e` |
| macOS | Homebrew | `brew install --cask aetherdz/tap/zylra` |
| Arch Linux | AUR | `yay -S zylra-bin` |

<a id="cli"></a>
## Клиент командной строки

`zylra-cli` (короткое имя `zy`) управляет той же очередью из терминала. Его можно
установить отдельно — настольное приложение заранее не требуется:

```bash
# Linux / macOS: отдельный установщик CLI (~/.zylra/bin)
curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash
# Windows (PowerShell 5+)
irm https://zylra.aether-dz.cv/cli/install.ps1 | iex
```

`.deb` и установщик Windows также включают `zy`; на macOS и в AppImage используйте скрипт
выше. Скрипт никогда не перезаписывает другой `zy` и поддерживает `--uninstall` /
`-Uninstall`. Режим URL сам запускает настольное приложение скрыто, если оно не запущено:

```bash
zy https://example.com/file.zip      # добавить и следить за прогрессом
zy -b https://example.com/file.zip   # добавить без отслеживания
zy -f links.txt                      # по одному URL на строку (строки # пропускаются)
zy --json https://example.com/file.zip
zy ext [--browser Brave]             # настроить расширение браузера
```

Классические команды (`add`, `list`, `status`, `pause`, `resume`, `retry`, `remove`, `version`)
сохраняют прежние вывод, JSON и коды выхода и требуют запущенное приложение (`--launch`
запускает его). Параметры установщика, коды выхода и JSON-контракт — в
[`docs/cli.md`](docs/cli.md).

<a id="browser-extension"></a>
## Расширение браузера

Запустите `zy ext [--browser NAME]` (или откройте **Extension** → **Add to browser** в
приложении). Порт, токен, код сопряжения и права администратора не нужны: приложение
регистрирует нативный хост обмена сообщениями для одного Chromium-браузера, готовит
встроенное расширение (1.0.6, хост 1.0.5) и открывает страницу расширений этого браузера
для однократного **Load unpacked** (включите **Developer mode**, нажмите **Load unpacked**,
вставьте скопированный путь). Необязательный пункт **Force-install policy (advanced)** в
приложении вместо этого записывает системную политику. Расширение никогда ничего не
скачивает и не делает HTTP-запросов.

Ручная установка, Firefox, управляемые парки и удаление: [`extension/README.md`](extension/README.md),
[`policy/README.md`](policy/README.md), [`docs/extension/uninstall.md`](docs/extension/uninstall.md).

## Бенчмарки

<img src="docs/readme/ytdlp-fragments.svg" alt="Фрагменты yt-dlp на канале с ограничением: 4 фрагмента — 6,30 с при 1,10 МиБ/с, 8 фрагментов — 3,51 с при 1,97 МиБ/с, 16 фрагментов — 2,06 с при 3,36 МиБ/с" width="860" />

`yt-dlp --concurrent-fragments` на локальном HLS-фикстуре 40 с с ограничением 300 КБ/с на
соединение: 1,10 МиБ/с при 4 фрагментах, 1,97 при 8 и 3,36 при 16 (в 3,06 раза быстрее).
Подробности: [`docs/perf/stage3-memory.md`](docs/perf/stage3-memory.md) §2.

<a id="memory"></a>
<img src="docs/readme/memory-comparison.svg" alt="Медианная память (PSS, МиБ): Zylra 0.7.0 против Prism 1.4.3 — 213.9 против 273.2 в простое, 47.7 против 154.6 скрыто в трее, 231.9 против 305.8 при трёх активных загрузках" width="860" />

Медианный PSS на одной Linux-виртуальной машине (Xvfb, программный рендеринг, WebKitGTK
2.52.6): 213,9 МиБ в простое против 273,2 у Prism 1.4.3 (−21,7%), 47,7 против 154,6 скрыто
в трее (−69,2%), 231,9 против 305,8 при трёх загрузках (−24,2%). Источники и оговорки:
[`docs/perf/release-0.7.0-memory.json`](docs/perf/release-0.7.0-memory.json),
[`docs/perf/stage4-unwind.md`](docs/perf/stage4-unwind.md),
[`docs/perf/memory-baseline.md`](docs/perf/memory-baseline.md).

<a id="compare"></a>
## Сравнение Zylra

| | **Zylra** | **Типичный браузерный загрузчик** | **Обычный `yt-dlp` CLI** |
| --- | --- | --- | --- |
| Интерфейс | Настольное приложение: очередь, история, плеер | Панель браузера | Терминал |
| Прямые файлы | Сегментный движок, авто 1–32 Range-соединения | Обычно одно соединение | Не универсальный загрузчик |
| Медиастраницы | `yt-dlp`: пресеты, плейлисты, субтитры | Сохраняет ссылку или один поток | Широкий контроль форматов |
| После перезапуска | Очередь SQLite с возобновляемыми частями | Привязана к сессии браузера | Ручные скрипты |
| Передача из браузера | MV3-расширение через локальный мост | Встроено | Копирование URL |
| Приватность | Без аккаунта, телеметрии и облачных запросов | Зависит от браузера | Локально; зависит от флагов и сайта |
| Лицензия | MIT | Зависит от производителя | Unlicense |

<a id="build-from-source"></a>
## Сборка из исходников

```bash
git clone https://github.com/Aetherdz/zylra.git
cd zylra
npm install
npm run build                # type-check + production frontend
npm run tauri build          # bundle for the host OS
node scripts/build-cli.mjs   # optional: standalone zylra-cli binary
```

Нужны Rust stable (MSRV 1.77), Node.js 20.19+ или 22.12+ и системные библиотеки Tauri 2. В
Ubuntu 22.04+:

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libsoup-3.0-dev build-essential patchelf
```

`npm run tauri dev` запускает с горячей перезагрузкой. Сайт и демо собираются командами
`cd website && npm ci && cd ..`, затем `npm run build:site`. Релизные сборки
(`.deb`/`.AppImage`, NSIS `.exe`, `.dmg`) — в `.github/workflows/release.yml`; ключи
подписи обновлений и ОС описаны в [`docs/release-signing.md`](docs/release-signing.md).

## Модель безопасности

- Только HTTP(S)-URL; любой пользовательский ввод проверяется в Rust. `yt-dlp`, `ffmpeg` и
  `deno` запускаются с массивом аргументов и без shell-строки.
- Расширение не делает HTTP-запросов и связывается с приложением через сокет или именованный
  канал текущего пользователя с токеном `0600`. Пароли архивов никогда не сохраняются.
- Capability Tauri разрешает только окно, диалоги, opener, уведомления, процесс и updater —
  без shell и filesystem. Журналы скрывают cookie, токены и подписанные URL.

## FAQ

<details>
<summary><b>Это действительно бесплатно? Нужно ли расширение?</b></summary>

Да: MIT, без рекламы, пробного периода, аккаунта и телеметрии. Расширение необязательно —
вставка ссылки в Zylra работает и без него. Скачивайте только то, на что у вас есть право.
</details>

<details>
<summary><b>Windows или macOS считает установщик небезопасным.</b></summary>

Установщики подписываются только когда в репозитории настроены секреты подписи
([`docs/release-signing.md`](docs/release-signing.md)); иначе они не подписаны и содержат
`SHA256SUMS`. В неподписанных сборках macOS при первом запуске используйте
*Системные настройки → Конфиденциальность и безопасность → Всё равно открыть*.
</details>

<details>
<summary><b>С каких сайтов можно скачивать видео?</b></summary>

С любого сайта, поддерживаемого [yt-dlp](https://github.com/yt-dlp/yt-dlp), который Zylra
устанавливает и поддерживает в актуальном состоянии вместе с `ffmpeg`.
</details>

## Дорожная карта

Zylra 1.0.0 — стабильный релиз настольного приложения. Ближайшие планы описаны в
[`ROADMAP.md`](ROADMAP.md): больше пакетных каналов и подписанные установщики, удобство
плейлистов и пакетных загрузок, улучшения плеера, доступность и переводы. Задачи с меткой
[`good first issue`](https://github.com/Aetherdz/zylra/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22)
сформулированы так, чтобы первый pull request уместился в один вечер;
[`CONTRIBUTING.md`](CONTRIBUTING.md) перечисляет команды сборки и проверки.

## Участие в разработке

Сообщения об ошибках, идеи и pull request приветствуются; видимые пользователю строки должны
быть на всех шести языках. CI на каждый push и pull request запускает fmt, clippy и тесты
Rust, typecheck/сборку/тесты фронтенда, контраст, i18n fallback и проверки релиза расширения.
См. [`CONTRIBUTING.md`](CONTRIBUTING.md) и [дорожную карту](ROADMAP.md).

## Лицензия

[MIT](LICENSE). Лицензии прямых зависимостей — в
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md); решение о clean-room — в
[`docs/LICENSING.md`](docs/LICENSING.md). Zylra — независимый проект, не связанный с Internet
Download Manager или любым другим менеджером загрузок и не созданный на их основе; все
названия являются товарными знаками своих владельцев.

<div align="center">
  <br />
  <a href="https://zylra.aether-dz.cv/"><img src="docs/readme/zylra-lockup.svg" alt="Zylra" width="240" /></a>
  <br /><br />
  <sub><a href="https://zylra.aether-dz.cv/">zylra.aether-dz.cv</a> · MIT · Создано на Tauri 2, Rust и React 19</sub>
</div>
