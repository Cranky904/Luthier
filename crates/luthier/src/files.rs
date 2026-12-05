//! Projects, the file tree, drag & drop and the trash.

use crate::app::{App, Drag, DropTarget, MenuItem, Message, OpenFile, Rename, Toast, RENAME_INPUT};
use iced::time::{Duration, Instant};
use iced::widget::operation;
use iced::{Point, Task};
use luthier_core::{FileKind, Project, RelPath, Stats};
use luthier_editor::{Content, PlainText, Syntax};
use luthier_md::Markdown;
use std::path::PathBuf;

/// Height of a sidebar row; drop zones are computed from it.
pub const ROW_H: f32 = 28.0;
/// How far the mouse must move before a press becomes a drag.
const DRAG_THRESHOLD: f32 = 5.0;

pub fn syntax_for(rel: &str) -> Box<dyn Syntax> {
    match FileKind::from_name(rel) {
        Some(FileKind::Markdown) => Box::new(Markdown),
        // Purfle gets its own syntax once the format is specified.
        Some(FileKind::Purfle | FileKind::Text) | None => Box::new(PlainText),
    }
}

fn inside(path: &str, ancestor: &str) -> bool {
    path == ancestor || path.strip_prefix(ancestor).is_some_and(|r| r.starts_with('/'))
}

impl App {
    // ---- projects -------------------------------------------------------

    pub fn open_project(&mut self, root: PathBuf) {
        self.save_all();
        match Project::open(&root) {
            Ok(project) => self.set_project(project),
            Err(e) => self.error(format!("Could not open project: {e}")),
        }
    }

    pub fn set_project(&mut self, project: Project) {
        self.close_project();
        let root = project.root().to_path_buf();
        self.stats = Stats::load(&root);
        self.session_words = 0;
        self.project = Some(project);
        self.config.remember_project(&root);
        self.save_config();
        self.refresh_recent();
        self.recount_words();
        self.refresh_notes();

        let key = root.to_string_lossy().into_owned();
        let last = self.config.last_files.get(&key).cloned();
        let project = self.project.as_ref().expect("just set");
        let target = last
            .filter(|rel| project.find(rel).is_some())
            .or_else(|| project.files().first().map(|n| n.path.clone()));
        if let Some(rel) = target {
            self.open_file(rel);
            self.focus_page();
        }
    }

    /// Saves and closes the current project (back to the main menu).
    pub fn close_project(&mut self) {
        self.save_all();
        self.windows.clear();
        self.leaving.clear();
        self.project = None;
        self.open = None;
        self.selected = None;
        self.find = None;
        self.rename = None;
        self.drag = None;
        self.collapsed.clear();
        self.word_counts.clear();
        self.notes.clear();
        self.anims.forget_prefix("fold:");
        self.anims.forget_prefix("note:");
        self.anims.forget_prefix("win:");
        self.anims.forget("dock");
        self.anims.forget("dragwin");
        self.docking = None;
        self.anims.snap("shift", false);
        self.refresh_recent();
    }

    /// Re-reads word counts of every file (the open file's count comes from
    /// the editor, which may be ahead of the disk).
    pub fn recount_words(&mut self) {
        self.word_counts.clear();
        let Some(project) = &self.project else { return };
        for node in project.files() {
            let words = match &self.open {
                Some(f) if f.rel == node.path => f.content.word_count(),
                _ => project.read(&node.path).map(|t| luthier_core::words::count(&t)).unwrap_or(0),
            };
            self.word_counts.insert(node.path.clone(), words);
        }
    }

    pub fn open_file(&mut self, rel: RelPath) {
        if self.open.as_ref().is_some_and(|f| f.rel == rel) {
            self.selected = Some(rel);
            return;
        }
        self.save_current();
        let Some(project) = &self.project else { return };
        match project.read(&rel) {
            Ok(text) => {
                let content = Content::new(&text, syntax_for(&rel));
                let key = project.root().to_string_lossy().into_owned();
                self.config.last_files.insert(key, rel.clone());
                self.open = Some(OpenFile {
                    saved_revision: content.revision(),
                    saved_words: content.word_count(),
                    rel: rel.clone(),
                    content,
                    last_edit: Instant::now(),
                    save_error: None,
                });
                self.selected = Some(rel);
                self.save_config();
                if let Some(find) = &self.find {
                    let query = luthier_editor::SearchQuery {
                        pattern: find.query.clone(),
                        case_sensitive: find.case_sensitive,
                        whole_word: find.whole_word,
                        regex: find.regex,
                    };
                    if let Some(f) = &self.open {
                        let _ = f.content.set_search((!query.pattern.is_empty()).then_some(query));
                    }
                }
            }
            Err(e) => self.error(format!("Could not open {rel}: {e}")),
        }
    }

