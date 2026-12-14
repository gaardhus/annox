# 2. Data model

annox stores **events**, not annotations. Every change to an annotation (creating it, editing its body, changing its status, rewriting its anchor) is a new, immutable event. The current state of an annotation is **derived** by replaying its events. Events record which earlier events their writer had seen. That lets any reader tell when two changes were made concurrently, for example on two git branches, and show the conflict instead of silently picking a winner.

How events are laid out in files is defined in §5. Documents have event logs of their own, which follow the same envelope and replay rules (§5.5.1). The key words MUST, MUST NOT, SHOULD, SHOULD NOT, and MAY are to be interpreted as described in RFC 2119.

## 2.1 Common types

| Type | Definition |
|---|---|
| **Id** | A UUIDv7 (RFC 9562) in lowercase, hyphenated canonical form. Ids are compared as strings. For UUIDv7, string order approximates creation-time order. |
| **Timestamp** | An RFC 3339 date-time in UTC, e.g. `2026-09-28T14:33:00Z`. It is informational only and is never used for ordering or conflict detection. |
| **Author** | An object `{ "id": string, "name"?: string }`. See §2.7. |
| **Anchor** | The `target` object defined in §3.5. |
| **Markdown** | A CommonMark string. See §2.8. |

## 2.2 Annotations

There are three kinds of annotation:

| Kind | Anchored | Purpose |
|---|---|---|
| `comment` | yes | A highlight, a note, or the start of a discussion. Its body is optional, so a comment with no body is a highlight. |
| `suggestion` | yes | A proposed edit (§4). It may have a body explaining it. |
| `reply` | no | A message in the thread of a comment or suggestion. |

A comment or suggestion is the **root** of a thread. Threads are flat: a reply's `parent` MUST be a root, never another reply. Replies are shown in causal order (§2.5.5).

An annotation's **id** is the id of the event that created it.

## 2.3 Events

Every event has these fields:

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | Id | yes | Unique id of this event. |
| `annotation` | Id | yes | The annotation this event belongs to. For a `create` event it equals `id`. |
| `after` | Id[] | yes | Events of the same annotation that the writer had seen (§2.5.1). It is empty for `create` and non-empty for every other event. |
| `type` | string | yes | Event type (§2.4). |
| `author` | Author | yes | Who made the change. |
| `time` | Timestamp | yes | When the change was made. Informational only. |

