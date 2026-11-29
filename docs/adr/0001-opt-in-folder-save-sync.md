# 0001 Opt-in, folder-based Save sync

Date: 2026-11-29. Status: accepted. Amended by [0002](0002-git-assisted-save-sync.md).

## Context

G-Spot's roadmap listed "a cloud-sync or always-online service" as a non-goal, and the README said there was no cloud sync. Players with two PCs want their savegames to follow them. Direct peer-to-peer needs both PCs awake together plus discovery, pairing and TLS; a Google Drive integration needs OAuth and a registered app; a NAS needs credentials.

## Decision

Add Save sync as an opt-in feature that is off by default. G-Spot only reads and writes files in a folder the user chooses, so any sync mechanism the user already trusts can carry them (Synology share over a tailnet, Drive for Desktop, Syncthing). G-Spot contains no accounts, OAuth, hosted backend or sync networking of its own (0002 lets it invoke the user's git on a button press). The only internet access is a one-time, cached download of the community Ludusavi manifest after the feature is enabled.

The non-goal is reworded to "a mandatory cloud service". Only GOG and custom games are eligible, because Steam and Epic already sync saves.

## Consequences

- The local-first principle holds for everyone who does not enable the feature.
- Devices write only new, uniquely named, immutable files, because cloud-synced folders create conflicted copies when two devices edit one file. Conflicts are detected from a parent chain and per-device baselines, not clocks.
- Archive contents from the folder are untrusted: restore resolves paths locally and rejects traversal.
- No encryption at rest in v1. A `version` field in each snapshot sidecar leaves room for it.
- Direct p2p, WebDAV and cloud APIs can be added later as `Transport` implementations without changing the engine.
