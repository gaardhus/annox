//! Tests of the command-line interface, run in-process.

use std::path::Path;

use annox_lsp::{cli, render};
use serde_json::Value;

const DOC: &str = "In Section 3, we prove that teh bound is tight.\nThe bound is tight.\n";

fn setup(doc: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("paper.md"), doc).unwrap();
    annox(dir.path(), &["init"]);
    dir
}

fn try_annox(cwd: &Path, args: &[&str]) -> anyhow::Result<Value> {
    let mut args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    if !matches!(
        args[0].as_str(),
        "init" | "list" | "show" | "history" | "log" | "report" | "commit" | "blame" | "tags" | "people"
    ) {
        args.extend(["--author".into(), "urn:test:agent".into(), "--name".into(), "Agent".into()]);
    }
    cli::run(&args, cwd)
}

fn annox(cwd: &Path, args: &[&str]) -> Value {
    try_annox(cwd, args).unwrap()
}

fn error(cwd: &Path, args: &[&str]) -> String {
    format!("{:#}", try_annox(cwd, args).unwrap_err())
}

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap().to_owned()
}

#[test]
fn requires_a_workspace() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("paper.md"), DOC).unwrap();
    let err = error(dir.path(), &["comment", "paper.md", "--quote", "teh", "--body", "x"]);
    assert!(err.contains("annox init"), "{err}");
}

#[test]
fn ambiguous_quotes_need_an_occurrence() {
    let dir = setup(DOC);
    let err = error(dir.path(), &["comment", "paper.md", "--quote", "bound is tight", "--body", "x"]);
    assert!(err.contains("occurs 2 times (lines 1, 2)"), "{err}");
    let err = error(dir.path(), &["comment", "paper.md", "--quote", "not there", "--body", "x"]);
    assert!(err.contains("not found"), "{err}");

    let created =
        annox(dir.path(), &["comment", "paper.md", "--quote", "bound is tight", "--occurrence", "2", "--body", "x"]);
    assert_eq!(created["line"], 2);
    let list = annox(dir.path(), &["list", "paper.md"]);
    assert_eq!(list[0]["line"], 2);
    assert_eq!(list[0]["resolution"], "exact");
    assert_eq!(list[0]["author"]["id"], "urn:test:agent");
}

#[test]
fn highlights_are_comments_without_a_body() {
    let dir = setup(DOC);
    let h = id(&annox(dir.path(), &["highlight", "paper.md", "--quote", "bound is tight", "--occurrence", "2"]));
    let shown = annox(dir.path(), &["show", &h]);
    assert_eq!((&shown["kind"], &shown["body"]), (&"comment".into(), &Value::Null));
    annox(dir.path(), &["edit", &h, "--body", "Why?"]);
    assert_eq!(annox(dir.path(), &["show", &h])["body"], "Why?", "adding a body turns it into a comment");
}

#[test]
fn threads_and_statuses() {
    let dir = setup(DOC);
    let c = id(&annox(dir.path(), &["comment", "paper.md", "--quote", "Section 3", "--body", "Which one?"]));
    let r = id(&annox(dir.path(), &["reply", &c, "--body", "The third."]));
    assert!(error(dir.path(), &["reply", &r, "--body", "nested"]).contains("reply to its parent"));

    let list = annox(dir.path(), &["list"]);
    assert_eq!(list[0]["replies"][0]["body"], "The third.");

    assert!(error(dir.path(), &["status", &c, "rejected"]).contains("open, resolved"));
    annox(dir.path(), &["status", &c, "resolved"]);
    assert_eq!(annox(dir.path(), &["list"]), serde_json::json!([]));
    assert_eq!(annox(dir.path(), &["list", "--all"])[0]["status"], "resolved");
    assert_eq!(annox(dir.path(), &["list", "--closed"])[0]["status"], "resolved");

    annox(dir.path(), &["edit", &c, "--body", "Which section?"]);
    assert_eq!(annox(dir.path(), &["list", "--all"])[0]["body"], "Which section?");

    annox(dir.path(), &["delete", &c]);
    assert_eq!(annox(dir.path(), &["list", "--all"])[0]["deleted"], true);
    assert_eq!(annox(dir.path(), &["list", "--closed"]), serde_json::json!([]), "--closed leaves out deleted ones");
    assert!(error(dir.path(), &["list", "--all", "--closed"]).contains("cannot be used with"));
}

#[test]
fn revert_undoes_an_accepted_suggestion() {
    let dir = setup(DOC);
    let read = || std::fs::read_to_string(dir.path().join("paper.md")).unwrap();
    let s = id(&annox(dir.path(), &["suggest", "paper.md", "--quote", "teh", "--replace", "the"]));
    assert!(error(dir.path(), &["revert", &s]).contains("only accepted"));
    annox(dir.path(), &["accept", &s]);

    // Without --accept, the revert waits for review.
    let r = annox(dir.path(), &["revert", &s, "--body", "keep the typo"]);
    assert_eq!(r["reverts"], serde_json::json!(s));
    let shown = annox(dir.path(), &["show", &id(&r)]);
    assert_eq!(
        (&shown["replacement"], &shown["quote"], &shown["reverts"]),
        (&"teh".into(), &"the".into(), &s.as_str().into())
    );
    assert_eq!(read(), DOC.replace("teh", "the"));

    assert_eq!(id(&annox(dir.path(), &["revert", &s])), id(&r), "the open revert is used again");
    let accepted = annox(dir.path(), &["revert", &s, "--accept"]);
    assert_eq!(
        (&accepted["id"], &accepted["status"], &accepted["reverts"]),
        (&r["id"], &"accepted".into(), &s.as_str().into())
    );
    assert_eq!(read(), DOC);
    assert!(error(dir.path(), &["revert", &s]).contains(&format!("already reverted by {}", id(&r))));

    // A deletion is reverted by an insertion.
    let d =
        id(&annox(dir.path(), &["suggest", "paper.md", "--quote", " is tight", "--occurrence", "1", "--replace", ""]));
    annox(dir.path(), &["accept", &d]);
    annox(dir.path(), &["revert", &d, "--accept"]);
    assert_eq!(read(), DOC);

    // An accepted suggestion whose text changed since can't be found to revert.
    let e = id(&annox(dir.path(), &["suggest", "paper.md", "--quote", "teh", "--replace", "the"]));
    annox(dir.path(), &["accept", &e]);
    std::fs::write(dir.path().join("paper.md"), DOC.replace("teh", "a")).unwrap();
    assert!(error(dir.path(), &["revert", &e]).contains("changed since"));
}

#[test]
fn unsupported_formats_are_not_written() {
    let dir = setup(DOC);
    let s = id(&annox(dir.path(), &["suggest", "paper.md", "--quote", "teh", "--replace", "the"]));
    let marker = dir.path().join(".annox/annox.json");
    let events = || walkdir(&dir.path().join(".annox/docs"));
    let before = events();
    for format in ["{ \"format\": 2 }\n", "not json\n"] {
        std::fs::write(&marker, format).unwrap();
        let err = error(dir.path(), &["comment", "paper.md", "--quote", "bound", "--occurrence", "1", "--body", "x"]);
        assert!(err.contains("format"), "{err}");
        assert!(error(dir.path(), &["accept", &s]).contains("format"));
        assert_eq!(std::fs::read_to_string(dir.path().join("paper.md")).unwrap(), DOC, "the file is untouched");
        assert_eq!(events(), before);
        assert_eq!(annox(dir.path(), &["list", "paper.md"]).as_array().unwrap().len(), 1, "reading still works");
    }
}

#[cfg(unix)]
#[test]
fn lists_a_read_only_checkout() {
    use std::os::unix::fs::PermissionsExt;
    let dir = setup(DOC);
    annox(dir.path(), &["suggest", "paper.md", "--quote", "teh", "--replace", "the"]);
    let annox_dir = dir.path().join(".annox");
    let set_mode = |mode| {
        for path in walkdir(&annox_dir).iter().map(|p| p.parent().unwrap()).chain([annox_dir.as_path()]) {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        }
    };
    set_mode(0o555);
    // Root may write anyway, and then there's nothing to test.
    if std::fs::File::create(annox_dir.join("probe")).is_err() {
        // A reader with no read state yet, whose baseline can't be saved.
        let list = try_annox(dir.path(), &["list", "paper.md", "--unread", "--author", "urn:test:new"]);
        set_mode(0o755);
        assert_eq!(list.unwrap().as_array().unwrap().len(), 0, "a new reader has nothing unread");
    } else {
        set_mode(0o755);
    }
}

