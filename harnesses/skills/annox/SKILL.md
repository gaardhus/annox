---
name: annox
description: Read and write annox annotations — review comments and suggested edits stored in a project's `.annox/` directory. Use when a project has an `.annox/` directory and the user asks you to review, proofread, or give feedback on a document, to address or answer review comments, or to propose edits for them to accept rather than editing the file directly. Also use when the user mentions annox, annotations, suggestions, or review threads on a file.
---

# annox

annox stores comments and suggested edits beside the files they're about, in `.annox/`. The user reviews them in their editor: they see your comments in context, and accept or reject each suggestion. Use it whenever the user should decide on a change, not you.

Use the `annox` CLI through the shell. Commands print text for people, or JSON with `ANNOX_OUTPUT=json` (set below) or `--json`; this skill describes the JSON. If the `annox` MCP server is connected, its tools (`list_annotations`, `comment`, `suggest`, …) do the same things with the same arguments; use whichever is available.

## Identity

Write as yourself, not as the user, so your annotations are distinguishable from theirs. Use `urn:agent:` followed by your harness's name in lowercase, and the same id every time, so all your annotations share one author: `urn:agent:claude` for Claude Code, `urn:agent:codex`, `urn:agent:antigravity`, `urn:agent:gemini`, `urn:agent:copilot`, `urn:agent:cursor`, `urn:agent:opencode`, `urn:agent:pi`. Set it, and JSON output, once per shell command, or export them:

```sh
export ANNOX_AUTHOR=urn:agent:claude ANNOX_AUTHOR_NAME=Claude ANNOX_OUTPUT=json
```

The MCP server may already be started with an identity; then you don't need to set one. `annox config` prints the identity the CLI writes as, and where it comes from.

## Reading

```sh
annox list                  # open annotations in every document
annox list paper.md         # one file
annox list --all            # also resolved, accepted, rejected, withdrawn, deleted
annox list --closed         # also resolved, accepted, rejected, withdrawn, but not deleted
annox show ID               # one annotation and its thread
annox history ID            # who did what to a thread (replies included), and when
annox report                # counts per document: open, closed, orphaned, stale
annox report --by author    # who wrote what: suggestions, comments and replies per author
annox list --unread         # threads others changed since you marked them read, closed ones too
```

Filter instead of reading everything. Filters combine:

```sh
annox list --kind comment --others   # review comments from other people
annox list --mine --kind suggestion  # your own suggestions
annox list --broken                  # orphaned, or suggestions that can't be applied
annox list --status resolved         # only these statuses (comma-separated)
annox list --author ID / --not-author ID
annox list paper.md --quote TEXT     # everything on this text, closed too: check before commenting
annox list paper.md --lines 10,20    # everything on these lines, closed too
annox list --tag proof               # threads with these tags (comma-separated: all of them)
annox list --linked ID               # threads linked to this one
annox tags                           # the workspace's declared tags, and how many threads have each
annox list --assigned                # open threads assigned to you
annox list --assignee ada            # assigned to these people (handles or ids, comma-separated: any); --unassigned
annox people                         # the workspace's declared people, by handle, and their open threads
annox blame paper.md -L 10,20        # each line's git commit, and who suggested and accepted the suggestions in it
```

`--mine`, `--others`, `--assigned` and `--unread` use your identity (see above). Every entry and reply has `unread`: whether it has changes by others you haven't marked read. Your read state is your own: the user's isn't affected by what you read.

