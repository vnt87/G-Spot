# G-Spot GPUI edition — project context

This is the **GPUI frontend** in `gpui-app/`. The Tauri + React app in the repository root is the other edition; see the root `README.md` and `AGENTS.md` for it. **The two editions must stay at feature parity**: every user-visible change (features, UI, copy in both languages, themes, input map, fixes) is made in both, and both are built and deployed (`npm run build:all`). Both editions share one library format, one `state.json` and the same data folders.

G-Spot is a couch-first Windows game launcher: a fullscreen TV-style shelf of games that links local `.exe` / `.lnk` programs (or safe `steam://` URLs), launches them, minimizes itself while the game runs, and restores when the game exits. Navigation is keyboard- and gamepad-first; pointer input is optional. Themes: **Night** (default), **Physical** (`skeu`) and **Famicom**.

## Stack

- One native Rust app, edition 2024, Windows-only. No webview, Node, or Tauri. Separate crate: `gpui-app/Cargo.toml` (package `g-spot-gpui`, binary `g-spot-gpui`).
- **UI:** [GPUI](https://github.com/zed-industries/zed), pinned by git revision in `Cargo.toml`. `gpui_platform::application()` starts the app.
- **Windows APIs:** the `windows` crate (XInput polling, `ShellExecuteExW`, process handles, power wake lock, system animation setting) and `winreg` (Steam/GOG/Epic discovery, uninstall entries).
- **Network and media:** `ureq` (native TLS) for SteamGridDB and Steam CDN artwork, `image` for 600×900 JPEG covers, `rodio` with `symphonia-mp3` for audio. `embed-resource` puts the Tauri app's `src-tauri/icons/icon.ico` in the executable via `app.rc`.
- **No C compiler is assumed to work** on the dev machine; avoid crates that compile C (for example `ring`, `minimp3`).

## Commands

Run from the repository root (or `cd gpui-app` and drop `--manifest-path`):

```powershell
cargo run --manifest-path gpui-app/Cargo.toml        # debug app; uses the repo's data/ folder
cargo build --release --manifest-path gpui-app/Cargo.toml
cargo test --manifest-path gpui-app/Cargo.toml
cargo test --manifest-path gpui-app/Cargo.toml -- --ignored live_   # reads this PC's launchers, hits the network
cargo fmt --manifest-path gpui-app/Cargo.toml --check
cargo clippy --manifest-path gpui-app/Cargo.toml
powershell -File scripts/build-gpui.ps1              # release build, deploy to %LOCALAPPDATA%\G-Spot-GPUI, desktop shortcut
```

The first build compiles GPUI and takes several minutes. Debug builds read and write the repo's `data/library.json` (tracked) and `data/state.json` / `data/artwork/` (gitignored), including autoscan results. Restore `data/library.json` with git before committing if a run changed it.

## Layout

```text
gpui-app/
  Cargo.toml, build.rs, app.rc   manifest, icon resource build step
  src/
    main.rs       Shelf state, screens, input → Cmd dispatch, tick loop, window setup
    ui.rs         rendering: header, hero, card row, footer hints, all dialogs
    settings.rs   settings tabs/rows, key entry, settings rendering
    game_menu.rs  the per-game menu (Select / backtick): Play, Move, Remove from G-Spot, Uninstall; each entry reuses an existing flow
    flows.rs      rearranging, cover picker, uninstall/remove, custom-games review
    extras.rs     launcher autoscan, cover loading, background artwork queue
    library.rs    Game model, library.json (v1/v2) load/save/validate, steam:// rules
    state.rs      state.json (snake_case; unknown keys preserved)
    theme.rs      Night / Physical / Famicom palettes
    gamepad.rs    XInput polling → Pad events (repeat; L3 press = mute)
    controller.rs label schemes (PlayStation/Xbox/Nintendo), battery info
    launch.rs     start programs, detect exit
    scan.rs       Steam / Epic / GOG / custom-folder discovery
    browse.rs     in-app file and folder browser screen (`Screen::Browse`), built on the shared crates/browse crate
    savesync.rs   opt-in Save sync (config, manifest download, launch hooks); logic is the shared crates/savesync crate
    uninstall.rs  uninstall plans, Epic recovery, manual removal records
    art.rs        candidates (SteamGridDB, Steam CDN), download, normalize, store
    audio.rs      embedded BGM/SFX, preferences, long-press helpers
    i18n.rs       English / Vietnamese string tables
    platform.rs   animations setting, display wake lock, clock
    tray.rs       minimize to tray: hidden window, notification icon, Home watcher (XInputGetStateEx ordinal 100)
    home.rs       Home button owner (Game Bar / Steam) and the Game Bar takeover in HKCU
    downloads.rs  Downloads screen (`Screen::Downloads`): FitGirl repacks via the bundled aria2 sidecar, silent install, shelf registration; logic is the shared crates/downloads crate, state in `downloads.json` beside `library.json`
    padmouse.rs   glue for the shared crates/padmouse (controller cursor and Alt+Tab while minimized): own 100 ms watcher thread, setting, toast language
../scripts/build-gpui.ps1        build + deploy + desktop shortcut
../data/                         shared dev library and state
```

Assets are shared with the Tauri app and embedded with `include_bytes!`: `public/audio/*.mp3`, `src/assets/source-icons/*.svg`, `src-tauri/icons/icon.ico`. Do not move them without updating `audio.rs`, `main.rs` (`Assets`) and `app.rc`.

## Data model and persistence

- `library.json`: schema v2 `{ "version": 2, "games": [...] }` (v1 loads and is rewritten as v2). `Game` models id/title/developer/blurb/exe/accent and carries every other field in `extra`, so artwork (`artwork`, `artworkCredit`) and any future fields round-trip untouched, including fields only the Tauri app writes.
- `state.json`: `last_id`, `theme` (`night`/`skeu`/`famicom`) plus everything else in `extra`: `language`, `controller_scheme`, `hide_cover_labels`, `keep_display_awake`, `always_animate`, `pad_mouse`, `discovery_setup_done` and `discovery_genres` (Discovery's first-time setup; shared with the Tauri edition), `steamgriddb_key` (never shown), `audio` (preferences; GPUI-only), `pending_epic_uninstalls`, `manually_removed_game_ids`. Unknown keys must survive a save.
- Debug builds use the repo's `data/` folder. Release builds use `%APPDATA%\com.dmote.launcher\`, the same folder as the Tauri app.
- `artwork/<game-id>.jpg`: managed covers normalized to 600×900. Downloads come only from allow-listed HTTPS hosts (`*.steamgriddb.com`, `*.steamstatic.com`), including across redirects, capped at 12 MiB before decoding.
- Saving is whole-library: `Shelf::persist` merges hidden GOG DLC records from the file back in, validates, then writes pretty JSON with a trailing newline. Writes are not atomic.
- `ready` is computed on demand: a safe `steam://` URL, or an existing `.exe`/`.lnk` file.

### Invariants — preserve these

- IDs: 1–64 chars, ASCII alphanumeric or `-`, unique. Title required ≤80; developer ≤80; blurb ≤180. Accent exactly `#RRGGBB`, stored uppercase.
- Executable: blank (unlinked), a safe `steam://` URL (ASCII alphanumerics and `: / _ - % .` only), or a path ending in `.exe` / `.lnk`. Never broaden this.
- `.exe` launches directly with its own directory as cwd; `.lnk` and Steam URLs go through `ShellExecuteExW`. Steam URLs are fire-and-forget, so the launcher stays minimized for them.
- Launch flow: minimize, pause audio, wait on the process in a background thread, then activate the window, restore fullscreen only if it was fullscreen before, resume audio. The gamepad is ignored while a game runs or the window is inactive.
- All library mutation happens on the main thread. Blocking work (scans, HTTP, decoding, uninstallers) runs on the background executor and reports back via `cx.spawn` + `this.update`.
- Uninstall order: GOG registry, Steam `steam://uninstall/<id>`, Epic manifest `Uninstaller.exe`, matching Windows uninstall entry. GOG plans always get `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`. The shelf entry (and captured GOG DLC records) is removed only after the game is verified gone. Epic uses a pending marker in `state.json` that startup reconciles.

## Frontend behaviour

- `Cmd` is the single input vocabulary. `Shelf::on_key` and `Shelf::handle_pad` map into it, then `Shelf::command` routes to the active `Screen` (Shelf, Settings, Exit, Controller, Reorder, Cover, Manage, Custom). Keep every action reachable from both keyboard and gamepad.
- The selection index runs over `games` plus an implicit Add card at `games.len()`; left/right wrap. The card row is a window centred on the selection, sized from the viewport width (`ui::cards_per_side`, at least 7 cards) so it reaches both window edges, with the outermost card clipped. Clicking a non-focused card only selects; clicking the focused card activates it. Activating an unlinked or missing game opens the program picker to link it.
- Covers are held as in-memory `gpui::Image`s so a replaced file is never shown stale. The selected cover is reused as a dimmed backdrop with a left-dark scrim.
- Automatic covers: new, scanned and custom-added games are queued one at a time (SteamGridDB when a key is set, Steam CDN for Steam links). Existing covers are never overwritten automatically. The cover picker (C / Y) lists candidates with thumbnails; X / Delete removes a cover.
- The card shuffle is skipped when Windows has "Show animations" off unless "Always animate" is on.
- Settings has five tabs (General, Audio, Controls, Library, Save sync) over rows 0–10 and 13–19, plus Done. Row 19 is Git sync (Pull, Push, Abort rebase while a rebase is stuck), which calls the shared crate's `git` module (ADR 0002) (`settings::TABS` mirrors the Tauri app's `settingsNavigation.ts`). The API key field takes typed text, Ctrl+V paste, Backspace and Enter.
- The custom-games review has an "Ignore selected" button that stores the selected programs (`id`, `title`, `exe`) in the shared `ignored_programs` list in `state.json`, so they are never offered again. Settings > Library > Ignored programs (row 11, `Screen::Ignored`) lists them and restores one on Enter/A.
- Startup order: reconcile pending Epic uninstalls, load library/state, queue Steam covers, launcher autoscan, then the custom-games review (`<drive>:\Games`).
- Exit (Esc / B) offers Cancel, Minimize to tray and Quit. Minimize to tray hides the window (`ShowWindow SW_HIDE`) and adds a notification icon; `Shelf::tick` pauses while hidden. Tray click, its menu, or a Home press restores it. `tray::quit` removes the icon before `cx.quit()`.
- Settings > General shows a Home button row only while Steam or Game Bar owns Home (or the takeover is on). The takeover writes `HKCU\Software\Microsoft\GameBar\UseNexusForGameBarEnabled` = 0 and stores the old value (-1 when absent) in `state.json` as `gamebar_home_original`, which the Tauri edition also reads.
- Settings > General > Controller cursor (row 22, `pad_mouse` in `state.json`, shared with the Tauri edition) turns on the shared `crates/padmouse` mode: while the window is minimized or hidden to the tray and no tracked game runs, the right stick moves the cursor, A/B click, the left stick scrolls and holding Select opens Alt+Tab. `padmouse.rs` runs its own thread because the UI tick may not run for a hidden window. Home also restores a plain-minimized window unless a tracked game is running (see ADR 0003).
- Downloads (`D` toggles it, the header Downloads button with an active-count badge, or Settings > General row 23). A Discovery game with a FitGirl magnet shows **Download** in its open menu instead of the FitGirl search. `downloads::start_polling` is one detached `cx.spawn` loop (not a second tick): each round (aria2 spawn, RPC, queue update) runs on the background executor and is delivered with `this.update`; installers run detached per finished download. Up/Down move cards, Left/Right move the card's controls, Enter/A press, Esc/B/Start close, and there is no hold-to-repeat (`Gamepad::repeat_movement` is off there). Games install to `<drive>:\Games\<Game>`; the exe is picked by heuristic and can be re-picked. The aria2 child is killed from `cx.on_app_quit`; a force-killed app leaves it running until the next launch.
- Errors become a 4.2 s toast, localized when a Vietnamese translation exists.

### Input map

| Context | Keyboard | Gamepad (XInput) |
| --- | --- | --- |
| Shelf | PgUp/PgDn (gamepad LB/RB) switch Local/Discovery (Ctrl+Shift+D also toggles; Discovery is browse-only), backtick (gamepad Select) opens the game menu, S Save sync (gamepad R3), ←/→ move, Enter activate/link, ↑ rearrange, `,` settings, C cover art, I controller info (pad connected), M mute music, F11 fullscreen, Esc/Backspace exit | D-pad or left stick move, A activate, Up rearrange, Start settings, Y cover art, X controller info, L3 mute music, B exit |
| Game menu | Up/Down choose, Enter confirm, Esc/backtick close | D-pad choose, A confirm, B/Select close |
| Rearranging | ←/→ move gap, ↓/Enter drop, Esc cancel | D-pad/stick, Down or A drop, B cancel |
| Settings | PgUp/PgDn tabs, ↑/↓ rows, ←/→ choose, Enter/Space toggle, Esc close | LB/RB tabs, D-pad rows/choose, A toggle, X controller info, B/Start close |
| Cover picker | Arrows browse, Enter apply, S search by name, Delete remove, Esc/C back | D-pad/stick browse, A apply, RB search by name, X remove, B/Y back |
| Cover search (on-screen keyboard) | Type, Enter search, Backspace delete, Ctrl+V paste, Esc close | D-pad move, A type key, X delete, RB search, B/Y close |
| Manage (uninstall/remove) | ←/→ choose, Enter confirm, Esc cancel | D-pad left/right, A confirm, B cancel |
| Exit (Cancel / Minimize to tray / Quit), controller info, custom review | arrows, Enter/Space, Esc | D-pad, A, B |

Movement keys support hold-to-repeat (380 ms initial delay, then 160 ms). Button labels follow the controller scheme setting (PlayStation default). There is one poll loop (`Shelf::tick`, 16 ms); do not add a second.

## Conventions

- Colours come from `theme::Palette`; avoid inline colours except per-game accents and derived ink (`ui::ink_for`).
- Rust follows `rustfmt`. User-facing strings are sentence case and live in `i18n.rs`; add both languages (a test enforces key parity).
- `gpui-app/target/` is build output; `data/state.json` and `data/artwork/` are user state and gitignored.

## Verification

1. `cargo test --manifest-path gpui-app/Cargo.toml` passes.
2. `cargo build --release --manifest-path gpui-app/Cargo.toml` succeeds.
3. For behaviour changes, run the debug app and check wrap navigation, Add/link, launch + minimize + restore, themes, settings tabs and key entry, cover picker, rearranging, uninstall/remove, F11 and a gamepad if available. Restore `data/library.json` afterwards.

## Gotchas

- GPUI is pinned to a git revision; upgrading it can change APIs. Upgrade deliberately and rebuild.
- `scan.rs` and `uninstall.rs` each carry a small copy of the registry helpers; keep them in sync until they are merged.
- Both editions write the same `state.json`. The Tauri app rewrites it from a fixed set of fields, so it drops the GPUI-only `audio` key; the GPUI edition then falls back to default audio preferences. Every other key is shared and survives.
