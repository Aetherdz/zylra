# Zylra site — design direction "Navy, cyan, coral"

One palette for the whole site: a navy-black ground in dark mode (`#061116`) and an
ice-blue daylight ground (`#F4FAFC`) in light mode. Sky cyan (`#0B6E8A` light /
`#36C1E5` dark) carries interaction, links, focus, progress and detail; coral
(`#FF8F78`) is reserved for the primary download action. The hero pairs copy with a
real capture of the desktop app window. Instrument Sans and Alexandria carry both
display and body text; JetBrains Mono holds data. There are no ornamental motifs —
no girih lattice, arabesque rule, dot field or wave sheet; depth comes from soft
cyan washes and hairlines only.

## Palette

Two primitive ramps live in `src/styles.css`: `--site-cyan-50…950` and
`--site-coral-50…950`. Semantic tokens alias into those ramps; components only use
the semantic tokens.

| Token | Role |
| --- | --- |
| `--accent` / `--accent-hover` | primary signal: links, pills, focus, icons |
| `--accent-bright` | gradient start, progress rail, glows |
| `--accent-soft` | tinted chips and active states |
| `--accent-ink` | text on accent fills |
| `--accent-2` | alias for coral text emphasis (danger, version) |
| `--accent-3` | alias for a deeper cyan step |
| `--cta` / `--cta-hover` / `--cta-ink` | coral call to action, its hover, its ink |

| Token | Light | Dark |
| --- | --- | --- |
| `--bg` | `#F4FAFC` | `#061116` |
| `--bg-soft` | `#E9F3F7` | `#040E13` |
| `--surface` | `#FFFFFF` | `#0A1B23` |
| `--surface-2` | `#F5FBFD` | `#0D2530` |
| `--ink` / `--ink-2` / `--ink-3` | `#071A22` / `#294D5A` / `#4A6E7A` | `#EEF7F9` / `#B7D0D8` / `#84A6B0` |
| `--line` / `--line-strong` | `#CFE3E9` / `#B3D3DC` | `#17343F` / `#234957` |
| `--accent` | `var(--site-cyan-600)` `#0B6E8A` | `var(--site-cyan-400)` `#36C1E5` |
| `--accent-hover` | `var(--site-cyan-700)` `#0A586F` | `var(--site-cyan-300)` `#63D4F1` |
| `--accent-bright` | `var(--site-cyan-600)` | `var(--site-cyan-300)` `#63D4F1` |
| `--accent-soft` | `var(--site-cyan-50)` `#E9F8FD` | `#0C3140` |
| `--accent-ink` | `#FFFFFF` | `#04151B` |
| `--accent-2` | `var(--site-coral-600)` `#B23A20` | `var(--site-coral-300)` `#FF8F78` |
| `--accent-3` | `var(--site-cyan-700)` `#0A586F` | `var(--site-cyan-300)` `#63D4F1` |
| `--cta` / `--cta-hover` / `--cta-ink` | `--site-coral-300` `#FF8F78` / `--site-coral-200` `#FFC7B8` / `#061116` | same |
| `--dark` / `--dark-2` | `#071A22` / `#0A2530` | same |

- The cyan ramp is a vivid sky cyan (`--site-cyan-50` `#E9F8FD` through
  `--site-cyan-950` `#061B23`); it stays strictly darker from step 50 to 950.
- `--dark*` tokens style the terminal-style command blocks and are intentionally
  dark in both themes.
- There is exactly one palette. The old four-palette switcher (`hum`, `folio`,
  `tenth`, `argot`), `data-accent` rules, `zylra-palette` storage and `?palette=`
  parameter are gone.
- `scripts/check-contrast.mjs` checks the single `signal` palette in both themes,
  including `cta-ink/cta >= 4.5`, `accent-ink/accent >= 4.5`, `accent-2/surface`
  and `accent-2/tag-bg >= 4.5`, `ink-3` on bg/surface/bg-soft `>= 4.5`, the dark
  terminal plate (`ink`, `ink-2`, `ink-3`), and the `--cta` hover pair.

## Type

- Display and body: **Instrument Sans** 400–700 for Latin, **Alexandria** 100–900
  for Arabic; `--font-sans` and `--font-display` share the same stack.
- Data: **JetBrains Mono** 400 for versions, paths, sizes, counters.
- Cyrillic, Simplified Chinese and Devanagari use self-hosted Noto Sans subsets.
- No serif display face: Fraunces and Aref Ruqaa were removed along with their
  `@font-face` rules and font files, including on the standalone 404 page.
- Headings use tight tracking (`-0.038em` hero, `-0.02em` section heads) and
  weight 700. Arabic headings drop the negative tracking and open line-height;
  the Arabic footer wordmark uses Alexandria 700.
- All fonts are self-hosted in `src/fonts/` and fingerprinted by Vite; the
  standalone `public/404.html` loads the same files from `/fonts/`.

## Layout

- Wrap `min(1200px, 100% - 48px)` (`calc(100% - 32px)` below 680px); page has
  `overflow-x: clip`.
- Reading progress: 2px fixed top rail with an `--accent-bright` → `--accent`
  gradient, mirrored origin in RTL.