/// Every file under `dir`, recursively.
fn walkdir(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(walkdir(&path));
        } else {
            out.push(path);
        }
    }
    out.sort();
    out
}

#[test]
fn accept_keeps_bom_and_line_endings() {
    let dir = setup("\u{feff}we prove that teh bound\r\nis tight.\r\n");
    let s = id(&annox(dir.path(), &["suggest", "paper.md", "--quote", "teh", "--replace", "the\nnew"]));
    assert!(error(dir.path(), &["status", &s, "accepted"]).contains("annox accept"));
    let accepted = annox(dir.path(), &["accept", &s]);
    let raw = std::fs::read_to_string(dir.path().join("paper.md")).unwrap();
    assert_eq!(raw, "\u{feff}we prove that the\r\nnew bound\r\nis tight.\r\n");
    let version = annox_core::text::Text::from_raw(&raw).version;
    assert_eq!(accepted["appliedVersion"], version);

    let all = annox(dir.path(), &["list", "--all"]);
    assert_eq!(all[0]["status"], "accepted");
    assert!(all[0].get("resolution").is_none(), "closed suggestions aren't resolved");
    assert!(error(dir.path(), &["accept", &s]).contains("only open suggestions"));
}

#[test]
fn accepting_carries_comments_on_the_replaced_text() {
    let dir = setup(DOC);
    let c = id(&annox(dir.path(), &["comment", "paper.md", "--quote", "prove that teh bound", "--body", "x"]));
    let s = id(&annox(dir.path(), &["suggest", "paper.md", "--quote", "teh", "--replace", "the"]));
    let accepted = annox(dir.path(), &["accept", &s]);
    assert_eq!(accepted["reanchored"], serde_json::json!([c]));
    let list = annox(dir.path(), &["list"]);
    assert_eq!((&list[0]["quote"], &list[0]["resolution"]), (&"prove that the bound".into(), &"exact".into()));
}

#[test]
fn edited_quotes_are_found_between_their_prefix_and_suffix() {
    let dir = setup(DOC);
    annox(dir.path(), &["comment", "paper.md", "--quote", "we prove that", "--body", "x"]);
    std::fs::write(dir.path().join("paper.md"), DOC.replace("we prove", "we formally prove")).unwrap();
    assert_eq!(annox(dir.path(), &["list"])[0]["resolution"], "relocated");
}

#[test]
fn relocated_suggestions_need_confirmation() {
    let dir = setup(DOC);
    let s = id(&annox(dir.path(), &["suggest", "paper.md", "--quote", "teh", "--replace", "the"]));
    // Rewrite everything around the quote, so only a quote search finds it.
    std::fs::write(dir.path().join("paper.md"), "Something else.\nNow teh end.\n").unwrap();
    let err = error(dir.path(), &["accept", &s]);
    assert!(err.contains("line 2") && err.contains("--confirmed"), "{err}");
    annox(dir.path(), &["accept", &s, "--confirmed"]);
    assert_eq!(std::fs::read_to_string(dir.path().join("paper.md")).unwrap(), "Something else.\nNow the end.\n");

    let t = id(&annox(dir.path(), &["suggest", "paper.md", "--quote", "end", "--replace", "start"]));
    std::fs::write(dir.path().join("paper.md"), "Nothing here.\n").unwrap();
    assert!(error(dir.path(), &["accept", &t]).contains("stale"));
    assert_eq!(annox(dir.path(), &["list"])[0]["resolution"], "orphaned");
}

#[test]
fn rejects_unknown_options() {
    let dir = setup(DOC);
    let err = error(dir.path(), &["comment", "paper.md", "--quote", "teh", "--bdy", "x"]);
    assert!(err.contains("unexpected argument '--bdy'") && err.contains("'--body'"), "{err}");
}

#[test]
fn values_may_start_with_a_hyphen() {
    let dir = setup("- item one\n- item two\n");
    let s = id(&annox(
        dir.path(),
        &["suggest", "paper.md", "--quote", "- item two", "--replace", "- item 2", "--body", "-"],
    ));
    let list = annox(dir.path(), &["list"]);
    assert_eq!((&list[0]["id"], &list[0]["replacement"]), (&s.into(), &"- item 2".into()));
}

#[test]
fn retarget_and_reattach_rescue_stale_annotations() {
    let dir = setup(DOC);
    let s = id(&annox(dir.path(), &["suggest", "paper.md", "--quote", "teh", "--replace", "the"]));
    let c = id(&annox(dir.path(), &["comment", "paper.md", "--quote", "Section 3", "--body", "Which?"]));
    std::fs::write(dir.path().join("paper.md"), "In Chapter 3, we prove that tha bound holds.\n").unwrap();
    let list = annox(dir.path(), &["list"]);
    assert!(list.as_array().unwrap().iter().all(|a| a["resolution"] == "orphaned"));

    assert!(error(dir.path(), &["retarget", &c, "--quote", "Chapter 3", "--replace", "x"]).contains("annox reattach"));
    assert!(error(dir.path(), &["reattach", &s, "--quote", "tha"]).contains("annox retarget"));
    annox(dir.path(), &["retarget", &s, "--quote", "tha bound", "--replace", "the bound"]);
    annox(dir.path(), &["reattach", &c, "--quote", "Chapter 3"]);
    let list = annox(dir.path(), &["list"]);
    let by_kind = |k: &str| list.as_array().unwrap().iter().find(|a| a["kind"] == k).unwrap().clone();
    assert_eq!(
        (&by_kind("suggestion")["quote"], &by_kind("suggestion")["applicable"]),
        (&"tha bound".into(), &true.into())
    );
    assert_eq!(
        (&by_kind("comment")["quote"], &by_kind("comment")["resolution"]),
        (&"Chapter 3".into(), &"exact".into())
    );

    annox(dir.path(), &["accept", &s]);
    assert!(error(dir.path(), &["retarget", &s, "--quote", "the", "--replace", "a"]).contains("only open"));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("paper.md")).unwrap(),
        "In Chapter 3, we prove that the bound holds.\n"
    );
}

#[test]
fn reattach_to_the_suggested_location() {
    let dir = setup("# Plan\n\nExisting projects are backfilled to NULL, which means the in-process legacy path.\n\nNext: workers.\n");
    let c = id(&annox(
        dir.path(),
        &[
            "comment",
            "paper.md",
            "--quote",
            "Existing projects are backfilled to NULL, which means the in-process legacy path.",
            "--body",
            "Why?",
        ],
    ));
    assert!(error(dir.path(), &["reattach", &c, "--suggested"]).contains("isn't orphaned"));
    std::fs::write(dir.path().join("paper.md"), "# Plan\n\nAll existing projects are backfilled to the first line, which means there is no legacy path.\n\nWorkers come next.\n").unwrap();
    let list = annox(dir.path(), &["list", "--broken"]);
    let suggested = &list[0]["suggested"];
    assert_eq!(suggested["line"], 3);
    assert_eq!(
        suggested["quote"],
        "existing projects are backfilled to the first line, which means there is no legacy path."
    );
    assert!(error(dir.path(), &["reattach", &c, "--suggested", "--quote", "x"]).contains("cannot be used with"));

    annox(dir.path(), &["reattach", &c, "--suggested"]);
    let list = annox(dir.path(), &["list"]);
    assert_eq!(list[0]["resolution"], "exact");
    assert_eq!(list[0]["quote"], suggested["quote"]);
    assert!(list[0].get("suggested").is_none());

    // Nothing left to suggest once the text is gone.
    std::fs::write(dir.path().join("paper.md"), "# Plan\n\nTBD.\n").unwrap();
    assert!(annox(dir.path(), &["list"])[0].get("suggested").is_none());
    assert!(error(dir.path(), &["reattach", &c, "--suggested"]).contains("no suggested location"));
}

#[test]
fn restore_undoes_delete() {
    let dir = setup(DOC);
    let c = id(&annox(dir.path(), &["comment", "paper.md", "--quote", "Section 3", "--body", "Which?"]));
    annox(dir.path(), &["delete", &c]);
    assert_eq!(annox(dir.path(), &["list"]), serde_json::json!([]));
    annox(dir.path(), &["restore", &c]);
    assert_eq!(annox(dir.path(), &["list"])[0]["id"], c.as_str());
}

