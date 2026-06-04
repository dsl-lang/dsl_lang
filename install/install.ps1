# DSL-Lang installer for Windows (PowerShell)
#
# Usage:
#   irm https://raw.githubusercontent.com/dsl-lang/dsl-lang/main/install/install.ps1 | iex
#
# Options (set as environment variables before running):
#   $env:DSL_LANG_VERSION = "1.2.0"              Install a specific version (default: latest)
#   $env:DSL_LANG_FULL    = "1"                  Install the full build (includes --compile via LLVM)
#   $env:DSL_LANG_INSTALL_DIR = "C:\dsl-lang"    Custom install directory

$ErrorActionPreference = 'Stop'

$REPO         = "https://github.com/dsl-lang/dsl-lang"
$Version      = if ($env:DSL_LANG_VERSION) { $env:DSL_LANG_VERSION } else { "latest" }
$InstallDir   = if ($env:DSL_LANG_INSTALL_DIR) { $env:DSL_LANG_INSTALL_DIR } else { "$env:LOCALAPPDATA\dsl-lang" }
$BinDir       = "$InstallDir\bin"
$Full         = $env:DSL_LANG_FULL -eq "1"
$Target       = "x86_64-pc-windows-msvc"

function Write-Info    { Write-Host "info: $args" -ForegroundColor Cyan }
function Write-Success { Write-Host "ok: $args"   -ForegroundColor Green }
function Write-Warn    { Write-Host "warning: $args" -ForegroundColor Yellow }
function Write-Err     { Write-Host "error: $args" -ForegroundColor Red; exit 1 }

Write-Host ""
Write-Host "DSL-Lang Installer" -ForegroundColor Cyan -NoNewline
Write-Host " — A language for Data Science & Machine Learning"
Write-Host ""

# ── Resolve version ───────────────────────────────────────────────────────────
if ($Version -eq "latest") {
  Write-Info "Fetching latest version..."
  try {
    $response = Invoke-RestMethod "https://api.github.com/repos/dsl-lang/dsl-lang/releases/latest"
    $Version  = $response.tag_name.TrimStart('v')
    Write-Info "Latest version: v$Version"
  } catch {
    Write-Err "Could not fetch latest version. Set `$env:DSL_LANG_VERSION=x.y.z and retry."
  }
}

# ── Choose variant ────────────────────────────────────────────────────────────
$Suffix  = if ($Full) { "-full" } else { "" }
$Archive = "dsl-lang${Suffix}-v${Version}-${Target}.zip"
$Url     = "${REPO}/releases/download/v${Version}/${Archive}"
$ChecksumUrl = "${REPO}/releases/download/v${Version}/checksums.txt"

if ($Full) {
  Write-Info "Installing full build (REPL + interpreter + --compile)"
} else {
  Write-Info "Installing base build (REPL + interpreter; no --compile)"
  Write-Info "For native compilation, re-run with: `$env:DSL_LANG_FULL=1"
}

# ── Download ──────────────────────────────────────────────────────────────────
$TmpDir  = [System.IO.Path]::GetTempPath() + [System.Guid]::NewGuid().ToString()
New-Item -ItemType Directory -Path $TmpDir | Out-Null

try {
  Write-Info "Downloading $Archive..."
  Invoke-WebRequest -Uri $Url -OutFile "$TmpDir\$Archive" -UseBasicParsing

  # Checksum verification
  try {
    Invoke-WebRequest -Uri $ChecksumUrl -OutFile "$TmpDir\checksums.txt" -UseBasicParsing
    $Expected = (Select-String -Path "$TmpDir\checksums.txt" -Pattern $Archive).Line?.Split(' ')[0]
    if ($Expected) {
      $Actual = (Get-FileHash "$TmpDir\$Archive" -Algorithm SHA256).Hash.ToLower()
      if ($Actual -eq $Expected.ToLower()) {
        Write-Success "Checksum verified"
      } else {
        Write-Warn "Checksum mismatch — proceeding anyway (verify manually)"
      }
    }
  } catch {
    Write-Warn "Could not verify checksum (non-fatal)"
  }

  # ── Extract ─────────────────────────────────────────────────────────────────
  Write-Info "Extracting to $BinDir..."
  Expand-Archive -Path "$TmpDir\$Archive" -DestinationPath $TmpDir -Force

  $ExtractedBin = Get-ChildItem $TmpDir -Recurse -Filter "dsl-lang.exe" | Select-Object -First 1
  if (-not $ExtractedBin) { Write-Err "Could not find dsl-lang.exe in the downloaded archive." }

  New-Item -ItemType Directory -Path $BinDir -Force | Out-Null
  Get-ChildItem $ExtractedBin.DirectoryName -Filter "*.exe" | Copy-Item -Destination $BinDir

  # Create 'dsl.exe' as a short alias for 'dsl-lang.exe'
  $dslLangExe = "$BinDir\dsl-lang.exe"
  $dslExe     = "$BinDir\dsl.exe"
  if ((Test-Path $dslLangExe) -and -not (Test-Path $dslExe)) {
    Copy-Item $dslLangExe $dslExe
  }

  Write-Success "Binaries installed to $BinDir"

  # ── Add to PATH ──────────────────────────────────────────────────────────────
  $CurrentPath = [System.Environment]::GetEnvironmentVariable("PATH", "User")
  if ($CurrentPath -notlike "*dsl-lang*") {
    [System.Environment]::SetEnvironmentVariable("PATH", "$BinDir;$CurrentPath", "User")
    Write-Success "Added $BinDir to your user PATH"
  } else {
    Write-Info "$BinDir is already in PATH"
  }

} finally {
  Remove-Item -Recurse -Force $TmpDir -ErrorAction SilentlyContinue
}

# ── Done ──────────────────────────────────────────────────────────────────────
Write-Host ""
Write-Success "DSL-Lang v$Version installed!"
Write-Host ""
Write-Host "  Open a new terminal window, then run:" -ForegroundColor White
Write-Host ""
Write-Host "    dsl --version" -ForegroundColor Yellow
Write-Host "    dsl              # start the REPL" -ForegroundColor Yellow
Write-Host "    dsl script.dsl   # run a script" -ForegroundColor Yellow
Write-Host "    dsl-lang         # also works (full name)" -ForegroundColor Yellow
Write-Host ""
if (-not $Full) {
  Write-Host "  To enable native compilation (--compile):" -ForegroundColor White
  Write-Host "    `$env:DSL_LANG_FULL=1; irm $REPO/main/install/install.ps1 | iex" -ForegroundColor Yellow
  Write-Host ""
}
Write-Host "  Documentation: $REPO" -ForegroundColor Cyan
