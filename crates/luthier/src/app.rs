//! Application state, messages and the top-level update loop.
//!
//! Project/file handling lives in `files.rs`, notes in `notes.rs`; this file
//! holds the shared state, global events, settings, panels and dialogs.

use crate::anim::Anims;
use crate::config::Config;
use crate::icons;
use crate::theme::Theme;
use iced::keyboard::{self, key};
use iced::time::{Duration, Instant};
use iced::widget::operation;
use iced::{Color, Event, Font, Point, Size, Subscription, Task, event, mouse, window};
use luthier_core::{Project, RelPath, Stats, TrashEntry};
use luthier_editor::{Appearance, Content, EditorEvent, SearchQuery};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::PathBuf;
use std::rc::Rc;

/// Autosave fires this long after the last keystroke.
pub const AUTOSAVE_DELAY: Duration = Duration::from_millis(1000);

pub const FIND_INPUT: &str = "find-input";
pub const REPLACE_INPUT: &str = "replace-input";
pub const RENAME_INPUT: &str = "rename-input";
pub const DIALOG_NAME_INPUT: &str = "dialog-name";
pub const DIALOG_SEARCH_INPUT: &str = "dialog-search";

pub struct App {
    pub config: Config,
    pub themes: Vec<Theme>,
    pub system_dark: bool,
    pub fonts: Fonts,
    /// Current time for animations (updated every message and frame).
    pub now: Instant,
    pub anims: Anims,
    pub window: Size,
    /// Last known cursor position, written by the root `Tracker` widget.
    pub cursor: Rc<Cell<Point>>,

    /// Cards for `config.recent_projects`, in the same order.
    pub recent: Vec<ProjectCard>,
    pub project: Option<Project>,
    pub open: Option<OpenFile>,
    pub selected: Option<RelPath>,
    pub collapsed: HashSet<RelPath>,
    pub hovered_row: Option<RelPath>,
    pub rename: Option<Rename>,
    pub drag: Option<Drag>,
    pub find: Option<FindBar>,
    /// Word counts of every file in the project (the open one is live).
    pub word_counts: HashMap<RelPath, usize>,
    pub stats: Stats,
    pub session_words: u32,

    /// The bookmark whose panel is showing (kept while it animates closed).
    pub panel: Option<Panel>,
    pub panel_open: bool,
    pub hovered_bookmark: Option<Panel>,
    pub trash_items: Vec<TrashEntry>,
    pub purge_confirm: Option<String>,
    pub overview: Option<Overview>,

    pub notes: Vec<NoteEntry>,
    pub windows: Vec<NoteWindow>,
    /// Closed note windows still shrinking back into their tabs.
    pub leaving: Vec<NoteWindow>,
    pub hovered_note: Option<NoteKey>,
    /// A note window being dragged over the tab row (release tucks it away).
    pub docking: Option<NoteKey>,

    pub dialog: Option<Dialog>,
    pub menu: Option<ContextMenu>,
    pub toast: Option<Toast>,
}

#[derive(Debug, Clone, Copy)]
pub struct Fonts {
    pub ui: Font,
    pub editor: Font,
    pub mono: Font,
}

/// A project as shown in lists and the project bar.
#[derive(Debug, Clone)]
pub struct ProjectCard {
    pub path: PathBuf,
    pub title: String,
    pub icon: String,
    pub color: Color,
    pub exists: bool,
}

impl ProjectCard {
    pub fn load(path: &std::path::Path) -> Self {
        match Project::read_manifest(path) {
            Ok(m) => Self {
                path: path.to_path_buf(),
                title: luthier_core::project::title_of(path, &m).to_owned(),
                icon: m.project.icon.clone(),
                color: icons::color_or(&m.project.color, &path.to_string_lossy()),
                exists: true,
            },
            Err(_) => Self {
                path: path.to_path_buf(),
                title: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                icon: icons::DEFAULT_PROJECT.into(),
                color: Color::from_rgb8(0x80, 0x80, 0x80),
                exists: false,
            },
        }
    }
}

