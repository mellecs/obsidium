//! Live-preview highlighting and text editing operations.
//!
//! The galley always has as many characters as the text: markers are hidden by
//! shrinking them, never by removing them, so cursor indices always match.
use super::icons::Icon;
use super::theme::{self, Theme};
use crate::core::parse::{self, HEADING, INLINE_CODE, MDLINK, TAG, TASK, WIKI};
use eframe::egui::{Color32, FontId, Stroke, TextFormat, text::LayoutJob};
use regex::Regex;
use std::ops::Range;
use std::sync::LazyLock;

const BOLD: u16 = 1;
const ITALIC: u16 = 2;
const STRIKE: u16 = 4;
const CODE: u16 = 8;
const LINK: u16 = 16;
const TAGF: u16 = 32;
const MARK: u16 = 64;
const DIM: u16 = 128;
const HIDE: u16 = 256;
const FIND: u16 = 512;
const ACCENT: u16 = 1024;
const MATH: u16 = 2048;

macro_rules! re {
    ($name:ident, $s:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($s).unwrap());
    };
}
re!(R_BI, r"\*\*\*([^\s*](?:[^*]*[^\s*])?)\*\*\*");
re!(R_BOLD, r"\*\*([^\s*](?:.*?[^\s])?)\*\*|\b__([^\s_](?:.*?[^\s])?)__\b");
re!(R_IT, r"\*([^\s*](?:[^*]*[^\s*])?)\*|\b_([^\s_](?:[^_]*[^\s_])?)_\b");
re!(R_STRIKE, r"~~([^~]+)~~");
re!(R_MARK, r"==([^=]+)==");
re!(R_MATH, r"\$([^\s$](?:[^$]*[^\s$])?)\$");
re!(R_MATH2, r"\$\$(.+?)\$\$");
re!(R_COMMENT, r"%%.*?%%");
re!(R_LIST, r"^(\s*)([-*+]|\d+[.)])(\s+)");
re!(R_QUOTE, r"^(\s*>\s?)+");
re!(R_CALLOUT, r"^(\[!)[\w-]+[^\]]*(\][+-]?[ \t]*)");
re!(R_ESCAPE, r"\\[\\`*_~=$#%\[\]]");

pub struct Opts<'a> {
    pub theme: &'a Theme,
    pub size: f32,
    pub live: bool,
    /// Lines holding the cursor: markers are shown there.
    pub active: Option<Range<usize>>,
    pub find: &'a [Range<usize>],
}

