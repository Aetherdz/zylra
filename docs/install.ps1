# Installs the Zylra desktop app from the latest release.
#
#   irm https://zylra.aether-dz.cv/install.ps1 | iex
#   & ([scriptblock]::Create((irm https://zylra.aether-dz.cv/install.ps1))) -Version 0.7.0
#
# Downloads the NSIS installer (Zylra_<version>_x64-setup.exe) from GitHub
# Releases and runs it silently for the current user.
#
# On an interactive console the installer shows the Zylra wordmark and a
# sixteen-cell transfer bar while the installer downloads. Colour is skipped
# when NO_COLOR is set or output is redirected.

param(
  [string]$Version = "",
  [string]$Installer = "",
  [Alias("h")]
  [switch]$Help
)

$ErrorActionPreference = "Stop"

if ($Help) {
  @"
Install the Zylra desktop app for the current user.

Usage:
  install.ps1 [-Version <version>] [-Installer <path>] [-Help]

  -Version <version>   Install a specific release (for example 0.7.0 or v0.7.0).
  -Installer <path>    Run a local Zylra setup .exe instead of downloading.
  -Help                Show this help and exit.

Environment:
  NO_COLOR             Disable colour in the installer output.

The installer is downloaded from GitHub Releases and runs silently (/S).
The CLI is installed separately: irm https://zylra.aether-dz.cv/cli/install.ps1 | iex
Docs: https://github.com/Aetherdz/zylra/blob/main/docs/install.md
"@ | Write-Host
  return
}

$script:UseColor = -not $env:NO_COLOR
$script:Animate = $false
try {
  if (-not [Console]::IsOutputRedirected) {
    $script:Animate = $true
  }
} catch {
  # Some hosts (for example ISE) do not expose a console handle.
}

function Write-ColorText {
  param(
    [string]$Text,
    [ConsoleColor]$Color = [ConsoleColor]::Gray,
    [switch]$NoNewline
  )
  if ($script:UseColor) {
    Write-Host $Text -ForegroundColor $Color -NoNewline:$NoNewline
  } else {
    Write-Host $Text -NoNewline:$NoNewline
  }
}

$script:Escape = [char]27
$script:RgbColors = @{
  Accent = "$($script:Escape)[38;2;242;139;114m"
  Bar = "$($script:Escape)[38;2;99;198;214m"
}

function Write-RgbText {
  param(
    [string]$Text,
    [ValidateSet("Accent", "Bar")][string]$Color = "Accent",
    [switch]$NoNewline
  )
  if ($script:UseColor) {
    Write-Host ($script:RgbColors[$Color] + $Text + "$($script:Escape)[0m") -NoNewline:$NoNewline
  } else {
    Write-Host $Text -NoNewline:$NoNewline
  }
}

function Write-Banner {
  $art = @(
    "  █████ █   █ █     ████   ███ ",
    "     █  █   █ █     █   █ █   █",
    "    █    █ █  █     ████  █████",
    "   █      █   █     █  █  █   █",
    "  █████   █   █████ █   █ █   █"
  )
  Write-Host ""
  Write-RgbText ($art -join "`n") -Color Accent
  Write-Host ""
  Write-Host "  " -NoNewline
  Write-ColorText "zylra installer" -Color White -NoNewline
  Write-Host "  ·  " -NoNewline
  Write-ColorText "Every site. One downloader." -Color DarkGray
  Write-Host ""
  Write-Host ""
}

function Format-Bytes {
  param([long]$Bytes)
  $invariant = [Globalization.CultureInfo]::InvariantCulture
  if ($Bytes -ge 1048576) {
    return [string]::Format($invariant, "{0:0.0} MB", $Bytes / 1048576.0)
  }
  if ($Bytes -ge 1024) {
    return [string]::Format($invariant, "{0:0.0} KB", $Bytes / 1024.0)
  }
  return "$Bytes B"
}

