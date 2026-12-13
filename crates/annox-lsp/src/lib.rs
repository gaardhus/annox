//! The annox language server (spec §6): standard LSP features for plain
//! clients (§6.5), and `annox/*` extension methods for annox-aware ones
//! (§6.6).

pub mod cli;
mod features;
mod markdown;
pub mod mcp;
mod methods;
pub mod position;
pub mod render;
pub mod style;
mod symbols;
mod sync;
mod views;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use annox_core::anchor::{self, Anchor, Resolution, State, Suggested};
use annox_core::event::Event;
use annox_core::ops;
use annox_core::read::{self, ReadState};
use annox_core::storage::{Area, Index, Loaded, Workspace};
use annox_core::suggestion;
use annox_core::text::Text;
use annox_sync::replica::{FromReplica, ToReplica};
use crossbeam_channel::{Receiver, Sender};
use lsp_server::{Connection, Message, Notification, Request, RequestId, Response};
use lsp_types::notification::{
    DidChangeTextDocument, DidChangeWatchedFiles, DidCloseTextDocument, DidOpenTextDocument, DidRenameFiles,
    DidSaveTextDocument, Notification as _,
};
use lsp_types::request::{ApplyWorkspaceEdit, CodeActionRequest, ExecuteCommand, HoverRequest, Request as _};
use lsp_types::{
    ApplyWorkspaceEditParams, ApplyWorkspaceEditResponse, CodeActionParams, CodeActionProviderCapability,
    DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams, DidSaveTextDocumentParams,
    ExecuteCommandOptions, ExecuteCommandParams, HoverParams, HoverProviderCapability, InitializeParams,
    RenameFilesParams, ServerCapabilities, TextDocumentSyncCapability, TextDocumentSyncKind, TextDocumentSyncOptions,
    TextDocumentSyncSaveOptions, TextEdit, Url, WorkspaceEdit,
};
use serde_json::{json, Map, Value};

use crate::features::DiagnosticMode;
use crate::position::{Encoding, LineIndex};

/// Spec version implemented (§6.2).
pub const SPEC_VERSION: &str = "0.2";

// Error codes (§6.6.4).
const UNKNOWN_ANNOTATION: i32 = 1001;
const STALE_SUGGESTION: i32 = 1002;
const INVALID_OPERATION: i32 = 1003;
const NOT_CONFLICTED: i32 = 1004;
const NO_WORKSPACE: i32 = 1005;
const UNSUPPORTED_FORMAT: i32 = 1006;
const EDIT_NOT_APPLIED: i32 = 1007;
const NEEDS_REVIEW: i32 = 1008;
const OVERLAP: i32 = 1009;
const UNDECLARED_TAG: i32 = 1010;
const INVALID_PARAMS: i32 = -32602;
const INTERNAL_ERROR: i32 = -32603;

type Failure = (i32, String);

/// The identity to write events under when the session doesn't give one:
/// `ANNOX_AUTHOR` and `ANNOX_AUTHOR_NAME`, then the user config file, then git.
pub fn default_author(root: &Path) -> Result<Value, String> {
    let env = |key| std::env::var(key).ok().filter(|v| !v.is_empty());
    resolve_author(env("ANNOX_AUTHOR"), env("ANNOX_AUTHOR_NAME"), root)
}

/// The identity for an explicit `id` and `name`, either of which may be
/// missing. Without an `id`, the user config's author is used, then git's, with
/// `name` replacing its name. An explicit `id` never borrows another
/// identity's name.
pub fn resolve_author(id: Option<String>, name: Option<String>, root: &Path) -> Result<Value, String> {
    if let Some(id) = id {
        return Ok(match name {
            Some(name) => json!({ "id": id, "name": name }),
            None => json!({ "id": id }),
        });
    }
    let mut author = annox_core::config::load()?.author.unwrap_or_else(|| git_author(root));
    if let Some(name) = name {
        author["name"] = json!(name);
    }
    Ok(author)
}

/// Git's identity, if `root` is in a git repository (§2.7).
pub fn git_author(root: &Path) -> Value {
    let git = |key: &str| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["config", key])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .filter(|s| !s.is_empty())
    };
    match (git("user.email"), git("user.name")) {
        (Some(email), name) => json!({ "id": format!("mailto:{email}"), "name": name }),
        (None, Some(name)) => json!({ "id": "urn:annox:anonymous", "name": name }),
        (None, None) => json!({ "id": "urn:annox:anonymous" }),
    }
}

/// A failed storage operation, as UnsupportedFormat if the workspace's
/// format is the reason (§5.3).
fn io_failure(e: std::io::Error) -> Failure {
    let code = if e.kind() == std::io::ErrorKind::Unsupported { UNSUPPORTED_FORMAT } else { INTERNAL_ERROR };
    (code, e.to_string())
}

