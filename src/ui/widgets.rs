//! Shared controls. Every icon-only control carries a tooltip and an accessible name.
use super::anim;
use super::icons::{self, Icon};
use super::theme::{self, Theme};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Frame, Margin, Rect, Response, RichText, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

/// Icons give a little under the pointer.
fn press(ui: &Ui, r: &Response) -> f32 {
    1.0 - 0.14 * anim::ease(ui.ctx(), r.id.with("press"), r.is_pointer_button_down_on(), 0.1)
}

fn focus_ring(ui: &Ui, t: &Theme, r: &Response, radius: u8) {
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect, CornerRadius::same(radius), Stroke::new(2.0, t.accent), StrokeKind::Inside);
    }
}

pub fn icon_button(ui: &mut Ui, t: &Theme, icon: Icon, label: &str, on: bool) -> Response {
    icon_button_enabled(ui, t, icon, label, on, true)
}

pub fn icon_button_enabled(ui: &mut Ui, t: &Theme, icon: Icon, label: &str, on: bool, enabled: bool) -> Response {
    icon_button_any(ui, t, icon, label, on, enabled, false)
}

fn icon_button_any(ui: &mut Ui, t: &Theme, icon: Icon, label: &str, on: bool, enabled: bool, flip: bool) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, r) = ui.allocate_exact_size(vec2(30.0, 30.0), sense);
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let hot = enabled && r.hovered();
    let k = anim::ease(ui.ctx(), r.id.with("hot"), hot, 0.14);
    if k > 0.0 {
        ui.painter().rect_filled(rect, 15.0, t.raised.gamma_multiply(k));
    }
    let col = match (enabled, on) {
        (false, _) => t.muted.gamma_multiply(0.4),
        (_, true) => t.accent,
        _ if hot => t.text,
        _ => t.muted,
    };
    let size = 18.0 * press(ui, &r);
    if flip {
        // The drawing is symmetric top to bottom, so half a turn mirrors it.
        icons::paint_turned(ui.painter(), icons::square(rect.center(), size), icon, col, on, std::f32::consts::PI);
    } else {
        icons::paint_as(ui.painter(), icons::square(rect.center(), size), icon, col, on);
    }
    focus_ring(ui, t, &r, 14);
    r.on_hover_text(label)
}

/// Same as `icon_button` with the icon mirrored, for controls of the right side.
pub fn icon_button_flipped(ui: &mut Ui, t: &Theme, icon: Icon, label: &str, on: bool) -> Response {
    icon_button_any(ui, t, icon, label, on, true, true)
}

/// Bare icon in one neutral tone; a soft rounded tile appears under the pointer.
pub fn quiet(ui: &Ui, t: &Theme, r: &Response, tile: f32, icon: Icon) {
    let k = anim::ease(ui.ctx(), r.id.with("quiet"), r.hovered(), 0.14);
    let p = ui.painter();
    let c = r.rect.center();
    let c = pos2(p.round_to_pixel_center(c.x), p.round_to_pixel_center(c.y));
    if k > 0.0 {
        p.rect_filled(icons::square(c, tile), tile * 0.32, t.border.gamma_multiply(k));
    }
    icons::paint(p, icons::square(c, 14.0 * press(ui, r)), icon, t.muted.lerp_to_gamma(t.text, k));
}

/// Window control.
pub fn window_button(ui: &mut Ui, t: &Theme, icon: Icon, label: &str) -> Response {
    let (_, resp) = ui.allocate_exact_size(vec2(29.0, 30.0), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    quiet(ui, t, &resp, 24.0, icon);
    focus_ring(ui, t, &resp, 15);
    resp.on_hover_text(label)
}

/// Larger button for the rail; the current place gets a filled icon on a raised tile.
pub fn rail_button(ui: &mut Ui, t: &Theme, icon: Icon, label: &str, on: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on, label));
    let hot = resp.hovered();
    let k = anim::ease(ui.ctx(), resp.id.with("hot"), on || hot, 0.14);
    if k > 0.0 {
        ui.painter().rect_filled(r, 13.0, t.raised.gamma_multiply(k));
    }
    if on && t.glass {
        super::glass::slab(ui.painter(), t, r, 13, Color32::TRANSPARENT);
    }
    let col = if on { t.accent } else if hot { t.text } else { t.muted };
    icons::paint_as(ui.painter(), icons::square(r.center(), 20.0 * press(ui, &resp)), icon, col, on);
    focus_ring(ui, t, &resp, 13);
    resp.on_hover_text(label)
}