# Draws one frame of the sixteen-cell transfer bar. With a known
# Content-Length the cells fill left to right; otherwise a four-cell window
# sweeps across while bytes accumulate.
function Show-DownloadBar {
  param(
    [long]$Received,
    [long]$Total,
    [int]$Tick = 0,
    [switch]$Final
  )
  $cells = 16
  $filled = 0
  Write-Host "`r  " -NoNewline
  if ($Total -gt 0) {
    $filled = [int][Math]::Floor(($Received * $cells) / $Total)
    if ($filled -gt $cells) { $filled = $cells }
    if ($Final) { $filled = $cells }
    $pct = [int][Math]::Floor(($filled * 100) / $cells)
    $info = ("{0,3}%  {1} / {2}" -f $pct, (Format-Bytes $Received), (Format-Bytes $Total)).PadRight(34)
    Write-ColorText "[" -Color DarkGray -NoNewline
    if ($filled -gt 0) { Write-RgbText ("■" * $filled) -Color Bar -NoNewline }
    if ($filled -lt $cells) { Write-ColorText ("□" * ($cells - $filled)) -Color DarkGray -NoNewline }
    Write-ColorText "]" -Color DarkGray -NoNewline
    Write-ColorText ("  " + $info) -Color Gray -NoNewline
  } elseif ($Final) {
    $info = (Format-Bytes $Received).PadRight(34)
    Write-ColorText "[" -Color DarkGray -NoNewline
    Write-RgbText ("■" * $cells) -Color Bar -NoNewline
    Write-ColorText "]" -Color DarkGray -NoNewline
    Write-ColorText ("  " + $info) -Color Gray -NoNewline
  } else {
    $start = $Tick % ($cells + 4)
    $info = (Format-Bytes $Received).PadRight(34)
    Write-ColorText "[" -Color DarkGray -NoNewline
    for ($i = 0; $i -lt $cells; $i++) {
      if ($i -ge ($start - 3) -and $i -le $start) {
        Write-RgbText "■" -Color Bar -NoNewline
      } else {
        Write-ColorText "□" -Color DarkGray -NoNewline
      }
    }
    Write-ColorText "]" -Color DarkGray -NoNewline
    Write-ColorText ("  " + $info) -Color Gray -NoNewline
  }
}

function Save-WithProgress {
  param(
    [string]$Url,
    [string]$Destination
  )
  $request = [System.Net.HttpWebRequest]::Create($Url)
  $request.AllowAutoRedirect = $true
  $request.UserAgent = "zylra-installer"
  $request.Timeout = 30000
  $response = $null
  $stream = $null
  $file = $null
  [long]$read = 0
  try {
    if ($script:Animate) {
      Show-DownloadBar -Received 0 -Total 0
    }
    $response = $request.GetResponse()
    $total = $response.ContentLength
    $stream = $response.GetResponseStream()
    $file = [System.IO.File]::Create($Destination)
    $buffer = New-Object byte[] 65536
    $tick = 0
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $lastDraw = -1000
    while (($n = $stream.Read($buffer, 0, $buffer.Length)) -gt 0) {
      $file.Write($buffer, 0, $n)
      $read += $n
      if ($script:Animate -and (($sw.ElapsedMilliseconds - $lastDraw) -ge 60)) {
        Show-DownloadBar -Received $read -Total $total -Tick $tick
        $tick++
        $lastDraw = $sw.ElapsedMilliseconds
      }
    }
    $file.Flush()
    if ($script:Animate) {
      Show-DownloadBar -Received $read -Total $total -Final
      Write-Host ""
    } elseif ($read -gt 0) {
      Write-Host ("  Downloaded " + (Format-Bytes $read))
    }
    if ($read -le 0) {
      throw "The downloaded installer is empty."
    }
  } finally {
    if ($file) { $file.Dispose() }
    if ($stream) { $stream.Dispose() }
    if ($response) { $response.Close() }
  }
}

