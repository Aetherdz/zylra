# Zylra site — design direction "Signal on a neutral ground"

The live site is a neutral product page: white in light, pure black in dark. Four
palettes (Hum, Folio, Tenth, Argot) change only the accent signals — primary
signal, download action, and extension/violet accent — while the ground, ink and
lines stay neutral. Hero washes, the progress rail, pills, chips and buttons pull
from those accents. Fraunces for Latin display, Aref Ruqaa for Arabic display,
Instrument Sans and Alexandria for body text, JetBrains Mono for data. Ornament
is spent only on the opening hero — a faint girih field behind the washes and a
single arabesque rule under the lead — so the rest of the page stays quiet.

## Palette

Each palette has three accents, all aliased from 50–950 OKLCH primitive ramps in
`src/styles.css`. Light mode maps semantic tokens to mid ramp steps; dark mode
remaps them to lighter steps (and darker soft/ink steps). Only these semantic
tokens are used by components:

| Token | Role |
| --- | --- |
| `--accent` / `--accent-hover` | primary signal, pill borders, links |
| `--accent-bright` | gradient start, progress rail |
| `--accent-soft` | tinted chips and active states |
| `--accent-ink` | text on accent fills |
| `--accent-2` | download accent (red / gold / green) |
| `--accent-3` | extension accent (violet / rose) |

Defaults (Hum, mint / red / violet):

| Token | Light | Dark |
| --- | --- | --- |
| `--bg` | `#FFFFFF` | `#000000` |
| `--bg-soft` | `#F5F5F5` | `#0A0B0B` |
| `--surface` | `#FFFFFF` | `#0B0C0C` |
| `--surface-2` | `#FAFAFA` | `#131514` |
| `--ink` / `--ink-2` / `--ink-3` | `#0A0B0B` / `#414544` / `#6B706E` | `#FAFAFA` / `#C9CDCB` / `#919694` |
| `--line` / `--line-strong` | `#E8E9E8` / `#D6D9D7` | `#232625` / `#353938` |
| `--accent` | `var(--site-mint-500)` `#077B5B` | `var(--site-mint-300)` `#3DDC97` |
| `--accent-hover` | `var(--site-mint-600)` `#055F46` | `var(--site-mint-200)` `#7CE9BC` |
| `--accent-bright` | `var(--site-mint-400)` `#0B9E72` | `var(--site-mint-300)` `#3DDC97` |
| `--accent-soft` | `var(--site-mint-50)` `#EAF7F1` | `var(--site-mint-900)` `#0F2A1F` |
| `--accent-ink` | `#FFFFFF` | `var(--site-mint-950)` `#04150E` |
| `--accent-2` | `var(--site-red-500)` `#D92D20` | `var(--site-red-400)` `#FF6B6B` |
| `--accent-3` | `var(--site-violet-500)` `#6D4AFF` | `var(--site-violet-400)` `#A78BFA` |
| `--dark` / `--dark-2` | `#0B0C0C` / `#151717` | `#0E1010` / `#181A1A` |

Other palettes (light → dark):

- **Folio** — emerald `500→300` (`#0F7A54` → `#4ADE9F`), hover `600→200`,
  bright `400→300`, soft `50→900`, ink `#FFF → emerald-950`; gold `500→300`,
  shared violet `500→400`.
- **Tenth** — plum `700→300` (`#5C2C73` → `#D8A6F0`), hover `800→200`, bright
  `500→300`, soft `50→900`, ink `#FFF → plum-950`; gold `500→300`, rose
  `500→300`.
- **Argot** — monochrome ink `900→100` (`#101113` → `#F5F5F2`), hover
  `950→50`, bright `900→100`, soft `200→800`, ink `#FFF → ink-950`; green
  `500→300`, shared violet `500→400`.

Dark ground and lines are shared across palettes; only the accent vars change
under `:root[data-theme="dark"][data-accent]`. Swatch dots in `.palette-toggle`
reuse the ramp primitives.

## Type

- Display: **Fraunces** 400–700 (variable, normal + italic) for Latin headings;
  **Aref Ruqaa** 700 for Arabic headings and the Arabic footer wordmark
  (`زيلرا` instead of `Zylra`). `--font-display` stacks
  `"Fraunces", "Aref Ruqaa", "Instrument Sans", "Alexandria", ...`, so Arabic
  glyphs fall through to Aref Ruqaa while Latin stays Fraunces.
- Body: **Instrument Sans** 400–700 for Latin, **Alexandria** 100–900 for Arabic;
  `--font-sans` is unchanged.
- Data: **JetBrains Mono** 400 for versions, paths, sizes, counters.
- Fraunces ignores the italic-only axis in RTL: the hero accent line stays
  upright in Arabic and italic in Latin. Display headings set Fraunces'
  `opsz 144, SOFT 100, WONK 1` for the soft, slightly wonky editorial cut.
- Arabic: body stays Alexandria; headings and the wordmark use Aref Ruqaa 700
  with looser line-height (1.3 hero, 1.34 headings) and `letter-spacing: 0`.
- All fonts are self-hosted in `src/fonts/` and fingerprinted by Vite; the
  standalone `public/404.html` loads the same files from `/fonts/`.
