//! Makes `assets/themes.json` from the folder `tools/fetch_themes.py` filled:
//! `cargo run --release --example build_catalog -- FOLDER`
//!
//! Only colours are kept, with author, repository and licence. Themes without a permissive
//! licence are left out; people can still use them from their own vault.
use obsidianrust::core::palette::{self, Entry};
use std::collections::BTreeMap;

fn license(text: &str) -> Option<&'static str> {
    let t = text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let has = |s: &str| t.contains(s);
    Some(if has("gnu ") || has("noncommercial") || has("non-commercial") || has("noderiv") {
        return None;
    } else if has("permission is hereby granted, free of charge") {
        "MIT"
    } else if has("apache license") && has("version 2.0") {
        "Apache-2.0"
    } else if has("this is free and unencumbered software") {
        "Unlicense"
    } else if has("cc0 1.0 universal") {
        "CC0-1.0"
    } else if has("permission to use, copy, modify, and/or distribute") {
        "ISC"
    } else if has("redistribution and use in source and binary forms") {
        "BSD"
    } else {
        return None;
    })
}

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("folder with list.json and css/"));
    let list: Vec<serde_json::Value> = serde_json::from_slice(&std::fs::read(dir.join("list.json")).unwrap()).unwrap();
    let mut out: Vec<Entry> = vec![];
    let mut why: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, t) in list.iter().enumerate() {
        let file = |ext: &str| std::fs::read(dir.join(format!("css/{i:04}.{ext}"))).ok().map(|b| String::from_utf8_lossy(&b).into_owned());
        let field = |k: &str| t[k].as_str().unwrap_or_default().trim().to_string();
        let reason = match (file("css"), file("lic").as_deref().map(license)) {
            (None, _) => "no stylesheet",
            (_, None) => "no licence file",
            (_, Some(None)) => "licence not permissive",
            (Some(css), Some(Some(l))) => match palette::read(&css) {
                (None, None) => "colours not readable",
                (dark, light) => {
                    out.push(Entry { name: field("name"), author: field("author"), repo: field("repo"), license: l.into(), dark, light, local: false });
                    "included"
                }
            },
        };
        *why.entry(reason).or_default() += 1;
    }
    out.retain(|e| !e.name.is_empty() && !e.author.is_empty());
    out.sort_by_key(|e| obsidianrust::core::fold(&e.name));
    out.dedup_by(|a, b| a.name == b.name);
    let lines: Vec<String> = out.iter().map(|e| serde_json::to_string(e).unwrap()).collect();
    std::fs::write("assets/themes.json", format!("[\n{}\n]\n", lines.join(",\n"))).unwrap();
    println!("{} themes; {why:?}", out.len());
}
