# Writes the Zylra browser extension policy for this Windows machine (HKLM).
# Chrome, Edge, Brave, Vivaldi and Chromium refuse an off-store .crx unless a
# policy force-installs it, and Software\Policies is owned by Administrators
# under HKCU as well as HKLM — a standard process cannot write it — so run
# this from an elevated PowerShell window.
#
# On a personal PC that is not joined to Active Directory / Azure AD, not
# MDM-managed and not enrolled in Chrome Enterprise Core, Chrome, Edge and
# Brave ignore a self-hosted force-install policy. There, load the published
# Chromium zip once from the browser's extensions page in Developer mode
# (Zylra's Extension card stages the folder for you).
#
#   powershell -ExecutionPolicy Bypass -File install-windows.ps1
#   powershell -ExecutionPolicy Bypass -File install-windows.ps1 -Remove

param([switch]$Remove)

$ErrorActionPreference = "Stop"
$id  = "ddohmgenibpfpkokfihlndlbdmohchip"
$url = "https://zylra.aether-dz.cv/extension/updates.xml"

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
  throw "Run this script from an elevated PowerShell window (Run as administrator). The policy lives under HKLM\SOFTWARE\Policies, which only Administrators can write."
}

$roots = @(
  "HKLM:\SOFTWARE\Policies\Google\Chrome\ExtensionSettings",
  "HKLM:\SOFTWARE\Policies\Microsoft\Edge\ExtensionSettings",
  "HKLM:\SOFTWARE\Policies\BraveSoftware\Brave\ExtensionSettings",
  "HKLM:\SOFTWARE\Policies\Vivaldi\ExtensionSettings",
  "HKLM:\SOFTWARE\Policies\Chromium\ExtensionSettings"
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

$running = Get-Process chrome, msedge, brave, vivaldi -ErrorAction SilentlyContinue
if ($running) {
  Write-Host ""
  Write-Host "The browser is open. Close it and open it again; the policy is read on startup."
  exit 0
}

$browsers = @(
  "$env:ProgramFiles\Google\Chrome\Application\chrome.exe",
  "${env:ProgramFiles(x86)}\Google\Chrome\Application\chrome.exe",
  "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe",
  "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe",
  "$env:ProgramFiles\BraveSoftware\Brave-Browser\Application\brave.exe",
  "$env:ProgramFiles\Vivaldi\Application\vivaldi.exe",
  "${env:LOCALAPPDATA}\Google\Chrome\Application\chrome.exe",
  "${env:LOCALAPPDATA}\BraveSoftware\Brave-Browser\Application\brave.exe",
  "${env:LOCALAPPDATA}\Vivaldi\Application\vivaldi.exe"
)

foreach ($browser in $browsers) {
  if (Test-Path $browser) {
    Write-Host "Opening $browser..."
    Start-Process $browser
    break
  }
}

Write-Host ""
Write-Host "If the extension does not appear, this PC is not organization-managed and the"
Write-Host "browser ignored the self-hosted force-install policy. Open the browser's"
Write-Host "extensions page, enable Developer mode, choose Load unpacked and select the"
Write-Host "zylra-extension folder (the published zip, or the folder Zylra staged in its"
Write-Host "app data folder)."
Write-Host ""
Write-Host "Last step: open Zylra -> Extension -> Install bridge, so the extension can"
Write-Host "reach the desktop app. Without it the extension loads but cannot download."
