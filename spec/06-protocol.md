# 6. Protocol

The annox protocol lets editors hand the logic of §2–§5 to a shared **annox server**, so an editor plugin only has to provide the user interface. The server is a language server (LSP 3.17 or later) that also implements a set of `annox/*` extension methods:

- **Any LSP editor, with no plugin,** gets basic support through standard LSP features: annotations show as diagnostics with threads on hover, and suggestions can be accepted and threads resolved through code actions (§6.5).
- **An annox-aware plugin** uses the extension methods (§6.6) to add what LSP has no UI for: writing comments and replies, a thread view, suggestions, and conflict resolution.

The protocol is optional. Every tool can instead work on the files directly (§5). The key words MUST, MUST NOT, SHOULD, SHOULD NOT, and MAY are to be interpreted as described in RFC 2119.

## 6.1 Transport

The transport is exactly LSP's: JSON-RPC 2.0 messages with `Content-Length` header framing, normally over the server's stdio. A server implementation SHOULD be startable as a command, e.g. `annox lsp`, so editors can configure it like any other language server. It runs alongside the language servers for a file's language.

## 6.2 Lifecycle and capabilities

The server follows LSP's lifecycle: `initialize`, `initialized`, `shutdown`, `exit`.

An annox-aware client declares itself in `initialize` under `capabilities.experimental.annox`:

```json
"capabilities": {
  "experimental": {
    "annox": { "version": "0.2" }
  }
}
```

The server answers under `capabilities.experimental.annox` in its `InitializeResult`, with the spec version it implements. A client that doesn't declare `annox` is a **plain LSP client** and gets only the features in §6.5.

`initializationOptions.annox` MAY contain:

| Option | Type | Meaning |
|---|---|---|
| `author` | Author (§2.1) | The identity for events written in this session. If absent, the server uses its configured identity or the git default (§2.7). |
| `diagnostics` | string or boolean | Diagnostic mode (§6.5.1). The server defaults to `"full"`. Clients MAY request `"compact"` for shorter messages or `"off"` to disable diagnostics. For compatibility, `true` means `"full"` and `false` means `"off"`. |
| `inlayHints` | boolean | Whether to provide inlay hints (§6.5.4). Defaults to `true` for plain clients and `false` for annox-aware clients. |
| `unread` | boolean | Whether to track what the session's author has read (§5.13). The default is `true`. If `false`, the server writes no read state and removes the author's entry when a document is opened, every view's `unread` is `false`, `annox/unread` returns no documents, and `annox/markRead` marks nothing. |

**Workspaces.** For each workspace folder, and for each opened document outside one, the server finds the annox workspace (§5.1). Documents outside any annox workspace have no annotations. The server creates a workspace (§5.3) only when asked to write the first annotation, and it SHOULD confirm this with the user through `window/showMessageRequest`.

## 6.3 Positions

LSP positions are `(line, character)` pairs, with `character` counted in the position encoding negotiated through `general.positionEncodings`. The server MUST support `utf-16`, and SHOULD support `utf-8` and `utf-32`. It converts positions to and from code-point offsets in normalized text (§3.2, §3.3). This works because LSP's line breaks (`\n`, `\r\n`, `\r`) are exactly the ones §3.2 normalizes.

All ranges on the wire are LSP `Range`s. Offsets appear only inside stored anchors.

## 6.4 Documents and changes