#[test]
fn list_filters() {
    let dir = setup(DOC);
    let ids = |args: &[&str]| -> Vec<String> {
        let mut ids: Vec<String> = annox(dir.path(), args).as_array().unwrap().iter().map(id).collect();
        ids.sort();
        ids
    };
    let sorted = |mut v: Vec<String>| {
        v.sort();
        v
    };
    let c = id(&annox(dir.path(), &["comment", "paper.md", "--quote", "Section 3", "--body", "Which?"]));
    let s = id(&annox(dir.path(), &["suggest", "paper.md", "--quote", "teh", "--replace", "the"]));
    let args = ["comment", "paper.md", "--quote", "prove", "--body", "x", "--author", "urn:test:user"];
    let theirs = id(&cli::run(&args.map(String::from), dir.path()).unwrap());
    let h = id(&annox(dir.path(), &["highlight", "paper.md", "--quote", "Section 3"]));
    assert_eq!(ids(&["list", "--kind", "highlight"]), vec![h.clone()]);
    annox(dir.path(), &["delete", &h]);
    assert_eq!(ids(&["list", "--kind", "suggestion"]), vec![s.clone()]);
    assert_eq!(ids(&["list", "--kind", "comment"]), sorted(vec![c.clone(), theirs.clone()]));
    assert_eq!(ids(&["list", "--author", "urn:test:agent", "--kind", "comment"]), vec![c.clone()]);
    assert_eq!(ids(&["list", "--not-author", "urn:test:agent"]), vec![theirs.clone()]);
    assert_eq!(ids(&["list", "--author", "urn:test:user", "--author", "urn:test:agent", "--kind", "comment"]).len(), 2);
    // Everything here was created today, so the dates only separate past from future.
    assert_eq!(ids(&["list", "--since", "2000-01-01"]).len(), 3);
    assert!(ids(&["list", "--since", "2999-01-01"]).is_empty());
    assert_eq!(ids(&["list", "--until", "2999-01-01"]).len(), 3);
    assert!(ids(&["list", "--until", "2000-01-01T00:00:00Z"]).is_empty());
    assert!(error(dir.path(), &["list", "--since", "yesterday"]).contains("isn't a UTC date"));
    assert!(error(dir.path(), &["list", "--until", "2026-13-01"]).contains("isn't a UTC date"));
    annox(dir.path(), &["delete", &theirs]);
    assert!(error(dir.path(), &["list", "--kind", "reply"]).contains("invalid value"));

    annox(dir.path(), &["status", &c, "resolved"]);
    assert_eq!(ids(&["list", "--status", "resolved"]), vec![c.clone()]);
    assert_eq!(ids(&["list", "--status", "open,resolved"]), sorted(vec![c.clone(), s.clone()]));

    assert_eq!(ids(&["list", "--broken"]), Vec::<String>::new());
    std::fs::write(dir.path().join("paper.md"), "Nothing here.\n").unwrap();
    assert_eq!(ids(&["list", "--broken"]), vec![s.clone()]);
    assert!(!ids(&["list", "--broken", "--all"]).contains(&c), "closed annotations aren't broken");
}

#[test]
fn list_by_quote_includes_closed_annotations() {
    let dir = setup(DOC);
    let list = |args: &[&str]| -> Vec<Value> { annox(dir.path(), args).as_array().unwrap().clone() };
    let ids = |args: &[&str]| -> Vec<String> {
        let mut ids: Vec<String> = list(args).iter().map(id).collect();
        ids.sort();
        ids
    };
    let sorted = |mut v: Vec<String>| {
        v.sort();
        v
    };
    let elsewhere = id(&annox(dir.path(), &["comment", "paper.md", "--quote", "Section 3", "--body", "Which?"]));
    let accepted = id(&annox(dir.path(), &["suggest", "paper.md", "--quote", "teh", "--replace", "the"]));
    annox(dir.path(), &["accept", &accepted]);
    let open = id(&annox(
        dir.path(),
        &["comment", "paper.md", "--quote", "bound is tight", "--occurrence", "1", "--body", "x"],
    ));
    let rejected = id(&annox(dir.path(), &["suggest", "paper.md", "--quote", "prove", "--replace", "show"]));
    annox(dir.path(), &["status", &rejected, "rejected"]);
    let deleted = id(&annox(dir.path(), &["comment", "paper.md", "--quote", "we prove", "--body", "x"]));
    annox(dir.path(), &["delete", &deleted]);
    let deletion =
        id(&annox(dir.path(), &["suggest", "paper.md", "--quote", " is tight", "--occurrence", "2", "--replace", ""]));
    annox(dir.path(), &["accept", &deletion]);

    let quote = ["list", "paper.md", "--quote", "prove that the bound"];
    assert_eq!(ids(&quote), sorted(vec![accepted.clone(), open.clone(), rejected.clone()]));
    let shown = list(&quote).into_iter().find(|v| v["id"] == accepted.as_str()).unwrap();
    assert_eq!((&shown["line"], &shown["quote"], &shown["replacement"]), (&1.into(), &"teh".into(), &"the".into()));
    assert!(!ids(&quote).contains(&elsewhere));
    assert!(ids(&[&quote[..], &["--all"]].concat()).contains(&deleted));
    assert_eq!(ids(&[&quote[..], &["--status", "open"]].concat()), vec![open.clone()]);
    assert_eq!(
        ids(&["list", "paper.md", "--quote", "The bound."]),
        vec![deletion],
        "an accepted deletion is where it cut"
    );
    assert!(error(dir.path(), &["list", "--quote", "prove"]).contains("FILE"));
}

#[test]
fn show_prints_one_thread() {
    let dir = setup(DOC);
    let c = id(&annox(dir.path(), &["comment", "paper.md", "--quote", "Section 3", "--body", "Which?"]));
    let r = id(&annox(dir.path(), &["reply", &c, "--body", "The third."]));
    annox(dir.path(), &["status", &c, "resolved"]);
    let shown = annox(dir.path(), &["show", &c]);
    assert_eq!((&shown["status"], &shown["replies"][0]["body"]), (&"resolved".into(), &"The third.".into()));
    assert_eq!(annox(dir.path(), &["show", &r]), shown, "a reply shows its thread");
    assert!(error(dir.path(), &["show", "nope"]).contains("unknown annotation"));
}

#[test]
fn history_lists_who_did_what() {
    let dir = setup(DOC);
    let c = id(&annox(dir.path(), &["comment", "paper.md", "--quote", "Section 3", "--body", "Which?"]));
    let s = id(&annox(dir.path(), &["suggest", "paper.md", "--quote", "teh", "--replace", "the"]));
    let r = id(&annox(dir.path(), &["reply", &c, "--body", "The third."]));
    annox(dir.path(), &["status", &c, "resolved"]);
    annox(dir.path(), &["edit", &r, "--body", "The third one."]);
    annox(dir.path(), &["status", &c, "open"]);
    annox(dir.path(), &["accept", &s]);

    let events = annox(dir.path(), &["history", &c]);
    let types: Vec<&str> = events.as_array().unwrap().iter().map(|e| e["type"].as_str().unwrap()).collect();
    assert_eq!(types, ["create", "create", "status", "edit", "status"], "the thread, interleaved");
    assert_eq!(annox(dir.path(), &["history", &r]), events, "a reply shows its thread");
    let shown = annox(dir.path(), &["show", &c]);
    assert_eq!(shown["editedBy"], Value::Null);
    assert_eq!(shown["replies"][0]["editedBy"]["author"]["name"], "Agent");
    let text = plain(render::history(&events));
    let actions: Vec<&str> = text.lines().map(|l| l.split("  ").nth(2).unwrap()).collect();
    assert_eq!(
        actions,
        ["commented: Which?", "replied: The third.", "resolved", "edited reply: The third one.", "reopened"]
    );
    assert!(text.lines().all(|l| l.contains("  Agent  ")), "{text}");

    let text = plain(render::history(&annox(dir.path(), &["history", &s])));
    assert_eq!(text.lines().map(|l| l.split("  ").nth(2).unwrap()).collect::<Vec<_>>(), ["suggested: the", "accepted"]);
    assert!(error(dir.path(), &["history", "nope"]).contains("unknown annotation"));
}

