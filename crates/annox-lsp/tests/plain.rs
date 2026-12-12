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

fn actions(c: &mut Client, doc: &Value, selection: Value) -> Value {
    c.call("textDocument/codeAction", json!({"textDocument":doc,"range":selection,"context":{"diagnostics":[]}}))
}

#[test]
fn highlight_checks_version() {
    let (_dir, mut c, doc) = setup();
    let highlight = actions(&mut c, &doc, range(7, 11))[0]["command"].clone();
    assert_eq!(highlight["command"], "annox.highlight");
    c.call("workspace/executeCommand", highlight.clone());
    c.notify(
        "textDocument/didChange",
        json!({"textDocument":{"uri":doc["uri"],"version":2},
        "contentChanges":[{"text":format!("Intro\n{TEXT}")}]}),
    );
    assert_eq!(c.call_err("workspace/executeCommand", highlight), 1003);
    c.shutdown();
}

#[test]
fn approve_and_remove_without_accepting() {
    let (_dir, mut c, doc) = setup();
    c.call("annox/create", json!({"textDocument":doc,"range":range(7,11),"kind":"suggestion","replacement":"guide"}));
    for command in ["annox.approve", "annox.removeApproval"] {
        let options = actions(&mut c, &doc, range(8, 8));
        let action = options.as_array().unwrap().iter().find(|a| a["command"]["command"] == command).unwrap();
        c.call("workspace/executeCommand", action["command"].clone());
        let hover = c.call("textDocument/hover", json!({"textDocument":doc,"position":range(8,8)["start"]}));
        assert_eq!(
            hover["contents"]["value"].as_str().unwrap().contains("approved by Ada"),
            command == "annox.approve"
        );
    }
    c.notify(
        "textDocument/didChange",
        json!({"textDocument":{"uri":doc["uri"],"version":2},
        "contentChanges":[{"text":TEXT.replace("wiki","site")}]}),
    );
    let hover = c.call("textDocument/hover", json!({"textDocument":doc,"position":range(8,8)["start"]}));
    let md = hover["contents"]["value"].as_str().unwrap();
    assert!(md.contains("stale") && md.contains("> site") && md.contains("- wiki\n+ guide"), "{md}");
    assert!(!actions(&mut c, &doc, range(8, 8)).to_string().contains("annox.approve"));
    c.shutdown();
}
