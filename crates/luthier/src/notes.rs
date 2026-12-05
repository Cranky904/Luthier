//! Notes: the ribbon of note bookmarks and their floating windows.

use crate::app::{App, MenuItem, Message, NoteEntry, NoteKey, NoteWindow, Toast};
use crate::files::syntax_for;
use crate::icons;
use iced::time::{Duration, Instant};
use iced::{Point, Size};
use luthier_core::{Decor, Project};
use luthier_editor::{Content, EditorEvent};

pub const WINDOW_MIN: Size = Size::new(260.0, 180.0);
pub const TOP_BAR: f32 = 44.0;
/// Width a note window opens at.
pub const NOTE_WIDTH: f32 = 420.0;
/// Dragging a note window with the cursor above this line tucks it away.
pub const DOCK_ZONE: f32 = TOP_BAR + 64.0;
/// How long a note takes to turn from its tab into a window and back
/// (`LUTHIER_SLOW_MORPH=ms` slows it down, for screenshots mid-way).
fn morph_ms() -> u64 {
    std::env::var("LUTHIER_SLOW_MORPH").ok().and_then(|v| v.parse().ok()).unwrap_or(280)
}

/// The notes of `project` as ribbon entries.
pub fn entries_of(project: &Project, local: bool) -> Vec<NoteEntry> {
    let root = project.root().to_path_buf();
    project
        .notes()
        .into_iter()
        .map(|n| {
            let seed = format!("{}/{}", root.display(), n.file);
            let hex = if icons::parse_hex(&n.color).is_some() { n.color.clone() } else { icons::color_for(&seed).to_owned() };
            let icon = if icons::exists(&n.icon) { n.icon } else { icons::DEFAULT_NOTE.to_owned() };
            NoteEntry {
                key: NoteKey { root: root.clone(), file: n.file },
                title: n.title,
                icon,
                color: icons::color_or(&hex, &seed),
                hex,
                local,
            }
        })
        .collect()
}

impl App {
    /// Reloads the notes ribbon: this project's notes, plus every other
    /// project's when notes are shared.
    pub fn refresh_notes(&mut self) {
        let Some(project) = &self.project else {
            self.notes.clear();
            return;
        };
        let mut notes = entries_of(project, true);
        if self.config.share_notes {
            for card in self.recent.iter().filter(|c| c.exists && c.path != project.root()) {
                if let Ok(other) = Project::open(&card.path) {
                    notes.extend(entries_of(&other, false));
                }
            }
        }
        self.notes = notes;
        // Keep open windows in sync with renames/recolours.
        for w in &mut self.windows {
            if let Some(n) = self.notes.iter().find(|n| n.key == w.key) {
                w.title = n.title.clone();
                w.icon = n.icon.clone();
                w.color = n.color;
            }
        }
    }

    pub fn find_note(&self, key: &NoteKey) -> Option<&NoteEntry> {
        self.notes.iter().find(|n| &n.key == key).or_else(|| {
            self.overview
                .as_ref()?
                .notes
                .iter()
                .flat_map(|(_, notes)| notes)
                .find(|n| &n.key == key)
        })
    }

