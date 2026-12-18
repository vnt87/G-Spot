//! A download job and the state machine that moves it through download and
//! install. The host owns the aria2 process, the filesystem and the shelf; this
//! module owns what a job *is*, how its folders are named, and which state
//! transitions are legal.

use serde::{Deserialize, Serialize};

/// Where a job sits in its download-then-install lifecycle. The serde
/// representation (camelCase) doubles as the i18n key both editions look up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum JobState {
    /// Queued, waiting for the daemon to accept it and for a disk-space check.
    #[default]
    Queued,
    /// The magnet is added; aria2 is resolving metadata (DHT) and the file list.
    FetchingMetadata,
    /// Downloading the repack files.
    Downloading,
    /// The user paused it (aria2 is paused).
    Paused,
    /// No progress for a while; the magnet may be dead. Retryable.
    Stalled,
    /// The download finished; the repack's Inno installer is running.
    Installing,
    /// Installed; the game is registered on the shelf.
    Installed,
    /// Failed; see the job's error. Retryable.
    Error,
}

impl JobState {
    /// The stable camelCase key, used by both editions as an i18n key.
    pub fn key(self) -> &'static str {
        match self {
            JobState::Queued => "queued",
            JobState::FetchingMetadata => "fetchingMetadata",
            JobState::Downloading => "downloading",
            JobState::Paused => "paused",
            JobState::Stalled => "stalled",
            JobState::Installing => "installing",
            JobState::Installed => "installed",
            JobState::Error => "error",
        }
    }

    /// True while the job is making progress on its own; the header badge
    /// counts these.
    pub fn is_active(self) -> bool {
        matches!(
            self,
            JobState::FetchingMetadata | JobState::Downloading | JobState::Installing
        )
    }

    /// True once the game is on the shelf; only a re-download leaves it.
    pub fn is_done(self) -> bool {
        matches!(self, JobState::Installed)
    }

    /// True when the job failed and can be retried.
    pub fn is_failed(self) -> bool {
        matches!(self, JobState::Error)
    }

    /// Which moves are legal. Everything not listed is refused, so a bug in a
    /// host cannot silently corrupt the queue.
    pub fn can_transition_to(self, next: JobState) -> bool {
        use JobState::*;
        matches!(
            (self, next),
            // Queued: first dispatch, a pause, or a failed space check.
            (Queued, FetchingMetadata)
                | (Queued, Downloading)
                | (Queued, Paused)
                | (Queued, Error)
            // FetchingMetadata: resolve, start, stall, pause, requeue, fail.
            | (FetchingMetadata, Downloading)
            | (FetchingMetadata, Stalled)
            | (FetchingMetadata, Paused)
            | (FetchingMetadata, Queued)
            | (FetchingMetadata, Error)
            // Downloading: the hub of the machine.
            | (Downloading, Paused)
            | (Downloading, Stalled)
            | (Downloading, Installing)
            | (Downloading, Error)
            | (Downloading, FetchingMetadata)
            | (Downloading, Queued)
            // Paused: resume or give up.
            | (Paused, Downloading)
            | (Paused, FetchingMetadata)
            | (Paused, Stalled)
            | (Paused, Queued)
            | (Paused, Error)
            // Stalled: retry, resume, or fail.
            | (Stalled, FetchingMetadata)
            | (Stalled, Downloading)
            | (Stalled, Paused)
            | (Stalled, Queued)
            | (Stalled, Error)
            // Installing: finish or fail.
            | (Installing, Installed)
            | (Installing, Error)
            // Installed: terminal, but a re-download returns it to the queue.
            | (Installed, Queued)
            // Error: retry.
            | (Error, Queued)
            | (Error, FetchingMetadata)
            | (Error, Downloading)
        )
    }
}

/// One game's download-and-install job. Keyed by `game_id`; the queue holds at
/// most one per game. Fields are public so the editions read and update them
/// directly (the savesync pattern).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Job {
    /// The game this downloads; also the staging folder name.
    pub game_id: String,
    pub title: String,
    /// The FitGirl magnet handed to aria2.
    pub magnet: String,
    /// `<data>/downloads/<game-id>` — where the repack files land and stay.
    pub staging_dir: String,
    /// `<drive>:\Games\<Game>` — where the installer puts the game.
    pub install_dir: String,
    pub state: JobState,
    /// Bytes downloaded so far.
    pub downloaded_bytes: u64,
    /// Total bytes; 0 until aria2 resolves the metadata.
    pub total_bytes: u64,
    /// Current speed in bytes/second. Live from RPC; not persisted on its own.
    pub speed_bytes: u64,
    /// aria2's message when the state is `Error`.
    pub error: Option<String>,
    /// Unix seconds of the last completed-byte change; drives stall detection.
    pub last_progress_at: i64,
    pub created_at: i64,
    pub updated_at: i64,
    /// The exe the heuristic chose in the install folder, once known.
    pub installed_exe: Option<String>,
}

