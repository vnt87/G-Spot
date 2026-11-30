# Auto-update (opt-in, gamepad-only) — plan

**Status:** Code landed in the Tauri edition: update module, Settings row, opt-in launch check, and the IPC contract. The feature stays inert ("not set up") until the updater keypair and the release pipeline (phase 2) exist.
**Roadmap:** ROADMAP.md lists "Signed auto-update with opt-in channel and rollback" as 1.0 P0, and TD-17 ("No signing, CI, or update path"). The 0.8 release gates are still open. Building the feature now is a pull-forward. The first real updater release should wait for the 0.8 tag pipeline.

## Goal

- Settings can check GitHub Releases for a newer G-Spot.
- Checking on launch is opt-in and off by default.
- When an update exists: download with progress, confirm, install, restart.
- Every step works with a gamepad alone. No keyboard, no pointer.

## Implementation notes (as built)

- **Install confirmation is two presses in the Updates row, not a separate dialog.** Press A on "Install x.y.z", then A again on "Yes, install…". B or Cancel backs out. This reuses the Settings input path, so no new overlay focus handling was needed.
- **Install is refused while a tracked program runs.** The gate also rechecks after the download. Programs started through Steam or detached launchers are not tracked, so they do not block install.
- **Cancel works only while downloading.** After the download finishes, the installer is committed.
- **The plugin is `native-tls`, not the default rustls.** The default pulls in `ring`, which failed to compile on the development machine (MSVC `cl` D8050). The app's existing `reqwest` already uses native-tls.
- **Config ships with an empty `pubkey`.** `plugins.updater` must exist, or the plugin fails to start. An empty key makes the feature report "not set up" and disables checks.

## Non-goals (v1)

- The GPUI edition (`gpui-app/`) gets no in-app updater. It is a separate executable.
- Self-update for `.deb` and `.msi` installs. These show "update available" and link to the release page.
- Prerelease or beta channels. The roadmap's "opt-in channel" becomes a later addition.
- Automated downgrade. Rollback means reinstalling the previous release.
- OS code signing and macOS notarization. These are separate roadmap gaps. The UI must state their status honestly.

## Approach

Use `tauri-plugin-updater` (v2), driven from Rust.

- Updates are verified with a minisign-style keypair. This is separate from Authenticode and Apple notarization.
- The plugin handles download, signature check, and replacement. On Windows it hands off to the installer and exits.
- Rejected alternative: download `*-setup.exe` directly and check it against `SHA256SUMS`. The checksums come from the same CI run, so they prove integrity but not who published the file.

Rust calls need no new capability entries. Only JS-side plugin calls need `updater:*` permissions. Keep the JS side on the app's own commands, consistent with the existing IPC contract. Verify this in the spike.

## Rust (`src-tauri/src/update.rs`, new)

- `UpdateState` enum: `Unsupported { reason }`, `Idle`, `Checking`, `UpToDate`, `Available { version, notes }`, `Downloading { percent }`, `Installing`, `Failed { message }`.
- State lives behind a mutex and is pushed to the frontend as an event (`update://state`). Keep the emit path the only progress channel. Do not poll.
- Commands (added to the `invoke_handler` in `lib.rs` and to the table in `AGENTS.md`):
  - `update_state` → `UpdateState`
  - `update_check` → `UpdateState`
  - `update_install` → starts download + install; returns immediately, progress via events
  - `update_cancel` → only before install begins
  - `set_update_check_on_launch(bool)` → persists to `state.json`, default `false`
- `state.json` gains `update_check_on_launch`. Unknown fields must still round-trip. Add a `#[serde(default)]` test.
- Unsupported cases, reported as `Unsupported` and not as errors:
  - debug builds (`cfg!(debug_assertions)`), so dev runs never hit the network
  - browser preview (`isDesktop()` is false; the UI never calls the commands)
  - `.deb` and `.msi` installs (notify only)
- Install gates. Refuse with a clear message, and do not exit, when:
  - `savesync::any_running()` is true, or a tracked game process is alive
  - a Save sync operation is in progress
  - before exit, take `SHELF_LOCK` and flush any pending `remember_game` debounce, since library writes are not atomic
- Startup check: runs once, about 3 s after the first shelf load, and only when opted in. It is silent unless an update exists. Failures stay silent on startup and are shown only when the user checks manually.
- Endpoint: `https://github.com/vnt87/G-Spot/releases/latest/download/latest.json`. A debug-only override environment variable lets the manual test point at a local fixture server. Ship no override in release builds.

## Frontend

- `Settings.tsx`: append rows at the end so existing `data-row` indices do not move. Update `settingsNavigation.ts` for the new row count.
  - "Check for updates": A checks. When an update is available, the same row becomes "Install 0.1.1". Status text sits in a polite live region.
  - "Check on launch": on/off toggle, default off.
  - Unsupported installs show the reason text. The row is not hidden, so the user knows why nothing happens.
