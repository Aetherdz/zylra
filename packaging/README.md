# Packaging manifests

These files are generated from the published GitHub release for a version.
Run the updater after the release workflow has uploaded every asset:

```bash
node scripts/update-packages.mjs --tag v1.0.0
```

| Channel | Output | Published to |
| --- | --- | --- |
| winget | `winget/<version>/*.yaml` | `microsoft/winget-pkgs` pull request |
| Homebrew | `homebrew/Casks/zylra.rb` | `Aetherdz/homebrew-tap` repository (`Casks/zylra.rb`) |
| AUR | `aur/zylra-bin/PKGBUILD` + `.SRCINFO` | AUR `zylra-bin` (or `makepkg -si` locally) |

The install commands and caveats are in
[`docs/packages.md`](../docs/packages.md).
