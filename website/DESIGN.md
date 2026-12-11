# Zylra site — Patina Ledger

Quiet mineral spec sheet: stone background, near-black ink, one verdigris
signal, flat planes divided by hairlines instead of cards.

Brass/cream ("warm luxury") is rejected. So is tech blue, startup purple,
glassmorphism, icon-tile card grids, fake screenshots.

## Three shapes only

1. One full-bleed dark plane: the hero release plate.
2. Hanging spec rows: numeral in the margin, title and body on one baseline,
   hairline above, none below.
3. Schematic figures drawn in CSS inside a hairline panel, captioned like a
   manual figure. `aria-hidden`, the prose carries the meaning.

No shadows, no glows, no gradients, no second dark band.

## Palette

Light (default)

| token | hex | use |
|---|---|---|
| `--bg` | `#F1F0E9` | page |
| `--surface` | `#FAFAF5` | panels, command strip, open FAQ |
| `--ink` | `#141812` | body, headings |
| `--ink-2` | `#565C4E` | muted body, captions, nav |
| `--line` | `#C9CCBB` | hairlines |
| `--line-strong` | `#AEB3A1` | control borders |
| `--accent` | `#0E5C4A` | folios, active rule, links, focus |
| `--accent-soft` | `#DDE9E2` | selection, soft fills |
| `--plate` | `#10150F` | hero plate |
| `--plate-ink` | `#F0F2E9` | text on plate |
| `--plate-muted` | `#A6AD9D` | meta on plate |
| `--plate-line` | `#2B322B` | rules on plate |

Dark

| token | hex |
|---|---|
| `--bg` | `#0E1210` |
| `--surface` | `#151A16` |
| `--ink` | `#EDEFE7` |
| `--ink-2` | `#A0A797` |
| `--line` | `#262D27` |
| `--line-strong` | `#3A4239` |
| `--accent` | `#7FC7B2` |
| `--accent-soft` | `#1B2A24` |
| `--plate` | `#1A211B` |
| `--plate-ink` | `#F2F4EC` |
| `--plate-muted` | `#AAB2A2` |
| `--plate-line` | `#343C34` |

Contrast (measured): body/bg 16.0 light, 16.1 dark; muted/bg 6.1/7.5;
accent/bg 7.0/9.2. All pass AA.

`<meta name="theme-color">` = `#F1F0E9`, dark variant `#0E1210`.

## Type

One family for Latin and Arabic: **IBM Plex Sans Arabic** (already in
`/public/fonts`). Mono: **JetBrains Mono**, only for version strings,
`SHA256SUMS`, filenames, paths, the one install command.

| size | lh | tracking | weight | use |
|---|---|---|---|---|
| 12 | 1.45 | +0.01em | 400 | folios, captions, plate meta |
| 13 | 1.5 | 0 | 400/500 | notes, matrix labels |
| 15 | 1.6 | 0 | 400 | step bodies, FAQ answers |
| 17 | 1.65 | -0.005em | 400 | default body |
| 22 | 1.3 | -0.015em | 500/600 | row titles, FAQ questions |
| 28 | 1.15 | -0.02em | 600 | plate version, sub-heads |
| 44 | 1.04 | -0.03em | 600 | section h2 |
| 64 | 0.98 | -0.035em | 600 | h1 |

Aliases: h1 `clamp(2.75rem, 6vw, 4rem)`, h2 `clamp(1.75rem, 3.2vw, 2.75rem)`.
Body base 17px. Measures: h1 11ch, h2 20ch, lead 46ch, body 68ch, FAQ 72ch.

Arabic:

```css
html[dir="rtl"] body { line-height: 1.9; }
html[dir="rtl"] :where(h1,h2,h3,h4,p,a,span,button,li,summary,strong) {
  letter-spacing: normal; text-transform: none;
}
html[dir="rtl"] h1 { font-size: clamp(2.4rem, 5.2vw, 3.4rem); line-height: 1.3; max-width: 16ch; }
html[dir="rtl"] h2 { line-height: 1.4; }
html[dir="rtl"] h3 { line-height: 1.5; }
html[dir="rtl"] p, html[dir="rtl"] li { line-height: 1.9; }
```

Logical properties everywhere (`margin-inline`, `padding-inline`,
`inset-inline`) so the grid mirrors. Paths, commands, filenames and versions
keep `dir="ltr"` and `unicode-bidi: isolate`.

### Font loading