#[test]
fn init_local_keeps_the_workspace_out_of_git() {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| std::process::Command::new("git").args(args).current_dir(dir.path()).output().unwrap();
    git(&["init", "-q"]);
    std::fs::write(dir.path().join("paper.md"), DOC).unwrap();
    annox(dir.path(), &["init", "--local"]);
    annox(dir.path(), &["comment", "paper.md", "--quote", "teh", "--body", "typo"]);
    let status = String::from_utf8(git(&["status", "--porcelain", "--untracked-files=all"]).stdout).unwrap();
    assert_eq!(status, "?? paper.md\n");
    // Running it again on an existing workspace doesn't repeat the line.
    annox(dir.path(), &["init", "--local"]);
    let ignore = std::fs::read_to_string(dir.path().join(".annox/.gitignore")).unwrap();
    assert_eq!(ignore.lines().filter(|l| *l == "*").count(), 1);
}

#[test]
fn report_counts_each_document() {
    let dir = setup(DOC);
    std::fs::write(dir.path().join("notes.md"), "Some notes.\n").unwrap();
    let c = id(&annox(dir.path(), &["comment", "paper.md", "--quote", "Section 3", "--body", "Which?"]));
    annox(dir.path(), &["comment", "paper.md", "--quote", "prove", "--body", "x"]);
    annox(dir.path(), &["suggest", "paper.md", "--quote", "teh", "--replace", "the"]);
    annox(dir.path(), &["status", &c, "resolved"]);
    let gone = id(&annox(dir.path(), &["comment", "notes.md", "--quote", "notes", "--body", "y"]));
    annox(dir.path(), &["comment", "notes.md", "--quote", "Some", "--body", "z"]);
    annox(dir.path(), &["delete", &gone]);
    std::fs::remove_file(dir.path().join("notes.md")).unwrap();

    let report = annox(dir.path(), &["report"]);
    let docs = report["documents"].as_array().unwrap();
    assert_eq!(docs.len(), 2);
    let (notes, paper) = (&docs[0], &docs[1]);
    assert_eq!((&notes["path"], &notes["missing"], &notes["orphaned"]), (&"notes.md".into(), &true.into(), &1.into()));
    assert_eq!(notes["comments"]["open"], 1, "deleted annotations aren't counted");
    assert_eq!((&paper["comments"]["open"], &paper["comments"]["resolved"]), (&1.into(), &1.into()));
    assert_eq!((&paper["suggestions"]["open"], &paper["stale"]), (&1.into(), &0.into()));
    assert_eq!(annox(dir.path(), &["report", "paper.md"])["documents"].as_array().unwrap().len(), 1);

    let text = plain(render::report(&report));
    assert_eq!(
        text,
        "notes.md  file missing · 1 open comment · 1 orphaned\n\
         paper.md  1 open suggestion · 1 open comment · 1 closed\n"
    );
    assert_eq!(plain(render::report(&serde_json::json!({ "documents": [] }))), "no annotations\n");

    assert_eq!(
        plain(render::report_verbose(&report)),
        "notes.md  (file missing)\n  comments     1 open\n  needs work   1 orphaned\n\
         paper.md\n  suggestions  1 open\n  comments     1 open · 1 resolved\n"
    );
    assert_eq!(plain(render::report_verbose(&serde_json::json!({ "documents": [] }))), "no annotations\n");
}

#[test]
fn report_groups_by_author() {
    let dir = setup(DOC);
    let ada = |name: &str, args: &[&str]| {
        let mut args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        args.extend(["--author", "mailto:ada@example.org", "--name", name].map(String::from));
        cli::run(&args, dir.path()).unwrap()
    };
    let c = id(&annox(dir.path(), &["comment", "paper.md", "--quote", "Section 3", "--body", "Which?"]));
    ada("Ada", &["reply", &c, "--body", "The third."]);
    ada("Ada Lovelace", &["reply", &c, "--body", "Or the fourth."]);
    let s = id(&ada("Ada Lovelace", &["suggest", "paper.md", "--quote", "teh", "--replace", "the"]));
    annox(dir.path(), &["reply", &s, "--body", "Yes."]);
    let done = id(&annox(dir.path(), &["comment", "paper.md", "--quote", "prove", "--body", "x"]));
    annox(dir.path(), &["status", &done, "resolved"]);

    let report = annox(dir.path(), &["report"]);
    assert_eq!(report["documents"][0]["replies"], 3, "replies count on documents too");

    let report = annox(dir.path(), &["report", "--by", "author"]);
    let authors = report["authors"].as_array().unwrap();
    assert_eq!(authors.len(), 2);
    let (ada_entry, agent) = (&authors[0], &authors[1]);
    assert_eq!(ada_entry["author"], serde_json::json!({ "id": "mailto:ada@example.org", "name": "Ada Lovelace" }));
    assert_eq!((&ada_entry["suggestions"]["open"], &ada_entry["comments"]["open"]), (&1.into(), &0.into()));
    assert_eq!(ada_entry["replies"], 2);
    assert_eq!((&agent["comments"]["open"], &agent["comments"]["resolved"]), (&1.into(), &1.into()));
    assert_eq!(agent["replies"], 1);
    assert_eq!(
        plain(render::report(&report)),
        "Ada Lovelace <mailto:ada@example.org>  1 open suggestion · 2 replies\n\
         Agent <urn:test:agent>                 1 open comment · 1 reply · 1 closed\n"
    );

    let nested = annox(dir.path(), &["report", "--by", "author,document"]);
    assert_eq!(nested["authors"][0]["documents"][0]["path"], "paper.md");
    assert_eq!(nested["authors"][0]["documents"][0]["replies"], 2);
    assert_eq!(
        plain(render::report(&nested)),
        "Ada Lovelace <mailto:ada@example.org>  1 open suggestion · 2 replies\n\
         \x20 paper.md                             1 open suggestion · 2 replies\n\
         Agent <urn:test:agent>                 1 open comment · 1 reply · 1 closed\n\
         \x20 paper.md                             1 open comment · 1 reply · 1 closed\n"
    );
    let nested = annox(dir.path(), &["report", "--by", "document,author"]);
    assert_eq!(nested["documents"][0]["authors"].as_array().unwrap().len(), 2);

    // Filters pick the threads; grouping then counts everyone in them.
    let mine = annox(dir.path(), &["report", "--by", "author", "--mine", "--as", "urn:test:agent"]);
    assert_eq!(mine["authors"][0]["author"]["id"], "urn:test:agent");
    assert_eq!(mine["authors"][0]["suggestions"]["open"], 0, "Ada's suggestion is filtered out");
    assert_eq!(
        (&mine["authors"][1]["author"]["id"], &mine["authors"][1]["replies"]),
        (&"mailto:ada@example.org".into(), &2.into())
    );

    assert!(error(dir.path(), &["report", "--by", "author,author"]).contains("--by author is given twice"));
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git").arg("-C").arg(dir).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn commit_takes_only_annotation_events() {
    let dir = setup(DOC);
    assert!(error(dir.path(), &["commit"]).contains("not a git repository"));
    assert!(annox(dir.path(), &["report"]).get("uncommitted").is_none());

    git(dir.path(), &["init", "--quiet"]);
    git(dir.path(), &["config", "user.email", "ada@example.org"]);
    git(dir.path(), &["config", "user.name", "Ada"]);
    git(dir.path(), &["config", "commit.gpgsign", "false"]);
    let c = id(&annox(dir.path(), &["comment", "paper.md", "--quote", "Section 3", "--body", "Which one?"]));
    annox(dir.path(), &["reply", &c, "--body", "The third."]);
    annox(dir.path(), &["comment", "paper.md", "--quote", "teh", "--body", "draft", "--local"]);
    git(dir.path(), &["add", "paper.md"]);

    let report = annox(dir.path(), &["report"]);
    // annox.json, .gitignore, the document event, and two annotation events.
    assert_eq!((&report["uncommitted"], &report["documents"][0]["uncommitted"]), (&5.into(), &2.into()));
    assert!(plain(render::report(&report)).contains("2 uncommitted changes"));
    assert!(plain(render::report(&report)).ends_with("5 files to commit; see `annox commit --dry-run`\n"));
    let verbose = plain(render::report_verbose(&report));
    assert!(verbose.contains("\n  uncommitted  2 changes\n"));
    assert!(verbose.ends_with("5 files to commit; see `annox commit --dry-run`\n"));

    let planned = annox(dir.path(), &["commit", "--dry-run"]);
    assert_eq!(planned["commit"], Value::Null);
    assert_eq!(planned["message"], "chore(annox): 1 comment, 1 reply on paper.md");
    assert_eq!(planned["files"], 5);
    assert_eq!(
        planned["documents"],
        serde_json::json!({ "paper.md": { "comments": 1, "suggestions": 0, "replies": 1, "updates": 0 } })
    );
    assert_eq!(git(dir.path(), &["diff", "--cached", "--name-only"]), "paper.md\n", "a dry run stages nothing");

    let committed = annox(dir.path(), &["commit"]);
    assert_eq!((&committed["message"], &committed["files"]), (&planned["message"], &planned["files"]));
    let files = git(dir.path(), &["show", "--name-only", "--format=", "HEAD"]);
    assert_eq!(files.lines().count(), 5);
    assert!(files.lines().all(|f| f.starts_with(".annox/") && !f.starts_with(".annox/local/")), "{files}");
    // What the user had staged stays staged, and out of the commit.
    assert_eq!(git(dir.path(), &["diff", "--cached", "--name-only"]), "paper.md\n");
    assert_eq!(annox(dir.path(), &["report"])["uncommitted"], 0);

    assert_eq!(annox(dir.path(), &["commit"])["commit"], Value::Null);
    annox(dir.path(), &["status", &c, "resolved"]);
    let committed = annox(dir.path(), &["commit", "-m", "Resolve review"]);
    assert_eq!(committed["message"], "Resolve review");
    assert_eq!(committed["files"], 1);
}

