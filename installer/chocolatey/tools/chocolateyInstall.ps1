# DSL-Lang Chocolatey install script
$ErrorActionPreference = 'Stop'

$packageName = 'dsl-lang'
$version     = '1.0.0'
$url64       = "https://github.com/samantsagar/dsl_language/releases/download/v${version}/dsl-lang-v${version}-x86_64-pc-windows-msvc.zip"
# checksum filled in by release workflow
$checksum64  = 'FILL_IN_SHA256_WINDOWS_ZIP'

$packageArgs = @{
  packageName    = $packageName
  unzipLocation  = "$(Split-Path -parent $MyInvocation.MyCommand.Definition)"
  url64bit       = $url64
  checksum64     = $checksum64
  checksumType64 = 'sha256'
}

Install-ChocolateyZipPackage @packageArgs

# Move binaries from the nested bin/ directory to the tools directory
# so Chocolatey can shim them onto the PATH automatically
$toolsDir = "$(Split-Path -parent $MyInvocation.MyCommand.Definition)"
$extractedBin = Get-ChildItem $toolsDir -Recurse -Filter 'dsl-lang.exe' | Select-Object -First 1
if ($extractedBin) {
  $binDir = $extractedBin.DirectoryName
  Get-ChildItem $binDir -Filter '*.exe' | ForEach-Object {
    $dest = Join-Path $toolsDir $_.Name
    if ($_.FullName -ne $dest) {
      Move-Item $_.FullName $dest -Force
    }
  }
}
