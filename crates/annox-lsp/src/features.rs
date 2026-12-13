//! Standard LSP features for plain clients (§6.5).

use std::collections::BTreeMap;

use annox_core::anchor;
use annox_core::replay::APPROVAL;
use annox_core::suggestion;
use lsp_server::{Notification, RequestId};
use lsp_types::notification::{Notification as _, PublishDiagnostics};
use lsp_types::{
    CodeAction, CodeActionOrCommand, CodeActionParams, Command, Diagnostic, DiagnosticSeverity, ExecuteCommandParams,
    Hover, HoverContents, HoverParams, MarkupContent, MarkupKind, NumberOrString, PublishDiagnosticsParams, Url,
};
use serde_json::{json, Map, Value};

use crate::markdown::thread_markdown;
use crate::position::LineIndex;
use crate::{
    fail, Analysis, Item, Server, Work, INVALID_OPERATION, INVALID_PARAMS, STALE_SUGGESTION, UNKNOWN_ANNOTATION,
};

const ACCEPT: &str = "annox.lsp.accept";
const REJECT: &str = "annox.lsp.reject";
const RESOLVE: &str = "annox.lsp.resolve";
const REOPEN: &str = "annox.lsp.reopen";
const REATTACH_SUGGESTED: &str = "annox.lsp.reattachSuggested";
const APPROVE: &str = "annox.lsp.approve";
const REMOVE_APPROVAL: &str = "annox.lsp.removeApproval";
const HIGHLIGHT: &str = "annox.lsp.highlight";

pub(crate) const COMMANDS: &[&str] =
    &[ACCEPT, REJECT, RESOLVE, REOPEN, REATTACH_SUGGESTED, APPROVE, REMOVE_APPROVAL, HIGHLIGHT];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DiagnosticMode {
    Full,
    Compact,
    Off,
}

impl DiagnosticMode {
    pub(crate) fn from_option(value: &Value) -> Self {
        match value {
            Value::Bool(false) => Self::Off,
            Value::String(mode) if mode == "off" => Self::Off,
            Value::String(mode) if mode == "compact" => Self::Compact,
            _ => Self::Full,
        }
    }

    fn summary(self, item: &Item) -> String {
        if self == Self::Compact {
            compact_summary(item)
        } else {
            summary(item)
        }
    }
}

