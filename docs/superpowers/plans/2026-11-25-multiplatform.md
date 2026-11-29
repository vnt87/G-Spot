# Cross-Platform Support and Releases Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship G-Spot for Windows x64, Linux x64, and Intel/Apple Silicon macOS, then automatically publish complete, checksummed GitHub Releases for each valid version tag.

**Architecture:** Keep the shared React/Tauri application and data model. Put native launch, process tracking, discovery, and uninstall behavior behind Rust platform modules; add Linux and macOS incrementally while preserving Windows behavior. Use native per-platform GitHub runners and publish only after every artifact build succeeds.

**Tech Stack:** Tauri 2, Rust 2024, React 19, TypeScript, GitHub Actions, GIO desktop activation, Tauri bundler.

**Spec:** [2026-11-25-multiplatform-design.md](../specs/2026-11-25-multiplatform-design.md)

## Global Constraints

- Support Windows 10/11 x64; Ubuntu 22.04+/Debian 12+ (or equivalent Linux distributions with WebKitGTK 4.1); macOS 12+ on Intel x64 and Apple Silicon arm64.
- Publish Windows MSI and NSIS, macOS DMG per architecture, and Linux AppImage and DEB.
- Keep existing Windows `.exe`, `.lnk`, and restricted `steam://` links working.
- Linux supports executable paths, native GIO `.desktop` activation, and restricted Steam URIs; macOS supports `.app` bundles and restricted Steam URIs.
- Do not execute user-controlled launch targets through a shell; preserve backend validation and actionable errors.
- Preserve existing library IDs, artwork, settings, and Windows launch paths. Do not translate launch paths across operating systems.
- Steam discovery is duplicate-safe on Windows, Linux, and macOS. Epic/GOG are supported only where their metadata is reliable.
- Return-to-launcher behavior is best-effort for process handoffs; a launch failure must not leave G-Spot minimized.
- Every `vX.Y.Z` release tag must match `package.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json`. A failed platform build must prevent publication.
- Keep signing credentials out of the repository. Unsigned artifacts must be identified honestly.

## Review Focus

- **Existing Windows shelves:** a saved `.exe`/`.lnk` remains valid after platform-module extraction; test legacy library fixtures and Windows validation.
- **Unsafe paths and desktop entries:** shell metacharacters, malformed `.desktop` files, and unsupported schemes never become shell input; test target validation and GIO error paths.
- **Scanner overlap:** Steam libraries/manifests found through multiple roots import once and preserve stable IDs; test all platform scanner fixtures.
- **Launch/restore failures:** a spawn or activation error leaves the launcher visible, while tracked child exit restores the previous fullscreen state; test launch orchestration with fake platform results.
- **Partial/invalid releases:** mismatched tag versions and any failed matrix leg create no published Release; test version preflight and the release job dependency graph.

---

## File and Interface Map

- `src-tauri/src/lib.rs` — Tauri commands and shared library validation/orchestration; delegate native work to the new platform facade.
- `src-tauri/src/platform/mod.rs` — shared native interfaces and target-selected implementation exports.
- `src-tauri/src/platform/windows.rs` — preserve ShellExecute/process-handle behavior and Windows-specific validation.
- `src-tauri/src/platform/linux.rs` — executable/GIO launch, process tracking, Linux Steam roots, and supported scanner paths.
- `src-tauri/src/platform/macos.rs` — `.app` launch/process tracking and macOS Steam roots.
- `src-tauri/Cargo.toml` — move `windows`/`winreg` into Windows-only dependencies and add only needed native dependencies.
- `src/shelf.ts`, `src/types.ts`, `src/App.tsx`, `src/i18n.ts` — query platform capabilities, configure native selection, and use OS-neutral link copy.
- `src-tauri/tauri.conf.json` — platform bundle targets, Linux dependencies, and macOS minimum system version.
- `scripts/check-version.mjs` — compare the three project version declarations to a supplied tag.
- `.github/workflows/ci.yml` — PR/push validation and native platform compilation/tests.
- `.github/workflows/release.yml` — tag preflight, native artifact matrix, checksums, and atomic publication.
- `CHANGELOG.md`, `README.md`, `ROADMAP.md` — release notes, platform/setup/support documentation, and milestone status.

### Shared Rust interfaces

Implement these private interfaces in `src-tauri/src/platform/mod.rs` and keep Tauri window restoration in `lib.rs`:

```rust
pub(crate) enum LaunchTracking {
    Child(std::process::Child),
    #[cfg(windows)]
    WindowsHandle(isize),
    Detached,
}

pub(crate) fn start_program(target: &str) -> Result<LaunchTracking, String>;
pub(crate) fn wait_for_exit(tracking: LaunchTracking) -> Option<u32>;
pub(crate) fn is_supported_target(target: &str) -> bool;
pub(crate) fn scan_installed_games(
    existing_ids: &HashSet<String>,
    existing_links: &HashSet<String>,
) -> Vec<ScannedGame>;
```

`lib.rs` owns the shared `ScannedGame` type or exposes the minimal scanner data
type needed by the platform module. Use a small extraction to avoid moving
unrelated library/storage code.

---

### Task 1: Isolate native platform operations while preserving Windows

**Files:**
- Create: `src-tauri/src/platform/mod.rs`
- Create: `src-tauri/src/platform/windows.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/Cargo.toml`
- Test: unit tests in `src-tauri/src/platform/windows.rs` and existing Rust tests

**Interfaces:**
- Produces the shared platform interfaces in the map above.
- `launch_game` remains responsible for finding the game, remembering selection, minimizing, and restoring the Tauri window.
- `scan_installed_games` remains the Tauri command and delegates platform discovery.

- [x] **Step 1: Add characterization tests for current Windows launch validation**

Add tests that accept existing `.exe`, `.lnk`, and safe `steam://rungameid/<id>` targets, reject arbitrary schemes and unsupported extensions, and verify Windows-only scanner composition does not change.

- [x] **Step 2: Run the focused Rust tests and confirm the new boundary tests fail**

Run: `cargo test --manifest-path src-tauri/Cargo.toml platform::`
Expected: new platform functions/tests fail to compile or fail behavior assertions because the facade does not exist yet.

- [x] **Step 3: Extract Windows launch/process behavior and cfg-gate dependencies**

Move Windows shell launch and process waiting behind `platform/windows.rs`; route launch, readiness validation, and scanning through the platform facade. Keep the existing Windows discovery/uninstall helper implementations in `lib.rs` during this first compatibility-preserving extraction; the next platform tasks will gate or move each implementation before non-Windows compilation. Add `windows` and `winreg` under `[target.'cfg(windows)'.dependencies]`. Keep public command names and serialized library fields unchanged.

- [x] **Step 4: Run Rust formatting, tests, and a Windows desktop build**

Run: `cargo fmt --manifest-path src-tauri/Cargo.toml --check`
Run: `cargo test --manifest-path src-tauri/Cargo.toml`
Run: `npm run build`
Run on Windows: `npm run tauri build`
Expected: all tests pass and the current Windows MSI/NSIS build still completes.

- [x] **Step 5: Commit**

```bash
git add src-tauri/src/platform src-tauri/src/lib.rs src-tauri/Cargo.toml
git commit -m "refactor: isolate native platform operations"
```

### Task 2: Implement Linux launch, GIO activation, and return tracking

**Files:**
- Create: `src-tauri/src/platform/linux.rs`
- Modify: `src-tauri/src/platform/mod.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/Cargo.toml`
- Test: unit tests in `src-tauri/src/platform/linux.rs`

**Interfaces:**
- Consumes `LaunchTracking`, `start_program`, `wait_for_exit`, and `is_supported_target` from Task 1.
- Direct executable launch returns `LaunchTracking::Child`; GIO `.desktop` activation returns tracked or detached status according to the process the native activation mechanism can observe.

- [x] **Step 1: Add Linux validation and launch-orchestration tests**

Test executable files, `.desktop` suffix/path validation, safe Steam URLs, rejection of Windows-only shortcuts, and paths/entry data containing shell metacharacters. Use injected/fake activation so unit tests do not start desktop apps.

- [x] **Step 2: Run focused tests and confirm they fail**

Run: `cargo test --manifest-path src-tauri/Cargo.toml platform::linux`
Expected: Linux target validation/launcher tests fail until the Linux implementation exists.

- [x] **Step 3: Implement Linux direct and GIO launching**

Validate executable paths and use `std::process::Command` directly with the target directory as `cwd`. Delegate `.desktop` interpretation to GIO without a shell; do not parse or execute its `Exec` field. Detect unavailable GIO and return a clear message. Preserve restricted Steam URL validation.

- [ ] **Step 4: Implement Linux waiting and compile for the supported Linux baseline**

Track direct child processes; mark unobservable desktop/store handoffs as detached. Verify the app does not minimize before a launch failure is surfaced. Build on Ubuntu 22.04 or Debian 12 with WebKitGTK 4.1 development dependencies. **Ruling:** This session runs on Windows and has no Linux Rust target or Linux build host, so native GIO/Tauri compilation is deferred to the Linux CI leg in Task 6; the cross-host unit tests and Windows regressions are not a substitute for that gate.

