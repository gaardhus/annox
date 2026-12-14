# Design decisions

Each entry records a decision, when it was made, and why. Superseded decisions stay here and are marked as superseded.

## D1. v1 targets plain-text documents (2026-09-28)

v1 covers documents whose content is a sequence of Unicode characters: source code, Markdown, LaTeX, Typst, and similar. Rich formats (`.docx`, notebooks, PDF) are out of scope for v1.

**Why:** character-range anchoring is tractable and well understood. Rich formats need format-specific selectors, which would greatly widen the surface of v1. The anchor design should leave room to add selector types later.

## D2. Sidecar files are the primary storage model (2026-09-28)

Annotations are stored in files alongside the source and can be committed to version control. A server and protocol are optional layers on top of the files, not a requirement.

**Why:** this works offline and with no infrastructure, and it fits git-based workflows. Any tool can take part just by reading files.

## D3. Independent of the W3C Web Annotation model (2026-09-28)

annox defines its own plain-JSON format. It is not a profile of W3C Web Annotation, uses no JSON-LD, and publishes no official mapping.

**Why:** W3C Web Annotation has little uptake in editors. JSON-LD is a burden for implementers, and the model has no concept of suggestions, document versions, or re-anchoring. We borrow one idea, the text-quote selector (exact text plus prefix/suffix context), and credit it.

## D4. The spec is Markdown in this repository (2026-09-28)

The spec lives in `spec/` as numbered Markdown sections. A JSON Schema will be added once the data model stabilizes.

## D5. Offsets are code points over normalized text (2026-09-28)

Offsets count Unicode code points over text with the BOM stripped and line endings normalized to LF. The protocol may negotiate other units on the wire. See §3.2 and §3.3.

**Why:** this unit doesn't depend on how the file is encoded, and CRLF↔LF conversion doesn't shift offsets. It avoids the UTF-16 default that LSP had to work around later.

## D6. Re-anchoring is exact and deterministic; fuzzy matching is advisory only (2026-09-28)

The normative algorithm runs in stages: version match, position check, context search, quote search, whitespace-insensitive quote search, then orphaned. A quote that occurs more than once is relocated only if its context score picks out a single occurrence. Fuzzy heuristics may only produce suggested locations, which the user must confirm. See §3.7.

**Why:** every conforming implementation must agree on where an annotation is. Fuzzy algorithms can't be specified tightly enough to guarantee that.

## D7. Anchors record a content-hash version (2026-09-28)

The version is `sha256:` plus the hex digest of the normalized text. It doesn't depend on git. See §3.4.

**Why:** if the version matches, the offsets are trusted without any search. It also works with uncommitted edits and outside of git.

## D8. Point ranges are allowed (2026-09-28)

`start == end` is valid. Point anchors are resolved using the position and the prefix/suffix context only.

**Why:** they're needed for insertion suggestions and "comment here" markers.

## D9. Anchors are rewritten only after exact resolution or user confirmation (2026-09-28)

Clients may rewrite a stored anchor after an `exact` or `relocated` result, or after the user confirms a suggested location. Orphaned anchors are never modified or deleted automatically. See §3.8.

**Why:** this prevents silent drift when clients use different heuristics.

*Refined by D20.*

## D10. A suggestion is applicable if its quote resolves exactly (2026-09-28)

Applicability is derived, never stored. A suggestion is applicable if its anchor resolves by steps 0–3. After step 4 or when orphaned, it is stale. Anchors of suggestions are never rewritten in a way that changes `quote.exact`. A stale suggestion needs a user to re-target it. See §4.2.

**Why:** in steps 0–3 the resolved range contains exactly the text the author saw, so the suggestion's meaning is intact. Overlapping suggestions go stale on their own once one is applied, with no dependency tracking.

## D11. Accepting a suggestion applies it (2026-09-28)

Accepting a suggestion edits the document and records `accepted` with the applied version in one user action. `accepted` is terminal. `rejected` and `withdrawn` can be reopened. See §4.3 and §4.4.

**Why:** this matches Google Docs and Overleaf, and there's no approved-but-not-applied state that could get out of sync.

## D12. A suggestion covers exactly one range (2026-09-28)

Each suggestion has one anchor and one replacement string. Changes across several places are several suggestions, grouped in the data model.

**Why:** this keeps applicability, storage, and conflicts simple. Multi-range and multi-file edits can be added later.

## D13. Annotations are append-only event logs (2026-09-28)

Every change is an immutable event, and annotation state is derived by replaying the events. See §2.3–§2.5.

**Why:** when annotations are committed to git and edited on branches, merging is a union of events and never a JSON merge conflict. History and authorship are built in.

## D14. Events record causal parents; concurrent writes are surfaced as conflicts (2026-09-28)

Each event lists `after`, the heads of the annotation's history that its writer had seen. A field with several concurrent heads is conflicted and shown to the user, with a deterministic provisional value (greatest id). There are no silent last-writer-wins rules, except that concurrent automatic `reanchor` events never conflict. A delete that is concurrent with other changes is a conflict. See §2.5.