Copy from `/public/fonts` into `website/src/fonts/`: IBM Plex Sans Arabic
400/500/600 × arabic + latin-ext + latin (9 files), JetBrains Mono 400
latin-ext + latin (2 files). Declare `@font-face` with relative URLs
(`./fonts/...`) so Vite fingerprints them for both `/` and `/zylra/`.
Remove the Google Fonts preconnect/link from `index.html`.

## Layout

```
--container: 1152px; --gutter: clamp(20px, 4vw, 48px); --grid-gap: 24px;
--header-h: 64px;
--space-1..10: 4 8 12 16 24 32 48 64 96 128px;
--r: 0; --r-control: 2px;
```

12 columns ≥1040px (text in 5–7 columns, never 12), 6 columns 760–1040,
4 columns ≤760, gutter 20 and full-width buttons ≤520.

Hero padding `72px 0 104px`. Section `padding-block` 96 / 64 / 48.
Section head → body 48/40. Between figures 64. Row padding `28px 0`.
Footer `64px 0 32px`. Header sticky 64, `scroll-padding-top: 80px`.
Only the section folio + heading column is sticky (desktop).

Cliché → replacement: 3–4 cards → hanging spec rows; rounded tiles → the one
hero plate with a 2px accent top edge; side-by-side screenshot cards →
alternating prose/schematic blocks; pill buttons → text links with a 1px
accent underline plus one square ink button per view; boxed FAQ → full-width
`<details>` rows with a hanging numeral and a `+` glyph; footer cards → a
colophon with an oversized clipped wordmark.

## Sections, in order

Anchors preserved: `#top #how #app #extension #download #faq`.
`SECTION_IDS` nav order `how, app, extension, faq` unchanged.
`useRelease`, `pickAsset`, `listPlatformAssets`, `extensionAssets`, `BASE`,
`DEMO`, checksum and release URLs, version `0.5.3`, install commands: keep.

### Header

Sticky 64px, `--bg`, no shadow, 1px `--line` bottom only after 8px scroll.
Brand glyph 20px `--accent` + wordmark 17px/600. Nav 13px `--ink-2`, active
`--ink` with 1px `--accent` underline offset 8px. Theme button 40×40 with
1px `--line-strong`. Language `EN │ ع` plain with divider. Primary
"Download" is text + 14px glyph, not a filled pill. ≤760: nav hidden.

### Hero `#top`

Asymmetric 7/5. Release plate in columns 8–12, flush to the right viewport
edge ≥1240px (`margin-inline-end: calc(50% - 50vw)`), inner
`padding-inline-end: var(--gutter)`. Signature: 2px full-bleed progress rail
under the header, hairline track, 62% `--accent`, 6×6 `--ink` head.

```
eyebrow:  Desktop app · Linux, Windows, macOS
h1:       Every link.
          One queue.
lead:     Zylra is a download manager for your computer. It fetches big files
          over several connections, resumes where it stopped, and keeps every
          download in one list. No account, no cloud.
primary:  Download for {platform}
secondary:Add to browser →
note:     Installers and checksums are published on GitHub Releases.
plate:    Current release / v0.5.3 / Linux — .deb, AppImage / Windows — .exe /
          macOS — .dmg / SHA-256 with every release / SHA256SUMS /
          Source on GitHub / MIT · free to use
```

Primary button 46px high, `--ink` fill, `--bg` text, square, 2px `--accent`
edge on the inline-start that grows to full width on hover (180ms).

### Benefits `#how`

Folio `01 · How it works`. H2 in columns 2–7, subline 8–12 (aligned to
column start, not centered). Full-width hairline before the first row.
Each row: numeral 22px `--accent` tabular, title 22px, body 17px `--ink-2`
max 60ch, hairline above only.

```
label:   01 · How it works
h2:      What it does, without the pitch.
subline: Four things you will notice on the first large file.

01 Big files stop crawling. — A direct file is fetched over up to sixteen
   connections at once, so a slow server no longer means a slow afternoon.
02 One queue for everything. — Paste a link, import a list, or drop links on
   the window. They join the same queue, in the order you added them.
03 Resume is real. — Each part of a file keeps its place on disk. Close the
   app mid-transfer and it continues from the last byte it wrote, not zero.
04 Your disk is the cloud. — The queue, history and settings live in one
   local database. No account, no sync, no telemetry.
```

### Surfaces `#app`

Three figures, text 5 cols / schematic 7 cols, side alternates. Schematics are
DOM, hairline-bounded on `--surface`, radius 0, no window chrome, no fake URL
bars, `aria-hidden`.

