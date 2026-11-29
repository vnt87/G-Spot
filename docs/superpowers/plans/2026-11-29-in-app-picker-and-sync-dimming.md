# In-app File Picker and Save Sync Dimming Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** (1) In Settings > Save sync, grey out and skip the options that only make sense while Save sync is on. (2) Replace the native file/folder dialogs, which a gamepad cannot operate, with an in-app browser that works from keyboard, gamepad and pointer, and reuse it everywhere the app asks for a path.

## Decisions

- **Dim, don't hide.** The toggle, Sync folder and Name of this PC stay active while sync is off, because turning sync on requires a folder (hiding the folder row would deadlock the first-time setup). Size limit, Update save locations, Enable for detected games and Git sync are dimmed with `aria-disabled`, are skipped by up/down row navigation (so a gamepad never lands on a dead row), and a note explains how to enable them.
- **One picker, two modes.** `folder` mode shows directories and a "Choose this folder" action; `file` mode shows directories plus files filtered by extension (a macOS `.app` bundle counts as a file). The same component serves the sync folder, the manual save location, and Add game / re-link.
- **Backend lists, frontend renders.** Two Tauri commands (`browse_places`, `browse_directory`) list drives, known folders and directory contents. They only read directory listings: absolute paths only, no `..`, hidden and system entries skipped, capped at 3000 entries. No capability change is needed (the commands are Rust, not a plugin), and `dialog:allow-open` stays for the fallback.
- **Wiring through a registry.** `fileBrowser.ts` keeps one registered opener. Call sites ask `browseForPath(request, native)`; if the in-app browser is registered it opens, otherwise the native dialog runs (browser preview, tests). No call site needs a prop. The picker has a "System dialog" button that falls back to the native dialog for pointer users.
- **Input.** Keyboard: ↑/↓ move, Enter or → open, ← or Backspace up one level, Space choose this folder, P places (drives), Esc cancel. Gamepad: D-pad/stick move with hold-to-repeat, A open or select, B up one level (cancels at the places list), Y choose this folder, X places, LB/RB page. Button names follow the controller label scheme. While open it owns all input.
- **Scope.** Both editions. The Tauri edition got the picker and the dimming first; the GPUI edition then got the same dimming and a `Screen::Browse` picker. The listing logic and the pure row logic (what a row is, what opening it does, how the highlight moves) live in the shared `crates/browse` crate, so the two editions agree and the logic is tested once.

## Tasks

### Task 1: Directory listing backend
**Files:** Create `src-tauri/src/browse.rs`; modify `src-tauri/src/lib.rs`, `AGENTS.md`.
- [ ] Tests first for `list_dir_with`: folders before files and case-insensitive order; hidden entries skipped; file-mode extension filter (case-insensitive, `.app` directory reported as a file); folder mode lists only directories; relative and `..` paths rejected; a missing path is a clear error; `parent` is `None` at a root; entry cap sets `truncated`.
- [ ] Implement `list_dir_with`, `places` (Windows drives plus Desktop, Documents, Downloads and `<drive>:\Games`; elsewhere `/`, home folders and mounted volumes), and the two commands. Register them.
- [ ] Verify: `cargo test --manifest-path src-tauri/Cargo.toml browse`.

### Task 2: Picker component and wiring
**Files:** Create `src/fileBrowser.ts`, `src/FileBrowser.tsx`, `tests/fileBrowser.test.ts`; modify `src/saveSync.ts`, `src/shelf.ts`, `src/SaveSyncDialog.tsx`, `src/App.tsx`, `src/App.css`, `src/i18n.ts`.
- [ ] Tests first for the pure helpers (row building, selection wrap and clamp, parent and breadcrumb, key-to-intent mapping).
- [ ] Implement the registry, the component (listbox with `aria-activedescendant`, loading and error and empty states, scroll-into-view, pointer support), App state and the gamepad branch (checked before every other dialog), and make `SaveSyncDialog` ignore keys while the browser is open.
- [ ] Route `pickSaveSyncFolder` and `pickProgram` through `browseForPath`.
- [ ] English and Vietnamese strings; i18n parity test stays green.

### Task 3: Dim Save sync rows when sync is off (Tauri)
**Files:** `src/settingsNavigation.ts`, `src/Settings.tsx`, `src/GitSyncSection.tsx`, `src/App.tsx`, `src/App.css`, `src/i18n.ts`, `tests/settingsNavigation.test.ts`.
- [ ] Tests first: `moveSettingsRow` skips rows in a skip list and still moves from a skipped row.
- [ ] Add the skip list, the dimmed styling and note, disable the dependent controls, and pass `syncEnabled` to the Git section.

### Task 4: Dim Save sync rows when sync is off (GPUI)
**Files:** `gpui-app/src/settings.rs`, `gpui-app/src/savesync.rs`, `gpui-app/src/i18n.rs`.
- [ ] Skip dimmed rows in navigation, render them at reduced opacity, make activation a no-op, add the note string (key-parity count updated).

### Task 5: Verify
- [ ] `cargo test` for `src-tauri`, the savesync crate and `gpui-app`; `node --test tests/`; `npm run build`.
- [ ] Manual: open the picker from Settings > Save sync > Sync folder and from Add game; operate it with keyboard only and, when a controller is available, with the gamepad; confirm the dimmed rows are skipped with sync off.

## Out of Scope
- Creating folders, renaming or deleting files, and network shares beyond what the OS exposes as drives.
- Thumbnails, search, or a type-to-filter box.
