//! `downloads.json`: the download queue, shared by both editions. It is a
//! separate file (the savesync precedent) so the Tauri app's fixed-field
//! `state.json` rewrite cannot drop it. Only mutations persist; download
//! progress stays live from RPC.

use crate::Result;
use crate::job::Job;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// Newest `downloads.json` schema this build understands.
pub const DOWNLOADS_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Downloads {
    pub version: u32,
    pub jobs: Vec<Job>,
}

impl Default for Downloads {
    fn default() -> Self {
        Self {
            version: DOWNLOADS_VERSION,
            jobs: Vec::new(),
        }
    }
}

impl Downloads {
    /// An empty queue at the current schema version.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads the file, or returns an empty queue when it doesn't exist.
    pub fn load(path: &Path) -> Result<Downloads> {
        let mut downloads = match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str::<Downloads>(&text)
                .map_err(|error| format!("Couldn't read {}. {error}", path.display()))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Downloads::new(),
            Err(error) => return Err(format!("Couldn't read {}. {error}", path.display())),
        };
        if downloads.version > DOWNLOADS_VERSION {
            return Err("The download queue was made by a newer G-Spot.".into());
        }
        if downloads.version == 0 {
            downloads.version = DOWNLOADS_VERSION;
        }
        Ok(downloads)
    }

    /// Writes pretty JSON with a trailing newline, via a temporary file.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(".tmp");
        let temporary = std::path::PathBuf::from(temporary);
        fs::write(&temporary, json + "\n")
            .map_err(|error| format!("Couldn't write {}. {error}", temporary.display()))?;
        fs::rename(&temporary, path)
            .map_err(|error| format!("Couldn't write {}. {error}", path.display()))
    }

    pub fn job(&self, game_id: &str) -> Option<&Job> {
        self.jobs.iter().find(|job| job.game_id == game_id)
    }

    pub fn job_mut(&mut self, game_id: &str) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|job| job.game_id == game_id)
    }

    fn index_of(&self, game_id: &str) -> Option<usize> {
        self.jobs.iter().position(|job| job.game_id == game_id)
    }

    /// Adds the job, or replaces the existing one for the same game in place.
    /// Returns whether it replaced an existing job.
    pub fn upsert(&mut self, job: Job) -> bool {
        match self.index_of(&job.game_id) {
            Some(index) => {
                self.jobs[index] = job;
                true
            }
            None => {
                self.jobs.push(job);
                false
            }
        }
    }

    /// Removes the job and returns it. The host decides what happens to the
    /// staging files.
    pub fn remove(&mut self, game_id: &str) -> Option<Job> {
        let index = self.index_of(game_id)?;
        Some(self.jobs.remove(index))
    }

    /// True while any job is actively downloading, fetching or installing —
    /// the header badge counts these.
    pub fn has_active(&self) -> bool {
        self.jobs.iter().any(|job| job.state.is_active())
    }

    /// How many jobs are actively in progress.
    pub fn active_count(&self) -> usize {
        self.jobs.iter().filter(|job| job.state.is_active()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::JobState;
    use tempfile::tempdir;

    fn job(game_id: &str) -> Job {
        Job::plan(game_id, "T", "m", r"C:\data", "C", 100)
    }

    #[test]
    fn missing_file_gives_an_empty_queue() {
        let dir = tempdir().unwrap();
        let downloads = Downloads::load(&dir.path().join("downloads.json")).unwrap();
        assert_eq!(downloads.version, DOWNLOADS_VERSION);
        assert!(downloads.jobs.is_empty());
        assert!(!downloads.has_active());
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("downloads.json");
        let mut downloads = Downloads::new();
        let mut active = job("gog-1");
        active.state = JobState::Downloading;
        active.total_bytes = 10;
        active.downloaded_bytes = 4;
        downloads.upsert(active);
        downloads.upsert(job("gog-2"));
        downloads.save(&path).unwrap();

        let again = Downloads::load(&path).unwrap();
        assert_eq!(downloads.jobs.len(), again.jobs.len());
        assert_eq!(again.job("gog-1").unwrap().state, JobState::Downloading);
        assert_eq!(again.job("gog-1").unwrap().downloaded_bytes, 4);
        assert!(again.has_active());
        assert_eq!(again.active_count(), 1);
    }

    #[test]
    fn newer_versions_are_refused() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("downloads.json");
        fs::write(&path, r#"{"version": 99}"#).unwrap();
        assert!(Downloads::load(&path).is_err());
    }

    #[test]
    fn a_missing_version_is_normalized() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("downloads.json");
        fs::write(&path, r#"{"jobs": []}"#).unwrap();
        let downloads = Downloads::load(&path).unwrap();
        assert_eq!(downloads.version, DOWNLOADS_VERSION);
    }

    #[test]
    fn upsert_adds_then_replaces_in_place() {
        let mut downloads = Downloads::new();
        assert!(!downloads.upsert(job("gog-1")));
        assert!(!downloads.upsert(job("gog-2")));
        assert_eq!(downloads.jobs.len(), 2);
        // Replacing gog-1 keeps its position and reports the replacement.
        let mut replacement = job("gog-1");
        replacement.state = JobState::Installed;
        assert!(downloads.upsert(replacement));
        assert_eq!(downloads.jobs.len(), 2);
        assert_eq!(downloads.jobs[0].game_id, "gog-1");
        assert_eq!(downloads.jobs[0].state, JobState::Installed);
    }

    #[test]
    fn remove_returns_the_job() {
        let mut downloads = Downloads::new();
        downloads.upsert(job("gog-1"));
        downloads.upsert(job("gog-2"));
        let removed = downloads.remove("gog-1").unwrap();
        assert_eq!(removed.game_id, "gog-1");
        assert_eq!(downloads.jobs.len(), 1);
        assert!(downloads.remove("gog-1").is_none());
    }
}