impl Server<'_> {
    pub(crate) fn send_diagnostics(&self, uri: Url, diagnostics: Vec<Diagnostic>) {
        let params = PublishDiagnosticsParams { uri, diagnostics, version: None };
        self.send(Notification::new(PublishDiagnostics::METHOD.into(), params));
    }

    pub(crate) fn diagnostics_for(&self, a: &Analysis) -> Vec<Diagnostic> {
        let lines = LineIndex::new(&a.text, self.encoding);
        let mut out = Vec::new();
        let mut orphaned = 0;
        for item in a.items.iter().filter(|i| i.is_open()) {
            let Some((start, end)) = item.resolution.range else {
                orphaned += 1;
                if let Some(s) = item.suggested {
                    out.push(Diagnostic {
                        range: lines.range(s.range.0, s.range.1),
                        severity: Some(DiagnosticSeverity::HINT),
                        code: Some(NumberOrString::String(item.kind().to_owned())),
                        source: Some("annox".into()),
                        message: format!(
                            "Orphaned {} may belong here: {}",
                            item.kind(),
                            self.diagnostics.summary(item)
                        ),
                        data: Some(json!({ "annotation": item.id, "suggested": true })),
                        ..Default::default()
                    });
                }
                continue;
            };
            let (mut severity, mut message) = if item.kind() == "suggestion" {
                let text = match self.diagnostics {
                    DiagnosticMode::Compact => compact_summary(item),
                    _ => format!("Suggestion: {}", summary(item)),
                };
                let text = if item.applicable() { text } else { format!("Stale {text}") };
                (DiagnosticSeverity::INFORMATION, text)
            } else {
                (DiagnosticSeverity::HINT, self.diagnostics.summary(item))
            };
            if item.conflicted() {
                severity = DiagnosticSeverity::WARNING;
                message = format!("Conflict: {message}");
            }
            out.push(Diagnostic {
                range: lines.range(start, end),
                severity: Some(severity),
                code: Some(NumberOrString::String(item.kind().to_owned())),
                source: Some("annox".into()),
                message,
                data: Some(json!({ "annotation": item.id })),
                ..Default::default()
            });
        }
        if orphaned > 0 {
            out.push(Diagnostic {
                range: lines.range(0, 0),
                severity: Some(DiagnosticSeverity::WARNING),
                source: Some("annox".into()),
                message: format!("{orphaned} annotation{} could not be located", if orphaned == 1 { "" } else { "s" }),
                ..Default::default()
            });
        }
        out
    }

    // Hover (§6.5.2).

    pub(crate) fn hover(&self, p: HoverParams) -> Option<Hover> {
        let doc = &p.text_document_position_params;
        let a = self.analyze(&doc.text_document.uri)?;
        let lines = LineIndex::new(&a.text, self.encoding);
        let offset = lines.offset(doc.position);
        // Orphans are shown at their suggested location (§3.7.4).
        let at = |i: &Item| i.resolution.range.or(i.suggested.map(|s| s.range));
        let hits: Vec<&Item> = a
            .items
            .iter()
            .filter(|i| i.is_open())
            .filter(|i| at(i).is_some_and(|(s, e)| s <= offset && offset <= e))
            .collect();
        let first = at(hits.first()?)?;
        let sections: Vec<String> = hits.iter().map(|i| thread_markdown(i, &a)).collect();
        Some(Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value: sections.join("\n\n---\n\n"),
            }),
            range: Some(lines.range(first.0, first.1)),
        })
    }

    // Code actions and commands (§6.5.3).

    pub(crate) fn code_actions(&self, p: CodeActionParams) -> Vec<CodeActionOrCommand> {
        let Some(a) = self.analyze(&p.text_document.uri) else { return vec![] };
        let lines = LineIndex::new(&a.text, self.encoding);
        let (from, to) = (lines.offset(p.range.start), lines.offset(p.range.end));
        let mut actions = Vec::new();
        if from < to && self.open.contains_key(&p.text_document.uri) {
            actions.push(action(
                HIGHLIGHT,
                "Highlight selection",
                json!({
                    "textDocument": p.text_document, "range": p.range, "version": a.text.version
                }),
            ));
        }
        for item in &a.items {
            let Some((s, e)) = item.resolution.range.or(item.suggested.map(|s| s.range)) else { continue };
            if s > to || e < from || item.deleted() {
                continue;
            }
            for (command, title) in offered_commands(item, &a.reader) {
                actions.push(action(command, title, json!({ "annotation": item.id })));
            }
        }
        actions
    }

    pub(crate) fn execute(&mut self, id: RequestId, p: ExecuteCommandParams) {
        if p.command == HIGHLIGHT {
            let result = self.highlight(p.arguments.first().unwrap_or(&Value::Null));
            self.reply(id, result);
            return self.refresh_all();
        }
        let annotation = p.arguments.first().and_then(|a| a.get("annotation")).and_then(Value::as_str);
        let Some(annotation) = annotation.map(str::to_owned) else {
            return self.reply(id, fail(INVALID_PARAMS, "missing annotation argument"));
        };
        let Some((uri, a)) = self.find(&annotation) else {
            return self.reply(id, fail(UNKNOWN_ANNOTATION, format!("unknown annotation {annotation}")));
        };
        let Some(item) = a.item(&annotation) else {
            return self.reply(id, fail(INVALID_OPERATION, "commands apply to comments and suggestions"));
        };
        if item.deleted() || !offered_commands(item, &a.reader).iter().any(|(c, _)| *c == p.command) {
            return self.reply(id, fail(INVALID_OPERATION, format!("{} does not apply to this annotation", p.command)));
        }
        let status = match p.command.as_str() {
            ACCEPT => return self.accept(id, uri, &a, &annotation, false),
            APPROVE | REMOVE_APPROVAL => {
                let result = self.m_react(&json!({
                    "annotation": annotation, "reaction": APPROVAL, "removed": p.command == REMOVE_APPROVAL
                }));
                self.reply(id, result.map(|_| Value::Null));
                return self.refresh_all();
            }
            REATTACH_SUGGESTED => {
                let (start, end) = item.suggested.map(|s| s.range).unwrap_or_default();
                let target = anchor::create(&a.text, start, end, &a.rel);
                let fields = Map::from_iter([("target".into(), json!(target))]);
                let result = self.write_event(&a, &annotation, "reanchor", fields);
                self.reply(id, result.map(|_| Value::Null));
                return self.refresh_all();
            }
            REJECT => "rejected",
            RESOLVE => "resolved",
            REOPEN => "open",
            _ => return self.reply(id, fail(INVALID_OPERATION, "unknown command")),
        };
        let result = self.write_event(&a, &annotation, "status", Map::from_iter([("status".into(), json!(status))]));
        self.reply(id, result.map(|_| Value::Null));
        self.refresh_all();
    }

    fn highlight(&self, params: &Value) -> Result<Value, crate::Failure> {
        let doc = crate::parse::<lsp_types::TextDocumentIdentifier>(params["textDocument"].clone())?;
        let range = crate::parse::<lsp_types::Range>(params["range"].clone())?;
        let Some(open) = self.open.get(&doc.uri) else {
            return fail(INVALID_OPERATION, "highlight requires an open document");
        };
        if params["version"] != open.text.version {
            return fail(INVALID_OPERATION, "the selection has changed");
        }
        let lines = LineIndex::new(&open.text, self.encoding);
        let (start, end) = (lines.offset(range.start), lines.offset(range.end));
        if start >= end || lines.range(start, end) != range {
            return fail(INVALID_PARAMS, "invalid highlight range");
        }
        self.m_create(&json!({"textDocument": doc, "range": range, "kind": "comment"})).map(|_| Value::Null)
    }

    /// Applies a suggestion through `workspace/applyEdit`; the status event
    /// is written when the client confirms (§6.6.2).
    pub(crate) fn accept(&mut self, command: RequestId, uri: Url, a: &Analysis, annotation: &str, respond_view: bool) {
        let Some(item) = a.item(annotation).filter(|i| i.kind() == "suggestion" && i.is_open()) else {
            return self.reply(command, fail(INVALID_OPERATION, "only open suggestions can be accepted"));
        };
        let Some(replacement) = item.state["edit"]["replacement"].as_str().map(str::to_owned) else {
            return self.reply(command, fail(INVALID_OPERATION, "the suggestion has no replacement"));
        };
        match suggestion::apply(&a.text, &item.target, &replacement) {
            Ok(applied) => {
                let work = Work::Accept { annotation: annotation.to_owned() };
                self.apply_edit(command, uri, vec![(applied.start, applied.end, replacement)], work, respond_view);
            }
            Err(_) => self.reply(command, fail(STALE_SUGGESTION, "the suggestion is stale")),
        }
    }
}