pub fn job(text: &str, o: &Opts) -> LayoutJob {
    let mut job = LayoutJob::default();
    let fm = parse::frontmatter_range(text).map_or(0, |r| r.end);
    let mut open: Option<(char, usize)> = None;
    let mut pos = 0;
    let mut fi = 0;
    for (n, full) in text.split_inclusive('\n').enumerate() {
        let line = full.trim_end_matches('\n');
        let start = pos;
        pos += full.len();
        let active = !o.live || o.active.as_ref().is_some_and(|a| a.contains(&n));
        let mut fl = vec![0u16; full.len()];
        let mut level = 0u8;
        let mut subst: Vec<(usize, char)> = vec![];
        let mut indent = 0.0;
        let mark = if active { DIM } else { HIDE };
        let set = |fl: &mut [u16], r: Range<usize>, f: u16| fl[r].iter_mut().for_each(|b| *b |= f);
        let fence = parse::fence(line);
        if start < fm {
            set(&mut fl, 0..full.len(), CODE | DIM);
        } else if let Some(op) = open {
            set(&mut fl, 0..full.len(), CODE);
            if fence.is_some_and(|f| f.0 == op.0 && f.1 >= op.1) {
                set(&mut fl, 0..full.len(), DIM);
                open = None;
            }
        } else if fence.is_some() {
            open = fence;
            set(&mut fl, 0..full.len(), CODE | DIM);
        } else {
            // `m` is the line with everything already handled blanked out, same bytes.
            let mut m = line.as_bytes().to_vec();
            let txt = |m: &[u8]| String::from_utf8_lossy(m).into_owned();
            if let Some(c) = HEADING.captures(line) {
                level = c[1].len() as u8;
                set(&mut fl, 0..c.get(2).unwrap().start(), mark);
            }
            if let Some(q) = R_QUOTE.find(line) {
                set(&mut fl, 0..q.end(), ACCENT);
                if !active {
                    subst.extend(line[..q.end()].match_indices('>').map(|(i, _)| (i, '▎')));
                }
                if let Some(c) = R_CALLOUT.captures(&line[q.end()..]) {
                    let at = |r: Range<usize>| q.end() + r.start..q.end() + r.end;
                    let (all, open, close) = (at(c.get(0).unwrap().range()), at(c.get(1).unwrap().range()), at(c.get(2).unwrap().range()));
                    set(&mut fl, q.end()..line.len(), BOLD | ACCENT);
                    // Without a title of its own, the kind takes its place.
                    if all.end < line.len() {
                        set(&mut fl, all.clone(), mark);
                    } else {
                        set(&mut fl, open, mark);
                        set(&mut fl, close, mark);
                    }
                    m[all].fill(b' ');
                }
            }
            if let Some(c) = R_LIST.captures(line) {
                let g = c.get(2).unwrap();
                set(&mut fl, g.range(), ACCENT);
                m[g.range()].fill(b' ');
                if !active && g.len() == 1 {
                    subst.push((g.start(), '•'));
                }
                let lead: f32 = c[1].chars().map(|c| if c == '\t' { 4.0 } else { 1.0 }).sum();
                indent = (lead * 0.26 + 0.9) * o.size;
            }
            if let Some(c) = TASK.captures(line) {
                let g = c.get(2).unwrap();
                let (a, b) = (g.start() - 1, g.end() + 1);
                set(&mut fl, a..b, ACCENT);
                if !active {
                    let done = &c[2] != " ";
                    subst.push((a, if done { Icon::TaskDone.glyph() } else { Icon::TaskOpen.glyph() }));
                    set(&mut fl, a + 1..b, HIDE);
                    // With the checkbox visible the bullet is redundant.
                    if let Some(l) = R_LIST.captures(line) {
                        set(&mut fl, l.get(2).unwrap().range(), HIDE);
                    }
                    if done {
                        set(&mut fl, b..line.len(), DIM | STRIKE);
                    }
                }
            }
            for r in INLINE_CODE.find_iter(&txt(&m)).map(|x| x.range()).collect::<Vec<_>>() {
                let t = line[r.clone()].chars().take_while(|c| *c == '`').count();
                set(&mut fl, r.clone(), CODE);
                set(&mut fl, r.start..r.start + t, mark);
                set(&mut fl, r.end - t..r.end, mark);
                m[r].fill(b' ');
            }
            for r in R_ESCAPE.find_iter(&txt(&m)).map(|x| x.range()).collect::<Vec<_>>() {
                set(&mut fl, r.start..r.start + 1, mark);
                m[r].fill(b' ');
            }
            for r in R_COMMENT.find_iter(&txt(&m)).map(|x| x.range()).collect::<Vec<_>>() {
                set(&mut fl, r.clone(), DIM | ITALIC);
                m[r].fill(b' ');
            }
            let s = txt(&m);
            for c in WIKI.captures_iter(&s) {
                let r = c.get(0).unwrap().range();
                let shown = match c.get(4) {
                    Some(a) if !a.is_empty() => a.range(),
                    _ => c.get(2).unwrap().start()..r.end - 2,
                };
                set(&mut fl, shown.clone(), LINK);
                set(&mut fl, r.start..shown.start, mark);
                set(&mut fl, shown.end..r.end, mark);
                m[r].fill(b' ');
            }
            let s = txt(&m);
            for c in MDLINK.captures_iter(&s) {
                let r = c.get(0).unwrap().range();
                let shown = c.get(2).unwrap().range();
                if shown.is_empty() {
                    set(&mut fl, r.clone(), LINK);
                } else {
                    set(&mut fl, shown.clone(), LINK);
                    set(&mut fl, r.start..shown.start, mark);
                    set(&mut fl, shown.end..r.end, mark);
                }
                m[r].fill(b' ');
            }
            for (re, f, w) in [
                (&R_MATH2, MATH, 2),
                (&R_MATH, MATH, 1),
                (&R_BI, BOLD | ITALIC, 3),
                (&R_BOLD, BOLD, 2),
                (&R_IT, ITALIC, 1),
                (&R_STRIKE, STRIKE, 2),
                (&R_MARK, MARK, 2),
            ] {
                for r in re.find_iter(&txt(&m)).map(|x| x.range()).collect::<Vec<_>>() {
                    // `$5-$6` are prices.
                    if f == MATH && line.as_bytes().get(r.end).is_some_and(u8::is_ascii_digit) {
                        continue;
                    }
                    set(&mut fl, r.start + w..r.end - w, f);
                    set(&mut fl, r.start..r.start + w, mark);
                    set(&mut fl, r.end - w..r.end, mark);
                    if f == MATH {
                        m[r].fill(b' ');
                    } else {
                        m[r.start..r.start + w].fill(b' ');
                        m[r.end - w..r.end].fill(b' ');
                    }
                }
            }
            let s = txt(&m);
            let mut at = 0;
            while let Some(c) = TAG.captures_at(&s, at) {
                let g = c.get(1).unwrap();
                set(&mut fl, g.start() - 1..g.end(), TAGF);
                at = g.end();
            }
        }
        while fi < o.find.len() && o.find[fi].start < pos {
            let r = &o.find[fi];
            // The text may have changed after the search, on this same frame.
            if text.is_char_boundary(r.start) && text.is_char_boundary(r.end.min(pos)) {
                set(&mut fl, r.start.max(start) - start..r.end.min(pos) - start, FIND);
            }
            fi += 1;
        }
        // Group bytes sharing a style.
        let first = job.sections.len();
        let mut i = 0;
        while i < full.len() {
            let f = fl[i];
            let sub = subst.iter().find(|s| s.0 == i).map(|s| s.1);
            let mut j = i + full[i..].chars().next().map_or(1, char::len_utf8);
            if sub.is_none() {
                while j < full.len() && fl[j] == f && !subst.iter().any(|s| s.0 == j) {
                    j += 1;
                }
            }
            let mut fmt = format(f, level, o);
            if sub.is_some_and(|c| c >= '\u{e000}') {
                fmt.font_id = super::icons::font(o.size * 1.15, full.as_bytes().get(i + 1).is_some_and(|b| *b != b' '));
            }
            match sub {
                Some(c) => job.append(c.encode_utf8(&mut [0; 4]), 0.0, fmt),
                None => job.append(&full[i..j], 0.0, fmt),
            }
            i = j;
        }
        if let Some(s) = job.sections.get_mut(first) {
            s.wrap_indent = indent;
        }
    }
    if text.is_empty() || text.ends_with('\n') {
        job.append("", 0.0, format(0, 0, o));
    }
    job
}

