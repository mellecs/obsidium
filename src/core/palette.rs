//! Colours of Obsidian themes. Reads the CSS variables a `theme.css` defines and reduces them to
//! a small palette; everything else in the stylesheet is ignored. Nothing here uses the network.
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, OnceLock};

pub type Rgb = [u8; 3];

/// Colours of one appearance, all opaque and checked for legibility.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Palette {
    pub bg: Rgb,
    pub panel: Rgb,
    pub float: Rgb,
    pub raised: Rgb,
    pub border: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    /// `None` when the theme leaves the accent to the app.
    pub accent: Option<Rgb>,
    pub accent_fill: Option<Rgb>,
    pub link: Option<Rgb>,
    pub mark: Option<Rgb>,
    pub danger: Option<Rgb>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug, Default)]
pub struct Entry {
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub license: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark: Option<Palette>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<Palette>,
    /// Installed in the vault rather than part of the catalogue.
    #[serde(skip)]
    pub local: bool,
}

impl Entry {
    /// Value stored in the settings.
    pub fn id(&self) -> String {
        if self.local { format!("vault:{}", self.name) } else { self.name.clone() }
    }
    pub fn get(&self, dark: bool) -> Option<&Palette> {
        if dark { self.dark.as_ref() } else { self.light.as_ref() }
    }
}

// Stored as consecutive hexadecimal colours; `------` stands for a missing one.
impl Serialize for Palette {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let must = [self.bg, self.panel, self.float, self.raised, self.border, self.text, self.muted].map(Some);
        let all = must.into_iter().chain([self.accent, self.accent_fill, self.link, self.mark, self.danger]);
        let hex: String = all.map(|c| c.map_or("------".into(), |[r, g, b]| format!("{r:02x}{g:02x}{b:02x}"))).collect();
        s.serialize_str(&hex)
    }
}
impl<'de> Deserialize<'de> for Palette {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        let bad = || serde::de::Error::custom("not a palette");
        if s.len() != 72 || !s.is_ascii() {
            return Err(bad());
        }
        let at = |i: usize| u32::from_str_radix(&s[i * 6..i * 6 + 6], 16).ok().map(|v| [(v >> 16) as u8, (v >> 8) as u8, v as u8]);
        let must = |i| at(i).ok_or_else(bad);
        Ok(Palette {
            bg: must(0)?,
            panel: must(1)?,
            float: must(2)?,
            raised: must(3)?,
            border: must(4)?,
            text: must(5)?,
            muted: must(6)?,
            accent: at(7),
            accent_fill: at(8),
            link: at(9),
            mark: at(10),
            danger: at(11),
        })
    }
}

/// Community themes bundled with the app; `examples/build_catalog.rs` makes the file.
pub fn catalog() -> &'static [Entry] {
    static ALL: OnceLock<Vec<Entry>> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("../../assets/themes.json")).unwrap_or_default())
}