The remaining fields depend on `type`. Events are immutable. Once written, an event MUST NOT be modified or removed. v1 has no compaction ([D29](decisions.md#d29-no-compaction-in-v1-2026-09-29)).

## 2.4 Event types

### `create`

Creates an annotation.

| Field | comment | suggestion | reply |
|---|---|---|---|
| `kind` | required | required | required |
| `target` (Anchor) | required | required | MUST NOT be present |
| `parent` (Id) | MUST NOT be present | MUST NOT be present | required: the id of a root |
| `body` (Markdown) | optional | optional | required, non-empty |
| `tags` (string[]) | optional: tags to start with (§2.5.8) | optional | MUST NOT be present |
| `links` (Id[]) | optional: threads to link to (§2.5.8) | optional | MUST NOT be present |
| `assignees` (Author[]) | optional: people to assign it to (§2.5.9) | optional | MUST NOT be present |
| `edit` (`{ "replacement": string }`) | MUST NOT be present | required (§4.1) | MUST NOT be present |
| `reverts` (Id) | MUST NOT be present | optional: the accepted suggestion this one undoes (§4.3.4) | MUST NOT be present |

Each entry of `tags` MUST be a tag, each entry of `links` the id of another annotation, and each entry of `assignees` an Author, as for the `tag`, `link` and `assign` events below. A newly created comment or suggestion has status `open`. Replies have no status.

### `edit`

Changes the body of an annotation.

- `body`: a Markdown string, or `null` to remove the body. A reply's body cannot be removed.

Anyone MAY edit any annotation, not only its author, so that a typo can be fixed or a conflict resolved (§2.5.4) when the author is unavailable. Readers can't tell an edit from the original text, so Viewers and Clients MUST mark an annotation whose body was edited (`editedBy`, §2.5.6), for example with "edited", and when the editor isn't the annotation's author, MUST also name the editor, e.g. "Ada · edited by Bob". Adding or removing tags, links and assignees isn't an edit, and isn't marked.

### `status`

Changes the status of a root.

- `status`: for a comment, `open` or `resolved`. For a suggestion, `open`, `accepted`, `rejected`, or `withdrawn`.
- `appliedVersion`: the document version after applying (§4.3). Required when `status` is `accepted`, and not allowed otherwise.

The transitions in §4.4 are guidance for user interfaces. When deriving state, readers accept any status valid for the kind. Concurrent histories can produce sequences that no single client would.

### `reanchor`

Replaces the anchor with a fresh one (§3.8). Only for comments and suggestions.

- `target`: the new anchor. Its `path` SHOULD be the document's current path (§5.5).

`reanchor` events are written by clients as a side effect of resolution, not as a deliberate user decision. They are treated specially in conflict detection (§2.5.3).

### `retarget`

Re-targets a stale suggestion (§4.2.1): the anchor and the replacement change together, as a deliberate user action. Only for suggestions.

- `target`: the new anchor. Its `path` SHOULD be the document's current path (§5.5).
- `edit`: `{ "replacement": string }`.

### `delete` and `restore`

`delete` marks an annotation as deleted. `restore` undoes that. Neither has extra fields. Deleted annotations are hidden by clients, but their events are kept.

**Deleting hides, it doesn't erase.** A deleted annotation's content stays in its event files, and in version-control history. Clients SHOULD make this clear to users, for example with the wording "delete" rather than "erase". Actually erasing content means removing files by hand and rewriting history, which is outside this specification. Events from other copies that refer to removed files become dangling (§2.5.1).

### `react`

Adds or removes the author's reaction to an annotation of any kind, replies included.

- `reaction`: a non-empty string, normally a single emoji. Reactions are compared as exact strings, so `👍` and `👍🏽` are different reactions.
- `removed`: optional boolean. If `true`, the event removes the reaction instead of adding it. `false` is the same as leaving it out. Writers SHOULD leave it out when adding.

Each author has at most one of each reaction on an annotation. Adding a reaction the author already has, or removing one they don't, changes nothing. A `👍` on a suggestion is an **approval** (§4.4.2).

Viewers and Clients SHOULD show an annotation's reactions with who made them, and Clients SHOULD offer to add and remove the user's own.

### `tag`

Adds a tag to a comment or suggestion, or removes it (§2.5.8).

- `tag`: the tag. A **tag** is a non-empty string with no whitespace and no commas, such as `typo` or `ch2-rewrite`. Tags are compared as exact strings.
- `removed`: optional boolean, as for `react`. If `true`, the event removes the tag.

A tag groups annotations, for example by topic or by what needs doing. Which tags a workspace uses is declared in `annox.json` (§5.3.1).

### `link`

Links a comment or suggestion to another, or removes the link (§2.5.8).

- `target`: the id (§2.1) of the other comment or suggestion. It MUST NOT be the annotation's own id. A `link` whose `target` isn't an Id in canonical form is invalid.
- `removed`: optional boolean, as for `react`. If `true`, the event removes the link.

A link says that two threads are related, for example because they discuss the same idea in two places. A link relates both threads. Clients store it on the thread it was added from, except that a link between a shared thread and a local one MUST be stored on the local thread (§5.11). Clients MUST only link to a comment or suggestion they know of, and MUST NOT link to a reply. Two threads are **linked** if either one's `links` (§2.5.8) contains the other. To unlink them, a client writes a `link` with `removed: true` on each of the two whose `links` contains the other.

### `assign`

Assigns a comment or suggestion to a person, or unassigns them (§2.5.9).

- `assignee`: an Author (§2.1): the person. Its `name` is the display name to show for them. People are compared by `id`. An `assign` whose `assignee` isn't an Author is invalid.
- `removed`: optional boolean, as for `react`. If `true`, the event unassigns the person. Its `assignee` MAY have only the `id`.

Assigning a thread says who is expected to deal with it, for example to answer a question or to review a suggestion. A thread can have several assignees. Which people a workspace assigns to is declared in `annox.json` (§5.3.2). Assigning doesn't change the status: an assigned thread is resolved, accepted or rejected as any other.

Anyone MAY tag, link or assign any thread, as with edits. The event records who did it. Clients SHOULD offer to add and remove tags, links and assignees, including from a reply, by tagging, linking or assigning its thread.

### Invalid and unknown events

An event that breaks the rules above, such as a `retarget` on a comment or a `status` on a reply, is **invalid**. An event whose `type` the reader doesn't recognize is **unknown**. Both are kept and still count in the causal graph (§2.5.1), but they change no fields. Readers SHOULD NOT report unknown events as errors.

## 2.5 Deriving state

### 2.5.1 The causal graph

The events of one annotation form a directed acyclic graph through their `after` links. Event *X* is an **ancestor** of event *Y* if *X* can be reached from *Y* by following `after` links. Two events are **concurrent** if neither is an ancestor of the other.

When writing an event, a client MUST set `after` to the annotation's **heads**: the events it knows of that no other known event of the annotation lists in its `after`. After a clean merge of two branches, a new event lists the heads from both, and that is how it records having seen both histories.

An event is **dangling** if any id in its `after` is not a known event of the annotation, or if it has a dangling ancestor. Dangling events are ignored until the missing events are available. An event whose `annotation` doesn't match a known `create` event is also ignored.

### 2.5.2 Fields

The state of a comment or suggestion is made up of **fields**. Each event type writes certain fields:

| Event | Writes |
|---|---|
| `create` | `body`, `status`, `target`, `replacement`, `deleted` (= false), each of its tags and links (§2.5.8), and each of its assignees (§2.5.9) |
| `edit` | `body` |
| `status` | `status` (together with `appliedVersion`) |
| `reanchor` | `target` |
| `retarget` | `target`, `replacement` |
| `delete` | `deleted` (= true) |
| `restore` | `deleted` (= false) |
| `react` | the reaction of its author (§2.5.7) |
| `tag` | its tag (§2.5.8) |
| `link` | its link (§2.5.8) |
| `assign` | its assignee (§2.5.9) |

Replies have only `body`, `deleted`, and reactions. A `tag`, `link` or `assign` event on a reply is invalid.

The **heads of a field** are the valid events writing that field that are not ancestors of any other valid event writing that field. If a field has one head, its value is the value written by that head. If it has several heads, those writes were concurrent and the field is **conflicted**.

### 2.5.3 Conflicts

A conflicted field is presented as a conflict: readers report every head. Viewers MUST visibly mark conflicted annotations, and Clients MUST offer a way to resolve them (§1.5). So that every client displays the same thing until the conflict is resolved, the **provisional value** of a conflicted field is the one written by the head with the greatest id.

There are two special rules:

1. **Anchor rewrites never conflict.** If every head of `target` except at most one is a `reanchor` event, the field is not conflicted. Its value comes from the one non-`reanchor` head if there is one (a deliberate `retarget` wins over a concurrent automatic refresh). Otherwise it comes from the `reanchor` head with the greatest id. If two or more heads are `create` or `retarget` events, the field is conflicted as usual.
2. **Delete conflicts with concurrent changes.** If `deleted` has a single head that is a `delete` event, and some valid event that isn't a `reanchor`, `react`, `tag`, `link` or `assign` is not an ancestor of that head, the annotation has a **delete conflict**. Someone changed it without having seen the deletion, or changed it after it was deleted. The `deleted` field is then reported as conflicted, with the `delete` head and those events as the competing entries.

### 2.5.4 Resolving conflicts

A user resolves a conflict by choosing a value. The client writes an event for the conflicted field, with `after` containing all the heads. That event then descends from every competing write and becomes the single head.

- For `body`: an `edit` with the chosen value. The value may merge the competing texts.
- For `status`: a `status` event with the chosen status. If the competing heads include `accepted` and the user chooses anything else, the document already contains the suggestion's edit. The client SHOULD offer to revert it (§4.3.3).
- For `target` and `replacement`: a `retarget`.
- For a delete conflict: another `delete` to keep the annotation deleted, or a `restore` to keep it.

### 2.5.5 Order

When events or replies have to be listed, they are ordered topologically along `after` links, with ties broken by ascending id. This order is used only for display, not for deciding values.

Events of different annotations, such as those of a whole thread, aren't linked by `after`. When they're listed together, each annotation's events keep the order above, and the annotations are interleaved by ascending id: the next event listed is the one with the smallest id among each annotation's next unlisted event. Ids are generally time-ordered (§2.1), so this follows the writers' clocks.

### 2.5.6 Derived annotation

The derived state of an annotation has this shape. It is used by the test vectors and the protocol (§6):

```json
{
  "id": "0192f0c4-…",
  "kind": "comment",
  "author": { "id": "mailto:ada@example.org", "name": "Ada Lovelace" },
  "created": "2026-09-28T14:33:00Z",
  "target": { "…": "§3.5" },
  "body": "Is this bound tight?",
  "editedBy": { "author": { "id": "mailto:ada@example.org", "name": "Ada Lovelace" }, "time": "2026-09-28T14:35:00Z" },
  "tags": ["proof"],
  "links": [],
  "assignees": [{ "id": "mailto:bob@example.org", "name": "Bob" }],
  "status": "open",
  "deleted": false,
  "reactions": { "👀": [{ "author": { "id": "mailto:bob@example.org", "name": "Bob" }, "time": "2026-09-28T14:40:00Z" }] },
  "conflicts": {}
}
```

- `author` and `created` come from the `create` event.
- `editedBy` is `{ author, time }` from the event that wrote the current `body` if that event is an `edit`, and `null` otherwise (§2.4). When `body` is conflicted, that is the head its provisional value comes from.
- For suggestions, `replacement` appears as `edit.replacement`, and `appliedVersion` appears when `status` is `accepted`. `retargetedBy` is `{ author, time }` from the event that wrote the current `replacement` if that event is a `retarget`, and `null` otherwise (§4.2.1). `approvals` is described in §2.5.7. `reverts` appears only if the `create` event has it. `tags` and `links` are described in §2.5.8, and `assignees` in §2.5.9. For replies, `parent` is present and `target`, `tags`, `links`, `assignees`, and `status` are omitted.
- `reactions` is described in §2.5.7. It is present for every kind, and `{}` if there are none.
- `conflicts` maps each conflicted field name to the ids of its competing events, sorted by ascending id. The field itself holds the provisional value.

A reply whose parent is deleted, missing, or not a root SHOULD still be shown, for example under a placeholder thread.

### 2.5.7 Reactions

Each pair of an author id and a reaction is a field of its own, written only by that author's valid `react` events with that `reaction`. Its heads are found as in §2.5.2. The reaction is present if the head with the greatest id adds it, and absent if that head removes it. Reactions never conflict: only one person writes each of these fields, so concurrent heads come from the same person on two branches, and showing that as a conflict would ask them to choose between two of their own clicks.

`reactions` maps each reaction that is present for at least one author to a list of `{ author, time }`, taken from the head that added it, sorted by that head's id.

For suggestions, `approvals` lists the authors whose `👍` is present (§4.4.2), as `{ author, time, stale }`, in the same order as `reactions["👍"]`, and is `[]` if there are none. An approval is **stale** if some head of `replacement` is not an ancestor of the `react` event that added it: the replacement was re-targeted since the approver saw it, or concurrently. Edits of the body, status changes, tags, links, assignees, and `reanchor` events don't make approvals stale.

`react` events aren't counted when deciding whether an annotation was changed concurrently with its deletion (§2.5.3), or whether it is unread (§5.13).

### 2.5.8 Tags and links

Each tag of a comment or suggestion is a field of its own. It is written by the `create` event if its `tags` contains the tag, and by the valid `tag` events with that `tag`. Its heads are found as in §2.5.2. The tag is present if **any** head adds it, so a tag added concurrently with its removal stays. Each link is likewise a field of its own, one per target id, written by the `create` event if its `links` contains the target and by the valid `link` events with that `target`.

Tags and links never conflict. Unlike a body, adding a tag or a link can't overwrite anyone's work, and concurrent heads that disagree mean that one person wanted it and another didn't know they did. Keeping it is easy to undo, while a conflict would ask both to choose.

`tags` lists the present tags, and `links` the present link targets, each sorted by code point and `[]` if there are none. `links` holds only the links stored on the annotation itself. Viewers and Clients SHOULD show a link on both of the threads it relates, and SHOULD show a link to a thread that is unknown, deleted or not a comment or suggestion as unavailable rather than leave it out, since the thread may arrive later (§5.12) or be restored.

`tag` and `link` events aren't counted when deciding whether an annotation was changed concurrently with its deletion (§2.5.3), or whether it is unread (§5.13).

### 2.5.9 Assignees

Each assignee of a comment or suggestion is a field of its own, one per author id, written by the `create` event if its `assignees` has an entry with that `id`, and by the valid `assign` events whose `assignee` has that `id`. Like a tag (§2.5.8), the assignee is present if any head adds them, and assignees never conflict: two people assigning the same thread at once both want it dealt with, and one unassigning someone that another assigns concurrently is undone with one click, while dropping the assignment would lose it without anyone noticing.

`assignees` lists the present assignees as Authors, sorted by `id` by code point, and is `[]` if there are none. Each one's `name` comes from the head with the greatest id among the heads that add them, and is left out if that head gives none.

`assign` events aren't counted when deciding whether an annotation was changed concurrently with its deletion (§2.5.3). An `assign` that adds a person is counted as unread by that person, and by no one else (§5.13).

## 2.6 Example

Ada comments. Then, on two branches, Ada edits the body while Bob resolves the thread and also edits the body:

```text
e1 create  (Ada)  body "Is this tight?"          after []
e2 edit    (Ada)  body "Is this bound tight?"    after [e1]
e3 status  (Bob)  status resolved                after [e1]
e4 edit    (Bob)  body "Tight — see Lemma 4."    after [e3]
```

- `status` has one head, e3, so the thread is `resolved`.
- `body` has heads e2 and e4, which are concurrent, so it is conflicted. Its provisional value comes from whichever of e2 and e4 has the greater id.

Ada resolves the conflict:

```text
e5 edit (Ada) body "Is this bound tight? — Tight, see Lemma 4." after [e2, e4]
```

Now `body` has the single head e5.

## 2.7 Identity

`author.id` is a stable string that identifies a person across events and tools. It SHOULD be a URI, such as `mailto:ada@example.org` or `https://github.com/ada`. `name` is a display name. Author ids are compared as exact strings.

If the user hasn't configured an identity for annox and the document is in a git repository, clients SHOULD default `author.id` to `mailto:` followed by git's `user.email`, and `name` to git's `user.name`.

annox doesn't authenticate authors. Anyone who can write the files can write events under any id. Signed events may be added later as an extension.

## 2.8 Body format

`body` is CommonMark. Clients that can't render Markdown SHOULD show the raw text, which is readable as is. Mentions such as `@ada` are plain text. v1 defines no structured mentions: to make a thread someone's to deal with, assign it to them (§2.4). Clients MUST NOT execute scripts found in a body, and SHOULD sanitize or strip raw HTML before rendering it.

## 2.9 Extensibility

- Readers MUST ignore fields they don't recognize.
- Fields added by tools that aren't part of this specification MUST be placed in an `ext` object, keyed by a reverse-domain name, e.g. `"ext": { "org.example.review": { "priority": 2 } }`.
- New event types and kinds are added only by versions of this specification. Readers treat unrecognized ones as described in §2.4.