pub struct OpenFile {
    pub rel: RelPath,
    pub content: Content,
    pub saved_revision: u64,
    /// Word count at the last save, for the daily stats.
    pub saved_words: usize,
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

/// Something being dragged with the mouse.
#[derive(Debug, Clone)]
pub enum Drag {
    /// A sidebar row; `active` once it moved far enough to be a drag.
    Row { path: RelPath, origin: Point, at: Point, active: bool, target: Option<DropTarget> },
    /// Pressed on a note bookmark: a click, or a pull into a window.
    Pull { note: NoteKey, origin: Point },
    /// Moving a note window by its title bar.
    Window { note: NoteKey, grab: iced::Vector },
    /// Resizing a note window from its corner.
    Resize { note: NoteKey, origin: Point, start: Size },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropTarget {
    Before(RelPath),
    After(RelPath),
    /// At the end of a folder.
    Into(RelPath),
    /// At the start of an open folder.
    IntoStart(RelPath),
    /// At the end of the root.
    End,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Panel {
    Settings,
    Stats,
    Notes,
    Docs,
    Trash,
}

impl Panel {
    pub const MENU: [Panel; 4] = [Panel::Settings, Panel::Stats, Panel::Notes, Panel::Docs];
    pub const PROJECT: [Panel; 3] = [Panel::Settings, Panel::Stats, Panel::Trash];

    pub fn label(self) -> &'static str {
        match self {
            Panel::Settings => "Settings",
            Panel::Stats => "Stats",
            Panel::Notes => "Notes",
            Panel::Docs => "Purfle docs",
            Panel::Trash => "Trash",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Panel::Settings => "settings",
            Panel::Stats => "chart-column",
            Panel::Notes => "sticky-note",
            Panel::Docs => "feather",
            Panel::Trash => "trash-2",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Panel::Settings => "bm:settings",
            Panel::Stats => "bm:stats",
            Panel::Notes => "bm:notes",
            Panel::Docs => "bm:docs",
            Panel::Trash => "bm:trash",
        }
    }
}

/// Stats and notes across every known project (main menu panels).
#[derive(Debug, Clone, Default)]
pub struct Overview {
    pub projects: Vec<(ProjectCard, usize)>,
    pub stats: Stats,
    pub notes: Vec<(ProjectCard, Vec<NoteEntry>)>,
}

/// Identifies a note across projects.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NoteKey {
    pub root: PathBuf,
    pub file: String,
}

impl NoteKey {
    pub fn anim_key(&self) -> String {
        format!("note:{}/{}", self.root.display(), self.file)
    }
}

#[derive(Debug, Clone)]
pub struct NoteEntry {
    pub key: NoteKey,
    pub title: String,
    pub icon: String,
    pub color: Color,
    pub hex: String,
    /// Whether it belongs to the open project (vs. shared from another).
    pub local: bool,
}

pub struct NoteWindow {
    pub key: NoteKey,
    pub title: String,
    pub icon: String,
    pub color: Color,
    pub content: Content,
    pub saved_revision: u64,
    pub last_edit: Instant,
    pub save_error: Option<String>,
    pub pos: Point,
    pub size: Size,
}

impl NoteWindow {
    pub fn is_dirty(&self) -> bool {
        self.content.revision() != self.saved_revision
    }
}

/// Icon + colour chooser state, shared by the dialogs.
#[derive(Debug, Clone)]
pub struct Picker {
    pub icon: String,
    pub color: String,
    pub query: String,
}

impl Picker {
    pub fn new(icon: &str, color: &str) -> Self {
        Self { icon: icon.to_owned(), color: color.to_owned(), query: String::new() }
    }
}

#[derive(Debug, Clone)]
pub enum Dialog {
    NewProject(NewProjectForm),
    Decor(DecorForm),
    ImportNotes { from: Option<PathBuf> },
    /// A folder that is not a project yet.
    Adopt(PathBuf),
}

#[derive(Debug, Clone)]
pub struct NewProjectForm {
    pub name: String,
    pub purfle: bool,
    pub picker: Picker,
    /// `None`: the default projects folder.
    pub location: Option<PathBuf>,
    pub copy_notes: Option<PathBuf>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DecorForm {
    pub target: DecorTarget,
    /// `None` when the target's name is not edited here.
    pub name: Option<String>,
    pub picker: Picker,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DecorTarget {
    NewNote,
    Note(NoteKey),
    Folder(RelPath),
    Project,
}

impl DecorTarget {
    pub fn title(&self) -> &'static str {
        match self {
            DecorTarget::NewNote => "New note",
            DecorTarget::Note(_) => "Edit note",
            DecorTarget::Folder(_) => "Folder icon",
            DecorTarget::Project => "Edit project",
        }
    }
}

/// A project offered in a pick list ("copy notes from…").
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectChoice {
    pub path: Option<PathBuf>,
    pub title: String,
}

impl fmt::Display for ProjectChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.title)
    }
}

/// Theme choice in settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeChoice(pub String);

impl fmt::Display for ThemeChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 == "auto" { f.write_str("Match the system") } else { f.write_str(&self.0) }
    }
}

#[derive(Debug, Clone)]
pub struct ContextMenu {
    pub at: Point,
    pub items: Vec<MenuItem>,
}

#[derive(Debug, Clone)]
pub struct MenuItem {
    pub icon: &'static str,
    pub label: String,
    pub message: Message,
    pub danger: bool,
}

impl MenuItem {
    pub fn new(icon: &'static str, label: impl Into<String>, message: Message) -> Self {
        Self { icon, label: label.into(), message, danger: false }
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub text: String,
    pub error: bool,
    /// Trash entry to restore when "Undo" is pressed.
    pub undo: Option<String>,
    pub until: Option<Instant>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Frame(Instant),
    Tick(Instant),
    WindowResized(Size),
    WindowUnfocused,
    CloseRequested,
    SystemTheme(bool),
    Shortcut(Shortcut),

    // Main menu and projects.
    GoHome,
    NewProjectDialog,
    OpenProject,
    OpenProjectPicked(Option<PathBuf>),
    OpenRecent(PathBuf),
    ForgetRecent(PathBuf),
    RecentContext(PathBuf),
    ProjectContext,
    EditProject,

    // Dialogs.
    DialogName(String),
    DialogQuery(String),
    DialogIcon(&'static str),
    DialogColor(&'static str),
    DialogPurfle(bool),
    DialogPickLocation,
    DialogLocationPicked(Option<PathBuf>),
    DialogResetLocation,
    DialogCopyNotes(ProjectChoice),
    DialogImportFrom(PathBuf),
    DialogSubmit,
    DialogCancel,

    // Bookmarks and panels.
    BookmarkHover(Panel, bool),
    TogglePanel(Panel),
    ClosePanel,

    // Settings.
    SetTheme(ThemeChoice),
    SetTextSize(f32),
    SetLineHeight(f32),
    SetColumnWidth(f32),
    SetSmartTypography(bool),
    SetNotesPushPage(bool),
    SetShareNotes(bool),
    PickProjectsDir,
    ProjectsDirPicked(Option<PathBuf>),
    OpenConfigFolder,

    // Trash.
    Restore(String),
    Purge(String),
    ConfirmPurge(Option<String>),
    Undo(String),

    // File tree.
    RowPress(RelPath),
    RowContext(Option<RelPath>),
    RowHover(RelPath, bool),
    RowDropAt(RelPath, f32),
    DropAtEnd,
    NewFile(Option<RelPath>),
    NewFolder(Option<RelPath>),
    StartRename(RelPath),
    RenameInput(String),
    RenameSubmit,
    Trash(RelPath),
    FolderIcon(RelPath),

    // Mouse drags (from the global subscription).
    DragMove(Point),
    DragEnd,

    Editor(EditorEvent),

    // Find & replace.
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

    // Notes.
    NoteHover(NoteKey, bool),
    NotePress(NoteKey),
    NoteContext(NoteKey),
    NewNoteDialog,
    ImportNotesDialog,
    OpenNote(NoteKey),
    CloseNote(NoteKey),
    NoteEditor(NoteKey, EditorEvent),
    WindowGrab(NoteKey),
    WindowResizeGrab(NoteKey),
    EditNote(NoteKey),
    TrashNote(NoteKey),
    PlusHover(bool),
    PlusContext,

    /// Any mouse press (only listened to while renaming).
    PointerDown,
    /// A context-menu item: closes the menu, then runs the action.
    MenuPick(Box<Message>),
    CloseMenu,
    DismissToast,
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
    NewNote,
    OpenProject,
    Settings,
    Rename,
    Delete,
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
            now: Instant::now(),
            anims: Anims::default(),
            window: Size::new(1280.0, 820.0),
            cursor: Rc::new(Cell::new(Point::ORIGIN)),
            recent: Vec::new(),
            project: None,
            open: None,
            selected: None,
            collapsed: HashSet::new(),
            hovered_row: None,
            rename: None,
            drag: None,
            find: None,
            word_counts: HashMap::new(),
            stats: Stats::default(),
            session_words: 0,
            panel: None,
            panel_open: false,
            hovered_bookmark: None,
            trash_items: Vec::new(),
            purge_confirm: None,
            overview: None,
            notes: Vec::new(),
            windows: Vec::new(),
            hovered_note: None,
            docking: None,
            leaving: Vec::new(),
            dialog: None,
            menu: None,
            toast: None,
        };
        app.refresh_recent();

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
            tasks.push(app.dev_setup());
            tasks.push(
                Task::perform(async { std::thread::sleep(Duration::from_millis(1800)) }, |_| ())
                    .then(|_| window::latest())
                    .and_then(window::screenshot)
                    .map(Message::DevScreenshot),
            );
        }
        (app, Task::batch(tasks))
    }

