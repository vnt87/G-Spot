$ErrorActionPreference = "Stop"

if (-not $env:LOCALAPPDATA) {
  throw "LOCALAPPDATA is not set; cannot determine the G-Spot deployment directory."
}

$root = Split-Path -Parent $PSScriptRoot
$source = Join-Path $root "src-tauri\target\release\g-spot.exe"
$destinationDirectory = Join-Path $env:LOCALAPPDATA "G-Spot"
$destination = Join-Path $destinationDirectory "g-spot.exe"

Push-Location $root
try {
  & npm run tauri -- build --no-bundle
  if ($LASTEXITCODE -ne 0) {
    throw "The desktop build failed. The existing deployed executable was not changed."
  }
  if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
    throw "The build did not produce $source. The existing deployed executable was not changed."
  }
  New-Item -ItemType Directory -Force -Path $destinationDirectory | Out-Null
  try {
    Copy-Item -LiteralPath $source -Destination $destination -Force -ErrorAction Stop
  } catch {
    throw "Could not update $destination. Close G-Spot if it is running, then run npm run desktop:build again. $($_.Exception.Message)"
  }
  Write-Host "G-Spot deployed to $destination"
} finally {
  Pop-Location
}
