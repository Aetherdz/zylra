# Zylra site — design direction "Monochrome terminal"

The site is a black-and-white product page in the spirit of opencode.ai: pure
white in light, pure black in dark, hairline rules, sharp 2–4px corners, no
shadows, gradients, blobs or decorative colour. The only colour on the page is
a single blue signal badge in the hero, the screenshots of the product itself,
and the focus ring. Everything else is ink on ground. JetBrains Mono carries
headlines, navigation, labels and data; Instrument Sans carries body copy;
Alexandria carries Arabic.

## Tokens

Semantic tokens only; legacy accent names remain as aliases to ink so shared
components keep working without colour.

| Token | Light | Dark |
| --- | --- | --- |
| `--bg` | `#ffffff` | `#000000` |
| `--bg-soft` | `#f6f6f6` | `#0d0d0d` |
| `--surface` | `#ffffff` | `#0a0a0a` |
| `--surface-2` | `#fafafa` | `#111111` |
| `--ink` / `--ink-2` / `--ink-3` | `#111111` / `#525252` / `#6b6b6b` | `#fafafa` / `#b8b8b8` / `#8a8a8a` |
| `--line` / `--line-strong` | `#e5e5e5` / `#c9c9c9` | `#242424` / `#3d3d3d` |
| `--accent` / `--accent-bright` / `--accent-2` / `--accent-3` | `var(--ink)` | `var(--ink)` |
| `--accent-hover` / `--accent-ink` / `--accent-soft` | `#000` / `#fff` / `var(--bg-soft)` | `#fff` / `#000` / `#1a1a1a` |
| `--signal` / `--signal-ink` | `#1d4ed8` / `#ffffff` | `#8ab4ff` / `#000000` |
| `--dark` / `--dark-2` | `#0a0a0a` / `#151515` | `#0d0d0d` / `#171717` |
| `--dark-ink` / `--dark-ink-2` / `--dark-ink-3` | `#fafafa` / `70%` / `50%` white | same |

- Radii are `2 / 3 / 4 / 6px`; shadow tokens are `none` except the language and
  mobile menu popover (`--shadow-3`).
- `npm run test:contrast` checks both themes against the monochrome tokens,
  including the signal badge pair.

## Type

- Display, nav, labels, pills, buttons, table heads, footer titles and the
  wordmark: **JetBrains Mono** 400–700, tight tracking (`-0.02em` to `-0.07em`).
- Body: **Instrument Sans** 400–600. `--font-sans` and `--font-display` share
  the same stacks with Alexandria, Noto Sans SC / Devanagari fallbacks.
- Arabic: Alexandria for every Arabic glyph; RTL gets `letter-spacing: 0`,
  looser line-height (1.78 body, 1.4 hero, 1.35 headings) and bolder hero
  weight. Commands, paths, screenshots and the wordmark keep `dir="ltr"`.

## Layout

- Desktop (≥1025px): fixed 244px left sidebar (`position: fixed`, full height,
  hairline on the inline-end side). Brand at the top with the GitHub icon
  button, numbered vertical nav `[1]`–`[5]` (How it works, The app, Extension,
  CLI, Questions) with active ink, and bottom controls: theme button, language
  picker and full-width Download button. `main` and footer offset by `--side`.
- Mobile (≤1024px): sticky 60px top bar with brand, GitHub, theme, language,
  download icon button and hamburger. The hamburger opens `#mobile-nav`: full
  width panel on `var(--bg)` with numbered nav rows, arrows, download CTA,
  Escape/outside-click/resize close, focus return and reduced-motion support.
- Wrap: `min(1220px, 100% - 2 * clamp(20px, 4vw, 56px))`.
- Reading progress: 2px fixed rail at the top of the viewport starting after
  the sidebar, ink fill, mirrored origin in RTL.
- Hero: single column. Signal badge (`Free`, uppercase mono) + eyebrow link →
  huge mono headline (`clamp(38px, 5.4vw, 74px)`, two lines, no colour) → lead
  → three product cards in a row (Desktop app screenshot, Browser extension
  popup screenshot, CLI terminal mock with the real install one-liner and JSON
  output), each with title, one-paragraph body and one action → hairline trust
  row (GitHub source + stars, MIT) → platform note → three hairline stat
  columns. Screenshots always show the dark app theme and use `dir="ltr"`.
- Ticker: hairline band, mono uppercase 10.5px terms, ink stars, pauses on
  hover/focus, static under reduced motion.
- Sections use hairline `border-top` separators instead of panels: spec grid
  four columns ruled by hairlines; app rows alternate copy and a flat dark
  preview frame; extension steps as a hairline list with 26px numbered squares,
  wrapped path chips, hairline browser matrix and a soft-ground managed block
  with the dark install command; download panel with ink heading accent and
  full-width platform list (auto-fit); CLI two dark command plates; compare
  table with soft-ground Zylra column and plain ink check marks; FAQ hairline
  rows with square plus toggles; footer four columns plus a giant low-contrast
  mono wordmark clipped at the bottom edge.
- Help article (`/windows-extension-help/`) reuses the same grammar: hairline
  cards, 26px numbered squares, soft-ground reason box, mono headings, dark
  command plate, square badges.
- Responsive: 1024px sidebar → top bar; 900px product cards become a
  snap-scrolling horizontal shelf and app rows stack; 860px extension and CLI
  stack; 680px single-column spec grid, stacked tables, tighter type; 420px
  hides GitHub label/stars.
- Motion: reveal-on-scroll (opacity/translate only), ticker scroll, terminal
  caret blink, count-up stats; all disabled under `prefers-reduced-motion`.
  No spotlight, tilt, canvas dot field, blobs or gradient sheens.

## Rules

- Colour is not decoration. No gradients, blurred washes, glow shadows, accent
  ramps or palette picker. Only `--signal` (hero badge), real product captures
  and the focus ring carry colour.
- Corners stay sharp: 2–3px on controls, cards and frames; 4px on the language
  menu and mark tiles.
- Depth is impossible by design: surfaces are separated by 1px hairlines and
  `--bg-soft` fills, not shadows. Dark plates stay dark in both themes.
- Buttons: primary is solid ink on ground with mono label and download glyph,
  hover dips opacity; outline and secondary are hairline-bordered transparent
  buttons; text links are underlined mono with `text-underline-offset: 4px`.
- Arrows mirror in RTL with `scaleX(-1)`; filenames, paths, versions, commands
  and terminal content carry `dir="ltr"`.
- Live previews are real app screenshots in `public/` with `alt`; decorative
  glyphs are `aria-hidden`.
- Theme persists in `localStorage` (`zylra-theme`) and is applied by an inline
  pre-paint script (`?theme=` also supported); there is no palette state.
- No invented claims: every number on the page comes from the app or the
  release (16 connections, 0 accounts, 1 database, MIT, version).
