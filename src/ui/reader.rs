//! Reading view: markdown -> blocks -> widgets.
use super::icons::Icon;
use super::theme::{self, Theme};
use super::math;
use crate::core::parse::{self, TAG};
use crate::core::vault::{Kind, Vault};
use eframe::egui::{
    self, Align, Color32, FontId, Label, Layout, RichText, Sense, Stroke, TextFormat, Ui, text::LayoutJob, vec2,
};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};
use regex::Regex;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::LazyLock;

const B: u8 = 1;
const I: u8 = 2;
const S: u8 = 4;
const C: u8 = 8;
const H: u8 = 16;
const M: u8 = 32;
const U: u8 = 64;

#[derive(Clone, Debug, PartialEq)]
pub enum Dest {
    Note(String, Option<String>),
    Url(String),
    Tag(String),
}

#[derive(Clone, Debug)]
pub enum Span {
    Text(String, u8, Option<Dest>),
    Embed { target: String, alt: String, external: bool },
}

#[derive(Debug)]
pub enum Block {
    Heading(u8, Vec<Span>),
    Para(Vec<Span>),
    Code(String, String),
    Quote(Vec<Block>),
    Callout { kind: String, title: Vec<Span>, fold: Option<bool>, body: Vec<Block> },
    List(Option<u64>, Vec<Item>),
    Table(Vec<Alignment>, Vec<Vec<Vec<Span>>>),
    Math(String),
    Rule,
    Note(String, Vec<Block>),
}

#[derive(Debug)]
pub struct Item {
    /// (done, byte position of the `[ ]` marker)
    task: Option<(bool, usize)>,
    blocks: Vec<Block>,
}

pub enum Act {
    Open(Dest, bool),
    Task(usize),
}

pub fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH
        | Options::ENABLE_WIKILINKS
}

