# G-Spot — project context

G-Spot is a couch-first game launcher targeting Windows x64, Linux x64, and Intel/Apple Silicon macOS. It presents a fullscreen TV-style shelf of games and launches only platform-approved local targets or safe `steam://` URLs. It minimizes itself while tracked programs run and restores when they exit; launcher/store handoffs are best-effort. Navigation is keyboard- and gamepad-first; pointer input is optional. The visual themes are **Night** (default, dark), **Physical** (`skeu`, a wood/metal/CRT look), and **Famicom** (warm molded plastic and red cartridge-era details). Cross-platform support remains a work in progress until native CI and manual smoke-test gates pass.

## Edition parity (project rule)

G-Spot ships two editions: the Tauri + React app (`src/`, `src-tauri/`) and the GPUI app (`gpui-app/`). **Both must stay at feature parity.** Any user-visible change (feature, UI layout, copy, behavior, input map, fix) lands in both editions in the same piece of work, including both languages (`en`/`vi`) and all three themes. Shared logic belongs in `crates/`. When a change is finished, build and verify both: `npm run desktop:build` and `npm run gpui:build` (or `npm run build:all`). Do not report a change done while one edition lags; if parity is impossible for a technical reason, record the gap in `gpui-app/README.md` under "Differences you may notice".

## Stack

- **Desktop shell:** Tauri 2 (Rust, edition 2024), Windows/Linux/macOS.
- **Frontend:** React 19 + TypeScript ~6 + Vite 8. No router, state library, CSS framework, or frontend test runner.
- **Tauri APIs:** `@tauri-apps/api` v2, `@tauri-apps/plugin-dialog` v2.
- **Native calls:** `src-tauri/src/platform/` contains the OS launch boundary. Windows uses `ShellExecuteExW`, process handles, and `winreg`; Linux uses direct executable spawning and GIO for `.desktop`/Steam activation; macOS uses `open` for `.app`/Steam activation.
- **Build output:** `dist/` (generated), Rust bundle config in `src-tauri/tauri.conf.json`.

## Commands

```powershell
npm install                         # install frontend deps
npm run dev                         # Vite only, port 1420 — browser preview
npm run tauri dev                   # real desktop app (starts Vite automatically)
npm run build                       # tsc + vite build (verified working)
npm run tauri build                 # native OS bundle(s)
npm run desktop:build               # build and deploy exe to %LOCALAPPDATA%\G-Spot\g-spot.exe
npx tsc --noEmit                    # typecheck only
cargo test --manifest-path src-tauri/Cargo.toml   # Rust unit tests
```

`npm run dev` is not the real app: `isDesktop()` returns false, data is in-memory, and linking/launching are intentionally disabled. Use `npm run tauri dev` to exercise dialog, storage, and process behavior. Rust must be installed for desktop builds; the UI itself needs no Rust.

Native build prerequisites are OS-specific: Windows requires MSVC and WebView2; Linux requires WebKitGTK 4.1/GTK 3 and Tauri's documented development packages; macOS requires Xcode Command Line Tools. Build Linux release bundles on Ubuntu 22.04/Debian 12 and macOS bundles on native architecture runners.

## Layout

```text
src/
  main.tsx            React root
  App.tsx             screen state, carousel, keyboard/gamepad input, settings routing
  Settings.tsx        appearance picker + Done row
  shelf.ts            Tauri IPC bridge, browser-preview fallback, path/draft helpers
  types.ts            Game, GameDraft, Shelf, ThemeName
  sampleLibrary.ts    preview games + accent palette
  saveSync.ts         Save sync IPC wrappers, types, and settings-row helpers
  SaveSyncDialog.tsx  per-game Save sync dialog (S / R3)
  App.css             all styling; Night base + Physical/Famicom overrides under theme selectors
src-tauri/
  src/main.rs         binary entry
  src/lib.rs          commands, JSON storage, validation, launch/restore, unit tests
  src/platform/       target validation, launching, scanning, and uninstall seams
  src/savesync.rs     Save sync commands and launch hooks (logic lives in crates/savesync)
  src/discovery.rs    Discovery commands: hardware snapshot, setup, covers (logic lives in crates/discovery)
  src/padmouse.rs     Controller cursor and Alt+Tab while minimized: window-state glue (logic lives in crates/padmouse)
  src/downloads.rs    Downloads: FitGirl repacks via the bundled aria2 sidecar, silent install, shelf registration; commands `downloads_*`, event `downloads://state` (logic lives in crates/downloads)
  src/update.rs       In-app updates from GitHub Releases: opt-in check, install gates, updater plugin