/// Prominent button for the main action of a dialog.
pub fn primary(ui: &mut Ui, t: &Theme, label: &str) -> Response {
    ui.add(egui::Button::new(RichText::new(label).font(theme::medium(13.0)).color(Color32::WHITE)).fill(t.accent_fill).min_size(vec2(76.0, 30.0)))
}
pub fn destructive(ui: &mut Ui, t: &Theme, label: &str) -> Response {
    ui.add(egui::Button::new(RichText::new(label).font(theme::medium(13.0)).color(t.danger)).min_size(vec2(76.0, 30.0)))
}
pub fn plain(ui: &mut Ui, label: &str) -> Response {
    ui.add(egui::Button::new(label).min_size(vec2(76.0, 30.0)))
}

/// Segmented control filling the available width. `text` picks labels over icons.
pub fn segmented<T: Copy + PartialEq>(ui: &mut Ui, t: &Theme, cur: T, items: &[(T, Icon, &str)], text: bool) -> Option<T> {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    ui.painter().rect_filled(rect, 15.0, if t.glass { t.raised.gamma_multiply(0.7) } else { t.raised });
    let w = rect.width() / items.len() as f32;
    let mut out = None;
    // One pill slides between segments.
    if let Some(i) = items.iter().position(|x| x.0 == cur) {
        let [i] = anim::glide(ui.ctx(), ui.scope_id().with(("pill", items[0].2)), [i as f32], 0.004);
        let pill = Rect::from_min_size(rect.min + vec2(w * i, 0.0), vec2(w, rect.height())).shrink(2.5);
        let sh = egui::Shadow { offset: [0, 1], blur: 3, spread: 0, color: Color32::from_black_alpha(36) };
        ui.painter().add(sh.as_shape(pill, 12.5));
        ui.painter().rect_filled(pill, 12.5, if t.dark { t.muted.gamma_multiply(if t.glass { 0.24 } else { 0.38 }) } else { t.float });
    }
    for (i, (v, icon, label)) in items.iter().enumerate() {
        let r = Rect::from_min_size(rect.min + vec2(w * i as f32, 0.0), vec2(w, rect.height()));
        let resp = ui.interact(r, ui.scope_id().with(("segment", *label)), Sense::click());
        let on = *v == cur;
        resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on, *label));
        let col = if on || resp.hovered() { t.text } else { t.muted };
        if text {
            let f = if on { theme::medium(12.5) } else { FontId::proportional(12.5) };
            ui.painter().text(r.center(), Align2::CENTER_CENTER, label, f, col);
        } else {
            icons::paint_as(ui.painter(), icons::square(r.center(), 18.0), *icon, if on { t.accent } else { col }, on && *icon != Icon::Search);
        }
        focus_ring(ui, t, &resp, 15);
        if resp.clicked() {
            out = Some(*v);
        }
        if !text {
            resp.on_hover_text(*label);
        }
    }
    out
}

#[derive(Default, Clone, Copy)]
pub struct RowOpts<'a> {
    pub depth: usize,
    pub selected: bool,
    pub icon: Option<Icon>,
    /// Folder state; draws a disclosure chevron.
    pub open: Option<bool>,
    pub detail: &'a str,
    pub height: f32,
}

/// Full-width list row.
pub fn row(ui: &mut Ui, t: &Theme, text: &str, o: RowOpts) -> Response {
    let h = if o.height > 0.0 { o.height } else { 28.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click_and_drag());
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, o.selected, text));
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let p = ui.painter();
    let hot = anim::ease(ui.ctx(), resp.id.with("hot"), resp.hovered(), 0.12);
    if o.selected || hot > 0.0 {
        p.rect_filled(r, 9.0, if o.selected { t.raised } else { t.raised.gamma_multiply(0.55 * hot) });
    }
    let y = r.center().y;
    let mut x = r.left() + 8.0 + o.depth as f32 * 16.0;
    if let Some(open) = o.open {
        let k = anim::ease(ui.ctx(), resp.id.with("open"), open, 0.2);
        icons::paint_turned(p, icons::square(pos2(x + 5.0, y), 13.0), Icon::ChevronRight, t.muted, false, k * std::f32::consts::FRAC_PI_2);
    }
    if o.open.is_some() || (o.icon.is_some() && o.height == 0.0) {
        x += 14.0;
    }
    if let Some(i) = o.icon {
        icons::paint_as(p, icons::square(pos2(x + 8.0, y), 17.0), i, if o.selected { t.accent } else { t.muted }, o.selected && i != Icon::Search);
        x += 24.0;
    }
    let mut right = r.right() - 10.0;
    if !o.detail.is_empty() {
        let g = p.layout_no_wrap(o.detail.into(), FontId::proportional(11.5), t.muted);
        right -= g.size().x;
        p.galley(pos2(right, y - g.size().y / 2.0), g, t.muted);
        right -= 10.0;
    }
    let font = if o.selected { theme::medium(13.0) } else { FontId::proportional(13.0) };
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, t.text);
    job.wrap = egui::text::TextWrapping::truncate_at_width((right - x).max(10.0));
    let g = p.layout_job(job);
    p.galley(pos2(x, y - g.size().y / 2.0), g, t.text);
    focus_ring(ui, t, &resp, 9);
    resp
}