**Why:** a Lamport counter was considered, but it can't reliably detect concurrent edits, and the goal is to never lose a human decision silently. The history of each annotation is small, so ancestry checks are cheap.

## D15. Ids are UUIDv7 (2026-09-28)

**Why:** they are standard, can be generated offline, sort roughly by creation time, and have libraries everywhere.

## D16. Kinds are comment, suggestion, and reply; a highlight is a comment with no body (2026-09-28)

An optional `label` covers highlighter colours and tags. See §2.2. *The `label` part is superseded by D56.*

**Why:** fewer kinds, and a highlight can gain a comment later without changing kind.

## D17. Replies are annotations in flat threads (2026-09-28)

A reply is its own annotation with `parent` pointing to a comment or suggestion. Replies to replies are not allowed.

**Why:** concurrent replies never conflict, replies reuse all annotation machinery, and flat threads match Google Docs, Overleaf, and GitHub reviews.

## D18. Authors are a stable id plus a name, defaulting to the git identity (2026-09-28)

`author.id` SHOULD be a URI. Without explicit configuration, clients inside a git repository default to `mailto:<user.email>` and `user.name`. There is no authentication in v1. See §2.7.

**Why:** zero configuration in git repositories, without making git a requirement.

## D19. Bodies are CommonMark (2026-09-28)

**Why:** review comments need code and links, and the raw text is still readable in clients that can't render Markdown.

## D20. Anchors are rewritten only after relocation (2026-09-28)

This refines D9. Clients rewrite an anchor (a `reanchor` event) only after a `relocated` result, never after `exact`. See §3.8.

**Why:** it keeps logs and diffs quiet when documents are only being read, and still refreshes anchors that have actually drifted.

## D21. Conformance classes: Viewer, Client, Server (2026-09-28)

A Viewer is read-only. It replays events, resolves anchors, and must visibly mark conflicts and orphaned annotations. A Client must support everything: all kinds, full suggestion handling, and a way to resolve every conflict. Partial Clients are not conforming. A Server implements Client semantics plus §6. See §1.5.

**Why:** a strict Client class guarantees users a consistent experience in every editor. The Viewer class keeps read-only tools, such as CI checks, previews, and exports, conforming without a merge UI.

## D22. A single `.annox/` directory at the workspace root (2026-09-28)

The workspace root is the nearest ancestor directory containing `.annox/annox.json`, found the same way git finds `.git`. See §5.1.

**Why:** there's one place to look and one directory to commit, and all document paths are relative to it.

## D23. One file per event, grouped in per-document folders (2026-09-28)

Each event is its own immutable JSON file, and each document's events are grouped in a folder. See §5.2 and §5.4.

**Why:** merges only ever add files, so they never conflict in git, sync tools, or hosted merge UIs, and no `.gitattributes` is needed. Per-document folders keep the files for each document together. Per-document JSONL logs were considered. They are more intuitive and faster to read, but they need `merge=union` and still conflict in sync tools.

## D24. Documents have stable ids; folder names are cosmetic (2026-09-28)

A document gets an id and an event log (`document`, `move`, `merged`) in a `document/` subfolder. Its folders are named `<path>~<id>`, and only the id suffix identifies the document. A rename is a `move` event, and the folder is moved as tidying. Anchor paths are informational. See §5.5 and §5.6.

**Why:** an earlier draft used path-named folders plus rename records. The storage test vectors showed that it breaks path reuse: after renaming `main.tex` to `old-main.tex`, a new `main.tex` inherited the old document's annotations. Stable ids fix this, stragglers from branches without the rename land correctly, and concurrent renames are surfaced as ordinary conflicts.

## D25. Duplicate document records are loaded together and merged by clients (2026-09-28)

If several documents are at the same path, readers MUST load all of them. Clients SHOULD merge them into the one with the smallest id, leaving a `merged` redirect. See §5.8.

**Why:** loading all of them keeps reads correct, including for stragglers. Merging stops later renames from moving only some of the duplicates, which would reintroduce the path-reuse bug.

## D26. The annox server owns the logic (2026-09-28)

Editors send intents and document content. The server writes events, re-anchors, applies suggestions, and returns resolved annotations. A low-level event-sync layer is deferred. See §6.

**Why:** this is the full LSP-style benefit. Plugins stay thin, and every editor behaves the same because §2–§5 are implemented once.

## D27. The protocol is LSP plus `annox/*` extensions (2026-09-28)

The server is a language server. It reuses LSP's transport, lifecycle, document sync, and position-encoding negotiation, and uses diagnostics, hover, and code actions to give plain LSP editors basic support without a plugin. Annox-aware clients declare `experimental.annox` and use extension methods for everything else. See §6.2–§6.6.

**Why:** it fits the original "LSP-compatible" goal, gives support in every LSP editor from day one, and document sync is already solved. The costs are supporting UTF-16 positions on the wire and a compromised plugin-free experience.

