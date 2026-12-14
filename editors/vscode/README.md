# annox for VS Code

A thin VS Code client for the annox language server. The server does all the annox work: storage, replay, anchoring, and conflicts. The extension shows annotations as comment threads and sends your actions.

Requires VS Code 1.100+ and the `annox` binary (see the [install script](https://github.com/gaardhus/annox#reference-implementation), or `cargo build --release` at the repository root).

## Setup

Install the `.vsix` attached to each [release](https://github.com/gaardhus/annox/releases) with **Extensions: Install from VSIX…**, or build it from this directory:

```sh
npm ci
npm run package        # writes annox-<version>.vsix
code --install-extension annox-*.vsix
```

The extension runs `annox lsp`. It finds `annox` through the `annox.path` setting, then on your `PATH`, then in `~/.local/bin`, where the install script puts it.

The extension starts when a workspace contains `.annox/annox.json`, and it attaches to the files inside it. To start annotating a project, run **annox: Initialize Workspace**. It creates the workspace at the git root of the current file, or the workspace folder if there's no git repository, after asking you to confirm.

Changes others make to `.annox/`, such as a `git pull`, show up without reloading.

## Threads

Annotations are comment threads, under their own **annox** comment provider, so they sit beside threads from other extensions such as GitHub Pull Requests. They also appear in the **Comments** panel.

- **To comment,** select text and click the **+** in the gutter, or run **annox: Comment**. Write the comment in the thread that opens, then press **Comment**, or **Save Draft** for a local-only draft.
- **To highlight,** select text and run **annox: Highlight**. A highlight is a comment with no body.
- **To reply,** type in a thread's reply box.
- **To edit a comment or reply,** use the pencil on it. On a suggestion, the pencil edits its explanation, and *Edit* in the thread's header its suggested text.
- **To delete a comment, suggestion or reply,** use the trash can on it. Deleting hides it, and the notification offers to undo that. **annox: Restore Deleted Annotation** brings back anything deleted in the file.
- **To react,** use the reaction button under a comment or reply, or click a reaction there to add or remove yours. **annox: React** reacts to the annotation under the cursor.
- **To tag a thread,** click the tag in its header, or run **annox: Tag Thread…**, and pick one of the workspace's declared tags, such as `question` or `blocking`. Picking a tag the thread has removes it. *Declare a new tag…*, or a tag that isn't declared yet, declares it in `.annox/annox.json` first, with an optional description. Threads and sidebar cards show their tags, and tagged highlights show them at the end of the line.
- **To assign a thread** to the people who should deal with it, click the person in its header, or run **annox: Assign Thread…**, and pick someone the workspace declares, under handles such as `ada`. Picking someone assigned unassigns them. *Declare someone…* declares a person in `.annox/annox.json` first, with their author id, or none for you. Threads and sidebar cards name their assignees, and being assigned makes a thread unread for you.
- **To link threads** about the same thing, in one file or across files, click the link in a thread's header, or run **annox: Link to Thread…**, and pick the other thread from every open thread in the workspace. Both threads show the link. Picking a thread already linked unlinks it. *Show Linked Threads* in the header, or *Linked threads* on a sidebar card, goes to a linked thread in any file.
- **To approve a suggestion,** click the 👍 in its thread's header, or run **annox: Approve Suggestion**. It tells other reviewers you read it and agree, without accepting it. The thread names who approved, and who approved an earlier version, before it was re-targeted. The filled 👍 withdraws your approval.
- **The buttons in a thread's header** act on the thread. A suggestion has *Accept*, *Reject*, *Approve*, and *Edit*, or *Re-target* once it's stale. A comment has *Resolve*, a closed thread *Reopen*, an accepted suggestion *Revert*, and a draft *Publish*. An orphaned comment has *Re-attach*, a conflicted annotation *Resolve Conflicts*, a linked thread *Show Linked Threads*, every open thread *Tag*, *Assign* and *Link*, and every thread *History*.
- **New changes by others** are marked: the thread's label starts with *● New*, new comments in it are labelled *new*, its end-of-line text starts with ●, and the annox view and sidebar mark it too. The status bar counts the unread threads in the workspace; click it, or run *annox: Show Unread Threads*, to pick one, in any file. Opening a thread from the annox view, the sidebar, a list, or *Show Thread* marks it read, and so do *Mark as Read* in its header, *annox: Mark All Threads as Read*, and writing to it. Expanding a thread in the editor doesn't, since VS Code doesn't report that. What you've read is kept per author id in the git-ignored `.annox/local/read.json`, so agents working in the same folder have their own. Set `annox.unread` to `false` to turn this off.
- **To fix orphans,** run *annox: Fix Annotations That Could Not Be Located* (or click the notice at the top). Pick one to move it to its suggested location or to the selection, or to resolve or reject it, or resolve every orphaned comment at once. The suggested location, where the text was reworded rather than removed, gets a dashed underline.

Resolved threads and closed suggestions stay in the panel, marked resolved. Once their text is gone, as with an accepted suggestion whose text was replaced, they leave the editor and the Comments panel, and are listed only in the annox view.

The **annox** view in the panel lists the annotations of the open files: open ones in document order, then closed ones, newest first. Click one to go to it, or, if its text is gone, to read its thread and history.

The **annox** sidebar, in the activity bar, shows the active file's annotations as cards: what each is on, or a suggestion's change as a word diff, its comment and replies, and buttons to act on it. They are grouped into *Needs attention* (orphaned, stale or conflicted), *Drafts*, *Open*, and *Closed*, which is folded. Reply in a card without opening its thread, and press Ctrl+Enter to send. The cards on the text under the cursor are outlined, and scrolled to.

In the editor, annotated text is tinted. Comments are blue and underlined, highlights (comments with no body) blue without the underline, suggestions purple, and drafts green. A stale suggestion has a wavy yellow underline, and a conflicted annotation a red one. An annotation on a point between two characters shows as ◆. The first line of each comment, or each suggested replacement, is shown at the end of its line. Annotations whose text could not be found are counted in a notice at the top of the file. Click it to pick one.

## Commands

Every command is in the command palette under **annox:**, and the common ones are in the editor's context menu under **annox**. Commands act on the thread whose button you click, or else on the annotation under the cursor, asking if there are several.

| Command                                                            | Does                                                                                                                                                                                                                                                      |
| ------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Initialize Workspace                                               | Create an annox workspace for this project and restart the server.                                                                                                                                                                                       |
| Comment / Draft Comment                                            | Open a thread on the selection, or the cursor, to write a comment or a local-only draft in. Drafts are stored in the git-ignored `.annox/local/` and marked *draft*.                                                                                      |
| Highlight                                                          | Highlight the selection: a comment with no body. Add a body later with the pencil on it.                                                                                                                                                                  |
| Suggest Replacement                                                | Suggest a replacement for the selection, or an insertion at the cursor. The prompt is pre-filled with the current text. For a selection spanning lines, the replacement opens in an editor. Save it (Ctrl+S) to send it.                                 |
| Toggle Suggestion Mode                                             | Turn suggestion mode on or off for the file (see below).                                                                                                                                                                                                  |
| Toggle Suggestion View                                             | Switch the inline layout of suggestions under the cursor. |
| Toggle Suggestion View in File                                     | Show all suggestions as blocks if any are interleaved, otherwise interleave them all. |
| Toggle Overlay                                                     | Hide or show the annotation decorations and others' cursors in every editor. Comment threads stay, commands still act on hidden annotations, and a file in suggestion mode keeps showing its own.                                                         |
| Reply / Show Thread                                                | Open the thread under the cursor.                                                                                                                                                                                                                         |
| Edit                                                               | Edit the suggested text of a suggestion in an editor beside this one, where saving sends it, or the text of a comment in its thread.                                                                                                                     |
| Accept Suggestion / Reject Suggestion                              | Accept or reject the suggestion. Accepting edits the file, and you can undo as usual. With a selection, act on every suggestion touching it.                                                                                                              |
| Approve Suggestion / Withdraw Approval                              | Approve the suggestion with a 👍, or take your approval back. Approving doesn't accept it.                                                                                                                                                              |
| React                                                              | React to the annotation under the cursor with an emoji, or remove your reaction, picked from a list that says who reacted with each.                                                                                                                    |
| Tag Thread…                                                        | Add one of the workspace's declared tags to the thread under the cursor, or remove one it has. Can declare a new tag first. |
| Assign Thread…                                                     | Assign the thread under the cursor to someone the workspace declares, or unassign someone. Can declare a new person first. |
| Link to Thread… / Show Linked Threads                              | Link the thread under the cursor to an open thread in any file, or unlink one; or go to a thread linked to it. |
| Accept All Suggestions in File                                     | Accept every suggestion as one edit that a single undo reverts. If some suggestions moved because the text around them changed, you're asked once whether to accept them too. Stale or overlapping suggestions are skipped and reported.                 |
| Reject All Suggestions in File / Resolve All Threads in File       | Reject every suggestion, or resolve every comment thread, after one confirmation. They can be reopened one by one.                                                                                                                                       |
| Resolve Thread / Reopen                                            | Resolve or reopen a thread. With a selection, Resolve acts on every comment thread touching it.                                                                                                                                                          |
| Publish Draft / Publish All Drafts in File                         | Publish local drafts. If link history requires other drafts, review their files and summaries and choose **Publish Together** or **Cancel**.                                                                                                              |
| Re-attach Comment to Selection                                     | Attach a comment whose text could not be found to the selection.                                                                                                                                                                                          |
| Re-target Suggestion at Selection                                  | Point a stale suggestion at the selection, and review its replacement.                                                                                                                                                                                   |
| Resolve Conflicts                                                  | Resolve a conflicting field by picking one of the competing values or writing a merged version. Run it again for any other conflicting fields. If an accepted suggestion loses, you're offered to revert its edit.                                       |
| Show History                                                       | Show every event of the thread.                                                                                                                                                                                                                           |
| Show All Annotations Here                                          | Show every annotation on the selection, or at the cursor, oldest first: resolved, accepted, rejected and withdrawn ones too, with their threads. An accepted suggestion shows on the text it put in.                                                     |
| Revert Accepted Suggestion                                         | Undo an accepted suggestion, now or as a new suggestion left open for review.                                                                                                                                                                             |
| List Annotations                                                   | Pick an open annotation of the file, in document order, and go to it.                                                                                                                                                                                     |
| Show Unread Threads | Pick a thread others changed since you last read it, in any file of the workspace, and go to it. |
| Mark as Read / Mark All Threads as Read | Mark the unread thread under the cursor, or every thread in the workspace, read. |
| Fix Annotations That Could Not Be Located                          | Move an orphan to its suggested location or the selection, resolve or reject it, or resolve every orphaned comment.                                                                                                                                       |
| Commit Annotations                                                 | Commit the workspace's annotation files to git, and nothing else. It shows how many there are and asks you to confirm or edit the message, which summarizes them. It doesn't push.                                                                        |
| Restart Server                                                     | Restart `annox lsp`.                                                                                                                                                                                                                                      |

No keys are bound by default except Ctrl+Z in suggestion mode. To bind your own, open **Preferences: Open Keyboard Shortcuts** and search for `annox`. For example, in `keybindings.json`:

```json
{ "key": "ctrl+alt+m", "command": "annox.comment", "when": "editorTextFocus && annox.inWorkspace" },
{ "key": "ctrl+alt+s", "command": "annox.suggest", "when": "editorHasSelection && annox.inWorkspace" },
{ "key": "ctrl+alt+a", "command": "annox.acceptSuggestion", "when": "editorTextFocus && annox.inWorkspace" }
```

## Suggestion mode

**annox: Toggle Suggestion Mode**, or the pencil in the editor title bar, turns the file into suggestion mode, like "Suggesting" in online editors. You edit as usual, and once you stop typing for a moment, or save, your edits become suggestions and the file goes back to its original text. The file never contains suggested text, so saving is always safe.

- Inline suggestions show deletions struck through and insertions in green. By default, when a suggestion keeps at least a quarter of the words (counting whichever version has more words), each change appears in place. Nearby changes separated by punctuation, spaces or one short word appear together. Heavier rewrites show all the old text followed by all the new text, with changed words tinted more strongly.
- With `editor.wordWrap` enabled, insertions and labels use VS Code’s inlay hints so they wrap with the text. The theme sets their colors. Hover to read a shortened insertion, or set `editor.inlayHints.maximumLength` to `0` to show full hints across VS Code. If hints aren’t always on, insertions appear as `…` and end-of-line labels are hidden.
- Annox reads the configured wrap setting. **Toggle Word Wrap** (Alt+Z or Option+Z) changes the current editor temporarily and leaves the insertion style unchanged. Markdown defaults to wrapping. To use green insertions in Markdown, set `"editor.wordWrap": "off"` inside the `"[markdown]"` section of settings.json.
- **Toggle Suggestion View** switches the layout at the cursor. **Toggle Suggestion View in File** overrides individual choices for the file. Closing the document or changing `annox.suggestionView` clears these overrides.
- Changes are widened to whole words: changing `pd` to `pl` suggests `pd` → `pl`, not `d` → `l`.
- Typing next to a suggestion you made in this session extends it. Delete a word and type its replacement right there, and you get one suggestion.
- To change text you've already suggested, use **Edit** on it. The inline green text can't hold the cursor.
- Ctrl+Z (Cmd+Z) undoes your last suggestion, instead of undoing edits to the file.
- Accepting a suggestion still edits the file.
- Suggestions are shared right away. Suggestion mode has no private-draft variant.

While suggestion mode is on, the status bar shows **Suggesting**, and the context key `annox.suggesting` is true.

When the workspace syncs through a hub, collaborators' cursors appear with their names, and your own cursor is shared unless `annox.presence` is off.

## Settings

| Setting                   | Default | Meaning                                                                                                                            |
| ------------------------- | ------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| `annox.path`              | `""`    | The `annox` binary. If empty, it's looked up on `PATH` and in `~/.local/bin`.                                                      |
| `annox.author.id`         | `""`    | Your author id, e.g. `mailto:you@example.org`. If empty, the server uses `~/.config/annox/config.json`, then your git identity. |
| `annox.author.name`       | `""`    | Your display name.                                                                                                                 |
| `annox.presence`          | `true`  | Share your cursor with collaborators on a sync hub.                                                                                |
| `annox.labels`            | `true`  | Show comment text and suggested replacements at the end of lines.                                                                 |
| `annox.inlineSuggestions` | `true`  | Show suggestions inline by default. Set to `false` to show them inline only in suggestion mode. |
| `annox.suggestionView`    | `"auto"` | Choose `"interleaved"`, `"blocks"`, or `"auto"`. Set a number from 0 to 1 in settings.json to change the fraction of words required for interleaving. At least one word must match even at 0. |
| `annox.wordDiff`          | `true`  | Tint the words that changed on both sides of a suggestion shown as blocks.                                       |
| `annox.unread` | `true` | Mark threads others changed since you last read them. Off, it forgets what you've read, so turning it back on starts with nothing unread. Restarts the server. |
| `annox.markReadOnOpen` | `true` | Mark a thread read when you open it from the annox view, the sidebar, a list, or *Show Thread*. |
| `annox.suggestionDelay`   | `750`   | In suggestion mode, the pause in milliseconds after which your edits become suggestions.                                          |

The colors can be changed in `workbench.colorCustomizations`: `annox.commentBackground`, `annox.suggestionBackground`, `annox.draftBackground`, `annox.pointForeground`, `annox.deletionForeground`, `annox.insertionForeground`, `annox.labelForeground`, `annox.mentionForeground`, `annox.presenceForeground`, `annox.presenceBackground` and `annox.unreadForeground`.

## Tests

```sh
npm ci
npm run check          # type check
npm run test:unit      # suggestion mode's diffing
cargo build -p annox-lsp
ANNOX_BIN=$PWD/../../target/debug/annox npm run test:e2e
```

The end-to-end test downloads VS Code into `.vscode-test/` and runs it against a real `annox lsp` in a temporary workspace. On a machine without a display, run it under `xvfb-run -a`.
