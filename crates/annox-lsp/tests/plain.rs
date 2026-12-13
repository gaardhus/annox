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
    let (client, init) = Client::start(json!({
        "rootUri":Url::from_directory_path(dir.path()).unwrap(),
        "capabilities":{"workspace":{"inlayHint":{"refreshSupport":true}}},
        "initializationOptions":{"annox":{"author":{"id":"urn:test:ada","name":"Ada"}}}
    }));
    assert_eq!(init["capabilities"]["inlayHintProvider"], true);
    assert_eq!(init["capabilities"]["workspaceSymbolProvider"], true);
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
fn server_commands_do_not_shadow_vscode_extension_commands() {
    // vscode-languageclient registers every advertised command in the extension host.
    let manifest: Value = serde_json::from_str(include_str!("../../../editors/vscode/package.json")).unwrap();
    for entry in manifest["contributes"]["commands"].as_array().unwrap() {
        let id = entry["command"].as_str().unwrap();
        assert!(!id.starts_with("annox.lsp."), "VS Code command in server namespace: {id}");
    }
    let (client, init) = Client::start(json!({"capabilities":{"experimental":{"annox":{}}}}));
    for id in init["capabilities"]["executeCommandProvider"]["commands"].as_array().unwrap() {
        assert!(id.as_str().unwrap().starts_with("annox.lsp."), "unexpected server command: {id}");
    }
    client.shutdown();
}

#[test]
fn hints_group_at_utf16_end_and_count_only_visible_replies() {
    let (_dir, mut c, doc) = setup();
    c.call("annox/declareTag", json!({"textDocument":doc,"tag":"question"}));
    let root = c.call(
        "annox/create",
        json!({"textDocument":doc,"range":range(7,11),
        "kind":"comment","body":"Source?","tags":["question"]}),
    );
    c.answer("workspace/inlayHint/refresh", Value::Null);
    c.call("annox/reply", json!({"parent":root["id"], "body":"See appendix."}));
    let deleted = c.call("annox/reply", json!({"parent":root["id"], "body":"Gone"}));
    c.call("annox/delete", json!({"annotation":deleted["id"]}));
    c.call(
        "annox/create",
        json!({"textDocument":doc,"range":range(3,11),
        "kind":"suggestion","replacement":"Our docs"}),
    );
    let params = json!({"textDocument":doc,"range":range(11,12)});
    let hints = c.call("textDocument/inlayHint", params.clone());
    assert_eq!(hints.as_array().unwrap().len(), 1);
    assert_eq!(hints[0]["position"], range(7, 11)["end"]);
    assert_eq!(hints[0]["label"], "2 comments · 1 suggestion");
    let tooltip = hints[0]["tooltip"]["value"].as_str().unwrap();
    assert!(tooltip.contains("#question · 1 reply") && tooltip.contains("See appendix.") && !tooltip.contains("Gone"));
    assert!(tooltip.contains("- The wiki\n+ Our docs"));
    assert_eq!(c.call("textDocument/inlayHint", json!({"textDocument":doc,"range":range(0,10)})), json!([]));
    c.call("workspace/executeCommand", json!({"command":"annox.lsp.resolve","arguments":[{"annotation":root["id"]}]}));
    assert_eq!(c.call("textDocument/inlayHint", params)[0]["label"], "1 suggestion");
    c.shutdown();
}

#[test]
fn highlight_checks_version_and_symbols_follow_the_buffer_then_disk() {
    let (_dir, mut c, doc) = setup();
    let highlight = actions(&mut c, &doc, range(7, 11))[0]["command"].clone();
    assert_eq!(highlight["command"], "annox.lsp.highlight");
    c.call("workspace/executeCommand", highlight.clone());
    c.notify(
        "textDocument/didChange",
        json!({"textDocument":{"uri":doc["uri"],"version":2},
        "contentChanges":[{"text":format!("Intro\n{TEXT}")}]}),
    );
    assert_eq!(c.call_err("workspace/executeCommand", highlight), 1003);
    let symbols = c.call("workspace/symbol", json!({"query":"WIKI"}));
    assert_eq!(symbols.as_array().unwrap().len(), 1);
    assert_eq!(symbols[0]["location"]["range"]["start"]["line"], 1);
    assert_eq!(symbols[0]["name"], "Highlight · Ada · wiki");
    assert!(symbols[0]["data"]["annotation"].as_str().is_some_and(|id| id.len() == 36));
    c.notify("textDocument/didClose", json!({"textDocument":doc}));
    let symbols = c.call("workspace/symbol", json!({"query":"ada"}));
    assert_eq!(symbols[0]["location"], json!({"uri":doc["uri"],"range":range(7,11)}));
    assert_eq!(c.call("workspace/symbol", json!({"query":"unrelated"})), json!([]));
    c.shutdown();
}