#[test]
fn unread_is_kept_per_reader() {
    let dir = setup(DOC);
    let me = "mailto:ada@example.org";
    let unread = |reader: &str| annox(dir.path(), &["list", "--unread", "--as", reader]);
    let as_ada = |args: &[&str]| {
        let args: Vec<String> = args.iter().chain(&["--author", me]).map(|s| s.to_string()).collect();
        cli::run(&args, dir.path()).unwrap()
    };
    // Both readers start from a baseline: nothing is unread.
    assert_eq!(unread(me), serde_json::json!([]));
    assert_eq!(unread("urn:test:agent"), serde_json::json!([]));

    // The agent comments: new to Ada, not to the agent.
    let comment = id(&annox(dir.path(), &["comment", "paper.md", "--quote", "teh", "--body", "Typo?"]));
    assert_eq!(unread(me)[0]["id"], comment.as_str());
    assert_eq!(unread(me)[0]["unread"], true);
    assert_eq!(unread("urn:test:agent"), serde_json::json!([]));

    // The agent marking everything read leaves Ada's state alone.
    annox(dir.path(), &["read", "--all"]);
    assert_eq!(unread(me).as_array().unwrap().len(), 1);

    // Ada replies, which marks the thread read for her and is new to the agent.
    let reply = as_ada(&["reply", &comment, "--body", "Yes"]);
    assert_eq!(unread(me), serde_json::json!([]));
    let agent = unread("urn:test:agent");
    assert_eq!(agent[0]["unread"], false);
    assert_eq!(agent[0]["replies"][0]["id"], reply["id"]);
    assert_eq!(agent[0]["replies"][0]["unread"], true);

    // Metadata alone never puts a thread back in the other reader's inbox.
    let other = id(&as_ada(&["highlight", "paper.md", "--quote", "prove"]));
    annox(dir.path(), &["tags", "--declare", "question"]);
    annox(dir.path(), &["tag", &comment, "question"]);
    annox(dir.path(), &["link", &other, &comment]);
    assert_eq!(unread(me), serde_json::json!([]));

    // Resolved threads with news are still listed.
    as_ada(&["status", &comment, "resolved"]);
    assert_eq!(unread("urn:test:agent")[0]["status"], "resolved");
    annox(dir.path(), &["read", &comment]);
    assert_eq!(unread("urn:test:agent"), serde_json::json!([]));
    assert!(error(dir.path(), &["read", "nope"]).contains("unknown annotation"));
}

#[test]
fn watch_reports_threads_addressed_to_the_reader() {
    use std::time::{Duration, Instant};
    let dir = setup(DOC);
    let as_user = |args: &[&str]| {
        let mut args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        args.extend(["--author".into(), "urn:test:user".into()]);
        cli::run(&args, dir.path()).unwrap()
    };
    // Already there when the agent starts watching.
    as_user(&["comment", "paper.md", "--quote", "Section 3", "--body", "@agent before"]);
    let options = cli::Watch {
        reader: Some("urn:test:agent".into()),
        mention: vec!["@Agent".into()],
        settle: 1000,
        ..cli::Watch::default()
    };
    let mut watcher = cli::Watcher::new(options, dir.path()).unwrap();
    let start = Instant::now();
    let ids = |views: Vec<Value>| views.iter().map(id).collect::<Vec<_>>();
    assert_eq!(ids(watcher.poll(start).unwrap()), Vec::<String>::new(), "a new reader starts with nothing unread");

    let asked = id(&as_user(&["comment", "paper.md", "--quote", "teh bound", "--body", "@agent typo?"]));
    as_user(&["comment", "paper.md", "--quote", "Section 3", "--occurrence", "1", "--body", "not for the agent"]);
    assert_eq!(ids(watcher.poll(start).unwrap()), Vec::<String>::new(), "it waits for the thread to settle");
    let later = start + Duration::from_millis(1100);
    assert_eq!(ids(watcher.poll(later).unwrap()), vec![asked.clone()]);
    assert_eq!(ids(watcher.poll(later).unwrap()), Vec::<String>::new(), "reported once");

    // The agent answers: its own writes don't make the thread unread.
    annox(dir.path(), &["reply", &asked, "--body", "Fixed in a suggestion."]);
    assert_eq!(ids(watcher.poll(later).unwrap()), Vec::<String>::new());
    // A reply on a thread the agent wrote in is addressed to it, mention or not.
    as_user(&["reply", &asked, "--body", "Thanks!"]);
    watcher.poll(later).unwrap();
    let much_later = later + Duration::from_millis(1100);
    let reported = watcher.poll(much_later).unwrap();
    assert_eq!(ids(reported.clone()), vec![asked.clone()]);
    assert_eq!(reported[0]["replies"][1]["unread"], true);

    annox(dir.path(), &["read", &asked]);
    assert_eq!(ids(watcher.poll(much_later).unwrap()), Vec::<String>::new());
}

#[test]
fn log_lists_and_follows_every_event() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    let dir = setup(DOC);
    std::fs::write(dir.path().join("other.md"), "Another document.\n").unwrap();
    let c = id(&annox(dir.path(), &["comment", "paper.md", "--quote", "Section 3", "--body", "Which one?"]));
    let r = id(&annox(dir.path(), &["reply", &c, "--body", "The third."]));
    annox(dir.path(), &["edit", &r, "--body", "The third one."]);
    annox(dir.path(), &["comment", "other.md", "--quote", "Another", "--body", "Elsewhere."]);

    let log = annox(dir.path(), &["log", "paper.md"]);
    let types: Vec<_> = log.as_array().unwrap().iter().map(|e| (e["type"].clone(), e["thread"].clone())).collect();
    assert_eq!(
        types,
        vec![
            ("create".into(), c.clone().into()),
            ("create".into(), c.clone().into()),
            ("edit".into(), c.clone().into())
        ]
    );
    assert_eq!(log[0]["path"], "paper.md");
    assert_eq!(annox(dir.path(), &["log"]).as_array().unwrap().len(), 4);
    let text = plain(render::log(&log));
    assert!(text.lines().nth(2).unwrap().ends_with("edited reply: The third one."), "{text}");

    // Following prints only what's written after it starts, by anyone.
    let stop = AtomicBool::new(false);
    let seen = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        scope.spawn(|| {
            cli::follow_log(None, dir.path(), &stop, |e| {
                seen.lock().unwrap().push(e);
                Ok(())
            })
            .unwrap()
        });
        std::thread::sleep(std::time::Duration::from_millis(300));
        annox(dir.path(), &["status", &c, "resolved"]);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while seen.lock().unwrap().is_empty() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        stop.store(true, Ordering::Relaxed);
    });
    let seen = seen.into_inner().unwrap();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert_eq!(
        (&seen[0]["type"], &seen[0]["status"], &seen[0]["author"]["id"]),
        (&"status".into(), &"resolved".into(), &"urn:test:agent".into())
    );
}

/// A renderer's output without its colors.
fn plain(text: String) -> String {
    anstream::adapter::strip_str(&text).to_string()
}

