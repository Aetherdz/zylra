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
  <strong>Каждая загрузка продумана.</strong><br />
  Локальная студия загрузок: прямые файлы через до 32 соединений Rust, медиастраницы через
  нативный <code>yt-dlp</code>, одна очередь SQLite на вашем собственном диске.
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.ru.md">Русский</a>
</p>

<p align="center">
  <a href="https://github.com/Aetherdz/zylra/releases/latest"><b>Скачать</b></a> ·
  <a href="https://zylra.aether-dz.cv/"><b>Сайт</b></a> ·
  <a href="https://zylra.aether-dz.cv/#app"><b>Живое демо</b></a> ·
  <a href="#compare">Сравнение</a> ·
  <a href="#cli">CLI</a> ·
  <a href="#build-from-source">Сборка из исходников</a>
</p>

<p align="center">
  <sub><b>32</b> параллельных соединения · <b>2</b> движка, одна очередь · <b>6</b> языков интерфейса · <b>0</b> аккаунтов и телеметрии · <b>MIT</b></sub>
</p>

<img src="docs/readme/demo.gif" alt="Загрузка из браузера передаётся в Zylra, где файл скачивается с автоматическим числом соединений до 32" width="100%" />

<p align="center">
  <sub>Передача из браузера попадает в очередь Zylra; сегментный движок по ходу загрузки наращивает число соединений до 32.</sub>
</p>

**Коротко.** Zylra собирает прямые файлы и медиастраницы в одну локальную очередь. Прямые
ссылки идут через сегментный движок на Rust с возобновляемыми частями, медиастраницы — через
нативный `yt-dlp`. Tauri 2 + React 19 на системном webview, история в SQLite, встроенный
плеер, архивы, шесть языков интерфейса, лицензия MIT. Без аккаунта и телеметрии. Отдельный
`zylra-cli` (`zy`) управляет той же очередью из терминала.

<details>
<summary><b>Содержание</b></summary>