    /// Saves the open file if it has unsaved changes, and counts the words
    /// added towards today's stats.
    pub fn save_current(&mut self) {
        let (Some(project), Some(file)) = (&self.project, &mut self.open) else {
            return;
        };
        if !file.is_dirty() {
            return;
        }
        let revision = file.content.revision();
        match project.write(&file.rel, &file.content.text()) {
            Ok(()) => {
                file.saved_revision = revision;
                file.save_error = None;
                let words = file.content.word_count();
                let added = words.saturating_sub(file.saved_words) as u32;
                file.saved_words = words;
                if added > 0 {
                    self.stats.add(added);
                    self.session_words += added;
                    let _ = self.stats.save(project.root());
                }
            }
            Err(e) => file.save_error = Some(e.to_string()),
        }
    }

    /// The folder new entries go into: the selected folder, the selected
    /// file's folder, or the root.
    fn target_folder(&self) -> RelPath {
        let Some(project) = &self.project else { return String::new() };
        match self.selected.as_deref().and_then(|s| project.find(s)) {
            Some(node) if node.is_folder() => node.path.clone(),
            Some(node) => luthier_core::split(&node.path).0.to_owned(),
            None => String::new(),
        }
    }

    /// Updates paths held by the UI after `old` moved to `new`.
    fn follow_rename(&mut self, old: &str, new: &str) {
        let remap = |path: &str| -> Option<String> {
            if path == old {
                Some(new.to_owned())
            } else {
                path.strip_prefix(old)
                    .and_then(|r| r.strip_prefix('/'))
                    .map(|r| luthier_core::join(new, r))
            }
        };
        if let Some(f) = &mut self.open
            && let Some(p) = remap(&f.rel)
        {
            f.rel = p;
            if let Some(project) = &self.project {
                let key = project.root().to_string_lossy().into_owned();
                self.config.last_files.insert(key, f.rel.clone());
            }
        }
        if let Some(s) = &self.selected
            && let Some(p) = remap(s)
        {
            self.selected = Some(p);
        }
        self.collapsed = self.collapsed.iter().map(|c| remap(c).unwrap_or_else(|| c.clone())).collect();
        self.anims.forget_prefix("fold:");
        self.recount_words();
    }

    // ---- tree operations ---------------------------------------------------

    pub fn new_entry(&mut self, parent: Option<RelPath>, folder: bool) -> Task<Message> {
        self.menu = None;
        let parent = parent.unwrap_or_else(|| self.target_folder());
        self.save_current();
        let Some(project) = &mut self.project else { return Task::none() };
        let created = if folder {
            project.create_folder(&parent, "New folder")
        } else {
            project.create_file(&parent, "Untitled")
        };
        match created {
            Ok(rel) => {
                if !parent.is_empty() && self.collapsed.remove(&parent) {
                    self.anims.go(format!("fold:{parent}"), true, self.now);
                }
                if folder {
                    self.selected = Some(rel.clone());
                } else {
                    self.open_file(rel.clone());
                    self.recount_words();
                }
                self.start_rename(rel)
            }
            Err(e) => {
                self.error(e.to_string());
                Task::none()
            }
        }
    }

    pub fn start_rename(&mut self, path: RelPath) -> Task<Message> {
        let Some(node) = self.project.as_ref().and_then(|p| p.find(&path)) else {
            return Task::none();
        };
        let value = node.title().to_owned();
        self.rename = Some(Rename { path, value });
        self.blur_editors();
        Task::batch([operation::focus(RENAME_INPUT), operation::select_all(RENAME_INPUT)])
    }

    pub fn submit_rename(&mut self) {
        let Some(rename) = self.rename.take() else { return };
        self.save_current();
        let Some(project) = &mut self.project else { return };
        match project.rename(&rename.path, &rename.value) {
            Ok(new) => self.follow_rename(&rename.path, &new),
            Err(e) => self.error(e.to_string()),
        }
        self.focus_page();
    }

