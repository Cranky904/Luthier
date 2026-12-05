//! Project model for Luthier: manifest, file tree, saving, snapshots.
//!
//! This crate has no UI dependencies so it can be unit-tested in isolation.

pub mod fsutil;
pub mod manifest;
pub mod natural;
pub mod project;
pub mod snapshot;
pub mod stats;
pub mod tree;
pub mod words;

pub use manifest::Manifest;
pub use manifest::Decor;
pub use project::{NewProject, Note, Project, TrashEntry};
pub use stats::Stats;
pub use tree::{FileKind, Node, NodeKind};

/// A path relative to the project root, always using `/` as separator.
pub type RelPath = String;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid luthier.toml: {0}")]
    Manifest(#[from] toml::de::Error),
    #[error("could not write luthier.toml: {0}")]
    ManifestWrite(#[from] toml::ser::Error),
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) trait IoContext<T> {
    fn ctx(self, context: impl FnOnce() -> String) -> Result<T>;
}

impl<T> IoContext<T> for std::io::Result<T> {
    fn ctx(self, context: impl FnOnce() -> String) -> Result<T> {
        self.map_err(|source| Error::Io {
            context: context(),
            source,
        })
    }
}

/// Joins two relative paths with `/`, treating an empty parent as the root.
pub fn join(parent: &str, name: &str) -> RelPath {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

/// Splits a relative path into `(parent, name)`.
pub fn split(rel: &str) -> (&str, &str) {
    match rel.rfind('/') {
        Some(i) => (&rel[..i], &rel[i + 1..]),
        None => ("", rel),
    }
}