Each entry has `id`, `path`, `kind` (`comment` or `suggestion`), `status`, `author`, `body` (null for a highlight), `quote` (the text it's attached to, as it reads now), `line`, `resolution`, `editedBy` (who last changed the body and when, or null), and `replies`. Entries with tags have `tags`, entries assigned to people have `assignees` (each with `id` and `name`), and entries linked to other threads have `linked`, their ids. Suggestions also have `replacement` and `applicable`, and `reverts` if they undo an accepted suggestion. Accepted ones have `acceptedBy`, who accepted it and when.

- `resolution: "orphaned"` means the quoted text is gone from the file. Fix it with `reattach` or `retarget` (below), or tell the user. If it has `suggested` (where the text probably went, as `line`, `quote`, and `score`: the share of its words found there), check that the suggested quote is the same passage reworded, then use `--suggested`. When it's unclear, ask the user rather than guessing.
- `applicable: false` means the suggestion can't be applied as is. Use `retarget` to fix it.

## Writing

You target text by **quoting it exactly** as it appears in the file, including punctuation and markup. No line numbers or offsets.

```sh
annox comment paper.md --quote "the bound is tight" --body "Is this proved? Cite Lemma 4."
annox highlight paper.md --quote "the bound is tight"   # a comment with no body
annox suggest paper.md --quote "teh bound" --replace "the bound" --body "Typo."
annox reply ID --body "Done in §3."
annox status ID resolved            # comments: open | resolved
annox status ID withdrawn           # suggestions: open | rejected | withdrawn
annox react ID 👍                   # approve a suggestion; --remove takes it back
annox edit ID --body "…"            # change your own comment
annox tag ID proof                  # tag a thread; --remove takes it off
annox link ID OTHER_ID              # two threads about the same thing; --remove unlinks them
annox assign ID ada                 # who should deal with it; --remove unassigns
annox retarget ID --quote "new text" --replace "…"   # move a suggestion to new text
annox reattach ID --quote "new text"                 # move a comment to new text
annox reattach ID --suggested                        # ...to its suggested location
annox delete ID / annox restore ID
```

- If the quote occurs more than once, the command fails and lists the lines. Quote a longer passage so it's unique. Use `--occurrence N` (1-based) only when longer text wouldn't be unique either.
- Quotes may span lines. Use real newlines, not `\n`.
- `--body` is Markdown. Write ≈ or "about" rather than `~`, since two single tildes strike through the text between them.
- `--local` keeps an annotation private to this machine, as a draft. Use it only if the user asks. Links between drafts and shared threads stay on the draft. To link a new shared thread to a draft, create it first and then use `annox link`.
- `comment`, `highlight` and `suggest` take `--tag TAG`, `--link ID` and `--assign PERSON` (repeatable) to tag, link or assign the new annotation as you make it.

## How to work

- **Suggest, don't edit, when the user owns the text.** For prose, papers, and docs under review, make suggestions instead of editing the file. Edit the file directly only if the user asks you to.
- **Make one suggestion per change.** The user accepts or rejects each suggestion as a whole, so each should be a change they might want on its own. If they could want this change without that one, they're separate suggestions, even in the same sentence. This holds when the user asks you to rewrite, tighten, or shorten a paragraph, and when a comment you're answering quotes the whole paragraph: write your revision, compare it with the original, and suggest each changed stretch on its own. Group changes only when one makes no sense without the other, such as a phrase you move, or a term you change everywhere it appears in a sentence. Suggest a whole sentence only when nearly every word in it changes.
- **Follow the `hint`.** When `suggest` or `retarget` returns a `hint`, the suggestion bundles separate changes or quotes words it doesn't change. `changes` lists what it should be instead, each with a `quote` and `replacement`. Unless the changes only make sense together, `retarget` the suggestion to the first and `suggest` each of the others.
- **Quote as little as possible.** Quote only the words that change, plus a word or two on either side if that's needed to make the quote unique. annox records the surrounding text itself, so you don't need extra context to keep the suggestion anchored. Start short: if the quote isn't unique, the command fails and lists the matching lines, and only then do you lengthen it. The user sees unchanged text in the quote as deleted and re-added, which hides the actual change. To fix one word, quote a few words, not the sentence. To change one sentence, quote that sentence, not the paragraph.
- **Say why** in `--body` whenever the reason isn't obvious from the change.
- **Use comments for questions and for problems you can't fix yourself.** Use suggestions for concrete replacement text.
- **Pick up where you left off.** When you come back to a document you've worked on, run `annox list --unread` to find replies to your comments and other changes since. After handling a thread, mark it read with `annox read ID` (replying or changing its status already does). Don't `annox read --all` threads you haven't handled; they'd drop off your list.
- **Answer review comments in their thread.** When the user asks you to address comments, run `annox list --kind comment --others`, then handle each one. If threads are assigned to you, `annox list --assigned` lists them: start there. Either make the change (as a suggestion, or as a direct edit if asked) and `reply` saying what you did, or `reply` explaining why not. Resolve a comment (`annox status ID resolved`) only when you've fully addressed it and it's addressed to you.
- **Don't accept suggestions unless the user asks you to.** `annox accept ID` writes the change into the file and closes the suggestion for good. If it says the suggestion was relocated, check the text at the reported line before passing `--confirmed`. To undo an accepted suggestion, `annox revert ID` suggests restoring the original text; add `--accept` only if the user asks you to undo it outright.
- **Relate threads instead of repeating yourself.** When a point you'd make comes up in two places, comment once and `link` the threads, or link yours to the existing thread on the same point. Use a tag for a group of threads, such as everything a restructuring touches. Tags must be declared: use one `annox tags` lists, and if none fits, ask the user before `annox tags --declare`, since the tags are shared with everyone working on the files.
- **Assign only when asked.** Assign a thread when the user tells you who should handle it, or to yourself when you take one on. Assigning makes the thread unread for that person. People must be declared: use a handle `annox people` lists, and ask the user before `annox people --declare`. Resolving a thread doesn't unassign anyone, so don't unassign when you're done; resolve it, or reply.
- **Don't commit unless the user asks.** `annox commit` commits the annotation files under `.annox/` and nothing else.
- **Don't change other people's annotations.** Don't edit, withdraw, or delete them. Reply instead.
- **Suggestions you make go stale if you then edit the same text yourself.** Finish your direct edits first, or check `annox list --mine --broken` afterwards and retarget what it lists.

## Watching for threads

If the user asks you to keep an eye on the document, or to answer what they write as they write it, follow the threads addressed to you with `annox watch`, using your identity (see above):

```sh
annox watch --mention @claude --assigned   # with ANNOX_OUTPUT=json, one JSON line per thread, as `annox list` prints it
```

`--assigned` adds the threads assigned to you, so the user can hand you a thread by assigning it.

Run it with a tool that reports each line as it arrives, such as a monitor or background task, not one that waits for the command to end, since it never does. If you're connected to the `annox` MCP server as a channel, threads arrive as `<channel source="annox">` events instead, and you don't need to run it.

For each thread: read what's new (entries with `unread: true`), do what it asks as described below (`reply`, or `suggest` and then `reply`), and `annox read ID` it, even if it needs nothing from you. A thread comes back when someone else changes it again. If a quote isn't found, the user may not have saved yet: reply asking them to save, rather than guessing.

## Setup

If a command says the file isn't in an annox workspace, ask the user before running `annox init` at the project root. It creates `.annox/`, which is meant to be committed; `annox init --local` keeps it out of git instead.