- [Что нового в 1.0.1](#whats-new)
- [Что умеет](#features)
- [Внутри приложения](#screenshots)
- [Установка](#install)
- [Клиент командной строки](#cli)
- [Расширение браузера](#browser-extension)
- [Как всё связано](#architecture)
- [Бенчмарки](#benchmarks)
- [Сравнение Zylra](#compare)
- [Модель безопасности](#security)
- [Сборка из исходников](#build-from-source)
- [FAQ](#faq)
- [Дорожная карта](#roadmap)
- [Участие в разработке](#contributing)
- [Лицензия](#license)

</details>

<a id="whats-new"></a>
## Что нового в 1.0.1

**1.0.1 — первый патч в линейке 1.0**:

- **Одна кнопка языка.** В боковой панели было два элемента, открывавших одно меню языка
  (значок глобуса и языковая пилюля); кнопка с глобусом удалена, осталась подписанная
  пилюля.
- **Бенчмарки до 32 соединений.** Свип фрагментов медиа теперь измеряет 4, 8, 16 и 32
  параллельных фрагмента на том же ограниченном фикстуре: 1,54 с при 4,48 МиБ/с на 32
  фрагментах, в 4,08 раза быстрее четырёх. Настоящий движок также перемерян на файле 1 ГиБ:
  57,94 МБ/с на 32 соединениях, в 6,9 раза быстрее четырёх, хеш результата совпал. График,
  JSON с доказательствами и цифры на сайте обновлены.
- **Уборка репозитория.** Удалён посторонний файл `PONYTAIL-DEBT.md`, добавленный в
  пул-реквесте участника.

**1.0.0 — первый стабильный релиз**, объединяющий линейку 0.9 в одну поддерживаемую сборку для
Linux, Windows и macOS:

- **Автоматические соединения до 32.** Прямые файлы наращивают число параллельных HTTP Range-соединений
  с четырёх до 32 и снижают его для каждого хоста; ручной диапазон 1–32 остаётся доступен.
- **Терминал на той же очереди.** `zylra-cli` (`zy`) добавляет режим URL, вывод `--json` и
  `zy ext` для настройки браузера одной командой.
- **Установщики в одну строку.** `install.sh` и `install.ps1` для приложения; парные скрипты для
  CLI; артефакты `.deb`, `.AppImage`, NSIS `.exe` и macOS Apple-silicon `.dmg` в
  [GitHub Releases](https://github.com/Aetherdz/zylra/releases/latest).
- **Адаптивное воспроизведение.** Встроенный HTML5-плеер потоково воспроизводит H.264 до 1080p с
  диска и один раз подготавливает более высокие разрешения.
- **Задел для релиза и сообщества.** Подготовлены манифесты winget, Homebrew и AUR
  (не опубликованы; [`docs/packages.md`](docs/packages.md)), [`ROADMAP.md`](ROADMAP.md),
  [`CONTRIBUTING.md`](CONTRIBUTING.md), шаблоны issue и демо выше. Полные подробности —
  в [`CHANGELOG.md`](CHANGELOG.md).

<a id="features"></a>
## Что умеет

<table>
  <tr>
    <td width="50%" valign="top">
      <b>Сегментные загрузки</b><br />
      Автоматические 1–32 HTTP Range-соединения: авто растёт до 32 и снижает число под ограничения хоста. Ограниченное зондирование, продолжение через <code>If-Range</code> и повторы с учётом хоста.
    </td>
    <td width="50%" valign="top">
      <b>Медиастраницы</b><br />
      Нативный <code>yt-dlp</code> с пресетами 4K–360p, аудиоформатами, плейлистами, субтитрами, SponsorBlock, обрезкой, прокси и лимитами скорости. Zylra устанавливает его вместе с <code>ffmpeg</code> и <code>deno</code> и держит их в актуальном состоянии.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <b>Очередь и архивы</b><br />
      Постоянная очередь SQLite, история с поиском, отслеживание буфера обмена (выключено по умолчанию), контрольные суммы, потоковые архивы ZIP/7z/tar.gz, планирование и лимиты скорости.
    </td>
    <td width="50%" valign="top">
      <b>Плеер</b><br />
      Встроенный HTML5-плеер для скачанных аудио и видео: субтитры, скорость, громкость, адаптивное воспроизведение до 1080p и запасное открытие в плеере по умолчанию.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <b>Браузер и терминал</b><br />
      MV3-расширение для Chrome, Edge, Brave, Opera и Vivaldi (Firefox — как временное дополнение) и <code>zylra-cli</code> (<code>zy</code>) на той же очереди.
    </td>
    <td width="50%" valign="top">
      <b>Локально по умолчанию</b><br />
      Один локальный файл SQLite, шесть языков интерфейса включая арабский (RTL), тёмная и светлая темы, горячие клавиши. Без аккаунта и телеметрии.
    </td>
  </tr>
</table>

<a id="screenshots"></a>
## Внутри приложения

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/screenshots/zylra-downloads-dark.png"><img src="docs/screenshots/zylra-downloads-dark.png" alt="Экран «Загрузки» Zylra: поле добавления загрузок над очередью с двумя активными загрузками и одним файлом в очереди, рядом — панель хранилища и прогресса" width="100%" /></a>
      <sub><b>Загрузки</b> — одно поле, одна очередь; хранилище, скорость и прогресс в боковой панели.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/screenshots/zylra-history.png"><img src="docs/screenshots/zylra-history.png" alt="Экран «История» Zylra: список завершённых загрузок с поиском и действиями «открыть», «показать в папке», «копировать ссылку», «файл» и «удалить»" width="100%" /></a>
      <sub><b>История</b> — каждый завершённый файл, с поиском и действиями «открыть», «показать» и «копировать ссылку».</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/screenshots/zylra-settings.png"><img src="docs/screenshots/zylra-settings.png" alt="Экран «Настройки» Zylra: внешний вид, язык, папка загрузок и параметры поведения в простом и расширенном режимах" width="100%" /></a>
      <sub><b>Настройки</b> — тема, шесть языков, папки и фоновое поведение в простом и расширенном режимах.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/screenshots/zylra-downloads-rtl.png"><img src="docs/screenshots/zylra-downloads-rtl.png" alt="Экран «Загрузки» Zylra на арабском, зеркально отражённый справа налево, с той же очередью, панелью хранилища и действиями" width="100%" /></a>
      <sub><b>Арабский, справа налево</b> — та же очередь в зеркальном отражении, один из шести языков интерфейса.</sub>
    </td>
  </tr>
</table>

<a id="install"></a>
## Установка

Одна команда устанавливает последнюю версию настольного приложения для текущего пользователя и
добавляет ярлык (Linux x86_64 AppImage, macOS Apple-silicon DMG, Windows x64):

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
| macOS (Apple silicon) | `.dmg` | Откройте образ диска и перетащите Zylra в «Программы» |

Настольных сборок для macOS Intel и Linux ARM в релизе 1.0.1 нет; при этом CLI выпускается и для
Linux aarch64, и для macOS Intel. Манифесты winget, Homebrew и AUR подготовлены
в `packaging/` и пока не опубликованы — см. [`docs/packages.md`](docs/packages.md).

<a id="cli"></a>
## Клиент командной строки

`zylra-cli` (короткое имя `zy`) управляет той же очередью из терминала. Его можно установить
отдельно — настольное приложение заранее не требуется:

```bash
# Linux / macOS standalone CLI installer (~/.zylra/bin)
curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash
# Windows (PowerShell 5+)
irm https://zylra.aether-dz.cv/cli/install.ps1 | iex
```

`.deb` и установщик Windows также включают `zy`; на macOS и в AppImage используйте скрипт
выше. Скрипт никогда не перезаписывает другой `zy` и поддерживает `--uninstall` /
`-Uninstall`. Режим URL сам запускает настольное приложение скрыто, если оно не запущено:

```bash
zy https://example.com/file.zip      # add and follow progress
zy -b https://example.com/file.zip   # add without following
zy -f links.txt                      # one URL per line (# comments skipped)
zy --json https://example.com/file.zip
zy ext [--browser Brave]             # set up the browser extension
```

Классические команды (`add`, `list`, `status`, `pause`, `resume`, `retry`, `remove`, `version`)
сохраняют прежние вывод, JSON и коды выхода и по-прежнему требуют запущенное приложение
(`--launch` запускает его). Параметры установщика, коды выхода и JSON-контракт — в
[`docs/cli.md`](docs/cli.md).

<a id="browser-extension"></a>
## Расширение браузера

Запустите `zy ext [--browser NAME]` (или **Extension** → **Add to browser** в приложении). Порт,
токен, код сопряжения и права администратора не нужны: приложение регистрирует нативный хост
обмена сообщениями для одного Chromium-браузера, готовит встроенное расширение (1.0.6, хост
1.0.5) и открывает страницу расширений этого браузера для однократного **Load unpacked**
(включите **Developer mode**, нажмите **Load unpacked**, вставьте скопированный в буфер обмена
путь). Необязательный пункт **Force-install policy (advanced)** в приложении вместо этого
записывает системную политику. Расширение никогда ничего не скачивает и не делает HTTP-запросов.

Ручная установка, Firefox, управляемые парки и удаление: [`extension/README.md`](extension/README.md),
[`policy/README.md`](policy/README.md), [`docs/extension/uninstall.md`](docs/extension/uninstall.md).

<a id="architecture"></a>
## Как всё связано

<img src="docs/readme/zylra-architecture.svg" alt="Архитектура Zylra: расширение браузера взаимодействует с приложением через zylra-host по native messaging и сокету текущего пользователя; zylra-cli использует аутентифицированный loopback-мост; приложение проверяет каждую ссылку и направляет прямые файлы в сегментный движок на Rust, а медиастраницы — в нативный yt-dlp, и всё записывается в одну очередь SQLite" width="100%" />

| Часть | Задача |
| --- | --- |
| Расширение браузера (MV3) | Передаёт выбранную вами страницу или ссылку. Никогда ничего не скачивает и не делает HTTP-запросов. |
| `zylra-host` | Мост native messaging между браузером и приложением; JSON с фреймингом через сокет или именованный канал текущего пользователя, запускает приложение при необходимости, никогда не разбирает URL. |
| `zylra-cli` (`zy`) | Терминальный клиент на аутентифицированном loopback-мосте приложения (`127.0.0.1`, bearer-токен); единственной очередью и движком по-прежнему владеет приложение. |
| Слой команд | Проверяет ввод HTTP(S) и сопоставляет намерения расширения с пресетами. |
| Сегментный движок на Rust | Зондирует, режет и скачивает прямые файлы по 1–32 Range-соединениям с продолжением через `If-Range` и повторами с учётом хоста. |
| Нативный конвейер `yt-dlp` | Разбирает медиастраницы, форматы, плейлисты и субтитры; `ffmpeg` склеивает и перепаковывает, `deno` выполняет JavaScript-задачи yt-dlp. |
| SQLite + React 19 UI | Одна локальная база для очереди, истории и настроек; интерфейс на системном webview показывает очередь, историю и плеер. |

<a id="benchmarks"></a>
## Бенчмарки

Все цифры ниже — опубликованные измерения на одной Linux-виртуальной машине со ссылками на
исходный JSON и заметки о методе: память на релизной сборке **0.7.0**, медиафрагменты
перемеряны на **1.0.1**.

### Медиафрагменты

<img src="docs/readme/ytdlp-fragments.svg" alt="Параллельные фрагменты yt-dlp на канале с ограничением: 4 фрагмента — 6.29 с при 1.10 МиБ/с, 8 фрагментов — 3.50 с при 1.98 МиБ/с, 16 фрагментов — 2.06 с при 3.36 МиБ/с, 32 фрагмента — 1.54 с при 4.48 МиБ/с" width="860" />

`yt-dlp --concurrent-fragments` на 40-секундном HLS-фикстуре с ограничением скорости: 1.10 МиБ/с при 4
фрагментах, 1.98 при 8, 3.36 при 16 и 4.48 при 32 (в 4,08 раза быстрее, чем при 4). Измерено на
1.0.1 с yt-dlp 2026.12.12, три повтора на значение, 12/12 прогонов успешно. Ограничения:
[`docs/perf/stage3-memory.md`](docs/perf/stage3-memory.md) §2.

<a id="memory"></a>
### Память

<img src="docs/readme/memory-comparison.svg" alt="Медианная память (PSS, МиБ): Zylra 0.7.0 против Prism 1.4.3 — 213.9 против 273.2 в простое, 47.7 против 154.6 скрыто в трее, 231.9 против 305.8 при трёх активных загрузках" width="860" />

Медианный PSS на одной Linux-виртуальной машине (Xvfb, программный рендеринг, WebKitGTK 2.52.6):
213.9 МиБ в простое против 273.2 у Prism 1.4.3 (−21.7%), 47.7 против 154.6 скрыто в трее (−69.2%),
231.9 против 305.8 при трёх загрузках (−24.2%). Источники и оговорки:
[`docs/perf/release-0.7.0-memory.json`](docs/perf/release-0.7.0-memory.json),
[`docs/perf/stage4-unwind.md`](docs/perf/stage4-unwind.md),
[`docs/perf/memory-baseline.md`](docs/perf/memory-baseline.md).

### Прямые соединения движка

`bench/engine-bench` собирает настоящий `idm_engine.rs` без Tauri. Файл 1 ГиБ через
`bench/server.py` с 2 МиБ/с на соединение и добавленными 80 мс задержки: 8,38 МБ/с на 4
соединениях, 16,69 на 8, 32,73 на 16 и 57,94 на 32 (в 6,9 раза быстрее, чем на 4; 86% от
суммарного потолка 67,11 МБ/с); все четыре прогона совпали с SHA-256 исходника. Метод и
строки: [`docs/perf/engine-connections-1.0.1.json`](docs/perf/engine-connections-1.0.1.json).

<a id="compare"></a>
## Сравнение Zylra

| | **Zylra** | **Типичный загрузчик браузера** | **Обычный `yt-dlp` CLI** |
| --- | --- | --- | --- |
| Интерфейс | Настольное приложение: очередь, история, плеер | Панель или полка в браузере | Терминал |
| Прямые файлы | Сегментный движок, авто 1–32 Range-соединения | Обычно одно соединение | Не универсальный загрузчик |
| Медиастраницы | `yt-dlp`: пресеты, плейлисты, субтитры | Сохраняет ссылку или один поток | Широкий контроль форматов |
| После перезапуска | Очередь SQLite с возобновляемыми частями | Привязана к сессии браузера | Ручные скрипты |
| Передача из браузера | MV3-расширение через локальный мост | Встроено | Копирование URL |
| Приватность | Без аккаунта, телеметрии и облачной синхронизации | Зависит от браузера | Локально; зависит от флагов и сайта |
| Лицензия | MIT | Различается | Unlicense |

<a id="security"></a>
## Модель безопасности

- Только HTTP(S)-URL; любой пользовательский ввод проверяется в Rust. `yt-dlp`, `ffmpeg` и
  `deno` запускаются с массивом аргументов и без shell-строки.
- Расширение не делает HTTP-запросов и связывается с приложением через сокет или именованный
  канал текущего пользователя с токеном `0600`. Пароли архивов никогда не сохраняются.
- Capability Tauri разрешает только плагины окна, диалогов, opener, уведомлений, процесса и
  updater, которые использует интерфейс — без shell-плагина и без прямого доступа
  к файловой системе из webview. Журналы скрывают cookie, токены и подписанные URL.

О найденных уязвимостях сообщайте приватно через [`SECURITY.md`](SECURITY.md).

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

Нужны Rust stable (MSRV 1.77), Node.js 20.19+ или 22.12+ и системные библиотеки Tauri 2. На
Ubuntu 22.04+:

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libsoup-3.0-dev build-essential patchelf
```

`npm run tauri dev` запускает с горячей перезагрузкой. Сайт и демо собираются командами
`cd website && npm ci && cd ..`, затем `npm run build:site`. Релизные сборки (`.deb`/`.AppImage`,
NSIS `.exe`, `.dmg`) — в `.github/workflows/release.yml`; ключи подписи обновлений и ОС
описаны в [`docs/release-signing.md`](docs/release-signing.md). Полный набор проверок — в
[`CONTRIBUTING.md`](CONTRIBUTING.md).

<a id="faq"></a>
## FAQ

<details>
<summary><b>Это действительно бесплатно? Нужно ли расширение?</b></summary>

Да: MIT, без рекламы, пробного периода, аккаунта и телеметрии. Расширение необязательно —
вставка ссылки в Zylra работает и без него. Скачивайте только тот контент, на который у вас есть право.
</details>

<details>
<summary><b>Загрузка правда продолжится, если закрыть приложение посреди скачивания?</b></summary>

Да. Каждая часть файла сохраняет своё место на диске, а очередь живёт в локальном файле SQLite;
при следующем открытии приложение продолжает с последнего записанного байта, проверяя его через `If-Range`.
</details>

<details>
<summary><b>Windows или macOS считает установщик небезопасным.</b></summary>

Установщики подписываются только когда в репозитории настроены секреты подписи кода
([`docs/release-signing.md`](docs/release-signing.md)); иначе они не подписаны и поставляются с
`SHA256SUMS`. В неподписанных сборках macOS при первом запуске используйте *Системные настройки → Конфиденциальность и безопасность → Всё равно открыть*.
</details>

<details>
<summary><b>С каких сайтов можно скачивать видео?</b></summary>

С любого сайта, поддерживаемого [yt-dlp](https://github.com/yt-dlp/yt-dlp), который Zylra
устанавливает и поддерживает в актуальном состоянии вместе с `ffmpeg`.
</details>

<details>
<summary><b>Есть ли пакет для winget, Homebrew или AUR?</b></summary>

Пока нет. Манифесты подготовлены в `packaging/`, но не опубликованы; до тех пор используйте
установщики в одну строку или релизные артефакты. Статус: [`docs/packages.md`](docs/packages.md).
</details>

<details>
<summary><b>Загружает ли Zylra что-нибудь куда-нибудь?</b></summary>

Загрузки идут с исходного сервера прямо на ваш диск. Нет ни аккаунта, ни телеметрии, ни облачной
синхронизации; проверка обновлений обращается к GitHub Releases и её можно отключить в настройках.
</details>

<a id="roadmap"></a>
## Дорожная карта

Zylra 1.0.1 — текущий стабильный релиз настольного приложения. Ближайшая работа отслеживается в
[`ROADMAP.md`](ROADMAP.md): подготовленные пакетные каналы, подписанные установщики, удобство
работы с плейлистами и пакетными загрузками, улучшения плеера, доступность и переводы. Задачи с
меткой
[`good first issue`](https://github.com/Aetherdz/zylra/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22)
сформулированы так, чтобы первый pull request уместился за один сеанс; [`CONTRIBUTING.md`](CONTRIBUTING.md)
перечисляет команды сборки и проверки.

<a id="contributing"></a>
## Участие в разработке

Сообщения об ошибках, идеи и pull request приветствуются; видимые пользователю строки должны
быть на всех шести языках интерфейса. CI на каждый push и pull request запускает fmt, clippy и
тесты Rust, typecheck/сборку/тесты фронтенда, контраст, i18n fallback и проверки релиза
расширения. См. [`CONTRIBUTING.md`](CONTRIBUTING.md) и [дорожную карту](ROADMAP.md).

<a id="license"></a>
## Лицензия

[MIT](LICENSE). Лицензии прямых зависимостей — в
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md); решение о clean-room — в
[`docs/LICENSING.md`](docs/LICENSING.md). Zylra — независимый проект, не связанный с Internet
Download Manager или любым другим менеджером загрузок и не созданный на их основе; все
названия являются товарными знаками своих владельцев.

<div align="center">
  <br />
  <a href="https://zylra.aether-dz.cv/"><img src="docs/readme/zylra-mark.svg" alt="Zylra" width="44" /></a>
  <br /><br />
  <sub><a href="https://zylra.aether-dz.cv/">zylra.aether-dz.cv</a> · MIT · Создано на Tauri 2, Rust и React 19</sub>
</div>
