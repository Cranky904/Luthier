//! A writing project: a folder with `luthier.toml`, the writer's own files
//! and folders, and Luthier's data under `.luthier/` (notes, trash, history).

use crate::manifest::{self, Decor, Manifest, NoteMeta};
use crate::tree::{self, FileKind, Node};
use crate::{Error, IoContext, RelPath, Result, fsutil, snapshot};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const NOTES_DIR: &str = ".luthier/notes";
pub const TRASH_DIR: &str = ".luthier/trash";

const GITIGNORE: &str = "# Luthier: local history and trash stay out of git\n.luthier/snapshots/\n.luthier/trash/\n";

/// What a new project starts with.
#[derive(Debug, Clone)]
pub struct NewProject {
    pub title: String,
    pub icon: String,
    pub color: String,
    /// Type of the first file (`Chapter 1`).
    pub first_file: FileKind,
}

#[derive(Debug, Clone)]
pub struct Project {
    root: PathBuf,
    pub manifest: Manifest,
    tree: Vec<Node>,
}

/// A note, as shown on the notes ribbon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// File name inside `.luthier/notes/`.
    pub file: String,
    pub title: String,
    pub icon: String,
    /// `#rrggbb`, or empty when the note has none yet.
    pub color: String,
}

/// Something in the trash, restorable to where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashEntry {
    pub id: String,
    /// Where it lived, relative to the project root.
    pub path: RelPath,
    /// Local time it was trashed, `YYYY-MM-DD HH:MM`.
    pub deleted: String,
    pub is_folder: bool,
    pub is_note: bool,
}

