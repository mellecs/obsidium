use super::reader::{Act, Cache, Reader, image};
use super::theme::Theme;
use crate::core::canvas::{Canvas, Edge, Node, new_id};
use crate::core::parse;
use crate::core::vault::{Kind, Vault};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};

pub struct CanvasView {
    pub data: Canvas,
    /// Last JSON read or written.
    pub json: String,
    pub error: Option<String>,
    undo: Vec<Canvas>,
    pan: Vec2,
    zoom: f32,
    sel: Option<String>,
    sel_edge: Option<String>,
    edit: Option<String>,
    link: Option<(String, &'static str)>,
    fitted: bool,
    /// Typing in progress in the open card.
    typing: bool,
}

const SIDES: [&str; 4] = ["top", "right", "bottom", "left"];

fn side(r: Rect, s: &str) -> (Pos2, Vec2) {
    match s {
        "top" => (r.center_top(), vec2(0.0, -1.0)),
        "right" => (r.right_center(), vec2(1.0, 0.0)),
        "bottom" => (r.center_bottom(), vec2(0.0, 1.0)),
        _ => (r.left_center(), vec2(-1.0, 0.0)),
    }
}

fn nearest(from: Rect, to: Rect) -> &'static str {
    let d = to.center() - from.center();
    match (d.x.abs() > d.y.abs(), d.x > 0.0, d.y > 0.0) {
        (true, true, _) => "right",
        (true, false, _) => "left",
        (false, _, true) => "bottom",
        _ => "top",
    }
}

impl CanvasView {
    pub fn new(json: &str) -> Self {
        let (data, error) = match Canvas::parse(json) {
            Ok(c) => (c, None),
            Err(e) => (Canvas::default(), Some(e)),
        };
        CanvasView {
            data,
            json: json.into(),
            error,
            undo: vec![],
            pan: Vec2::ZERO,
            zoom: 1.0,
            sel: None,
            sel_edge: None,
            edit: None,
            link: None,
            fitted: false,
            typing: false,
        }
    }

    fn remember(&mut self) {
        if self.undo.last() != Some(&self.data) {
            self.undo.push(self.data.clone());
            if self.undo.len() > 100 {
                self.undo.remove(0);
            }
        }
    }

    fn fit(&mut self, rect: Rect) {
        let mut b = Rect::NOTHING;
        for n in &self.data.nodes {
            b = b.union(Rect::from_min_size(pos2(n.x, n.y), vec2(n.width, n.height)));
        }
        if b.is_finite() && b.is_positive() {
            let z = (rect.width() / (b.width() + 80.0)).min(rect.height() / (b.height() + 80.0));
            self.zoom = z.clamp(0.1, 1.0);
            self.pan = -b.center().to_vec2() * self.zoom;
        } else {
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
        }
    }

    pub fn add_text(&mut self, at: Pos2) {
        self.remember();
        let id = new_id();
        self.data.nodes.push(Node {
            id: id.clone(),
            kind: "text".into(),
            x: at.x - 125.0,
            y: at.y - 40.0,
            width: 250.0,
            height: 80.0,
            text: Some(String::new()),
            ..Default::default()
        });
        self.sel = Some(id.clone());
        self.edit = Some(id);
    }

    pub fn add_file(&mut self, at: Pos2, path: &str) {
        self.remember();
        self.data.nodes.push(Node {
            id: new_id(),
            kind: "file".into(),
            x: at.x - 180.0,
            y: at.y - 160.0,
            width: 360.0,
            height: 320.0,
            file: Some(path.into()),
            ..Default::default()
        });
    }

    /// The pointer is over the selected card: the wheel scrolls its content.
    fn over_selected(&self, rect: Rect, ui: &Ui) -> bool {
        let Some(m) = ui.input(|i| i.pointer.hover_pos()) else { return false };
        let p = ((m - rect.center() - self.pan) / self.zoom).to_pos2();
        self.data.nodes.iter().any(|n| {
            Some(&n.id) == self.sel.as_ref()
                && n.kind != "group"
                && Rect::from_min_size(pos2(n.x, n.y), vec2(n.width, n.height)).contains(p)
        })
    }

    fn delete_selected(&mut self) {
        self.remember();
        if let Some(id) = self.sel.take() {
            self.data.nodes.retain(|n| n.id != id);
            self.data.edges.retain(|e| e.from_node != id && e.to_node != id);
        }
        if let Some(id) = self.sel_edge.take() {
            self.data.edges.retain(|e| e.id != id);
        }
    }

