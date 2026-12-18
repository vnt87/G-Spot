# Glossary

Terms used in G-Spot's domain model. Keep definitions short and use these names in code and docs.

## Save sync

- **Git-assisted sync**: using a sync folder that is a git clone, with Settings buttons that run the user's own `git` pull and push. See ADR 0002.

- **Sync folder**: the folder both PCs can reach (NAS share, cloud-drive folder, Syncthing). The only place Save sync reads or writes besides local data.
- **Sync key**: the shared identity of a game across PCs. For manifest games it is the Ludusavi entry name; for others it is a name the user chose or linked.
- **Snapshot**: one immutable archive of a game's save files plus a JSON sidecar, written once and never edited.
- **Head**: a snapshot that no other snapshot lists as a parent. One head is the current version; several heads are a conflict.
- **Baseline**: the content hash a PC last synced for a game. Change detection compares the local hash and remote heads against it, never clocks.
- **Device**: one G-Spot install, identified by a random id and an editable name.
- **Backup**: a local snapshot taken before any operation that overwrites local saves. The last five per game are kept.
- **Manifest**: the community Ludusavi list of where games keep saves, reduced to Windows save-tagged files and GOG ids.
- **Eligible game**: a GOG (`gog-*`) or custom (`custom-*`) game not launched through a `steam://` URL.
- **Discovery**: the browse-only shelf of catalog games matched to this PC's hardware. Never part of the library.
- **Tier**: a 1-6 rating of a CPU or GPU used to compare hardware with game requirements. Approximate by design.
