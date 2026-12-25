# Installs zylra-cli, the command-line client for the Zylra desktop app.
#
#   irm https://zylra.aether-dz.cv/cli/install.ps1 | iex
#   & ([scriptblock]::Create((irm https://zylra.aether-dz.cv/cli/install.ps1))) -Version 0.7.0
#
# The CLI is installed separately from the desktop app into
# %USERPROFILE%\.zylra\bin (or $env:ZYLRA_INSTALL_DIR) as zylra-cli.exe.
# It talks to the running app over the local bridge, so the desktop app must
# be running (or pass --launch to the CLI).

param(
  [string]$Version = "",
  [string]$Binary = "",
  [switch]$NoModifyPath,
  [Alias("h")]
  [switch]$Help
)

$ErrorActionPreference = "Stop"

if ($Help) {
  @"
Install zylra-cli, the Zylra desktop app's command-line client.

Usage:
  install.ps1 [-Version <version>] [-Binary <path>] [-NoModifyPath] [-Help]

  -Version <version>   Install a specific release (for example 0.7.0 or v0.7.0).
  -Binary <path>       Install a local zylra-cli.exe instead of downloading.
  -NoModifyPath        Do not add the install directory to your user PATH.
  -Help                Show this help and exit.

Environment:
  ZYLRA_INSTALL_DIR    Install directory (default: %USERPROFILE%\.zylra\bin).

The desktop app must be running, or pass --launch to start it:
  zylra-cli --help
  zylra-cli add https://example.com/file.zip
  zylra-cli --launch add https://example.com/file.zip
Docs: https://github.com/Aetherdz/zylra/blob/main/docs/cli.md
"@ | Write-Host
  return
}

$repo = "Aetherdz/zylra"
$installDir = if ($env:ZYLRA_INSTALL_DIR) { $env:ZYLRA_INSTALL_DIR } else { Join-Path $env:USERPROFILE ".zylra\bin" }
$asset = "zylra-cli-windows-x86_64.exe"
$target = Join-Path $installDir "zylra-cli.exe"
$releaseVersion = $Version.Trim() -replace '^[vV]', ''
if ($releaseVersion -and $releaseVersion -notmatch '^[0-9A-Za-z._-]+$') {
  throw "Invalid version: $Version"
}

$url = ""
if ($Binary) {
  if (-not (Test-Path -LiteralPath $Binary -PathType Leaf)) {
    throw "Binary not found: $Binary"
  }
} else {
  if (-not [Environment]::Is64BitOperatingSystem) {
    throw "Unsupported platform: zylra-cli requires 64-bit Windows."
  }
  $url = if ($releaseVersion) {
    "https://github.com/$repo/releases/download/v$releaseVersion/$asset"
  } else {
    "https://github.com/$repo/releases/latest/download/$asset"
  }
}

New-Item -ItemType Directory -Force -Path $installDir | Out-Null
if (-not (Test-Path -LiteralPath $installDir -PathType Container)) {
  throw "Cannot create install directory: $installDir"
}
$tmp = Join-Path $installDir (".zylra-cli." + [Guid]::NewGuid().ToString("N") + ".tmp")

try {
  if ($Binary) {
    Copy-Item -LiteralPath $Binary -Destination $tmp -Force
  } else {
    Write-Host "Downloading $url"
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -Uri $url -OutFile $tmp -UseBasicParsing
  }
  if (-not (Test-Path -LiteralPath $tmp -PathType Leaf) -or (Get-Item -LiteralPath $tmp).Length -eq 0) {
    throw "The downloaded CLI binary is empty."
  }
  Move-Item -LiteralPath $tmp -Destination $target -Force
} finally {
  if (Test-Path -LiteralPath $tmp) {
    Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
  }
}

Write-Host "Installed zylra-cli to $target"
try {
  & $target --version
} catch {
  # The version banner is informative only; the install already succeeded.
}

if ($NoModifyPath) {
  Write-Host "Skipped PATH update (-NoModifyPath)."
  Write-Host "Add this directory to your PATH manually: $installDir"
} else {
  try {
    $current = [Environment]::GetEnvironmentVariable("Path", "User")
    $entries = @()
    if ($current) {
      $entries = @($current -split ';' | Where-Object { $_ -ne "" })
    }
    $needle = $installDir.TrimEnd('\')
    $already = @($entries | Where-Object { $_.Trim().TrimEnd('\') -ieq $needle }).Count -gt 0
    if ($already) {
      Write-Host "PATH already includes $installDir"
    } else {
      $updated = (@($entries) + $installDir) -join ';'
      [Environment]::SetEnvironmentVariable("Path", $updated, "User")
      Write-Host "Added $installDir to your user PATH"
    }
    $env:Path = "$installDir;$env:Path"
  } catch {
    Write-Warning "Could not update PATH automatically: $($_.Exception.Message)"
    Write-Host "Add this directory to your PATH manually: $installDir"
  }
}

@"

zylra-cli is installed separately from the Zylra desktop app.
The desktop app must be running, or pass --launch to let the CLI start it.

Next steps:
  zylra-cli --help
  zylra-cli add https://example.com/file.zip
  zylra-cli --json list
  zylra-cli --launch add https://example.com/file.zip
  zylra-cli status 1

Open a new terminal for PATH changes to take effect.
Docs: https://github.com/Aetherdz/zylra/blob/main/docs/cli.md
"@ | Write-Host
