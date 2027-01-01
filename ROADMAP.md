# Zylra roadmap

Zylra 1.0.1 is the current stable desktop release for Windows, Linux and macOS. This
page lists the near-term work and the smaller tasks that are ready for a
first contribution. Nothing here is a promise of a date; priorities follow
bug reports and real use.

## Near term (1.1)

- **Package channels**: publish the prepared winget, Homebrew and AUR
  manifests, then add Flatpak on Flathub and Scoop on Windows and refresh
  the manifests on every release.
- **Installers that never warn**: signed Windows executables and notarized
  macOS images when release signing secrets are configured, with the
  existing `SHA256SUMS` and signed updater metadata kept as the fallback.
- **macOS builds beyond Apple silicon**: an Intel (x86_64) or universal
  bundle in the release workflow.
- **Player**: chapter navigation, subtitle styling and a queue-aware
  "next file" control for downloaded playlists.
- **Queue and archives**: split-archive presets, per-schedule speed limits
  and a compact list density for very large queues.

## Later

- **Community translations**: Spanish, Turkish and Indonesian interface
  dictionaries after the existing six languages stay fully covered.
- **Accessibility audit** of the desktop app, extension popup and site with
  keyboard and screen-reader passes, including the RTL layout.
- **Extension**: Firefox packaged release and a single install card that
  covers Chromium and Firefox from the same flow.
- **Benchmarks**: repeatable large-file runs published next to the existing
  fragment and memory measurements.

## Good first issues

These tasks are small, self-contained and labelled
[`good first issue`](https://github.com/Aetherdz/zylra/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22)
on GitHub:

- Add a Scoop manifest under `packaging/scoop/` for the Windows installer.
- Add shell completions for `zy` (bash, zsh and fish) and a short doc page.
- Make `install.sh` and `install.ps1` verify the downloaded asset against the
  release `SHA256SUMS` before installing it.
- Extend the Playwright QA script to assert no horizontal overflow on the
  six language home pages at 390 px in both themes.
- Add the download page's release-assets table to the QA screenshot pass
  in the website QA notes.

Open an issue first if you want to take one on, or send a pull request that
links the issue. `CONTRIBUTING.md` has the setup and verification commands.
