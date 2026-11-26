# Stop BGM on game launch and detect new-format Epic installs

## Intent

Two reported bugs:

1. Launcher background music sometimes keeps playing after a game starts.
2. Games installed with the current Epic Games Launcher are never found by autoscan or the Settings scan, while GOG games are found.

Both are fixes to existing behavior, not new features.

## Goals

- Music stops before a game is launched and stays stopped while the game is running or the launcher is minimized by the launch.
- Music resumes automatically when the launcher is restored after a tracked game exits, or when the user restores the window after a fire-and-forget launch (`steam://` URL).
- Epic installs recorded by the current launcher (`com.epicgames.eglv2`) appear in scan results with usable titles and working executable links.
- Legacy Epic `.item` manifests continue to be scanned.

## Non-goals

- Changing audio preferences, themes, or the Settings UI.
- Changing GOG/Steam discovery, the launch contract, or uninstall behavior.
- Importing the whole Epic catalog; only locally installed records are scanned.

## Constraints

- Windows-only Rust/Tauri backend; frontend is React/TypeScript with strict settings.
- Existing Tauri IPC shapes should stay unchanged where possible. `core:default` already covers event listening.
- Executables must still resolve to an existing `.exe` before a game is considered launchable.
- IDs must remain 1–64 ASCII alphanumeric/hyphen characters and stable across rescans.
- No new dependencies.

## Approaches considered

- **BGM:** (a) pause only in the React activation handler — smallest, but music never resumes on game exit; (b) emit Rust launch/exit events and pause/resume in React — explicit lifecycle, works for tracked processes and fire-and-forget Steam links; (c) pause on DOM window blur/focus — no Rust change but also pauses for unrelated focus loss. Picked (b).
- **Epic:** (a) read the new `installations.jsonl` record alongside legacy `.item` manifests; (b) scan install folders for executables; (c) only legacy manifests. Picked (a): (b) produces false positives and poor titles, (c) is the current broken behavior.

## Design

### BGM lifecycle

- `launch_game` emits `game-launched` before starting the program and `game-exited` at the end of the process-wait thread. Fire-and-forget launches emit only `game-launched` because the launcher intentionally stays minimized.
- The frontend subscribes to both events in `App.tsx` via small wrappers in `shelf.ts`. On `game-launched` it pauses audio and sets a suspended flag; on `game-exited` it clears the flag and re-syncs BGM to the current theme/preferences.
- `audio.ts` gains an explicit suspended state: `syncBgm` pauses and returns while suspended, so preference/theme changes and `visibilitychange` cannot restart music mid-game. A resume helper clears the flag and re-syncs.
- A window-focus handler clears suspension after a fire-and-forget launch so restoring the launcher manually resumes music. It waits briefly and requires the window to have focus, avoiding the minimize race.
- The existing 4.2 s error toast and launch/minimize/restore flow are unchanged.

### Epic discovery

- Locate the new launcher's data directory from `HKCU\SOFTWARE\Epic Games\EpicGamesLauncher` value `AppDataPath`, falling back to `%LOCALAPPDATA%\com.epicgames.eglv2`.
- Read `installations.jsonl` line by line (newline-delimited JSON). Use the last record for each `installationId` so install-progress updates settle on the final state. Require `installationId`, `dir`, and `launchExecutable`; resolve the executable with the existing `clean_executable` helper and skip records without a usable `.exe`.
- Build a title lookup from `cache/prod/account/*/library-cache.json`: `items[].appId.namespaceId` + `appId.itemId` maps to `items[].title`. Match installation `namespace` + `itemId`; fall back to a cleaned executable filename.
- Emit stable IDs of the form `epic-<installationId lowercased>`, using the existing normalization and length rules. Existing `existing_ids` / `existing_links` deduplication still applies, so manually linked games are not duplicated.
- Skip records tagged as DLC/add-ons if such tags are present. Legacy `.item` scanning remains unchanged, including its `bIsApplication: false` filter.
- Keep the discovery logic in pure helpers where practical so unit tests can cover JSONL parsing, title lookup, and ID stability without real Epic installs.

### Files touched

- `src-tauri/src/lib.rs` — launch events, Epic v2 helpers, unit tests.
- `src/audio.ts` — suspended state and resume helper.
- `src/shelf.ts` — event subscription wrappers.
- `src/App.tsx` — subscribe to launch/exit events, focus-based resume for fire-and-forget launches.
- `docs/superpowers/specs/2026-11-26-bgm-epic-detection-design.md` — this document.

## Left to the builder

- Exact Rust event payloads (`()` is sufficient) and helper signatures.
- Exact debounce delay for focus-based resume (a few hundred milliseconds) and test fixture contents.
- Verify with `npm run build`, `cargo test --manifest-path src-tauri/Cargo.toml`, and a manual `npm run tauri dev` scan if the desktop toolchain is available.
