# Zylra — Calm All-Day Visual Directions & Navigation Smoothness Study

**Status:** proposal for owner decision · **Date:** 2026-12-24 · **Scope:** research + design only (this file is the only change; no app code touched)

**How to read this:** Section 1 surveys real, popular open-source Tauri apps and what their UIs actually do. Section 2 audits Zylra's current visual and interaction system. Section 3 defines four implementable directions (tokens, layout, row anatomy, buttons, RTL, cost, risks) plus a comparison matrix and recommendation. Section 4 folds in the owner-provided navigation reference **Zyro-Optimizer** (sidebar indicator, page switching, command palette, modal presence, button feedback). Section 5 is the QA checklist for interaction smoothness. Section 6 lists the decisions needed from the owner.

---

## TL;DR

- **Survey:** 18 Tauri apps checked (stars as of **2026-12-24**); 12 app UIs were inspected through real screenshots or README captures, 2 more through hero/preview images only, 4 confirmed as Tauri but not inspected; 8 exclusion rows (10 candidates) were dropped as non-Tauri or unverifiable. Full table in Section 1.
- **What popular Tauri apps share:** native title bars; neutral sidebars with a *soft tint* active row (not a solid accent fill); 1px borders; faint or no shadows; one accent; right-aligned tabular numbers; light/dark parity; no gradients or glows. Zylra currently bends most of these in small ways that add up (Section 2).
- **Four directions** (Section 3):
  1. **Ledger** — warm paper and ink with a single amber stamp; a desk you keep open all day.
  2. **Dispatch** — cool off-white utility, flat panels, hairline rules, 32px controls; behaves like a native OS tool.
  3. **Reading Room** — sepia paper, terracotta, generous air; the queue treated like a well-set page.
  4. **Slate** — dark-first slate, cobalt accent, tabular mono figures; a quiet night instrument.
