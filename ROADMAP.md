# G-Spot Roadmap

This roadmap describes the intended direction of G-Spot. It is organized by release rather than by date: the project is small, and ordering may change as real usage and feedback come in.

The roadmap is a planning tool, not a promise. Items can move between releases, and scope can be cut to protect quality.

## Contents

- [How to read this document](#how-to-read-this-document)
- [Guiding principles](#guiding-principles)
- [Releases at a glance](#releases-at-a-glance)
- **Release plans:** [0.1](#01--foundation) · [0.2](#02--library-control) · [0.3](#03--artwork) · [0.4](#04--launch-confidence) · [0.5](#05--find-and-organize) · [0.6](#06--comfort-input-and-accessibility) · [0.7](#07--interop-and-automation) · [0.8](#08--hardening-and-release-readiness) · [1.0](#10--stable)
- [Cross-cutting workstreams](#cross-cutting-workstreams)
- [Technical debt register](#technical-debt-register)
- [Risks and mitigations](#risks-and-mitigations)
- [Release gates](#release-gates)
- [Success measures](#success-measures)
- [Open decisions](#open-decisions)
- [Non-goals](#non-goals)
- [Exploring / unscheduled](#exploring--unscheduled)
- [Maintaining this roadmap](#maintaining-this-roadmap)
- [Good first contributions](#good-first-contributions)

## How to read this document

- **P0** — blocks the release: data loss, security, or a core couch workflow.
- **P1** — high value; should land in the release if feasible.
- **P2** — useful polish; may slip without blocking the milestone.
- **S / M / L / XL** — rough effort: under a day, a few days, one to two weeks, or larger/research-heavy.
- **Status** — Planned, In progress, Complete, Deferred, or Research.

The current baseline is **0.1.0**: a working fullscreen shelf with linking, launching, restore, three themes, persistent state, and keyboard/gamepad navigation.

## Guiding principles

1. **Couch-first.** Every action must work from a controller, then a keyboard, then a mouse — in that order of priority.
2. **Local-first and private.** No accounts, telemetry, or mandatory network dependency for core use. Any online or sync feature must be optional and off by default.
3. **Safe by default.** Only allowlisted program types and URL schemes are launched. Native permissions stay minimal.
4. **Protect the library.** User data is more valuable than any feature. Saves must be durable, migrations reversible, and corruption recoverable.
5. **Small and legible.** Prefer plain React, CSS, and a small Rust surface over frameworks and broad dependencies.
6. **Honest UX.** Missing games, unsupported launches, and restore limitations should be visible, not silent.
7. **Accessible by construction.** Focus, contrast, reduced motion, scaling, and input parity are release criteria, not cleanup tasks.

## Releases at a glance

| Version | Theme | Primary outcome | Status |
| --- | --- | --- | --- |
| 0.1 | Foundation | Shelf, linking, launch/restore, Night/Physical/Famicom themes | Complete |
| 0.2 | Library control | Edit, delete, reorder, durable saves | Next |
| 0.3 | Artwork | Cover art and a stronger visual identity | Planned |
| 0.4 | Launch confidence | Reliable restore, Steam entry, launch guard | Planned |
| 0.5 | Find and organize | Search, sorting, favorites, scale to large shelves | Planned |
| 0.6 | Comfort and access | Remapping, accessibility audit, personalization | Planned |
| 0.7 | Interop | Import/export, bulk add, Steam discovery | Planned |
| 0.8 | Hardening | Tests, cross-platform CI, CSP, and tagged release engineering | In progress |
| 1.0 | Stable | Signed release, updates, support policy | Planned |

---

## 0.1 — Foundation

**Status:** Complete

- Fullscreen 1920×1080 shelf with a horizontal game carousel and Add card.
- Link `.exe` and `.lnk` programs; derive titles and accent colors.
- Launch executable/shortcut, minimize the launcher, wait for exit, restore the window.
- Night, Physical (`skeu`), and Famicom themes, persisted across launches.
- Last selected game persisted and restored.
- Keyboard and standard-mapping gamepad navigation.
- Fullscreen toggle with F11.
- Local JSON storage, schema validation, and Rust unit tests.
- Browser preview for frontend work.

Known baseline gaps are tracked in [Technical debt](#technical-debt-register) and [Known limitations](README.md#known-limitations-and-roadmap).

---

## 0.2 — Library control

**Goal:** let people manage a shelf without editing JSON, while making saves durable enough to trust.

**Status:** Next

### Scope

| Work item | Type | Priority | Size |
| --- | --- | --- | --- |
| Controller-first game editor: title, developer, blurb, accent, program path | Feature | P0 | L |
| Delete a game with confirmation and sensible focus recovery | Feature | P0 | M |
| Reorder games and persist custom order (implemented) | Feature | P0 | M |
| Replace/relink a program from the editor | Feature | P0 | S |
| Inline validation and actionable save errors | UX | P1 | M |
| Atomic library writes with backup and recovery | Tech | P0 | M |
| Schema migration harness with v1 fixtures | Tech | P0 | M |
| Single-instance guard (or library file lock) | Tech | P1 | S |
| Tests for mutation, validation, ordering, and migration paths | Test | P0 | M |
| Update README, AGENTS.md, and in-app hints | Docs | P0 | S |

### Design questions

- Is editing a modal, a dedicated screen, or an expanded card? It must be fully operable with a controller and not fight the shelf navigation.
- Does deleting a game also delete its artwork later? Decide before artwork ships.
- Should Add offer manual creation in addition to picking a program?

### Acceptance criteria

- Add, edit, relink, reorder, and delete are all possible with keyboard and gamepad only.
- Deleting the focused game selects a neighbor; deleting the last game leaves a usable Add state.
- A failed save leaves the previous library intact and shows an actionable message.
- Existing v1 libraries load unchanged, and an unknown future version fails with a clear message instead of being overwritten.
- Two app instances cannot silently overwrite each other's changes.
- Library size and title/accent validation remain enforced backend-side.
- `npm run build`, `cargo test`, and the manual desktop checklist pass.

---

## 0.3 — Artwork

**Goal:** make the shelf recognizable at a glance and give the hero panel real visual identity.

**Status:** In progress — SteamGridDB search, managed cover storage, portrait cards, a cover-art backdrop, and controller-friendly selection are implemented; local image import remains.

### Scope

| Work item | Type | Priority | Size |
| --- | --- | --- | --- |
| SteamGridDB search with optional user-supplied API key | Feature | P0 | M |
| Prefer Steam library portrait art when a Steam AppID is known | Feature | P1 | S |
| Import a local cover image per game | Feature | P0 | M |
| Copy artwork into app-managed storage with stable filenames | Tech | P0 | M |
| Validate, decode, and normalize images; strip risky metadata | Security | P0 | M |
| Schema v2 with optional cover field and migration from v1 | Tech | P0 | M |
| Cover rendering with monogram/accent fallback | Feature | P0 | M |
| Hero backdrop using cover art with a legibility scrim | Design | P1 | M |
| Orphaned-cover cleanup on delete/replace | Tech | P1 | S |
| Browser-preview artwork fixtures | DevEx | P2 | S |
| Tests for path safety, migration, and cleanup | Test | P0 | M |

### Design questions

- SteamGridDB is opt-in and uses a user-supplied key; G-Spot does not ship a shared key.
- Store originals or generate one normalized derivative? A normalized derivative reduces decode risk and disk use.
- Fixed aspect ratio crop, or preserve the source and letterbox? The shelf and hero may need different treatments.
- What is the storage quota and behavior when it is exceeded?

### Acceptance criteria

- Search, select, replace, and remove artwork without a mouse.
- Common formats (PNG, JPEG, WebP) are accepted with clear size/dimension limits; oversized or invalid files fail safely.
- Missing or corrupt artwork falls back to the current monogram card without crashing.
- Artwork paths are constrained to the managed directory; path traversal and absolute-path injection are rejected.
- A v1 library loads without data loss and is written as v2 on the next save.
- Deleting a game or replacing its cover does not leave unbounded orphaned files.
- Covers do not block navigation or input; loading is lazy and cached.

---

## 0.4 — Launch confidence

**Goal:** make launching and returning predictable, including when a game starts through a launcher, updater, or Steam.

**Status:** Planned

### Scope

| Work item | Type | Priority | Size |
| --- | --- | --- | --- |
| Steam URL entry in the UI, with clear fire-and-forget behavior | Feature | P1 | M |
| Launch guard: prevent duplicate starts while a game is starting | Feature | P0 | S |
| Restore reliability after launcher handoff or early parent exit | Research/Feature | P0 | L |
| Missing-program flow: relink, remove, or cancel in place | UX | P0 | M |
| Actionable launch errors instead of generic toasts | UX | P1 | M |
| Optional play-time and last-played tracking | Feature | P2 | M |
| Resolve and display `.lnk` targets | Feature | P2 | M |
| Abstract platform launching for testability | Tech | P1 | M |
| Manual launch matrix across common launchers | Test | P0 | M |

### Research directions

- **Process trees.** A single process handle is reliable for direct `.exe` launches but not for games that hand off to a child process. Evaluate Windows Job Objects to track a process tree, or a bounded grace period before restore.
- **Foreground/fullscreen state.** Windows exposes shell notification state such as `SHQueryUserNotificationState`; a fullscreen-application check could avoid restoring over a game that is still running.
- **Steam tracking.** `steam://rungameid/<id>` returns immediately. Options include explicitly documenting fire-and-forget behavior, detecting a fullscreen game, or reading Steam install manifests to identify a likely process. Do not promise more than can be measured.
- **Platform seam.** Put process launch/wait behind a small trait so unit tests can simulate success, failure, handoff, and crash without starting real games.

### Acceptance criteria

- Activating twice while a game starts cannot start two copies.
- Direct `.exe` and `.lnk` launches restore the launcher after exit in the tested matrix.
- A game that hands off to another process does not strand the user in a minimized launcher; the chosen heuristic is documented and configurable if needed.
- Steam entry is discoverable and its restore behavior is explained before launch.
- A missing executable offers relink/remove/cancel and preserves all metadata.
- Launch failures identify the likely cause and next step.
- If play-time tracking ships, it only counts tracked sessions and never blocks launching.

---

## 0.5 — Find and organize

**Goal:** keep navigation comfortable and fast as the library grows from five games to hundreds.

**Status:** Planned

### Scope

| Work item | Type | Priority | Size |
| --- | --- | --- | --- |
| Search by title and developer | Feature | P0 | L |
| Controller-friendly text entry strategy | Design | P0 | M |
| Sort modes: custom, title, recently played, play time | Feature | P1 | M |
| Direction toggle and persisted sort preference | Feature | P1 | S |
| Favorites or pinned section | Feature | P1 | M |
| Lazy/virtualized shelf rendering at scale | Performance | P1 | L |
| Recently played row or quick-resume entry | Feature | P2 | M |
| No-results and empty-library states | UX | P1 | S |
| Performance fixtures for 500–1,000 games | Test | P0 | M |

### Design questions

- Is search primarily for physical keyboards, with a controller grid keyboard as fallback? A full on-screen keyboard is a substantial feature and must not degrade the couch flow.
- Do favorites form a separate filtered shelf or a pinned prefix in the custom order?
- Is "recently played" a view, a sort, or both?
- Does virtualization preserve the centered-card animation and accessibility semantics?

### Acceptance criteria

- Search filters within 100 ms for a 500-game library and is fully keyboard/gamepad operable.
- Custom order remains recoverable when another sort is active.
- Favorites and sort preferences persist separately from game metadata.
- A 500-game shelf navigates at the target frame rate with artwork enabled.
- Empty and no-results states explain the next action and never trap focus.
- Long titles and unusual names do not break layout or card measurements.

---

## 0.6 — Comfort, input, and accessibility

**Goal:** make G-Spot usable by more people, on more controllers, from more seating positions.

**Status:** Planned

### Scope

| Work item | Type | Priority | Size |
| --- | --- | --- | --- |
| Input remapping for controller buttons and keyboard keys | Feature | P1 | L |
| Controller cursor and Alt+Tab while minimized (Windows; implemented, manual smoke test pending) | Feature | P2 | M |
| Controller hot-plug and disconnect notices | UX | P1 | M |
| Accessibility audit and fixes: screen reader, focus, dialogs, contrast | Accessibility | P0 | L |
| 150%/200% scaling and 4K layout pass | Accessibility | P0 | M |
| Theme-matched BGM playlists and navigation SFX with independent toggles | Feature | P2 | M |
| Controls overlay or in-app help | UX | P1 | M |
| Clock options: 12/24-hour and hide | Feature | P2 | S |
| Hint auto-hide and reduced-glow/high-contrast variants | Design | P2 | M |
| Choose display / remember TV output | Feature | P2 | M |
| Start-with-Windows option (evaluated) | Feature | P2 | M |
| Input and personalization settings tests | Test | P1 | M |

### Design questions

- How are remaps persisted and migrated without making a bad binding impossible to recover from? Always provide a reset path.
- Does the theme system grow into token-based variants, or stay as scoped CSS overrides?
- Are audio cues purely decorative, with every cue also represented visually?
- Is multi-monitor selection worth the complexity, or should G-Spot rely on the user's main display setting?

### Acceptance criteria

- Every action is reachable without a pointer, and every binding is discoverable in the UI.
- Binding conflicts are detected; reset-to-defaults is always available.
- Disconnecting a controller mid-session never leaves navigation stuck.
- A screen-reader pass finds no critical issues; focus is visible and order is logical.
- The UI remains usable at 150% and 200% Windows scaling and at 4K.
- Audio can be muted, and no information is conveyed by sound alone.
- Reduced motion and high contrast are respected across all three themes.
- Personalization is persisted and restorable.

---

## 0.7 — Interop and automation

**Goal:** make it easy to bring an existing library in, take it out, and keep a backup.

**Status:** Planned

### Scope

| Work item | Type | Priority | Size |
| --- | --- | --- | --- |
| Export library and artwork as a portable bundle | Feature | P1 | M |
| Import with merge/replace preview and conflict handling | Feature | P0 | L |
| Backup/restore UI with timestamped backups | Feature | P1 | M |
| Bulk add by selecting multiple `.exe`/`.lnk` files | Feature | P1 | M |
| Import Start Menu/desktop shortcuts with review | Feature | P2 | L |
| Steam, Epic, and GOG installed-library autoscan | Feature | P2 | L (implemented) |
| Drag-and-drop `.exe`/`.lnk` onto the window | Feature | P2 | M |
| CLI options for library path and fullscreen state | DevEx | P2 | S |
| Import/export tests and round-trip fixtures | Test | P0 | M |

### Acceptance criteria

- Export/import round-trips ids, order, metadata, theme, and artwork without loss.
- Merge never drops a game silently; conflicts are previewed and cancellable.
- Imports are reviewable, reject unsupported files, and never execute anything during import.
- Backup creation is automatic before destructive operations and can be restored offline.
- Launcher discovery reads local Steam manifests, Epic manifests, and GOG registry entries without starting launchers; scans are duplicate-safe and can run again from Settings.
- No feature in this milestone requires network access.

---

## 0.8 — Hardening and release readiness

**Goal:** turn a working prototype into something that can be shipped and maintained.

**Status:** In progress — Windows launch extraction, Linux/macOS launch and Steam modules, platform-aware linking, version preflight, and native workflow definitions are underway; native hosted-runner results and manual validation remain release gates.

### Scope

| Work item | Type | Priority | Size |
| --- | --- | --- | --- |
| Rust tests for storage, validation, atomicity, and migration | Test | P0 | L |
| Frontend test harness for helpers, reducers, and critical components | Test | P0 | L |
| Native CI matrix: Windows x64, Ubuntu 22.04 x64, macOS Intel, and Apple Silicon | CI | P0 | L |
| Enable a Content Security Policy and review capabilities | Security | P0 | M |
| Threat model and dependency policy | Security | P1 | M |
| Performance budgets and profiling on reference hardware | Performance | P1 | M |
| Opt-in local diagnostics / exportable logs | Support | P1 | M |
| Error boundary and crash-safe UI recovery | Reliability | P1 | S |
| CHANGELOG, CONTRIBUTING, SECURITY, screenshots, in-app help | Docs | P0 | M |
| Tag/version preflight and atomic multi-platform release with SHA-256 checksums | Release | P0 | L |
| Upgrade/uninstall data-retention policy | Release | P0 | S |
| Accessibility and input test matrix | Test | P0 | M |

### Acceptance criteria

- Native CI runs formatting, clippy, Rust tests, frontend build, and desktop bundle builds on all four target legs.
- `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, `npm run build`, and dependency audits pass.
- CSP is enabled with no inline/eval requirements from the bundled UI.
- Installer upgrade preserves the library; uninstall behavior is documented and tested.
- A valid `vMAJOR.MINOR.PATCH` tag matches all three version sources; a failed build or missing package prevents publication.
- One published release contains Windows MSI/NSIS, Linux AppImage/DEB, Intel/Apple Silicon macOS DMGs, and SHA-256 checksums; signing status is stated honestly.
- Manual matrix passes on Windows 10/11, Ubuntu 22.04 or Debian 12, and macOS 12+ on Intel and Apple Silicon, with keyboard/gamepad and all three themes where available.
- No high or critical dependency advisories at release time.

---

## 1.0 — Stable

**Goal:** a dependable, signed, updatable release with a stable data story.

**Status:** Planned

### Scope

| Work item | Type | Priority | Size |
| --- | --- | --- | --- |
| Signed auto-update with opt-in channel and rollback | Release | P0 | L |
| Stable schema and documented migration/support policy | Tech | P0 | M |
| First-run onboarding and empty-state polish | UX | P1 | M |
| Final accessibility and performance sign-off | Quality | P0 | M |
| License, support matrix, known-issues page | Docs | P0 | S |
| Release notes and versioned documentation | Docs | P1 | S |

### Acceptance criteria

- A signed installer and a tested update path exist from the previous release.
- Updating across one schema version preserves data, order, theme, and artwork.
- Rollback instructions exist if an update fails.
- No P0 defects are open; recovery paths for corrupt/missing data are documented.
- Accessibility and performance budgets are met on the reference configuration.
- A license is chosen and included.
- The support policy defines supported Windows versions, WebView2 assumptions, and how issues are triaged.

---

## Savegame Sync (unscheduled)

Opt-in sync of savegames for GOG and custom games between PCs through a user-chosen folder (NAS share, cloud-drive folder, Syncthing). Steam and Epic games are excluded because their stores sync saves. Design: [Savegame Sync](docs/superpowers/specs/2026-11-29-savegame-sync-design.md).

| Phase | Scope | Status |
| --- | --- | --- |
| M1 | `gspot-savesync` crate, Tauri commands, Settings tab, per-game dialog, manual push, pull and restore | Implemented in the Tauri edition and exercised end to end in the native app on one PC; two-PC smoke test pending |
| M2 | Automatic pull before launch and push after exit, conflict handling, retry queue | Implemented in the Tauri edition (a real tracked launch pulled before and pushed after exit); two-PC smoke test pending |
| M3 | GPUI edition parity, glossary and decision record | Implemented. The GPUI build, its tests and a launch smoke pass; its Save sync screens have not been exercised by hand |

Git sync: Settings has Pull, Push and Abort rebase buttons for a sync folder that is a git clone ([plan](docs/superpowers/plans/2026-11-29-savesync-git-buttons.md)). Release gate: manual two-PC smoke test against a private repository.

Known limits: Windows-to-Windows only, files only (no registry saves), no encryption at rest, folder transport only. Direct p2p, WebDAV and cloud APIs would be new `Transport` backends.

---

## Cross-cutting workstreams

These continue across releases and should be considered in every change.

| Workstream | Ongoing commitment | Gates |
| --- | --- | --- |
| Testing | Rust unit/integration tests for storage and validation; frontend tests for helpers and flows; manual desktop matrix for native behavior | 0.2, 0.8, 1.0 |
| Security | Allowlist launches, validate paths and images, minimize capabilities, enable CSP, audit dependencies, sign builds | Every release |
| Data integrity | Atomic writes, backups, versioned migrations, corruption recovery, single-instance protection | 0.2 onward |
| Performance | Measure startup, navigation, cover decoding, and memory; avoid blocking input on I/O | 0.3 onward |
| Accessibility | Keyboard/gamepad parity, focus management, contrast, scaling, reduced motion, screen-reader checks | Continuous; audit in 0.6 |
| Documentation | Keep README, AGENTS.md, ROADMAP, CHANGELOG, and in-app hints aligned with behavior | Every release |
| Privacy | No telemetry by default; any diagnostics stay local and opt-in; online features require an explicit decision | Continuous |
| Developer experience | Typecheck script, clear commands, CI, no generated-file edits, platform seams for tests | 0.2 onward |
| Localization | Keep strings externalizable; decide on actual languages only when there is demand | Post-1.0 |
| Cross-platform launch and release | Preserve platform-specific safe launch boundaries, validate native builds, and publish complete checksummed tag releases only | 0.8 and every release |

### Proposed performance budgets

These are targets to validate on reference hardware, not current guarantees.

- Cold start to an interactive shelf: under 2.5 seconds on an SSD-based mid-range PC at 1080p.
- Navigation and focus animations: 60 fps with 500 games and artwork loaded lazily.
- Save operations: no visible input stall; writes complete off the interaction path where practical.
- Cover decode: never blocks focus changes; images are sized appropriately for their display use.
- Memory: measure and cap; no unbounded image or orphaned-file growth.
- Startup must never fail silently: storage errors produce a recoverable, explained state.

---

## Technical debt register

| ID | Area | Issue | Impact | Planned response |
| --- | --- | --- | --- | --- |
| TD-01 | Storage | JSON writes are direct, not atomic | A crash mid-save can corrupt the library | Temp-file write + flush + atomic replace, keep `.bak` |
| TD-02 | Storage | `version` exists but there is no migration framework | Future schema changes risk data loss | Versioned migrations with v1 fixtures and backups |
| TD-03 | Security | `csp` is `null` | Weak defense if remote content is ever introduced | Define and enforce a CSP before release |
| TD-04 | Launch | Steam URLs are backend-only and not process-tracked | Feature exists but is hard to use and restore is unclear | Add UI entry, document behavior, research detection |
| TD-05 | Launch | Restore relies on one process handle | Launcher/updater handoffs can restore too early | Grace period, process-tree or foreground-state evaluation |
| TD-06 | Launch | No duplicate-launch guard | Repeated input can start multiple processes | Starting state that blocks activation until resolved |
| TD-07 | Data | Sample content is duplicated between `sampleLibrary.ts` and `library.json` | Drift between preview and desktop | Single source or generated preview fixture |
| TD-08 | Frontend | `App.tsx` owns shelf, input, routing, and settings state | Growing complexity and hard-to-test event logic | Split components and extract input/state hooks with tests |
| TD-09 | Frontend | State is mirrored into many refs | Stale-closure fixes can drift from React state | Consolidate into a reducer or tested input controller |
| TD-10 | UX | Errors are transient toasts only | Users cannot inspect or recover from failures | Persistent error surface with retry/copy details |
| TD-11 | Architecture | Dev and production use different data locations | Bugs may only appear in one mode | Environment banner, storage integration tests, documented paths |
| TD-12 | Reliability | No single-instance guard | Two instances can race on the same JSON | Single-instance plugin or file lock |
| TD-13 | Recovery | No backup/restore UI | Corrupt data requires manual file work | Timestamped backups plus import/export |
| TD-14 | Testing | No frontend test runner | Regressions rely on manual checks | Add Vitest/RTL coverage for helpers and flows |
| TD-15 | Accessibility | Keyboard model has not had a formal audit | Screen-reader/focus gaps may exist | Audit in 0.6 with fixes and regression checks |
| TD-16 | Code style | One large CSS file with theme overrides | Harder to keep visual variants consistent | Tokenize after artwork/personalization settle |
| TD-17 | Release | No signing, CI, or update path | Distribution is manual and untrusted | 0.8 release engineering, 1.0 updater |
| TD-18 | Licensing | No license file | Redistribution is legally unclear | Decide before 1.0 |

---

## Risks and mitigations

| Risk | Likelihood | Impact | Mitigation |
| --- | --- | --- | --- |
| Launcher/updater handoff breaks restore | High | High | Research process trees and foreground/fullscreen state; grace period; document edge cases; test common launchers |
| Data loss during migration or save | Medium | High | Atomic writes, backups, migration fixtures, no destructive fallback |
| Steam tracking expectations exceed reality | High | Medium | Position Steam as launch-only unless detection is proven; explain behavior before launch |
| Controller mapping varies by device/WebView2 | Medium | Medium | Test common pads, provide remapping and keyboard fallback, handle disconnects |
| Artwork storage grows without bound | Medium | Medium | Size/dimension caps, normalization, orphan cleanup, quota visibility |
| Malicious/corrupt image or library file | Medium | High | Validate and re-encode images, constrain paths, fail closed, never execute library content |
| Native launch behavior differs by operating system | High | High | Keep OS-specific modules, native CI builds, and a per-platform manual smoke matrix |
| CI cannot validate real launching | High | Medium | Unit-test the abstraction; maintain a manual smoke checklist per release |
| Signing keys or update manifests are mismanaged | Medium | High | Document key ownership, restrict CI secrets, test rollback |
| Scope creep delays a stable release | High | High | Release gates, non-goals, defer P2 work, ship smaller milestones |
| Accessibility gaps discovered late | Medium | High | Audit at 0.6, include accessibility in every acceptance criterion |
| Fullscreen focus fights with games | Medium | Medium | Delay restore, detect foreground fullscreen apps, allow configuration |

---

## Release gates

Every release should satisfy these unless a written exception is recorded.

- [ ] Scope is complete, or deferred items are moved explicitly.
- [ ] Version is aligned in `package.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json`.
- [ ] CHANGELOG and docs describe the release accurately.
- [ ] Any schema change has a migration, a backup, and fixtures from the previous version.
- [ ] Save failure and corruption-recovery paths are tested.
- [ ] `npm run build`, `npx tsc --noEmit`, `cargo fmt --check`, `cargo clippy -- -D warnings`, and `cargo test` pass.
- [ ] Dependency audits are reviewed.
- [ ] Manual matrix passes: Windows 10/11, 1080p/4K, keyboard/gamepad, all three themes.
- [ ] Installer upgrade preserves existing data; uninstall behavior is documented.
- [ ] Public release packages are checksummed; signing status and limitations are stated accurately.
- [ ] Screenshots and in-app help match the shipped UI.
- [ ] A rollback or recovery path is documented.

---

## Success measures

Because G-Spot does not collect telemetry, success is measured through explicit tests, issue reports, and manual evaluation.

- **Data safety:** no reported library loss across supported migrations; backup/restore verified every release.
- **Reliability:** the documented launch matrix passes; no known path strands the user in a minimized launcher without explanation.
- **Performance:** proposed startup and 500-game navigation budgets are met on reference hardware.
- **Accessibility:** every action is keyboard/gamepad reachable; automated scans are clean; one manual screen-reader pass per major release.
- **Quality:** CI is green, no high/critical advisories, and release artifacts are signed and reproducible from tags.
- **Usability:** adding, editing, and launching a game require no documentation or JSON editing.
- **Maintainability:** native behavior is testable behind seams; the surface remains small enough for one or two maintainers.

---

## Open decisions

These need a decision before the related milestone is finalized.

1. **Artwork source:** local-only imports, or optional online metadata/artwork fetching? If online, what service, what consent flow, and what happens offline?
2. **Steam depth:** launch-only URLs, or library discovery and import? Is process detection worth the complexity?
3. **Restore strategy:** process handle, process tree, foreground/fullscreen state, or a combination? What is configurable?
4. **Schema cadence:** one v2 with optional fields, or a migration per feature? How are unknown future versions handled?
5. **Distribution:** installer only, or installer plus portable build? Which auto-update channel and cadence?
6. **License:** which license fits the project's intent?
7. **Minimum platform:** which Windows versions and WebView2 assumptions are supported?
8. **Localization:** externalize strings now, or wait for demonstrated demand?
9. **Profiles:** single library per Windows user, or explicit multiple profiles?
10. **Cross-platform:** decided — implement native Windows, Linux, and macOS launch modules and build on native CI runners. Public support remains gated on successful CI and manual OS smoke tests.

---

## Non-goals

For now, G-Spot is not trying to be:

- A DRM bypass or a way to launch games you do not own.
- A storefront client, downloader, or account manager.
- A mod manager or emulator frontend with bundled cores.
- A mandatory cloud service or hosted backend. Opt-in savegame sync through a folder the user chooses is supported, and a sync folder that is a git clone can be pulled and pushed from Settings using the user's own git (see [the Savegame Sync design](docs/superpowers/specs/2026-11-29-savegame-sync-design.md), [ADR 0001](docs/adr/0001-opt-in-folder-save-sync.md) and [ADR 0002](docs/adr/0002-git-assisted-save-sync.md)).
- A mobile or web-hosted product.
- A telemetry or recommendation platform.
- A general-purpose desktop launcher for documents and apps.

These can be revisited if the core product is stable and there is clear demand.

---

## Exploring / unscheduled

Ideas worth keeping, but not committed to a release:

- Attract mode or screensaver for an idle TV.
- Optional metadata enrichment (descriptions, release years) with explicit consent.
- Multiple user profiles with separate shelves.
- Remote control from a phone on the same network.
- Achievement or play-session summaries, stored locally.
- Emulator and retro-platform integration.
- Theme editor or shareable theme files.
- Linux/macOS support through a platform abstraction.
- Accessible narration mode for shelf navigation.
- Local API/plugin surface for automation.

---

## Maintaining this roadmap

- Update the release table and acceptance criteria at the start and end of each milestone.
- Move completed work out of the active release and into its release notes.
- Record deferrals explicitly rather than silently dropping them.
- Keep [README.md](README.md) and [AGENTS.md](AGENTS.md) aligned with the roadmap.
- Prefer fewer, finished milestones over many half-built ones.

### Proposing a roadmap change

Describe:

1. The problem or use case.
2. Why the current shelf cannot solve it.
3. The keyboard/gamepad and accessibility impact.
4. Data or schema implications.
5. Security implications, especially anything that launches a program or reads a file.
6. The smallest shippable version.

---

## Good first contributions

- Add a `typecheck` npm script and use it in docs and CI.
- Add `CHANGELOG.md`, `CONTRIBUTING.md`, and `SECURITY.md`.
- Add frontend tests for `titleFromPath`, `inkFor`, and draft creation.
- Extract the shared sample library into one source of truth.
- Audit focus visibility and reduced-motion coverage in all three themes.
- Add screenshots or a short demo clip to the README.
- Improve empty and error states with actionable next steps.
- Add Rust tests around accent validation and duplicate ids.
- Document common controller mappings and known WebView2 quirks.
- Add a manual test checklist template for releases.