```
label:   02 · The app
h2:      Three screens. Nothing to learn.
subline: The first download is the tutorial.

Fig. 1 — The queue
Every download in one list, in order. Each row shows the name, where it is
going, how far along it is and how fast it is moving. Finished rows stay put,
with open, reveal and play.

Fig. 2 — The browser button
On a page with a file or video, press Zylra. The popup shows what that page
offers and waits for you. It never starts a download on its own.

Fig. 3 — The whole page
Some pages keep a dozen files behind a dozen links. The page tool lists every
file and video it can see, with size and type. Tick what you want and send it
to the queue in one go. It reads only the tab you opened it on.

live:    Open the real interface in your browser →
```

Queue schematic: rows 14/16px, 1px `--line` between, 2px track, `--accent`
fill, tabular speeds, fills from inline-start.

Popup schematic: 300px hairline sheet, 2px `--accent` top edge, square
corners, "ON THIS PAGE", title, "1080p · 412 MB", "Send to Zylra" button,
caption "reads only this tab · never starts alone".

Grabber schematic: hairline table, 12–13px rows, accent checkbox squares,
four files, "3 selected" + "Add to queue".

### Extension `#extension`

Procedure 1–7 (numbered 01–04, 22px titles, 15px bodies), build matrix 8–12
as a hairline table. No dark band.

```
label:    03 · Extension
h2:       A button, not a second downloader.
subline:  The extension finds the link and hands it to Zylra on your computer.
          It never downloads anything itself.

matrix:   Chromium — Chrome, Edge, Brave, Opera, Vivaldi — Chromium zip ↓
          Firefox — Firefox — Firefox zip ↓
          Safari — Not supported. The desktop app still runs on macOS. — —
note:     Opera always takes the zip. Firefox keeps a temporary add-on only
          until the browser closes.

01 Install the desktop app first. — The extension has nothing to talk to
   until Zylra is installed. Take the package for your system above, then
   come back.
02 Download the zip for your browser. — The Chromium zip covers Chrome, Edge,
   Brave, Opera and Vivaldi. Firefox takes its own file. Both are hosted here
   — no store, no review queue.
03 Load it in a Chromium browser. — Unzip the build. Open your browser's
   extensions page, turn on Developer mode, choose Load unpacked, and select
   the folder. chrome://extensions · edge://extensions · brave://extensions ·
   opera://extensions · vivaldi://extensions
04 Load it in Firefox. — Unzip the build. Open the debugging page, choose Load
   Temporary Add-on, and pick manifest.json inside the folder. Firefox keeps
   it until the browser closes, so load it again after a restart.
   about:debugging#/runtime/this-firefox

managed h3:   More than one machine.
managed body: A small script installs the app, registers the extension and
              approves it, so nobody has to load it by hand.
managed note: Asks for your password once on Linux and macOS. No administrator
              rights on Windows.
tabs:         Linux · Windows · macOS     button: Copy / Copied
```

### Download `#download`

```
label:    04 · Download
h2:       Download Zylra   v0.5.3        (version mono, 0.62em, --ink-2)
subline:  Installers for all three systems come from the same source. If the
          page guessed wrong, choose a package below.
primary:  Download for {platform}
secondary:All releases →
note:     Checksums are published with every release. Check the file before
          you install.   SHA256SUMS
rows:     Windows · macOS · Linux AppImage · Linux deb — live asset names
```

Rows are `4fr / 7fr`: label 15px, live `asset.name` 13px mono right-aligned,
hairline above each and below the last.

### FAQ `#faq`

Native `<details>`. Full-width rows `[40px numeral][question][24px +]`,
answer at the question column, max 72ch, 15px. `+` rotates 45° and turns
`--accent`; only the open answer may sit on `--surface`. Numerals 01–08 at
12px `--accent` tabular.

