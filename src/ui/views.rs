//! Window chrome: toolbar, sidebar, inspector, tabs, palette, dialogs and settings.
use super::app::*;
use super::anim;
use super::glass;
use super::icons::{self, Icon};
use super::reader::{self, Dest};
use super::theme::{self, Theme};
use super::widgets::{self as w, RowOpts, icon_button, icon_button_enabled, row};
use crate::core::palette::{self, Entry};
use crate::core::parse;
use crate::core::search::Query;
use crate::core::vault::{Kind, kind};
use crate::core::{self, file_name, fuzzy, join, parent, stem, template};
use chrono::Local;
use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontId, Frame, Id, Key, KeyboardShortcut, Layout, Margin, Modifiers, Panel, Rect,
    ResizeDirection, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, ViewportCommand, pos2, vec2,
};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::time::{Duration, Instant};

/// Window corners; slabs sit inside with a smaller radius so the curves run parallel.
const RADIUS: u8 = 18;
const SLAB: u8 = 14;
/// Space around slabs, and padding inside them.
const GAP: i8 = 8;
const PAD: i8 = 10;

fn kind_icon(p: &str) -> Icon {
    if p == GRAPH {
        return Icon::Graph;
    }
    match kind(p) {
        Kind::Note => Icon::Note,
        Kind::Canvas => Icon::Canvas,
        Kind::Image => Icon::Image,
        Kind::Other => Icon::File,
    }
}

fn cmd_icon(c: &str) -> Icon {
    match c {
        "open" | "search" | "find" | "replace" => Icon::Search,
        "new-note" | "extract" => Icon::Compose,
        "template" => Icon::Template,
        "random" => Icon::Shuffle,
        "history" => Icon::History,
        "duplicate" => Icon::Copy,
        "export" => Icon::Export,
        "focus-mode" => Icon::Focus,
        "toggle-theme" => Icon::Theme,
        "themes" => Icon::Brush,
        "toggle-glass" | "next-glass" => Icon::Glass,
        "bold" => Icon::Bold,
        "italic" => Icon::Italic,
        "strikethrough" => Icon::Strike,
        "highlight" => Icon::Highlight,
        "code" => Icon::Code,
        "list" => Icon::Outline,
        "quote" => Icon::Quote,
        "heading" => Icon::Heading,
        "task" => Icon::Tasks,
        "save" => Icon::Save,
        "new-canvas" => Icon::Canvas,
        "new-folder" => Icon::FolderPlus,
        "open-vault" => Icon::Vault,
        "daily" => Icon::Calendar,
        "graph" => Icon::Graph,
        "split" => Icon::Split,
        "toggle-reading" => Icon::Book,
        "toggle-sidebar" => Icon::Sidebar,
        "toggle-inspector" => Icon::Inspector,
        "settings" => Icon::Settings,
        "toggle-live" => Icon::Sliders,
        "bookmark" => Icon::Bookmark,
        "delete" => Icon::Trash,
        "link" => Icon::Link,
        "back" | "previous-tab" => Icon::ChevronLeft,
        "forward" | "next-tab" => Icon::ChevronRight,
        "close-tab" => Icon::Close,
        "rename" => Icon::Pencil,
        _ => Icon::Command,
    }
}

impl App {
    // --- Window ---