    /// `LUTHIER_DEV=…` puts the UI into a given state for screenshots.
    fn dev_setup(&mut self) -> Task<Message> {
        let Ok(spec) = std::env::var("LUTHIER_DEV") else { return Task::none() };
        let mut tasks = Vec::new();
        for step in spec.split(',') {
            let (cmd, arg) = step.split_once('=').unwrap_or((step, ""));
            let message = match cmd {
                "home" => Message::GoHome,
                "panel" => match arg {
                    "settings" => Message::TogglePanel(Panel::Settings),
                    "stats" => Message::TogglePanel(Panel::Stats),
                    "notes" => Message::TogglePanel(Panel::Notes),
                    "docs" => Message::TogglePanel(Panel::Docs),
                    _ => Message::TogglePanel(Panel::Trash),
                },
                "hover" => Message::BookmarkHover(Panel::Stats, true),
                "newproject" => Message::NewProjectDialog,
                "newnote" => Message::NewNoteDialog,
                "find" => Message::OpenFind { replace: false },
                "note" => match self.notes.get(arg.parse::<usize>().unwrap_or(0)) {
                    Some(n) => Message::OpenNote(n.key.clone()),
                    None => continue,
                },
                "close" => match self.windows.last() {
                    Some(w) => Message::CloseNote(w.key.clone()),
                    None => continue,
                },
                "dock" => {
                    // Drag the frontmost note window onto the tab row.
                    if let Some(w) = self.windows.last() {
                        let key = w.key.clone();
                        self.cursor.set(w.pos + iced::Vector::new(60.0, 12.0));
                        tasks.push(self.update(Message::WindowGrab(key)));
                        let target = Point::new(self.window.width - 120.0, 60.0);
                        tasks.push(self.update(Message::DragMove(target)));
                        // Freeze it there: the real mouse must not move it.
                        self.drag = None;
                    }
                    continue;
                }
                "notehover" => match self.notes.get(arg.parse::<usize>().unwrap_or(0)) {
                    Some(n) => Message::NoteHover(n.key.clone(), true),
                    None => continue,
                },
                "menu" => match self.project.as_ref().and_then(|p| p.tree().first()) {
                    Some(n) => {
                        self.cursor.set(Point::new(140.0, 120.0));
                        Message::RowContext(Some(n.path.clone()))
                    }
                    None => continue,
                },
                _ => continue,
            };
            tasks.push(self.update(message));
        }
        // Let animations settle before the screenshot.
        self.now += Duration::from_secs(2);
        Task::batch(tasks)
    }