- Headings use tight tracking (`-0.02em` to `-0.045em`) and weights 600–700.

## Layout

- Wrap `min(1200px, 100% - 48px)` (`calc(100% - 32px)` below 680px); page has
  `overflow-x: clip`.
- Reading progress: 2px fixed top rail with `--accent-bright` → `--accent-2`
  gradient, mirrored origin in RTL.
- Header: sticky 64px bar, blurred translucent ground, bottom hairline, deepens
  shadow after scroll. Contains brand, section nav (hidden ≤1024px), GitHub
  chip, palette toggle (four swatches), theme toggle (light/dark/system),
  language toggle (EN/AR), and download CTA.
- Hero: two columns, copy + dark release plate. Behind it: palette-tinted wave
  sheets (`src/Waves.tsx`), a faint girih star lattice (`GirihField`), DotField
  canvas plus three blurred accent washes (`--accent`, `--accent-2`,
  `--accent-3`) and a soft radial overlay. Copy: announce pill, display
  headline with italic second line in `--accent`, lead, one arabesque rule
  (`ArabesqueRule`), segmented primary download button, secondary button,
  trust row, platform note, three-column stat strip. Plate: dark gradient,
  shimmer sheen, label + state chip, title, two queue rows with accent bars,
  key/value list, source/license footer.
- Ticker band: scrolling highlights strip, pauses on hover/focus; static and
  scrollable under reduced motion.
- Sections are rounded panels (28px radius) with a pill eyebrow, h2, lead, then:
  spec-grid (2×2 → 2 cols → 1), alternating app preview rows with screenshots,
  extension steps + browser matrix + managed-install command panel, download
  panel with `--accent-2` heading accent and platform list, the Benchmarks
  panel (see below), compare table with tinted Zylra column, FAQ details
  cards, and a four-column footer with large low-opacity wordmark.
- Folios run 01 How it works, 02 The app, 03 Extension, 04 Download,
  05 CLI, 06 Benchmarks, 07 Compared, 08 Questions (Section nav omits the
  download section, which is the header CTA).
- Benchmarks (`src/Perf.tsx` + `src/perfData.ts`): jcode-style printed data
  sheet inside the standard panel. Two cards — memory race (paired Zylra 0.7.0
  vs Prism 1.4.3 horizontal bars per scenario, winner in accent) and fragment
  sweep (three vertical columns, 4 / 8 / 16 connections, height = MiB/s, time
  under each) — then the full six-scenario 0.6.3 → 0.7.0 table and an evidence
  footer linking the four `docs/perf/` files. Every value is copied from the
  measured JSON/MD in `docs/perf/`; nothing is estimated. Bars grow via
  `transform: scaleX/Y` with staggered `--d` delays once `.is-in` lands; the
  values stay in text next to the bars. Responsive: two columns → one at
  1024px, table scrolls horizontally at 460px min-width. RTL mirrors bar
  origin. No motion under `prefers-reduced-motion`.
- `#extension` carries `--accent-3` in its pill, icon chips and step numerals;
  `#download` carries `--accent-2`.
- Responsive: 1120px spec-grid/footer collapse; 1024px nav hides and extension
  stacks; 900px hero stacks; 860px feature rows stack; 680px and below tighten
  wrap, typography and tables.
- Motion: reveal-on-scroll, spotlight cards, tilt previews, ticker, signal-flow
  button sheen; all disabled under `prefers-reduced-motion`. Reveal and bar
  fills are gated on the `has-js` class set by the inline boot script in
  `index.html` (removed on a window error), so the prerendered page is fully
  visible without JavaScript; no reveal delay or spinner is added before first
  paint. Infinite ornament loops (hero accent flow, badge flow, ping, sheen,
  plate pulse) are off — the hero keeps one static gradient line.
- Palette swatches are 28px hit targets (32px in the mobile sheet).

## Rules

- Colour is reserved for accents and signals: primary buttons, download arrow,
  chips, progress rail, washes, pill accents. Ground and text stay neutral.
- Radii scale from tokens (`7 / 10 / 13 / 18 / 24px`); panels use 28px. Pills
  are reserved for eyebrows, badges and toggles.
- Depth is one soft shadow per surface (`--shadow-1/2/3`). The release plate and
  command panel are the dark plates; light mode keeps them dark as contrast.
- Primary button: segmented bar (icon cell, label, optional arrow) on `--ink`
  fill; hover reveals an accent → violet gradient sheen. In dark mode it
  inverts to light ink on black ground.
- Arrows mirror in RTL with `scaleX(-1)`; filenames, paths, versions, commands
  carry `dir="ltr"`.
- Live previews are real app screenshots in `public/` with `alt`; decorative
  hero ornaments are `aria-hidden`.
- Ornament lives in the hero only (girih field + one arabesque rule); section
  headers, panels, help and footer stay free of motifs. The standalone 404 page
  is the one exception: its error card carries its own rosette, rule and corner
  flourishes.
- Theme and palette persist in `localStorage` and are applied by an inline
  pre-paint script (`zylra-theme`, `zylra-palette`, `?theme=`, `?palette=`) to
  avoid a flash of the wrong theme.
- No invented claims: every number on the page comes from the app or the
  release (16 connections, 0 accounts, 1 database, MIT, version).
