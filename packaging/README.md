# Packaging manifests

These files are generated from the published GitHub release for a version.
Run the updater after the release workflow has uploaded every asset:

```bash
node scripts/update-packages.mjs --tag v1.0.0
```

| Channel | Output | Status in 1.0.0 |
| --- | --- | --- |
| winget | `winget/<version>/*.yaml` | Not submitted; ready for a `microsoft/winget-pkgs` pull request |
| Homebrew | `homebrew/Casks/zylra.rb` | Not published; ready for a cask tap repository |
| AUR | `aur/zylra-bin/PKGBUILD` + `.SRCINFO` | Not submitted; build locally with `makepkg -si` |

The install commands and caveats are in
[`docs/packages.md`](../docs/packages.md).
