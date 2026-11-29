//! Placeholder roots and save-pattern expansion.
//!
//! Snapshot entries are named `<placeholder>/<relative path>` so a snapshot made
//! on one PC restores into the right folders on another.

use crate::Result;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

const MAX_FILES: usize = 20_000;
const MAX_DEPTH: usize = 16;

/// The placeholder used for a folder the user picked by hand.
pub const CUSTOM: &str = "custom";

/// A file that is part of a game's save set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalFile {
    /// `<placeholder>/<relative path>` with forward slashes.
    pub name: String,
    pub path: PathBuf,
}

/// Maps placeholder names (`winDocuments`, `base`, `custom`, ...) to local folders.
#[derive(Debug, Clone, Default)]
pub struct Roots {
    map: BTreeMap<String, PathBuf>,
}

impl Roots {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, name: &str, path: impl Into<PathBuf>) -> Self {
        self.map.insert(name.to_string(), path.into());
        self
    }

    pub fn get(&self, name: &str) -> Option<&Path> {
        self.map.get(name).map(PathBuf::as_path)
    }

    /// Windows folder placeholders from environment variables. `env` is
    /// injected so tests don't depend on the machine.
    pub fn windows_from_env(env: &dyn Fn(&str) -> Option<String>) -> Self {
        let mut roots = Roots::new();
        let get = |name: &str| env(name).filter(|value| !value.trim().is_empty());
        if let Some(home) = get("USERPROFILE") {
            let home = PathBuf::from(home);
            roots = roots
                .with("home", &home)
                .with("winDocuments", home.join("Documents"))
                .with("winLocalAppDataLow", home.join("AppData").join("LocalLow"));
        }
        if let Some(value) = get("APPDATA") {
            roots = roots.with("winAppData", value);
        }
        if let Some(value) = get("LOCALAPPDATA") {
            roots = roots.with("winLocalAppData", value);
        }
        if let Some(value) = get("PUBLIC") {
            roots = roots.with("winPublic", value);
        }
        if let Some(value) = get("PROGRAMDATA") {
            roots = roots.with("winProgramData", value);
        }
        if let Some(value) = get("WINDIR") {
            roots = roots.with("winDir", value);
        }
        roots
    }

    /// Adds the install-relative placeholders from a game's launch target.
    pub fn with_install(self, exe: &Path) -> Self {
        let Some(base) = exe.parent() else {
            return self;
        };
        let mut roots = self.with("base", base);
        if let Some(root) = base.parent() {
            roots = roots.with("root", root);
        }
        if let Some(name) = base.file_name() {
            roots = roots.with("game", name);
        }
        roots
    }
}

fn has_wildcard(segment: &str) -> bool {
    segment.contains('*') || segment.contains('?')
}

/// Case-insensitive `*` / `?` matching.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let (mut p, mut t) = (0usize, 0usize);
    let (mut star, mut mark) = (None::<usize>, 0usize);
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            mark = t;
            p += 1;
        } else if let Some(s) = star {
            p = s + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

fn join_rel(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{prefix}/{name}")
    }
}

fn entry_name(placeholder: &str, rel: &str) -> String {
    if rel.is_empty() {
        placeholder.to_string()
    } else {
        format!("{placeholder}/{rel}")
    }
}

fn collect(
    path: &Path,
    placeholder: &str,
    rel: &str,
    depth: usize,
    out: &mut Vec<LocalFile>,
) {
    if out.len() >= MAX_FILES || depth > MAX_DEPTH {
        return;
    }
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    if meta.is_file() {
        out.push(LocalFile {
            name: entry_name(placeholder, rel),
            path: path.to_path_buf(),
        });
    } else if meta.is_dir() {
        let Ok(entries) = fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            collect(
                &entry.path(),
                placeholder,
                &join_rel(rel, &name),
                depth + 1,
                out,
            );
        }
    }
}

fn walk(
    path: &Path,
    segments: &[&str],
    placeholder: &str,
    rel: &str,
    out: &mut Vec<LocalFile>,
) {
    if out.len() >= MAX_FILES {
        return;
    }
    let Some((segment, rest)) = segments.split_first() else {
        collect(path, placeholder, rel, 0, out);
        return;
    };
    if has_wildcard(segment) {
        let Ok(entries) = fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if wildcard_match(segment, &name) {
                walk(&entry.path(), rest, placeholder, &join_rel(rel, &name), out);
            }
        }
    } else {
        let next = path.join(segment);
        if fs::metadata(&next).is_ok() {
            walk(&next, rest, placeholder, &join_rel(rel, segment), out);
        }
    }
}

