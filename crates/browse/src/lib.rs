//! The data side of G-Spot's in-app file browser. A gamepad can't drive the
//! system file dialog, so both editions draw their own picker. This crate lists
//! directories and drives and holds the pure row logic (what a row is, what
//! opening it does, how the highlight moves), so the two editions agree.
//!
//! Listing only reads directory contents: absolute paths, no `..`, hidden and
//! system entries skipped, and a cap on how many entries come back.

use serde::Serialize;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Entries returned for one folder before the listing is marked truncated.
pub const MAX_ENTRIES: usize = 3000;
/// How far LB/RB or Page Up/Down move the highlight.
pub const PAGE: usize = 8;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub name: String,
    pub path: String,
    /// `drive`, `root`, `home`, `desktop`, `documents`, `downloads`, `games` or `volume`.
    pub kind: &'static str,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BrowseEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    pub path: String,
    /// `None` at a filesystem root; the browser then goes back to the places list.
    pub parent: Option<String>,
    pub entries: Vec<BrowseEntry>,
    pub truncated: bool,
}

fn display(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn is_hidden(name: &str, metadata: &fs::Metadata) -> bool {
    if name.starts_with('.') {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const HIDDEN: u32 = 0x2;
        const SYSTEM: u32 = 0x4;
        if metadata.file_attributes() & (HIDDEN | SYSTEM) != 0 {
            return true;
        }
    }
    #[cfg(not(windows))]
    let _ = metadata;
    false
}

fn extension_matches(path: &Path, extensions: &[String]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            extensions
                .iter()
                .any(|wanted| wanted.trim_start_matches('.').eq_ignore_ascii_case(ext))
        })
}

/// Accepts only absolute paths without `..`.
pub fn checked_path(path: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(path.trim());
    if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
        return Err("That folder isn't available.".into());
    }
    Ok(path)
}

/// [`list_dir_with`] with the standard entry cap.
pub fn list_dir(path: &Path, files: bool, extensions: &[String]) -> Result<Listing, String> {
    list_dir_with(path, files, extensions, MAX_ENTRIES)
}

/// Lists `path`. In folder mode (`files == false`) only directories are
/// returned. In file mode directories come back too, plus files whose
/// extension is in `extensions` (any file when the list is empty). A directory
/// whose own extension matches (a macOS `.app` bundle) is reported as a file.
pub fn list_dir_with(
    path: &Path,
    files: bool,
    extensions: &[String],
    cap: usize,
) -> Result<Listing, String> {
    if !path.is_dir() {
        return Err("That folder isn't available.".into());
    }
    let read =
        fs::read_dir(path).map_err(|error| format!("Couldn't open that folder. {error}"))?;
    let mut entries = Vec::new();
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if is_hidden(&name, &metadata) {
            continue;
        }
        let entry_path = entry.path();
        let looks_like_file = !extensions.is_empty() && extension_matches(&entry_path, extensions);
        let (is_dir, keep) = if metadata.is_dir() {
            if files && looks_like_file {
                (false, true)
            } else {
                (true, true)
            }
        } else if files {
            (false, extensions.is_empty() || looks_like_file)
        } else {
            (false, false)
        };
        if keep {
            entries.push(BrowseEntry {
                name,
                path: display(&entry_path),
                is_dir,
            });
        }
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let truncated = entries.len() > cap;
    entries.truncate(cap);
    Ok(Listing {
        path: display(path),
        parent: path
            .parent()
            .map(display)
            .filter(|parent| !parent.is_empty()),
        entries,
        truncated,
    })
}

fn place(name: &str, path: PathBuf, kind: &'static str) -> Option<Place> {
    path.is_dir().then(|| Place {
        name: name.to_string(),
        path: display(&path),
        kind,
    })
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

#[cfg(windows)]
fn drive_roots() -> Vec<PathBuf> {
    use windows::Win32::Storage::FileSystem::GetLogicalDrives;

    let drives = unsafe { GetLogicalDrives() };
    (0..26)
        .filter(|index| drives & (1 << index) != 0)
        .map(|index| PathBuf::from(format!("{}:\\", char::from(b'A' + index as u8))))
        .collect()
}

/// Starting points: drives and mounted volumes, the home folders, and the
/// `Games` folders the custom-games scan already looks at.
pub fn places() -> Vec<Place> {
    let mut out = Vec::new();
    #[cfg(windows)]
    for root in drive_roots() {
        let letter = display(&root).trim_end_matches('\\').to_string();
        out.extend(place(&letter, root, "drive"));
    }
    #[cfg(not(windows))]
    {
        out.extend(place("/", PathBuf::from("/"), "root"));
        for volumes in ["/Volumes", "/media", "/mnt"] {
            if let Ok(read) = fs::read_dir(volumes) {
                let mut found: Vec<PathBuf> = read.flatten().map(|entry| entry.path()).collect();
                found.sort();
                for path in found {
                    let name = path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    out.extend(place(&name, path, "volume"));
                }
            }
        }
    }
    if let Some(home) = home_dir() {
        let folders = [
            ("Desktop", "desktop"),
            ("Documents", "documents"),
            ("Downloads", "downloads"),
        ];
        out.extend(place("Home", home.clone(), "home"));
        for (name, kind) in folders {
            out.extend(place(name, home.join(name), kind));
        }
    }
    #[cfg(windows)]
    for root in drive_roots() {
        let letter = display(&root).trim_end_matches('\\').to_string();
        out.extend(place(
            &format!("{letter}\\Games"),
            root.join("Games"),
            "games",
        ));
    }
    out
}

// ---- row logic shared by the pickers ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Folder,
    File,
}