    pub fn trash_path(&mut self, path: &str) {
        self.save_current();
        let Some(project) = &mut self.project else { return };
        let name = project.find(path).map(|n| n.title().to_owned()).unwrap_or_else(|| path.to_owned());
        match project.trash(path) {
            Ok(id) => {
                if self.open.as_ref().is_some_and(|f| inside(&f.rel, path)) {
                    self.open = None;
                }
                if self.selected.as_deref().is_some_and(|s| inside(s, path)) {
                    self.selected = None;
                }
                self.recount_words();
                self.trash_items = self.project.as_ref().map(Project::trash_list).unwrap_or_default();
                self.toast = Some(Toast {
                    text: format!("Moved “{name}” to the trash"),
                    error: false,
                    undo: Some(id),
                    until: Some(Instant::now() + Duration::from_secs(7)),
                });
                self.anims.go_from("toast", false, true, self.now);
            }
            Err(e) => self.error(e.to_string()),
        }
    }

    pub fn restore(&mut self, id: &str) {
        let Some(project) = &mut self.project else { return };
        match project.restore(id) {
            Ok(rel) => {
                self.trash_items = project.trash_list();
                let is_note = rel.starts_with(luthier_core::project::NOTES_DIR);
                self.recount_words();
                if is_note {
                    self.refresh_notes();
                } else {
                    self.selected = Some(rel);
                }
            }
            Err(e) => self.error(format!("Could not restore: {e}")),
        }
    }

    pub fn row_context(&mut self, path: Option<RelPath>) {
        let Some(project) = &self.project else { return };
        let items = match path.as_deref().and_then(|p| project.find(p)) {
            Some(node) if node.is_folder() => {
                let p = node.path.clone();
                self.selected = Some(p.clone());
                vec![
                    MenuItem::new("file-plus", "New page here", Message::NewFile(Some(p.clone()))),
                    MenuItem::new("folder-plus", "New folder here", Message::NewFolder(Some(p.clone()))),
                    MenuItem::new("pencil", "Rename", Message::StartRename(p.clone())),
                    MenuItem::new("palette", "Icon and colour…", Message::FolderIcon(p.clone())),
                    MenuItem::new("trash-2", "Delete", Message::Trash(p)).danger(),
                ]
            }
            Some(node) => {
                let p = node.path.clone();
                self.selected = Some(p.clone());
                vec![
                    MenuItem::new("pencil", "Rename", Message::StartRename(p.clone())),
                    MenuItem::new("trash-2", "Delete", Message::Trash(p)).danger(),
                ]
            }
            None => vec![
                MenuItem::new("file-plus", "New page", Message::NewFile(Some(String::new()))),
                MenuItem::new("folder-plus", "New folder", Message::NewFolder(Some(String::new()))),
            ],
        };
        self.show_menu(items);
    }

    // ---- dragging -------------------------------------------------------

    pub fn drag_move(&mut self, at: Point) {
        self.cursor.set(at);
        match &mut self.drag {
            Some(Drag::Row { origin, at: pos, active, .. }) => {
                *pos = at;
                if !*active && origin.distance(at) > DRAG_THRESHOLD {
                    *active = true;
                    self.blur_editors();
                }
            }
            Some(Drag::Pull { note, origin }) => {
                // Pulling a note bookmark down opens it under the cursor and
                // keeps dragging the new window.
                if at.y - origin.y > 14.0 || origin.distance(at) > 28.0 {
                    let note = note.clone();
                    self.open_note(&note, Some(at));
                    if let Some(w) = self.windows.iter().find(|w| w.key == note) {
                        self.drag = Some(Drag::Window { grab: at - w.pos, note });
                    }
                }
            }
            Some(Drag::Window { note, grab }) => {
                let (note, grab) = (note.clone(), *grab);
                if let Some(w) = self.windows.iter_mut().find(|w| w.key == note) {
                    w.pos = at - grab;
                }
                self.clamp_windows();
                // Over the top band: the drop zone lights up and letting go
                // tucks the note back into its tab. The window itself keeps
                // its size and follows the cursor.
                let over_tabs = self.project.is_some() && at.y < crate::notes::DOCK_ZONE;
                if self.project.is_some() {
                    self.anims.go_from("dragwin", false, true, self.now);
                }
                let was = self.docking.as_ref() == Some(&note);
                if over_tabs != was {
                    self.anims.go_from("dock", false, over_tabs, self.now);
                    self.docking = over_tabs.then_some(note);
                }
            }
            Some(Drag::Resize { note, origin, start }) => {
                let (note, origin, start) = (note.clone(), *origin, *start);
                if let Some(w) = self.windows.iter_mut().find(|w| w.key == note) {
                    w.size = iced::Size::new(start.width + at.x - origin.x, start.height + at.y - origin.y);
                }
                self.clamp_windows();
            }
            None => {}
        }
    }

