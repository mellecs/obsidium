//! Icons from the bundled Phosphor family (MIT): outlined by default, filled when active.
use eframe::egui::{emath::Rot2, epaint::TextShape};
use eframe::egui::{Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};

pub const OUTLINE: &str = "icons";
pub const FILLED: &str = "icons-fill";

macro_rules! icons {
    ($($name:ident = $code:literal;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Icon { $($name),* }
        impl Icon {
            pub const ALL: &[Icon] = &[$(Icon::$name),*];
            /// Same code point in both weights.
            pub const fn glyph(self) -> char { match self { $(Icon::$name => $code),* } }
        }
    };
}

// Code points come from the `style.css` of @phosphor-icons/web 2.1.2.
icons! {
    Sidebar = '\u{ec24}';
    Split = '\u{e870}';
    Search = '\u{e30c}';
    Note = '\u{e23a}';
    Folder = '\u{e24a}';
    FolderOpen = '\u{e256}';
    FolderPlus = '\u{e258}';
    Tag = '\u{e478}';
    Bookmark = '\u{e0ea}';
    Plus = '\u{e3d4}';
    Close = '\u{e4f6}';
    Minimize = '\u{e32a}';
    Maximize = '\u{e45e}';
    ChevronRight = '\u{e13a}';
    ChevronDown = '\u{e136}';
    ChevronLeft = '\u{e138}';
    Graph = '\u{eb58}';
    Canvas = '\u{e6ec}';
    Sliders = '\u{e434}';
    Settings = '\u{e272}';
    Command = '\u{eae8}';
    Calendar = '\u{e10a}';
    Compose = '\u{e34c}';
    Book = '\u{e0e6}';
    Pencil = '\u{e3b4}';
    More = '\u{e1fe}';
    Image = '\u{e2ca}';
    Link = '\u{e2e6}';
    Outline = '\u{e2f2}';
    Info = '\u{e2ce}';
    File = '\u{e230}';
    Trash = '\u{e4a6}';
    Check = '\u{e182}';
    Warning = '\u{e4e0}';
    Bold = '\u{e5be}';
    Italic = '\u{e5c0}';
    Strike = '\u{e5c2}';
    Highlight = '\u{e632}';
    Code = '\u{e1bc}';
    Tasks = '\u{eadc}';
    Quote = '\u{e660}';
    Heading = '\u{e6ba}';
    History = '\u{e1a0}';
    Reset = '\u{e038}';
    Brush = '\u{e6f0}';
    Shuffle = '\u{e422}';
    Vault = '\u{e76e}';
    Template = '\u{e0f8}';
    Theme = '\u{e330}';
    Glass = '\u{e466}';
    Export = '\u{eaf0}';
    Copy = '\u{e1ca}';
    Save = '\u{e248}';
    Focus = '\u{e626}';
    Collapse = '\u{e09a}';
    TaskOpen = '\u{e45e}';
    TaskDone = '\u{e186}';
    Success = '\u{e184}';
    Tip = '\u{e2dc}';
    Danger = '\u{e242}';
    Bug = '\u{e5f4}';
    Question = '\u{e3e8}';
}

pub fn font(size: f32, filled: bool) -> FontId {
    FontId::new(size, FontFamily::Name(if filled { FILLED } else { OUTLINE }.into()))
}

pub fn paint(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    paint_as(p, rect, icon, color, false);
}

pub fn paint_as(p: &Painter, rect: Rect, icon: Icon, color: Color32, filled: bool) {
    // Bare strokes look uneven as small glyphs, so these are drawn on the pixel grid instead.
    if matches!(icon, Icon::Close | Icon::Plus | Icon::Minimize | Icon::Maximize) {
        return strokes(p, rect, icon, color);
    }
    match icon {
        Icon::Vault => return books(p, rect, color),
        Icon::Command => return prompt(p, rect, color),
        _ => {}
    }
    p.text(rect.center(), Align2::CENTER_CENTER, icon.glyph(), font(rect.width(), filled), color);
}

/// Soft strokes with round ends, crossing exactly on a pixel.
fn strokes(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let px = 1.0 / p.pixels_per_point();
    let width = (rect.width() * 0.09).max(1.25 * px);
    let c = pos2(p.round_to_pixel_center(rect.center().x), p.round_to_pixel_center(rect.center().y));
    let arm = |k: f32| (rect.width() * k / px).round() * px;
    let (x, y) = (arm(0.24), arm(0.33));
    if icon == Icon::Maximize {
        let r = Rect::from_center_size(c, vec2(1.0, 1.0) * (2.0 * arm(0.32)));
        p.rect_stroke(r, rect.width() * 0.13, Stroke::new(width, color), StrokeKind::Middle);
        return;
    }
    let lines: &[_] = match icon {
        Icon::Close => &[vec2(x, x), vec2(x, -x)],
        Icon::Plus => &[vec2(y, 0.0), vec2(0.0, y)],
        _ => &[vec2(y, 0.0)],
    };
    for d in lines {
        p.line_segment([c - *d, c + *d], Stroke::new(width, color));
        p.circle_filled(c - *d, width / 2.0, color);
        p.circle_filled(c + *d, width / 2.0, color);
    }
}

/// Books on a shelf: "library" from Lucide (ISC), on its 24-unit grid.
fn books(p: &Painter, rect: Rect, color: Color32) {
    let px = 1.0 / p.pixels_per_point();
    let width = (rect.width() * 0.07).max(1.25 * px);
    let k = rect.width() / 24.0;
    // Upright spines sit on the pixel grid, evenly spaced, so they all look equally thick.
    let step = (4.0 * k / px).round() * px;
    let left = p.round_to_pixel_center(rect.center().x - 2.0 * step);
    let at = |n: f32, y: f32| pos2(left + n * step, rect.top() + y * k);
    for (a, b) in [(at(0.0, 4.0), at(0.0, 20.0)), (at(1.0, 8.0), at(1.0, 20.0)), (at(2.0, 6.0), at(2.0, 20.0)), (at(3.0, 6.0), at(4.0, 20.0))] {
        p.line_segment([a, b], Stroke::new(width, color));
        p.circle_filled(a, width / 2.0, color);
        p.circle_filled(b, width / 2.0, color);
    }
}

/// Command prompt: "terminal" from Lucide (ISC), on its 24-unit grid.
fn prompt(p: &Painter, rect: Rect, color: Color32) {
    let px = 1.0 / p.pixels_per_point();
    let width = (rect.width() * 0.07).max(1.25 * px);
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * (rect.width() / 24.0);
    let base = p.round_to_pixel_center(at(0.0, 19.0).y);
    for line in [vec![at(4.0, 17.0), at(10.0, 11.0), at(4.0, 5.0)], vec![pos2(at(12.0, 0.0).x, base), pos2(at(20.0, 0.0).x, base)]] {
        for q in &line {
            p.circle_filled(*q, width / 2.0, color);
        }
        p.add(Shape::line(line, Stroke::new(width, color)));
    }
}

/// Turned `angle` radians around its centre.
pub fn paint_turned(p: &Painter, rect: Rect, icon: Icon, color: Color32, filled: bool, angle: f32) {
    let g = p.layout_no_wrap(icon.glyph().into(), font(rect.width(), filled), color);
    let at = rect.center() - Rot2::from_angle(angle) * (g.size() / 2.0);
    p.add(TextShape::new(at, g, color).with_angle(angle));
}

/// Square of side `size` centred on `c`.
pub fn square(c: Pos2, size: f32) -> Rect {
    Rect::from_center_size(c, vec2(size, size))
}
