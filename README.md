# G-Spot

> **A couch-first game launcher for Windows, Linux, and macOS.**

**Website:** <https://vnt87.github.io/G-Spot/>

G-Spot turns a PC into a living-room console: browse a fullscreen game shelf, launch with a controller, and return to the shelf when you’re done.

<p align="center">
  <img src="docs/images/g-spot-shelf.webp" alt="G-Spot game shelf with the selected game's cover art as the backdrop and controller button hints along the bottom" width="100%">
</p>

<p align="center"><em>The game shelf in the desktop app, with controller hints along the bottom.</em></p>

Built with **Tauri 2**, **React 19**, and **TypeScript**.

An alternative native frontend built on GPUI lives in [`gpui-app/`](gpui-app/README.md). It is optional, ships as a separate executable with its own desktop shortcut (`npm run gpui:build`), and shares this app's library.

> **First release:** `v0.1.0` is an unsigned preview. The release workflow publishes only after native package builds pass for Windows, Linux, and both Mac architectures; hands-on Linux/macOS smoke testing is still outstanding. See the platform notes below before installing.

---

## Contents

- [Features](#features)
- [Downloads](#downloads)
- [Requirements](#requirements)
- [Quick start](#quick-start)
- [Using G-Spot](#using-g-spot)
- [Controls](#controls)
- [Themes](#themes)
- [Data and storage](#data-and-storage)
- [How it works](#how-it-works)
- [Project structure](#project-structure)
- [Development](#development)
- [Builds and releases](#builds-and-releases)
- [Configuration](#configuration)
- [Security and privacy](#security-and-privacy)
- [Troubleshooting](#troubleshooting)
- [Known limitations and roadmap](#known-limitations-and-roadmap)
- [Contributing](#contributing)
- [Acknowledgements](#acknowledgements)
- [License](#license)

---

## Downloads

Get the first release from [GitHub Releases](https://github.com/vnt87/G-Spot/releases/tag/v0.1.0). The release includes Windows MSI and NSIS installers, Linux AppImage and DEB packages, macOS DMGs for Intel and Apple Silicon, and `SHA256SUMS`.

Packages are unsigned. Windows is the locally built baseline; Linux and macOS packages are produced on native CI runners. Linux/macOS runtime behavior has not yet completed physical-device smoke testing.

---

## Features

- **Ten-foot interface** — large type, a horizontal game shelf, a header clock, and a fullscreen 1920×1080 layout designed for a TV or couch PC.
- **Link what you own** — link a supported program, desktop entry, or app bundle. Titles and accent colors are generated automatically; no account or store integration is required.
- **Launch and restore** — the launcher minimizes while the game runs, waits for it to exit, then restores and refocuses itself. It remembers whether it was fullscreen.
- **Keyboard and gamepad first** — every action works without a mouse. Standard-mapping controllers are supported, including hold-to-repeat navigation.
- **Rearrange the shelf** — move games between insertion gaps with the keyboard or controller; the Add card stays last.
- **Three themes** — **Night**, **Physical** (wood, metal, and CRT), and **Famicom**, a warm molded-plastic, red-button, cartridge-inspired skeuomorphic look. Switch themes from **Settings → Appearance**.
- **Theme audio** — each theme has its own background track and game-switch sound. Toggle BGM and SFX independently, and select one or more BGM tracks in Settings.
- **Controller cursor while minimized** — on Windows, optionally use the controller as a mouse when G-Spot is minimized after a store handoff: right stick moves the cursor, A and B click, the left stick scrolls, and holding Select opens the Alt+Tab switcher. Off by default; see [ADR 0003](docs/adr/0003-pad-mouse-while-minimized.md).
- **Save sync (opt-in)** — keep GOG and custom games' savegames in step between PCs through a folder you choose, such as a NAS share or cloud-drive folder. Save locations come from the community Ludusavi manifest, it keeps the last five backups per game, asks before overwriting, and never blocks a launch. If the folder is a clone of a private git repository, Pull, Push and Abort rebase buttons run your own `git` there ([ADR 0001](docs/adr/0001-opt-in-folder-save-sync.md), [ADR 0002](docs/adr/0002-git-assisted-save-sync.md)). Both editions, Windows.
- **In-app file browser** — pick programs and folders with a gamepad instead of the system dialog, which a controller can't drive. Keyboard, gamepad and pointer all work.
- **Minimize to tray and Home button** — Exit offers Cancel, Minimize to tray, or Quit. On Windows, the controller's Home button brings G-Spot back from the tray or from a plain minimize, and Settings can take the Home button over from Xbox Game Bar.
- **Pointer that gets out of the way** — the mouse pointer hides while the keyboard or a gamepad is driving and returns on the next real mouse move, click or scroll. Clicking a game card selects it without launching it.
- **In-app updates (opt-in)** — the Tauri edition can check GitHub Releases for a newer version and install it, only when you ask or turn on the launch-time check, and never while a game is running.
- **Keep the display awake** — optionally prevent display idle while G-Spot is visible without preventing system sleep.
- **Motion preferences** — respect the system reduced-motion setting by default, with an optional override for card transitions and shelf rearrangement.
- **English and Vietnamese** — switch the interface language in Settings; the preference is saved on this device.
- **Cover art** — search SteamGridDB with your own API key, or use Steam's library art for `steam://` entries. Images are validated, cropped to a 600×900 portrait, and stored locally. Portrait shelf cards show the cover, and the selected art softly fills the background.
- **Launcher autoscan** — detects installed Steam games on Windows, Linux, and macOS; Windows also scans Epic Games and GOG.
- **Uninstall from the couch** — verified uninstall flows vary by platform: Windows supports Steam, Epic, GOG, and registered Windows uninstallers; Linux supports Steam. macOS uninstall is not currently supported.
- **Persistent shelf** — games, cover art, the last selected title, and the theme are stored locally and restored on startup.
- **Safe launching** — each platform accepts only its supported native target types and carefully restricted `steam://` targets. See [Security and privacy](#security-and-privacy).
- **Browser preview** — the React UI can run in a normal browser for quick layout work, with an in-memory sample library.
- **Local-first** — no accounts or telemetry. With a SteamGridDB key, newly added or detected games trigger an automatic cover search; you can also search manually.

---

## Requirements

### Platform targets

| Platform | Minimum OS | Native links | Packages | Notes |
| --- | --- | --- | --- | --- |
| Windows x64 | Windows 10/11 | `.exe`, `.lnk`, Steam URIs | MSI, NSIS | WebView2 is included with current Windows releases. |
| Linux x64 | Ubuntu 22.04 / Debian 12 or equivalent with WebKitGTK 4.1 | Executable files, `.desktop`, Steam URIs | AppImage, DEB | DEB installs `libwebkit2gtk-4.1-0` and GTK 3 dependencies. |
| macOS Intel + Apple Silicon | macOS 12+ | `.app` bundles, Steam URIs | DMG per architecture | App Store or other app-bundle uninstall is not managed by G-Spot. |

A published tag confirms the native package-build jobs passed, not hands-on runtime testing. Windows MSI/NSIS have been built locally; Linux/macOS runtime smoke testing remains outstanding, so treat this as a preview.

### To build from source

| Requirement | Notes |
| --- | --- |
| Node.js `^20.19` or `>=22.12` | Required by Vite 8. Node LTS is recommended. |
| npm | Ships with Node. |
| Rust (stable) | Install through [rustup](https://rustup.rs/). |
| Windows build tools | MSVC toolchain and Visual Studio Build Tools **Desktop development with C++** workload. |
| Linux build tools | WebKitGTK 4.1, GTK 3, `build-essential`, OpenSSL, librsvg, and Tauri's other [Linux prerequisites](https://v2.tauri.app/start/prerequisites/#linux). Build on Ubuntu 22.04 or Debian 12 to keep the glibc floor. |
| macOS build tools | Xcode Command Line Tools. Build each architecture on its native runner. |
| Git | Only needed to clone the repository. |

---

## Quick start

From the repository root:

```powershell
npm install
npm run tauri dev
```

`npm run tauri dev` builds the Rust backend, starts Vite, and opens the real desktop app. The first Rust build can take several minutes.

### Browser preview only

```powershell
npm run dev
```

Open <http://localhost:1420>. This runs the React UI without Tauri:

- The sample shelf is held in memory and resets on refresh.
- Linking and launching are disabled; selecting a game shows a preview notice.
- The Add card can create a blank in-memory entry.

Use the desktop app to exercise dialogs, persistence, and process control.

### Production build

```powershell
npm run build        # typecheck + build the frontend into dist/
npm run tauri build  # compile the desktop app and create installers
npm run desktop:build # build the executable and update %LOCALAPPDATA%\G-Spot\g-spot.exe
```

Installers and bundles are written under `src-tauri/target/release/bundle/`: MSI and NSIS on Windows, AppImage and DEB on Linux, and DMG on macOS.

For a stable desktop shortcut, point it at `%LOCALAPPDATA%\G-Spot\g-spot.exe` and use `npm run desktop:build` whenever you want to update it. Close G-Spot before building so Windows can replace the executable. This command keeps the existing deployed executable if the build fails; `npm run tauri build` alone does not update the shortcut target.

---

## Using G-Spot

G-Spot opens fullscreen on the game shelf. The layout is roughly:

```text
┌──────────────────────────────────────────────────────────────┐
│ ● G-Spot                                      Settings  9:41 │
│                                                              │
│ SAMPLE                                                       │
│ Ridge                                                        │
│ Headlights on a road that does not exist yet.                │
│ On this device                                               │
│                                                              │
│    [ Ridge ]   [ Low Tide ]   [ Paper Orbit ]        [ + ]   │
│                                                              │
│  ← → Move        A / Enter Play        ↑ Settings    F11     │
└──────────────────────────────────────────────────────────────┘
```

### Select and play

- Move left and right through the shelf. Selection wraps around, including the Add card at the end.
- Press **Enter** (or gamepad **A**) on a linked game to launch it.
- Clicking a card selects it; clicking the focused card launches it. Clicking the hero area also activates the current selection.

### Add a game

1. Move to the **Add** card (`+`) and activate it.
2. Pick a supported app or program in the native file dialog (`.exe`/`.lnk` on Windows, executable/`.desktop` on Linux, `.app` on macOS).
3. G-Spot derives a title from the selected path, assigns the next accent color, saves the game, and focuses it.

G-Spot scans local Steam libraries on all supported desktop platforms. Windows additionally scans Epic manifests and GOG registry entries. Newly detected games are added automatically. Use **Settings → Installed launchers → Scan now** to check again after installing a game. Steam entries launch through Steam; Epic and GOG entries use a detected executable when the launcher manifest/registry provides one, otherwise the imported entry can be linked from the shelf.

GOG entries that declare a parent game are treated as DLC rather than separate shelf cards. The parent displays the number of installed DLCs; this count is derived from GOG's registry records. Previously imported DLC entries remain stored but are hidden while GOG identifies them as DLC.

To attach or replace a program later:

- Select an unlinked or missing game and activate it. The file picker opens and the new path is saved.
- The hero status explains the current state: `On this device`, `Program missing`, or `Not linked yet`.

### Uninstall a game

Select a game, open the game menu with `` ` `` (gamepad **Select**), and choose **Uninstall**. G-Spot finds the game's real uninstaller and shows the source, executable, and mode before you confirm. **Cancel** is the default choice, and the entry stays on the shelf unless the uninstaller finishes and the game is verified gone.

- **GOG (Windows)** runs the uninstaller in quiet mode (`/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`), so it uses GOG's default choices without keyboard prompts. Installed DLC records for that game are removed with it. Uninstallers normally leave saved games in place.
- **Steam** opens Steam's own uninstall confirmation and waits for the app manifest to disappear on Windows and Linux.
- **Epic (Windows)** runs the game's uninstaller from its manifest.
- **Other Windows games** use a matching `QuietUninstallString` when available, otherwise their registered uninstaller. Some third-party wizards may still need a click.

Uninstalling only removes the program and its shelf entry. G-Spot never deletes your save files. macOS and unsupported/manual game links must be uninstalled through their original source.

### Cover art

When a SteamGridDB key is configured, newly added or detected games automatically use the first available SteamGridDB portrait. Searches run in the background and never replace an existing or manually chosen cover. If no key or match is available, the game keeps its fallback artwork. Existing games are not searched automatically.

1. Select a game and press **C** (or gamepad **Y**).
2. If the game links to Steam (`steam://rungameid/...`), G-Spot first offers Steam's own portrait art automatically.
3. For anything else, add a personal SteamGridDB API key under **Settings → SteamGridDB**. Create one at [steamgriddb.com/profile/preferences](https://www.steamgriddb.com/profile/preferences) (a Steam login is required).
4. Pick a cover with the arrow keys and press **Enter** (gamepad **A**). G-Spot downloads it, verifies it is a readable image, crops it to 600×900, and stores it in the app's `artwork/` folder.
5. Choose **Remove art** to return to the monogram card.

The API key is stored locally in `state.json` and is never sent back to the interface after saving.

### Settings

Open Settings with the header button, **,** on the shelf, or gamepad **Start**.

- Switch between **Night**, **Physical**, and **Famicom**.
- Choose **English** or **Tiếng Việt**; the interface language applies immediately and is saved on this device.
- Choose **PlayStation**, **Xbox**, or **Nintendo** controller labels; button hints and the controller diagram update without changing input mappings.
- Toggle **Cover labels** to hide game names and developers on cards with cover art. The selected game's title remains visible in the hero.
- Toggle **Background music** and **Game switching sound** independently. **Music tracks** is a per-theme multi-select playlist; selected songs play in order and repeat.
- Toggle **Keep display awake** to prevent the display from turning off while G-Spot is visible. It releases the request when minimized or closed and does not prevent system sleep.
- Toggle **Controller cursor while minimized** (Windows) to drive the mouse and Alt+Tab from the controller while G-Spot is minimized and no tracked game is running. It is off by default.
- On Windows, **Home button** (shown only while Steam or Game Bar owns it) can take the button over from Game Bar and restores the original setting when turned off.
- Configure **Save sync** (and Git sync) in its own tab; open it from the shelf with **S** or gamepad **R3** (right stick press). Gamepad **RB** (or **PageDown** / **Ctrl+Shift+D**) switches to Discovery (**LB** / **PageUp** returns), a browse-only shelf of games that should run on this PC (Windows).
- Check for updates, or turn on the launch-time check, under **Updates** (Tauri edition; off by default).
- Add, replace, or remove the SteamGridDB API key.
- Review installed-launcher scanning and run **Scan now**.
- Leave with **Done**, **Esc**, **Backspace**, gamepad **B**, or **Start**.
- The theme and language are applied immediately and saved to the local state file.
- The cover-label preference is saved on this device.
- The display-awake preference is saved on this device.

### Fullscreen

Press **F11** in the desktop app to toggle fullscreen. The window starts fullscreen by default and is configured at 1920×1080 with a 960×540 minimum size.

---

## Controls

### Keyboard

| Context | Key | Action |
| --- | --- | --- |
| Shelf | `←` / `→` | Move selection |
| Shelf | `Enter` | Launch, link, or activate the focused card |
| Shelf | `C` | Open cover art for the focused game |
| Shelf | `↑` | Rearrange the focused game |
| Shelf | `` ` `` | Open the game menu: Play, Move, Remove from G-Spot, Uninstall (in Discovery: the open-links menu) |
| Shelf | `PageUp` / `PageDown` | Switch to Local / Discovery (`Ctrl+Shift+D` also toggles) |
| Game menu | `←` `→` `↑` `↓`, `Enter`, `Esc` | Choose (no wrap); confirm; cancel |
| Shelf | `,` | Open Settings |
| Shelf / Rearranging | `M` | Toggle background music |
| Rearranging | `←` / `→` | Move the drop position |
| Rearranging | `↓` / `Enter` | Drop the game |
| Rearranging | `Esc` / `Backspace` | Cancel |
| Shelf | `Esc` / `Backspace` | Open the exit confirmation |
| Shelf | `F11` | Toggle fullscreen (desktop only) |
| Exit confirmation | `←` / `→`, `Enter`, `Esc` | Choose Cancel, Minimize to tray, or Quit; confirm, or cancel |
| Cover art | `←` `→` `↑` `↓` | Choose a cover |
| Cover art | `Enter` | Apply the focused cover |
| Cover art | `Esc` / `Backspace` | Close |
| Settings | `←` / `→` | Change theme while the Appearance row is focused |
| Settings | `↑` / `↓` | Move between rows |
| Settings | `Enter` | Activate the focused control; submit the API key from its field |
| Settings | `Esc` / `Backspace` | Close Settings |

### Gamepad

G-Spot reads standard gamepad mappings through the browser Gamepad API. Most XInput-compatible controllers expose this mapping in WebView2.

| Control | Action |
| --- | --- |
| D-pad 12–15 or left stick | Move selection / drop position |
| D-pad Up | Rearrange the focused game |
| **L3** (button 10) | Toggle background music |
| **Select** (button 8) | Open the game menu (Play, Move, Remove from G-Spot, Uninstall); in Discovery, the open-links menu |
| **LB** / **RB** (buttons 4 / 5) | On the shelf, switch to Local / Discovery (tabs in Settings) |
| **A** (button 0) | Activate / select |
| **B** (button 1) | Back / close; on the shelf, open the exit confirmation |
| **Y** (button 3) | Open cover art for the focused game |
| **X** (button 2) | Open controller details |
| **Start** (button 9) | Open or close Settings |
| D-pad Down / **A** while rearranging | Drop the game |
| **B** while rearranging | Cancel rearrangement |

Holding left or right repeats navigation after a 380 ms delay, then every 160 ms. Gamepad polling pauses when the window is hidden.
When a controller is connected, on-screen hints show controller controls. In the exit confirmation, use left/right to choose, **A** to confirm, or **B** to cancel. Cancel is selected by default.
The header shows whether a controller is connected and which hint mode is active. Windows/WebView2 may not expose a controller until you press a button on it; keyboard controls remain available in either mode.
Select the connected-controller indicator, press **X**, or press **I** on the shelf to see controller names and mappings. Battery level appears only if the gamepad interface exposes it; many devices and WebView2 versions do not.

---

## Themes

### Night

The default. A dark background, warm paper-colored type, an amber signal color, and a soft glow tinted by the selected game's accent.

### Physical

The `skeu` theme: a wood-toned shell with a metal frame, raised metal buttons, a glowing indicator LED, and a green CRT-style information panel. The selected game's accent still drives the artwork glow.

### Famicom

A retro console-inspired skeuomorphic theme: warm molded-plastic housing, red raised controls, cartridge-like game cards, and a dark LCD-style clock. It is drawn in CSS and does not require downloaded artwork. Choose it from **Settings → Appearance**, or use left/right on the Appearance row with a keyboard or gamepad.

Theme selection is persisted in `state.json`. CSS overrides are scoped under `html[data-theme="skeu"]` and `html[data-theme="famicom"]`; the Night palette is the base in `:root`.

---

## Data and storage

G-Spot stores everything locally as JSON. There is no database and no hosted service. Optional Save sync (off by default) can keep GOG and custom games' savegames in step between PCs through a folder you choose. If that folder is a clone of a private git repository, Settings can pull and push it with your own `git` (already installed and signed in); saves are stored unencrypted and history only grows.

| Run mode | Library | State | Artwork |
| --- | --- | --- | --- |
| `npm run tauri dev` | `data/library.json` in the repository | `data/state.json` beside it | `data/artwork/` |
| Installed build | Tauri `app_data_dir` for `com.dmote.launcher` | Same directory | `artwork/` beside the library |
| `npm run dev` (browser) | `src/sampleLibrary.ts`, in memory | Not persisted | None |

The installed path comes from Tauri's app data directory for the legacy identifier `com.dmote.launcher`, retained so existing libraries and settings survive the rename. Changing the identifier in `src-tauri/tauri.conf.json` moves the data.

### `library.json`

```json
{
  "version": 2,
  "games": [
    {
      "id": "ridge",
      "title": "Ridge",
      "developer": "Sample",
      "blurb": "Headlights on a road that does not exist yet.",
      "exe": "C:\\Games\\Ridge\\Ridge.exe",
      "accent": "#E25B45",
      "artwork": "ridge.jpg",
      "artworkCredit": "Art by artist · SteamGridDB"
    }
  ]
}
```

- `version` is `2`. Version 1 libraries load unchanged; missing artwork fields default to `null` and the file is upgraded on the next save.
- `id` is a unique 1–64 character identifier using ASCII letters, digits, and hyphens. The app generates UUIDs for new games.
- `title` is required and limited to 80 characters. `developer` is limited to 80 characters and `blurb` to 180.
- `accent` must be a `#RRGGBB` color. It is normalized to uppercase when saved.
- `exe` may be empty for an unlinked game, a native target path supported by the current OS, or a restricted `steam://` URL. The field name is retained for data compatibility.
- `artwork` is an optional filename inside the managed artwork folder. It must be `<id>.jpg`; other values are rejected.
- `artwork_credit` is optional attribution text shown under the hero copy.
- Readiness is not stored. The backend computes it on every read by checking that the target exists and is valid for the current OS, or by validating a Steam URL.

### `state.json`

```json
{
  "last_id": "ridge",
  "theme": "night",
  "steamgriddb_key": "your-api-key"
}
```

- `last_id` restores the last selected game. If that game no longer exists, startup falls back to the first item.
- `theme` is `night`, `skeu`, or `famicom`; unknown values fall back to `night`.
- `steamgriddb_key` is optional. It is only written when you save a key in Settings, and the backend never returns it to the UI.
- `pad_mouse` is optional and `false` by default; it turns on the controller cursor while G-Spot is minimized (Windows).
- `data/state.json` is gitignored because it is local user state and may contain a secret.

### Cover art storage

- Covers live in an `artwork/` folder beside the library file, named `<game-id>.jpg`.
- Downloads are restricted to `https://*.steamgriddb.com` and `https://*.steamstatic.com`, capped at 12 MB, decoded, and re-encoded as a 600×900 JPEG.
- Artwork paths are validated against the game id, so a library file cannot point at arbitrary files on disk.
- Replacing a cover overwrites `<id>.jpg`; removing a game or its art cleans up the orphaned file.

### Seeding and persistence

- In development, `data/library.json` is the working database.
- In an installed build, a missing `library.json` is created from the empty `data/seed-library.json` embedded at build time. Browser preview samples remain separate.
- Missing `state.json` is treated as defaults; malformed state also falls back to defaults.
- A malformed `library.json` produces an error rather than being silently repaired. Back up the file before editing it by hand.
- Writes are direct, not atomic. Avoid force-quitting the app during a save.

### Steam URLs

The backend accepts safe `steam://` launch URLs such as `steam://rungameid/400`. Steam autoscan adds installed Steam games using these links. To add a custom Steam link manually, edit `library.json` and set `exe` to a valid `steam://` URL, then restart the app.

Steam launches are fire-and-forget: G-Spot minimizes, but there is no child process handle to watch, so the launcher stays minimized after the game starts.

---

## How it works

```text
React UI (src/)
   App.tsx ── invoke() ──► Tauri commands (src-tauri/src/lib.rs)
   shelf.ts                    │
                               ├─ read/write library.json + state.json
                               ├─ platform-aware native file picker
                               └─ platform module launch/track/restore
```

### Frontend flow

1. On startup, `loadShelf()` calls `load_shelf` and receives games with a computed `ready` flag, plus the last selection and theme.
2. The shelf is a transform-positioned track. A `useLayoutEffect` measures the active card against the shelf width and centers it; a `ResizeObserver` keeps it centered on resize.
3. Selection changes are mirrored into refs so the keyboard listener and the `requestAnimationFrame` gamepad loop always see current state.
4. Selecting a game schedules `remember_game` after 350 ms.
5. Adding or re-linking builds draft games, calls `save_shelf`, and reapplies the returned shelf while preferring the affected game's id.
6. Launching calls `launch_game`; errors are shown in a 4.2-second toast.

### Backend flow

- `load_shelf` reads the library and state, filters out a stale `last_id`, computes readiness, and returns a view.
- `save_shelf` trims fields, validates the whole library, normalizes accent colors, writes pretty JSON, and returns a fresh view.
- A global mutex serializes shelf operations, so concurrent reads/writes cannot interleave.
- `launch_game` finds the game, starts it, records it as last played, minimizes the main window, and spawns a background thread to wait for exit. The thread then unminimizes, shows, refocuses, and restores fullscreen if it was previously enabled.
- Windows launches `.exe`/`.lnk` through its native platform module; Linux spawns executables or delegates `.desktop`/Steam activation to GIO; macOS opens `.app` bundles/Steam URLs with the native `open` tool. Direct child waits are tracked where possible; store handoffs are detached.

### Tauri commands

| Command | Arguments | Result |
| --- | --- | --- |
| `load_shelf` | — | `ShelfView` |
| `save_shelf` | `{ games: Game[] }` | `ShelfView` |
| `remember_game` | `{ id: string }` | `void` |
| `launch_game` | `{ id: string }` | `void` |
| `set_theme` | `{ theme: "night" \| "skeu" \| "famicom" }` | `void` |
| `scan_installed_games` | — | New Steam, Epic, and GOG `GameDraft[]` entries |
| `platform_info` | — | OS and supported native target types |

Rust structs serialize with camelCase field names. Command errors are returned as user-facing strings and surfaced by the UI as toasts.

---

## Project structure

```text
G-Spot/
├── AGENTS.md                  Project context and implementation guidance
├── README.md
├── ROADMAP.md                 Versioned plans, risks, and release gates
├── index.html                 Vite entry document
├── package.json               Frontend scripts and dependencies
├── vite.config.ts             Vite/Tauri dev server configuration
├── tsconfig.json              Strict TypeScript configuration
├── data/
│   ├── library.json           Dev library (tracked)
│   ├── seed-library.json      Empty production seed (tracked)
│   └── state.json             Dev selection/theme state (gitignored)
├── public/                    Static assets copied by Vite
├── src/
│   ├── main.tsx               React root
│   ├── App.tsx                Shelf screen, carousel, input, settings routing
│   ├── Settings.tsx           Appearance picker and Done control
│   ├── shelf.ts               Tauri IPC bridge and browser-preview fallback
│   ├── types.ts               Game, GameDraft, Shelf, ThemeName
│   ├── sampleLibrary.ts       Preview games and accent palette
│   ├── App.css                All layout, Night base, Physical and Famicom overrides
│   └── vite-env.d.ts
└── src-tauri/
    ├── Cargo.toml             Rust dependencies and release profile
    ├── tauri.conf.json        Window, build, and bundle configuration
    ├── capabilities/
    │   └── default.json       Allowed Tauri permissions
    ├── src/
    │   ├── main.rs            Windows binary entry
    │   └── lib.rs             Commands, storage, validation, launch/restore, tests
    ├── icons/                 App icons
    └── gen/schemas/           Generated Tauri schemas (do not edit)
```

---

## Development

### npm scripts

| Script | What it does |
| --- | --- |
| `npm run dev` | Start Vite on port 1420 without Tauri (browser preview). |
| `npm run build` | Run strict TypeScript checking, then build the frontend into `dist/`. |
| `npm run preview` | Serve the built frontend for a production preview. |
| `npm run tauri` | Run the Tauri CLI directly. |
| `npm run tauri dev` | Run the full desktop app with HMR for the frontend. |
| `npm run tauri build` | Compile a release build and package installers. |

### Checks

```powershell
npm run build
npx tsc --noEmit
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
node --test scripts/*.test.mjs
```

The Rust tests cover safe launch targets, Steam discovery/uninstall fixtures, library validation, and theme fallback. There is currently no frontend test suite or linter; strict TypeScript is the primary frontend check.

### Manual verification

For changes that touch real desktop behavior, run `npm run tauri dev` and verify:

- Wrapping selection in both directions, including the Add card.
- Adding a game and focusing it afterward.
- Linking a program to an unlinked game.
- Launching a native program on each target OS; the launcher minimizes and returns after tracked process exit.
- Re-linking a game whose program has moved.
- Both themes, via Settings and via arrow keys.
- Settings close paths: Done, `Esc`, `Backspace`, gamepad `B`/`Start`.
- F11 fullscreen toggle.
- Keyboard-only and gamepad-only navigation.

### Conventions

- TypeScript is strict with `noUnusedLocals` and `noUnusedParameters`.
- Use 2-space indentation, double quotes, semicolons, and trailing commas in TypeScript.
- Keep the UI dependency-light: React hooks and plain CSS only.
- Preserve keyboard/gamepad parity and the existing ARIA roles.
- Keep visual styles in `App.css`, using custom properties and scoped `html[data-theme="..."]` overrides.
- Keep native validation rules aligned with the frontend and never loosen the executable allowlist.

## Builds and releases

Pull requests and pushes run native Windows x64, Ubuntu 22.04 x64, macOS Intel, and Apple Silicon jobs. Each leg checks Rust formatting/lints/tests, the frontend build, and a native desktop bundle.

Pushing a strict `vMAJOR.MINOR.PATCH` tag starts a release only when it matches the versions in `package.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json`, and a matching `CHANGELOG.md` entry exists. Publication waits for every package build: Windows MSI/NSIS, Linux AppImage/DEB, and one DMG per Mac architecture. A SHA-256 manifest is attached. Builds are unsigned; no signing credentials are required or included.
- Do not edit generated or vendored paths such as `dist/`, `node_modules/`, `src-tauri/gen/schemas/`, or `src-tauri/target/`.
- Read [AGENTS.md](AGENTS.md) for the full architecture and invariant checklist.

### Adding a Tauri command

1. Implement the command in `src-tauri/src/lib.rs` and return `Result<_, String>` for recoverable failures.
2. Register it in the `tauri::generate_handler!` list.
3. Add any required permission to `src-tauri/capabilities/default.json`.
4. Wrap the call in `src/shelf.ts` and update the shared types if the payload changes.
5. Rebuild the Rust backend; Tauri command changes are not picked up by frontend HMR alone.

---

## Configuration

The main app configuration is `src-tauri/tauri.conf.json`.

| Setting | Current value | Effect |
| --- | --- | --- |
| `productName` | `G-Spot` | Display name in the app and installers. |
| `identifier` | `com.dmote.launcher` | Bundle identity; determines the production data directory. |
| `build.devUrl` | `http://localhost:1420` | URL Tauri loads in development; must match the Vite port. |
| `build.frontendDist` | `../dist` | Frontend output consumed by release builds. |
| `app.windows[0].width` / `height` | `1920` / `1080` | Default window size. |
| `minWidth` / `minHeight` | `960` / `540` | Minimum window size. |
| `fullscreen` | `true` | Starts fullscreen. |
| `resizable` | `true` | Allows window resizing. |
| `bundle.targets` | `all` | Builds the available Windows installer formats. |

Vite is configured for port `1420` with `strictPort: true`, so another process on that port causes startup to fail instead of silently choosing a different port. If you change the port, update `build.devUrl` as well.

---

## Security and privacy

G-Spot is local-first and collects no telemetry. With a saved SteamGridDB key, adding or detecting a game triggers a background SteamGridDB search (and Steam CDN checks for Steam-linked games). Opening the cover-art picker also performs a search. The optional key is stored locally in `state.json` and never sent to the frontend.

Launch safety:

- Only target types supported by the current platform are accepted (Windows `.exe`/`.lnk`, Linux executable/`.desktop`, macOS `.app`).
- Steam URLs must start with `steam://` and use only ASCII letters, digits, `:`, `/`, `_`, `-`, `%`, and `.`. This blocks argument/command injection.
- `launch_game` rejects empty links and targets that no longer exist or are invalid for the current OS.
- User-controlled targets are never passed through a shell; native OS launchers receive them as individual arguments.
- Rust validates ids, title lengths, developer/blurb lengths, accent format, and duplicate ids before saving.
- Tauri capabilities are limited to the main window's window controls and the open-file dialog.

Notes:

- `tauri.conf.json` currently sets `csp` to `null`. That is acceptable for the bundled local UI, but configure a Content Security Policy before loading remote content.
- The optional SteamGridDB key is stored as plain text in the current user's app data folder; remove the key from Settings to delete it.
- Artwork downloads only follow HTTPS redirects to SteamGridDB / Steam CDN hosts, enforce a 12 MiB download limit, and decode/re-encode images before saving.
- The library is trusted local configuration: any supported app/program the user links can be launched by design. Protect the app data directory as you would any other user profile data.
- Do not broaden the executable allowlist or URL rules without a security review and tests.

---

## Troubleshooting

### Uninstall says no uninstaller was found

- Manually linked Windows games need a matching uninstall registration; Linux currently offers uninstall for detected Steam games only, and macOS uninstall is unsupported.
- For Steam, Epic, or GOG games, try **Scan for installed games** in Settings or re-add the game so its source ID can be detected. Epic/GOG scanning is Windows-only.
- If an uninstaller opens but the game still appears installed, G-Spot keeps the shelf entry so you do not lose track of it.

### `Port 1420 is already in use`

Vite uses a strict port. Close another G-Spot/Vite instance, or change the port in both `vite.config.ts` and `build.devUrl` in `tauri.conf.json`.

### Rust build fails: `link.exe` not found

Install the **Desktop development with C++** workload in Visual Studio Build Tools, then restart the terminal. Confirm `rustup show` reports the MSVC toolchain.

### The window is blank

- Run `npm run tauri dev` and read both the Vite and Rust output.
- For a release build, run `npm run build` first and confirm `dist/` exists.
- Verify the WebView2 runtime is installed.

### The file picker does not open

The dialog permission is missing or the app is running in browser preview. Check `src-tauri/capabilities/default.json` for `dialog:allow-open`, and use the desktop app rather than `npm run dev`.

### A game will not launch

- Confirm the path still exists; moved or uninstalled games show `Program missing` or `Not linked yet`.
- Only native target types supported by the current OS are accepted.
- Re-select the game to relink it to the current program.
- Some games launch through a separate store client or updater; link the actual game executable or shortcut instead.

### The launcher does not come back after a game exits

- Restore is tied to the process G-Spot starts. If a game immediately hands off to another process and exits, G-Spot may restore early.
- Steam URLs are intentionally not tracked, so G-Spot remains minimized.
- Use the taskbar or `Alt+Tab` to return, then relaunch/relink if needed.

### The theme does not persist

Check that the state file is writable. In development it is `data/state.json`; in an installed build it is in Tauri's `app_data_dir` for `com.dmote.launcher`. A missing or malformed state file falls back to Night.

### Reset local data

Close G-Spot first, then back up and remove the relevant files:

- Remove `state.json` to reset the last selection and theme.
- Remove `library.json` to reseed an empty library on the next run.

In development these live in `data/`; in an installed build they live in `%APPDATA%\com.dmote.launcher\`.

### Browser preview behaves differently

That is expected. `npm run dev` runs without Tauri: there is no native dialog, no disk persistence, and no process launching. Use `npm run tauri dev` for real behavior.

---

## Known limitations and roadmap

Current limitations:

- No UI for editing game metadata, deleting games, or reordering the shelf.
- No local image import or executable-icon extraction; SteamGridDB requires a personal API key.
- No search, filtering, or sorting.
- Steam URLs are supported by the backend but cannot be added through the file picker.
- Steam launches are not process-tracked.
- Launcher scanning is local and supports Steam library manifests, Epic `.item` manifests, and GOG registry entries. Some GOG/Epic installs do not expose an executable; those imports need linking before launch.
- Windows only. The native picker and process control rely on Win32 APIs.
- No frontend automated tests or CI pipeline yet.
- `library.json` has a version field but no migration framework.
- No concurrent-launch guard or play-time tracking.

### Roadmap

The detailed, versioned plan lives in [ROADMAP.md](ROADMAP.md). It covers scope, acceptance criteria, technical debt, risks, release gates, and open decisions. Near-term direction:

- **0.2 — Library control:** edit, delete, and reorder games with durable, migratable saves.
- **0.3 — Artwork:** local import, hero art, and improved image management.
- **0.4 — Launch confidence:** Steam entry, duplicate-launch guard, and more reliable restore.
- **0.5+ — Scale, accessibility, interop, and release hardening** through a stable 1.0.

The roadmap is directional rather than a schedule; ordering may change as the project learns from real use.

---

## Contributing

Contributions are welcome once the project has a public home. Before opening a change:

1. Read [AGENTS.md](AGENTS.md), especially the backend invariants.
2. Keep changes focused and consistent with the existing React/CSS/Rust style.
3. Preserve keyboard and gamepad parity for every user-facing action.
4. Run `npm run build`, `cargo test --manifest-path src-tauri/Cargo.toml`, and the relevant manual checks.
5. Do not widen launch permissions or accepted URL schemes without tests.
6. Update this README, `AGENTS.md`, and `ROADMAP.md` when behavior, architecture, or milestone scope changes.

---

## Acknowledgements

- [Tauri](https://tauri.app/) for the lightweight desktop shell and native APIs.
- [React](https://react.dev/) and [Vite](https://vite.dev/) for the frontend toolchain.
- [Rust](https://www.rust-lang.org/) and the [`windows`](https://crates.io/crates/windows) crate for native process and shell integration.
- The sample game names and blurbs are fictional placeholders.

---

## License

No license file is included yet. Add a license before redistributing the project or its binaries.