/// Disclosure triangle for collapsing headers, in the same style as the rest.
pub fn disclosure(ui: &mut Ui, open: f32, r: &Response) {
    let b = icons::square(r.rect.center(), 13.0);
    icons::paint_turned(ui.painter(), b, Icon::ChevronRight, ui.visuals().text_color(), false, open * std::f32::consts::FRAC_PI_2);
}

/// Two-line excerpt under a result or backlink.
pub fn excerpt(ui: &mut Ui, t: &Theme, s: &str) -> Response {
    let cut: String = s.chars().take(160).collect();
    let r = Frame::new()
        .inner_margin(Margin { left: 12, right: 8, top: 5, bottom: 5 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut job = egui::text::LayoutJob::simple(cut, FontId::proportional(12.0), t.muted, ui.available_width());
            job.wrap.max_rows = 2;
            ui.add(egui::Label::new(job).selectable(false));
        })
        .response
        .interact(Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, s));
    if r.hovered() {
        ui.painter().rect_filled(r.rect, 7.0, t.raised.gamma_multiply(0.5));
    }
    focus_ring(ui, t, &r, 7);
    r
}

pub fn caption(ui: &mut Ui, t: &Theme, s: &str) {
    ui.label(RichText::new(s).font(theme::medium(11.5)).color(t.muted));
}
pub fn note(ui: &mut Ui, t: &Theme, s: &str) {
    ui.label(RichText::new(s).size(12.5).color(t.muted));
}

pub fn toggle(ui: &mut Ui, t: &Theme, on: &mut bool, label: &str) -> Response {
    let (r, mut resp) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *on, label));
    let k = ui.ctx().animate_bool(resp.id, *on);
    let track = t.muted.gamma_multiply(0.55).lerp_to_gamma(t.accent_fill, k);
    ui.painter().rect_filled(r, 11.0, track);
    let x = egui::lerp(r.left() + 11.0..=r.right() - 11.0, k);
    ui.painter().circle_filled(pos2(x, r.center().y), 8.5, Color32::WHITE);
    focus_ring(ui, t, &resp, 11);
    resp
}

/// Button at the end of the tabs.
pub fn add_button(ui: &mut Ui, t: &Theme, label: &str) -> Response {
    let (_, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    quiet(ui, t, &resp, 24.0, Icon::Plus);
    focus_ring(ui, t, &resp, 15);
    resp.on_hover_text(label)
}

/// A colour theme as a small window in its own colours.
pub fn theme_card(ui: &mut Ui, t: &Theme, look: &Theme, name: &str, by: &str, on: bool, size: egui::Vec2) -> Response {
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, format!("{name} colour theme")));
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let hot = anim::ease(ui.ctx(), resp.id.with("hot"), resp.hovered(), 0.14);
    let b = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - 40.0)).shrink(3.0 - 1.5 * hot);
    let p = ui.painter();
    p.rect(b, 10, look.panel, Stroke::new(1.0, look.border), StrokeKind::Inside);
    // Sidebar with a selected row.
    let line = |x: f32, y: f32, w: f32, h: f32, c: Color32| {
        p.rect_filled(Rect::from_min_size(b.min + vec2(x, y), vec2(w, h)), h / 2.0, c);
    };
    let side = (b.width() * 0.3).round();
    p.rect_filled(Rect::from_min_size(b.min + vec2(5.0, 9.0), vec2(side - 9.0, 11.0)), 4.0, look.raised);
    line(9.0, 13.0, side - 20.0, 3.0, look.accent);
    line(9.0, 25.0, side - 17.0, 3.0, look.muted);
    line(9.0, 34.0, side - 23.0, 3.0, look.muted);
    // Note: heading, text, a link and a highlight.
    let pane = Rect::from_min_max(b.min + vec2(side, 5.0), b.max - vec2(5.0, 5.0));
    p.rect(pane, 6, look.bg, Stroke::new(1.0, look.border), StrokeKind::Inside);
    p.text(pane.min + vec2(9.0, 6.0), Align2::LEFT_TOP, "Aa", theme::bold(15.0), look.text);
    let w = pane.width() - 18.0;
    let x = side + 9.0;
    line(x, 34.0, w, 3.0, look.muted);
    line(x, 42.0, w * 0.45, 3.0, look.link);
    line(x + w * 0.5, 42.0, w * 0.34, 3.0, look.muted);
    line(x, 49.0, w * 0.6, 5.0, look.mark);
    p.circle_filled(pane.right_top() + vec2(-12.0, 13.0), 4.0, look.accent_fill);
    let k = anim::ease(ui.ctx(), resp.id.with("on"), on, 0.16);
    if k > 0.0 {
        p.rect_stroke(b, 10, Stroke::new(2.0, t.accent.gamma_multiply(k)), StrokeKind::Outside);
    }
    for (s, y, f, c) in [
        (name, 37.0, if on { theme::medium(12.5) } else { FontId::proportional(12.5) }, t.text),
        (by, 19.0, FontId::proportional(11.0), t.muted),
    ] {
        let mut job = egui::text::LayoutJob::simple_singleline(s.into(), f, c);
        job.wrap = egui::text::TextWrapping::truncate_at_width(size.x - 8.0);
        p.galley(pos2(r.left() + 4.0, r.bottom() - y), p.layout_job(job), c);
    }
    focus_ring(ui, t, &resp, 10);
    resp
}