- **Recommendation: Ledger** (runner-up: **Dispatch** if native flatness and the closest match to Zyro's Windows 11 language are preferred; **Slate** if the owner lives in dark mode). All four pass every pair `npm run test:contrast` checks (numbers in each direction and in 3.6).
- **Navigation & buttons:** Section 4 re-implements the good ideas from Zyro-Optimizer — sliding inline-start indicator, persisted sidebar collapse, hash-routed tabs, eager page imports, keyed page enter, command palette on `Ctrl/Cmd+K`, exit-presence for dialogs, instant pressed feedback — with Zylra-specific adaptations (RTL, 6 locales, `aria-current`, focus trap, scroll memory, optimistic queue actions, reduced-motion kill switch). Zyro's 333 ms / 28px page entrance is deliberately **not** copied; 140–170 ms / 4–8px is recommended instead.

---

## 1. Research: what popular open-source Tauri apps actually look like

### 1.1 Method and limits

- Repo popularity read from the GitHub API on **2026-12-24** (Hoppscotch from its shields.io badge; all others exact API counts). Each candidate was checked for a real Tauri shell (presence of `src-tauri/` and a Tauri config) before counting it.
- **Only visual claims verified from a downloaded screenshot, README capture, or official site are listed.** Apps that were verified as Tauri but not inspected visually are marked "not inspected" and contribute no visual patterns.
- Stars move daily; treat these as a dated snapshot, not a ranking.
- The survey is about interface patterns that survive an 8-hour workday, not a code-quality ranking.

### 1.2 Verified Tauri apps

| App | Stars (2026-12-24) | What it is | UI verification | Patterns worth taking |
|---|---:|---|---|---|
| [Clash Verge Rev](https://github.com/clash-verge-rev/clash-verge-rev) | 167,306 | Proxy client (Win/macOS/Linux) | Light + dark screenshots viewed | Soft-blue active nav pill, 40px rounded icon tiles, 1px cards, top-right segmented mode switch, small traffic sparkline + memory figure at sidebar bottom |
| [cc-switch](https://github.com/farion1231/cc-switch) | 163,783 | AI provider switcher (Win/macOS/Linux) | Main + apps screenshots viewed | Cream ground, neutral sidebar pills, white bordered cards, single orange primary action, right-aligned quota figures, clean tabular provider list, soft-blue selected row |
| [Hoppscotch](https://github.com/hoppscotch/hoppscotch) | ≈81,000 (shields) | API client; Tauri desktop shell | Not inspected visually | None claimed |
| [Pake](https://github.com/tw93/Pake) | 64,721 | CLI that wraps web pages in Tauri | Not an app UI (CLI) | None claimed |
| [Jan](https://github.com/janhq/jan) | 46,862 | Local AI desktop client | Landing screenshot viewed | Pale ice sidebar fading to a white canvas, icon nav with shortcut hints, sparse section labels, very airy layout |
| [Spacedrive](https://github.com/spacedriveapp/spacedrive) | 39,946 | File manager | Screenshot viewed | Dark `#17171b` plane, blue icon nav, grey active pill, right inspector with labelled metadata sections, grid items with filename clamp + size |
| [dbx](https://github.com/t8y2/dbx) | 34,516 | Database client (Tauri) | README hero grid only; app UI not inspected | None claimed |
| [Readest](https://github.com/readest/readest) | 27,718 | E-book reader | Landing + reader theme dialog viewed | Warm paper reader, 3×4 "Aa" theme swatch grid with an unmistakable selected outline, custom-theme tile |
| [Screenpipe](https://github.com/screenpipe/screenpipe) | 22,851 | Screen/audio capture | Screenshot viewed | Wide white sidebar, sparse section labels, counts right-aligned, thin-bordered active row |
| [opcode](https://github.com/winfunc/opcode) | 22,501 | Claude Code GUI (Tauri) | Not inspected visually | None claimed |
| [GitButler](https://github.com/gitbutlerapp/gitbutler) | 22,140 | Git client | Light screenshot viewed | Warm beige ground, dense multi-column cards, teal primary, narrow icon rail, tinted lane headers |
| [Yaak](https://github.com/mountain-loop/yaak) | 19,680 | API client | Dark screenshot viewed | Dark 3-pane layout, colour-coded status numbers (200/301/404), method chips, monospace request text, hairline borders |
| [Pot](https://github.com/pot-app/pot-desktop) | 19,269 | Translation popup utility | Screenshot viewed | Compact floating dark panel, 16px radius, provider cards, single cyan action chip |
| [Seelen UI](https://github.com/eythaann/Seelen-UI) | 19,173 | Windows desktop shell | Desktop preview only; not app chrome | None claimed |
| [PakePlus](https://github.com/Sjj1024/PakePlus) | 16,764 | GUI wrapper around Pake (Tauri) | Not inspected visually | None claimed |
| [OmniGet](https://github.com/tonhowtf/omniget) | 15,090 | Media downloader | README capture viewed | Dark `#121317`, single centred paste input with "+" affordance and a "Paste Ctrl+V" chip, very sparse canvas |
| [NoteGen](https://github.com/codexu/note-gen) | 13,163 | Note / AI writing app | Screenshot viewed | Cream note list with small coloured tag chips, editor + AI columns, quiet bottom status bar |
| [Open Video Downloader](https://github.com/jely2002/youtube-dl-gui) | 9,938 | youtube-dl GUI | Screenshot viewed | Dark rows: thumbnail left, title, two format/quality chips, duration/size, vertical action rail, bottom status strip ("Ready to download! 2 items queued."), one green accent |

### 1.3 Verified visual patterns (screenshots only)

1. **Native chrome is the norm.** Popular Tauri apps keep the OS title bar or a thin custom bar with explicit drag region; none of the inspected apps relies on a heavy in-app header. Zylra already uses native decorations — keep them.
2. **Sidebar active states are quiet.** Clash Verge Rev uses a soft-blue pill, cc-switch a subtle tinted row, Screenpipe a thin-bordered row, Jan an icon rail with hints. *No inspected app fills the active nav row with its full accent colour.* Zylra's solid-accent active nav is the outlier.
3. **Borders do the structural work.** Thin 1px borders plus faint or absent shadows (cc-switch, Clash Verge Rev, Screenpipe, GitButler). Card shadows only appear on floating elements.
4. **One accent per app.** cc-switch: orange for the primary action only. Open Video Downloader: one green accent. GitButler: teal. Yaak's multi-colour appears only as data semantics (status codes), never as chrome decoration.
5. **Numbers are right-aligned and tabular.** cc-switch quota text, Screenpipe counts, Open Video Downloader sizes/durations, Yaak status codes. Labels are quiet, figures are precise.
6. **Density:** body text ~12–14px, row titles ~15–16px, controls ~32–40px, radii ~4–12px. Sparse uppercase labels exist only in Screenpipe and Clash-style group headers — never as a default kicker on every card.
7. **Light/dark parity, no gradients or glows.** Every inspected app has a real light and dark theme; none uses decorative gradient text, clipped shard art, or glowing selected states.
8. **Colour-rich content lives inside neutral chrome.** NoteGen's coloured tags, Readest's book covers, and file thumbnails carry colour; the surrounding UI stays grey/neutral.
9. **Downloaders converge on the same row grammar.** Thumbnail → title → format/quality chips → duration/size → a small action cluster; and a one-line queue status summary at the bottom or the composer (Open Video Downloader, OmniGet). Zylra's data is already richer; the grammar is sound, the ornament around it is not.
10. **Theme pickers as swatches.** Readest's theme dialog (a grid of "Aa" tiles with a clear selected outline and a custom tile) is a better pattern for Zylra's Settings than three dropdowns.

### 1.4 Excluded after verification

| Candidate | Why excluded |
|---|---|
| RustDesk | Flutter + Rust; no Tauri |
| Chatbox | Electron dependencies; no `src-tauri` |
| Cap | Desktop moved to `apps/desktop-gpui` (GPUI); only leftover Tauri config |
| VidBee | Electron |
| EcoPaste | Moved to `ayangweb/EcoPaste`; no Tauri files at the checked paths |
| MoeKoeMusic | No Tauri |
| `zzzgydi/clash-verge` | Old repo; no `tauri.conf` at tested paths; superseded by Clash Verge Rev |
| open-pencil, nuclear, openhuman | No Tauri confirmed |

### 1.5 Owner-provided navigation reference: Zyro-Optimizer

[snarefps/Zyro-Optimizer](https://github.com/snarefps/Zyro-Optimizer) — **17 stars** as of 2026-12-24, Rust + Tauri v2 + React + Tailwind, Windows-only, last push 2026-11-30. It is a young repo, **not** part of the high-star survey above; it is cited because the owner asked for its navigation smoothness to be studied. Two screenshots (`docs/screenshots/darkmode.png`, `lightmode.png`) and the main-branch renderer source were inspected. Full analysis, with file/line citations and an adopt/adapt/skip verdict per mechanism, is in **Section 4**.

---

## 2. Current Zylra audit

Source: `src/styles.css` (4,935 lines), `src/App.tsx`, `src/components/DownloadsView.tsx`, `HistoryView.tsx`, `SettingsView.tsx`, `Dialog.tsx`, `scripts/check-contrast.mjs`, and the screenshots in `docs/screenshots/` (dark, light, RTL).

### 2.1 What works and should stay

- **Token architecture:** semantic aliases over OKLCH-verified ramps, light/dark via `data-theme`, accent via `data-accent`. Keep the schema even if the palette changes.
- **Typography families:** IBM Plex Sans Arabic for Arabic + Latin, Noto Sans SC / Devanagari companions, JetBrains Mono for figures and links; all self-hosted in `src/fonts.css` with `font-display: swap`. No new font files needed for any direction.
- **Queue machinery:** `@tanstack/react-virtual` with the `rangeExtractor` that keeps the focused row mounted; optimistic `pending` rows for newly added links; `live.ts` external store + `useVisibleInterval` for granular updates.
- **Composer flow:** paste/import/drag-drop, preview, mode (Auto/Audio/Mute), advanced options, archive panel. The flow is good; the ornament around it is the problem.
- **Settings persistence:** `saveSettings` is already optimistic with rollback (`App.tsx:933–954`). This is the pattern to extend to the queue and history.
- **RTL groundwork:** logical properties throughout, `html[dir="rtl"]` rules for the drawer and a few special cases; six locales (en, ar, fr, hi, ru, zh-CN).
- **Focus-visible:** 16 rules already present; keyboard shortcut baseline in `App.tsx:1081–1144`.
- **Keep:** native window decorations; density toggle; 3-column quick-filter concept (restyle it); existing `docs/screenshots` assets; `html.app-hidden` animation pausing (`styles.css:2659`).

### 2.2 What creates fatigue (change list)

| # | Source of fatigue | Evidence | Change |
|---|---|---|---|
| 1 | Gem-shard / facet art | `.facet-art` (`styles.css:741`) used in the sidebar telemetry card and `.rail-cta` (`styles.css:2214`); per-accent `--gem-shard` gradients | Delete |
| 2 | 248px right insight rail | `.downloads-rail` (`styles.css:2071–2083`); collapses to a 2-col grid ≤1319px (`:2335`) | Retire; move storage total to one meta line in the queue header |
| 3 | `//` title slash | `.title-slash` (`styles.css:1158`), rendered in every page title (`App.tsx:1361–1363`) | Delete |
| 4 | Uppercase micro-eyebrows | 6 `text-transform: uppercase`; `.eyebrow` at 10px / 700 / 0.09em (`styles.css:1064`, `:1239`) | Sentence-case labels at 11px, no letter-spacing |
| 5 | Font-size sprawl | 18 distinct px sizes from 9.5px to 38px (9.5, 10, 10.5, 11, 11.5, 12, 12.5, 13, 14, 15, 16, 17, 18, 19, 20, 22, 24, 38); nothing below 11px | 7-step scale (Section 3.0), nothing below 11px |
| 6 | Radius sprawl | 18 distinct px radius values | 4–5 tokens per direction |
| 7 | Too many accents live at once | 78 `var(--accent)` uses vs 4 for `--accent-2` and 6 for `--accent-3`; 42 `data-accent` references across 5 palettes, each palette defining 3 accents; hero Download uses the teal `accent-3` while nav uses `accent` | One accent per direction; hero action uses `--accent` |
| 8 | Solid accent active nav | `.nav-item.active` background `var(--accent)` (`styles.css:585–591`) | Tinted `--accent-soft` row + 3px sliding bar + `--accent-ink` label |
| 9 | Glowing selected status chip | `.status-chip.selected` adds a coloured glow shadow + `translateY` (`styles.css:696+`) | Quiet tile: `--accent-soft` fill, 1px `--accent` border, no shadow, no transform |
| 10 | Shadows on controls | `--shadow-control` (`styles.css:159`, `:264`), used by `.icon-button` (`styles.css:1189`) | Border only |
| 11 | Gradient / clip / shadow noise | 20 `linear-gradient`, 3 `radial-gradient`, 3 `clip-path`, 50 `box-shadow` declarations | Only popover/dialog shadows remain |
| 12 | `transition: all` | `styles.css:1753` (segmented control) | Explicit properties only |
| 13 | Individually coloured fallback thumbnails | `.thumb-fallback` with 7 `--c-*` colours | Neutral `surface-2` tile + category glyph; colour comes only from real thumbnails |
| 14 | Sidebar overload | brand + nav + 3 status chips + telemetry card + turtle + theme + language | Nav + one-line telemetry + turtle/theme/language (chips in open question #4) |
| 15 | Template-feel card geometry | 18px card radius, card shadows, 24px page title, 1120px column | 8–16px radii, mostly flat, single column ≤1040px |

### 2.3 Current anatomy (measurements)

| Region | Current spec |
|---|---|
| Shell | `.app-shell` grid `var(--sidebar)` 236px + 1fr; `.sidebar` flex column, gap 24px, padding 24px 18px 18px, bg `--sidebar-bg`; brand mark 38px |
| Nav | `.nav-item` padding 10px 12px, radius 8px, weight 600, muted text; active = solid accent fill; badge 11px mono-ish |
| Sidebar extras | 3 status chips (icon 22px + count + caption); telemetry card (eyebrow "TOTAL SPEED", 19px mono figure, sparkline, active count, gem backdrop); turtle button; 36px theme segmented; 38px language pill + popover |
| Topbar | sticky; padding 22px 0 16px; `h1` 24px/700 with `//`; 12px muted subtitle; two 34px icon buttons with `--shadow-control` |
| View | max-width 1120px, gap 20px; `.card` surface + 1px border + 18px radius + `--shadow`; `transition: border-color, box-shadow` |
| Composer | `.composer.card`; header row (title 16px, hint 12px, Paste/import/clear); `.composer-main` grid `1fr 316px`; mono textarea min-height 104px; 48px `--accent-3` Download; preview panel; options row; advanced toggle; archive panel |
| Download row | `<li class="download-card card {status}">`: 74px thumb, body gap 7px; title 14px clamp-2 + host 12px; category pill, status pill (dot + label), archive chip + optional archive track; 6px progress + 36px mono value; 11px stats line (bytes, speed, ETA, error, schedule, sparkline); ghost Pause/Resume, primary small Play, overflow menu (portal, up to ~10 items) |
| Right rail | 248px column: storage ring card, storage copy, CTA card with serif quote mark (`Georgia`), active-connections multi-colour bar |
| Responsive | 1319px: rail becomes 2-col then 1-col (760px); 980px: composer 1-col; 860px: sidebar becomes overlay drawer with scrim + `.nav-toggle`; 760/640px trims; height media at 740px and 690px compress sidebar |
| Window | default 1180×800, min 820×600 (`src-tauri/src/lib.rs:154–155`), native decorations |
| Motion today | 39 `transition:` rules (mostly 120–180ms); modal enter-only `fade 140ms` / `rise 180ms` (`styles.css:3438–3456`); toast `rise 180ms`; one `prefers-reduced-motion` block (preparing bar, `styles.css:2651`); `backdrop-filter: blur(10px)` (`:4151`); `filter: brightness(1.07)` (`:4338`) |

### 2.4 Interaction & navigation audit

| # | Finding | Evidence | Impact | Addressed in |
|---|---|---|---|---|
| 1 | No route state | `const [tab, setTab] = useState<Tab>("downloads")` (`App.tsx:488`); no hash sync | Reload always lands on Downloads; no back/forward; cannot deep-link a tab | 4.3 |
| 2 | Lazy views flash a loading state | `HistoryView`, `SettingsView`, `ExtensionView` are `React.lazy` (`App.tsx:65–78`); `<Suspense fallback={<div className="loading">…}>` (`App.tsx:1396`) | First switch to a tab can show an 80px-padded "Loading…" page for a frame or more | 4.5 |
| 3 | Tab switch is an instant content swap; scroll is shared | No keyed transition on views; `.app-main` is the single scroller (`styles.css:1131–1138`), `scrollTop` persists across tabs | Returning to a tab can land mid-page; no sense of arrival | 4.5 |
| 4 | Active nav lacks `aria-current` | Nav buttons at `App.tsx:1179–1197` set only a class | Screen-reader users cannot tell the current page | 4.3 |
| 5 | Modal has no exit presence or focus management | `Dialog.tsx` mounts conditionally; CSS has enter animations only (`styles.css:3438–3456`); Escape closes, no focus trap, no focus restore | Dialogs vanish abruptly; keyboard focus escapes behind the dialog | 4.6 |
| 6 | Sidebar drawer exists but has no desktop collapse | Overlay ≤860px with 200ms transform + RTL rule (`styles.css:3616–3656`); no desktop collapse; no `inert`/focus handling while open | Wide windows waste 236px; mobile drawer is mouse-friendly but not fully keyboard-contained | 4.3 |
| 7 | Shortcut gaps and a collision-in-waiting | `Ctrl/Cmd+N` and `Ctrl/Cmd+K` both focus the composer (`App.tsx:1102–1112`); `Ctrl/Cmd+1–4`, `Ctrl/Cmd+R`, `Ctrl/Cmd+Shift+V`, `?`, Escape exist; no command palette, no `Ctrl/Cmd+,` | Adopting the standard `Ctrl/Cmd+K` palette means moving composer focus to `Ctrl/Cmd+N` only | 4.4, 4.8 |
| 8 | Queue actions wait on IPC, then refresh three stores | `act()` awaits the action, then `onChanged()` (`DownloadsView.tsx:1376–1387`); `refreshAll` runs queue + telemetry + archives in parallel (`App.tsx:662–664`); only add-link has optimistic rows | Pause/resume/retry/cancel-archive can feel laggy; a failed refresh can make a succeeded click look ignored | 4.7 |
| 9 | History mutations are await-then-refresh | `clear` (`HistoryView.tsx:221–232`), `run` (`:234–245`), `removeEntry` (`:246–253`) | Delete/clear feel slow; no rollback model | 4.7 |
| 10 | Turtle toggle awaits IPC before flipping UI | `App.tsx:974–988` | Visible delay on a two-state switch | 4.7 |
| 11 | Settings save is already optimistic | `App.tsx:933–954` (sets state, rolls back on error) | The right pattern; reuse for 8–10 | 4.7 |
| 12 | Motion hygiene gaps | `transition: all 140ms ease` (`styles.css:1753`); `backdrop-filter` (`:4151`); `filter: brightness` (`:4338`); only 3 `:active` rules; `prefers-reduced-motion` only for preparing-bar; `.app-hidden *` pause exists (`:2659`) | Repaints, non-compositor animation, almost no pressed feedback, reduced-motion users still get transitions | 4.7, Section 5 |
| 13 | State feedback semantics are thin | 2 `role="status"` (Toast, player-loading), zero `aria-busy`, no row-level live state | Pending actions are silent to assistive tech | 4.7, Section 5 |
| 14 | Keyboard baseline is good | `App.tsx:1081–1144`: typing guard, overlay guard, digit navigation, quick paste, `?`, Escape | Keep all of it; extend, don't rewrite | 4.4 |

### 2.5 Contrast-test reality (risk for any restyle)

- **Baseline:** `node scripts/check-contrast.mjs` (`npm run test:contrast`) passes on the current stylesheet (exit 0: shade scales for 19 app ramps + 9 site ramps × 11 steps, then all contrast pairs × 5 accents × light/dark, plus the separate website check).
- **What it gates:** 20 pairs per theme per accent, including `--accent`, `--accent-3` and their soft/ink families, text/bg and text/surface ≥ 7:1, muted and text-soft ≥ 4.5:1, and each of danger/warning/success/info on surface and on its 14% soft composite ≥ 4.5:1. Every `--name-50…950` family must contain all 11 hex steps in strictly descending luminance.
- **Why restyling is risky here:** the current stylesheet runs 5 accents × 2 themes × 3 accent families (`accent`, `accent-2`, `accent-3`) and 42 `data-accent` blocks; every new accent or semantic value must satisfy all three families at once. A palette swap that skips `--accent-ink`, `--accent-soft`, or `--accent-3*` will pass eyeballing and fail the script.
- **How this proposal contains the risk:** each direction publishes solid hex for `--accent-soft` (equal to the 14% accent-on-surface mix), explicit `--accent-ink` and `--accent-contrast`, aliases `--accent-3*` to `--accent*` (so the extra checks stay green), and avoids naming any new variable with a `-NN` shade suffix. All four directions were re-checked against the script's 20-pair rules (Section 3.0–3.4, Appendix D).
- **When accents collapse:** remove the unused accent blocks and trim `appAccents` in the same commit; leaving a name in `appAccents` without its CSS block makes the script resolve undefined variables and fail.

---

## 3. Design directions

All four directions share the same **layout skeleton, row anatomy, interaction model and motion budget**. They differ in temperature, accent, shape, density, and air. The owner can therefore pick a palette and later borrow another direction's density without touching markup.

### 3.0 Shared foundation (applies to every direction)

**Type system — families unchanged**

- `--font-sans`: IBM Plex Sans Arabic → Noto Sans SC → Noto Sans Devanagari → Noto Sans → system.
- `--font-mono`: JetBrains Mono → IBM Plex Sans Arabic → Noto Sans SC.
- No new font files. In every direction the **scale collapses from 18 px sizes to 7 steps**:

| Token | px / line | Weight | Use |
|---|---|---|---|
| `--fs-micro` | 11 / 16 | 550 | Sentence-case labels, chip captions, kicker replacement |
| `--fs-meta` | 12 / 18 | 400–500 | Host, dates, bytes, helper text, table cells |
| `--fs-body` | 13 / 20 | 400 | Body copy, inputs, buttons (Reading Room uses 14) |
| `--fs-row` | 14 / 20 | 600 | Download and history row titles (Reading Room 15) |
| `--fs-title` | 15 / 22 | 600 | Card and composer titles |
| `--fs-figure` | 19 / 24 | 500 mono | Telemetry figure, queue headline numbers |
| `--fs-h1` | 20–24 / 28–32 | 650 | Page title: Dispatch 20, Ledger/Slate 22, Reading 24 |

- Rules: no uppercase transforms except user data; no letter-spacing below 11px; never apply negative tracking to Arabic (`:lang(ar) { letter-spacing: 0 }`); Arabic line-height 1.6, Devanagari 1.65; mono is for figures, IDs, sizes, speeds, URLs, and keyboard keys — never for sentences; all figures `font-variant-numeric: tabular-nums`.

**Type for mixed scripts and six languages**

- `en`, `fr`, `ru`, `zh-CN`, `hi`, `ar`. Latin + Arabic come from IBM Plex Sans Arabic; Chinese from Noto Sans SC; Devanagari from Noto Sans Devanagari; Cyrillic and French diacritics currently fall through to the Noto Sans/system tail — check 600-weight rendering on Windows (Segoe UI) and, if it looks mismatched, bundle IBM Plex Sans for Cyrillic in a later pass (not required for any direction).
- User-supplied titles (file names, URLs) get `dir="auto"` and are wrapped in `unicode-bidi: plaintext`, so an English filename inside an Arabic UI does not scramble punctuation.
- Numbers inside translated sentences are wrapped in `<bdi>` when they sit next to RTL text.
- Budget for text expansion: French/Russian +20–35% vs English; sidebar labels ellipsize; buttons never have fixed widths (min-width 64px); filter tabs may scroll horizontally only under 640px; Settings rows stack their control under the label below 640px.

**Token schema — keep existing variable names**

| Role | Variables | Notes |
|---|---|---|
| Planes | `--bg`, `--sidebar-bg`, `--surface`, `--surface-2`, `--surface-3` | Drop/alias `--bg-deep`, `--input-bg` if unused |
| Lines | `--border`, `--border-strong` | 1px; focus ring uses accent |
| Text | `--text`, `--text-soft`, `--muted`, `--muted-2` | `muted-2` reserved for disabled labels only |
| Accent | `--accent`, `--accent-strong`, `--accent-contrast`, `--accent-soft` (14% tint), `--accent-ink` | `--accent-hover` / `--accent-pressed` added as explicit values or color-mix |
| Controls | `--ctl-bg`, `--ctl-hover`, `--ctl-pressed` | Mirrors Zyro's `--ctl*` idea; replaces per-component surface guesses |
| Semantic | `--success`, `--warning`, `--danger`, `--info` (+ 14% mixes) | Keep current values except where a direction table says otherwise |
| Legacy accents | `--accent-2` (unused), `--accent-3*` | Alias `--accent-3*` to `--accent*` so primary actions and the contrast test stay valid; remove later |
| Shape | `--radius-xs`, `--radius-sm`, `--radius`, `--radius-lg`, `--radius-pill` | Replaces 18 loose radii |
| Elevation | `--shadow`, `--shadow-float` | Delete `--shadow-control` |
| Motion | `--dur-instant`, `--dur-hover`, `--dur-fast`, `--dur-page`, `--dur-nav`, `--ease-enter`, `--ease-move`, `--ease-exit` | Values below |

**Motion tokens (adapted from Zyro, compressed)**

| Token | Value | Use |
|---|---|---|
| `--dur-instant` | 0ms | Pressed feedback (state applies in the same frame) |
| `--dur-hover` | 90ms | Hover colour changes |
| `--dur-fast` | 140ms | Menus, toasts, modal/palette exit, tooltips |
| `--dur-page` | 140–170ms (per direction) | Keyed page enter |
| `--dur-nav` | 200–260ms (per direction) | Nav indicator glide, sidebar collapse, segmented thumb |
| `--ease-enter` | `cubic-bezier(0.1, 0.9, 0.2, 1)` | Entrances (Zyro's `--ease-in`) |
| `--ease-move` | `cubic-bezier(0.55, 0.55, 0, 1)` | Spatial moves (Zyro's `--ease-move`) |
| `--ease-exit` | `cubic-bezier(0.7, 0, 1, 0.5)` | Exits (Zyro's `--ease-out`) |

Reduced motion: a global `@media (prefers-reduced-motion: reduce)` rule sets animation and transition durations to 0.01ms and scroll-behavior to auto; every JS timer-driven presence effect checks `matchMedia('(prefers-reduced-motion: reduce)')` and exits with 0ms. Only `transform`, `opacity`, and colour properties are animated, except the one documented exception: the sidebar width during desktop collapse (Section 4.3).

**Layout frame (all directions)**

- Window unchanged: 1180×800 default, 820×600 minimum, native decorations.
- Sidebar 228px expanded / 64px icon rail collapsed / overlay drawer ≤860px (width 268px).
- Main column: sticky topbar 56px; page content max-width 1040px (Reading Room 1000px); padding 0 28px 36px (Reading Room 0 36px 44px; Dispatch 0 24px 28px).
- Downloads view is a **single column** in all four directions (the 248px rail retires). Filter row = tabs with counts on the left, one meta line ("42.1 GB free") on the right.
- Other views: History (search + day-grouped rows), Extension (status card + 3-step guide), Settings (sections + theme swatches). Z-order: base → sticky topbar → menus/popovers → modal/palette → toast.
- Breakpoints kept: 980px (composer 1 column), 860px (drawer), 640px (stack controls); height media for short windows (≤740px, ≤690px) stay.

**Shared download-row anatomy (replaces the current pill-heavy row)**

```
┌────────────────────────────────────────────────────────────────────────────┐
│ [64×64]  File name, up to 2 lines (dir=auto)                [Pause]   [⋯]  │
│  thumb   site.com · 720p · 84.2 MB · 2m left                              │
│          ━━━━━━━━━━━━━━━━━━━━━━━━━━━━░░░░░░░░░░░░░░░░░░░░░░░░░░░░    62%  │
│          Archive · Running 3/5 · verifying when done        (archive only) │
└────────────────────────────────────────────────────────────────────────────┘
```

- **Title row:** 64px thumbnail (radius per direction), 14–15px semibold title clamp-2, one 12px meta line. Status is a **6px dot + word** inside the meta line, not a pill. Category ("Video", "Audio", "Archive") is a plain micro-label, not a coloured chip.
- **Primary action always visible** (`Pause` / `Resume` / `Retry`); the overflow `⋯` button is always visible. Secondary actions (copy URL, open folder, remove, schedule details, archive actions) live in the menu; nothing is hover-only.
- **Progress:** 4px track (`--surface-3`) + fill (`--accent`); 12px tabular value right-aligned. Paused fill is `--muted`; queued shows an empty track with the word "Queued"; completed shows "Saved 2m ago" and a Play/Open primary action; error replaces the bar with a one-line `--danger` message + Retry + "Details" (copies the error text) — row-level errors never open a modal.
- **Archive jobs:** same row with an archive glyph; the sub-line reads "Archive · Running 3/5" and the row carries a second 3px track for the archive stage (queued → running → verifying → done / failed / canceled). Verifying uses the same accent bar; failure uses the danger text line.
- **yt-dlp / playlist:** a parent row (playlist title, item count, aggregate progress) with indented child rows at 44px height (32px thumb optional, no per-child progress bar, just index + title + size + status word). Children are keyboard-reachable and collapsible via a disclosure button with `aria-expanded`.
- **Preparing links** (existing `pendingRows`): keep, but animate opacity only (no translate), 900ms ease-in-out, disabled under reduced motion.
- **Row-level states:** queued, preparing, downloading, paused, completed, error, canceled, archive queued/running/verifying/done/failed/canceled. During an optimistic mutation the row gets `aria-busy="true"`, the action shows a 14px spinner in place of its icon, and the label stays put (no width shift).
- **Empty state:** a 32px line glyph, one sentence ("Nothing queued. Paste a link to start."), and a single secondary action (Paste / focus composer). **Error state:** inline text + retry, never a full-page illustration.
- **List behaviour:** keep virtualization + focus retention; rows are memoized so an optimistic update re-renders one row, not the list.

**Iconography (shared):** existing inline SVG `Icon` set only; 1.7px stroke, sizes 16 / 18 / 20 (activity/refresh 18, close 16, play 16), 24 viewBox. No emoji, no mixed filled/outline styles. Direction-sensitive icons (chevron, back/forward, panel toggle, indent) flip in RTL; play/pause, download, and progress bars do not. Category fallback tiles use one neutral glyph per family (video, audio, archive, file, playlist).

### 3.1 Direction A — Ledger

**Concept.** Ledger treats Zylra like a well-kept desk: warm paper, near-black ink, and a single amber stamp. Nothing glows and nothing floats; structure comes from hairlines, spacing, and a disciplined type scale. Status is a word and a thin bar, not a badge. Light is the default (as it is today), and dark mode is a warm charcoal rather than pure black, so evening sessions keep the paper-like calm (verified references: cc-switch cream ground + single orange primary; Clash Verge Rev light sidebar and 1px cards; Readest's swatch-based theme dialog).

**All-day rationale (8 hours).** Warm off-white at `oklch(97% 0.004 91)` avoids the blue glare of cool whites; the amber accent appears only on the primary action, the active row/bar, progress fill, focus ring, and links, so the eye never has to re-parse colour. Rows are flat, separated by 1px lines and 8px gaps, which keeps long scrolls free of shadow noise. The risk is "beige mush", guarded by distinct plane steps and a hard rule against nested bordered cards.

**Palette & contrast.** All 20 pairs in `npm run test:contrast` pass with single-accent aliasing (see 3.6). Key ratios light / dark: text on surface 17.91 / 15.27; text on bg 16.29 / 16.47; muted on surface 6.45 / 6.87; accent with ink 5.18 / 8.51; accent-ink on surface 7.42 / 9.26 and on accent-soft 6.03 / 7.18; semantic colours on surface are 5.64–6.70 light and 6.21–10.33 dark.

| Token | Light hex | Light OKLCH | Dark hex | Dark OKLCH |
|---|---|---|---|---|
| `--bg` | `#f5f4f1` | 97% 0.004 91 | `#131312` | 19% 0.002 107 |
| `--sidebar-bg` | `#efede9` | 95% 0.006 85 | `#171716` | 20% 0.002 107 |
| `--surface` | `#ffffff` | 100% 0.000 90 | `#1b1b1a` | 22% 0.002 107 |
| `--surface-2` | `#f7f6f3` | 97% 0.004 91 | `#222220` | 25% 0.004 107 |
| `--surface-3` | `#eae8e3` | 93% 0.007 89 | `#2b2b28` | 29% 0.005 107 |
| `--border` | `#e2dfd9` | 90% 0.009 85 | `#2e2d2a` | 30% 0.006 92 |
| `--border-strong` | `#ccc8c0` | 83% 0.012 85 | `#46443f` | 39% 0.009 89 |
| `--text` | `#181715` | 20% 0.004 85 | `#f3f1ec` | 96% 0.007 89 |
| `--text-soft` | `#383530` | 33% 0.010 81 | `#d8d5ce` | 87% 0.010 87 |
| `--muted` | `#625e57` | 48% 0.012 82 | `#a8a39a` | 72% 0.014 82 |
| `--accent` | `#c2410c` | 55% 0.174 38 | `#f09a4a` | 76% 0.140 61 |
| `--accent-contrast` | `#ffffff` | 100% 0.000 90 | `#1c0d02` | 18% 0.035 61 |
| `--accent-soft` | `#f6e4dd` | 93% 0.022 43 | `#392d21` | 31% 0.027 67 |
| `--accent-ink` | `#96360e` | 47% 0.138 40 | `#f1b174` | 81% 0.108 64 |
| `--success` | `#0b7550` | 50% 0.106 162 | `#34d399` | 77% 0.153 163 |
| `--warning` | `#96580c` | 52% 0.114 63 | `#fbbf24` | 84% 0.164 84 |
| `--danger` | `#bf332a` | 54% 0.178 28 | `#ff6b6b` | 71% 0.181 23 |
| `--info` | `#1d4ed8` | 49% 0.217 264 | `#60a5fa` | 71% 0.143 255 |

State fills — `--ctl-bg / --ctl-hover / --ctl-pressed`: light `#ffffff / #f4f2ee / #e9e6e0`; dark `#242422 / #2e2e2b / #1f1f1d`. Accent hover → pressed: light `#ae3c0d → #99370e`; dark `#f0a45d → #d18742` (accent contrast stays ≥ 6.0 in every state).

**Type, density, shape.** `--fs-h1` 22/28; row title 14; body/controls 13; meta 12; micro 11; figure 19 mono. Controls 36px (small 30, compact 32); icon buttons 34px; inputs 36px; segmented 32px. Radii: `--radius-sm` 8 (small controls), `--radius` 10 (controls), row 12, cards 14, thumbnails 8. Sidebar 228 → 64. Card padding 16px 18px; row padding 12px 14px; composer padding 16px 18px. Elevation: cards and controls are border-only; `--shadow-float` = `0 12px 32px rgb(24 23 21 / 0.14), 0 0 0 1px var(--border)` for menus/dialogs only.

**Main window (ASCII, Downloads).**

```
┌────────────────────┬───────────────────────────────────────────────────────────────┐
│ ◆ Zylra            │ Downloads                                                     │
│   tagline          │ 3 active · 18 queued · 42 done                        [⌘K] [↻] │
│                    │                                                               │
│ ▸ Downloads     3  │ ┌───────────────────────────────────────────────────────────┐ │
│   History          │ │ Paste links…                                     [Paste] │ │
│   Extension        │ │ [ …                                                       ] │ │
│   Settings         │ │ Auto ▾  Folder: Downloads ▾  More ▾         [ Download ]  │ │
│                    │ └───────────────────────────────────────────────────────────┘ │
│ 4.2 MB/s · 3 live  │  All 12   Active 3   Queued 18   Done 42       42.1 GB free  │
│ ▁▂▃▅▃▂▁            │                                                               │
│                    │ ┌───────────────────────────────────────────────────────────┐ │
│ [turtle] [☀|☾] [EN]│ │ [thumb] File name, two lines max             [Pause] [⋯] │ │
│                    │ │         site.com · 720p · 84.2 MB · 2m left               │ │
│                    │ │         ━━━━━━━━━━━━━━━━━━━━━━━━━━━━░░░░░░░░░░░░░░  62%   │ │
│                    │ └───────────────────────────────────────────────────────────┘ │
│                    │ ┌───────────────────────────────────────────────────────────┐ │
│                    │ │ [thumb] Archive · photos-2026.zip            [Cancel] [⋯] │ │
│                    │ │         Archiving 3/5 files · 41%                         │ │
│                    │ │         ━━━━━━━━━━━━━━━━━░░░░░░░░░░░░░░░░░░░░░░░░░░       │ │
│                    │ └───────────────────────────────────────────────────────────┘ │
└────────────────────┴───────────────────────────────────────────────────────────────┘
```

- **Downloads:** composer card, tabs + storage meta, flat rows in a single column; sidebar holds nav, a one-line speed readout with a 24px sparkline, turtle, theme segmented, language pill. No chips, no gem art, no rail.
- **History:** same row card with search field and day labels (11px muted, hairline rule); "Clear history" is a subtle text button at the end of the filter row with a confirm dialog; remove is optimistic.
- **Extension:** one card: status line (Connected / Not installed), three numbered steps, secondary "Open browser guide" + primary "Install extension".
- **Settings:** single column max 760px; section headings 15/600; rows with label + description left, control right, 1px dividers; theme picker is a 3-tile "Aa" swatch row (Light selected, Dark, Follow accent) in the spirit of Readest's dialog.

**Row deltas.** Thumbnail 64px radius 8; row hover `--surface-2`; selected/focus-within keeps a 1px `--border-strong` + 2px accent focus ring on the row's focused control; progress 4px; archive sub-line uses `--accent-ink` label text; error text `--danger` 12px; no row lifts, no shadows, no gradient overlays.

**Button & control spec.**

| Control | Height | Radius | Padding-x | States (rest → hover → pressed → disabled / busy) | Motion |
|---|---|---|---|---|---|
| Primary | 36 | 10 | 14 | accent + accent-contrast → accent-hover → accent-pressed (0ms, no transform) → surface-2 + muted-2; busy: 14px spinner replaces leading icon, label fixed, `aria-busy` | hover 90ms ease-out, press 0ms, release 140ms |
| Secondary | 36 | 10 | 14 | surface + 1px border → surface-2 → surface-3 → transparent + muted-2 | same |
| Ghost / subtle | 36 | 10 | 10 | transparent + muted → surface-2 + text → surface-3 → muted-2 | same |
| Icon button | 34×34 | 10 | 0 | transparent → surface-2 → surface-3; icon 17–18px; pressed adds `scale(0.96)` | press 0ms |
| Input / select | 36 | 10 | 12 | surface + border → surface-2 → focus: 1px accent border + 2px accent ring; disabled surface-2 + muted-2 | hover 90ms |
| Segmented | 32 (thumb 26) | 9 | — | track surface-2; thumb surface + 1px border, translates 200ms `--ease-move`, no `transition: all` | 200ms |
| Row action (small) | 30 | 8 | 10 | ghost colours; 16px icon; pressed scale(0.94) on icon-only | 0ms |
| Focus ring (all) | — | — | — | `outline: 2px solid var(--accent); outline-offset: 2px` | immediate |

Reduced motion: all durations become 0ms; the busy spinner stops rotating and remains as a static ring beside an unchanged label.

**Navigation & motion.** 3px × 16px amber indicator glides via `translateY` at 240ms `--ease-move`; active row is `--accent-soft` with `--accent-ink` text; page enter is 150ms opacity + 6px rise (`--ease-enter`); sidebar collapse 240ms; palette/dialog exit 140ms; row hover 90ms. No horizontal motion except the RTL-aware drawer.

**Iconography, empty & error.** As shared. Empty queue: a 32px inbox glyph in `--muted-2`, one sentence, and a secondary "Paste from clipboard". Errors are inline rows with `--danger` text and Retry; the top-level bootstrap error keeps a centered card with "Retry" + "Open logs".

**RTL, six languages, implementation, risks.**

- RTL: indicator uses `inset-inline-start`; bar and row tint need no mirroring; drawer keeps the existing `html[dir="rtl"]` translateX flip; progress fills from inline-start; Arabic controls use 13px with line-height 1.6; palette arrows stay LTR.
- Implementation: **low**. Almost all of Phase 1 is token-only (`:root` planes, accent mapping onto existing `--amber-500` light / `--amber-300` dark ramps, radii, type sizes); markup work is deletions (shard, rail, slash, chips) plus the Settings swatch row. `--accent-3` aliases to `--accent` immediately; rename primary-action references later.
- Contrast-test risk: **low**. Same semantic token names; palette passes all 20 pairs. If the 5 accents are collapsed, update `appAccents` in `scripts/check-contrast.mjs` in the same commit.
- 8-hour failure modes: (a) *beige mush* — too many near-identical warm greys; guardrail: keep steps 19/22/25/29 L in dark and 97/100/97/93 in light, with visible 1px lines; (b) *amber overuse* — guardrail: accent allowed only on primary, active row/bar, progress, focus, links; (c) *card-in-card creep* — no bordered card inside a card except inputs and rows; (d) *warm dark drifting brown* — hold hue ≈ 90–107° and chroma ≤ 0.006 on planes.

### 3.2 Direction B — Dispatch

**Concept.** Dispatch is the native-OS answer: cool off-white, graphite ink, hairline rules, flat panels, 6px corners and 32px controls — the Windows 11 Settings language that Zyro-Optimizer sits in, adapted to a download queue. It is the most literal continuation of the Zyro learnings and the least "designed-looking" of the four: no shadows anywhere except popovers, orange reserved for the one action that matters. Light is default; dark is a cool blue-black (verified references: Screenpipe wide white sidebar with right-aligned counts and a thin-bordered active row; Clash Verge Rev light; Zyro-Optimizer's flat panels, 32px buttons, 4–6px radii, `--shadow-card: none`).

**All-day rationale (8 hours).** Cool white plus graphite is the most neutral long-session ground and pairs with every desktop wallpaper; flat surfaces mean long lists scroll without shadow repaints; 32px controls fit more rows in an 800px-tall window. The risk is utilitarian monotony, guarded by a confident type hierarchy, generous row spacing (10px 12px), and the single warm accent.

**Palette & contrast.** All 20 pairs pass with single-accent aliasing. Key ratios light / dark: text on surface 18.45 / 15.41; text on bg 16.90 / 16.57; muted on surface 6.00 / 6.76; accent with ink 5.18 / 8.97; accent-ink on surface 7.57 / 9.65 and on accent-soft 6.15 / 7.49; semantic on surface 5.64–6.70 light, 6.29–10.45 dark.

| Token | Light hex | Light OKLCH | Dark hex | Dark OKLCH |
|---|---|---|---|---|
| `--bg` | `#f3f5f8` | 97% 0.005 258 | `#0f1217` | 18% 0.011 261 |
| `--sidebar-bg` | `#eceff4` | 95% 0.007 261 | `#12161c` | 20% 0.014 258 |
| `--surface` | `#ffffff` | 100% 0.000 90 | `#161a21` | 22% 0.015 262 |
| `--surface-2` | `#f7f9fb` | 98% 0.003 248 | `#1c2129` | 25% 0.017 260 |
| `--surface-3` | `#e9edf2` | 94% 0.008 254 | `#252b35` | 29% 0.020 261 |
| `--border` | `#dfe4ec` | 92% 0.012 260 | `#262c37` | 29% 0.022 263 |
| `--border-strong` | `#c3cbd7` | 84% 0.019 258 | `#3a4352` | 38% 0.028 261 |
| `--text` | `#10141b` | 19% 0.016 262 | `#eef1f6` | 96% 0.007 261 |
| `--text-soft` | `#333b48` | 35% 0.025 260 | `#cfd6e1` | 87% 0.017 259 |
| `--muted` | `#5a6472` | 50% 0.026 257 | `#98a2b1` | 71% 0.025 258 |
| `--accent` | `#c2410c` | 55% 0.174 38 | `#ff9a3d` | 78% 0.159 59 |
| `--accent-contrast` | `#ffffff` | 100% 0.000 90 | `#1c0d02` | 18% 0.035 61 |
| `--accent-soft` | `#f6e4dd` | 93% 0.022 43 | `#372c25` | 30% 0.020 54 |
| `--accent-ink` | `#943510` | 46% 0.136 39 | `#fbb16d` | 82% 0.121 62 |
| `--success` | `#0b7550` | 50% 0.106 162 | `#34d399` | 77% 0.153 163 |
| `--warning` | `#96580c` | 52% 0.114 63 | `#fbbf24` | 84% 0.164 84 |
| `--danger` | `#bf332a` | 54% 0.178 28 | `#ff6b6b` | 71% 0.181 23 |
| `--info` | `#1d4ed8` | 49% 0.217 264 | `#60a5fa` | 71% 0.143 255 |

State fills — `--ctl-bg / --ctl-hover / --ctl-pressed`: light `#ffffff / #f1f4f8 / #e6eaf0`; dark `#1e242d / #28303b / #171c23`. Accent hover → pressed: light `#ad3c0e → #973610`; dark `#fda453 → #dd8738` (≥ 6.1 contrast with ink in all states).

**Type, density, shape.** `--fs-h1` 20/26 (600); row title 14/20; body/controls 13/18–20; meta 12/18; micro 11/16; figure 19/24. Controls 32px (small 28, compact 30); icon buttons 32px; inputs 32px; segmented 28px. Radii: `--radius-sm` 4 (checkbox, thumbnail), `--radius` 6 (controls), rows and cards 8, popovers 8. Sidebar 228 → 64. Card padding 14px 16px; row padding 10px 12px; composer padding 14px 16px. Elevation: `--shadow: none`; `--shadow-float` = `0 10px 24px rgb(16 20 27 / 0.14), 0 0 0 1px var(--border)`.

**Main window (ASCII, Downloads).**

```
┌────────────────────┬───────────────────────────────────────────────────────────────┐
│ ◆ Zylra            │ Downloads                                                     │
│                    │ 3 active · 18 queued · 42 done                        [⌘K] [↻] │
│ [ Search  Ctrl K ] │                                                               │
│                    │ ┌───────────────────────────────────────────────────────────┐ │
│ Library            │ │ Paste links…                                     [Paste] │ │
│ ▸ Downloads        │ │ [ …                                                       ] │ │
│   History          │ │ Auto ▾  Folder: Downloads ▾  More ▾         [ Download ]  │ │
│   Extension        │ └───────────────────────────────────────────────────────────┘ │
│ ─────────────────  │  All 12   Active 3   Queued 18   Done 42       42.1 GB free  │
│ ⚙ Settings         │ ───────────────────────────────────────────────────────────── │
│                    │ ┌───────────────────────────────────────────────────────────┐ │
│ 4.2 MB/s · 3 live  │ │ [thumb] File name, two lines max             [Pause] [⋯] │ │
│ ▁▂▃▅▃▂▁            │ │         site.com · 720p · 84.2 MB · 2m left               │ │
│ [turtle][☀|☾][EN]  │ │         ━━━━━━━━━━━━━━━━━━━━━━━━━━━━░░░░░░░░░░░░░░  62%   │ │
│                    │ └───────────────────────────────────────────────────────────┘ │
│                    │ ┌───────────────────────────────────────────────────────────┐ │
│                    │ │ [thumb] Archive · photos-2026.zip            [Cancel] [⋯] │ │
│                    │ │         Archiving 3/5 files · 41%                         │ │
│                    │ └───────────────────────────────────────────────────────────┘ │
└────────────────────┴───────────────────────────────────────────────────────────────┘
```

- **Downloads:** flat composer; tabs are underlined tabs (2px accent underline, no pill); list rows with 8px radius and 1px border; sidebar has a palette-opening search field, a "Library" group label (11px sentence case, not uppercase), nav, a divider, Settings pinned at the bottom like Zyro, then the compact telemetry line and quick controls.
- **History:** a dense table — 11px header row (Name, Source, Size, When), 48px rows, mono sizes right-aligned, row hover `--surface-2`, actions revealed in an overflow menu; search sits at the top in a 32px field.
- **Extension:** flat status list (Checkmarks for installed pieces, one primary "Install extension", one secondary "Open guide"); no decoration.
- **Settings:** Windows-Settings layout — full-width rows with title + description on the left and control right-aligned, 1px separators between groups; theme picker as three flat swatch tiles (Light / Dark / Accent preview) using the Readest "Aa" idea.

**Row deltas.** Thumbnail 56px radius 4; row radius 8, padding 10px 12px; title 14/600; progress 4px; pause/resume is a 28px ghost icon button with a visible label on wide rows (icon-only below 640px, `aria-label`); archive row uses the same geometry; no lift, no shadow, no gradient.

**Button & control spec.**

| Control | Height | Radius | Padding-x | States (rest → hover → pressed → disabled / busy) | Motion |
|---|---|---|---|---|---|
| Primary | 32 | 6 | 11 | accent → accent-hover → accent-pressed (0ms) → surface-2 + muted-2; busy spinner 14px in the icon slot, label fixed | hover 90ms linear, press 0ms, release 140ms |
| Secondary | 32 | 6 | 11 | ctl-bg + 1px border → ctl-hover → ctl-pressed → transparent + muted-2 | same |
| Ghost | 32 | 6 | 8 | transparent + muted → ctl-hover + text → ctl-pressed | same |
| Icon button | 32×32 | 6 | 0 | transparent → surface-3 → surface-2 (dark theme pressed darkens); icon 16px; `scale(0.96)` while pressed | 0ms |
| Input / select | 32 | 4 | 10 | ctl-bg + border → ctl-hover → focus: 2px accent underline (Windows pattern) or 2px ring if it tests better; disabled muted-2 | 90ms |
| Segmented | 28 | 6 | — | track surface-2, thumb surface + border, transforms 180ms `--ease-move` | 180ms |
| Checkbox | 20 | 4 | — | border → accent fill on check, check stroke draws 140ms | 140ms |
| Focus ring (all) | — | — | — | 2px `--accent` (or 2px `--text` on accent surfaces) offset 1px | immediate |

Reduced motion: durations 0ms; spinner static; checkbox check appears without scaling.

**Navigation & motion.** 3px × 16px indicator, 200ms `--ease-move` (the snappiest of the four, closest to Zyro's 250ms at a smaller scale); page enter 140ms + 4px; sidebar collapse 220ms; palette 140ms enter, 140ms exit. Nothing scales or bounces. Active nav row = `--accent-soft` fill, `--accent-ink` label, 3px bar.

**Iconography, empty & error.** As shared; 16px glyphs inside 32px controls. Empty state: one line glyph, one sentence, one link-styled "Paste from clipboard" action. Errors: thin 2px row-level alternative? Keep inline text + Retry; use `--danger` text only (no red panels).

**RTL, six languages, implementation, risks.**

- RTL: all padding logical; the palette search hint uses `dir="ltr"` for `Ctrl K`; drawer flip stays; Settings rows switch to label-above-control below 640px so expanded French/Russian text never collides with the control.
- Implementation: **low for tokens, low–medium for deletions** (most of the work is removing shadows, rail, chips, gradient rules and adding the search field + table header in History). Highest visual alignment with the Zyro reference, so Section 4 mechanics land here with zero stylistic friction.
- Contrast-test risk: **low** (same token names; all pairs pass).
- 8-hour failure modes: (a) *admin-dashboard monotony* — guardrail: one expressive element per view only (the composer), generous row spacing, strong title weight; (b) *orange read as warning* — warning is ochre-brown `#96580c` (light) / yellow `#fbbf24` (dark) and never orange; keep orange strictly for primary/active/progress/focus; (c) *small targets* — 32px controls are fine for mouse; do not shrink below 28px, and keep row action hit areas ≥ 28px; (d) *flat everywhere* — popovers and dialogs need `--shadow-float` so layering stays legible.

### 3.3 Direction C — Reading Room

**Concept.** Reading Room is the warm editorial library: sepia paper, terracotta ink, generous air, and thin rules that behave like printed margins. The queue is treated like a well-set page rather than a control panel — fewer elements per row, larger titles, more breathing room, and a theme picker made of "Aa" swatches (verified references: Readest's warm reader and swatch dialog; NoteGen's cream list and status bar; GitButler's warm beige ground and dense cards — its teal accent is deliberately swapped for terracotta to stay in the paper family).

**All-day rationale (8 hours).** The lowest-glare option: paper `oklch(97% 0.011 85)` with soft ink `#231f19`; terracotta appears only on the primary, the active bar/row, progress, and focus. Larger 14px body and 15px row titles make scanning restful at arm's length. The risk is low density; guard it with a tight compact mode and a hard cap on row height.

**Palette & contrast.** All 20 pairs pass with single-accent aliasing. Key ratios light / dark: text on surface 16.12 / 14.53; text on bg 14.94 / 15.90; muted on surface 6.06 / 6.50; accent with ink 5.93 / 8.15; accent-ink on surface 7.89 / 9.31 and on accent-soft 6.42 / 7.10; semantic on surface 5.89–6.59 light and 7.29–8.65 dark.

| Token | Light hex | Light OKLCH | Dark hex | Dark OKLCH |
|---|---|---|---|---|
| `--bg` | `#f8f4ec` | 97% 0.011 85 | `#16140f` | 19% 0.010 89 |
| `--sidebar-bg` | `#f3eee3` | 95% 0.016 86 | `#1a1812` | 21% 0.012 92 |
| `--surface` | `#fffdf8` | 99% 0.007 89 | `#201d16` | 23% 0.014 88 |
| `--surface-2` | `#faf6ed` | 97% 0.013 87 | `#28241c` | 26% 0.016 85 |
| `--surface-3` | `#efe8db` | 93% 0.019 83 | `#322d23` | 30% 0.019 85 |
| `--border` | `#e4dccd` | 90% 0.022 83 | `#353026` | 31% 0.019 85 |
| `--border-strong` | `#cdc3b1` | 82% 0.027 82 | `#4d4638` | 40% 0.024 85 |
| `--text` | `#231f19` | 24% 0.013 78 | `#f3eee2` | 95% 0.017 88 |
| `--text-soft` | `#3f382e` | 34% 0.019 77 | `#d9d2c2` | 87% 0.023 87 |
| `--muted` | `#6a6053` | 49% 0.024 74 | `#a9a08f` | 71% 0.026 83 |
| `--accent` | `#a8431a` | 51% 0.143 40 | `#e9a36b` | 77% 0.110 59 |
| `--accent-contrast` | `#fffdf8` | 99% 0.007 89 | `#2a1608` | 22% 0.040 54 |
| `--accent-soft` | `#f3e3d9` | 93% 0.022 54 | `#3c3022` | 32% 0.029 71 |
| `--accent-ink` | `#853a1a` | 44% 0.112 42 | `#ecb68a` | 82% 0.086 60 |
| `--success` | `#2f6f4f` | 49% 0.084 159 | `#5cc191` | 74% 0.119 161 |
| `--warning` | `#855800` | 50% 0.105 75 | `#e3b25f` | 79% 0.116 79 |
| `--danger` | `#a8322a` | 49% 0.155 28 | `#f09186` | 75% 0.117 27 |
| `--info` | `#1d4ed8` | 49% 0.217 264 | `#7db4ff` | 76% 0.123 256 |

State fills — `--ctl-bg / --ctl-hover / --ctl-pressed`: light `#fffdf8 / #f6f1e6 / #ece6d9`; dark `#29251d / #332e24 / #211e17`. Accent hover → pressed: light `#983f1a → #883a1a`; dark `#eaac79 → #cb8f5e` (≥ 6.2 contrast with ink in all states).

**Type, density, shape.** `--fs-h1` 24/32 (650); row title 15/21; body/controls 14/21; meta 12/18; micro 11/16; figure 19/24. Controls 38px (small 32, compact 34); icon buttons 36px; inputs 38px; segmented 32px. Radii: `--radius-sm` 8, `--radius` 12 (controls), rows 12, cards 16, thumbnails 10. Sidebar 228 → 64. Card padding 18px 20px; row padding 14px 16px; composer padding 18px 20px; content max-width 1000px. Elevation: `--shadow` = `0 1px 2px rgb(35 31 25 / 0.05)` on cards; `--shadow-float` = `0 14px 36px rgb(35 31 25 / 0.16), 0 0 0 1px var(--border)`.

**Main window (ASCII, Downloads).**

```
┌──────────────────────┬─────────────────────────────────────────────────────────────┐
│ ◆ Zylra              │ Downloads                                                   │
│   a quiet library    │ 3 active · 18 queued · 42 done                      [⌘K] [↻] │
│                      │                                                             │
│  Downloads       3   │ ┌─────────────────────────────────────────────────────────┐ │
│  History             │ │ Paste links…                                   [Paste] │ │
│  Extension           │ │ [ …                                                     ] │ │
│  Settings            │ │ Auto ▾  Folder: Downloads ▾  More ▾        [ Download ] │ │
│                      │ └─────────────────────────────────────────────────────────┘ │
│ 4.2 MB/s             │  All 12   Active 3   Queued 18   Done 42     42.1 GB free   │
│ ▁▂▃▅▃▂▁              │ ─────────────────────────────────────────────────────────── │
│                      │                                                             │
│                      │ ┌─────────────────────────────────────────────────────────┐ │
│ [turtle] [☀|☾] [EN]  │ │ [thumb] File name, two lines max           [Pause] [⋯] │ │
│                      │ │         site.com · 720p · 84.2 MB · 2m left             │ │
│                      │ │         ━━━━━━━━━━━━━━━━━━━━━━━━━━░░░░░░░░░░░░░░  62%   │ │
│                      │ └─────────────────────────────────────────────────────────┘ │
│                      │                                                             │
│                      │ ┌─────────────────────────────────────────────────────────┐ │
│                      │ │ [thumb] Archive · photos-2026.zip          [Cancel] [⋯] │ │
│                      │ │         Archiving 3/5 files · 41%                       │ │
│                      │ └─────────────────────────────────────────────────────────┘ │
└──────────────────────┴─────────────────────────────────────────────────────────────┘
```

- **Downloads:** composer and rows have more internal padding; tabs sit above a hairline rule like a section rule in print; sidebar is sparse (nav, small speed sparkline, quick controls).
- **History:** grouped by day with an 11px muted label and a thin rule; rows 96px with title 15px; "Clear history" as a quiet text button; search field without a heavy container (bottom hairline only).
- **Extension:** a three-step checklist with numbered circles, 38px primary action, and a calm "Connected" status line; plenty of vertical space.
- **Settings:** single column max 720px; sections separated by rules and 32px gaps; theme picker as three large "Aa" swatches (Light / Dark / Sepia) with a 2px selected outline; accent preview under them.

**Row deltas.** Thumbnail 68px radius 10; title 15/600; rows are cards with 12px radius, 1px border, and the faint `--shadow`; row hover = `--surface-2`; archive sub-line 12px `--accent-ink`; error line 12px with Retry; compact density reduces row padding to 10px 12px and title to 14px, and caps card radius at 12px.

**Button & control spec.**

| Control | Height | Radius | Padding-x | States (rest → hover → pressed → disabled / busy) | Motion |
|---|---|---|---|---|---|
| Primary | 38 | 12 | 16 | accent → accent-hover → accent-pressed (0ms) → surface-2 + muted-2; busy spinner 14px in icon slot | hover 100ms ease-out, press 0ms, release 160ms |
| Secondary | 38 | 12 | 16 | surface + 1px border → surface-2 → surface-3 → transparent + muted-2 | same |
| Ghost | 38 | 12 | 10 | transparent + muted → surface-2 + text → surface-3 | same |
| Icon button | 36×36 | 12 | 0 | transparent → surface-2 → surface-3; icon 17px; pressed `scale(0.97)` | 0ms |
| Input / select | 38 | 12 | 14 | surface + 1px border → surface-2 → focus: accent border + 2px accent ring; disabled muted-2 | 100ms |
| Segmented | 32 | 10 | — | track surface-2, thumb surface + border, 220ms `--ease-move` | 220ms |
| Row action (small) | 32 | 8 | 10 | ghost colours; icon 16px | 0ms |
| Focus ring (all) | — | — | — | 2px accent, offset 2px | immediate |

Reduced motion: durations 0ms; static spinner; no page rise.

**Navigation & motion.** Slightly slower, softer: 3px × 18px terracotta bar, 260ms `--ease-move`; page enter 170ms + 8px; sidebar collapse 260ms; palette 160ms in / 140ms out.

**Iconography, empty & error.** As shared, but empty states get more air (48px vertical padding) and a single line of guidance; error stays inline and quiet.

**RTL, six languages, implementation, risks.**

- RTL: rules and labels use logical properties; day-group labels start-aligned; Arabic body 14px/1.65; swatch tiles lay out with logical order; ensure the larger line-height does not clip the 38px controls (use flex centering, not fixed line-height).
- Implementation: **medium**. Token swap is straightforward, but spacing, h1 size, row padding, title sizes, and the swatch Settings panel are markup/CSS edits; row height changes interact with the virtualizer's `estimateSize` (update it).
- Contrast-test risk: **medium** because semantic colours are warm-adjusted and must stay in the script's list; all 20 pairs pass with the values above.
- 8-hour failure modes: (a) *low density on big queues* — cap regular row height, keep Compact one toggle away, verify 10k virtualized scrolling; (b) *dated/yellow cast* — keep plane chroma ≤ 0.016 and test on cheap laptop panels; (c) *terracotta vs warning* — warning is ochre `#855800`, clearly different; danger remains red; (d) *padding bloat on small windows* — below 860px drop card padding to 14px 16px and main padding to 0 18px 28px.

### 3.4 Direction D — Slate

**Concept.** Slate is the dark-first instrument: blue-black planes, one cobalt accent, tabular mono figures, 1px rules, and zero glow. It is the closest to Yaak's dark request workspace and Spacedrive's labelled inspector, with the sparse focus of OmniGet's centred paste box. Light mode exists as a clean cool-white companion, not an afterthought. Default mode is **dark**; everything else is shared with the other directions (verified references: Yaak dark 3-pane with status numbers and mono text; Spacedrive dark `#17171b` with labelled inspector sections; Clash Verge Rev dark; OmniGet's sparse dark composer).

**All-day rationale (8 hours).** For evening-heavy users, a slate plane (`oklch(18% 0.011 261)`) with `#eef2f7` text lowers luminance contrast against the room while keeping 15.4:1 text contrast on surfaces. Mono figures make scanning speeds and sizes faster; cobalt is used only for action, active state, progress, focus, and links. The risk is a cold, sterile feel — offset by real thumbnails (colour lives in content) and the light companion for day use.

**Palette & contrast.** All 20 pairs pass with single-accent aliasing. Key ratios light / dark: text on surface 18.47 / 15.37; text on bg 17.06 / 16.82; muted on surface 6.01 / 6.51; accent with ink 6.39 / 7.44; accent-ink on surface 8.75 / 8.69 and on accent-soft 7.10 / 6.87; semantic on surface 5.64–6.70 light; dark 6.23–10.35. Slate light `--info` is `#0a58ad` (not `#0b6bcb`: that failed the 14% soft-mix check at 4.32:1; `#0a58ad` gives 6.97:1 on surface and 5.62:1 on its soft mix).

| Token | Light hex | Light OKLCH | Dark hex | Dark OKLCH |
|---|---|---|---|---|
| `--bg` | `#f4f6f9` | 97% 0.005 258 | `#0e1116` | 18% 0.011 261 |
| `--sidebar-bg` | `#eef1f5` | 96% 0.006 255 | `#11151b` | 19% 0.014 258 |
| `--surface` | `#ffffff` | 100% 0.000 90 | `#161b23` | 22% 0.017 260 |
| `--surface-2` | `#f7f9fc` | 98% 0.005 258 | `#1c222c` | 25% 0.021 261 |
| `--surface-3` | `#eaeef4` | 95% 0.009 258 | `#252c38` | 29% 0.024 261 |
| `--border` | `#dfe5ee` | 92% 0.014 258 | `#242b37` | 29% 0.024 261 |
| `--border-strong` | `#c2ccdb` | 84% 0.024 258 | `#3a4454` | 38% 0.030 260 |
| `--text` | `#0f141c` | 19% 0.018 260 | `#eef2f7` | 96% 0.008 254 |
| `--text-soft` | `#313b4a` | 35% 0.030 258 | `#cdd5e0` | 87% 0.018 256 |
| `--muted` | `#586475` | 50% 0.031 257 | `#93a0b2` | 70% 0.030 257 |
| `--accent` | `#2458c6` | 49% 0.181 263 | `#6aa6ff` | 72% 0.145 258 |
| `--accent-contrast` | `#ffffff` | 100% 0.000 90 | `#07142b` | 19% 0.050 261 |
| `--accent-soft` | `#e0e8f7` | 93% 0.022 263 | `#222e42` | 30% 0.040 260 |
| `--accent-ink` | `#1f469a` | 42% 0.145 263 | `#8cbafd` | 78% 0.108 258 |
| `--success` | `#0b7550` | 50% 0.106 162 | `#34d399` | 77% 0.153 163 |
| `--warning` | `#96580c` | 52% 0.114 63 | `#fbbf24` | 84% 0.164 84 |
| `--danger` | `#bf332a` | 54% 0.178 28 | `#ff6b6b` | 71% 0.181 23 |
| `--info` | `#0a58ad` | 47% 0.152 256 | `#67d2e8` | 81% 0.103 213 |

State fills — `--ctl-bg / --ctl-hover / --ctl-pressed`: light `#ffffff / #eff2f7 / #e4e9f1`; dark `#1d242e / #262e3a / #161c24`. Accent hover → pressed: light `#2150b2 → #1f489d`; dark `#7aaffe → #5d91de` (≥ 5.7 contrast with ink in all states).

**Type, density, shape.** `--fs-h1` 22/28 (650); row title 14/20; body/controls 13/20; meta 12/18 (mono for numeric meta); micro 11/16; figure 19/24. Controls 34px (small 30, compact 30); icon buttons 34px; inputs 34px; segmented 30px. Radii: `--radius-sm` 6, `--radius` 8 (controls), rows 10, cards 12, thumbnails 6. Sidebar 228 → 64. Card padding 14px 16px; row padding 12px 14px; composer padding 14px 16px. Elevation: `--shadow: none`; `--shadow-float` = `0 12px 32px rgb(0 0 0 / 0.5), 0 0 0 1px var(--border-strong)`.

**Main window (ASCII, Downloads, dark default).**

```
┌────────────────────┬───────────────────────────────────────────────────────────────┐
│ ◆ Zylra            │ Downloads                                                     │
│                    │ 3 active · 18 queued · 42 done                        [⌘K] [↻] │
│                    │                                                               │
│ ▸ Downloads     3  │ ┌───────────────────────────────────────────────────────────┐ │
│   History          │ │ Paste links…                                     [Paste] │ │
│   Extension        │ │ [ …                                                       ] │ │
│   Settings         │ │ Auto ▾  Folder: Downloads ▾  More ▾         [ Download ]  │ │
│                    │ └───────────────────────────────────────────────────────────┘ │
│ 4.2 MB/s ▁▂▃▅▃▂▁  │  All 12   Active 3   Queued 18   Done 42                      │
│                    │  3 active · 4.2 MB/s · 18 queued · 42.1 GB free   (mono strip)│
│                    │                                                               │
│                    │ ┌───────────────────────────────────────────────────────────┐ │
│ [turtle] [☀|☾] [EN]│ │ [thumb] File name, two lines max             [Pause] [⋯] │ │
│                    │ │         site.com · 720p · 84.2 MB · 2m left               │ │
│                    │ │         ━━━━━━━━━━━━━━━━━━━━━━━━━━━━░░░░░░░░░░░░░░  62%   │ │
│                    │ └───────────────────────────────────────────────────────────┘ │
│                    │ ┌───────────────────────────────────────────────────────────┐ │
│                    │ │ [thumb] Archive · photos-2026.zip            [Cancel] [⋯] │ │
│                    │ │         Archiving 3/5 · 41%                               │ │
│                    │ └───────────────────────────────────────────────────────────┘ │
└────────────────────┴───────────────────────────────────────────────────────────────┘
```

- **Downloads:** tabs + right-aligned storage figure, then a single mono meta strip (active · speed · queued · free space) that replaces both the rail and the sidebar telemetry card; flat rows; sidebar holds nav, a one-line mono speed figure with sparkline, and quick controls.
- **History:** dense table with mono right-aligned Size and When columns, 12px mono dates, row hover `--surface-2`, 40px rows, overflow actions.
- **Extension:** status card with mono endpoint/ID values (`mono` for paths and versions, sans for sentences) and a 3-step guide.
- **Settings:** panels grouped by 1px dividers with mono values for limits/paths; theme picker as three swatches with mono "Aa" labels; density control as a two-state segmented.

**Row deltas.** Thumbnail 60px radius 6; title 14/600; meta 12 with mono for bytes/speed/ETA, separated by `·`; progress 4px + 36px mono value right-aligned; archive sub-line 12px with mono stage counts; error line 12px `--danger`; pause/resume icon button 30px; no shadows, no transforms, borders only.

**Button & control spec.**

| Control | Height | Radius | Padding-x | States (rest → hover → pressed → disabled / busy) | Motion |
|---|---|---|---|---|---|
| Primary | 34 | 8 | 12 | accent → accent-hover → accent-pressed (0ms) → surface-2 + muted-2; busy spinner 14px in icon slot | hover 90ms ease-out, press 0ms, release 140ms |
| Secondary | 34 | 8 | 12 | surface-2 + 1px border → surface-3 → surface (dark: pressed darker) → transparent + muted-2 | same |
| Ghost | 34 | 8 | 9 | transparent + muted → surface-2 + text → surface-3 | same |
| Icon button | 34×34 | 8 | 0 | transparent → surface-2 → surface-3; icon 16–17px; `scale(0.96)` on press | 0ms |
| Input / select | 34 | 8 | 11 | surface-2 + border → surface-3 → focus: accent border + 2px accent ring | 90ms |
| Segmented | 30 | 7 | — | track surface-2, thumb surface-3 + 1px border, 200ms `--ease-move` | 200ms |
| Row action (small) | 30 | 6 | 9 | ghost colours; icon 16px | 0ms |
| Focus ring (all) | — | — | — | 2px `--accent`, offset 2px | immediate |

Reduced motion: durations 0ms; static spinner; no page rise.

**Navigation & motion.** 3px × 16px cobalt bar, 220ms `--ease-move`; page enter 140ms + 5px; sidebar collapse 230ms; marker-style hover (background only). In dark mode, pressed fills move *toward the background* (Zyro's dark `--ctl-active` idea), not lighter.

**Iconography, empty & error.** As shared. Empty queue: mono count `0 items`, one sentence, secondary "Paste from clipboard". Errors inline with mono "Details" that copies the error code/message.

**RTL, six languages, implementation, risks.**

- RTL: mono figures and URLs inside sentences get `<bdi>` / `dir="ltr"`; table numeric columns keep end-alignment on the inline-end side; indicator uses logical inset; direction-sensitive icons flip; Arabic uses 1.6 line-height and no negative tracking.
- Implementation: **low–medium** — both theme token sets are replaced, some rules simplify (shadows out, mono meta in), telemetry strip and table header are markup additions, and `history` table needs a header row.
- Contrast-test risk: **medium** — both themes change and `--info` differs between them; all 20 pairs pass with the table above, but do not hand-edit values afterward without re-running the script.
- 8-hour failure modes: (a) *dark-only reality* — ship and test the light companion equally; (b) *cold, sterile chrome* — colour only from real thumbnails and status semantics, plus comfortable row padding; (c) *mono creep* — mono restricted to figures, IDs, paths, and keys, never labels or sentences; (d) *border noise* — dark borders stay at ~29% L; never add a second hairline inside a row except the archive track.

### 3.5 Comparison matrix

| Criterion | Ledger | Dispatch | Reading Room | Slate |
|---|---|---|---|---|
| Temperature | Warm neutral | Cool neutral | Warm editorial | Cool, dark-first |
| Default mode | Light (warm charcoal dark) | Light (blue-black dark) | Light (sepia-charcoal dark) | **Dark** (cool white light) |
| Accent (light / dark) | Amber-orange `#c2410c` / `#f09a4a` | Signal orange `#c2410c` / `#ff9a3d` | Terracotta `#a8431a` / `#e9a36b` | Cobalt `#2458c6` / `#6aa6ff` |
| Control height (default / small) | 36 / 30 | 32 / 28 | 38 / 32 | 34 / 30 |
| Radii (control / row / card) | 10 / 12 / 14 | 6 / 8 / 8 | 12 / 12 / 16 | 8 / 10 / 12 |
| Elevation | Borders only; float shadow | Fully flat; float shadow only | Hairline border + faint card shadow | Borders only; float shadow |
| Density feel | Composed | Compact, native | Airy | Tight, precise |
| Type signature | 22px title, 14px rows, mono sparingly | 20px title, 14px rows, mono in tables | 24px title, 15px rows, mono bytes only | 22px title, 14px rows, mono for every numeric |
| Sidebar signature | Nav + one-line speed + sparkline + controls | Search field, "Library" label, Settings pinned, controls | Sparse nav + small speed trace + controls | Nav + mono speed figure + controls |
| Numeric presentation | 12px Plex meta, mono figures | Mono columns in tables, right-aligned | Mono bytes, tabular values | Mono everywhere numeric |
| Closest verified references | cc-switch, Clash Verge Rev, Readest | Screenpipe, Clash Verge Rev, Zyro-Optimizer | Readest, NoteGen, GitButler | Yaak, Spacedrive, OmniGet |
| Fit with Zyro mechanics | High | Highest (same native-flat language) | Medium | High |
| Migration cost | **Low** (tokens + deletions) | **Low** (tokens + deletions + search field) | Medium (spacing, type, rows, swatches) | Low–medium (two themes, mono markup) |
| `test:contrast` risk | Low | Low | Medium (warm semantic values) | Medium (`--info` + both themes) |
| Best for | General all-day use, lowest glare, identity | Native Windows feel, densest queue, least decoration | Warmest, calmest reading-style UI | Dark-mode users, precision scanning |
| Main risk | Beige mush, amber overuse | Utilitarian monotony, small targets | Low density, dated sepia | Cold/sterile, light mode neglected |

### 3.6 Recommendation & adoption path

**Recommendation: Ledger.** It is the best fit for "calm, professional, all day" on this app:

1. **Lowest all-day glare with identity.** Warm paper at `oklch(97% 0.004 91)` with near-black ink reads calmer at 14:00 than cool white and stays legible at 22:00 in its warm-charcoal dark mode. The identity comes from temperature and discipline, not ornament.
2. **Cheapest safe migration.** The amber ramp already exists (`--amber-500 #c2410c` light, `--amber-300 #f09a4a` dark), so Phase 1 is largely token values plus deleting decoration; measurements, the composer flow, and the virtualized list do not move.
3. **All 20 contrast pairs pass** with real numbers (Section 3.1) and no semantic surprises.
4. **Pairs naturally with the Zyro navigation mechanics** without turning Zylra into a Windows settings clone.

**Runner-up: Dispatch** if the owner wants the most native, flattest look, the densest queue, or the closest visual family to Zyro. **Slate** if the owner uses Zylra mostly at night and wants dark as the default. **Reading Room** if he wants the warmest, most editorial feel and accepts a slightly airier queue.

**Adoption path — four shippable phases.** Each phase leaves the app green (`npm run build`, `npm run test:contrast`) and is independently reviewable.

| Phase | Scope | Main files | Exit gate |
|---|---|---|---|
| **0. Decision** (½ day) | Owner answers Section 6; direction locked; this doc updated with the choice | `docs/design-proposals.md`, a short ADR | Direction chosen, accent policy decided |
| **1. Tokens & quiet chrome** | Apply direction tokens (`:root`, light/dark, accent mapping, `--accent-3*` aliases, control fills, radii, type scale); delete shard/facet art, `.rail-cta`, `//` slash, uppercase eyebrows, glow/translate on selected chip, control shadows, fallback thumb colours; switch hero action from `--accent-3` to `--accent`; restyle nav active state (token-only first, indicator lands in Phase 2); replace `transition: all`; remove `backdrop-filter`/`filter: brightness`; retire the rail (or hide it behind the decision in Q3); update `appAccents` if the five palettes are collapsed | `src/styles.css`, optional tiny markup for rail removal (`DownloadsView.tsx`), `scripts/check-contrast.mjs` | `npm run build`; `npm run test:contrast`; screenshot pass at 1440/390 light+dark, LTR+RTL |
| **2. Navigation & motion** (Section 4) | Eager view imports (no Suspense flash); hash-routed tabs with `aria-current`; sliding indicator via `useLayoutEffect` + ResizeObserver + font-ready; sidebar collapse persisted; drawer focus/`inert` + easing; keyed page enter at 140–170ms; scroll memory; `usePresence` for dialogs + focus trap/restore; command palette (`Ctrl/Cmd+K`, move composer focus to `Ctrl/Cmd+N`, add `Ctrl/Cmd+,`); global reduced-motion block + JS hook; shortcuts dialog updated in all locales | `src/App.tsx`, `src/styles.css`, new `src/components/CommandPalette.tsx`, new `src/usePresence.ts` / `src/useReducedMotion.ts`, `src/components/Dialog.tsx`, `src/i18n.ts`, `src/locales/*` | Keyboard-only walkthrough (Section 5D); reduced-motion run; RTL run; palette + dialog focus tests |
| **3. Optimistic actions** | Pause/resume/retry/cancel-archive with optimistic overlays + rollback; History delete/clear/remove optimistic; turtle toggle optimistic; row `aria-busy`, spinner-in-icon-slot, fixed-width labels; copy feedback via toast (already sync); reconcile overlays with `refreshAll` by id; remove remaining `transition: all`; pressed states for all controls | `src/components/DownloadsView.tsx`, `src/components/HistoryView.tsx`, `src/App.tsx`, `src/styles.css` | Interaction checklist A/B/C (Section 5); simulated slow IPC (DevTools CPU/network throttle) shows visible change before IPC resolves |
| **4. Row & view refinement** | Shared row anatomy (status as dot + word, meta line, 4px progress, primary action + overflow, archive sub-track, yt-dlp/playlist children); empty/error states; Settings theme swatches; History layout; 6-locale & RTL pass; 10k-row perf pass | `DownloadsView.tsx`, `HistoryView.tsx`, `SettingsView.tsx`, `ExtensionView.tsx`, `styles.css`, locales | Checklist E–H; 10k list scroll; 360/390/768/1280/1440 widths; contrast script |

**`npm run test:contrast` rules to respect while implementing** (`scripts/check-contrast.mjs`):

- It reads `src/styles.css` and `website/src/styles.css`, resolves `:root`, `:root[data-theme="x"]`, `:root[data-accent="x"]` and `:root[data-theme="x"][data-accent="x"]` blocks, then checks 20 pairs for both themes across `appAccents = ["amber", "hum", "folio", "tenth", "argot"]`.
- Removing accent blocks without editing `appAccents` makes the script resolve undefined variables and fail; edit both in the same commit. If the 5 palettes are kept as neutral washes, they must each keep passing all 20 pairs.
- It requires `--accent-contrast` on `--accent` ≥ 4.5, `--accent-ink` on surface and on the 14% accent-soft mix ≥ 4.5, the same for `--accent-3` (3.0 on soft), and danger/warning/success/info on surface and on their 14% mixes ≥ 4.5, plus text/bg and text/surface ≥ 7 and muted pairs ≥ 4.5.
- Any variable matching `--name-50 … --name-950` is treated as a primitive ramp and must be complete (11 hex steps, strictly darker); do not introduce partial ramps (e.g., don't name new tokens `--paper-100` without the full family). Direction tokens above avoid this naming on purpose.
- Never rely on `color-mix` translucency for the pairs the script checks; publish solid hex for `--accent-soft` (the script composites 14% soft over the surface, so the tint must be the 14% mix) and solid ink values.

---

## 4. Navigation & interaction smoothness (Zyro-Optimizer learnings)

The owner's note: the smoothness he cares about most is **navigation** — moving between tabs/pages, the sidebar, route transitions, command palette, keyboard navigation, and buttons that respond immediately. This section records what Zyro actually does (verified in source), what to adopt/adapt/skip, and how each decision maps onto Zylra files.

### 4.1 What Zyro does, verified

Repo: `snarefps/Zyro-Optimizer` (main branch, read 2026-12-24; 17 stars, Windows-only). Paths below are relative to the repo root. **Verdict legend:** **ADOPT** = same mechanism, adapted to Zylra's tokens/markup; **ADAPT** = keep the idea, change its parameters (timing, distance, scope); **SKIP** = leave it out (Section 4.2).

| Mechanism | Verified implementation | Verdict for Zylra |
|---|---|---|
| Sliding nav indicator | `src/renderer/App.tsx:44` defines `EASE = cubic-bezier(0.55,0.55,0,1)`. `NavItem` (`:46–57`) marks `data-active` and tints the active row `bg-hover/[0.06]` with an 83ms colour transition. `useLayoutEffect` (`:106–109`) finds `[data-active="true"]` and computes `offsetTop + (offsetHeight − 16) / 2`; the indicator (`:155–160`) is a single absolutely positioned 3px × 16px rounded pill at `left-1.5` moved with `translateY(pill)` and `transition-transform duration-[250ms]`. The footer Settings item uses a separate static pill (`pill` prop, `:57`, `:180`) and is not part of the glide. | **Adopt, fix gaps.** Single indicator that also glides to the footer item, logical inset for RTL, remeasure on resize/font-ready, `aria-current` as the selection source. |
| Sidebar collapse | `App.tsx:72` initialises `collapsed` from `localStorage['zyro-sidebar-collapsed']`; `:100` persists on toggle; `:141` the `<aside>` animates `transition-[width] duration-[250ms]` with the same ease between 56px and 280px. Collapsed mode shows an icon-only search button (`:146–152`) and drops labels; buttons get `title`/`aria-label`. | **Adopt.** 64px rail for Zylra, per-user persistence, hide telemetry/chips in rail mode, recompute indicator after collapse. |
| Hash routing | `src/renderer/lib/routes.ts:9–31` defines `ROUTES` with labels, icons, groups and search keywords; `:33` `go(id)` sets `window.location.hash = '#/' + id`. `App.tsx:42` reads the hash; `:82–84` listens to `hashchange`; `:101` resolves the active route; `:196` renders `<div key={active.id} className="page-enter">`. | **Adopt.** `#/downloads`, `#/history`, `#/extension`, `#/settings`; whitelist parsing; back/forward works; no router dependency. |
| Global shortcuts | `App.tsx:89–96`: requires Ctrl/Meta and rejects Alt; `K` toggles the palette; `,` goes to Settings; `1–9` jump to the nth route. No typing guard and no Shift guard. | **Adopt with guards.** Zylra already has a typing guard; add Alt/Shift guards; move composer focus to `Ctrl/Cmd+N` (Section 4.6). |
| Eager pages (no Suspense) | `App.tsx:6–22` imports every page up front; `PAGES` maps ids to components; there is no lazy/Suspense around pages; the keyed container (`:196`) holds its own scroll area; `ErrorBoundary` resets per page (`:197`, `resetKey={active.id}`). | **Adopt.** Zylra's four views are small; eager imports remove the loading flash entirely. |
| Page enter | `index.css:129–130`: `page-enter` = `opacity 0 → 1` + `translateY(28px) → none`, `333ms` with `--ease-in: cubic-bezier(0.1, 0.9, 0.2, 1)`, keyed to the active page. | **Adapt down.** 4–8px and 140–170ms per direction; keep opacity + translateY, no exit, no 28px jump. |
| Command palette | `CommandPalette.tsx:19–113`: route commands + theme toggle, report, admin action; opens on Ctrl/Cmd+K; `usePresence(open, 167)` (`:60`); backdrop `pt-[14vh]` with fade in/out (`:65`); 560px panel with drop-in/out (`:66`); input focused after a 30ms `setTimeout` (`:31`); keys (`:77–86`): Esc closes, arrows clamp index, Enter re-filters with the live input value (`:82`); outside mousedown closes; footer shows key hints. Gaps: no `role="dialog"`, no `aria-modal`, no listbox/combobox semantics, no focus trap, no focus restore, Esc only works while the input has focus. | **Adopt pattern, fix accessibility and focus.** List of commands drawn from existing Zylra actions (4.6). |
| Presence hook + modal | `usePresence.ts:3–14`: keeps `mounted` for `exitMs` after close and returns `closing`; Modal (`ui.tsx:172–190`) uses `usePresence(open, 167)`, closes on window Escape and backdrop mousedown, animates `pop-in`/`pop-out` + backdrop fade. No ARIA dialog roles, focus trap, or focus restore. | **Adopt hook.** Use 140ms exits, reduced-motion 0ms, proper dialog semantics + trap + restore. |
| Reduced motion & theme switch | `index.css:235–237`: global `@media (prefers-reduced-motion: reduce)` collapses animation/transition durations; `:85` body transitions `background-color`/`color` 250ms linear on theme change. | **Adopt both.** Zylra's global kill switch currently covers only the preparing bar. |
| Buttons & controls | `ui.tsx:53–67`: base `h-8` (32px), 4px radius, `px-[11px]`, 14px text; `busy` swaps the leading icon for a 16px `ProgressRing` and disables the button. `index.css:93–109`: `.btn-std` / `.btn-primary` transition `background-color` 83ms linear; hover steps lighter/darker; `:active` steps further and dims text to 70%; disabled uses fixed colours, not opacity; checkboxes/inputs 83ms; focus-visible is a 2px outline offset 1 (`:233`). | **Adopt the logic and speed.** Color-only pressed feedback, instant `:active`, fixed disabled colours, spinner-in-slot busy state. Map sizes/radii to each direction. |
| Visual language | `index.css:29` / `:58`: `--shadow-card: none`; flat panels, 1px borders, 14px base text, 32px controls, 4–6px radii; screenshots show a Windows 11 Settings look. `--dur-faster/fast/normal/slow` = 83/167/250/333ms; eases = `cubic-bezier(0.1,0.9,0.2,1)`, `(0.7,0,1,0.5)`, `(0.55,0.55,0,1)` (`:65–71`). | **Drives Direction B (Dispatch)**; its timing ratios inform every direction's motion tokens. |

### 4.2 What not to copy (SKIP)

- **333ms + 28px page entrance.** A third of a second on every tab switch reads as lag in a daily driver; 28px is a billboard-scale move for a dense list. Use 140–170ms and 4–8px.
- **The 21-route, 6-group sidebar and its density tricks.** Zylra has four destinations; group headers and shortcut hints would be chrome without information.
- **Icon-font glyphs** (`GLYPH_FONT`, Segoe Fluent/MDL2 codepoints). Windows-only; Zylra's inline SVGs stay.
- **Indicator and selection gaps:** hard-coded `left-1.5` (no RTL), Settings excluded from the glide, no `aria-current`.
- **Palette/modal without dialog semantics, focus trap, or focus restore**, and focus via a 30ms timeout.
- **One scroll container per page with unmount-on-switch** (Zyro's keyed page owns its scroller). Zylra keeps one `.app-main` scroller, so scroll memory must be explicit.
- **Transitioning raw Tailwind classes**; Zylra is plain CSS — every value becomes a token so directions can swap them.

### 4.3 Shared navigation mechanics for Zylra

**A. Active nav indicator (one indicator, `aria-current` as source of truth)**

- Mark the active nav button with `aria-current="page"`; style the row `.nav-item[aria-current="page"] { background: var(--accent-soft); color: var(--accent-ink); }` and its icon inherits the colour. No solid accent fill.
- Render one `<span className="nav-indicator" aria-hidden="true" />` inside `<nav className="nav" ref={navRef}>` (`position: relative`). Measure the `[aria-current="page"]` element's `offsetTop` and `offsetHeight` relative to the nav; set CSS custom property `--nav-y` to `offsetTop + (offsetHeight − 16) / 2`. The indicator is `width: 3px; height: 16px (18px Reading Room); border-radius: 999px; background: var(--accent); position: absolute; inset-inline-start: 0; top: 0; transform: translateY(var(--nav-y)); transition: transform var(--dur-nav) var(--ease-move);`.
- Remeasure in `useLayoutEffect` on `[tab, collapsed, language, density, navOpen]`, on `ResizeObserver` of the nav, and after `document.fonts.ready`. `translateY` only → compositor-only and identical in RTL (the bar sits at the inline start). If measurement is unavailable (before first layout), hide the indicator; the tinted row remains, so nothing looks broken. Disable the transition for the first measurement frame so it never flies in from 0.
- The Settings footer item is measured like any other nav item (unlike Zyro) because the selector is `[aria-current="page"]` anywhere in the nav container.
- Fallback if the single indicator causes trouble: a CSS `::before` 3px bar on the active item (no glide). Ship the glide only after measurement is verified in RTL and at 6 languages.

**B. Desktop sidebar collapse (64px rail)**

- New button at the top of the sidebar (icon `panel-inline-start`, 32–34px, `aria-label` = "Collapse sidebar" / "Expand sidebar", `aria-expanded={!collapsed}`), hidden at ≤860px where the drawer replaces it.
- State lives in `App` (needed by the indicator), initialised from `localStorage['zylra.sidebar.collapsed']` inside try/catch, written on toggle. `.app-shell` reads `--sidebar-w` from `data-collapsed` on the root (`228px` ↔ `64px`). The sidebar animates `width` with `var(--dur-nav) var(--ease-move)`; labels, brand text, telemetry, status chips, and text buttons fade out in 120ms and are removed from layout with `display: none` once collapsed (no wrapping text mid-animation). In rail mode: brand mark only, icons centred with `aria-label` + `title`, count badge becomes a 6px dot on the Downloads icon (accessible name carries the count), footer controls become three icon cells. This width change is the **only** non-compositor animation accepted; keep it isolated and ≤ 260ms. Reduced motion: snap.
- Optional rule: on first run only (no stored key) start collapsed when the window is narrower than 1040px.

**C. Mobile / narrow drawer (≤860px)**

- Keep the existing overlay mechanics (`styles.css:3616–3656`) and RTL flip (`html[dir="rtl"] .sidebar { transform: translateX(100%) }`). Upgrade: open/close `transform` 220ms `var(--ease-move)`; scrim fades 140ms; while open set `inert` on `.app-main` (and `aria-hidden` fallback) so Tab cannot reach the page behind; move focus to the drawer's first nav button on open; Escape closes and returns focus to `.nav-toggle`; clicking a nav item switches the tab and closes the drawer; `.nav-toggle` keeps `aria-expanded` and gains `aria-controls`. The collapse toggle is not rendered here, and collapsed state is ignored (drawer always shows labels).
- Focus order must match visual order in both directions: brand → collapse toggle → nav items → (sidebar extras) → main topbar controls → page content. DOM order already matches; keep it that way, and add a visually-hidden "Skip to main content" link as the first focusable element (optional but cheap).

**D. Accessibility & focus rules**

- `aria-current="page"` on the active nav button; nav has `aria-label` (already present); the Downloads count is announced ("Downloads, 3 active") via a visually-hidden span rather than a bare number.
- Icon-only buttons always have `aria-label` + `title`; decorative SVGs `aria-hidden="true"`.
- Drawer/palette/dialog are the three "focus-trapped" surfaces; each restores focus to the element that opened it. Only the topmost layer handles Escape.
- Focus rings never removed without replacement: `outline: 2px solid var(--accent); outline-offset: 2px` (2px/1px in Dispatch if it tests better on 32px controls).

### 4.4 Per-direction navigation signature

Mechanics are shared; these are the per-direction knobs (all token-driven):

| Knob | Ledger | Dispatch | Reading Room | Slate |
|---|---|---|---|---|
| Indicator shape / colour | 3×16px, amber | 3×16px, orange | 3×18px, terracotta | 3×16px, cobalt |
| Indicator duration (`--dur-nav`) | 240ms | 200ms | 260ms | 220ms |
| Active row | `--accent-soft` + `--accent-ink` | `--accent-soft` + `--accent-ink` | `--accent-soft` + `--accent-ink` | `--accent-soft` + `--accent-ink` |
| Collapse rail / width duration | 64px / 240ms | 64px / 220ms | 64px / 260ms | 64px / 230ms |
| Page enter (`--dur-page`) | 150ms, +6px | 140ms, +4px | 170ms, +8px | 140ms, +5px |
| Pressed character | colour-only; icon `scale(0.96)` | colour-only; icon `scale(0.96)` | colour-only; icon `scale(0.97)` | colour-only; icon `scale(0.96)` |
| Palette / dialog | radius 14, float shadow, 140ms | radius 8, float shadow, 140ms | radius 16, float shadow, 150ms | radius 12, float shadow, 140ms |
| Theme switch ease | bg/color 240ms linear | bg/color 200ms linear | bg/color 240ms linear | bg/color 240ms linear |

### 4.5 Tab / page switching and scroll

**Eliminate the Suspense flash.** Replace the four `lazy()` wrappers (`App.tsx:65–78`) with static imports of `HistoryView`, `SettingsView`, `ExtensionView`; delete the Suspense wrapper around the view switch (`App.tsx:1396–1444`). The only remaining lazy component is `MediaPlayerModal` (`App.tsx:80–84`, rendered with `<Suspense fallback={null}>` near `:1518`); add an idle preload (`requestIdleCallback` or a 1.5s timer after mount, plus warm on hover/focus of a Play button) so first playback never waits on a chunk. Four views are small; the initial bundle cost is negligible compared to removing a visible loading state.

**Routing.** `parseTab(hash)` whitelists the four ids; initial state reads the hash, else `localStorage['zylra.lastTab']`, else `downloads`. On first mount, if the hash is empty, `history.replaceState(null, "", "#/" + tab)` so the first entry is canonical. `go(tab)` sets `location.hash = "#/" + tab` (pushes a history entry, so back/forward move between tabs). A `hashchange` listener updates state. Any `setTab` call site (keyboard shortcuts, Settings → Extension link at `App.tsx:1432`, nav clicks at `:1186`) goes through one `go()` helper. Do not touch the non-Tauri demo query params (`App.tsx:680`, `window.location.search`) — hash and search are independent.

**Instant switch + subtle keyed enter.**
- State change is synchronous; the new view renders on the next frame. No data fetching gates the switch — all four views render from state already held in `App` (history lives in `App` state at `App.tsx:493` and refreshes through `refreshHistoryNow` at `:1421` and history-changed events at `:765`).
- Wrap the view area in `<div key={tab} className="view-enter">` below the topbar. CSS: `@keyframes view-enter { from { opacity: 0; transform: translateY(6px) } }` and `.view-enter { animation: view-enter var(--dur-page) var(--ease-enter) both; }`. Only opacity + transform; no exit animation; the sticky topbar stays still; no layout shift (CLS stays 0).
- Do not key the topbar or toast host; only the content container, so chrome never re-animates.
- Reduced motion: no animation at all.
- Why not 333ms/28px: 170ms is already at the edge for a "daily driver"; 333ms makes rapid tab comparison (Downloads ↔ History) feel heavy, and 28px on a 56px-padded view is a visible jump.

**Scroll position.**
- `.app-main` remains the single scroller (`height: 100vh; overflow-y: auto`). Add a scroll listener (passive, rAF-throttled) that writes `scrollTops.current.set(tabRef.current, main.scrollTop)`.
- In `useLayoutEffect` keyed on `tab`: set `main.scrollTop = scrollTops.current.get(tab) ?? 0` before paint, so there is no visible jump. Works for click navigation, keyboard, and hash back/forward.
- Clicking the already-active nav item scrolls its tab to top (instant, `auto`, not smooth by default; smooth is optional and must respect reduced motion).
- Do not reset scroll when `refreshAll()` updates queue data; no key change on data.
- For screen-reader route changes (back/forward), move focus to the page `h1` (`tabIndex={-1}`) only when the change came from hash navigation, not from a pointer click on the nav button.

**Error boundary.** Keep `ErrorBoundary` around the keyed view and reset it with `key={tab}` / `resetKey={tab}` so a crash in one view does not poison the next.

### 4.6 Command palette, shortcuts, and dialog presence

**Shortcut map (final).**

| Keys | Action | Notes |
|---|---|---|
| `Ctrl/Cmd+K` | Open/close command palette | New; currently focuses the composer (`App.tsx:1102–1112` handles `n` or `k`) |
| `Ctrl/Cmd+N` | Focus the link composer | Keep; shown in the shortcuts dialog today |
| `Ctrl/Cmd+1…4` | Go to Downloads / History / Extension / Settings | Keep (add hash routing) |
| `Ctrl/Cmd+,` | Open Settings | New (Zyro parity) |
| `Ctrl/Cmd+R` | Refresh current view | Keep |
| `Ctrl/Cmd+Shift+V` | Quick paste into composer | Keep |
| `?` | Keyboard shortcuts dialog | Keep; `?` typed in a field still wins |
| `Esc` | Close topmost layer / drawer | Keep; one handler per layer, innermost first |
| `↑` `↓` `Home` `End` `Enter` | Palette navigation / run | `Home`/`End` optional; Enter must use current state, not a stale closure |

All global handlers live in the existing `App.tsx` effect (`:1081–1144`): keep the `isTyping` and `playerOverlayOpen` guards, add `event.altKey` rejection and require `!event.shiftKey` for the palette/comma/digit branches so `Ctrl+Shift+…` combos don't collide. Update the shortcuts dialog list (`App.tsx:1455–1461`) and its i18n keys in all six locales.

**Palette specification.**

- Appearance: full-screen scrim (flat, no blur), panel top offset 14vh (12vh on short windows), width `min(560px, calc(100vw - 32px))`, surface + 1px border + `--shadow-float`, radius per direction, 140ms fade + 6px drop-in (`--ease-enter`), 140ms fade + 4px drop-out (`--ease-exit`); reduced motion snaps.
- Layout: 44px input row (search icon, input, `Esc` kbd), 1px divider, result list max-height 360px, footer hints (↑↓ navigate · Enter select · Ctrl K). Rows 40px, icon 18px, 14px label, 12px hint, selected row `--accent-soft` + 3px accent bar at the inline start.
- Commands (all exist in Zylra today): Go to Downloads / History / Extension / Settings; Add links (focus composer); Quick paste (dispatch the existing `zylra:quick-paste` event); Refresh current view; Toggle turtle mode; Switch theme to light / dark; Keyboard shortcuts. Each has `label` from i18n and an English `keywords` string (`navDownloads` labels are already translated; add `palette*` keys in `src/i18n.ts` and `src/locales/{fr,hi,ru,zh-CN}.ts`). Matching: lowercase, split on whitespace, every term must be a substring of `label + keywords`; empty query shows all; no fuzzy scoring needed.
- Accessibility & focus: root `role="dialog" aria-modal="true" aria-label`; input `role="combobox" aria-expanded="true" aria-controls="palette-list" aria-activedescendant={activeOptionId}`; list `role="listbox"`; options `role="option" aria-selected` with `tabIndex={-1}` and ids; focus the input on open in `useEffect` + `focus({ preventScroll: true })` (no 30ms timeout); Tab/Shift+Tab are trapped (preventDefault; focus stays on input, options are not tab stops); mouse hover updates the active index; `Escape` closes from anywhere inside the palette; on close, restore focus to the element that was focused when it opened; opening sets `aria-expanded` if triggered from the sidebar search button. Enter runs the item at `idx` computed from current state (`results[idx]`), clamping after filtering.
- The sidebar search field (Dispatch mock or a compact `Ctrl K` button elsewhere) opens the same palette; `aria-haspopup="dialog"`.

**Dialog presence (`usePresence`) + shared Modal.**

- New `src/usePresence.ts`: `usePresence(open, exitMs = 140)` returns `{ mounted, closing }`; `mounted = open || closing`; closing runs for `exitMs` then unmounts; if `useReducedMotion()` is true, `exitMs = 0`. Apply `data-state="open" | "closing"` to backdrop and panel; CSS animations: backdrop `fade-in 140ms` / `fade-out 140ms var(--ease-exit)`, panel `rise-in 160ms var(--ease-enter)` / `rise-out 120ms var(--ease-exit)` (harness "exits are faster than entrances").
- `Dialog.tsx` `Modal`: rewrite with presence, `role="dialog" aria-modal="true" aria-labelledby` (heading id), `useFocusTrap`: store `document.activeElement`, focus the first focusable control (or the panel with `tabIndex={-1}`), cycle Tab within the panel, restore focus to the opener on close. Escape closes only the topmost modal (track a small stack or stop propagation in the innermost handler). Backdrop click closes; `ConfirmDialog` keeps its destructive button styling. Update `UpdateModal` and the player-preparing overlay to the same semantics where practical.
- Toasts already announce via `role="status"`; keep. Do not animate toasts with bounce; 160ms rise, exit 140ms.
- `MediaPlayerModal`: keep lazy but preload at idle; fallback null; add dialog semantics inherited from its own markup.

### 4.7 Optimistic UI and the 100ms response budget

**Budget table.**

| Moment | Target | How |
|---|---|---|
| Pointer press on a control | Same frame (0ms) | `:active` styles with `transition-duration: 0ms`; `touch-action: manipulation`; no transform on text buttons (icon-only may `scale(0.96)`) |
| Hover feedback | Starts ≤ 16ms, finishes ≤ 90ms | `background-color`/`color` transition 90ms ease-out |
| Row action (pause, resume, retry, cancel archive) | Visible state change the same frame as the click | Optimistic intent overlay set before calling IPC; spinner-in-slot + `aria-busy` on the row |
| History remove / clear | Row(s) disappear immediately | Optimistic local state; rollback on rejection |
| Turtle toggle, theme/density/language | State flips immediately | Optimistic with rollback (same as `saveSettings`, `App.tsx:933–954`) |
| Copy link / error details | Toast immediately after the clipboard promise (typically < 16ms) | No list re-render; button busy state only while in flight |
| Tab switch | New view painted next frame | Eager imports; synchronous state; hash update in the same handler |
| Page enter animation | 140–170ms | Keyed `.view-enter`, opacity + 6px |
| Palette / dialog open | Same frame, 140ms enter | `usePresence`, no data fetching on open |
| Background data refresh | Never blocks feedback | `refreshAll()` fire-and-forget after IPC resolves; reconcile overlays |

**Optimistic queue intents (DownloadsView).** Today `act()` awaits the IPC and then `onChanged()` triggers queue + telemetry + archive refresh (`DownloadsView.tsx:1376–1387`, `App.tsx:662–664`), so the row only changes after the round trip. Replace with a small intent layer in `DownloadsView`:

```ts
type Intent = { status?: DownloadStatus; archiveState?: ArchiveState; at: number };
// state: Record<rowId, Intent>
// visible item = { ...item, status: intent.status ?? item.status, archiveState: intent.archiveState ?? item.archiveState }
```

- On click: capture the row's current status/archive state for rollback, set the intent immediately (no await), then call the IPC action.
- On resolve: keep the intent visible, fire `onChanged()` without blocking the UI. Clear the intent when refreshed data agrees with the intent (or after a 5–6s TTL to avoid a permanently stuck overlay if a backend never confirms). If a scheduled refresh lands with stale data in the meantime, the intent keeps the row from flickering backwards.
- On reject: delete the intent (restores previous state), show the existing error toast; for row-level failures (e.g., cancel archive) also show the inline error line if the row is still present.
- While an intent exists: row has `aria-busy="true"`, that row's primary button shows the 14px spinner in its icon slot and is disabled for repeat clicks (prevents double actions); other rows stay interactive. The intent is keyed by item id so concurrent refreshes don't touch other rows.
- Memoize row components and keep handlers stable (`useCallback`) so an intent update re-renders only the affected row.

**History.** `removeEntry`: snapshot the item + index, filter it out of the local list immediately, call `api.deleteHistoryEntry`, restore on error, toast as today. `clear`: snapshot the array, optimistically empty (and reset `hasMore`/cursor), call `api.clearHistory`, rollback on error. `run` (replay/reveal actions): mark the row busy, show the toast after success, refresh in the background. `notify`/copy remain as-is.

**Turtle.** Flip `settings.turtleMode` immediately, call `api.toggleTurtleMode()`, reconcile with the returned boolean, rollback + toast on error (`App.tsx:974–988`).

**Motion & paint hygiene (do these with Phase 3).**
- Delete `transition: all 140ms ease` (`styles.css:1753`); list properties explicitly (`background-color, border-color, color, opacity, transform`).
- Progress and archive bars: animate `transform: scaleX()` on an inner fill with `transform-origin: left` (RTL: `right`), width 100% scaled from a 0–1 custom property or inline style; 150ms linear. Avoid animating `width`.
- Segmented thumb: `transform: translateX()` inside an overflow-hidden track; `inset-inline-start: 0` and RTL-aware sign, or keep three fixed-width cells and move a thumb by index.
- Remove `backdrop-filter: blur(10px)` (`styles.css:4151`) and `filter: brightness(1.07)` (`:4338`): use an opaque `--surface`/scrim color; blur and filter on large surfaces are the most expensive things in the stylesheet.
- Remove `--shadow-control`; delete card `transition: border-color, box-shadow` (`styles.css:1212–1219`); hover changes background only.
- Keep `html.app-hidden *` animation pausing (`styles.css:2659–2663`) and extend it to transitions if needed.
- Global reduced-motion block in `src/styles.css` (one rule for `*`, `*::before`, `*::after`) plus a `useReducedMotion()` hook used by `usePresence`.

### 4.8 Implementation checklist (mapped to Zylra files)

| # | Change | Files (current lines) | Notes / acceptance |
|---|---|---|---|
| 1 | Static imports for History/Settings/Extension; remove view Suspense; idle-preload player modal | `src/App.tsx:65–84`, `:1396–1444`, `:1518` | No `.loading` flash on any tab switch; player modal still lazy with null fallback |
| 2 | Hash routing helper + history sync + last-tab fallback | `src/App.tsx:488`, all `setTab` call sites (`:1051`, `:1104`, `:1118`, `:1134`, `:1432`), nav clicks (`:1186`) | Reload keeps the tab; Back/Forward moves tabs; demo `?lang=` params unaffected |
| 3 | `aria-current="page"` + accessible count + icon-only labels | `src/App.tsx:1179–1197` | Screen reader announces "Downloads, 3 active, current page" (localized) |
| 4 | Sliding nav indicator with measurement and observers; disable transition on first frame | `src/App.tsx` (new hook), `src/styles.css` nav block (`:568–615`) | Glides on click, keyboard, hash change, collapse, language change; stays aligned in RTL and after Arabic font swap |
| 5 | Sidebar collapse to 64px, persisted, hidden extras, icon rail | `src/App.tsx` sidebar markup (`:1166–1342`), `src/styles.css:499–540` | Toggle works with keyboard; state survives restart; reduced motion snaps; indicator realigns |
| 6 | Drawer upgrade: easing, `inert`, focus in/out, Escape, `aria-controls` | `src/App.tsx` (`navOpen`), `src/styles.css:3616–3656` | Tab cannot leave the open drawer; focus returns to `.nav-toggle`; RTL opens from the right |
| 7 | Keyed page enter + scroll memory + scroll-to-top on active re-click | `src/App.tsx` view area (`:1396–1444`), `src/styles.css` `.app-main`/new `.view-enter` | No paint jump on tab return; page enter only on content; CLS 0 |
| 8 | `usePresence` + dialog focus trap/restore + ARIA; rewrite `Dialog.tsx` Modal | new `src/usePresence.ts`, `src/useReducedMotion.ts`, `src/components/Dialog.tsx`, `src/styles.css:3438–3477` | Exit animation visible; focus trapped and restored; Escape closes topmost only |
| 9 | Command palette component + command registry | new `src/components/CommandPalette.tsx`, `src/App.tsx` render + shortcut, locales | `Ctrl/Cmd+K` opens anywhere outside typing; arrows/Enter/Esc/outside-click; combobox/listbox semantics; focus restored |
| 10 | Shortcut remap + dialog list + i18n | `src/App.tsx:1081–1144`, `:1455–1461`, `src/i18n.ts` (`shortcut*` ~:535, ~:1220), `src/locales/*` | `Ctrl+K` no longer focuses composer (`Ctrl+N` does); all 6 locales updated; no collisions with `Ctrl+Shift+…` |
| 11 | Global reduced-motion CSS + hook; remove `transition: all`, blur, brightness filter, shadow-control | `src/styles.css:1753`, `:4151`, `:4338`, `:159/:264`, `:2651`, `:1233–1265` | Emulated `prefers-reduced-motion: reduce` removes all animation and smooth scroll; no `transition: all` remains |
| 12 | Optimistic queue intents with rollback + `aria-busy` + row spinner | `src/components/DownloadsView.tsx:1376–1387` and action handlers; `src/styles.css` row/button busy styles | Pause/resume/retry/cancel-archive flip within one frame while IPC is delayed 600ms in dev; failures revert with toast |
| 13 | Optimistic history remove/clear + busy states; optimistic turtle toggle | `src/components/HistoryView.tsx:221–253`, `src/App.tsx:974–988` | Row disappears immediately; rollback restores it; turtle button flips instantly |
| 14 | Progress bars via `transform: scaleX()`; segmented thumb via `translateX()`; logical origins for RTL | `src/styles.css` progress/segmented blocks, `DownloadsView.tsx` progress style | No layout property animated; RTL fills from the right |
| 15 | Keyboard/window QA harness (manual script + optional dev-only latency shim) | `docs/` checklist (Section 5), dev helper | 10k queue, 4× CPU throttle, RTL, reduced motion, 6 locales, 360–1440 widths all pass |

---

## 5. Interaction smoothness checklist (acceptance gate)

Run this after each implementation phase, in a real browser (Tauri dev shell preferred), at **1440×900** and the **820×600 minimum window** (plus 360/390px for the narrow drawer), in **light + dark**, **LTR + RTL**, **normal + reduced motion**. A phase is done only when every box in its scope passes.

### 5A. Button & control feedback

- [ ] Hover feedback starts within one frame and settles within `--dur-hover` (90–100ms); only `background-color`, `border-color`, `color`, `opacity` change.
- [ ] Pressed state appears in the **same frame** as pointer-down (0ms transition, no delay): text buttons change fill/colour only; icon-only buttons may add `scale(0.96)`; **no `translateY` on text buttons or rows**.
- [ ] Press-and-drag-off cancels cleanly (returns to hover, no action fires); keyboard activation shows the pressed state briefly.
- [ ] `:focus-visible` ring is always visible on surface, surface-2, and accent-soft (2px `--accent`, offset 2px; Dispatch may use 2px offset 1px); mouse clicks do not show the ring.
- [ ] Disabled controls use the fixed disabled tokens (not `opacity`), are removed from tab order, and never dim below the readable `--muted-2` floor.
- [ ] Busy controls show the 14px spinner **in the icon slot**, keep the label width stable (no reflow, no jump), set `aria-busy="true"`, and ignore repeat clicks; they return to rest on success or show the error path on failure.
- [ ] No control changes size between rest/hover/pressed/focus/disabled (no border-width changes; use existing border or inset ring).
- [ ] Segmented controls move the thumb via `transform: translateX()` only; `transition: all` count in `src/styles.css` is **0**.
- [ ] Sizes match the chosen direction's table (3.1–3.4): Ledger 36/30, Dispatch 32/28, Reading 38/32, Slate 34/30; icon sizes 16/17/18/20 per spec; busy spinner 14px.
- [ ] Reduced motion: no spinner rotation, no `scale`, no transitions; state still changes instantly.

### 5B. Optimistic actions & the 100ms budget

- [ ] With a simulated 600ms–1.5s IPC delay (dev shim or debugger breakpoint), pause, resume, retry, and cancel-archive flip visually **on the same frame as the click**.
- [ ] Row sets `aria-busy="true"` and the action slot shows the spinner while the intent is pending; other rows stay fully interactive.
- [ ] On IPC rejection: intent clears, row returns to its previous state, toast (or inline archive error) explains; no stuck spinner or stale label.
- [ ] A background `refreshAll()` that resolves with stale data never flips a row backwards while its intent is live; the intent clears when fresh data agrees or after the 5–6s TTL.
- [ ] History remove: row disappears immediately, undo not required, rejection restores it at the same position; Clear history keeps its confirm step, then clears optimistically and rolls back on error.
- [ ] Turtle toggle flips immediately, reconciles with the returned value, rolls back + toasts on error.
- [ ] Theme / density / language changes are instant and never flash the old value.
- [ ] Copy URL / copy error details shows the toast in <100ms after the clipboard call; no list refresh, no scroll jump.
- [ ] `refreshAll()` never blocks visual action feedback and never moves the scroll position.

### 5C. Navigation, sidebar, drawer

- [ ] Clicking any nav item swaps the view on the next frame; no `.loading` text, no blank pane; keyed page enter ≤ 170ms; topbar and toast host do not re-animate.
- [ ] The 3px indicator sits beside the active item at rest and glides at `--dur-nav` for every switch source: click, `Ctrl/Cmd+1–4`, Back/Forward, palette, collapse, locale/density change, after fonts load.
- [ ] Indicator is on the inline-start edge in RTL; its travel never flies in from 0 on first paint (transition suppressed for the first measurement).
- [ ] Reload restores the current tab; Back/Forward move between tabs; a valid `#/history` deep link opens History; unknown hashes fall back to Downloads (or last tab) without error.
- [ ] Active nav item has `aria-current="page"` and the tinted `--accent-soft` row + `--accent-ink` label + bar — no solid accent fill, no glow.
- [ ] Scroll memory: leaving a long queue and returning restores the exact scroll offset before paint; re-clicking the active nav item scrolls to top; data refresh does not reset scroll.
- [ ] Collapse: toggle works by mouse and keyboard, persists across restart (`localStorage`), indicator realigns after animation, labels are hidden (not squeezed) in rail mode, rail buttons have `title` + accessible name, count badge becomes a dot with the count in the accessible name.
- [ ] Drawer (≤860px): opens from inline-start (right in RTL), scrim fades 140ms, Tab stays inside, Escape closes and returns focus to `.nav-toggle`, choosing a tab closes the drawer, `.app-main` is `inert` while open.
- [ ] Focus order matches visual order in both directions; optional skip link is the first tabbable item.
- [ ] No horizontal scrollbar at 360, 390, 768, 820, 860, 1024, 1280, 1440 in all 6 locales; 820×600 window remains fully usable (composer, rows, Settings reachable).

### 5D. Keyboard & command palette

- [ ] `Ctrl/Cmd+K` opens/closes the palette from anywhere, **including while typing in an input**; `Ctrl/Cmd+N` focuses the composer; `Ctrl/Cmd+,` opens Settings; `Ctrl/Cmd+1–4` switch tabs; `Ctrl/Cmd+R`, `Ctrl/Cmd+Shift+V`, `?`, `Esc` behave as before.
- [ ] Shortcut branches reject `Alt`; palette/comma/digit branches require `!Shift`; the typing guard still blocks `?` and plain-letter shortcuts inside fields.
- [ ] Palette opening focuses the input synchronously (`focus({ preventScroll: true })`), no timeout race; typing filters live; `↑/↓` clamp at ends; `Enter` runs the highlighted command from current state (never a stale closure); `Esc` closes from anywhere in the palette; outside click closes; closing restores focus to the opener.
- [ ] Palette exposes `role="dialog" aria-modal="true"`, combobox input with `aria-activedescendant`, listbox/option roles with `aria-selected`; Tab never leaves the palette.
- [ ] The shortcuts dialog, updated shortcut list, and palette command labels exist in **all 6 locales**; no untranslated English inside fr/hi/ru/zh-CN/ar views and no clipped text at 820×600.
- [ ] Dialogs/modals: focus moves inside on open, Tab cycles, Escape closes only the topmost layer, closing restores focus to the opener, exit animation plays (~120–140ms) and is instant under reduced motion.
- [ ] Full keyboard-only walkthrough: launch → `Ctrl+K` → "History" → `Tab` to search → `Esc`/back → `Ctrl+,` → toggle theme → `Esc` on a confirm dialog → `Ctrl+1` → `Ctrl+N` → paste. No dead ends, no focus lost to `body`.

### 5E. Paint, layout stability, performance

- [ ] Tab switch has no long task > 50ms caused by the switch; only `transform` and `opacity` animate for page enter, indicator, drawer, thumb, progress; the only accepted layout animation is the desktop sidebar width.
- [ ] CLS ≈ 0 on tab switch, row actions, palette/dialog open, theme switch, and font swap (indicator remeasures on `document.fonts.ready`).
- [ ] 10,000-row queue scrolls smoothly (virtualizer stable; if Reading Room row heights changed, `estimateSize` updated); row memoization means one intent re-renders one row.
- [ ] Style audit: `transition: all` = 0; `backdrop-filter` = 0; `filter: brightness` = 0; `--shadow-control` gone; card hover does not transition `box-shadow`.
- [ ] No listener/observer leaks: `ResizeObserver`, scroll listener, `hashchange`, keydown handlers all cleaned up on unmount.
- [ ] `html.app-hidden` still pauses animations and transitions when the window is hidden; zero CPU animation when queue is idle (spinner exists only during busy states).

### 5F. RTL & six locales

- [ ] Downloads, History, Extension, Settings, palette, dialogs, and drawer all checked under `dir="rtl"`: logical padding/margins, indicator inline-start, progress fills from the right (`scaleX` origin), segmented thumb direction, chevrons/back-forward/panel icons flipped; play, pause, download, progress bars **not** flipped.
- [ ] Arabic: line-height 1.6–1.65 inside controls does not clip; no negative letter-spacing; user titles/URLs use `dir="auto"` + `unicode-bidi: plaintext`; numerals next to Arabic text wrapped in `<bdi>`.
- [ ] French, Russian, Chinese, Hindi: no clipped labels in nav, buttons, palette commands, or Settings rows at 820×600 and 390px; Settings rows stack control-under-label ≤ 640px.
- [ ] Palette search finds commands in English keywords **and** localized labels; no hard-coded English strings in new components.
- [ ] Date, size, speed and ETA formatting continue through existing locale helpers.

### 5G. Accessibility & reduced motion

- [ ] `prefers-reduced-motion: reduce` (OS or DevTools emulation): page enter, indicator glide, drawer, palette/dialog, spinner, thumb, and progress animations are removed or instant; scroll-to-top is instant; no smooth scrolling anywhere.
- [ ] Screen-reader pass (NVDA or VoiceOver): current page announced via `aria-current`; counts read as words; busy rows announce once plus the toast; palette is a usable combobox/listbox; dialogs are labelled by their heading; toasts remain `role="status"`.
- [ ] Every icon-only button has a state-aware localized name ("Pause download", "Resume download", "Cancel archive", "Collapse sidebar", "Expand sidebar").
- [ ] Focus ring visible at every stop in both themes (accent ring vs adjacent surface ≥ 3:1; verifiable from the palette table numbers).
- [ ] Row action targets stay ≥ 28px (Dispatch) and ≥ 30px (Ledger/Slate) at every width; narrow layout never shrinks a button below its table height.
- [ ] Keyboard + screen-reader combo path through the palette and a confirm dialog completes without a mouse.

### 5H. Visual QA & contrast gate

- [ ] `npm run build` clean (no TypeScript errors, no new Vite warnings).
- [ ] Browser console and network tab: zero errors and zero failed requests while visiting all four views, opening/closing palette and dialogs, switching theme/accent/language, and running each optimistic action.
- [ ] `npm run test:contrast` passes (all pairs × current `appAccents` list × light/dark). If the 5 accents were collapsed, `scripts/check-contrast.mjs` was updated in the same commit.
- [ ] Screenshots captured at 1440×900 and 820×600 (plus 390px drawer) in light + dark and LTR + RTL for Downloads, History, Extension, Settings, palette, and a dialog; reviewed against the direction's token table.
- [ ] CSS grep audit vs Section 2.2 targets: no `.facet-art`/gem shards, no `.title-slash`, no `text-transform: uppercase` (outside user data), `linear-gradient`/`clip-path` only where explicitly re-approved, 7-step type scale only (no sizes below 11px), 4–5 radius values, no `--accent-2`, `--accent-3*` aliased to accent.
- [ ] README screenshots (`docs/screenshots/`) updated only after the owner approves the direction.

---

## 6. Open questions for the owner

Recommended defaults are listed first; answering only Q1 unblocks Phase 1, the rest can be settled per phase.

| # | Question | Options | Recommended | Why it matters |
|---|---|---|---|---|
| 1 | **Which direction?** | Ledger / Dispatch / Reading Room / Slate | **Ledger** | Locks palette, radii, density, default mode; everything else is tuning |
| 2 | **Accent palettes:** keep the 5 existing accents (amber, hum, folio, tenth, argot)? | Collapse to the direction's single accent / keep 5 as light neutral washes / keep 2 (current amber + one alternate) | Collapse to one accent; replace the accent picker in Settings with the theme swatch row | Removes 3 live accent colours and 42 `data-accent` blocks; requires editing `appAccents` in `scripts/check-contrast.mjs` in the same commit |
| 3 | **Right rail (248px):** retire or keep? | Retire fully, storage total moves to meta line / keep as an optional toggle | Retire fully; keep the active-connections summary in the telemetry line/popover only if it is still wanted | Frees ~250px for the queue; removes the storage ring, serif quote, and multi-colour bar |
| 4 | **Sidebar status chips (All/Active/Queued/Done):** remove from the sidebar? | Remove (filter tabs in the content already cover it) / keep restyled | Remove from sidebar; restyle the content filter tabs | Sidebar becomes nav + telemetry + quick controls; no duplicated state |
| 5 | **Sidebar collapse behaviour:** | Remember last state; first run auto-collapses only if window < 1040px / always expanded on first run / never auto-collapse | Remember last; auto-collapse narrow on first run | Determines the initial `localStorage` default and first-paint width |
| 6 | **Shortcut change:** `Ctrl/Cmd+K` opens the palette, composer focus moves to `Ctrl/Cmd+N` | Approve both / pick a different palette key | Approve both; document in the shortcuts dialog and README | Existing users lose `K` → composer; conflicts if left as is |
| 7 | **History layout:** dense table header (Dispatch/Slate) vs carded list (Ledger/Reading) | Table for Dispatch/Slate; cards for Ledger/Reading / cards everywhere | Carded rows in Ledger/Reading; table header only in Dispatch/Slate | Affects markup for `HistoryView` in Phase 4 |
| 8 | **Dark-default for Slate:** if Slate is picked, flip the default `theme` setting to `"dark"`? | Flip default / keep light default | Flip only if Slate is chosen; others keep light default | Changes `src/App.tsx` default settings and first-run appearance |
| 9 | **Other surfaces:** apply the same dialog/presence/focus treatment to `UpdateModal` and the player-preparing overlay? | Yes in Phase 2–3 / dialog only | Yes, same shared Modal/hook | Avoids two animation/accessibility dialects |
| 10 | **Localization:** who reviews the new palette, shortcut, and state-label strings for fr/hi/ru/zh-CN/ar? | Owner reviews / ship best-effort and flag for native review | Ship best-effort English keys first, flag in PR for review | New accessible names and palette commands need translations |
| 11 | **Interaction smoothness addendum included?** | Yes (Section 4 + Section 5) — confirm no separate doc needed | Keep in this document; split later only if it grows | Scope check |

**Decision record (fill in when chosen):**

```
Direction:            [ Ledger | Dispatch | Reading Room | Slate ]
Accent policy:        [ single | 5 washes | 2 ]
Right rail:           [ retire | toggle ]
Sidebar chips:        [ remove | restyle ]
Collapse default:     [ remember | auto-narrow ]
Shortcuts:            [ K palette + N composer | other: ______ ]
History layout:       [ carded | table-in-B/S ]
Slate default theme:  [ dark | light ]
Approvals needed for Phase 1: ______________________________
```

---

## Appendix — Sources & verification notes

### A. Survey repositories (all checked 2026-12-24)

- Clash Verge Rev — https://github.com/clash-verge-rev/clash-verge-rev (167,306 ★)
- cc-switch — https://github.com/farion1231/cc-switch (163,783 ★)
- Hoppscotch — https://github.com/hoppscotch/hoppscotch (≈81k ★, shields badge)
- Pake — https://github.com/tw93/Pake (64,721 ★)
- Jan — https://github.com/janhq/jan (46,862 ★)
- Spacedrive — https://github.com/spacedriveapp/spacedrive (39,946 ★)
- dbx — https://github.com/t8y2/dbx (34,516 ★)
- Readest — https://github.com/readest/readest (27,718 ★)
- Screenpipe — https://github.com/screenpipe/screenpipe (22,851 ★)
- opcode — https://github.com/winfunc/opcode (22,501 ★)
- GitButler — https://github.com/gitbutlerapp/gitbutler (22,140 ★)
- Yaak — https://github.com/mountain-loop/yaak (19,680 ★)
- Pot — https://github.com/pot-app/pot-desktop (19,269 ★)
- Seelen UI — https://github.com/eythaann/Seelen-UI (19,173 ★)
- PakePlus — https://github.com/Sjj1024/PakePlus (16,764 ★)
- OmniGet — https://github.com/tonhowtf/omniget (15,090 ★)
- NoteGen — https://github.com/codexu/note-gen (13,163 ★)
- Open Video Downloader — https://github.com/jely2002/youtube-dl-gui (9,938 ★)
- Owner navigation reference: Zyro-Optimizer — https://github.com/snarefps/Zyro-Optimizer (17 ★; not part of the survey ranking)

All links returned HTTP 200 when checked. Visual claims come only from repository screenshots, README captures, or official landing pages downloaded during research; apps marked "not inspected" in Section 1.2 contributed no visual claims.

### B. Zyro-Optimizer files read (main branch, 2026-12-24)

| File | Used for |
|---|---|
| `src/renderer/App.tsx` | Hash routing (`:42–44`), collapse persistence (`:72`, `:100`, `:141`), `NavItem` (`:46–57`), indicator measurement (`:106–109`, `:155–160`), shortcut handler (`:89–97`), eager pages + keyed page container (`:6–22`, `:196–197`), `EASE` (`:44`) |
| `src/renderer/index.css` | Timing/ease tokens (`:65–71`), flat cards (`:29`, `:58`), button states (`:85–109`), `page-enter` (`:129–130`), keyframes, focus-visible, reduced-motion (`:235–237`) |
| `src/renderer/lib/routes.ts` | 21-route registry, labels/icons/groups/keywords (`:9–31`), `go()` (`:33`) |
| `src/renderer/components/CommandPalette.tsx` | Presence (`:60`), layout/backdrop (`:65–66`), focus timing (`:31`), keyboard handling (`:77–86`), outside click, footer hints |
| `src/renderer/hooks/usePresence.ts` | Exit-presence hook (`:3–14`) |
| `src/renderer/components/ui.tsx` | Button busy ring (`:53–67`), Modal with presence (`:172–190`) |
| `docs/screenshots/darkmode.png`, `docs/screenshots/lightmode.png` (README) | Visual language check (flat Windows 11 Settings look) |

### C. Zylra files referenced

`src/styles.css` (4,935 lines), `src/App.tsx`, `src/components/DownloadsView.tsx`, `src/components/HistoryView.tsx`, `src/components/SettingsView.tsx`, `src/components/Dialog.tsx`, `src/i18n.ts`, `src/locales/{fr,hi,ru,zh-CN}.ts`, `src/fonts.css`, `scripts/check-contrast.mjs`, `src-tauri/src/lib.rs` (window size only), `docs/screenshots/` (current light/dark/RTL captures).

### D. How the token tables were validated

- Every hex value was converted to OKLCH (`oklch(L% C H)`), and the 20 contrast pairs enforced by `scripts/check-contrast.mjs` were recomputed for each direction × mode (text on bg and surface ≥ 7:1; text-soft on surface and surface-2 ≥ 4.5:1; muted on surface and bg ≥ 4.5:1; accent-contrast on accent ≥ 4.5:1; accent-ink on surface and on the 14% accent-soft composite ≥ 4.5:1; the same for `--accent-3` with ≥ 3:1 on its soft mix; danger/warning/success/info on surface and on their 14% soft composites ≥ 4.5:1). All four directions pass in both themes when `--accent-3*` aliases to `--accent*`.
- Contrast ratios quoted in 3.1–3.4 are computed from the hex values in the same tables, using WCAG 2.x relative-luminance math.
- Slate light `--info` was adjusted from `#0b6bcb` to `#0a58ad` because the original failed the 14% soft-mix check (4.32:1).
- Hover/pressed state fills: hover = 88% accent + 12% text colour; pressed = 76% accent + 24% text in light themes and 86% accent + 14% background in dark themes (i.e. both pressed states step darker than the accent, matching Zyro's darker `:active` step). The exact hex values are listed under each direction's token table, and accent-contrast stays ≥ 5.7:1 in every state.
- `--accent-soft` is published as a solid hex equal to the 14% accent-on-surface composite, matching how the contrast script evaluates the soft pairs.