/// Strips properties, `%%` comments and `^block` ids while preserving positions.
pub fn clean(text: &str) -> String {
    static R: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)%%.*?%%|(?-s:(?:^|[ \t])\^[A-Za-z0-9-]+[ \t]*(?m:$))").unwrap());
    let mask = parse::mask_code(text);
    let mut out = text.as_bytes().to_vec();
    let fm = parse::frontmatter_range(text).unwrap_or(0..0);
    for r in std::iter::once(fm).chain(R.find_iter(&mask).map(|m| m.range())) {
        for b in &mut out[r] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

struct P<'a> {
    ev: Vec<(Event<'a>, Range<usize>)>,
    i: usize,
}

pub fn blocks(text: &str) -> Vec<Block> {
    let src = clean(text);
    let ev: Vec<_> = Parser::new_ext(&src, options()).into_offset_iter().collect();
    let mut p = P { ev, i: 0 };
    let mut out = vec![];
    while p.i < p.ev.len() {
        out.extend(p.blocks());
        p.i += 1;
    }
    out
}

fn dest(url: &str, wiki: bool) -> Dest {
    if !wiki && (parse::is_external(url) || url.starts_with("www.")) {
        return Dest::Url(url.to_string());
    }
    // Tables escape the pipe: [[Note\\|alias]]
    let u = if wiki { url.trim_end_matches('\\').to_string() } else { parse::percent_decode(url) };
    match u.split_once('#') {
        Some((t, a)) => Dest::Note(t.trim().into(), Some(a.trim().into())),
        None => Dest::Note(u.trim().into(), None),
    }
}

impl P<'_> {
    /// Reads blocks up to an `End` it does not consume.
    fn blocks(&mut self) -> Vec<Block> {
        let mut out = vec![];
        while let Some((e, _)) = self.ev.get(self.i).cloned() {
            match e {
                Event::End(_) => break,
                Event::Rule => {
                    out.push(Block::Rule);
                    self.i += 1;
                }
                Event::Html(h) => {
                    // Block HTML is shown as text, never interpreted.
                    let t = h.trim().to_string();
                    if !t.is_empty() && !t.starts_with("<!--") {
                        out.push(Block::Para(vec![Span::Text(t, C, None)]));
                    }
                    self.i += 1;
                }
                Event::Start(t) if !inline_tag(&t) => {
                    self.i += 1;
                    self.block(t, &mut out);
                    self.i += 1; // End
                }
                _ => {
                    let before = self.i;
                    let s = self.inlines();
                    if !s.is_empty() {
                        out.push(para(s));
                    }
                    if self.i == before {
                        self.i += 1;
                    }
                }
            }
        }
        out
    }

    fn block(&mut self, t: Tag, out: &mut Vec<Block>) {
        match t {
            Tag::Paragraph => out.push(para(self.inlines())),
            Tag::Heading { level, .. } => out.push(Block::Heading(level as u8, self.inlines())),
            Tag::BlockQuote(_) => {
                let b = self.blocks();
                out.push(callout(b));
            }
            Tag::CodeBlock(k) => {
                let lang = match k {
                    CodeBlockKind::Fenced(l) => l.split([' ', ',', '{']).next().unwrap_or("").to_string(),
                    _ => String::new(),
                };
                let mut code = String::new();
                while let Some((Event::Text(t), _)) = self.ev.get(self.i) {
                    code += t;
                    self.i += 1;
                }
                out.push(Block::Code(lang, code.trim_end_matches('\n').to_string()));
            }
            Tag::List(start) => {
                let mut items = vec![];
                while let Some((Event::Start(Tag::Item), _)) = self.ev.get(self.i) {
                    self.i += 1;
                    let mut task = None;
                    // In loose lists the marker sits inside a paragraph.
                    let at = match self.ev.get(self.i) {
                        Some((Event::Start(Tag::Paragraph), _)) => self.i + 1,
                        _ => self.i,
                    };
                    if let Some((Event::TaskListMarker(d), r)) = self.ev.get(at) {
                        task = Some((*d, r.start));
                        self.ev.remove(at);
                    }
                    let blocks = self.blocks();
                    items.push(Item { task, blocks });
                    self.i += 1;
                }
                out.push(Block::List(start, items));
            }
            Tag::Table(al) => {
                let (mut rows, mut row) = (vec![], vec![]);
                loop {
                    match self.ev.get(self.i).map(|e| e.0.clone()) {
                        None | Some(Event::End(TagEnd::Table)) => break,
                        Some(Event::Start(Tag::TableCell)) => {
                            self.i += 1;
                            row.push(self.inlines());
                        }
                        Some(Event::End(TagEnd::TableHead | TagEnd::TableRow)) => {
                            rows.push(std::mem::take(&mut row));
                        }
                        _ => {}
                    }
                    self.i += 1;
                }
                out.push(Block::Table(al, rows));
            }
            Tag::FootnoteDefinition(l) => {
                let b = self.blocks();
                out.push(Block::Note(l.to_string(), b));
            }
            _ => out.extend(self.blocks()),
        }
    }

    fn inlines(&mut self) -> Vec<Span> {
        let mut out: Vec<Span> = vec![];
        let mut st: Vec<u8> = vec![];
        let mut link: Option<Dest> = None;
        let push = |out: &mut Vec<Span>, t: &str, f: u8, l: &Option<Dest>| {
            if let Some(Span::Text(p, pf, pl)) = out.last_mut()
                && *pf == f
                && pl == l
            {
                p.push_str(t);
            } else {
                out.push(Span::Text(t.to_string(), f, l.clone()));
            }
        };
        while let Some((e, _)) = self.ev.get(self.i).cloned() {
            let f = st.iter().fold(0, |a, b| a | b);
            match e {
                Event::Text(t) => push(&mut out, &t, f, &link),
                Event::Code(t) => push(&mut out, &t, f | C, &link),
                Event::InlineMath(t) => push(&mut out, &math::unicode(&t), f | M, &link),
                Event::DisplayMath(t) => push(&mut out, &format!("\u{0}{}\u{0}", math::unicode(&t)), M, &None),
                Event::SoftBreak | Event::HardBreak => push(&mut out, "\n", f, &link),
                Event::FootnoteReference(l) => push(&mut out, &format!("[{l}]"), f | M, &link),
                Event::InlineHtml(h) => match h.trim().to_lowercase().as_str() {
                    "<br>" | "<br/>" | "<br />" => push(&mut out, "\n", f, &link),
                    "<u>" => st.push(U),
                    "<b>" | "<strong>" => st.push(B),
                    "<i>" | "<em>" => st.push(I),
                    "<mark>" => st.push(H),
                    "</u>" | "</b>" | "</strong>" | "</i>" | "</em>" | "</mark>" => {
                        st.pop();
                    }
                    s if s.starts_with("<!--") => {}
                    _ => push(&mut out, &h, f | C, &link),
                },
                Event::Start(Tag::Emphasis) => st.push(I),
                Event::Start(Tag::Strong) => st.push(B),
                Event::Start(Tag::Strikethrough) => st.push(S),
                Event::Start(Tag::Link { link_type, dest_url, .. }) => {
                    link = Some(dest(&dest_url, matches!(link_type, LinkType::WikiLink { .. })));
                }
                Event::Start(Tag::Image { link_type, dest_url, .. }) => {
                    let mut alt = String::new();
                    self.i += 1;
                    while let Some((e, _)) = self.ev.get(self.i) {
                        match e {
                            Event::End(TagEnd::Image) => break,
                            Event::Text(t) | Event::Code(t) => alt += t,
                            _ => {}
                        }
                        self.i += 1;
                    }
                    let wiki = matches!(link_type, LinkType::WikiLink { .. });
                    out.push(Span::Embed {
                        external: !wiki && parse::is_external(&dest_url),
                        target: if wiki { dest_url.trim_end_matches('\\').to_string() } else { parse::percent_decode(&dest_url) },
                        alt,
                    });
                }
                Event::End(TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough) => {
                    st.pop();
                }
                Event::End(TagEnd::Link) => link = None,
                _ => break,
            }
            self.i += 1;
        }
        out.into_iter().flat_map(decorate).collect()
    }
}

