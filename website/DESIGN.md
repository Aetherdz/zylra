# Zylra site — design direction "Navy, cyan, coral"

One palette for the whole site: a navy-black ground in dark mode (`#061116`) and an
ice-blue daylight ground (`#F4FAFC`) in light mode. Cyan (`#0F7C9C` light /
`#3FC7E8` dark) carries interaction, links, focus, progress and detail; coral
(`#FF8F78`) is reserved for the primary download action. The hero puts copy on the
left and a real capture of the desktop app window on the right, tilted in 3D and
responding to the pointer. Instrument Sans and Alexandria carry both display and
body text; JetBrains Mono holds data. Broad, soft cyan bands sit behind the hero
and footer — no lattices, arabesques or dot fields.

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
| `--hero-line-a` / `--hero-line-b` | hero accent line gradient (`#0E86AC → #1CB4D8`) |

| Token | Light | Dark |
| --- | --- | --- |
| `--bg` | `#F4FAFC` | `#061116` |
| `--bg-soft` | `#E9F3F7` | `#040E13` |
| `--surface` | `#FFFFFF` | `#0A1B23` |
| `--surface-2` | `#E9F3F7` | `#0D2530` |
| `--ink` / `--ink-2` / `--ink-3` | `#071A22` / `#31545F` / `#4F717C` | `#EEF7F9` / `#B7D0D8` / `#84A6B0` |
| `--line` / `--line-strong` | `#D5E6EC` / `#B9D7E0` | `#17343F` / `#234957` |
| `--accent` | `#0F7C9C` | `#3FC7E8` |
| `--accent-hover` | `#0B6480` | `#62D2F1` |
| `--accent-bright` | `#1287AB` | `#22B5DC` |
| `--accent-soft` | `#E9F8FD` | `#0C3140` |
| `--accent-ink` | `#FFFFFF` | `#04151B` |
| `--accent-2` | `var(--site-coral-600)` `#B23A20` | `var(--site-coral-300)` `#FF8F78` |
| `--accent-3` | `#0B6480` | `#62D2F1` |
| `--cta` / `--cta-hover` / `--cta-ink` | `--site-coral-300` `#FF8F78` / `#FFA591` / `#061116` | same |
| `--dark` / `--dark-2` | `#071A22` / `#0A2530` | same |

- The cyan ramp is `#E9F8FD` (50) through `#052431` (950) and stays strictly
  darker from step 50 to 950: `50 #E9F8FD, 100 #CBF1FB, 200 #9BE4F7,
  300 #62D2F1, 400 #3FC7E8, 500 #22B5DC, 600 #19A4C7, 700 #0F7C9C,
  800 #0B6480, 900 #0A4E65, 950 #052431`. Light `--accent` is `#0F7C9C`
  (white ink 4.79:1, on bg 4.55:1) with `--accent-bright` `#1287AB`;
  `--ink-3` is `#4F717C` so it clears 4.5:1 on `bg-soft`.
- `--dark*` tokens style the terminal-style command blocks and are intentionally
  dark in both themes.
- There is exactly one palette. The old four-palette switcher (`hum`, `folio`,
  `tenth`, `argot`), `data-accent` rules, `zylra-palette` storage and `?palette=`
  parameter are gone.
- `scripts/check-contrast.mjs` checks the single `signal` palette in both themes,
  including `cta-ink/cta >= 4.5`, `cta-ink/cta-hover >= 4.5`,
  `accent-ink/accent >= 4.5`, `accent-2/surface` and `accent-2/tag-bg >= 4.5`,
  `ink-3` on bg/surface/bg-soft `>= 4.5`, and the dark terminal plate.

## Type

- Display and body: **Instrument Sans** 400–800 for Latin, **Alexandria** 100–900
  for Arabic; `--font-display` is an alias of `--font-sans`.
- Data: **JetBrains Mono** 400–800 for versions, paths, sizes, counters.
- Cyrillic, Simplified Chinese and Devanagari use self-hosted Noto Sans subsets.
- No serif display face: Fraunces and Aref Ruqaa were removed along with their
  `@font-face` rules and font files, including on the standalone 404 page.
- Headings use tight tracking (`-0.045em` hero, `-0.02em` section heads) and
  weight 800 in the hero. Arabic headings drop the negative tracking and open
  line-height; the Arabic footer wordmark uses Alexandria 700.

## Layout