#[test]
fn list_by_lines_includes_closed_annotations() {
    let dir = setup(DOC);
    let d = dir.path();
    let ids = |args: &[&str]| -> Vec<String> { annox(d, args).as_array().unwrap().iter().map(id).collect() };
    annox(d, &["comment", "paper.md", "--quote", "Section 3", "--body", "Which?"]);
    let accepted = id(&annox(d, &["suggest", "paper.md", "--quote", "The bound", "--replace", "This bound"]));
    annox(d, &["accept", &accepted]);
    let open = id(&annox(d, &["comment", "paper.md", "--quote", "is tight.", "--occurrence", "2", "--body", "x"]));

    assert_eq!(ids(&["list", "paper.md", "--lines", "2"]), vec![accepted.clone(), open.clone()]);
    assert_eq!(ids(&["list", "paper.md", "--lines", "2,"]).len(), 2);
    assert_eq!(ids(&["list", "paper.md", "--lines", "2,9"]).len(), 2, "stops at the last line");
    assert_eq!(ids(&["list", "paper.md", "--lines", "1,2"]).len(), 3);
    assert_eq!(ids(&["list", "paper.md", "--lines", "2", "--status", "open"]), vec![open]);
    let shown = &annox(d, &["list", "paper.md", "--lines", "2"])[0];
    assert_eq!(shown["acceptedBy"]["author"]["id"], "urn:test:agent");
    assert!(text(d, &["show", &accepted]).contains("Agent accepted it on "));

    assert!(error(d, &["list", "paper.md", "--lines", "3"]).contains("the file has 2 lines"));
    assert!(error(d, &["list", "paper.md", "--lines", "2,1"]).contains("ends before it starts"));
    assert!(error(d, &["list", "paper.md", "--lines", "0"]).contains("numbered from 1"));
    assert!(error(d, &["list", "--lines", "1"]).contains("FILE"));
}

/// Accepts suggestion `id` as Sam, rather than as the test's agent.
fn accept_as_sam(cwd: &Path, id: &str) {
    let args = ["accept", id, "--author", "mailto:sam@example.com", "--name", "Sam"].map(String::from);
    cli::run(&args, cwd).unwrap();
}

