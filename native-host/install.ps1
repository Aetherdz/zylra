# Registers the Zylra native messaging host for the current Windows user.
# No administrator rights are needed.
#
#   powershell -ExecutionPolicy Bypass -File native-host\install.ps1
#   powershell -ExecutionPolicy Bypass -File native-host\install.ps1 -HostBinary C:\path\zylra-host.exe
#   powershell -ExecutionPolicy Bypass -File native-host\install.ps1 -Uninstall
#
# Manifests and the host binary live under %APPDATA%\app.zylra.desktop, so the
# registration survives moving or deleting the repository.

param(
    [string]$HostBinary = "",
    [switch]$SkipBuild,
    [switch]$Uninstall
)

$ErrorActionPreference = "Stop"

$HostName = "com.zylra.bridge"
$ChromeExtensionId = "ddohmgenibpfpkokfihlndlbdmohchip"
$EdgeExtensionId = "copoalgejiimjkgkfbomhcmlpjkipobb"
$GeckoId = "zylra@zylra.app"

$RepoRoot = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$DataDir = Join-Path $env:APPDATA "app.zylra.desktop"
$InstalledBin = Join-Path $DataDir "bin\zylra-host.exe"

# Registry roots that Chromium-family browsers read, plus Firefox.
$RegistryBrowsers = @(
    "Software\Google\Chrome\NativeMessagingHosts",
    "Software\Chromium\NativeMessagingHosts",
    "Software\Microsoft\Edge\NativeMessagingHosts",
    "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts",
    "Software\Vivaldi\NativeMessagingHosts",
    "Software\Mozilla\NativeMessagingHosts"
)

function Unregister-Host {
    foreach ($root in $RegistryBrowsers) {
        $key = "HKCU:\$root\$HostName"
        if (Test-Path $key) {
            Remove-Item $key -Recurse -Force
            Write-Host "  removed $key"
        }
    }
    $manifestDir = Join-Path $DataDir "native-messaging"
    if (Test-Path $manifestDir) {
        Remove-Item $manifestDir -Recurse -Force
    }
    if (Test-Path $InstalledBin) {
        Remove-Item $InstalledBin -Force
    }
    Write-Host "Removed the Zylra native messaging host."
}

if ($Uninstall) {
    Unregister-Host
    exit 0
}

if (-not $HostBinary) {
    if (-not $SkipBuild) {
        if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
            throw "cargo was not found. Install Rust, or pass -HostBinary PATH."
        }
        Write-Host "Building zylra-host (release)..."
        Push-Location (Join-Path $RepoRoot "native-host")
        try {
            cargo build --release
        } finally {
            Pop-Location
        }
    }
    $targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $RepoRoot "native-host\target" }
    $HostBinary = Join-Path $targetDir "release\zylra-host.exe"
}

if (-not (Test-Path $HostBinary)) {
    throw "Host binary not found: $HostBinary"
}

$binDir = Split-Path -Parent $InstalledBin
New-Item -ItemType Directory -Force -Path $binDir | Out-Null
Copy-Item -Force $HostBinary $InstalledBin
Write-Host "Installed host binary: $InstalledBin"

$manifestDir = Join-Path $DataDir "native-messaging"
New-Item -ItemType Directory -Force -Path $manifestDir | Out-Null

$chromiumManifest = Join-Path $manifestDir "$HostName.chrome.json"
$firefoxManifest = Join-Path $manifestDir "$HostName.firefox.json"

# Chromium reads a single manifest; Firefox reads the same shape with
# allowed_extensions instead of allowed_origins, so two files keep it obvious.
$chromiumBody = [ordered]@{
    name = $HostName
    description = "Zylra desktop downloader bridge"
    path = $InstalledBin
    type = "stdio"
    allowed_origins = @(
        "chrome-extension://$ChromeExtensionId/",
        "chrome-extension://$EdgeExtensionId/"
    )
}
$firefoxBody = [ordered]@{
    name = $HostName
    description = "Zylra desktop downloader bridge"
    path = $InstalledBin
    type = "stdio"
    allowed_extensions = @($GeckoId)
}

$chromiumBody | ConvertTo-Json -Depth 4 | Set-Content -Encoding UTF8 $chromiumManifest
$firefoxBody | ConvertTo-Json -Depth 4 | Set-Content -Encoding UTF8 $firefoxManifest

$registered = 0
foreach ($root in $RegistryBrowsers) {
    $isFirefox = $root -like "*Mozilla*"
    $manifest = if ($isFirefox) { $firefoxManifest } else { $chromiumManifest }
    $key = "HKCU:\$root\$HostName"
    New-Item -Path $key -Force | Out-Null
    Set-ItemProperty -Path $key -Name "(Default)" -Value $manifest
    Write-Host "  registered $root"
    $registered++
}

Write-Host ""
Write-Host "Registered $HostName for $registered registry location(s)."
Write-Host "Extension ID (Chromium): chrome-extension://$ChromeExtensionId/"
Write-Host "Extension ID (Edge Add-ons): chrome-extension://$EdgeExtensionId/"
Write-Host ""
Write-Host "Next: load the unpacked extension from extension\.output\chrome-mv3, then"
Write-Host "open the Zylra icon on any page."