- Wrap: content box `1320px` with a responsive `--gutter` (`clamp(20px, 4.2vw,
  60px)`); page has `overflow-x: clip`.
- Reading progress: 2px fixed top rail with an `--accent-bright` → `--accent`
  gradient, mirrored origin in RTL.
- Header: sticky 72px bar, transparent over the hero at rest and blurred glass
  (`color-mix` + `backdrop-filter`) with a hairline after scroll. Contains the
  official app ribbon mark (`ZylraGlyph`: folded teal Z + coral arrow, same
  geometry as `src/components/BrandMark.tsx`) and wordmark, a vertical divider, section nav (hidden ≤1024px), GitHub pill with star count, theme pill
  (icon + switch for light/dark/system), language pill (six locales), and a
  coral Download pill. No palette toggle exists anywhere.
- Hero: full-width `.hero-inner` grid at `45fr / 55fr`, copy and the app window
  side by side; the feature strip lives inside the left column below the trust
  row. `min-height: calc(100vh - 72px)` lets a small down-arrow link sit at the
  bottom center. Decorative `HeroWaves` (broad soft cyan bands, `aria-hidden`)
  fill `.hero-bg`.
  - Copy: eyebrow pill with a pulsing cyan dot, "Open Source" badge, divider and
    "Fast · Secure · Lightweight"; h1 "Fast downloads." with the italic cyan
    gradient second line "Keep on your own disk."; lead; coral `.btn-primary`
    "Download for …" pill and outlined `.btn-secondary` "Add to browser" pill
    with a puzzle icon; trust row `Source on GitHub | ★ count | MIT License`
    with hairline vertical separators; three-column feature strip separated by
    hairlines — Ultra Fast (`bolt`), Secure (`shield`), Extensible (`puzzle`)
    with plain cyan icons.
  - `.hero-app`: `HeroTiltWindow` wraps a real `.app-window` frame (20px radius,
    glass border, cyan glow behind, 3:2 capture). Two images are shipped —
    `screenshots/hero-app-dark.webp` and `hero-app-light.webp` — swapped on
    `:root[data-theme]`. The window bleeds past the content edge toward the
    viewport edge (`margin-inline-end`, mirrored in RTL) and carries `dir="ltr"`
    so the app screenshot never flips. A perspective wrapper and a rAF lerp
    loop rotate/translate/scale the window toward the pointer (rest tilt
    `rotateY(-8deg)`), shifting the glow with it; motion is disabled on touch
    and under `prefers-reduced-motion`.
- Ticker band: scrolling highlights strip separated by cyan dots, pauses on
  hover/focus; static and scrollable under reduced motion.
- Sections are rounded panels (28px radius) with a cyan-tinted top-left/soft
  bottom-right wash, a pill eyebrow, h2, lead, then: spec-grid (4→2→1),
  alternating app preview rows with real screenshots, extension steps + browser
  matrix + managed-install command panel, download panel with coral primary
  action, compare table with tinted Zylra column, FAQ details cards, and a
  four-column footer with `FooterWaves` cyan bands and a light wordmark.
- `#app` heading reads `surfacesTitle` with the `surfacesTitleAccent` phrase
  (every locale) painted by `.title-accent` in an `--accent-bright` → `--accent`
  gradient. Icon chips are tinted glass with a cyan glyph in dark mode and a
  solid cyan tile with dark ink in light mode.
- `#app` rows: copy 0.8fr / preview 1.2fr (reversed 1.2fr / 0.8fr) with
  `.preview-stage` 16:10 frames, a cyan-tinted border and a soft cyan halo; the
  frames carry a subtle 4–5° tilt with a closer perspective on the popup row.
  Each surface ships dark and light captures (`preview-queue`, `preview-history`,
  and `preview-popup` with `-light` twins) swapped on `:root[data-theme]`. The
  popup is a portrait card that hugs the capture over a cyan/coral glow; below
  860px the previews stack.
- All screenshots are recaptured from the current 1.0.1 app (190px sidebar,
  single Total Speed card, integrated composer, ~85px rows with 56px thumbs).
- `#extension` and every other section stay in the cyan family (pill, icon chips,
  step numerals). `#download` has no separate accent; only its primary button is
  coral. `.accent-red` is an alias that resolves to `--accent` (cyan).