- **Open documents.** The server tracks open documents through `textDocument/didOpen`, `didChange`, and `didClose`, the same as any language server. For an open document, *D* (§3.7) is the normalized buffer content, even when it isn't saved (§4.3.2). The server re-resolves annotations as the buffer changes. It SHOULD debounce this, and SHOULD cache what it read from storage until storage changes, rather than re-reading it on every edit.
- **Closed documents** are read from disk when needed.
- **Storage changes.** The server MUST notice changes to `.annox/` made by others, such as `git pull` or another tool. It registers for `workspace/didChangeWatchedFiles` on `.annox/**` if the client supports that, and otherwise watches the files itself. Client watchers can miss changes (VS Code's misses everything in folders created together with their parent), so a server relying on one SHOULD also check storage periodically. It reloads the affected documents and pushes updates (§6.6.3).
- **Sync.** If the workspace names a sync hub (§7.2), the server SHOULD act as a replica (§7) whenever credentials are configured, and push updates for events arriving from the hub like any other storage change.
- **Renames.** On `workspace/didRenameFiles`, the server writes `move` events and moves folders as described in §5.6. It SHOULD register for file-operation notifications to receive these.
- **Anchor rewrites** (§3.8) are done by the server only for documents that are saved, so anchors never refer to buffer content that may be thrown away.

## 6.5 Standard LSP features

These use standard LSP methods. Which ones are visible depends on the client and its settings. Annox-aware clients MAY use them too.

### 6.5.1 Diagnostics

Unless disabled, the server publishes a diagnostic for every open root annotation of a document (`textDocument/publishDiagnostics`). The table describes full mode.

| Annotation | Range | Severity | Message |
|---|---|---|---|
| Comment | resolved range | Hint | first line of the body, or its tags, or "Highlight" |
| Suggestion, applicable | resolved range | Information | `Suggestion: "<quote>" → "<replacement>"` |
| Suggestion, stale but located (step 4 or 6) | resolved range | Information | the above, prefixed with "Stale" |
| Conflicted annotation | resolved range | Warning | the above, prefixed with "Conflict" |
| Orphaned annotation(s), including orphaned suggestions | start of the document | Warning | "N annotations could not be located" |
| Orphaned annotation with a suggested location (§3.7.4) | suggested range | Hint | "Orphaned \<kind\> may belong here: " followed by the above |

Compact mode changes only the message. Show the author and a one-line preview of the first nonempty comment line. For suggestions, include the kind and fall back to a replacement preview or a deletion marker when there is no comment. Preserve stale, conflict and orphan warnings. The full thread and diff remain available on hover in all modes.

`source` is `"annox"`, `code` is the annotation kind, and `data` holds `{ "annotation": <id> }`, plus `"suggested": true` for a suggested location. Resolved threads and closed suggestions are not published.

### 6.5.2 Hover

Hovering over an annotated range returns the thread as Markdown: the root's author, time, and body, then each reply, each with its reactions (§2.5.7). For suggestions, the proposed change comes first, with who approved it (§4.4.2). Where ranges overlap, every thread at the position is returned. Like diagnostics, hover covers only open annotations: resolved threads and closed suggestions are not shown. An orphaned annotation with a suggested location (§3.7.4) is shown when hovering over that location, marked as orphaned.

The server SHOULD show the tags, the assignees, the number of linked threads and the number of visible replies when present. A suggestion preview SHOULD use a fenced Markdown diff of the original quote and proposed replacement. For stale suggestions with a resolved range, the server SHOULD also show the current text separately.

### 6.5.3 Code actions and commands

For a range that intersects annotations, `textDocument/codeAction` offers the applicable actions as commands, handled through `workspace/executeCommand`:

| Command | Arguments | Offered when |
|---|---|---|
| `annox.lsp.highlight` | `{ textDocument, range, version }` | nonempty selection in an open document in an annox workspace |
| `annox.lsp.approve` | `{ annotation }` | open, applicable suggestion without the session author's approval |
| `annox.lsp.removeApproval` | `{ annotation }` | open suggestion with the session author's approval, including an earlier version |
| `annox.lsp.accept` | `{ annotation }` | open, applicable suggestion |
| `annox.lsp.reject` | `{ annotation }` | open suggestion |
| `annox.lsp.resolve` | `{ annotation }` | open comment thread |
| `annox.lsp.reopen` | `{ annotation }` | resolved thread, or rejected or withdrawn suggestion |
| `annox.lsp.reattachSuggested` | `{ annotation }` | open orphaned comment, at its suggested location: re-attaches it there (§3.8) |

The `annox.lsp.` prefix is reserved for server commands. Editor extensions MUST keep their own command IDs outside this namespace. The server lists these commands in `executeCommandProvider`. `annox.lsp.accept` follows §6.6.2.

`annox.lsp.highlight` creates a comment without a body. Its argument carries a TextDocumentIdentifier, an LSP Range and the normalized text version (§3.4) at the time the action was offered. The server MUST reject the command if the document has changed or closed. The approval commands add or remove the session author's 👍 (§4.4.2) without applying the edit or changing the suggestion's status.

LSP has no standard way to ask the user for free text, so writing comments, replies, suggestions, and conflict resolutions requires an annox-aware client.

### 6.5.4 Inlay hints

When enabled, the server advertises `inlayHintProvider` and answers `textDocument/inlayHint` with counts at the ends of located, open annotations in the requested range. Annotations ending at the same position share one hint. Count comments (including visible replies), bodyless highlights and suggestions separately. The tooltip shows the corresponding threads as Markdown (§6.5.2). When annotations change, the server MAY request `workspace/inlayHint/refresh` if the client advertises refresh support.

### 6.5.5 Workspace symbols

The server advertises `workspaceSymbolProvider` and answers `workspace/symbol` with a navigable symbol for each matching open root annotation with a resolved range. Search spans the known workspaces (§6.2), including documents that are not open. Link pickers pass an optional `annoxDocument: { uri }` parameter to restrict results to that document’s annox workspace. A document outside any workspace yields no matches. Use the buffer text for open documents and saved text otherwise. The symbol name includes the kind, author and a summary, and its `data` is `{ annotation: Id }`, so an annox-aware client can offer the symbols as link targets (§2.5.8). An empty query matches all entries. A nonempty query matches case-insensitively against the name, document path, quoted text or proposed replacement.

## 6.6 Extension methods

### 6.6.1 Wire types

**AnnotationView** is the derived annotation (§2.5.6) without `target`, with `conflicts` expanded as described below, and with how it resolves in the current document added:

```json
{
  "id": "0192f0c4-…",
  "kind": "suggestion",
  "author": { "id": "mailto:ada@example.org", "name": "Ada Lovelace" },
  "created": "2026-09-28T14:33:00Z",
  "body": null,
  "editedBy": null,
  "tags": [],
  "links": [],
  "linkedFrom": [],
  "assignees": [],
  "status": "open",
  "edit": { "replacement": "we show that" },
  "retargetedBy": null,
  "approvals": [],
  "deleted": false,
  "reactions": {},
  "resolution": {
    "state": "relocated",
    "step": 3,
    "range": { "start": { "line": 1, "character": 23 }, "end": { "line": 1, "character": 36 } }
  },
  "applicable": true,
  "local": false,
  "unread": false,
  "ownReactions": [],
  "conflicts": {},
  "replies": []
}
```

- `target` is omitted. Clients work with `resolution.range`.
- `resolution.range` is absent when the annotation is orphaned.
- `resolution.suggested` is optional and present only for an open orphaned annotation for which the server has a suggested location (§3.7.4): `{ "range": <Range>, "score": <number> }`. `score`, between 0 and 1, says how much of the quote was found there; how it's computed is up to the server. Clients MUST NOT treat it as resolved. They MAY offer it, and on confirmation re-attach (`annox/reattach`) or re-target (`annox/retarget`) the annotation there.
- `applicable` is present only for open suggestions (§4.2).
- `local` is true for local-only annotations (§5.11).
- `unread` is true if the annotation has events the session's author hasn't read (§5.13). It covers only the annotation itself: a thread is unread if its root or any reply is.
- `linkedFrom` lists the comments and suggestions, other than deleted ones, whose `links` contain this one (§2.5.8), sorted, so that a client can show a link on both threads without reading the whole workspace. `annox/related` returns the threads themselves.
- `ownReactions` lists the reactions of the session's author (§2.5.7), so a client can show which are theirs and offer to remove them without knowing the identity the server writes as.
- `replies` holds the thread's reply AnnotationViews, in the order of §2.5.5. Replies have no `resolution`.
- `conflicts` maps each conflicted field to a list of **ConflictEntry** objects (the competing events, with their values), instead of the bare event ids used in §2.5.6, so the client can show them:

```json
"conflicts": {
  "body": [
    { "event": "0192f0d1-…", "author": { "…": "…" }, "time": "…", "value": "Is this bound tight?" },
    { "event": "0192f0e2-…", "author": { "…": "…" }, "time": "…", "value": "Tight — see Lemma 4." }
  ]
}
```

A ConflictEntry is `{ event, author, time, value }`. For a delete conflict (§2.5.3), `value` is the event's type (`"delete"`, `"edit"`, …). A document-level conflict (a conflicted `path`, §5.5.1) is reported in `DocumentInfo` (§6.6.2).

### 6.6.2 Requests (client → server)

Every request that changes something writes the corresponding events (§2.4), then pushes the new state (§6.6.3). It returns the affected AnnotationView.

| Method | Params | Effect |
|---|---|---|
| `annox/annotations` | `{ textDocument, includeClosed?: boolean, includeDeleted?: boolean }` | Returns `{ annotations: AnnotationView[], document: DocumentInfo }`. It changes nothing. |
| `annox/annotationsAt` | `{ textDocument, range, includeDeleted?: boolean }` | Returns `{ annotations: AnnotationView[] }`: every root annotation whose text overlaps `range`, or contains it when `range` is empty, closed ones included (§4.4.1). Empty text, such as an accepted deletion's, counts when it is inside `range` or at either end of it. Each comes with `quote`, the text it was made on, and `at`, the Range of its text now. Closed ones have no `resolution`, since they aren't resolved (§4.4.1); `at` takes its place. An accepted suggestion's text is its replacement, located by resolving its anchor with `replacement` as the quote. Annotations whose text isn't found are left out. Changes nothing, and doesn't change what `annox/didChangeAnnotations` pushes. |
| `annox/create` | `{ textDocument, kind: "comment" \| "suggestion", range, body?, tags?: string[], links?: Id[], assignees?: string[], replacement?, local?: boolean }` | `create` event. The anchor is computed from the buffer (§3.6). For a suggestion, `replacement` is required. `assignees` are author ids, written as the people declared with them (§5.3.2). With `local: true`, the annotation is local-only (§5.11). Fails with `UndeclaredTag` if a tag isn't declared (§5.3.1), with `UndeclaredPerson` if an assignee isn't (§5.3.2), and with `UnknownAnnotation` or `InvalidOperation` if a link's target isn't a known comment or suggestion. A shared create with a local target fails with `InvalidOperation` (§5.11). |
| `annox/reply` | `{ parent, body, local?: boolean }` | `create` of a reply. It is local if `local` is true or the parent is local (§5.11). |
| `annox/publish` | `{ annotations: Id[], textDocument?, returnRequired?: boolean }` | Publishes local annotations and their local replies (§5.11) and returns the published AnnotationViews. With `textDocument`, all ids must belong to its workspace and may be in closed files. If link history names other drafts, the server publishes nothing and returns `InvalidOperation` unless `returnRequired` is true (see below). |
| `annox/edit` | `{ annotation, body }` | `edit` event. |
| `annox/setStatus` | `{ annotation, status }` | `status` event. Not for `accepted`: use `annox/accept`. |
| `annox/accept` | `{ annotation }` | Applies the suggestion (below). |
| `annox/acceptAll` | `{ annotations: Id[], confirmed?: boolean }` | Bulk accept (below). Returns `{ results: ({ annotation, accepted: true } \| { annotation, error })[] }`. |
| `annox/revert` | `{ annotation, accept?: boolean, body? }` | Reverts an accepted suggestion (§4.3.4): creates a suggestion with `reverts` set, or uses the open one that already reverts it (ignoring `body`), and returns it. With `accept: true`, then applies it as below. Fails with `InvalidOperation` if it's already reverted, and with `StaleSuggestion` if the applied text isn't found (§4.3.3). |
| `annox/retarget` | `{ annotation, range, replacement }` | `retarget` event (§4.2.1). |
| `annox/reattach` | `{ annotation, range }` | A user-confirmed location for an orphaned comment (§3.7.4): `reanchor` event. Suggestions use `annox/retarget` instead. |
| `annox/delete`, `annox/restore` | `{ annotation }` | `delete` or `restore` event. |
| `annox/react` | `{ annotation, reaction, removed?: boolean }` | `react` event (§2.4) by the session's author, on any kind of annotation. With `removed: true`, removes the reaction. Writes nothing if the session's author already has that reaction, or with `removed`, doesn't have it. Approving a suggestion is `reaction: "👍"` (§4.4.2). |
| `annox/tag` | `{ annotation, tag, removed?: boolean }` | `tag` event (§2.4) on a comment or suggestion. With `removed: true`, removes the tag. Writes nothing if the tag is already present, or with `removed`, absent. Adding fails with `UndeclaredTag` if the tag isn't declared (§5.3.1). |
| `annox/assign` | `{ annotation, assignee: string, removed?: boolean }` | `assign` event (§2.4) on a comment or suggestion, for the person whose author id is `assignee`, written as their declaration (§5.3.2). With `removed: true`, unassigns them. Writes nothing if they're already assigned, or with `removed`, not assigned. Assigning fails with `UndeclaredPerson` if no person with that id is declared. |
| `annox/link` | `{ annotation, target, removed?: boolean }` | `link` event (§2.4) on `annotation`, linking it to `target`, both comments or suggestions. If only `target` is local, the server writes the link on `target` instead (§5.11). Writes nothing if they're already linked. With `removed: true`, unlinks them: a `link` with `removed` on each of the two whose `links` contains the other, and nothing if neither does. Fails with `UnknownAnnotation` if `target` isn't known, and with `InvalidOperation` if either is a reply or `target` is `annotation`. |
| `annox/related` | `{ annotation }` | Returns `{ annotations: { id, textDocument?: { uri }, annotation?: AnnotationView }[] }`: the threads linked to `annotation` in either direction (§2.5.8), sorted by id, including deleted threads even when only the deleted thread holds the link. `textDocument` and `annotation` are absent for a thread that is unknown, not a comment or suggestion, or whose document cannot be verified as a file inside the workspace. The client shows it as unavailable. Changes nothing. |
| `annox/tags` | `{ textDocument }` | Returns `{ declared: { [tag]: { description? } }, used: { [tag]: number } }` for the workspace of `textDocument`: the declared tags (§5.3.1), and how many comments and suggestions, other than deleted ones, have each tag, declared or not. Changes nothing. |
| `annox/declareTag` | `{ textDocument, tag, description?: string, removed?: boolean }` | Declares `tag` in the workspace of `textDocument`, or with `removed: true` removes its declaration, by rewriting `annox.json` (§5.3.1). Fails with `InvalidParams` if `tag` isn't a tag (§2.4). Returns what `annox/tags` returns. It writes no events. |
| `annox/people` | `{ textDocument }` | Returns `{ declared: { [handle]: Author }, assigned: { [id]: number }, author: Author }` for the workspace of `textDocument`: the declared people (§5.3.2), how many open comments and suggestions, other than deleted ones, are assigned to each author id, declared or not, and the session's author, so that a client can offer to assign the user or show what is assigned to them. Changes nothing. |
| `annox/declarePerson` | `{ textDocument, handle, id?: string, name?: string, removed?: boolean }` | Declares the person `{ id, name }` under `handle` in the workspace of `textDocument`, or with `removed: true` removes the declaration of `handle`, by rewriting `annox.json` (§5.3.2). Without `id`, it declares the session's author, with their name unless `name` is given. Declaring an id that has another handle moves it to `handle`. Fails with `InvalidParams` if `handle` isn't a handle. Returns what `annox/people` returns. It writes no events. |
| `annox/resolveConflict` | `{ annotation, field, value, revert?: boolean }` | Writes the resolving event described in §2.5.4, with `after` covering all competing heads. `value` has the type of the field. For a status conflict involving `accepted`, `revert: true` asks the server to revert the edit (§4.3.3), applied as below. |
| `annox/moveDocument` | `{ from: DocumentUri, to: DocumentUri }` | Re-attaches a missing document (§5.7.3): `move` events for the documents at `from`. |
| `annox/history` | `{ annotation }` | Returns the events of the annotation's thread (its root's and every reply's, also when `annotation` is a reply) in the order of §2.5.5, for history views. Changes nothing. |
| `annox/commit` | `{ textDocument, message?: string, dryRun?: boolean }` | Optional: a Server that doesn't implement it fails with MethodNotFound. Commits the files under `.annox/` that version control doesn't ignore (§5.10) in the workspace of `textDocument`, and nothing else, with `message` or a summary the server writes. Returns `{ commit: string \| null, files: number, documents: { [path]: { comments, suggestions, replies, updates } }, message: string \| null }`: the new commit, or null if there was nothing to commit or `dryRun` is true; how many files it committed or would commit; how many of their events create each kind of annotation or update one, by document path; and the message. It writes no events. |
| `annox/markRead` | `{ annotations?: Id[], all?: boolean }` | Marks the threads of `annotations` (a reply's marks its thread), or with `all` every thread in the server's workspaces, read for the session's author (§5.13). Returns `{ annotations: Id[] }`, the annotations marked. It writes no events. |
| `annox/unread` | `{}` | Returns `{ documents: { textDocument: { uri }, annotations: AnnotationView[] }[] }`: the unread threads (§5.13) of every document in the server's workspaces, open or not, including closed threads but not deleted ones. Changes nothing. |
| `annox/setPresence` | `{ textDocument?, selection?: Range }` (notification) | The user's current document and cursor, forwarded to the sync hub as presence (§7.8). Clients send it as the focus or cursor changes, and not at all if the user turned presence off. LSP has no cursor notifications, so plain LSP clients share no presence. |

**Publishing linked drafts.** With `returnRequired: true`, a blocked publication returns `{ required: { path: string, annotation: AnnotationView }[] }`. Each additional draft appears once with its workspace-relative path. Follow outgoing references in the entire history, including removed links, until no further local drafts are needed. Local replies travel with their threads. The client MUST show the additional drafts and get explicit confirmation before retrying with their ids added to the selection. The server checks the new request against current storage. If no additional drafts are needed, the original request publishes immediately.

The session's author is also the reader whose read state `unread`, `annox/markRead`, and `annox/unread` use (§5.13).

`DocumentInfo` is `{ documents: Id[], conflicts: { path?: ConflictEntry[] }, duplicates: boolean }`, covering the document records at the path (§5.7.1). The `value` of a path ConflictEntry is the competing path.

**Applying edits.** For `annox/accept`, `annox/revert` with `accept`, and `annox/resolveConflict` with `revert`, the server:

1. resolves the suggestion against the current buffer, and fails with `StaleSuggestion` if it is stale;
2. sends `workspace/applyEdit` with a `WorkspaceEdit` that replaces the resolved range;
3. only if the client reports `applied: true`, writes the `status` event, with `appliedVersion` set to the version of the buffer after the edit (§4.3.2).

The client applies the edit to its buffer, so the user can undo it and save as usual. If the edit isn't applied, no `status` event is written. For `annox/revert`, the new suggestion was already created, so it stays open.

**Bulk accept.** `annox/acceptAll` follows the rule in §4.3 for accepting several suggestions without showing each one. The server goes through `annotations` in the order given. It skips a suggestion, with an error in its result, if it is stale (`StaleSuggestion`), if it resolves only by step 3 or 5 and `confirmed` isn't true (`NeedsReview`), or if its range overlaps one already chosen in this batch (`Overlap`). A client sets `confirmed` only after telling the user that the batch includes such suggestions and the user agreeing, for example with a single prompt for the whole batch (§4.3). It then sends **one** `workspace/applyEdit` with all the chosen replacements, so a single undo reverts the whole batch. Only if that edit is applied does it write a `status` event for each chosen suggestion, all with the same `appliedVersion`.

### 6.6.3 Notifications (server → client)

| Method | Params |
|---|---|
| `annox/didChangeAnnotations` | `{ textDocument, annotations: AnnotationView[], document: DocumentInfo }` |
| `annox/didChangePresence` | `{ peers: { author, textDocument?: { uri }, range?: Range }[] }`: others' presence from the sync hub (§7.8), mapped onto this copy of the workspace. Sent whenever it changes. |

The server sends `annox/didChangeAnnotations` for an open document whenever its annotations or their resolution change, for whatever reason: a request, an edit to the buffer, a change in storage, or a rename. It carries the full current list for the document, so clients just replace their state. Closed threads and deleted annotations are included only if the client asked for them in its most recent `annox/annotations` request for that document.

### 6.6.4 Errors

Failed requests use JSON-RPC errors with these codes. They are outside the ranges reserved by JSON-RPC and LSP.

| Code | Name | Meaning |
|---|---|---|
| 1001 | `UnknownAnnotation` | No such annotation in this workspace. |
| 1002 | `StaleSuggestion` | The suggestion can't be applied (§4.2), or, for `annox/revert`, its applied text can't be found (§4.3.3). |
| 1003 | `InvalidOperation` | The operation doesn't apply to this annotation, e.g. `retarget` on a comment or `reply` to a reply. |
| 1004 | `NotConflicted` | `resolveConflict` on a field that isn't conflicted. |
| 1005 | `NoWorkspace` | The document isn't in an annox workspace, and the user declined to create one. |
| 1006 | `UnsupportedFormat` | The workspace's `format` isn't supported (§5.3). |
| 1007 | `EditNotApplied` | The client declined or failed the `workspace/applyEdit`. |
| 1008 | `NeedsReview` | In a bulk accept: the suggestion resolves only by step 3 or 5 and must be accepted individually (§4.3). |
| 1009 | `Overlap` | In a bulk accept: the suggestion's range overlaps one already chosen in the same batch. |
| 1010 | `UndeclaredTag` | The tag isn't declared in the workspace (§5.3.1). Clients SHOULD offer to declare it with `annox/declareTag` and try again. |
| 1011 | `UndeclaredPerson` | The assignee isn't declared in the workspace (§5.3.2). Clients SHOULD offer to declare them with `annox/declarePerson` and try again. |

## 6.7 Conformance

- A **Server** MUST implement §6.1–§6.6 and meet the Client semantics of §1.5 for everything it writes. Its core MUST pass all test vectors.
- An annox-aware editor plugin that exposes every Client action (§1.5) through the extension methods conforms as a **Client** when used with a conforming Server.
- A plain LSP client used with a Server can use the standard features of §6.5. That doesn't amount to a Client, and it doesn't fully meet the Viewer requirements either, because conflicts are only flagged, not shown in detail.
