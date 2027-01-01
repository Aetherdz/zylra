cask "zylra" do
  version "1.0.1"
  sha256 "6cbf8074fedd7f9a0e4547739bc9094fcc5896c3a9be3dfd84f61b63adad0018"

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
