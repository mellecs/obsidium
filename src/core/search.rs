//! Search: `word "exact phrase" -exclude OR file: path: tag: line:(…) task: [prop:value] /regex/`
use super::vault::{Kind, Vault};
use super::{file_name, fold};
use regex::Regex;

#[derive(Debug)]
enum Term {
    Text(String),
    Re(Regex),
    File(String),
    Path(String),
    Tag(String),
    Line(Vec<String>),
    /// None = any, Some(false) = to do, Some(true) = done
    Task(Option<bool>, String),
    Prop(String, Option<String>),
}

/// Disjunction of conjunctions of (negated, term).
#[derive(Debug, Default)]
pub struct Query(Vec<Vec<(bool, Term)>>);

pub struct Hit {
    pub path: String,
    /// (line, text)
    pub lines: Vec<(usize, String)>,
    pub count: usize,
}

fn tokens(q: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut close: Option<char> = None;
    let mut esc = false;
    for c in q.chars() {
        if let Some(e) = close {
            cur.push(c);
            if c == e && !esc {
                close = None;
            }
            esc = c == '\\' && !esc;
            continue;
        }
        if c.is_whitespace() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            continue;
        }
        let start = matches!(cur.as_str(), "" | "-");
        close = match c {
            '"' => Some('"'),
            '(' => Some(')'),
            '[' if start => Some(']'),
            '/' if start => Some('/'),
            _ => None,
        };
        cur.push(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

impl Query {
    pub fn parse(q: &str) -> Result<Query, String> {
        let mut groups = vec![vec![]];
        for t in tokens(q) {
            if t == "OR" {
                groups.push(vec![]);
                continue;
            }
            let (neg, t) = match t.strip_prefix('-') {
                Some(r) if !r.is_empty() => (true, r),
                _ => (false, t.as_str()),
            };
            let un = |s: &str| fold(s.trim_matches('"'));
            let term = if let Some(r) = t.strip_prefix('/').and_then(|r| r.strip_suffix('/')).filter(|r| !r.is_empty()) {
                Term::Re(Regex::new(&format!("(?i){r}")).map_err(|e| format!("Invalid expression: {e}"))?)
            } else if let Some(r) = t.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
                match r.split_once(':') {
                    Some((k, v)) => Term::Prop(fold(k.trim()), Some(un(v.trim()))),
                    None => Term::Prop(fold(r.trim()), None),
                }
            } else {
                match t.split_once(':') {
                    Some(("file", v)) => Term::File(un(v)),
                    Some(("path", v)) => Term::Path(un(v)),
                    Some(("tag", v)) => Term::Tag(un(v.trim_start_matches('#'))),
                    Some(("line", v)) => Term::Line(
                        tokens(v.trim_start_matches('(').trim_end_matches(')')).iter().map(|x| un(x)).collect(),
                    ),
                    Some(("task", v)) => Term::Task(None, un(v)),
                    Some(("task-todo", v)) => Term::Task(Some(false), un(v)),
                    Some(("task-done", v)) => Term::Task(Some(true), un(v)),
                    _ => Term::Text(un(t)),
                }
            };
            groups.last_mut().unwrap().push((neg, term));
        }
        groups.retain(|g| !g.is_empty());
        Ok(Query(groups))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn run(&self, v: &Vault, limit: usize) -> Vec<Hit> {
        let mut out = vec![];
        for (path, f) in v.files.iter().filter(|(_, f)| matches!(f.kind, Kind::Note | Kind::Canvas)) {
            let folded: Vec<String> = f.text.lines().map(fold).collect();
            let name = fold(file_name(path));
            let mut matched = false;
            let mut lines = std::collections::BTreeSet::new();
            for g in &self.0 {
                let mut hits = vec![];
                let ok = g.iter().all(|(neg, t)| {
                    let mut l = vec![];
                    let mut by = |p: &dyn Fn(usize, &str) -> bool| {
                        l.extend(folded.iter().enumerate().filter(|(i, x)| p(*i, x)).map(|(i, _)| i));
                        !l.is_empty()
                    };
                    let m = match t {
                        Term::Text(s) => by(&|_, x| x.contains(s.as_str())) || name.contains(s.as_str()),
                        Term::Re(r) => {
                            l.extend(f.text.lines().enumerate().filter(|(_, x)| r.is_match(x)).map(|(i, _)| i));
                            !l.is_empty()
                        }
                        Term::File(s) => name.contains(s.as_str()),
                        Term::Path(s) => fold(path).contains(s.as_str()),
                        Term::Tag(s) => {
                            let tag = format!("#{s}");
                            by(&|_, x| x.contains(&tag));
                            f.meta.tags.iter().any(|t| {
                                fold(t).strip_prefix(s.as_str()).is_some_and(|r| r.is_empty() || r.starts_with('/'))
                            })
                        }
                        Term::Line(w) => by(&|_, x| w.iter().all(|w| x.contains(w.as_str()))),
                        Term::Task(st, s) => by(&|_, x| {
                            super::parse::TASK.captures(x).is_some_and(|c| {
                                st.is_none_or(|d| d == (&c[2] != " ")) && x.contains(s.as_str())
                            })
                        }),
                        Term::Prop(k, val) => f.meta.props.iter().any(|(pk, pv)| {
                            fold(pk) == *k
                                && val.as_ref().is_none_or(|val| {
                                    super::parse::list(pv).iter().any(|x| fold(x).contains(val.as_str()))
                                })
                        }),
                    };
                    if !neg {
                        hits.extend(l);
                    }
                    m != *neg
                });
                if ok {
                    matched = true;
                    lines.extend(hits);
                }
            }
            if matched {
                let count = lines.len();
                let src: Vec<&str> = f.text.lines().collect();
                let lines = lines.into_iter().take(20).map(|i| (i, src[i].trim().to_string())).collect();
                out.push(Hit { path: path.clone(), lines, count });
                if out.len() >= limit {
                    break;
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operators() {
        let d = tempfile::tempdir().unwrap();
        let w = |p: &str, t: &str| std::fs::write(d.path().join(p), t).unwrap();
        w("dogs.md", "---\nstatus: active\n---\nThe dog eats\n- [ ] buy bread\n#home/kitchen");
        w("cats.md", "The cat sleeps\nthe dog jumps 42");
        let v = Vault::open(d.path()).unwrap();
        let q = |s: &str| {
            Query::parse(s).unwrap().run(&v, 99).into_iter().map(|h| h.path).collect::<Vec<_>>().join(",")
        };
        assert_eq!(q("DOG"), "cats.md,dogs.md");
        assert_eq!(q("dog -cat"), "dogs.md");
        assert_eq!(q("\"cat sleeps\""), "cats.md");
        assert_eq!(q("cat OR bread"), "cats.md,dogs.md");
        assert_eq!(q("line:(dog jumps)"), "cats.md");
        assert_eq!(q("line:(cat jumps)"), "");
        assert_eq!(q("tag:#home"), "dogs.md");
        assert_eq!(q("tag:hom"), "");
        assert_eq!(q("task-todo:bread"), "dogs.md");
        assert_eq!(q("task-done:bread"), "");
        assert_eq!(q("[status:active]"), "dogs.md");
        assert_eq!(q("/\\d{2}/"), "cats.md");
        assert_eq!(q("file:dogs dog"), "dogs.md");
        assert!(Query::parse("/(/").is_err());
    }
}
