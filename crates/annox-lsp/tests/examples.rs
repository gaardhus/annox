//! Checks that this build still reads the committed example in `examples/`.
//!
//! The example was written by an older annox. If this fails after a format
//! change, regenerate the example rather than loosening the test.

use std::path::Path;

use annox_lsp::cli;
use serde_json::{json, Value};

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

fn annox(cwd: &Path, args: &[&str]) -> Value {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    cli::run(&args, cwd).unwrap()
}

#[test]
fn the_example_still_reads_the_same() {
    // A copy, so that reading it never writes caches into the repository.
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples"), dir.path());

    let report = annox(dir.path(), &["report"]);
    let docs = report["documents"].as_array().unwrap();
    let paths: Vec<_> = docs.iter().map(|d| d["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["postmortem.md", "proposal.md"], "{report:#}");
    let doc = &docs[1];
    assert_eq!(doc["comments"], json!({ "open": 5, "resolved": 1 }), "{doc:#}");
    assert_eq!(doc["suggestions"], json!({ "accepted": 1, "open": 2, "rejected": 1, "withdrawn": 0 }), "{doc:#}");
    assert_eq!(doc["orphaned"], 2, "{doc:#}");
    for broken in ["stale", "conflicted"] {
        assert_eq!(doc[broken], 0, "{broken}: {doc:#}");
    }
    assert_eq!(doc["missing"], false);

    let all = annox(dir.path(), &["list", "--all", "proposal.md"]);
    let all = all.as_array().unwrap();
    for a in all.iter().filter(|a| a["status"] == "open") {
        if a["kind"] == "suggestion" {
            assert_ne!(a["resolution"], "orphaned", "{a:#}");
            assert_eq!(a["applicable"], true, "{a:#}");
        }
    }
    // Two comments on an older draft: one passage was reworded, so it has a
    // suggested location, and one was removed, so it has none.
    let orphans: Vec<_> = all.iter().filter(|a| a["resolution"] == "orphaned").collect();
    assert_eq!(orphans.len(), 2, "{orphans:#?}");
    assert_eq!(orphans.iter().filter(|a| a["suggested"].is_object()).count(), 1, "{orphans:#?}");
    assert!(all.iter().any(|a| a["body"].is_null()), "a highlight");
    assert_eq!(all.iter().map(|a| a["replies"].as_array().unwrap().len()).sum::<usize>(), 3, "replies");
    let authors: std::collections::BTreeSet<_> = all.iter().map(|a| a["author"]["id"].as_str().unwrap()).collect();
    assert_eq!(authors.len(), 2, "{authors:?}");

    // The advanced example: overlapping suggestions, a revert, a stale one,
    // and an orphaned one, whose text the author removed.
    let doc = &docs[0];
    assert_eq!(doc["comments"], json!({ "open": 3, "resolved": 1 }), "{doc:#}");
    assert_eq!(doc["suggestions"], json!({ "accepted": 2, "open": 7, "rejected": 1, "withdrawn": 1 }), "{doc:#}");
    assert_eq!((doc["approved"].clone(), doc["stale"].clone()), (json!(2), json!(1)), "{doc:#}");
    assert_eq!((doc["orphaned"].clone(), doc["conflicted"].clone()), (json!(1), json!(0)), "{doc:#}");
    let all = annox(dir.path(), &["list", "--all", "postmortem.md"]);
    let all = all.as_array().unwrap();
    let open = |quote: &str| all.iter().filter(|a| a["status"] == "open" && a["quote"] == quote).count();
    assert_eq!(open("Bob should have caught\nthis in review."), 3, "overlapping: {all:#?}");
    let reverted = all
        .iter()
        .find(|a| a["status"] == "accepted" && a["tags"].is_null() && a["author"]["id"] == "urn:agent:claude");
    let reverted = reverted.expect("the accepted suggestion that's reverted")["id"].clone();
    assert!(all.iter().any(|a| a["status"] == "open" && a["reverts"] == reverted), "an open revert: {all:#?}");
    let stale: Vec<_> = all.iter().filter(|a| a["status"] == "open" && a["applicable"] == false).collect();
    assert_eq!(stale.len(), 2, "stale and orphaned: {stale:#?}");
    let orphan = all.iter().find(|a| a["resolution"] == "orphaned").expect("an orphaned suggestion");
    assert_eq!((orphan["kind"].as_str(), orphan["suggested"].is_object()), (Some("suggestion"), false), "{orphan:#}");
    // Sam has to decide the blocking thread, and Claude has to fix its stale suggestion.
    let people = annox(dir.path(), &["people"]);
    assert_eq!(people["assigned"], json!({ "mailto:sam@example.com": 1, "urn:agent:claude": 1 }), "{people:#}");
}