- Install confirmation: reuse the existing ←/→ + A/B dialog pattern (as used for uninstall and exit).
  - Text: "Install 0.1.1? G-Spot will close and restart." Default focus is Cancel.
  - While downloading, B cancels. After the install starts, B does nothing.
- Startup banner (only when an update is found and the user opted in): one non-blocking line with one action, "Open settings". It does not steal focus from the shelf.
- All new copy goes into `i18n.ts` in English and Vietnamese.
- Errors go through the existing 4.2 s toast pattern.

## Release engineering (prerequisite for any real update)

1. Generate the updater keypair with `npm run tauri -- signer generate`.
   - Public key: `plugins.updater.pubkey` in `tauri.conf.json`.
   - Private key and password: GitHub secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
   - Keep an offline backup. A lost key strands every installed user, because they cannot verify any future update.
2. `tauri.conf.json`:
   - `bundle.createUpdaterArtifacts: true`
   - `plugins.updater.endpoints` set to the URL above
   - `plugins.updater.windows.installMode` set to `passive`
   - NSIS install mode `currentUser`, so no UAC prompt appears (verify)
3. `release.yml`:
   - Pass the signing secrets to the build steps.
   - Produce updater artifacts on every leg. macOS currently builds DMG only, so it also needs the `.app.tar.gz` updater archive.
   - New `scripts/make-update-manifest.mjs` (covered by `node --test`, like the other release scripts). It writes `latest.json` with `version`, `notes`, `pub_date`, and platform keys. The keys must be Tauri's `windows-x86_64`, `linux-x86_64`, `darwin-x86_64`, and `darwin-aarch64`, not the workflow's `macos-*` target names. Each entry holds the artifact URL and its `.sig` contents.
   - Add the updater artifacts and `latest.json` to the file-presence assertions.
   - Keep the draft → attach → undraft order. `latest.json` must be attached before the release is published. `/latest/download/` only resolves for published releases.
4. `scripts/check-version.mjs` stays as is. Every release must bump all three version sources, or the manifest version will not compare as newer.

## Verification

- **Rust unit tests:** platform-key selection, version comparison (the installed version must be older), each install gate, the `state.json` default and round-trip.
- **Node tests:** `make-update-manifest.mjs` with fixture artifacts, including a missing signature and a wrong platform key.
- **Manual release gate** (there is no frontend test harness yet, which is a 0.8 item):
  1. Install 0.1.0 (NSIS, currentUser).
  2. Serve a fixture `latest.json` for 0.1.1 from a local server, through the debug override.
  3. With a controller only: check → install → confirm → app restarts on 0.1.1.
  4. Library, theme, artwork, and Save sync state survive.
  5. Negative cases: tampered `.sig` is rejected; offline shows an error; a running game blocks install; B cancels during download.
  6. Repeat on Ubuntu 22.04 AppImage. Check `.deb` shows notify-only. Repeat on macOS if hardware is available.
- Windows may show SmartScreen or UAC, which need a mouse or keyboard. Record exactly where that happens. If it does, the gamepad-only goal is not met on that platform, and that must be reported as a finding, not hidden.

## Docs to update when this lands

- New ADR `docs/adr/0003-tauri-updater.md`: why the plugin, why minisign, key ownership, rollback stance.
- `ROADMAP.md`: move the 1.0 item and TD-17; update the risk row "Signing keys or update manifests are mismanaged".
- `CHANGELOG.md`, `README.md`, `AGENTS.md` (commands, the new IPC table rows, input map rows for the new Settings rows).

## Phases and sizes

1. **Spike (S):** on Windows, a throwaway 0.1.0 → 0.1.1 NSIS update with the plugin. Confirm currentUser passive install, no UAC, the app relaunches, and the SmartScreen behaviour. Also confirm the core permissions cover event listening.
2. **Release engineering (L):** keys, config, pipeline, manifest script, test release.
3. **Rust module and tests (M).**
4. **Settings UI, dialog, startup banner, i18n, input map (M).**
5. **Manual matrix, docs, ADR (S).**

## Risks

| Risk | Mitigation |
| --- | --- |
| UAC or SmartScreen needs keyboard or mouse | Spike first; use currentUser NSIS; report the gap honestly if it remains |
| Private key lost or leaked | Offline backup; secrets only in CI; document rotation |
| Update closes the app mid-save or during a game | Install gates; take `SHELF_LOCK` before exit |
| Future schema breaks an older binary after rollback | Older binaries must ignore unknown fields; follows the 0.8 schema policy |
| `.deb` user gets an AppImage update | Detect install method; `.deb` is notify-only |
| macOS builds unnotarized | State it in the UI and docs; not solved by this feature |

## Decisions needed before implementation

1. **Install consent:** the plan asks for confirmation before install, since install closes the launcher. The alternative is install on next launch. *Recommended: confirm.*
2. **Check default:** the plan has "check on launch" off by default, with manual check always available. *Recommended.*
3. **Scope:** Tauri edition only in v1. *Recommended.*
4. **Timing:** build now and publish after the 0.8 gates, or wait. *Recommended: build now, publish after the gates.*
