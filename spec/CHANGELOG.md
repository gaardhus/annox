# Changelog

## Unreleased

- **Data model (§2.4, §2.5.9), storage (§5.3.2, §5.13), protocol (§6.6).** Threads can be assigned to people. An `assign` event assigns a comment or suggestion to an Author, and with `removed` unassigns them, and a `create` may start with `assignees`. Assignees merge like tags and never conflict. An assignment makes the thread unread for the assignee only, and doesn't cause delete conflicts. People are declared in `annox.json` under handles, and clients offer to declare one before assigning them. AnnotationViews gain `assignees`, and new requests `annox/assign`, `annox/people` and `annox/declarePerson` change and list them, with a new `UndeclaredPerson` error (D60, D61).
- **Storage (§5.11), protocol (§6.6.2).** `annox/publish` accepts a workspace document and can return the additional drafts required for publication, including drafts in closed files. Clients can offer to publish them together with explicit confirmation (D59).
- **Data model (§2.4, §2.5.8), storage (§5.11), protocol (§6.6).** Links between threads. A `link` event relates a comment or suggestion to another, and with `removed` takes the link away. A `create` may start with `links`. A link is undirected: it is stored on one thread and both show it. A link between a shared thread and a local draft is stored on the draft, and publishing a draft is refused while its link history names another draft that isn't published with it. Links merge like tags, never conflict, and don't make threads unread or cause delete conflicts. AnnotationViews gain `links` and `linkedFrom`, and `annox/link` and `annox/related` change and list them, deleted threads included. Workspace symbols name their annotation in `data` and accept `annoxDocument` to limit link targets to one workspace (D58). Related threads whose files cannot be verified as inside the workspace are shown as unavailable.
- **Data model (§2.4, §2.5.8), storage (§5.3.1, §5.13), protocol (§6.6).** Tags replace `label`. A comment or suggestion has a set of `tags`, changed by `tag` events, and a `create` may start with some. Each tag merges: present if any concurrent head adds it, and never a conflict. Tags are declared in `annox.json`, and clients offer to declare one before using it. Tags don't make threads unread or cause delete conflicts. AnnotationViews gain `tags`, and new requests `annox/tag`, `annox/tags` and `annox/declareTag` change and list them, with a new `UndeclaredTag` error (D56, D57).

## 0.2 — annox v0.19.0

### Compatibility with 0.1

Update clients that invoke server commands by ID and advertise `0.2` in the LSP handshake once they implement this draft. Older readers can still open existing workspaces (storage format 1). They ignore `react` events and may report an edited quote as orphaned where a 0.2 reader can relocate it.

### Changes