## D28. A thin plugin paired with a conforming Server is a Client (2026-09-28)

See §1.5 and §6.7.

**Why:** this is how LSP works, and without it no thin plugin could conform.

## D29. No compaction in v1 (2026-09-29)

Event files are never removed or rewritten, and logs only grow. The cache (§5.9) is the only answer to load performance.

**Why:** it keeps v1 small and removes any risk of losing events from branches that haven't been merged. The trade-off is a known cost: adding compaction later (for example snapshot events with a `covers` list) requires a `format` bump (§5.3), because v1 readers would treat events that point at compacted history as dangling.

## D30. Deleting hides content; it doesn't erase it (2026-09-29)

A `delete` event hides an annotation. Its content stays in the event files and in version-control history, and the spec says so explicitly. See §2.4.

**Why:** version-control history keeps the content no matter what, so an erase feature that only purges the working tree would suggest more than it does. Honest documentation is simpler and safer.

## D31. Live sync through a hub, using a changefeed over JSON-RPC and WebSocket (2026-09-29)

Replicas connect to one sync hub per workspace. The hub numbers events in the order it receives them, and replicas pull everything after their cursor, push what the hub lacks, and get live pushes. Authentication is delegated to the connection: TLS plus the hub's own scheme, with credentials kept outside `.annox/`. See §7.

**Why:** immutable events make sync a pure set union, so a simple changefeed is enough. The hub needs no annox logic. Peer-to-peer sync and set reconciliation were considered but judged too complex for v1. Sync coexists with git because synced events are ordinary files.

## D32. Local-only annotations live in a git-ignored `.annox/local/` (2026-09-29)

It has the same layout as `docs/`, and readers load both areas together. An annotation lives entirely in one area. Publishing moves the files, and local document records reuse the duplicate-merging mechanism when published. See §5.11.

**Why:** it enables private highlights and draft reviews, like GitHub's pending reviews, while reusing the existing machinery. A `private` field on annotations was rejected, because committed files aren't private.

## D33. No suggestion grouping; bulk accept by ids (2026-09-29)

Suggestions stay independent in v1. `annox/acceptAll` takes a list of ids, enforces the bulk rule of §4.3 (steps 0–2 only, no overlaps), and applies everything as one edit. See §6.6.2.

**Why:** grouping adds a field and partial-application semantics for little gain. Reviewers can still accept many suggestions at once, with a single undo.

## D34. Anyone may re-target a stale suggestion, with attribution (2026-09-29)

Any user may re-target a suggestion. Clients must show who did it (`retargetedBy`) next to the original author. See §4.2.1.

**Why:** stale suggestions from authors who are away can be rescued without losing their thread, and the attribution keeps it clear who changed what.

## D35. Mentions are plain text (2026-09-29)

`@name` in a body is ordinary text. v1 has no structured mentions. See §2.8. *Assigning a thread to someone, which a mention can't express, is structured: see D60.*

**Why:** no schema change and nothing to keep in sync. Structured mentions or a link convention can be added later without breaking anything.

## D36. Point anchors relocate through collapsed whitespace; insertions relocated that way are stale (2026-09-29)

Step 4 has a point variant that searches collapsed prefix plus suffix. When the point sat inside a whitespace run, it lands at the start of the matching run. Insertion suggestions relocated this way are stale, as with every step-4 relocation. See §3.7.2 and §4.2.

**Why:** point comments survive paragraph re-wrapping, which is common in LaTeX and Markdown. Keeping insertions stale keeps §4.2's rule uniform, and avoids guessing where in the whitespace an insertion belongs. The suggestion is shown in place, ready to be re-targeted.

## D37. Presence is ephemeral, shares document and cursor, and is on by default (2026-09-29)

The hub relays who is connected, their open document, and their cursor. Nothing is stored. Users can turn it off, and a replica that has turned it off sends nothing. Partial sync and hub federation are deferred. See §7.8.

**Why:** it gives a Google-Docs-like live experience, and keeping it out of the event model means no storage or history implications. Being on by default matches what users of collaborative editors expect. The opt-out is required.

## D38. Shared records are never merged into local ones; unknown merge targets are ignored (2026-09-29)

When duplicate document records span the local and shared areas, the survivor is the smallest shared id. Readers ignore a `mergedInto` value that names a document they don't know. See §5.5.1 and §5.8.

**Why:** found in the full review. Merging a shared record into a local one wrote a redirect that no one else could follow, which hid every shared annotation on that file from other users. The reader-side rule is a safety net, in case a buggy writer does it anyway.

## D39. Local records may merge into any shared record (2026-09-29)

This refines D38. The rule that `into` must be smaller applies only within an area. A local record may merge into a shared record with any id. See §5.5.1.

**Why:** found while implementing publishing. D38 made the smallest *shared* id the survivor, but the rule that `into` must be smaller then made the required merge invalid whenever the local record had the smaller id. Merges still can't loop, because shared records never merge into local ones.

## D40. Performance is validated: implementations should index, cache, and debounce (2026-09-29)