Run: `cargo test --manifest-path src-tauri/Cargo.toml`
Run: `npm run build`
Run on Linux baseline: `npm run tauri build`
Expected: Rust tests pass and Tauri creates Linux bundles without Windows-only dependencies.

- [x] **Step 5: Commit**

```bash
git add src-tauri/src/platform src-tauri/src/lib.rs src-tauri/Cargo.toml
git commit -m "feat: add Linux game launching"
```

### Task 3: Add Linux Steam discovery and supported uninstall behavior

**Files:**
- Modify: `src-tauri/src/platform/linux.rs`
- Modify: `src-tauri/src/platform/mod.rs`
- Modify: `src-tauri/src/lib.rs`
- Test: Linux Steam metadata fixtures and scanner tests

**Interfaces:**
- `platform::scan_installed_games` returns the same `ScannedGame` values consumed by the existing Tauri command.
- Platform uninstall planning reports only actions that can be verified; unsupported uninstall options are not advertised.

- [x] **Step 1: Add fixtures for Linux Steam roots/manifests and deduplication**

Cover the default Steam library, additional library folders, missing/malformed manifests, existing IDs, and duplicate launch links.

- [x] **Step 2: Run scanner tests and confirm they fail**

Run: `cargo test --manifest-path src-tauri/Cargo.toml linux_steam`
Expected: scanner tests fail because only Windows path discovery exists.

- [x] **Step 3: Implement Linux Steam scanning and gate unsupported scanners**

Read local Steam metadata without starting Steam. Reuse common app-manifest parsing where possible, retain stable source IDs, skip already-present IDs/links, and do not call Windows Epic/GOG registry scanners on Linux.

- [x] **Step 4: Define Linux uninstall support and verify removal before deleting shelf data**

Retain verified Steam uninstall behavior only if a local manifest disappearance can be checked safely. Otherwise omit the uninstall plan. Add tests that an unverified result leaves the library entry intact.

- [x] **Step 5: Run scanner/storage tests and commit**

Run: `cargo test --manifest-path src-tauri/Cargo.toml`
Expected: all existing Windows and new Linux scanner/uninstall tests pass.

```bash
git add src-tauri/src/platform src-tauri/src/lib.rs
git commit -m "feat: discover Linux Steam games"
```

### Task 4: Implement macOS linking, app launch, and return behavior

**Files:**
- Create: `src-tauri/src/platform/macos.rs`
- Modify: `src-tauri/src/platform/mod.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/tauri.conf.json`
- Test: unit tests in `src-tauri/src/platform/macos.rs`

**Interfaces:**
- Consumes the same shared platform interfaces as Linux.
- `.app` targets are validated as app bundles; unsupported file types return an actionable error.

- [x] **Step 1: Add macOS target-validation and process-outcome tests**

Test valid `.app` bundle directories, missing/non-bundle paths, safe Steam URLs, unsupported formats, launch failures, and detached process handoff behavior.

- [x] **Step 2: Run focused tests and confirm they fail**

Run: `cargo test --manifest-path src-tauri/Cargo.toml platform::macos`
Expected: tests fail until macOS target support exists.

- [x] **Step 3: Implement native `.app` launching**

Use a native, argument-safe macOS launch mechanism; do not pass library content through a shell. Track the launched process when possible and report detached handoff otherwise. Preserve the existing fullscreen restore rule in shared orchestration.

- [ ] **Step 4: Set the macOS minimum version and build on both architectures**

Set `bundle.macOS.minimumSystemVersion` to `12.0`. Build on native Intel and Apple Silicon runners and verify the produced app/DMG architecture with platform tools. The minimum version is configured; native builds and architecture checks remain gated on macOS CI runners.

Run: `cargo test --manifest-path src-tauri/Cargo.toml`
Run: `npm run build`
Run on macOS x64 and arm64: `npm run tauri build`
Expected: both builds produce valid DMGs and all Rust tests pass.

- [x] **Step 5: Commit**

```bash
git add src-tauri/src/platform src-tauri/src/lib.rs src-tauri/tauri.conf.json
git commit -m "feat: add macOS game launching"
```

### Task 5: Add macOS Steam discovery and platform-aware add/relink UX

**Files:**
- Modify: `src-tauri/src/platform/macos.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src/shelf.ts`
- Modify: `src/types.ts`
- Modify: `src/App.tsx`
- Modify: `src/i18n.ts`
- Test: Rust macOS Steam fixtures and frontend helper tests if a frontend test runner exists

