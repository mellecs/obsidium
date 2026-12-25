use super::theme::Theme;
use crate::core::vault::{Kind, Vault};
use crate::core::{fold, parent, stem};
use eframe::egui::{self, Align2, FontId, Pos2, Sense, Stroke, Ui, Vec2, vec2};
use std::collections::{HashMap, HashSet};

struct Node {
    path: String,
    exists: bool,
    pos: Vec2,
    vel: Vec2,
    deg: usize,
}

pub struct Graph {
    nodes: Vec<Node>,
    edges: Vec<(usize, usize)>,
    key: (u64, String, bool, bool, Option<(String, usize)>),
    heat: f32,
    pan: Vec2,
    zoom: f32,
    drag: Option<usize>,
    moved: bool,
    pub filter: String,
    pub unresolved: bool,
    pub orphans: bool,
    pub depth: usize,
}

impl Default for Graph {
    fn default() -> Self {
        Graph {
            nodes: vec![],
            edges: vec![],
            key: Default::default(),
            heat: 0.0,
            pan: Vec2::ZERO,
            zoom: 1.0,
            drag: None,
            moved: false,
            filter: String::new(),
            unresolved: true,
            orphans: true,
            depth: 1,
        }
    }
}

impl Graph {
    fn rebuild(&mut self, v: &Vault, center: Option<&str>) {
        let key = (v.rev, self.filter.clone(), self.unresolved, self.orphans, center.map(|c| (c.to_string(), self.depth)));
        if key == self.key {
            return;
        }
        if key.4.as_ref().map(|k| &k.0) != self.key.4.as_ref().map(|k| &k.0) {
            self.nodes.clear();
            self.pan = Vec2::ZERO;
            self.zoom = 1.0;
            self.moved = false;
        }
        self.key = key;
        let old: HashMap<String, Vec2> = self.nodes.drain(..).map(|n| (n.path, n.pos)).collect();
        let edges = v.edges(self.unresolved);
        let q = fold(self.filter.trim());
        let mut keep: HashSet<&str> = HashSet::new();
        if let Some(c) = center {
            keep.insert(c);
            for _ in 0..self.depth {
                let next: Vec<&str> = edges
                    .iter()
                    .flat_map(|(a, b, _)| {
                        [keep.contains(a.as_str()).then_some(b.as_str()), keep.contains(b.as_str()).then_some(a.as_str())]
                    })
                    .flatten()
                    .collect();
                keep.extend(next);
            }
        } else {
            keep.extend(v.files.iter().filter(|(_, f)| matches!(f.kind, Kind::Note | Kind::Canvas)).map(|x| x.0.as_str()));
            for (a, b, _) in &edges {
                keep.extend([a.as_str(), b.as_str()]);
            }
            if !q.is_empty() {
                keep.retain(|p| {
                    fold(p).contains(&q)
                        || q.strip_prefix('#').is_some_and(|t| {
                            v.files.get(*p).is_some_and(|f| f.meta.tags.iter().any(|x| fold(x).starts_with(t)))
                        })
                });
            }
            if !self.orphans {
                let linked: HashSet<&str> = edges
                    .iter()
                    .filter(|(a, b, _)| keep.contains(a.as_str()) && keep.contains(b.as_str()))
                    .flat_map(|(a, b, _)| [a.as_str(), b.as_str()])
                    .collect();
                keep.retain(|p| linked.contains(p));
            }
        }
        let mut names: Vec<&str> = keep.into_iter().collect();
        names.sort();
        let idx: HashMap<&str, usize> = names.iter().enumerate().map(|(i, n)| (*n, i)).collect();
        self.nodes = names
            .iter()
            .enumerate()
            .map(|(i, n)| {
                // Sunflower spiral: an even, deterministic starting layout.
                let (a, r) = (i as f32 * 2.399_963, 22.0 * (i as f32 + 0.5).sqrt());
                Node {
                    path: n.to_string(),
                    exists: v.files.contains_key(*n),
                    pos: old.get(*n).copied().unwrap_or(vec2(a.cos() * r, a.sin() * r)),
                    vel: Vec2::ZERO,
                    deg: 0,
                }
            })
            .collect();
        self.edges = edges
            .iter()
            .filter_map(|(a, b, _)| Some((*idx.get(a.as_str())?, *idx.get(b.as_str())?)))
            .collect();
        for (a, b) in &self.edges {
            self.nodes[*a].deg += 1;
            self.nodes[*b].deg += 1;
        }
        self.drag = None;
        self.heat = 1.0;
    }