Measured with the reference implementation (`cargo run --release -p annox-core --example bench`, and `-p annox-lsp --example keystroke`):

- **Resolution** is linear in document length per anchor. For 1,000 anchors in a 100k-character document it takes about 5 ms when relocating, 35 ms when orphaned, and 0.2 ms when unchanged. Step 3 is the one slow case, when a quote occurs thousands of times.
- **Storage:** 20,000 event files read in about 170 ms, and 5,000 annotations derive in about 150 ms.
- **Server:** keystrokes cost nothing, because resolution is debounced by 150 ms. One refresh then takes about 80 ms for 1,000 annotations, and hover takes 0.3 ms.

**Why:** the spec's algorithms needed no changes. The first implementation's slowness came from naive character-by-character search, rebuilding the collapsed text for every anchor, a quadratic replay, and re-reading storage on every keystroke. §6.4 now recommends caching as well as debouncing.

## D41. Suggestion mode is client behavior, built on `retarget` (2026-09-29)

A mode in which typing makes suggestions is described in a non-normative §4.6. Edits are turned into suggestions when the user pauses, and the document keeps its text. A change touching one of the user's suggestions from the same session extends it with a `retarget` event. §4.2.1 now only requires marking re-targets made by someone other than the author.

**Why:** it matches online editors, and needs no new events or protocol methods. Keeping the buffer's text unchanged, rather than holding the proposed text until the user saves, means the file can never end up containing suggested text, and anchors stay exact. `retarget` already changes the anchor and the replacement together, which is exactly what extending a suggestion does. Showing "re-targeted by" for an author's own edits would mark nearly every suggestion made this way.

## D42. Points relocate by partial context (2026-09-29)

Resolution gains step 5 for point anchors (empty quotes, such as insertions and point comments). A point is placed at the single offset with the best context score, if that score is at least half of the stored prefix and suffix together. Orphaned is now step 6. Suggestions relocated by step 5 are applicable, but bulk accept leaves them for individual review, like step 3. See §3.7.2 and §4.2.

**Why:** found in use. Changing "What" to "How" a few characters before an insertion orphaned it, because steps 2 and 4 need the whole context and step 3 needs a quote. Replacements survived the same edit through step 3, so insertions were much more fragile. Step 5 is the point counterpart of step 3. It runs after step 4 so that every anchor that resolved before resolves the same way, including insertions next to re-wrapped whitespace, which stay stale (D36). The half-context minimum keeps a point from moving to a place that merely shares a few characters with its context.

## D43. Bulk accept may include partial-context relocations after one confirmation (2026-09-29)

`annox/acceptAll` takes an optional `confirmed` flag. With it, suggestions relocated by step 3 or 5 are accepted too, instead of being skipped with `NeedsReview`. Clients set it after a single prompt for the whole batch that says how many suggestions were relocated this way. See §4.3 and §6.6.2.

**Why:** found in use. Adding a line after three suggestions changed the 32-character context of all three, so all of them relocated by step 3 and bulk accept skipped every one, even though each was shown at the right place. Accepting one suggestion also changes the context of any suggestion next to it, so this happens often. The skip exists to protect users who can't see what they're accepting. A prompt that names the count and relies on the inline display restores that protection, without one prompt per suggestion. Suggestion mode now widens changes to whole words (§4.6), which makes step 3 more reliable in the first place.

## D44. Presence carries a quote, and cursors are resolved as anchors (2026-09-29)

A peer's cursor includes the quote selector of its range, and a recipient whose text differs resolves it with the anchoring algorithm. A cursor that can't be resolved isn't shown. Buffers themselves aren't synced. See §7.8.

**Why:** collaborators' copies of a document routinely differ, through unsaved edits, other branches, or pulls not yet made. Raw offsets then point at the wrong text, off by the length of every edit before the cursor. Anchoring already solves locating a range in text that has changed, including points next to edits (D42), so presence reuses it at the cost of about 64 code points per message. Syncing the buffers instead would make annox a co-editing system, which is out of scope: each person owns their copy of the text, and suggestions are how changes are proposed.

## D45. Events received from a hub go to a git-ignored mirror (2026-09-29)

Replicas write received events to `.annox/synced/docs/`, which `.annox/.gitignore` lists. Readers load the mirror as part of the shared area. The mirror is never pruned, and tools never write their own events there. See §5.12.

**Why:** found in use. A replica wrote a collaborator's events into `docs/`, where they sat untracked until the collaborator committed them. Then `git pull` stopped with "untracked working tree files would be overwritten by merge", although the files were identical. Git overwrites ignored files, but not untracked ones. Keeping received events in an ignored mirror means everything untracked in `docs/` was written by the local user. Per-author folders were considered, but they don't help: a received event either sits at the path its author commits, which collides in the same way, or is committed once per collaborator. A `git pull` wrapper that removes identical copies first was rejected, because it treats the symptom and doesn't help anyone who pulls from an IDE or plain git. The mirror isn't pruned when git delivers a copy, because a branch switch or a revert can remove that copy after the replica's cursor has moved past the event. As a result, an event reaches version control only when someone commits it, normally its author.