/// Themes Obsidian installed in this vault, and the names of those that cannot be used.
pub fn installed(root: &Path) -> (Vec<Entry>, Vec<String>) {
    let (mut ok, mut bad) = (vec![], vec![]);
    for e in std::fs::read_dir(root.join(".obsidian/themes")).into_iter().flatten().flatten() {
        let file = e.path().join("theme.css");
        if !std::fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() < 8 << 20) {
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        let css = std::fs::read(&file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        let (dark, light) = read(&css);
        if dark.is_none() && light.is_none() {
            bad.push(name);
            continue;
        }
        let manifest: serde_json::Value =
            std::fs::read(e.path().join("manifest.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let author = manifest["author"].as_str().unwrap_or_default().to_string();
        ok.push(Entry { name, author, dark, light, local: true, ..Default::default() });
    }
    ok.sort_by_key(|e| super::fold(&e.name));
    bad.sort();
    (ok, bad)
}

/// Dark and light palettes of a stylesheet.
pub fn read(css: &str) -> (Option<Palette>, Option<Palette>) {
    let rules = rules(css);
    (Vars::new(&rules, true).palette(), Vars::new(&rules, false).palette())
}

// --- Stylesheet ---

struct Rule<'a> {
    selectors: &'a str,
    /// Custom properties: name without `--`, value.
    vars: Vec<(&'a str, &'a str)>,
}

/// End of the text that starts at `from`, up to a byte in `stop` outside quotes and brackets.
fn until(s: &[u8], mut i: usize, stop: &[u8]) -> usize {
    let (mut quote, mut depth) = (0u8, 0i32);
    while i < s.len() {
        let c = s[i];
        if c == b'\\' {
            i += 2;
            continue;
        }
        if quote != 0 {
            // An unterminated string ends with its line.
            if c == quote || c == b'\n' {
                quote = 0;
            }
        } else if depth <= 0 && stop.contains(&c) {
            return i;
        } else {
            match c {
                b'"' | b'\'' => quote = c,
                b'(' => depth += 1,
                b')' => depth -= 1,
                // A stray bracket must not swallow the rest of the file.
                b'{' | b'}' => depth = 0,
                _ => {}
            }
            if depth <= 0 && stop.contains(&c) {
                return i;
            }
        }
        i += 1;
    }
    s.len()
}

fn rules(css: &str) -> Vec<Rule<'_>> {
    static COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)/\*.*?\*/").unwrap());
    let s = css.as_bytes();
    // Comments are skipped in place so the slices can keep borrowing the original text.
    let comments: Vec<_> = COMMENT.find_iter(css).map(|m| m.range()).collect();
    let skip = |mut i: usize| {
        loop {
            while i < s.len() && (s[i].is_ascii_whitespace() || s[i] == b';') {
                i += 1;
            }
            match comments.binary_search_by_key(&i, |c| c.start) {
                Ok(k) => i = comments[k].end,
                Err(_) => return i,
            }
        }
    };
    let clean = |a: usize, b: usize| css.get(a..b).unwrap_or("").trim();
    let mut out = vec![];
    let mut i = 0;
    loop {
        i = skip(i);
        if i >= s.len() {
            return out;
        }
        if s[i] == b'}' {
            i += 1;
            continue;
        }
        let open = until(s, i, b"{;}");
        if open >= s.len() || s[open] != b'{' {
            i = open + 1;
            continue;
        }
        let selectors = clean(i, open);
        i = open + 1;
        if selectors.starts_with("@supports") || selectors.starts_with("@layer") {
            continue;
        }
        let keep = !selectors.starts_with('@');
        let mut vars = vec![];
        // Body, skipping nested rules.
        loop {
            i = skip(i);
            if i >= s.len() || s[i] == b'}' {
                i += 1;
                break;
            }
            let end = until(s, i, b"{;}");
            if end < s.len() && s[end] == b'{' {
                let mut depth = 1;
                i = end + 1;
                while i < s.len() && depth > 0 {
                    i = until(s, i, b"{}");
                    depth += match s.get(i) {
                        Some(b'{') => 1,
                        _ => -1,
                    };
                    i += 1;
                }
                continue;
            }
            if keep && let Some((k, v)) = clean(i, end).split_once(':') && let Some(k) = k.trim().strip_prefix("--") {
                vars.push((k, v.trim()));
            }
            i = end;
        }
        if !vars.is_empty() {
            out.push(Rule { selectors, vars });
        }
    }
}

/// Whether a selector applies to a plain window in this appearance, and how strongly.
/// Classes that people switch on through plugins count as off.
fn applies(sel: &str, dark: bool) -> Option<(u8, u8)> {
    static NOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r":not\(([^()]*)\)").unwrap());
    let (mine, other) = if dark { ("theme-dark", "theme-light") } else { ("theme-light", "theme-dark") };
    let mut extra = 0;
    for c in NOT.captures_iter(sel) {
        if c[1].contains(mine) {
            return None;
        }
        extra += !c[1].contains(other) as u8 + 1;
    }
    let plain = NOT.replace_all(sel, "");
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let last = plain.strip_prefix("html ").or(plain.strip_prefix(":root ")).unwrap_or(&plain);
    // `body` inherits from the root element, so anything set on it wins.
    Some(match last {
        ":root" | "html" => (0, extra),
        "body" => (1, extra),
        l if l.strip_prefix('.') == Some(mine) => (1, 2 + extra),
        l if l.strip_prefix("body.") == Some(mine) => (1, 3 + extra),
        _ => return None,
    })
}