fn inline_tag(t: &Tag) -> bool {
    matches!(t, Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. })
}

fn para(s: Vec<Span>) -> Block {
    if let [Span::Text(t, M, None)] = s.as_slice()
        && let Some(m) = t.strip_prefix('\0').and_then(|t| t.strip_suffix('\0'))
    {
        return Block::Math(m.to_string());
    }
    Block::Para(s)
}

/// Splits `==highlight==` and `#tags` out of plain text.
fn decorate(s: Span) -> Vec<Span> {
    static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"==([^=\n]+)==").unwrap());
    let Span::Text(t, f, None) = &s else { return vec![s] };
    if f & (C | M) != 0 {
        return vec![s];
    }
    let mut hits: Vec<(Range<usize>, Span)> = MARK
        .captures_iter(t)
        .map(|c| (c.get(0).unwrap().range(), Span::Text(c[1].to_string(), f | H, None)))
        .collect();
    let mut at = 0;
    while let Some(c) = TAG.captures_at(t, at) {
        let g = c.get(1).unwrap();
        at = g.end();
        let r = g.start() - 1..g.end();
        if !hits.iter().any(|h| h.0.start < r.end && r.start < h.0.end) {
            hits.push((r, Span::Text(format!("#{}", g.as_str()), *f, Some(Dest::Tag(g.as_str().into())))));
        }
    }
    hits.sort_by_key(|h| h.0.start);
    let (mut out, mut pos) = (vec![], 0);
    for (r, s) in hits {
        if r.start > pos {
            out.push(Span::Text(t[pos..r.start].into(), *f, None));
        }
        pos = r.end;
        out.push(s);
    }
    if pos < t.len() {
        out.push(Span::Text(t[pos..].into(), *f, None));
    }
    out
}

