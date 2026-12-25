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
  Сегментный движок на Rust. Нативный <code>yt-dlp</code>. Одна тихая очередь на вашем рабочем столе.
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

<img src="docs/screenshots/zylra-downloads-dark.png" alt="Окно загрузок Zylra" width="100%" />

**Коротко.** Zylra сначала читает ссылку: прямые файлы попадают в движок на Rust, который
разбивает их на части до 16 HTTP Range-соединений, а медиастраницы — в нативный конвейер
`yt-dlp`. Оба пути отчитываются в одну очередь SQLite, где рядом с ней есть история с
поиском, встроенный плеер и инструменты для архивов. Tauri 2 + React 19 на системном
webview — без среды Electron, без аккаунта, без телеметрии, под лицензией MIT. Ту же
очередь можно вести из терминала через отдельный `zylra-cli`:
`curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash` в Linux и macOS или
`irm https://zylra.aether-dz.cv/cli/install.ps1 | iex` в Windows PowerShell
([подробнее](#cli)).

## Зачем Zylra

| | |
| --- | --- |
| **До 16 Range-соединений** | Ограниченное зондирование разбивает прямой файл на части; когда воркер завершается раньше других, он забирает половину самой большой оставшейся части, поэтому медленный хвост дробится, а не задерживает очередь. Начинается с четырёх соединений и подстраивается под серверы, которые сопротивляются (429/503, 403, `Retry-After`). |
| **Продолжение, которое себя проверяет** | Части хранят свои смещения в разреженном файле `.part.seg`, который фиксируется только после синхронизации данных. При продолжении проверяются размер, ETag и Last-Modified через `If-Range`; без валидатора Zylra сравнивает последние 64 КиБ и сообщает, что не смогла проверить файл. |
| **Медиастраницы, нативно** | Интеграция `yt-dlp`: пресеты 4K–360p, аудио MP3/M4A/Opus/FLAC/WAV, плейлисты, субтитры, SponsorBlock, обрезка, прокси и лимиты скорости. |
| **Пакеты, буфер обмена, контрольные суммы** | Шаблоны URL `[start-end]` разворачиваются до 200 ссылок. Необязательное наблюдение за буфером обмена (по умолчанию выключено) замечает новую ссылку и предлагает явную кнопку **Add** — никогда не скачивает молча. Необязательная проверка MD5, SHA-1 или SHA-256 помечает завершённые элементы как проверенные. |
| **Очередь, история, плеер, архивы** | Постоянная очередь с повторами, учитывающими хост, история с поиском, плеер с loopback-потоком и кешем перепаковки для MKV/AVI/FLV/WMV/TS, а также потоковые архивы ZIP/7z/tar.gz с необязательными паролями и разбиением. Планирование и лимиты скорости встроены. |
| **Браузер и терминал** | MV3-расширение для Chrome, Edge, Brave, Chromium и Vivaldi (Firefox — как временное дополнение) отправляет ссылки в приложение; отдельный `zylra-cli` управляет очередью из терминала. |
| **Локально и ваше** | Очередь, история и настройки хранятся в одном локальном файле SQLite. Шесть языков интерфейса, включая арабский (RTL), тёмная тема с почти чёрным бирюзовым фоном по умолчанию, коралловым акцентом действия и голубым прогрессом, светлая тема, горячие клавиши и deep links. |

<a id="compare"></a>
## Сравнение Zylra

Zylra не заменяет любой загрузчик. Это настольная очередь для прямых файлов и
медиастраниц — без сессии браузера и папки одноразовых скриптов. Поведение браузеров
и CLI зависит от производителя, версии и настроек; таблица описывает типичные
значения по умолчанию.

| | **Zylra** | **Типичный браузерный загрузчик** | **Обычный `yt-dlp` CLI** |
| --- | --- | --- | --- |
| Интерфейс | Настольное приложение: очередь, история, плеер, настройки | Панель или полка внутри браузера | Терминал |
| Прямые файлы | Сегментный движок, 1–16 Range-соединений, продолжение по частям | Обычно одно соединение; продолжение зависит от браузера и сервера | Не универсальный файловый загрузчик |
| Медиастраницы | Передаёт в `yt-dlp`: пресеты, плейлисты, субтитры, SponsorBlock | Сохраняет ссылку или один поток; контроль форматов различается | Широкий нативный контроль форматов и экстракторов |
| Очередь после перезапуска | На базе SQLite; сохранённые части продолжаются после перезапуска | Обычно привязана к сессии браузера | Ручные скрипты или внешние инструменты |
| Передача из браузера | MV3-расширение через локальный мост | Встроено в браузер | Копирование URL в команду |
| Приватность | Без аккаунта, телеметрии и облачных запросов; файлы остаются локально | Зависит от синхронизации и телеметрии производителя браузера | Локально; сеть зависит от флагов и сайта |
| Платформы | Linux, Windows, macOS | Везде, где работает браузер | Python или отдельный бинарник плюс `ffmpeg` |
| Автоматизация | Пресеты GUI, расширение, `zylra-cli`, deep links | Ограничена поведением браузера | Полностью скриптуется |
| Лицензия | MIT | Зависит от производителя | Unlicense |

## Память: измерено

<img src="docs/readme/memory-comparison.svg" alt="Медианная память (PSS, МиБ): Zylra 0.7.0 против Prism 1.4.3 — 213.9 против 273.2 в простое, 47.7 против 154.6 скрыто в трее, 231.9 против 305.8 при трёх активных загрузках" width="860" />

Релизная сборка Zylra 0.7.0 измерена на той же Linux-виртуальной машине (Xvfb,
программный рендеринг, WebKitGTK 2.52.6); цифры Prism Download Manager 1.4.3 взяты из
неизменённой базовой линии Phase 0 на той же машине. Меньше — лучше. Финальные медианы
релиза 0.7.0 (20 выборок PSS, один прогон): простой 213.85 МиБ, скрыто в трее 47.68 МиБ,
три активных загрузки 231.88 МиБ при загрузке UI 21.4% CPU (Phase 0: 108.8%), 10 000
строк истории 216.69 МиБ против 218.44 МиБ на пустой вкладке (−1.75 МиБ, в пределах шума
прогона), 7z файла 256 МиБ — 240.08 МиБ (−26.7%). Цели дорожной карты −20% в простое и
−30% при активных загрузках не достигнуты (−4.7% и −8.9% к Phase 0); 61% памяти в простое
приходится на процессы рендерера и сети WebKitGTK при программном рендеринге. Релиз
собран с `panic = "unwind"` для изоляции паник воркеров, что увеличивает Linux-бинарник
на 2.28 МБ (+19.0%), см. [`docs/perf/stage4-unwind.md`](docs/perf/stage4-unwind.md).
Методика, разбивка и ограничения — в
[`docs/perf/memory-baseline.md`](docs/perf/memory-baseline.md),
[`docs/perf/stage4-unwind.md`](docs/perf/stage4-unwind.md) и
[`docs/perf/stage3-memory.md`](docs/perf/stage3-memory.md). Часовой прогон на утечки не
измерялся. Отдельный прогон прогресса на debug-сборке (трассировка и проба существуют
только в dev-режиме, поэтому релизный бинарник для него не пересобирался) показал 1.1
пакета обновлений в секунду при трёх активных загрузках; в простое приложение не выдавало
ни одного пакета, и клиент не делал ни одного IPC-запроса опроса
([`docs/perf/phase1-progress.md`](docs/perf/phase1-progress.md)).

## Установка

Установите настольное приложение одной командой (Linux x86_64 AppImage,
macOS Apple silicon DMG, Windows x64):

```bash
# Linux / macOS
curl -fsSL https://zylra.aether-dz.cv/install.sh | bash
# Windows (PowerShell 5+)
irm https://zylra.aether-dz.cv/install.ps1 | iex
```

Скрипт выбирает последний релиз, устанавливает его для текущего пользователя и добавляет
ярлык; параметры описаны в [`docs/install.md`](docs/install.md). Нужен готовый пакет?
Скачайте его из **[GitHub Releases](https://github.com/Aetherdz/zylra/releases/latest)**:

| Платформа | Пакет | Установка |
| --- | --- | --- |
| Debian / Ubuntu | `.deb` | `sudo dpkg -i Zylra_<version>_amd64.deb` |
| Любой Linux | `.AppImage` | `chmod +x Zylra_<version>_<arch>.AppImage && ./Zylra_<version>_<arch>.AppImage` |
| Windows | NSIS `.exe` | Запустите `Zylra_<version>_x64-setup.exe` |
| macOS | `.dmg` | Откройте образ диска и перетащите Zylra в «Программы» |

Каждый релиз также публикует подписанные метаданные обновлений (`latest.json`) и
`SHA256SUMS`, охватывающий пакеты приложения и бинарники `zylra-cli`.
Сайт из [`website/`](website) обслуживается на
[zylra.aether-dz.cv](https://zylra.aether-dz.cv/). Что изменилось в 0.7.0, см. в
[`CHANGELOG.md`](CHANGELOG.md).

<a id="cli"></a>
## Клиент командной строки

`zylra-cli` работает с аутентифицированным loopback-мостом запущенного приложения.
Он устанавливается отдельно от настольного приложения — со своим установщиком и
каталогом (`~/.zylra/bin`; в Windows — `%USERPROFILE%\.zylra\bin`) и не входит в
установщик приложения.

```bash
# Linux / macOS
curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash
# Windows (PowerShell 5+)
irm https://zylra.aether-dz.cv/cli/install.ps1 | iex

zylra-cli add https://example.com/file.zip --checksum <hex>
zylra-cli list
zylra-cli --json status 12
zylra-cli --launch add https://example.com/archive.tar.gz
```

Команды: `add`, `list`, `status`, `pause`, `resume`, `retry`, `remove`, `version`;
глобальные параметры включают `--json`, `--launch`, `--port` и `--app-data`. Настольное
приложение должно быть запущено, если вы не передаёте `--launch`. Параметры установщика,
коды выхода и JSON-контракт описаны в [`docs/cli.md`](docs/cli.md).

<a id="browser-extension"></a>
## Расширение браузера

Откройте Zylra → **Extension** → **Add to browser**. По умолчанию браузерная политика
не записывается: приложение регистрирует локальный мост для одного выбранного
Chromium-браузера (Chrome по умолчанию, Brave — если Chrome отсутствует), готовит
встроенное расширение (1.0.5, нативный хост 1.0.4) в папке данных приложения и
открывает страницу расширений этого браузера для однократного **Load unpacked**.
Отметьте **Force-install policy (advanced)** заранее, если хотите, чтобы приложение
записало системную политику (один раз запросит одобрение администратора); **Remove
policy** удаляет её снова. Путь по умолчанию не требует прав администратора.

Расширение никогда ничего не скачивает и не делает HTTP-запросов: оно проверяет
страницу или видео и отправляет задачу в `zylra-host` через native messaging. Захват
включается по желанию и запрашивает необязательные разрешения на загрузки, cookie и
доступ к хостам только при включении; cookie остаются в памяти приложения на время
задачи, удаляются при кросс-доменных перенаправлениях и никогда не записываются в базу
данных или журналы.

Ручная установка, Firefox, управляемые парки машин, публикация в магазинах и удаление:
[`extension/README.md`](extension/README.md), [`policy/README.md`](policy/README.md),
[`docs/extension/store-submission.md`](docs/extension/store-submission.md),
[`docs/extension/uninstall.md`](docs/extension/uninstall.md).

<a id="how-it-works"></a>
## Архитектура

```mermaid
flowchart LR
  A["Пакет URL<br/>вставка · .txt · drag-and-drop"] --> B{"Маршрутизатор URL"}
  E["Расширение браузера<br/>попап · контекстное меню"] --> H["zylra-host<br/>native messaging"]
  H -->|"локальный сокет / именованный канал"| I["Командный слой приложения"]
  B -->|"прямой HTTP-файл"| C["Сегментный движок Rust<br/>1–16 Range-соединений"]
  B -->|"медиастраница"| D["Нативный yt-dlp<br/>видео + аудио · субтитры"]
  C --> Q[("SQLite<br/>очередь · история · настройки")]
  D --> Q
  I --> Q
  Q --> F["Интерфейс React 19<br/>прогресс · история · плеер"]
  R["zylra-cli"] -->|"loopback POST /rpc"| I
```

| Путь | Ответственность |
| --- | --- |
| `src-tauri/src/idm_engine.rs` | Range-зондирование, планирование сегментов, пул воркеров, продолжение, валидаторы, повторы с учётом сервера |
| `src-tauri/src/ytdlp.rs` | Конвейер `yt-dlp`: форматы, прогресс, плейлисты, субтитры, обновление инструментов |
| `src-tauri/src/downloader.rs`, `commands.rs` | Оркестрация очереди, шаблоны пакетов, контрольные суммы, лимиты параллельности, отмена |
| `src-tauri/src/db.rs`, `progress.rs` | Схема SQLite, миграции, хаб пакетного прогресса, история и настройки |
| `src-tauri/src/bridge.rs`, `ext_bridge.rs`, `ext_install.rs`, `ext_policy.rs` | Loopback RPC и IPC расширения; регистрация хоста и необязательная политика |
| `src-tauri/src/player.rs`, `archive.rs`, `validate.rs` | Range-сервер плеера и перепаковка, потоковые архивы, проверка ввода |
| `extension/`, `native-host/`, `src/`, `website/` | MV3-расширение, `zylra-host`, интерфейс React 19, сайт и живое демо |

<a id="build-from-source"></a>
## Сборка из исходников

```bash
git clone https://github.com/Aetherdz/zylra.git
cd zylra
npm install
npm run build            # type-check + production frontend
npm run tauri build      # bundle for the host OS
node scripts/build-cli.mjs   # optional: build the standalone zylra-cli binary
```

Требования: Rust stable (MSRV 1.77), Node.js 20.19+ или 22.12+ и npm (в CI используется
Node 22), а также системные библиотеки Tauri 2. В Ubuntu 22.04+:

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libsoup-3.0-dev build-essential patchelf
```

`npm run tauri dev` запускает приложение с горячей перезагрузкой. Сайт и встроенное
демо интерфейса собираются командами `cd website && npm ci && cd ..`, затем
`npm run build:site`. Релизные сборки собирают `.deb`/`.AppImage` для Linux, NSIS `.exe`
для Windows и `.dmg` для macOS в `.github/workflows/release.yml`, который также
собирает и прикрепляет `zylra-cli` для Linux, macOS и Windows.

<details>
<summary><strong>Ключ подписи обновлений</strong></summary>

Для сборок нужен закрытый ключ, соответствующий открытому ключу в `src-tauri/tauri.conf.json`:

```bash
export TAURI_SIGNING_PRIVATE_KEY="$PWD/.updater-key"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""
npm run tauri build
```

Сохраните закрытый ключ в секрете репозитория `TAURI_SIGNING_PRIVATE_KEY` для GitHub Actions.
`.updater-key*` игнорируется git.

Подпись кода для Windows и macOS использует необязательные секреты репозитория и
включается автоматически, когда они заданы; список секретов, что нужно приобрести, и
команды проверки — в [`docs/release-signing.md`](docs/release-signing.md).
</details>

## Модель безопасности

- `yt-dlp`, `ffmpeg` и `deno` — внешние инструменты под управлением приложения и никогда
  не поставляются как исходный код. Процессы запускаются с массивом аргументов и без
  строки shell; URL передаются после `--`.
- Принимаются только HTTP(S)-URL; deep links и любой пользовательский ввод проверяются в Rust.
- Расширение никогда не делает HTTP-запросов. Оно связывается с приложением через сокет
  или именованный канал текущего пользователя с токеном `0600` и не запрашивает cookie,
  доступ к вкладкам или `<all_urls>`, если захват из браузера явно не включён.
- Пароли архивов используются только для текущего запроса на добавление и никогда не
  сохраняются в очереди. Существующие файлы никогда не перезаписываются; разбитые архивы
  проверяются перед публикацией.
- Capability Tauri разрешает только окно, диалоги, opener, уведомления, процесс и
  updater — те плагины, которые использует интерфейс; без доступа к плагинам shell и
  filesystem. Обновления приложения приходят только из подписанного updater; журналы
  скрывают cookie, токены и подписанные URL.

## FAQ

<details>
<summary><b>Это действительно бесплатно?</b></summary>

Да. Лицензия MIT, без рекламы, пробного периода, аккаунта и телеметрии. Расширение
общается только с приложением на вашем компьютере.
</details>

<details>
<summary><b>Windows или macOS считает установщик небезопасным.</b></summary>

Установщики подписываются платным сертификатом ОС только когда в репозитории настроены
секреты подписи ([`docs/release-signing.md`](docs/release-signing.md)); иначе они не
подписаны. Каждый релиз собирается GitHub Actions из этого репозитория и содержит
`SHA256SUMS` для проверки файла. В неподписанных сборках macOS при первом запуске может
понадобиться *Системные настройки → Конфиденциальность и безопасность → Всё равно
открыть*.
</details>

<details>
<summary><b>С каких сайтов можно скачивать видео? И нужно ли расширение?</b></summary>

С любого сайта, поддерживаемого [yt-dlp](https://github.com/yt-dlp/yt-dlp), который Zylra
устанавливает и поддерживает в актуальном состоянии вместе с `ffmpeg`. Расширение
необязательно: вставка ссылки в Zylra работает и без него. Пожалуйста, скачивайте только
то содержимое, на загрузку которого у вас есть право.
</details>

## Участие в разработке

Сообщения об ошибках, идеи и pull request приветствуются. Откройте issue с шагами
воспроизведения, платформой и версией Zylra; видимые пользователю строки должны
присутствовать на всех шести языках интерфейса. CI на каждый push и pull request
запускает форматирование Rust, clippy и тесты, проверку типов/сборку/тесты фронтенда,
контраст, i18n fallback и проверки релиза расширения.

## Лицензия

[MIT](LICENSE). Лицензии прямых зависимостей перечислены в
[`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md); решение о clean-room
зафиксировано в [`docs/LICENSING.md`](docs/LICENSING.md).

Zylra — независимый проект, не связанный с Internet Download Manager или любым другим
менеджером загрузок и не созданный на их основе; все названия являются товарными
знаками своих владельцев.

<div align="center">
  <br />
  <a href="https://zylra.aether-dz.cv/"><img src="docs/readme/zylra-lockup.svg" alt="Zylra" width="240" /></a>
  <br /><br />
  <sub><a href="https://zylra.aether-dz.cv/">zylra.aether-dz.cv</a> · MIT · Создано на Tauri 2, Rust и React 19</sub>
</div>
