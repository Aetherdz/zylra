#!/usr/bin/env node
// Regenerates the winget, Homebrew and AUR manifests from a published release.
// Usage: node scripts/update-packages.mjs [--tag v1.0.1]
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const root = process.cwd();
const tagArgIndex = process.argv.indexOf("--tag");
const tag = tagArgIndex >= 0 ? process.argv[tagArgIndex + 1] : "v1.0.1";
const version = tag.replace(/^v/, "");
const repo = "Aetherdz/zylra";

const raw = execFileSync(
  "gh",
  ["api", `repos/${repo}/releases/tags/${tag}`],
  { encoding: "utf8" },
);
const release = JSON.parse(raw);
const assets = new Map(release.assets.map((asset) => [asset.name, asset]));
function asset(name) {
  const found = assets.get(name);
  if (!found) throw new Error(`release ${tag} has no asset named ${name}`);
  return found;
}
function sha256Of(name) {
  const digest = asset(name).digest || "";
  if (digest.startsWith("sha256:")) return digest.slice("sha256:".length).toLowerCase();
  const url = asset(name).browser_download_url;
  const body = execFileSync("curl", ["-fsSL", url], { maxBuffer: 512 * 1024 * 1024 });
  return createHash("sha256").update(body).digest("hex");
}
function write(relative, content) {
  const target = join(root, relative);
  mkdirSync(join(target, ".."), { recursive: true });
  writeFileSync(target, content);
  console.log(`wrote ${relative}`);
}

const exeName = `Zylra_${version}_x64-setup.exe`;
const dmgName = `Zylra_${version}_aarch64.dmg`;
const appImageName = `Zylra_${version}_amd64.AppImage`;
const exeSha = sha256Of(exeName);
const dmgSha = sha256Of(dmgName);
const appImageSha = sha256Of(appImageName);
const iconPath = join(root, "website/public/zylra-icon-512.png");
const iconSha = createHash("sha256").update(readFileSync(iconPath)).digest("hex");
const releaseDate = (release.published_at || new Date().toISOString()).slice(0, 10);
const manifestVersion = "1.10.0";

// --- winget -----------------------------------------------------------------
write(
  `packaging/winget/${version}/Aetherdz.Zylra.yaml`,
  `# yaml-language-server: $schema=https://aka.ms/winget-manifest.version.${manifestVersion}.schema.json

PackageIdentifier: Aetherdz.Zylra
PackageVersion: ${version}
DefaultLocale: en-US
ManifestType: version
ManifestVersion: ${manifestVersion}
`,
);
write(
  `packaging/winget/${version}/Aetherdz.Zylra.installer.yaml`,
  `# yaml-language-server: $schema=https://aka.ms/winget-manifest.installer.${manifestVersion}.schema.json

PackageIdentifier: Aetherdz.Zylra
PackageVersion: ${version}
InstallerType: nullsoft
Scope: user
InstallModes:
  - interactive
  - silent
  - silentWithProgress
UpgradeBehavior: install
ReleaseDate: ${releaseDate}
Installers:
  - Architecture: x64
    InstallerUrl: https://github.com/${repo}/releases/download/${tag}/${exeName}
    InstallerSha256: ${exeSha.toUpperCase()}
    ProductCode: Zylra
ManifestType: installer
ManifestVersion: ${manifestVersion}
`,
);
write(
  `packaging/winget/${version}/Aetherdz.Zylra.locale.en-US.yaml`,
  `# yaml-language-server: $schema=https://aka.ms/winget-manifest.defaultLocale.${manifestVersion}.schema.json

PackageIdentifier: Aetherdz.Zylra
PackageVersion: ${version}
PackageLocale: en-US
Publisher: Aetherdz
PublisherUrl: https://github.com/Aetherdz
PublisherSupportUrl: https://github.com/${repo}/issues
Author: Aetherdz
PackageName: Zylra
PackageUrl: https://zylra.aether-dz.cv/
License: MIT
LicenseUrl: https://github.com/${repo}/blob/main/LICENSE
Copyright: Copyright (c) 2026 Aetherdz
ShortDescription: Local-first download manager for direct files and media pages
Description: Zylra puts direct files and media pages in one local queue, downloads over automatic HTTP Range connections up to 32, resumes from the last byte and plays downloaded audio and video.
Moniker: zylra
Tags:
  - download-manager
  - downloader
  - yt-dlp
  - cross-platform
  - open-source
ReleaseNotesUrl: https://github.com/${repo}/releases/tag/${tag}
ManifestType: defaultLocale
ManifestVersion: ${manifestVersion}
`,
);

