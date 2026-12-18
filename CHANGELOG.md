# Changelog

Notable changes to G-Spot are documented here. Each release tag must have a matching version section.

## [Unreleased]

- Added Discovery mode (both editions, Windows): a second, browse-only shelf of games that should run on this PC, matched from your detected CPU, GPU, memory and Windows version against a bundled catalog, with Steam cover art. Switch with Ctrl+Shift+D or the gamepad's Select button, or the Local / Discovery tabs. Matching is tier-based and approximate; unrecognized hardware is never given a pass ([ADR 0004](docs/adr/0004-discovery-tier-matching.md)). The first visit shows a setup screen with your detected specs and optional genre chips; the list covers about 350 GOG games, leaves out games you already have installed, and uses GOG or Steam cover art. Press G (gamepad Y) to change the genres later. **Changed:** the gamepad shortcut for Save sync moved from Select to R3 (right stick press); the S key is unchanged.

- Added an opt-in controller cursor for Windows (both editions): while G-Spot is minimized or hidden to the tray and no tracked game is running, the right stick moves the mouse, A left-clicks, B right-clicks, the left stick scrolls, and holding Select opens the Alt+Tab switcher (release to switch). A brief "G-Spot Cursor is Active" toast appears when it starts. Turn it on under Settings > General. The controller's Home button now also brings G-Spot back from a plain minimize, not only from the tray, unless a tracked game is running ([ADR 0003](docs/adr/0003-pad-mouse-while-minimized.md)).
- Game cards in both editions can be clicked to select them, with a subtle hover cue. Clicking never launches a game; use Enter or the gamepad's confirm button. The Add card remains clickable.
- The mouse pointer hides itself while the keyboard or a gamepad is driving the app (both editions) and comes back on the next mouse move, click, or scroll. A connected pad is not enough; only real input hides it, and the pointer keeps working while hidden.
- Added opt-in Save sync (both the Tauri and GPUI editions, Windows; both read and write the same `savesync.json`): keeps savegames for GOG and custom games in step between PCs through a shared folder such as a NAS share or a cloud-drive folder. Save locations come from the community Ludusavi manifest, with a manual folder picker for other games. Pushes after a game exits and pulls before it starts, keeps the last five backups per game, asks before overwriting when both PCs changed, and never blocks a launch. Open it with S or the Select button, and configure it under Settings > Save sync.
- Added Git sync to Settings > Save sync (both editions): when the sync folder is a clone of a private git repository, Pull, Push and Abort rebase buttons run your own `git` there, so savegames gain version history and travel through GitHub without a terminal. Git must already be installed and signed in; G-Spot never handles a token, never force-pushes, skips its temporary `.part` files, and refuses while a game is running. Saves are stored unencrypted on the git host and history only grows ([ADR 0002](docs/adr/0002-git-assisted-save-sync.md)).
- Added an in-app file and folder browser to both editions, so the sync folder, the manual save location and Add game / re-link can all be done with a gamepad (the system file dialog can't be driven with one). Keyboard, gamepad and pointer all work; a "System dialog" button remains for pointer users. In Settings > Save sync, the options that only matter while sync is on (size limit, save locations, enable for detected games, Git sync) are now dimmed and skipped by up/down while it is off.
- Fixed keyboard and gamepad navigation in the Settings > Save sync tab, where moving between rows jumped focus to Done.
- Exit now offers Cancel, Minimize to tray, or Quit (both editions). Minimize to tray hides the window behind a notification-area icon; the icon's menu offers Show and Quit. On Windows, pressing the controller's Home button while G-spot is in the tray brings it straight back.
- Added Settings > General > Home button (Windows): shown only while Steam or Xbox Game Bar owns the Home button. Taking it over turns off Game Bar's controller shortcut and remembers the original setting, so turning it off restores it. Steam's own Guide overlay is set inside Steam and is not changed by G-spot.
- Further platform smoke testing and polish.

## [0.1.0] - 2026-11-27

The first public preview of G-Spot, a couch-first game launcher for Windows, Linux, and macOS. This release covers the full planned 0.1 scope: a ten-foot shelf, native linking and launching, launch-and-restore behavior, cover art, launcher discovery, and packaged builds for every supported platform. Packages are unsigned, and hands-on Linux/macOS runtime testing is still outstanding.

### Shelf and library

- Added a fullscreen 1920×1080 game shelf with large type, a header clock, and a horizontal carousel designed for a TV or couch PC.
- Added native linking for Windows `.exe` and `.lnk` programs, Linux executables and `.desktop` entries, macOS `.app` bundles, and restricted `steam://` targets.
- Added automatic title and accent-color generation when a program is linked, plus an Add card for creating entries.
- Added local persistence for games, cover art, the last selected game, theme, language, cover-label visibility, and display-awake preference.
- Added re-linking for games whose program moved, and clear missing-program states on the shelf.
- Added a cover-label toggle that hides card titles and developer names only when cover art is present; the hero title and assistive-technology labels remain available.
- Added an in-memory browser preview for layout work, with linking and launching intentionally disabled outside the desktop app.
- Added a local-first data model with no accounts, cloud sync, or telemetry. Existing version 1 libraries load unchanged and are upgraded on the next save.

### Launching and restore

- Added native launching with platform-specific process tracking where the OS allows it.
- The launcher minimizes while a tracked game runs, waits for it to exit, then restores, refocuses, and re-enters fullscreen only when it was fullscreen before launch.
- Steam links use the restricted `steam://` scheme and are fire-and-forget, so the launcher stays minimized until the user returns to it.
- Added a strict launch allowlist per platform: Windows `.exe`/`.lnk`, Linux executable/`.desktop`, macOS `.app`, and validated Steam URLs only. Arbitrary shell commands and URL schemes are rejected.
- Added actionable launch errors instead of leaving the launcher silently minimized when a target is missing or unsupported.
- Added F11 fullscreen toggling and preserved the saved fullscreen preference across launches.

### Controls and accessibility

- Added complete keyboard and standard-mapping gamepad parity for every action, with pointer input remaining optional.
- Added hold-to-repeat shelf navigation: a 380 ms initial delay followed by 160 ms repeats.
- Added controller-aware on-screen hints, a connected-controller indicator, and a controller details panel with names, mappings, and battery level when the device and webview expose it.
- Added accessible listbox, dialog, radiogroup, live-status, and focus behavior, with strong focus rings and reduced-motion handling.
- Added controller-driven settings navigation, cover-art selection, uninstall confirmation, and exit confirmation.

### Themes, audio, and language

- Added three themes: **Night** (default dark), **Physical** (wood, metal, and CRT), and **Famicom** (molded plastic, red controls, and cartridge-era details).
- Added per-theme background music and game-switch sounds, with independent BGM/SFX toggles and a per-theme multi-select playlist.
- Added English and Vietnamese interface localization, including accessible labels, with the preference stored on the device.
- Added immediate theme and language application, with persistence through the backend.

### Cover art

- Added SteamGridDB cover search using a user-supplied API key, plus Steam library portraits for `steam://rungameid/<id>` entries.
- Added automatic background cover search for newly added or detected games when a key is configured, without overwriting existing or manually chosen art.
- Added image validation, host allowlisting, a 12 MiB download limit, and 600×900 JPEG normalization before storing art locally.
- Added a portrait-card layout, a softly blurred and dimmed backdrop from the selected cover, and a monogram fallback for games without art.
- The SteamGridDB key is stored locally, is never returned to the interface after saving, and can be replaced or removed from Settings.

### Discovery and uninstall

- Added Steam library discovery on Windows, Linux, and macOS, including additional Steam library folders and duplicate-safe source IDs.
- Added Epic Games manifest scanning and GOG registry scanning on Windows.
- Added verified uninstall flows: Steam on Windows and Linux, Epic and GOG on Windows, and registered Windows uninstallers as a fallback.
- GOG uninstall plans run with silent defaults so no keyboard prompts are required, and installed GOG DLC records are removed with their parent game.
- Uninstall confirmation defaults to Cancel, waits for the uninstaller where possible, verifies the game is gone, and only then removes the shelf entry.
- Added clear messaging for platforms and manual links that must be uninstalled through their original source.

### Platform support

- **Windows x64** (Windows 10/11): `.exe`, `.lnk`, Steam URIs; MSI and NSIS packages; Steam, Epic, and GOG discovery; Steam, Epic, GOG, and Windows uninstall flows; optional keep-display-awake.
- **Linux x64** (Ubuntu 22.04 / Debian 12 or equivalent with WebKitGTK 4.1): executable files, `.desktop` entries through native desktop activation, and Steam URIs; AppImage and DEB packages; Steam discovery and Steam uninstall.
- **macOS Intel and Apple Silicon** (macOS 12+): `.app` bundles and Steam URIs; one DMG per architecture; Steam discovery. macOS uninstall is not supported yet.
- Added platform-aware file pickers, validation messages, and documentation so the same shelf UI works natively on each OS.

### Release engineering

- Added native CI builds on Windows x64, Ubuntu 22.04 x64, macOS Intel, and macOS Apple Silicon.
- Added a tagged-release workflow that validates `vMAJOR.MINOR.PATCH` against `package.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json`, and requires a matching `CHANGELOG.md` section.
- Added Rust formatting, clippy, and test checks plus the frontend build on every platform leg.
- Added a publish gate that waits for every platform package to build before creating the GitHub Release, preventing partial releases.
- Added SHA-256 checksums for all release files.

### Known limitations

- Packages are unsigned. Windows SmartScreen and macOS Gatekeeper may show first-run warnings, and Linux/macOS native CI builds are not a substitute for physical-device smoke testing.
- No auto-updater, signing/notarization pipeline, or package-repository hosting yet.
- Library paths and launch targets are local to each device and OS; cross-device sync and path translation are out of scope.
- macOS app-bundle uninstall is not managed by G-Spot.
- Linux ARM and other architectures are not part of this release.
