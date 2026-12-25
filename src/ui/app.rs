use super::canvas::CanvasView;
use super::editor::{self};
use super::graph::Graph;
use super::reader::{self, Cache, Dest};
use super::theme::{self, Theme};
use crate::core::palette::{self, Entry};
use crate::core::config::{self, Global, Settings, Workspace};
use crate::core::parse;
use crate::core::search::Hit;
use crate::core::vault::{Kind, Mention, Vault, kind};
use crate::core::{self, file_name, join, parent, stem, template};
use chrono::Local;
use eframe::egui::{
    self, Galley, Id, Key, KeyboardShortcut, Modifiers, TextEdit, Ui, text::CCursor, text_selection::CCursorRange,
};
use notify::Watcher;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Instant;

/// Below this width only one side panel is shown.
pub(super) const NARROW: f32 = 900.0;
pub(super) const GRAPH: &str = "::graph";

/// (id, name, default shortcut)
pub const COMMANDS: &[(&str, &str, &str)] = &[
    ("palette", "Command Palette", "Ctrl+P"),
    ("open", "Open or Create Note…", "Ctrl+O"),
    ("new-note", "New Note", "Ctrl+N"),
    ("new-canvas", "New Canvas", ""),
    ("new-folder", "New Folder…", ""),
    ("daily", "Open Today’s Note", "Ctrl+Shift+D"),
    ("template", "Insert Template…", "Ctrl+Shift+T"),
    ("search", "Search Vault", "Ctrl+Shift+F"),
    ("find", "Find in Note", "Ctrl+F"),
    ("replace", "Find and Replace in Note", "Ctrl+H"),
    ("graph", "Open Graph", "Ctrl+G"),
    ("toggle-reading", "Toggle Reading View", "Ctrl+E"),
    ("toggle-live", "Toggle Live Preview", ""),
    ("split", "Split Right", "Ctrl+Backslash"),
    ("close-tab", "Close Tab", "Ctrl+W"),
    ("next-tab", "Next Tab", "Ctrl+Tab"),
    ("previous-tab", "Previous Tab", "Ctrl+Shift+Tab"),
    ("back", "Go Back", "Alt+Left"),
    ("forward", "Go Forward", "Alt+Right"),
    ("bold", "Bold", "Ctrl+B"),
    ("italic", "Italic", "Ctrl+I"),
    ("strikethrough", "Strikethrough", ""),
    ("highlight", "Highlight", ""),
    ("code", "Inline Code", ""),
    ("link", "Insert Link", "Ctrl+K"),
    ("task", "Toggle Task", "Ctrl+L"),
    ("list", "Toggle List", ""),
    ("quote", "Toggle Quote", ""),
    ("heading", "Increase Heading Level", ""),
    ("extract", "Extract Selection to New Note", ""),
    ("rename", "Rename or Move Note…", "F2"),
    ("delete", "Delete Note…", ""),
    ("duplicate", "Duplicate Note", ""),
    ("bookmark", "Add or Remove Bookmark", ""),
    ("random", "Open Random Note", ""),
    ("history", "Version History…", ""),
    ("export", "Export as HTML…", ""),
    ("toggle-sidebar", "Show or Hide Sidebar", "Ctrl+Shift+E"),
    ("toggle-inspector", "Show or Hide Inspector", "Ctrl+Shift+R"),
    ("focus-mode", "Focus Mode", "F11"),
    ("toggle-theme", "Switch Between Light and Dark", ""),
    ("themes", "Browse Colour Themes…", ""),
    ("toggle-glass", "Turn Glass On or Off", ""),
    ("next-glass", "Next Glass Theme", ""),
    ("open-vault", "Open Another Vault…", ""),
    ("settings", "Settings…", "Ctrl+Comma"),
    ("save", "Save Now", "Ctrl+S"),
];

pub(super) struct Doc {
    pub(super) text: String,
    /// Content we believe is on disk.
    pub(super) saved: String,
    pub(super) changed: Option<Instant>,
}

pub(super) struct Tab {
    pub(super) id: u64,
    pub(super) path: String,
    pub(super) reading: bool,
    pub(super) back: Vec<String>,
    pub(super) fwd: Vec<String>,
    /// Line to scroll to on the next frame.
    pub(super) goto: Option<usize>,
}