#[test]
fn blame_credits_accepted_suggestions() {
    let dir = setup("one teh two\nthree four\nfive six\nseven\n");
    let d = dir.path();
    let typo = id(&annox(d, &["suggest", "paper.md", "--quote", "teh", "--replace", "the"]));
    accept_as_sam(d, &typo);
    let split = id(&annox(d, &["suggest", "paper.md", "--quote", "four", "--replace", "four\nfour and a half"]));
    accept_as_sam(d, &split);
    // Reverted, so its text is gone and the revert is credited instead.
    let six = id(&annox(d, &["suggest", "paper.md", "--quote", "six", "--replace", "6"]));
    accept_as_sam(d, &six);
    let revert = annox(d, &["revert", &six, "--accept"]);
    // Edited after it was accepted, so it's no longer what Sam accepted.
    let seven = id(&annox(d, &["suggest", "paper.md", "--quote", "seven", "--replace", "seventh"]));
    accept_as_sam(d, &seven);
    let path = d.join("paper.md");
    std::fs::write(&path, std::fs::read_to_string(&path).unwrap().replace("seventh", "eighth")).unwrap();

    let blame = annox(d, &["blame", "paper.md"]);
    assert_eq!(blame["git"], false, "not a repository");
    let lines = blame["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 5);
    assert!(lines.iter().all(|l| l["commit"].is_null()));
    let on = |n: usize| -> Vec<String> {
        lines[n - 1]["suggestions"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect()
    };
    assert_eq!((on(1), on(2), on(3)), (vec![typo.clone()], vec![split.clone()], vec![split.clone()]));
    assert_eq!(on(4), vec![revert["id"].as_str().unwrap().to_owned()]);
    assert!(on(5).is_empty(), "{blame}");
    let credited = &blame["suggestions"][0];
    assert_eq!(
        (&credited["author"]["id"], &credited["acceptedBy"]["author"]["name"]),
        (&"urn:test:agent".into(), &"Sam".into())
    );

    let lines = annox(d, &["blame", "paper.md", "-L", "3,4"]);
    assert_eq!(
        lines["lines"].as_array().unwrap().iter().map(|l| l["line"].as_u64().unwrap()).collect::<Vec<_>>(),
        [3, 4]
    );
    let shown = text(d, &["blame", "paper.md", "-L", "3,4"]);
    // The split is noted on line 3, the first shown, though it starts on line 2.
    assert!(
        shown.starts_with(
            "3 • four and a half\n    ↳ “four” → “four four and a half”  Agent suggested it, Sam accepted it on "
        ),
        "{shown}"
    );
    assert!(shown.contains("4 • five six\n    ↳ “6” → “six”  Agent suggested and accepted it on "), "{shown}");
    assert!(shown.contains(&format!("reverts {six}")), "{shown}");
    assert!(error(d, &["blame", "paper.md", "-L", "6"]).contains("the file has 5 lines"));
}

#[test]
fn blame_names_git_commits() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let git = |args: &[&str]| {
        let status = std::process::Command::new("git")
            .args(["-c", "user.name=Ann", "-c", "user.email=ann@example.com"])
            .args(args)
            .current_dir(d)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    };
    git(&["init", "-q"]);
    std::fs::write(d.join("paper.md"), "teh first line\nthe second line\n").unwrap();
    annox(d, &["init"]);
    git(&["add", "paper.md"]);
    git(&["commit", "-q", "-m", "Draft"]);
    let typo = id(&annox(d, &["suggest", "paper.md", "--quote", "teh", "--replace", "the"]));
    accept_as_sam(d, &typo);

    let blame = annox(d, &["blame", "paper.md"]);
    assert_eq!(blame["git"], true);
    assert!(blame["lines"][0]["commit"].is_null(), "accepted, not committed yet");
    let commit = &blame["lines"][1]["commit"];
    assert_eq!((&commit["author"]["name"], &commit["author"]["email"]), (&"Ann".into(), &"ann@example.com".into()));
    assert_eq!(commit["summary"], "Draft");
    assert!(commit["time"].as_str().unwrap().ends_with('Z'));

    let shown = text(d, &["blame", "paper.md"]);
    let short = &commit["id"].as_str().unwrap()[..7];
    let date = &commit["time"].as_str().unwrap()[..10];
    assert!(shown.starts_with("-------  not committed              1 • the first line\n"), "{shown}");
    assert!(shown.contains(&format!("{short}  Ann            {date}  2   the second line\n")), "{shown}");

    // Not tracked by git: no commits, and no error.
    std::fs::write(d.join("notes.md"), "notes\n").unwrap();
    assert_eq!(annox(d, &["blame", "notes.md"])["git"], false);
}

#[test]
fn reactions_and_approvals() {
    let dir = setup(DOC);
    let s = id(&annox(dir.path(), &["suggest", "paper.md", "--quote", "teh", "--replace", "the"]));
    let reacted = annox(dir.path(), &["react", &s, "👍"]);
    assert_eq!(reacted["changed"], true);
    // Reacting again changes nothing.
    assert_eq!(annox(dir.path(), &["react", &s, "👍"])["changed"], false);
    let list = annox(dir.path(), &["list"]);
    assert_eq!(list[0]["reactions"]["👍"][0]["author"]["id"], "urn:test:agent");
    assert_eq!(list[0]["approvals"][0]["stale"], false);

    // Re-targeting makes the approval stale.
    annox(dir.path(), &["retarget", &s, "--quote", "teh bound", "--replace", "the bound"]);
    assert_eq!(annox(dir.path(), &["list"])[0]["approvals"][0]["stale"], true);

    annox(dir.path(), &["react", &s, "👍", "--remove"]);
    let list = annox(dir.path(), &["list"]);
    assert!(list[0].get("reactions").is_none() && list[0].get("approvals").is_none(), "{list}");

    let history = render::history(&annox(dir.path(), &["history", &s]));
    assert!(history.contains("reacted 👍") && history.contains("removed 👍"), "{history}");
    assert!(error(dir.path(), &["react", &s, ""]).contains("empty"));

    // Approved open suggestions are counted in the report.
    annox(dir.path(), &["react", &s, "👍"]);
    let report = annox(dir.path(), &["report"]);
    assert_eq!(report["documents"][0]["approved"], 1);
    assert_eq!(plain(render::report(&report)), "paper.md  1 open suggestion · 1 approved\n");
    assert_eq!(plain(render::report_verbose(&report)), "paper.md\n  suggestions  1 open · 1 approved\n");
}

/// What `annox ARGS` prints as text in `cwd`.
fn text(cwd: &Path, args: &[&str]) -> String {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let render = render::of(&cli::parse(&args).unwrap());
    plain(render(&annox(cwd, &args.iter().map(String::as_str).collect::<Vec<_>>())))
}

#[test]
fn prints_threads_as_text() {
    let dir = setup("# Title\n\nThe bound is tight.\nThe proof is short.\n");
    let d = dir.path();
    let tight = id(&annox(d, &["comment", "paper.md", "--quote", "tight", "--body", "Prove it.\n\nOr cite it."]));
    let reply = id(&annox(d, &["reply", &tight, "--body", "Done"]));
    annox(d, &["tags", "--declare", "typo"]);
    let short = id(&annox(d, &["suggest", "paper.md", "--quote", "short", "--replace", "long", "--tag", "typo"]));
    let mark = id(&annox(d, &["highlight", "paper.md", "--quote", "proof"]));
    assert_eq!(
        text(d, &["list", "paper.md"]),
        format!(
            "paper.md\n  3  open  “tight”  {tight}\n     Agent: Prove it.\n\n       Or cite it.\n     ↳ Agent: Done\n  \
             4  open  “short” → “long”  #typo  {short}\n     Agent suggested it\n  \
             4  open  “proof”  {mark}\n     Agent highlighted it\n"
        )
    );
    // A reply's thread, as `list` prints it.
    assert_eq!(text(d, &["show", &reply]), text(d, &["list", "paper.md", "--quote", "tight"]));
    assert_eq!(text(d, &["list", "paper.md", "--kind", "comment", "--status", "resolved"]), "no annotations\n");
}

#[test]
fn prints_what_writes_did_as_text() {
    let dir = setup("# Title\n\nThe bound is tight.\n");
    let d = dir.path();
    let out = text(d, &["comment", "paper.md", "--quote", "tight", "--body", "Why?"]);
    let tight = out.rsplit("  ").next().unwrap().trim().to_owned();
    assert_eq!(out, format!("Commented on paper.md:3  {tight}\n"));
    assert_eq!(text(d, &["status", &tight, "resolved"]), format!("Resolved  {tight}\n"));
    assert_eq!(text(d, &["react", &tight, "👍"]), format!("Reacted 👍 to {tight}\n"));
    assert_eq!(text(d, &["react", &tight, "👍"]), format!("{tight} already has your 👍\n"));
    assert_eq!(text(d, &["read", "--all"]), "Marked 1 thread read\n");
}

#[test]
fn suggestions_that_bundle_changes_get_a_hint() {
    let dir = setup("The migration is expected to take roughly about two weeks of work, most of it spent on converting the existing pages.\n");
    let focused = annox(dir.path(), &["suggest", "paper.md", "--quote", "roughly about", "--replace", "about"]);
    assert!(focused.get("hint").is_none(), "{focused}");

    let quote =
        "is expected to take roughly about two weeks of work, most of it spent on converting the existing pages";
    let replace = "should take about two weeks of work, most of it spent on converting pages";
    let bundled = annox(dir.path(), &["suggest", "paper.md", "--quote", quote, "--replace", replace]);
    assert!(bundled["hint"].as_str().unwrap().contains("2 separate changes"), "{bundled}");
    assert_eq!(bundled["changes"][0]["quote"], "is expected to take roughly");
    assert_eq!(bundled["changes"][1]["quote"], "converting the existing");
    let printed = text(dir.path(), &["suggest", "paper.md", "--quote", quote, "--replace", replace]);
    assert!(printed.contains("\n  “is expected to take roughly” → “should take”\n"), "{printed}");

    // Following the hint: retarget to the first change; no hint then.
    let first = &bundled["changes"][0];
    let moved = annox(
        dir.path(),
        &[
            "retarget",
            &id(&bundled),
            "--quote",
            first["quote"].as_str().unwrap(),
            "--replace",
            first["replacement"].as_str().unwrap(),
        ],
    );
    assert!(moved.get("hint").is_none(), "{moved}");
}

#[test]
fn concurrent_declarations_preserve_every_tag_and_other_settings() {
    let dir = setup(DOC);
    let d = dir.path();
    let marker = d.join(".annox/annox.json");
    std::fs::write(&marker, r#"{"format":1,"extra":{"keep":true}}"#).unwrap();
    let start = std::sync::Barrier::new(8);
    std::thread::scope(|scope| {
        for i in 0..8 {
            let start = &start;
            scope.spawn(move || {
                start.wait();
                annox(d, &["tags", "--declare", &format!("tag-{i}")]);
            });
        }
    });
    let config: Value = serde_json::from_str(&std::fs::read_to_string(marker).unwrap()).unwrap();
    assert_eq!(config["tags"].as_object().unwrap().len(), 8);
    assert_eq!(config["extra"]["keep"], true);
}

#[test]
fn tags_must_be_declared_and_filter_lists() {
    let dir = setup(DOC);
    let d = dir.path();
    let c = id(&annox(d, &["comment", "paper.md", "--quote", "Section 3", "--body", "Which one?"]));
    let err = error(d, &["tag", &c, "question"]);
    assert!(err.contains("isn't declared (no tags are declared yet)") && err.contains("--declare question"), "{err}");
    assert!(error(d, &["comment", "paper.md", "--quote", "tight.\nThe", "--body", "x", "--tag", "question"])
        .contains("isn't declared"));
    assert!(error(d, &["tags", "--declare", "two words"]).contains("isn't a tag"));

    let tags = annox(d, &["tags", "--declare", "question", "--description", "Needs an answer"]);
    assert_eq!(tags["declared"]["question"]["description"], "Needs an answer");
    annox(d, &["tags", "--declare", "typo"]);
    let t = annox(d, &["tag", &c, "question,typo"]);
    assert_eq!(t["changed"], serde_json::json!(["question", "typo"]));
    assert_eq!(annox(d, &["tag", &c, "typo"])["changed"], serde_json::json!([]), "already tagged");
    let s = id(&annox(d, &["suggest", "paper.md", "--quote", "teh", "--replace", "the", "--tag", "typo"]));

    let ids = |args: &[&str]| -> Vec<String> {
        annox(d, args).as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(ids(&["list", "--tag", "typo"]), [c.clone(), s.clone()]);
    assert_eq!(ids(&["list", "--tag", "typo,question"]), std::slice::from_ref(&c), "every tag must match");
    assert_eq!(annox(d, &["list", "--tag", "typo"])[0]["tags"], serde_json::json!(["question", "typo"]));
    assert_eq!(annox(d, &["tags"])["used"], serde_json::json!({ "question": 1, "typo": 2 }));

    annox(d, &["tag", &c, "typo", "--remove"]);
    assert_eq!(ids(&["list", "--tag", "typo"]), std::slice::from_ref(&s));
    // Removing a declaration keeps the tag on annotations, now undeclared.
    annox(d, &["tags", "--undeclare", "question"]);
    assert_eq!(annox(d, &["tags"])["used"]["question"], 1);
    assert!(text(d, &["tags"]).contains("question  1 thread  not declared"), "{}", text(d, &["tags"]));
    let history = annox(d, &["history", &c]);
    assert_eq!(history.as_array().unwrap().iter().filter(|e| e["type"] == "tag").count(), 3);
}

#[test]
fn people_must_be_declared_to_be_assigned_and_filter_lists() {
    let dir = setup(DOC);
    let d = dir.path();
    let c = id(&annox(d, &["comment", "paper.md", "--quote", "Section 3", "--body", "Which one?"]));
    let err = error(d, &["assign", &c, "ada"]);
    assert!(err.contains("isn't declared (no people are declared yet)") && err.contains("--declare ada --id"), "{err}");
    assert!(error(d, &["people", "--declare", "two words", "--id", "x:y"]).contains("isn't a handle"));

    let people = annox(d, &["people", "--declare", "ada", "--id", "mailto:ada@example.org", "--name", "Ada"]);
    assert_eq!(people["declared"]["ada"], serde_json::json!({ "id": "mailto:ada@example.org", "name": "Ada" }));
    annox(d, &["people", "--declare", "@agent", "--id", "urn:test:agent"]);
    let a = annox(d, &["assign", &c, "@ada,urn:test:agent"]);
    assert_eq!(a["changed"].as_array().unwrap().len(), 2);
    assert_eq!(annox(d, &["assign", &c, "ada"])["changed"], serde_json::json!([]), "already assigned");
    let s = id(&annox(d, &["suggest", "paper.md", "--quote", "teh", "--replace", "the", "--assign", "ada"]));
    let u = id(&annox(d, &["comment", "paper.md", "--quote", "tight.\nThe", "--body", "Unowned"]));

    let ids = |args: &[&str]| -> Vec<String> {
        annox(d, args).as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(ids(&["list", "--assignee", "ada"]), [c.clone(), s.clone()]);
    assert_eq!(ids(&["list", "--assignee", "mailto:ada@example.org"]), [c.clone(), s.clone()]);
    // The agent is who list runs as here, so --assigned means it.
    assert_eq!(ids(&["list", "--assigned", "--as", "urn:test:agent"]), std::slice::from_ref(&c));
    assert_eq!(ids(&["list", "--unassigned"]), std::slice::from_ref(&u));
    assert!(error(d, &["list", "--assignee", "nobody"]).contains("isn't a declared person"));
    assert_eq!(
        annox(d, &["show", &s])["assignees"],
        serde_json::json!([{ "id": "mailto:ada@example.org", "name": "Ada" }])
    );
    assert!(text(d, &["show", &c]).contains("assigned to Ada, urn:test:agent"), "{}", text(d, &["show", &c]));
    assert_eq!(annox(d, &["people"])["assigned"]["mailto:ada@example.org"], 2);

    // Resolving keeps the assignees, but people counts only open threads.
    annox(d, &["status", &s, "rejected"]);
    assert_eq!(annox(d, &["show", &s])["assignees"].as_array().unwrap().len(), 1);
    assert_eq!(annox(d, &["people"])["assigned"]["mailto:ada@example.org"], 1);

    annox(d, &["assign", &c, "ada", "--remove"]);
    assert_eq!(ids(&["list", "--assignee", "ada"]), Vec::<String>::new());
    // Removing a declaration keeps the assignment, now undeclared.
    annox(d, &["people", "--undeclare", "agent"]);
    assert_eq!(annox(d, &["people"])["undeclared"], serde_json::json!([{ "id": "urn:test:agent" }]));
    assert!(text(d, &["people"]).contains("not declared"), "{}", text(d, &["people"]));
    let history = annox(d, &["history", &c]);
    assert_eq!(history.as_array().unwrap().iter().filter(|e| e["type"] == "assign").count(), 3);
    assert!(text(d, &["history", &c]).contains("unassigned Ada"), "{}", text(d, &["history", &c]));
}

#[test]
fn watch_reports_threads_assigned_to_the_reader() {
    use std::time::Instant;
    let dir = setup(DOC);
    let d = dir.path();
    let as_user = |args: &[&str]| {
        let mut args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        args.extend(["--author".into(), "urn:test:user".into()]);
        cli::run(&args, d).unwrap()
    };
    annox(d, &["people", "--declare", "agent", "--id", "urn:test:agent"]);
    let options =
        cli::Watch { reader: Some("urn:test:agent".into()), assigned: true, settle: 0, ..cli::Watch::default() };
    let mut watcher = cli::Watcher::new(options, d).unwrap();
    let ids = |views: Vec<Value>| views.iter().map(id).collect::<Vec<_>>();
    assert_eq!(ids(watcher.poll(Instant::now()).unwrap()), Vec::<String>::new());
    let mine = id(&as_user(&["comment", "paper.md", "--quote", "teh", "--body", "Fix this"]));
    as_user(&["comment", "paper.md", "--quote", "Section 3", "--body", "Not for the agent"]);
    assert_eq!(ids(watcher.poll(Instant::now()).unwrap()), Vec::<String>::new(), "unassigned threads aren't");
    // Being assigned an old thread makes it unread for the agent alone.
    as_user(&["assign", &mine, "agent"]);
    assert_eq!(ids(watcher.poll(Instant::now()).unwrap()), vec![mine.clone()]);
}

#[test]
fn links_relate_threads_both_ways() {
    let dir = setup(DOC);
    let d = dir.path();
    let a = id(&annox(d, &["comment", "paper.md", "--quote", "Section 3", "--body", "Which one?"]));
    let r = id(&annox(d, &["reply", &a, "--body", "The third."]));
    let b = id(&annox(d, &["comment", "paper.md", "--quote", "tight.\nThe", "--body", "Same point as above."]));
    let c = id(&annox(d, &["comment", "paper.md", "--quote", "teh", "--body", "Typo", "--link", &a]));

    assert!(error(d, &["link", &a, &a]).contains("itself"));
    assert!(error(d, &["link", &a, &r]).contains("is a reply"));
    assert!(error(d, &["link", &a, "01926d3a-0000-7000-8000-000000000000"]).contains("unknown annotation"));
    assert_eq!(annox(d, &["link", &b, &a])["changed"], true);
    assert_eq!(annox(d, &["link", &a, &b])["changed"], false, "already linked from the other side");

    let show = annox(d, &["show", &a]);
    assert_eq!(show["linked"], serde_json::json!([b.clone(), c.clone()]));
    assert_eq!(annox(d, &["show", &b])["linked"], serde_json::json!([a.clone()]));
    let linked: Vec<Value> = annox(d, &["list", "--linked", &a]).as_array().unwrap().clone();
    assert_eq!(linked.iter().map(|t| t["id"].clone()).collect::<Vec<_>>(), [b.clone(), c.clone()]);
    assert!(text(d, &["show", &b]).contains(&format!("linked to {a}")));

    // Unlinking from the side that doesn't hold the link removes it.
    assert_eq!(annox(d, &["link", &a, &b, "--remove"])["changed"], true);
    assert!(annox(d, &["show", &b]).get("linked").is_none());
    // Deleted sources are hidden unless explicitly requested.
    annox(d, &["delete", &c]);
    assert!(annox(d, &["show", &a]).get("linked").is_none());
    assert_eq!(annox(d, &["list", "--linked", &a]), serde_json::json!([]));
    assert_eq!(annox(d, &["list", "--all", "--linked", &a])[0]["id"], c);
}

#[test]
fn links_to_drafts_stay_local_in_both_directions() {
    let dir = setup(DOC);
    let d = dir.path();
    let shared = id(&annox(d, &["highlight", "paper.md", "--quote", "teh"]));
    let draft = id(&annox(d, &["highlight", "paper.md", "--quote", "Section 3", "--local"]));
    assert!(error(d, &["highlight", "paper.md", "--quote", "prove", "--link", &draft]).contains("local draft"));
    for (from, to) in [(&shared, &draft), (&draft, &shared)] {
        annox(d, &["link", from, to]);
        assert_eq!(annox(d, &["show", &shared])["linked"], serde_json::json!([draft]));
        assert_eq!(annox(d, &["show", &draft])["linked"], serde_json::json!([shared]));
        annox(d, &["link", to, from, "--remove"]);
        assert!(annox(d, &["show", &shared]).get("linked").is_none());
    }
    let ws = annox_core::storage::Workspace::find(d).unwrap();
    let index = annox_core::storage::Index::read(&ws);
    let public: Vec<_> =
        index.events.values().filter(|(_, loc)| loc.area == annox_core::storage::Area::Shared).collect();
    assert_eq!(public.len(), 1);
    assert_eq!(public[0].0.id, shared);
}

#[test]
fn a_shared_link_to_a_draft_from_another_client_can_be_removed() {
    use annox_core::event::Event;
    use annox_core::storage::{Index, Workspace};
    let dir = setup(DOC);
    let d = dir.path();
    let shared = id(&annox(d, &["highlight", "paper.md", "--quote", "teh"]));
    let draft = id(&annox(d, &["highlight", "paper.md", "--quote", "Section 3", "--local"]));
    // What a client that ignores §5.11 would write: the link on the shared side.
    let ws = Workspace::find(d).unwrap();
    let folder = Index::read(&ws).events[&shared].1.folder.clone();
    let link = Event {
        id: annox_core::new_id(),
        annotation: Some(shared.clone()),
        document: None,
        after: vec![shared.clone()],
        kind: "link".into(),
        author: serde_json::json!({ "id": "urn:test:other" }),
        time: Event::now(),
        fields: serde_json::Map::from_iter([("target".into(), serde_json::json!(draft))]),
    };
    ws.write_event(&folder, &link).unwrap();
    assert_eq!(annox(d, &["show", &shared])["linked"], serde_json::json!([draft]));

    assert_eq!(annox(d, &["link", &draft, &shared, "--remove"])["changed"], true);
    assert!(annox(d, &["show", &shared]).get("linked").is_none());
    // Adding one back still goes on the draft.
    annox(d, &["link", &shared, &draft]);
    let index = Index::read(&ws);
    let on_draft = index.events.values().filter(|(e, _)| e.annotation.as_deref() == Some(draft.as_str()));
    assert_eq!(on_draft.filter(|(e, _)| e.kind == "link").count(), 1);
}