/// What the picker is showing: the starting points, or one folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    Places(Vec<Place>),
    Folder(Listing),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Place,
    Up,
    Dir,
    File,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub kind: RowKind,
    /// Where Enter goes. `None` on the up row means the places list.
    pub path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Load(String),
    Places,
    Pick(String),
}

/// A folder view starts with an "up" row, then the entries.
pub fn build_rows(view: &View, up_label: &str) -> Vec<Row> {
    match view {
        View::Places(places) => places
            .iter()
            .map(|place| Row {
                label: place.name.clone(),
                kind: RowKind::Place,
                path: Some(place.path.clone()),
            })
            .collect(),
        View::Folder(listing) => {
            let mut rows = vec![Row {
                label: up_label.to_string(),
                kind: RowKind::Up,
                path: listing.parent.clone(),
            }];
            rows.extend(listing.entries.iter().map(|entry| Row {
                label: entry.name.clone(),
                kind: if entry.is_dir {
                    RowKind::Dir
                } else {
                    RowKind::File
                },
                path: Some(entry.path.clone()),
            }));
            rows
        }
    }
}

/// What opening a row does. Files can only be picked in file mode.
pub fn action_for_row(row: Option<&Row>, mode: Mode) -> Option<Action> {
    let row = row?;
    match row.kind {
        RowKind::Up => Some(match &row.path {
            Some(path) => Action::Load(path.clone()),
            None => Action::Places,
        }),
        RowKind::Place | RowKind::Dir => row.path.clone().map(Action::Load),
        RowKind::File => match (&row.path, mode) {
            (Some(path), Mode::File) => Some(Action::Pick(path.clone())),
            _ => None,
        },
    }
}

