//! The `annox/*` extension methods (§6.6.2).

use annox_core::anchor::{self, Anchor};
use annox_core::event::Event;
use annox_core::ops::{self, NewAnnotation};
use annox_core::read;
use annox_core::replay;
use annox_core::storage::{Area, Index, Workspace};
use annox_core::suggestion;
use lsp_server::RequestId;
use lsp_types::{Range, Url};
use serde_json::{json, Map, Value};

use crate::position::LineIndex;
use crate::{
    fail, io_failure, views, Analysis, Failure, PendingInit, Server, Work, CREATE_WORKSPACE, INVALID_OPERATION,
    INVALID_PARAMS, NEEDS_REVIEW, NOT_CONFLICTED, NO_WORKSPACE, OVERLAP, STALE_SUGGESTION, UNDECLARED_PERSON,
    UNDECLARED_TAG, UNKNOWN_ANNOTATION,
};

fn str_param<'p>(params: &'p Value, name: &str) -> Result<&'p str, Failure> {
    params[name].as_str().ok_or((INVALID_PARAMS, format!("missing {name}")))
}

fn uri_param(params: &Value, name: &str) -> Result<Url, Failure> {
    Url::parse(str_param(params, name)?).map_err(|e| (INVALID_PARAMS, e.to_string()))
}

/// An optional list of strings, such as `tags` or `links`.
fn list_param(params: &Value, name: &str) -> Result<Vec<String>, Failure> {
    match params.get(name) {
        None | Some(Value::Null) => Ok(vec![]),
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| (INVALID_PARAMS, format!("{name}: {e}"))),
    }
}

/// Fails with `UndeclaredTag` unless every one of `tags` is declared in
/// `ws` (§5.3.1).
fn check_declared(ws: &Workspace, tags: &[String]) -> Result<(), Failure> {
    let declared = ws.tags();
    match tags.iter().find(|t| !declared.contains_key(*t)) {
        Some(tag) if replay::is_tag(tag) => fail(UNDECLARED_TAG, format!("the tag {tag} isn't declared")),
        Some(tag) => fail(INVALID_PARAMS, format!("{tag:?} isn't a tag: use no spaces or commas")),
        None => Ok(()),
    }
}

/// The declared people (§5.3.2) with the author ids `ids`, as the Authors to
/// assign. Fails with `UndeclaredPerson` on the first one that isn't.
fn declared_people(ws: &Workspace, ids: &[String]) -> Result<Vec<Value>, Failure> {
    let people = ws.people();
    ids.iter()
        .map(|id| match people.values().find(|p| p["id"] == id.as_str()) {
            Some(person) => Ok(person.clone()),
            None => fail(UNDECLARED_PERSON, format!("no person with the id {id} is declared")),
        })
        .collect()
}

/// What `annox/people` returns for `ws` (§6.6.2): the declared people, how
/// many open comments and suggestions that aren't deleted are assigned to
/// each author id, and the session's `author`, so that a client can offer
/// to assign "me".
fn people_of(ws: &Workspace, index: &Index, author: Value) -> Value {
    let mut assigned: std::collections::BTreeMap<String, u64> = Default::default();
    let events: Vec<Event> = index.events.values().map(|(e, _)| e.clone()).collect();
    for state in replay::derive_all(&events).values() {
        if state["deleted"] == json!(false) && state["status"] == "open" {
            for id in state["assignees"].as_array().into_iter().flatten().filter_map(|a| a["id"].as_str()) {
                *assigned.entry(id.to_owned()).or_default() += 1;
            }
        }
    }
    json!({ "declared": ws.people(), "assigned": assigned, "author": author })
}

/// The failure for an error of a tag or link operation.
fn op_failure(e: std::io::Error) -> Failure {
    match e.kind() {
        std::io::ErrorKind::NotFound => (UNKNOWN_ANNOTATION, e.to_string()),
        std::io::ErrorKind::InvalidInput => (INVALID_OPERATION, e.to_string()),
        _ => io_failure(e),
    }
}

/// What `annox/tags` returns for `ws` (§6.6.2): the declared tags, and how
/// many comments and suggestions that aren't deleted have each tag.
fn tags_of(ws: &Workspace, index: &Index) -> Value {
    let mut used: std::collections::BTreeMap<String, u64> = Default::default();
    let events: Vec<Event> = index.events.values().map(|(e, _)| e.clone()).collect();
    for state in replay::derive_all(&events).values() {
        if state["deleted"] == json!(false) {
            for tag in state["tags"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                *used.entry(tag.to_owned()).or_default() += 1;
            }
        }
    }
    json!({ "declared": ws.tags(), "used": used })
}

fn range_param(params: &Value) -> Result<Range, Failure> {
    serde_json::from_value(params["range"].clone()).map_err(|e| (INVALID_PARAMS, format!("range: {e}")))
}

