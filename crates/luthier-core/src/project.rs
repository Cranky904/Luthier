//! A novel project: a folder with `luthier.toml` and nested folders of files.

use crate::manifest::{self, Manifest};
use crate::tree::{self, Node};
use crate::{Error, IoContext, RelPath, Result, fsutil, snapshot};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Folders created for a new project, in sidebar order.
pub const DEFAULT_FOLDERS: [&str; 4] = ["manuscript", "notes", "characters", "places"];

const GITIGNORE: &str = "# Luthier: local history and trash stay out of git\n.luthier/snapshots/\n.luthier/trash/\n";

#[derive(Debug, Clone)]
pub struct Project {
    root: PathBuf,
    pub manifest: Manifest,
    tree: Vec<Node>,
}

impl Project {
    /// Creates a new project in `root` (which may exist but must not already
    /// contain a `luthier.toml`).
    pub fn create(root: &Path, title: &str) -> Result<Self> {
        if root.join(manifest::FILE_NAME).exists() {
            return Err(Error::Invalid(format!(
                "{} already contains a Luthier project",
                root.display()
            )));
        }
        fs::create_dir_all(root).ctx(|| format!("creating {}", root.display()))?;

        let mut manifest = Manifest::default();
        manifest.project.title = title.to_owned();
        manifest
            .order
            .insert(String::new(), DEFAULT_FOLDERS.iter().map(|s| s.to_string()).collect());

        for folder in DEFAULT_FOLDERS {
            let dir = root.join(folder);
            fs::create_dir_all(&dir).ctx(|| format!("creating {}", dir.display()))?;
        }
        // Only seed a first chapter into an empty manuscript: when an existing
        // folder is turned into a project, nothing of the writer's is touched.
        let manuscript = root.join("manuscript");
        let is_empty = fs::read_dir(&manuscript).map_or(true, |mut d| d.next().is_none());
        if is_empty {
            fsutil::write_atomic(&manuscript.join("Chapter 1.md"), b"# Chapter 1\n\n")?;
        }

        let mut project = Self {
            root: root.to_path_buf(),
            manifest,
            tree: Vec::new(),
        };
        project.save_manifest()?;
        project.rescan();
        project.git_init();
        Ok(project)
    }

    pub fn open(root: &Path) -> Result<Self> {
        let path = root.join(manifest::FILE_NAME);
        let text =
            fs::read_to_string(&path).ctx(|| format!("reading {}", path.display()))?;
        let manifest = Manifest::parse(&text)?;
        let mut project = Self {
            root: root.to_path_buf(),
            manifest,
            tree: Vec::new(),
        };
        project.rescan();
        Ok(project)
    }

