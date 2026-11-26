# Epic uninstall recovery and manual shelf removal

## Problem

Epic's uninstaller can outlive G-Spot and keep installation state ambiguous until Epic Games Launcher exits. If G-Spot closes first, its in-memory wait is lost. The game can remain as an orphaned shelf entry with no current way to remove it.

## Chosen behavior

- Never remove a game merely because its Epic uninstaller was launched.
- Persist the Epic game ID and its current install location as uninstall-pending before starting its uninstaller.
- When G-Spot can verify the Epic installation is gone, remove the game and clear its pending record. Reconcile on shelf load and when launcher scanning is run.
- If Epic still reports the installation or the result is inconclusive, keep both the shelf entry and pending record so a later check can retry. Do not silently delete on uncertainty.
- Add a separate, explicitly confirmed **Remove from G-Spot** action for any shelf entry. It removes the shortcut and G-Spot-managed artwork (and associated hidden GOG DLC records) but never invokes an uninstaller or deletes game files.
- Keep uninstall and shelf removal distinct in copy and behavior. The removal confirmation must say that it only removes the entry from G-Spot.

## Interaction and safety

- The existing game-management flow must expose both uninstall and remove-from-shelf actions, including when no uninstaller can be found.
- Both actions remain reachable using keyboard and gamepad. Cancel remains the default focused action; removal requires its own confirmation.
- A failed or canceled uninstaller leaves the game in the library. Pending reconciliation is limited to Epic games for which G-Spot started an uninstall.
- Removing a parent game also removes its hidden GOG DLC records, matching existing uninstall cleanup.

## Persistence and verification

- Store pending Epic app IDs and their install locations in the existing state file with a serde default, so older state files remain valid.
- Reconciliation uses Epic installation manifests as the authoritative installed-state signal. A readable manifest scan that finds no matching app confirms removal; an inaccessible manifest directory or unreadable manifest that could match is inconclusive and must not delete.
- If the same Epic app ID reappears at a different install location, treat that as a reinstall: clear the old pending record and keep the shelf entry.
- Keep pending records if the Epic state cannot be read, allowing a future startup or launcher rescan to retry.
- No new permissions, dependencies, or executable-launch capabilities.

## Tests

- Rust: old state files deserialize with no pending records; pending app IDs and install locations round-trip; reconciliation removes only confirmed-uninstalled Epic games, preserves installed/unknown cases, and clears pending state for a reinstall at a different location; manual removal never launches an uninstaller and removes the intended game/DLC records.
- Frontend: both removal and uninstall actions are distinctly labelled, correctly confirmed, localized in English and Vietnamese, and keyboard/gamepad reachable.
- Regression: existing Steam/GOG/Epic uninstall verification behavior remains intact.

## Not included

- Automatically removing shortcuts simply because their executable or manifest is missing when no G-Spot uninstall is pending.
- Removing installed game files as part of **Remove from G-Spot**.
- Periodic background polling of Epic Games Launcher.