fn format(f: u16, level: u8, o: &Opts) -> TextFormat {
    let t = o.theme;
    let size = if level > 0 { theme::heading_size(level, o.size) } else { o.size };
    if f & HIDE != 0 {
        return TextFormat::simple(FontId::proportional(0.1), Color32::TRANSPARENT);
    }
    let font = if f & (CODE | MATH) != 0 {
        FontId::monospace(size * 0.9)
    } else if level > 0 || f & BOLD != 0 {
        theme::bold(size)
    } else {
        FontId::proportional(size)
    };
    let color = if f & DIM != 0 {
        t.muted
    } else if f & LINK != 0 {
        t.link
    } else if f & (TAGF | ACCENT | MATH) != 0 {
        t.accent
    } else {
        t.text
    };
    let mut fmt = TextFormat::simple(font, color);
    fmt.line_height = Some((size * 1.5).round());
    fmt.italics = f & ITALIC != 0;
    if f & STRIKE != 0 {
        fmt.strikethrough = Stroke::new(1.0, color);
    }
    if f & FIND != 0 {
        fmt.background = t.accent.gamma_multiply(0.45);
    } else if f & MARK != 0 {
        fmt.background = t.mark;
    } else if f & CODE != 0 {
        fmt.background = t.raised;
    }
    fmt
}

