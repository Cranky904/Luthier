//! Application state, messages and update logic.

use crate::config::Config;
use crate::theme::Theme;
use iced::keyboard::{self, key};
use iced::time::{Duration, Instant};
use iced::widget::operation;
use iced::{Event, Font, Subscription, Task, event, window};
use luthier_core::{FileKind, Project, RelPath};
use luthier_editor::{Appearance, Content, EditorEvent, PlainText, SearchQuery, Syntax};
use luthier_md::Markdown;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// Autosave fires this long after the last keystroke.
const AUTOSAVE_DELAY: Duration = Duration::from_millis(1000);

pub const FIND_INPUT: &str = "find-input";
pub const REPLACE_INPUT: &str = "replace-input";
pub const RENAME_INPUT: &str = "rename-input";

pub struct App {
    pub config: Config,
    pub themes: Vec<Theme>,
    pub system_dark: bool,
    pub fonts: Fonts,
    pub project: Option<Project>,
    pub open: Option<OpenFile>,
    pub selected: Option<RelPath>,
    pub collapsed: HashSet<RelPath>,
    pub rename: Option<Rename>,
    pub confirm_trash: Option<RelPath>,
    pub find: Option<FindBar>,
    /// Word counts of manuscript files (the open one is live).
    pub word_counts: HashMap<RelPath, usize>,
    pub session_start_words: usize,
    pub notice: Option<Notice>,
    /// A folder the user opened that is not a project yet.
    pub adopt: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy)]
pub struct Fonts {
    pub ui: Font,
    pub editor: Font,
    pub mono: Font,
}

pub struct OpenFile {
    pub rel: RelPath,
    pub content: Content,
    pub saved_revision: u64,
    pub last_edit: Instant,
    pub save_error: Option<String>,
}

impl OpenFile {
    pub fn is_dirty(&self) -> bool {
        self.content.revision() != self.saved_revision
    }
}

pub struct Rename {
    pub path: RelPath,
    pub value: String,
}

#[derive(Debug, Clone, Default)]
pub struct FindBar {
    pub query: String,
    pub replacement: String,
    pub show_replace: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub error: Option<String>,
}

