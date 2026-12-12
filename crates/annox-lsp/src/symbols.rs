//! Workspace symbol search (§6.5.5). Cache the searchable fields with the
//! workspace index, but resolve positions against the latest document text.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

use annox_core::anchor::{self, Anchor};
use annox_core::storage::Index;
use annox_core::text::Text;
use lsp_types::{SymbolKind, Url};
use serde_json::{json, Value};

use crate::position::LineIndex;
use crate::Server;

pub(crate) struct Entry {
    name: String,
    search: String,
    target: Anchor,
}

pub(crate) type Catalog = BTreeMap<String, Vec<Entry>>;

fn entry(state: Value) -> Option<Entry> {
    if state["status"] != "open" || state["deleted"] != false || state["kind"] == "reply" {
        return None;
    }
    let target: Anchor = serde_json::from_value(state["target"].clone()).ok()?;
    let kind = match state["kind"].as_str()? {
        "suggestion" => "Suggestion",
        "comment" if state["body"].is_string() => "Comment",
        "comment" => "Highlight",
        _ => return None,
    };
    let author = state["author"]["name"].as_str().or(state["author"]["id"].as_str()).unwrap_or("unknown");
    let quote = &target.selectors.quote.exact;
    let text = state["body"].as_str().unwrap_or(quote);
    let name = format!("{kind} · {author} · {text}").split_whitespace().collect::<Vec<_>>().join(" ");
    let replacement = state["edit"]["replacement"].as_str().unwrap_or_default();
    let search = format!("{name}\n{quote}\n{replacement}").to_lowercase();
    Some(Entry { name, search, target })
}

fn catalog(index: &Index) -> Catalog {
    let paths: BTreeSet<_> =
        index.documents.values().filter(|d| d.merged_into.is_none()).filter_map(|d| d.path.as_deref()).collect();
    paths
        .into_iter()
        .map(|path| {
            let entries = index.load(path).derive().into_values().filter_map(entry).collect();
            (path.to_owned(), entries)
        })
        .collect()
}

impl Server<'_> {
    pub(crate) fn symbols(&self, query: &str) -> Vec<Value> {
        let mut symbols = Vec::new();
        let query = query.trim().to_lowercase();
        for ws in self.workspaces() {
            let Ok(root) = ws.root.canonicalize() else { continue };
            let index = self.index(&ws);
            let mut cache = self.cache.borrow_mut();
            let entries = cache.symbols.entry(ws.root.clone()).or_insert_with(|| catalog(&index));
            for (path, items) in entries.iter() {
                let by_path = path.to_lowercase().contains(&query);
                let mut hits = items.iter().filter(|s| by_path || s.search.contains(&query)).peekable();
                if hits.peek().is_none() {
                    continue;
                }
                // Document events can come from other authors. Reject absolute
                // paths, traversal and symlinks leading outside this workspace.
                if !Path::new(path).components().all(|c| matches!(c, Component::Normal(_))) {
                    continue;
                }
                let file = ws.root.join(path);
                if !file.canonicalize().is_ok_and(|p| p.starts_with(&root)) || !file.is_file() {
                    continue;
                }
                let Ok(uri) = Url::from_file_path(&file) else { continue };
                let disk;
                let text = match self.open.get(&uri) {
                    Some(doc) => &doc.text,
                    None => {
                        let Ok(raw) = std::fs::read_to_string(&file) else { continue };
                        disk = Text::from_raw(&raw);
                        &disk
                    }
                };
                let lines = LineIndex::new(text, self.encoding);
                for hit in hits {
                    let Some((start, end)) = anchor::resolve(text, &hit.target).range else { continue };
                    symbols.push(json!({
                        "name": hit.name, "kind": SymbolKind::STRING, "containerName": path,
                        "location": { "uri": uri, "range": lines.range(start, end) }
                    }));
                }
            }
        }
        symbols
    }
}