crates/
  savesync/           gspot-savesync: manifest, snapshots, conflict engine, folder transport (no Tokio, no network)
  browse/             gspot-browse: directory listing, places and row logic for the in-app file browser (shared with the GPUI edition)
  discovery/          gspot-discovery: hardware probe, CPU/GPU tiers, catalog schema and matching, requirement-text parser (no network; see ADR 0004)
  padmouse/           gspot-padmouse: controller as mouse and Alt+Tab while the launcher is minimized (XInput, SendInput, native toast; Windows only, shared with the GPUI edition)
  tauri.conf.json     1920x1080 fullscreen window, bundle config
  capabilities/default.json   IPC permissions (window + dialog only)
catalog/discovery/catalog.json   bundled Discovery catalog (GOG-sourced, generated; do not hand-edit)
tools/catalog/
  gog-fetch.mjs       maintainer script: GOG catalog + store-page requirements -> raw JSON (never run by the app)
                      then: cargo run --manifest-path crates/discovery/Cargo.toml --example build_catalog -- <raw.json> <catalog.json>
data/
  library.json        dev-mode library (tracked)
  seed-library.json   empty production seed (tracked)
  state.json          dev-mode last selection + theme (gitignored)
```

## Data model and persistence

TypeScript `Game` includes derived `ready` plus `artworkPath` / `artworkCredit` fields. Rust stores the managed artwork filename and credit, then computes `GameView` on every read. Frontend save drafts omit artwork metadata; `save_shelf` preserves the previous artwork for matching IDs.

- `data/library.json`: schema v2 `{ "version": 2, "games": [...] }`. Version 1 files load with missing artwork as `null` and are written as v2 on the next save. In debug builds this repo file is read/written; release data lives in Tauri's `app_data_dir()` and is seeded from the embedded empty `data/seed-library.json`.
- `data/state.json`: last id, theme, language (`en`/`vi`), optional user-supplied `steamgriddb_key`, cover-label visibility, keep-display-awake preference, `update_check_on_launch` (default off), `pad_mouse` (default off; see [ADR 0003](docs/adr/0003-pad-mouse-while-minimized.md)), and Discovery's `discovery_setup_done` / `discovery_genres` ([ADR 0004](docs/adr/0004-discovery-tier-matching.md)). Display-awake inhibition is currently Windows-only and is advertised via `platform_info`. The key is never returned to the frontend. `data/state.json` is gitignored.
- `artwork/<game-id>.jpg`: app-managed portrait covers, normalized to 600×900 JPEG. Rust only accepts per-game filenames, supported HTTPS SteamGridDB / Steam CDN hosts, and downloads up to 12 MiB before decoding.
- `ready` is computed backend-side: safe `steam://` URL, or an existing supported target (Windows `.exe`/`.lnk`, Linux executable/`.desktop`, macOS `.app` bundle). Unlinked games have `exe: ""` and `ready: false`.
- Saving is whole-library: the frontend sends drafts, Rust trims fields, validates, uppercases accents, writes pretty JSON with a trailing newline, then returns a fresh `ShelfView`.
- All shelf operations are serialized by a global `SHELF_LOCK`; a poisoned lock produces "The shelf is busy."
- Selection changes call `remember_game` after a 350 ms debounce; remember errors are swallowed. `launch_game` also records the game as last played.
- Browser preview samples live in `src/sampleLibrary.ts`; production starts with the empty `data/seed-library.json`, embedded at compile time.

## Tauri command contract

Called from `src/shelf.ts` with `invoke`:

| Command | Args | Returns |
| --- | --- | --- |
| `load_shelf` | — | `ShelfView` |
| `save_shelf` | `{ games: Game[] }` | `ShelfView` |
| `scan_installed_games` | — | New Steam, Epic, and GOG `GameDraft[]` entries |
| `ignore_custom_games` | `{ programs: { id, title, exe }[] }` | `void` (custom-scan ids only; stored in `state.json` `ignored_programs`, shared with the GPUI edition) |
| `list_ignored_programs` | — | `IgnoredProgram[]` |
| `restore_ignored_program` | `{ id: string }` | remaining `IgnoredProgram[]` (the scan may offer it again) |
| `platform_info` | — | Current OS and supported native target types |
| `remember_game` | `{ id: string }` | `void` |
| `launch_game` | `{ id: string }` | `void` |
| `uninstall_plan` | `{ gameId: string }` | `UninstallPlan` |
| `uninstall_game` | `{ gameId: string }` | `UninstallOutcome` |
| `set_theme` | `{ theme: "night" \| "skeu" \| "famicom" }` | `void` |
| `set_hide_cover_labels` | `{ hide: boolean }` | `void` |
| `set_always_animate` | `{ alwaysAnimate: boolean }` | `void` |
| `set_language` | `{ language: "en" \| "vi" }` | `void` |
| `discovery_state` | — | `DiscoveryState` (`setupDone`, `selectedGenres`, `allGenres`, and the catalog matched against this PC, minus installed games; not narrowed by genre). Reads hardware once. Windows only. |
| `discovery_complete_setup` | `{ genres: string[] }` | saved genres (unknown ones dropped); stores `discovery_setup_done` and `discovery_genres` in `state.json`, shared with the GPUI edition |
| `discovery_artwork` | `{ id }` | data URL or `null`: GOG `coverUrl` first, then the Steam CDN, cached under `<data>/discovery/artwork/<catalog id>.jpg` |
| `set_pad_mouse` | `{ enabled: boolean }` | `void` (stored as `pad_mouse` in `state.json`, default off; `platform_info.padMouse` says whether it is supported) |
| `update_status` | — | `UpdateStatus` (phase, installed version, check-on-launch); no network |
| `update_check` | — | `UpdateStatus`; the only update network call, against the configured endpoint |
| `update_install` | — | `void`; starts download, verify, and install in the background. Progress arrives on `update://state`. Errors are `update:*` codes (`game-running`, `none`, `unsupported`) |
| `update_cancel` | — | `void`; cancels only while downloading |
| `set_update_check_on_launch` | `{ enabled: boolean }` | `void` |
| `downloads_status` | — | `DownloadsStatus` (the whole queue; `downloads.json` beside `library.json`, shared with the GPUI edition) |
| `downloads_start` | `{ gameId }` | `DownloadsStatus`; queues the catalog game's FitGirl magnet (errors if no repack or already queued) |
| `downloads_pause` / `downloads_resume` / `downloads_cancel` / `downloads_retry` | `{ gameId }` | `DownloadsStatus` |
| `downloads_open_folder` / `downloads_remove_files` | `{ gameId }` | `void` (remove refused while downloading or installing) |
| `downloads_exe_choices` / `downloads_repick_exe` | `{ gameId[, exe] }` | `ExeChoice[]` / `DownloadsStatus` (re-pick the installed game's exe) |
| `steamgriddb_status` | — | `boolean` |
| `set_steamgriddb_key` | `{ key: string \| null }` | `boolean` |
| `search_artwork` | `{ gameId: string }` | `ArtSearch` |
| `apply_artwork` | `{ gameId, url, credit }` | `ShelfView` |
| `auto_artwork` | `{ gameId: string }` | `ShelfView \| null` |
| `clear_artwork` | `{ gameId: string }` | `ShelfView` |
| `artwork_image` | `{ id: string }` | base64 image data or `null` |
| `savesync_status` | — | `SaveSyncStatus` (config summary and per-game state, no folder I/O) |
| `savesync_configure` | `{ settings }` | `SaveSyncStatus` |
| `savesync_refresh_manifest` | `{ force }` | `SaveSyncStatus` (the only network call; Ludusavi manifest) |
| `savesync_enable_game` / `savesync_enable_all` | `{ request }` / — | `SaveSyncStatus` |
| `savesync_remote_games` | — | `RemoteGame[]` |
| `savesync_run` / `savesync_resolve` | `{ gameId, action \| choice }` | `SaveSyncResult` |
| `savesync_backups` / `savesync_restore` | `{ gameId[, backupId] }` | `BackupInfo[]` / `SaveSyncResult` |
| `savesync_retry_pending` | — | `void` |
| `browse_places` | — | `Place[]` (drives, home folders, `<drive>:\Games`) for the in-app file browser |
| `browse_directory` | `{ path, files, extensions }` | `Listing` (absolute paths only, no `..`, hidden entries skipped, capped; folder mode lists directories, file mode adds files matching `extensions`) |
| `savesync_git_status` | — | `GitStatus` (local only, never fetches; why Pull/Push are unavailable) |
| `savesync_git_pull` / `savesync_git_push` / `savesync_git_abort_rebase` | — | `GitOutcome` (summary plus each step's redacted output). Runs the user's own `git` in the sync folder with fixed arguments, no shell, no prompts, a 60 s timeout, never force; refused while a game is running. See ADR 0002. |

Rust structs use `#[serde(rename_all = "camelCase")]`; command failures are `Result<_, String>` with user-facing messages that are surfaced in a toast. If a command shape/name changes, update both `lib.rs` and `shelf.ts`.

### Backend invariants — preserve these

- IDs: 1–64 chars, ASCII alphanumeric or `-`, unique across the library. Client IDs come from `crypto.randomUUID()`.
- Title: required, ≤80 chars. Developer ≤80 chars. Blurb ≤180 chars.
- Accent: exactly `#RRGGBB`, normalized to uppercase.
- Launch target: blank (unlinked), a safe `steam://` URL, or a path accepted by the active platform module. Never broaden this to arbitrary shell input or URL schemes.
- `steam://` is restricted to ASCII alphanumerics plus `: / _ - % .`; this prevents command injection.
- `launch_game` refuses empty links and missing targets. No platform sends user-controlled target text through a shell. Linux `.desktop` files are activated by GIO; macOS `.app` bundles and Steam URIs use the native `open` tool.
- New Tauri APIs require permissions in `src-tauri/capabilities/default.json`. Do not widen capabilities casually; `tauri.conf.json` already has `csp: null`.
- The launch flow minimizes the main window, waits on the spawned process in a background thread, then unminimizes, shows, refocuses, and re-enters fullscreen only if it was fullscreen before. Steam URLs are fire-and-forget, so the launcher stays minimized (no process handle to watch).

## Frontend behavior

- `App.tsx` owns the shelf/settings screen state plus a cover-art picker. Settings replaces the hero, hides the inert shelf, and returns focus to its header button when closed; the cover picker is a separate accessible dialog. The Settings switch can hide card title/developer labels only on cards with loaded cover art; labels remain available to assistive technology.
- The carousel selection index runs over `games` plus an implicit Add card at `index === games.length`. Left/right wrap through games and Add. Clicking any game card selects it; clicking the focused card is a no-op, and launching remains an explicit keyboard/gamepad confirm action. Clicking Add activates its add flow.
- State that event handlers read is mirrored into refs (`gamesRef`, `indexRef`, `screenRef`, `themeRef`, `rowRef`, `activateRef`, `settingsButtonRef`) to avoid stale closures in the keydown listener and the `requestAnimationFrame` gamepad loop.
- Settings uses a scrollable, labelled region rather than a modal. Keyboard/gamepad row movement should also move DOM focus; closing Settings returns focus to its header toggle.
- The portrait-card track is positioned by measuring the active card against the shelf width in `useLayoutEffect`, with a `ResizeObserver`; the `is-settled` class enables the CSS transition only after first placement. It remeasures when returning from Settings. Changing the carousel layout means revisiting that effect.
- The selected cover is reused as a mildly blurred, dimmed backdrop; it changes without an animated transition. The scrim is darkest on the left behind the title and gradually reveals the artwork toward the right. Games without loaded art use the theme and accent glow. Preserve the scrims for readability.
- Foreground carousel cards use a direction-aware, short 3D shuffle when selection changes; keep it on the cards, not the backdrop. Inactive cards with covers angle subtly inward toward the focused card. Reduced-motion preferences use a brief scale-only version.
- Adding: the desktop path queries `platform_info` and opens the native picker for the current OS, derives a title from the selected path, assigns the next accent color, saves, and focuses the new game. An unlinked existing game gets the picked target attached. The browser preview can add a blank in-memory entry but cannot link or launch.
- Newly added and detected games queue sequential background SteamGridDB searches when a key is configured, selecting the first allowed portrait; existing games and manually selected artwork are not overwritten. Explicit cover selection remains available with C / gamepad Y. Steam AppIDs in `steam://rungameid/<id>` also offer Steam library portraits in the picker. Candidates are URL-host-filtered; downloaded images are decoded and re-encoded by Rust.
- Launcher autoscan runs after the initial shelf load and can be rerun from Settings. All supported desktop OSes scan Steam library manifests (including additional libraries); Windows additionally reads Epic `.item` manifests and GOG registry entries. Source IDs are stable to prevent re-import; known launch targets are also deduplicated. Steam entries use safe `steam://rungameid/<id>` links; Epic/GOG are linked only when an existing executable is identified.
- GOG `dependsOn` registry metadata identifies installed DLC. DLC records are excluded from autoscan and hidden in shelf views without deleting them from the library; saves preserve hidden DLC entries. Each parent game's derived `dlcCount` is computed from unique registry records, not persisted.
- Uninstall support is platform-specific: Windows resolves GOG, Steam, Epic, and registered uninstallers; Linux currently offers verified Steam uninstall only; macOS does not advertise uninstall. The dialog defaults to Cancel, Steam is polled where supported, and shelf data is removed only after removal is verified.
- Theme changes apply immediately via `document.documentElement.dataset.theme`, then persist through `set_theme`. Settings and directional input expose Night, Physical, and Famicom. Cover-label visibility persists through `set_hide_cover_labels`. English/Vietnamese localization covers the interface and accessible labels, and the language preference persists through `set_language`. Accent colors drive the hero glow and card color; `inkFor()` picks light/dark text by luminance.
- Theme audio and switch-effect preferences are stored locally by `src/audio.ts`; display-awake controls are shown only on platforms that report support.
- The pointer hides itself while a gamepad or the keyboard is driving the interface and returns on the next real mouse move, press, or wheel. Only actual input triggers it (a connected pad alone does not), the pointer keeps working while hidden, nothing persists, and no Settings option is added. Tauri toggles `data-input` on `<html>` (`src/pointerMode.ts`, rule in `App.css`); the GPUI edition calls Win32 `SetCursor(None)` from its tick while hands-off (`gpui-app/src/cursor.rs`), re-applying it because dialogs reset the cursor.
- Errors from any `invoke` become a 4.2 s toast. There is no console-error UI.

### Input map

| Context | Keyboard | Gamepad (standard mapping) |
| --- | --- | --- |
| Shelf | `` ` `` game menu (Local: Play, Move, Remove from G-Spot, Uninstall; Discovery: the same open menu as Enter), PageUp/PageDown Local/Discovery (Ctrl+Shift+D also toggles; Discovery is browse-only, ←/→ only), S Save sync, M mute BGM, ←/→ move, Enter activate, C cover art, I controller details, ↑ rearrange, `,` settings, Esc/Backspace exit confirmation, F11 fullscreen | D-pad 12–15 or left stick move, A (0) activate, X (2) controller details, Y (3) cover art, Select (8) game menu (Discovery: open menu), LB (4)/RB (5) Local/Discovery, R3 (11) Save sync, L3 (10) mute BGM, Start (9) settings, D-pad up rearrange, B (1) exit confirmation |
| Shelf game menu | ←/→ or ↑/↓ choose (no wrap, first entry selected), Enter confirm, Esc/Backspace cancel | D-pad / stick choose, A confirm, B cancel |
| Controller details | Enter/Esc/Backspace close | A (0) or B (1) close |
| Exit confirmation | ←/→ choose (Cancel, Minimize to tray, Quit; no wrap), Enter confirm, Esc/Backspace cancel | D-pad / stick left/right choose, A confirm, B cancel |
| Uninstall | ←/→ choose, Enter confirm, Esc/Backspace cancel | D-pad / stick left/right choose, A confirm, B cancel |
| Cover art | Arrows choose, Enter apply, Esc/Backspace close | D-pad / stick choose, A apply, B close |
| Settings | ←/→ choose theme (row 0) or language (row 1), ↑/↓ move focus, Enter activate focused control or submit key, Esc/Backspace close | Same directions, A cycle/select/toggle/scan, B (1)/Start close |

While the launcher is minimized or hidden to the tray, no tracked game is running and Settings > General > Controller cursor is on (Windows only), the controller drives the desktop instead: right stick moves the cursor, A left-clicks and B right-clicks (both hold, so drag works), the left stick scrolls, and holding Select opens the Alt+Tab switcher (D-pad, left stick or bumpers step, release commits). A native toast, "G-Spot Cursor is Active", shows once on entry. The Home button restores the launcher from the tray or a plain minimize unless a tracked game is running. The logic lives in `crates/padmouse`; each edition only reports window and game state to it.

Left/right on the shelf supports hold-to-repeat (380 ms initial delay, then 160 ms). The gamepad loop pauses when `document.hidden` and updates the header input-status indicator and on-screen hints based on connected controllers; do not add a second polling loop. Keyboard controls remain available in either hint mode. Exit defaults to Cancel and uses the window close permission only after confirmation. Keep every action reachable by both keyboard and gamepad; pointer input must remain optional. Pointer input that reaches the window also restores a hidden pointer.

## Design and code conventions

- Couch readability: large `clamp()` type, strong focus rings, high contrast, no tiny controls. Preserve `prefers-reduced-motion` handling. The hero title is not capped at a fixed `ch` width: it receives `--title-length` and scales its font size down as titles get longer, so long names stay within one or two lines instead of overflowing the hero.
- Colors and rhythm come from CSS custom properties in `:root`. Night is the base; Physical and Famicom rules are scoped under their `html[data-theme="..."]` selectors. Avoid inline colors except per-game accents and derived ink.
- Keep dependencies minimal and prefer plain React hooks + CSS over new libraries.
- TypeScript is strict with `noUnusedLocals` / `noUnusedParameters`; double quotes, semicolons, 2-space indentation, trailing commas. Rust follows `rustfmt`; user-facing Rust strings are sentence case.
- Accessibility roles (`listbox`/`option`, `dialog`, `radiogroup`, `aria-selected`, `aria-activedescendant`, live status) are intentional. Preserve them when restructuring markup.
- Generated/vendor paths: do not edit `dist/`, `node_modules/`, `src-tauri/gen/schemas/`, or `src-tauri/target/`. `data/state.json` is user state and gitignored.
- Versioned plans, technical debt, risks, and release gates live in `ROADMAP.md`; update it when milestone scope changes. Current feature gaps are tracked there and summarized in the README.

## Verification

1. `npm run build` must pass (covers strict TypeScript and the Vite bundle).
2. `cargo test --manifest-path src-tauri/Cargo.toml` covers Steam URL validation, library validation, and theme fallback.
3. For behavior changes, run `npm run tauri dev` and manually check: wrap navigation, Add/link flow, launch + minimize + restore, re-link a missing program, theme switch (arrows/Enter and settings buttons), settings close paths, F11, and a gamepad if available.

## Gotchas

- Dev and production use different data locations. Testing with `npm run dev` or only `tsc` will not exercise persistence, dialogs, or process control.
- `data/library.json` is the dev database. The separate production seed in `data/seed-library.json` is embedded at compile time and changes only on rebuild.
- Malformed `library.json` surfaces an error instead of being auto-repaired; missing files are seeded automatically. Writes are direct (not atomic), so avoid killing the app mid-save.
- The window starts fullscreen at 1920×1080 (minimum 960×540). Launcher restore behavior depends on the saved fullscreen flag at launch time.
- Native picker and launch behavior varies by OS. Keep target validation and launching inside `src-tauri/src/platform/`; validate each native build and dialog on its own runner before claiming support.
- If a new `invoke` fails with a permission error, check `src-tauri/capabilities/default.json` before changing the command.

## Agent skills

### Issue tracker

GitHub Issues in `vnt87/G-Spot`, accessed with the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Default labels: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.