    /// Returns link actions, and the JSON when it needs saving.
    pub fn ui(&mut self, ui: &mut Ui, v: &Vault, t: &Theme, cache: &mut Cache, path: &str, size: f32) -> (Vec<(String, Act)>, Option<String>) {
        let mut acts = vec![];
        if let Some(e) = &self.error {
            // Never edit an unreadable canvas: saving would destroy it.
            ui.label(format!("This canvas can’t be read and won’t be modified: {e}"));
            return (acts, None);
        }
        let mut add: Option<Option<String>> = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Card").on_hover_text("Or double-click the background").clicked() {
                add = Some(None);
            }
            ui.menu_button("Note or Image", |ui| {
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for (p, _) in v.files.iter().filter(|(p, f)| f.kind != Kind::Other && *p != path) {
                        if ui.button(p).clicked() {
                            add = Some(Some(p.clone()));
                            ui.close();
                        }
                    }
                });
            });
            if ui.button("Group").clicked() {
                self.remember();
                let c = -self.pan / self.zoom;
                self.data.nodes.insert(0, Node {
                    id: new_id(),
                    kind: "group".into(),
                    x: c.x - 250.0,
                    y: c.y - 180.0,
                    width: 500.0,
                    height: 360.0,
                    label: Some("Group".into()),
                    ..Default::default()
                });
            }
            if ui.button("Zoom to Fit").clicked() {
                self.fitted = false;
            }
            if ui.add_enabled(!self.undo.is_empty(), egui::Button::new("Undo")).clicked()
                && let Some(u) = self.undo.pop()
            {
                self.data = u;
                self.edit = None;
            }
            if self.sel.is_some() || self.sel_edge.is_some() {
                ui.separator();
                for c in ["", "1", "2", "3", "4", "5", "6"] {
                    let col = if c.is_empty() { t.border } else { t.named(c) };
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                    ui.painter().circle_filled(r.center(), 7.0, col);
                    if resp.on_hover_text(if c.is_empty() { "No Color" } else { "Color" }).clicked() {
                        self.remember();
                        let c = (!c.is_empty()).then(|| c.to_string());
                        for n in self.data.nodes.iter_mut().filter(|n| Some(&n.id) == self.sel.as_ref()) {
                            n.color = c.clone();
                        }
                        for e in self.data.edges.iter_mut().filter(|e| Some(&e.id) == self.sel_edge.as_ref()) {
                            e.color = c.clone();
                        }
                    }
                }
                let sel = self.sel.clone();
                if let Some(n) = self.data.nodes.iter_mut().find(|n| Some(&n.id) == sel.as_ref() && n.kind == "group") {
                    ui.add(egui::TextEdit::singleline(n.label.get_or_insert_default()).desired_width(120.0).hint_text("Title"));
                }
                let sel = self.sel_edge.clone();
                if let Some(e) = self.data.edges.iter_mut().find(|e| Some(&e.id) == sel.as_ref()) {
                    let mut l = e.label.clone().unwrap_or_default();
                    ui.add(egui::TextEdit::singleline(&mut l).desired_width(120.0).hint_text("Label"));
                    e.label = (!l.is_empty()).then_some(l);
                }
                if ui.button("Delete").clicked() {
                    self.delete_selected();
                }
            }
        });

        let rect = ui.available_rect_before_wrap();
        let base = Id::unique(("canvas", path));
        let bg = ui.interact(rect, base, Sense::click_and_drag());
        if !self.fitted {
            self.fitted = true;
            self.fit(rect);
        }
        let hovering = ui.rect_contains_pointer(rect);
        if hovering {
            let (z, s) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta()));
            if let Some(m) = ui.input(|i| i.pointer.hover_pos())
                && z != 1.0
            {
                let nz = (self.zoom * z).clamp(0.1, 4.0);
                let rel = m - rect.center() - self.pan;
                self.pan += rel * (1.0 - nz / self.zoom);
                self.zoom = nz;
            } else if !self.over_selected(rect, ui) {
                self.pan += s;
            }
        }
        if bg.dragged() {
            self.pan += bg.drag_delta();
        }
        let origin = rect.center() + self.pan;
        let z = self.zoom;
        let to = |x: f32, y: f32| origin + vec2(x, y) * z;
        let from = |p: Pos2| ((p - origin) / z).to_pos2();
        let nrect = |n: &Node| Rect::from_min_size(to(n.x, n.y), vec2(n.width, n.height) * z);
        if bg.clicked() {
            self.sel = None;
            self.sel_edge = None;
            self.edit = None;
        }
        match add {
            Some(None) => self.add_text(from(rect.center())),
            Some(Some(p)) => self.add_file(from(rect.center()), &p),
            None => {}
        }
        let painter = ui.painter_at(rect);
        let step = 24.0 * z * if z < 0.5 { 4.0 } else { 1.0 };
        let mut x = rect.left() + (origin.x - rect.left()).rem_euclid(step);
        while x < rect.right() {
            let mut y = rect.top() + (origin.y - rect.top()).rem_euclid(step);
            while y < rect.bottom() {
                painter.circle_filled(pos2(x, y), 1.0, t.border);
                y += step;
            }
            x += step;
        }

        // Connections.
        let click = bg.clicked().then(|| bg.interact_pointer_pos()).flatten();
        for e in &self.data.edges {
            let find = |id: &str| self.data.nodes.iter().find(|n| n.id == id).map(&nrect);
            let (Some(a), Some(b)) = (find(&e.from_node), find(&e.to_node)) else { continue };
            let (p0, d0) = side(a, e.from_side.as_deref().unwrap_or(nearest(a, b)));
            let (p3, d3) = side(b, e.to_side.as_deref().unwrap_or(nearest(b, a)));
            let k = (p0.distance(p3) * 0.4).clamp(20.0 * z, 200.0 * z);
            let (p1, p2) = (p0 + d0 * k, p3 + d3 * k);
            let selected = self.sel_edge.as_ref() == Some(&e.id);
            let col = if selected { t.accent } else { e.color.as_deref().map_or(t.muted, |c| t.named(c)) };
            let bez = egui::epaint::CubicBezierShape::from_points_stroke([p0, p1, p2, p3], false, Color32::TRANSPARENT, Stroke::new(2.0 * z.max(0.5), col));
            if let Some(c) = click
                && (0..=40).any(|i| bez.sample(i as f32 / 40.0).distance(c) < 8.0)
            {
                self.sel_edge = Some(e.id.clone());
            }
            let mid = bez.sample(0.5);
            painter.add(bez);
            if e.extra.get("toEnd").and_then(|v| v.as_str()) != Some("none") {
                let s = 8.0 * z.max(0.5);
                let n = vec2(-d3.y, d3.x);
                painter.add(Shape::convex_polygon(vec![p3, p3 + d3 * s + n * s * 0.6, p3 + d3 * s - n * s * 0.6], col, Stroke::NONE));
            }
            if let Some(l) = &e.label {
                let g = painter.layout_no_wrap(l.clone(), FontId::proportional(13.0 * z), t.text);
                let r = Rect::from_center_size(mid, g.size() + vec2(8.0, 4.0));
                painter.rect_filled(r, 3.0, t.float);
                painter.galley(r.min + vec2(4.0, 2.0), g, t.text);
            }
        }

        // Cards.
        let ids: Vec<String> = self.data.nodes.iter().map(|n| n.id.clone()).collect();
        for id in ids {
            let Some(i) = self.data.nodes.iter().position(|n| n.id == id) else { continue };
            let n = self.data.nodes[i].clone();
            let r = nrect(&n);
            if !r.intersects(rect) {
                continue;
            }
            let selected = self.sel.as_ref() == Some(&id);
            let editing = self.edit.as_ref() == Some(&id);
            let col = n.color.as_deref().map(|c| t.named(c));
            let group = n.kind == "group";
            let clip = r.intersect(rect);
            let hit = if group { Rect::from_min_size(r.min, vec2(r.width(), 26.0 * z.max(0.6))) } else { r };
            let round = CornerRadius::same((12.0 * z).clamp(3.0, 24.0) as u8);
            let fill = if group { col.unwrap_or(t.muted).gamma_multiply(0.08) } else { t.float };
            if !group {
                let sh = egui::Shadow { offset: [0, 3], blur: 12, spread: 0, color: Color32::from_black_alpha(if t.dark { 70 } else { 22 }) };
                painter.add(sh.as_shape(r, round));
            }
            painter.rect_filled(r, round, fill);
            let stroke = if selected { Stroke::new(2.0, t.accent) } else { Stroke::new(1.0, col.unwrap_or(t.border)) };
            let mut child = ui.new_child(UiBuilder::new().id_salt(("card", &id)).max_rect(r.shrink(12.0 * z)));
            child.set_clip_rect(clip.shrink(1.0));
            let fs = size * 0.9 * z;
            match n.kind.as_str() {
                "group" => {
                    painter.text(r.min + vec2(10.0, 5.0) * z, Align2::LEFT_TOP, n.label.as_deref().unwrap_or(""), FontId::proportional(15.0 * z), col.unwrap_or(t.muted));
                }
                "text" if editing => {
                    let node = &mut self.data.nodes[i];
                    let txt = node.text.get_or_insert_default();
                    let before = txt.clone();
                    let out = egui::ScrollArea::vertical().show(&mut child, |ui| {
                        egui::TextEdit::multiline(txt)
                            .id(base.with((&id, "ed")))
                            .font(FontId::proportional(fs))
                            .frame(egui::Frame::NONE)
                            .desired_width(f32::INFINITY)
                            .show(ui)
                            .response
                            .response
                    });
                    let e = out.inner;
                    let need = e.rect.height() / z + 24.0;
                    if *txt != before {
                        self.typing = true;
                        if need > node.height {
                            node.height = need;
                        }
                    }
                    if !e.has_focus() && !e.lost_focus() {
                        e.request_focus();
                    } else if e.lost_focus() {
                        self.edit = None;
                    }
                }
                "text" | "file" if z > 0.3 => {
                    let img = n.file.as_ref().filter(|f| v.files.get(*f).is_some_and(|f| f.kind == Kind::Image));
                    if let Some(f) = img {
                        child.add(image(v, f).fit_to_exact_size(child.available_size()));
                    } else {
                        let missing;
                        let (src, txt) = match &n.file {
                            Some(f) => {
                                child.label(egui::RichText::new(crate::core::stem(f)).size(fs * 1.1).family(super::theme::bold(1.0).family));
                                match v.files.get(f) {
                                    Some(e) => {
                                        let sub = n.extra.get("subpath").and_then(|s| s.as_str());
                                        let part = sub.and_then(|s| parse::section(&e.text, s.trim_start_matches('#')));
                                        (f.as_str(), part.unwrap_or(&e.text))
                                    }
                                    None => {
                                        missing = format!("Can’t find “{f}”");
                                        (path, missing.as_str())
                                    }
                                }
                            }
                            None => (path, n.text.as_deref().unwrap_or("")),
                        };
                        let mut rd = Reader::new(v, t, cache, fs, src);
                        rd.depth = 1;
                        if selected {
                            egui::ScrollArea::vertical().show(&mut child, |ui| rd.show(ui, txt));
                        } else {
                            rd.show(&mut child, txt);
                        }
                        acts.extend(rd.acts.drain(..).map(|a| (src.to_string(), a)));
                    }
                }
                "link" => {
                    let u = n.url.as_deref().unwrap_or("");
                    child.label(egui::RichText::new(u).size(fs).color(t.link));
                }
                _ => {
                    let title = n.file.as_deref().or(n.text.as_deref()).unwrap_or("").lines().next().unwrap_or("").to_string();
                    painter.with_clip_rect(clip).text(r.center(), Align2::CENTER_CENTER, title, FontId::proportional(12.0), t.muted);
                }
            }
            painter.rect_stroke(r, round, stroke, StrokeKind::Inside);
            // After the content, so the card can be dragged from anywhere.
            let sense = if editing { Sense::hover() } else { Sense::click_and_drag() };
            let resp = ui.interact(hit.intersect(rect), base.with(&id), sense);
            if resp.clicked() || resp.drag_started() {
                self.sel = Some(id.clone());
                self.sel_edge = None;
                if self.edit.as_ref() != Some(&id) {
                    self.edit = None;
                }
            }
            if resp.double_clicked() {
                match &n.file {
                    Some(f) => acts.push((path.into(), Act::Open(super::reader::Dest::Note(f.clone(), None), false))),
                    None if n.kind == "link" => {
                        let u = n.url.clone().unwrap_or_default();
                        acts.push((path.into(), Act::Open(super::reader::Dest::Url(u), false)));
                    }
                    None if n.kind == "text" => {
                        self.remember();
                        self.edit = Some(id.clone());
                    }
                    _ => {}
                }
            }
            if resp.drag_started() {
                self.remember();
            }
            if resp.dragged() {
                let d = resp.drag_delta() / z;
                let gr = Rect::from_min_size(pos2(n.x, n.y), vec2(n.width, n.height));
                for m in &mut self.data.nodes {
                    let inside = group && gr.contains_rect(Rect::from_min_size(pos2(m.x, m.y), vec2(m.width, m.height)));
                    if m.id == id || inside {
                        m.x += d.x;
                        m.y += d.y;
                    }
                }
            }
            if selected || resp.contains_pointer() || self.link.is_some() {
                for s in SIDES {
                    let (c, _) = side(r, s);
                    let h = ui.interact(Rect::from_center_size(c, Vec2::splat(16.0)), base.with((&id, s)), Sense::drag());
                    painter.circle_filled(c, if h.hovered() { 6.0 } else { 4.0 }, t.accent);
                    if h.drag_started() {
                        self.link = Some((id.clone(), s));
                    }
                }
            }
            if selected {
                let c = r.right_bottom();
                let h = ui.interact(Rect::from_center_size(c, Vec2::splat(18.0)), base.with((&id, "size")), Sense::drag());
                painter.rect_filled(Rect::from_center_size(c, Vec2::splat(8.0)), 2.0, t.accent);
                if h.drag_started() {
                    self.remember();
                }
                if h.dragged() {
                    let d = h.drag_delta() / z;
                    let m = &mut self.data.nodes[i];
                    m.width = (m.width + d.x).max(80.0);
                    m.height = (m.height + d.y).max(40.0);
                }
                h.on_hover_cursor(egui::CursorIcon::ResizeNwSe);
            }
        }

        if let Some((id, s)) = self.link.clone()
            && let Some(m) = ui.input(|i| i.pointer.latest_pos())
        {
            if let Some(n) = self.data.nodes.iter().find(|n| n.id == id) {
                painter.line_segment([side(nrect(n), s).0, m], Stroke::new(2.0, t.accent));
            }
            if ui.input(|i| i.pointer.any_released()) {
                self.link = None;
                let target = self.data.nodes.iter().rev().find(|n| n.id != id && nrect(n).expand(8.0).contains(m)).map(|n| {
                    let r = nrect(n);
                    let near = SIDES.into_iter().min_by(|a, b| side(r, a).0.distance(m).total_cmp(&side(r, b).0.distance(m)));
                    (n.id.clone(), near.map(String::from))
                });
                if let Some((to_node, to_side)) = target {
                    self.remember();
                    self.data.edges.push(Edge {
                        id: new_id(),
                        from_node: id,
                        from_side: Some(s.into()),
                        to_node,
                        to_side,
                        ..Default::default()
                    });
                }
            }
        }
        if bg.double_clicked()
            && let Some(p) = bg.interact_pointer_pos()
        {
            self.add_text(from(p));
        }
        if self.edit.is_none() && hovering && !ui.ctx().egui_wants_keyboard_input() {
            if ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
                && (self.sel.is_some() || self.sel_edge.is_some())
            {
                self.delete_selected();
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z))
                && let Some(u) = self.undo.pop()
            {
                self.data = u;
            }
        }
        painter.text(rect.right_bottom() - vec2(8.0, 6.0), Align2::RIGHT_BOTTOM, format!("{:.0}%", self.zoom * 100.0), FontId::proportional(12.0), t.muted);

        // Save on mouse release and after a typing pause, not on every frame.
        let busy = ui.input(|i| i.pointer.any_down());
        if self.typing && self.edit.is_some() {
            if ui.input(|i| i.events.is_empty()) {
                self.typing = false;
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(600));
                return (acts, None);
            }
        }
        if busy {
            return (acts, None);
        }
        (acts, self.pending())
    }

    /// JSON waiting to be written, if the content really changed.
    /// Whoever writes it sets `json` afterwards, so a failed write is tried again.
    pub fn pending(&self) -> Option<String> {
        if self.error.is_some() || Canvas::parse(&self.json).ok().as_ref() == Some(&self.data) {
            return None;
        }
        let j = self.data.to_json();
        // With rounded coordinates the JSON can match even if the data differs.
        (j != self.json).then_some(j)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_stay_pending_until_saved() {
        let mut c = CanvasView::new("{}");
        c.add_text(pos2(0.0, 0.0));
        assert!(c.pending().is_some());
        // Asking must not mark them as saved.
        assert!(c.pending().is_some());
    }
}