    pub fn title(&self) -> String {
        match (&self.project, &self.open) {
            (Some(p), Some(f)) => {
                let name = luthier_core::split(&f.rel).1;
                let name = name.rsplit_once('.').map_or(name, |(s, _)| s);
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
        let reserve_right = crate::anim::ease(self.anims.get("shift", self.now)) * self.page_shift_amount();
        Appearance {
            font: self.fonts.editor,
            mono: self.fonts.mono,
            size: e.size.clamp(10.0, 48.0),
            line_height: e.line_height.clamp(1.0, 3.0),
            column_width: e.column_width.clamp(300.0, 1600.0),
            page_padding: 56.0,
            padding_top: 64.0,
            reserve_right,
            colors: self.theme().editor_colors(),
        }
    }

    /// Appearance of the editor inside a note window.
    pub fn note_appearance(&self) -> Appearance {
        let mut a = self.appearance();
        let colors = &mut a.colors;
        colors.margin = colors.page;
        Appearance {
            size: (a.size - 3.0).max(12.0),
            line_height: a.line_height.min(1.55),
            column_width: 2000.0,
            page_padding: 18.0,
            padding_top: 14.0,
            reserve_right: 0.0,
            ..a
        }
    }

    pub fn info(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            error: false,
            undo: None,
            until: Some(Instant::now() + Duration::from_secs(5)),
        });
        self.anims.go_from("toast", false, true, self.now);
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast { text: text.into(), error: true, undo: None, until: None });
        self.anims.go_from("toast", false, true, self.now);
    }

    pub fn save_config(&mut self) {
        if let Err(e) = self.config.save() {
            self.error(format!("Could not save settings: {e}"));
        }
    }

    pub fn refresh_recent(&mut self) {
        self.recent = self.config.recent_projects.iter().map(|p| ProjectCard::load(p)).collect();
    }

    /// Takes keyboard focus away from every editor (dialogs, renames…).
    pub fn blur_editors(&self) {
        if let Some(f) = &self.open {
            f.content.set_focused(false);
        }
        for w in &self.windows {
            w.content.set_focused(false);
        }
    }

    /// Gives focus back to the main page (after a dialog closes).
    pub fn focus_page(&self) {
        if self.windows.iter().any(|w| w.content.is_focused()) {
            return;
        }
        if self.dialog.is_none()
            && self.rename.is_none()
            && self.find.is_none()
            && let Some(f) = &self.open
        {
            for w in &self.windows {
                w.content.set_focused(false);
            }
            f.content.set_focused(true);
        }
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
        self.now = self.now.max(Instant::now());
        match message {
            Message::Frame(now) => {
                self.now = self.now.max(now);
                if !self.panel_open && self.anims.get("panel", self.now) <= 0.001 {
                    self.panel = None;
                }
                self.drop_left_windows();
            }
            Message::Tick(now) => self.tick(now),
            Message::WindowResized(size) => {
                if std::env::var_os("LUTHIER_DEBUG_SIZE").is_some() {
                    eprintln!("window size: {size:?}");
                }
                self.window = size;
                self.clamp_windows();
            }

            Message::GoHome => {
                self.close_project();
                self.close_panel_now();
            }
            Message::NewProjectDialog => {
                self.close_panel_now();
                let color = icons::random_color();
                self.open_dialog(Dialog::NewProject(NewProjectForm {
                    name: String::new(),
                    purfle: false,
                    picker: Picker::new(icons::DEFAULT_PROJECT, color),
                    location: None,
                    copy_notes: None,
                    error: None,
                }));
                return operation::focus(DIALOG_NAME_INPUT);
            }
            Message::OpenProject => {
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("Open a project folder")
                            .pick_folder()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    Message::OpenProjectPicked,
                );
            }
            Message::OpenProjectPicked(Some(path)) | Message::OpenRecent(path) => {
                self.close_panel_now();
                if Project::is_project(&path) {
                    self.open_project(path);
                } else if path.is_dir() {
                    self.open_dialog(Dialog::Adopt(path));
                } else {
                    self.config.recent_projects.retain(|p| p != &path);
                    self.save_config();
                    self.refresh_recent();
                    self.error(format!("{} no longer exists", path.display()));
                }
            }
            Message::OpenProjectPicked(None) => {}
            Message::ForgetRecent(path) => {
                self.menu = None;
                self.config.recent_projects.retain(|p| p != &path);
                self.save_config();
                self.refresh_recent();
            }
            Message::RecentContext(path) => {
                let mut items = vec![MenuItem::new("folder-open", "Open", Message::OpenRecent(path.clone()))];
                items.push(MenuItem::new("x", "Remove from this list", Message::ForgetRecent(path)));
                self.show_menu(items);
            }
            Message::ProjectContext => {
                self.show_menu(vec![
                    MenuItem::new("palette", "Name, icon and colour…", Message::EditProject),
                    MenuItem::new("house", "Back to the main menu", Message::GoHome),
                ]);
            }
            Message::EditProject => {
                self.menu = None;
                if let Some(p) = &self.project {
                    let info = &p.manifest.project;
                    let color = if info.color.is_empty() { icons::random_color().to_owned() } else { info.color.clone() };
                    let form = DecorForm {
                        target: DecorTarget::Project,
                        name: Some(p.title().to_owned()),
                        picker: Picker::new(&info.icon, &color),
                        error: None,
                    };
                    self.open_dialog(Dialog::Decor(form));
                    return operation::focus(DIALOG_NAME_INPUT);
                }
            }

            Message::DialogName(v) => match &mut self.dialog {
                Some(Dialog::NewProject(f)) => {
                    f.name = v;
                    f.error = None;
                }
                Some(Dialog::Decor(f)) => {
                    f.name = Some(v);
                    f.error = None;
                }
                _ => {}
            },
            Message::DialogQuery(q) => {
                if let Some(p) = self.picker_mut() {
                    p.query = q;
                }
            }
            Message::DialogIcon(icon) => {
                if let Some(p) = self.picker_mut() {
                    p.icon = icon.to_owned();
                }
            }
            Message::DialogColor(color) => {
                if let Some(p) = self.picker_mut() {
                    p.color = color.to_owned();
                }
            }
            Message::DialogPurfle(purfle) => {
                // The view keeps the Purfle option disabled until it exists.
                if let Some(Dialog::NewProject(f)) = &mut self.dialog {
                    f.purfle = purfle;
                }
            }
            Message::DialogPickLocation => {
                let start = self.config.projects_dir();
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title("Where should the project go?")
                            .set_directory(start)
                            .pick_folder()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    Message::DialogLocationPicked,
                );
            }
            Message::DialogLocationPicked(Some(dir)) => {
                if let Some(Dialog::NewProject(f)) = &mut self.dialog {
                    f.location = Some(dir);
                }
            }
            Message::DialogLocationPicked(None) => {}
            Message::DialogResetLocation => {
                if let Some(Dialog::NewProject(f)) = &mut self.dialog {
                    f.location = None;
                }
            }
            Message::DialogCopyNotes(choice) => {
                if let Some(Dialog::NewProject(f)) = &mut self.dialog {
                    f.copy_notes = choice.path;
                }
            }
            Message::DialogImportFrom(path) => {
                if let Some(Dialog::ImportNotes { from }) = &mut self.dialog {
                    *from = Some(path);
                }
            }
            Message::DialogSubmit => return self.submit_dialog(),
            Message::DialogCancel => {
                self.dialog = None;
                self.focus_page();
            }

            Message::BookmarkHover(panel, on) => {
                if on {
                    self.hovered_bookmark = Some(panel);
                } else if self.hovered_bookmark == Some(panel) {
                    self.hovered_bookmark = None;
                }
                self.anims.go_from(panel.key(), false, on, self.now);
            }
            Message::TogglePanel(panel) => {
                self.menu = None;
                if self.panel == Some(panel) && self.panel_open {
                    self.close_panel();
                } else {
                    self.open_panel(panel);
                }
            }
            Message::ClosePanel => self.close_panel(),

            Message::SetTheme(choice) => {
                self.config.theme = choice.0;
                self.save_config();
            }
            Message::SetTextSize(v) => {
                self.config.editor.size = v.round();
                self.save_config();
            }
            Message::SetLineHeight(v) => {
                self.config.editor.line_height = (v * 20.0).round() / 20.0;
                self.save_config();
            }
            Message::SetColumnWidth(v) => {
                self.config.editor.column_width = (v / 10.0).round() * 10.0;
                self.save_config();
            }
            Message::SetSmartTypography(on) => {
                self.config.editor.smart_typography = on;
                self.save_config();
            }
            Message::SetNotesPushPage(on) => {
                self.config.notes_push_page = on;
                self.save_config();
                self.update_page_shift();
            }
            Message::SetShareNotes(on) => {
                self.config.share_notes = on;
                self.save_config();
                self.refresh_notes();
            }
            Message::PickProjectsDir => {
                let start = self.config.projects_dir();
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title("Folder for new projects")
                            .set_directory(start)
                            .pick_folder()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    Message::ProjectsDirPicked,
                );
            }
            Message::ProjectsDirPicked(Some(dir)) => {
                self.config.projects_dir = Some(dir);
                self.save_config();
            }
            Message::ProjectsDirPicked(None) => {}
            Message::OpenConfigFolder => {
                let dir = crate::config::config_dir();
                let _ = std::fs::create_dir_all(&dir);
                if let Err(e) = std::process::Command::new("xdg-open").arg(&dir).spawn() {
                    self.error(format!("Could not open {}: {e}", dir.display()));
                }
            }

            Message::Restore(id) | Message::Undo(id) => {
                self.toast = None;
                self.restore(&id);
            }
            Message::ConfirmPurge(id) => self.purge_confirm = id,
            Message::Purge(id) => {
                self.purge_confirm = None;
                if let Some(p) = &mut self.project {
                    let result = p.purge(&id);
                    self.trash_items = p.trash_list();
                    if let Err(e) = result {
                        self.error(e.to_string());
                    }
                }
            }

            Message::RowPress(path) => {
                self.menu = None;
                let at = self.cursor.get();
                self.drag = Some(Drag::Row { path, origin: at, at, active: false, target: None });
            }
            Message::RowContext(path) => self.row_context(path),
            Message::RowHover(path, on) => {
                if on {
                    self.hovered_row = Some(path);
                } else if self.hovered_row.as_ref() == Some(&path) {
                    self.hovered_row = None;
                }
            }
            Message::RowDropAt(path, y) => self.drop_hover(path, y),
            Message::DropAtEnd => {
                if let Some(Drag::Row { active: true, target, .. }) = &mut self.drag {
                    *target = Some(DropTarget::End);
                }
            }
            Message::NewFile(parent) => return self.new_entry(parent, false),
            Message::NewFolder(parent) => return self.new_entry(parent, true),
            Message::StartRename(path) => {
                self.menu = None;
                return self.start_rename(path);
            }
            Message::RenameInput(value) => {
                if let Some(r) = &mut self.rename {
                    r.value = value;
                }
            }
            Message::RenameSubmit => self.submit_rename(),
            Message::Trash(path) => {
                self.menu = None;
                self.trash_path(&path);
            }
            Message::FolderIcon(path) => {
                self.menu = None;
                let decor = self.project.as_ref().and_then(|p| p.manifest.folders.get(&path).cloned());
                let (icon, color) = match decor {
                    Some(d) => (d.icon, d.color),
                    None => (icons::DEFAULT_FOLDER.to_owned(), icons::random_color().to_owned()),
                };
                self.open_dialog(Dialog::Decor(DecorForm {
                    target: DecorTarget::Folder(path),
                    name: None,
                    picker: Picker::new(&icon, &color),
                    error: None,
                }));
                return operation::focus(DIALOG_SEARCH_INPUT);
            }

            Message::DragMove(at) => self.drag_move(at),
            Message::DragEnd => return self.drag_end(),

            Message::Editor(EditorEvent::Edited) => {
                if let Some(file) = &mut self.open {
                    file.last_edit = Instant::now();
                    self.word_counts.insert(file.rel.clone(), file.content.word_count());
                }
            }
            Message::Editor(EditorEvent::Focused) => {
                self.submit_rename();
                self.menu = None;
                for w in &self.windows {
                    w.content.set_focused(false);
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
                self.blur_editors();
                self.apply_search(false);
                self.anims.go_from("find", false, true, self.now);
                let target = if replace && self.find.as_ref().is_some_and(|f| !f.query.is_empty()) {
                    REPLACE_INPUT
                } else {
                    FIND_INPUT
                };
                return Task::batch([operation::focus(target), operation::select_all(target)]);
            }
            Message::CloseFind => {
                self.find = None;
                self.anims.snap("find", false);
                if let Some(f) = &self.open {
                    let _ = f.content.set_search(None);
                    f.content.reveal_caret();
                }
                self.focus_page();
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
                    file.content.replace_current(&find.replacement);
                }
                return self.update(Message::Editor(EditorEvent::Edited));
            }
            Message::ReplaceAll => {
                if let (Some(find), Some(file)) = (&self.find, &mut self.open) {
                    let n = file.content.replace_all(&find.replacement);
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

            Message::NoteHover(key, on) => {
                if on {
                    self.hovered_note = Some(key.clone());
                } else if self.hovered_note.as_ref() == Some(&key) {
                    self.hovered_note = None;
                }
                self.anims.go_from(key.anim_key(), false, on, self.now);
            }
            Message::PlusHover(on) => self.anims.go_from("note:+", false, on, self.now),
            Message::PlusContext => self.plus_context(),
            Message::NotePress(key) => {
                self.menu = None;
                self.drag = Some(Drag::Pull { note: key, origin: self.cursor.get() });
            }
            Message::NoteContext(key) => self.note_context(key),
            Message::NewNoteDialog => {
                self.menu = None;
                self.close_panel_now();
                if self.project.is_none() {
                    return Task::none();
                }
                self.open_dialog(Dialog::Decor(DecorForm {
                    target: DecorTarget::NewNote,
                    name: Some(String::new()),
                    picker: Picker::new(icons::DEFAULT_NOTE, icons::random_color()),
                    error: None,
                }));
                return operation::focus(DIALOG_NAME_INPUT);
            }
            Message::ImportNotesDialog => {
                self.menu = None;
                self.open_dialog(Dialog::ImportNotes { from: None });
            }
            Message::OpenNote(key) => {
                self.menu = None;
                self.close_panel();
                self.open_note(&key, None);
            }
            Message::CloseNote(key) => self.close_note(&key),
            Message::NoteEditor(key, event) => self.note_editor_event(&key, event),
            Message::WindowGrab(key) => {
                self.raise_window(&key);
                if let Some(w) = self.windows.iter().find(|w| w.key == key) {
                    let grab = self.cursor.get() - w.pos;
                    self.drag = Some(Drag::Window { note: key, grab });
                }
            }
            Message::WindowResizeGrab(key) => {
                self.raise_window(&key);
                if let Some(w) = self.windows.iter().find(|w| w.key == key) {
                    self.drag = Some(Drag::Resize { note: key, origin: self.cursor.get(), start: w.size });
                }
            }
            Message::EditNote(key) => {
                self.menu = None;
                if let Some(n) = self.find_note(&key) {
                    let form = DecorForm {
                        target: DecorTarget::Note(key),
                        name: Some(n.title.clone()),
                        picker: Picker::new(&n.icon, &n.hex),
                        error: None,
                    };
                    self.open_dialog(Dialog::Decor(form));
                    return operation::focus(DIALOG_NAME_INPUT);
                }
            }
            Message::TrashNote(key) => {
                self.menu = None;
                self.trash_note(&key);
            }

            Message::PointerDown => {
                // Clicking anywhere but the row being renamed keeps the name.
                if let Some(r) = &self.rename
                    && self.hovered_row.as_ref() != Some(&r.path)
                {
                    self.submit_rename();
                }
            }
            Message::MenuPick(action) => {
                self.menu = None;
                return self.update(*action);
            }
            Message::CloseMenu => self.menu = None,
            Message::DismissToast => self.toast = None,

            Message::Shortcut(shortcut) => return self.shortcut(shortcut),
            Message::WindowUnfocused => self.save_all(),
            Message::CloseRequested => {
                self.save_all();
                let failed = self
                    .open
                    .as_ref()
                    .and_then(|f| f.save_error.clone())
                    .or_else(|| self.windows.iter().find_map(|w| w.save_error.clone()));
                if let Some(e) = failed {
                    // Do not lose work: stay open and say why.
                    self.error(format!("Not closing: something could not be saved ({e})"));
                    return Task::none();
                }
                return iced::exit();
            }
            Message::SystemTheme(dark) => self.system_dark = dark,
            Message::DevScreenshot(shot) => {
                if let Some(path) = std::env::var_os("LUTHIER_SCREENSHOT") {
                    let result = std::fs::File::create(&path).map_err(|e| e.to_string()).and_then(|file| {
                        let mut png =
                            png::Encoder::new(std::io::BufWriter::new(file), shot.size.width, shot.size.height);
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

    fn tick(&mut self, now: Instant) {
        if let Some(file) = &self.open
            && file.is_dirty()
            && now.saturating_duration_since(file.last_edit) >= AUTOSAVE_DELAY
        {
            self.save_current();
        }
        let due: Vec<NoteKey> = self
            .windows
            .iter()
            .filter(|w| w.is_dirty() && now.saturating_duration_since(w.last_edit) >= AUTOSAVE_DELAY)
            .map(|w| w.key.clone())
            .collect();
        for key in due {
            self.save_note(&key);
        }
        if self.toast.as_ref().and_then(|t| t.until).is_some_and(|until| now >= until) {
            self.toast = None;
        }
    }

    /// Saves everything with unsaved changes.
    pub fn save_all(&mut self) {
        self.save_current();
        let keys: Vec<NoteKey> = self.windows.iter().map(|w| w.key.clone()).collect();
        for key in keys {
            self.save_note(&key);
        }
    }

    pub fn open_dialog(&mut self, dialog: Dialog) {
        self.menu = None;
        self.blur_editors();
        self.dialog = Some(dialog);
        self.anims.snap("dialog", false);
        self.anims.go("dialog", true, self.now);
    }

    fn picker_mut(&mut self) -> Option<&mut Picker> {
        match &mut self.dialog {
            Some(Dialog::NewProject(f)) => Some(&mut f.picker),
            Some(Dialog::Decor(f)) => Some(&mut f.picker),
            _ => None,
        }
    }

    pub fn show_menu(&mut self, items: Vec<MenuItem>) {
        let at = self.cursor.get();
        self.menu = Some(ContextMenu { at, items });
        self.anims.snap("menu", false);
        self.anims.go("menu", true, self.now);
    }

    // ---- panels ---------------------------------------------------------

    fn open_panel(&mut self, panel: Panel) {
        match panel {
            Panel::Trash => {
                self.trash_items = self.project.as_ref().map(Project::trash_list).unwrap_or_default();
                self.purge_confirm = None;
            }
            Panel::Stats | Panel::Notes if self.project.is_none() => self.overview = Some(self.build_overview()),
            _ => {}
        }
        if self.panel.is_some_and(|p| p != panel) {
            // Switching straight from one panel to another.
            self.anims.snap("panel", true);
        } else {
            self.anims.go("panel", true, self.now);
        }
        self.panel = Some(panel);
        self.panel_open = true;
        self.hovered_bookmark = None;
        for p in Panel::MENU.iter().chain(&Panel::PROJECT) {
            if *p != panel {
                self.anims.snap(p.key(), false);
            }
        }
    }

    pub fn close_panel(&mut self) {
        if self.panel_open {
            self.panel_open = false;
            self.anims.go("panel", false, self.now);
            if let Some(p) = self.panel {
                self.anims.go(p.key(), false, self.now);
            }
        }
    }

    fn close_panel_now(&mut self) {
        self.panel_open = false;
        self.panel = None;
        self.anims.snap("panel", false);
        for p in Panel::MENU.iter().chain(&Panel::PROJECT) {
            self.anims.snap(p.key(), false);
        }
    }

    /// Words, stats and notes of every recent project.
    fn build_overview(&self) -> Overview {
        let mut overview = Overview::default();
        for card in self.recent.iter().filter(|c| c.exists) {
            let Ok(project) = Project::open(&card.path) else { continue };
            let words = project
                .files()
                .iter()
                .map(|n| project.read(&n.path).map(|t| luthier_core::words::count(&t)).unwrap_or(0))
                .sum();
            overview.projects.push((card.clone(), words));
            overview.stats.merge(&Stats::load(&card.path));
            let notes = crate::notes::entries_of(&project, false);
            if !notes.is_empty() {
                overview.notes.push((card.clone(), notes));
            }
        }
        overview
    }

    // ---- dialogs ----------------------------------------------------------

    fn submit_dialog(&mut self) -> Task<Message> {
        let Some(dialog) = self.dialog.clone() else { return Task::none() };
        let result: Result<(), String> = match dialog {
            Dialog::NewProject(form) => self.create_project(&form),
            Dialog::Decor(form) => self.apply_decor(&form),
            Dialog::ImportNotes { from: Some(from) } => {
                let result = self.project.as_mut().map(|p| p.import_notes(&from));
                match result {
                    Some(Ok(n)) => {
                        self.refresh_notes();
                        self.info(match n {
                            0 => "That project has no notes".to_owned(),
                            1 => "Imported 1 note".to_owned(),
                            n => format!("Imported {n} notes"),
                        });
                        Ok(())
                    }
                    Some(Err(e)) => Err(e.to_string()),
                    None => Ok(()),
                }
            }
            Dialog::ImportNotes { from: None } => Err("Pick a project first".into()),
            Dialog::Adopt(path) => {
                let title = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let new = luthier_core::NewProject {
                    title,
                    icon: icons::DEFAULT_PROJECT.into(),
                    color: icons::random_color().into(),
                    first_file: luthier_core::FileKind::Markdown,
                };
                self.save_all();
                match Project::create(&path, &new) {
                    Ok(project) => {
                        self.dialog = None;
                        self.set_project(project);
                        Ok(())
                    }
                    Err(e) => Err(e.to_string()),
                }
            }
        };
        match result {
            Ok(()) => {
                self.dialog = None;
                self.focus_page();
            }
            Err(e) => match &mut self.dialog {
                Some(Dialog::NewProject(f)) => f.error = Some(e),
                Some(Dialog::Decor(f)) => f.error = Some(e),
                _ => self.error(e),
            },
        }
        Task::none()
    }

    fn create_project(&mut self, form: &NewProjectForm) -> Result<(), String> {
        let name = form.name.trim();
        if name.is_empty() {
            return Err("Give the project a name".into());
        }
        luthier_core::fsutil::validate_name(name)?;
        let parent = form.location.clone().unwrap_or_else(|| self.config.projects_dir());
        let root = parent.join(name);
        let non_empty = std::fs::read_dir(&root).is_ok_and(|mut d| d.next().is_some());
        if non_empty {
            return Err(format!("There is already a folder called “{name}” in {}", parent.display()));
        }
        let new = luthier_core::NewProject {
            title: name.to_owned(),
            icon: form.picker.icon.clone(),
            color: form.picker.color.clone(),
            first_file: if form.purfle { luthier_core::FileKind::Purfle } else { luthier_core::FileKind::Markdown },
        };
        self.save_all();
        let mut project = Project::create(&root, &new).map_err(|e| e.to_string())?;
        if let Some(from) = &form.copy_notes
            && let Err(e) = project.import_notes(from)
        {
            self.error(format!("The project was made, but its notes could not be copied: {e}"));
        }
        self.dialog = None;
        self.set_project(project);
        Ok(())
    }

    fn apply_decor(&mut self, form: &DecorForm) -> Result<(), String> {
        let icon = form.picker.icon.clone();
        let color = form.picker.color.clone();
        match &form.target {
            DecorTarget::NewNote => {
                let name = form.name.as_deref().unwrap_or("").trim();
                if name.is_empty() {
                    return Err("Give the note a name".into());
                }
                let project = self.project.as_mut().ok_or("No project is open")?;
                let file = project
                    .create_note(name, luthier_core::Decor::new(icon, color))
                    .map_err(|e| e.to_string())?;
                let key = NoteKey { root: project.root().to_path_buf(), file };
                self.dialog = None;
                self.refresh_notes();
                self.open_note(&key, None);
                if let Some(w) = self.windows.iter().find(|w| w.key == key) {
                    self.blur_editors();
                    w.content.set_focused(true);
                }
                Ok(())
            }
            DecorTarget::Note(key) => {
                let name = form.name.as_deref().unwrap_or("").trim().to_owned();
                if name.is_empty() {
                    return Err("Give the note a name".into());
                }
                self.edit_note(key, &name, luthier_core::Decor::new(icon, color))
            }
            DecorTarget::Folder(path) => {
                let project = self.project.as_mut().ok_or("No project is open")?;
                project
                    .set_folder_decor(path, Some(luthier_core::Decor::new(icon, color)))
                    .map_err(|e| e.to_string())
            }
            DecorTarget::Project => {
                let name = form.name.as_deref().unwrap_or("").trim().to_owned();
                if name.is_empty() {
                    return Err("Give the project a name".into());
                }
                let project = self.project.as_mut().ok_or("No project is open")?;
                project.manifest.project.title = name;
                project.manifest.project.icon = icon;
                project.manifest.project.color = color;
                project.save_manifest().map_err(|e| e.to_string())?;
                self.refresh_recent();
                self.refresh_notes();
                Ok(())
            }
        }
    }

    // ---- keyboard -------------------------------------------------------

    fn shortcut(&mut self, shortcut: Shortcut) -> Task<Message> {
        match shortcut {
            Shortcut::Save => {
                self.save_all();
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
            Shortcut::NewFile if self.project.is_some() => return self.update(Message::NewFile(None)),
            Shortcut::NewFolder if self.project.is_some() => return self.update(Message::NewFolder(None)),
            Shortcut::NewNote if self.project.is_some() => return self.update(Message::NewNoteDialog),
            Shortcut::NewFile | Shortcut::NewFolder | Shortcut::NewNote => {}
            Shortcut::OpenProject => return self.update(Message::OpenProject),
            Shortcut::Settings => return self.update(Message::TogglePanel(Panel::Settings)),
            Shortcut::Rename => {
                if let Some(path) = self.selected.clone() {
                    return self.start_rename(path);
                }
            }
            Shortcut::Delete => {
                if self.rename.is_none()
                    && self.dialog.is_none()
                    && let Some(path) = self.selected.clone()
                {
                    self.trash_path(&path);
                }
            }
            Shortcut::Escape => {
                if self.menu.take().is_some() {
                } else if self.dialog.is_some() {
                    self.dialog = None;
                    self.focus_page();
                } else if self.drag.take().is_some() {
                    self.docking = None;
                    self.anims.go("dock", false, self.now);
                    self.anims.go("dragwin", false, self.now);
                } else if self.panel_open {
                    self.close_panel();
                } else if self.rename.take().is_some() {
                    self.focus_page();
                } else if self.find.is_some() {
                    return self.update(Message::CloseFind);
                } else {
                    self.toast = None;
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
        let dirty = self.open.as_ref().is_some_and(OpenFile::is_dirty) || self.windows.iter().any(NoteWindow::is_dirty);
        if dirty || self.toast.as_ref().is_some_and(|t| t.until.is_some()) {
            subs.push(iced::time::every(Duration::from_millis(250)).map(Message::Tick));
        }
        if self.anims.animating(self.now) || (!self.panel_open && self.panel.is_some()) {
            subs.push(window::frames().map(Message::Frame));
        }
        if self.drag.is_some() {
            subs.push(event::listen_with(map_drag));
        }
        if self.rename.is_some() {
            subs.push(event::listen_with(|event, _, _| match event {
                Event::Mouse(mouse::Event::ButtonPressed(_)) => Some(Message::PointerDown),
                _ => None,
            }));
        }
        Subscription::batch(subs)
    }
}

fn is_dark(mode: iced::theme::Mode) -> bool {
    !matches!(mode, iced::theme::Mode::Light)
}

fn map_drag(event: Event, _status: event::Status, _window: window::Id) -> Option<Message> {
    match event {
        Event::Mouse(mouse::Event::CursorMoved { position }) => Some(Message::DragMove(position)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => Some(Message::DragEnd),
        Event::Window(window::Event::Unfocused) => Some(Message::DragEnd),
        _ => None,
    }
}

fn map_event(event: Event, status: event::Status, _window: window::Id) -> Option<Message> {
    match event {
        Event::Window(window::Event::Unfocused) => Some(Message::WindowUnfocused),
        Event::Window(window::Event::CloseRequested) => Some(Message::CloseRequested),
        Event::Window(window::Event::Resized(size)) => Some(Message::WindowResized(size)),
        Event::Window(window::Event::Opened { size, .. }) => Some(Message::WindowResized(size)),
        Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, physical_key, .. }) => {
            let shift = modifiers.shift();
            let free = status == event::Status::Ignored;
            let shortcut = match key.as_ref() {
                keyboard::Key::Named(key::Named::Escape) => Shortcut::Escape,
                keyboard::Key::Named(key::Named::F2) if free => Shortcut::Rename,
                keyboard::Key::Named(key::Named::Delete) if free && !modifiers.command() => Shortcut::Delete,
                keyboard::Key::Named(key::Named::F3) if shift => Shortcut::FindPrev,
                keyboard::Key::Named(key::Named::F3) => Shortcut::FindNext,
                _ if modifiers.command() && !modifiers.alt() => match key.to_latin(physical_key)? {
                    's' => Shortcut::Save,
                    'f' => Shortcut::Find,
                    'h' => Shortcut::Replace,
                    'b' => Shortcut::ToggleSidebar,
                    'n' if shift => Shortcut::NewFolder,
                    'n' => Shortcut::NewFile,
                    'm' if shift => Shortcut::NewNote,
                    'o' => Shortcut::OpenProject,
                    ',' => Shortcut::Settings,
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