**Interfaces:**
- Add a Tauri command `platform_info() -> PlatformInfo`, where `PlatformInfo` contains `os: "windows" | "linux" | "macos"` and supported target types.
- `pickProgram()` queries `platform_info()` and returns the selected target path or `null`.
- Keep `Game.exe`/serialized `exe` unchanged in this milestone to avoid a data migration; it represents a validated local launch target.

- [x] **Step 1: Add macOS Steam fixture tests**

Test default/additional library paths, malformed/missing manifests, duplicate app IDs, and existing library link deduplication.

- [ ] **Step 2: Run focused tests and confirm missing macOS scanning fails**

Run: `cargo test --manifest-path src-tauri/Cargo.toml macos_steam`
Expected: scanner tests fail before implementation.

- [x] **Step 3: Implement macOS Steam scanning**

Read local Steam manifests without launching Steam; preserve stable source IDs and shared deduplication rules. Ensure Windows registry discovery remains compiled only on Windows.

- [x] **Step 4: Add `platform_info` and adapt the native picker and copy**

Return platform and supported picker target types from Rust. Configure the Tauri dialog per OS: Windows `.exe`/`.lnk`, Linux executable/`.desktop`, macOS `.app` bundle. Confirm `.app` package selection works in the native dialog; if the dialog cannot select a bundle directly, use an explicit directory-selection flow and verify the selected directory is an `.app` bundle. Replace Windows-specific shelf labels with neutral “program/app/shortcut” language in English and Vietnamese.

- [ ] **Step 5: Verify frontend and native selection flows; commit**

Run: `npm run build`
Run: `cargo test --manifest-path src-tauri/Cargo.toml`
Manual: add, relink, cancel picker, launch, and missing-target flows on Windows, Linux, and both Mac architectures.
Expected: no Windows-only wording in common UI, and picker output is rejected by backend if it is not a valid target for that OS. Frontend build and Rust tests pass on the current Windows host; native picker behavior on Linux/macOS remains for their CI/manual legs.

```bash
git add src-tauri/src/platform src-tauri/src/lib.rs src/shelf.ts src/types.ts src/App.tsx src/i18n.ts
git commit -m "feat: add macOS Steam discovery and native linking"
```

### Task 6: Establish cross-platform CI and support documentation

**Files:**
- Create: `.github/workflows/ci.yml`
- Modify: `src-tauri/tauri.conf.json`
- Modify: `README.md`
- Modify: `ROADMAP.md`
- Modify: `AGENTS.md`
- Test: workflow syntax and native CI jobs

**Interfaces:**
- CI runs on pull requests and pushes to the default branch.
- Matrix covers Windows x64, Linux x64 on Ubuntu 22.04, macOS Intel x64, and macOS arm64.

- [x] **Step 1: Add a platform support matrix to documentation**

Document OS floors, package dependencies, install formats, supported launch target types, Steam discovery, best-effort return behavior, and platform-specific unsupported features. Remove “Windows-only” claims only when corresponding builds/tests have passed.

- [x] **Step 2: Configure bundle targets and Linux runtime dependencies**

Set explicit Windows MSI/NSIS, Linux AppImage/DEB, and macOS DMG bundling. Declare Linux WebKitGTK 4.1/GTK runtime dependencies in Tauri bundle configuration and verify generated metadata.

- [x] **Step 3: Add CI matrix with platform prerequisites**

