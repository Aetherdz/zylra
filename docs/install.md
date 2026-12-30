# Desktop app installer

`install.sh` (Linux and macOS) and `install.ps1` (Windows) install the latest
Zylra desktop release for the current user. They are the desktop-app
counterpart to the CLI installer in [`cli.md`](cli.md) and the extension
scripts in [`extension/`](extension/); every installer downloads the release
asset from GitHub Releases.

## One-line install

Linux x86_64 (AppImage) and macOS Apple silicon (DMG):

```bash
curl -fsSL https://zylra.aether-dz.cv/install.sh | bash
```

Windows x64 (PowerShell 5 or newer):

```powershell
irm https://zylra.aether-dz.cv/install.ps1 | iex
```

On an interactive terminal the installers show the Zylra wordmark in coral
(`#F28B72`) and a sixteen-cell transfer bar in cyan (`#63C6D6`) while the
package downloads. Colour is skipped when `NO_COLOR` is set or the output is
redirected.

## What the script installs

- **Linux** downloads `Zylra_<version>_amd64.AppImage` into
  `$ZYLRA_INSTALL_DIR` (default `~/.local/bin`) as `zylra`, adds that directory
  to your shell PATH (`bash`, `zsh` or `fish`), installs the icon under
  `~/.local/share/icons/hicolor/512x512/apps/zylra.png`, and writes
  `~/.local/share/applications/zylra.desktop`. Running `zylra` starts the app.
- **macOS** downloads `Zylra_<version>_aarch64.dmg`, mounts it read-only,
  copies `Zylra.app` to `/Applications` (or `~/Applications` when
  `/Applications` is not writable), removes the quarantine attribute from the
  copied bundle, and detaches the image.
- **Windows** resolves the latest release, downloads
  `Zylra_<version>_x64-setup.exe` with the same transfer bar, and runs the NSIS
  installer silently with `/S` for the current user. Open Zylra from the Start
  menu afterwards.

The script verifies that the release asset exists; a missing platform package
(for example macOS Intel, which has no desktop bundle in the current release)
fails with the GitHub Releases link and the asset name instead of installing a
partial download.

## Options

Unix (`install.sh`):

- `-v`, `--version <version>` — install a specific release (the `v` prefix is
  optional; the default is the latest non-prerelease release).
- `-p`, `--package <path>` — install a local AppImage (Linux) or DMG (macOS)
  instead of downloading (useful offline or for a build from source).
- `--no-modify-path` — do not edit shell startup files (Linux).
- `--no-desktop-entry` — do not create the Linux desktop launcher or icon.
- `-h`, `--help` — print usage.

Windows (`install.ps1`):

- `-Version <version>` — install a specific release (the `v` prefix is
  optional).
- `-Installer <path>` — run a local `Zylra_<version>_x64-setup.exe` instead of
  downloading.
- `-Help` — print usage.

Environment variables: `ZYLRA_INSTALL_DIR` overrides the Linux install
directory, `ZYLRA_APP_DIR` overrides the macOS applications directory, and
`NO_COLOR` disables colour.

## Package managers

```bash
# Windows (winget)
winget install --id Aetherdz.Zylra -e

# macOS (Homebrew tap)
brew install --cask aetherdz/tap/zylra

# Arch Linux (AUR)
yay -S zylra-bin
```

The manifests live under [`packaging/`](../packaging/) in the repository; see
[`packages.md`](packages.md) for details and local build instructions.

## Verifying downloads

Every release publishes a `SHA256SUMS` asset. Download it next to the
installer and compare the hash before running the file:

```bash
# Linux
sha256sum -c SHA256SUMS --ignore-missing -- Zylra_<version>_amd64.AppImage
# macOS
shasum -a 256 -c SHA256SUMS --ignore-missing -- Zylra_<version>_aarch64.dmg
# Windows (PowerShell)
Get-FileHash .\Zylra_<version>_x64-setup.exe -Algorithm SHA256
```

The value must appear next to the file name in `SHA256SUMS`.

## Published desktop packages

The desktop bundles are built for Linux x86_64 (`.AppImage` and `.deb`), macOS
Apple silicon (`.dmg` and `.app.tar.gz`) and Windows x64 (NSIS `.exe`). The
`zylra-cli` binaries are published separately for Linux, macOS (Intel and Apple
silicon) and Windows; see [`cli.md`](cli.md). Prefer a package manager or an
offline install? Download any asset from
[GitHub Releases](https://github.com/Aetherdz/zylra/releases/latest) and verify
it against `SHA256SUMS`.
