# Savegame Sync design

Status: approved in a design interview on 2026-11-29. Implementation is phased (M1–M3 below).

## Goal

Two PCs that both run G-Spot and both have the same game installed can keep that game's savegames in step through a **sync folder** both PCs can reach (a Synology share over a tailnet, a Google Drive for Desktop folder, Syncthing, a USB stick). G-Spot only reads and writes files in that folder, so it contains no account, OAuth or networking code for sync itself.

## Non-goals

Amended by [ADR 0002](../../adr/0002-git-assisted-save-sync.md): the app may run the user's own `git` on a Settings button press when the sync folder is a git clone. This spec's transport design is unchanged.

- Direct peer-to-peer transport, WebDAV, and the Google Drive API (the `Transport` trait leaves room for them).
- Encryption at rest (the snapshot envelope has a `version` field so it can be added).
- Registry-based saves, Linux/macOS save paths and Proton prefixes. v1 is Windows-to-Windows, files only.
- Steam and Epic games. Their stores already sync saves. Sync never touches or disables a store's own cloud.
- Replacing `ROADMAP.md`'s local-first principle. Sync is **opt-in and off by default**. The old non-goal "cloud-sync or always-online service" is rewritten as "no mandatory cloud service".

## Eligibility

Enforced in Rust (`gspot_savesync::eligible`), never in the frontend:

- The game id starts with `gog-` or `custom-`, and
- its launch target is not a `steam://` URL.

Anything else is reported as "store handles saves".

## Finding saves

- Locations come from the community **Ludusavi manifest** (MIT). It is fetched only after the user enables Save Sync, cached with its ETag, refreshed at most weekly or on demand, and used from the cache offline.
- A game's **sync key** is its manifest entry name. GOG games match by GOG id, custom games by normalised title, and if neither matches, the user picks or creates a key.
- Games with no manifest match use **Locate saves manually**: the user picks a folder with the native picker and this PC stores the path. Its placeholder is `<custom>`.
- Manifest entries are restricted to `save`-tagged files for Windows. Entries that need `<storeUserId>` are skipped. A game that only has registry entries is `unsupported`.
- Snapshot entries are stored as `<placeholder>/<relative path>` (for example `winLocalAppData/Game/save1.dat`). Each PC resolves placeholders to its own folders, so usernames and drive layouts may differ.

## Sync folder layout (immutable writes)

```text
<sync folder>/
  devices/<device-id>.json
  games/<key-slug>/
    <utc>-<device8>-<hash8>.zip     snapshot
    <utc>-<device8>-<hash8>.json    sidecar, written last (the commit marker)
```

Devices only ever create new, uniquely named files, so cloud-sync clients never produce "conflicted copy" files. There is no mutable "latest" file.

Sidecar (`SnapshotMeta`): `version`, `key`, `hash`, `parents` (the **ids** of the heads this snapshot was based on), `deviceId`, `deviceName`, `createdUtc`, `size`, `fileCount`. Parents are ids, not content hashes, so returning to older content can never hide a head.

- **hash**: SHA-256 over the sorted list of `(entry name, file SHA-256)`, so it does not depend on zip metadata or timestamps.
- **head**: a snapshot whose id is not named as a parent of any other snapshot. Heads with identical content collapse to the newest. One head is the current version. Two or more heads are a conflict.
- Remote retention: the newest 5 snapshots plus all unresolved heads, pruned only by a push.

## Change detection

Each device stores, per game, a **baseline**: the hash it last synced. The decision (a pure function, `engine::decide`) compares the local hash, the baseline and the remote heads:

| Baseline | Local | Remote | Result |
| --- | --- | --- | --- |
| none | files | none | Push |
| any | none | head | Pull (nothing local is at risk, so restoring is safe) |
| any | none | none | Up to date |
| none | files | head, same hash | Up to date |
| none | files | head, different hash | **Ask** (first sync) |
| set | changed | same as baseline | Push |
| set | same | changed | Pull |
| set | changed | changed, or 2+ heads | **Conflict** |
| set | any | none | Push (re-seed) |

Clocks are never used to decide a conflict. They are shown in the UI and used for one tie-break.

## Conflicts and first sync