struct Vars<'a> {
    map: HashMap<&'a str, &'a str>,
    dark: bool,
}

type Rgba = [f32; 4];

const BASES: [(&str, &str, &str); 12] = [
    ("color-base-00", "#1e1e1e", "#ffffff"),
    ("color-base-05", "#212121", "#fcfcfc"),
    ("color-base-10", "#242424", "#fafafa"),
    ("color-base-20", "#262626", "#f6f6f6"),
    ("color-base-25", "#2a2a2a", "#e3e3e3"),
    ("color-base-30", "#363636", "#e0e0e0"),
    ("color-base-35", "#3f3f3f", "#d4d4d4"),
    ("color-base-40", "#555555", "#bdbdbd"),
    ("color-base-50", "#666666", "#ababab"),
    ("color-base-60", "#999999", "#707070"),
    ("color-base-70", "#bababa", "#5a5a5a"),
    ("color-base-100", "#dadada", "#222222"),
];

/// How the documented variables depend on each other when a theme leaves one out.
fn default_var(name: &str, dark: bool) -> Option<&'static str> {
    if let Some(b) = BASES.iter().find(|b| b.0 == name) {
        return Some(if dark { b.1 } else { b.2 });
    }
    Some(match name {
        "background-primary" => "var(--color-base-00)",
        "background-primary-alt" => "var(--color-base-10)",
        "background-secondary" => "var(--color-base-20)",
        "background-modifier-border" => "var(--color-base-30)",
        "text-normal" => "var(--color-base-100)",
        "text-muted" => "var(--color-base-70)",
        "text-faint" => "var(--color-base-50)",
        "color-accent" => "hsl(var(--accent-h), var(--accent-s), var(--accent-l))",
        "text-accent" | "interactive-accent" => "var(--color-accent)",
        "link-color" => "var(--text-accent)",
        "text-error" => "var(--color-red)",
        "text-highlight-bg" => "rgba(var(--color-yellow-rgb), 0.4)",
        _ => return None,
    })
}

