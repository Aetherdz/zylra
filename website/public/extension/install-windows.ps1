# Installs the Zylra browser extension for the current Windows user, without
# administrator rights, by writing the same per-user policy Chrome, Edge and
# Brave read at startup. An off-store .crx is rejected unless a policy
# force-installs it; this is that policy.
#
#   powershell -ExecutionPolicy Bypass -File install-windows.ps1
#   powershell -ExecutionPolicy Bypass -File install-windows.ps1 -Remove

param([switch]$Remove)

$ErrorActionPreference = "Stop"
$id  = "ddohmgenibpfpkokfihlndlbdmohchip"
$url = "https://zylra.aether-dz.cv/extension/updates.xml"

$roots = @(
  "HKCU:\Software\Policies\Google\Chrome\ExtensionSettings",
  "HKCU:\Software\Policies\Microsoft\Edge\ExtensionSettings",
  "HKCU:\Software\Policies\BraveSoftware\Brave\ExtensionSettings"
)

foreach ($root in $roots) {
  $key = Join-Path $root $id
  if ($Remove) {
    if (Test-Path $key) {
      Remove-Item -Path $key -Recurse -Force
      Write-Host "Removed $key"
    }
    continue
  }
  New-Item -Path $key -Force | Out-Null
  New-ItemProperty -Path $key -Name "installation_mode" -Value "force_installed" -PropertyType String -Force | Out-Null
  New-ItemProperty -Path $key -Name "update_url" -Value $url -PropertyType String -Force | Out-Null
  New-ItemProperty -Path $key -Name "toolbar_pin" -Value "force_pinned" -PropertyType String -Force | Out-Null
  Write-Host "Registered $key"
}

if ($Remove) {
  Write-Host "Restart the browser to remove the extension."
  exit 0
}

$running = Get-Process chrome, msedge, brave -ErrorAction SilentlyContinue
if ($running) {
  Write-Host ""
  Write-Host "The browser is open. Close it and open it again; the extension is installed on startup."
  exit 0
}

$browsers = @(
  "$env:ProgramFiles\Google\Chrome\Application\chrome.exe",
  "${env:ProgramFiles(x86)}\Google\Chrome\Application\chrome.exe",
  "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe",
  "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe",
  "$env:ProgramFiles\BraveSoftware\Brave-Browser\Application\brave.exe"
)

foreach ($browser in $browsers) {
  if (Test-Path $browser) {
    Write-Host "Opening $browser..."
    Start-Process $browser
    break
  }
}

Write-Host ""
Write-Host "Last step: open Zylra -> Extension -> Install bridge, so the extension can"
Write-Host "reach the desktop app. Without it the extension loads but cannot download."
