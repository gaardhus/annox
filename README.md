<p align="center">
  <img src="assets/annox-header.svg" alt="annox" width="400" height="128">
</p>

<p align="center">
  <i>
    An open standard for portable document annotations — highlights, comments, and suggestions — that any editor can support.
  </i>
</p>

annox splits the problem the way LSP does: a portable **data format** that tools can read and write directly, and an optional **protocol** that lets editors talk to an annotation server instead of each editor integrating with each backend.

> [!WARNING]
> **Status:** spec version 0.2 (draft). Expect incompatible changes before 1.0. See [`spec/`](spec/README.md) and the [changelog](spec/CHANGELOG.md).

## How it works

A review goes through four steps. Whoever acts, a person in an editor or an agent at the command line, each action writes one event file to `.annox/`.

<p align="center">
  <img src="assets/annox-workflow.svg" alt="The annox review workflow: annotate, discuss, decide, and share. Every action writes one immutable event file to .annox/." width="972">
</p>

Here it is in Neovim: replying to a comment, commenting on a selection, accepting a suggestion, and suggesting edits as you type.

<p align="center">
  <img src="assets/nvim-demo.gif" alt="annox in Neovim: replying to a comment, commenting on a selection, accepting a suggestion, and suggesting edits in suggestion mode" width="972">
</p>

To try it, [`examples/`](examples/) has two documents, already reviewed by two authors. `proposal.md` is short, with open, approved, resolved, accepted, rejected, and orphaned annotations, and a few reactions. `postmortem.md` is more advanced: three annotations on the same sentence, multi-line rewrites, a deletion, an accepted suggestion with a revert waiting for review, a withdrawn suggestion, one gone stale after the author edited the text and one orphaned after they removed it, a long thread with an @mention, an edited comment and a deleted reply, tagged threads, including a root cause linked to the action item that fixes it, and threads assigned to the reviewer and to the agent. Open either in an editor with annox, or run `annox report --verbose` in that directory.

## Reference implementation

Editors talk to one server, and the CLI and agents work on the files directly:

<p align="center">
  <img src="assets/annox-architecture.svg" alt="Editors connect to annox lsp (§6). The server, CLI and annox mcp write events to .annox/ (§5). Share them through git or sync servers live over WebSocket via annox hub (§7)." width="972">
</p>

A Rust reference implementation lives in [`crates/`](crates/). It covers every section:

| Spec           | Implemented in                             | Tested by                                        |
| -------------- | ------------------------------------------ | ------------------------------------------------ |
| §2 Data model  | `annox-core` (`event`, `replay`)           | replay vectors, reverse-order replay             |
| §3 Anchoring   | `annox-core` (`text`, `anchor`)            | anchoring vectors, worked example                |
| §4 Suggestions | `annox-core` (`suggestion`) and the server | suggestion vectors, accept/revert end-to-end     |
| §5 Storage     | `annox-core` (`storage`, `ops`)            | storage vectors, moves and publishing end-to-end |
| §6 Protocol    | `annox-lsp` (`annox lsp`)                  | in-process LSP tests, headless Neovim            |
| §7 Sync        | `annox-sync` (`annox hub`, replica)        | hub over WebSockets, two servers syncing         |

Crates:

- **`annox-core`** is the library. It covers normalization, anchoring (§3), suggestions (§4), event replay (§2), and storage (§5). Its conformance tests run every vector in [`spec/tests/`](spec/tests/).
- **`annox-sync`** has the sync hub and replica (§7).
- **`annox-lsp`** builds the `annox` binary. `annox lsp` runs the language server (§6) over stdio, and `annox hub` runs a sync hub.

