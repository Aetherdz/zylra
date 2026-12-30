# Contributing to Zylra

Bug reports, ideas, documentation fixes and pull requests are welcome.
Zylra is a small local-first project, so a focused change with a real test
or a clear verification line is the best way to get one merged.

## Before you start

- Search [existing issues](https://github.com/Aetherdz/zylra/issues) first;
  open a new one with the bug report or feature request template when needed.
- Issues tagged
  [`good first issue`](https://github.com/Aetherdz/zylra/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22)
  are scoped to land in one pull request. Comment on the issue so nobody
  duplicates the work.
- The [roadmap](ROADMAP.md) lists the larger directions.
- Report security problems privately as described in [`SECURITY.md`](SECURITY.md)
  instead of opening a public issue.

## Setup

Requirements: Rust stable (MSRV 1.77), Node.js 20.19+ or 22.12+, and the
Tauri 2 system libraries. On Ubuntu 22.04+:

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev \
  libayatana-appindicator3-dev librsvg2-dev libsoup-3.0-dev \
  build-essential patchelf
```

```bash
npm install
cd website && npm ci && cd ..
npm run tauri dev     # desktop app with hot reload
npm run build:site    # website and live demo into docs/
```

The live demo for screenshots runs without the Rust binary:

```bash
npx vite --port 1420 --strictPort --host 127.0.0.1
# http://127.0.0.1:1420/?demo=1&theme=light&lang=en
```

## Verify before opening a pull request

Run the checks that cover your change; the same commands run in CI:

```bash
npm run typecheck
npm test
npm run test:contrast
node scripts/test-i18n-fallback.mjs
cargo fmt --check --manifest-path src-tauri/Cargo.toml
cargo clippy --all-targets --manifest-path src-tauri/Cargo.toml -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
(cd website && npx tsc --noEmit && npm run build)
```

When you change the website or brand assets, run `npm run build:site` so the
generated `docs/` pages stay in step; do not edit generated files in `docs/`
by hand.

## Conventions

- The desktop app, extension and site ship in six languages
  (English, Arabic, Russian, Simplified Chinese, French and Hindi). Add new
  user-visible strings to every dictionary in `src/locales/` and
  `website/src/locales/`; the Arabic layout is right-to-left.
- Keep the website's single navy-cyan palette: coral is reserved for the
  primary download action and cyan carries interaction and detail. See
  `website/DESIGN.md`.
- Extension keys and the native-host manifest version are release
  contracts; do not change IDs or versions in a feature pull request.
- Write commit messages in the imperative: `fix(app): ...`,
  `feat(site): ...`, `docs: ...`, `test: ...`.
- Keep a pull request to one topic and say what you ran to verify it.

## License

By contributing you agree that your changes are released under the MIT
License in [`LICENSE`](LICENSE).