impl FindBar {
    fn query(&self) -> SearchQuery {
        SearchQuery {
            pattern: self.query.clone(),
            case_sensitive: self.case_sensitive,
            whole_word: self.whole_word,
            regex: self.regex,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Notice {
    pub text: String,
    pub error: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    NewProject,
    NewProjectPicked(Option<PathBuf>),
    OpenProject,
    OpenProjectPicked(Option<PathBuf>),
    OpenRecent(PathBuf),
    AdoptConfirm,
    AdoptCancel,
    CloseProject,

    Select(RelPath),
    NewFile,
    NewFolder,
    StartRename,
    RenameInput(String),
    RenameSubmit,
    Trash,
    TrashConfirm,
    MoveUp,
    MoveDown,

    Editor(EditorEvent),
    Tick(Instant),

    OpenFind { replace: bool },
    CloseFind,
    FindInput(String),
    ReplaceInput(String),
    FindNext,
    FindPrev,
    ReplaceOne,
    ReplaceAll,
    ToggleCase,
    ToggleWholeWord,
    ToggleRegex,
    ToggleReplace,

    Shortcut(Shortcut),
    WindowUnfocused,
    CloseRequested,
    SystemTheme(bool),
    DismissNotice,
    /// Dev aid: `LUTHIER_SCREENSHOT=out.png` saves one frame and exits.
    DevScreenshot(window::Screenshot),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Save,
    Find,
    Replace,
    ToggleSidebar,
    NewFile,
    NewFolder,
    OpenProject,
    Rename,
    Escape,
    FindNext,
    FindPrev,
    ZoomIn,
    ZoomOut,
    ZoomReset,
}

fn leak(s: &str) -> &'static str {
    Box::leak(s.to_owned().into_boxed_str())
}

impl Fonts {
    fn from_config(config: &Config) -> Self {
        let named = |name: &str| match name.trim() {
            "" | "sans-serif" | "sans" => Font::DEFAULT,
            "monospace" | "mono" => Font::MONOSPACE,
            "serif" => Font { family: iced::font::Family::Serif, ..Font::DEFAULT },
            other => Font::with_name(leak(other)),
        };
        Self {
            ui: named(&config.ui_font),
            editor: named(&config.editor.font),
            mono: named(&config.editor.mono_font),
        }
    }
}

fn syntax_for(rel: &str) -> Box<dyn Syntax> {
    match FileKind::from_name(rel) {
        Some(FileKind::Markdown) => Box::new(Markdown),
        // Purfle gets its own syntax once the format is specified.
        Some(FileKind::Purfle | FileKind::Text) | None => Box::new(PlainText),
    }
}

impl App {
    pub fn boot() -> (Self, Task<Message>) {
        let (config, config_error) = Config::load();
        Config::seed_themes();
        let (themes, theme_errors) = Theme::load_all(&Config::themes_dir());
        let fonts = Fonts::from_config(&config);

        let mut app = Self {
            config,
            themes,
            system_dark: true,
            fonts,
            project: None,
            open: None,
            selected: None,
            collapsed: HashSet::new(),
            rename: None,
            confirm_trash: None,
            find: None,
            word_counts: HashMap::new(),
            session_start_words: 0,
            notice: None,
            adopt: None,
        };

        let errors: Vec<String> = config_error.into_iter().chain(theme_errors).collect();
        if !errors.is_empty() {
            app.error(errors.join("\n"));
        }

        // Reopen the most recent project, if it still exists.
        if let Some(root) = app.config.recent_projects.first().cloned()
            && Project::is_project(&root)
        {
            app.open_project(root);
        }

        let theme = iced::system::theme().map(|mode| Message::SystemTheme(is_dark(mode)));
        let mut tasks = vec![theme];
        if std::env::var_os("LUTHIER_SCREENSHOT").is_some() {
            if let Ok(q) = std::env::var("LUTHIER_DEV_FIND") {
                tasks.push(app.update(Message::OpenFind { replace: true }));
                tasks.push(app.update(Message::FindInput(q)));
            }
            tasks.push(
                Task::perform(async { std::thread::sleep(Duration::from_millis(1500)) }, |_| ())
                    .then(|_| window::latest())
                    .and_then(window::screenshot)
                    .map(Message::DevScreenshot),
            );
        }
        (app, Task::batch(tasks))
    }

    pub fn title(&self) -> String {
        match (&self.project, &self.open) {
            (Some(p), Some(f)) => {
                let name = luthier_core::split(&f.rel).1;
                let dirty = if f.is_dirty() { " •" } else { "" };
                format!("{name}{dirty} — {} — Luthier", p.title())
            }
            (Some(p), None) => format!("{} — Luthier", p.title()),
            _ => "Luthier".into(),
        }
    }

    pub fn theme(&self) -> &Theme {
        let name = if self.config.theme == "auto" {
            if self.system_dark { &self.config.dark_theme } else { &self.config.light_theme }
        } else {
            &self.config.theme
        };
        self.themes
            .iter()
            .find(|t| &t.name == name)
            .or_else(|| self.themes.iter().find(|t| t.dark == self.system_dark))
            .unwrap_or(&self.themes[0])
    }

    pub fn appearance(&self) -> Appearance {
        let e = &self.config.editor;
        Appearance {
            font: self.fonts.editor,
            mono: self.fonts.mono,
            size: e.size.clamp(10.0, 48.0),
            line_height: e.line_height.clamp(1.0, 3.0),
            column_width: e.column_width.clamp(300.0, 1600.0),
            page_padding: 56.0,
            padding_top: 64.0,
            colors: self.theme().editor_colors(),
        }
    }

    pub fn manuscript_words(&self) -> usize {
        self.word_counts.values().sum()
    }

    fn info(&mut self, text: impl Into<String>) {
        self.notice = Some(Notice { text: text.into(), error: false });
    }

    fn error(&mut self, text: impl Into<String>) {
        self.notice = Some(Notice { text: text.into(), error: true });
    }

    fn save_config(&mut self) {
        if let Err(e) = self.config.save() {
            self.error(format!("Could not save settings: {e}"));
        }
    }

    // ---- project & files ------------------------------------------------

    fn open_project(&mut self, root: PathBuf) {
        self.save_current();
        match Project::open(&root) {
            Ok(project) => self.set_project(project),
            Err(e) => self.error(format!("Could not open project: {e}")),
        }
    }

    fn set_project(&mut self, project: Project) {
        let root = project.root().to_path_buf();
        self.project = Some(project);
        self.open = None;
        self.selected = None;
        self.find = None;
        self.rename = None;
        self.collapsed.clear();
        self.recount_words();
        self.session_start_words = self.manuscript_words();
        self.config.remember_project(&root);
        self.save_config();

        let key = root.to_string_lossy().into_owned();
        let last = self.config.last_files.get(&key).cloned();
        let project = self.project.as_ref().expect("just set");
        let target = last
            .filter(|rel| project.find(rel).is_some())
            .or_else(|| project.manuscript_files().first().map(|n| n.path.clone()));
        if let Some(rel) = target {
            self.open_file(rel);
        }
    }

    /// Re-reads word counts of every manuscript file (the open file's count
    /// comes from the editor, which may be ahead of the disk).
    fn recount_words(&mut self) {
        self.word_counts.clear();
        let Some(project) = &self.project else { return };
        for node in project.manuscript_files() {
            let words = match &self.open {
                Some(f) if f.rel == node.path => f.content.word_count(),
                _ => project.read(&node.path).map(|t| luthier_core::words::count(&t)).unwrap_or(0),
            };
            self.word_counts.insert(node.path.clone(), words);
        }
    }

    fn open_file(&mut self, rel: RelPath) {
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
                    rel: rel.clone(),
                    content,
                    last_edit: Instant::now(),
                    save_error: None,
                });
                self.selected = Some(rel);
                self.save_config();
                if let Some(find) = &self.find {
                    let query = find.query();
                    if let Some(f) = &self.open {
                        let _ = f.content.set_search(Some(query));
                        f.content.set_focused(false);
                    }
                }
            }
            Err(e) => self.error(format!("Could not open {rel}: {e}")),
        }
    }

    /// Saves the open file if it has unsaved changes.
    fn save_current(&mut self) {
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
            }
            Err(e) => file.save_error = Some(e.to_string()),
        }
    }

    /// The folder new entries go into: the selected folder, the selected
    /// file's folder, or the manuscript.
    fn target_folder(&self) -> RelPath {
        let Some(project) = &self.project else { return String::new() };
        match self.selected.as_deref().and_then(|s| project.find(s)) {
            Some(node) if node.is_folder() => node.path.clone(),
            Some(node) => luthier_core::split(&node.path).0.to_owned(),
            None => project.manifest.project.manuscript.clone(),
        }
    }

    /// Updates the open file's path after it (or a folder holding it) moved.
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
        }
        if let Some(s) = &self.selected
            && let Some(p) = remap(s)
        {
            self.selected = Some(p);
        }
        self.collapsed = self.collapsed.iter().map(|c| remap(c).unwrap_or_else(|| c.clone())).collect();
    }

    fn focus_editor(&self, focused: bool) {
        if let Some(f) = &self.open {
            f.content.set_focused(focused);
        }
    }

    fn start_rename(&mut self, path: RelPath) -> Task<Message> {
        let Some(node) = self.project.as_ref().and_then(|p| p.find(&path)) else {
            return Task::none();
        };
        let value = node.title().to_owned();
        self.rename = Some(Rename { path, value });
        self.focus_editor(false);
        Task::batch([operation::focus(RENAME_INPUT), operation::select_all(RENAME_INPUT)])
    }

    // ---- find -----------------------------------------------------------

    fn apply_search(&mut self, incremental: bool) {
        let (Some(find), Some(file)) = (&mut self.find, &self.open) else { return };
        let query = (!find.query.is_empty()).then(|| find.query());
        match file.content.set_search(query) {
            Ok(()) => {
                find.error = None;
                if incremental {
                    file.content.find_incremental();
                }
            }
            Err(e) => find.error = Some(e),
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::NewProject => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Create a new novel project")
                            .set_file_name("My Novel")
                            .save_file()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    Message::NewProjectPicked,
                );
            }
            Message::NewProjectPicked(Some(path)) => {
                let title = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.save_current();
                match Project::create(&path, &title) {
                    Ok(project) => self.set_project(project),
                    Err(e) => self.error(format!("Could not create project: {e}")),
                }
            }
            Message::OpenProject => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Open a novel project folder")
                            .pick_folder()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    Message::OpenProjectPicked,
                );
            }
            Message::OpenProjectPicked(Some(path)) | Message::OpenRecent(path) => {
                if Project::is_project(&path) {
                    self.open_project(path);
                } else if path.is_dir() {
                    self.adopt = Some(path);
                } else {
                    self.config.recent_projects.retain(|p| p != &path);
                    self.save_config();
                    self.error(format!("{} no longer exists", path.display()));
                }
            }
            Message::NewProjectPicked(None) | Message::OpenProjectPicked(None) => {}
            Message::AdoptConfirm => {
                if let Some(path) = self.adopt.take() {
                    let title = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.save_current();
                    match Project::create(&path, &title) {
                        Ok(project) => self.set_project(project),
                        Err(e) => self.error(format!("Could not create project: {e}")),
                    }
                }
            }
            Message::AdoptCancel => self.adopt = None,
            Message::CloseProject => {
                self.save_current();
                self.project = None;
                self.open = None;
                self.find = None;
                self.rename = None;
                self.word_counts.clear();
            }

            Message::Select(path) => {
                self.confirm_trash = None;
                let Some(node) = self.project.as_ref().and_then(|p| p.find(&path)) else {
                    return Task::none();
                };
                if node.is_folder() {
                    if !self.collapsed.remove(&path) {
                        self.collapsed.insert(path.clone());
                    }
                    self.selected = Some(path);
                } else {
                    self.open_file(path);
                    if self.find.is_none() {
                        self.focus_editor(true);
                    }
                }
            }
            Message::NewFile | Message::NewFolder => {
                let folder = matches!(message, Message::NewFolder);
                let parent = self.target_folder();
                let Some(project) = &mut self.project else { return Task::none() };
                let created = if folder {
                    project.create_folder(&parent, "New folder")
                } else {
                    project.create_file(&parent, "Untitled")
                };
                match created {
                    Ok(rel) => {
                        self.collapsed.remove(&parent);
                        if folder {
                            self.selected = Some(rel.clone());
                        } else {
                            self.open_file(rel.clone());
                            self.recount_words();
                        }
                        return self.start_rename(rel);
                    }
                    Err(e) => self.error(e.to_string()),
                }
            }
            Message::StartRename => {
                if let Some(path) = self.selected.clone() {
                    return self.start_rename(path);
                }
            }
            Message::RenameInput(value) => {
                if let Some(r) = &mut self.rename {
                    r.value = value;
                }
            }
            Message::RenameSubmit => {
                let Some(rename) = self.rename.take() else { return Task::none() };
                self.save_current();
                let Some(project) = &mut self.project else { return Task::none() };
                match project.rename(&rename.path, &rename.value) {
                    Ok(new) => {
                        self.follow_rename(&rename.path, &new);
                        self.recount_words();
                    }
                    Err(e) => self.error(e.to_string()),
                }
                self.focus_editor(self.find.is_none());
            }
            Message::Trash => {
                self.confirm_trash = self.selected.clone();
            }
            Message::TrashConfirm => {
                let Some(path) = self.confirm_trash.take() else { return Task::none() };
                self.save_current();
                let Some(project) = &mut self.project else { return Task::none() };
                match project.trash(&path) {
                    Ok(()) => {
                        let inside = |p: &str| p == path || p.starts_with(&format!("{path}/"));
                        if self.open.as_ref().is_some_and(|f| inside(&f.rel)) {
                            self.open = None;
                        }
                        self.selected = None;
                        self.recount_words();
                        self.info(format!("Moved “{}” to .luthier/trash", luthier_core::split(&path).1));
                    }
                    Err(e) => self.error(e.to_string()),
                }
            }
            Message::MoveUp | Message::MoveDown => {
                let delta = if matches!(message, Message::MoveUp) { -1 } else { 1 };
                if let (Some(project), Some(path)) = (&mut self.project, &self.selected)
                    && let Err(e) = project.reorder(path, delta)
                {
                    self.error(e.to_string());
                }
                self.recount_words();
            }

            Message::Editor(EditorEvent::Edited) => {
                if let Some(file) = &mut self.open {
                    file.last_edit = Instant::now();
                    let is_manuscript = self.project.as_ref().is_some_and(|p| p.is_manuscript(&file.rel));
                    if is_manuscript {
                        self.word_counts.insert(file.rel.clone(), file.content.word_count());
                    }
                }
            }
            Message::Editor(EditorEvent::Focused) => {
                self.rename = None;
            }
            Message::Tick(now) => {
                if let Some(file) = &self.open
                    && file.is_dirty()
                    && now.saturating_duration_since(file.last_edit) >= AUTOSAVE_DELAY
                {
                    self.save_current();
                }
            }

            Message::OpenFind { replace } => {
                let selected = self
                    .open
                    .as_ref()
                    .map(|f| f.content.selected_text())
                    .filter(|s| !s.is_empty() && !s.contains('\n'));
                let find = self.find.get_or_insert_with(FindBar::default);
                find.show_replace |= replace;
                if let Some(s) = selected {
                    find.query = s;
                }
                self.focus_editor(false);
                self.apply_search(false);
                let target = if replace && self.find.as_ref().is_some_and(|f| !f.query.is_empty()) {
                    REPLACE_INPUT
                } else {
                    FIND_INPUT
                };
                return Task::batch([operation::focus(target), operation::select_all(target)]);
            }
            Message::CloseFind => {
                self.find = None;
                if let Some(f) = &self.open {
                    let _ = f.content.set_search(None);
                    f.content.set_focused(true);
                    f.content.reveal_caret();
                }
            }
            Message::FindInput(query) => {
                if let Some(find) = &mut self.find {
                    find.query = query;
                }
                self.apply_search(true);
            }
            Message::ReplaceInput(value) => {
                if let Some(find) = &mut self.find {
                    find.replacement = value;
                }
            }
            Message::FindNext | Message::FindPrev => {
                if let Some(f) = &self.open {
                    f.content.find_next(matches!(message, Message::FindNext));
                }
            }
            Message::ReplaceOne => {
                if let (Some(find), Some(file)) = (&self.find, &mut self.open) {
                    let before = file.content.revision();
                    file.content.replace_current(&find.replacement);
                    if file.content.revision() != before {
                        file.last_edit = Instant::now();
                    }
                }
                return self.update(Message::Editor(EditorEvent::Edited));
            }
            Message::ReplaceAll => {
                if let (Some(find), Some(file)) = (&self.find, &mut self.open) {
                    let n = file.content.replace_all(&find.replacement);
                    file.last_edit = Instant::now();
                    let text = match n {
                        0 => "No matches to replace".to_owned(),
                        1 => "Replaced 1 match (Ctrl+Z undoes it)".to_owned(),
                        n => format!("Replaced {n} matches (Ctrl+Z undoes them all)"),
                    };
                    self.info(text);
                }
                return self.update(Message::Editor(EditorEvent::Edited));
            }
            Message::ToggleCase | Message::ToggleWholeWord | Message::ToggleRegex => {
                if let Some(find) = &mut self.find {
                    match message {
                        Message::ToggleCase => find.case_sensitive ^= true,
                        Message::ToggleWholeWord => find.whole_word ^= true,
                        _ => find.regex ^= true,
                    }
                }
                self.apply_search(true);
            }
            Message::ToggleReplace => {
                if let Some(find) = &mut self.find {
                    find.show_replace ^= true;
                }
            }

            Message::Shortcut(shortcut) => return self.shortcut(shortcut),
            Message::WindowUnfocused => self.save_current(),
            Message::CloseRequested => {
                self.save_current();
                if let Some(e) = self.open.as_ref().and_then(|f| f.save_error.clone()) {
                    // Do not lose work: stay open and say why.
                    self.error(format!("Not closing: the current file could not be saved ({e})"));
                    return Task::none();
                }
                return iced::exit();
            }
            Message::SystemTheme(dark) => self.system_dark = dark,
            Message::DismissNotice => self.notice = None,
            Message::DevScreenshot(shot) => {
                if let Some(path) = std::env::var_os("LUTHIER_SCREENSHOT") {
                    let result = std::fs::File::create(&path).map_err(|e| e.to_string()).and_then(|file| {
                        let mut png = png::Encoder::new(std::io::BufWriter::new(file), shot.size.width, shot.size.height);
                        png.set_color(png::ColorType::Rgba);
                        png.set_depth(png::BitDepth::Eight);
                        let mut writer = png.write_header().map_err(|e| e.to_string())?;
                        writer.write_image_data(&shot.rgba).map_err(|e| e.to_string())
                    });
                    if let Err(e) = result {
                        eprintln!("screenshot failed: {e}");
                    }
                }
                return iced::exit();
            }
        }
        Task::none()
    }

    fn shortcut(&mut self, shortcut: Shortcut) -> Task<Message> {
        match shortcut {
            Shortcut::Save => {
                self.save_current();
                if let Some(e) = self.open.as_ref().and_then(|f| f.save_error.clone()) {
                    self.error(format!("Save failed: {e}"));
                }
            }
            Shortcut::Find if self.open.is_some() => return self.update(Message::OpenFind { replace: false }),
            Shortcut::Replace if self.open.is_some() => return self.update(Message::OpenFind { replace: true }),
            Shortcut::Find | Shortcut::Replace => {}
            Shortcut::ToggleSidebar => {
                self.config.show_sidebar ^= true;
                self.save_config();
            }
            Shortcut::NewFile if self.project.is_some() => return self.update(Message::NewFile),
            Shortcut::NewFolder if self.project.is_some() => return self.update(Message::NewFolder),
            Shortcut::NewFile | Shortcut::NewFolder => {}
            Shortcut::OpenProject => return self.update(Message::OpenProject),
            Shortcut::Rename => return self.update(Message::StartRename),
            Shortcut::Escape => {
                if self.rename.take().is_some() {
                    self.focus_editor(self.find.is_none());
                } else if self.confirm_trash.take().is_some() {
                } else if self.find.is_some() {
                    return self.update(Message::CloseFind);
                } else if self.adopt.take().is_some() {
                } else {
                    self.notice = None;
                }
            }
            Shortcut::FindNext => return self.update(Message::FindNext),
            Shortcut::FindPrev => return self.update(Message::FindPrev),
            Shortcut::ZoomIn | Shortcut::ZoomOut | Shortcut::ZoomReset => {
                let size = &mut self.config.editor.size;
                *size = match shortcut {
                    Shortcut::ZoomIn => (*size + 1.0).min(40.0),
                    Shortcut::ZoomOut => (*size - 1.0).max(12.0),
                    _ => crate::config::EditorConfig::default().size,
                };
                self.save_config();
            }
        }
        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            event::listen_with(map_event),
            iced::system::theme_changes().map(|mode| Message::SystemTheme(is_dark(mode))),
        ];
        if self.open.as_ref().is_some_and(OpenFile::is_dirty) {
            subs.push(iced::time::every(Duration::from_millis(250)).map(Message::Tick));
        }
        Subscription::batch(subs)
    }
}

