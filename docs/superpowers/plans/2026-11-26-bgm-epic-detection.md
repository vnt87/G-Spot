# BGM launch lifecycle and Epic v2 detection Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Stop launcher music when a game starts and discover games installed by the current Epic launcher (`installations.jsonl`), in addition to legacy `.item` manifests.

**Architecture:** Rust emits launch/exit events around `launch_game`; React suspends audio on launch, resumes on exit (or on window focus after a fire-and-forget Steam launch). The Epic scanner gains a second reader for newline-delimited `installations.jsonl` with titles looked up in the launcher's account `library-cache.json`, reusing existing ID/dedup/executable validation.

**Tech Stack:** Tauri 2 / Rust 2024 (`serde_json`, `winreg`, `tauri::Emitter`), React 19 + TypeScript ~6, no new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-26-bgm-epic-detection-design.md`

## Global Constraints

- Windows-only native code; keep the existing Tauri command contract and IPC permissions (`core:default` already includes event listen).
- IDs: 1–64 chars, ASCII alphanumeric or `-`, unique; use `stable_scan_id("epic", installation_id)`.
- Executable links must remain blank, safe `steam://` URLs, or existing `.exe`/`.lnk` paths; for Epic v2 require a resolved existing `.exe`.
- No new dependencies; strict TypeScript with `noUnusedLocals`/`noUnusedParameters`; Rust follows `rustfmt`.
- Preserve existing minimize/wait/restore behavior and all error toasts.

## Review Focus

- **Repeated installation records for the same `installationId`** (progress updates) → Task 2 test `epic_v2_installations_keeps_latest_record_per_id`.
- **DLC/add-on records and records without an executable** → Task 2 test `epic_v2_installations_skips_dlc_and_missing_exe`.
- **Title lookup keyed by namespace + item ID, with a usable fallback** → Task 2 tests `epic_v2_titles_match_namespace_and_item_id` and `title_from_executable_falls_back`.
- **Audio stays suspended when theme/preferences change or the document becomes visible during a game** → Task 1 code step adds the suspension guard in `syncBgm`; verified by Task 1 manual check after launch.
- **Fire-and-forget `steam://` launch leaves the launcher minimized with no exit event** → Task 1 manual check: launch a Steam game, confirm silence while minimized and resumption after restoring the window.

---

### Task 1: BGM launch lifecycle

**Files:**
- Modify: `src/audio.ts`
- Modify: `src/shelf.ts`
- Modify: `src/App.tsx`
- Modify: `src-tauri/src/lib.rs:1950-2001`

**Interfaces:**
- Consumes: existing `syncBgm(theme, preferences)`, `pauseThemeAudio()`, `launchGame(id)`, `isDesktop()`.
- Produces:
  - `resumeThemeAudio(theme: ThemeName, preferences: AudioPreferences): void`
  - `onGameLaunched(handler: (event: { tracked: boolean }) => void): Promise<() => void>`
  - `onGameExited(handler: () => void): Promise<() => void>`
  - Rust event names `game-launched` (payload `{ tracked: boolean }`) and `game-exited` (no payload).

- [ ] **Step 1: Add failing frontend usages**

In `src/App.tsx`, import `resumeThemeAudio` from `./audio`, import `onGameLaunched`/`onGameExited` from `./shelf`, and add one `useEffect` that subscribes to both events (subscriptions cleanup on unmount; do not add a second input/gamepad loop). The handlers must be no-ops in browser preview. Do not implement the new APIs yet.

Run: `npx tsc --noEmit`
Expected: FAIL with missing export errors for `resumeThemeAudio`, `onGameLaunched`, `onGameExited`.

- [ ] **Step 2: Implement audio suspension in `src/audio.ts`**

