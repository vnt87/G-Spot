param(
  # Deploy an already-built executable without running cargo.
  [switch]$NoBuild,
  # Skip creating or refreshing the desktop shortcut.
  [switch]$NoShortcut
)

$ErrorActionPreference = "Stop"

if (-not $env:LOCALAPPDATA) {
  throw "LOCALAPPDATA is not set; cannot determine the G-Spot (GPUI) deployment directory."
}

$root = Split-Path -Parent $PSScriptRoot
$manifest = Join-Path $root "gpui-app\Cargo.toml"
$source = Join-Path $root "gpui-app\target\release\g-spot-gpui.exe"
$sidecarSource = Join-Path $root "sidecar\aria2c.exe"

# A separate folder and file name, so the Tauri build at %LOCALAPPDATA%\G-Spot is never touched.
$destinationDirectory = Join-Path $env:LOCALAPPDATA "G-Spot-GPUI"
$destination = Join-Path $destinationDirectory "g-spot-gpui.exe"
$shortcutName = "G-Spot (GPUI).lnk"

if (-not $NoBuild) {
  & cargo build --release --manifest-path $manifest
  if ($LASTEXITCODE -ne 0) {
    throw "The GPUI build failed. The existing deployed executable was not changed."
  }
}
if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
  throw "There is no $source. Run without -NoBuild to build it. The existing deployed executable was not changed."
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
  throw "Could not update $destination. Close G-Spot (GPUI) if it is running, then run this script again. $($_.Exception.Message)"
}
Write-Host "G-Spot (GPUI) deployed to $destination"

# Builds made from the packaged Claude desktop app can be redirected into its
# package folder. Remove those copies so only the deployed build can be launched.
Get-ChildItem -Path (Join-Path $env:LOCALAPPDATA "Packages\Claude_*\LocalCache\Local\G-Spot-GPUI") -ErrorAction SilentlyContinue |
  ForEach-Object {
    Remove-Item -LiteralPath $_.FullName -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "Removed stale copy: $($_.FullName)"
  }

if (-not $NoShortcut) {
  # GetFolderPath follows a redirected (for example OneDrive) desktop.
  $desktop = [Environment]::GetFolderPath("Desktop")
  $shortcutPath = Join-Path $desktop $shortcutName
  $shell = New-Object -ComObject WScript.Shell
  $shortcut = $shell.CreateShortcut($shortcutPath)
  $shortcut.TargetPath = $destination
  $shortcut.WorkingDirectory = $destinationDirectory
  $shortcut.IconLocation = "$destination,0"
  $shortcut.Description = "G-Spot, GPUI edition (alternative to the Tauri app)"
  $shortcut.Save()
  Write-Host "Desktop shortcut: $shortcutPath"
}