## D46. Reverting an accepted suggestion is a new, linked suggestion (2026-10-03)

`accepted` stays terminal. A revert is a new suggestion, anchored to the applied text found by the applied-text search, whose replacement is the original `quote.exact`, and whose `create` event has `reverts` naming the original. Clients may accept it right away. See §4.3.4.

**Why:** raised in use: there was no way to undo an accept other than writing the inverse suggestion by hand. Allowing `accepted → open` with an implied edit was considered, but it would make `accepted` in a history ambiguous (was the text applied or not?) and need a second kind of edit-carrying status event. A new suggestion reuses review, conflicts, and history as they are, and the edit it makes is recorded like any other accept. `reverts` is a field rather than body text so that clients can link the two threads.

## D47. Edited quotes are found between their prefix and suffix, and accepts carry comments along (2026-10-05)

Resolution gains step 6 for non-empty quotes. When one of the stored prefix and suffix occurs once and the other follows or precedes it, the text between them is the result, if its length is between half and twice the quote's. Orphaned is now step 7. Suggestions relocated by step 6 are stale, and their anchors are not rewritten. Separately, accepting a suggestion re-anchors the open comments whose text it changes, mapping their ranges through the edit. See §3.7.2, §4.2, and §4.3.5.

**Why:** found in use. In a review of a 50,000-character LaTeX paper, six open comments were orphaned. In four, the quote had been edited in place (a word inserted, a sentence reworded, a table note re-cut) while its 32-character prefix and suffix were intact and unique. Every step searched for the quote itself, so any edit inside it orphaned the comment, though its location was obvious. Two of the four were orphaned by annox's own accept, which knew exactly what it replaced. Step 6 covers edits made by any tool. Carrying comments at accept covers annox's own edits exactly, without a heuristic. Requiring a unique prefix or suffix, as steps 3 and 4 require a unique selection, keeps step 6 from guessing between places. The length bounds keep a comment from spreading over a passage that grew into something else, or staying on a remnant of one that was deleted. Making step-6 suggestions stale follows step 4: the text changed, so the author never saw what would be replaced. A new state, such as `modified`, was considered, but `relocated` with a step number already distinguishes step 4 the same way.

## D48. Orphaned annotations get a suggested location from word alignment (2026-10-06)

The reference implementation proposes a suggested location (§3.7.4) for an open orphaned annotation. It finds the passage that matches the most of the quote's words in order, ignoring case and allowing words to be added, removed, or changed (a Smith–Waterman local alignment over words, where punctuation helps align but doesn't count). It suggests that passage if it has at least 40% of the quote's words, and at least 4. Equally good passages go to the one nearest the stored position. The protocol exposes it as `resolution.suggested` (§6.6.1), and comments can be re-attached there with one action. Nothing is moved without confirmation.

**Why:** found in use. Three comments on a plan were orphaned after an agent revised the plan to answer them. Two of the passages had been rewritten (a list condensed, a paragraph reworded) and were easy to find by eye. In both, the prefix or suffix had changed too, so step 6 couldn't help. The third passage had been removed, and the only shared text elsewhere was a name. Measured on these, the rewritten passages kept 49% and 58% of their words in order, and the best match for the removed one kept 3 of 8, which is how the thresholds were set. Character-level fuzzy matching, as in diff-match-patch, was considered, but it handles typos rather than restructured sentences and limits pattern length. Diffing against the old version from git history is exact when that version was committed, but in this case the edits were not, and the stored version is a SHA-256 of normalized text rather than a git blob id. This stays outside the normative algorithm because thresholds tuned on a few cases shouldn't decide resolution for every implementation.

## D49. Edited bodies are marked, and so is who edited them (2026-10-08)

Anyone may still edit any annotation's body. The derived state gains `editedBy`, `{ author, time }` from the `edit` event that wrote the current body. Viewers and Clients must mark an edited annotation, and name the editor when it isn't the author. Label-only edits aren't marked. See §2.4 and §2.5.6.

**Why:** editing was supported from the start, but the result looked exactly like the original text. A reply reworded after others had answered it read as if they had answered the new text, and an edit by someone else showed their words under the author's name. Allowing only the author to edit was considered, but authors aren't authenticated (§2.7), so the rule couldn't be enforced, and it would be the only permission tied to ownership. It would also block fixing a typo, or resolving a body conflict, when the author is unavailable. Re-targeting faced the same choice and settled it the same way: anyone may, and clients show who did (D34). Earlier versions of the body stay in the event history, so no new event or field is needed to show them.

## D50. Read state is local, per reader, and follows `after` links (2026-10-11)

Which changes a person hasn't seen is tracked in `.annox/local/read.json`: for each reader (an author id) and annotation, the heads they had seen. An event is unread if someone else wrote it and it isn't covered by a seen head or by one of the reader's own events. Writing to a thread marks it read. A new reader starts with everything read. See §5.13.