- First sync with data on both sides always asks: **Keep this PC's saves** or **Use the other PC's**.
- A conflict is resolved automatically by keeping the newer side (newest local file mtime against the head's `createdUtc`). The other side is kept as a backup, and a notice is shown. If the two times are within 5 seconds, the user is asked.
- Resolving to the local side pushes a snapshot whose `parents` lists every head, which collapses multiple heads to one. Resolving to the remote side pulls and, when there were several heads, pushes the same state with all heads as parents.

Refinement from implementation: a first sync only asks when both sides hold different data. An empty folder simply receives this PC's saves, and a PC with no saves simply restores.

## Safety

- Every operation that overwrites local files first snapshots them into `<data>/savesync/backups/<key>/`, keeping the last 5. The game menu can restore any of them.
- Restore never writes to a path read from the archive. Entries are mapped through locally resolved roots and rejected if they contain `..`, a root, a drive prefix or a backslash trick (zip-slip).
- Windows folder placeholders come from environment variables, except `winDocuments`, which is read from the registry so OneDrive-redirected Documents folders resolve correctly.
- Saves over the cap (200 MB per game by default, adjustable) are not synced and the game shows a visible "too large" status.
- Sync is refused while the game process is running.
- The sync folder is checked with a 5 second timeout. Launching a game never waits longer, and a failed sync never blocks a launch. Failed pushes are queued in `savesync.json` and retried at the next start or window focus.

## Automatic behaviour (M2)

- **Pull before launch**, **push after exit**, for eligible games with sync enabled whose launch is tracked.
- If a launch turns out to be untracked, the game is "manual only".
- When a decision needs the user, the launch continues, the sync is skipped, and a `save-sync-result` event surfaces the prompt.

## Config

`<data dir>/savesync.json`, owned by the crate (never `state.json`, which the Tauri app rewrites from a fixed field set). Fields: `version`, `enabled`, `folder`, `deviceId`, `deviceName`, `sizeCapMb`, `manifest` (etag, fetched time), `games` (per game id: `key`, `enabled`, `manualDir`, `baseline`, `lastStatus`, `lastSyncedUtc`), `pendingPushes`.

## Code layout

New crate `crates/savesync` (`gspot-savesync`), referenced by path from `src-tauri`; `gpui-app` adopts it in M3. It has no Tokio dependency and no network code. HTTP fetching of the manifest is done by the host app.

Modules: `manifest`, `paths`, `snapshot`, `engine`, `transport`, `config`, `sync` (orchestration).

## Tauri commands

| Command | Purpose |
| --- | --- |
| `savesync_status` | Config summary, eligibility and last status per game |
| `savesync_configure` | Enable/disable, folder, device name, size cap |
| `savesync_refresh_manifest` | Fetch and cache the Ludusavi manifest |
| `savesync_enable_game` | Per-game toggle and key/manual folder |
| `savesync_remote_games` | Keys already present in the sync folder |
| `savesync_run` | `sync`, `push`, `pull` for one game |
| `savesync_resolve` | Apply the user's first-sync/conflict choice |
| `savesync_backups` / `savesync_restore` | List and restore local backups |

## UI

- Settings gets a **Save sync** section: enable toggle, folder picker, device name, manifest status/refresh, size cap, "enable for all detected games", last-sync line. English and Vietnamese strings.
- Cards show a small status badge when sync is on: synced, needs push, needs pull, conflict, unsupported, error.
- **S** (keyboard) and **Select / Back (button 8)** (gamepad) open the focused game's Save sync dialog: Sync now, Push, Pull, Restore backup, Locate saves. First-sync and conflict choices use the uninstall dialog pattern: ←/→, Enter/A confirm, Esc/B cancel, default focus on the safe option.

Note: the interview proposed LB for the gamepad shortcut, but holding LB already toggles background music and LB/RB switch Settings tabs, so Select is used instead.

## Implementation status

- The `gspot-savesync` crate has unit tests for the decision table, parent chains, zip-slip rejection, placeholder resolution and a two-device simulation sharing one folder.
- The Tauri edition was driven end to end in the native app on one PC: configure, real manifest download (13,996 games), enable a custom game, first push, up-to-date check, pull over modified and deleted saves, a real tracked `launch_game` (pull before, push after exit), backups, restore and the remote game list.
- The GPUI edition has a `savesync` module sharing the same files and crate, a Settings tab, the per-game dialog and card badges. It builds, its tests pass and it launches; its screens were not exercised by hand.
- Not yet verified: two physical PCs through a real NAS or cloud-drive folder, and the first-sync and conflict dialogs on screen in either edition.

## Phases

- **M1** crate core and tests, Tauri commands, Settings and the per-game dialog with manual push/pull/restore.
- **M2** automatic pull-before-launch and push-after-exit, conflict handling, retry queue.
- **M3** GPUI parity, `ROADMAP.md`/README updates, glossary and decision record.

Release gate: the crate's unit and two-device simulation tests, plus a manual two-PC smoke test through a real shared folder.