#[derive(Default)]
pub(super) struct Pane {
    pub(super) tabs: Vec<Tab>,
    pub(super) active: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Left {
    Files,
    Search,
    Tags,
    Marks,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Right {
    Links,
    Outline,
    Props,
}

/// A theme change in progress.
pub(super) struct Fade {
    pub(super) from: Theme,
    pub(super) to: Theme,
    pub(super) start: f64,
    /// Previous backdrop; `None` was a plain colour.
    pub(super) backdrop: Option<egui::TextureHandle>,
}

pub(super) enum Dialog {
    Palette,
    Switcher,
    Templates,
    Themes,
    Rename(String),
    Folder(String),
    Delete(String),
    History(String),
    Settings,
}

pub(super) enum Job {
    Open(String, How, Option<usize>),
    Follow { from: String, dest: Dest, new: bool },
    Cmd(&'static str),
    Task(String, usize),
    NewIn(String, &'static str),
    Dialog(Dialog),
    Rename(String, String),
    Delete(String),
    Bookmark(String),
    Search(String),
    Vault(PathBuf),
    Text(String, String),
    LinkMention(Mention, String),
    ExportTo(String, PathBuf),
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum How {
    Here,
    Tab,
    Split,
}

#[derive(Default)]
pub(super) struct Find {
    pub(super) open: bool,
    pub(super) replace: bool,
    pub(super) query: String,
    pub(super) with: String,
    pub(super) case: bool,
    pub(super) current: usize,
    pub(super) focus: bool,
}

pub(super) struct Watch {
    pub(super) _w: notify::RecommendedWatcher,
    pub(super) rx: mpsc::Receiver<()>,
}

pub struct App {
    pub vault: Option<Vault>,
    pub settings: Settings,
    pub(super) theme: Theme,
    /// Texture of the glass backdrop and what it was made from.
    pub(super) backdrop: Option<((String, bool), egui::TextureHandle)>,
    pub(super) fade: Option<Fade>,
    /// Samples in the glass theme picker, for one appearance.
    pub(super) swatches: Option<(bool, Vec<egui::TextureHandle>)>,
    /// Obsidian themes installed in the vault, and names of the unusable ones.
    pub(super) installed: (Vec<Entry>, Vec<String>),
    /// When the current dialog opened, in egui time.
    pub(super) dlg_at: f64,
    /// Command whose shortcut is being recorded, and the outcome of the last recording.
    pub(super) recording: Option<&'static str>,
    pub(super) key_note: String,
    pub(super) global: Global,
    /// Tests never touch the user's configuration.
    pub(super) persist_global: bool,
    pub(super) docs: HashMap<String, Doc>,
    pub(super) panes: Vec<Pane>,
    pub(super) focus: usize,
    pub(super) next_id: u64,
    pub(super) left: Option<Left>,
    pub(super) right: Option<Right>,
    pub(super) last_left: Left,
    pub(super) last_right: Right,
    pub(super) zen: bool,
    pub(super) expanded: HashSet<String>,
    pub(super) jobs: Vec<Job>,
    pub(super) dialog: Option<Dialog>,
    pub(super) dlg_text: String,
    pub(super) dlg_sel: usize,
    pub(super) dlg_new: bool,
    pub(super) recent: Vec<String>,
    pub(super) search: String,
    pub(super) search_focus: bool,
    pub(super) hits: Result<Vec<Hit>, String>,
    pub(super) hits_key: (u64, String),
    pub(super) unlinked: (u64, String, Vec<Mention>),
    pub(super) find: Find,
    pub(super) graph: Graph,
    pub(super) local: Graph,
    pub(super) canvases: HashMap<String, CanvasView>,
    pub(super) cache: Cache,
    pub(super) galleys: HashMap<u64, Arc<Galley>>,
    /// Changes when egui rebuilds the font texture, which breaks every galley laid out before.
    pub(super) font_probe: Option<Arc<Galley>>,
    pub(super) complete_sel: usize,
    pub(super) complete_off: Option<usize>,
    /// Editor and cursor position right after typing; elsewhere there is no completion.
    pub(super) complete_at: Option<(Id, usize)>,
    pub(super) toast: Option<(String, Instant)>,
    pub(super) watch: Option<Watch>,
    pub(super) dirty_at: Option<Instant>,
    pub(super) folder_rx: Option<mpsc::Receiver<Job>>,
    pub(super) space_saved: Workspace,
    pub(super) props_edit: Option<(String, u64, Vec<(String, String)>)>,
    pub(super) closing: bool,
    pub(super) focus_editor: bool,
}

pub(super) fn shortcut(s: &str) -> Option<KeyboardShortcut> {
    let mut m = Modifiers::NONE;
    let mut key = None;
    for p in s.split('+').map(str::trim) {
        match p.to_lowercase().as_str() {
            "ctrl" => m = m | Modifiers::COMMAND,
            "shift"  => m = m | Modifiers::SHIFT,
            "alt" => m = m | Modifiers::ALT,
            _ => key = Some(Key::from_name(p)?),
        }
    }
    Some(KeyboardShortcut::new(m, key?))
}

/// Text for a pressed combination, in the form `shortcut` reads.
fn combo(m: Modifiers, key: Key) -> String {
    let mut s = String::new();
    for (on, name) in [(m.ctrl || m.command, "Ctrl+"), (m.alt, "Alt+"), (m.shift, "Shift+")] {
        if on {
            s.push_str(name);
        }
    }
    s + key.name()
}

/// What a key event means while recording a shortcut.
pub(super) enum Pressed {
    Cancel,
    Clear,
    Set(String),
    Refuse(String),
}

/// Takes every key event, so nothing else reacts to the combination.
pub(super) fn record(i: &mut egui::InputState) -> Option<Pressed> {
    let mut out = None;
    i.events.retain(|e| {
        let (key, m) = match e {
            egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. } => (*key, *modifiers),
            egui::Event::Key { .. } | egui::Event::Text(_) => return false,
            // The clipboard combinations arrive already interpreted.
            egui::Event::Copy => (Key::C, Modifiers::COMMAND),
            egui::Event::Cut => (Key::X, Modifiers::COMMAND),
            egui::Event::Paste(_) | egui::Event::PasteImage(_) => (Key::V, Modifiers::COMMAND),
            _ => return true,
        };
        let plain = !(m.ctrl || m.command || m.alt);
        let function = key.name().strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok());
        let editing = !plain && !m.alt && (key == Key::Z || (!m.shift && matches!(key, Key::C | Key::X | Key::V | Key::A | Key::Y)));
        out = Some(match key {
            Key::Escape if m.is_none() => Pressed::Cancel,
            Key::Backspace | Key::Delete if m.is_none() => Pressed::Clear,
            _ if editing => Pressed::Refuse(format!("{} is reserved for editing text.", combo(m, key))),
            _ if plain && !function => Pressed::Refuse(format!("{} types text. Add Ctrl or Alt.", combo(m, key))),
            _ => Pressed::Set(combo(m, key)),
        });
        false
    });
    out
}

pub(super) fn title(path: &str) -> &str {
    match path {
        GRAPH => "Graph",
        "" => "New Tab",
        p if matches!(kind(p), Kind::Note | Kind::Canvas) => stem(p),
        p => file_name(p),
    }
}

/// Drops whatever cannot be part of a linkable file name.
pub(super) fn safe_name(s: &str) -> String {
    let s: String = s.chars().map(|c| if "\\:*?\"<>|#^[]\n\t".contains(c) { ' ' } else { c }).collect();
    s.split('/').map(|p| p.trim().trim_start_matches('.')).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("/")
}

impl App {
    pub fn new(ctx: &egui::Context, root: Option<PathBuf>, persist_global: bool) -> Self {
        egui_extras::install_image_loaders(ctx);
        let global: Global = if persist_global { config::load(&config::global_path()) } else { Global::default() };
        let mut a = App {
            vault: None,
            settings: Settings::default(),
            theme: Theme::dark(),
            backdrop: None,
            fade: None,
            swatches: None,
            installed: Default::default(),
            dlg_at: 0.0,
            recording: None,
            key_note: String::new(),
            global,
            persist_global,
            docs: HashMap::new(),
            panes: vec![Pane::default()],
            focus: 0,
            next_id: 1,
            left: Some(Left::Files),
            right: Some(Right::Links),
            last_left: Left::Files,
            last_right: Right::Links,
            zen: false,
            expanded: HashSet::new(),
            jobs: vec![],
            dialog: None,
            dlg_text: String::new(),
            dlg_sel: 0,
            dlg_new: false,
            recent: vec![],
            search: String::new(),
            search_focus: false,
            hits: Ok(vec![]),
            hits_key: (0, String::new()),
            unlinked: Default::default(),
            find: Find::default(),
            graph: Graph::default(),
            local: Graph::default(),
            canvases: HashMap::new(),
            cache: Cache::default(),
            galleys: HashMap::new(),
            font_probe: None,
            complete_sel: 0,
            complete_off: None,
            complete_at: None,
            toast: None,
            watch: None,
            dirty_at: None,
            folder_rx: None,
            space_saved: Workspace::default(),
            props_edit: None,
            closing: false,
            focus_editor: false,
        };
        theme::install_fonts(ctx, &a.settings);
        a.theme = Theme::load(ctx, None, "system");
        a.theme.apply(ctx, true);
        let root = root.or_else(|| a.global.recent.iter().find(|p| p.is_dir()).cloned());
        if let Some(r) = root {
            a.open_vault(ctx, &r);
        }
        a
    }

    pub(super) fn say(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now()));
    }

    pub(super) fn check<T>(&mut self, r: std::io::Result<T>) -> Option<T> {
        r.map_err(|e| self.say(format!("Something went wrong: {e}"))).ok()
    }

    pub fn open_vault(&mut self, ctx: &egui::Context, root: &Path) {
        if !self.save_all() {
            return;
        }
        self.save_workspace();
        let v = Vault::open(root);
        let Some(v) = self.check(v) else { return };
        let old_font = self.settings.font.clone();
        self.settings = config::load(&config::settings_path(&v.root));
        if self.settings.font != old_font {
            theme::install_fonts(ctx, &self.settings);
        }
        self.installed = Default::default();
        self.load_theme(ctx, Some(&v.root));
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(self.settings.system_titlebar));
        self.docs.clear();
        self.canvases.clear();
        self.graph = Graph::default();
        self.local = Graph::default();
        self.recent.clear();
        self.props_edit = None;
        self.hits_key = (0, String::new());
        let w: Workspace = config::load(&config::workspace_path(&v.root));
        self.expanded = w.expanded.iter().cloned().collect();
        self.panes.clear();
        for (i, p) in w.panes.iter().enumerate() {
            let mut pane = Pane::default();
            for t in p.iter().filter(|t| *t == GRAPH || v.files.contains_key(*t)) {
                let tab = self.tab(t.clone());
                pane.tabs.push(tab);
            }
            pane.active = w.active.get(i).copied().unwrap_or(0).min(pane.tabs.len().saturating_sub(1));
            if !pane.tabs.is_empty() {
                self.panes.push(pane);
            }
        }
        if self.panes.is_empty() {
            self.panes.push(Pane::default());
        }
        self.focus = w.focus.min(self.panes.len() - 1);
        self.space_saved = w;
        self.global.recent.retain(|r| *r != v.root);
        self.global.recent.insert(0, v.root.clone());
        self.global.recent.truncate(10);
        if self.persist_global {
            let r = config::save(&config::global_path(), &self.global);
            self.check(r);
        }
        let (tx, rx) = mpsc::channel();
        let (c2, dir) = (ctx.clone(), v.root.join(core::vault::DIR));
        let w = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
            // Reads also raise events, and our own folder is irrelevant.
            if e.is_ok_and(|e| !e.kind.is_access() && !e.paths.iter().all(|p| p.starts_with(&dir))) {
                let _ = tx.send(());
                c2.request_repaint();
            }
        })
        .and_then(|mut w| w.watch(&v.root, notify::RecursiveMode::Recursive).map(|_| w));
        self.watch = match w {
            Ok(w) => Some(Watch { _w: w, rx }),
            Err(e) => {
                self.say(format!("External changes won’t be detected: {e}"));
                None
            }
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
            "{} — Obsidium",
            v.root.file_name().and_then(|n| n.to_str()).unwrap_or("Vault")
        )));
        self.vault = Some(v);
    }

    pub(super) fn tab(&mut self, path: String) -> Tab {
        self.next_id += 1;
        Tab { id: self.next_id, path, reading: self.settings.open_reading, back: vec![], fwd: vec![], goto: None }
    }

    pub(super) fn cur(&self) -> Option<&Tab> {
        let p = self.panes.get(self.focus)?;
        p.tabs.get(p.active)
    }
    pub(super) fn cur_mut(&mut self) -> Option<&mut Tab> {
        let p = self.panes.get_mut(self.focus)?;
        p.tabs.get_mut(p.active)
    }
    pub fn current_path(&self) -> Option<String> {
        self.cur().map(|t| t.path.clone()).filter(|p| !p.is_empty() && p != GRAPH)
    }
    pub(super) fn current_note(&self) -> Option<String> {
        self.current_path().filter(|p| kind(p) == Kind::Note)
    }

    /// Live text of a note, including unsaved changes.
    pub fn text(&mut self, path: &str) -> Option<&mut String> {
        self.doc(path).map(|d| &mut d.text)
    }

    pub(super) fn doc(&mut self, path: &str) -> Option<&mut Doc> {
        if !self.docs.contains_key(path) {
            let t = self.vault.as_ref()?.files.get(path)?.text.clone();
            self.docs.insert(path.into(), Doc { text: t.clone(), saved: t, changed: None });
        }
        self.docs.get_mut(path)
    }

    pub(super) fn touch(&mut self, path: &str) {
        if let Some(d) = self.docs.get_mut(path) {
            d.changed = (d.text != d.saved).then(Instant::now);
        }
    }

    pub fn save(&mut self, path: &str) -> bool {
        let Some(d) = self.docs.get(path) else { return true };
        if d.text == d.saved {
            return true;
        }
        let Some(v) = self.vault.as_mut() else { return false };
        let (text, saved) = (d.text.clone(), d.saved.clone());
        let mut conflict = None;
        let res = (|| {
            // If another program changed the file, keep its version separately.
            if let Ok(b) = std::fs::read(v.abs(path)?) {
                let disk = String::from_utf8_lossy(&b).into_owned();
                if disk != saved && disk != text {
                    let c = v.free_path(parent(path), &format!("{} (conflict)", stem(path)), "md");
                    v.write_bytes(&c, &b)?;
                    conflict = Some(c);
                }
            }
            // The note matters more than its history.
            let _ = v.snapshot(path, &saved, 300);
            v.write(path, &text)
        })();
        match res {
            Ok(()) => {
                if let Some(d) = self.docs.get_mut(path) {
                    d.saved = text;
                    d.changed = None;
                }
                if let Some(c) = conflict {
                    self.say(format!("This note was changed by another app. The other version is in “{}”", stem(&c)));
                }
                true
            }
            Err(e) => {
                if let Some(d) = self.docs.get_mut(path) {
                    d.changed = Some(Instant::now());
                }
                self.say(format!("Couldn’t save “{}”: {e}", title(path)));
                false
            }
        }
    }

    pub fn save_all(&mut self) -> bool {
        let p: Vec<String> = self.docs.keys().cloned().collect();
        let mut ok = p.iter().fold(true, |ok, p| self.save(p) && ok);
        let pend: Vec<(String, String)> =
            self.canvases.iter().filter_map(|(p, c)| Some((p.clone(), c.pending()?))).collect();
        for (p, j) in pend {
            if let Some(v) = self.vault.as_mut() {
                let r = v.write(&p, &j);
                if r.is_ok() && let Some(c) = self.canvases.get_mut(&p) {
                    c.json = j;
                }
                ok &= self.check(r).is_some();
            }
        }
        ok
    }

    pub(super) fn save_workspace(&mut self) {
        let Some(v) = &self.vault else { return };
        let mut expanded: Vec<String> = self.expanded.iter().cloned().collect();
        expanded.sort();
        let w = Workspace {
            panes: self.panes.iter().map(|p| p.tabs.iter().map(|t| t.path.clone()).collect()).collect(),
            active: self.panes.iter().map(|p| p.active).collect(),
            focus: self.focus,
            expanded,
        };
        if w != self.space_saved {
            let r = config::save(&config::workspace_path(&v.root), &w);
            self.space_saved = w;
            self.check(r);
        }
    }

    pub(super) fn save_settings(&mut self) {
        if let Some(v) = &self.vault {
            let r = config::save(&config::settings_path(&v.root), &self.settings);
            self.check(r);
        }
    }

    /// Rereads the vault after external changes.
    pub(super) fn refresh(&mut self) {
        let Some(v) = self.vault.as_mut() else { return };
        for p in v.refresh() {
            let new = v.files.get(&p).map(|f| f.text.clone());
            match (new, self.docs.get_mut(&p)) {
                (Some(t), Some(d)) if d.text == d.saved => {
                    d.saved = t.clone();
                    d.text = t;
                }
                (None, Some(d)) if d.text == d.saved => {
                    self.docs.remove(&p);
                }
                _ => {}
            }
            if let Some(c) = self.canvases.get(&p)
                && let Some(f) = v.files.get(&p)
                && f.text != c.json
                && c.pending().is_none()
            {
                self.canvases.remove(&p);
            }
        }
    }

    pub(super) fn open(&mut self, path: &str, how: How, line: Option<usize>) {
        if how == How::Split {
            self.panes.insert(self.focus + 1, Pane::default());
            self.focus += 1;
        }
        let pane = &mut self.panes[self.focus];
        if let Some(i) = pane.tabs.iter().position(|t| t.path == path).filter(|_| how == How::Here) {
            pane.active = i;
        } else if how == How::Here && !pane.tabs.is_empty() {
            let t = &mut pane.tabs[pane.active];
            let old = std::mem::replace(&mut t.path, path.into());
            if !old.is_empty() {
                t.back.push(old);
            }
            t.fwd.clear();
        } else {
            let t = self.tab(path.into());
            let pane = &mut self.panes[self.focus];
            let at = if pane.tabs.is_empty() { 0 } else { pane.active + 1 };
            pane.tabs.insert(at, t);
            pane.active = at;
        }
        if let Some(t) = self.cur_mut() {
            t.goto = line;
        }
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.into());
        self.recent.truncate(50);
        self.find.open = false;
        self.complete_off = None;
    }

    pub(super) fn close_tab(&mut self, pane: usize, i: usize) {
        let Some(p) = self.panes.get_mut(pane) else { return };
        if i >= p.tabs.len() {
            return;
        }
        let t = p.tabs.remove(i);
        if p.active > i || p.active >= p.tabs.len() {
            p.active = p.active.saturating_sub(1);
        }
        if p.tabs.is_empty() && self.panes.len() > 1 {
            self.panes.remove(pane);
            // The panes to its right move one place.
            self.focus = (self.focus - (pane < self.focus) as usize).min(self.panes.len() - 1);
        }
        if !self.panes.iter().any(|p| p.tabs.iter().any(|x| x.path == t.path)) && self.save(&t.path) {
            self.docs.remove(&t.path);
        }
    }

    pub(super) fn follow(&mut self, ctx: &egui::Context, from: &str, dest: Dest, new: bool) {
        match dest {
            Dest::Url(u) => {
                // Harmless schemes only: someone else's note must not launch programs.
                let ok = ["http://", "https://", "mailto:"].iter().any(|s| u.to_lowercase().starts_with(s));
                if ok {
                    ctx.open_url(egui::OpenUrl::new_tab(u));
                } else {
                    self.say(format!("Unsupported link: {u}"));
                }
            }
            Dest::Tag(t) => self.jobs.push(Job::Search(format!("tag:#{t}"))),
            Dest::Note(name, anchor) => {
                let Some(v) = self.vault.as_mut() else { return };
                let path = match v.resolve(&name, from) {
                    Some(p) => p,
                    None => {
                        let n = safe_name(name.trim_end_matches(".md"));
                        if n.is_empty() {
                            return;
                        }
                        let folder = if n.contains('/') { "" } else { self.settings.new_note_folder.as_str() };
                        let p = join(folder, &format!("{n}.md"));
                        let r = v.create(&p, "");
                        if self.check(r).is_none() {
                            return;
                        }
                        self.focus_editor = true;
                        p
                    }
                };
                if kind(&path) == Kind::Other {
                    if let Some(Ok(p)) = self.vault.as_ref().map(|v| v.abs(&path)) {
                        self.system_open(&p);
                    }
                    return;
                }
                let line = anchor.and_then(|a| {
                    let t = self.text(&path)?.clone();
                    parse::anchor_line(&t, &parse::parse(&t), &a)
                });
                self.open(&path, if new { How::Tab } else { How::Here }, line);
            }
        }
    }

    pub(super) fn system_open(&mut self, p: &Path) {
        // With an absolute path the name cannot be read as an option.
        match std::process::Command::new("xdg-open").arg(p).spawn() {
            Ok(mut c) => {
                std::thread::spawn(move || c.wait());
            }
            Err(e) => self.say(format!("Couldn’t open: {e}")),
        }
    }

    pub(super) fn editor_id(t: &Tab) -> Id {
        Id::unique(("editor", t.id, t.path.as_str()))
    }

    /// Edits the active note, preserving the selection.
    pub(super) fn edit(&mut self, ctx: &egui::Context, f: impl FnOnce(&mut String, Range<usize>) -> Range<usize>) {
        let Some(t) = self.cur().filter(|t| !t.reading && kind(&t.path) == Kind::Note) else { return };
        let (id, path) = (Self::editor_id(t), t.path.clone());
        let mut st = TextEdit::load_state(ctx, id).unwrap_or_default();
        let Some(text) = self.text(&path) else { return };
        let n = text.chars().count();
        let sel = st.cursor.char_range().map_or(n..n, |r| {
            let r = r.as_sorted_char_range();
            r.start.0.min(n)..r.end.0.min(n)
        });
        let new = f(text, sel);
        st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(new.start), CCursor::new(new.end))));
        st.store(ctx, id);
        self.complete_at = new.is_empty().then_some((id, new.start));
        ctx.memory_mut(|m| m.request_focus(id));
        self.touch(&path);
    }

    pub(super) fn insert(&mut self, ctx: &egui::Context, s: &str) {
        self.edit(ctx, |t, sel| {
            t.replace_range(editor::byte(t, sel.start)..editor::byte(t, sel.end), s);
            let e = sel.start + s.chars().count();
            e..e
        });
    }

    pub(super) fn open_dialog(&mut self, d: Dialog, text: &str) {
        self.dialog = Some(d);
        self.dlg_text = text.into();
        self.dlg_sel = 0;
        self.dlg_new = true;
    }

    pub(super) fn new_file(&mut self, folder: &str, ext: &str) {
        let Some(v) = self.vault.as_mut() else { return };
        let p = v.free_path(folder, if ext == "md" { "Untitled" } else { "Canvas" }, ext);
        let r = v.create(&p, if ext == "md" { "" } else { "{}" });
        if self.check(r).is_some() {
            self.open(&p, How::Tab, None);
            if let Some(t) = self.cur_mut() {
                t.reading = false;
            }
            self.focus_editor = true;
        }
    }

    pub(super) fn template_text(&mut self, path: &str, title: &str) -> Option<String> {
        self.text(path).cloned().map(|t| template::render(&t, title, &Local::now()))
    }

    pub(super) fn daily(&mut self) {
        let s = self.settings.clone();
        let name = safe_name(&template::format_date(&Local::now(), &s.daily_format));
        let p = join(&s.daily_folder, &format!("{name}.md"));
        let exists = self.vault.as_ref().is_some_and(|v| v.files.contains_key(&p));
        if !exists {
            let tpl = self.vault.as_ref().and_then(|v| v.resolve(&s.daily_template, ""));
            let body = tpl.filter(|t| !t.is_empty()).and_then(|t| self.template_text(&t, stem(&p))).unwrap_or_default();
            let Some(v) = self.vault.as_mut() else { return };
            let r = v.create(&p, &body);
            if self.check(r).is_none() {
                return;
            }
        }
        self.open(&p, How::Here, None);
    }

    pub fn run(&mut self, ctx: &egui::Context, cmd: &str) {
        let note = self.current_note();
        let any = self.current_path();
        match cmd {
            "palette" => self.open_dialog(Dialog::Palette, ""),
            "themes" if self.settings.glass => self.say("Turn Glass off to use colour themes."),
            "themes" => {
                self.scan_themes();
                self.open_dialog(Dialog::Themes, "");
            }
            "settings" => self.open_dialog(Dialog::Settings, ""),
            "open-vault" => self.pick_folder(ctx),
            _ if self.vault.is_none() => {}
            "open" => self.open_dialog(Dialog::Switcher, ""),
            "new-note" => {
                let f = self.settings.new_note_folder.clone();
                self.new_file(&f, "md");
            }
            "new-canvas" => self.new_file("", "canvas"),
            "new-folder" => self.open_dialog(Dialog::Folder(String::new()), ""),
            "daily" => self.daily(),
            "template" => self.open_dialog(Dialog::Templates, ""),
            "search" => {
                self.left = Some(Left::Search);
                self.zen = false;
                self.search_focus = true;
            }
            "find" | "replace" if note.is_some() => {
                self.find.open = true;
                self.find.focus = true;
                self.find.replace = cmd == "replace";
                self.find.current = 0;
                if let Some(t) = self.cur_mut() {
                    t.reading = false;
                }
            }
            "graph" => self.open(GRAPH, How::Tab, None),
            "toggle-reading" => {
                if let Some(t) = self.cur_mut() {
                    t.reading = !t.reading;
                }
            }
            "toggle-live" => {
                self.settings.live_preview = !self.settings.live_preview;
                self.save_settings();
            }
            "split" => {
                if let Some(p) = self.cur().map(|t| t.path.clone()) {
                    self.open(&p, How::Split, None);
                }
            }
            "close-tab" => {
                if let Some(i) = self.panes.get(self.focus).map(|p| p.active) {
                    self.close_tab(self.focus, i);
                }
            }
            "next-tab" | "previous-tab" => {
                let p = &mut self.panes[self.focus];
                let n = p.tabs.len().max(1);
                p.active = (p.active + if cmd == "next-tab" { 1 } else { n - 1 }) % n;
            }
            "back" | "forward" => {
                let ok = |p: &String| p == GRAPH || self.vault.as_ref().is_some_and(|v| v.files.contains_key(p));
                let ok: HashSet<String> =
                    self.cur().map(|t| t.back.iter().chain(&t.fwd).filter(|p| ok(p)).cloned().collect()).unwrap_or_default();
                if let Some(t) = self.cur_mut() {
                    let (from, to) = if cmd == "back" { (&mut t.back, &mut t.fwd) } else { (&mut t.fwd, &mut t.back) };
                    while let Some(p) = from.pop() {
                        if ok.contains(&p) {
                            to.push(std::mem::replace(&mut t.path, p));
                            break;
                        }
                    }
                }
            }
            "bold" => self.edit(ctx, |t, s| editor::wrap(t, s, "**", "**")),
            "italic" => self.edit(ctx, |t, s| editor::wrap(t, s, "*", "*")),
            "strikethrough" => self.edit(ctx, |t, s| editor::wrap(t, s, "~~", "~~")),
            "highlight" => self.edit(ctx, |t, s| editor::wrap(t, s, "==", "==")),
            "code" => self.edit(ctx, |t, s| editor::wrap(t, s, "`", "`")),
            "link" => self.edit(ctx, |t, s| editor::wrap(t, s, "[[", "]]")),
            "task" => self.edit(ctx, |t, s| editor::map_lines(t, s, parse::toggle_task)),
            "list" => self.edit(ctx, |t, s| {
                editor::map_lines(t, s, |l| l.strip_prefix("- ").map_or_else(|| format!("- {l}"), Into::into))
            }),
            "quote" => self.edit(ctx, |t, s| {
                editor::map_lines(t, s, |l| l.strip_prefix("> ").map_or_else(|| format!("> {l}"), Into::into))
            }),
            "heading" => self.edit(ctx, |t, s| {
                editor::map_lines(t, s, |l| match parse::HEADING.captures(l) {
                    Some(c) if c[1].len() == 6 => c[2].to_string(),
                    Some(_) => format!("#{l}"),
                    None => format!("# {l}"),
                })
            }),
            "extract" => self.extract(ctx),
            "save" => {
                if self.save_all() {
                    self.say("Saved");
                }
            }
            "random" => {
                let v = self.vault.as_ref().unwrap();
                let n: Vec<String> = v.files.iter().filter(|(_, f)| f.kind == Kind::Note).map(|x| x.0.clone()).collect();
                if !n.is_empty() {
                    let r = usize::from_str_radix(&core::canvas::new_id()[..8], 16).unwrap_or(0);
                    self.open(&n[r % n.len()], How::Here, None);
                }
            }
            "toggle-sidebar" => self.left = if self.left.is_some() { None } else { Some(self.last_left) },
            "toggle-inspector" if ctx.content_rect().width() < NARROW && self.left.is_some() => {
                // Only one side panel fits: show the inspector in place of the sidebar.
                self.left = None;
                self.right = Some(self.last_right);
            }
            "toggle-inspector" => self.right = if self.right.is_some() { None } else { Some(self.last_right) },
            "focus-mode" => self.zen = !self.zen,
            "toggle-theme" => {
                self.settings.theme = if self.theme.dark { "light" } else { "dark" }.into();
                self.apply_theme(ctx);
                self.save_settings();
            }
            "next-glass" => {
                let all = super::glass::THEMES;
                let i = all.iter().position(|g| g.id == self.settings.backdrop).map_or(0, |i| i + self.settings.glass as usize);
                self.set_glass_theme(ctx, &all[i % all.len()]);
            }
            "toggle-glass" => {
                self.settings.glass = !self.settings.glass;
                self.apply_theme(ctx);
                self.save_settings();
            }
            _ => {
                let Some(p) = any else { return };
                match cmd {
                    "rename" => self.open_dialog(Dialog::Rename(p.clone()), p.trim_end_matches(".md")),
                    "delete" => self.open_dialog(Dialog::Delete(p), ""),
                    "bookmark" => self.jobs.push(Job::Bookmark(p)),
                    "history" if note.is_some() => self.open_dialog(Dialog::History(p), ""),
                    "duplicate" => {
                        self.save_all();
                        let v = self.vault.as_mut().unwrap();
                        let new = v.free_path(parent(&p), &format!("{} copy", stem(&p)), &core::ext(&p));
                        let r = v.abs(&p).and_then(std::fs::read).and_then(|b| v.write_bytes(&new, &b));
                        if self.check(r).is_some() {
                            self.open(&new, How::Tab, None);
                        }
                    }
                    "export" if note.is_some() => {
                        let (tx, rx) = mpsc::channel();
                        let (ctx, name) = (ctx.clone(), format!("{}.html", stem(&p)));
                        std::thread::spawn(move || {
                            if let Some(f) = rfd::FileDialog::new().set_file_name(name).save_file() {
                                let _ = tx.send(Job::ExportTo(p, f));
                                ctx.request_repaint();
                            }
                        });
                        self.folder_rx = Some(rx);
                    }
                    _ => {}
                }
            }
        }
    }

    pub(super) fn apply_theme(&mut self, ctx: &egui::Context) {
        let root = self.vault.as_ref().map(|v| v.root.clone());
        let (from, old) = (self.theme.clone(), self.backdrop.as_ref().map(|b| (b.0.clone(), b.1.clone())));
        self.load_theme(ctx, root.as_deref());
        self.galleys.clear();
        let same = from == self.theme && old.as_ref().map(|o| &o.0) == self.backdrop.as_ref().map(|b| &b.0);
        if !same && super::anim::on(ctx) {
            let start = ctx.input(|i| i.time);
            self.fade = Some(Fade { to: std::mem::replace(&mut self.theme, from.clone()), from, start, backdrop: old.map(|o| o.1) });
            // The appearance itself changes at once; only the colours travel.
            self.step_fade(ctx);
        }
    }

    /// Advances a theme change. Returns its progress, 1 when there is none.
    pub(super) fn step_fade(&mut self, ctx: &egui::Context) -> f32 {
        let Some(f) = &self.fade else { return 1.0 };
        let k = super::anim::since(ctx, f.start, 0.35);
        self.theme = f.from.blend(&f.to, k);
        if k >= 1.0 {
            self.theme = f.to.clone();
            self.fade = None;
        }
        self.theme.apply(ctx, true);
        self.galleys.clear();
        k
    }

    /// Picks a glass theme and turns glass on.
    pub(super) fn set_glass_theme(&mut self, ctx: &egui::Context, g: &super::glass::GlassTheme) {
        self.settings.glass = true;
        self.settings.backdrop = g.id.into();
        if g.night {
            self.settings.theme = "dark".into();
        }
        self.apply_theme(ctx);
        self.save_settings();
    }

    pub(super) fn scan_themes(&mut self) {
        self.installed = self.vault.as_ref().map(|v| palette::installed(&v.root)).unwrap_or_default();
    }

    pub(super) fn palette_entry(&self, id: &str) -> Option<&Entry> {
        if id.is_empty() {
            return None;
        }
        self.installed.0.iter().chain(palette::catalog()).find(|e| e.id() == id)
    }

    /// Applies an Obsidian theme (empty for none) and an appearance it covers.
    pub(super) fn set_palette(&mut self, ctx: &egui::Context, id: &str) {
        let dark = self.fade.as_ref().map_or(self.theme.dark, |f| f.to.dark);
        let covers = self.palette_entry(id).map(|e| (e.dark.is_some(), e.light.is_some()));
        match covers {
            Some((true, false)) if !dark => self.settings.theme = "dark".into(),
            Some((false, true)) if dark => self.settings.theme = "light".into(),
            _ if !["system", "light", "dark"].contains(&self.settings.theme.as_str()) => {
                self.settings.theme = if dark { "dark" } else { "light" }.into();
            }
            _ => {}
        }
        self.settings.palette = id.into();
        self.apply_theme(ctx);
        self.save_settings();
    }

    fn load_theme(&mut self, ctx: &egui::Context, root: Option<&Path>) {
        let mut t = Theme::load(ctx, root, &self.settings.theme);
        if !self.settings.glass && ["system", "light", "dark"].contains(&self.settings.theme.as_str()) {
            if self.settings.palette.starts_with("vault:") && self.installed.0.is_empty() {
                self.installed = root.map(palette::installed).unwrap_or_default();
            }
            // A theme may cover only one appearance; the other keeps the standard colours.
            if let Some(p) = self.palette_entry(&self.settings.palette).and_then(|e| e.get(t.dark)) {
                t = Theme { dark: t.dark, ..Theme::from_palette(p) };
            }
        }
        self.fade = None;
        self.theme = if self.settings.glass { t.into_glass(super::glass::theme(&self.settings.backdrop)) } else { t };
        self.theme.apply(ctx, self.settings.animations && super::anim::allowed_by_system());
        let key = (self.settings.backdrop.clone(), self.theme.dark);
        if !self.settings.glass {
            self.backdrop = None;
        } else if self.backdrop.as_ref().is_none_or(|b| b.0 != key) {
            let tex = ctx.load_texture("backdrop", super::glass::backdrop(&key.0, key.1), egui::TextureOptions::LINEAR);
            self.backdrop = Some((key, tex));
        }
    }

    pub(super) fn extract(&mut self, ctx: &egui::Context) {
        let Some(from) = self.current_note() else { return };
        let mut made = None;
        let mut vault = self.vault.take();
        self.edit(ctx, |t, sel| {
            let r = editor::byte(t, sel.start)..editor::byte(t, sel.end);
            let body = t[r.clone()].to_string();
            let Some(v) = vault.as_mut().filter(|_| !body.trim().is_empty()) else { return sel };
            let first = body.trim().lines().next().unwrap_or("").trim_start_matches(['#', '-', '>', ' ']);
            let name: String = safe_name(&first.replace('/', " ")).chars().take(60).collect();
            let name = if name.trim().is_empty() { "Extract" } else { name.trim() };
            let p = v.free_path(parent(&from), name, "md");
            let res = v.create(&p, &body);
            if res.is_err() {
                made = Some(res.map(|_| p));
                return sel;
            }
            let link = format!("[[{}]]", v.link_text(&p));
            t.replace_range(r, &link);
            made = Some(Ok(p));
            let e = sel.start + link.chars().count();
            e..e
        });
        self.vault = vault;
        match made {
            Some(r) => {
                if let Some(p) = self.check(r) {
                    self.say(format!("Created “{}”", stem(&p)));
                }
            }
            None => self.say("Select the text you want to extract first"),
        }
    }

    pub(super) fn pick_folder(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            if let Some(p) = rfd::FileDialog::new().set_title("Choose a Vault Folder").pick_folder() {
                let _ = tx.send(Job::Vault(p));
                ctx.request_repaint();
            }
        });
        self.folder_rx = Some(rx);
    }

    pub(super) fn rename(&mut self, from: &str, to: &str) {
        // Links are rewritten on disk: save pending changes first.
        if !self.save_all() {
            return;
        }
        let Some(v) = self.vault.as_mut() else { return };
        let r = v.rename(from, to);
        let Some(moved) = self.check(r) else { return };
        for (a, b) in &moved {
            for t in self.panes.iter_mut().flat_map(|p| &mut p.tabs) {
                for p in std::iter::once(&mut t.path).chain(&mut t.back).chain(&mut t.fwd) {
                    if p == a {
                        *p = b.clone();
                    }
                }
            }
            for p in self.settings.bookmarks.iter_mut().chain(&mut self.recent) {
                if p == a {
                    *p = b.clone();
                }
            }
        }
        let pre = format!("{from}/");
        self.expanded = self
            .expanded
            .drain()
            .map(|e| match e.strip_prefix(&pre) {
                _ if e == from => to.to_string(),
                Some(r) => format!("{to}/{r}"),
                None => e,
            })
            .collect();
        // Links in other notes may have changed.
        self.docs.clear();
        self.canvases.clear();
        self.save_settings();
    }

    pub(super) fn do_jobs(&mut self, ctx: &egui::Context) {
        for j in std::mem::take(&mut self.jobs) {
            match j {
                Job::Open(p, h, l) => self.open(&p, h, l),
                Job::Follow { from, dest, new } => self.follow(ctx, &from, dest, new),
                Job::Cmd(c) => self.run(ctx, c),
                Job::Task(p, at) => {
                    if let Some(t) = self.text(&p) {
                        let r = editor::line_range(t, at.min(t.len()));
                        let new = parse::toggle_task(&t[r.clone()]);
                        t.replace_range(r, &new);
                    }
                    self.touch(&p);
                }
                Job::NewIn(f, "new-folder") => self.open_dialog(Dialog::Folder(f), ""),
                Job::NewIn(f, e) => self.new_file(&f, e),
                Job::Dialog(d) => {
                    let t = match &d {
                        Dialog::Rename(p) => p.trim_end_matches(".md").to_string(),
                        _ => String::new(),
                    };
                    self.open_dialog(d, &t);
                }
                Job::Rename(a, b) => self.rename(&a, &b),
                Job::Delete(p) => {
                    self.save_all();
                    let Some(v) = self.vault.as_mut() else { continue };
                    let r = v.trash(&p);
                    if self.check(r).is_some() {
                        let pre = format!("{p}/");
                        let gone = |x: &str| x == p || x.starts_with(&pre);
                        self.docs.retain(|k, _| !gone(k));
                        self.canvases.retain(|k, _| !gone(k));
                        for i in (0..self.panes.len()).rev() {
                            for k in (0..self.panes[i].tabs.len()).rev() {
                                if self.panes.get(i).and_then(|x| x.tabs.get(k)).is_some_and(|t| gone(&t.path)) {
                                    self.close_tab(i, k);
                                }
                            }
                        }
                        self.say("Moved to Trash");
                    }
                }
                Job::Bookmark(p) => {
                    let b = &mut self.settings.bookmarks;
                    match b.iter().position(|x| *x == p) {
                        Some(i) => {
                            b.remove(i);
                        }
                        None => b.push(p),
                    }
                    self.save_settings();
                }
                Job::Search(q) => {
                    self.search = q;
                    self.run(ctx, "search");
                }
                Job::Vault(p) => self.open_vault(ctx, &p),
                Job::Text(p, t) => {
                    if let Some(d) = self.text(&p) {
                        *d = t;
                    }
                    self.touch(&p);
                }
                Job::LinkMention(m, target) => {
                    if !self.save_all() {
                        continue;
                    }
                    let Some(v) = self.vault.as_mut() else { continue };
                    let r = v.link_mention(&m, &target);
                    self.docs.remove(&m.path);
                    self.check(r);
                }
                Job::ExportTo(p, f) => {
                    let Some(t) = self.text(&p).cloned() else { continue };
                    let r = core::vault::atomic_write(&f, reader::html(stem(&p), &t).as_bytes());
                    if self.check(r).is_some() {
                        self.say(format!("Exported to {}", f.display()));
                    }
                }
            }
        }
    }

    pub(super) fn attach(&mut self, name: &str, data: &[u8]) -> Option<String> {
        let folder = self.settings.attachments.clone();
        let v = self.vault.as_mut()?;
        let name = safe_name(&name.replace('/', " "));
        let p = v.free_path(&folder, stem(&name), &core::ext(&name));
        let r = v.write_bytes(&p, data);
        self.check(r)?;
        Some(p)
    }

    pub(super) fn attachments(&mut self, ctx: &egui::Context) {
        let img = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::PasteImage(m) => Some(m.clone()),
                _ => None,
            })
        });
        if self.current_note().is_none() || self.cur().is_none_or(|t| t.reading) {
            return;
        }
        let mut new = vec![];
        if let Some(m) = img {
            let raw: Vec<u8> = m.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
            let mut png = std::io::Cursor::new(vec![]);
            let ok = image::RgbaImage::from_raw(m.resolution()[0] as u32, m.resolution()[1] as u32, raw)
                .is_some_and(|b| b.write_to(&mut png, image::ImageFormat::Png).is_ok());
            if ok {
                let n = template::format_date(&Local::now(), "[Image] YYYYMMDDHHmmss");
                new.extend(self.attach(&format!("{n}.png"), &png.into_inner()));
            }
        }
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            let Some(p) = dropped_path(&f) else { continue };
            match std::fs::read(&p) {
                Ok(b) => new.extend(self.attach(&p.file_name().unwrap_or_default().to_string_lossy(), &b)),
                Err(e) => self.say(format!("Couldn’t copy: {e}")),
            }
        }
        for p in new {
            let l = self.vault.as_ref().map(|v| v.link_text(&p)).unwrap_or(p);
            self.insert(ctx, &format!("![[{l}]]"));
        }
    }

    /// Gives `cmd` a shortcut (empty for none), taking it from any command that had it.
    pub(super) fn set_shortcut(&mut self, cmd: &str, keys: &str) {
        let name = |id: &str| COMMANDS.iter().find(|c| c.0 == id).map_or("", |c| c.1);
        let new = shortcut(keys);
        let taken: Vec<&str> = COMMANDS.iter().map(|c| c.0).filter(|c| *c != cmd && new.is_some() && shortcut(&self.key_for(c)) == new).collect();
        self.key_note = match (keys, taken.first()) {
            ("", _) => format!("“{}” has no shortcut now.", name(cmd)),
            (k, Some(old)) => format!("{k} now runs “{}”. “{}” no longer has a shortcut.", name(cmd), name(old)),
            (k, None) => format!("{k} now runs “{}”.", name(cmd)),
        };
        for (id, k) in taken.into_iter().map(|c| (c, "")).chain([(cmd, keys)]) {
            let default = COMMANDS.iter().find(|c| c.0 == id).map_or("", |c| c.2);
            if k == default {
                self.settings.hotkeys.remove(id);
            } else {
                self.settings.hotkeys.insert(id.to_string(), k.to_string());
            }
        }
        self.save_settings();
    }

    pub(super) fn key_for(&self, cmd: &str) -> String {
        self.settings.hotkeys.get(cmd).cloned().unwrap_or_else(|| {
            COMMANDS.iter().find(|c| c.0 == cmd).map_or(String::new(), |c| c.2.to_string())
        })
    }
}

pub(super) fn dropped_path(f: &egui::DroppedFileHandle) -> Option<PathBuf> {
    Some(f.path().to_path_buf()).filter(|p| p.is_file())
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _f: &mut eframe::Frame) {
        self.draw(ui);
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_all();
        self.save_workspace();
    }
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }
}
