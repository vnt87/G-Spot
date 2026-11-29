//! The pure sync state machine. No I/O, no clocks: everything it needs is passed in.

use crate::CLOSE_SECONDS;
use crate::snapshot::SnapshotMeta;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    UpToDate,
    /// Send the local state to the sync folder.
    Push,
    /// Apply the remote head locally.
    Pull { head: SnapshotMeta },
    /// First sync with data on both sides: the user must pick a direction.
    AskFirstSync { head: SnapshotMeta },
    /// Both sides changed since the baseline, or the folder has several heads.
    /// `heads` is newest first.
    Conflict { heads: Vec<SnapshotMeta> },
}

/// What to do with a conflict without asking the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictPolicy {
    KeepLocal,
    KeepRemote,
    Ask,
}

/// Current versions in a game's folder: snapshots no other snapshot names as a
/// parent. Snapshots with identical content collapse to the newest one.
/// Newest first.
pub fn heads(snapshots: &[SnapshotMeta]) -> Vec<SnapshotMeta> {
    let referenced: HashSet<&str> = snapshots
        .iter()
        .flat_map(|snapshot| snapshot.parents.iter().map(String::as_str))
        .collect();
    let mut heads: Vec<SnapshotMeta> = snapshots
        .iter()
        .filter(|snapshot| !referenced.contains(snapshot.id().as_str()))
        .cloned()
        .collect();
    heads.sort_by_key(|snapshot| std::cmp::Reverse(snapshot.id()));
    let mut seen = HashSet::new();
    heads.retain(|snapshot| seen.insert(snapshot.hash.clone()));
    heads
}

/// `local` is the hash of this PC's save set, or `None` when it has no files.
/// `baseline` is the hash this PC last synced.
pub fn decide(local: Option<&str>, baseline: Option<&str>, snapshots: &[SnapshotMeta]) -> Decision {
    let heads = heads(snapshots);
    let Some(local) = local else {
        // Nothing local is at risk, so restoring is safe.
        return match heads.first() {
            Some(head) => Decision::Pull { head: head.clone() },
            None => Decision::UpToDate,
        };
    };
    match heads.len() {
        0 => Decision::Push,
        1 => {
            let head = &heads[0];
            if head.hash == local {
                return Decision::UpToDate;
            }
            let Some(baseline) = baseline else {
                return Decision::AskFirstSync { head: head.clone() };
            };
            let local_changed = local != baseline;
            let remote_changed = head.hash != baseline;
            match (local_changed, remote_changed) {
                (true, false) => Decision::Push,
                (false, true) => Decision::Pull { head: head.clone() },
                (true, true) => Decision::Conflict { heads },
                (false, false) => Decision::UpToDate,
            }
        }
        _ => Decision::Conflict { heads },
    }
}

/// Newer side wins; a near tie asks. `local_newest` is the newest local file
/// modification time and `remote_created` the head's creation time.
pub fn conflict_policy(local_newest: Option<i64>, remote_created: i64) -> ConflictPolicy {
    match local_newest {
        None => ConflictPolicy::KeepRemote,
        Some(local) if (local - remote_created).abs() < CLOSE_SECONDS => ConflictPolicy::Ask,
        Some(local) if local > remote_created => ConflictPolicy::KeepLocal,
        Some(_) => ConflictPolicy::KeepRemote,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(created: i64, device: &str, hash: &str, parents: &[&SnapshotMeta]) -> SnapshotMeta {
        SnapshotMeta {
            version: 1,
            key: "k".into(),
            hash: hash.into(),
            parents: parents.iter().map(|p| p.id()).collect(),
            device_id: device.into(),
            device_name: device.into(),
            created_utc: created,
            size: 1,
            file_count: 1,
        }
    }

    #[test]
    fn heads_follow_the_parent_chain() {
        let a = snap(10, "aaaaaaaa", "h1", &[]);
        let b = snap(20, "bbbbbbbb", "h2", &[&a]);
        assert_eq!(heads(&[a.clone(), b.clone()]), vec![b.clone()]);
        let c = snap(30, "aaaaaaaa", "h3", &[&a]);
        let found = heads(&[a, b.clone(), c.clone()]);
        assert_eq!(found, vec![c, b]);
    }

    #[test]
    fn returning_to_old_content_does_not_hide_the_head() {
        let a = snap(10, "aaaaaaaa", "h1", &[]);
        let b = snap(20, "aaaaaaaa", "h2", &[&a]);
        let c = snap(30, "aaaaaaaa", "h1", &[&b]);
        assert_eq!(heads(&[a, b, c.clone()]), vec![c]);
    }

    #[test]
    fn identical_content_heads_collapse() {
        let a = snap(10, "aaaaaaaa", "same", &[]);
        let b = snap(11, "bbbbbbbb", "same", &[]);
        assert_eq!(heads(&[a, b.clone()]), vec![b]);
    }

    #[test]
    fn decision_table() {
        let none: [SnapshotMeta; 0] = [];
        let head = snap(10, "aaaaaaaa", "remote", &[]);
        let one = [head.clone()];

        assert_eq!(decide(None, None, &none), Decision::UpToDate);
        assert_eq!(decide(Some("l"), None, &none), Decision::Push);
        assert_eq!(decide(Some("l"), Some("b"), &none), Decision::Push);
        assert_eq!(
            decide(None, None, &one),
            Decision::Pull { head: head.clone() }
        );
        assert_eq!(decide(Some("remote"), None, &one), Decision::UpToDate);
        assert_eq!(
            decide(Some("l"), None, &one),
            Decision::AskFirstSync { head: head.clone() }
        );
        // Baseline equals the remote head: only local changed.
        assert_eq!(decide(Some("l"), Some("remote"), &one), Decision::Push);
        // Baseline equals local: only remote changed.
        assert_eq!(
            decide(Some("b"), Some("b"), &one),
            Decision::Pull { head: head.clone() }
        );
        // Both moved away from the baseline.
        assert_eq!(
            decide(Some("l"), Some("b"), &one),
            Decision::Conflict {
                heads: vec![head.clone()]
            }
        );
    }

    #[test]
    fn several_heads_are_a_conflict() {
        let a = snap(10, "aaaaaaaa", "h1", &[]);
        let b = snap(11, "bbbbbbbb", "h2", &[]);
        match decide(Some("h1"), Some("h1"), &[a, b.clone()]) {
            Decision::Conflict { heads } => assert_eq!(heads[0], b),
            other => panic!("expected a conflict, got {other:?}"),
        }
    }

    #[test]
    fn conflict_policy_prefers_newer_and_asks_when_close() {
        assert_eq!(conflict_policy(None, 100), ConflictPolicy::KeepRemote);
        assert_eq!(conflict_policy(Some(200), 100), ConflictPolicy::KeepLocal);
        assert_eq!(conflict_policy(Some(50), 100), ConflictPolicy::KeepRemote);
        assert_eq!(conflict_policy(Some(102), 100), ConflictPolicy::Ask);
        assert_eq!(conflict_policy(Some(98), 100), ConflictPolicy::Ask);
        assert_eq!(conflict_policy(Some(105), 100), ConflictPolicy::KeepLocal);
    }
}