    /// Whether `dir` looks like a Luthier project.
    pub fn is_project(dir: &Path) -> bool {
        dir.join(manifest::FILE_NAME).is_file()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn title(&self) -> &str {
        if self.manifest.project.title.is_empty() {
            self.root
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Untitled")
        } else {
            &self.manifest.project.title
        }
    }

    pub fn tree(&self) -> &[Node] {
        &self.tree
    }

    pub fn find(&self, rel: &str) -> Option<&Node> {
        tree::find(&self.tree, rel)
    }

    pub fn abs(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    pub fn rescan(&mut self) {
        self.tree = tree::scan(&self.root, "", &self.manifest);
    }

    /// Whether `rel` is part of the manuscript (and so counts towards words).
    pub fn is_manuscript(&self, rel: &str) -> bool {
        let m = &self.manifest.project.manuscript;
        rel == m || rel.strip_prefix(m.as_str()).is_some_and(|r| r.starts_with('/'))
    }

    /// Every file in the manuscript, in reading order.
    pub fn manuscript_files(&self) -> Vec<&Node> {
        self.find(&self.manifest.project.manuscript)
            .map(|n| n.files())
            .unwrap_or_default()
    }

    pub fn save_manifest(&self) -> Result<()> {
        let text = self.manifest.to_toml()?;
        fsutil::write_atomic(&self.root.join(manifest::FILE_NAME), text.as_bytes())
    }

    pub fn read(&self, rel: &str) -> Result<String> {
        let path = self.abs(rel);
        fs::read_to_string(&path).ctx(|| format!("reading {}", path.display()))
    }

    /// Saves a file atomically and takes a snapshot if one is due.
    pub fn write(&self, rel: &str, contents: &str) -> Result<()> {
        fsutil::write_atomic(&self.abs(rel), contents.as_bytes())?;
        snapshot::maybe_take(&self.root, rel, contents, snapshot::Policy::default())?;
        Ok(())
    }

    /// Creates a new file in folder `parent`. `name` may omit the extension,
    /// in which case the project's default one is used. Returns its path.
    pub fn create_file(&mut self, parent: &str, name: &str) -> Result<RelPath> {
        fsutil::validate_name(name).map_err(Error::Invalid)?;
        let name = name.trim();
        let dir = self.abs(parent);
        let (stem, ext) = match tree::FileKind::from_name(name) {
            Some(_) => {
                let (s, e) = name.rsplit_once('.').expect("has extension");
                (s.to_owned(), e.to_owned())
            }
            None => (name.to_owned(), self.manifest.project.default_extension.clone()),
        };
        let file_name = fsutil::unique_name(&dir, &stem, Some(&ext));
        let path = dir.join(&file_name);
        fsutil::write_atomic(&path, b"")?;
        self.append_to_order(parent, &file_name);
        self.save_manifest()?;
        self.rescan();
        Ok(crate::join(parent, &file_name))
    }

    pub fn create_folder(&mut self, parent: &str, name: &str) -> Result<RelPath> {
        fsutil::validate_name(name).map_err(Error::Invalid)?;
        let dir = self.abs(parent);
        let folder = fsutil::unique_name(&dir, name.trim(), None);
        let path = dir.join(&folder);
        fs::create_dir(&path).ctx(|| format!("creating {}", path.display()))?;
        self.append_to_order(parent, &folder);
        self.save_manifest()?;
        self.rescan();
        Ok(crate::join(parent, &folder))
    }

    /// Renames a file or folder in place. Files keep their extension when the
    /// new name has none. Returns the new path.
    pub fn rename(&mut self, rel: &str, new_name: &str) -> Result<RelPath> {
        fsutil::validate_name(new_name).map_err(Error::Invalid)?;
        let node = self
            .find(rel)
            .ok_or_else(|| Error::Invalid(format!("{rel} no longer exists")))?;
        let mut new_name = new_name.trim().to_owned();
        if !node.is_folder() && tree::FileKind::from_name(&new_name).is_none() {
            if let Some((_, ext)) = node.name.rsplit_once('.') {
                new_name = format!("{new_name}.{ext}");
            }
        }
        let (parent, old_name) = crate::split(rel);
        if new_name == old_name {
            return Ok(rel.to_owned());
        }
        let new_rel = crate::join(parent, &new_name);
        let (from, to) = (self.abs(rel), self.abs(&new_rel));
        // Allow case-only renames on case-insensitive filesystems.
        if to.exists() && !old_name.eq_ignore_ascii_case(&new_name) {
            return Err(Error::Invalid(format!("“{new_name}” already exists here")));
        }
        fs::rename(&from, &to).ctx(|| format!("renaming {}", from.display()))?;

        let snap_from = self.root.join(snapshot::DIR).join(rel);
        if snap_from.exists() {
            let snap_to = self.root.join(snapshot::DIR).join(&new_rel);
            if let Some(p) = snap_to.parent() {
                let _ = fs::create_dir_all(p);
            }
            let _ = fs::rename(snap_from, snap_to);
        }

        self.manifest.rename_path(rel, &new_rel);
        if let Some(order) = self.manifest.order.get_mut(parent) {
            for entry in order.iter_mut().filter(|e| *e == old_name) {
                *entry = new_name.clone();
            }
        }
        self.save_manifest()?;
        self.rescan();
        Ok(new_rel)
    }

    /// Moves a file or folder into `.luthier/trash/` (never hard-deletes).
    pub fn trash(&mut self, rel: &str) -> Result<()> {
        let from = self.abs(rel);
        if !from.exists() {
            return Err(Error::Invalid(format!("{rel} no longer exists")));
        }
        let stamp = jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S").to_string();
        let trash = self.root.join(".luthier/trash").join(stamp);
        let (parent, name) = crate::split(rel);
        let dest_dir = trash.join(parent);
        fs::create_dir_all(&dest_dir).ctx(|| format!("creating {}", dest_dir.display()))?;
        let dest = dest_dir.join(fsutil::unique_name(&dest_dir, name, None));
        fs::rename(&from, &dest).ctx(|| format!("moving {} to trash", from.display()))?;

        self.manifest.forget_path(rel);
        if let Some(order) = self.manifest.order.get_mut(parent) {
            order.retain(|e| e != name);
        }
        self.save_manifest()?;
        self.rescan();
        Ok(())
    }

    /// Moves an entry up (`-1`) or down (`+1`) among its siblings.
    pub fn reorder(&mut self, rel: &str, delta: isize) -> Result<()> {
        let (parent, name) = crate::split(rel);
        let siblings: Vec<String> = match parent {
            "" => self.tree.iter().map(|n| n.name.clone()).collect(),
            p => self
                .find(p)
                .map(|n| n.children().iter().map(|c| c.name.clone()).collect())
                .unwrap_or_default(),
        };
        let Some(index) = siblings.iter().position(|n| n == name) else {
            return Ok(());
        };
        let target = index as isize + delta;
        if target < 0 || target as usize >= siblings.len() {
            return Ok(());
        }
        let mut order = siblings;
        order.swap(index, target as usize);
        self.manifest.order.insert(parent.to_owned(), order);
        self.save_manifest()?;
        self.rescan();
        Ok(())
    }

    /// Moves an entry into another folder (appended at the end). Returns the
    /// new path.
    pub fn move_to(&mut self, rel: &str, new_parent: &str) -> Result<RelPath> {
        let (old_parent, name) = crate::split(rel);
        if old_parent == new_parent {
            return Ok(rel.to_owned());
        }
        if new_parent == rel || new_parent.starts_with(&format!("{rel}/")) {
            return Err(Error::Invalid("Cannot move a folder into itself".into()));
        }
        let dest_dir = self.abs(new_parent);
        let new_name = fsutil::unique_name(&dest_dir, name, None);
        let new_rel = crate::join(new_parent, &new_name);
        fs::rename(self.abs(rel), self.abs(&new_rel))
            .ctx(|| format!("moving {rel}"))?;

        self.manifest.rename_path(rel, &new_rel);
        if let Some(order) = self.manifest.order.get_mut(old_parent) {
            order.retain(|e| e != name);
        }
        self.append_to_order(new_parent, &new_name);
        self.save_manifest()?;
        self.rescan();
        Ok(new_rel)
    }

    fn append_to_order(&mut self, parent: &str, name: &str) {
        // Freeze the current visible order first so the new entry lands last
        // rather than being sorted in by name.
        let current: Vec<String> = match parent {
            "" => self.tree.iter().map(|n| n.name.clone()).collect(),
            p => self
                .find(p)
                .map(|n| n.children().iter().map(|c| c.name.clone()).collect())
                .unwrap_or_default(),
        };
        let order = self.manifest.order.entry(parent.to_owned()).or_default();
        for existing in current {
            if !order.contains(&existing) {
                order.push(existing);
            }
        }
        if !order.iter().any(|e| e == name) {
            order.push(name.to_owned());
        }
    }

    /// Initialises a git repository if `git` is available and the folder is
    /// not already inside one. Failure is not an error: git is optional.
    fn git_init(&self) {
        let gitignore = self.root.join(".gitignore");
        if !gitignore.exists() {
            let _ = fsutil::write_atomic(&gitignore, GITIGNORE.as_bytes());
        }
        let inside_repo = Command::new("git")
            .arg("-C")
            .arg(&self.root)
            .args(["rev-parse", "--is-inside-work-tree"])
            .output()
            .is_ok_and(|o| o.status.success());
        if !inside_repo {
            let _ = Command::new("git")
                .arg("-C")
                .arg(&self.root)
                .args(["init", "-q"])
                .status();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(nodes: &[Node]) -> Vec<&str> {
        nodes.iter().map(|n| n.name.as_str()).collect()
    }

    #[test]
    fn create_layout_and_operations() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Novel");
        let mut p = Project::create(&root, "My Novel").unwrap();

        assert_eq!(names(p.tree()), DEFAULT_FOLDERS);
        assert!(Project::is_project(&root));

        let arc = p.create_folder("manuscript", "Arc 1").unwrap();
        let ch = p.create_file(&arc, "Opening").unwrap();
        assert_eq!(ch, "manuscript/Arc 1/Opening.md");
        p.write(&ch, "It was a dark and stormy night.").unwrap();
        assert!(!snapshot::list(&root, &ch).is_empty());

        // New entries go last, regardless of name.
        let manuscript = p.find("manuscript").unwrap();
        assert_eq!(names(manuscript.children()), ["Chapter 1.md", "Arc 1"]);
        p.reorder("manuscript/Arc 1", -1).unwrap();
        assert_eq!(names(p.find("manuscript").unwrap().children()), ["Arc 1", "Chapter 1.md"]);

        p.manifest.goals.files.insert(ch.clone(), 2000);
        let renamed = p.rename(&ch, "Prologue").unwrap();
        assert_eq!(renamed, "manuscript/Arc 1/Prologue.md");
        assert_eq!(p.manifest.goals.files.get(&renamed), Some(&2000));
        assert!(!snapshot::list(&root, &renamed).is_empty());

        let files: Vec<_> = p.manuscript_files().iter().map(|n| n.path.clone()).collect();
        assert_eq!(files, ["manuscript/Arc 1/Prologue.md", "manuscript/Chapter 1.md"]);
        assert!(p.is_manuscript(&renamed));
        assert!(!p.is_manuscript("manuscripts/x.md"));

        let moved = p.move_to(&renamed, "notes").unwrap();
        assert_eq!(moved, "notes/Prologue.md");
        assert!(p.move_to("manuscript", "manuscript/Arc 1").is_err());

        p.trash("manuscript/Arc 1").unwrap();
        assert!(p.find("manuscript/Arc 1").is_none());

        // Reopen from disk and get the same tree.
        let reopened = Project::open(&root).unwrap();
        assert_eq!(reopened.tree(), p.tree());
        assert_eq!(reopened.title(), "My Novel");
    }

    #[test]
    fn refuses_existing_project_and_bad_names() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = Project::create(tmp.path(), "x").unwrap();
        assert!(Project::create(tmp.path(), "y").is_err());
        assert!(p.create_file("notes", "../escape").is_err());
        assert!(p.create_file("notes", ".hidden").is_err());
        let a = p.create_file("notes", "Idea").unwrap();
        let b = p.create_file("notes", "Idea").unwrap();
        assert_ne!(a, b);
    }
}