#[test]
fn approve_and_remove_without_accepting() {
    let (_dir, mut c, doc) = setup();
    c.call("annox/create", json!({"textDocument":doc,"range":range(7,11),"kind":"suggestion","replacement":"guide"}));
    for command in ["annox.lsp.approve", "annox.lsp.removeApproval"] {
        let options = actions(&mut c, &doc, range(8, 8));
        let action = options.as_array().unwrap().iter().find(|a| a["command"]["command"] == command).unwrap();
        c.call("workspace/executeCommand", action["command"].clone());
        let hover = c.call("textDocument/hover", json!({"textDocument":doc,"position":range(8,8)["start"]}));
        assert_eq!(
            hover["contents"]["value"].as_str().unwrap().contains("approved by Ada"),
            command == "annox.lsp.approve"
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
    assert!(!actions(&mut c, &doc, range(8, 8)).to_string().contains("annox.lsp.approve"));
    c.shutdown();
}

#[test]
fn annox_clients_can_opt_in_to_hints() {
    for (options, expected) in [(json!({}), Value::Null), (json!({"inlayHints":true}), json!(true))] {
        let (c, init) = Client::start(json!({"capabilities":{"experimental":{"annox":{}}},
            "initializationOptions":{"annox":options}}));
        assert_eq!(init["capabilities"]["inlayHintProvider"], expected);
        c.shutdown();
    }
}

#[test]
fn hints_at_end_of_file_and_symbols_refresh_when_threads_close() {
    let (_dir, mut c, doc) = setup();
    c.notify(
        "textDocument/didChange",
        json!({"textDocument":{"uri":doc["uri"],"version":2},
        "contentChanges":[{"text":"last word"}]}),
    );
    let thread = c.call("annox/create", json!({"textDocument":doc,"range":range(5,9),"kind":"comment","body":"End"}));
    let request = json!({"textDocument":doc,"range":range(0,9)});
    assert_eq!(c.call("textDocument/inlayHint", request.clone())[0]["label"], "1 comment");
    assert_eq!(c.call("workspace/symbol", json!({"query":""}))[0]["name"], "Comment · Ada · End");
    c.call(
        "workspace/executeCommand",
        json!({"command":"annox.lsp.resolve","arguments":[{"annotation":thread["id"]}]}),
    );
    assert_eq!(c.call("workspace/symbol", json!({"query":""})), json!([]));
    assert_eq!(c.call("textDocument/inlayHint", request), json!([]));
    c.shutdown();
}

#[test]
fn diagnostic_modes_leave_the_hover_diff_intact() {
    let (dir, mut writer, doc) = setup();
    writer.call(
        "annox/create",
        json!({
            "textDocument":doc, "range":range(7,11), "kind":"suggestion",
            "body":"Check this first.\nSecond line.", "replacement":"guide"
        }),
    );
    writer.shutdown();
    let full = "Suggestion: \"wiki\" → \"guide\"";
    for (mode, expected) in [
        (json!("compact"), Some("Ada: Suggestion · Check this first.")),
        (json!("full"), Some(full)),
        (json!(true), Some(full)),
        (json!("off"), None),
        (json!(false), None),
    ] {
        let (mut client, _) = Client::start(json!({
            "capabilities":{}, "initializationOptions":{"annox":{"diagnostics":mode,"author":{"id":"urn:test:ada"}}}
        }));
        client.notify(
            "textDocument/didOpen",
            json!({"textDocument":{
                "uri":doc["uri"], "languageId":"markdown", "version":1, "text":TEXT
            }}),
        );
        let id = client.request("textDocument/hover", json!({"textDocument":doc,"position":range(8,8)["start"]}));
        let mut messages = vec![];
        let hover = client.recv_until(|msg| match msg {
            lsp_server::Message::Notification(n) if n.method == "textDocument/publishDiagnostics" => {
                let diag = &n.params["diagnostics"][0];
                assert_eq!(diag["range"], range(7, 11));
                assert_eq!(diag["severity"], 3);
                messages.push(diag["message"].clone());
                None
            }
            lsp_server::Message::Response(r) if r.id == id => Some(r.response_result.unwrap()),
            _ => None,
        });
        assert_eq!(messages, expected.into_iter().map(Value::from).collect::<Vec<_>>(), "{mode}");
        let markdown = hover["contents"]["value"].as_str().unwrap();
        assert!(markdown.contains("- wiki\n+ guide") && markdown.contains("Second line."));
        client.shutdown();
    }
    drop(dir);
}

#[test]
fn compact_diagnostics_preview_edits_without_comments_and_truncate_at_words() {
    let (_dir, mut writer, doc) = setup();
    for replacement in ["new\nword", ""] {
        writer.call(
            "annox/create",
            json!({
                "textDocument":doc,"range":range(7,11),"kind":"suggestion","replacement":replacement
            }),
        );
    }
    let body = "Let’s hold the upper bound until the DBAs confirm 1,000 is safe for larger pools.";
    writer.call(
        "annox/create",
        json!({
            "textDocument":doc,"range":range(7,11),"kind":"suggestion","body":body,"replacement":"guide"
        }),
    );
    writer.shutdown();
    let (client, _) = Client::start(json!({
        "capabilities":{}, "initializationOptions":{"annox":{"diagnostics":"compact","author":{"id":"urn:test:ada"}}}
    }));
    client.notify(
        "textDocument/didOpen",
        json!({"textDocument":{
            "uri":doc["uri"], "languageId":"markdown", "version":1, "text":TEXT
        }}),
    );
    let published = client.notification("textDocument/publishDiagnostics");
    let messages: Vec<_> =
        published["diagnostics"].as_array().unwrap().iter().map(|d| d["message"].as_str().unwrap()).collect();
    assert!(messages.contains(&"Ada: Suggestion · → new word"));
    assert!(messages.contains(&"Ada: Suggestion · Delete selection"));
    assert!(
        messages.contains(&"Ada: Suggestion · Let’s hold the upper bound until the DBAs confirm 1,000 is…"),
        "{messages:?}"
    );
    client.shutdown();
}
