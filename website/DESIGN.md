# Zylra site — design direction "Paper, ink and amber"

Zylra is a desktop download manager, and the site is built around that
instrument: a warm paper ground, dark ink type, one amber current for motion
and progress, and a deep teal echo of the mark as the quiet second accent. The
recurring device is the **sixteen-cell transfer bar** — one cell per connection
— borrowed from the app's queue rows and repeated in the hero preview, the
footer meter and the CLI plates. The page is editorial rather than templated:
a magazine masthead across the top, a split hero, and ruled sections that flow
like a well-set manual.

Deliberately absent: fixed sidebars, numbered `[1]`–`[5]` navigation, "01 ·"
folio prefixes, marquees, giant clipped footer wordmarks, monochrome-only
palettes. This is Zylra's own identity, not a reskin of another product's site.

## Tokens

Semantic tokens in `src/styles.css`; every text/background pair is verified by
`npm run test:contrast` in both themes.

| Token | Light | Dark |
| --- | --- | --- |
| `--bg` | `#f5f1e8` | `#100e0b` |
| `--bg-soft` | `#ece6d9` | `#17140f` |
| `--surface` | `#fbf8f1` | `#1a1712` |
| `--surface-2` | `#f3eee4` | `#211c16` |
| `--ink` / `--ink-2` / `--ink-3` | `#16130e` / `#4b4539` / `#6d6555` | `#f5f0e4` / `#c9c0ae` / `#a19885` |
| `--line` / `--line-strong` | `#d9d1c1` / `#b9ae99` | `#2e2820` / `#453d31` |
| `--accent` / `--accent-hover` / `--accent-ink` | `#a84a05` / `#8a3c03` / `#fffaf0` | `#ffa63d` / `#ffb85c` / `#1c0d02` |
| `--accent-soft` / `--accent-bright` / `--accent-3` | `#f3e3cd` / `#b45309` / `#a84a05` | `#2a2013` / `#ffc16b` / `#ffa63d` |
| `--accent-2` (teal echo) | `#1f5d57` | `#7fd4c8` |
| `--signal` / `--signal-ink` | `#8a3c03` / `#fffaf0` | `#ffa63d` / `#1c0d02` |
| `--dark` / `--dark-2` | `#14120e` / `#1c1813` | `#14120e` / `#1b1712` |
| `--dark-ink` / `--dark-ink-2` / `--dark-ink-3` | `#f7f3e9` / `#bfb7a5` / `#948b79` | same |

- Dark plates (`.plate`, `.command`, `.dark-band`) stay dark in both themes and
  locally override the accent to `#ffa63d` on `#1c0d02` so amber reads on ink.
- Radii: `6 / 8 / 12 / 18 / 22px`; soft warm shadows for lifted paper cards.
- Type stacks: Instrument Sans (display + body), JetBrains Mono (labels,
  commands, data, kickers), Alexandria (Arabic), Noto Sans (Cyrillic, SC,
  Devanagari), all self-hosted in `src/fonts/`.

## Type

- Display and headlines: **Instrument Sans** 600–700, tight tracking
  (`-0.02em` to `-0.035em`), line-height 0.99–1.25. Hero h1 is two lines, the
  second line in amber (`.hero-accent-line`).
- Body: Instrument Sans 400–550 at 14–18.5px with 1.6–1.7 line-height.
- Data, kickers, labels, commands, versions: **JetBrains Mono** 400, uppercase
  10–12px with `0.08em–0.12em` tracking.
- Arabic: Alexandria everywhere; RTL drops tracking, loosens line-height and
  switches mono labels to the sans stack (`[dir="rtl"] .kicker`, etc.).
  Filenames, paths, commands and screenshots stay `dir="ltr"`.

## Layout

- **Topline**: thin ink strip above the header (always dark) with a square
  amber mark, "MIT · free to use" and "Free and open source".
- **Masthead header** (`position: sticky`, blurred paper): brand mark + wordmark
  left, centred nav links with an amber underline on the active section, right
  controls — GitHub button with star count, theme toggle, language picker, and
  the amber Download CTA. Below 980px the nav collapses to a hamburger that
  opens a paper panel with arrows and the Download CTA.
