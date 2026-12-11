# Zylra site — design direction "Signal"

The live site is a cool-neutral product page: one indigo signal, a floating
navigation bar, softly raised panels, and a single dark release plate in the
hero. Sans only, so English and Arabic share one voice. This replaces the
earlier "Patina Ledger" spec; nothing in that direction ships.

## Palette

| Token | Light | Dark | Used for |
| --- | --- | --- | --- |
| `--bg` | `#F6F7FB` | `#090A0F` | page ground |
| `--bg-soft` | `#EEF0F7` | `#0E1017` | footer band |
| `--surface` | `#FFFFFF` | `#111319` | cards, header bar |
| `--surface-2` | `#FAFBFE` | `#15171F` | schematic panels |
| `--ink` | `#0C0D12` | `#ECEEF5` | headings and body |
| `--ink-2` | `#4E5160` | `#A7ABB9` | secondary copy |
| `--ink-3` | `#737684` | `#7D8194` | notes, table headers |
| `--line` | `#E4E6EE` | `#22242F` | hairlines and card borders |
| `--accent` | `#4B45E8` | `#8B84FF` | signal, links, progress |
| `--accent-soft` | `#EDEBFF` | `#1C1B33` | chips, active states |
| `--dark` | `#0C0D12` | `#05060A` | release plate, command panel |

Two soft radial washes in `--accent` sit behind the page (top right, mid left);
they are the only gradients on the light ground.

## Type

- Display: **Inter Tight** 600/700, `letter-spacing: -0.035em` to `-0.045em`.
- Body: **Inter** 400/500/600, 16px / 1.6.
- Data: **JetBrains Mono** 400 for versions, filenames, paths, sizes.
- Arabic: **IBM Plex Sans Arabic** 400–600 for every Arabic glyph; the display
  stack falls back to it, so Arabic headings are the same weight and pitch as
  the Latin ones. Arabic gets `line-height: 1.8` body, `1.16` hero, `1.3`
  headings, `letter-spacing: 0`, no uppercase.
- All fonts are self-hosted in `src/fonts/` and fingerprinted by Vite under both
  `/` and `/zylra/`.

## Layout

- Wrap `min(1200px, 100% - 48px)`; sections 72px top and bottom.
- Header: sticky floating bar, 64px tall, 18px radius, blurred surface,
  border, one-pixel shadow that deepens after scroll.
- Hero: two columns, `1.04fr / 0.96fr`, top-aligned. Left: pill eyebrow,
  display headline with the second line in `--accent`, lead, primary button,
  ghost button, note, then a three-item stat row with hairline separators.
  Right: the dark release plate.
- Release plate: `--dark` panel, 24px radius, indigo glow top-right, label plus
  state chip, mono version, two live-looking queue rows, installer rows,
  checksum, source/license footer.
- Sections: folio (18px accent rule + label), display h2, subline set to the
  right column, then the content block.
- "What it does": 2×2 cards, 18px radius, 24px padding, number chip in
  `--accent-soft`.
- "The app": alternating full-width cards (0.86fr / 1.14fr) holding a
  schematic panel; panels use `--surface-2` with an inset top light line.
- "Extension": steps on the left, browser matrix card on the right, then the
  managed-install card with the command panel in `--dark`.
- "Download": one dark panel, white primary button, two-column platform list.
- "Compared": six rows, three columns; the Zylra column is tinted
  `--accent-soft` with a filled check disc.
- FAQ: stacked `details` cards, mono number, accent plus that rotates 45°.
- Footer: four columns on `--bg-soft`, then a 5%-opacity wordmark.

## Rules

- Radii come from the token scale (`7 / 10 / 13 / 18 / 24px`). No sharp tiles,
  no pill-shaped body buttons; pills are reserved for the eyebrow, badges and
  the language switcher.
- Depth is one soft shadow per surface (`--shadow-1/2/3`). No hard outlines
  competing with shadows.
- The dark plate and the dark install panel are the only large dark areas; the
  download panel is the third and last.
- Buttons: the primary button is a segmented bar (icon cell, label, optional
  mono version cell, arrow cell) separated by 1px translucent rules. Hover
  fills it with `--accent`. In dark mode it inverts to a white bar.
- Arrows mirror in RTL with `scaleX(-1)`; filenames, paths and versions carry
  `dir="ltr"`.
- No images. All three product views are built from DOM with `aria-hidden`.
- No invented claims: every number on the page comes from the app or the
  release (16 connections, 0 accounts, 1 database, MIT, version).
