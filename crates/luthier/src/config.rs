//! `~/.config/luthier/config.toml`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Theme name, or `"auto"` to follow the system light/dark preference.
    pub theme: String,
    /// Themes used by `"auto"`.
    pub dark_theme: String,
    pub light_theme: String,
    pub editor: EditorConfig,
    /// Font for the sidebar and other interface text.
    pub ui_font: String,
    pub show_sidebar: bool,
    /// Where new projects go when no other location is picked.
    /// Empty means the default (`~/Documents/Luthier`).
    pub projects_dir: Option<PathBuf>,
    /// Slide the page left when a note window is open.
    pub notes_push_page: bool,
    /// Show the notes of every project, not just the open one.
    pub share_notes: bool,
    pub recent_projects: Vec<PathBuf>,
    /// Last open file per project root.
    pub last_files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorConfig {
    pub font: String,
    pub mono_font: String,
    pub size: f32,
    pub line_height: f32,
    pub column_width: f32,
    pub smart_typography: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: "auto".into(),
            dark_theme: "Lavender Night".into(),
            light_theme: "Lavender Day".into(),
            editor: EditorConfig::default(),
            ui_font: "Atkinson Hyperlegible".into(),
            show_sidebar: true,
            projects_dir: None,
            notes_push_page: true,
            share_notes: false,
            recent_projects: Vec::new(),
            last_files: BTreeMap::new(),
        }
    }
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            font: "Literata".into(),
            mono_font: "monospace".into(),
            size: 19.0,
            line_height: 1.65,
            column_width: 680.0,
            smart_typography: true,
        }
    }
}

pub fn default_projects_dir() -> PathBuf {
    let dirs = directories::UserDirs::new();
    dirs.as_ref()
        .and_then(|d| d.document_dir().map(|p| p.join("Luthier")))
        .or_else(|| dirs.as_ref().map(|d| d.home_dir().join("Luthier")))
        .unwrap_or_else(|| PathBuf::from("Luthier"))
}

pub fn config_dir() -> PathBuf {
    directories::ProjectDirs::from("", "", "luthier")
        .map(|d| d.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(".luthier-config"))
}

impl Config {
    pub fn path() -> PathBuf {
        config_dir().join("config.toml")
    }

    pub fn themes_dir() -> PathBuf {
        config_dir().join("themes")
    }

    /// Loads the config; a missing file gives defaults, a broken one gives
    /// defaults plus an error message (the file is left untouched).
    pub fn load() -> (Self, Option<String>) {
        match std::fs::read_to_string(Self::path()) {
            Ok(text) => match toml::from_str(&text) {
                Ok(config) => (config, None),
                Err(e) => (Self::default(), Some(format!("config.toml: {}", e.message()))),
            },
            Err(_) => (Self::default(), None),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        luthier_core::fsutil::write_atomic(&path, text.as_bytes()).map_err(|e| e.to_string())
    }

    pub fn projects_dir(&self) -> PathBuf {
        self.projects_dir.clone().unwrap_or_else(default_projects_dir)
    }

    pub fn remember_project(&mut self, root: &Path) {
        self.recent_projects.retain(|p| p != root);
        self.recent_projects.insert(0, root.to_path_buf());
        self.recent_projects.truncate(24);
    }

    /// Writes the built-in themes into the themes folder as starting points
    /// for customisation (only if the folder does not exist yet).
    pub fn seed_themes() {
        let dir = Self::themes_dir();
        if dir.exists() {
            return;
        }
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        for theme in crate::theme::Theme::builtins() {
            let file = theme.name.to_lowercase().replace(' ', "-") + ".toml";
            if let Ok(text) = toml::to_string_pretty(&theme) {
                let header = "# Copy this file, change `name` and the colours, and pick it in config.toml.\n";
                let _ = luthier_core::fsutil::write_atomic(&dir.join(file), (header.to_owned() + &text).as_bytes());
            }
        }
    }
}