function Resolve-LatestVersion {
  $request = [System.Net.HttpWebRequest]::Create("https://github.com/$repo/releases/latest")
  $request.AllowAutoRedirect = $true
  $request.UserAgent = "zylra-installer"
  $request.Timeout = 30000
  $response = $null
  try {
    $response = $request.GetResponse()
    $final = $response.ResponseUri.AbsoluteUri
  } finally {
    if ($response) { $response.Close() }
  }
  if ($final -match '/tag/v([^/]+)/?$') {
    return $Matches[1]
  }
  throw "Could not resolve the latest Zylra release from $final. Pass -Version <version>."
}

$repo = "Aetherdz/zylra"

if (-not [Environment]::Is64BitOperatingSystem) {
  throw "Unsupported platform: Zylra requires 64-bit Windows."
}

$releaseVersion = $Version.Trim() -replace '^[vV]', ''
if ($releaseVersion -and $releaseVersion -notmatch '^[0-9A-Za-z._-]+$') {
  throw "Invalid version: $Version"
}

Write-Banner

$asset = ""
$url = ""
if ($Installer) {
  if (-not (Test-Path -LiteralPath $Installer -PathType Leaf)) {
    throw "Installer not found: $Installer"
  }
} else {
  [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
  if (-not $releaseVersion) {
    $releaseVersion = Resolve-LatestVersion
  }
  $asset = "Zylra_" + $releaseVersion + "_x64-setup.exe"
  $url = "https://github.com/$repo/releases/download/v$releaseVersion/$asset"
}

$work = Join-Path ([IO.Path]::GetTempPath()) ("zylra-install-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $work | Out-Null
$setup = Join-Path $work "Zylra-setup.exe"

try {
  if ($Installer) {
    Write-Host ("  Installing from " + $Installer)
    Write-Host ""
    Copy-Item -LiteralPath $Installer -Destination $setup -Force
  } else {
    Write-Host ("  Downloading " + $asset) -NoNewline
    Write-ColorText ("  v" + $releaseVersion) -Color DarkGray
    Write-Host ""
    try {
      Save-WithProgress -Url $url -Destination $setup
    } catch {
      $we = $_.Exception
      if ($we -isnot [System.Net.WebException] -and $we.InnerException -is [System.Net.WebException]) {
        $we = $we.InnerException
      }
      if ($we -is [System.Net.WebException]) {
        $code = 0
        if ($we.Response) {
          try { $code = [int]$we.Response.StatusCode } catch { }
        }
        if ($code -eq 404) {
          throw "Download failed: no $asset asset in this release (HTTP 404).`n  URL: $url`n  The release may not publish a Windows installer yet, or the version tag does not exist.`n  Releases: https://github.com/$repo/releases`n  Try -Version <version>, or run a local package with -Installer <path>."
        }
        if ($code -eq 403) {
          throw "Download failed: GitHub returned HTTP 403 for $url (rate limit or blocked request).`n  Wait a moment and retry, or run a local package with -Installer <path>."
        }
        if ($code -ne 0) {
          throw "Download failed with HTTP $code for $url.`n  Try -Version <version>, or run a local package with -Installer <path>."
        }
      }
      throw "Download failed: $($_.Exception.Message)`n  URL: $url`n  Try -Version <version>, or run a local package with -Installer <path>."
    }
  }

  Write-Host ""
  Write-Host "  Running the Windows installer..."
  $process = Start-Process -FilePath $setup -ArgumentList "/S" -Wait -PassThru
  if ($process.ExitCode -ne 0) {
    throw "The Zylra installer exited with code $($process.ExitCode)."
  }

  Write-Host ""
  Write-Host "Zylra is installed. Open it from the Start menu."
  Write-Host "Docs: https://github.com/Aetherdz/zylra/blob/main/docs/install.md"
} finally {
  if (Test-Path -LiteralPath $work) {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
  }
}
