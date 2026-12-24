# Applies the Zylra extension policy for all users of this machine and,
# optionally, registers the native messaging host system-wide.
# Chrome, Edge and Brave honor a self-hosted force-install policy only on
# managed devices (Active Directory / Azure AD joined, MDM-enrolled or Chrome
# Enterprise Core); on unmanaged PCs load the published zip via developer mode.
#
#   powershell -ExecutionPolicy Bypass -File policy\windows-register.ps1 `
#       -UpdateUrl https://zylra.aether-dz.cv/extension/updates.xml `
#       -HostBinary "C:\Program Files\Zylra\zylra-host.exe"
#
#   powershell -ExecutionPolicy Bypass -File policy\windows-register.ps1 -Uninstall
#
# Needs an elevated shell: these are HKLM policy keys, not per-user settings.

param(
    [string]$UpdateUrl = "https://zylra.aether-dz.cv/extension/updates.xml",
    [string]$HostBinary = "",
    [switch]$Uninstall
)

$ErrorActionPreference = "Stop"

$ExtensionId = "ddohmgenibpfpkokfihlndlbdmohchip"
$EdgeExtensionId = "copoalgejiimjkgkfbomhcmlpjkipobb"
$HostName = "com.zylra.bridge"
$GeckoId = "zylra@zylra.app"

$PolicyRoots = @(
    "HKLM:\SOFTWARE\Policies\Google\Chrome",
    "HKLM:\SOFTWARE\Policies\Microsoft\Edge",
    "HKLM:\SOFTWARE\Policies\Chromium",
    "HKLM:\SOFTWARE\Policies\BraveSoftware\Brave"
)
$HostRoots = @(
    "HKLM:\SOFTWARE\Google\Chrome\NativeMessagingHosts",
    "HKLM:\SOFTWARE\Microsoft\Edge\NativeMessagingHosts",
    "HKLM:\SOFTWARE\Chromium\NativeMessagingHosts",
    "HKLM:\SOFTWARE\BraveSoftware\Brave-Browser\NativeMessagingHosts",
    "HKLM:\SOFTWARE\Mozilla\NativeMessagingHosts"
)

function Test-Admin {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

if (-not (Test-Admin)) {
    throw "Run this from an elevated PowerShell window; it writes HKLM policy keys."
}

if ($Uninstall) {
    foreach ($root in $PolicyRoots) {
        if (Test-Path $root) {
            Remove-ItemProperty -Path $root -Name "ExtensionSettings" -ErrorAction SilentlyContinue
            Write-Host "  cleared ExtensionSettings in $root"
        }
    }
    foreach ($root in $HostRoots) {
        $key = "$root\$HostName"
        if (Test-Path $key) {
            Remove-Item $key -Recurse -Force
            Write-Host "  removed $key"
        }
    }
    $manifest = Join-Path $env:ProgramData "Zylra\$HostName.json"
    if (Test-Path $manifest) { Remove-Item $manifest -Force }
    Write-Host "Zylra extension policy removed."
    exit 0
}

if (-not $UpdateUrl) {
    throw "Pass -UpdateUrl https://zylra.aether-dz.cv/extension/updates.xml"
}

$settings = @{
    ExtensionSettings = @{
        $ExtensionId = @{
            installation_mode = "force_installed"
            update_url        = $UpdateUrl
            toolbar_pin       = "force_pinned"
        }
    }
}
$json = $settings | ConvertTo-Json -Depth 6 -Compress

foreach ($root in $PolicyRoots) {
    New-Item -Path $root -Force | Out-Null
    New-ItemProperty -Path $root -Name "ExtensionSettings" -PropertyType String `
        -Value $json -Force | Out-Null
    Write-Host "  applied ExtensionSettings in $root"
}

if ($HostBinary) {
    if (-not (Test-Path $HostBinary)) {
        throw "Host binary not found: $HostBinary"
    }
    $manifestDir = Join-Path $env:ProgramData "Zylra"
    New-Item -ItemType Directory -Force -Path $manifestDir | Out-Null
    $manifestPath = Join-Path $manifestDir "$HostName.json"
    $manifest = [ordered]@{
        name            = $HostName
        description     = "Zylra desktop downloader bridge"
        path            = (Resolve-Path $HostBinary).Path
        type            = "stdio"
        allowed_origins = @(
            "chrome-extension://$ExtensionId/",
            "chrome-extension://$EdgeExtensionId/"
        )
        allowed_extensions = @($GeckoId)
    }
    $manifest | ConvertTo-Json -Depth 4 | Set-Content -Encoding UTF8 $manifestPath
    foreach ($root in $HostRoots) {
        $key = "$root\$HostName"
        New-Item -Path $key -Force | Out-Null
        Set-ItemProperty -Path $key -Name "(Default)" -Value $manifestPath
        Write-Host "  registered $key"
    }
}

Write-Host ""
Write-Host "Extension id : $ExtensionId"
Write-Host "Edge store id: $EdgeExtensionId"
Write-Host "Update URL   : $UpdateUrl"
if ($HostBinary) { Write-Host "Host binary  : $HostBinary" }
Write-Host "Open chrome://policy to confirm the policy is applied."