- Responsive: 1120px spec-grid/footer collapse; 1024px nav hides and extension
  stacks; 900px hero stacks, the app window centres and the down arrow hides;
  860px feature rows stack; 680px tightens set gutter 16px and the feature strip;
  600px hides the header GitHub pill, theme pill and divider (theme stays in the
  mobile nav) and collapses the Download CTA to its icon; 480px stacks hero
  features into icon + copy rows.
- Motion: reveal-on-scroll, spotlight cards, tilt previews, hero window 3D
  pointer tilt, ticker; all disabled under `prefers-reduced-motion`.

## Rules

- Coral is reserved for the primary action: `.btn-primary`, `.header-cta`,
  `.mobile-nav-cta`. Never use coral for decoration, washes or secondary UI.
- Cyan carries everything else: links, focus rings, icons, pills, progress bars,
  glows, chart accents, table highlights, selection states.
- Radii scale from tokens (`7 / 10 / 13 / 18 / 24px`); panels use 28px. Header
  controls, primary buttons and the hero eyebrow are full pills.
- Depth is one soft shadow per surface (`--shadow-1/2/3`) plus the cyan glow
  behind the hero window.
- Primary button: flat coral fill with dark ink, download icon, label and arrow;
  hover lightens to `--cta-hover` and lifts. Secondary buttons stay outlined.
- Arrows mirror in RTL with `scaleX(-1)`; filenames, paths, versions, commands
  carry `dir="ltr"`. The hero app window stays LTR in RTL layouts; its accent
  line keeps the cyan gradient with upright Arabic type.
- Live previews are real app screenshots in `public/screenshots/` with localized
  `alt` text; the three `#app` previews load eagerly so no frame stays blank.
  Decorative waves, washes and inner list markup are `aria-hidden`.
- No ornamental motifs anywhere: hero, sections, help, footer and the standalone
  404 page (clean `404` digits over the recolored cyan wash) stay free of
  lattices, vines, rosettes, dots and old angular wave sheets. Soft cyan bands
  and hairline borders are the only decoration.
- Theme persists in `localStorage` (`zylra-theme`, `?theme=`) and is applied by
  the inline pre-paint script to avoid a flash of the wrong theme. The inline
  script also adds `has-js` for reveal-on-scroll and is removed on error.
- No invented claims: every number on the page comes from the app or the release
  (16 connections, 0 accounts, 1 database, MIT, version). Benchmarks come from
  `docs/perf/` via `Perf.tsx` / `perfData.ts`.


## Documentation pages (/docs/)

The documentation under `/docs/` and `/docs/<slug>/` is a second, deliberately
small visual language: paper and ink, to keep cyan for the product pages.
Pages are rendered from the repository's `docs/*.md` files by
`website/scripts/docs-sync.mjs` into `website/src/docs.generated.json`; the
markdown stays the source of truth and the JSON is committed so a website-only
build (Vercel) never needs the repository around.

- Ground `--d-ground` `#F1EFE8` light / `#090D10` dark with a faint 22 px dot
  grid; the article sits on a white sheet (`--d-paper` `#FFFFFF` / `#0E1418`)
  with a 1 px ink border, a paper shadow and a 3 px cyan → coral rule along the
  top (68% cyan, 32% coral).
- Ink is `#10171B` light / `#F2F0E9` dark; secondary ink `#3B464B` / `#C0C7C9`;
  lines `#DCD8CC` / `#263136`. Cyan `#0B6E8A` / `#63D4F1` and coral `#C4573F` /
  `#F28B72` appear only on the eyebrow dot, the active sidebar marker, hovered
  links and the split rule — never as surfaces.
- Code blocks are solid ink panels (`#10171B` / `#06090B`) with a small
  monospace language label, a Copy button and off-white monospace text; tables
  use an ink header row and ruled rows; inline code is a bordered wash chip.
- Layout: sticky paper masthead (folded-ribbon glyph, Zylra, `DOCUMENTATION`,
  a short nav and a theme switch), 236 px sticky page list, the paper sheet with
  a 196 px sticky "On this page" rail at ≥1200 px, and prev/next pager cards.
  Under 1200 px the contents collapse into a `<details>`; under 960 px the page
  list becomes a drawer above the sheet. The index page alternates outlined and
  solid-ink cards, echoing `brand/zylra-architecture.svg`.
- The theme switch reads and writes the same `zylra-theme` key as the site, and
  `prefers-color-scheme` is honoured through `system`. `@media print` reduces a
  page to black text on white.