fn fail<T>(code: i32, message: impl Into<String>) -> Result<T, Failure> {
    Err((code, message.into()))
}

/// Runs the server on `connection` until shutdown.
pub fn run(connection: &Connection) -> anyhow::Result<()> {
    let capabilities = |encoding: Encoding, hints: bool| ServerCapabilities {
        position_encoding: Some(encoding.kind()),
        text_document_sync: Some(TextDocumentSyncCapability::Options(TextDocumentSyncOptions {
            open_close: Some(true),
            change: Some(TextDocumentSyncKind::FULL),
            save: Some(TextDocumentSyncSaveOptions::Supported(true)),
            ..Default::default()
        })),
        inlay_hint_provider: hints.then_some(lsp_types::OneOf::Left(true)),
        workspace_symbol_provider: Some(lsp_types::OneOf::Left(true)),
        hover_provider: Some(HoverProviderCapability::Simple(true)),
        code_action_provider: Some(CodeActionProviderCapability::Simple(true)),
        execute_command_provider: Some(ExecuteCommandOptions {
            commands: features::COMMANDS.iter().map(|c| c.to_string()).collect(),
            ..Default::default()
        }),
        experimental: Some(json!({ "annox": { "version": SPEC_VERSION } })),
        ..Default::default()
    };
    let (id, params) = connection.initialize_start()?;
    let params: InitializeParams = serde_json::from_value(params)?;
    let encoding =
        Encoding::negotiate(params.capabilities.general.as_ref().and_then(|g| g.position_encodings.as_deref()));
    let annox_client = params.capabilities.experimental.as_ref().is_some_and(|e| e.get("annox").is_some());
    let dynamic_watch = params
        .capabilities
        .workspace
        .as_ref()
        .and_then(|w| w.did_change_watched_files.as_ref())
        .and_then(|d| d.dynamic_registration)
        .unwrap_or(false);
    let mut roots: Vec<PathBuf> =
        params.workspace_folders.iter().flatten().filter_map(|f| f.uri.to_file_path().ok()).collect();
    #[allow(deprecated)]
    if let Some(root) = params.root_uri.as_ref().and_then(|u| u.to_file_path().ok()) {
        roots.push(root);
    }
    let options = params.initialization_options.as_ref().and_then(|o| o.get("annox")).cloned().unwrap_or_default();
    let hints = options.get("inlayHints").and_then(Value::as_bool).unwrap_or(!annox_client);
    let refresh_hints = hints
        && params
            .capabilities
            .workspace
            .as_ref()
            .and_then(|w| w.inlay_hint.as_ref())
            .and_then(|h| h.refresh_support)
            .unwrap_or(false);
    connection.initialize_finish(
        id,
        json!({
            "capabilities": capabilities(encoding, hints),
            "serverInfo": { "name": "annox", "version": env!("CARGO_PKG_VERSION") },
        }),
    )?;
    let (sync_tx, sync_rx) = crossbeam_channel::unbounded();
    let mut server = Server {
        connection,
        encoding,
        annox_client,
        hints,
        refresh_hints,
        author: options.get("author").cloned(),
        diagnostics: DiagnosticMode::from_option(&options["diagnostics"]),
        unread: options.get("unread").and_then(Value::as_bool).unwrap_or(true),
        open: HashMap::new(),
        next_id: 0,
        pending: HashMap::new(),
        pending_init: HashMap::new(),
        roots,
        poll_interval: if dynamic_watch { BACKSTOP_INTERVAL } else { POLL_INTERVAL },
        fingerprints: HashMap::new(),
        replicas: HashMap::new(),
        sync_tx,
        sync_rx,
        cache: RefCell::new(Cache::default()),
        dirty: HashMap::new(),
    };
    if dynamic_watch {
        server.register_watcher();
    }
    if let Err(e) = annox_core::config::load() {
        server.warn(format!("annox: ignoring the config file, {e}"));
    }
    server.main_loop()
}

pub(crate) struct OpenDoc {
    text: Text,
    crlf: bool,
    /// What the client asked `annox/annotations` to include (§6.6.3).
    include_closed: bool,
    include_deleted: bool,
}

/// Work that waits for the client's `workspace/applyEdit` response.
pub(crate) enum Work {
    /// Accept one suggestion (§6.6.2).
    Accept { annotation: String },
    /// Bulk accept: `results` in request order, `chosen` are applied.
    AcceptAll { chosen: Vec<String>, results: Vec<Value> },
    /// Resolve a status conflict to `status`, reverting the edit (§4.3.3).
    Revert { annotation: String, status: String },
}

pub(crate) struct Pending {
    command: RequestId,
    uri: Url,
    applied_version: String,
    /// New anchors for the comments the edit changes, written once it is
    /// applied (§4.3.5).
    carried: Vec<(String, Anchor)>,
    work: Work,
    /// Reply with the AnnotationView (extension method) or null (command).
    respond_view: bool,
}

