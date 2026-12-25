use super::parse::{self, Link, Meta};
use super::{ext, file_name, fold, join, parent, stem};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

pub const DIR: &str = ".obsidium";
/// Folder name before the app was renamed.
const OLD_DIR: &str = ".obsidianrust";

/// Moves a folder to its new name unless that one exists already.
pub(super) fn adopt(old: &Path, new: &Path) {
    if old.is_dir() && !new.exists() {
        // If this fails the app starts with default settings and the old folder stays intact.
        let _ = std::fs::rename(old, new);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Note,
    Canvas,
    Image,
    Other,
}

pub fn kind(path: &str) -> Kind {
    match ext(path).as_str() {
        "md" => Kind::Note,
        "canvas" => Kind::Canvas,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => Kind::Image,
        _ => Kind::Other,
    }
}

pub struct Entry {
    pub kind: Kind,
    pub mtime: SystemTime,
    pub size: u64,
    pub text: String,
    pub meta: Meta,
}

pub struct Vault {
    pub root: PathBuf,
    pub files: BTreeMap<String, Entry>,
    pub folders: BTreeSet<String>,
    /// folded name (with and without .md) and aliases -> paths
    names: HashMap<String, Vec<String>>,
    /// target -> sources
    back: HashMap<String, BTreeSet<String>>,
    /// Changes on every modification; used to invalidate caches.
    pub rev: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mention {
    pub path: String,
    pub line: usize,
    pub text: String,
}

fn err(m: impl Into<String>) -> io::Error {
    io::Error::other(m.into())
}

/// Atomic write: temporary file in the same folder, then rename.
pub fn atomic_write(path: &Path, data: &[u8]) -> io::Result<()> {
    // Write through a symlink instead of replacing it.
    let path = &std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let dir = path.parent().ok_or_else(|| err("path has no folder"))?;
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("f");
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let res = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        if let Ok(m) = std::fs::metadata(path) {
            std::fs::set_permissions(&tmp, m.permissions())?;
        }
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

impl Vault {
    pub fn open(root: &Path) -> io::Result<Self> {
        let root = root.canonicalize()?;
        if !root.is_dir() {
            return Err(err("a vault must be a folder"));
        }
        adopt(&root.join(OLD_DIR), &root.join(DIR));
        let mut v = Vault {
            root,
            files: BTreeMap::new(),
            folders: BTreeSet::new(),
            names: HashMap::new(),
            back: HashMap::new(),
            rev: 0,
        };
        v.refresh();
        Ok(v)
    }

    /// Absolute path; rejects anything outside the vault.
    pub fn abs(&self, rel: &str) -> io::Result<PathBuf> {
        let p = Path::new(rel);
        if rel.is_empty() || !p.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(err(format!("invalid path: {rel}")));
        }
        Ok(self.root.join(p))
    }

    /// Syncs with the disk. Returns the paths that changed.
    pub fn refresh(&mut self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut folders = BTreeSet::new();
        let mut changed = vec![];
        let walk = walkdir::WalkDir::new(&self.root)
            .into_iter()
            .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'));
        for e in walk.flatten() {
            let Some(rel) = e.path().strip_prefix(&self.root).ok().and_then(|p| p.to_str()) else {
                continue;
            };
            if rel.is_empty() {
                continue;
            }
            if e.file_type().is_dir() {
                folders.insert(rel.to_string());
                continue;
            }
            let Ok(md) = std::fs::metadata(e.path()) else { continue };
            if !md.is_file() {
                continue;
            }
            seen.insert(rel.to_string());
            let mtime = md.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            if self.files.get(rel).is_some_and(|f| f.mtime == mtime && f.size == md.len()) {
                continue;
            }
            let k = kind(rel);
            let text = if matches!(k, Kind::Note | Kind::Canvas) {
                match std::fs::read(e.path()) {
                    Ok(b) => String::from_utf8_lossy(&b).into_owned(),
                    Err(_) => continue,
                }
            } else {
                String::new()
            };
            let meta = Self::meta_for(k, &text);
            self.files.insert(rel.to_string(), Entry { kind: k, mtime, size: md.len(), text, meta });
            changed.push(rel.to_string());
        }
        let gone: Vec<String> = self.files.keys().filter(|k| !seen.contains(*k)).cloned().collect();
        for g in gone {
            self.files.remove(&g);
            changed.push(g);
        }
        if !changed.is_empty() || folders != self.folders || self.rev == 0 {
            self.folders = folders;
            self.reindex();
        }
        changed.sort();
        changed
    }

    fn meta_for(k: Kind, text: &str) -> Meta {
        match k {
            Kind::Note => parse::parse(text),
            Kind::Canvas => Meta { links: super::canvas::links(text), ..Default::default() },
            _ => Meta::default(),
        }
    }

    fn reindex(&mut self) {
        self.names.clear();
        for (p, f) in &self.files {
            let mut add = |k: String| {
                let v = self.names.entry(k).or_default();
                if !v.contains(p) {
                    v.push(p.clone());
                }
            };
            add(fold(file_name(p)));
            if f.kind == Kind::Note {
                add(fold(stem(p)));
            }
        }
        // Aliases go last: a real name always wins.
        for (p, f) in &self.files {
            for a in &f.meta.aliases {
                let v = self.names.entry(fold(a)).or_default();
                if v.is_empty() {
                    v.push(p.clone());
                }
            }
        }
        let mut back: HashMap<String, BTreeSet<String>> = HashMap::new();
        for (p, f) in &self.files {
            for l in &f.meta.links {
                if let Some(t) = self.resolve(&l.target, p)
                    && t != *p
                {
                    back.entry(t).or_default().insert(p.clone());
                }
            }
        }
        self.back = back;
        self.rev += 1;
    }

    /// Resolves a link target to an existing path.
    pub fn resolve(&self, target: &str, from: &str) -> Option<String> {
        if target.is_empty() {
            return Some(from.to_string());
        }
        let t = target.trim_start_matches('/');
        // Relative to the source note (markdown links), with `.` and `..`.
        let mut parts: Vec<&str> = parent(from).split('/').filter(|s| !s.is_empty()).collect();
        let mut ok = !target.starts_with('/');
        for c in t.split('/') {
            match c {
                "" | "." => {}
                ".." => ok &= parts.pop().is_some(),
                c => parts.push(c),
            }
        }
        let rel = parts.join("/");
        for base in [Some(t), ok.then_some(rel.as_str())].into_iter().flatten() {
            for cand in [base.to_string(), format!("{base}.md")] {
                if self.files.contains_key(&cand) {
                    return Some(cand);
                }
            }
        }
        let cands = self.names.get(&fold(file_name(t)))?;
        let suffix = fold(t);
        let here = parent(from);
        cands
            .iter()
            .filter(|c| {
                if !t.contains('/') {
                    return true;
                }
                let c = fold(c);
                let c2 = c.strip_suffix(".md").unwrap_or(&c);
                [c.as_str(), c2]
                    .iter()
                    .any(|c| c.strip_suffix(&suffix).is_some_and(|r| r.is_empty() || r.ends_with('/')))
            })
            .min_by_key(|c| (parent(c) != here, c.matches('/').count(), c.len()))
            .cloned()
    }

    pub fn backlinks(&self, path: &str) -> Vec<Mention> {
        let mut out = vec![];
        for src in self.back.get(path).into_iter().flatten() {
            let Some(f) = self.files.get(src) else { continue };
            let mut last = None;
            for l in &f.meta.links {
                if last != Some(l.line) && self.resolve(&l.target, src).as_deref() == Some(path) {
                    last = Some(l.line);
                    let text = if f.kind == Kind::Note {
                        f.text.lines().nth(l.line).unwrap_or("").trim().to_string()
                    } else {
                        "Card on this canvas".into()
                    };
                    out.push(Mention { path: src.clone(), line: l.line, text });
                }
            }
        }
        out
    }

    /// Occurrences of the note's name or aliases that are not links.
    pub fn unlinked(&self, path: &str) -> Vec<Mention> {
        let Some(me) = self.files.get(path) else { return vec![] };
        let names: Vec<String> = std::iter::once(stem(path).to_string())
            .chain(me.meta.aliases.iter().cloned())
            .filter(|n| n.chars().count() > 2)
            .map(|n| fold(&n))
            .collect();
        let mut out = vec![];
        for (p, f) in self.files.iter().filter(|(p, f)| *p != path && f.kind == Kind::Note) {
            let mut m = parse::mask_code(&f.text).into_bytes();
            for l in &f.meta.links {
                m[l.range.clone()].fill(b' ');
            }
            let m = String::from_utf8(m).unwrap_or_default();
            for (i, l) in m.lines().enumerate() {
                let fl = fold(l);
                if names.iter().any(|n| find_word(&fl, n).is_some()) {
                    let text = f.text.lines().nth(i).unwrap_or("").trim().to_string();
                    out.push(Mention { path: p.clone(), line: i, text });
                }
            }
        }
        out
    }

    /// Turns the first unlinked mention on that line into a link.
    pub fn link_mention(&mut self, m: &Mention, target: &str) -> io::Result<()> {
        let me = self.files.get(target).ok_or_else(|| err("the note no longer exists"))?;
        let names: Vec<String> = std::iter::once(stem(target).to_string())
            .chain(me.meta.aliases.iter().cloned())
            .collect();
        let link = self.link_text(target);
        let f = self.files.get(&m.path).ok_or_else(|| err("the note no longer exists"))?;
        let start: usize = f.text.split_inclusive('\n').take(m.line).map(str::len).sum();
        let mut masked = parse::mask_code(&f.text).into_bytes();
        for l in &f.meta.links {
            masked[l.range.clone()].fill(b' ');
        }
        let masked = String::from_utf8(masked).map_err(|_| err("invalid text"))?;
        let line = masked[start..].lines().next().unwrap_or("");
        for n in names {
            if let Some(ci) = find_word(&fold(line), &fold(&n)) {
                // `fold` preserves the character count, not the byte count.
                let byte = |c: usize| line.char_indices().nth(c).map_or(line.len(), |x| x.0);
                let (a, b) = (start + byte(ci), start + byte(ci + n.chars().count()));
                let found = &f.text[a..b];
                let new = if found == link { format!("[[{link}]]") } else { format!("[[{link}|{found}]]") };
                let text = format!("{}{}{}", &f.text[..a], new, &f.text[b..]);
                return self.write(&m.path, &text);
            }
        }
        Err(err("the mention is no longer there"))
    }

    pub fn unresolved(&self) -> BTreeMap<String, BTreeSet<String>> {
        let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (p, f) in &self.files {
            for l in &f.meta.links {
                if self.resolve(&l.target, p).is_none() {
                    out.entry(l.target.clone()).or_default().insert(p.clone());
                }
            }
        }
        out
    }

    pub fn tags(&self) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for f in self.files.values() {
            let mut all = BTreeSet::new();
            for t in &f.meta.tags {
                // `a/b` also counts towards `a`.
                for (i, _) in t.match_indices('/') {
                    all.insert(&t[..i]);
                }
                all.insert(t.as_str());
            }
            for t in all {
                *out.entry(t.to_string()).or_insert(0) += 1;
            }
        }
        out
    }

    /// Shortest link text that is not ambiguous.
    pub fn link_text(&self, path: &str) -> String {
        let note = kind(path) == Kind::Note;
        let short = if note { stem(path) } else { file_name(path) };
        let unique = self.names.get(&fold(short)).is_none_or(|v| v.iter().all(|p| p == path));
        match (unique, note) {
            (true, _) => short.to_string(),
            (false, true) => path.strip_suffix(".md").unwrap_or(path).to_string(),
            (false, false) => path.to_string(),
        }
    }

    pub fn write(&mut self, rel: &str, text: &str) -> io::Result<()> {
        self.write_bytes(rel, text.as_bytes())
    }

    pub fn write_bytes(&mut self, rel: &str, data: &[u8]) -> io::Result<()> {
        let abs = self.abs(rel)?;
        atomic_write(&abs, data)?;
        let md = std::fs::metadata(&abs)?;
        let k = kind(rel);
        let text = if matches!(k, Kind::Note | Kind::Canvas) {
            String::from_utf8_lossy(data).into_owned()
        } else {
            String::new()
        };
        let mut p = parent(rel);
        while !p.is_empty() {
            self.folders.insert(p.to_string());
            p = parent(p);
        }
        let mtime = md.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let meta = Self::meta_for(k, &text);
        self.files.insert(rel.to_string(), Entry { kind: k, mtime, size: md.len(), text, meta });
        self.reindex();
        Ok(())
    }

    /// First free path: `Name.md`, `Name 1.md`…
    pub fn free_path(&self, folder: &str, name: &str, ext: &str) -> String {
        let dot = if ext.is_empty() { "" } else { "." };
        let mk = |n: String| join(folder, &format!("{n}{dot}{ext}"));
        let free = |p: &String| self.abs(p).is_ok_and(|a| !a.exists());
        let first = mk(name.to_string());
        if free(&first) || self.abs(&first).is_err() {
            return first;
        }
        (1..).map(|i| mk(format!("{name} {i}"))).find(free).unwrap()
    }

    pub fn create(&mut self, rel: &str, text: &str) -> io::Result<()> {
        if self.abs(rel)?.exists() {
            return Err(err(format!("“{rel}” already exists")));
        }
        self.write(rel, text)
    }

    pub fn create_folder(&mut self, rel: &str) -> io::Result<()> {
        std::fs::create_dir_all(self.abs(rel)?)?;
        self.refresh();
        Ok(())
    }

    /// Renames or moves a file or folder and updates every link pointing to it.
    /// Returns the (before, after) pairs of the moved files.
    pub fn rename(&mut self, from: &str, to: &str) -> io::Result<Vec<(String, String)>> {
        let (a, b) = (self.abs(from)?, self.abs(to)?);
        if from == to {
            return Ok(vec![]);
        }
        if to.starts_with(&format!("{from}/")) {
            return Err(err("a folder cannot be moved into itself"));
        }
        // On case-insensitive filesystems `a` -> `A` is the same file.
        if b.exists() && b.canonicalize()? != a.canonicalize()? {
            return Err(err(format!("“{to}” already exists")));
        }
        let pre = format!("{from}/");
        let moved: Vec<(String, String)> = self
            .files
            .keys()
            .filter_map(|p| {
                if p == from {
                    Some((p.clone(), to.to_string()))
                } else {
                    p.strip_prefix(&pre).map(|r| (p.clone(), format!("{to}/{r}")))
                }
            })
            .collect();
        let map: HashMap<&str, &str> = moved.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        // Resolve every link against the previous state: a new name can also capture links meant for
        // another note.
        let mut edits: Vec<(String, Vec<(Link, String)>)> = vec![];
        for (p, f) in &self.files {
            let hits: Vec<_> = f
                .meta
                .links
                .iter()
                .filter(|l| !l.target.is_empty())
                .filter_map(|l| {
                    let t = self.resolve(&l.target, p)?;
                    let new = map.get(t.as_str()).map(|s| s.to_string());
                    Some((l.clone(), new.unwrap_or(t)))
                })
                .collect();
            if !hits.is_empty() {
                edits.push((map.get(p.as_str()).unwrap_or(&p.as_str()).to_string(), hits));
            }
        }
        if let Some(d) = b.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::rename(&a, &b)?;
        // The stored versions follow the note. Losing them must not undo the rename.
        let (old, new) = (self.history_dir(from), self.history_dir(to));
        if old.is_dir() && !new.exists() {
            let _ = new.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::rename(&old, &new));
        }
        self.refresh();
        for (p, hits) in edits {
            let Some(f) = self.files.get(&p) else { continue };
            let text = if f.kind == Kind::Canvas {
                super::canvas::retarget(&f.text, &map, |card| {
                    // Links of a card carry no range: pair them with the text by target.
                    let links = parse::links(card).into_iter().filter_map(|l| {
                        let to = hits.iter().find(|h| h.0.target == l.target)?.1.clone();
                        Some((l, to))
                    });
                    self.relink(card, &links.collect::<Vec<_>>(), &p)
                })
            } else {
                self.relink(&f.text, &hits, &p)
            };
            if text != f.text {
                self.write(&p, &text)?;
            }
        }
        Ok(moved)
    }

    /// Rewrites the links that no longer lead to their target.
    fn relink(&self, text: &str, links: &[(Link, String)], from: &str) -> String {
        let mut out = text.to_string();
        for (l, target) in links.iter().rev() {
            if self.resolve(&l.target, from).as_deref() != Some(target) {
                let mut new = self.render_link(l, target, from);
                // Inside a table the pipe is escaped.
                if l.wiki && text[l.range.clone()].contains("\\|") {
                    new = new.replacen('|', "\\|", 1);
                }
                out.replace_range(l.range.clone(), &new);
            }
        }
        out
    }

    fn render_link(&self, l: &Link, target: &str, from: &str) -> String {
        let bang = if l.embed { "!" } else { "" };
        let anchor = l.anchor.as_ref().map(|a| format!("#{a}")).unwrap_or_default();
        if l.wiki {
            let t = if l.target.contains('/') {
                target.strip_suffix(".md").unwrap_or(target).to_string()
            } else {
                self.link_text(target)
            };
            let alias = l.alias.as_ref().map(|a| format!("|{a}")).unwrap_or_default();
            format!("{bang}[[{t}{anchor}{alias}]]")
        } else {
            let ups = parent(from).split('/').filter(|s| !s.is_empty()).count();
            let url = format!("{}{target}{anchor}", "../".repeat(ups));
            let url = url.replace('%', "%25").replace(' ', "%20").replace('(', "%28").replace(')', "%29");
            format!("{bang}[{}]({url})", l.alias.as_deref().unwrap_or(""))
        }
    }

    /// Moves to the system trash.
    pub fn trash(&mut self, rel: &str) -> io::Result<()> {
        trash::delete(self.abs(rel)?).map_err(|e| err(e.to_string()))?;
        self.refresh();
        Ok(())
    }

    /// Graph edges between existing files, plus unresolved nodes.
    pub fn edges(&self, include_unresolved: bool) -> Vec<(String, String, bool)> {
        let mut out = BTreeSet::new();
        for (p, f) in &self.files {
            for l in &f.meta.links {
                match self.resolve(&l.target, p) {
                    Some(t) if t != *p => {
                        out.insert((p.clone(), t, true));
                    }
                    None if include_unresolved => {
                        out.insert((p.clone(), l.target.clone(), false));
                    }
                    _ => {}
                }
            }
        }
        out.into_iter().collect()
    }

    // --- Local version history ---

    fn history_dir(&self, rel: &str) -> PathBuf {
        self.root.join(DIR).join("history").join(rel)
    }

    /// Stores a copy of the text if the latest one is older than `every` seconds.
    pub fn snapshot(&self, rel: &str, text: &str, every: u64) -> io::Result<()> {
        self.abs(rel)?;
        if text.is_empty() {
            return Ok(());
        }
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let snaps = self.snapshots(rel);
        if let Some((t, p)) = snaps.first()
            && (now.saturating_sub(*t) < every || std::fs::read_to_string(p).is_ok_and(|x| x == text))
        {
            return Ok(());
        }
        atomic_write(&self.history_dir(rel).join(format!("{now}.md")), text.as_bytes())?;
        for (_, p) in snaps.iter().skip(49) {
            let _ = std::fs::remove_file(p);
        }
        Ok(())
    }

    /// Stored versions, newest first.
    pub fn snapshots(&self, rel: &str) -> Vec<(u64, PathBuf)> {
        let mut v: Vec<(u64, PathBuf)> = std::fs::read_dir(self.history_dir(rel))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Some((e.path().file_stem()?.to_str()?.parse().ok()?, e.path())))
            .collect();
        v.sort_by(|a, b| b.cmp(a));
        v
    }
}

