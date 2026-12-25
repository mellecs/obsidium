//! Open JSON Canvas format (`.canvas`). Unknown fields are preserved.
use super::parse::Link;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
pub struct Canvas {
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub edges: Vec<Edge>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
pub struct Node {
    pub id: String,
    /// text | file | link | group
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(serialize_with = "int")]
    pub x: f32,
    #[serde(serialize_with = "int")]
    pub y: f32,
    #[serde(serialize_with = "int")]
    pub width: f32,
    #[serde(serialize_with = "int")]
    pub height: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub id: String,
    pub from_node: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_side: Option<String>,
    pub to_node: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_side: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn int<S: serde::Serializer>(v: &f32, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_i64(v.round() as i64)
}

impl Canvas {
    pub fn parse(s: &str) -> Result<Canvas, String> {
        if s.trim().is_empty() {
            return Ok(Canvas::default());
        }
        serde_json::from_str(s).map_err(|e| e.to_string())
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

pub fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let h = std::collections::hash_map::RandomState::new().build_hasher().finish();
    format!("{h:016x}")
}

pub fn links(s: &str) -> Vec<Link> {
    let mut out = vec![];
    for n in Canvas::parse(s).unwrap_or_default().nodes {
        if let Some(f) = n.file {
            out.push(Link { target: f, anchor: None, alias: None, embed: true, wiki: true, line: 0, range: 0..0 });
        }
        if let Some(t) = n.text {
            // Ranges do not map onto the JSON: only the target matters here.
            out.extend(super::parse::links(&t).into_iter().map(|l| Link { line: 0, range: 0..0, ..l }));
        }
    }
    out
}

/// Updates file paths after a rename, and the text of the cards with `relink`.
pub fn retarget(s: &str, map: &HashMap<&str, &str>, relink: impl Fn(&str) -> String) -> String {
    let Ok(mut c) = Canvas::parse(s) else { return s.to_string() };
    let mut hit = false;
    for n in &mut c.nodes {
        if let Some(new) = n.file.as_deref().and_then(|f| map.get(f)) {
            n.file = Some(new.to_string());
            hit = true;
        }
        if let Some(t) = &mut n.text {
            let new = relink(t);
            hit |= new != *t;
            *t = new;
        }
    }
    if hit { c.to_json() } else { s.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_unknown_fields() {
        let s = r#"{"nodes":[{"id":"a","type":"text","text":"[[N]]","x":1,"y":2,"width":3,"height":4,"odd":true}],"edges":[{"id":"e","fromNode":"a","toNode":"a","toEnd":"none"}],"v":1}"#;
        let c = Canvas::parse(s).unwrap();
        let again: Value = serde_json::from_str(&c.to_json()).unwrap();
        assert_eq!(again, serde_json::from_str::<Value>(s).unwrap());
        assert_eq!(links(s)[0].target, "N");
    }
}
