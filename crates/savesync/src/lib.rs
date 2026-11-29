//! Savegame sync core for G-Spot.
//!
//! The crate is UI-free and network-free: it resolves save locations from the
//! Ludusavi manifest, packs them into immutable snapshots, decides what to do
//! with a pure state machine and moves snapshots through a [`Transport`]. The
//! host app owns HTTP (manifest download) and the user interface. The only
//! other outside contact is [`git`], which spawns the user's own `git` when
//! the host asks (ADR 0002); the crate has no network code of its own.

pub mod config;
pub mod engine;
pub mod git;
pub mod manifest;
pub mod paths;
pub mod snapshot;
pub mod sync;
pub mod transport;

pub use config::{GameSync, SyncConfig};
pub use engine::{ConflictPolicy, Decision};
pub use manifest::Manifest;
pub use snapshot::SnapshotMeta;
pub use sync::{Action, Choice, ChoiceReason, Env, GameRef, Outcome};
pub use transport::{FolderTransport, Transport};

/// Errors are user-facing sentences, matching the host's `Result<_, String>`.
pub type Result<T> = std::result::Result<T, String>;

/// Per-game size cap default, in megabytes.
pub const DEFAULT_SIZE_CAP_MB: u64 = 200;
/// Snapshots kept per game, both in the sync folder and in local backups.
pub const KEEP_VERSIONS: usize = 5;
/// Two timestamps closer than this many seconds are too close to auto-resolve.
pub const CLOSE_SECONDS: i64 = 5;

/// Only GOG and custom games sync. Stores that already provide cloud saves
/// (Steam, Epic) and anything launched through a `steam://` URL do not.
pub fn eligible(game_id: &str, exe: &str) -> bool {
    let exe = exe.trim().to_ascii_lowercase();
    if exe.starts_with("steam://") {
        return false;
    }
    game_id.starts_with("gog-") || game_id.starts_with("custom-")
}

pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 15) as usize] as char);
    }
    out
}

/// Lowercase ASCII slug for folder names.
pub fn slug(value: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        out.push_str("game");
    }
    out.truncate(80);
    while out.ends_with('-') {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eligibility_is_limited_to_gog_and_custom() {
        assert!(eligible("gog-1207658924", r"C:\Games\a.exe"));
        assert!(eligible("custom-abc", r"C:\Games\a.exe"));
        assert!(!eligible("steam-440", ""));
        assert!(!eligible("epic-foo", r"C:\a.exe"));
        assert!(!eligible("custom-abc", "steam://rungameid/440"));
        assert!(!eligible("custom-abc", " STEAM://rungameid/440"));
    }

    #[test]
    fn slug_is_filesystem_safe() {
        assert_eq!(slug("The Witcher 3: Wild Hunt"), "the-witcher-3-wild-hunt");
        assert_eq!(slug("../../etc"), "etc");
        assert_eq!(slug("???"), "game");
    }
}
