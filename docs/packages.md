# Package-manager installs

The one-line installers (`install.sh` / `install.ps1`) and the release
packages remain the primary install path. These channels add the same
releases to common package managers so the app is installed and updated
without downloading an executable by hand.

Manifest sources are kept in [`packaging/`](https://github.com/Aetherdz/zylra/tree/main/packaging)
and regenerated from the release assets for each version.

## Windows — winget

```powershell
winget install --id Aetherdz.Zylra -e
```

The manifest is `packaging/winget/Aetherdz.Zylra.yaml` and trees.

## macOS — Homebrew

```bash
brew install --cask aetherdz/tap/zylra
```

The tap lives at [`Aetherdz/homebrew-tap`](https://github.com/Aetherdz/homebrew-tap)
and the cask source is mirrored in `packaging/homebrew/Casks/zylra.rb`.
The cask installs the Apple silicon `.dmg` and removes the app's data on
`brew uninstall --zap`.

## Arch Linux — AUR

```bash
yay -S zylra-bin
```

The package is `packaging/aur/zylra-bin/` (`PKGBUILD` + `.SRCINFO`). It wraps
the official `Zylra_<version>_amd64.AppImage` and installs the launcher,
desktop entry and icon. Until the package is published to the AUR, build
it locally:

```bash
git clone https://github.com/Aetherdz/zylra.git
cd zylra/packaging/aur/zylra-bin
makepkg -si
```

## Debian / Ubuntu

Use the `.deb` asset from the release, or install the AppImage through
`install.sh`; see [`install.md`](install.md).