    /// Where a row being dragged would land, from the hovered row and the
    /// cursor's height within it.
    pub fn drop_hover(&mut self, path: RelPath, y: f32) {
        let Some(Drag::Row { path: dragged, active: true, target, .. }) = &mut self.drag else { return };
        let Some(project) = &self.project else { return };
        let Some(node) = project.find(&path) else { return };
        let new = if inside(&path, dragged) {
            None
        } else if node.is_folder() {
            let open = !self.collapsed.contains(&path) && !node.children().is_empty();
            if y < ROW_H * 0.25 {
                Some(DropTarget::Before(path))
            } else if y > ROW_H * 0.75 {
                Some(if open { DropTarget::IntoStart(path) } else { DropTarget::After(path) })
            } else {
                Some(DropTarget::Into(path))
            }
        } else if y < ROW_H / 2.0 {
            Some(DropTarget::Before(path))
        } else {
            Some(DropTarget::After(path))
        };
        *target = new;
    }

    pub fn drag_end(&mut self) -> Task<Message> {
        match self.drag.take() {
            Some(Drag::Row { path, active: false, .. }) => self.click_row(path),
            Some(Drag::Row { path, active: true, target: Some(target), .. }) => {
                self.drop_row(&path, target);
                Task::none()
            }
            Some(Drag::Window { note, .. }) => {
                self.anims.go("dragwin", false, self.now);
                self.anims.go("dock", false, self.now);
                if self.docking.take().as_ref() == Some(&note) {
                    self.close_note(&note);
                }
                Task::none()
            }
            Some(Drag::Pull { note, .. }) => {
                // A click on a note bookmark toggles its window.
                if self.windows.iter().any(|w| w.key == note) {
                    self.close_note(&note);
                } else {
                    self.open_note(&note, None);
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn click_row(&mut self, path: RelPath) -> Task<Message> {
        let Some(node) = self.project.as_ref().and_then(|p| p.find(&path)) else {
            return Task::none();
        };
        if node.is_folder() {
            let open = !self.collapsed.remove(&path);
            if open {
                self.collapsed.insert(path.clone());
            }
            self.anims.go_from(format!("fold:{path}"), open, !open, self.now);
            self.selected = Some(path);
        } else {
            self.rename = None;
            self.open_file(path);
            self.focus_page();
        }
        Task::none()
    }

    fn drop_row(&mut self, path: &str, target: DropTarget) {
        let Some(project) = &self.project else { return };
        let name = luthier_core::split(path).1;
        let without = |parent: &str| -> Vec<String> {
            let (p, _) = luthier_core::split(path);
            project
                .children_names(parent)
                .into_iter()
                .filter(|n| !(p == parent && n == name))
                .collect()
        };
        let (parent, index) = match &target {
            DropTarget::Before(t) | DropTarget::After(t) => {
                let (parent, tname) = luthier_core::split(t);
                let siblings = without(parent);
                let Some(i) = siblings.iter().position(|n| n == tname) else { return };
                let i = if matches!(target, DropTarget::After(_)) { i + 1 } else { i };
                (parent.to_owned(), i)
            }
            DropTarget::Into(f) => (f.clone(), without(f).len()),
            DropTarget::IntoStart(f) => (f.clone(), 0),
            DropTarget::End => (String::new(), without("").len()),
        };
        if inside(&parent, path) {
            return;
        }
        self.save_current();
        let Some(project) = &mut self.project else { return };
        match project.move_node(path, &parent, index) {
            Ok(new) => {
                if !parent.is_empty() && self.collapsed.remove(&parent) {
                    self.anims.go(format!("fold:{parent}"), true, self.now);
                }
                if new != path {
                    self.follow_rename(path, &new);
                }
                self.selected = Some(new);
            }
            Err(e) => self.error(e.to_string()),
        }
    }
}
