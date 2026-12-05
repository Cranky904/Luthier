//! `luthier.toml`: title, icon, ordering, folder icons and notes.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FILE_NAME: &str = "luthier.toml";

pub const DEFAULT_PROJECT_ICON: &str = "book";
pub const DEFAULT_NOTE_ICON: &str = "sticky-note";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Manifest {
    pub project: ProjectInfo,
    pub goals: Goals,
    /// Ordering of entries inside each folder. The key is the folder path
    /// relative to the project root (`""` is the root itself); the value lists
    /// entry names in display order. Entries missing here are appended in
    /// natural order, so hand-added files still show up.
    pub order: BTreeMap<String, Vec<String>>,
    /// Icons chosen for folders, keyed by folder path.
    pub folders: BTreeMap<String, Decor>,
    /// Notes, in display order (files live in `.luthier/notes/`).
    pub notes: Vec<NoteMeta>,
}

/// A Lucide icon name plus a `#rrggbb` colour.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(default)]
pub struct Decor {
    pub icon: String,
    pub color: String,
}

impl Decor {
    pub fn new(icon: impl Into<String>, color: impl Into<String>) -> Self {
        Self { icon: icon.into(), color: color.into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProjectInfo {
    pub title: String,
    pub author: String,
    /// Lucide icon name.
    pub icon: String,
    /// `#rrggbb`.
    pub color: String,
    /// Extension used for new files (without the dot), e.g. `md` or `purf`.
    pub default_extension: String,
}

impl Default for ProjectInfo {
    fn default() -> Self {
        Self {
            title: String::new(),
            author: String::new(),
            icon: DEFAULT_PROJECT_ICON.into(),
            color: "#8357d6".into(),
            default_extension: "md".into(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct NoteMeta {
    /// File name inside `.luthier/notes/`.
    pub file: String,
    pub icon: String,
    pub color: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Goals {
    /// Target length of the whole project, in words.
    pub project_words: Option<u32>,
    /// Words to write per day.
    pub daily_words: Option<u32>,
    /// Per-file targets, keyed by relative path.
    pub files: BTreeMap<String, u32>,
}

/// Maps `key` to its new location if it is `old` or lies inside it.
fn remap(key: &str, old: &str, new: &str) -> Option<String> {
    if key == old {
        Some(new.to_owned())
    } else {
        key.strip_prefix(old)
            .and_then(|rest| rest.strip_prefix('/'))
            .map(|rest| crate::join(new, rest))
    }
}

fn is_inside(key: &str, path: &str) -> bool {
    key == path || key.strip_prefix(path).is_some_and(|rest| rest.starts_with('/'))
}

impl Manifest {
    pub fn parse(text: &str) -> crate::Result<Self> {
        Ok(toml::from_str(text)?)
    }

    pub fn to_toml(&self) -> crate::Result<String> {
        Ok(toml::to_string_pretty(self)?)
    }

    /// Rewrites every key that refers to `old` (or something inside it) so
    /// that it refers to `new` instead. Used after renames and moves.
    pub fn rename_path(&mut self, old: &str, new: &str) {
        fn rekey<V>(map: &mut BTreeMap<String, V>, old: &str, new: &str) {
            *map = std::mem::take(map)
                .into_iter()
                .map(|(k, v)| (remap(&k, old, new).unwrap_or(k), v))
                .collect();
        }
        rekey(&mut self.order, old, new);
        rekey(&mut self.goals.files, old, new);
        rekey(&mut self.folders, old, new);
    }

    /// Drops every key that refers to `path` or something inside it.
    pub fn forget_path(&mut self, path: &str) {
        self.order.retain(|k, _| !is_inside(k, path));
        self.goals.files.retain(|k, _| !is_inside(k, path));
        self.folders.retain(|k, _| !is_inside(k, path));
    }

    /// Folder icons at or inside `path`, with keys relative to `path`'s parent
    /// (so they can be re-rooted after a restore).
    pub fn folders_inside(&self, path: &str) -> BTreeMap<String, Decor> {
        self.folders
            .iter()
            .filter(|(k, _)| is_inside(k, path))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_rename() {
        let mut m = Manifest::default();
        m.project.title = "Novel".into();
        m.order.insert("Arc 1".into(), vec!["One.md".into()]);
        m.goals.files.insert("Arc 1/One.md".into(), 3000);
        m.folders.insert("Arc 1".into(), Decor::new("flame", "#e8637c"));
        m.notes.push(NoteMeta { file: "Mira.md".into(), icon: "user".into(), color: "#5aa5e8".into() });

        let parsed = Manifest::parse(&m.to_toml().unwrap()).unwrap();
        assert_eq!(parsed, m);

        m.rename_path("Arc 1", "Prologue Arc");
        assert!(m.order.contains_key("Prologue Arc"));
        assert!(m.goals.files.contains_key("Prologue Arc/One.md"));
        assert!(m.folders.contains_key("Prologue Arc"));

        m.forget_path("Prologue Arc");
        assert!(m.order.is_empty() && m.goals.files.is_empty() && m.folders.is_empty());
    }

    #[test]
    fn rename_does_not_touch_prefix_siblings() {
        let mut m = Manifest::default();
        m.goals.files.insert("Arc 10/x.md".into(), 1);
        m.rename_path("Arc 1", "Arc One");
        assert!(m.goals.files.contains_key("Arc 10/x.md"));
    }

    #[test]
    fn old_manifests_still_parse() {
        let old = "[project]\ntitle = \"Old\"\nmanuscript = \"manuscript\"\n";
        let m = Manifest::parse(old).unwrap();
        assert_eq!(m.project.title, "Old");
        assert_eq!(m.project.icon, DEFAULT_PROJECT_ICON);
    }
}