    /// Opens a note window (or brings it to the front). With `at`, the
    /// window's title bar is placed under that point (pulled out).
    pub fn open_note(&mut self, key: &NoteKey, at: Option<Point>) {
        if self.windows.iter().any(|w| &w.key == key) {
            self.raise_window(key);
            return;
        }
        // Still shrinking back into its tab: turn it around.
        if let Some(i) = self.leaving.iter().position(|w| &w.key == key) {
            let mut w = self.leaving.remove(i);
            if let Some(p) = at {
                w.pos = Point::new(p.x - w.size.width / 2.0, p.y - 16.0);
            }
            self.windows.push(w);
            self.clamp_windows();
            self.anims.go_for(format!("win:{}", key.anim_key()), true, self.now, morph_ms());
            self.update_page_shift();
            return;
        }
        let Some(entry) = self.find_note(key).cloned() else { return };
        let path = key.root.join(Project::note_rel(&key.file));
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                self.error(format!("Could not open the note: {e}"));
                return;
            }
        };
        let size = Size::new(NOTE_WIDTH.min(self.window.width - 32.0), 520.0_f32.min(self.window.height - 140.0));
        let cascade = (self.windows.len() % 6) as f32 * 26.0;
        let pos = match at {
            Some(p) => Point::new(p.x - size.width / 2.0, p.y - 16.0),
            None => Point::new(self.window.width - size.width - 28.0 - cascade, TOP_BAR + 70.0 + cascade),
        };
        let content = Content::new(&text, syntax_for(&key.file));
        self.windows.push(NoteWindow {
            key: key.clone(),
            title: entry.title,
            icon: entry.icon,
            color: entry.color,
            saved_revision: content.revision(),
            content,
            last_edit: Instant::now(),
            save_error: None,
            pos,
            size,
        });
        // The window grows out of its tab.
        self.anims.snap(format!("win:{}", key.anim_key()), false);
        self.anims.go_for(format!("win:{}", key.anim_key()), true, self.now, morph_ms());
        self.clamp_windows();
        self.update_page_shift();
    }

    pub fn close_note(&mut self, key: &NoteKey) {
        self.save_note(key);
        if let Some(w) = self.windows.iter().find(|w| &w.key == key)
            && let Some(e) = &w.save_error
        {
            let e = e.clone();
            self.error(format!("Keeping the note open: it could not be saved ({e})"));
            return;
        }
        let was_focused = self.windows.iter().any(|w| &w.key == key && w.content.is_focused());
        // The window shrinks back into its tab before it is dropped.
        if let Some(i) = self.windows.iter().position(|w| &w.key == key) {
            let w = self.windows.remove(i);
            w.content.set_focused(false);
            self.leaving.push(w);
        }
        self.anims.go_for(format!("win:{}", key.anim_key()), false, self.now, morph_ms());
        self.update_page_shift();
        if was_focused {
            self.focus_page();
        }
    }

    pub fn save_note(&mut self, key: &NoteKey) {
        let Some(w) = self.windows.iter_mut().find(|w| &w.key == key) else { return };
        if !w.is_dirty() {
            return;
        }
        let revision = w.content.revision();
        let rel = Project::note_rel(&w.key.file);
        match luthier_core::project::write_in(&w.key.root, &rel, &w.content.text()) {
            Ok(()) => {
                w.saved_revision = revision;
                w.save_error = None;
            }
            Err(e) => w.save_error = Some(e.to_string()),
        }
    }

    /// Forgets closed windows that have finished turning back into tabs.
    pub fn drop_left_windows(&mut self) {
        let (anims, now) = (&self.anims, self.now);
        self.leaving.retain(|w| anims.get(&format!("win:{}", w.key.anim_key()), now) > 0.0001);
    }

    pub fn raise_window(&mut self, key: &NoteKey) {
        if let Some(i) = self.windows.iter().position(|w| &w.key == key)
            && i + 1 != self.windows.len()
        {
            let w = self.windows.remove(i);
            self.windows.push(w);
        }
    }

    pub fn note_editor_event(&mut self, key: &NoteKey, event: EditorEvent) {
        match event {
            EditorEvent::Edited => {
                if let Some(w) = self.windows.iter_mut().find(|w| &w.key == key) {
                    w.last_edit = Instant::now();
                }
            }
            EditorEvent::Focused => {
                self.menu = None;
                if self.rename.is_some() {
                    self.submit_rename();
                    if let Some(w) = self.windows.iter().find(|w| &w.key == key) {
                        w.content.set_focused(true);
                    }
                }
                if let Some(f) = &self.open {
                    f.content.set_focused(false);
                }
                for w in self.windows.iter().filter(|w| &w.key != key) {
                    w.content.set_focused(false);
                }
                self.raise_window(key);
            }
        }
    }

    /// Keeps every note window a sensible size and inside the app window.
    pub fn clamp_windows(&mut self) {
        let area = self.window;
        for w in &mut self.windows {
            w.size.width = w.size.width.clamp(WINDOW_MIN.width.min(area.width), area.width.max(WINDOW_MIN.width));
            w.size.height = w.size.height.clamp(WINDOW_MIN.height.min(area.height), area.height.max(WINDOW_MIN.height));
            w.pos.x = w.pos.x.clamp(0.0, (area.width - w.size.width).max(0.0));
            w.pos.y = w.pos.y.clamp(0.0, (area.height - w.size.height).max(0.0));
        }
    }

    /// Room kept free on the right of the page while notes are open. Fixed,
    /// so moving or resizing a note never makes the page move.
    pub fn page_shift_amount(&self) -> f32 {
        NOTE_WIDTH + 36.0
    }

    pub fn update_page_shift(&mut self) {
        let on = self.config.notes_push_page && self.project.is_some() && !self.windows.is_empty();
        self.anims.go_from("shift", false, on, self.now);
    }

    pub fn note_context(&mut self, key: NoteKey) {
        let open = self.windows.iter().any(|w| w.key == key);
        let mut items = vec![if open {
            MenuItem::new("x", "Close", Message::CloseNote(key.clone()))
        } else {
            MenuItem::new("panel-top-open", "Open", Message::OpenNote(key.clone()))
        }];
        items.push(MenuItem::new("palette", "Name, icon and colour…", Message::EditNote(key.clone())));
        items.push(MenuItem::new("trash-2", "Delete", Message::TrashNote(key)).danger());
        self.show_menu(items);
    }

    pub fn plus_context(&mut self) {
        self.show_menu(vec![
            MenuItem::new("plus", "New note", Message::NewNoteDialog),
            MenuItem::new("import", "Import notes from another project…", Message::ImportNotesDialog),
        ]);
    }

    /// Runs `f` on the project that owns `key` (the open one, or another
    /// project opened just for this).
    fn with_owner<T>(
        &mut self,
        key: &NoteKey,
        f: impl FnOnce(&mut Project) -> luthier_core::Result<T>,
    ) -> Result<T, String> {
        match &mut self.project {
            Some(p) if p.root() == key.root => f(p).map_err(|e| e.to_string()),
            _ => {
                let mut other = Project::open(&key.root).map_err(|e| e.to_string())?;
                f(&mut other).map_err(|e| e.to_string())
            }
        }
    }

    pub fn edit_note(&mut self, key: &NoteKey, name: &str, decor: Decor) -> Result<(), String> {
        self.save_note(key);
        let file = key.file.clone();
        let new_file = self.with_owner(key, |p| {
            let new_file = p.rename_note(&file, name)?;
            p.set_note_decor(&new_file, decor)?;
            Ok(new_file)
        })?;
        let new_key = NoteKey { root: key.root.clone(), file: new_file };
        if let Some(w) = self.windows.iter_mut().find(|w| &w.key == key) {
            w.key = new_key;
        }
        self.refresh_notes();
        if self.project.is_none() {
            self.overview = None;
        }
        Ok(())
    }

    pub fn trash_note(&mut self, key: &NoteKey) {
        self.save_note(key);
        self.windows.retain(|w| &w.key != key);
        self.leaving.retain(|w| &w.key != key);
        self.anims.forget(&format!("win:{}", key.anim_key()));
        self.update_page_shift();
        let rel = Project::note_rel(&key.file);
        let local = self.project.as_ref().is_some_and(|p| p.root() == key.root);
        match self.with_owner(key, |p| p.trash(&rel)) {
            Ok(id) => {
                let title = key.file.rsplit_once('.').map_or(key.file.as_str(), |(s, _)| s).to_owned();
                self.toast = Some(Toast {
                    text: format!("Moved the note “{title}” to the trash"),
                    error: false,
                    undo: local.then_some(id),
                    until: Some(Instant::now() + Duration::from_secs(7)),
                });
                self.anims.go_from("toast", false, true, self.now);
                self.refresh_notes();
                if let Some(p) = &self.project {
                    self.trash_items = p.trash_list();
                }
            }
            Err(e) => self.error(e),
        }
    }
}