/// Character index of `word` in `text` at word boundaries. Both already folded.
fn find_word(text: &str, word: &str) -> Option<usize> {
    text.match_indices(word).find_map(|(i, _)| {
        let before = text[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let after = text[i + word.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        (before && after).then(|| text[..i].chars().count())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault(files: &[(&str, &str)]) -> (tempfile::TempDir, Vault) {
        let d = tempfile::tempdir().unwrap();
        for (p, t) in files {
            let p = d.path().join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        }
        let v = Vault::open(d.path()).unwrap();
        (d, v)
    }

    #[test]
    fn adopts_settings_from_the_old_name() {
        let d = tempfile::tempdir().unwrap();
        let file = |dir: &str| d.path().join(dir).join("settings.json");
        std::fs::create_dir(d.path().join(OLD_DIR)).unwrap();
        std::fs::write(file(OLD_DIR), "old").unwrap();
        Vault::open(d.path()).unwrap();
        assert_eq!(std::fs::read_to_string(file(DIR)).unwrap(), "old");
        assert!(!d.path().join(OLD_DIR).exists());
        // Never replaces newer settings.
        std::fs::create_dir(d.path().join(OLD_DIR)).unwrap();
        std::fs::write(file(OLD_DIR), "older").unwrap();
        Vault::open(d.path()).unwrap();
        assert_eq!(std::fs::read_to_string(file(DIR)).unwrap(), "old");
    }

    #[test]
    fn resolves_and_backlinks() {
        let (_d, v) = vault(&[
            ("A.md", "[[b]] [[sub/C]] [[Alias]] [[nothing]]"),
            ("sub/B.md", "---\naliases: [Alias]\n---\n[r](../A.md)"),
            ("sub/C.md", "mentions A and b without a link"),
        ]);
        assert_eq!(v.resolve("b", "A.md").unwrap(), "sub/B.md");
        assert_eq!(v.resolve("Alias", "A.md").unwrap(), "sub/B.md");
        assert_eq!(v.backlinks("A.md")[0].path, "sub/B.md");
        assert_eq!(v.backlinks("sub/C.md").len(), 1);
        assert_eq!(v.unresolved().keys().collect::<Vec<_>>(), ["nothing"]);
        assert!(v.abs("../outside").is_err() && v.abs("/etc/passwd").is_err());
    }

    #[test]
    fn rename_updates_links() {
        let (_d, mut v) = vault(&[
            ("A.md", "é [[B#S|x]] and ![[B]] and [m](sub/B.md) `[[B]]`"),
            ("sub/B.md", "[[A]] [back](../A.md)"),
            ("l.canvas", r#"{"nodes":[{"id":"1","type":"file","file":"sub/B.md","x":0,"y":0,"width":1,"height":1}],"edges":[]}"#),
        ]);
        v.rename("sub/B.md", "other/N b.md").unwrap();
        assert_eq!(v.files["A.md"].text, "é [[N b#S|x]] and ![[N b]] and [m](other/N%20b.md) `[[B]]`");
        assert_eq!(v.files["other/N b.md"].text, "[[A]] [back](../A.md)");
        assert!(v.files["l.canvas"].text.contains("other/N b.md"));
        // Move a whole folder to another depth.
        v.rename("other", "x/y").unwrap();
        assert_eq!(v.resolve("../../A.md", "x/y/N b.md").unwrap(), "A.md");
        assert_eq!(v.files["x/y/N b.md"].text, "[[A]] [back](../../A.md)");
        assert!(v.rename("A.md", "x/y/N b.md").is_err());
    }

    #[test]
    fn unlinked_mentions() {
        let (_d, mut v) = vault(&[("Café.md", ""), ("n.md", "ñ [[Café]]\nMy CAFE closed, cafeteria")]);
        let m = v.unlinked("Café.md");
        assert_eq!(m.len(), 1);
        v.link_mention(&m[0], "Café.md").unwrap();
        assert_eq!(v.files["n.md"].text, "ñ [[Café]]\nMy [[Café|CAFE]] closed, cafeteria");
        assert!(v.unlinked("Café.md").is_empty());
    }

    #[test]
    fn detects_external_changes_and_history() {
        let (d, mut v) = vault(&[("a.md", "1")]);
        std::fs::write(d.path().join("a.md"), "22").unwrap();
        std::fs::write(d.path().join("b.md"), "#t").unwrap();
        assert_eq!(v.refresh(), ["a.md", "b.md"]);
        assert_eq!(v.tags()["t"], 1);
        v.snapshot("a.md", "v1", 300).unwrap();
        v.snapshot("a.md", "v2", 300).unwrap();
        assert_eq!(v.snapshots("a.md").len(), 1);
    }

    #[test]
    fn rename_keeps_tables_history_and_other_links() {
        let (_d, mut v) = vault(&[
            ("T.md", "|a|\n|-|\n|[[B\\|x]]|\n"),
            ("B.md", ""),
            ("a/N.md", ""),
            ("R.md", "[[N]]"),
            ("X.md", ""),
            ("c.canvas", r#"{"nodes":[{"id":"1","type":"text","text":"See [[B]] and [[X|y]]","x":0,"y":0,"width":1,"height":1}],"edges":[]}"#),
        ]);
        v.snapshot("B.md", "old", 300).unwrap();
        v.rename("B.md", "sub/C.md").unwrap();
        assert_eq!(v.files["T.md"].text, "|a|\n|-|\n|[[C\\|x]]|\n");
        assert_eq!(v.snapshots("sub/C.md").len(), 1);
        assert!(v.snapshots("B.md").is_empty());
        assert!(v.files["c.canvas"].text.contains("See [[C]] and [[X|y]]"));
        // The new name must not capture links meant for another note.
        v.rename("X.md", "N.md").unwrap();
        assert_eq!(v.resolve(&v.files["R.md"].meta.links[0].target, "R.md").unwrap(), "a/N.md");
        assert!(v.files["c.canvas"].text.contains("[[N|y]]"));
    }

    #[test]
    fn free_path_without_extension() {
        let (_d, v) = vault(&[("Makefile", "")]);
        assert_eq!(v.free_path("", "LICENSE", ""), "LICENSE");
        assert_eq!(v.free_path("", "Makefile", ""), "Makefile 1");
    }
}