fn action(command: &str, title: &str, argument: Value) -> CodeActionOrCommand {
    CodeActionOrCommand::CodeAction(CodeAction {
        title: title.into(),
        command: Some(Command { title: title.into(), command: command.into(), arguments: Some(vec![argument]) }),
        ..Default::default()
    })
}

/// The commands offered for an annotation (§6.5.3).
fn offered_commands(item: &Item, reader: &str) -> Vec<(&'static str, &'static str)> {
    let mut commands = match (item.kind(), item.status()) {
        ("suggestion", "open") if item.applicable() => {
            vec![(ACCEPT, "Accept suggestion"), (REJECT, "Reject suggestion")]
        }
        ("suggestion", "open") => vec![(REJECT, "Reject suggestion")],
        ("suggestion", "rejected" | "withdrawn") => vec![(REOPEN, "Reopen suggestion")],
        ("comment", "open") if item.suggested.is_some() => {
            vec![(REATTACH_SUGGESTED, "Re-attach orphaned comment here"), (RESOLVE, "Resolve thread")]
        }
        ("comment", "open") => vec![(RESOLVE, "Resolve thread")],
        ("comment", "resolved") => vec![(REOPEN, "Reopen thread")],
        _ => vec![],
    };
    if item.kind() == "suggestion" && item.is_open() {
        let approved = item.state["reactions"][APPROVAL]
            .as_array()
            .is_some_and(|by| by.iter().any(|entry| entry["author"]["id"] == reader));
        if approved {
            commands.push((REMOVE_APPROVAL, "Remove my approval"));
        } else if item.applicable() {
            commands.push((APPROVE, "Approve suggestion"));
        }
    }
    commands
}

