# Save Sync Git Buttons Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let a user whose Save sync folder is a local clone of a private Git repository (for example on GitHub) pull and push it from Settings, so savegame snapshots gain version history and travel through git without a terminal.

**Architecture:** G-Spot runs the user's installed `git` as a subprocess with fixed arguments, no shell, in the configured sync folder. Authentication stays entirely with git (on Windows, Git Credential Manager); G-Spot never sees, stores or prompts for a token. The `Transport` trait and the sync engine are untouched: the folder is still the only transport, git just moves that folder. Two manual buttons (Pull, Push) in the Save sync Settings tab; no automatic git on launch or exit in this plan.

**Tech Stack:** Rust `std::process::Command` in the existing `gspot-savesync` crate (no new dependencies, no Tokio, no HTTP), Tauri commands in `src-tauri/src/savesync.rs`, React/TypeScript Settings rows, CSS, `node:test`.

**Spec:** none separate; the design is in this plan and in `docs/adr/0002-git-assisted-save-sync.md` (Task 1).

## Global Constraints

- Opt-in and off unless the sync folder is a git work tree with a remote named `origin`. Nothing changes for users who do not use git.
- Never invoke a shell. Arguments are fixed literals, except the commit message, which is one argv element after `-m` and built from the validated device name.
- Never embed or log credentials. Strip `user:token@` from any URL in captured output before it reaches the frontend or a log.
- Never block a game launch. Git actions are manual and run on a blocking worker thread; a timeout (60 s) kills the child.
- Non-interactive: set `GIT_TERMINAL_PROMPT=0` and `GCM_INTERACTIVE=never` so a missing login fails fast with a clear message instead of hanging on a hidden prompt.
- Windows: spawn with `CREATE_NO_WINDOW` so no console flashes. Linux and macOS use the same code path without the flag; Save sync itself is still Windows-only, so the buttons stay disabled elsewhere.
- Serialize with the existing `SYNC_LOCK` so git never runs while a snapshot is being written or restored, and refuse while a tracked game is running (same rule as Sync now).
- Keep every action reachable by keyboard and gamepad; localize all strings in English and Vietnamese; respect strict TypeScript and `rustfmt`.
- Do not write into the user's repository except through git itself (no `.gitignore` edits). Exclude G-Spot's `*.part` temp files with a pathspec instead.

## Review Focus

- Credential leakage in captured stderr/stdout (remote URLs with tokens).
- Hung or interactive git (credential prompt, network stall) → timeout kills the child and reports it.
- Rebase conflict leaves the repo mid-rebase → status reports it, Abort is offered, and Push refuses until resolved.
- Rejected push (remote moved) → clear "Pull first" message, no force push, ever.
- `git add -A` scope: only the sync folder, never `*.part`, never outside the folder.
- Folder is a subfolder of a larger repo, a repo with no `origin`, a detached HEAD, or no commits yet.
- Git missing from `PATH` → buttons disabled with a reason, not an error toast storm.
- Concurrency with Sync now, retry queue and manifest refresh.

---

### Task 1: Amend the decision record

**Files:**
- Create: `docs/adr/0002-git-assisted-save-sync.md`
- Modify: `docs/adr/0001-opt-in-folder-save-sync.md`
- Modify: `docs/superpowers/specs/2026-11-29-savegame-sync-design.md`
- Modify: `ROADMAP.md`
- Modify: `README.md`
- Modify: `GLOSSARY.md`

- [ ] **Step 1: Write ADR 0002**

Status accepted, "amends 0001". Context: users want version history and cross-network sync without a NAS; a git repo as the sync folder already works manually. Decision: G-Spot may run the user's own `git` against the sync folder on explicit button presses. It adds no accounts, OAuth, tokens, hosted backend or sync networking code of its own; the network access is performed by git under the user's existing credentials. Reword the 0001 sentence "G-Spot contains no accounts, OAuth, hosted backend or sync networking" to say the app contains none of its own, and that it may invoke the user's git. Consequences: saves live unencrypted on the git host (still no encryption at rest); history only grows, retention deletes do not shrink the repo; GitHub rejects files over 100 MB and discourages repos over 1 GB; no automatic push, no force push; Git Credential Manager must already be authenticated.

- [ ] **Step 2: Cross-reference**

Add "Amended by 0002" to the 0001 status line, update the non-goals wording in the design spec and `ROADMAP.md` (line about "a mandatory cloud service") and the README Save sync paragraph, and add a `GLOSSARY.md` entry for "Git-assisted sync".

- [ ] **Step 3: Verify**

Run: `git diff --stat`
Expected: docs only.

### Task 2: Git runner in the savesync crate

**Files:**
- Create: `crates/savesync/src/git.rs`
- Modify: `crates/savesync/src/lib.rs`
- Test: `crates/savesync/src/git.rs` (unit tests, real `git` in temp dirs)