impl TrashEntry {
    pub fn name(&self) -> &str {
        let name = crate::split(&self.path).1;
        if self.is_folder {
            name
        } else {
            name.rsplit_once('.').map_or(name, |(stem, _)| stem)
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct TrashInfo {
    path: String,
    deleted: String,
    folder: bool,
    note: Option<Decor>,
    folders: BTreeMap<String, Decor>,
    order: BTreeMap<String, Vec<String>>,
}

const TRASH_ITEM: &str = "item";
const TRASH_INFO: &str = "entry.toml";

fn is_inside(key: &str, path: &str) -> bool {
    key == path || key.strip_prefix(path).is_some_and(|rest| rest.starts_with('/'))
}

impl Project {
    /// Creates a new project in `root`, which may already exist (an existing
    /// folder of writing can be turned into a project) but must not already
    /// contain a `luthier.toml`. Nothing already in the folder is touched.
    pub fn create(root: &Path, new: &NewProject) -> Result<Self> {
        if root.join(manifest::FILE_NAME).exists() {
            return Err(Error::Invalid(format!(
                "{} already contains a Luthier project",
                root.display()
            )));
        }
        fs::create_dir_all(root).ctx(|| format!("creating {}", root.display()))?;
        let was_empty = fs::read_dir(root).map_or(true, |mut d| d.next().is_none());

        let mut manifest = Manifest::default();
        manifest.project.title = new.title.trim().to_owned();
        manifest.project.icon = new.icon.clone();
        manifest.project.color = new.color.clone();

        let notes = root.join(NOTES_DIR);
        fs::create_dir_all(&notes).ctx(|| format!("creating {}", notes.display()))?;
        if was_empty {
            let (name, body): (&str, &[u8]) = match new.first_file {
                FileKind::Purfle => ("Chapter 1.purf", b""),
                FileKind::Markdown | FileKind::Text => ("Chapter 1.md", b"# Chapter 1\n\n"),
            };
            fsutil::write_atomic(&root.join(name), body)?;
        }

        let mut project = Self { root: root.to_path_buf(), manifest, tree: Vec::new() };
        project.save_manifest()?;
        project.rescan();
        project.git_init();
        Ok(project)
    }

    pub fn open(root: &Path) -> Result<Self> {
        let manifest = Self::read_manifest(root)?;
        let mut project = Self { root: root.to_path_buf(), manifest, tree: Vec::new() };
        project.rescan();
        Ok(project)
    }

    /// Reads just the manifest (cheap: no tree scan).
    pub fn read_manifest(root: &Path) -> Result<Manifest> {
        let path = root.join(manifest::FILE_NAME);
        let text = fs::read_to_string(&path).ctx(|| format!("reading {}", path.display()))?;
        Manifest::parse(&text)
    }

    /// Whether `dir` looks like a Luthier project.
    pub fn is_project(dir: &Path) -> bool {
        dir.join(manifest::FILE_NAME).is_file()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn title(&self) -> &str {
        title_of(&self.root, &self.manifest)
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

    /// Every file in the project, in reading order.
    pub fn files(&self) -> Vec<&Node> {
        let mut out = Vec::new();
        tree::collect_files(&self.tree, &mut out);
        out
    }

    /// Names of the entries directly inside `folder`, in display order.
    pub fn children_names(&self, folder: &str) -> Vec<String> {
        match folder {
            "" => self.tree.iter().map(|n| n.name.clone()).collect(),
            p => self
                .find(p)
                .map(|n| n.children().iter().map(|c| c.name.clone()).collect())
                .unwrap_or_default(),
        }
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
        write_in(&self.root, rel, contents)
    }

    // ---- files and folders ---------------------------------------------

    /// Creates a new file in folder `parent`. `name` may omit the extension,
    /// in which case the project's default one is used. Returns its path.
    pub fn create_file(&mut self, parent: &str, name: &str) -> Result<RelPath> {
        fsutil::validate_name(name).map_err(Error::Invalid)?;
        let name = name.trim();
        let dir = self.abs(parent);
        let (stem, ext) = match FileKind::from_name(name) {
            Some(_) => {
                let (s, e) = name.rsplit_once('.').expect("has extension");
                (s.to_owned(), e.to_owned())
            }
            None => (name.to_owned(), self.manifest.project.default_extension.clone()),
        };
        let file_name = fsutil::unique_name(&dir, &stem, Some(&ext));
        fsutil::write_atomic(&dir.join(&file_name), b"")?;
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
        if !node.is_folder()
            && FileKind::from_name(&new_name).is_none()
            && let Some((_, ext)) = node.name.rsplit_once('.')
        {
            new_name = format!("{new_name}.{ext}");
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
        self.move_snapshots(rel, &new_rel);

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

    /// Moves `rel` into folder `new_parent` (`""` is the root) at position
    /// `index` among the folder's other entries. Works for reordering within
    /// the same folder too. Returns the new path.
    pub fn move_node(&mut self, rel: &str, new_parent: &str, index: usize) -> Result<RelPath> {
        if self.find(rel).is_none() {
            return Err(Error::Invalid(format!("{rel} no longer exists")));
        }
        if is_inside(new_parent, rel) {
            return Err(Error::Invalid("A folder can’t be moved into itself".into()));
        }
        if !new_parent.is_empty() && !self.find(new_parent).is_some_and(Node::is_folder) {
            return Err(Error::Invalid(format!("{new_parent} is not a folder")));
        }
        let (old_parent, name) = crate::split(rel);

        let (new_rel, new_name) = if old_parent == new_parent {
            (rel.to_owned(), name.to_owned())
        } else {
            let dest_dir = self.abs(new_parent);
            let new_name = fsutil::unique_name(&dest_dir, name, None);
            let new_rel = crate::join(new_parent, &new_name);
            fs::rename(self.abs(rel), self.abs(&new_rel)).ctx(|| format!("moving {rel}"))?;
            self.move_snapshots(rel, &new_rel);
            self.manifest.rename_path(rel, &new_rel);
            let old_order: Vec<String> =
                self.children_names(old_parent).into_iter().filter(|n| n != name).collect();
            self.manifest.order.insert(old_parent.to_owned(), old_order);
            (new_rel, new_name)
        };

        let mut order: Vec<String> = self
            .children_names(new_parent)
            .into_iter()
            .filter(|n| *n != name || old_parent != new_parent)
            .collect();
        order.insert(index.min(order.len()), new_name);
        self.manifest.order.insert(new_parent.to_owned(), order);
        self.save_manifest()?;
        self.rescan();
        Ok(new_rel)
    }

    /// Sets (or clears) the icon of a folder.
    pub fn set_folder_decor(&mut self, folder: &str, decor: Option<Decor>) -> Result<()> {
        match decor {
            Some(d) => self.manifest.folders.insert(folder.to_owned(), d),
            None => self.manifest.folders.remove(folder),
        };
        self.save_manifest()
    }

    fn move_snapshots(&self, from: &str, to: &str) {
        let snap_from = self.root.join(snapshot::DIR).join(from);
        if snap_from.exists() {
            let snap_to = self.root.join(snapshot::DIR).join(to);
            if let Some(p) = snap_to.parent() {
                let _ = fs::create_dir_all(p);
            }
            let _ = fs::rename(snap_from, snap_to);
        }
    }

    fn append_to_order(&mut self, parent: &str, name: &str) {
        // Freeze the current visible order first so the new entry lands last
        // rather than being sorted in by name.
        let current = self.children_names(parent);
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

    // ---- notes ---------------------------------------------------------

    pub fn note_rel(file: &str) -> RelPath {
        crate::join(NOTES_DIR, file)
    }

    /// Notes in display order: those listed in the manifest first, then any
    /// note files added by hand.
    pub fn notes(&self) -> Vec<Note> {
        notes_in(&self.root, &self.manifest)
    }

    /// Creates an empty note and returns its file name.
    pub fn create_note(&mut self, name: &str, decor: Decor) -> Result<String> {
        fsutil::validate_name(name).map_err(Error::Invalid)?;
        let dir = self.root.join(NOTES_DIR);
        fs::create_dir_all(&dir).ctx(|| format!("creating {}", dir.display()))?;
        let file = fsutil::unique_name(&dir, name.trim(), Some("md"));
        self.sync_note_list();
        fsutil::write_atomic(&dir.join(&file), b"")?;
        self.manifest.notes.push(NoteMeta { file: file.clone(), icon: decor.icon, color: decor.color });
        self.save_manifest()?;
        Ok(file)
    }

    /// Renames a note, returning its new file name.
    pub fn rename_note(&mut self, file: &str, new_name: &str) -> Result<String> {
        fsutil::validate_name(new_name).map_err(Error::Invalid)?;
        let dir = self.root.join(NOTES_DIR);
        let ext = file.rsplit_once('.').map_or("md", |(_, e)| e);
        let stem = new_name.trim();
        if file.rsplit_once('.').map_or(file, |(s, _)| s) == stem {
            return Ok(file.to_owned());
        }
        let new_file = fsutil::unique_name(&dir, stem, Some(ext));
        // Sync before the file moves, or the note would look hand-made.
        self.sync_note_list();
        fs::rename(dir.join(file), dir.join(&new_file)).ctx(|| format!("renaming note {file}"))?;
        self.move_snapshots(&Self::note_rel(file), &Self::note_rel(&new_file));
        for meta in &mut self.manifest.notes {
            if meta.file == file {
                meta.file = new_file.clone();
            }
        }
        self.save_manifest()?;
        Ok(new_file)
    }

    pub fn set_note_decor(&mut self, file: &str, decor: Decor) -> Result<()> {
        self.sync_note_list();
        if let Some(meta) = self.manifest.notes.iter_mut().find(|m| m.file == file) {
            meta.icon = decor.icon;
            meta.color = decor.color;
        }
        self.save_manifest()
    }

    /// Moves note `file` to position `index`.
    pub fn reorder_note(&mut self, file: &str, index: usize) -> Result<()> {
        self.sync_note_list();
        if let Some(from) = self.manifest.notes.iter().position(|m| m.file == file) {
            let meta = self.manifest.notes.remove(from);
            let index = index.min(self.manifest.notes.len());
            self.manifest.notes.insert(index, meta);
        }
        self.save_manifest()
    }

    /// Copies every note of the project at `other` into this one. Returns how
    /// many were copied.
    pub fn import_notes(&mut self, other: &Path) -> Result<usize> {
        if other == self.root {
            return Ok(0);
        }
        let manifest = Self::read_manifest(other)?;
        let dir = self.root.join(NOTES_DIR);
        fs::create_dir_all(&dir).ctx(|| format!("creating {}", dir.display()))?;
        self.sync_note_list();
        let mut copied = 0;
        for note in notes_in(other, &manifest) {
            let text = fs::read_to_string(other.join(NOTES_DIR).join(&note.file)).unwrap_or_default();
            let (stem, ext) = note.file.rsplit_once('.').unwrap_or((&note.file, "md"));
            let file = fsutil::unique_name(&dir, stem, Some(ext));
            fsutil::write_atomic(&dir.join(&file), text.as_bytes())?;
            self.manifest.notes.push(NoteMeta { file, icon: note.icon, color: note.color });
            copied += 1;
        }
        self.save_manifest()?;
        Ok(copied)
    }

    /// Makes `manifest.notes` match the files on disk (adds hand-made notes,
    /// drops ones whose file is gone) without changing the order of the rest.
    fn sync_note_list(&mut self) {
        let notes = self.notes();
        self.manifest.notes = notes
            .into_iter()
            .map(|n| NoteMeta { file: n.file, icon: n.icon, color: n.color })
            .collect();
    }

    // ---- trash ---------------------------------------------------------

    /// Moves a file, folder or note (`.luthier/notes/…`) into the trash.
    /// Returns the trash entry id, for undo.
    pub fn trash(&mut self, rel: &str) -> Result<String> {
        let from = self.abs(rel);
        if !from.exists() {
            return Err(Error::Invalid(format!("{rel} no longer exists")));
        }
        let now = jiff::ZonedDateTime::now();
        let base = now.strftime("%Y%m%d-%H%M%S").to_string();
        let trash = self.root.join(TRASH_DIR);
        let mut id = base.clone();
        let mut n = 2;
        while trash.join(&id).exists() {
            id = format!("{base}-{n}");
            n += 1;
        }
        let dir = trash.join(&id);
        fs::create_dir_all(&dir).ctx(|| format!("creating {}", dir.display()))?;

        let (parent, name) = crate::split(rel);
        let mut info = TrashInfo {
            path: rel.to_owned(),
            deleted: now.strftime("%Y-%m-%d %H:%M").to_string(),
            folder: from.is_dir(),
            ..TrashInfo::default()
        };
        if parent == NOTES_DIR {
            self.sync_note_list();
            if let Some(i) = self.manifest.notes.iter().position(|m| m.file == name) {
                let meta = self.manifest.notes.remove(i);
                info.note = Some(Decor::new(meta.icon, meta.color));
            }
        } else {
            info.folders = self.manifest.folders_inside(rel);
            info.order = self
                .manifest
                .order
                .iter()
                .filter(|(k, _)| is_inside(k, rel))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
        }

        fs::rename(&from, dir.join(TRASH_ITEM)).ctx(|| format!("moving {} to the trash", from.display()))?;
        let text = toml::to_string_pretty(&info)?;
        fsutil::write_atomic(&dir.join(TRASH_INFO), text.as_bytes())?;

        self.manifest.forget_path(rel);
        if let Some(order) = self.manifest.order.get_mut(parent) {
            order.retain(|e| e != name);
        }
        self.save_manifest()?;
        self.rescan();
        Ok(id)
    }

    /// Everything in the trash, newest first.
    pub fn trash_list(&self) -> Vec<TrashEntry> {
        let Ok(entries) = fs::read_dir(self.root.join(TRASH_DIR)) else {
            return Vec::new();
        };
        let mut list: Vec<TrashEntry> = entries
            .filter_map(|e| {
                let e = e.ok()?;
                let id = e.file_name().into_string().ok()?;
                let text = fs::read_to_string(e.path().join(TRASH_INFO)).ok()?;
                let info: TrashInfo = toml::from_str(&text).ok()?;
                Some(TrashEntry {
                    is_note: crate::split(&info.path).0 == NOTES_DIR,
                    id,
                    path: info.path,
                    deleted: info.deleted,
                    is_folder: info.folder,
                })
            })
            .collect();
        list.sort_by(|a, b| b.id.cmp(&a.id));
        list
    }

    /// Puts a trashed entry back where it was (renamed if that name is taken
    /// now). Returns its path.
    pub fn restore(&mut self, id: &str) -> Result<RelPath> {
        let dir = self.root.join(TRASH_DIR).join(id);
        let text = fs::read_to_string(dir.join(TRASH_INFO)).ctx(|| format!("reading trash entry {id}"))?;
        let info: TrashInfo = toml::from_str(&text)?;
        let (parent, name) = crate::split(&info.path);
        let dest_dir = self.abs(parent);
        fs::create_dir_all(&dest_dir).ctx(|| format!("creating {}", dest_dir.display()))?;
        let new_name = if info.folder {
            fsutil::unique_name(&dest_dir, name, None)
        } else {
            let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
            fsutil::unique_name(&dest_dir, stem, (!ext.is_empty()).then_some(ext))
        };
        let new_rel = crate::join(parent, &new_name);
        fs::rename(dir.join(TRASH_ITEM), self.abs(&new_rel)).ctx(|| format!("restoring {}", info.path))?;

        if parent == NOTES_DIR {
            self.sync_note_list();
            let decor = info.note.unwrap_or_default();
            self.manifest.notes.retain(|m| m.file != new_name);
            self.manifest.notes.push(NoteMeta { file: new_name, icon: decor.icon, color: decor.color });
        } else {
            let rekey = |k: &str| {
                if k == info.path {
                    new_rel.clone()
                } else {
                    crate::join(&new_rel, &k[info.path.len() + 1..])
                }
            };
            for (k, v) in info.folders {
                self.manifest.folders.insert(rekey(&k), v);
            }
            for (k, v) in info.order {
                self.manifest.order.insert(rekey(&k), v);
            }
            self.rescan();
            self.append_to_order(parent, &new_name);
        }
        self.save_manifest()?;
        self.rescan();
        let _ = fs::remove_dir_all(&dir);
        Ok(new_rel)
    }

    /// Deletes a trashed entry for good.
    pub fn purge(&mut self, id: &str) -> Result<()> {
        if id.is_empty() || id.contains(['/', '\\']) || id.starts_with('.') {
            return Err(Error::Invalid(format!("bad trash id {id}")));
        }
        let dir = self.root.join(TRASH_DIR).join(id);
        fs::remove_dir_all(&dir).ctx(|| format!("deleting {}", dir.display()))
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
            let _ = Command::new("git").arg("-C").arg(&self.root).args(["init", "-q"]).status();
        }
    }
}

/// Display title of the project at `root`.
pub fn title_of<'a>(root: &'a Path, manifest: &'a Manifest) -> &'a str {
    if manifest.project.title.is_empty() {
        root.file_name().and_then(|n| n.to_str()).unwrap_or("Untitled")
    } else {
        &manifest.project.title
    }
}

/// Saves a file of the project at `root` atomically, with a snapshot if due.
/// Usable for projects that are not open (shared notes).
pub fn write_in(root: &Path, rel: &str, contents: &str) -> Result<()> {
    fsutil::write_atomic(&root.join(rel), contents.as_bytes())?;
    snapshot::maybe_take(root, rel, contents, snapshot::Policy::default())?;
    Ok(())
}

/// Notes of the project at `root`, in display order.
pub fn notes_in(root: &Path, manifest: &Manifest) -> Vec<Note> {
    let Ok(entries) = fs::read_dir(root.join(NOTES_DIR)) else {
        return Vec::new();
    };
    let mut files: Vec<String> = entries
        .filter_map(|e| {
            let e = e.ok()?;
            let name = e.file_name().into_string().ok()?;
            (e.file_type().ok()?.is_file() && !name.starts_with('.') && FileKind::from_name(&name).is_some())
                .then_some(name)
        })
        .collect();
    files.sort_by(|a, b| crate::natural::compare(a, b));

    let mut notes: Vec<Note> = Vec::new();
    for meta in &manifest.notes {
        if let Some(i) = files.iter().position(|f| *f == meta.file) {
            let file = files.remove(i);
            notes.push(Note { title: stem(&file), file, icon: meta.icon.clone(), color: meta.color.clone() });
        }
    }
    for file in files {
        notes.push(Note {
            title: stem(&file),
            file,
            icon: manifest::DEFAULT_NOTE_ICON.into(),
            color: String::new(),
        });
    }
    notes
}

fn stem(file: &str) -> String {
    file.rsplit_once('.').map_or(file, |(s, _)| s).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(nodes: &[Node]) -> Vec<&str> {
        nodes.iter().map(|n| n.name.as_str()).collect()
    }

    fn new(title: &str) -> NewProject {
        NewProject { title: title.into(), icon: "book".into(), color: "#8357d6".into(), first_file: FileKind::Markdown }
    }

    #[test]
    fn new_project_is_just_a_first_chapter() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Novel");
        let p = Project::create(&root, &new("My Novel")).unwrap();
        assert_eq!(names(p.tree()), ["Chapter 1.md"]);
        assert!(Project::is_project(&root));
        assert_eq!(p.title(), "My Novel");

        let purf = tmp.path().join("Purf");
        let p = Project::create(&purf, &NewProject { first_file: FileKind::Purfle, ..new("P") }).unwrap();
        assert_eq!(names(p.tree()), ["Chapter 1.purf"]);
    }

    #[test]
    fn adopting_a_folder_touches_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("draft.md"), "mine").unwrap();
        let p = Project::create(tmp.path(), &new("x")).unwrap();
        assert_eq!(names(p.tree()), ["draft.md"]);
        assert_eq!(fs::read_to_string(tmp.path().join("draft.md")).unwrap(), "mine");
        assert!(Project::create(tmp.path(), &new("y")).is_err());
    }

    #[test]
    fn files_folders_and_moves() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        let mut p = Project::create(&root, &new("x")).unwrap();

        let arc = p.create_folder("", "Arc 1").unwrap();
        let ch = p.create_file(&arc, "Opening").unwrap();
        assert_eq!(ch, "Arc 1/Opening.md");
        p.write(&ch, "It was a dark and stormy night.").unwrap();
        assert!(!snapshot::list(&root, &ch).is_empty());
        assert_eq!(names(p.tree()), ["Chapter 1.md", "Arc 1"]);

        // Reorder within the root, then move into a folder at a position.
        p.move_node("Arc 1", "", 0).unwrap();
        assert_eq!(names(p.tree()), ["Arc 1", "Chapter 1.md"]);
        let moved = p.move_node("Chapter 1.md", "Arc 1", 0).unwrap();
        assert_eq!(moved, "Arc 1/Chapter 1.md");
        assert_eq!(names(p.find("Arc 1").unwrap().children()), ["Chapter 1.md", "Opening.md"]);
        p.move_node("Arc 1/Chapter 1.md", "Arc 1", 5).unwrap();
        assert_eq!(names(p.find("Arc 1").unwrap().children()), ["Opening.md", "Chapter 1.md"]);

        let inner = p.create_folder("Arc 1", "Inner").unwrap();
        assert!(p.move_node("Arc 1", &inner, 0).is_err());

        p.set_folder_decor("Arc 1", Some(Decor::new("flame", "#e8637c"))).unwrap();
        let renamed = p.rename("Arc 1", "Part One").unwrap();
        assert_eq!(p.manifest.folders.get(&renamed).unwrap().icon, "flame");
        assert!(!snapshot::list(&root, "Part One/Opening.md").is_empty());

        // Reopen from disk and get the same tree.
        let reopened = Project::open(&root).unwrap();
        assert_eq!(reopened.tree(), p.tree());
    }

    #[test]
    fn trash_and_restore() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = Project::create(tmp.path(), &new("x")).unwrap();
        let arc = p.create_folder("", "Arc").unwrap();
        p.create_file(&arc, "One").unwrap();
        p.set_folder_decor(&arc, Some(Decor::new("flame", "#e8637c"))).unwrap();

        let id = p.trash(&arc).unwrap();
        assert!(p.find("Arc").is_none());
        assert!(p.manifest.folders.is_empty());
        let list = p.trash_list();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name(), "Arc");
        assert!(list[0].is_folder);

        // The name is taken meanwhile: restore next to it.
        p.create_folder("", "Arc").unwrap();
        let back = p.restore(&id).unwrap();
        assert_eq!(back, "Arc 2");
        assert_eq!(names(p.find("Arc 2").unwrap().children()), ["One.md"]);
        assert_eq!(p.manifest.folders.get("Arc 2").unwrap().icon, "flame");
        assert!(p.trash_list().is_empty());

        let id = p.trash("Chapter 1.md").unwrap();
        p.purge(&id).unwrap();
        assert!(p.trash_list().is_empty());
        assert!(p.purge("../x").is_err());
    }

    #[test]
    fn notes_lifecycle() {
        let tmp = tempfile::tempdir().unwrap();
        let mut p = Project::create(&tmp.path().join("a"), &new("a")).unwrap();
        let mira = p.create_note("Mira", Decor::new("user", "#5aa5e8")).unwrap();
        let town = p.create_note("Town", Decor::new("castle", "#a07452")).unwrap();
        assert_eq!(mira, "Mira.md");
        // Notes never show up in the file tree.
        assert_eq!(names(p.tree()), ["Chapter 1.md"]);

        // A hand-made note file still appears, after the known ones.
        fs::write(p.root().join(NOTES_DIR).join("Loose.md"), "x").unwrap();
        let titles: Vec<_> = p.notes().into_iter().map(|n| n.title).collect();
        assert_eq!(titles, ["Mira", "Town", "Loose"]);

        p.reorder_note(&town, 0).unwrap();
        let renamed = p.rename_note(&mira, "Mira Vale").unwrap();
        let notes = p.notes();
        assert_eq!(notes[0].file, "Town.md");
        assert_eq!(notes[1].file, renamed);
        assert_eq!(notes[1].icon, "user");

        let id = p.trash(&Project::note_rel(&renamed)).unwrap();
        assert_eq!(p.notes().len(), 2);
        p.restore(&id).unwrap();
        let back = p.notes().into_iter().find(|n| n.title == "Mira Vale").unwrap();
        assert_eq!(back.color, "#5aa5e8");

        let mut b = Project::create(&tmp.path().join("b"), &new("b")).unwrap();
        assert_eq!(b.import_notes(p.root()).unwrap(), 3);
        assert_eq!(b.notes().len(), 3);
    }
}
