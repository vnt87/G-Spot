# Cross-platform support and tagged releases — design

**Status:** Draft for approval  
**Date:** 2026-11-25

## Intent

Make G-Spot available as a native desktop app on Windows, Linux, and macOS
without forking its shared React/Tauri application. For each future version
tag, GitHub Actions should build and automatically publish the supported
installers for every platform.

The goal is to let couch-PC users use the same shelf, themes, controls, artwork,
and local-first library on their OS. Games and launch paths remain specific to
the device/OS; this work does not promise that a game installed on one OS can
be launched on another.

## User decisions

- Platforms/architectures: Windows x64; Linux x64; macOS x64 (Intel) and arm64
  (Apple Silicon).
- Minimum OS claims: Windows 10/11; Ubuntu 22.04+/Debian 12+ (or equivalent
  Linux distributions with WebKitGTK 4.1); macOS 12+.
- Release formats: Windows MSI and NSIS; macOS DMG for each architecture;
  Linux AppImage and DEB.
- Cross-platform scope: preserve the core workflows, including native link and
  launch, best-effort return-to-launcher behavior, and Steam game discovery.
  Epic/GOG discovery is included only where their local metadata is reliable;
  full parity for those launchers is not required.
- Return behavior: retain minimize-while-playing and restore-after-exit where
  process tracking allows it; explain known handoff limitations.
- Release trigger: each valid version tag is built and automatically published
  as a GitHub Release with all target artifacts.
- Implementation sequence: maintain Windows behavior, add Linux, add macOS,
  then enable the all-platform release matrix.

## Current state and constraints

- The frontend is React/TypeScript and already uses Tauri 2 APIs, but desktop
  behavior is implemented in `src-tauri/src/lib.rs`.
- Windows-specific native code is used for process launch/waiting, registry
  discovery/uninstall, `.lnk` handling, and the `.exe`/`.lnk` allowlist.
- `src-tauri/Cargo.toml` currently declares `windows` and `winreg`
  unconditionally. These dependencies and imports must be platform-gated.
- The frontend's add/link flow and documentation describe Windows executable
  formats. It must offer native file types per OS without weakening the
  backend launch allowlist.
- The existing library schema stores a local launch string. Preserve existing
  Windows libraries and artwork through any schema/data changes. Launch paths
  are local to an OS/device; cross-device sync and automatic path translation
  are out of scope.
- Current roadmap/release docs say Windows-only, and there is no GitHub Actions
  release workflow yet.
- Tauri targets the OS-native webview. Linux packaging/build dependencies,
  macOS app signing/notarization, and Windows signing need to be documented
  and tested. Public releases may initially be unsigned if signing credentials
  are not configured; CI must not pretend unsigned packages are signed.

## Approaches considered

1. **Incremental platform rollout (selected).** Put OS-specific launch,
   process tracking, discovery, and uninstall operations behind a small
   platform boundary. Keep Windows behavior intact, then implement and validate
   Linux, then macOS. Turn on the complete release matrix after all targets
   satisfy the release gate. This isolates risk and keeps Windows usable.
2. **All-at-once port.** Implement all platform backends and release
   automation before shipping any cross-platform build. This offers a single
   coordinated launch but makes failures harder to localize and delays usable
   increments.
3. **Separate platform variants.** Maintain diverging per-OS application
   versions. This conflicts with shared versioned releases and creates
   avoidable maintenance overhead.

## Proposed design

### Native platform boundary

Keep the React UI and shared validation/data behavior common. Move OS-specific
operations behind narrow Rust interfaces/modules for:

- selecting and validating a launch target;
- starting a native program/shortcut/store URI and observing its lifetime;
- discovering installed games;
- resolving/uninstalling a game where a safe, reliable native mechanism exists.

Use compile-time target selection for native implementations and a shared
platform-neutral test seam for orchestration. Gate Windows APIs and
dependencies with target-specific Cargo configuration. Do not introduce a
general shell-command launcher or arbitrary URL support.

Supported launch targets should be explicit and OS-aware:

- Windows: existing `.exe`, `.lnk`, and restricted `steam://` support;
- Linux: executable file and `.desktop` launch through native desktop
  activation (GIO), plus restricted Steam URI;
- macOS: `.app` bundle launch, plus restricted Steam URI.

Resolve/validate filesystem targets before launch, constrain accepted schemes,
and keep user-facing errors actionable. Use native system launch mechanisms
where needed, but never pass untrusted library text through a shell. For Linux
`.desktop` entries, delegate parsing, quoting, and field-code interpretation
to native desktop activation (GIO); do not parse `Exec` as shell input. Keep
direct executable paths as a fallback. Report a clear error if desktop
activation is unavailable.