impl<'a> Vars<'a> {
    fn new(rules: &[Rule<'a>], dark: bool) -> Self {
        let mut best: HashMap<&str, ((bool, u8, u8), &str)> = HashMap::new();
        for r in rules {
            let Some((level, weight)) = split_top(r.selectors, ',').into_iter().filter_map(|s| applies(s.trim(), dark)).max() else { continue };
            for (k, v) in &r.vars {
                let (v, loud) = v.strip_suffix("!important").map_or((*v, false), |v| (v.trim(), true));
                let rank = (loud, level, weight);
                // Later rules win ties.
                if best.get(k).is_none_or(|b| rank >= b.0) {
                    best.insert(k, (rank, v));
                }
            }
        }
        Vars { map: best.into_iter().map(|(k, v)| (k, v.1)).collect(), dark }
    }

    /// Replaces every `var()`. Depth and size are limited: files may be hostile or circular.
    fn expand(&self, s: &str, depth: u8) -> Option<String> {
        let Some(at) = s.find("var(") else { return Some(s.to_string()) };
        if depth > 24 || s.len() > 2000 {
            return None;
        }
        let inner = at + 4;
        let end = close(s, inner)?;
        let (name, fallback) = s[inner..end].split_once(',').map_or((&s[inner..end], None), |(a, b)| (a, Some(b)));
        let name = name.trim().strip_prefix("--")?;
        let value = self.map.get(name).copied().or(fallback).or(default_var(name, self.dark))?;
        let value = self.expand(value.trim(), depth + 1)?;
        self.expand(&format!("{}{}{}", &s[..at], value, &s[end + 1..]), depth + 1)
    }

    fn color(&self, name: &str) -> Option<Rgba> {
        color(&self.expand(&format!("var(--{name})"), 0)?, 0)
    }

    fn palette(&self) -> Option<Palette> {
        // Without a background of its own a stylesheet is not a colour theme for this appearance.
        if !["background-primary", "color-base-00"].iter().any(|v| self.map.contains_key(v)) {
            return None;
        }
        let ground = if self.dark { [0.0, 0.0, 0.0] } else { [1.0, 1.0, 1.0] };
        let bg = over(self.color("background-primary")?, ground);
        let on = |n: &str, under| self.color(n).filter(|c| c[3] > 0.02).map(|c| over(c, under));
        let panel = on("background-secondary", bg).unwrap_or(bg);
        let text = on("text-normal", bg)?;
        let float = mix(bg, if self.dark { text } else { [1.0; 3] }, if self.dark { 0.06 } else { 0.5 });
        let mut raised = mix(panel, text, 0.12);
        if [bg, panel, float, raised].iter().any(|s| contrast(text, *s) < 4.5) {
            raised = mix(panel, text, 0.06);
        }
        let all = [bg, panel, float, raised];
        let text = legible(text, &all)?;
        let muted = legible(on("text-muted", bg).unwrap_or(mix(bg, text, 0.7)), &all)?;
        let border = on("background-modifier-border", bg).filter(|b| contrast(*b, bg) > 1.08).unwrap_or(mix(bg, text, 0.14));
        let own = |names: &[&str]| names.iter().any(|n| self.map.contains_key(n));
        let set = own(&["text-accent", "interactive-accent", "color-accent", "accent-h"]);
        let accent = on("text-accent", bg).or(on("interactive-accent", bg)).filter(|_| set);
        let fill = on("interactive-accent", bg).or(accent).filter(|_| set);
        let link = on("link-color", bg).filter(|_| set || own(&["link-color"]));
        let mark = on("text-highlight-bg", bg).map(|m| (0..=20).map(|i| mix(m, bg, i as f32 / 20.0)).find(|m| contrast(text, *m) >= 4.5).unwrap_or(bg));
        let danger = on("text-error", bg);
        Some(Palette {
            bg: bytes(bg),
            panel: bytes(panel),
            float: bytes(float),
            raised: bytes(raised),
            border: bytes(border),
            text: bytes(text),
            muted: bytes(muted),
            accent: accent.and_then(|c| legible(c, &all)).map(bytes),
            accent_fill: fill.and_then(|c| (0..=20).map(|i| mix(c, [0.0; 3], i as f32 / 20.0)).find(|c| contrast([1.0; 3], *c) >= 4.6)).map(bytes),
            link: link.and_then(|c| legible(c, &all)).map(bytes),
            mark: mark.map(bytes),
            danger: danger.and_then(|c| legible(c, &all)).map(bytes),
        })
    }
}

// --- Colours ---

/// Position of the bracket closing the one just before `from`.
fn close(s: &str, from: usize) -> Option<usize> {
    let mut depth = 1;
    for (i, c) in s[from..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Some(from + i);
        }
    }
    None
}

fn split_top(s: &str, sep: char) -> Vec<&str> {
    let (mut out, mut depth, mut from) = (vec![], 0, 0);
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            c if c == sep && depth == 0 => {
                out.push(&s[from..i]);
                from = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&s[from..]);
    out
}