**Why:** a `read` event was considered first, since everything else is an event. But a read concurrent with a delete would be a delete conflict (§2.5.3), every read would become a head that the next real event must list in `after`, and everyone would see everyone's read receipts in git and on the hub. A local event isn't possible either, because all of an annotation's events must be in one area (§5.11). The cache (§5.9) must be derivable, which read state isn't, so it lives in `local/`. A single "last read" time or id per workspace was considered, as it's much smaller, but events often arrive late: a merged branch brings events with older ids and times than ones already seen, and a watermark would silently count them as read. Seen heads use the causal graph, which is exact whatever the arrival order. State is per reader, not per copy, because people work with agents in the same copy: an agent listing annotations mustn't mark them read for the person, and the agent needs its own record, so that it can find replies to its comments on its next run. Turning tracking off is a setting of each session (§6.2), not of the workspace: committing it would turn it off for every collaborator because one didn't want it. A session with it off removes its reader's entry, so turning it back on starts fresh instead of with everything since unread.

## D51. Reactions are events, and a 👍 on a suggestion is an approval (2026-10-15)

A `react` event adds or removes its author's emoji reaction on any annotation. Each pair of author and reaction is its own field, and concurrent writes to it never conflict: the head with the greatest id decides. A `👍` on a suggestion is an approval. Approvals are listed in the derived state, and one is stale if the suggestion's replacement was re-targeted since the approver saw it. Reactions don't cause delete conflicts and don't make threads unread. See §2.4, §2.5.7, and §4.4.2.

**Why:** raised in use: reviewers had no way to tell each other "I've read this suggestion and agree" short of replying "LGTM", which clutters the thread, can't be counted or withdrawn, and makes the thread unread for everyone. An `approved` status was ruled out by D11: approval is not a decision to apply, and a status that means "agreed but not applied" could go out of sync with the document. A dedicated `approve` event was considered. It would be narrower, but a general reaction covers "seen", disagreement, and acknowledging a reply too, and adding reactions later would leave two overlapping mechanisms. Unlike read state (D50), approval is meant to be seen by everyone, so it has to be an event. The cost D50 named, a concurrent event causing a delete conflict, is avoided by exempting `react` as `reanchor` is. The `after` links of the approving event record exactly which replacement its author saw, so stale approvals come for free. Body edits don't make an approval stale: they explain the change, and an approval that a reworded explanation reset would be noise. Reactions don't make a thread unread, because notifying everyone of every emoji would undo the point of replacing "LGTM" replies.

## D52. The CLI prints text, and JSON with `--json` (2026-10-23)

The reference implementation's CLI prints text by default: `annox list` and `annox show` print threads under their documents, the write commands say what they did, and `report`, `history` and `log` print what they did before. Every command takes `--json` and then prints the JSON it printed before this change. `ANNOX_OUTPUT=json`, or `"output": "json"` in the user config file, makes JSON the default, and `ANNOX_OUTPUT=text` overrides the file. Outside the CLI nothing changes: `annox mcp` returns JSON, and `annox lsp` speaks the protocol.

**Why:** raised in use: while testing PDF sync, a shell alias that printed `annox list` as one line per thread and reply was the easiest way to follow the threads, which said that the most used command printed for scripts rather than for the person typing it. The rule had grown command by command: JSON, because the CLI was first meant for agents, except `report`, `history` and `log`, added later for people, which printed text with `--json`. Keeping JSON as the default and adding `--text` to `list` and `show` was considered, as it breaks nothing. But it would keep one command family different from the rest, and people would type the flag far more often than scripts would. Most developer CLIs, such as `gh`, `git` and `npm`, print text by default with a flag for machines; those that default to JSON, such as the AWS and Azure CLIs, let a user change the default with an environment variable or a config key, and annox takes both so that an agent can set JSON once for a session. Switching to JSON when output isn't a terminal was rejected: the same command would print differently in a pipe, which surprises scripts and the people debugging them. The cost is that scripts and agents that parsed the old output must pass `--json` or set `ANNOX_OUTPUT`; in this repository those are the pi harness and the agent skill, both updated.

## D53. Damaged read state is salvaged, and incompatible versions get a new file (2026-10-23)

A `read.json` that isn't JSON, or has entries of the wrong shape, is damaged: readers keep the entries that have the right shape, and the file is copied aside before anything replaces it. A future incompatible change to read state uses a new file name, such as `read.v2.json`, rather than a new `version`, and fields that old readers can ignore are added without changing it. So a `read.json` with a `version` other than 1 can only be damage, and is handled as such. See §5.13.