impl Server<'_> {
    /// Dispatches an extension request. Requests that apply edits reply later
    /// (§6.6.2 "Applying edits"); all others reply here.
    pub(crate) fn extension(&mut self, id: RequestId, method: String, params: Value) {
        let result = match method.as_str() {
            "annox/accept" => return self.m_accept(id, &params),
            "annox/acceptAll" => return self.m_accept_all(id, &params),
            "annox/revert" => return self.m_revert(id, &params),
            "annox/resolveConflict" => return self.m_resolve_conflict(id, &params),
            "annox/create" => return self.m_create_or_init(id, params),
            "annox/annotations" => self.m_annotations(&params),
            "annox/annotationsAt" => self.m_annotations_at(&params),
            "annox/reply" => self.m_reply(&params),
            "annox/publish" => self.m_publish(&params),
            "annox/edit" => self.m_edit(&params),
            "annox/setStatus" => self.m_set_status(&params),
            "annox/retarget" => self.m_retarget(&params),
            "annox/reattach" => self.m_reattach(&params),
            "annox/delete" => self.m_simple(&params, "delete"),
            "annox/restore" => self.m_simple(&params, "restore"),
            "annox/react" => self.m_react(&params),
            "annox/tag" => self.m_tag(&params),
            "annox/link" => self.m_link(&params),
            "annox/assign" => self.m_assign(&params),
            "annox/people" => self.m_people(&params),
            "annox/declarePerson" => self.m_declare_person(&params),
            "annox/related" => self.m_related(&params),
            "annox/tags" => self.m_tags(&params),
            "annox/declareTag" => self.m_declare_tag(&params),
            "annox/moveDocument" => self.m_move_document(&params),
            "annox/history" => self.m_history(&params),
            "annox/commit" => self.m_commit(&params),
            "annox/markRead" => self.m_mark_read(&params),
            "annox/unread" => self.m_unread(),
            _ => fail(-32601, format!("unknown method {method}")),
        };
        let changed = !matches!(
            method.as_str(),
            "annox/annotations"
                | "annox/annotationsAt"
                | "annox/history"
                | "annox/commit"
                | "annox/unread"
                | "annox/related"
                | "annox/tags"
                | "annox/people"
                // Declarations change no annotation or view (§5.3.1, §5.3.2).
                | "annox/declareTag"
                | "annox/declarePerson"
        );
        self.reply(id, result);
        if changed {
            self.refresh_all();
        }
    }

    /// The open document holding `id`, analyzed.
    fn locate(&self, id: &str) -> Result<(Url, std::rc::Rc<Analysis>), Failure> {
        self.find(id).ok_or((UNKNOWN_ANNOTATION, format!("unknown annotation {id}")))
    }

    fn analyze_uri(&self, uri: &Url) -> Result<std::rc::Rc<Analysis>, Failure> {
        self.analyze(uri).ok_or((NO_WORKSPACE, "the document is not in an annox workspace".to_owned()))
    }

    fn offsets(&self, a: &Analysis, range: Range) -> (usize, usize) {
        let lines = LineIndex::new(&a.text, self.encoding);
        (lines.offset(range.start), lines.offset(range.end))
    }

    fn write_and_view(
        &self,
        uri: &Url,
        a: &Analysis,
        id: &str,
        kind: &str,
        fields: Map<String, Value>,
    ) -> Result<Value, Failure> {
        self.write_event(a, id, kind, fields)?;
        self.view_of(uri, id)
    }

    fn m_annotations(&mut self, params: &Value) -> Result<Value, Failure> {
        let uri = uri_param(&params["textDocument"], "uri")?;
        let include_closed = params["includeClosed"].as_bool().unwrap_or(false);
        let include_deleted = params["includeDeleted"].as_bool().unwrap_or(false);
        if let Some(doc) = self.open.get_mut(&uri) {
            doc.include_closed = include_closed;
            doc.include_deleted = include_deleted;
        }
        // An explicit request always reflects storage as it is now.
        self.invalidate();
        let a = self.analyze_uri(&uri)?;
        Ok(json!({
            "annotations": views::views(&a, self.encoding, include_closed, include_deleted),
            "document": views::document_info(&a),
        }))
    }

    /// Everything on a range, closed annotations included, without changing
    /// what `annox/annotations` pushes.
    fn m_annotations_at(&mut self, params: &Value) -> Result<Value, Failure> {
        let uri = uri_param(&params["textDocument"], "uri")?;
        let range = range_param(params)?;
        let include_deleted = params["includeDeleted"].as_bool().unwrap_or(false);
        self.invalidate();
        let a = self.analyze_uri(&uri)?;
        let around = self.offsets(&a, range);
        Ok(json!({ "annotations": views::views_at(&a, self.encoding, around, include_deleted) }))
    }

    /// Creates an annotation, first offering to create a workspace if the
    /// document isn't in one (§6.2).
    fn m_create_or_init(&mut self, command: RequestId, params: Value) {
        let uri = match uri_param(&params["textDocument"], "uri") {
            Ok(uri) => uri,
            Err(e) => return self.reply(command, Err(e)),
        };
        let path = uri.to_file_path().ok();
        if self.analyze(&uri).is_some() || path.as_ref().is_none_or(|p| Workspace::find(p).is_some()) {
            let result = self.m_create(&params);
            self.reply(command, result);
            return self.refresh_all();
        }
        let path = path.expect("checked above");
        let root = self
            .roots
            .iter()
            .filter(|r| path.starts_with(r))
            .max_by_key(|r| r.components().count())
            .cloned()
            .or_else(|| path.parent().map(|p| p.to_path_buf()))
            .unwrap_or_default();
        let message = format!("{} is not in an annox workspace. Create one in {}?", path.display(), root.display());
        let request = json!({
            "type": 3,
            "message": message,
            "actions": [{ "title": CREATE_WORKSPACE }, { "title": "Cancel" }],
        });
        self.next_id += 1;
        let id = RequestId::from(format!("annox-init-{}", self.next_id));
        self.pending_init.insert(id.clone(), PendingInit { command, params, root });
        self.send(lsp_server::Request::new(id, "window/showMessageRequest".into(), request));
    }

    /// Continues a create after the user answered the workspace prompt.
    pub(crate) fn finish_init(&mut self, init: PendingInit, resp: lsp_server::Response) {
        let chosen = resp.response_result.ok().and_then(|v| v["title"].as_str().map(str::to_owned));
        if chosen.as_deref() != Some(CREATE_WORKSPACE) {
            return self.reply(init.command, fail(NO_WORKSPACE, "no annox workspace was created"));
        }
        if let Err(e) = Workspace::init(&init.root) {
            return self.reply(init.command, Err(io_failure(e)));
        }
        self.invalidate();
        let result = self.m_create(&init.params);
        self.reply(init.command, result);
        self.refresh_all();
    }

    pub(crate) fn m_create(&self, params: &Value) -> Result<Value, Failure> {
        let uri = uri_param(&params["textDocument"], "uri")?;
        let a = self.analyze_uri(&uri)?;
        let kind = str_param(params, "kind")?;
        let replacement = params["replacement"].as_str();
        match (kind, replacement) {
            ("comment", _) | ("suggestion", Some(_)) => {}
            ("suggestion", None) => return fail(INVALID_PARAMS, "a suggestion needs a replacement"),
            _ => return fail(INVALID_PARAMS, format!("cannot create a {kind}")),
        }
        let (start, end) = self.offsets(&a, range_param(params)?);
        if kind == "suggestion" && replacement == Some(a.text.slice(start, end).as_str()) {
            return fail(INVALID_PARAMS, "the replacement equals the current text");
        }
        let (tags, links) = (list_param(params, "tags")?, list_param(params, "links")?);
        check_declared(&a.ws, &tags)?;
        let assignees = declared_people(&a.ws, &list_param(params, "assignees")?)?;
        let new = NewAnnotation {
            kind,
            start,
            end,
            body: params["body"].as_str(),
            tags: &tags,
            links: &links,
            assignees: &assignees,
            replacement,
            local: params["local"].as_bool().unwrap_or(false),
            reverts: None,
        };
        let event = ops::create_annotation(&a.ws, &a.index, &a.rel, &a.text, &new, &self.author(&a.ws));
        self.invalidate();
        let event = event.map_err(op_failure)?;
        self.view_of(&uri, &event.id)
    }

    fn m_reply(&self, params: &Value) -> Result<Value, Failure> {
        let parent = str_param(params, "parent")?;
        let body = str_param(params, "body")?;
        if body.is_empty() {
            return fail(INVALID_PARAMS, "a reply needs a body");
        }
        let (uri, a) = self.locate(parent)?;
        if a.item(parent).is_none() {
            return fail(INVALID_OPERATION, "replies must be to a comment or suggestion");
        }
        let local = params["local"].as_bool().unwrap_or(false);
        let event = ops::create_reply(&a.ws, &a.index, parent, body, local, &self.author(&a.ws));
        self.invalidate();
        let event = event.map_err(io_failure)?;
        self.view_of(&uri, &event.id)
    }

    /// Look up a draft in the requesting workspace, including closed files.
    /// Never follow a path from another author's history outside that workspace.
    fn publication_location(&self, source: &Analysis, id: &str) -> Result<(Url, std::rc::Rc<Analysis>), Failure> {
        let unknown = || (UNKNOWN_ANNOTATION, format!("unknown annotation {id}"));
        let (_, loc) = source.index.events.get(id).ok_or_else(unknown)?;
        let doc = source.index.canonical(&loc.document);
        let path = source.index.documents.get(doc).and_then(|d| d.path.as_deref()).ok_or_else(unknown)?;
        let uri = Url::from_file_path(source.ws.root.join(path)).map_err(|_| unknown())?;
        if !self.open.contains_key(&uri) {
            let root = source.ws.root.canonicalize().map_err(io_failure)?;
            if crate::workspace_file(&source.ws, &root, path).is_none() {
                return fail(INVALID_OPERATION, format!("can't publish {id}: file unavailable in this workspace"));
            }
        }
        let a = self.analyze_uri(&uri)?;
        if a.ws.root != source.ws.root || (a.item(id).is_none() && a.reply(id).is_none()) {
            return Err(unknown());
        }
        Ok((uri, a))
    }

    fn m_publish(&self, params: &Value) -> Result<Value, Failure> {
        let ids: Vec<String> = serde_json::from_value(params["annotations"].clone())
            .map_err(|e| (INVALID_PARAMS, format!("annotations: {e}")))?;
        // Validate linked drafts together, even across documents. Passing
        // them one at a time would make publishing depend on request order.
        self.invalidate();
        let source = params.get("textDocument").map(|doc| self.analyze_uri(&uri_param(doc, "uri")?)).transpose()?;
        let mut batches = std::collections::BTreeMap::new();
        let mut drafts = Vec::new();
        for id in ids {
            let (uri, a) = match &source {
                Some(source) => self.publication_location(source, &id)?,
                None => self.locate(&id)?,
            };
            if a.area(&id) == Area::Local {
                let (_, batch) = batches.entry(a.ws.root.clone()).or_insert_with(|| (a, Vec::new()));
                batch.push(id.clone());
                drafts.push((uri, id));
            }
        }
        // Check every workspace before moving anything. The client retries
        // with explicit ids after confirmation, against a fresh index.
        let mut required = Vec::new();
        for (a, batch) in batches.values() {
            for id in ops::publication_dependencies(&a.index, batch) {
                if params["returnRequired"] != true {
                    return fail(
                        INVALID_OPERATION,
                        format!("include linked draft {id} in this request or publish it first"),
                    );
                }
                let (_, draft) = self.publication_location(a, &id)?;
                let view = views::view_by_id(&draft, &id, self.encoding).ok_or((UNKNOWN_ANNOTATION, id))?;
                required.push(json!({ "path": draft.rel, "annotation": view }));
            }
        }
        if !required.is_empty() {
            return Ok(json!({ "required": required }));
        }
        for (a, batch) in batches.into_values() {
            let moved = ops::publish(&a.ws, &a.index, &batch, &self.author(&a.ws));
            self.invalidate();
            moved.map_err(op_failure)?;
        }
        let published = drafts.iter().map(|(uri, id)| self.view_of(uri, id)).collect::<Result<Vec<_>, _>>()?;
        Ok(json!(published))
    }

    fn m_edit(&self, params: &Value) -> Result<Value, Failure> {
        let id = str_param(params, "annotation")?;
        let (uri, a) = self.locate(id)?;
        let is_reply = a.reply(id).is_some();
        let Some(body) = params.get("body") else { return fail(INVALID_PARAMS, "missing body") };
        if !(body.is_null() || body.is_string()) {
            return fail(INVALID_PARAMS, "body must be a string or null");
        }
        if is_reply && body.as_str().is_none_or(str::is_empty) {
            return fail(INVALID_OPERATION, "replies have a non-empty body");
        }
        self.write_and_view(&uri, &a, id, "edit", Map::from_iter([("body".into(), body.clone())]))
    }

    fn m_set_status(&self, params: &Value) -> Result<Value, Failure> {
        let id = str_param(params, "annotation")?;
        let status = str_param(params, "status")?;
        let (uri, a) = self.locate(id)?;
        let item = a.item(id).ok_or((INVALID_OPERATION, "replies have no status".to_owned()))?;
        let allowed: &[&str] = match item.kind() {
            "comment" => &["open", "resolved"],
            _ => &["open", "rejected", "withdrawn"],
        };
        if !allowed.contains(&status) {
            let hint = if status == "accepted" { " (use annox/accept)" } else { "" };
            return fail(INVALID_OPERATION, format!("cannot set status {status} on a {}{hint}", item.kind()));
        }
        self.write_and_view(&uri, &a, id, "status", Map::from_iter([("status".into(), json!(status))]))
    }

    fn m_retarget(&self, params: &Value) -> Result<Value, Failure> {
        let id = str_param(params, "annotation")?;
        let replacement = str_param(params, "replacement")?;
        let (uri, a) = self.locate(id)?;
        if a.item(id).is_none_or(|i| i.kind() != "suggestion") {
            return fail(INVALID_OPERATION, "only suggestions can be re-targeted");
        }
        let (start, end) = self.offsets(&a, range_param(params)?);
        let fields = Map::from_iter([
            ("target".into(), json!(anchor::create(&a.text, start, end, &a.rel))),
            ("edit".into(), json!({ "replacement": replacement })),
        ]);
        self.write_and_view(&uri, &a, id, "retarget", fields)
    }

    fn m_reattach(&self, params: &Value) -> Result<Value, Failure> {
        let id = str_param(params, "annotation")?;
        let (uri, a) = self.locate(id)?;
        if a.item(id).is_none_or(|i| i.kind() != "comment") {
            return fail(INVALID_OPERATION, "only comments can be re-attached; use annox/retarget for suggestions");
        }
        let (start, end) = self.offsets(&a, range_param(params)?);
        let fields = Map::from_iter([("target".into(), json!(anchor::create(&a.text, start, end, &a.rel)))]);
        self.write_and_view(&uri, &a, id, "reanchor", fields)
    }

    fn m_simple(&self, params: &Value, kind: &str) -> Result<Value, Failure> {
        let id = str_param(params, "annotation")?;
        let (uri, a) = self.locate(id)?;
        self.write_and_view(&uri, &a, id, kind, Map::new())
    }

    pub(crate) fn m_react(&self, params: &Value) -> Result<Value, Failure> {
        let id = str_param(params, "annotation")?;
        let reaction = str_param(params, "reaction")?;
        if reaction.is_empty() {
            return fail(INVALID_PARAMS, "empty reaction");
        }
        let removed = params["removed"].as_bool().unwrap_or(false);
        let (uri, a) = self.locate(id)?;
        let result = ops::react(&a.ws, &a.index, id, reaction, removed, &self.author(&a.ws));
        self.invalidate();
        result.map_err(io_failure)?;
        self.view_of(&uri, id)
    }

    fn m_tag(&self, params: &Value) -> Result<Value, Failure> {
        let id = str_param(params, "annotation")?;
        let tag = str_param(params, "tag")?;
        let removed = params["removed"].as_bool().unwrap_or(false);
        let (uri, a) = self.locate(id)?;
        if !removed {
            check_declared(&a.ws, &[tag.to_owned()])?;
        }
        let result = ops::tag(&a.ws, &a.index, id, tag, removed, &self.author(&a.ws));
        self.invalidate();
        result.map_err(op_failure)?;
        self.view_of(&uri, id)
    }

    fn m_assign(&self, params: &Value) -> Result<Value, Failure> {
        let id = str_param(params, "annotation")?;
        let assignee = str_param(params, "assignee")?;
        let removed = params["removed"].as_bool().unwrap_or(false);
        let (uri, a) = self.locate(id)?;
        // Anyone assigned can be unassigned, declared or not.
        let person = match removed {
            true => json!({ "id": assignee }),
            false => declared_people(&a.ws, &[assignee.to_owned()])?.remove(0),
        };
        let result = ops::assign(&a.ws, &a.index, id, &person, removed, &self.author(&a.ws));
        self.invalidate();
        result.map_err(op_failure)?;
        self.view_of(&uri, id)
    }

    fn m_people(&self, params: &Value) -> Result<Value, Failure> {
        let uri = uri_param(&params["textDocument"], "uri")?;
        self.invalidate();
        let a = self.analyze_uri(&uri)?;
        Ok(people_of(&a.ws, &a.index, self.author(&a.ws)))
    }

    fn m_declare_person(&self, params: &Value) -> Result<Value, Failure> {
        let uri = uri_param(&params["textDocument"], "uri")?;
        let handle = str_param(params, "handle")?;
        if !replay::is_handle(handle) {
            return fail(
                INVALID_PARAMS,
                format!("{handle:?} isn't a handle: use no spaces or commas, and no leading @"),
            );
        }
        let a = self.analyze_uri(&uri)?;
        let removed = params["removed"].as_bool().unwrap_or(false);
        // Without an id, the session's author declares themselves.
        let mut person = match params["id"].as_str() {
            Some(id) => json!({ "id": id }),
            None => self.author(&a.ws),
        };
        if let Some(name) = params["name"].as_str() {
            person["name"] = json!(name);
        }
        a.ws.declare_person(handle, &person, removed).map_err(|e| match e.kind() {
            std::io::ErrorKind::InvalidInput => (INVALID_PARAMS, e.to_string()),
            _ => io_failure(e),
        })?;
        self.invalidate();
        let a = self.analyze_uri(&uri)?;
        Ok(people_of(&a.ws, &a.index, self.author(&a.ws)))
    }

    fn m_link(&self, params: &Value) -> Result<Value, Failure> {
        let id = str_param(params, "annotation")?;
        let target = str_param(params, "target")?;
        let removed = params["removed"].as_bool().unwrap_or(false);
        let (uri, a) = self.locate(id)?;
        let result = ops::link(&a.ws, &a.index, id, target, removed, &self.author(&a.ws));
        self.invalidate();
        result.map_err(op_failure)?;
        self.view_of(&uri, id)
    }

    /// The threads linked to an annotation, each with its document and view
    /// if it is a known comment or suggestion.
    fn m_related(&self, params: &Value) -> Result<Value, Failure> {
        let id = str_param(params, "annotation")?;
        let (_, a) = self.locate(id)?;
        let state = a.item(id).ok_or((INVALID_OPERATION, "replies have no links".to_owned()))?.state.clone();
        let mut out = Vec::new();
        let root = a.ws.root.canonicalize().ok();
        for other in a.index.related(&state) {
            let mut entry = json!({ "id": other });
            let path = a.index.events.get(&other).and_then(|(_, loc)| {
                let doc = a.index.canonical(&loc.document);
                a.index.documents.get(doc)?.path.as_deref()
            });
            let uri = path
                .and_then(|p| crate::workspace_file(&a.ws, root.as_deref()?, p))
                .and_then(|file| Url::from_file_path(file).ok());
            if let Some(uri) = uri {
                let b = self.analyze(&uri).filter(|b| b.item(&other).is_some());
                if let Some(view) = b.and_then(|b| views::view_by_id(&b, &other, self.encoding)) {
                    entry["textDocument"] = json!({ "uri": uri });
                    entry["annotation"] = view;
                }
            }
            out.push(entry);
        }
        Ok(json!({ "annotations": out }))
    }

    fn m_tags(&self, params: &Value) -> Result<Value, Failure> {
        let uri = uri_param(&params["textDocument"], "uri")?;
        self.invalidate();
        let a = self.analyze_uri(&uri)?;
        Ok(tags_of(&a.ws, &a.index))
    }

    fn m_declare_tag(&self, params: &Value) -> Result<Value, Failure> {
        let uri = uri_param(&params["textDocument"], "uri")?;
        let tag = str_param(params, "tag")?;
        if !replay::is_tag(tag) {
            return fail(INVALID_PARAMS, format!("{tag:?} isn't a tag: use no spaces or commas"));
        }
        let a = self.analyze_uri(&uri)?;
        let removed = params["removed"].as_bool().unwrap_or(false);
        a.ws.declare_tag(tag, params["description"].as_str(), removed).map_err(io_failure)?;
        self.invalidate();
        let a = self.analyze_uri(&uri)?;
        Ok(tags_of(&a.ws, &a.index))
    }

    fn m_move_document(&self, params: &Value) -> Result<Value, Failure> {
        let (from, to) = (uri_param(params, "from")?, uri_param(params, "to")?);
        let (Ok(from), Ok(to)) = (from.to_file_path(), to.to_file_path()) else {
            return fail(INVALID_PARAMS, "from and to must be file URIs");
        };
        let ws = Workspace::find(&to).ok_or((NO_WORKSPACE, "not in an annox workspace".to_owned()))?;
        let (Some(from), Some(to)) = (ws.relative(&from), ws.relative(&to)) else {
            return fail(INVALID_PARAMS, "both paths must be inside the workspace");
        };
        let moved = ops::move_document(&ws, &Index::read(&ws), &from, &to, &self.author(&ws));
        self.invalidate();
        let moved = moved.map_err(io_failure)?;
        Ok(json!({ "moved": moved }))
    }

    fn m_history(&self, params: &Value) -> Result<Value, Failure> {
        let id = str_param(params, "annotation")?;
        let (_, a) = self.locate(id)?;
        Ok(json!(replay::thread_events(&a.loaded.events, id)))
    }

    fn m_commit(&self, params: &Value) -> Result<Value, Failure> {
        let uri = uri_param(&params["textDocument"], "uri")?;
        let message = params["message"].as_str().filter(|m| !m.trim().is_empty());
        let dry_run = params["dryRun"].as_bool().unwrap_or(false);
        // Summarize what's in storage now, not a cached index.
        self.invalidate();
        let a = self.analyze_uri(&uri)?;
        crate::cli::commit_workspace(&a.ws, &a.index, message, dry_run)
            .map_err(|e| (INVALID_OPERATION, format!("{e:#}")))
    }

    /// The annox workspaces of the open documents and the workspace folders.
    pub(crate) fn workspaces(&self) -> Vec<Workspace> {
        let mut roots: Vec<Workspace> = self
            .open
            .keys()
            .filter_map(|uri| uri.to_file_path().ok())
            .chain(self.roots.iter().cloned())
            .filter_map(|p| Workspace::find(&p))
            .collect();
        roots.sort_by(|a, b| a.root.cmp(&b.root));
        roots.dedup_by(|a, b| a.root == b.root);
        roots
    }

    /// Marks threads read for this session's author (§5.13): those of
    /// `annotations`, or every one if `all` is true.
    fn m_mark_read(&self, params: &Value) -> Result<Value, Failure> {
        let all = params["all"].as_bool().unwrap_or(false);
        let ids: Vec<String> = match params.get("annotations") {
            Some(v) if !v.is_null() => {
                serde_json::from_value(v.clone()).map_err(|e| (INVALID_PARAMS, format!("annotations: {e}")))?
            }
            _ if all => vec![],
            _ => return fail(INVALID_PARAMS, "give annotations, or all: true"),
        };
        if !self.unread {
            return Ok(json!({ "annotations": [] }));
        }
        self.invalidate();
        let mut marked = std::collections::BTreeSet::new();
        let mut found = std::collections::BTreeSet::new();
        for ws in self.workspaces() {
            let index = self.index(&ws);
            let events: Vec<Event> = index.events.values().map(|(e, _)| e.clone()).collect();
            let mut threads = std::collections::BTreeSet::new();
            for id in &ids {
                if index.events.get(id).is_some_and(|(e, _)| e.kind == "create") {
                    found.insert(id.clone());
                    threads.extend(read::thread_ids(&events, id));
                }
            }
            if all {
                threads.extend(events.iter().filter_map(|e| e.annotation.clone()));
            }
            if threads.is_empty() {
                continue;
            }
            read::ensure_reader(&ws, &index, &self.reader(&ws)).map_err(io_failure)?;
            read::mark(&ws, &self.reader(&ws), read::heads(&events, &threads)).map_err(io_failure)?;
            marked.extend(threads);
        }
        if let Some(missing) = ids.iter().find(|id| !found.contains(*id)) {
            return fail(UNKNOWN_ANNOTATION, format!("unknown annotation {missing}"));
        }
        self.invalidate();
        Ok(json!({ "annotations": marked }))
    }

    /// The threads with events this session's author hasn't read (§5.13),
    /// across every workspace, grouped by document.
    fn m_unread(&self) -> Result<Value, Failure> {
        self.invalidate();
        let mut documents = Vec::new();
        for ws in self.workspaces() {
            let index = self.index(&ws);
            let events: Vec<Event> = index.events.values().map(|(e, _)| e.clone()).collect();
            let unread = self.unread_in(&ws, &index, &events);
            // Roots of the unread annotations, by document path.
            let mut by_path: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
                Default::default();
            for id in &unread {
                let Some((e, loc)) = index.events.get(id) else { continue };
                let root = e.field("parent").and_then(Value::as_str).unwrap_or(id);
                let doc = index.canonical(&loc.document);
                let Some(path) = index.documents.get(doc).and_then(|d| d.path.clone()) else { continue };
                by_path.entry(path).or_default().insert(root.to_owned());
            }
            for (path, roots) in by_path {
                let Ok(uri) = Url::from_file_path(ws.root.join(&path)) else { continue };
                let Some(a) = self.analyze(&uri) else { continue };
                let views: Vec<Value> = roots
                    .iter()
                    .filter_map(|id| views::view_by_id(&a, id, self.encoding))
                    .filter(|v| v["deleted"] == json!(false))
                    .collect();
                if !views.is_empty() {
                    documents.push(json!({ "textDocument": { "uri": uri }, "annotations": views }));
                }
            }
        }
        Ok(json!({ "documents": documents }))
    }

    fn m_accept(&mut self, command: RequestId, params: &Value) {
        let located = str_param(params, "annotation").and_then(|id| self.locate(id).map(|l| (id.to_owned(), l)));
        match located {
            Ok((id, (uri, a))) => self.accept(command, uri, &a, &id, true),
            Err(e) => self.reply(command, Err(e)),
        }
    }

    /// Reverts an accepted suggestion (§4.3.4): creates a suggestion that
    /// puts the original text back where the applied text is now, or uses
    /// the open one that already does, and with `accept` applies it like
    /// `annox/accept`.
    fn m_revert(&mut self, command: RequestId, params: &Value) {
        let created = (|| {
            let id = str_param(params, "annotation")?;
            let (uri, a) = self.locate(id)?;
            let item = a
                .item(id)
                .filter(|i| i.kind() == "suggestion" && i.status() == "accepted" && i.state["deleted"] == json!(false));
            let Some(item) = item else {
                return fail(INVALID_OPERATION, "only accepted suggestions can be reverted");
            };
            let reverts = replay::reverts_of(&a.loaded.events, id);
            if let Some(done) = reverts.iter().find(|s| s["status"] == "accepted") {
                let by = done["id"].as_str().unwrap_or_default();
                return fail(INVALID_OPERATION, format!("it was already reverted by {by}"));
            }
            let Some(replacement) = item.state["edit"]["replacement"].as_str() else {
                return fail(INVALID_OPERATION, "the suggestion has no replacement");
            };
            let Some((start, end)) = suggestion::applied_text_search(&a.text, &item.target, replacement) else {
                return fail(
                    STALE_SUGGESTION,
                    "the accepted text was changed since, so it can't be reverted automatically",
                );
            };
            if let Some(open) = reverts.iter().find(|s| s["status"] == "open") {
                return Ok((uri, open["id"].as_str().unwrap_or_default().to_owned()));
            }
            let new = NewAnnotation {
                kind: "suggestion",
                start,
                end,
                body: params["body"].as_str(),
                tags: &[],
                links: &[],
                assignees: &[],
                replacement: Some(&item.target.selectors.quote.exact),
                local: a.index.events.get(id).is_some_and(|(_, loc)| loc.area == Area::Local),
                reverts: Some(id),
            };
            let event = ops::create_annotation(&a.ws, &a.index, &a.rel, &a.text, &new, &self.author(&a.ws));
            self.invalidate();
            Ok((uri, event.map_err(io_failure)?.id))
        })();
        let (uri, new_id) = match created {
            Ok(created) => created,
            Err(e) => return self.reply(command, Err(e)),
        };
        if params["accept"].as_bool().unwrap_or(false) {
            match self.analyze_uri(&uri) {
                Ok(a) => self.accept(command, uri, &a, &new_id, true),
                Err(e) => self.reply(command, Err(e)),
            }
        } else {
            let view = self.view_of(&uri, &new_id);
            self.reply(command, view);
            self.refresh_all();
        }
    }

    /// Bulk accept (§6.6.2): skips stale and overlapping suggestions, and
    /// step-3 and step-5 ones unless `confirmed`, then applies the rest as
    /// one edit.
    fn m_accept_all(&mut self, command: RequestId, params: &Value) {
        let ids: Vec<String> = match serde_json::from_value(params["annotations"].clone()) {
            Ok(ids) => ids,
            Err(e) => return self.reply(command, fail(INVALID_PARAMS, format!("annotations: {e}"))),
        };
        let confirmed = params["confirmed"].as_bool().unwrap_or(false);
        let mut target: Option<(Url, std::rc::Rc<Analysis>)> = None;
        let mut results = Vec::new();
        let mut chosen: Vec<String> = Vec::new();
        let mut edits: Vec<(usize, usize, String)> = Vec::new();
        for id in &ids {
            let Some((uri, a)) = self.find(id) else {
                results.push(views::result_error(id, UNKNOWN_ANNOTATION, "unknown annotation"));
                continue;
            };
            if target.as_ref().is_some_and(|(u, _)| *u != uri) {
                results.push(views::result_error(id, INVALID_OPERATION, "all suggestions must be in one document"));
                continue;
            }
            let (_, a) = target.get_or_insert((uri, a));
            let Some(item) = a.item(id).filter(|i| i.kind() == "suggestion" && i.is_open()) else {
                results.push(views::result_error(id, INVALID_OPERATION, "not an open suggestion"));
                continue;
            };
            let Some(replacement) = item.state["edit"]["replacement"].as_str().map(str::to_owned) else {
                results.push(views::result_error(id, INVALID_OPERATION, "the suggestion has no replacement"));
                continue;
            };
            let error = match suggestion::apply(&a.text, &item.target, &replacement) {
                Err(_) => Some((STALE_SUGGESTION, "the suggestion is stale")),
                Ok(applied) if applied.resolution.step >= 3 && !confirmed => {
                    Some((NEEDS_REVIEW, "relocated by partial context; accept individually"))
                }
                Ok(applied)
                    if edits.iter().any(|(s, e, _)| anchor::overlaps((*s, *e), (applied.start, applied.end))) =>
                {
                    Some((OVERLAP, "overlaps a suggestion already in this batch"))
                }
                Ok(applied) => {
                    edits.push((applied.start, applied.end, replacement));
                    chosen.push(id.clone());
                    None
                }
            };
            results.push(match error {
                Some((code, msg)) => views::result_error(id, code, msg),
                None => json!({ "annotation": id }),
            });
        }
        match target {
            Some((uri, _)) if !chosen.is_empty() => {
                self.apply_edit(command, uri, edits, Work::AcceptAll { chosen, results }, false);
            }
            _ => self.reply(command, Ok(json!({ "results": results }))),
        }
    }

    fn m_resolve_conflict(&mut self, command: RequestId, params: &Value) {
        let result = self.resolve_conflict(command.clone(), params);
        if let Some(result) = result {
            self.reply(command, result);
            self.refresh_all();
        }
    }

    /// Returns `None` if the reply is deferred until an edit is applied.
    fn resolve_conflict(&mut self, command: RequestId, params: &Value) -> Option<Result<Value, Failure>> {
        let id = match str_param(params, "annotation") {
            Ok(id) => id.to_owned(),
            Err(e) => return Some(Err(e)),
        };
        let (field, value) = (params["field"].as_str().unwrap_or_default(), params["value"].clone());
        let (uri, a) = match self.locate(&id) {
            Ok(l) => l,
            Err(e) => return Some(Err(e)),
        };
        let state = a.item(&id).map(|i| i.state.clone()).or_else(|| a.reply(&id).cloned())?;
        let Some(heads) = state["conflicts"][field].as_array().cloned() else {
            return Some(fail(NOT_CONFLICTED, format!("{field} is not conflicted")));
        };
        let head_events: Vec<_> =
            heads.iter().filter_map(|h| a.index.events.get(h.as_str()?)).map(|(e, _)| e.clone()).collect();
        let (kind, fields): (&str, Map<String, Value>) = match field {
            "body" => ("edit", Map::from_iter([(field.to_owned(), value.clone())])),
            "deleted" => match value.as_bool() {
                Some(true) => ("delete", Map::new()),
                Some(false) => ("restore", Map::new()),
                None => return Some(fail(INVALID_PARAMS, "value must be a boolean")),
            },
            "target" | "replacement" => {
                let target = if field == "target" { value.clone() } else { state["target"].clone() };
                if serde_json::from_value::<Anchor>(target.clone()).is_err() {
                    return Some(fail(INVALID_PARAMS, "value must be an anchor"));
                }
                if state["kind"] == "comment" {
                    ("reanchor", Map::from_iter([("target".into(), target)]))
                } else {
                    let replacement =
                        if field == "replacement" { value.clone() } else { state["edit"]["replacement"].clone() };
                    (
                        "retarget",
                        Map::from_iter([
                            ("target".into(), target),
                            ("edit".into(), json!({ "replacement": replacement })),
                        ]),
                    )
                }
            }
            "status" => {
                let Some(status) = value.as_str() else { return Some(fail(INVALID_PARAMS, "value must be a status")) };
                let accepted = head_events.iter().find(|e| e.field("status") == Some(&json!("accepted")));
                let mut fields = Map::from_iter([("status".into(), json!(status))]);
                if status == "accepted" {
                    let Some(version) = accepted.and_then(|e| e.field("appliedVersion")) else {
                        return Some(fail(INVALID_OPERATION, "accepted is not one of the competing values"));
                    };
                    fields.insert("appliedVersion".into(), version.clone());
                } else if accepted.is_some() && params["revert"].as_bool().unwrap_or(false) {
                    // Revert the applied edit first (§4.3.3).
                    let item = a.item(&id)?;
                    let Some(replacement) = item.state["edit"]["replacement"].as_str() else {
                        return Some(fail(INVALID_OPERATION, "the suggestion has no replacement"));
                    };
                    if let Some((c, d)) = suggestion::applied_text_search(&a.text, &item.target, replacement) {
                        let original = item.target.selectors.quote.exact.clone();
                        let work = Work::Revert { annotation: id.clone(), status: status.to_owned() };
                        self.apply_edit(command, uri, vec![(c, d, original)], work, true);
                        return None;
                    }
                }
                ("status", fields)
            }
            _ => return Some(fail(INVALID_PARAMS, format!("unknown field {field}"))),
        };
        Some(self.write_and_view(&uri, &a, &id, kind, fields))
    }
}