    /// Edge resizing for the borderless window.
    fn window_edges(&self, ctx: &egui::Context, rect: Rect) {
        let Some(m) = ctx.input(|i| i.pointer.hover_pos()) else { return };
        let e = 5.0;
        let (l, r, t, b) = (m.x < rect.left() + e, m.x > rect.right() - e, m.y < rect.top() + e, m.y > rect.bottom() - e);
        let (dir, cur) = match (l, r, t, b) {
            (true, _, true, _) => (ResizeDirection::NorthWest, CursorIcon::ResizeNwSe),
            (_, true, true, _) => (ResizeDirection::NorthEast, CursorIcon::ResizeNeSw),
            (true, _, _, true) => (ResizeDirection::SouthWest, CursorIcon::ResizeNeSw),
            (_, true, _, true) => (ResizeDirection::SouthEast, CursorIcon::ResizeNwSe),
            (true, ..) => (ResizeDirection::West, CursorIcon::ResizeHorizontal),
            (_, true, ..) => (ResizeDirection::East, CursorIcon::ResizeHorizontal),
            (_, _, true, _) => (ResizeDirection::North, CursorIcon::ResizeVertical),
            (_, _, _, true) => (ResizeDirection::South, CursorIcon::ResizeVertical),
            _ => return,
        };
        ctx.set_cursor_icon(cur);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        let t = self.theme.clone();
        let ctx = ui.ctx().clone();
        let full = ui.max_rect();
        let drag = ui.interact(full, ui.scope_id().with("drag"), Sense::click_and_drag());
        let own = !self.settings.system_titlebar;
        if own && drag.double_clicked() {
            let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!max));
        } else if own && drag.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let mut run = None;
        let vault = self.vault.is_some();
        let inspector = self.right.is_some() && (self.left.is_none() || ctx.content_rect().width() >= NARROW);
        let (b, f, note, reading) = self.cur().map_or((false, false, false, false), |x| {
            (!x.back.is_empty(), !x.fwd.is_empty(), kind(&x.path) == Kind::Note, x.reading)
        });
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if vault {
                if icon_button(ui, &t, Icon::Sidebar, "Show or Hide Sidebar", self.left.is_some()).clicked() {
                    run = Some("toggle-sidebar");
                }
                ui.add_space(4.0);
                // Back and forward share one capsule.
                let r = Rect::from_center_size(ui.cursor().left_center() + vec2(33.0, 0.0), vec2(66.0, 32.0));
                if t.glass {
                    glass::slab(ui.painter(), &t, r, 16, t.panel);
                } else {
                    ui.painter().rect_filled(r, 16.0, t.raised.gamma_multiply(0.6));
                }
                ui.add_space(1.0);
                ui.spacing_mut().item_spacing.x = 2.0;
                for (i, l, en, c) in [(Icon::ChevronLeft, "Go Back", b, "back"), (Icon::ChevronRight, "Go Forward", f, "forward")] {
                    if icon_button_enabled(ui, &t, i, l, false, en).clicked() {
                        run = Some(c);
                    }
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if own {
                    for (i, l, c) in [
                        (Icon::Close, "Close Window", ViewportCommand::Close),
                        (
                            Icon::Maximize,
                            "Maximize Window",
                            ViewportCommand::Maximized(!ctx.input(|i| i.viewport().maximized.unwrap_or(false))),
                        ),
                        (Icon::Minimize, "Minimize Window", ViewportCommand::Minimized(true)),
                    ] {
                        if w::window_button(ui, &t, i, l).clicked() {
                            ctx.send_viewport_cmd(c);
                        }
                    }
                    ui.add_space(10.0);
                }
                if !vault {
                    return;
                }
                if icon_button(ui, &t, Icon::Inspector, "Show or Hide Inspector", inspector).clicked() {
                    run = Some("toggle-inspector");
                }
                // Every command, grouped, for people who don't use shortcuts.
                let more = icon_button(ui, &t, Icon::More, "All Commands", false);
                egui::Popup::menu(&more).show(|ui| {
                    ui.set_min_width(210.0);
                    for (name, ids) in [
                        ("File", &["new-note", "new-canvas", "new-folder", "daily", "open", "open-vault", "rename", "duplicate", "delete", "history", "export", "save"][..]),
                        ("Format", &["bold", "italic", "strikethrough", "highlight", "code", "link", "task", "list", "quote", "heading"]),
                        ("Insert", &["template", "extract"]),
                        ("Go", &["search", "find", "replace", "back", "forward", "next-tab", "previous-tab", "random", "bookmark"]),
                        ("View", &["toggle-reading", "toggle-live", "split", "graph", "toggle-sidebar", "toggle-inspector", "focus-mode", "toggle-theme", "themes", "toggle-glass", "next-glass", "close-tab"]),
                    ] {
                        ui.menu_button(name, |ui| {
                            ui.set_min_width(230.0);
                            for id in ids {
                                if self.menu_item(ui, id) {
                                    run = COMMANDS.iter().find(|c| c.0 == *id).map(|c| c.0);
                                }
                            }
                        });
                    }
                    ui.separator();
                    for id in ["palette", "settings"] {
                        if self.menu_item(ui, id) {
                            run = Some(id);
                        }
                    }
                });
                if icon_button_enabled(ui, &t, Icon::Split, "Split Right", false, self.cur().is_some()).clicked() {
                    run = Some("split");
                }
                if note && icon_button(ui, &t, if reading { Icon::Pencil } else { Icon::Book }, if reading { "Edit" } else { "Read" }, false).clicked() {
                    run = Some("toggle-reading");
                }
            });
        });
        // Centred on the window, not on the leftover space.
        if vault && full.width() > 700.0 {
            let r = Rect::from_center_size(full.center(), vec2((full.width() * 0.32).clamp(220.0, 460.0), 34.0));
            let resp = ui.interact(r, ui.scope_id().with("jump"), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Search notes"));
            if t.glass {
                glass::slab(ui.painter(), &t, r, 17, if resp.hovered() { t.raised } else { t.panel });
            } else {
                ui.painter().rect_filled(r, 17.0, if resp.hovered() { t.border } else { t.raised });
            }
            icons::paint(ui.painter(), icons::square(r.left_center() + vec2(19.0, 0.0), 16.0), Icon::Search, t.muted);
            ui.painter().text(r.left_center() + vec2(35.0, 0.0), Align2::LEFT_CENTER, "Search notes", FontId::proportional(13.0), t.muted);
            ui.painter().text(r.right_center() - vec2(15.0, 0.0), Align2::RIGHT_CENTER, self.key_for("open"), FontId::proportional(11.5), t.muted);
            if resp.has_focus() {
                ui.painter().rect_stroke(r, 17.0, Stroke::new(2.0, t.accent), StrokeKind::Inside);
            }
            if resp.clicked() {
                run = Some("open");
            }
        }
        if let Some(c) = run {
            self.jobs.push(Job::Cmd(c));
        }
    }

    fn menu_item(&self, ui: &mut Ui, id: &str) -> bool {
        let name = COMMANDS.iter().find(|c| c.0 == id).map_or("", |c| c.1);
        ui.add(egui::Button::new(name).shortcut_text(RichText::new(self.key_for(id)).size(11.5)).wrap_mode(egui::TextWrapMode::Extend)).clicked()
    }

    // --- Rail ---

    /// Quick actions along the left edge.
    fn rail_ui(&mut self, ui: &mut Ui) {
        let t = self.theme.clone();
        if t.glass {
            let r = ui.max_rect().expand2(vec2(4.0, PAD as f32));
            glass::slab(ui.painter(), &t, r, 23, t.panel);
        }
        let graph = self.current_path().is_some_and(|p| p == GRAPH);
        let mut run = None;
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for (c, l, on) in [
                ("new-note", "New Note", false),
                ("graph", "Open Graph", graph),
                ("new-canvas", "New Canvas", false),
                ("daily", "Open Today’s Note", false),
                ("template", "Insert Template", false),
                ("palette", "Command Palette", false),
            ] {
                if w::rail_button(ui, &t, cmd_icon(c), l, on).clicked() {
                    run = Some(c);
                }
            }
            ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                for (c, l) in [("settings", "Settings"), ("toggle-theme", "Switch Between Light and Dark"), ("open-vault", "Open Another Vault")] {
                    if w::rail_button(ui, &t, cmd_icon(c), l, false).clicked() {
                        run = Some(c);
                    }
                }
            });
        });
        if let Some(c) = run {
            self.jobs.push(Job::Cmd(c));
        }
    }

    // --- Sidebar ---

    fn left_ui(&mut self, ui: &mut Ui, l: Left) {
        let t = self.theme.clone();
        let tabs = [
            (Left::Files, Icon::Folder, "Files"),
            (Left::Search, Icon::Search, "Search"),
            (Left::Tags, Icon::Tag, "Tags"),
            (Left::Marks, Icon::Bookmark, "Bookmarks"),
        ];
        if let Some(k) = w::segmented(ui, &t, l, &tabs, false) {
            self.left = Some(k);
            self.last_left = k;
            self.search_focus = k == Left::Search;
        }
        ui.add_space(6.0);
        anim::enter(ui, Id::unique("sidebar-enter"), l as u64);
        match l {
            Left::Files => self.files_ui(ui),
            Left::Search => self.search_ui(ui),
            Left::Tags => {
                let tags = self.vault.as_ref().unwrap().tags();
                if tags.is_empty() {
                    w::note(ui, &t, "Type #tag in a note and it will appear here.");
                }
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for (tag, n) in tags {
                        let short = tag.rsplit('/').next().unwrap_or(&tag);
                        let o = RowOpts { depth: tag.matches('/').count(), icon: Some(Icon::Tag), detail: &n.to_string(), ..Default::default() };
                        if row(ui, &t, short, o).clicked() {
                            self.jobs.push(Job::Search(format!("tag:#{tag}")));
                        }
                    }
                });
            }
            Left::Marks => {
                if self.settings.bookmarks.is_empty() {
                    w::note(ui, &t, "Right-click a note and choose Add Bookmark to keep it here.");
                }
                ui.spacing_mut().item_spacing.y = 1.0;
                for b in self.settings.bookmarks.clone() {
                    let r = row(ui, &t, title(&b), RowOpts { icon: Some(kind_icon(&b)), ..Default::default() });
                    if r.clicked() {
                        self.jobs.push(Job::Open(b.clone(), How::Here, None));
                    }
                    r.context_menu(|ui| {
                        if ui.button("Remove Bookmark").clicked() {
                            self.jobs.push(Job::Bookmark(b.clone()));
                        }
                    });
                }
            }
        }
    }

    fn files_ui(&mut self, ui: &mut Ui) {
        let t = self.theme.clone();
        ui.horizontal(|ui| {
            let v = self.vault.as_ref().unwrap();
            let name = v.root.file_name().and_then(|n| n.to_str()).unwrap_or("Vault").to_string();
            ui.add_space(6.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if icon_button_enabled(ui, &t, Icon::Collapse, "Collapse All Folders", false, !self.expanded.is_empty()).clicked() {
                    self.expanded.clear();
                }
                if icon_button(ui, &t, Icon::FolderPlus, "New Folder", false).clicked() {
                    self.jobs.push(Job::Cmd("new-folder"));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(name).font(theme::bold(13.0))).truncate().selectable(false));
                });
            });
        });
        let v = self.vault.as_ref().unwrap();
        // Visible rows flattened, so only those that fit are drawn.
        let mut kids: HashMap<&str, (Vec<&str>, Vec<&str>)> = HashMap::new();
        for f in &v.folders {
            kids.entry(parent(f)).or_default().0.push(f);
        }
        for f in v.files.keys() {
            kids.entry(parent(f)).or_default().1.push(f);
        }
        // Path, depth, is folder, and how unfolded its parents are.
        let mut rows: Vec<(String, usize, bool, f32)> = vec![];
        let mut stack: Vec<(&str, usize, bool, f32)> = vec![];
        let push = |stack: &mut Vec<_>, dir: &str, d: usize, k: f32| {
            if let Some((a, b)) = kids.get(dir) {
                let (mut a, mut b) = (a.clone(), b.clone());
                a.sort_by_key(|p| core::fold(p));
                b.sort_by_key(|p| core::fold(p));
                stack.extend(b.into_iter().rev().map(|p| (p, d, false, k)));
                stack.extend(a.into_iter().rev().map(|p| (p, d, true, k)));
            }
        };
        push(&mut stack, "", 0, 1.0);
        while let Some((p, d, dir, k)) = stack.pop() {
            rows.push((p.to_string(), d, dir, k));
            if dir {
                let open = anim::ease(ui.ctx(), Id::unique(("unfold", p)), self.expanded.contains(p), 0.2);
                if open > 0.0 {
                    push(&mut stack, p, d + 1, k * open);
                }
            }
        }
        if rows.is_empty() {
            w::note(ui, &t, "This vault is empty. Press Ctrl+N to write your first note.");
        }
        let cur = self.current_path();
        ui.spacing_mut().item_spacing.y = 1.0;
        let area = ui.available_rect_before_wrap();
        let mut dropped = false;
        const PITCH: f32 = 29.0;
        ScrollArea::vertical().auto_shrink(false).show_viewport(ui, |ui, view| {
            let top = ui.min_rect().left_top();
            let width = ui.available_width();
            ui.set_height(rows.iter().map(|r| r.3 * PITCH).sum());
            let clip = ui.clip_rect();
            let mut y = 0.0;
            for (p, d, dir, k) in &rows {
                let (from, h) = (y, k * PITCH);
                y += h;
                if y < view.top() || from > view.bottom() {
                    continue;
                }
                // Folding rows slide under the one above.
                let slot = Rect::from_min_size(top + vec2(0.0, from), vec2(width, h));
                let place = Rect::from_min_size(slot.left_bottom() - vec2(0.0, PITCH), vec2(width, PITCH - 1.0));
                let ui = &mut ui.new_child(egui::UiBuilder::new().id_salt(p).max_rect(place));
                ui.set_clip_rect(clip.intersect(slot));
                ui.multiply_opacity(*k);
                let open = self.expanded.contains(p);
                let name = if *dir { file_name(p) } else { title(p) };
                let r = row(ui, &t, name, RowOpts {
                    depth: *d,
                    selected: cur.as_ref() == Some(p),
                    icon: Some(match (*dir, open) {
                        (true, true) => Icon::FolderOpen,
                        (true, false) => Icon::Folder,
                        _ => kind_icon(p),
                    }),
                    open: dir.then_some(open),
                    ..Default::default()
                });
                r.dnd_set_drag_payload(p.clone());
                if r.dragged() {
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                }
                if r.clicked() || r.middle_clicked() {
                    if *dir {
                        if !self.expanded.remove(p) {
                            self.expanded.insert(p.clone());
                        }
                    } else if kind(p) == Kind::Other {
                        self.jobs.push(Job::Follow { from: String::new(), dest: Dest::Note(p.clone(), None), new: false });
                    } else {
                        let new = r.middle_clicked() || ui.input(|i| i.modifiers.command);
                        self.jobs.push(Job::Open(p.clone(), if new { How::Tab } else { How::Here }, None));
                    }
                }
                let target = if *dir { p.as_str() } else { parent(p) };
                if r.dnd_hover_payload::<String>().is_some() {
                    ui.painter().rect_stroke(r.rect, 7.0, Stroke::new(1.5, t.accent), StrokeKind::Inside);
                }
                if let Some(src) = r.dnd_release_payload::<String>() {
                    dropped = true;
                    if parent(&src) != target && *src != *p {
                        self.jobs.push(Job::Rename(src.to_string(), join(target, file_name(&src))));
                    }
                }
                r.context_menu(|ui| {
                    if *dir {
                        for (n, e) in [("New Note", "md"), ("New Canvas", "canvas"), ("New Folder…", "new-folder")] {
                            if ui.button(n).clicked() {
                                self.expanded.insert(p.clone());
                                self.jobs.push(Job::NewIn(p.clone(), e));
                            }
                        }
                    } else {
                        if ui.button("Open in New Tab").clicked() {
                            self.jobs.push(Job::Open(p.clone(), How::Tab, None));
                        }
                        if ui.button("Open to the Side").clicked() {
                            self.jobs.push(Job::Open(p.clone(), How::Split, None));
                        }
                        let has = self.settings.bookmarks.contains(p);
                        if ui.button(if has { "Remove Bookmark" } else { "Add Bookmark" }).clicked() {
                            self.jobs.push(Job::Bookmark(p.clone()));
                        }
                    }
                    ui.separator();
                    if ui.button("Rename or Move…").clicked() {
                        self.jobs.push(Job::Dialog(Dialog::Rename(p.clone())));
                    }
                    if ui.button(RichText::new("Delete…").color(t.danger)).clicked() {
                        self.jobs.push(Job::Dialog(Dialog::Delete(p.clone())));
                    }
                });
            }
        });
        // Dropping on the empty area moves to the root.
        if !dropped
            && ui.input(|i| i.pointer.any_released())
            && ui.rect_contains_pointer(area)
            && let Some(src) = egui::DragAndDrop::take_payload::<String>(ui.ctx())
            && !parent(&src).is_empty()
        {
            self.jobs.push(Job::Rename(src.to_string(), file_name(&src).to_string()));
        }
    }

    fn search_ui(&mut self, ui: &mut Ui) {
        let t = self.theme.clone();
        let r = ui.add(TextEdit::singleline(&mut self.search).hint_text("Search in all notes").margin(Margin::symmetric(10, 7)).desired_width(f32::INFINITY));
        if std::mem::take(&mut self.search_focus) {
            r.request_focus();
        }
        if self.search.trim().is_empty() {
            ui.add_space(4.0);
            w::caption(ui, &t, "Narrow your search");
            for (a, b) in [
                ("\"exact phrase\"", "Exact phrase"),
                ("-word", "Exclude"),
                ("one OR two", "Either"),
                ("file:  path:", "Name or path"),
                ("tag:#work", "Tag"),
                ("line:(a b)", "Same line"),
                ("task-todo:", "Open tasks"),
                ("task-done:", "Done tasks"),
                ("[status:active]", "Property"),
                ("/regex/", "Pattern"),
            ] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(a).monospace().size(12.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| w::note(ui, &t, b));
                });
            }
        }
        let v = self.vault.as_ref().unwrap();
        let key = (v.rev, self.search.trim().to_string());
        if key != self.hits_key {
            self.hits = Query::parse(&key.1).map(|q| if q.is_empty() { vec![] } else { q.run(v, 300) });
            self.hits_key = key;
        }
        match &self.hits {
            Err(e) => {
                ui.label(RichText::new(e).color(t.danger));
            }
            Ok(h) => {
                if h.is_empty() {
                    if !self.search.trim().is_empty() {
                        w::note(ui, &t, "No results. Try fewer words.");
                    }
                    return;
                }
                w::caption(ui, &t, &if h.len() == 1 { "1 note".into() } else { format!("{} notes", h.len()) });
                let mut go = None;
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for h in h {
                        ui.push_id(&h.path, |ui| {
                            let n = if h.count > 0 { h.count.to_string() } else { String::new() };
                            let o = RowOpts { icon: Some(kind_icon(&h.path)), detail: &n, ..Default::default() };
                            if row(ui, &t, title(&h.path), o).on_hover_text(&h.path).clicked() {
                                go = Some((h.path.clone(), None));
                            }
                            for (i, l) in &h.lines {
                                if w::excerpt(ui, &t, l).clicked() {
                                    go = Some((h.path.clone(), Some(*i)));
                                }
                            }
                        });
                    }
                });
                if let Some((p, l)) = go {
                    self.jobs.push(Job::Open(p, How::Here, l));
                }
            }
        }
    }

    // --- Inspector ---

    fn right_ui(&mut self, ui: &mut Ui, r: Right) {
        let t = self.theme.clone();
        let tabs = [(Right::Links, Icon::Link, "Links"), (Right::Outline, Icon::Outline, "Outline"), (Right::Props, Icon::Info, "Info")];
        if let Some(k) = w::segmented(ui, &t, r, &tabs, true) {
            self.right = Some(k);
            self.last_right = k;
        }
        ui.add_space(6.0);
        anim::enter(ui, Id::unique("inspector-enter"), r as u64);
        let Some(p) = self.current_path().filter(|p| self.vault.as_ref().unwrap().files.contains_key(p)) else {
            w::note(ui, &t, "Open a note to see its links, outline and properties.");
            return;
        };
        match r {
            Right::Links => self.links_ui(ui, &p),
            Right::Outline => {
                let text = self.text(&p).cloned().unwrap_or_default();
                let hs = parse::parse(&text).headings;
                if hs.is_empty() {
                    w::note(ui, &t, "Start a line with # to add a heading.");
                }
                let top = hs.iter().map(|h| h.level).min().unwrap_or(1);
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for (i, h) in hs.iter().enumerate() {
                        ui.push_id(i, |ui| {
                            if row(ui, &t, &h.text, RowOpts { depth: (h.level - top) as usize, ..Default::default() }).clicked()
                                && let Some(tab) = self.cur_mut()
                            {
                                tab.goto = Some(h.line);
                            }
                        });
                    }
                });
            }
            Right::Props => {
                if kind(&p) == Kind::Note {
                    w::caption(ui, &t, "Properties");
                    self.props_ui(ui, &p);
                    ui.add_space(10.0);
                }
                w::caption(ui, &t, "Details");
                let (words, chars, tasks) = self.counts(ui, &p);
                w::card(ui, &t, |ui| {
                    let mut line = |a: &str, b: String| w::setting(ui, a, |ui| w::note(ui, &t, &b));
                    line("Location", if parent(&p).is_empty() { "Vault root".into() } else { parent(&p).into() });
                    if kind(&p) == Kind::Note {
                        line("Words", words.to_string());
                        line("Characters", chars.to_string());
                        if tasks.1 > 0 {
                            line("Tasks done", format!("{} of {}", tasks.0, tasks.1));
                        }
                    }
                });
            }
        }
    }

    fn links_ui(&mut self, ui: &mut Ui, p: &str) {
        let t = self.theme.clone();
        let v = self.vault.as_ref().unwrap();
        // The signature element: this note's place in the vault, always live.
        let fill = if t.dark || t.glass { t.bg } else { t.float };
        Frame::new().fill(fill).stroke(Stroke::new(1.0, t.border)).corner_radius(12).show(ui, |ui| {
            let size = vec2(ui.available_width(), 184.0);
            let r = ui.allocate_ui(size, |ui| {
                ui.set_min_size(size);
                self.local.ui(ui, v, &t, Some(p))
            });
            if let Some((n, new)) = r.inner {
                self.jobs.push(Job::Follow { from: p.into(), dest: Dest::Note(n, None), new });
            }
        });
        ui.horizontal(|ui| {
            w::note(ui, &t, "Steps away");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for d in (1..=3).rev() {
                    if ui.selectable_label(self.local.depth == d, d.to_string()).clicked() {
                        self.local.depth = d;
                    }
                }
            });
        });
        let back = v.backlinks(p);
        let out: Vec<(String, bool)> = {
            let mut seen = HashSet::new();
            v.files[p]
                .meta
                .links
                .iter()
                .map(|l| v.resolve(&l.target, p).map_or((l.target.clone(), false), |r| (r, true)))
                .filter(|x| x.0 != p && seen.insert(x.0.clone()))
                .collect()
        };
        let head = |s: &str, n: Option<usize>| {
            RichText::new(n.map_or(s.to_string(), |n| format!("{s}  {n}"))).font(theme::medium(12.5)).color(t.muted)
        };
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            egui::CollapsingHeader::new(head("Linked from", Some(back.len()))).id_salt("back").icon(w::disclosure).default_open(true).show_unindented(ui, |ui| {
                if back.is_empty() {
                    w::note(ui, &t, "No notes link here yet.");
                }
                for (i, m) in back.iter().enumerate() {
                    ui.push_id(i, |ui| {
                        if i == 0 || back[i - 1].path != m.path {
                            let o = RowOpts { icon: Some(kind_icon(&m.path)), height: 28.0, ..Default::default() };
                            if row(ui, &t, title(&m.path), o).clicked() {
                                self.jobs.push(Job::Open(m.path.clone(), How::Here, None));
                            }
                        }
                        if w::excerpt(ui, &t, &m.text).clicked() {
                            self.jobs.push(Job::Open(m.path.clone(), How::Here, Some(m.line)));
                        }
                    });
                }
            });
            ui.add_space(8.0);
            egui::CollapsingHeader::new(head("Links to", Some(out.len()))).id_salt("out").icon(w::disclosure).default_open(true).show_unindented(ui, |ui| {
                for (n, ok) in &out {
                    let o = RowOpts { icon: Some(if *ok { kind_icon(n) } else { Icon::Plus }), height: 28.0, detail: if *ok { "" } else { "Create" }, ..Default::default() };
                    if row(ui, &t, title(n), o).clicked() {
                        self.jobs.push(Job::Follow { from: p.into(), dest: Dest::Note(n.clone(), None), new: false });
                    }
                }
            });
            ui.add_space(8.0);
            egui::CollapsingHeader::new(head("Unlinked mentions", None)).id_salt("unlinked").icon(w::disclosure).show_unindented(ui, |ui| {
                // Scans the whole vault: only while the section is open.
                if (self.unlinked.0, self.unlinked.1.as_str()) != (v.rev, p) {
                    self.unlinked = (v.rev, p.into(), v.unlinked(p));
                }
                if self.unlinked.2.is_empty() {
                    w::note(ui, &t, "No other mentions of this note.");
                }
                for (i, m) in self.unlinked.2.iter().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(title(&m.path)).font(theme::medium(13.0)));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("Link").clicked() {
                                    self.jobs.push(Job::LinkMention(m.clone(), p.into()));
                                }
                            });
                        });
                        if w::excerpt(ui, &t, &m.text).clicked() {
                            self.jobs.push(Job::Open(m.path.clone(), How::Here, Some(m.line)));
                        }
                    });
                }
            });
        });
    }

    fn counts(&mut self, ui: &Ui, p: &str) -> (usize, usize, (usize, usize)) {
        let Some(text) = self.text(p) else { return Default::default() };
        let id = Id::unique(("counts", egui::util::hash(&text)));
        if let Some(c) = ui.data(|d| d.get_temp(id)) {
            return c;
        }
        let m = parse::parse(text);
        let c = (m.words, text.chars().count(), m.tasks);
        ui.data_mut(|d| {
            d.remove_by_type::<(usize, usize, (usize, usize))>();
            d.insert_temp(id, c);
        });
        c
    }

    // --- Content ---

    fn tabs_ui(&mut self, ui: &mut Ui, pi: usize) -> Option<usize> {
        let t = self.theme.clone();
        let mut close = None;
        let mut sel = None;
        ScrollArea::horizontal().id_salt(("tabs", pi)).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let pane = &self.panes[pi];
                let origin = ui.cursor().min;
                let under = ui.painter().add(egui::Shape::Noop);
                let mut active = None;
                for (i, tab) in pane.tabs.iter().enumerate() {
                    let on = i == pane.active;
                    let dirty = self.docs.get(&tab.path).is_some_and(|d| d.text != d.saved);
                    let font = if on { theme::medium(13.0) } else { FontId::proportional(13.0) };
                    let mut job = egui::text::LayoutJob::simple_singleline(title(&tab.path).into(), font, if on { t.text } else { t.muted });
                    job.wrap = egui::text::TextWrapping::truncate_at_width(170.0);
                    let g = ui.painter().layout_job(job);
                    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 58.0, 30.0), Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, format!("Tab {}", title(&tab.path))));
                    let hot = ui.rect_contains_pointer(r);
                    let k = anim::ease(ui.ctx(), resp.id.with("hot"), hot && !on, 0.12);
                    if on {
                        active = Some(r);
                    } else if k > 0.0 {
                        ui.painter().rect_filled(r, 15.0, t.raised.gamma_multiply(0.55 * k));
                    }
                    if resp.has_focus() {
                        ui.painter().rect_stroke(r, 15.0, Stroke::new(2.0, t.accent), StrokeKind::Inside);
                    }
                    icons::paint(ui.painter(), icons::square(r.left_center() + vec2(17.0, 0.0), 16.0), kind_icon(&tab.path), if on { t.accent } else { t.muted });
                    ui.painter().galley(pos2(r.left() + 29.0, r.center().y - g.size().y / 2.0), g, t.text);
                    let cr = icons::square(r.right_center() - vec2(14.0, 0.0), 20.0);
                    let x = ui.interact(cr, ui.scope_id().with(("close", tab.id)), Sense::click());
                    x.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Close {}", title(&tab.path))));
                    let near = anim::ease(ui.ctx(), x.id.with("hot"), x.hovered(), 0.12);
                    if near > 0.0 {
                        ui.painter().rect_filled(cr, 10.0, t.border.gamma_multiply(near));
                    }
                    if dirty && !hot {
                        ui.painter().circle_filled(cr.center(), 3.0, t.muted);
                    } else if on || hot {
                        icons::paint(ui.painter(), icons::square(cr.center(), 14.0), Icon::Close, t.muted.lerp_to_gamma(t.text, near));
                    }
                    if x.clicked() || resp.middle_clicked() {
                        close = Some(i);
                    } else if resp.on_hover_text(&tab.path).clicked() {
                        sel = Some(i);
                    }
                }
                if let Some(r) = active {
                    // One highlight glides from tab to tab.
                    let to = [r.left() - origin.x, r.width()];
                    let [x, width] = anim::glide(ui.ctx(), ui.scope_id().with("active"), to, 0.3);
                    let r = Rect::from_min_size(pos2(origin.x + x, r.top()), vec2(width, r.height()));
                    let k = if pi == self.focus { 1.0 } else { 0.55 };
                    ui.painter().set(under, egui::epaint::RectShape::filled(r, 15.0, t.raised.gamma_multiply(k)));
                }
                if w::add_button(ui, &t, "Open Note in This Pane").clicked() {
                    self.focus = pi;
                    self.jobs.push(Job::Cmd("open"));
                }
            });
        });
        if let Some(i) = sel {
            self.panes[pi].active = i;
            self.focus = pi;
        }
        close
    }

    fn pane_ui(&mut self, ui: &mut Ui, pi: usize) {
        let t = self.theme.clone();
        if ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(ui.max_rect()) {
            self.focus = pi;
        }
        let close = if self.zen || self.panes[pi].tabs.is_empty() { None } else { self.tabs_ui(ui, pi) };
        let pane = &self.panes[pi];
        let Some(tab) = pane.tabs.get(pane.active) else {
            self.empty(ui);
            return;
        };
        let (path, id, reading) = (tab.path.clone(), tab.id, tab.reading);
        ui.push_id(("content", id), |ui| {
            anim::enter(ui, Id::unique(("pane", pi)), egui::util::hash((id, &path, reading)));
            let exists = self.vault.as_ref().unwrap().files.contains_key(&path) || self.docs.contains_key(&path);
            if path == GRAPH {
                let v = self.vault.as_ref().unwrap();
                if let Some((n, new)) = self.graph.ui(ui, v, &t, None) {
                    self.jobs.push(Job::Follow { from: String::new(), dest: Dest::Note(n, None), new: !new });
                }
            } else if !exists {
                w::note(ui, &t, &format!("“{path}” was moved or deleted."));
            } else {
                match kind(&path) {
                    Kind::Note if reading => self.read_ui(ui, pi, &path),
                    Kind::Note => self.edit_ui(ui, pi, &path),
                    Kind::Canvas => self.canvas_ui(ui, &path),
                    Kind::Image => {
                        let img = reader::image(self.vault.as_ref().unwrap(), &path);
                        ui.centered_and_justified(|ui| ui.add(img.shrink_to_fit().corner_radius(8)));
                    }
                    Kind::Other => w::note(ui, &t, "This type of file opens in another app."),
                }
            }
        });
        if kind(&path) == Kind::Note && pi == self.focus && !self.zen {
            let (words, chars, _) = self.counts(ui, &path);
            let s = format!("{words} {}   {chars} {}", if words == 1 { "word" } else { "words" }, if chars == 1 { "character" } else { "characters" });
            let g = ui.painter().layout_no_wrap(s, FontId::proportional(11.5), t.text);
            let r = Rect::from_min_max(ui.max_rect().right_bottom() - g.size() - vec2(22.0, 10.0), ui.max_rect().right_bottom());
            let sh = egui::Shadow { offset: [0, 2], blur: 8, spread: 0, color: Color32::from_black_alpha(28) };
            ui.painter().add(glass::floating(&t, r, 12, sh, 1.0));
            ui.painter().galley(r.center() - g.size() / 2.0, g, t.text);
        }
        if let Some(i) = close {
            self.close_tab(pi, i);
        }
    }

    fn empty(&mut self, ui: &mut Ui) {
        let t = self.theme.clone();
        ui.add_space((ui.available_height() * 0.5 - 130.0).max(10.0));
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("What’s on your mind?").font(theme::bold(24.0)));
            w::note(ui, &t, "Start a note, or pick up where you left off.");
            ui.add_space(14.0);
            ui.allocate_ui(vec2(320.0, 0.0), |ui| {
                ui.set_width(320.0);
                for (n, c) in [("New Note", "new-note"), ("Open Note", "open"), ("Today’s Note", "daily"), ("Graph", "graph")] {
                    let key = self.key_for(c);
                    let o = RowOpts { icon: Some(cmd_icon(c)), detail: &key, height: 36.0, ..Default::default() };
                    if row(ui, &t, n, o).clicked() {
                        self.jobs.push(Job::Cmd(c));
                    }
                }
            });
        });
    }

    /// Find bar. Returns matches as byte ranges.
    pub(super) fn find_ui(&mut self, ui: &mut Ui, text: &mut String, select: &mut Option<Range<usize>>) -> Vec<Range<usize>> {
        let t = self.theme.clone();
        let f = &mut self.find;
        let search = |text: &str, f: &Find| -> Vec<Range<usize>> {
            if f.query.is_empty() {
                return vec![];
            }
            regex::RegexBuilder::new(&regex::escape(&f.query))
                .case_insensitive(!f.case)
                .build()
                .map(|r| r.find_iter(text).map(|m| m.range()).collect())
                .unwrap_or_default()
        };
        let mut hits = search(text, f);
        let mut go = 0i32;
        Frame::new().fill(t.panel).corner_radius(10).inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let r = ui.add(TextEdit::singleline(&mut f.query).hint_text("Find in note").margin(Margin::symmetric(8, 5)).desired_width(200.0));
                if std::mem::take(&mut f.focus) {
                    r.request_focus();
                }
                if r.changed() {
                    hits = search(text, f);
                    f.current = 0;
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    go = if ui.input(|i| i.modifiers.shift) { -1 } else { 1 };
                    r.request_focus();
                }
                let n = if hits.is_empty() { "No matches".to_string() } else { format!("{} of {}", f.current.min(hits.len() - 1) + 1, hits.len()) };
                if !f.query.is_empty() {
                    w::note(ui, &t, &n);
                }
                if icon_button(ui, &t, Icon::ChevronLeft, "Previous Match", false).clicked() {
                    go = -1;
                }
                if icon_button(ui, &t, Icon::ChevronRight, "Next Match", false).clicked() {
                    go = 1;
                }
                if ui.selectable_label(f.case, "Aa").on_hover_text("Match Case").clicked() {
                    f.case = !f.case;
                    hits = search(text, f);
                }
                if icon_button(ui, &t, Icon::Close, "Close Find", false).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    f.open = false;
                }
            });
            if f.replace {
                ui.horizontal_wrapped(|ui| {
                    ui.add(TextEdit::singleline(&mut f.with).hint_text("Replace with").margin(Margin::symmetric(8, 5)).desired_width(200.0));
                    if ui.button("Replace").clicked() && !hits.is_empty() {
                        let r = hits[f.current.min(hits.len() - 1)].clone();
                        text.replace_range(r, &f.with);
                        hits = search(text, f);
                    }
                    if ui.button("Replace All").clicked() {
                        for r in hits.iter().rev() {
                            text.replace_range(r.clone(), &f.with);
                        }
                        hits = search(text, f);
                    }
                });
            }
        });
        if go != 0 && !hits.is_empty() {
            let n = hits.len() as i32;
            f.current = (f.current as i32 + go).rem_euclid(n) as usize;
            *select = Some(hits[f.current].clone());
        }
        hits
    }

    // --- Dialogs ---

    fn dialog_ui(&mut self, ctx: &egui::Context, round: u8) {
        let t = self.theme.clone();
        let shade = anim::ease(ctx, Id::unique("shade"), self.dialog.is_some(), 0.2);
        if shade > 0.0 {
            // On its own layer, so it neither scales with the dialog nor ends with it.
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, Id::unique("shade")));
            p.rect_filled(ctx.content_rect(), round, Color32::from_black_alpha((if t.dark { 110.0 } else { 50.0 } * shade) as u8));
        }
        let Some(d) = self.dialog.take() else { return };
        let first = std::mem::take(&mut self.dlg_new);
        if first {
            self.dlg_at = ctx.input(|i| i.time);
            self.recording = None;
            self.key_note.clear();
        }
        let mut keep = true;
        let list = matches!(d, Dialog::Palette | Dialog::Switcher | Dialog::Templates);
        let id = Id::unique("dialog");
        let screen = ctx.content_rect();
        let mut area = egui::Modal::default_area(id);
        if list {
            area = area.anchor(Align2::CENTER_TOP, vec2(0.0, (screen.height() * 0.14).round()));
        }
        let modal = egui::Modal::new(id).area(area).frame(Frame::NONE).backdrop_color(Color32::TRANSPARENT).show(ctx, |ui| glass::float_frame(ui, &t, 20, Margin::same(if list { 10 } else { 20 }), |ui| match &d {
            Dialog::Palette | Dialog::Switcher | Dialog::Templates => {
                ui.set_width(580.0_f32.min(screen.width() - 60.0));
                keep &= !self.list_dialog(ui, &d, first, &t);
            }
            Dialog::Rename(p) => {
                keep &= !self.name_dialog(ui, &t, first, "Rename or Move", "Use / to choose a folder. Links to this note update automatically.", "Rename", |a, n| {
                    let to = if kind(p) == Kind::Note { format!("{n}.md") } else { n };
                    a.jobs.push(Job::Rename(p.clone(), to));
                });
            }
            Dialog::Folder(p) => {
                keep &= !self.name_dialog(ui, &t, first, "New Folder", "Choose a name for the folder.", "Create", |a, n| {
                    let r = a.vault.as_mut().map(|v| v.create_folder(&join(p, &n)));
                    if let Some(r) = r {
                        a.check(r);
                    }
                });
            }
            Dialog::Delete(p) => {
                ui.set_width(360.0);
                ui.label(RichText::new(format!("Move “{}” to Trash?", title(p))).font(theme::bold(16.0)));
                let pre = format!("{p}/");
                let n = self.vault.as_ref().map_or(0, |v| v.files.keys().filter(|k| k.starts_with(&pre)).count());
                let s = match n {
                    0 => "You can restore it from the system Trash.".to_string(),
                    1 => "This folder contains 1 file. You can restore it from the system Trash.".to_string(),
                    n => format!("This folder contains {n} files. You can restore them from the system Trash."),
                };
                w::note(ui, &t, &s);
                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if w::destructive(ui, &t, "Move to Trash").clicked() {
                        self.jobs.push(Job::Delete(p.clone()));
                        keep = false;
                    }
                    keep &= !w::plain(ui, "Cancel").clicked();
                });
            }
            Dialog::History(p) => keep &= !self.history_dialog(ui, &t, p),
            Dialog::Themes => {
                ui.set_width(720.0_f32.min(screen.width() - 60.0));
                keep &= !self.themes_ui(ui, &t, first);
            }
            Dialog::Settings => {
                ui.set_width(560.0_f32.min(screen.width() - 60.0));
                keep &= !self.settings_ui(ui, &t);
            }
        }));
        // Grows into place from slightly smaller, around its own centre.
        let k = anim::since(ctx, self.dlg_at, 0.24);
        if k < 1.0 {
            let s = 0.94 + 0.06 * k;
            let c = modal.response.rect.center().to_vec2();
            ctx.transform_layer_shapes(modal.response.layer_id, egui::emath::TSTransform::new(c * (1.0 - s) + vec2(0.0, 10.0 * (1.0 - k)), s));
        }
        if keep && !modal.should_close() {
            // A job may have opened another dialog; don't replace it.
            if self.dialog.is_none() {
                self.dialog = Some(d);
            }
        } else if matches!(d, Dialog::Settings) {
            self.save_settings();
        } else if let Some(t) = self.cur().filter(|t| !t.reading) {
            let id = Self::editor_id(t);
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }

    /// Single-field dialog. Returns true when it should close.
    fn name_dialog(&mut self, ui: &mut Ui, t: &Theme, first: bool, head: &str, help: &str, ok: &str, done: impl FnOnce(&mut Self, String)) -> bool {
        ui.set_width(380.0);
        ui.label(RichText::new(head).font(theme::bold(16.0)));
        w::note(ui, t, help);
        ui.add_space(4.0);
        let r = ui.add(TextEdit::singleline(&mut self.dlg_text).hint_text("Name").margin(Margin::symmetric(10, 8)).desired_width(f32::INFINITY));
        if first {
            r.request_focus();
        }
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        ui.add_space(10.0);
        let mut close = false;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if w::primary(ui, t, ok).clicked() || enter {
                let n = safe_name(&self.dlg_text);
                if !n.is_empty() {
                    done(self, n);
                    close = true;
                }
            }
            close |= w::plain(ui, "Cancel").clicked();
        });
        close
    }

    fn history_dialog(&mut self, ui: &mut Ui, t: &Theme, p: &str) -> bool {
        ui.set_width(660.0);
        ui.label(RichText::new(format!("Versions of “{}”", title(p))).font(theme::bold(16.0)));
        let snaps = self.vault.as_ref().map(|v| v.snapshots(p)).unwrap_or_default();
        if snaps.is_empty() {
            w::note(ui, t, "No versions yet. One is kept every five minutes while you edit.");
        }
        let old = snaps.get(self.dlg_sel).and_then(|s| std::fs::read_to_string(&s.1).ok());
        ui.horizontal_top(|ui| {
            ScrollArea::vertical().id_salt("versions").max_height(340.0).show(ui, |ui| {
                ui.set_width(190.0);
                ui.spacing_mut().item_spacing.y = 1.0;
                for (i, (ts, _)) in snaps.iter().enumerate() {
                    let d = chrono::DateTime::from_timestamp(*ts as i64, 0).unwrap_or_default().with_timezone(&Local);
                    let s = template::format_date(&d, "MMM D, YYYY, HH:mm");
                    if row(ui, t, &s, RowOpts { selected: i == self.dlg_sel, ..Default::default() }).clicked() {
                        self.dlg_sel = i;
                    }
                }
            });
            if let Some(old) = &old {
                w::card(ui, t, |ui| {
                    ScrollArea::vertical().id_salt("text").max_height(320.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(old).monospace().size(12.0));
                    });
                });
            }
        });
        ui.add_space(10.0);
        let mut close = false;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(old) = old
                && w::primary(ui, t, "Restore This Version").clicked()
            {
                // The current version is kept in the history too.
                let now = self.text(p).cloned().unwrap_or_default();
                let r = self.vault.as_ref().unwrap().snapshot(p, &now, 0);
                if self.check(r).is_some() {
                    self.jobs.push(Job::Text(p.into(), old));
                }
                close = true;
            }
            close |= w::plain(ui, "Done").clicked();
        });
        close
    }

    /// Filterable lists. Returns true when it should close.
    fn list_dialog(&mut self, ui: &mut Ui, d: &Dialog, first: bool, t: &Theme) -> bool {
        let hint = match d {
            Dialog::Palette => "Type a command",
            Dialog::Switcher => "Find a note, or name a new one",
            _ => "Choose a template",
        };
        let n = |k: Key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let (down, up) = (n(Key::ArrowDown), n(Key::ArrowUp));
        let r = ui
            .horizontal(|ui| {
                let (b, _) = ui.allocate_exact_size(vec2(30.0, 40.0), Sense::hover());
                let icon = if matches!(d, Dialog::Palette) { Icon::Command } else { Icon::Search };
                icons::paint(ui.painter(), icons::square(b.center() + vec2(2.0, 0.0), 20.0), icon, t.muted);
                ui.add(
                    TextEdit::singleline(&mut self.dlg_text)
                        .hint_text(hint)
                        .frame(Frame::NONE)
                        .desired_width(f32::INFINITY)
                        .align(Align2::LEFT_CENTER)
                        .font(FontId::proportional(18.0)),
                )
            })
            .inner;
        ui.separator();
        if first {
            r.request_focus();
        }
        if r.changed() {
            self.dlg_sel = 0;
        }
        let q = self.dlg_text.trim().to_string();
        // (score, text, detail, value)
        let mut items: Vec<(i32, String, String, String)> = vec![];
        match d {
            Dialog::Palette => {
                for (id, name, _) in COMMANDS.iter().filter(|c| c.0 != "palette") {
                    if let Some(s) = fuzzy(&q, name) {
                        items.push((s, name.to_string(), self.key_for(id), id.to_string()));
                    }
                }
            }
            Dialog::Switcher => {
                let v = self.vault.as_ref().unwrap();
                for (p, f) in v.files.iter().filter(|(_, f)| f.kind != Kind::Other) {
                    let mut names = vec![title(p).to_string()];
                    names.extend(f.meta.aliases.iter().cloned());
                    let best = names.iter().filter_map(|n| fuzzy(&q, n)).max().or_else(|| fuzzy(&q, p).map(|s| s - 40));
                    if let Some(s) = best {
                        let rec = self.recent.iter().position(|r| r == p).map_or(0, |i| 50 - i as i32);
                        items.push((s + if q.is_empty() { rec } else { rec / 10 }, title(p).into(), parent(p).into(), p.clone()));
                    }
                }
            }
            _ => {
                let pre = format!("{}/", self.settings.templates.trim_matches('/'));
                let v = self.vault.as_ref().unwrap();
                for p in v.files.keys().filter(|p| p.starts_with(&pre) && kind(p) == Kind::Note) {
                    if let Some(s) = fuzzy(&q, stem(p)) {
                        items.push((s, stem(p).into(), String::new(), p.clone()));
                    }
                }
                if items.is_empty() {
                    w::note(ui, t, &format!("Add notes to the “{}” folder to use them as templates.", self.settings.templates));
                }
            }
        }
        if !matches!(d, Dialog::Palette) || !q.is_empty() {
            items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        }
        items.truncate(100);
        let name = safe_name(&q);
        if matches!(d, Dialog::Switcher) && !name.is_empty() && !items.iter().any(|i| core::fold(&i.1) == core::fold(&q)) {
            items.push((0, format!("Create “{name}”"), String::new(), String::new()));
        }
        if !items.is_empty() {
            let n = items.len();
            self.dlg_sel = (self.dlg_sel + down as usize + if up { n - 1 } else { 0 }) % n;
        }
        let mut pick = None;
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            pick = Some(self.dlg_sel);
        }
        ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for (i, it) in items.iter().enumerate() {
                let icon = match d {
                    Dialog::Palette => cmd_icon(&it.3),
                    _ if it.3.is_empty() => Icon::Plus,
                    _ => kind_icon(&it.3),
                };
                let o = RowOpts { selected: i == self.dlg_sel, icon: Some(icon), detail: &it.2, height: 36.0, ..Default::default() };
                let r = ui.push_id(i, |ui| row(ui, t, &it.1, o)).inner;
                if i == self.dlg_sel && (down || up) {
                    r.scroll_to_me(None);
                }
                if r.clicked() {
                    pick = Some(i);
                }
            }
        });
        let Some(it) = pick.and_then(|i| items.get(i)) else { return false };
        let how = if ui.input(|i| i.modifiers.command) { How::Tab } else { How::Here };
        match d {
            Dialog::Palette => self.jobs.push(Job::Cmd(COMMANDS.iter().find(|c| c.0 == it.3).unwrap().0)),
            Dialog::Switcher if it.3.is_empty() => {
                self.jobs.push(Job::Follow { from: String::new(), dest: Dest::Note(name, None), new: how == How::Tab });
            }
            Dialog::Switcher => self.jobs.push(Job::Open(it.3.clone(), how, None)),
            _ => {
                let title = self.current_path().map(|p| stem(&p).to_string()).unwrap_or_default();
                if let Some(s) = self.template_text(&it.3, &title) {
                    let ctx = ui.ctx().clone();
                    self.insert(&ctx, &s);
                }
            }
        }
        true
    }

    /// Browser of colour themes. Returns true when it should close.
    fn themes_ui(&mut self, ui: &mut Ui, t: &Theme, first: bool) -> bool {
        let catalog = palette::catalog();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Colour Themes").font(theme::bold(18.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| w::note(ui, t, "Included with the app. No connection needed."));
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let r = ui.add(TextEdit::singleline(&mut self.dlg_text).hint_text("Search by name or author").margin(Margin::symmetric(10, 7)).desired_width(ui.available_width() - 250.0));
            if first {
                r.request_focus();
            }
            if let Some(k) = w::segmented(ui, t, self.dlg_sel.min(2), &[(0, Icon::Brush, "All"), (1, Icon::Theme, "Dark"), (2, Icon::Tip, "Light")], true) {
                self.dlg_sel = k;
            }
        });
        let q = core::fold(self.dlg_text.trim());
        let want = self.dlg_sel;
        let show = |e: &&Entry| {
            (want != 1 || e.dark.is_some()) && (want != 2 || e.light.is_some()) && (q.is_empty() || core::fold(&e.name).contains(&q) || core::fold(&e.author).contains(&q))
        };
        // `None` is the app's own look.
        let items: Vec<Option<&Entry>> =
            q.is_empty().then_some(None).into_iter().chain(self.installed.0.iter().chain(catalog).filter(show).map(Some)).collect();
        if items.is_empty() {
            w::note(ui, t, "No themes match. Try a shorter name.");
        }
        let dark = match want {
            1 => true,
            2 => false,
            _ => t.dark,
        };
        let gap = 10.0;
        let cols = (((ui.available_width() + gap) / 180.0) as usize).max(1);
        let size = vec2(((ui.available_width() - 12.0 + gap) / cols as f32 - gap).floor(), 116.0);
        let mut pick = None;
        // The same height whatever the search finds, so the dialog never jumps.
        let height = (ui.ctx().content_rect().height() - 300.0).clamp(140.0, 420.0);
        let bottom = ui.cursor().top() + height;
        ScrollArea::vertical().id_salt(("themes", want, &q)).max_height(height).auto_shrink(false).show_rows(
            ui,
            size.y,
            items.len().div_ceil(cols),
            |ui, rows| {
                for row in rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for e in items.iter().skip(row * cols).take(cols) {
                            let Some(e) = e else {
                                let look = if dark { Theme::dark() } else { Theme::light() };
                                if w::theme_card(ui, t, &look, "Standard", "obsidianrust", self.settings.palette.is_empty(), size).clicked() {
                                    pick = Some((String::new(), None));
                                }
                                continue;
                            };
                            let Some(p) = e.get(dark).or(e.get(!dark)) else { continue };
                            let id = e.id();
                            let by = if e.local { "In this vault" } else { &e.author };
                            let r = ui.push_id(&id, |ui| w::theme_card(ui, t, &Theme::from_palette(p), &e.name, by, self.settings.palette == id, size)).inner;
                            let clicked = r.clicked();
                            r.on_hover_ui(|ui| {
                                let modes = match (&e.dark, &e.light) {
                                    (Some(_), Some(_)) => "Dark and light",
                                    (Some(_), None) => "Dark only",
                                    _ => "Light only",
                                };
                                ui.label(&e.name);
                                w::note(ui, t, &format!("By {}\n{modes}", if e.author.is_empty() { "unknown author" } else { &e.author }));
                                if !e.repo.is_empty() {
                                    w::note(ui, t, &format!("github.com/{}\n{} licence", e.repo, e.license));
                                }
                            });
                            if clicked {
                                // Follow the filter: a light sample should give a light window.
                                pick = Some((id, (want != 0).then_some(dark)));
                            }
                        }
                    });
                    ui.add_space(gap - ui.spacing().item_spacing.y);
                }
            },
        );
        ui.add_space((bottom - ui.cursor().top()).max(0.0));
        if !self.installed.1.is_empty() {
            w::note(ui, t, &format!("In this vault but without readable colours: {}", self.installed.1.join(", ")));
        }
        if let Some((id, mode)) = pick {
            if let Some(dark) = mode {
                self.settings.theme = if dark { "dark" } else { "light" }.into();
                self.apply_theme(ui.ctx());
            }
            self.set_palette(ui.ctx(), &id);
        }
        ui.add_space(8.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| w::primary(ui, t, "Done").clicked()).inner
    }

    /// Shortcut of one command: click it and press the new combination.
    fn shortcut_ui(&mut self, ui: &mut Ui, t: &Theme, id: &'static str, name: &str, def: &str) {
        let on = self.recording == Some(id);
        let keys = self.key_for(id);
        let r = w::key_field(ui, t, &keys, on, name, keys.is_empty() || shortcut(&keys).is_some());
        if on {
            // Tab and the arrows belong to the recording, not to focus navigation.
            let all = egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
            ui.memory_mut(|m| {
                m.request_focus(r.id);
                m.set_focus_lock_filter(r.id, all);
            });
            match ui.input_mut(record) {
                Some(Pressed::Refuse(why)) => self.key_note = why,
                Some(p) => {
                    self.recording = None;
                    self.key_note.clear();
                    match p {
                        Pressed::Set(k) => self.set_shortcut(id, &k),
                        Pressed::Clear => self.set_shortcut(id, ""),
                        _ => {}
                    }
                }
                None if r.clicked() || r.clicked_elsewhere() => self.recording = None,
                None => {}
            }
        } else if r.clicked() {
            self.recording = Some(id);
            self.key_note.clear();
        }
        if keys != def && !on && icon_button(ui, t, Icon::Reset, &format!("Restore Default ({})", if def.is_empty() { "None" } else { def }), false).clicked() {
            self.set_shortcut(id, def);
        }
    }

    /// Returns true when it should close.
    fn settings_ui(&mut self, ui: &mut Ui, t: &Theme) -> bool {
        let before = self.settings.clone();
        ui.label(RichText::new("Settings").font(theme::bold(18.0)));
        ui.add_space(6.0);
        let tabs = [(0, Icon::Sliders, "Appearance"), (1, Icon::Pencil, "Editor"), (2, Icon::Folder, "Files"), (3, Icon::Command, "Shortcuts")];
        if let Some(k) = w::segmented(ui, t, self.dlg_sel.min(3), &tabs, true) {
            self.dlg_sel = k;
            self.recording = None;
        }
        ui.add_space(8.0);
        let mut apply_font = false;
        let mut pick = None;
        let mut browse = false;
        if self.settings.glass && self.swatches.as_ref().is_none_or(|s| s.0 != t.dark) {
            let make = |g: &glass::GlassTheme| ui.ctx().load_texture(g.id, glass::swatch(g.id, t.dark), egui::TextureOptions::LINEAR);
            self.swatches = Some((t.dark, glass::THEMES.iter().map(make).collect()));
        }
        let swatches = self.swatches.as_ref().map_or(vec![], |s| s.1.clone());
        ScrollArea::vertical().max_height(400.0).min_scrolled_height(300.0).show(ui, |ui| {
            let root = self.vault.as_ref().map(|v| v.root.clone());
            let s = &mut self.settings;
            let field = |ui: &mut Ui, v: &mut String, hint: &str| {
                ui.add(TextEdit::singleline(v).hint_text(hint).margin(Margin::symmetric(8, 5)).desired_width(210.0))
            };
            match self.dlg_sel {
                0 => w::card(ui, t, |ui| {
                    w::setting(ui, "Theme", |ui| {
                        let nice = |n: &str| match n {
                            "system" => "Match System".to_string(),
                            "light" => "Light".into(),
                            "dark" => "Dark".into(),
                            n => n.into(),
                        };
                        egui::ComboBox::from_id_salt("theme").selected_text(nice(&s.theme)).show_ui(ui, |ui| {
                            for n in ["system", "light", "dark"].into_iter().map(String::from).chain(Theme::custom(root.as_deref())) {
                                ui.selectable_value(&mut s.theme, n.clone(), nice(&n));
                            }
                        });
                    });
                    if !s.glass {
                        ui.separator();
                        w::setting(ui, "Colour theme", |ui| {
                            if ui.button("Browse…").clicked() {
                                browse = true;
                            }
                            let name = s.palette.strip_prefix("vault:").unwrap_or(&s.palette);
                            w::note(ui, t, if name.is_empty() { "Standard" } else { name });
                        });
                    }
                    ui.separator();
                    w::setting(ui, "Glass", |ui| {
                        w::toggle(ui, t, &mut s.glass, "Glass");
                    });
                    if s.glass {
                        ui.separator();
                        w::setting(ui, "Glass theme", |_| {});
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            for (g, tex) in glass::THEMES.iter().zip(&swatches) {
                                if w::swatch(ui, t, g.name, tex.id(), g.id == "wallpaper", s.backdrop == g.id).clicked() {
                                    pick = Some(g);
                                }
                            }
                        });
                        ui.add_space(6.0);
                        ui.separator();
                        w::setting(ui, "Moving backdrop", |ui| {
                            w::toggle(ui, t, &mut s.drift, "Moving backdrop");
                        });
                    }
                    ui.separator();
                    w::setting(ui, "Animations", |ui| {
                        w::toggle(ui, t, &mut s.animations, "Animations");
                    });
                    ui.separator();
                    w::setting(ui, "Text size", |ui| {
                        ui.add(egui::Slider::new(&mut s.font_size, 10.0..=32.0).step_by(1.0).suffix(" pt"));
                    });
                    ui.separator();
                    w::setting(ui, "Line width", |ui| {
                        ui.add(egui::Slider::new(&mut s.line_width, 400.0..=1600.0).step_by(20.0));
                    });
                    ui.separator();
                    // fontconfig is slow: only look the font up once typing is finished.
                    w::setting(ui, "Font", |ui| apply_font = field(ui, &mut s.font, "Inter").lost_focus());
                    ui.separator();
                    w::setting(ui, "Use the system title bar", |ui| {
                        w::toggle(ui, t, &mut s.system_titlebar, "Use the system title bar");
                    });
                }),
                1 => w::card(ui, t, |ui| {
                    w::setting(ui, "Hide Markdown symbols while writing", |ui| {
                        w::toggle(ui, t, &mut s.live_preview, "Hide Markdown symbols while writing");
                    });
                    ui.separator();
                    w::setting(ui, "Open notes in reading view", |ui| {
                        w::toggle(ui, t, &mut s.open_reading, "Open notes in reading view");
                    });
                }),
                2 => w::card(ui, t, |ui| {
                    for (i, (n, v, h)) in [
                        ("Folder for new notes", &mut s.new_note_folder, "Vault root"),
                        ("Folder for attachments", &mut s.attachments, "Vault root"),
                        ("Folder for daily notes", &mut s.daily_folder, "Vault root"),
                        ("Daily note name", &mut s.daily_format, "YYYY-MM-DD"),
                        ("Daily note template", &mut s.daily_template, "None"),
                        ("Folder for templates", &mut s.templates, "Templates"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if i > 0 {
                            ui.separator();
                        }
                        w::setting(ui, n, |ui| {
                            field(ui, v, h);
                        });
                    }
                }),
                _ => {
                    let help = "Click a shortcut, then press the new keys. Backspace removes it and Esc cancels.";
                    w::note(ui, t, if self.key_note.is_empty() { help } else { &self.key_note });
                    w::card(ui, t, |ui| {
                        for (id, name, def) in COMMANDS {
                            w::setting(ui, name, |ui| self.shortcut_ui(ui, t, id, name, def));
                        }
                    });
                }
            }
        });
        if let Some(g) = pick {
            self.set_glass_theme(ui.ctx(), g);
        } else if (&before.theme, before.glass, before.animations) != (&self.settings.theme, self.settings.glass, self.settings.animations) {
            self.apply_theme(ui.ctx());
        }
        if before.system_titlebar != self.settings.system_titlebar {
            ui.ctx().send_viewport_cmd(ViewportCommand::Decorations(self.settings.system_titlebar));
        }
        if apply_font {
            theme::install_fonts(ui.ctx(), &self.settings);
            self.galleys.clear();
        }
        ui.add_space(10.0);
        let done = ui.with_layout(Layout::right_to_left(Align::Center), |ui| w::primary(ui, t, "Done").clicked()).inner;
        if browse {
            self.jobs.push(Job::Cmd("themes"));
        }
        done || browse
    }

    fn welcome(&mut self, ui: &mut Ui) {
        let t = self.theme.clone();
        ui.add_space(ui.available_height() * 0.26);
        ui.vertical_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
            ui.painter().rect_filled(r, 18.0, t.accent_fill);
            icons::paint(ui.painter(), icons::square(r.center(), 42.0), Icon::Graph, Color32::WHITE);
            ui.add_space(12.0);
            ui.label(RichText::new("Welcome to obsidianrust").font(theme::bold(26.0)));
            ui.label(RichText::new("Your notes are plain Markdown files in a folder you choose.").size(14.0).color(t.muted));
            ui.add_space(18.0);
            if w::primary(ui, &t, "Choose a Folder").clicked() {
                self.pick_folder(ui.ctx());
            }
            ui.add_space(14.0);
            ui.allocate_ui(vec2(420.0, 0.0), |ui| {
                ui.set_width(420.0);
                for p in self.global.recent.clone() {
                    if row(ui, &t, &p.display().to_string(), RowOpts { icon: Some(Icon::Folder), ..Default::default() }).clicked() {
                        self.jobs.push(Job::Vault(p));
                    }
                }
            });
        });
    }

    // --- Frame ---

    pub fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if let Some(j) = self.folder_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.folder_rx = None;
            self.jobs.push(j);
        }
        // Group bursts of external changes.
        if let Some(w) = &self.watch
            && w.rx.try_iter().count() > 0
        {
            self.dirty_at = Some(Instant::now());
        }
        if let Some(d) = self.dirty_at {
            if d.elapsed() > Duration::from_millis(250) {
                self.dirty_at = None;
                self.refresh();
            } else {
                ctx.request_repaint_after(Duration::from_millis(260));
            }
        }
        // The system appearance may have changed while the window was in the background.
        if self.settings.theme == "system" && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(true)))) {
            self.apply_theme(&ctx);
        }
        if self.dialog.is_none() {
            // Shortcuts with more modifiers first: Ctrl+Shift+F before Ctrl+F.
            let mut keys: Vec<(KeyboardShortcut, &'static str)> =
                COMMANDS.iter().filter_map(|c| Some((shortcut(&self.key_for(c.0))?, c.0))).collect();
            keys.sort_by_key(|(k, _)| !(k.modifiers.shift || k.modifiers.alt));
            for (k, c) in keys {
                if ctx.input_mut(|i| i.consume_shortcut(&k)) {
                    self.run(&ctx, c);
                }
            }
        }
        if self.vault.is_some() {
            self.attachments(&ctx);
        }
        let fade = self.step_fade(&ctx);
        let t = self.theme.clone();
        let whole = ui.max_rect();
        let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false));
        let own = !self.settings.system_titlebar;
        let round = if own && !max { RADIUS } else { 0 };
        if own && !max {
            self.window_edges(&ctx, whole);
        }
        let drift = (self.settings.glass && self.settings.drift && anim::on(&ctx)).then(|| ctx.input(|i| i.time));
        if drift.is_some() && ctx.input(|i| i.focused) {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
        let plain = |t: &Theme| if self.vault.is_some() { t.panel } else { t.bg };
        if let Some(f) = &self.fade {
            match &f.backdrop {
                Some(tex) => glass::paint_backdrop(ui.painter(), whole, round, tex.id(), drift, 1.0),
                None => drop(ui.painter().rect_filled(whole, round, plain(&f.from))),
            }
        }
        match &self.backdrop {
            Some((_, tex)) => glass::paint_backdrop(ui.painter(), whole, round, tex.id(), drift, fade),
            None => {
                let c = self.fade.as_ref().map_or(plain(&t), |f| plain(&f.to));
                ui.painter().rect_filled(whole, round, c.gamma_multiply(fade));
            }
        }
        let zen = self.zen && self.vault.is_some();
        let (left, right) = (self.left.filter(|_| !zen), self.right.filter(|_| !zen));
        let right = right.filter(|_| left.is_none() || whole.width() >= NARROW);
        let has = self.vault.is_some();
        let bar = Frame::new().inner_margin(Margin::symmetric(14, 0));
        Panel::top("toolbar").frame(bar).exact_size(52.0).resizable(false).show_separator_line(false).show(ui, |ui| self.toolbar(ui));
        if !has {
            egui::CentralPanel::default().frame(Frame::NONE).show(ui, |ui| self.welcome(ui));
        } else {
            // Slabs share the gap between them, so each one leaves half on its sides.
            let half = GAP / 2;
            let outer = Frame::new().inner_margin(Margin::symmetric(half, 0));
            egui::CentralPanel::default().frame(outer).show(ui, |ui| {
                let side = Frame::new().inner_margin(Margin { left: half + PAD, right: half + PAD, top: PAD, bottom: GAP + PAD });
                let surface = |ui: &Ui, fill| glass::slab(ui.painter(), &t, ui.max_rect().expand(PAD as f32), SLAB, fill);
                if !zen {
                    let rail = Frame::new().inner_margin(Margin { left: half + 4, right: half + 4, top: PAD, bottom: GAP + PAD });
                    Panel::left("rail").frame(rail).exact_size(54.0).resizable(false).show_separator_line(false).show(ui, |ui| self.rail_ui(ui));
                }
                {
                    let mut open = left.is_some();
                    let l = left.unwrap_or(self.last_left);
                    Panel::left("sidebar").frame(side).default_size(260.0).size_range(210.0..=480.0).show_separator_line(false).resizable(true).show_collapsible(ui, &mut open, |ui| {
                        if t.glass {
                            surface(ui, t.panel);
                        }
                        self.left_ui(ui, l)
                    });
                    // Dragging the edge can also close or reopen the panel.
                    if open != left.is_some() && !zen {
                        self.left = open.then_some(l);
                    }
                }
                {
                    let mut open = right.is_some();
                    let r = right.unwrap_or(self.last_right);
                    Panel::right("inspector").frame(side).default_size(288.0).size_range(240.0..=520.0).show_separator_line(false).resizable(true).show_collapsible(ui, &mut open, |ui| {
                        if t.glass {
                            surface(ui, t.panel);
                        }
                        self.right_ui(ui, r)
                    });
                    // Dragging the edge can also close or reopen the panel.
                    if open != right.is_some() && !zen && (left.is_none() || whole.width() >= NARROW) {
                        self.right = open.then_some(r);
                    }
                }
                let n = self.panes.len();
                let width = ui.available_width() / n as f32;
                for i in 0..n - 1 {
                    Panel::left(("pane", n, i)).frame(side).default_size(width).min_size(220.0).show_separator_line(false).show(ui, |ui| {
                        surface(ui, t.bg);
                        self.pane_ui(ui, i)
                    });
                }
                egui::CentralPanel::default().frame(side).show(ui, |ui| {
                    surface(ui, t.bg);
                    if n - 1 < self.panes.len() {
                        self.pane_ui(ui, n - 1)
                    }
                });
            });
        }
        if round > 0 {
            let edge = if t.glass { Color32::from_white_alpha(if t.dark { 30 } else { 150 }) } else { t.border };
            ui.painter().rect_stroke(whole, round, Stroke::new(1.0, edge), StrokeKind::Inside);
        }
        self.dialog_ui(&ctx, round);
        self.do_jobs(&ctx);

        let due: Vec<String> = self
            .docs
            .iter()
            .filter(|(_, d)| d.changed.is_some_and(|c| c.elapsed() > Duration::from_millis(900)))
            .map(|x| x.0.clone())
            .collect();
        for p in due {
            self.save(&p);
        }
        if self.docs.values().any(|d| d.changed.is_some()) {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing {
            if self.save_all() {
                self.closing = true;
                self.save_workspace();
            } else {
                // Better to stay open than to lose text.
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
        }
        if !ctx.input(|i| i.pointer.any_down()) {
            self.save_workspace();
        }
        if let Some((m, at)) = &self.toast {
            if at.elapsed() > Duration::from_secs(5) {
                self.toast = None;
            } else {
                // Rises in, and leaves the same way.
                let s = at.elapsed().as_secs_f32();
                let k = if anim::on(&ctx) { egui::emath::easing::cubic_out((s / 0.25).min((5.0 - s) / 0.25).clamp(0.0, 1.0)) } else { 1.0 };
                if k < 1.0 {
                    ctx.request_repaint();
                } else {
                    ctx.request_repaint_after(Duration::from_secs_f32((4.76 - s).max(0.01)));
                }
                egui::Area::new(Id::unique("toast")).order(egui::Order::Tooltip).anchor(Align2::CENTER_BOTTOM, vec2(0.0, 16.0 * (1.0 - k) - 24.0)).show(&ctx, |ui| {
                    ui.multiply_opacity(k);
                    glass::float_frame(ui, &t, 18, Margin::symmetric(16, 9), |ui| ui.label(m));
                });
                ctx.request_repaint_after(Duration::from_secs(1));
            }
        }
    }
}