/// Characters Windows forbids in a folder name; each becomes a space.
const INVALID_FOLDER_CHARS: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// A filesystem-safe, case-preserving folder name for a title. Runs of spaces
/// collapse and the result never ends in a space.
pub fn folder_name(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut last_space = true;
    for ch in title.chars() {
        let mapped = if INVALID_FOLDER_CHARS.contains(&ch) || ch.is_control() {
            ' '
        } else {
            ch
        };
        if mapped == ' ' {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(mapped);
            last_space = false;
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    if out.is_empty() {
        out.push_str("Game");
    }
    out
}

/// `<data_dir>\downloads\<game_id>`.
pub fn staging_path(data_dir: &str, game_id: &str) -> String {
    let trimmed = data_dir.trim_end_matches(['\\', '/']);
    format!("{trimmed}\\downloads\\{game_id}")
}

/// `<drive>:\Games\<folder>`, matching the custom-scan location. `drive` is a
/// letter with or without its colon ("C" or "C:").
pub fn install_path(drive: &str, title: &str) -> String {
    let root = drive.trim_end_matches([':', '\\', '/']);
    format!("{root}:\\Games\\{}", folder_name(title))
}

impl Job {
    /// Builds a queued job, computing its staging and install folders.
    /// `data_dir` is the app data folder and `drive` the drive holding it
    /// (normally "C"). `now` is unix seconds.
    pub fn plan(
        game_id: &str,
        title: &str,
        magnet: &str,
        data_dir: &str,
        drive: &str,
        now: i64,
    ) -> Self {
        Self {
            game_id: game_id.to_string(),
            title: title.to_string(),
            magnet: magnet.to_string(),
            staging_dir: staging_path(data_dir, game_id),
            install_dir: install_path(drive, title),
            state: JobState::Queued,
            downloaded_bytes: 0,
            total_bytes: 0,
            speed_bytes: 0,
            error: None,
            last_progress_at: now,
            created_at: now,
            updated_at: now,
            installed_exe: None,
        }
    }

    /// 0.0–1.0, or 0.0 while the total is unknown.
    pub fn progress_ratio(&self) -> f64 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.downloaded_bytes as f64 / self.total_bytes as f64).clamp(0.0, 1.0)
        }
    }

    /// True once every byte has arrived; the host promotes this to Installing.
    pub fn is_complete(&self) -> bool {
        self.total_bytes > 0 && self.downloaded_bytes >= self.total_bytes
    }

    /// Moves the state machine, refusing illegal jumps. Returns whether it moved.
    pub fn set_state(&mut self, next: JobState, now: i64) -> bool {
        if self.state == next || !self.state.can_transition_to(next) {
            return false;
        }
        self.state = next;
        self.updated_at = now;
        true
    }

    pub fn mark_installing(&mut self, now: i64) -> bool {
        self.set_state(JobState::Installing, now)
    }

    pub fn mark_installed(&mut self, exe: String, now: i64) -> bool {
        if self.set_state(JobState::Installed, now) {
            self.installed_exe = Some(exe);
            true
        } else {
            false
        }
    }

    pub fn mark_stalled(&mut self, now: i64) -> bool {
        self.set_state(JobState::Stalled, now)
    }

    /// Records a failure and moves to `Error`; the message is kept for the UI.
    pub fn mark_error(&mut self, message: impl Into<String>, now: i64) -> bool {
        if self.set_state(JobState::Error, now) {
            self.error = Some(message.into());
            true
        } else {
            false
        }
    }

    /// Returns a failed or stalled job to the queue for another try. Progress
    /// is kept: aria2 resumes from its control files.
    pub fn retry(&mut self, now: i64) -> bool {
        if self.set_state(JobState::Queued, now) {
            self.error = None;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_classify_correctly() {
        assert!(JobState::Downloading.is_active());
        assert!(JobState::FetchingMetadata.is_active());
        assert!(JobState::Installing.is_active());
        assert!(!JobState::Queued.is_active());
        assert!(!JobState::Paused.is_active());
        assert!(!JobState::Stalled.is_active());
        assert!(!JobState::Installed.is_active());
        assert!(JobState::Installed.is_done());
        assert!(JobState::Error.is_failed());
        assert!(!JobState::Downloading.is_done());
        assert!(!JobState::Installed.is_failed());
    }

    #[test]
    fn keys_are_camel_case() {
        assert_eq!(JobState::FetchingMetadata.key(), "fetchingMetadata");
        assert_eq!(JobState::Queued.key(), "queued");
        assert_eq!(JobState::Error.key(), "error");
    }

    #[test]
    fn legal_transitions_are_allowed() {
        assert!(JobState::Queued.can_transition_to(JobState::FetchingMetadata));
        assert!(JobState::Queued.can_transition_to(JobState::Downloading));
        assert!(JobState::FetchingMetadata.can_transition_to(JobState::Downloading));
        assert!(JobState::Downloading.can_transition_to(JobState::Installing));
        assert!(JobState::Installing.can_transition_to(JobState::Installed));
        assert!(JobState::Error.can_transition_to(JobState::Queued));
        assert!(JobState::Stalled.can_transition_to(JobState::Downloading));
        assert!(JobState::Paused.can_transition_to(JobState::Downloading));
        assert!(JobState::Installed.can_transition_to(JobState::Queued));
    }

    #[test]
    fn illegal_transitions_are_refused() {
        assert!(!JobState::Queued.can_transition_to(JobState::Installed));
        assert!(!JobState::Queued.can_transition_to(JobState::Installing));
        assert!(!JobState::Installing.can_transition_to(JobState::Downloading));
        assert!(!JobState::Installed.can_transition_to(JobState::Downloading));
        assert!(!JobState::Error.can_transition_to(JobState::Installed));
        assert!(!JobState::Paused.can_transition_to(JobState::Installed));
    }

    #[test]
    fn folder_names_are_safe_and_cased() {
        assert_eq!(
            folder_name("Hollow Knight: Silksong"),
            "Hollow Knight Silksong"
        );
        assert_eq!(folder_name("  spaced   out  "), "spaced out");
        assert_eq!(folder_name("C:/bad\\chars|here"), "C bad chars here");
        assert_eq!(folder_name("???"), "Game");
        assert_eq!(folder_name(""), "Game");
        assert_eq!(folder_name("Frostpunk 2"), "Frostpunk 2");
    }

    #[test]
    fn paths_are_built_as_expected() {
        assert_eq!(
            staging_path(r"C:\data", "gog-1"),
            r"C:\data\downloads\gog-1"
        );
        assert_eq!(
            staging_path(r"C:\data\", "gog-1"),
            r"C:\data\downloads\gog-1"
        );
        assert_eq!(
            install_path("C", "Hollow Knight"),
            r"C:\Games\Hollow Knight"
        );
        assert_eq!(install_path("C:", "Frostpunk 2"), r"C:\Games\Frostpunk 2");
        assert_eq!(install_path(r"C:\", "X"), r"C:\Games\X");
    }

    #[test]
    fn plan_computes_dirs_and_starts_queued() {
        let job = Job::plan(
            "gog-1",
            "Hollow Knight",
            "magnet:?xt=x",
            r"C:\data",
            "C",
            1000,
        );
        assert_eq!(job.state, JobState::Queued);
        assert_eq!(job.staging_dir, r"C:\data\downloads\gog-1");
        assert_eq!(job.install_dir, r"C:\Games\Hollow Knight");
        assert_eq!(job.created_at, 1000);
        assert_eq!(job.updated_at, 1000);
        assert_eq!(job.downloaded_bytes, 0);
        assert!(job.error.is_none());
    }

    #[test]
    fn progress_and_completion() {
        let mut job = Job::plan("g", "T", "m", r"C:\d", "C", 0);
        assert_eq!(job.progress_ratio(), 0.0);
        assert!(!job.is_complete());
        job.total_bytes = 100;
        job.downloaded_bytes = 50;
        assert!((job.progress_ratio() - 0.5).abs() < 1e-9);
        assert!(!job.is_complete());
        job.downloaded_bytes = 100;
        assert!(job.is_complete());
        assert_eq!(job.progress_ratio(), 1.0);
    }

    #[test]
    fn set_state_follows_the_machine() {
        let mut job = Job::plan("g", "T", "m", r"C:\d", "C", 0);
        assert!(!job.set_state(JobState::Installed, 1));
        assert_eq!(job.state, JobState::Queued);
        assert!(job.set_state(JobState::FetchingMetadata, 1));
        assert!(job.set_state(JobState::Downloading, 2));
        assert!(job.set_state(JobState::Installing, 3));
        assert!(job.set_state(JobState::Installed, 4));
        assert_eq!(job.state, JobState::Installed);
        assert_eq!(job.updated_at, 4);
    }

    #[test]
    fn mark_error_records_and_recovers() {
        let mut job = Job::plan("g", "T", "m", r"C:\d", "C", 0);
        job.set_state(JobState::Downloading, 1);
        assert!(job.mark_error("dead magnet", 2));
        assert_eq!(job.state, JobState::Error);
        assert_eq!(job.error.as_deref(), Some("dead magnet"));
        assert!(job.retry(3));
        assert_eq!(job.state, JobState::Queued);
        assert!(job.error.is_none());
    }

    #[test]
    fn mark_installed_records_the_exe() {
        let mut job = Job::plan("g", "T", "m", r"C:\d", "C", 0);
        job.set_state(JobState::Downloading, 1);
        job.set_state(JobState::Installing, 2);
        assert!(job.mark_installed(r"C:\Games\T\game.exe".into(), 3));
        assert_eq!(job.state, JobState::Installed);
        assert_eq!(job.installed_exe.as_deref(), Some(r"C:\Games\T\game.exe"));
    }
}