**Interfaces:**
- `pub struct GitStatus { available: bool, is_repo: bool, has_origin: bool, branch: Option<String>, dirty: bool, ahead: u32, behind: u32, rebasing: bool, reason: Option<String> }` (serde camelCase). `ahead`/`behind` are from local refs only; no fetch on status.
- `pub fn status(folder: &Path) -> GitStatus` (never errors; fills `reason`).
- `pub fn pull(folder: &Path, timeout: Duration) -> Result<GitOutcome>`: `git pull --rebase --autostash` is **not** used; run `git pull --rebase` and fail if the tree is dirty with a clear message.
- `pub fn push(folder: &Path, message: &str, timeout: Duration) -> Result<GitOutcome>`: `git add -A -- . :(exclude)*.part`, then `git commit -m <message>` only if the index has staged changes, then `git push`. Stops at the first failure and reports which step failed.
- `pub fn abort_rebase(folder: &Path, timeout: Duration) -> Result<GitOutcome>`: `git rebase --abort`.
- `pub struct GitOutcome { steps: Vec<GitStep>, summary: String }`, `GitStep { command: String, ok: bool, output: String }` with `output` redacted and capped at 4 KiB.
- Internal `run_git(folder, args, timeout)` builds the `Command` (no shell, `current_dir(folder)`, env above, `CREATE_NO_WINDOW` on Windows), reads stdout/stderr on threads, polls with the timeout, kills on expiry.
- `fn redact(text: &str) -> String` removes `scheme://user[:pass]@` credentials.

- [ ] **Step 1: Write failing tests**

Tests (skip with a printed note if `git --version` fails): `redact` strips tokens; `status` on a non-repo, repo without origin, clean repo, dirty repo, detached HEAD and mid-rebase; two-PC simulation with a bare repo and two clones where PC A pushes a snapshot-shaped file and PC B pulls it; push with nothing to commit succeeds as "nothing to push"; `*.part` is never staged; rejected push (remote moved) returns a "pull first" outcome and never uses `--force`; rebase conflict is detected and `abort_rebase` restores a clean state; a command that exceeds the timeout is killed (use a tiny timeout against `git` with a stalled helper or a mocked runner seam).

- [ ] **Step 2: Verify RED**

Run: `cargo test --manifest-path crates/savesync/Cargo.toml git::`
Expected: fails to compile or fails because the module does not exist.

- [ ] **Step 3: Implement**

Add the module and export it from `lib.rs`. Update the crate doc comment to say the crate has no network code of its own and that `git` is spawned only on explicit calls. Keep process spawning behind one `run_git` seam so tests can drive timeout and output paths.

- [ ] **Step 4: Verify GREEN**

Run: `cargo test --manifest-path crates/savesync/Cargo.toml`; `cargo fmt --manifest-path crates/savesync/Cargo.toml -- --check`; `cargo clippy --manifest-path crates/savesync/Cargo.toml -- -D warnings`
Expected: all pass, including the existing decision-table and two-device tests.

### Task 3: Tauri commands