**Why:** a damaged file counted as empty, and the next write replaced it with a new baseline, which marks everything read: things the person hadn't seen showed as seen, and nothing said so. Asking the user what to do was ruled out because most tools that write read state can't ask: the language server, `annox mcp`, and agents running the CLI. Failing until the file is fixed was ruled out because read state is a local convenience, and breaking `annox list` and the editor over it is out of proportion. Copying the file aside loses nothing and blocks nothing, and salvaging keeps one bad entry from costing every reader's state. A file of a newer version was the harder case. Treating it as read-only, as a workspace's `format` is (§5.3), would leave an older tool unable to mark anything read. Treating it as damage would make two tools of different versions on one copy, such as an updated CLI and an older editor plugin, set each other's file aside on every write. Giving an incompatible version its own file avoids both: tools of each version keep their own state, and the newer one migrates the older file once.

## D54. `annox blame` lays accepted suggestions over `git blame`, and only reads git (2026-12-11)

`annox blame FILE` prints each line with the commit `git blame` names for it, working-tree changes included, and the accepted suggestions whose text is on it, with who suggested and who accepted each. A suggestion's text is found as `annotationsAt` finds it (§4.4.1), except where it was edited after it was accepted (step 6), and suggestions reverted by an accepted revert aren't credited. Outside git, or for a file git doesn't track, lines have no commit. `annox list` gains `--lines`, which selects like `--quote`, and listed accepted suggestions gain `acceptedBy`. This is reference-implementation behaviour, not part of the specification.

**Why:** raised in use: after an accept, `git blame` credits the text to whoever committed it, usually the person who accepted, never the one who suggested, and to a whole line for a one-word change. annox records both people, so it can say who wrote what. Writing that into git was considered: committing each accept with the suggester as git author and the accepter as committer matches git's model exactly, but accepting edits the buffer without saving or committing it, and forcing a commit per accept would break that. Author ids such as `urn:agent:claude` aren't git identities either. Notes, mailmap entries and rewritten history change shared state or hide the answer where nobody looks. Reading git and joining the two keeps annox out of the user's commits. `Co-authored-by` trailers at commit time remain possible later, as an opt-in. Finding a suggestion's text again is a heuristic, and attribution has to be conservative: crediting text someone edited since to the original suggester is worse than crediting nothing, which is why step 6 doesn't count. Who accepted is computed from the `status` event rather than added to the derived state (§2.5.6), so the specification doesn't change; an editor that wants it can find it the same way.

## D55. Reserve `annox.lsp.` for language server commands (2026-12-13)

Server commands in §6.5.3 use the `annox.lsp.` prefix. Editor extensions keep their own commands outside it. The `annox/` request and notification methods are unchanged.

**Why** — VS Code registers the server's advertised commands alongside the extension's commands. When both registered `annox.approve` and `annox.highlight`, the language client failed to start. A separate namespace lets the server and extension add actions independently. Registering the old IDs as aliases would recreate the collision.

## D56. Tags replace `label`, as a set that merges (2026-12-13)

A comment or suggestion has a set of tags instead of one `label`. `tag` events add and remove one tag each, and a `create` may start with some. Each tag is a field of its own, present if any of its heads adds it, so concurrent tagging never conflicts. `label` is gone from `create`, `edit`, the derived state and the protocol. See §2.4 and §2.5.8. Supersedes the `label` part of D16.

**Why:** raised in use: the same idea came up in two places in a document, and there was no way to say so. `label` was meant for tags (D16) but couldn't do the job: one per annotation, set by replacing it, so two people tagging at once conflicted, and no client offered it or filtered by it. Tags written into the body as `#tag` were considered, since they need no schema change and are easy to type. But a highlight would need a body to carry one, tags would share the body's conflicts, and `#` already starts Markdown headings. A set of fields works on highlights, filters exactly, and merges. Add-wins was chosen over the greatest-id rule that reactions use (§2.5.7): a reaction has one writer, so its concurrent heads are one person's two clicks, but anyone can tag a thread, and when one person removes a tag that another adds at the same time, keeping it costs one click to undo while dropping it loses a decision silently. Keeping `label` next to tags was rejected as two ways to say one thing; the spec is a draft and the examples were the only data using it. Tags don't make threads unread or cause delete conflicts, for the same reasons as reactions (D51).

## D57. Tags are declared in `annox.json` (2026-12-13)

`annox.json` may declare the workspace's tags, with optional descriptions. Clients don't add undeclared tags: they offer to declare one first, and agents ask the user before declaring. Readers accept any tag in events, and Viewers mark undeclared ones. See §5.3.1.

**Why:** free-form tags drift: `typo`, `typos` and `spelling` end up meaning one thing, and filtering by any of them misses the rest. A declared list gives completion a source and is the natural place to add colours or descriptions later. Rejecting undeclared tags on read was ruled out because declarations travel with the workspace's files and events don't always: a hub (§7) carries events but not `annox.json`, and a branch may declare a tag that another hasn't merged yet. A warning that blocked nothing was considered for writes too, but the person asked to be prompted to declare a tag before using it, so that the vocabulary grows on purpose. Declarations aren't events because they are workspace configuration, like `sync`, and need no history or conflict handling of their own: version control already merges the file.

## D58. Links between threads are structured, undirected, and stored on one side (2026-12-13)

