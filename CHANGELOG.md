# Changelog

Notable changes to G-Spot are documented here. Each release tag must have a matching version section.

## [Unreleased]

- Further platform smoke testing and polish.

## [0.1.0] - 2026-11-25

- First versioned preview release for Windows x64, Linux x64, and Intel/Apple Silicon macOS.
- Added native launch support for Windows `.exe`/`.lnk`, Linux executables/`.desktop` entries, macOS `.app` bundles, and restricted Steam URIs.
- Added Steam discovery on all three desktop platforms; Windows additionally scans Epic and GOG.
- Added platform-aware program selection, three themes, Vietnamese localization, artwork search, and couch-friendly keyboard/gamepad navigation.
- Added optional theme music/switch sounds and a keep-display-awake setting.
- Added Windows MSI/NSIS, Linux AppImage/DEB, macOS DMG, strict version preflight, and SHA-256 release checksums.
- Packages are unsigned. Linux/macOS native CI builds are not a substitute for hands-on platform smoke tests.