// --- Text operations. Indices are in characters, like the cursor's. ---

pub fn byte(text: &str, ch: usize) -> usize {
    text.char_indices().nth(ch).map_or(text.len(), |x| x.0)
}
pub fn chars(text: &str, byte: usize) -> usize {
    text[..byte].chars().count()
}
pub fn line_of(text: &str, ch: usize) -> usize {
    text.chars().take(ch).filter(|c| *c == '\n').count()
}
/// Byte range of the line containing byte `b`, without the newline.
pub fn line_range(text: &str, b: usize) -> Range<usize> {
    let s = text[..b].rfind('\n').map_or(0, |i| i + 1);
    s..text[b..].find('\n').map_or(text.len(), |i| b + i)
}
pub fn line_start_char(text: &str, line: usize) -> usize {
    text.split_inclusive('\n').take(line).map(|l| l.chars().count()).sum()
}

/// Wraps or unwraps the selection. Returns the new selection.
pub fn wrap(text: &mut String, sel: Range<usize>, a: &str, b: &str) -> Range<usize> {
    let (s, e) = (byte(text, sel.start), byte(text, sel.end));
    let (na, nb) = (a.chars().count(), b.chars().count());
    // `**x**` is not `*` + `*x*` + `*`: never strip part of a longer marker.
    let longer = a.len() == 1 && {
        let run = text[..s].chars().rev().take_while(|c| a.starts_with(*c)).count();
        run == 2
    };
    if text[..s].ends_with(a) && text[e..].starts_with(b) && !longer {
        text.replace_range(e..e + b.len(), "");
        text.replace_range(s - a.len()..s, "");
        return sel.start - na..sel.end - na;
    }
    let inner = &text[s..e];
    if inner.len() >= a.len() + b.len() && inner.starts_with(a) && inner.ends_with(b) {
        let new = inner[a.len()..inner.len() - b.len()].to_string();
        text.replace_range(s..e, &new);
        return sel.start..sel.end - na - nb;
    }
    text.insert_str(e, b);
    text.insert_str(s, a);
    sel.start + na..sel.end + na
}

/// Applies `f` to each selected line; the selection then covers the result,
/// or keeps its distance to the end of the line if it was empty.
pub fn map_lines(text: &mut String, sel: Range<usize>, f: impl Fn(&str) -> String) -> Range<usize> {
    let (s, e) = (byte(text, sel.start), byte(text, sel.end));
    let r = line_range(text, s).start..line_range(text, e).end;
    let new = text[r.clone()].split('\n').map(f).collect::<Vec<_>>().join("\n");
    let from_end = chars(&text[r.clone()], r.len()) - (sel.end - chars(text, r.start));
    let start = chars(text, r.start);
    let len = new.chars().count();
    text.replace_range(r, &new);
    if sel.is_empty() {
        let c = start + len.saturating_sub(from_end);
        c..c
    } else {
        start..start + len
    }
}