fn callout(mut b: Vec<Block>) -> Block {
    static R: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[!([\w-]+)[^\]]*\]([+-]?)[ \t]*").unwrap());
    let Some(Block::Para(s)) = b.first_mut() else { return Block::Quote(b) };
    let Some(Span::Text(t, _, None)) = s.first() else { return Block::Quote(b) };
    let Some(c) = R.captures(t) else { return Block::Quote(b) };
    let kind = c[1].to_lowercase();
    let fold = match &c[2] {
        "+" => Some(true),
        "-" => Some(false),
        _ => None,
    };
    let rest = t[c[0].len()..].to_string();
    let mut spans = std::mem::take(s);
    spans[0] = Span::Text(rest, 0, None);
    // The first line is the title; the rest is content.
    let mut title = vec![];
    let mut body = vec![];
    for sp in spans {
        if !body.is_empty() {
            body.push(sp);
            continue;
        }
        match sp {
            Span::Text(t, f, l) if t.contains('\n') => {
                let (a, z) = t.split_once('\n').unwrap();
                title.push(Span::Text(a.into(), f, l.clone()));
                body.push(Span::Text(z.into(), f, l));
            }
            o => title.push(o),
        }
    }
    title.retain(|s| !matches!(s, Span::Text(t, ..) if t.is_empty()));
    if title.is_empty() {
        let mut k = kind.chars();
        let k = k.next().map(|c| c.to_uppercase().collect::<String>() + k.as_str()).unwrap_or_default();
        title.push(Span::Text(k, 0, None));
    }
    b.remove(0);
    if body.iter().any(|s| !matches!(s, Span::Text(t, ..) if t.is_empty())) {
        b.insert(0, Block::Para(body));
    }
    Block::Callout { kind, title, fold, body: b }
}

#[derive(Default)]
pub struct Cache(HashMap<u64, Rc<Vec<Block>>>);

impl Cache {
    fn get(&mut self, text: &str) -> Rc<Vec<Block>> {
        if self.0.len() > 300 {
            self.0.clear();
        }
        let k = egui::util::hash(text);
        self.0.entry(k).or_insert_with(|| Rc::new(blocks(text))).clone()
    }
}

pub struct Reader<'a> {
    pub vault: &'a Vault,
    pub theme: &'a Theme,
    pub cache: &'a mut Cache,
    pub size: f32,
    pub path: String,
    pub acts: Vec<Act>,
    pub depth: usize,
    /// When set, scrolls to the n-th heading.
    pub scroll_heading: Option<usize>,
    pub headings: usize,
}

impl<'a> Reader<'a> {
    pub fn new(vault: &'a Vault, theme: &'a Theme, cache: &'a mut Cache, size: f32, path: &str) -> Self {
        Reader {
            vault,
            theme,
            cache,
            size,
            path: path.into(),
            acts: vec![],
            depth: 0,
            scroll_heading: None,
            headings: 0,
        }
    }

    pub fn show(&mut self, ui: &mut Ui, text: &str) {
        let b = self.cache.get(text);
        ui.spacing_mut().item_spacing.y = self.size * 0.5;
        self.blocks(ui, &b);
    }

    fn blocks(&mut self, ui: &mut Ui, bs: &[Block]) {
        for (i, b) in bs.iter().enumerate() {
            ui.push_id(i, |ui| self.block(ui, b));
        }
    }