### Discovery and uninstall

Add Steam library discovery for Windows, Linux, and macOS by reading local
Steam metadata without starting Steam. Keep current Epic/GOG implementations
on platforms with reliable metadata. On other systems, omit unsupported
scanners rather than implying they work. Preserve stable source IDs and
duplicate prevention.

Retain Windows uninstall behavior. Implement Steam uninstall only where it can
be verified safely; add other OS uninstall methods only when their metadata
and completion checks are reliable. Never claim successful uninstall solely
because a child launcher process exited.

### Return-to-launcher behavior

Minimize before launching a trackable process and restore/focus/fullscreen
after its observed exit, preserving the current saved-fullscreen rule. For
Steam or app-bundle handoffs that cannot be reliably observed, use a documented
best-effort strategy and clear UI/docs behavior. Do not leave the launcher
silently minimized when launch fails.

### Data and UX

Preserve existing IDs, artwork, saved settings, and Windows paths. If launch
target representation changes, add a backwards-compatible migration and tests;
do not reinterpret an existing Windows path as a Linux/macOS launch target.
Different OSes use their own app-data locations and users may need to relink
games after moving a library. Cross-OS synchronization is not part of this
project.

Make Add/relink dialogs, validation messages, help text, and README platform
aware. Keep all actions keyboard/gamepad reachable. Keep shared shelf UI,
themes, language, artwork, accessibility behavior, and safe-launch invariants.

### CI and releases

Add separate GitHub Actions workflows for pull-request/branch validation and
tagged release builds. Before choosing exact runner labels, confirm current
GitHub-hosted runner availability for Intel and Apple Silicon and Tauri system
dependencies.

On `vX.Y.Z` tags:

1. Check that the tag is a valid supported version and matches the version in
   `package.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json`.
2. Build on native Windows x64, Linux x64, macOS Intel, and macOS arm64 runners.
3. Run Rust formatting/lint/tests and frontend typecheck/build; attach each
   platform's formats with stable, explicit artifact names.
4. Generate SHA-256 checksums for all release files.
5. Create and publish a GitHub Release automatically, with the artifacts and
   release notes/changelog. A failed matrix must not produce a partial
   published release.

Use least-privilege workflow permissions and pinned/reviewed actions. Keep
signing/notarization credentials out of the repository; signing can be enabled
through protected GitHub secrets when configured. Document the first-run
warnings/verification process for unsigned builds. Release automation begins
with the first cross-platform release; it does not backfill old Windows-only
tags unless explicitly requested.

## Goals

- One shared application codebase builds natively for all selected targets.
- Existing Windows workflows and libraries continue to work.
- OS-appropriate linking, launch, and safe return behavior are tested on each
  platform.
- Steam discovery works on all three OS families; unsupported integrations are
  presented honestly.
- Every future version tag creates a complete, checksummed release containing
  all selected package formats, or publishes nothing if a target fails.
- Every public capability claim has platform-specific documentation and manual
  test evidence.

## Non-goals

- Cross-OS game compatibility, game installation, DRM circumvention, or
  translating launch paths between computers.
- Linux ARM or other architectures beyond the selected matrix.
- Guaranteed process-tree detection for every launcher/game.
- Full Epic/GOG discovery and uninstall parity on every OS.
- Auto-updater, release signing/notarization setup, or package repository
  hosting as a prerequisite for the first cross-platform release.
- Separate per-platform forks.

## Acceptance criteria

- `npm run build`, Rust fmt/clippy/tests, and target-specific CI builds pass.
- Windows x64 continues to link/launch `.exe`, `.lnk`, and supported Steam URIs.
- Linux x64 can link/launch supported executable/desktop targets and Steam
  entries without shell injection.
- macOS Intel and Apple Silicon can link/launch supported `.app` targets and
  Steam entries without shell injection.
- Steam scanning is duplicate-safe on each OS. Unsupported launcher scanning
  is omitted or clearly explained.
- Process restoration, launch failure, fullscreen recovery, and untrackable
  launcher handoff are tested/documented per OS.
- A valid version tag builds every matrix target, validates version alignment,
  generates checksums, and publishes one complete GitHub Release. A failed
  target prevents publication.
- Existing shelf/artwork/state migrations are covered by fixtures and preserve
  user data.
- README, support matrix, release instructions, and roadmap describe actual
  platform support and package requirements.