fn is_dark(mode: iced::theme::Mode) -> bool {
    !matches!(mode, iced::theme::Mode::Light)
}

fn map_event(event: Event, _status: event::Status, _window: window::Id) -> Option<Message> {
    match event {
        Event::Window(window::Event::Unfocused) => Some(Message::WindowUnfocused),
        Event::Window(window::Event::CloseRequested) => Some(Message::CloseRequested),
        Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, physical_key, .. }) => {
            let shift = modifiers.shift();
            let shortcut = match key.as_ref() {
                keyboard::Key::Named(key::Named::Escape) => Shortcut::Escape,
                keyboard::Key::Named(key::Named::F2) => Shortcut::Rename,
                keyboard::Key::Named(key::Named::F3) if shift => Shortcut::FindPrev,
                keyboard::Key::Named(key::Named::F3) => Shortcut::FindNext,
                _ if modifiers.command() && !modifiers.alt() => match key.to_latin(physical_key)? {
                    's' => Shortcut::Save,
                    'f' => Shortcut::Find,
                    'h' => Shortcut::Replace,
                    'b' => Shortcut::ToggleSidebar,
                    'n' if shift => Shortcut::NewFolder,
                    'n' => Shortcut::NewFile,
                    'o' => Shortcut::OpenProject,
                    'g' if shift => Shortcut::FindPrev,
                    'g' => Shortcut::FindNext,
                    '=' | '+' => Shortcut::ZoomIn,
                    '-' => Shortcut::ZoomOut,
                    '0' => Shortcut::ZoomReset,
                    _ => return None,
                },
                _ => return None,
            };
            Some(Message::Shortcut(shortcut))
        }
        _ => None,
    }
}