Install the latest `annox` binary on Linux or macOS (Apple silicon) into `~/.local/bin`. Add `--skill` to also install the [agent skill](#agents) for Claude Code and other agents, and see `--help` for the version and directories. It verifies the download against the release's `SHA256SUMS`, and puts the man pages in `~/.local/share/man`, for `man annox` and `man annox-<command>`.

```sh
curl -fsSL https://gaardhus.github.io/annox/install.sh | sh
curl -fsSL https://gaardhus.github.io/annox/install.sh | sh -s -- --skill
```

On Windows, `install.ps1` does the same, and also adds `~\.local\bin` to your user `PATH` (unless you pass `-NoModifyPath`). See `-Help` for its options.

```powershell
powershell -ExecutionPolicy ByPass -c "irm https://gaardhus.github.io/annox/install.ps1 | iex"
powershell -ExecutionPolicy ByPass -c "& ([scriptblock]::Create((irm https://gaardhus.github.io/annox/install.ps1))) -Skill"
```

Later, `annox update` installs the newest release over the binary you run it from, and also updates the skill if it's installed. Pass `--version vX.Y.Z` to pick a release.

To build from source with `cargo build --release`, see [Contributing](#contributing).

The server implements:

- **For plain LSP editors (§6.5):** diagnostics, inline counts, Markdown threads and suggestion diffs on hover, and workspace symbol search across annotated files. Code actions highlight selections, approve or remove approval, accept or reject suggestions, and resolve or reopen threads.
- **For annox-aware plugins (§6.6):** every `annox/*` extension method. That covers creating, replying, editing, publishing local drafts, setting status, accepting and bulk-accepting, re-targeting, re-attaching, deleting and restoring, resolving conflicts (including reverting an accepted edit), moving documents, and history. It pushes `annox/didChangeAnnotations` after every change.

Edits always go through `workspace/applyEdit`, and the status event is written only once the editor confirms. The server picks up outside changes to `.annox/`, such as a `git pull`. It uses the editor's file watching where available, and otherwise checks every second. It offers to create a workspace when you add the first annotation outside one.

## Command line

The `annox` binary also reads and writes annotations directly. Text is targeted by quoting it, not by offsets, and an ambiguous quote is an error that lists where it occurs. Commands print text for people: `annox list` the threads under each document, with their ids, `annox report` a line per document (per author with `--by author`, broken down by status with `--verbose`), `annox history` a line per event, and the write commands what they did. With `--json`, every command prints JSON instead, for scripts and agents; set `ANNOX_OUTPUT=json`, or `"output": "json"` in [`config.json`](#configuration), to make that the default.

<!-- annox -h -->
```text
Review comments and suggested edits, stored next to your files in `.annox/`

Usage: annox [OPTIONS] [COMMAND]

Read:
  list       Print the threads on FILE, or on every document
  show       Print one annotation and its thread
  report     Summarize the annotations of FILE, or of every document, one line per document or author
  history    Print who did what to a thread (the annotation and its replies), and when, oldest first
  log        Print what everyone did to the annotations of FILE, or of every document, oldest first
  blame      Print each line of FILE with its last git commit, and who suggested and accepted the suggestions in it
  watch      Print threads others changed for you as they change, until stopped

Annotate:
  comment    Comment on a quote in FILE
  highlight  Highlight a quote in FILE: a comment with no body
  suggest    Suggest a replacement for a quote in FILE
  reply      Reply to a comment or suggestion
  edit       Change the body of an annotation or reply
  tag        Tag a comment or suggestion, or remove tags; a tag must be declared first (see `annox tags`)
  link       Link two threads (comments or suggestions) as related, or unlink them
  assign     Assign a comment or suggestion to people, or unassign them; a person must be declared first (see `annox people`)

Review:
  status     Set a status: open or resolved (comments), open, rejected or withdrawn (suggestions)
  react      React to an annotation or reply with an emoji; 👍 on a suggestion approves it
  accept     Apply a suggestion to its file and mark it accepted
  revert     Undo an accepted suggestion with a new suggestion that restores the original text, or the open one that already does
  retarget   Move an open suggestion to new text, with a reviewed replacement
  reattach   Move an open comment to new text
  delete     Hide an annotation (its events are kept)
  restore    Undo a delete
  read       Mark threads read, so `annox list --unread` stops listing them until someone changes them again

Workspace:
  init       Create a workspace in DIR (default: the current directory)
  tags       Print the workspace's declared tags and how many threads have each, or declare one
  people     Print the workspace's declared people and how many open threads are assigned to each, or declare one
  commit     Commit the uncommitted annotation events to git, and nothing else

Servers:
  lsp        Run the language server over stdio (spec §6)
  hub        Run a sync hub for sharing workspaces (spec §7)
  mcp        Run an MCP server over stdio, for agents

Other:
  config     Print the settings in effect here, such as who write commands write as, and where each comes from
  update     Install the latest release over this binary, and the agent skill wherever it's installed

Options:
      --json     Print JSON instead of text [default: text, unless ANNOX_OUTPUT or the config file say json]
  -h, --help     Print help (see more with '--help')
  -V, --version  Print version
```
<!-- /annox -h -->

Run `annox help COMMAND` for a command's options. To review a draft, quote the text each annotation is on:

```sh
annox comment paper.md --quote "the bound is tight" --body "Cite Lemma 4?"
annox suggest paper.md --quote "teh" --replace "the" --body "typo"
annox list paper.md
```

To answer a review, take the ids from `annox list`:

```sh
annox list --unread                       # the threads others changed since you last read them
annox reply COMMENT_ID --body "Fixed."
annox status COMMENT_ID resolved
annox react SUGGESTION_ID 👍              # 👍 on a suggestion approves it
annox accept SUGGESTION_ID
annox revert SUGGESTION_ID                # changed your mind: suggests the original text back
```

To relate threads, tag them, or link two that are about the same thing:

```sh
annox tags --declare proof --description "Check the argument"   # declare a tag once per workspace
annox tag COMMENT_ID proof
annox link COMMENT_ID SUGGESTION_ID       # shows on both threads
annox list --tag proof                    # threads with that tag
annox list --linked COMMENT_ID            # threads linked to that one
annox list --author urn:agent:claude --since 2026-09-01   # by author, created from that UTC day on (--until too)
```

To say who should deal with a thread, assign it:

```sh
annox people --declare ada --id mailto:ada@example.org --name Ada   # declare a person once per workspace
annox people --declare sam                # declare yourself, with your configured identity
annox assign COMMENT_ID ada               # or @ada, or several: ada,claude
annox comment paper.md --quote "tight" --body "Check this." --assign ada
annox list --assigned                     # the open threads assigned to you
annox list --assignee ada                 # assigned to ada (--unassigned: to no one)
```

To keep track of a workspace:

```sh
annox list paper.md --quote "the bound is tight"   # everything on that text, closed annotations too
annox list paper.md --lines 1,20                   # everything on lines 1 to 20
annox blame paper.md                               # git blame, plus who suggested and accepted each change
annox log --follow                                 # every event, by anyone, as it's written
annox report --by author --verbose                 # who has what open, broken down by status
annox commit --dry-run                             # what `annox commit` would commit
```

`git blame` credits a line to whoever committed it, which after an accept is usually the person who accepted the suggestion, not the one who made it. `annox blame` prints what `git blame` says of each line, including changes not committed yet, and under it the accepted suggestions whose text is on that line: what each replaced, who suggested it, and who accepted it and when. It finds a suggestion's text the way `list --quote` does, so it's a best guess: text edited since it was accepted isn't credited, and the same words put in elsewhere can be taken for it. It only reads git. Outside a repository it still lists the suggestions.

Tags are declared in `.annox/annox.json`, so everyone tags with the same words: `annox tag` refuses a tag that isn't declared, and `annox tags` lists the declared ones and how many threads have each. People are declared there too, each under a short handle: `annox assign` refuses someone who isn't declared, and `annox people` lists the declared ones and how many open threads each has. A thread can have several assignees. Being assigned makes a thread unread for you, and only for you. Resolving a thread leaves it assigned, which is why `annox list --assigned` lists open threads unless you ask for others with `--status`. A link has no direction. Both threads list it as `linked`, so `annox link A B --remove` unlinks them from either side.

A link between a draft and a shared thread stays on the draft. To link a new shared thread to a draft, create the thread first and then use `annox link`. If a draft's history names another draft, publish the other draft first or publish both together. Removing a link leaves the earlier event in the history. Neovim and VS Code list any additional drafts, including those in closed files, and ask before publishing them together.

`annox list --unread` lists the threads others changed since you last read them, and every entry says whether it's `unread`. `annox read` marks threads read, and writing to a thread does too. What each author id has read is kept in the git-ignored `.annox/local/read.json`, so an agent with its own id (below) has its own unread list, and its reading doesn't mark anything read for you. `list --as ID` reads as another id.

Write commands use `--author`/`--name`, or `ANNOX_AUTHOR`/`ANNOX_AUTHOR_NAME`, and otherwise your [configured identity](#configuration). Give an agent its own id, for example `ANNOX_AUTHOR=urn:agent:claude`, so its annotations are distinguishable from yours. A running `annox lsp` picks up the changes, so they appear in the editor.

`annox init` creates `.annox/` at the project root, which is meant to be committed so collaborators see the annotations. Every change is a new file there, so they add up between commits. `annox report` counts them, and `annox commit` commits just those files, with a message summarizing them, and leaves anything else you've staged alone. It doesn't push. `--dry-run` prints what it would commit. The editor plugins have the same command, which lets you edit the message first. To keep them to yourself, use `annox init --local`. It adds `*` to `.annox/.gitignore`, so git ignores the whole folder. To share them later, delete that line.

### Agents

[`harnesses/skills/annox/`](harnesses/skills/annox/SKILL.md) is a skill that teaches an agent the CLI and how to use it well: suggest instead of editing text you own, and answer comments in their threads. Install it with `install.sh --skill` (see [above](#reference-implementation)). That puts it in `~/.claude/skills` for Claude Code, and in `~/.agents/skills`, which Codex, Gemini CLI, Copilot CLI, Cursor, OpenCode, and pi read. Pass `--skill-dir DIR` to install it only in `DIR`. Or link it into your skills from a checkout:

```sh
ln -s "$PWD/harnesses/skills/annox" ~/.claude/skills/annox
ln -s "$PWD/harnesses/skills/annox" ~/.agents/skills/annox
```

For agents that can't run shell commands, `annox mcp` serves the same commands as MCP tools over stdio:

```sh
claude mcp add annox -- annox mcp --author urn:agent:claude --name Claude
```

It works on the directory it's started in, or the one given with `--root`.

#### Live: let the agent pick up threads as you write them

`annox watch` prints the threads others changed for you, as they change, each as `annox show` prints it, or with `--json`, one JSON line each: already unread ones first, then each new comment or reply once it has been unchanged for `--settle` milliseconds (default 2000). With `--mention @claude`, only threads that mention `@claude` or that the agent wrote in. With `--assigned`, also the threads assigned to the agent, so assigning a thread to it hands it the work. Your own changes and threads you've marked read don't count, so an agent watching as itself never wakes itself up.

```sh
ANNOX_AUTHOR=urn:agent:claude annox watch --mention @claude --assigned
```

For a feed of everything that happens, by anyone, your own changes included, use `annox log --follow` (add `--json` for one JSON line per event). It doesn't use read state, so don't point an agent at it: it would see, and answer, its own replies.

Anything that can read lines can drive an agent with `annox watch --json`. In Claude Code, ask the agent to run that command with its Monitor tool and handle each thread as it arrives.

`annox mcp --channel` does the same through a [Claude Code channel](https://code.claude.com/docs/en/channels-reference): it pushes the threads into the running session, which handles them without being prompted. Channels are a research preview, so a custom one has to be loaded explicitly:

```sh
claude mcp add annox -- annox mcp --author urn:agent:claude --name Claude --channel --mention @claude --assigned
claude --dangerously-load-development-channels server:annox
```

Then comment `@claude …` in your editor and save. The agent reads files on disk, so it can't quote text you haven't saved yet. Its replies and suggestions appear in your editor as it writes them. Whoever can add annotations to the workspace can address the agent this way, collaborators through git or a sync hub included, so only use it in workspaces whose collaborators you trust with your session.

In [Codex CLI](https://developers.openai.com/codex/cli/), run the [Codex watcher](harnesses/README.md#codex) in a second terminal to queue threads mentioning `@codex` in an existing session. Stop the watcher with Ctrl+C.

In GitHub Copilot CLI, install the [experimental extension](harnesses/README.md#copilot-cli) and run `/annox-watch` to queue threads mentioning `@copilot` in the current session. Run `/annox-watch off` to stop.

In [pi](https://pi.dev), the [annox extension](harnesses/pi/README.md) does the same: start pi with `--annox-watch=@pi`, or run `/annox-watch` in a session.

In [OpenCode 2](https://opencode.ai), install the [annox server plugin](harnesses/opencode/README.md) and run `/annox-watch` to answer threads mentioning `@opencode`. Run `/annox-watch off` before leaving because the server can keep watching after you close the terminal.

For [Antigravity CLI](harnesses/README.md#antigravity-cli), start a dedicated streaming session with `python3 /path/to/annox/harnesses/live/watch.py antigravity`. Mention `@antigravity` in a comment and save.

### Agent Client Protocol (ACP)

The [ACP watcher](harnesses/README.md#acp) connects annox to compatible agents without a custom extension. It starts a dedicated session in your project and sends the agent each matching thread ID. Use the Gemini CLI or Cursor presets, or pass an ACP server command after `--acp`.

```sh
python3 /path/to/annox/harnesses/live/watch.py gemini
```

Wait for “session ready”, then comment `@gemini Can you clarify this?` and save. Press Ctrl+C to stop.

## Live sync

To share annotations live instead of only through git, run a hub and point the workspace at it:

```sh
annox hub --data ~/annox-hub --listen 127.0.0.1:7878 --token-file ~/.annox-hub-token
```

In `.annox/annox.json`, which is safe to commit:

```json
{ "format": 1, "sync": { "url": "wss://hub.example.org/w/my-paper" } }
```

Each user adds the hub to their [credentials file](#configuration), which is never committed:

```json
{ "hubs": { "wss://hub.example.org/w/my-paper": { "token": "…" } } }
```

The hub prints each connection as it opens and closes, and anything it refuses, to stderr. With `--verbose` it also prints the events each connection pushes, and their authors, but never what they say. The server syncs only with hubs listed there. Remote hubs must use `wss://`, and plain `ws://` is accepted only to localhost. The hub itself speaks plain WebSocket, so put it behind a TLS-terminating proxy to serve `wss://`. Sync and git work together. Events received from the hub are kept in the git-ignored `.annox/synced/`, so `git status` only lists the events you wrote, and pulling a collaborator's commit never collides with events that sync already delivered. Each person commits their own events. Collaborators' cursors appear in the editor as presence (§7.8). The hub doesn't implement read-only access yet.

## Editor support

- **Neovim:** [`editors/nvim/`](editors/nvim/README.md) is a plugin covering the full workflow: highlights, comments and suggestions, threads, accept and reject, suggestion mode, local drafts, re-targeting, conflict resolution, and history.
- **VS Code:** [`editors/vscode/`](editors/vscode/README.md) is an extension with the same workflow, showing annotations as native comment threads beside those of other providers. Each release attaches it as a `.vsix`.
- **Zed:** [`editors/zed/`](editors/zed/README.md) shows inline counts and threads on hover. Use workspace symbols to find annotations and code actions to review them. Optional tasks let you comment, highlight, suggest edits, reply, and commit from Zed.
- **Any other LSP editor:** point it at `annox lsp` for the plain-LSP features. It accepts `initializationOptions` of the form `{ "annox": { "author": { "id": "…", "name": "…" }, "diagnostics": "full", "inlayHints": true } }` (§6.2). All are optional. Diagnostic modes are `full` (default), `compact` (Zed default) and `off`.

## Configuration

annox reads configuration from four places:

| Where                              | Scope                    | Settings                                                                                              |
| ---------------------------------- | ------------------------ | ----------------------------------------------------------------------------------------------------- |
| `.annox/annox.json`                | The workspace, committed | `format` and `sync.url`, the hub to sync with (see [Live sync](#live-sync))                           |
| `~/.config/annox/config.json`      | You, on every workspace  | `author`, your identity, and `output`, what the CLI prints                                            |
| `~/.config/annox/credentials.json` | You, never committed     | `hubs`, a token per hub URL (see [Live sync](#live-sync))                                             |
| Editor settings                    | One editor               | The LSP `initializationOptions` above, or the [Neovim plugin's options](editors/nvim/README.md#setup) |

The user files live under `$XDG_CONFIG_HOME/annox/` when it's set. `ANNOX_CONFIG_FILE` and `ANNOX_CREDENTIALS_FILE` point at a file elsewhere. A missing file is the same as an empty one.

`annox config` prints the settings in effect in the current directory and where each comes from: the identity write commands use, what the CLI prints, the workspace's format and hub, and whether you have credentials for that hub (never the token itself). It also lists the files it read them from, and says if one is missing or invalid.

`config.json` sets the identity your annotations are written as, and with `"output": "json"`, makes the CLI print JSON unless `ANNOX_OUTPUT=text` says otherwise:

```json
{ "author": { "id": "mailto:ada@example.org", "name": "Ada Lovelace" }, "output": "json" }
```

The identity is taken from the first of these that is set:

1. The command: `--author`/`--name` for the CLI and `annox mcp`, or the editor's `author` option for `annox lsp`.
2. `ANNOX_AUTHOR` and `ANNOX_AUTHOR_NAME`.
3. `author` in `config.json`.
4. Git's `user.email` and `user.name`, as `mailto:` plus the email.

A name alone only renames the identity from the next step down. An id without a name stands on its own, so an agent's `ANNOX_AUTHOR=urn:agent:claude` never picks up your name. If `config.json` is invalid, the CLI refuses to write, and `annox lsp` logs a warning and uses git's identity.

## Contributing

Contributions are welcome. [`CONTRIBUTING.md`](CONTRIBUTING.md) covers building and testing, changing the spec, and commit conventions. For anything bigger than a small fix, please open an issue first.
