cask "zylra" do
  version "1.0.0"
  sha256 "75026554360206d3dbb46fded8a88a51bb44482e2579fff3bd4f9c990c3b8ca4"

  url "https://github.com/Aetherdz/zylra/releases/download/v#{version}/Zylra_#{version}_aarch64.dmg",
      verified: "github.com/Aetherdz/zylra/"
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