- **Protocol (§6.5.3, D55).** All server command IDs now start with `annox.lsp.`. Clients that hardcode IDs must update them. For example, `annox.accept` becomes `annox.lsp.accept`.
- **Protocol (§6.2, §6.5).** Plain LSP clients can show inlay counts, navigate open annotations through workspace symbols, highlight selections and add or remove suggestion approvals. Hover includes labels, reply counts and the current text of stale suggestions. The `inlayHints` option controls the hint provider. Diagnostics support `full`, `compact` and `off` alongside the existing booleans.
- **Storage (§5.13).** Read state that is damaged keeps its readable entries and is copied aside before it's replaced, instead of counting as empty. An incompatible change to the file gets a new name rather than a new `version`, so any other `version` is damage (D53).
- **Storage (§5.13).** Writers of read state should hold a lock while they re-read, merge and replace the file, since merging alone doesn't stop two writers from losing each other's marks.
- **Data model (§2.4, §2.5.7), suggestions (§4.4.2), protocol (§6.6).** A new `react` event adds or removes an author's emoji reaction on any annotation, and the derived state gains `reactions`. A `👍` on a suggestion is an approval: suggestions gain `approvals`, each marked `stale` if the suggestion was re-targeted since. Reactions never conflict, don't cause delete conflicts, and don't make threads unread. `annox/react` writes them, AnnotationViews list the session author's `ownReactions`, and hover shows reactions and approvals (D51).
- **Storage (§5.13), protocol (§6.6).** Optional read state: `.annox/local/read.json` records, per reader, the heads of each annotation they've seen, so tools can show what others changed since. It is local, never an event, and kept per author id so a person and their agents don't share it. AnnotationViews gain `unread`, and `annox/markRead` and `annox/unread` mark threads read and list unread threads across the workspace (D50). The `unread` initialization option turns tracking off for a session.
- **Data model (§2.4, §2.5.6), conformance (§1.5).** The derived state of every annotation has `editedBy`, `{ author, time }` from the `edit` that wrote its current body, or `null`. Viewers and Clients must mark edited annotations, and name the editor when it isn't the author. Anyone may still edit any annotation (D49).
- **Protocol (§6.6.2), suggestions (§4.4.1).** `annox/annotationsAt` returns every annotation on a range, closed ones included, with the text each was made on and where its text is now. An accepted suggestion is found by its replacement.
- **Anchoring (§3.7.2), suggestions (§4.2, §4.3.5).** A new step 6 finds a quote whose text was edited between its unchanged prefix and suffix, and orphaned is now step 7. Suggestions found by step 6 are stale. Accepting a suggestion re-anchors the open comments whose text it changed (D47).
- **Data model (§2.4), suggestions (§4.3.4), protocol (§6.6.2).** An accepted suggestion is undone by a new suggestion that restores its original text, found with the applied-text search. Its `create` event carries an optional `reverts` id linking it to the original. `annox/revert` creates it, or reuses an open one, and with `accept` applies it. It refuses a suggestion that's already reverted.
- **Protocol (§6), order (§2.5.5).** `annox/history` returns the events of the whole thread, replies included, interleaved by id. §2.5.5 defines that interleaving.
- **Protocol (§6.5, §6.6.1).** An orphaned annotation's view may carry `resolution.suggested`, a suggested location (§3.7.4) with a score. The server marks it with a Hint diagnostic, shows the thread on hover there, and offers `annox.lsp.reattachSuggested` there for comments (D48).
- **Protocol (§6.6.2).** An optional `annox/commit` request commits the workspace's uncommitted annotation files to version control, or with `dryRun` reports what it would commit.

## 0.1 — 2026-09-29

The first complete draft. The reasons behind each design choice are recorded as D1–D45 in [decisions.md](decisions.md).

### What 0.1 specifies

- **Data model (§2).** Annotations are append-only event logs. Events record their causal parents (`after`), so concurrent changes, for example from two git branches, are detected per field and shown as conflicts instead of being lost. The kinds are comment (with highlights as comments without a body), suggestion, and reply, in flat threads. Authors are identified without authentication, defaulting to the git identity.
- **Anchoring (§3).** Offsets count code points over normalized text. Anchors combine a position, a quote with context, and a content hash. A deterministic resolution algorithm produces `exact`, `relocated`, or `orphaned`, and survives edits by other tools, re-wrapped paragraphs, repeated quotes, and edits next to insertions.
- **Suggestions (§4).** One range per suggestion. Whether it can be applied is derived from whether its text is still intact. Accepting applies the edit. The spec defines the lifecycle, re-targeting stale suggestions, and reverting a concurrent acceptance. A non-normative note describes suggestion mode, in which typing makes suggestions.
- **Storage (§5).** `.annox/` sits at the workspace root, with one immutable file per event. Merges only ever add files, so git needs no special configuration. Documents have stable ids that survive renames, stragglers from other branches, and path reuse. A git-ignored local area holds private drafts, and a git-ignored mirror holds events received from a sync hub, so live sync never blocks a pull.
- **Protocol (§6).** The annox server is a language server: plain LSP editors get diagnostics, hover, and code actions, and `annox/*` extension methods give annox-aware plugins everything else. Edits are applied through `workspace/applyEdit`.
- **Sync (§7).** A store-and-relay hub, a changefeed with cursors over JSON-RPC and WebSocket, authentication delegated to the connection, and ephemeral presence whose cursors are located by anchoring, so they stay on the right text when copies differ.
- **Conformance (§1.5).** Four classes: Viewer, Client, Server, and Hub. There are 65 test vectors in [`tests/`](tests/) covering anchoring, suggestions, replay, and storage.

### Known limitations and deferred work

- Plain-text documents only. Rich formats need new selector types.
- No compaction, so event logs only grow. Measured, this is fine at 5,000 annotations (D40). Adding compaction later requires a `format` bump.
- Deleting hides content but doesn't erase it (D30).
- No structured mentions, and no grouping of suggestions.
- Sync: partial sync and hub federation are deferred.