Add a module-level `audioSuspended` flag. Change `pauseThemeAudio()` to set it to `true` before pausing `bgm` and `sfx`. Add `resumeThemeAudio(theme, preferences)` which clears the flag and calls `syncBgm(theme, preferences)`. In `syncBgm`, after `getBgm()` succeeds, pause and return while suspended (track state may be refreshed by the resume call). In `playSwitchSfx`, skip when suspended.

Run: `npx tsc --noEmit`
Expected: still FAIL only on the missing shelf wrappers.

- [ ] **Step 3: Implement event wrappers in `src/shelf.ts`**

Use `listen` from `@tauri-apps/api/event`. Return a no-op unlisten function when `!isDesktop()`. `onGameLaunched` passes `{ tracked: boolean }` through to the handler; `onGameExited` ignores the empty payload.

Run: `npx tsc --noEmit`
Expected: PASS.

- [ ] **Step 4: Emit events from `launch_game`**

Add `use tauri::Emitter;` and a small serializable struct with a `tracked: bool` field. Emit `game-launched` after `start_program(exe)?` succeeds and before minimizing, with `tracked = tracked.is_some()`. In the spawned wait thread, emit `game-exited` after the window is restored. For `tracked == None`, return after minimizing (no exit event). Ignore emit errors.

Run: `cargo test --manifest-path src-tauri/Cargo.toml`
Expected: PASS (compiles; no behavior test for events).

- [ ] **Step 5: Wire React handlers and focus recovery**

In the effect from Step 1: on `game-launched`, call `pauseThemeAudio()` and record `tracked` in a ref. On `game-exited`, clear the ref and call `resumeThemeAudio(themeRef.current, audioPreferencesRef.current)`. Add a `window.addEventListener("focus", ...)` handler that, only for a prior `tracked === false` launch, waits a few hundred milliseconds, checks `document.hasFocus()`, then resumes and clears the ref. Remove listeners on cleanup.

Run: `npm run build`
Expected: PASS.

- [ ] **Step 6: Manual check**

Run: `npm run tauri dev`; launch a linked `.exe`, confirm music stops before the game appears and resumes after the launcher returns. Launch a safe `steam://` game, confirm music stays stopped while minimized and resumes after manually restoring the launcher. Confirm a theme/preference change while suspended cannot restart music.

- [ ] **Step 7: Commit**

```bash
git add src/audio.ts src/shelf.ts src/App.tsx src-tauri/src/lib.rs
git commit -m "fix: pause launcher music while games run"
```

---

### Task 2: Epic v2 installed-games discovery

**Files:**
- Modify: `src-tauri/src/lib.rs` (helpers near `scan_epic` at lines 335-425; `#[cfg(test)] mod tests` at 2229+)

**Interfaces:**
- Consumes: `stable_scan_id`, `scan_candidate`, `clean_executable`, `ScannedGame`, existing `scan_epic`.
- Produces (all private to `lib.rs`):
  - `fn epic_v2_installations(text: &str) -> Vec<EpicV2Installation>`
  - `fn epic_v2_titles(text: &str) -> HashMap<String, String>` with keys `"namespace|itemId"`
  - `fn title_from_executable(exe: &str) -> String`
  - `fn epic_v2_data_root() -> Option<PathBuf>`
  - `fn scan_epic_v2(existing_ids: &HashSet<String>, existing_links: &HashSet<String>, found: &mut Vec<ScannedGame>)`
  - `struct EpicV2Installation` with fields `installation_id`, `dir`, `launch_executable`, `namespace`, `item_id`, `tags` (all `Option<String>` except `tags: Option<serde_json::Value>`).

- [ ] **Step 1: Write failing Rust tests**

Add to `mod tests`:

```rust
#[test]
fn epic_v2_installations_keeps_latest_record_per_id() {
    let text = concat!(
        r#"{"installationId":"AAA","dir":"C:\\Games\\One","launchExecutable":"old.exe","namespace":"ns","itemId":"a"}"#, "\n",
        r#"{"installationId":"AAA","dir":"C:\\Games\\One","launchExecutable":"new.exe","namespace":"ns","itemId":"a"}"#, "\n",
    );
    let found = epic_v2_installations(text);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].launch_executable.as_deref(), Some("new.exe"));
}

#[test]
fn epic_v2_installations_skips_dlc_and_missing_exe() {
    let text = concat!(
        r#"{"installationId":"DLC","dir":"C:\\Games\\One","launchExecutable":"dlc.exe","namespace":"ns","itemId":"x","tags":["dlc"]}"#, "\n",
        r#"{"installationId":"NOEXE","dir":"C:\\Games\\Two","launchExecutable":"","namespace":"ns","itemId":"y"}"#, "\n",
    );
    assert!(epic_v2_installations(text).is_empty());
}

#[test]
fn epic_v2_titles_match_namespace_and_item_id() {
    let text = r#"{"items":[{"appId":{"namespaceId":"ns","itemId":"a"},"title":"Real Title"},{"appId":{"namespaceId":"other","itemId":"a"},"title":"Wrong Title"}]}"#;
    let titles = epic_v2_titles(text);
    assert_eq!(titles.get("ns|a").map(String::as_str), Some("Real Title"));
    assert_eq!(titles.get("other|a").map(String::as_str), Some("Wrong Title"));
}

#[test]
fn title_from_executable_falls_back() {
    assert_eq!(title_from_executable(r"C:\Games\BadNorth\BadNorth.exe"), "BadNorth");
}
```

Run: `cargo test --manifest-path src-tauri/Cargo.toml epic_v2`
Expected: FAIL to compile with unresolved helper names.

- [ ] **Step 2: Implement pure helpers**

Implement `EpicV2Installation`, `epic_v2_installations`, `epic_v2_titles`, and `title_from_executable` in `lib.rs`. `epic_v2_installations` parses each non-empty line with `serde_json::from_str::<Value>`, keeps objects with `installationId` and non-blank `dir`, skips records whose `tags` array contains a case-insensitive `dlc` or `addon`, and replaces earlier records with the same `installationId` while preserving first-seen order. `epic_v2_titles` reads `items[].appId.namespaceId`, `items[].appId.itemId`, and `title` from the library cache JSON. `title_from_executable` returns the file stem with `[._-]` collapsed to spaces.

Run: `cargo test --manifest-path src-tauri/Cargo.toml epic_v2`
Expected: PASS (four tests).

- [ ] **Step 3: Implement filesystem scan and wire it in**

Implement `epic_v2_data_root()` by reading `AppDataPath` from `HKCU\SOFTWARE\Epic Games\EpicGamesLauncher` via `winreg`, falling back to `LOCALAPPDATA\com.epicgames.eglv2`. Implement `scan_epic_v2()`: read `<root>\installations.jsonl`; build title maps from every `<root>\cache\prod\account\*\library-cache.json`; for each installation resolve the exe via `clean_executable(launch_executable, dir)`, skip empty paths, pick the title from `namespace|itemId` or `title_from_executable`, and call `scan_candidate` with `stable_scan_id("epic", installation_id)`. Call `scan_epic_v2` from `scan_epic` after the legacy `.item` loop. Do not broaden existing ID/link dedup.

Run: `cargo test --manifest-path src-tauri/Cargo.toml`
Expected: PASS (all tests).

- [ ] **Step 4: Manual check**

Run: `npm run tauri dev`, trigger the Settings scan, and confirm the locally installed Epic games (e.g. Celeste, Bad North Jotunn Edition) appear with real titles and launchable paths, with no duplicates on a second scan. Existing GOG detections must remain unchanged.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/lib.rs
git commit -m "fix: detect games installed by current Epic launcher"
```

---

### Final verification

- [ ] `npm run build` passes.
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml` passes.
- [ ] Update `ROADMAP.md` only if these fixes change the documented milestone scope (expected: no change).