/// Colour without variables, including `calc()` inside it and `color-mix()`.
fn color(s: &str, depth: u8) -> Option<Rgba> {
    let mut s = s.trim().to_string();
    if depth > 6 {
        return None;
    }
    while let Some(at) = s.find("calc(") {
        let end = close(&s, at + 5)?;
        let v = calc(&s[at + 5..end])?;
        s.replace_range(at..=end, &v);
    }
    if let Some(args) = s.strip_prefix("color-mix(").and_then(|x| x.strip_suffix(')')) {
        let parts = split_top(args, ',');
        let [_, a, b] = parts[..] else { return None };
        let part = |p: &str| -> Option<(Rgba, Option<f32>)> {
            let p = p.trim();
            match p.rsplit_once(char::is_whitespace) {
                Some((c, k)) if k.ends_with('%') => Some((color(c, depth + 1)?, Some(k.trim_end_matches('%').parse::<f32>().ok()? / 100.0))),
                _ => Some((color(p, depth + 1)?, None)),
            }
        };
        let ((a, ka), (b, kb)) = (part(a)?, part(b)?);
        let k = kb.or(ka.map(|k| 1.0 - k)).unwrap_or(0.5).clamp(0.0, 1.0);
        let alpha = a[3] + (b[3] - a[3]) * k;
        // Mixed with premultiplied alpha, so `transparent` fades instead of darkening.
        let f = |i: usize| if alpha > 0.0 { (a[i] * a[3] * (1.0 - k) + b[i] * b[3] * k) / alpha } else { 0.0 };
        return Some([f(0), f(1), f(2), alpha]);
    }
    let c = csscolorparser::parse(&s).ok()?;
    let c = [c.r, c.g, c.b, c.a].map(|v| v as f32);
    c.iter().all(|v| v.is_finite()).then(|| c.map(|v| v.clamp(0.0, 1.0)))
}

/// Arithmetic on numbers that share a unit (`%`, `deg` or none).
fn calc(s: &str) -> Option<String> {
    struct P<'a> {
        s: &'a [u8],
        i: usize,
        unit: &'static str,
        depth: u8,
    }
    impl P<'_> {
        fn peek(&mut self) -> Option<u8> {
            while self.s.get(self.i).is_some_and(u8::is_ascii_whitespace) {
                self.i += 1;
            }
            self.s.get(self.i).copied()
        }
        fn sum(&mut self) -> Option<f32> {
            let mut v = self.product()?;
            while let Some(c @ (b'+' | b'-')) = self.peek() {
                self.i += 1;
                let r = self.product()?;
                v += if c == b'+' { r } else { -r };
            }
            Some(v)
        }
        fn product(&mut self) -> Option<f32> {
            let mut v = self.value()?;
            while let Some(c @ (b'*' | b'/')) = self.peek() {
                self.i += 1;
                let r = self.value()?;
                v = if c == b'*' { v * r } else { v / r };
            }
            Some(v)
        }
        fn value(&mut self) -> Option<f32> {
            if self.peek()? == b'(' {
                self.i += 1;
                self.depth += 1;
                if self.depth > 20 {
                    return None;
                }
                let v = self.sum()?;
                (self.peek()? == b')').then_some(())?;
                self.i += 1;
                return Some(v);
            }
            let from = self.i;
            self.i += matches!(self.s[from], b'+' | b'-') as usize;
            while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
                self.i += 1;
            }
            let v = std::str::from_utf8(&self.s[from..self.i]).ok()?.parse().ok()?;
            for u in ["%", "deg"] {
                if self.s[self.i..].starts_with(u.as_bytes()) {
                    self.i += u.len();
                    self.unit = u;
                }
            }
            Some(v)
        }
    }
    // `calc()` may be nested; inside another one it is just a bracket.
    let flat = s.replace("calc(", "(");
    let mut p = P { s: flat.as_bytes(), i: 0, unit: "", depth: 0 };
    let v = p.sum()?;
    (p.peek().is_none() && v.is_finite()).then(|| format!("{v}{}", p.unit))
}

fn mix(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}
fn over(c: Rgba, under: [f32; 3]) -> [f32; 3] {
    mix(under, [c[0], c[1], c[2]], c[3])
}
fn bytes(c: [f32; 3]) -> Rgb {
    c.map(|v| (v * 255.0).round() as u8)
}

