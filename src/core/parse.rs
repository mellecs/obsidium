use regex::Regex;
use serde_yaml_ng::Value;
use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::LazyLock;

#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    /// Target without anchor: `Note` or `folder/Note`. Empty = same note.
    pub target: String,
    /// `Heading` or `^block`.
    pub anchor: Option<String>,
    pub alias: Option<String>,
    pub embed: bool,
    pub wiki: bool,
    pub line: usize,
    pub range: Range<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Meta {
    pub props: Vec<(String, Value)>,
    pub aliases: Vec<String>,
    pub tags: BTreeSet<String>,
    pub headings: Vec<Heading>,
    pub links: Vec<Link>,
    pub tasks: (usize, usize),
    pub words: usize,
}

macro_rules! re {
    ($name:ident, $s:expr) => {
        pub static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($s).unwrap());
    };
}
re!(WIKI, r"(!?)\[\[([^\[\]\n|#]*)(?:#([^\[\]\n|]*))?(?:\|([^\[\]\n]*))?\]\]");
re!(MDLINK, r"(!?)\[([^\[\]\n]*)\]\((<[^>\n]+>|[^()\s]+(?:\([^()\s]*\)[^()\s]*)*)(?:\s+\x22[^\x22\n]*\x22)?\)");
re!(TAG, r"(?:^|[\s(,;])#([\p{L}\p{N}_/-]*[\p{L}_/-][\p{L}\p{N}_/-]*)");
re!(HEADING, r"^(#{1,6})[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$");
re!(TASK, r"^(\s*(?:>\s*)*(?:[-*+]|\d+[.)])\s+)\[(.)\](\s|$)");
re!(INLINE_CODE, r"``[^\n]+?``|`[^`\n]+`");

/// Byte range of the properties block, including the `---` lines.
pub fn frontmatter_range(text: &str) -> Option<Range<usize>> {
    let first = text.split_inclusive('\n').next()?;
    if first.trim_end() != "---" || !first.ends_with('\n') {
        return None;
    }
    let mut pos = first.len();
    for l in text[pos..].split_inclusive('\n') {
        pos += l.len();
        if l.trim_end() == "---" {
            return Some(0..pos);
        }
    }
    None
}

pub fn frontmatter(text: &str) -> Vec<(String, Value)> {
    let Some(r) = frontmatter_range(text) else { return vec![] };
    let body = text[r].trim_end();
    let inner = &body[body.find('\n').map_or(0, |i| i + 1)..body.len() - 3];
    match serde_yaml_ng::from_str::<Value>(inner) {
        Ok(Value::Mapping(m)) => {
            m.into_iter().filter_map(|(k, v)| Some((scalar(&k)?, v))).collect()
        }
        _ => vec![],
    }
}

pub fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Null => Some(String::new()),
        _ => None,
    }
}

pub fn list(v: &Value) -> Vec<String> {
    match v {
        Value::Sequence(s) => s.iter().filter_map(scalar).filter(|s| !s.is_empty()).collect(),
        Value::String(s) => {
            s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()
        }
        o => scalar(o).into_iter().filter(|s| !s.is_empty()).collect(),
    }
}

/// Value as editable text; lists are comma separated.
pub fn list_text(v: &Value) -> String {
    match v {
        Value::Sequence(s) => s.iter().filter_map(scalar).collect::<Vec<_>>().join(", "),
        Value::Mapping(_) => serde_yaml_ng::to_string(v).unwrap_or_default().trim().to_string(),
        v => scalar(v).unwrap_or_default(),
    }
}

/// Parses edited text, keeping the type the value had.
pub fn value_from(s: &str, old: Option<&Value>, key: &str) -> Value {
    if old.is_some_and(|o| matches!(o, Value::Mapping(_) | Value::Tagged(_)) || list_text(o) == s) {
        return old.unwrap().clone();
    }
    let is_list = matches!(old, Some(Value::Sequence(_)))
        || (matches!(old, None | Some(Value::Null)) && matches!(key.trim(), "tags" | "aliases"));
    if is_list {
        let item = |x: &str| Value::String(x.trim().to_string());
        return Value::Sequence(s.split(',').filter(|x| !x.trim().is_empty()).map(item).collect());
    }
    match serde_yaml_ng::from_str::<Value>(s) {
        Ok(v @ (Value::Bool(_) | Value::Number(_) | Value::Null)) => v,
        _ => Value::String(s.to_string()),
    }
}

/// Replaces the properties of a note and returns the full text.
pub fn set_frontmatter(text: &str, props: &[(String, Value)]) -> String {
    let body = frontmatter_range(text).map_or(text, |r| &text[r.end..]);
    if props.is_empty() {
        return body.to_string();
    }
    let map: serde_yaml_ng::Mapping =
        props.iter().map(|(k, v)| (Value::String(k.clone()), v.clone())).collect();
    let yaml = serde_yaml_ng::to_string(&map).unwrap_or_default();
    format!("---\n{}\n---\n{}", yaml.trim_end(), body)
}

