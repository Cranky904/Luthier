//! `luthier.toml`: title, goals and the ordering of every folder.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FILE_NAME: &str = "luthier.toml";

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
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProjectInfo {
    pub title: String,
    pub author: String,
    /// The folder whose files count towards the word count.
    pub manuscript: String,
    /// Extension used for new files (without the dot), e.g. `md` or `purf`.
    pub default_extension: String,
}

impl Default for ProjectInfo {
    fn default() -> Self {
        Self {
            title: String::new(),
            author: String::new(),
            manuscript: "manuscript".into(),
            default_extension: "md".into(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Goals {
    /// Target length of the whole manuscript, in words.
    pub project_words: Option<u32>,
    /// Words to write per day.
    pub daily_words: Option<u32>,
    /// Per-file targets, keyed by relative path.
    pub files: BTreeMap<String, u32>,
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
        let remap = |key: &str| -> Option<String> {
            if key == old {
                Some(new.to_owned())
            } else {
                key.strip_prefix(old)
                    .and_then(|rest| rest.strip_prefix('/'))
                    .map(|rest| crate::join(new, rest))
            }
        };

        self.order = std::mem::take(&mut self.order)
            .into_iter()
            .map(|(k, v)| (remap(&k).unwrap_or(k), v))
            .collect();
        self.goals.files = std::mem::take(&mut self.goals.files)
            .into_iter()
            .map(|(k, v)| (remap(&k).unwrap_or(k), v))
            .collect();
    }

    /// Drops every key that refers to `path` or something inside it.
    pub fn forget_path(&mut self, path: &str) {
        let inside = |key: &str| {
            key == path
                || key
                    .strip_prefix(path)
                    .is_some_and(|rest| rest.starts_with('/'))
        };
        self.order.retain(|k, _| !inside(k));
        self.goals.files.retain(|k, _| !inside(k));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_rename() {
        let mut m = Manifest::default();
        m.project.title = "Novel".into();
        m.order
            .insert("manuscript/Arc 1".into(), vec!["One.md".into()]);
        m.goals.files.insert("manuscript/Arc 1/One.md".into(), 3000);

        let parsed = Manifest::parse(&m.to_toml().unwrap()).unwrap();
        assert_eq!(parsed, m);

        m.rename_path("manuscript/Arc 1", "manuscript/Prologue Arc");
        assert!(m.order.contains_key("manuscript/Prologue Arc"));
        assert!(m.goals.files.contains_key("manuscript/Prologue Arc/One.md"));

        m.forget_path("manuscript/Prologue Arc");
        assert!(m.order.is_empty() && m.goals.files.is_empty());
    }

    #[test]
    fn rename_does_not_touch_prefix_siblings() {
        let mut m = Manifest::default();
        m.goals.files.insert("manuscript/Arc 10/x.md".into(), 1);
        m.rename_path("manuscript/Arc 1", "manuscript/Arc One");
        assert!(m.goals.files.contains_key("manuscript/Arc 10/x.md"));
    }
}
