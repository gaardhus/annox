//! Standard LSP review features (§6.5).

mod common;

use annox_core::storage::Workspace;
use common::Client;
use lsp_types::Url;
use serde_json::{json, Value};

const TEXT: &str = "📚 The wiki needs review.\n";

fn range(start: u32, end: u32) -> Value {
    json!({"start":{"line":0,"character":start}, "end":{"line":0,"character":end}})
}

fn setup() -> (tempfile::TempDir, Client, Value) {
    let dir = tempfile::tempdir().unwrap();
    Workspace::init(dir.path()).unwrap();
    let file = dir.path().join("draft.md");
    std::fs::write(&file, TEXT).unwrap();
    let doc = json!({"uri":Url::from_file_path(file).unwrap()});
    let (client, _) = Client::start(json!({
        "rootUri":Url::from_directory_path(dir.path()).unwrap(),
        "capabilities":{},
        "initializationOptions":{"annox":{"author":{"id":"urn:test:ada","name":"Ada"}}}
    }));
    client.notify(
        "textDocument/didOpen",
        json!({"textDocument":{
            "uri":doc["uri"], "languageId":"markdown", "version":1, "text":TEXT
        }}),
    );
    (dir, client, doc)
}

#[test]
fn hover_shows_current_text_for_stale_suggestions() {
    let (_dir, mut c, doc) = setup();
    c.call("annox/create", json!({"textDocument":doc,"range":range(7,11),"kind":"suggestion","replacement":"guide"}));
    c.notify(
        "textDocument/didChange",
        json!({"textDocument":{"uri":doc["uri"],"version":2},
        "contentChanges":[{"text":TEXT.replace("wiki","site")}]}),
    );
    let hover = c.call("textDocument/hover", json!({"textDocument":doc,"position":range(8,8)["start"]}));
    let md = hover["contents"]["value"].as_str().unwrap();
    assert!(md.contains("stale") && md.contains("> site") && md.contains("- wiki\n+ guide"), "{md}");
    c.shutdown();
}