fn blank(out: &mut [u8], r: Range<usize>) {
    for b in &mut out[r] {
        if *b != b'\n' {
            *b = b' ';
        }
    }
}

/// Code fence marker: returns (character, length).
pub fn fence(line: &str) -> Option<(char, usize)> {
    let t = line.trim_start_matches([' ', '\t', '>']);
    let c = t.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let n = t.chars().take_while(|x| *x == c).count();
    (n >= 3 && !(c == '`' && t[n..].contains('`'))).then_some((c, n))
}

/// Copy of the text with code and properties blanked out (same byte length).
pub fn mask_code(text: &str) -> String {
    let mut out = text.as_bytes().to_vec();
    let mut pos = 0;
    if let Some(r) = frontmatter_range(text) {
        pos = r.end;
        blank(&mut out, r);
    }
    let mut open: Option<(char, usize)> = None;
    for l in text[pos..].split_inclusive('\n') {
        let r = pos..pos + l.len();
        pos = r.end;
        match (open, fence(l)) {
            (None, Some(f)) => {
                open = Some(f);
                blank(&mut out, r);
            }
            (Some(o), f) => {
                if let Some(f) = f
                    && f.0 == o.0
                    && f.1 >= o.1
                {
                    open = None;
                }
                blank(&mut out, r);
            }
            _ => {
                for m in INLINE_CODE.find_iter(l) {
                    blank(&mut out, r.start + m.start()..r.start + m.end());
                }
            }
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        if b[i] == b'%'
            && let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

pub fn is_external(url: &str) -> bool {
    url.starts_with("//")
        || url.find(':').is_some_and(|i| {
            i > 1 && url[..i].chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        })
}

fn non_empty(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

pub fn links(text: &str) -> Vec<Link> {
    links_masked(&mask_code(text))
}

fn links_masked(m: &str) -> Vec<Link> {
    let mut out = vec![];
    let (mut line, mut upto) = (0, 0);
    let mut found: Vec<Link> = vec![];
    for c in WIKI.captures_iter(m) {
        found.push(Link {
            // Tables escape the pipe: [[Note\|alias]]
            target: c[2].trim().trim_end_matches('\\').to_string(),
            anchor: c.get(3).and_then(|x| non_empty(x.as_str().trim_end_matches('\\'))),
            alias: c.get(4).and_then(|x| non_empty(x.as_str())),
            embed: !c[1].is_empty(),
            wiki: true,
            line: 0,
            range: c.get(0).unwrap().range(),
        });
    }
    for c in MDLINK.captures_iter(m) {
        let url = c[3].trim_matches(['<', '>']);
        if is_external(url) {
            continue;
        }
        let url = percent_decode(url);
        let (t, a) = url.split_once('#').map_or((url.as_str(), None), |(t, a)| (t, non_empty(a)));
        found.push(Link {
            target: t.to_string(),
            anchor: a,
            alias: non_empty(&c[2]),
            embed: !c[1].is_empty(),
            wiki: false,
            line: 0,
            range: c.get(0).unwrap().range(),
        });
    }
    found.sort_by_key(|l| l.range.start);
    for mut l in found {
        if l.target.is_empty() && l.anchor.is_none() {
            continue;
        }
        line += m[upto..l.range.start].matches('\n').count();
        upto = l.range.start;
        l.line = line;
        out.push(l);
    }
    out
}

pub fn parse(text: &str) -> Meta {
    let mut meta = Meta { props: frontmatter(text), ..Default::default() };
    for (k, v) in &meta.props {
        match k.to_lowercase().as_str() {
            "tags" | "tag" => {
                for t in list(v).iter().flat_map(|t| t.split_whitespace()) {
                    meta.tags.insert(t.trim_start_matches('#').to_string());
                }
            }
            "aliases" | "alias" => meta.aliases.extend(list(v)),
            _ => {}
        }
    }
    let m = mask_code(text);
    // Links with an anchor ([[A#b]]) must not count as tags.
    for (i, l) in m.lines().enumerate() {
        if let Some(c) = HEADING.captures(l) {
            // The original text keeps inline code in the heading.
            let orig = text.lines().nth(i).unwrap_or(l);
            let orig = HEADING.captures(orig).map_or(c[2].to_string(), |o| o[2].to_string());
            meta.headings.push(Heading {
                level: c[1].len() as u8,
                text: orig.trim().to_string(),
                line: i,
            });
        }
        if let Some(c) = TASK.captures(l) {
            meta.tasks.1 += 1;
            meta.tasks.0 += (&c[2] != " ") as usize;
        }
        if l.contains('#') {
            // Two tags one space apart share their separator: advance manually.
            let mut at = 0;
            while let Some(c) = TAG.captures_at(l, at) {
                let g = c.get(1).unwrap();
                meta.tags.insert(g.as_str().trim_end_matches('/').to_string());
                at = g.end();
            }
        }
    }
    meta.links = links_masked(&m);
    let body = frontmatter_range(text).map_or(text, |r| &text[r.end..]);
    meta.words = body
        .split_whitespace()
        .filter(|w| w.chars().any(|c| c.is_alphanumeric()))
        .count();
    meta
}

/// Plain text of a heading, for comparing anchors.
pub fn anchor_key(s: &str) -> String {
    crate::core::fold(s).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Line (0-based) a heading or `^block` anchor points to.
pub fn anchor_line(text: &str, meta: &Meta, anchor: &str) -> Option<usize> {
    if let Some(id) = anchor.strip_prefix('^') {
        return text.lines().position(|l| {
            l.trim_end().strip_suffix(id).is_some_and(|r| r.ends_with('^'))
        });
    }
    let key = anchor_key(anchor.rsplit('#').next().unwrap_or(anchor));
    meta.headings.iter().find(|h| anchor_key(&h.text) == key).map(|h| h.line)
}

/// Part of the note an anchor points to: section or block.
pub fn section<'a>(text: &'a str, anchor: &str) -> Option<&'a str> {
    let meta = parse(text);
    let line = anchor_line(text, &meta, anchor)?;
    let starts: Vec<usize> =
        std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
    let end = if anchor.starts_with('^') {
        starts.get(line + 1).copied()
    } else {
        let lvl = meta.headings.iter().find(|h| h.line == line)?.level;
        meta.headings.iter().find(|h| h.line > line && h.level <= lvl).map(|h| starts[h.line])
    };
    Some(&text[starts[line]..end.unwrap_or(text.len())])
}

/// Toggles the checkbox on a line, creating it if missing.
pub fn toggle_task(line: &str) -> String {
    if let Some(c) = TASK.captures(line) {
        let mark = if &c[2] == " " { "x" } else { " " };
        let r = c.get(2).unwrap().range();
        return format!("{}{}{}", &line[..r.start], mark, &line[r.end..]);
    }
    let t = line.trim_start();
    let indent = &line[..line.len() - t.len()];
    match t.strip_prefix("- ").or(t.strip_prefix("* ")).or(t.strip_prefix("+ ")) {
        Some(rest) => format!("{indent}{} [ ] {rest}", &t[..1]),
        None => format!("{indent}- [ ] {t}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata() {
        let t = "---\ntags: [one, two/three]\naliases: Other\n---\n# Résumé `x` #\nHello #four #five and [[Note#Sec|al]] ![[img.png]]\n```\n[[no]] #no\n```\n`[[neither]]` [md](a%20b.md) [w](https://x.y)\n- [ ] a\n- [x] b\n";
        let m = parse(t);
        assert_eq!(m.tags.iter().cloned().collect::<Vec<_>>(), ["five", "four", "one", "two/three"]);
        assert_eq!(m.aliases, ["Other"]);
        assert_eq!((m.headings[0].text.as_str(), m.headings[0].line), ("Résumé `x`", 4));
        let l: Vec<_> = m.links.iter().map(|l| (l.target.as_str(), l.line, l.embed)).collect();
        assert_eq!(l, [("Note", 5, false), ("img.png", 5, true), ("a b.md", 9, false)]);
        assert_eq!(m.links[0].anchor.as_deref(), Some("Sec"));
        assert_eq!(m.tasks, (1, 2));
    }

    #[test]
    fn tags_are_not_numeric() {
        let m = parse("#123 #a1 text#no");
        assert_eq!(m.tags.into_iter().collect::<Vec<_>>(), ["a1"]);
    }

    #[test]
    fn sections_and_blocks() {
        let t = "# A\none\n## B\ntwo ^id1\n# C\nthree";
        assert_eq!(section(t, "A"), Some("# A\none\n## B\ntwo ^id1\n"));
        assert_eq!(section(t, "^id1"), Some("two ^id1\n"));
        assert_eq!(section(t, "nothing"), None);
    }

    #[test]
    fn tasks_and_properties() {
        assert_eq!(toggle_task("  - [ ] a"), "  - [x] a");
        assert_eq!(toggle_task("- a"), "- [ ] a");
        let t = set_frontmatter("body", &[("a".into(), Value::from(1))]);
        assert_eq!(t, "---\na: 1\n---\nbody");
        assert_eq!(set_frontmatter(&t, &[]), "body");
    }
}