    fn block(&mut self, ui: &mut Ui, b: &Block) {
        let t = self.theme;
        match b {
            Block::Heading(l, s) => {
                ui.add_space(self.size * if *l < 3 { 0.6 } else { 0.3 });
                let r = ui.scope(|ui| self.spans(ui, s, theme::heading_size(*l, self.size), B)).response;
                if self.depth == 0 {
                    if self.scroll_heading == Some(self.headings) {
                        r.scroll_to_me(Some(Align::Min));
                    }
                    self.headings += 1;
                }
            }
            Block::Para(s) => self.spans(ui, s, self.size, 0),
            Block::Math(m) => {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(m).size(self.size * 1.2).color(t.text));
                });
            }
            Block::Rule => {
                ui.separator();
            }
            Block::Code(lang, code) => self.code(ui, lang, code),
            Block::Quote(b) => {
                self.barred(ui, t.border, Color32::TRANSPARENT, |s, ui| s.blocks(ui, b));
            }
            Block::Callout { kind, title, fold, body } => {
                let (n, icon) = match kind.as_str() {
                    "tip" | "hint" | "important" => ("4", Icon::Tip),
                    "success" | "check" | "done" => ("4", Icon::Success),
                    "warning" | "caution" | "attention" => ("2", Icon::Warning),
                    "question" | "help" | "faq" => ("2", Icon::Question),
                    "bug" => ("1", Icon::Bug),
                    "danger" | "error" | "failure" | "fail" | "missing" => ("1", Icon::Danger),
                    "example" => ("6", Icon::Outline),
                    "quote" | "cite" => ("", Icon::Quote),
                    "abstract" | "summary" | "tldr" => ("5", Icon::Outline),
                    _ => ("5", Icon::Info),
                };
                let col = t.named(n);
                self.barred(ui, col, col.gamma_multiply(0.12), |s, ui| {
                    let id = ui.make_persistent_id("folded");
                    let mut open = ui.data(|d| d.get_temp(id)).unwrap_or(fold.unwrap_or(true));
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(s.size * 1.3, s.size * 1.5), Sense::hover());
                        super::icons::paint_as(ui.painter(), super::icons::square(r.center(), s.size * 1.25), icon, col, true);
                        if fold.is_some()
                            && super::widgets::icon_button(ui, s.theme, if open { Icon::ChevronDown } else { Icon::ChevronRight }, "Fold or Unfold", false).clicked()
                        {
                            open = !open;
                            ui.data_mut(|d| d.insert_temp(id, open));
                        }
                        s.spans(ui, title, s.size, B);
                    });
                    if open {
                        s.blocks(ui, body);
                    }
                });
            }
            Block::List(start, items) => {
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = self.size * 0.25;
                    for (i, it) in items.iter().enumerate() {
                        ui.push_id(i, |ui| self.item(ui, it, start.map(|s| s + i as u64)));
                    }
                });
            }
            Block::Table(al, rows) => {
                let cols = al.len().max(1);
                let max = (ui.available_width() / cols as f32 - 16.0).max(90.0);
                egui::ScrollArea::horizontal().auto_shrink([false, true]).show(ui, |ui| {
                    egui::Grid::new("table").striped(true).spacing([16.0, 6.0]).show(ui, |ui| {
                        for (i, r) in rows.iter().enumerate() {
                            for (j, c) in r.iter().enumerate() {
                                let lay = match al.get(j) {
                                    Some(Alignment::Right) => Layout::top_down(Align::Max),
                                    Some(Alignment::Center) => Layout::top_down(Align::Center),
                                    _ => Layout::top_down(Align::Min),
                                };
                                ui.push_id(j, |ui| {
                                    ui.with_layout(lay, |ui| {
                                        ui.set_max_width(max);
                                        self.spans(ui, c, self.size * 0.95, if i == 0 { B } else { 0 });
                                    });
                                });
                            }
                            ui.end_row();
                        }
                    });
                });
            }
            Block::Note(l, b) => {
                ui.horizontal_top(|ui| {
                    ui.label(RichText::new(format!("[{l}]")).color(t.accent).size(self.size * 0.85));
                    ui.vertical(|ui| self.blocks(ui, b));
                });
            }
        }
    }

    fn item(&mut self, ui: &mut Ui, it: &Item, n: Option<u64>) {
        let s = self.size;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let w = s * 1.5;
            if let Some((done, at)) = it.task {
                let sense = if self.depth == 0 { Sense::click() } else { Sense::hover() };
                let (r, resp) = ui.allocate_exact_size(vec2(w, s * 1.5), sense);
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, done, "Task"));
                let b = super::icons::square(r.right_center() - vec2(s * 0.55, 0.0), s * 1.05);
                if done {
                    ui.painter().rect_filled(b, s * 0.3, self.theme.accent_fill);
                    super::icons::paint(ui.painter(), b.shrink(s * 0.1), Icon::Check, Color32::WHITE);
                } else {
                    let col = if resp.hovered() || resp.has_focus() { self.theme.accent } else { self.theme.muted };
                    ui.painter().rect_stroke(b, s * 0.3, Stroke::new(1.5, col), egui::StrokeKind::Inside);
                }
                if resp.clicked() {
                    self.acts.push(Act::Task(at));
                }
            } else {
                let mark = n.map_or("•".to_string(), |n| format!("{n}."));
                let g = ui.painter().layout_no_wrap(mark, FontId::proportional(s), self.theme.accent);
                let (r, _) = ui.allocate_exact_size(vec2(w.max(g.size().x), s * 1.5), Sense::hover());
                let at = r.right_center() - vec2(g.size().x, g.size().y / 2.0);
                ui.painter().galley(at, g, self.theme.accent);
            }
            ui.vertical(|ui| {
                if it.task.is_some_and(|t| t.0) {
                    ui.set_opacity(0.6);
                }
                self.blocks(ui, &it.blocks);
            });
        });
    }

    fn barred(&mut self, ui: &mut Ui, bar: Color32, fill: Color32, f: impl FnOnce(&mut Self, &mut Ui)) {
        let r = egui::Frame::new()
            .fill(fill)
            .inner_margin(egui::Margin { left: 14, right: 10, top: 6, bottom: 6 })
            .corner_radius(8)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                f(self, ui);
            })
            .response
            .rect;
        ui.painter().vline(r.left() + 1.5, r.y_range(), Stroke::new(3.0, bar));
    }

    fn code(&mut self, ui: &mut Ui, lang: &str, code: &str) {
        let t = self.theme;
        egui::Frame::new().fill(t.panel).stroke(Stroke::new(1.0, t.border)).inner_margin(12).corner_radius(10).show(
            ui,
            |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(lang).small().color(t.muted));
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if ui.small_button("Copy").clicked() {
                            ui.ctx().copy_text(code.to_string());
                        }
                    });
                });
                use egui_extras::syntax_highlighting::{CodeTheme, highlight};
                let z = self.size * 0.88;
                let ct = if t.dark { CodeTheme::dark(z) } else { CodeTheme::light(z) };
                // syntect looks up by extension; notes usually carry the language name.
                let lang = match lang.to_lowercase().as_str() {
                    "rust" => "rs",
                    "python" => "py",
                    "javascript" | "jsx" | "typescript" | "ts" | "tsx" => "js",
                    "bash" | "shell" | "zsh" | "console" => "sh",
                    "c++" => "cpp",
                    "csharp" | "c#" => "cs",
                    "ruby" => "rb",
                    "haskell" => "hs",
                    "yml" => "yaml",
                    "markdown" => "md",
                    "golang" => "go",
                    "kotlin" => "java",
                    l => l,
                }
                .to_string();
                let job = highlight(ui.ctx(), ui.style(), &ct, code, &lang);
                egui::ScrollArea::horizontal().show(ui, |ui| ui.add(Label::new(job).extend().selectable(true)));
            },
        );
    }

    fn spans(&mut self, ui: &mut Ui, s: &[Span], size: f32, base: u8) {
        let mut start = 0;
        for (i, sp) in s.iter().enumerate() {
            if let Span::Embed { target, alt, external } = sp {
                self.text(ui, &s[start..i], size, base);
                ui.push_id(("emb", i), |ui| self.embed(ui, target, alt, *external));
                start = i + 1;
            }
        }
        self.text(ui, &s[start..], size, base);
    }

    fn text(&mut self, ui: &mut Ui, s: &[Span], size: f32, base: u8) {
        let t = self.theme;
        let mut job = LayoutJob::default();
        let mut links: Vec<(Range<usize>, &Dest)> = vec![];
        let mut n = 0;
        for (i, sp) in s.iter().enumerate() {
            let Span::Text(x, f, l) = sp else { continue };
            // Markers of a display formula that ended up inside a paragraph.
            let x = &x.replace('\0', "");
            // Leftover newlines next to an embedded image.
            let x = if i == 0 { x.trim_start_matches('\n') } else { x };
            let x = if i + 1 == s.len() { x.trim_end_matches('\n') } else { x };
            let f = f | base;
            let font = if f & C != 0 {
                FontId::monospace(size * 0.9)
            } else if f & B != 0 {
                theme::bold(size)
            } else {
                FontId::proportional(size)
            };
            let mut col = if f & M != 0 { t.accent } else { t.text };
            if let Some(d) = l {
                col = match d {
                    Dest::Tag(_) => t.accent,
                    Dest::Note(n, _) if self.vault.resolve(n, &self.path).is_none() => t.link.gamma_multiply(0.6),
                    _ => t.link,
                };
            }
            let mut fmt = TextFormat::simple(font, col);
            fmt.line_height = Some((size * 1.5).round());
            fmt.italics = f & I != 0;
            if f & S != 0 {
                fmt.strikethrough = Stroke::new(1.0, col);
            }
            if f & U != 0 {
                fmt.underline = Stroke::new(1.0, col);
            }
            if f & H != 0 {
                fmt.background = t.mark;
            } else if f & C != 0 {
                fmt.background = t.raised;
            }
            job.append(x, 0.0, fmt);
            let len = x.chars().count();
            if let Some(d) = l {
                links.push((n..n + len, d));
            }
            n += len;
        }
        if job.text.trim().is_empty() {
            return;
        }
        job.wrap.max_width = ui.available_width();
        job.halign = ui.layout().horizontal_placement();
        if job.halign != Align::Min {
            // In aligned cells the label positions itself.
            job.halign = Align::Min;
        }
        let g = ui.painter().layout_job(job);
        let r = ui.add(Label::new(g.clone()).selectable(true).sense(Sense::click()));
        if links.is_empty() {
            return;
        }
        let hit = |p: egui::Pos2| {
            let c = g.cursor_from_pos(p - r.rect.min).index.0;
            // The cursor snaps to the nearest edge, so accept both ends of the span.
            links.iter().find(|(l, _)| (l.start..=l.end).contains(&c)).map(|x| x.1)
        };
        if let Some(d) = r.hover_pos().and_then(hit) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            let tip = match d {
                Dest::Url(u) => u.clone(),
                Dest::Tag(t) => format!("Search #{t}"),
                Dest::Note(n, a) => match self.vault.resolve(n, &self.path) {
                    Some(p) => {
                        let f = &self.vault.files[&p].text;
                        let x = a.as_deref().and_then(|a| parse::section(f, a)).unwrap_or(f);
                        let body = parse::frontmatter_range(x).map_or(x, |r| &x[r.end..]);
                        let cut: String = body.trim().chars().take(400).collect();
                        if cut.is_empty() { p } else { cut }
                    }
                    None => format!("“{n}” doesn’t exist yet. Click to create it."),
                },
            };
            r.clone().on_hover_text_at_pointer(tip);
        }
        let pos = r.interact_pointer_pos();
        if (r.clicked() || r.middle_clicked())
            && let Some(d) = pos.and_then(hit)
        {
            let new = r.middle_clicked() || ui.input(|i| i.modifiers.command);
            self.acts.push(Act::Open(d.clone(), new));
        }
    }

    fn embed(&mut self, ui: &mut Ui, target: &str, alt: &str, external: bool) {
        let t = self.theme;
        if external {
            // Remote images are not fetched: opening a note must not contact third parties.
            let label = if alt.is_empty() { target } else { alt };
            if ui.link(format!("External image: {label}")).on_hover_text(target).clicked() {
                self.acts.push(Act::Open(Dest::Url(target.into()), false));
            }
            return;
        }
        let (name, anchor) = target.split_once('#').map_or((target, None), |(a, b)| (a, Some(b)));
        let Some(p) = self.vault.resolve(name, &self.path) else {
            ui.label(RichText::new(format!("Can’t find “{name}”")).color(t.muted).italics());
            return;
        };
        match self.vault.files[&p].kind {
            Kind::Image => {
                let img = image(self.vault, &p);
                let w = alt.split('x').next().and_then(|w| w.trim().parse::<f32>().ok());
                let max = ui.available_width();
                ui.add(img.max_width(w.unwrap_or(max).clamp(8.0, max)).max_height(if w.is_some() { 4000.0 } else { 600.0 }));
            }
            Kind::Note if self.depth < 3 => {
                let full = self.vault.files[&p].text.clone();
                let part = match anchor {
                    Some(a) => parse::section(&full, a).unwrap_or("*Section not found*").to_string(),
                    None => full,
                };
                self.barred(ui, t.accent, t.panel, |s, ui| {
                    if ui.link(RichText::new(crate::core::stem(&p)).small()).clicked() {
                        s.acts.push(Act::Open(Dest::Note(p.clone(), anchor.map(Into::into)), false));
                    }
                    let old = std::mem::replace(&mut s.path, p.clone());
                    s.depth += 1;
                    let b = s.cache.get(&part);
                    s.blocks(ui, &b);
                    s.depth -= 1;
                    s.path = old;
                });
            }
            _ => {
                if ui.link(crate::core::file_name(&p)).clicked() {
                    self.acts.push(Act::Open(Dest::Note(p, None), false));
                }
            }
        }
    }
}

