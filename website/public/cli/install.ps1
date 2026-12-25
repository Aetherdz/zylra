# Installs zylra-cli, the command-line client for the Zylra desktop app.
#
#   irm https://zylra.aether-dz.cv/cli/install.ps1 | iex
#   & ([scriptblock]::Create((irm https://zylra.aether-dz.cv/cli/install.ps1))) -Version 0.7.0
#
# The CLI is installed separately from the desktop app into
# %USERPROFILE%\.zylra\bin (or $env:ZYLRA_INSTALL_DIR) as zylra-cli.exe.
# It talks to the running app over the local bridge, so the desktop app must
# be running (or pass --launch to the CLI).
#
# On an interactive console the installer shows the Zylra wordmark and a
# sixteen-cell transfer bar (one cell per download connection) while the
# binary downloads. Colour is skipped when NO_COLOR is set or output is
# redirected.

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
  NO_COLOR             Disable colour in the installer output.

The desktop app must be running, or pass --launch to start it:
  zylra-cli --help
  zylra-cli add https://example.com/file.zip
  zylra-cli --launch add https://example.com/file.zip
Docs: https://github.com/Aetherdz/zylra/blob/main/docs/cli.md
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
  Write-ColorText "zylra-cli installer" -Color White -NoNewline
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
  $request.UserAgent = "zylra-cli-installer"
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
      throw "The downloaded CLI binary is empty."
    }
  } finally {
    if ($file) { $file.Dispose() }
    if ($stream) { $stream.Dispose() }
    if ($response) { $response.Close() }
  }
}

$repo = "Aetherdz/zylra"
$installDir = if ($env:ZYLRA_INSTALL_DIR) { $env:ZYLRA_INSTALL_DIR } else { Join-Path $env:USERPROFILE ".zylra\bin" }
$asset = "zylra-cli-windows-x86_64.exe"
$target = Join-Path $installDir "zylra-cli.exe"
$releaseVersion = $Version.Trim() -replace '^[vV]', ''
if ($releaseVersion -and $releaseVersion -notmatch '^[0-9A-Za-z._-]+$') {
  throw "Invalid version: $Version"
}

Write-Banner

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

$releaseLabel = if ($releaseVersion) { "v$releaseVersion" } else { "latest" }

New-Item -ItemType Directory -Force -Path $installDir | Out-Null
if (-not (Test-Path -LiteralPath $installDir -PathType Container)) {
  throw "Cannot create install directory: $installDir"
}
$tmp = Join-Path $installDir (".zylra-cli." + [Guid]::NewGuid().ToString("N") + ".tmp")

try {
  if ($Binary) {
    Write-Host ("  Installing from " + $Binary)
    Write-Host ""
    Copy-Item -LiteralPath $Binary -Destination $tmp -Force
  } else {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    Write-Host ("  Downloading " + $asset) -NoNewline
    Write-ColorText ("  " + $releaseLabel) -Color DarkGray
    Write-Host ""
    try {
      Save-WithProgress -Url $url -Destination $tmp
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
          throw "Download failed: no $asset asset in this release (HTTP 404).`n  URL: $url`n  The release may not publish CLI binaries yet, or the version tag does not exist.`n  Releases: https://github.com/$repo/releases`n  Try -Version <version>, or install a local build with -Binary <path>."
        } elseif ($code -eq 403) {
          throw "Download failed: GitHub returned HTTP 403 for $url (rate limit or blocked request).`n  Wait a moment and retry, or install a local build with -Binary <path>."
        }
        throw "Download failed: $url ($($we.Message))`n  Check your network connection, or install a local build with -Binary <path>."
      }
      throw
    }
  }
  if (-not (Test-Path -LiteralPath $tmp -PathType Leaf) -or (Get-Item -LiteralPath $tmp -Force).Length -eq 0) {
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