**Files:**
- Modify: `src-tauri/src/savesync.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `AGENTS.md`

**Interfaces:**
- `savesync_git_status` → `GitStatus` (cheap, no network).
- `savesync_git_pull`, `savesync_git_push`, `savesync_git_abort_rebase` → `GitOutcome`.
- All four resolve the folder from `SyncConfig` (`Choose a sync folder first.` when absent), take `SYNC_LOCK`, run on `spawn_blocking` through the existing `blocking` helper, and refuse when a tracked game process is running. Push builds its commit message as `G-Spot save sync from <deviceName>`.
- Register all four in the `invoke_handler` list next to the other `savesync::` commands. No change to `capabilities/default.json` (spawning happens in Rust, not through a Tauri plugin).

- [ ] **Step 1: Add failing tests** for the pure helpers (message building, refusal while a game runs) in `src-tauri/src/savesync.rs`.
- [ ] **Step 2: Verify RED:** `cargo test --manifest-path src-tauri/Cargo.toml savesync`
- [ ] **Step 3: Implement** the commands and register them; add the four rows to the AGENTS.md command table.
- [ ] **Step 4: Verify GREEN:** `cargo test --manifest-path src-tauri/Cargo.toml`; `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check`.

### Task 4: Frontend bridge and Settings UI

**Files:**
- Modify: `src/saveSync.ts`
- Modify: `src/shelf.ts` (browser-preview stubs: report `available: false`)
- Modify: `src/Settings.tsx`
- Modify: `src/settingsNavigation.ts`
- Modify: `src/App.tsx`
- Modify: `src/App.css`
- Modify: `src/i18n.ts`
- Test: `tests/settingsNavigation.test.mjs`, `tests/i18n.test.mjs`

**Interfaces:**
- `saveSync.ts`: `GitStatus`, `GitOutcome` types and wrappers `gitStatus()`, `gitPull()`, `gitPush()`, `gitAbortRebase()`.
- `SETTINGS_TABS` savesync rows become `[13, 14, 15, 16, 17, 18, 19]`. Row 19 is "Git sync": a status line (`Ready`, `Git not found`, `Folder is not a git repository`, `No origin remote`, `Rebase in progress`, ahead/behind counts) and a button group **Pull**, **Push**, and **Abort rebase** (rendered only while `rebasing`). Left/right moves between the buttons, Enter/A activates, matching the theme-row pattern. Buttons are disabled with the reason as accessible description when git is unavailable or a sync is busy.
- Result dialog (reuse the existing dialog pattern, default focus on Close, Enter/Esc/Backspace/A/B close): shows the summary and each step's command and output. It replaces the 4.2 s toast for git results; plain failures before git runs still use the toast.
- Refresh `gitStatus` on opening the tab, after each action, and on window focus, never on a timer.
- Localize every string in English and Vietnamese; keep the i18n parity test green.

- [ ] **Step 1: Write failing tests**: `moveSettingsRow` reaches row 19 and stops at it; the i18n test requires the new keys in both languages.
- [ ] **Step 2: Verify RED:** `node --test tests/`
- [ ] **Step 3: Implement** bridge, row, dialog, focus handling (`rowRef` bounds and activation targets), CSS using existing tokens and theme scopes (Night, Physical, Famicom), and preview stubs.
- [ ] **Step 4: Verify GREEN:** `node --test tests/`; `npx tsc --noEmit`; `npm run build`.

### Task 5: GPUI edition parity

**Files:**
- Modify: `gpui-app/src/savesync.rs`
- Modify: `gpui-app/AGENTS.md`

- [ ] **Step 1:** Add the same Git sync row (status, Pull, Push, Abort rebase) and result panel to the GPUI Save sync tab, calling the crate's `git` module directly, with the same disabled states and reasons.
- [ ] **Step 2: Verify:** `cargo build --manifest-path gpui-app/Cargo.toml` and `cargo test --manifest-path gpui-app/Cargo.toml`; note in the commit that its screens are not exercised by hand if that remains true.

### Task 6: Docs and manual verification

**Files:**
- Modify: `AGENTS.md`, `README.md`, `ROADMAP.md`, `CHANGELOG.md`

- [ ] **Step 1: Document** the setup (private repo, clone, point the sync folder at it, authenticate git once), the limits (history growth, 100 MB per-file limit, unencrypted at rest, manual only), and the new milestone entry in `ROADMAP.md` with its release gate.
- [ ] **Step 2: Full verification:** `cargo test --manifest-path crates/savesync/Cargo.toml`, `cargo test --manifest-path src-tauri/Cargo.toml`, `npm run build`, `node --test tests/`.
- [ ] **Step 3: Manual smoke in `npm run tauri dev`** (release gate for this feature): two PCs (or two clones) against one private repo. Push from PC A, Pull on PC B, run Sync now on B and confirm saves restore; create a rejected push and confirm the "Pull first" message; force a rebase conflict and confirm Abort recovers; remove git from `PATH` and confirm the disabled state; sign out of Git Credential Manager and confirm a fast, readable failure rather than a hang; confirm no console window flashes; confirm gamepad-only operation of the row and dialog.

## Implementation Notes

Deviations from the plan as written, made during implementation:

- Git actions take their own `GIT_LOCK` (try-lock) instead of `SYNC_LOCK`, so a git command that runs for up to a minute can never delay the automatic sync around a game launch. They still refuse while any watched game runs.
- Results are shown inline under the buttons (summary plus a scrollable output block) instead of in a separate dialog. This keeps focus handling to the existing Settings row model and stays reachable by keyboard and gamepad.
- Buttons use `aria-disabled` instead of `disabled`, so a row whose action is unavailable still takes focus and explains why.
- The two-PC git tests skip themselves when git cannot talk to a local bare repository. On the development machine this happens only when the test binary runs from inside `target\debug\build\...`: git's helper shell then fails to start. The same binary copied to any other folder runs them for real, and all seven git tests passed there (two-PC push and pull, rejected push, rebase conflict and abort, refusal on local changes, `.part` exclusion). To run them unskipped, copy the test executable out of `target` and run it with `git::`.
- Fixed a latent bug found on the way: focus for Save sync rows 13-18 fell through to the Done button, whose focus handler reset the row.

## Out of Scope

- Automatic pull before launch or push after exit (a later decision; it would need the launch-never-blocks guarantee and background retry).
- Encrypting snapshots before they reach the git host.
- A native HTTP `GitHubTransport`, OAuth, or token storage.
- Pruning git history or large-file tooling (LFS).
- Resolving rebase conflicts inside G-Spot; the user resolves them with git, or aborts.
