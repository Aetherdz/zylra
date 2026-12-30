# Package-manager manifests

The one-line installers (`install.sh` / `install.ps1`) and the release
packages are the supported install path for Zylra 1.0.0. Package-manager
channels are prepared but **not published yet**: no winget, Homebrew or AUR
package exists for this release, so the manifests below are for future
submission or local builds.

Manifest sources are kept in [`packaging/`](https://github.com/Aetherdz/zylra/tree/main/packaging)
and regenerated from the release assets with `node scripts/update-packages.mjs --tag v1.0.0`:

| Channel | Files | Status |
| --- | --- | --- |
| winget | `packaging/winget/<version>/*.yaml` | Ready for a `microsoft/winget-pkgs` pull request |
| Homebrew | `packaging/homebrew/Casks/zylra.rb` | Ready for a `homebrew-*` tap repository |
| AUR | `packaging/aur/zylra-bin/PKGBUILD` + `.SRCINFO` | Ready to submit or build locally |

## Local AUR build

The AUR package wraps the official `Zylra_<version>_amd64.AppImage` and
installs the launcher, desktop entry and icon. It can be built from a clone:

```bash
git clone https://github.com/Aetherdz/zylra.git
cd zylra/packaging/aur/zylra-bin
makepkg -si
```

## macOS cask

`packaging/homebrew/Casks/zylra.rb` installs the Apple silicon `.dmg` and
removes the app's data on `zap`; a tap repository can publish that file
unchanged.

## Debian / Ubuntu

Use the `.deb` asset from the release, or install the AppImage through
`install.sh`; see [`install.md`](install.md).