// --- Homebrew ---------------------------------------------------------------
write(
  "packaging/homebrew/Casks/zylra.rb",
  `cask "zylra" do
  version "${version}"
  sha256 "${dmgSha}"

  url "https://github.com/${repo}/releases/download/v#{version}/Zylra_#{version}_aarch64.dmg",
      verified: "github.com/${repo}/"
  name "Zylra"
  desc "Local-first download manager for direct files and media pages"
  homepage "https://zylra.aether-dz.cv/"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on arch: :arm64

  app "Zylra.app"

  zap trash: [
    "~/Library/Application Support/app.zylra.desktop",
    "~/Library/Caches/app.zylra.desktop",
    "~/Library/Preferences/app.zylra.desktop.plist",
    "~/Library/WebKit/app.zylra.desktop",
  ]
end
`,
);

// --- AUR --------------------------------------------------------------------
write(
  "packaging/aur/zylra-bin/PKGBUILD",
  `# Maintainer: Aetherdz
pkgname=zylra-bin
pkgver=${version}
pkgrel=1
pkgdesc="Local-first download manager for direct files and media pages"
arch=('x86_64')
url="https://zylra.aether-dz.cv/"
license=('MIT')
depends=('gtk3' 'webkit2gtk-4.1' 'libayatana-appindicator' 'fuse2')
provides=('zylra')
conflicts=('zylra')
options=('!strip' '!debug')
noextract=(\"\${pkgname}-\${pkgver}.AppImage\")
source=("\${pkgname}-\${pkgver}.AppImage::https://github.com/${repo}/releases/download/v\${pkgver}/${appImageName}"
        "zylra.png::https://raw.githubusercontent.com/${repo}/${tag}/website/public/zylra-icon-512.png")
sha256sums=('${appImageSha}'
            '${iconSha}')
validpgpkeys=()

package() {
  install -Dm755 "\${srcdir}/\${pkgname}-\${pkgver}.AppImage" "\${pkgdir}/opt/zylra/Zylra.AppImage"
  install -d "\${pkgdir}/usr/bin"
  ln -s /opt/zylra/Zylra.AppImage "\${pkgdir}/usr/bin/zylra"
  install -Dm644 "\${srcdir}/zylra.png" "\${pkgdir}/usr/share/icons/hicolor/512x512/apps/zylra.png"
  install -Dm644 /dev/stdin "\${pkgdir}/usr/share/applications/zylra.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Zylra
Comment=Every site. One downloader.
Exec=/opt/zylra/Zylra.AppImage %u
Icon=zylra
Terminal=false
Categories=Network;FileTransfer;Utility;
Keywords=download;downloader;manager;
StartupNotify=true
EOF
}
`,
);
write(
  "packaging/aur/zylra-bin/.SRCINFO",
  `pkgbase = zylra-bin
	pkgdesc = Local-first download manager for direct files and media pages
	pkgver = ${version}
	pkgrel = 1
	url = https://zylra.aether-dz.cv/
	arch = x86_64
	license = MIT
	depends = gtk3
	depends = webkit2gtk-4.1
	depends = libayatana-appindicator
	depends = fuse2
	provides = zylra
	conflicts = zylra
	noextract = zylra-bin-${version}.AppImage
	source = zylra-bin-${version}.AppImage::https://github.com/${repo}/releases/download/${tag}/${appImageName}
	source = zylra.png::https://raw.githubusercontent.com/${repo}/${tag}/website/public/zylra-icon-512.png
	sha256sums = ${appImageSha}
	sha256sums = ${iconSha}

pkgname = zylra-bin
`,
);

console.log(`\nUpdated packaging manifests for ${tag}.`);