/// Enter inside a list or quote: continues the marker, or removes an empty one.
pub fn enter(text: &mut String, cur: usize) -> Option<usize> {
    let b = byte(text, cur);
    let r = line_range(text, b);
    let line = &text[r.clone()];
    if parse::mask_code(text).get(r.clone()).is_some_and(|m| m.trim().is_empty()) {
        return None;
    }
    let prefix_len = TASK
        .captures(line)
        .map(|c| c.get(3).unwrap().end())
        .or_else(|| R_LIST.find(line).map(|m| m.end()))
        .or_else(|| R_QUOTE.find(line).map(|m| m.end()))?;
    if b - r.start < prefix_len {
        return None;
    }
    if line[prefix_len..].trim().is_empty() {
        text.replace_range(r.clone(), "");
        return Some(chars(text, r.start));
    }
    let mut p = line[..prefix_len].to_string();
    if TASK.is_match(line)
        && let Some(i) = p.rfind(']')
    {
        let open = p[..i].rfind('[').unwrap_or(0);
        p.replace_range(open..=i, "[ ]");
    }
    if let Some(c) = R_LIST.captures(line)
        && let Ok(n) = c[2].trim_end_matches(['.', ')']).parse::<u64>()
    {
        let g = c.get(2).unwrap();
        let sep = &c[2][c[2].len() - 1..];
        p.replace_range(g.range(), &format!("{}{sep}", n.saturating_add(1)));
    }
    let ins = format!("\n{p}");
    text.insert_str(b, &ins);
    Some(cur + ins.chars().count())
}

pub fn is_list(text: &str, cur: usize) -> bool {
    R_LIST.is_match(&text[line_range(text, byte(text, cur))])
}

pub fn indent(line: &str) -> String {
    format!("\t{line}")
}
pub fn dedent(line: &str) -> String {
    match line.strip_prefix('\t') {
        Some(r) => r.to_string(),
        None => {
            let n = line.chars().take(4).take_while(|c| *c == ' ').count();
            line[n..].to_string()
        }
    }
}

#[derive(Debug, PartialEq, Clone)]
pub enum Complete {
    Note(String),
    Heading(String, String),
    Tag(String),
}

/// Where the text a link completion replaces ends, and what to write after the new target.
pub fn complete_end<'a>(text: &str, b: usize, tail: &'a str) -> (usize, &'a str) {
    let rest = &text[b..];
    let Some(i) = rest.find(['[', ']', '|', '#', '\n']) else { return (b, tail) };
    let line = rest.lines().next().unwrap_or("");
    let closed = line.find("]]").is_some_and(|z| line.find("[[").is_none_or(|o| z < o));
    match &rest[i..] {
        r if r.starts_with("]]") => (b + i + 2, tail),
        // The heading or the shown text stays, with the backslash a table needs.
        r if closed && r.starts_with(['|', '#']) => (b + rest[..i].trim_end_matches('\\').len(), ""),
        _ => (b, tail),
    }
}