- **Reading progress**: 2px fixed amber rail at the very top, mirrored origin in
  RTL.
- **Hero**: split grid — copy (announce pill → two-line display headline →
  lead → primary/outline actions → trust row → note) beside the dark **release
  plate**: a mocked queue of three downloads with 16-cell meters, percentages,
  speed, size and a live footer. Sixteen faint vertical lanes sit behind the
  hero. Below, a three-column hairline stat row (`16×`, `0`, `1`).
- **Facts band**: static ruled band (no marquee) listing the product facts with
  small amber diamonds.
- **Spec grid**: four columns divided by hairlines, each with an amber icon
  chip, title and short paragraph.
- **App band**: full-width dark section with a heading and three alternating
  rows (copy + icon chip + title + paragraph, paired with real screenshots in
  dark frames; `.is-reverse` swaps sides). Ends with an amber "See the
  interactive tour" button.
- **Extension**: two columns — four numbered steps with wrapped path chips
  beside a browser matrix table (stacks into labelled cards under 760px),
  followed by the "More than one machine" managed card with a dark install
  command plate.
- **Download**: lifted paper card with an amber top rule — copy, actions and
  fine print on the left; hairline platform list (Windows / Linux / macOS) with
  mono package names and arrows on the right.
- **Command line**: soft band with two dark plates — the curl installer with
  OS tabs, prompt, copy button and docs link, and a CLI examples plate with
  amber prompts and muted hint captions.
- **Compare**: ruled table with a softly amber-tinted Zylra column and amber
  check marks; horizontally scrollable on small screens.
- **FAQ**: sticky intro column beside hairline `details` rows with square plus
  toggles that rotate amber when open.
- **Footer**: soft ground, brand + source link and three link columns, a
  16-cell transfer meter (decorative), and a bottom row. No giant wordmark.
- **Help article** (`/windows-extension-help/`): breadcrumbs, kicker, display
  title, lead and updated line; numbered paper cards with amber mono eyebrows,
  reason blocks, steps, command plate; sticky aside with the real Windows
  screenshot in a dark frame and an "after the update" result card.
- Wrap: `max-width: 1180px` with fluid inline padding.
- Responsive: 980px collapses nav and stacks hero/feature/columns; 760px stacks
  stats, converts the matrix table to labelled blocks, tightens type; 600px
  hides the header CTA and stacks actions; 420px single-column footer and full
  width hero buttons. No horizontal overflow at 320px.

## Motion

- `data-reveal`: opacity + 14px translate on intersection, staggered by
  `--d`; disabled under `prefers-reduced-motion` and with `scripting: none`.
- Amber pulse on the plate's status dot; count-up on hero stats; smooth anchor
  scroll. Nothing scrolls, ticks or loops across the page.
- Arrows mirror in RTL (`scaleX(-1)`); reduced-motion also removes hover lifts.

## Rules

- Amber is the single signal: actions, active nav, kickers, meters, check
  marks, focus ring. Teal (`--accent-2`) appears only as a quiet echo (after-
  update marker, status chips). No rainbow accents, no gradients on text.
- Depth comes from paper elevation (surface + warm shadow) on light, and from
  hairlines on dark bands. Dark plates never invert in light mode.
- Sixteen cells per meter is a product truth (16 connections), not decoration:
  keep `.parts-meter` at 16 children with `.is-on` states.
- Buttons: solid amber primary with dark ink; outline secondary on paper;
  amber `.btn-amber` only inside dark plates. All controls keep ≥36px hit
  targets and visible focus.
- Live previews are real app screenshots in `public/` with `alt`; screenshots
  and code examples carry `dir="ltr"`; decorative glyphs are `aria-hidden`.
- Theme persists in `localStorage` (`zylra-theme`) and is applied by an inline
  pre-paint script (`?theme=` also supported); `theme-color` and the manifest
  follow the paper palette.
- No invented claims: every number on the page comes from the app or the
  release (16 connections, 0 accounts, 1 database, MIT, version).