```
label:    05 · Questions
h2:       Questions, answered plainly.
subline:  If yours is missing, the issues are open on GitHub.

01 What does Zylra cost? — Nothing. It is open source under the MIT license,
   with no account, no trial and no paid tier.
02 Where do my links and downloads go? — They stay on your computer. Downloads
   go from the website to your disk, and the queue, history and settings sit
   in one local folder. There is no sync and no analytics.
03 Can I close the app during a download? — Yes. Each part of the file keeps
   its place on disk, and the next launch continues from there.
04 What can I download? — Any file you have a link for, however large. On
   video pages you can pick the quality you want, and save audio, playlists or
   subtitles when they are offered.
05 Which systems are supported? — Linux as .deb and AppImage, Windows as an
   installer, and macOS as a DMG. All three are built from the same source.
06 Do I need the browser extension? — No. Paste a link into the app and it
   downloads. The extension saves you the copy and paste and lets you choose
   from what a page offers.
07 How do I install the extension without a store? — Download the zip for your
   browser, unzip it, and load the folder from the browser's extensions page.
   Chromium browsers take the Chromium build; Firefox takes its own.
08 Does it work in Safari? — No. The extension is built for Chromium and
   Firefox. The desktop app still runs on macOS, so you can paste a link into it.
```

### Footer

1px `--line` top; brand 1–5 with tagline and source link; lists at 7–9,
10–11, 12; bottom meta row; clipped `aria-hidden` "Zylra" at 96px in `--line`.

```
tagline:  A download manager that runs on your computer. English and Arabic.
Product:  How it works · The app · Extension · Download
Resources:Documentation · Releases · License · Issues
Install:  Linux · Windows · macOS
bottom:   © 2026 Zylra · Built with Tauri, Rust and React.
          Version v0.5.3   SHA256SUMS
```

Keep the existing `ar` dictionary for steps, FAQ, download notes and footer.
Replace only the changed headlines and the hero, in plain Arabic (no محرك,
بروتوكول, MV3, checksum, native messaging):

```
eyebrow:  تطبيق لسطح المكتب · لينكس وويندوز وماك
h1:       كل رابط.
          قائمة واحدة.
lead:     زيلرا مدير تنزيلات يعمل على حاسوبك. ينزّل الملفات الكبيرة على أجزاء،
          ويكمل من حيث توقف، ويحفظ كل تنزيل في قائمة واحدة. بلا حساب وبلا سحابة.
primary:  نزّل نسخة {platform}
secondary:أضفها إلى المتصفح
benefit h2:     ما يفعله، بلا كلام زائد.
benefit sub:    أربعة أشياء تلاحظها في أول ملف كبير.
surfaces h2:    ثلاث شاشات. بلا شيء تتعلمه.
surfaces sub:   أول تنزيل هو الشرح.
extension h2:   زر، لا برنامج تنزيل ثانٍ.
extension sub:  الإضافة تجد الرابط وتسلّمه إلى زيلرا على حاسوبك. لا تنزّل شيئاً بنفسها.
download h2:    نزّل زيلرا
download sub:   حزم الأنظمة الثلاثة من المصدر نفسه. وإن أخطأت الصفحة في تخمين نظامك فاختر حزمة أدناه.
faq h2:         أسئلة بأجوبة واضحة
faq sub:        وإن لم تجد سؤالك، فالمشاكل مفتوحة على GitHub.
```

## Motion

One motif: the progress rail fills 0 → 62% once on load (900ms,
`cubic-bezier(.2,.7,.2,1)`, 120ms delay). Nothing loops. Primary button's
accent edge expands from the inline-start on hover/focus.

Reveal: section heads and figures only, opacity 0→1 and translateY(8px)→0,
450ms, 40ms stagger, once. No reveal on list rows.

Focus-visible: `outline: 2px solid var(--accent); outline-offset: 3px;
border-radius: 0`. On the plate add `box-shadow: 0 0 0 6px var(--plate)`.
Targets ≥44×44px.

Reduced motion: no smooth scroll, rail at 62% immediately, reveals visible,
transitions ≤0.01ms.

Hairlines only separate peers. Zero shadows, glows, gradients. Radius 0
except 2px on inputs and the language control. Inline SVGs only, 1.6–1.7px
stroke, 14–16px. No icon tiles, no emoji.

## Do not

1. No brass, amber, cream paper, warm luxury.
2. No tech blue, startup purple, gradient text, mesh gradients, glow.
3. No card grid with shadows, equal tiles, rounded corners, icon tiles.
4. No fake screenshots, fake browser chrome, fake terminals, fake live numbers.
5. No invented claims: no 10× faster, works everywhere, unlimited, store
   listing, Safari support, or an extension that downloads by itself.
6. No SaaS superlatives, no uppercase tracked eyebrows on every section.
7. No second full-width dark band; dark mode must be tested.
8. No carousels, autoplay, marquee, parallax, infinite animation.
9. No stock 3D blobs, AI art, stock photos, emoji icons.
10. No new dependencies, no external fonts or images, no hardcoded download
    URLs outside the existing release/asset logic.