/// What is being typed right before the cursor, and from which character.
pub fn completing(text: &str, cur: usize) -> Option<(usize, Complete)> {
    let b = byte(text, cur);
    let s = line_range(text, b).start;
    let before = &text[s..b];
    if parse::mask_code(&text[..b]).len() == b && parse::mask_code(text)[s..b].trim().is_empty() && !before.trim().is_empty() {
        return None;
    }
    if let Some(i) = before.rfind("[[") {
        let q = &before[i + 2..];
        if !q.contains("]]") && !q.contains('|') {
            let at = chars(text, s + i + 2);
            return Some(match q.split_once('#') {
                Some((n, h)) => (at, Complete::Heading(n.into(), h.into())),
                None => (at, Complete::Note(q.into())),
            });
        }
    }
    let i = before.rfind('#')?;
    let q = &before[i + 1..];
    let ok = before[..i].chars().next_back().is_none_or(char::is_whitespace)
        && !q.is_empty()
        && q.chars().all(|c| c.is_alphanumeric() || "_-/".contains(c));
    ok.then(|| (chars(text, s + i + 1), Complete::Tag(q.into())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn galley_preserves_characters() {
        let t = "---\na: 1\n---\n# Résumé **x** ñ\n> quote *a* 😀\n- [x] done [[N#h|aliás]] `c`\n1. one ==m== $x^2$ #tag\n```rs\nfn\n```\n![a](b.png) %%c%%\n";
        for live in [true, false] {
            let o = Opts { theme: &Theme::dark(), size: 16.0, live, active: Some(1..2), find: &[3..9] };
            let j = job(t, &o);
            assert_eq!(j.text.chars().count(), t.chars().count());
            let mut at = 0;
            for s in &j.sections {
                assert_eq!(s.byte_range.start.0, at);
                at = s.byte_range.end.0;
            }
            assert_eq!(at, j.text.len());
        }
    }

    #[test]
    fn formatting() {
        let mut t = "ñ word".to_string();
        let r = wrap(&mut t, 2..6, "**", "**");
        assert_eq!((t.as_str(), r.clone()), ("ñ **word**", 4..8));
        let r2 = wrap(&mut t, r.clone(), "*", "*");
        assert_eq!((t.as_str(), r2.clone()), ("ñ ***word***", 5..9));
        let r = wrap(&mut t, r2, "**", "**");
        assert_eq!((t.as_str(), r), ("ñ *word*", 3..7));
        let mut t = "a\nb\nc".to_string();
        assert_eq!(map_lines(&mut t, 0..3, indent), 0..5);
        assert_eq!(t, "\ta\n\tb\nc");
        assert_eq!(map_lines(&mut t, 1..1, dedent), 0..0);
    }

    #[test]
    fn continues_lists() {
        let mut t = "- [x] é".to_string();
        assert_eq!(enter(&mut t, 7), Some(14));
        assert_eq!(t, "- [x] é\n- [ ] ");
        assert_eq!(enter(&mut t, 14), Some(8));
        assert_eq!(t, "- [x] é\n");
        let mut t = "9. x".to_string();
        enter(&mut t, 4);
        assert_eq!(t, "9. x\n10. ");
        assert_eq!(enter(&mut "normal".to_string(), 3), None);
    }

    #[test]
    fn completion() {
        assert_eq!(completing("ñ [[Ho", 6), Some((4, Complete::Note("Ho".into()))));
        assert_eq!(completing("[[A#b", 5), Some((2, Complete::Heading("A".into(), "b".into()))));
        assert_eq!(completing("x #ta", 5), Some((3, Complete::Tag("ta".into()))));
        assert_eq!(completing("[[A]] x", 7), None);
        assert_eq!(completing("# ", 2), None);
        assert_eq!(completing("```\n[[x\n```", 7), None);
        assert_eq!(complete_end("[[Ab]] [[c]]", 3, "]]"), (6, "]]"));
        assert_eq!(complete_end("[[Ab|c]]", 3, "]]"), (4, ""));
        assert_eq!(complete_end("[[Ab\\|c]]", 3, "]]"), (4, ""));
        assert_eq!(complete_end("[[A b [[c]]", 3, "]]"), (3, "]]"));
    }

    #[test]
    fn outdated_matches_are_harmless() {
        // Found in "é…", before a letter was typed in front.
        let o = Opts { theme: &Theme::dark(), size: 16.0, live: true, active: None, find: std::slice::from_ref(&(0..2)) };
        assert_eq!(job("aé", &o).text, "aé");
    }

    #[test]
    fn callouts_and_escapes() {
        let o = Opts { theme: &Theme::dark(), size: 16.0, live: true, active: None, find: &[] };
        let shown = |t: &str| {
            let j = job(t, &o);
            let seen = j.sections.iter().filter(|s| s.format.font_id.size > 1.0);
            seen.map(|s| &j.text[s.byte_range.start.0..s.byte_range.end.0]).collect::<String>()
        };
        assert_eq!(shown("> [!tip] Before"), "▎ Before");
        assert_eq!(shown("> [!tip]"), "▎ tip");
        assert_eq!(shown(r"\*no\*"), "*no*");
        assert_eq!(shown("$5-$6"), "$5-$6");
    }
}
