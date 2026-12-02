# Licensing decision record

- **Project:** Zylra
- **Decision date:** 2026-12-01
- **Status:** Accepted

## Decision

Zylra is licensed under the **MIT License** (see `../LICENSE`). All original
source code in this repository is released under MIT.

## Why MIT

- Zylra is a clean-room implementation. The product goal is a small,
  auditable desktop download studio, not a redistribution of an existing
  downloader.
- MIT keeps the desktop app, the Rust backend and the React frontend easy to
  audit, reuse and package for Windows, Linux and macOS.
- MIT is compatible with the permissive third-party dependencies listed in
  `../THIRD_PARTY_LICENSES.md` (MIT, Apache-2.0, BSD-style and public-domain
  components).

## Clean-room rules used

1. The projects in `~/refs/yt-dlp-gui`, `~/refs/Yummy-Yt-Dlp` and
   `~/refs/misterdownloadmanager` were reviewed for **ideas and feature
   comparison only**.
2. No source code, no assets, no translation strings and no configuration files
   were copied from those projects or from any GPL-3.0 project.
3. Zylra talks to `yt-dlp`, `ffmpeg` and Deno as **external processes**. Those
   tools are not bundled or linked into Zylra, so their licenses do not relicense
   Zylra's source.
4. Dependency choices were restricted to permissive licenses. `THIRD_PARTY_LICENSES.md`
   records the direct dependencies and their declared licenses.

## External tools

- `yt-dlp` — Unlicense (public-domain dedication), installed by the user or
  downloaded by Zylra's optional updater from the official release and verified
  against the official `SHA2-256SUMS` file.
- `ffmpeg` — LGPL/GPL depending on the distributor's build; not bundled.
- `Deno` — MIT; not bundled.

## Rejected alternatives

- **GPL-3.0** — rejected because it would impose copyleft obligations on the
  whole desktop application and is unnecessary for this clean-room codebase.
- **Copying reference source** — rejected for provenance and licensing reasons;
  references were used only to compare product ideas.

## Maintenance

When a direct dependency is added or removed, update
`../THIRD_PARTY_LICENSES.md` in the same change. If a future dependency is not
permissive, stop and record a new decision here before merging.