- Header: sticky 64px bar, transparent over the hero at rest and blurred glass
  (`color-mix` + `backdrop-filter`) with a hairline after scroll. Contains brand,
  section nav (hidden ≤1024px), GitHub chip with star count, theme toggle
  (light/dark/system), language picker (six locales), and a coral Download CTA.
  There is no palette toggle in the header or the mobile nav.
- Hero: full-width `.hero-inner` grid, copy at 46fr and the app window at 54fr,
  with the feature strip spanning both columns below (`grid-column: 1 / -1`).
  Soft cyan radial washes sit behind the content (`aria-hidden`).
  - Copy: eyebrow pill with a pulsing cyan dot, arrow; h1 with a white/ink first
    line and a cyan italic second line (`.hero-accent-line`); lead; coral
    `.btn-primary` download button and outlined `.btn-secondary` "Add to browser";
    trust row (GitHub source + stars, MIT note); three-column `.hero-features`
    strip — Ultra fast (`bolt`), Secure (`lock`), Extensible (`puzzle`) — each
    with a cyan icon chip, bold title and short body.
  - `.hero-app`: a framed `.app-window` (16px radius, 3:2, soft cyan glow behind)
    showing the real desktop app. Two images are shipped —
    `screenshots/hero-app-dark.webp` and `screenshots/hero-app-light.webp` — and
    CSS swaps them on `:root[data-theme]`, so the hero always matches the site
    theme without JavaScript layout work.
- Ticker band: scrolling highlights strip separated by cyan dots, pauses on
  hover/focus; static and scrollable under reduced motion.
- Sections are rounded panels (28px radius) with a cyan-tinted top-left/soft
  bottom-right wash, a pill eyebrow, h2, lead, then: spec-grid (4→2→1),
  alternating app preview rows with real screenshots, extension steps + browser
  matrix + managed-install command panel, download panel with coral primary
  action, compare table with tinted Zylra column, FAQ details cards, and a
  four-column footer with large low-opacity cyan wordmark.
- `#app` heading reads `surfacesTitle` with the `surfacesTitleAccent` phrase
  (every locale) painted by `.title-accent` in an `--accent-bright` → `--accent`
  gradient. Icon chips are tinted glass with a cyan glyph in dark mode and a
  solid cyan tile with dark ink in light mode.
- `#app` rows: copy 0.8fr / preview 1.2fr (reversed 1.2fr / 0.8fr) with
  `.preview-stage` 16:10 frames, a cyan-tinted border and a soft cyan halo; the
  frames carry a subtle 4–5° tilt with a closer perspective on the popup row.
  Each surface ships dark and light captures (`preview-queue`,
  `preview-history`, and `preview-popup` with `-light` twins) swapped on
  `:root[data-theme]`. The popup is a portrait card (`min(100%, 340px)`,
  18px inset) that hugs the capture over a cyan/coral glow instead of
  overflowing a landscape frame; below 860px the previews stack and the popup
  card narrows to `min(100%, 320px)`, keeping it fully visible.
- `#extension` and every other section stay in the cyan family (pill, icon chips,
  step numerals). `#download` has no separate accent; only its primary button is
  coral. `.accent-red` is an alias that resolves to `--accent` (cyan).
- Responsive: 1120px spec-grid/footer collapse; 1024px nav hides and extension
  stacks; 900px hero stacks and the app window centres; 860px feature rows stack;
  680px tightens wrap, type and the feature strip; 480px stacks hero features
  into icon + copy rows.
- Motion: reveal-on-scroll, spotlight cards, tilt previews, ticker, signal-flow
  hero line; all disabled under `prefers-reduced-motion`.

## Rules

- Coral is reserved for the primary action: `.btn-primary`, `.header-cta`,
  `.mobile-nav-cta`. Never use coral for decoration, washes or secondary UI.
- Cyan carries everything else: links, focus rings, icons, pills, progress bars,
  glows, chart accents, table highlights, selection states.
- Radii scale from tokens (`7 / 10 / 13 / 18 / 24px`); panels use 28px. Pills
  are reserved for eyebrows, badges and toggles.
- Depth is one soft shadow per surface (`--shadow-1/2/3`). The command blocks are
  the dark plates; light mode keeps them dark as contrast.
- Primary button: flat coral fill with dark ink, download icon cell, label and
  arrow; hover lightens to `--cta-hover` and lifts. Secondary buttons stay
  outlined with cyan/ink text.
- Arrows mirror in RTL with `scaleX(-1)`; filenames, paths, versions, commands
  carry `dir="ltr"`. The hero app screenshot stays LTR in RTL layouts.
- Live previews are real app screenshots in `public/screenshots/` with localized
  `alt` text; the three `#app` previews load eagerly so no frame stays blank.
  Decorative hero washes and inner list markup are `aria-hidden`.
- No ornamental motifs anywhere: hero, sections, help, footer and the standalone
  404 page (clean `404` digits over the cyan wash) stay free of lattices, vines,
  rosettes, dots and wave sheets. Accent washes and hairline borders are the only
  decoration.
- Theme persists in `localStorage` (`zylra-theme`, `?theme=`) and is applied by
  the inline pre-paint script to avoid a flash of the wrong theme.
- No invented claims: every number on the page comes from the app or the release
  (16 connections, 0 accounts, 1 database, MIT, version). Benchmarks come from
  `docs/perf/` via `Perf.tsx` / `perfData.ts`.
