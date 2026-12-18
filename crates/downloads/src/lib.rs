//! FitGirl repack downloads for G-Spot, shared by the Tauri and GPUI editions.
//!
//! A Discovery game that carries a FitGirl magnet gets a Download option: the
//! launcher queues the magnet, fetches the repack with a bundled `aria2c`, runs
//! the repack's Inno Setup installer silently, and registers the game on the
//! shelf. This crate is UI-free and network-free. It owns the job model and
//! state machine ([`job`]), the `downloads.json` queue ([`queue`]), the aria2
//! command line, sidecar location, JSON-RPC protocol and status mapping
//! ([`aria2`]), and the disk,
//! exe and installer heuristics ([`heuristics`]). The host owns spawning
//! aria2c, polling it over HTTP, the filesystem, and the shelf.

pub mod aria2;
pub mod heuristics;
pub mod job;
pub mod queue;

pub use aria2::{
    RemoteStatus, apply_status, daemon_args, parse_gid, parse_status, probe_port, sidecar_path,
    tell_status,
};
pub use heuristics::{
    ExeCandidate, download_space_needed, has_room, install_command, install_space_needed, pick_exe,
    pick_installer,
};
pub use job::{Job, JobState, folder_name, install_path, staging_path};
pub use queue::{DOWNLOADS_VERSION, Downloads};

/// Errors are user-facing sentences, matching the host's `Result<_, String>`.
pub type Result<T> = std::result::Result<T, String>;

/// Unix seconds now. The host passes this into every crate call so the crate
/// stays deterministic under test.
pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