Install Linux WebKitGTK 4.1 prerequisites; use current native GitHub runner labels for Intel and Apple Silicon (verify runner availability when implementing). Run `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, and `npm run build`, plus a desktop bundle compile for every runner.

- [ ] **Step 4: Validate workflow configuration and run all native CI legs**

The workflow YAML passes Prettier parsing and release-script tests pass locally. GitHub-hosted native CI legs and branch-protection configuration cannot be exercised from this Windows worktree; confirm all four jobs on a PR before treating cross-platform support as released.

- [x] **Step 5: Commit**

```bash
git add .github/workflows/ci.yml src-tauri/tauri.conf.json README.md ROADMAP.md AGENTS.md
git commit -m "ci: build and test all desktop platforms"
```

### Task 7: Add tagged multi-platform release automation

**Files:**
- Create: `scripts/check-version.mjs`
- Create: `scripts/check-version.test.mjs` or equivalent Node built-in test
- Create: `.github/workflows/release.yml`
- Create: `CHANGELOG.md`
- Modify: `package.json` only if adding a version-check script
- Test: Node version checks and release workflow failure gates

**Interfaces:**
- `node scripts/check-version.mjs vX.Y.Z` exits `0` only when the tag is valid and agrees with `package.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json`.
- Release workflow listens to `v*` tags and has a separate publish job that `needs` every matrix build.

- [x] **Step 1: Add version-preflight tests**

Test matching versions, missing `v` prefix, malformed semantic version, and each source-of-truth mismatch. Assert failures include the conflicting file/version.

- [x] **Step 2: Run the preflight tests and confirm they fail**

Run: `node --test scripts/check-version.test.mjs`
Expected: tests fail because the checker does not exist.

- [x] **Step 3: Implement version checking and release notes source**

Parse JSON version fields and the Cargo `[package]` version without adding dependencies. Require strict `vMAJOR.MINOR.PATCH` tags. Add `CHANGELOG.md` with an unreleased section and document that each published tag gets a corresponding entry.

- [x] **Step 4: Implement the native release matrix**

Build MSI/NSIS on Windows x64; DMG on separate native Intel and arm64 Mac runners; AppImage/DEB on Ubuntu 22.04. Set `fail-fast: false`, use stable artifact names containing version/platform/architecture, and upload checksums alongside the build outputs.

- [x] **Step 5: Publish only after every matrix build succeeds**

Create one publish job depending on the complete matrix. Grant `contents: write` only to that job. Download all artifacts, produce a SHA-256 manifest, create a non-draft GitHub Release automatically, and attach all packages plus checksums and the matching changelog notes. Do not configure signing secrets as required; explicitly identify unsigned artifacts. No release step may run after a failed build or preflight.

- [ ] **Step 6: Test with a prerelease tag and commit**

Run preflight tests locally, then exercise the complete tagged workflow in a disposable private repository using a valid tag whose three version declarations match. Confirm a simulated missing matrix artifact blocks publication before attempting a production tag.

**Ruling:** Local preflight/release-note tests and the Windows MSI/NSIS bundle pass. No remote tag was pushed and no release was published; exercise the complete workflow and missing-artifact gate in a disposable repository before using a production tag.

```bash
git add scripts/check-version.mjs scripts/check-version.test.mjs .github/workflows/release.yml CHANGELOG.md package.json
git commit -m "ci: publish tagged cross-platform releases"
```

### Task 8: Complete platform manual verification and release gate

**Files:**
- Modify: `README.md`
- Modify: `ROADMAP.md`
- Modify: `CHANGELOG.md`
- Create: `docs/platform-test-matrix.md`

- [ ] **Step 1: Write the manual platform matrix**

Include the OS/version floors, keyboard/gamepad navigation, native Add/relink/cancel, direct launch, Steam launch/discovery, process exit/restore, launch failure visibility, fullscreen recovery, theme/language, artwork, uninstall verification, and upgrade/data preservation.

- [ ] **Step 2: Run each OS smoke test on physical or clean virtual machines**

Run the full matrix on Windows 10/11, Ubuntu 22.04 or Debian 12, and macOS 12+ on Intel and Apple Silicon. Test keyboard and gamepad on each available target; document any platform-specific controller limitation instead of claiming parity without evidence.

- [ ] **Step 3: Verify release integrity**

Build from a final version tag. Verify each artifact architecture and format, SHA-256 checksums, release notes, and that all artifacts appear in one public GitHub Release. Confirm upgrading preserves library, artwork, theme, language, and last selection.

- [ ] **Step 4: Update roadmap status and commit verification evidence**

Mark cross-platform support complete only after all platform gates pass. Record known limitations and the tested OS versions.

```bash
git add README.md ROADMAP.md CHANGELOG.md docs/platform-test-matrix.md
git commit -m "docs: record cross-platform release validation"
```

## Completion Checklist

- [ ] Windows launch/discovery/uninstall behavior remains covered and functional.
- [ ] Linux direct executable, GIO `.desktop`, Steam discovery, and supported uninstall behavior are tested.
- [ ] macOS `.app` launch, Steam discovery, process return, and bundle architecture are tested on Intel and arm64.
- [ ] All native bundles build from their supported OS baselines.
- [ ] Existing data and artwork survive update/migration tests.
- [ ] CI blocks merges on failed platform checks.
- [ ] A failed target or tag/version mismatch cannot publish a release.
- [ ] A valid tag automatically publishes all selected artifacts plus checksums and matching release notes.
- [ ] Documentation states exact platform floors, dependencies, limitations, and unsigned-package status.