/// Expands one manifest pattern such as `<winDocuments>/My Games/Foo/*.sav`.
/// A pattern that names a directory includes everything below it. Patterns
/// with an unknown placeholder or a `..` segment expand to nothing.
pub fn expand(pattern: &str, roots: &Roots) -> Vec<LocalFile> {
    let pattern = pattern.replace('\\', "/");
    let Some(rest) = pattern.strip_prefix('<') else {
        return Vec::new();
    };
    let Some(end) = rest.find('>') else {
        return Vec::new();
    };
    let (placeholder, tail) = (&rest[..end], &rest[end + 1..]);
    if tail.contains('<') {
        return Vec::new();
    }
    let Some(root) = roots.get(placeholder) else {
        return Vec::new();
    };
    let segments: Vec<&str> = tail
        .split('/')
        .filter(|segment| !segment.is_empty() && *segment != ".")
        .collect();
    if segments.contains(&"..") {
        return Vec::new();
    }
    let mut out = Vec::new();
    walk(root, &segments, placeholder, "", &mut out);
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out.dedup_by(|a, b| a.name == b.name);
    out
}

/// Expands several patterns into one de-duplicated, sorted save set.
pub fn expand_all<S: AsRef<str>>(patterns: &[S], roots: &Roots) -> Vec<LocalFile> {
    let mut files: Vec<LocalFile> = patterns
        .iter()
        .flat_map(|pattern| expand(pattern.as_ref(), roots))
        .collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    files.dedup_by(|a, b| a.name == b.name);
    files
}

/// Resolves an archive entry name to a local path, or explains why it is unsafe.
/// The result is always inside the root that the entry's placeholder maps to.
pub fn resolve_entry(name: &str, roots: &Roots) -> Result<PathBuf> {
    if name.contains('\\') || name.contains(':') || name.starts_with('/') {
        return Err(format!("The snapshot contains an unsafe path: {name}"));
    }
    let Some((placeholder, rel)) = name.split_once('/') else {
        return Err(format!("The snapshot contains an unexpected entry: {name}"));
    };
    if rel.is_empty() {
        return Err(format!("The snapshot contains an unexpected entry: {name}"));
    }
    let root = roots
        .get(placeholder)
        .ok_or_else(|| format!("This PC has no folder for \"{placeholder}\"."))?;
    let mut path = root.to_path_buf();
    for component in Path::new(rel).components() {
        match component {
            Component::Normal(part) => path.push(part),
            _ => return Err(format!("The snapshot contains an unsafe path: {name}")),
        }
    }
    if !path.starts_with(root) {
        return Err(format!("The snapshot contains an unsafe path: {name}"));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn wildcards_match_case_insensitively() {
        assert!(wildcard_match("*.sav", "Slot1.SAV"));
        assert!(wildcard_match("save?.dat", "save1.dat"));
        assert!(!wildcard_match("save?.dat", "save12.dat"));
        assert!(wildcard_match("*", "anything"));
        assert!(!wildcard_match("*.sav", "slot.dat"));
    }

    #[test]
    fn expands_directories_and_wildcards() {
        let dir = tempdir().unwrap();
        let docs = dir.path().join("Docs");
        fs::create_dir_all(docs.join("My Games/Foo/profiles")).unwrap();
        fs::write(docs.join("My Games/Foo/a.sav"), "a").unwrap();
        fs::write(docs.join("My Games/Foo/profiles/p.dat"), "p").unwrap();
        fs::write(docs.join("My Games/Foo/readme.txt"), "r").unwrap();
        let roots = Roots::new().with("winDocuments", &docs);

        let all = expand("<winDocuments>/My Games/Foo", &roots);
        let names: Vec<_> = all.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "winDocuments/My Games/Foo/a.sav",
                "winDocuments/My Games/Foo/profiles/p.dat",
                "winDocuments/My Games/Foo/readme.txt",
            ]
        );

        let saves = expand("<winDocuments>/My Games/*/*.sav", &roots);
        assert_eq!(saves.len(), 1);
        assert_eq!(saves[0].name, "winDocuments/My Games/Foo/a.sav");
    }

    #[test]
    fn unknown_placeholders_and_traversal_expand_to_nothing() {
        let dir = tempdir().unwrap();
        let roots = Roots::new().with("home", dir.path());
        assert!(expand("<storeUserId>/x", &roots).is_empty());
        assert!(expand("<home>/../x", &roots).is_empty());
        assert!(expand("<home>/<storeUserId>/x", &roots).is_empty());
        assert!(expand("no-placeholder/x", &roots).is_empty());
    }

    #[test]
    fn entries_resolve_only_inside_their_root() {
        let dir = tempdir().unwrap();
        let roots = Roots::new().with("home", dir.path());
        let ok = resolve_entry("home/Games/save.dat", &roots).unwrap();
        assert!(ok.starts_with(dir.path()));
        for bad in [
            "home/../evil.txt",
            "home/a/../../evil.txt",
            "/etc/passwd",
            "home/C:/evil",
            r"home\evil",
            "home/",
            "nothing",
            "other/file",
        ] {
            assert!(resolve_entry(bad, &roots).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn install_roots_come_from_the_exe() {
        let roots = Roots::new().with_install(Path::new(r"C:\GOG Games\Foo\foo.exe"));
        assert_eq!(roots.get("base"), Some(Path::new(r"C:\GOG Games\Foo")));
        assert_eq!(roots.get("root"), Some(Path::new(r"C:\GOG Games")));
        assert_eq!(roots.get("game"), Some(Path::new("Foo")));
    }
}
