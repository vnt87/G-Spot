//! A slim, serializable index of the Ludusavi manifest.
//!
//! The upstream YAML is large. We parse it once, keep only what G-Spot needs
//! (Windows save-tagged file patterns, GOG ids, a registry flag) and let the
//! host cache the slim JSON.

use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ManifestGame {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gog_id: Option<u64>,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub has_registry: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    pub games: BTreeMap<String, ManifestGame>,
}

#[derive(Deserialize, Default)]
struct RawWhen {
    #[serde(default)]
    os: Option<String>,
    #[serde(default)]
    store: Option<String>,
}

#[derive(Deserialize, Default)]
struct RawFile {
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    when: Vec<RawWhen>,
}

#[derive(Deserialize, Default)]
struct RawId {
    #[serde(default)]
    id: Option<u64>,
}

#[derive(Deserialize, Default)]
struct RawGame {
    #[serde(default)]
    files: BTreeMap<String, RawFile>,
    #[serde(default)]
    registry: BTreeMap<String, serde_yaml::Value>,
    #[serde(default)]
    gog: Option<RawId>,
}

fn applies_to_windows_gog(file: &RawFile) -> bool {
    file.when.is_empty()
        || file.when.iter().any(|when| {
            let os_ok = when
                .os
                .as_deref()
                .is_none_or(|os| os.eq_ignore_ascii_case("windows"));
            let store_ok = when.store.as_deref().is_none_or(|store| {
                matches!(store, "gog" | "gogGalaxy" | "other" | "otherHome")
            });
            os_ok && store_ok
        })
}

/// Lowercase alphanumerics only, so titles compare loosely.
pub fn normalize_title(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

impl Manifest {
    pub fn from_yaml(text: &str) -> Result<Manifest> {
        let raw: BTreeMap<String, RawGame> = serde_yaml::from_str(text)
            .map_err(|error| format!("Couldn't read the save-location manifest. {error}"))?;
        let mut games = BTreeMap::new();
        for (name, game) in raw {
            let files: Vec<String> = game
                .files
                .into_iter()
                .filter(|(path, file)| {
                    file.tags.iter().any(|tag| tag == "save")
                        && applies_to_windows_gog(file)
                        && !path.contains("<storeUserId>")
                })
                .map(|(path, _)| path)
                .collect();
            let gog_id = game.gog.and_then(|gog| gog.id);
            let has_registry = !game.registry.is_empty();
            if files.is_empty() && !has_registry && gog_id.is_none() {
                continue;
            }
            games.insert(
                name,
                ManifestGame {
                    gog_id,
                    files,
                    has_registry,
                },
            );
        }
        Ok(Manifest { games })
    }

    pub fn from_json(text: &str) -> Result<Manifest> {
        serde_json::from_str(text)
            .map_err(|error| format!("Couldn't read the cached manifest. {error}"))
    }

    pub fn to_json(&self) -> Result<String> {
        serde_json::to_string(self).map_err(|error| error.to_string())
    }

    pub fn find_by_name(&self, name: &str) -> Option<(&String, &ManifestGame)> {
        self.games.get_key_value(name)
    }

    pub fn find_by_gog_id(&self, id: &str) -> Option<(&String, &ManifestGame)> {
        let id: u64 = id.trim().parse().ok()?;
        self.games.iter().find(|(_, game)| game.gog_id == Some(id))
    }

    pub fn find_by_title(&self, title: &str) -> Option<(&String, &ManifestGame)> {
        let wanted = normalize_title(title);
        if wanted.is_empty() {
            return None;
        }
        self.games
            .iter()
            .find(|(name, _)| normalize_title(name) == wanted)
    }

    pub fn len(&self) -> usize {
        self.games.len()
    }

    pub fn is_empty(&self) -> bool {
        self.games.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const YAML: &str = r#"
Foo Game:
  files:
    "<winDocuments>/My Games/Foo":
      tags: [save]
    "<winDocuments>/My Games/Foo/settings.ini":
      tags: [config]
    "<base>/linux-only":
      tags: [save]
      when:
        - os: linux
    "<home>/.steam/<storeUserId>/x":
      tags: [save]
    "<winLocalAppData>/Foo/*.sav":
      tags: [save]
      when:
        - os: windows
          store: gog
  gog:
    id: 12345
Registry Only:
  registry:
    HKEY_CURRENT_USER/Software/Bar:
      tags: [save]
Nothing Useful:
  files:
    "<base>/cfg.ini":
      tags: [config]
"#;

    #[test]
    fn keeps_only_windows_save_files() {
        let manifest = Manifest::from_yaml(YAML).unwrap();
        let foo = &manifest.games["Foo Game"];
        assert_eq!(
            foo.files,
            [
                "<winDocuments>/My Games/Foo",
                "<winLocalAppData>/Foo/*.sav"
            ]
        );
        assert_eq!(foo.gog_id, Some(12345));
        assert!(manifest.games["Registry Only"].has_registry);
        assert!(manifest.games["Registry Only"].files.is_empty());
        assert!(!manifest.games.contains_key("Nothing Useful"));
    }

    #[test]
    fn finds_games_by_gog_id_and_loose_title() {
        let manifest = Manifest::from_yaml(YAML).unwrap();
        assert_eq!(manifest.find_by_gog_id("12345").unwrap().0, "Foo Game");
        assert!(manifest.find_by_gog_id("999").is_none());
        assert_eq!(manifest.find_by_title("foo  GAME!").unwrap().0, "Foo Game");
        assert!(manifest.find_by_title("").is_none());
    }

    #[test]
    fn slim_json_round_trips() {
        let manifest = Manifest::from_yaml(YAML).unwrap();
        let again = Manifest::from_json(&manifest.to_json().unwrap()).unwrap();
        assert_eq!(manifest, again);
    }
}