/// A create request waiting for the user to confirm creating a workspace
/// (§6.2).
pub(crate) struct PendingInit {
    command: RequestId,
    params: Value,
    root: PathBuf,
}

/// How often storage is checked when the client can't watch files (§6.4).
const POLL_INTERVAL: Duration = Duration::from_millis(1000);

/// How often storage is checked when the client watches files, for changes
/// its watcher misses. VS Code's misses everything in folders created
/// together with their parent, such as a document's first annotation folder.
const BACKSTOP_INTERVAL: Duration = Duration::from_secs(5);

const CREATE_WORKSPACE: &str = "Create workspace";

pub(crate) struct Server<'a> {
    connection: &'a Connection,
    encoding: Encoding,
    annox_client: bool,
    hints: bool,
    refresh_hints: bool,
    author: Option<Value>,
    diagnostics: DiagnosticMode,
    /// Whether to track what this session's author has read (§5.13).
    pub(crate) unread: bool,
    open: HashMap<Url, OpenDoc>,
    next_id: i32,
    pending: HashMap<RequestId, Pending>,
    pending_init: HashMap<RequestId, PendingInit>,
    /// Workspace folders from `initialize`, for placing new workspaces.
    roots: Vec<PathBuf>,
    /// How often to check `.annox/` for changes the client didn't report (§6.4).
    poll_interval: Duration,
    fingerprints: HashMap<PathBuf, Vec<(String, u64, std::time::SystemTime)>>,
    /// Sync replica per workspace root (§7), or `None` if it doesn't sync.
    replicas: HashMap<PathBuf, Option<Sender<ToReplica>>>,
    sync_tx: Sender<FromReplica>,
    sync_rx: Receiver<FromReplica>,
    cache: RefCell<Cache>,
    /// Documents edited since their last refresh, with when to refresh them.
    dirty: HashMap<Url, Instant>,
}

/// Workspace indexes and document analyses, reused until storage changes.
#[derive(Default)]
pub(crate) struct Cache {
    generation: u64,
    indexes: HashMap<PathBuf, Rc<Index>>,
    symbols: HashMap<PathBuf, symbols::Catalog>,
    /// Per document: the generation and text version it was built from.
    analyses: HashMap<Url, (u64, String, Rc<Analysis>)>,
    /// Read state per workspace root (§5.13).
    read_states: HashMap<PathBuf, Rc<ReadState>>,
    /// Per document: loaded events and derived states, which depend only on
    /// storage, so text edits don't re-derive them.
    derived: HashMap<Url, Derived>,
    /// Per open orphaned annotation: its suggested location (§3.7.4) and the
    /// text version and target it was computed for. Alignment is the costly
    /// part of an analysis, so this outlives storage changes, which rebuild
    /// every analysis but rarely move an orphan's text or target.
    suggested: HashMap<String, (String, Anchor, Option<Suggested>)>,
    /// Event files already warned about as unreadable, which outlive storage
    /// changes so that each is reported once.
    unreadable: BTreeSet<String>,
}

/// Loaded events, derived annotation states, and the annotations unread by
/// this session's author (§5.13) of one document.
type Derived = Rc<(Loaded, BTreeMap<String, Value>, BTreeSet<String>)>;

/// How long typing must pause before annotations are re-resolved (§6.4).
const DEBOUNCE: Duration = Duration::from_millis(150);

/// A root annotation of a document, resolved against its current text.
pub(crate) struct Item {
    id: String,
    state: Value,
    target: Anchor,
    resolution: Resolution,
    /// Where an open orphaned annotation probably went (§3.7.4).
    suggested: Option<Suggested>,
}

impl Item {
    fn kind(&self) -> &str {
        self.state["kind"].as_str().unwrap_or_default()
    }

    fn status(&self) -> &str {
        self.state["status"].as_str().unwrap_or_default()
    }

    fn deleted(&self) -> bool {
        self.state["deleted"] != json!(false)
    }

    fn is_open(&self) -> bool {
        self.status() == "open" && !self.deleted()
    }

    fn applicable(&self) -> bool {
        self.kind() == "suggestion" && suggestion::is_applicable(&self.resolution)
    }

    fn conflicted(&self) -> bool {
        self.state["conflicts"].as_object().is_some_and(|c| !c.is_empty())
    }
}

/// Everything known about one document.
pub(crate) struct Analysis {
    ws: Workspace,
    rel: String,
    index: Rc<Index>,
    loaded: Loaded,
    text: Text,
    items: Vec<Item>,
    /// Reply states by parent id, in display order (§2.5.5).
    replies: BTreeMap<String, Vec<Value>>,
    /// Roots and replies with events this session's author hasn't read
    /// (§5.13).
    unread: BTreeSet<String>,
    /// This session's author id, whose reactions views list as their own.
    reader: String,
}