/// Moves the highlight, stopping at the ends so a held direction doesn't loop.
pub fn move_index(index: usize, delta: isize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    (index as isize + delta).clamp(0, len as isize - 1) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn names(listing: &Listing) -> Vec<String> {
        listing
            .entries
            .iter()
            .map(|entry| entry.name.clone())
            .collect()
    }

    fn sample() -> tempfile::TempDir {
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join("Zeta")).unwrap();
        fs::create_dir(dir.path().join("alpha")).unwrap();
        fs::create_dir(dir.path().join(".hidden")).unwrap();
        fs::create_dir(dir.path().join("Thing.app")).unwrap();
        fs::write(dir.path().join("game.EXE"), b"x").unwrap();
        fs::write(dir.path().join("notes.txt"), b"x").unwrap();
        fs::write(dir.path().join("link.lnk"), b"x").unwrap();
        fs::write(dir.path().join(".secret.exe"), b"x").unwrap();
        dir
    }

    #[test]
    fn folder_mode_lists_only_visible_directories_in_order() {
        let dir = sample();
        let listing = list_dir_with(dir.path(), false, &[], 100).unwrap();
        assert_eq!(names(&listing), ["alpha", "Thing.app", "Zeta"]);
        assert!(listing.entries.iter().all(|entry| entry.is_dir));
        assert!(!listing.truncated);
    }

    #[test]
    fn file_mode_filters_by_extension_ignoring_case_and_puts_folders_first() {
        let dir = sample();
        let exts = vec!["exe".to_string(), ".lnk".to_string()];
        let listing = list_dir_with(dir.path(), true, &exts, 100).unwrap();
        assert_eq!(
            names(&listing),
            ["alpha", "Thing.app", "Zeta", "game.EXE", "link.lnk"]
        );
        assert!(listing.entries[3..].iter().all(|entry| !entry.is_dir));
    }

    #[test]
    fn a_directory_with_a_wanted_extension_is_a_selectable_file() {
        let dir = sample();
        let exts = vec!["app".to_string()];
        let listing = list_dir_with(dir.path(), true, &exts, 100).unwrap();
        let app = listing
            .entries
            .iter()
            .find(|entry| entry.name == "Thing.app")
            .unwrap();
        assert!(!app.is_dir);
        let folders = list_dir_with(dir.path(), false, &exts, 100).unwrap();
        assert!(folders.entries.iter().all(|entry| entry.is_dir));
    }

    #[test]
    fn an_empty_extension_list_shows_every_visible_file() {
        let dir = sample();
        let listing = list_dir_with(dir.path(), true, &[], 100).unwrap();
        assert!(names(&listing).contains(&"notes.txt".to_string()));
        assert!(!names(&listing).contains(&".secret.exe".to_string()));
    }

    #[test]
    fn the_entry_cap_marks_the_listing_truncated() {
        let dir = tempdir().unwrap();
        for index in 0..5 {
            fs::create_dir(dir.path().join(format!("d{index}"))).unwrap();
        }
        let listing = list_dir_with(dir.path(), false, &[], 3).unwrap();
        assert_eq!(listing.entries.len(), 3);
        assert!(listing.truncated);
    }

    #[test]
    fn parent_points_up_and_is_absent_at_a_root() {
        let dir = tempdir().unwrap();
        let child = dir.path().join("child");
        fs::create_dir(&child).unwrap();
        let listing = list_dir_with(&child, false, &[], 10).unwrap();
        assert_eq!(
            listing.parent.as_deref(),
            Some(display(dir.path()).as_str())
        );
        let mut root = dir.path().to_path_buf();
        while let Some(up) = root.parent() {
            root = up.to_path_buf();
        }
        assert_eq!(list_dir_with(&root, false, &[], 10).unwrap().parent, None);
    }

    #[test]
    fn unsafe_or_missing_paths_are_refused() {
        assert!(checked_path("relative/folder").is_err());
        assert!(checked_path("").is_err());
        let dir = tempdir().unwrap();
        let sneaky = dir.path().join("a").join("..").join("b");
        assert!(checked_path(&display(&sneaky)).is_err());
        assert!(checked_path(&display(dir.path())).is_ok());
        let missing = dir.path().join("nope");
        assert_eq!(
            list_dir_with(&missing, false, &[], 10).unwrap_err(),
            "That folder isn't available."
        );
        let file = dir.path().join("file.txt");
        fs::write(&file, b"x").unwrap();
        assert!(list_dir_with(&file, false, &[], 10).is_err());
    }

    #[test]
    fn places_only_lists_folders_that_exist() {
        for place in places() {
            assert!(Path::new(&place.path).is_dir(), "{}", place.path);
        }
    }

    fn listing() -> Listing {
        Listing {
            path: "C:\\Games".into(),
            parent: Some("C:\\".into()),
            truncated: false,
            entries: vec![
                BrowseEntry {
                    name: "Dispatch".into(),
                    path: "C:\\Games\\Dispatch".into(),
                    is_dir: true,
                },
                BrowseEntry {
                    name: "run.exe".into(),
                    path: "C:\\Games\\run.exe".into(),
                    is_dir: false,
                },
            ],
        }
    }

    #[test]
    fn a_folder_view_starts_with_an_up_row_then_the_entries() {
        let rows = build_rows(&View::Folder(listing()), "Up one level");
        let shape: Vec<_> = rows.iter().map(|r| (r.kind, r.label.as_str())).collect();
        assert_eq!(
            shape,
            [
                (RowKind::Up, "Up one level"),
                (RowKind::Dir, "Dispatch"),
                (RowKind::File, "run.exe"),
            ]
        );
        assert_eq!(rows[0].path.as_deref(), Some("C:\\"));
        let places = View::Places(vec![Place {
            name: "C:".into(),
            path: "C:\\".into(),
            kind: "drive",
        }]);
        let rows = build_rows(&places, "Up one level");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, RowKind::Place);
    }

    #[test]
    fn opening_a_row_loads_folders_goes_up_or_picks_files_only_in_file_mode() {
        let row = |kind, path: Option<&str>| Row {
            label: "l".into(),
            kind,
            path: path.map(str::to_string),
        };
        assert_eq!(
            action_for_row(Some(&row(RowKind::Dir, Some("C:\\a"))), Mode::Folder),
            Some(Action::Load("C:\\a".into()))
        );
        assert_eq!(
            action_for_row(Some(&row(RowKind::Place, Some("C:\\"))), Mode::File),
            Some(Action::Load("C:\\".into()))
        );
        assert_eq!(
            action_for_row(Some(&row(RowKind::Up, Some("C:\\"))), Mode::Folder),
            Some(Action::Load("C:\\".into()))
        );
        assert_eq!(
            action_for_row(Some(&row(RowKind::Up, None)), Mode::Folder),
            Some(Action::Places)
        );
        assert_eq!(
            action_for_row(Some(&row(RowKind::File, Some("C:\\a.exe"))), Mode::File),
            Some(Action::Pick("C:\\a.exe".into()))
        );
        assert_eq!(
            action_for_row(Some(&row(RowKind::File, Some("C:\\a.exe"))), Mode::Folder),
            None
        );
        assert_eq!(action_for_row(None, Mode::File), None);
    }

    #[test]
    fn the_highlight_stops_at_both_ends() {
        assert_eq!(move_index(0, -1, 5), 0);
        assert_eq!(move_index(4, 1, 5), 4);
        assert_eq!(move_index(2, 1, 5), 3);
        assert_eq!(move_index(0, 0, 0), 0);
        assert_eq!(move_index(2, PAGE as isize, 20), 10);
        assert_eq!(move_index(2, -(PAGE as isize), 20), 0);
    }
}