    fn step(&mut self) {
        const CELL: f32 = 160.0;
        // Repulsion only between neighbouring cells: near-linear cost on large vaults.
        let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        let cell = |p: Vec2| ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32);
        for (i, n) in self.nodes.iter().enumerate() {
            grid.entry(cell(n.pos)).or_default().push(i);
        }
        let mut force = vec![Vec2::ZERO; self.nodes.len()];
        for (i, n) in self.nodes.iter().enumerate() {
            let c = cell(n.pos);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for &j in grid.get(&(c.0 + dx, c.1 + dy)).into_iter().flatten() {
                        if i == j {
                            continue;
                        }
                        let mut d = n.pos - self.nodes[j].pos;
                        if d.length_sq() < 0.01 {
                            d = vec2((i as f32).sin(), (i as f32).cos());
                        }
                        let l = d.length().max(4.0);
                        if l < CELL {
                            force[i] += d / l * (900.0 / l) * (1.0 - l / CELL);
                        }
                    }
                }
            }
            force[i] -= n.pos * 0.012;
        }
        for &(a, b) in &self.edges {
            let d = self.nodes[b].pos - self.nodes[a].pos;
            let l = d.length().max(1.0);
            let f = d / l * (l - 70.0) * 0.06;
            force[a] += f / (self.nodes[a].deg as f32).sqrt();
            force[b] -= f / (self.nodes[b].deg as f32).sqrt();
        }
        for (i, n) in self.nodes.iter_mut().enumerate() {
            if self.drag == Some(i) {
                n.vel = Vec2::ZERO;
                continue;
            }
            n.vel = (n.vel + force[i] * self.heat) * 0.72;
            let l = n.vel.length();
            if l > 30.0 {
                n.vel *= 30.0 / l;
            }
            n.pos += n.vel;
        }
        self.heat *= 0.985;
    }

    /// Returns the clicked note and whether to open it in a new tab.
    pub fn ui(&mut self, ui: &mut Ui, v: &Vault, t: &Theme, center: Option<&str>) -> Option<(String, bool)> {
        let mini = center.is_some();
        if !mini {
            ui.horizontal_wrapped(|ui| {
                let filter = egui::TextEdit::singleline(&mut self.filter).hint_text("Filter by name or #tag");
                ui.add(filter.margin(egui::Margin::symmetric(10, 6)).desired_width(230.0));
                for (on, label) in [(&mut self.unresolved, "Not Created"), (&mut self.orphans, "Unlinked")] {
                    if ui.selectable_label(*on, label).clicked() {
                        *on = !*on;
                    }
                }
                if ui.button("Center").clicked() {
                    self.pan = Vec2::ZERO;
                    self.zoom = 1.0;
                    self.heat = 1.0;
                }
            });
        }
        self.rebuild(v, center);
        let (resp, p) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = resp.rect;
        if self.heat > 0.02 {
            self.step();
            ui.ctx().request_repaint();
        }
        if mini && !self.moved && !self.nodes.is_empty() {
            // Keep the whole neighbourhood in frame until the person takes over.
            let mut b = egui::Rect::NOTHING;
            for n in &self.nodes {
                b.extend_with(n.pos.to_pos2());
            }
            let room = rect.shrink2(vec2(38.0, 26.0)).size();
            let z = (room.x / b.width().max(1.0)).min(room.y / b.height().max(1.0)).clamp(0.15, 1.1);
            self.zoom = z;
            self.pan = -b.center().to_vec2() * z - vec2(0.0, 5.0);
        }
        let (zoom0, pan0) = (self.zoom, self.pan);
        if let Some(m) = resp.hover_pos() {
            let z = ui.input(|i| i.zoom_delta() * (i.smooth_scroll_delta().y * 0.004).exp());
            let nz = (self.zoom * z).clamp(0.08, 6.0);
            let rel = m - rect.center() - self.pan;
            self.pan += rel * (1.0 - nz / self.zoom);
            self.zoom = nz;
        }
        let (pan, zoom) = (self.pan, self.zoom);
        let to = |q: Vec2| -> Pos2 { rect.center() + pan + q * zoom };
        let radius = |n: &Node| (3.5 + (n.deg as f32).sqrt() * 1.8) * zoom.powf(0.6);
        let at = |m: Pos2| {
            self.nodes
                .iter()
                .enumerate()
                .map(|(i, n)| (i, to(n.pos).distance(m) - radius(n)))
                .filter(|x| x.1 < 6.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|x| x.0)
        };
        let hover = resp.hover_pos().and_then(at);
        if resp.drag_started() {
            self.drag = ui.input(|i| i.pointer.press_origin()).and_then(at);
        }
        if resp.dragged() {
            match (self.drag, resp.interact_pointer_pos()) {
                (Some(i), Some(m)) => {
                    self.nodes[i].pos = (m - rect.center() - self.pan) / self.zoom;
                    self.heat = self.heat.max(0.3);
                }
                _ => self.pan += resp.drag_delta(),
            }
        }
        if resp.drag_stopped() {
            self.drag = None;
        }
        self.moved |= self.zoom != zoom0 || self.pan != pan0 || resp.dragged();
        let focus = self.drag.or(hover);
        let near: HashSet<usize> = focus
            .map(|h| {
                self.edges.iter().filter(|(a, b)| *a == h || *b == h).flat_map(|(a, b)| [*a, *b]).chain([h]).collect()
            })
            .unwrap_or_default();
        let pan = self.pan;
        let to = |q: Vec2| -> Pos2 { rect.center() + pan + q * zoom };
        for &(a, b) in &self.edges {
            let hot = focus.is_some_and(|h| h == a || h == b);
            let col = if hot { t.accent } else { t.muted.gamma_multiply(if focus.is_some() { 0.15 } else { 0.4 }) };
            p.line_segment([to(self.nodes[a].pos), to(self.nodes[b].pos)], Stroke::new(1.0, col));
        }
        for (i, n) in self.nodes.iter().enumerate() {
            let c = to(n.pos);
            if !rect.expand(80.0).contains(c) {
                continue;
            }
            let folder = parent(&n.path).split('/').next().unwrap_or("");
            let mut col = if !n.exists {
                t.border
            } else if center == Some(&n.path) {
                t.accent
            } else if folder.is_empty() {
                t.link
            } else {
                t.named(&(1 + folder.bytes().map(|b| b as usize).sum::<usize>() % 6).to_string())
            };
            let faded = focus.is_some() && !near.contains(&i);
            if faded {
                col = col.gamma_multiply(0.25);
            }
            let r = radius(n);
            p.circle_filled(c, r, col);
            if near.contains(&i) || (!faded && (zoom > 0.75 || (mini && self.nodes.len() <= 12))) {
                let col = if focus == Some(i) { t.text } else { t.muted };
                p.text(c + vec2(0.0, r + 3.0), Align2::CENTER_TOP, stem(&n.path), FontId::proportional(if mini { 10.5 } else { 12.0 }), col);
            }
        }
        if self.nodes.is_empty() {
            p.text(rect.center(), Align2::CENTER_CENTER, "No Notes to Show", FontId::proportional(14.0), t.muted);
        }
        if hover.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let new = resp.middle_clicked() || ui.input(|i| i.modifiers.command);
        hover.filter(|_| resp.clicked() || resp.middle_clicked()).map(|i| (self.nodes[i].path.clone(), new))
    }
}