impl Analysis {
    fn visible_replies<'a>(&'a self, id: &str) -> impl Iterator<Item = &'a Value> {
        self.replies.get(id).into_iter().flatten().filter(|r| r["deleted"] == false)
    }

    fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    fn reply(&self, id: &str) -> Option<&Value> {
        self.replies.values().flatten().find(|r| r["id"] == id)
    }

    fn area(&self, id: &str) -> Area {
        self.index.events.get(id).map_or(Area::Shared, |(_, loc)| loc.area)
    }
}

impl Server<'_> {
    fn main_loop(&mut self) -> anyhow::Result<()> {
        let ticker = crossbeam_channel::tick(self.poll_interval);
        let sync_rx = self.sync_rx.clone();
        loop {
            let debounce = match self.dirty.values().min() {
                Some(due) => crossbeam_channel::after(due.saturating_duration_since(Instant::now())),
                None => crossbeam_channel::never(),
            };
            crossbeam_channel::select! {
                recv(debounce) -> _ => self.flush_dirty(),
                recv(self.connection.receiver) -> msg => match msg {
                    Ok(Message::Request(req)) => {
                        if self.connection.handle_shutdown(&req)? {
                            return Ok(());
                        }
                        self.on_request(req);
                    }
                    Ok(Message::Notification(n)) => self.on_notification(n),
                    Ok(Message::Response(resp)) => self.on_response(resp),
                    Err(_) => return Ok(()),
                },
                recv(ticker) -> _ => self.poll_storage(),
                recv(sync_rx) -> event => if let Ok(event) = event { self.on_sync(event) },
            }
        }
    }

    /// Asks the client to report changes under `.annox/` (§6.4).
    fn register_watcher(&mut self) {
        let params = json!({ "registrations": [{
            "id": "annox-storage",
            "method": DidChangeWatchedFiles::METHOD,
            "registerOptions": { "watchers": [{ "globPattern": "**/.annox/**" }] },
        }] });
        self.next_id += 1;
        let id = RequestId::from(format!("annox-register-{}", self.next_id));
        self.send(Request::new(id, "client/registerCapability".into(), params));
    }

    /// Checks `.annox/` of every open document's workspace for changes made by
    /// others that the client didn't report (§6.4).
    fn poll_storage(&mut self) {
        if self.scan_storage() {
            self.invalidate();
            self.refresh_all();
        }
    }

    /// Records the state of `.annox/` in every open document's workspace, and
    /// whether it changed since the last scan.
    fn scan_storage(&mut self) -> bool {
        let roots: std::collections::BTreeSet<PathBuf> = self
            .open
            .keys()
            .filter_map(|uri| uri.to_file_path().ok())
            .filter_map(|p| Workspace::find(&p))
            .map(|ws| ws.root)
            .collect();
        let mut changed = false;
        for root in roots {
            let print = fingerprint(&root);
            if self.fingerprints.get(&root) != Some(&print) {
                changed |= self.fingerprints.contains_key(&root);
                self.fingerprints.insert(root, print);
            }
        }
        changed
    }

    /// Refreshes documents whose typing pause has elapsed.
    fn flush_dirty(&mut self) {
        let now = Instant::now();
        let due: Vec<Url> = self.dirty.iter().filter(|(_, t)| **t <= now).map(|(u, _)| u.clone()).collect();
        for uri in due {
            self.dirty.remove(&uri);
            self.refresh(&uri);
        }
    }

    /// Forgets cached indexes and analyses after storage changed.
    pub(crate) fn invalidate(&self) {
        let mut cache = self.cache.borrow_mut();
        cache.generation += 1;
        cache.indexes.clear();
        cache.symbols.clear();
        cache.read_states.clear();
        cache.analyses.clear();
        cache.derived.clear();
    }

    fn send(&self, msg: impl Into<Message>) {
        let _ = self.connection.sender.send(msg.into());
    }

    fn reply(&self, id: RequestId, result: Result<Value, Failure>) {
        self.send(match result {
            Ok(v) => Response::new_ok(id, v),
            Err((code, message)) => Response::new_err(id, code, message),
        });
    }

    fn on_request(&mut self, req: Request) {
        let id = req.id.clone();
        let params = req.params;
        match req.method.as_str() {
            lsp_types::request::InlayHintRequest::METHOD if self.hints => {
                let result = parse::<lsp_types::InlayHintParams>(params).map(|p| json!(self.inlay_hints(p)));
                self.reply(id, result);
            }
            lsp_types::request::WorkspaceSymbolRequest::METHOD => {
                let result = parse::<lsp_types::WorkspaceSymbolParams>(params).map(|p| json!(self.symbols(&p.query)));
                self.reply(id, result);
            }
            HoverRequest::METHOD => {
                let result = parse::<HoverParams>(params).map(|p| json!(self.hover(p)));
                self.reply(id, result);
            }
            CodeActionRequest::METHOD => {
                let result = parse::<CodeActionParams>(params).map(|p| json!(self.code_actions(p)));
                self.reply(id, result);
            }
            ExecuteCommand::METHOD => match parse::<ExecuteCommandParams>(params) {
                Ok(p) => self.execute(id, p),
                Err(e) => self.reply(id, Err(e)),
            },
            method if method.starts_with("annox/") => self.extension(id, method.to_owned(), params),
            _ => self.reply(id, fail(-32601, format!("unhandled method {}", req.method))),
        }
    }

    fn on_notification(&mut self, n: Notification) {
        match n.method.as_str() {
            DidOpenTextDocument::METHOD => {
                if let Ok(p) = serde_json::from_value::<DidOpenTextDocumentParams>(n.params) {
                    let uri = p.text_document.uri;
                    self.set_text(uri.clone(), &p.text_document.text);
                    self.ensure_replica(&uri);
                    // A new reader's baseline is written, or with unread
                    // tracking off their read state dropped, now and not by a
                    // later poll, so polls don't count it as an outside change.
                    if let Some(ws) = uri.to_file_path().ok().and_then(|p| Workspace::find(&p)) {
                        if self.unread {
                            self.read_state(&ws, &self.index(&ws));
                        } else if let Err(e) = read::forget(&ws, &self.reader(&ws)) {
                            self.warn(format!("annox: could not save read state: {e}"));
                        }
                    }
                    // Polls compare against storage as it was read here.
                    if self.scan_storage() {
                        self.invalidate();
                        self.refresh_all();
                    } else {
                        self.refresh(&uri);
                    }
                }
            }
            DidChangeTextDocument::METHOD => {
                if let Ok(p) = serde_json::from_value::<DidChangeTextDocumentParams>(n.params) {
                    if let Some(change) = p.content_changes.into_iter().last() {
                        let uri = p.text_document.uri;
                        self.set_text(uri.clone(), &change.text);
                        // Re-resolve once typing pauses (§6.4).
                        self.dirty.insert(uri, Instant::now() + DEBOUNCE);
                    }
                }
            }
            DidSaveTextDocument::METHOD => {
                if let Ok(p) = serde_json::from_value::<DidSaveTextDocumentParams>(n.params) {
                    // Saving is a natural point to pick up outside changes too.
                    self.invalidate();
                    self.refresh(&p.text_document.uri);
                }
            }
            DidCloseTextDocument::METHOD => {
                if let Ok(p) = serde_json::from_value::<DidCloseTextDocumentParams>(n.params) {
                    self.open.remove(&p.text_document.uri);
                    if self.diagnostics != DiagnosticMode::Off {
                        self.send_diagnostics(p.text_document.uri, vec![]);
                    }
                }
            }
            DidChangeWatchedFiles::METHOD => {
                // So that the next poll doesn't reload for the same change.
                self.scan_storage();
                self.invalidate();
                self.refresh_all();
            }
            DidRenameFiles::METHOD => {
                if let Ok(p) = serde_json::from_value::<RenameFilesParams>(n.params) {
                    self.on_rename(p);
                }
            }
            "annox/setPresence" => self.set_presence(&n.params),
            _ => {}
        }
    }

    fn on_response(&mut self, resp: Response) {
        if let Some(init) = self.pending_init.remove(&resp.id) {
            return self.finish_init(init, resp);
        }
        let Some(pending) = self.pending.remove(&resp.id) else { return };
        let applied = resp
            .response_result
            .ok()
            .and_then(|v| serde_json::from_value::<ApplyWorkspaceEditResponse>(v).ok())
            .is_some_and(|r| r.applied);
        let result = self.finish(&pending, applied);
        self.reply(pending.command, result);
        self.refresh_all();
    }

    /// Records the outcome of an applied (or refused) edit (§6.6.2 step 3).
    fn finish(&self, pending: &Pending, applied: bool) -> Result<Value, Failure> {
        let status_fields = |status: &str| {
            let mut fields = Map::from_iter([("status".into(), json!(status))]);
            if status == "accepted" {
                fields.insert("appliedVersion".into(), json!(pending.applied_version));
            }
            fields
        };
        let a = self.analyze(&pending.uri).ok_or((NO_WORKSPACE, "no annox workspace".to_owned()))?;
        if applied {
            for (id, target) in &pending.carried {
                let target = serde_json::to_value(target).map_err(|e| (INTERNAL_ERROR, e.to_string()))?;
                self.write_event(&a, id, "reanchor", Map::from_iter([("target".into(), target)]))?;
            }
        }
        match &pending.work {
            Work::AcceptAll { chosen, results } => {
                let mut results = results.clone();
                for r in results.iter_mut() {
                    let id = r["annotation"].as_str().unwrap_or_default().to_owned();
                    if !chosen.contains(&id) {
                        continue;
                    }
                    *r = if !applied {
                        views::result_error(&id, EDIT_NOT_APPLIED, "the client did not apply the edit")
                    } else {
                        match self.write_event(&a, &id, "status", status_fields("accepted")) {
                            Ok(()) => json!({ "annotation": id, "accepted": true }),
                            Err((code, msg)) => views::result_error(&id, code, &msg),
                        }
                    };
                }
                Ok(json!({ "results": results }))
            }
            Work::Accept { annotation } | Work::Revert { annotation, .. } => {
                if !applied {
                    return fail(EDIT_NOT_APPLIED, "the client did not apply the edit");
                }
                let status = match &pending.work {
                    Work::Revert { status, .. } => status.as_str(),
                    _ => "accepted",
                };
                self.write_event(&a, annotation, "status", status_fields(status))?;
                if pending.respond_view {
                    self.view_of(&pending.uri, annotation)
                } else {
                    Ok(Value::Null)
                }
            }
        }
    }

    fn set_text(&mut self, uri: Url, raw: &str) {
        let (include_closed, include_deleted) =
            self.open.get(&uri).map_or((false, false), |d| (d.include_closed, d.include_deleted));
        let doc = OpenDoc { text: Text::from_raw(raw), crlf: raw.contains("\r\n"), include_closed, include_deleted };
        self.open.insert(uri, doc);
    }

    /// [`anchor::suggest`] for annotation `id`, reused while the text
    /// version and its target are unchanged.
    fn suggest(&self, id: &str, text: &Text, target: &Anchor) -> Option<Suggested> {
        if let Some((version, t, s)) = self.cache.borrow().suggested.get(id) {
            if *version == text.version && t == target {
                return *s;
            }
        }
        let s = anchor::suggest(text, target);
        self.cache.borrow_mut().suggested.insert(id.to_owned(), (text.version.clone(), target.clone(), s));
        s
    }

    /// Loads, replays, and resolves the annotations of `uri` (§5.7.1, §3.7).
    /// Results are cached until storage or the document's text changes.
    fn analyze(&self, uri: &Url) -> Option<Rc<Analysis>> {
        let path: PathBuf = uri.to_file_path().ok()?;
        let ws = Workspace::find(&path)?;
        let rel = ws.relative(&path)?;
        let text = match self.open.get(uri) {
            Some(doc) => doc.text.clone(),
            None => Text::from_raw(&std::fs::read_to_string(&path).unwrap_or_default()),
        };
        let generation = self.cache.borrow().generation;
        if let Some((g, version, a)) = self.cache.borrow().analyses.get(uri) {
            if *g == generation && *version == text.version {
                return Some(a.clone());
            }
        }
        let index = self.index(&ws);
        let cached = self.cache.borrow().derived.get(uri).cloned();
        let derived = cached.unwrap_or_else(|| {
            let loaded = index.load(&rel);
            let states = loaded.derive();
            let unread = self.unread_in(&ws, &index, &loaded.events);
            let derived = Rc::new((loaded, states, unread));
            self.cache.borrow_mut().derived.insert(uri.clone(), derived.clone());
            derived
        });
        let (loaded, states, unread) = &*derived;
        let unread = unread.clone();
        let loaded = loaded.clone();
        let mut items = Vec::new();
        let mut replies: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for (id, state) in states.clone() {
            if state["kind"] == "reply" {
                let parent = state["parent"].as_str().unwrap_or_default().to_owned();
                replies.entry(parent).or_default().push(state);
                continue;
            }
            let Ok(target) = serde_json::from_value::<Anchor>(state["target"].clone()) else { continue };
            let resolution = anchor::resolve(&text, &target);
            let orphaned = resolution.state == State::Orphaned && state["status"] == "open";
            let suggested = if orphaned {
                self.suggest(&id, &text, &target)
            } else {
                self.cache.borrow_mut().suggested.remove(&id);
                None
            };
            items.push(Item { id, state, target, resolution, suggested });
        }
        let version = text.version.clone();
        let reader = self.reader(&ws);
        let analysis = Rc::new(Analysis { ws, rel, index, loaded, text, items, replies, unread, reader });
        self.cache.borrow_mut().analyses.insert(uri.clone(), (generation, version, analysis.clone()));
        Some(analysis)
    }

    /// The index of `ws`, cached until storage changes.
    pub(crate) fn index(&self, ws: &Workspace) -> Rc<Index> {
        let cached = self.cache.borrow().indexes.get(&ws.root).cloned();
        cached.unwrap_or_else(|| {
            let index = Rc::new(Index::read(ws));
            let mut cache = self.cache.borrow_mut();
            let new: Vec<&String> = index.unreadable.iter().filter(|p| cache.unreadable.insert((*p).clone())).collect();
            if let Some(warning) = annox_core::storage::unreadable_warning(&new) {
                self.warn(format!("annox: {warning}"));
            }
            cache.indexes.insert(ws.root.clone(), index.clone());
            index
        })
    }

    /// The read state of `ws` (§5.13), with a baseline for this session's
    /// author if they had none. Cached until storage changes.
    pub(crate) fn read_state(&self, ws: &Workspace, index: &Index) -> Rc<ReadState> {
        let cached = self.cache.borrow().read_states.get(&ws.root).cloned();
        cached.unwrap_or_else(|| {
            if let Ok(Some(repaired)) = read::repair(ws) {
                self.warn(format!("annox: {repaired}"));
            }
            let state = read::ensure_reader(ws, index, &self.reader(ws)).unwrap_or_else(|e| {
                self.warn(format!("annox: could not save read state: {e}"));
                ReadState::load(ws)
            });
            let state = Rc::new(state);
            self.cache.borrow_mut().read_states.insert(ws.root.clone(), state.clone());
            state
        })
    }

    /// The annotations among `events` this session's author hasn't read, or
    /// none if unread tracking is off.
    pub(crate) fn unread_in(&self, ws: &Workspace, index: &Index, events: &[Event]) -> BTreeSet<String> {
        if !self.unread {
            return BTreeSet::new();
        }
        self.read_state(ws, index).unread(&self.reader(ws), events)
    }

    /// Whose read state this session uses: its author's (§5.13).
    pub(crate) fn reader(&self, ws: &Workspace) -> String {
        self.author(ws)["id"].as_str().unwrap_or_default().to_owned()
    }

    /// Finds the open document that holds annotation `id` (a root or reply).
    fn find(&self, id: &str) -> Option<(Url, Rc<Analysis>)> {
        self.open.keys().find_map(|uri| {
            let a = self.analyze(uri)?;
            (a.item(id).is_some() || a.reply(id).is_some()).then(|| (uri.clone(), a))
        })
    }

    fn author(&self, ws: &Workspace) -> Value {
        // A broken config file was reported at startup; write as git's identity meanwhile.
        self.author.clone().unwrap_or_else(|| default_author(&ws.root).unwrap_or_else(|_| git_author(&ws.root)))
    }

    fn write_event(
        &self,
        a: &Analysis,
        annotation: &str,
        kind: &str,
        fields: Map<String, Value>,
    ) -> Result<(), Failure> {
        let result = ops::append_event(&a.ws, &a.index, annotation, kind, fields, &self.author(&a.ws));
        self.invalidate();
        result.map(|_| ()).map_err(io_failure)
    }

    /// The AnnotationView of `id` after reloading `uri` (§6.6.1).
    fn view_of(&self, uri: &Url, id: &str) -> Result<Value, Failure> {
        let a = self.analyze(uri).ok_or((NO_WORKSPACE, "no annox workspace".to_owned()))?;
        views::view_by_id(&a, id, self.encoding).ok_or((UNKNOWN_ANNOTATION, format!("unknown annotation {id}")))
    }

    /// Sends a `WorkspaceEdit` replacing `[start, end)` of `uri` with `new_text`,
    /// and parks `work` until the client answers.
    fn apply_edit(
        &mut self,
        command: RequestId,
        uri: Url,
        edits: Vec<(usize, usize, String)>,
        work: Work,
        respond_view: bool,
    ) {
        let Some(a) = self.analyze(&uri) else {
            return self.reply(command, fail(NO_WORKSPACE, "no annox workspace"));
        };
        // Refuse before the client edits the file, not when the event that
        // records the edit can't be written.
        if let Err(e) = a.ws.check_format() {
            return self.reply(command, Err(io_failure(e)));
        }
        let crlf = self.open.get(&uri).is_some_and(|d| d.crlf);
        let lines = LineIndex::new(&a.text, self.encoding);
        // Apply back to front to compute the resulting version.
        let mut sorted = edits.clone();
        sorted.sort_by_key(|(s, _, _)| std::cmp::Reverse(*s));
        let mut result = a.text.clone();
        for (s, e, t) in &sorted {
            result = result.splice(*s, *e, t);
        }
        let text_edits = edits
            .into_iter()
            .map(|(s, e, t)| TextEdit {
                range: lines.range(s, e),
                new_text: if crlf { t.replace('\n', "\r\n") } else { t },
            })
            .collect();
        let edit = WorkspaceEdit { changes: Some(HashMap::from([(uri.clone(), text_edits)])), ..Default::default() };
        self.next_id += 1;
        let request_id = RequestId::from(format!("annox-apply-{}", self.next_id));
        let mut spans: Vec<(usize, usize, usize)> =
            sorted.iter().map(|(s, e, t)| (*s, *e, t.chars().count())).collect();
        spans.reverse();
        let carried =
            suggestion::carry_comments(&a.text, &result, &a.rel, &spans, a.items.iter().map(|i| (&i.id, &i.state)));
        let pending = Pending { command, uri, applied_version: result.version, carried, work, respond_view };
        self.pending.insert(request_id.clone(), pending);
        let label = match &self.pending[&request_id].work {
            Work::Accept { .. } => "annox: accept suggestion",
            Work::AcceptAll { .. } => "annox: accept suggestions",
            Work::Revert { .. } => "annox: revert suggestion",
        };
        let params = ApplyWorkspaceEditParams { label: Some(label.into()), edit };
        self.send(Request::new(request_id, ApplyWorkspaceEdit::METHOD.into(), params));
    }

    // Pushing state: diagnostics (§6.5.1) and annox/didChangeAnnotations (§6.6.3).

    fn refresh_all(&mut self) {
        if self.refresh_hints && !self.open.is_empty() {
            self.next_id += 1;
            let id = RequestId::from(format!("annox-hints-{}", self.next_id));
            self.send(Request::new(id, lsp_types::request::InlayHintRefreshRequest::METHOD.into(), ()));
        }
        for uri in self.open.keys() {
            self.refresh(uri);
        }
        // Anything new on disk may need pushing to a hub (§7.6).
        for tx in self.replicas.values().flatten() {
            let _ = tx.send(ToReplica::Scan);
        }
    }

    fn refresh(&self, uri: &Url) {
        if self.diagnostics == DiagnosticMode::Off && !self.annox_client {
            return;
        }
        let a = self.analyze(uri);
        if self.diagnostics != DiagnosticMode::Off {
            let diagnostics = a.as_ref().map(|a| self.diagnostics_for(a)).unwrap_or_default();
            self.send_diagnostics(uri.clone(), diagnostics);
        }
        if self.annox_client {
            if let (Some(a), Some(doc)) = (a, self.open.get(uri)) {
                let params = json!({
                    "textDocument": { "uri": uri },
                    "annotations": views::views(&a, self.encoding, doc.include_closed, doc.include_deleted),
                    "document": views::document_info(&a),
                });
                self.send(Notification::new("annox/didChangeAnnotations".into(), params));
            }
        }
    }

    fn log(&self, message: String) {
        self.send(Notification::new("window/logMessage".into(), json!({ "type": 3, "message": message })));
    }

    fn warn(&self, message: String) {
        self.send(Notification::new("window/logMessage".into(), json!({ "type": 2, "message": message })));
    }

    fn on_rename(&mut self, p: RenameFilesParams) {
        for file in p.files {
            let (Ok(old), Ok(new)) = (Url::parse(&file.old_uri), Url::parse(&file.new_uri)) else { continue };
            let (Ok(old_path), Ok(new_path)) = (old.to_file_path(), new.to_file_path()) else { continue };
            let Some(ws) = Workspace::find(&new_path) else { continue };
            let (Some(from), Some(to)) = (ws.relative(&old_path), ws.relative(&new_path)) else { continue };
            let _ = ops::move_document(&ws, &Index::read(&ws), &from, &to, &self.author(&ws));
            self.invalidate();
        }
        self.refresh_all();
    }
}