/// Vault image; the timestamp in the URI invalidates the cache when the file changes.
pub fn image(v: &Vault, path: &str) -> egui::Image<'static> {
    let f = &v.files[path];
    let stamp = f.mtime.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let key = (path.to_string(), stamp);
    let hit = CACHE.with(|c| c.borrow().get(&key).cloned());
    let bytes = hit.unwrap_or_else(|| {
        let b: egui::load::Bytes = v.abs(path).and_then(std::fs::read).unwrap_or_default().into();
        CACHE.with(|c| c.borrow_mut().insert(key, b.clone()));
        b
    });
    egui::Image::from_bytes(format!("bytes://{stamp}/{path}"), bytes)
}

thread_local! {
    static CACHE: std::cell::RefCell<HashMap<(String, u128), egui::load::Bytes>> = Default::default();
}

/// Standalone HTML document for exporting or printing.
pub fn html(title: &str, text: &str) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let src = clean(text);
    // HTML embedded in the note is exported as text.
    let ev = Parser::new_ext(&src, options()).map(|e| match e {
        Event::Html(h) | Event::InlineHtml(h) => Event::Text(h),
        Event::SoftBreak => Event::HardBreak,
        e => e,
    });
    let mut body = String::new();
    pulldown_cmark::html::push_html(&mut body, ev);
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>{}</title><style>\nbody{{max-width:42rem;margin:3rem auto;padding:0 1rem;font:17px/1.6 Inter,'Noto Sans',sans-serif;color:#23282e}}\na{{color:#1f5f99}}code,pre{{background:#f0efea;border-radius:4px}}code{{padding:.1em .3em}}pre{{padding:1em;overflow:auto}}pre code{{padding:0}}\nblockquote{{margin:0;padding-left:1em;border-left:3px solid #b2402a}}table{{border-collapse:collapse}}td,th{{border:1px solid #d5d2c8;padding:.4em .7em}}img{{max-width:100%}}\n</style></head><body>\n{body}</body></html>\n",
        esc(title)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structure() {
        let t = "---\na: 1\n---\n# T\n> [!warning]- Look *now*\n> text\n\n- [ ] one\n- two\n  1. x\n\n|a|b|\n|-|-:|\n|[[N\\|al]]|2|\n\n$$x^2$$\n\n![[i.png|300]] ==m== #et %%no%%\n\n```rs\nfn\n```\nend ^id\n";
        let b = blocks(t);
        assert!(matches!(&b[0], Block::Heading(1, _)), "{b:#?}");
        let Block::Callout { kind, fold, body, title } = &b[1] else { panic!("{b:#?}") };
        assert_eq!((kind.as_str(), *fold, body.len(), title.len()), ("warning", Some(false), 1, 2));
        let Block::List(None, it) = &b[2] else { panic!() };
        let at = it[0].task.unwrap().1;
        assert_eq!(&t[at..at + 3], "[ ]");
        assert!(matches!(&it[1].blocks[1], Block::List(Some(1), _)));
        let Block::Table(_, rows) = &b[3] else { panic!("{b:#?}") };
        assert!(matches!(&rows[1][0][0], Span::Text(x, _, Some(Dest::Note(n, None))) if x == "al" && n == "N"), "{rows:?}");
        assert!(matches!(&b[4], Block::Math(m) if m == "x²"), "{b:#?}");
        let Block::Para(p) = &b[5] else { panic!() };
        assert!(matches!(&p[0], Span::Embed { target, alt, .. } if target == "i.png" && alt == "300"));
        assert!(p.iter().any(|s| matches!(s, Span::Text(x, f, None) if x == "m" && f & H != 0)));
        assert!(p.iter().any(|s| matches!(s, Span::Text(_, _, Some(Dest::Tag(x))) if x == "et")));
        assert!(!format!("{b:?}").contains("no%"));
        assert!(!format!("{:?}", b.last()).contains("^id"));
    }

    #[test]
    fn export_escapes_html() {
        let h = html("<t>", "<script>x</script>\n\nhello");
        assert!(!h.contains("<script>") && h.contains("&lt;t&gt;"));
    }

    #[test]
    fn callout_kind_with_accents() {
        let b = blocks("> [!índice]\n> x");
        assert!(matches!(&b[0], Block::Callout { kind, .. } if kind == "índice"), "{b:#?}");
    }
}