/// Keep the diagnostics list recognizable without repeating the hover diff.
fn compact_summary(item: &Item) -> String {
    let author = &item.state["author"];
    let name = author["name"].as_str().filter(|s| !s.trim().is_empty()).or(author["id"].as_str()).unwrap_or("Unknown");
    let body = item.state["body"].as_str().and_then(|b| b.lines().map(str::trim).find(|line| !line.is_empty()));
    let detail = if item.kind() == "suggestion" {
        match body {
            Some(line) => format!("Suggestion · {line}"),
            None => match item.state["edit"]["replacement"].as_str().unwrap_or_default() {
                "" => "Suggestion · Delete selection".into(),
                replacement => format!("Suggestion · → {replacement}"),
            },
        }
    } else {
        body.map(str::to_owned).or_else(|| tag_line(item)).unwrap_or_else(|| "Highlight".into())
    };
    let message = format!("{name}: {detail}").split_whitespace().collect::<Vec<_>>().join(" ");
    if message.chars().nth(80).is_none() {
        return message;
    }
    let prefix = message.chars().take(79).collect::<String>();
    let short = prefix.rsplit_once(' ').map(|(words, _)| words).filter(|words| words.chars().count() >= 60);
    format!("{}…", short.unwrap_or(&prefix).trim_end())
}

/// A comment's tags as `#a #b`, if it has any.
pub(crate) fn tag_line(item: &Item) -> Option<String> {
    let tags: Vec<String> =
        item.state["tags"].as_array()?.iter().filter_map(Value::as_str).map(|t| format!("#{t}")).collect();
    (!tags.is_empty()).then(|| tags.join(" "))
}

/// A comment's first line of body, or its tags, for diagnostics.
fn summary(item: &Item) -> String {
    if item.kind() == "suggestion" {
        let q = &item.target.selectors.quote.exact;
        let r = item.state["edit"]["replacement"].as_str().unwrap_or_default();
        return format!("\"{q}\" → \"{r}\"");
    }
    let body = item.state["body"].as_str().and_then(|b| b.lines().next()).filter(|l| !l.is_empty());
    body.map(str::to_owned).or_else(|| tag_line(item)).unwrap_or_else(|| "Highlight".into())
}

impl Server<'_> {
    /// One hint per end position, even when several threads cover the same passage.
    pub(crate) fn inlay_hints(&self, p: lsp_types::InlayHintParams) -> Vec<Value> {
        let Some(a) = self.analyze(&p.text_document.uri) else { return vec![] };
        let lines = LineIndex::new(&a.text, self.encoding);
        let mut groups = BTreeMap::new();
        for item in a.items.iter().filter(|i| i.is_open()) {
            let Some((_, end)) = item.resolution.range else { continue };
            let pos = lines.position(end);
            // Include the final boundary when a file has no trailing newline.
            if p.range.start <= pos && (pos < p.range.end || (pos == p.range.end && end == a.text.chars.len())) {
                groups.entry(pos).or_insert_with(Vec::new).push(item);
            }
        }
        groups
            .into_iter()
            .map(|(position, items)| {
                let mut counts = BTreeMap::new();
                for item in &items {
                    let kind = match item.kind() {
                        "suggestion" => "suggestion",
                        _ if !item.state["body"].is_string() => "highlight",
                        _ => "comment",
                    };
                    *counts.entry(kind).or_insert(0) += 1;
                    *counts.entry("comment").or_insert(0) += a.visible_replies(&item.id).count();
                }
                let label = counts
                    .into_iter()
                    .filter(|(_, n)| *n > 0)
                    .map(|(kind, n)| format!("{n} {kind}{}", if n == 1 { "" } else { "s" }))
                    .collect::<Vec<_>>()
                    .join(" · ");
                let tooltip = items.iter().map(|i| thread_markdown(i, &a)).collect::<Vec<_>>().join("\n\n---\n\n");
                json!({
                    "position": position, "label": label, "paddingLeft": true,
                    "tooltip": {"kind": "markdown", "value": tooltip}
                })
            })
            .collect()
    }
}