pub fn luminance(c: [f32; 3]) -> f32 {
    let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}
fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Nudges a colour towards white or black until it reads on every surface (WCAG AA).
fn legible(c: [f32; 3], on: &[[f32; 3]]) -> Option<[f32; 3]> {
    let worst = |c: [f32; 3]| on.iter().map(|s| contrast(c, *s)).fold(f32::MAX, f32::min);
    let end = if worst([1.0; 3]) > worst([0.0; 3]) { [1.0; 3] } else { [0.0; 3] };
    // Slightly above 4.5 so rounding to bytes stays on the right side.
    (0..=40).map(|i| mix(c, end, i as f32 / 40.0)).find(|c| worst(*c) >= 4.55)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_variables() {
        let css = r#"
            @charset "utf-8";
            /* --background-primary: red; } */
            :root { --base: 220; --sat: 20%; --icon: url("data:image/svg+xml;utf8,<svg>{}</svg>"); }
            @media print { .theme-dark { --background-primary: white; } }
            body:not(.plain) { --background-secondary: hsl(var(--base), var(--sat), calc(10% + 2% * 2)); }
            .theme-dark, .other { --background-primary: hsl(var(--base) var(--sat) 10%); --text-normal: #EEE !important;
                &.nested { --text-normal: red; } --accent: 255, 128, 0; }
            .theme-dark.extra { --background-primary: red; }
            .theme-dark { --text-normal: blue; --interactive-accent: rgb(var(--accent)); --text-muted: var(--nope, color-mix(in srgb, white 80%, black)); }
            .theme-light { --text-normal: black }
        "#;
        let (d, l) = read(css);
        let d = d.unwrap();
        assert_eq!((d.bg, d.panel, d.text, d.muted), ([20, 24, 31], [29, 33, 43], [238, 238, 238], [204, 204, 204]));
        assert_eq!(d.accent, Some([255, 131, 6]), "the interactive accent, nudged until it reads");
        assert!(l.is_none(), "no light background, no light theme");
    }

    #[test]
    fn survives_bad_files() {
        for css in [
            "",
            "{{{{",
            "}}}}",
            ".theme-dark{--background-primary:var(--a);--a:var(--background-primary)}",
            ".theme-dark{--background-primary:calc(((((;}",
            ".theme-dark{--background-primary:hsl(1,calc(1%/0),2%)}",
            ".theme-dark{--a:'\n;--background-primary:#111",
            ".theme-dark{--background-primary:color-mix(in srgb,é)}é\\",
        ] {
            read(css);
        }
        // Would double in size at every step.
        let mut bomb = String::from(".theme-dark{--background-primary:var(--v0);");
        for i in 0..60 {
            bomb += &format!("--v{i}:var(--v{0}) var(--v{0});", i + 1);
        }
        assert!(read(&(bomb + "}")).0.is_none());
    }

    #[test]
    fn catalog_is_legible() {
        let all = catalog();
        assert!(all.len() > 300, "{}", all.len());
        let f = |c: Rgb| c.map(|v| v as f32 / 255.0);
        for e in all {
            assert!(!e.name.is_empty() && !e.author.is_empty() && !e.repo.is_empty() && !e.license.is_empty(), "{e:?}");
            assert!(e.dark.is_some() || e.light.is_some());
            for p in [&e.dark, &e.light].into_iter().flatten() {
                for s in [p.bg, p.panel, p.float, p.raised] {
                    for c in [Some(p.text), Some(p.muted), p.accent, p.link, p.danger].into_iter().flatten() {
                        assert!(contrast(f(c), f(s)) >= 4.5, "{}: {c:?} on {s:?}", e.name);
                    }
                }
                assert!(p.accent_fill.is_none_or(|c| contrast([1.0; 3], f(c)) >= 4.5), "{}", e.name);
                assert!(p.mark.is_none_or(|c| contrast(f(p.text), f(c)) >= 4.4), "{}", e.name);
            }
        }
    }
}
