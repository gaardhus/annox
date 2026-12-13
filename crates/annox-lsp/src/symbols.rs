//! Workspace symbol search (§6.5.5). Cache the searchable fields with the
//! workspace index, but resolve positions against the latest document text.

use std::collections::{BTreeMap, BTreeSet};

use annox_core::anchor::{self, Anchor};
use annox_core::storage::{Index, Workspace};
use annox_core::text::Text;
use lsp_types::{SymbolKind, Url};
use serde_json::{json, Value};

use crate::position::LineIndex;
use crate::{parse, workspace_file, Failure, Server};

pub(crate) struct Entry {
    id: String,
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
    Some(Entry { id: state["id"].as_str()?.to_owned(), name, search, target })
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
    pub(crate) fn symbols(&self, params: Value) -> Result<Value, Failure> {
        // Only threads in the source document's annox workspace can be linked.
        // Ordinary symbol searches still span every known workspace.
        let mut workspaces = self.workspaces();
        if let Some(doc) = params.get("annoxDocument") {
            let doc = parse::<lsp_types::TextDocumentIdentifier>(doc.clone())?;
            let source = doc.uri.to_file_path().ok().and_then(|path| Workspace::find(&path));
            workspaces.retain(|ws| source.as_ref().is_some_and(|s| ws.root == s.root));
        }
        let query = parse::<lsp_types::WorkspaceSymbolParams>(params)?.query;
        let mut symbols = Vec::new();
        let query = query.trim().to_lowercase();
        for ws in workspaces {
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
                let Some(file) = workspace_file(&ws, &root, path) else { continue };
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
                        "location": { "uri": uri, "range": lines.range(start, end) },
                        // Lets annox-aware clients offer the threads as link targets.
                        "data": { "annotation": hit.id }
                    }));
                }
            }
        }
        Ok(Value::Array(symbols))
    }
}
