use super::vault::{DIR, adopt, atomic_write};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Settings {
    /// "system", "light", "dark" or the name of a theme in `.obsidium/themes`.
    pub theme: String,
    /// Colours from an Obsidian theme: a catalogue name, `vault:<name>` for one installed in the
    /// vault, or empty. Not used with glass.
    pub palette: String,
    /// Translucent surfaces over a coloured backdrop; works with any theme.
    pub glass: bool,
    /// Glass theme: an id from `ui::glass::THEMES`.
    pub backdrop: String,
    /// Let the glass backdrop drift slowly.
    pub drift: bool,
    pub animations: bool,
    pub font_size: f32,
    /// System font family; empty = bundled Inter.
    pub font: String,
    pub line_width: f32,
    pub live_preview: bool,
    pub system_titlebar: bool,
    pub open_reading: bool,
    pub new_note_folder: String,
    pub attachments: String,
    pub daily_folder: String,
    pub daily_format: String,
    pub daily_template: String,
    pub templates: String,
    pub bookmarks: Vec<String>,
    /// Command id -> shortcut ("Ctrl+Shift+F")
    pub hotkeys: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "system".into(),
            palette: String::new(),
            glass: false,
            backdrop: "aurora".into(),
            drift: false,
            animations: true,
            font_size: 16.0,
            font: String::new(),
            line_width: 720.0,
            live_preview: true,
            system_titlebar: false,
            open_reading: false,
            new_note_folder: String::new(),
            attachments: "Attachments".into(),
            daily_folder: "Daily".into(),
            daily_format: "YYYY-MM-DD".into(),
            daily_template: String::new(),
            templates: "Templates".into(),
            bookmarks: vec![],
            hotkeys: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Workspace {
    /// Panes, each with the paths of its tabs.
    pub panes: Vec<Vec<String>>,
    pub active: Vec<usize>,
    pub focus: usize,
    pub expanded: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Global {
    pub recent: Vec<PathBuf>,
}

pub fn load<T: DeserializeOwned + Default>(p: &Path) -> T {
    std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
pub fn save<T: Serialize>(p: &Path, v: &T) -> std::io::Result<()> {
    atomic_write(p, serde_json::to_string_pretty(v)?.as_bytes())
}
pub fn settings_path(root: &Path) -> PathBuf {
    root.join(DIR).join("settings.json")
}
pub fn workspace_path(root: &Path) -> PathBuf {
    root.join(DIR).join("workspace.json")
}
pub fn global_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    let base = base.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    adopt(&base.join("obsidianrust"), &base.join("obsidium"));
    base.join("obsidium/global.json")
}