A `link` event on a comment or suggestion relates it to another comment or suggestion, and with `removed` takes the link away. A link relates both threads but is stored on one: two threads are linked if either one's `links` contains the other, and unlinking removes it from whichever holds it. It is stored on the thread it was added from, except that a link between a shared thread and a local draft is always stored on the draft. A shared `create` can't link to a draft, and publishing a draft is refused while its link history, removed links included, names a draft that isn't published with it. Each link merges like a tag (D56), and like tags, links don't make threads unread or cause delete conflicts. Replies can't be linked, but a client can link a reply's thread. The protocol adds `linkedFrom` to AnnotationViews, and `annox/related` to list linked threads, deleted ones included. See §2.4, §2.5.8, §5.11 and §6.6.

**Why:** the motivating case wanted a formal relation between two comments, which rules out references inside the body text: those would need every client to parse bodies to find and follow them, and backlinks would need the whole workspace parsed. Writing the link on both threads was considered, as each would then know its links from its own events, but two events in two logs can't be written atomically, and a half-written pair is a link only one side knows about. Storing it once and computing the other direction needs a workspace-wide view, which the reference implementation already has. A shared event naming a draft would reveal the draft's existence and id to collaborators and the hub, and since either side can hold a link, keeping it on the draft costs nothing in navigation. Removing a link leaves its target id in immutable history, so publishing has to check the whole history rather than the current links; publishing the other draft along with it automatically would reveal its contents too. Typed links, such as "duplicates" or "blocks", were left out: most links would be "related", and a type can be added later as an optional field. Linking replies was left out because a reply has no place in the document to jump to, and a thread is what one navigates between; the event still records who linked and when. A shared tag is the other way to relate threads, and suits a group of more than two.

## D59. Confirm additional drafts before publishing them together (2026-12-13)

When link history prevents publication (D58), a client can request the complete list of additional drafts, show their files and summaries, and offer to publish the group. Confirmation authorizes only the displayed selection and its local replies. The server rechecks the list on retry (§5.11, §6.6.2).

**Why** — Two drafts can name each other even after a link was removed and added in the opposite direction. Neither can be published first. A file-level action cannot resolve a cycle across files, and automatically adding dependencies could expose private notes. Returning all required drafts lets the user make one decision without opening every document.

## D60. Assignment is structured, a set of people that merges (2026-12-14)

A comment or suggestion has a set of assignees. `assign` events add and remove one person each, and a `create` may start with some. Each assignee is an Author, a field of its own keyed by author id, present if any of its heads adds it, so concurrent assignment never conflicts. An `assign` that adds someone makes the thread unread for that person only. Assignments don't cause delete conflicts, and resolving a thread doesn't unassign anyone. See §2.4, §2.5.9 and §5.13.

**Why:** raised in use, once filtering made "what's left for me" a question people asked. Writing `@ada` in a body was considered, since it needs no schema change and mentions are already plain text (D35). But a mention can't be taken back without editing the body, which may conflict; a highlight has no body to carry one; nothing ties `@ada` to the author id `mailto:ada@example.org`, so filtering would be substring guesswork (as `annox watch --mention` is); and finding a person's threads would mean parsing every body. These are the reasons D56 gave for tags over `#tag`, and assignment is state, not a notification, so they apply in full. A mention says "look at this"; an assignment says "this is yours until it's done". Assignment as a tag convention, `assignee:ada`, was considered: it reuses the tag machinery, but it mixes people into the tag vocabulary and can't carry a name. A single assignee was ruled out because two people assigning a thread at once would conflict, and add-wins was chosen for the reason D56 gives. Assignees are Authors rather than bare ids so that the name travels with the event to copies that lack the declaration, such as a hub's (§7). Making the assignment unread for everyone would turn every triage pass into noise, as tags would (D56), while making it unread for no one would leave the assignee to find out by chance; only the assignee needs to know. Resolution leaves assignees in place, so that "what did Ada handle" stays answerable and history stays simple; filters combine assignee with status for open work. Assigning to an agent's author id is how a person hands a thread to an agent (`annox watch --assigned`).

## D61. People are declared in `annox.json` under handles (2026-12-14)

`annox.json` may declare the workspace's people, each an Author under a handle such as `ada`. Clients assign only declared people, offering to declare one first, and agents ask the user before declaring. Readers accept any assignee in events. See §5.3.2.

**Why:** an author id like `mailto:ada@example.org` is long to type and easy to get wrong, and an assignee nobody recognizes is work nobody does. Listing the authors seen in events was considered, as it needs no configuration, but then no one can be assigned before they have written anything, an agent included. Accepting any id was considered too, but a typo would quietly assign work to no one. Declarations follow tags (D57): workspace configuration in a file version control already merges, accepted on read whatever they say, since a hub carries events but not `annox.json`. A handle gives a short name to type and a target for `@ada` should mentions become structured later; it can't start with `@` so that `@ada` stays unambiguous. A person has one handle, so that a client listing people doesn't offer the same person twice.
