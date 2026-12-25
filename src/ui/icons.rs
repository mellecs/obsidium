//! Lucide icons (ISC), drawn from their own SVG outlines so they stay sharp at any size.
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, emath::Rot2, pos2, vec2};
use kurbo::{BezPath, Circle, Line, PathEl, RoundedRect, Shape as _};
use regex::Regex;
use std::sync::{LazyLock, OnceLock};

macro_rules! icons {
    ($($name:ident = $file:literal;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Icon { $($name),* }
        impl Icon {
            pub const ALL: &[Icon] = &[$(Icon::$name),*];
            fn svg(self) -> &'static str {
                match self { $(Icon::$name => include_str!(concat!("../../assets/icons/", $file, ".svg"))),* }
            }
        }
    };
}

icons! {
    Sidebar = "panel-left";
    Inspector = "panel-right";
    Split = "columns-2";
    Search = "search";
    Note = "file-text";
    Folder = "folder";
    FolderOpen = "folder-open";
    FolderPlus = "folder-plus";
    Tag = "tag";
    Bookmark = "bookmark";
    Plus = "plus";
    Close = "x";
    Minimize = "minus";
    Maximize = "square";
    ChevronRight = "chevron-right";
    ChevronDown = "chevron-down";
    ChevronLeft = "chevron-left";
    Graph = "waypoints";
    Canvas = "layout-dashboard";
    Sliders = "sliders-horizontal";
    Settings = "settings";
    Command = "terminal";
    Calendar = "calendar";
    Compose = "square-pen";
    Book = "book-open";
    Pencil = "pencil";
    More = "ellipsis";
    Image = "image";
    Link = "link";
    Outline = "list";
    Info = "info";
    File = "file";
    Trash = "trash-2";
    Check = "check";
    Success = "circle-check";
    Warning = "triangle-alert";
    Bold = "bold";
    Italic = "italic";
    Strike = "strikethrough";
    Highlight = "highlighter";
    Code = "code";
    Tasks = "list-todo";
    Quote = "text-quote";
    Heading = "heading";
    History = "history";
    Reset = "rotate-ccw";
    Brush = "palette";
    Shuffle = "shuffle";
    Vault = "library";
    Template = "layout-template";
    Theme = "moon";
    Glass = "droplet";
    Export = "share";
    Copy = "copy";
    Save = "save";
    Focus = "maximize";
    Collapse = "chevrons-down-up";
    Tip = "lightbulb";
    Danger = "flame";
    Bug = "bug";
    Question = "circle-question-mark";
}

/// A continuous stroke on the 24-unit grid. `corners` are the points where it turns sharply.
struct Path {
    points: Vec<Pos2>,
    corners: Vec<Pos2>,
    closed: bool,
}

/// The elements Lucide uses: paths, circles, rectangles and lines.
fn parse(svg: &str) -> Vec<Path> {
    static ELEMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<(path|circle|rect|line)\s([^>]*)>").unwrap());
    static ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"([a-z0-9]+)="([^"]*)""#).unwrap());
    let mut out = vec![];
    for e in ELEMENT.captures_iter(svg) {
        let get = |n: &str| ATTR.captures_iter(e.get(2).unwrap().as_str()).find(|a| &a[1] == n).map(|a| a.get(2).unwrap().as_str());
        let num = |n: &str| get(n).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        let path = match &e[1] {
            "path" => BezPath::from_svg(get("d").unwrap_or("")).unwrap_or_default(),
            "circle" => Circle::new((num("cx"), num("cy")), num("r")).to_path(0.01),
            "line" => Line::new((num("x1"), num("y1")), (num("x2"), num("y2"))).to_path(0.01),
            _ => RoundedRect::new(num("x"), num("y"), num("x") + num("width"), num("y") + num("height"), num("rx")).to_path(0.01),
        };
        flatten(&path, &mut out);
    }
    out
}

fn flatten(path: &BezPath, out: &mut Vec<Path>) {
    let first = out.len();
    kurbo::flatten(path, 0.02, |el| match el {
        PathEl::MoveTo(p) => out.push(Path { points: vec![pos2(p.x as f32, p.y as f32)], corners: vec![], closed: false }),
        PathEl::LineTo(p) => {
            let p = pos2(p.x as f32, p.y as f32);
            if let Some(o) = out[first..].last_mut() && o.points.last().is_none_or(|q| q.distance(p) > 1e-3) {
                o.points.push(p);
            }
        }
        PathEl::ClosePath => {
            if let Some(o) = out[first..].last_mut() {
                o.closed = true;
            }
        }
        _ => {}
    });
    for o in &mut out[first..] {
        if o.points.len() > 2 && o.points[0].distance(o.points[o.points.len() - 1]) < 1e-3 {
            o.points.pop();
            o.closed = true;
        }
        let n = o.points.len();
        for i in 0..n {
            let end = !o.closed && (i == 0 || i == n - 1);
            let turn = || {
                let (a, b, c) = (o.points[(i + n - 1) % n], o.points[i], o.points[(i + 1) % n]);
                (b - a).normalized().dot((c - b).normalized()) < 0.8
            };
            if end || turn() {
                o.corners.push(o.points[i]);
            }
        }
    }
}

fn paths(icon: Icon) -> &'static [Path] {
    static ALL: OnceLock<Vec<Vec<Path>>> = OnceLock::new();
    &ALL.get_or_init(|| Icon::ALL.iter().map(|i| parse(i.svg())).collect())[icon as usize]
}

pub fn paint(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    paint_turned(p, rect, icon, color, 0.0);
}

/// Turned `angle` radians around its centre.
pub fn paint_turned(p: &Painter, rect: Rect, icon: Icon, color: Color32, angle: f32) {
    let px = 1.0 / p.pixels_per_point();
    let k = rect.width() / 24.0;
    // Same visual weight as the text next to it, and never thinner than a pixel and a bit.
    let stroke = Stroke::new((1.8 * k).max(1.25 * px), color);
    let snap = |v: f32| (v / px).round() * px;
    let c = pos2(snap(rect.center().x), snap(rect.center().y));
    let turn = Rot2::from_angle(angle);
    let at = |q: &Pos2| c + turn * (vec2(q.x - 12.0, q.y - 12.0) * k);
    for path in paths(icon) {
        // Round caps and joins, which epaint does not draw.
        for q in &path.corners {
            p.circle_filled(at(q), stroke.width / 2.0, color);
        }
        let pts: Vec<Pos2> = path.points.iter().map(at).collect();
        match (pts.len(), path.closed) {
            (0 | 1, _) => {}
            (_, true) => drop(p.add(Shape::closed_line(pts, stroke))),
            _ => drop(p.add(Shape::line(pts, stroke))),
        }
    }
}

/// Square of side `size` centred on `c`.
pub fn square(c: Pos2, size: f32) -> Rect {
    Rect::from_center_size(c, vec2(size, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every element of every file is understood and stays on the grid.
    #[test]
    fn icons_parse() {
        for i in Icon::ALL {
            let elements = i.svg().matches("/>").count();
            assert!(elements > 0 && paths(*i).len() >= elements, "{i:?}");
            for p in paths(*i) {
                assert!(p.points.iter().all(|q| (0.0..=24.0).contains(&q.x) && (0.0..=24.0).contains(&q.y)), "{i:?}");
            }
        }
    }
}
