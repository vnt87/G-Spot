$ErrorActionPreference = "Stop"

if (-not $env:LOCALAPPDATA) {
  throw "LOCALAPPDATA is not set; cannot determine the G-Spot deployment directory."
}

$root = Split-Path -Parent $PSScriptRoot
$source = Join-Path $root "src-tauri\target\release\g-spot.exe"
$sidecarSource = Join-Path $root "sidecar\aria2c.exe"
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
  if (-not (Test-Path -LiteralPath $sidecarSource -PathType Leaf)) {
    throw "There is no $sidecarSource. The existing deployed executable was not changed."
  }
  New-Item -ItemType Directory -Force -Path $destinationDirectory | Out-Null
  try {
    Copy-Item -LiteralPath $source -Destination $destination -Force -ErrorAction Stop
    # The aria2 sidecar lives beside the app exe; the runtime resolves it there.
    Copy-Item -LiteralPath $sidecarSource -Destination (Join-Path $destinationDirectory "aria2c.exe") -Force -ErrorAction Stop
  } catch {
    throw "Could not update $destination. Close G-Spot if it is running, then run npm run desktop:build again. $($_.Exception.Message)"
  }
  Write-Host "G-Spot deployed to $destination"

  # Remove copies redirected into the packaged Claude desktop app's folder so
  # only the deployed build can be launched.
  Get-ChildItem -Path (Join-Path $env:LOCALAPPDATA "Packages\Claude_*\LocalCache\Local\G-Spot") -ErrorAction SilentlyContinue |
    ForEach-Object {
      Remove-Item -LiteralPath $_.FullName -Recurse -Force -ErrorAction SilentlyContinue
      Write-Host "Removed stale copy: $($_.FullName)"
    }
} finally {
  Pop-Location
}