/// Sample of a glass theme with its name below.
pub fn swatch(ui: &mut Ui, t: &Theme, name: &str, tex: egui::TextureId, picture: bool, on: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(90.0, 72.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, format!("{name} glass theme")));
    let hot = anim::ease(ui.ctx(), resp.id.with("hot"), resp.hovered(), 0.14);
    let b = Rect::from_min_size(r.min, vec2(90.0, 50.0)).shrink(3.0 - 1.5 * hot);
    super::glass::paint_backdrop(ui.painter(), b, 10, tex, None, 1.0);
    // A tiny pane, so the sample reads as a window.
    let pane = Rect::from_min_max(b.min + vec2(24.0, 8.0), b.max - vec2(6.0, 6.0));
    super::glass::slab(ui.painter(), t, pane, 5, t.bg);
    if picture {
        icons::paint(ui.painter(), icons::square(pane.center(), 18.0), Icon::Image, t.text);
    }
    let k = anim::ease(ui.ctx(), resp.id.with("on"), on, 0.16);
    if k > 0.0 {
        ui.painter().rect_stroke(b, 10, Stroke::new(2.0, t.accent.gamma_multiply(k)), StrokeKind::Outside);
    }
    let (f, col) = if on { (theme::medium(12.0), t.text) } else { (FontId::proportional(12.0), t.muted) };
    ui.painter().text(pos2(r.center().x, r.bottom()), Align2::CENTER_BOTTOM, name, f, col);
    focus_ring(ui, t, &resp, 10);
    resp
}

/// Current shortcut as a button; shows that it is listening while `on`.
pub fn key_field(ui: &mut Ui, t: &Theme, keys: &str, on: bool, command: &str, valid: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(150.0, 28.0), Sense::click());
    let text = if on { "Press keys…" } else if keys.is_empty() { "None" } else { keys };
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Shortcut for {command}: {text}")));
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let hot = anim::ease(ui.ctx(), resp.id.with("hot"), resp.hovered() || on, 0.14);
    ui.painter().rect_filled(r, 9.0, t.raised.gamma_multiply(0.75 + 0.25 * hot));
    let k = anim::ease(ui.ctx(), resp.id.with("on"), on, 0.16);
    if k > 0.0 {
        ui.painter().rect_stroke(r, 9.0, Stroke::new(2.0, t.accent.gamma_multiply(k)), StrokeKind::Inside);
    }
    let col = if !valid { t.danger } else if on { t.accent } else if keys.is_empty() { t.muted } else { t.text };
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, theme::medium(12.5), col);
    if !on {
        focus_ring(ui, t, &resp, 9);
    }
    resp
}

/// Grouped card for settings.
pub fn card<R>(ui: &mut Ui, t: &Theme, f: impl FnOnce(&mut Ui) -> R) -> R {
    let fill = if t.dark || t.glass { t.raised.gamma_multiply(0.55) } else { t.panel };
    Frame::new()
        .fill(fill)
        .corner_radius(14)
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            f(ui)
        })
        .inner
}

/// Label on the left, control on the right.
pub fn setting(ui: &mut Ui, label: &str, f: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(34.0);
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), f);
    });
}
