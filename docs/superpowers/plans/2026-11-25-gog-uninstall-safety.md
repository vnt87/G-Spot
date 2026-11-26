# GOG Uninstall Safety Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Use only verified GOG quiet-uninstall behavior, preserve the uninstaller's default saved-games choice, and stop promising that every GOG uninstall has no prompts.

**Architecture:** Tighten GOG plan construction in Rust to distinguish an explicit quiet command or a recognized Inno uninstaller from an ordinary uninstall command. Keep the existing documented Inno switches, never invent a save-data switch, and make the confirmation copy disclose that game-defined prompts may remain.

**Tech Stack:** Rust, Tauri 2 commands, React 19, TypeScript, English/Vietnamese localization.

**Spec:** `docs/superpowers/specs/2026-11-25-gog-uninstall-safety-design.md`

## Global Constraints

- Do not remove or modify saved games.
- Do not add a quiet flag unless its meaning is verified for that executable.
- Do not simulate keyboard or mouse input.
- Do not add dependencies.
- Preserve existing non-GOG uninstall behavior.

## Review Focus

- A normal GOG uninstall command without a quiet declaration must not be labeled silent or receive guessed flags; test command classification and plan details.
- An explicit GOG quiet command must remain intact; test selected command and arguments.
- A recognized Inno uninstaller may receive only `/VERYSILENT`, `/SUPPRESSMSGBOXES`, and `/NORESTART`; test that no save-removal or `/TASKS` argument is added.
- Existing Inno flags must not be duplicated or removed; test case-insensitive arguments.
- The GOG confirmation must disclose that game-defined prompts may still appear; verify English/Vietnamese copy and desktop build.

---

### Task 1: Classify GOG uninstall plans conservatively

**Files:**
- Modify: `src-tauri/src/lib.rs` (`gog_uninstall_plan`, Inno command helpers, and adjacent unit tests)
- Test: Rust unit tests in `src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `UninstallPlan`, `split_uninstall_command`, and the GOG registry fields `quietUninstallString` / `uninstallCommand`.
- Produces: `gog_plan_from_commands(game: &Game, quiet: Option<(PathBuf, Vec<String>)>, normal: Option<(PathBuf, Vec<String>)>) -> Option<UninstallPlan>`. It sets `quiet` only for an explicit quiet command or a recognized Inno `unins*.exe`; ordinary commands remain interactive. Recognized Inno plans retain only the existing documented silent flags.

- [ ] **Step 1: Write failing Rust tests**

Add tests for `gog_plan_from_commands` proving:
- an ordinary uninstaller command is not classified as quiet and receives no invented flags;
- an explicit quiet command is preferred and its arguments are preserved;
- a recognized Inno uninstaller gets the three supported flags exactly once, case-insensitively;
- no plan adds `/TASKS` or a saved-game deletion argument.

- [ ] **Step 2: Run the focused tests and confirm failure**

Run: `cargo test --manifest-path src-tauri/Cargo.toml gog_uninstall`

Expected: the new classification and flag-safety tests fail against the current unconditional quiet-plan behavior.

- [ ] **Step 3: Implement conservative GOG plan classification**

In `src-tauri/src/lib.rs`, add the pure `gog_plan_from_commands` helper and call it from the registry-backed function after parsing and confirming executable paths exist. Prefer an explicit `quietUninstallString`; otherwise recognize an Inno uninstaller by its `unins*.exe` filename and apply only `inno_quiet_arguments`; otherwise retain the ordinary command and its supplied arguments with `quiet: false`. Do not add any save-data selection option.

- [ ] **Step 4: Run focused and full Rust tests**

Run: `cargo test --manifest-path src-tauri/Cargo.toml gog_uninstall`

Expected: all focused GOG tests pass.

Run: `cargo test --manifest-path src-tauri/Cargo.toml`

Expected: all Rust tests pass.

### Task 2: Make GOG prompt behavior explicit in the UI

**Files:**
- Modify: `src/i18n.ts`
- Modify: `src/App.tsx` only if the current source-specific copy needs routing adjustment

**Interfaces:**
- Consumes: `UninstallPlan.quiet` and `source === "GOG"`.
- Produces: English and Vietnamese GOG confirmation copy stating that documented silent flags/default choices are used where supported, but game-defined prompts may still appear and G-Spot does not choose to remove saved games.

- [ ] **Step 1: Update and verify the localized GOG copy**

Replace the current absolute “no prompts appear” claim with accurate English and Vietnamese wording. Keep the existing confirmation/cancel flow and do not change the uninstaller's default selection.

- [ ] **Step 2: Build and review the confirmation states**

Run: `npm run build`

Expected: TypeScript and Vite build pass. In desktop UI, verify a quiet GOG plan is not described as guaranteed prompt-free and an interactive plan remains labeled interactive.

### Task 3: Final verification

**Files:**
- Verify: `src-tauri/src/lib.rs`, `src/i18n.ts`, `src/App.tsx`

- [ ] **Step 1: Run formatting and whitespace checks**

Run: `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` and `git diff --check`

Expected: both checks pass.

- [ ] **Step 2: Verify a real GOG prompt without uninstalling**

If a safe test title is available, launch its uninstaller only far enough to inspect whether the saved-games prompt appears, then cancel before removal. Do not complete an uninstall as a test. Record that standard Inno flags cannot guarantee suppression of game-defined prompts.