/// Names, sizes, and modification times of the event files under `root`, and
/// of its read state (§5.13).
pub(crate) fn fingerprint(root: &Path) -> Vec<(String, u64, std::time::SystemTime)> {
    let mut out = Vec::new();
    let read_file = root.join(read::READ_FILE);
    if let Ok(meta) = std::fs::metadata(&read_file) {
        out.push((read_file.display().to_string(), meta.len(), meta.modified().unwrap_or(std::time::UNIX_EPOCH)));
    }
    let mut stack = vec![root.join(".annox/docs"), root.join(".annox/local/docs"), root.join(".annox/synced/docs")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                out.push((entry.path().display().to_string(), meta.len(), modified));
            }
        }
    }
    out.sort();
    out
}

/// Document paths from event history can come from other authors. Keep the
/// original URI for open buffers, but check where the file actually leads.
fn workspace_file(ws: &Workspace, canonical_root: &Path, path: &str) -> Option<PathBuf> {
    if !Path::new(path).components().all(|c| matches!(c, std::path::Component::Normal(_))) {
        return None;
    }
    let file = ws.root.join(path);
    (file.canonicalize().ok()?.starts_with(canonical_root) && file.is_file()).then_some(file)
}

fn parse<T: serde::de::DeserializeOwned>(params: Value) -> Result<T, Failure> {
    serde_json::from_value(params).map_err(|e| (INVALID_PARAMS, e.to_string()))
}
