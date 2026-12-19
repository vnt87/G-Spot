# Downloads: fetch a FitGirl repack and install it without leaving the app

Status: phases 0–6 shipped. A job with no progress for 120 s shows as stalled
(crate), and stalled or failed jobs offer "Search on FitGirl" as the fallback.
Still to do by hand: the manual end-to-end check below. Decisions below are
locked; the plan is phased so each phase ships on its own.

## Goal

A Discovery game that has a FitGirl repack gets a **Download** option in its
open menu instead of the FitGirl search. Choosing it queues the game's magnet,
the launcher downloads it in the background with a bundled `aria2c`, runs the
repack's Inno Setup installer silently, and registers the installed game on
the shelf — all without leaving G-Spot. A Downloads screen (both editions)
shows progress and manages the queue.

## Decisions

- **Editions:** Tauri and GPUI. Windows only, like Discovery. The iced
  prototype is out of scope.
- **Modal:** for a game with a magnet, Download replaces the FitGirl search;
  the store page and Appnetica search stay. Games without a repack keep all
  three current options.
- **Install location:** `<drive>:\Games\<Game>`, matching the custom-scan
  location, so a game is found even if registration fails. The drive is the
  one holding the app data folder (normally `C:`); the Downloads screen shows
  the resolved path.
- **Staging:** the torrent downloads into `<data>/downloads/<game-id>/`.
  Repack files stay there after install; the Downloads screen offers deleting
  them (no silent seeding, no auto-clean).
- **Exe choice:** after install, pick the game's exe by heuristic — an exe
  whose name matches the title wins, else the largest non-uninstaller exe
  directly in the install folder (recursive fallback). Register it; the user
  can re-pick if the guess is wrong.
- **Install:** Inno Setup flags already used for GOG uninstalls:
  `/VERYSILENT /SP- /SUPPRESSMSGBOXES /NORESTART` plus `/DIR=<install dir>`.
  UAC still shows an elevation prompt, so "silent" is not "unattended".
- **Downloader:** `aria2c` as a bundled sidecar (pinned version, committed
  like `catalog.json`; single static exe, ~5 MB, native magnet support, JSON-RPC
  interface). It is a tracked child process killed on exit (the mingw build's
  `--daemon` is broken), on a fixed localhost port probed from 6800 up.
- **Shared crate:** new `crates/downloads` (`gspot-downloads`), following the
  savesync convention: pure logic, no Tokio, no network. It owns the job state
  machine, the aria2 RPC protocol types, the queue persistence model, the disk
  space and exe heuristics, and the aria2 argument builder. Each edition owns
  spawning aria2, polling RPC (reqwest / ureq on its background executor) and
  rendering.
- **Persistence:** `downloads.json` beside `library.json` (the savesync
  precedent), shared by both editions. It sidesteps the Tauri `state.json`
  fixed-field rewrite dropping unknown keys. Progress stays live from RPC; only
  mutations persist. On restart, unfinished jobs are re-added by magnet with
  the same staging folder, so aria2 resumes from its `.aria2` control files;
  no aria2 session file is used.
- **Reachability:** header button with an active-downloads badge (both
  editions), the `D` key on the shelf, and a Settings row — keyboard, gamepad
  and pointer all reach it.
- **Catalog:** a maintainer step fetches each game's FitGirl page and records
  the magnet; `CatalogGame` gains an optional `fitgirlMagnet` field and the
  catalog schema bumps to 2 (revision 6). Optional, so repack-less games are
  untouched.

## Plan

1. **Catalog magnets.** Add `fitgirl_magnet` to `CatalogGame` with validation,
   `has_magnet` on `MatchedGame`, a `download_magnet` lookup, and schema 2.
   Add `tools/catalog/fitgirl-fetch.mjs` (search FitGirl by title, match the
   post title, extract the first magnet) and a `--magnets` merge step in
   `build_catalog`. Rebuild `catalog.json` (schema 2, revision 6).
2. **`gspot-downloads` crate.** Job model and queue persistence, state machine
   (queued / fetching metadata / downloading / paused / stalled / installing /
   installed / error), aria2 RPC request and response handling, aria2 argument
   builder and port probe, disk-space and exe heuristics, install command
   builder. Unit-tested; no network, no Tokio.
3. **Sidecar.** Commit the pinned `aria2c.exe`; both build scripts copy it
   beside the app exe; runtime resolution looks beside `current_exe` first and
   falls back to the repo copy in debug builds. Smoke-test spawn + RPC.
4. **Tauri integration.** `src-tauri/src/downloads.rs`: commands
   (`downloads_status`, `downloads_start`, pause/resume/cancel/retry,
   `downloads_open_folder`, `downloads_remove_files`), aria2 process and poll
   thread, `downloads://state` events, install and shelf registration.
   Frontend: Download option in the open menu, Downloads screen, header badge,
   Settings row, i18n en+vi.
5. **GPUI integration.** `Screen::Downloads` with the same actions and the
   same reachability, background-executor polling reporting back via
   `cx.spawn` + `this.update`, i18n en+vi with the parity test updated.
6. **Polish.** Metadata-fetch timeout with a visible stalled state and a
   fallback to the search page, reduced-motion handling, ROADMAP/AGENTS.md/
   README updates, end-to-end check on the dev machine.

## Verification

- `cargo test` for `gspot-downloads`, `gspot-discovery`, `src-tauri` and
  gpui-app; `npx tsc --noEmit`; `npm run build`; the Node test suites.
- Manual, both editions: queue a repack game, watch progress and speed, pause
  and resume, cancel, close and reopen the launcher mid-download (resume),
  let it finish, confirm the silent install, the shelf entry and its launch,
  the re-pick path, deleting repack files, and the stalled fallback on a dead
  magnet.

## Risks

- **Magnet health:** repack torrents rot; a dead one must surface a stalled
  state and the search fallback rather than sit at 0% forever.
- **Disk space:** FitGirl repacks need roughly twice the final size mid-install;
  a pre-flight free-space check is mandatory before download and again before
  install.
- **FitGirl scrape fragility:** the site is WordPress and magnets move; the
  fetch script is a maintainer tool and every miss is reported, never guessed.
- **Exe ambiguity:** the heuristic can pick wrong; the re-pick path covers it.
- **Bundle size:** ~5 MB sidecar against the project's minimal-dependencies
  principle; accepted deliberately.
- **UAC:** the installer's elevation prompt breaks full unattended installs.
