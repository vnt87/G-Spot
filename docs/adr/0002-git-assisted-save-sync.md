# 0002 Git-assisted Save sync

Date: 2026-11-29. Status: accepted. Amends [0001](0001-opt-in-folder-save-sync.md).

## Context

A sync folder that is a local clone of a private git repository already works by hand: snapshots are immutable, uniquely named files, so a rebase replays cleanly, and git adds version history that a NAS or cloud drive does not. Doing the pull and push in a terminal is the only friction.

## Decision

G-Spot may run the user's own `git` against the sync folder when the user presses a button in Settings. It adds no accounts, OAuth, tokens, hosted backend or sync networking code of its own. Network access is performed by `git` under whatever credentials the user already set up (on Windows, Git Credential Manager). The 0001 statement "G-Spot contains no accounts, OAuth, hosted backend or sync networking" is reworded to: the app contains none of its own, and may invoke the user's git.

Rules: no shell, fixed arguments; non-interactive (a missing login fails fast); a timeout; no force push; credentials stripped from any output shown; nothing runs automatically on launch or exit; nothing is written into the repository except through git. The `Transport` trait and the sync engine are unchanged.

## Consequences

- Saves live unencrypted on the git host. There is still no encryption at rest.
- History only grows. Retention deletes files from the working tree but not from history. GitHub rejects files over 100 MB and discourages repositories over 1 GB.
- A rebase conflict is resolved by the user with git, or aborted from the app.
- Automatic pull before launch and push after exit would be a separate decision.
