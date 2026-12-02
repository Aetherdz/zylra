# Third-Party Licenses

Zylra itself is licensed under the MIT License (see `LICENSE`). This file lists
the **direct** dependencies declared in `src-tauri/Cargo.toml` and
`package.json`, with the versions resolved in `src-tauri/Cargo.lock` and
`package-lock.json`. Each dependency is distributed under its own license; the
license identifiers below are the ones declared by the packages.

This list covers direct dependencies only. Transitive dependencies (hundreds of
crates and npm packages) remain under their respective licenses; consult each
package's own metadata for the full text.

## Rust / Cargo (direct dependencies)

| Crate | Version | License |
| --- | --- | --- |
| `tauri` | 2.13.0 | MIT OR Apache-2.0 |
| `serde` | 1.0.229 | MIT OR Apache-2.0 |
| `serde_json` | 1.0.154 | MIT OR Apache-2.0 |
| `rusqlite` | 0.32.1 | MIT |
| `reqwest` | 0.12.28 | MIT OR Apache-2.0 |
| `sha2` | 0.10.9 | MIT OR Apache-2.0 |
| `getrandom` | 0.2.17 | MIT OR Apache-2.0 |
| `url` | 2.5.9 | MIT OR Apache-2.0 |
| `tokio` | 1.54.1 | MIT |
| `futures-util` | 0.3.34 | MIT OR Apache-2.0 |
| `semver` | 1.0.28 | MIT OR Apache-2.0 |
| `tauri-plugin-dialog` | 2.9.0 | Apache-2.0 OR MIT |
| `tauri-plugin-opener` | 2.7.3 | Apache-2.0 OR MIT |
| `tauri-plugin-notification` | 2.8.1 | Apache-2.0 OR MIT |
| `tauri-plugin-updater` | 2.14.1 | Apache-2.0 OR MIT |
| `tauri-plugin-process` | 2.4.0 | Apache-2.0 OR MIT |
| `zip` | 2.6.1 | MIT |
| `tar` | 0.4.46 | MIT OR Apache-2.0 |
| `lzma-rs` | 0.3.0 | MIT |
| `libc` (Unix only) | 0.2.191 | MIT OR Apache-2.0 |
| `tauri-build` (build dependency) | 2.8.0 | MIT OR Apache-2.0 |

Note: `rusqlite` uses the `bundled` feature, which compiles the SQLite C
library from source. SQLite is in the public domain.

## JavaScript / npm (direct dependencies)

### Runtime dependencies

| Package | Version | License |
| --- | --- | --- |
| `@tauri-apps/api` | 2.13.0 | Apache-2.0 OR MIT |
| `react` | 19.3.1 | MIT |
| `react-dom` | 19.3.1 | MIT |

### Development dependencies

| Package | Version | License |
| --- | --- | --- |
| `@tauri-apps/cli` | 2.13.0 | Apache-2.0 OR MIT |
| `@types/react` | 19.3.3 | MIT |
| `@types/react-dom` | 19.3.0 | MIT |
| `@vitejs/plugin-react` | 6.3.0 | MIT |
| `typescript` | 5.9.3 | Apache-2.0 |
| `vite` | 8.4.0 | MIT |

## External tools (not bundled)

Zylra can invoke the following tools if they are installed on the user's system.
They are **not** distributed with Zylra:

- **yt-dlp** — Unlicense (public domain dedication).
- **FFmpeg** — LGPL/GPL depending on the build; consult the installed build.
- **Deno** — MIT.

## Trademarks

All product names, logos and brands are the property of their respective
owners.
