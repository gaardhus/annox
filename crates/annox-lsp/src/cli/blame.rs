//! `annox blame`: who wrote each line of a document, as git says, and which
//! accepted suggestions put in its text.
//!
//! `git blame` credits whoever committed a line, which after an accept is
//! usually the person who accepted, not the one who suggested. annox has both,
//! so this lays its accepted suggestions over git's answer. It only reads git:
//! it never commits or rewrites anything.

use std::path::Path;

use annox_core::anchor::Anchor;
use annox_core::suggestion;
use annox_core::text::Text;
use anyhow::Context;
use serde_json::{json, Value};

use super::{accepted_by, line_of, line_span, line_starts, open_file, read_index, Lines};

/// Each line of `file` in `lines`, with its git commit and the accepted
/// suggestions whose text is on it, ordered by when they were accepted.
pub(super) fn blame(file: &str, lines: Option<Lines>, cwd: &Path) -> anyhow::Result<Value> {
    let (ws, rel, abs) = open_file(cwd, file)?;
    let raw = std::fs::read_to_string(&abs).with_context(|| format!("can't read {file}"))?;
    let text = Text::from_raw(&raw);
    let (first, last) = line_span(&text, lines)?;

    let index = read_index(&ws);
    let loaded = index.load(&rel);
    let mut accepted = Vec::new();
    for (id, state) in loaded.derive() {
        if state["kind"] != "suggestion" || state["status"] != "accepted" || state["deleted"] != json!(false) {
            continue;
        }
        // Its text was taken out again; the revert is credited instead.
        if annox_core::replay::reverts_of(&loaded.events, &id).iter().any(|r| r["status"] == "accepted") {
            continue;
        }
        let (Ok(target), Some(replacement)) =
            (serde_json::from_value::<Anchor>(state["target"].clone()), state["edit"]["replacement"].as_str())
        else {
            continue;
        };
        let Some((start, end)) = suggestion::applied_range(&text, &target, replacement) else { continue };
        let lines = (line_of(&text, start), line_of(&text, end.saturating_sub(1).max(start)));
        let mut view = json!({
            "id": id,
            "author": state["author"],
            "created": state["created"],
            "acceptedBy": accepted_by(&loaded.events, &id),
            "quote": target.selectors.quote.exact,
            "replacement": replacement,
            "lines": [lines.0, lines.1],
        });
        if let Some(reverts) = state.get("reverts") {
            view["reverts"] = reverts.clone();
        }
        accepted.push(view);
    }
    accepted.sort_by(|a, b| a["acceptedBy"]["time"].as_str().cmp(&b["acceptedBy"]["time"].as_str()));

    let commits = if first <= last { git_blame(&abs, first, last) } else { None };
    let starts = line_starts(&text);
    let mut out = Vec::new();
    for line in first..=last {
        let start = starts[line - 1];
        let end = starts.get(line).map_or(text.len(), |next| next - 1);
        let on_line: Vec<&Value> = accepted
            .iter()
            .filter(|s| s["lines"][0].as_u64() <= Some(line as u64) && Some(line as u64) <= s["lines"][1].as_u64())
            .map(|s| &s["id"])
            .collect();
        let commit = commits.as_ref().and_then(|c| c.get(line - first)).cloned().unwrap_or(Value::Null);
        out.push(json!({
            "line": line,
            "text": text.slice(start, end).trim_end_matches('\n'),
            "commit": commit,
            "suggestions": on_line,
        }));
    }
    Ok(json!({ "path": rel, "git": commits.is_some(), "lines": out, "suggestions": accepted }))
}

/// What `git blame` says of lines `first..=last` of `abs`, one entry each:
/// the commit `{ id, author: { name, email }, time, summary }`, or null for a
/// line that isn't committed yet. None outside git, or when git can't blame
/// the file, such as one it doesn't track.
fn git_blame(abs: &Path, first: usize, last: usize) -> Option<Vec<Value>> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(abs.parent()?)
        .args(["blame", "--line-porcelain", "-L", &format!("{first},{last}"), "--"])
        .arg(abs.file_name()?)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let mut commits = vec![Value::Null; last + 1 - first];
    let mut entry: Option<(usize, Value)> = None;
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        // Each line's entry ends with the line itself, after a tab.
        if line.starts_with('\t') {
            if let Some((at, commit)) = entry.take() {
                if let Some(slot) = at.checked_sub(first).and_then(|i| commits.get_mut(i)) {
                    *slot = commit;
                }
            }
            continue;
        }
        let Some((key, value)) = line.split_once(' ') else { continue };
        match &mut entry {
            None => {
                // The header: the commit, its line number there, and here.
                let at = value.split(' ').nth(1).and_then(|n| n.parse().ok())?;
                let commit = if key.bytes().all(|b| b == b'0') { Value::Null } else { json!({ "id": key }) };
                entry = Some((at, commit));
            }
            Some((_, Value::Null)) => {}
            Some((_, commit)) => match key {
                "author" => commit["author"]["name"] = json!(value),
                "author-mail" => commit["author"]["email"] = json!(value.trim_start_matches('<').trim_end_matches('>')),
                "author-time" => {
                    commit["time"] = json!(value.parse().ok().map(annox_core::event::rfc3339));
                }
                "summary" => commit["summary"] = json!(value),
                _ => {}
            },
        }
    }
    Some(commits)
}
