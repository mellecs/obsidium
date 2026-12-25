//! UI-free core: vault, parsing, search, templates and canvas.
pub mod canvas;
pub mod config;
pub mod palette;
pub mod parse;
pub mod search;
pub mod template;
pub mod vault;

/// Normalises for comparisons that ignore case and common accents.
/// Preserves the character count (one to one).
pub fn fold(s: &str) -> String {
    s.chars().map(fold_char).collect()
}

pub fn fold_char(c: char) -> char {
    match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'Á' | 'À' | 'Ä' | 'Â' | 'Ã' => 'a',
        'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'Ó' | 'Ò' | 'Ö' | 'Ô' | 'Õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => 'u',
        _ => {
            let mut l = c.to_lowercase();
            match (l.next(), l.next()) {
                (Some(x), None) => x,
                _ => c,
            }
        }
    }
}

/// Fuzzy subsequence match. Higher score = better.
pub fn fuzzy(query: &str, text: &str) -> Option<i32> {
    let q: Vec<char> = fold(query).chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() {
        return Some(0);
    }
    let t: Vec<char> = fold(text).chars().collect();
    let (mut qi, mut score, mut last) = (0, 0i32, None::<usize>);
    for (i, c) in t.iter().enumerate() {
        if qi < q.len() && *c == q[qi] {
            score += 10;
            if i > 0 && last == Some(i - 1) {
                score += 15;
            }
            if i == 0 || !t[i - 1].is_alphanumeric() {
                score += 12;
            }
            last = Some(i);
            qi += 1;
        }
    }
    if qi < q.len() {
        return None;
    }
    let (qs, ts): (String, String) = (q.iter().collect(), t.iter().collect());
    if ts.contains(&qs) {
        score += 60;
    }
    Some(score - (t.len() as i32) / 4)
}

pub fn stem(path: &str) -> &str {
    let name = file_name(path);
    match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}
pub fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}
pub fn parent(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..i])
}
pub fn ext(path: &str) -> String {
    let n = file_name(path);
    n.rfind('.').filter(|i| *i > 0).map_or(String::new(), |i| n[i + 1..].to_lowercase())
}
pub fn join(folder: &str, name: &str) -> String {
    let folder = folder.trim_matches('/');
    if folder.is_empty() { name.to_string() } else { format!("{folder}/{name}") }
}
