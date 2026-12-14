# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.21.0](https://github.com/gaardhus/annox/compare/v0.20.0...v0.21.0) - 2026-12-14

### Added

- *(cli)* Filter annotations by creation date
- *(nvim)* Filter the annotation list by tag, author and date
- *(nvim)* Filter the annotations shown in the document
- *(core)* Assign threads to declared people
- Let agents pick up threads assigned to them
- *(nvim)* Assign threads and filter by assignee
- *(vscode)* Assign threads to people
- *(zed)* Add tasks to assign threads
- *(cli)* List only highlights with --kind highlight
- *(nvim)* Filter annotations by kind

## [0.20.0](https://github.com/gaardhus/annox/compare/v0.19.0...v0.20.0) - 2026-12-13

### Breaking changes

- *(core)* Replace label with declared tags: `label` is gone from events, derived state, the protocol
and the CLI (`--label`, `edit --label`); `annox edit` requires `--body`.

### Added

- *(core)* Link related threads
- *(lsp)* Identify annotations in workspace symbols
- *(nvim)* Tag, link and open related threads
- *(vscode)* Tag, link and go to related threads
- *(zed)* Add tasks to tag and link threads
- *(nvim)* Focus the thread window when it opens
- *(editors)* Confirm linked drafts before publishing them together

### Documentation

- Match the reference diagram to the review workflow

## [0.19.0](https://github.com/gaardhus/annox/compare/v0.18.1...v0.19.0) - 2026-12-13

### Breaking changes

- *(lsp)* Reserve annox.lsp.* for server commands: Replace annox.* with annox.lsp.* in hardcoded LSP
command IDs. Editor commands and annox/ requests are unchanged.

### Added

- Point out suggestions that bundle separate changes
- Let OpenCode 2 answer live annox threads
- Print the changes a suggestion splits into at up to 100 characters
- Add live replies for Codex, Copilot, Antigravity and ACP agents
- Show labels, reply counts and stale text in review hovers
- Approve suggestions through LSP code actions
- Highlight selections through LSP code actions
- Show annotation counts as LSP inlay hints
- Find open annotations through workspace symbols
- Support compact language server diagnostics
- Add a Zed extension and local installation recipe
- Add Zed tasks for writing and committing annotations
- Add editor and agent dropdowns and a Zed guide to the site
- Highlight active sections in nested documentation outlines
- *(spec)* Prepare draft 0.2 and automate snapshot tags

### Fixed

- *(vscode)* Report server startup errors without blocking activation

### Documentation

- Give ACP its own setup guide and homepage link
- Change example agent from @gemini to @claude
- Add a repository guide for coding agents

### Changed

- Share the site header across all pages

## [0.18.1](https://github.com/gaardhus/annox/compare/v0.18.0...v0.18.1) - 2026-12-12

### Documentation

- *(spec)* Name the decisions and changelog in prose, not by file name

## [0.18.0](https://github.com/gaardhus/annox/compare/v0.17.3...v0.18.0) - 2026-12-12

### Added

- *(nvim)* Mark overlapping annotations' spans while picking one
- *(nvim)* Write comments and replies in a wrapping Markdown float
- *(nvim)* Keep the commented text marked while the comment is typed
- *(cli)* Add annox blame, and list --lines
- *(nvim)* Draw inline suggestions as changes in place
- *(vscode)* Interleave inline suggestions by default

### Fixed

- *(nvim)* Ask for a multi-line suggestion in a float
- *(nvim)* Show what each suggestion changes when picking one
- *(nvim)* Put a suggestion's author before its text in pickers
- *(nvim)* Keep an edit float's width fixed while typing
- *(nvim)* Open the reply float above the thread if not below it
- *(nvim)* Widen the thread window to show all its key hints

### Documentation

- *(examples)* Add an advanced postmortem example
- *(examples)* Add an orphaned suggestion to the postmortem

## [0.17.3](https://github.com/gaardhus/annox/compare/v0.17.2...v0.17.3) - 2026-10-24

### Fixed

- *(core)* Report repaired read state, and keep it if saving fails
- *(sync)* Report every invalid item, and retry pending ones on connect
- *(cli)* Say when a workspace can only be read
- *(cli)* Say an annotation is ignored when its create event isn't valid

## [0.17.2](https://github.com/gaardhus/annox/compare/v0.17.1...v0.17.2) - 2026-10-23

### Added

- Warn about event files that aren't valid events

### Fixed

- Reject invalid create events instead of deriving null fields
- Refuse to write to a workspace whose format isn't supported
- List annotations in a workspace that can't be written to
- *(sync)* Keep received events that couldn't be written
- *(core)* Lock read state while merging, so concurrent marks are kept
- *(sync)* Compare the hub's token in constant time
- Salvage damaged read state instead of replacing it

### Performance

- *(core)* Replay a log in linear time

### Changed

- Define the read state repair message once, in core
- Word the invalid event files warning once, in core

## [0.17.1](https://github.com/gaardhus/annox/compare/v0.17.0...v0.17.1) - 2026-10-23

### Documentation

- *(cli)* Drop the output and author paragraph from annox --help

## [0.17.0](https://github.com/gaardhus/annox/compare/v0.16.0...v0.17.0) - 2026-10-23

### Breaking changes

- *(cli)* Print text by default, and JSON with --json: scripts that parse the CLI's output must pass --json or
set ANNOX_OUTPUT=json.

### Added

- *(vscode)* Tint the words that changed within inline suggestions
- *(sync)* Have the hub print connections, refusals and, verbosely, events
- *(cli)* Add `annox config`, to show the settings in effect

### Documentation

- Say what squash-merging keeps, and to fold fixups before merging
- *(readme)* List the commands as `annox -h` prints them, then examples

### Changed

- *(cli)* Split cli.rs into a module
- *(lsp)* Split features, Markdown and sync out of lib.rs

## [0.16.0](https://github.com/gaardhus/annox/compare/v0.15.5...v0.16.0) - 2026-10-15

### Added

- React to annotations, and approve suggestions with 👍
- Show reactions and approvals in nvim and annox report
- *(lsp)* Show reactions and approvals on hover
- *(vscode)* React to comments, and approve suggestions

### Documentation

- *(spec)* Add reactions, with 👍 on a suggestion as approval
- Show reactions and approvals in the example, site and intro

## [0.15.5](https://github.com/gaardhus/annox/compare/v0.15.4...v0.15.5) - 2026-10-14

### Added

- Group annox report by author, and count replies

### Documentation

- *(nvim)* Set name when loading the plugin from a local dir

## [0.15.4](https://github.com/gaardhus/annox/compare/v0.15.3...v0.15.4) - 2026-10-12

### Added

- Style @mentions in threads
- Add a pi extension that answers threads addressed to it

### Documentation

- *(examples)* Have Sam ask @claude about a follow-up date

## [0.15.3](https://github.com/gaardhus/annox/compare/v0.15.2...v0.15.3) - 2026-10-12

### Documentation

- *(intro)* Have Sam ask @claude, so Claude's suggestion answers it
- *(intro)* Move Store after Decide, so the review plays uninterrupted
- *(intro)* Fold away the suggestion buttons, and show agents reading
- *(intro)* Draw the Share wires as their nodes appear
- *(intro)* Line up the hub and agents nodes in Share, a bit higher

## [0.15.2](https://github.com/gaardhus/annox/compare/v0.15.1...v0.15.2) - 2026-10-12

### Added

- *(cli)* Add a title to the help and color the text output
- *(cli)* Group the subcommands in annox --help

## [0.15.1](https://github.com/gaardhus/annox/compare/v0.15.0...v0.15.1) - 2026-10-12

### Added

- *(cli)* Add man pages, installed by install.sh and just link
- *(mcp)* Nudge agents to load the skill and split suggestions

### Documentation

- *(nvim)* Install the plugin from the GitHub repository

## [0.15.0](https://github.com/gaardhus/annox/compare/v0.14.0...v0.15.0) - 2026-10-12

### Added

- Let agents watch for threads addressed to them
- *(cli)* Say which identity annox watch follows
- *(cli)* Add annox log, with --follow for a live feed

## [0.14.0](https://github.com/gaardhus/annox/compare/v0.13.0...v0.14.0) - 2026-10-12

### Added

- *(nvim)* Act on the orphan under the cursor
- Track unread threads per reader
- *(vscode)* Mark unread threads and list them across the workspace
- Let each editor turn unread tracking off

### Documentation

- *(examples)* Add orphaned comments, one with a suggested location
- *(intro)* Add an animated introduction to annox

## [0.13.0](https://github.com/gaardhus/annox/compare/v0.12.0...v0.13.0) - 2026-10-08

### Added

- Mark edited comments and replies, naming other editors
- *(nvim)* Edit replies, from :Annox edit or the thread window
- *(editors)* Delete and restore annotations, and edit suggestion explanations

## [0.12.0](https://github.com/gaardhus/annox/compare/v0.11.0...v0.12.0) - 2026-10-07

### Added

- *(vscode)* Add a sidebar of the active file's annotations as cards

### Fixed

- *(vscode)* List only open annotations, in document order, like nvim
- *(vscode)* Show every suggestion as a diff block, like nvim

### Documentation

- Add an annotated example document in examples/
- *(vscode)* Say how the activity bar icon differs from the main one

## [0.11.0](https://github.com/gaardhus/annox/compare/v0.10.0...v0.11.0) - 2026-10-07

### Added

- Show everything said about some text, closed annotations included

### Documentation

- Add CONTRIBUTING.md

## [0.10.0](https://github.com/gaardhus/annox/compare/v0.9.0...v0.10.0) - 2026-10-07

### Added

- *(nvim)* Keep the quickfix list in document order and up to date
- Add annox report --verbose, breaking counts down by status

### Fixed

- *(nvim)* Save an edited suggestion at its current anchor
- Show a lone ~ in comment bodies instead of striking text through

### Changed

- *(nvim)* Move shared state into annox.store
- *(nvim)* Move shared helpers into annox.util
- *(nvim)* Move the word diff into annox.worddiff
- *(nvim)* Move the highlight groups into annox.highlight
- *(nvim)* Move drawing annotations and presence into annox.render
- *(nvim)* Move threads and history into annox.thread
- *(nvim)* Move annotation commands into annox.actions
- *(nvim)* Move the orphans picker and quickfix list into their own modules
- *(nvim)* Move the edit windows and conflict resolution into annox.edit
- *(nvim)* Move suggestion mode into annox.suggest_mode
- *(nvim)* Drop the imports and exports the split left unused

## [0.9.0](https://github.com/gaardhus/annox/compare/v0.8.2...v0.9.0) - 2026-10-06

### Added

- *(editors)* Add an overlay toggle
- Suggest where orphaned annotations went
- *(editors)* Fix orphans from one picker, and report them as diagnostics

### Performance

- *(lsp)* Cache suggested locations per annotation and text version

## [0.8.2](https://github.com/gaardhus/annox/compare/v0.8.1...v0.8.2) - 2026-10-05

### Fixed

- *(lsp)* Notice storage changes the client's watcher misses

## [0.8.1](https://github.com/gaardhus/annox/compare/v0.8.0...v0.8.1) - 2026-10-05

### Fixed

- *(anchoring)* Find edited quotes and carry comments through accepts

### Documentation

- Add a Neovim demo GIF and a just recipe to record it
- Sharpen the Neovim demo GIF and drop its border

## [0.8.0](https://github.com/gaardhus/annox/compare/v0.7.0...v0.8.0) - 2026-10-04

### Added

- *(nvim)* Mark the words that changed within a suggestion
- Revert accepted suggestions, and show a thread's whole history
- *(site)* Add a how-it-works page with the review workflow
- *(site)* Revert accepted suggestions in the demo
- Add highlighting, a comment with no body

### Fixed

- *(install)* Find the latest release without the rate-limited GitHub API

## [0.7.0](https://github.com/gaardhus/annox/compare/v0.6.0...v0.7.0) - 2026-10-02

### Added

- Modernize the icon
- Add annox commit for committing annotation files

## [0.6.0](https://github.com/gaardhus/annox/compare/v0.5.0...v0.6.0) - 2026-10-01

### Added

- Add a Windows installer and install the skill for other agents ([#7](https://github.com/gaardhus/annox/pull/7))

## [0.5.0](https://github.com/gaardhus/annox/compare/v0.4.0...v0.5.0) - 2026-10-01

### Added

- *(vscode)* Add a VS Code extension ([#5](https://github.com/gaardhus/annox/pull/5))
- *(nvim)* Separate thread replies with a horizontal rule
- *(nvim)* Show the thread while typing a reply
- *(lsp)* Show a suggestion's change as a diff block in hover
- *(nvim)* Show a suggestion's change as a diff block in threads
- *(lsp)* Separate thread replies with a horizontal rule in hover
- *(cli)* Add list filters and a show command
- *(cli)* Add init --local to keep a workspace out of git
- *(cli)* Add a report command summarizing annotations per document
- *(site)* Serve install.sh from the site for a shorter install URL
- *(site)* Polish the landing page

### Fixed

- *(nvim)* Guard thread view against JSON null fields

### Documentation

- *(skill)* Tell agents to quote as little as possible in suggestions
- *(nvim)* Add normal mode suggestion keymap
- Flag the spec as unstable and note nothing depends on it yet

## [0.4.0](https://github.com/gaardhus/annox/compare/v0.3.0...v0.4.0) - 2026-09-30

### Added

- Add a showcase website with a live in-browser demo

### Fixed

- Improve lazy load for nvim editor plugin

### Documentation

- *(site)* Lead the headline with portable annotations

## [0.3.0](https://github.com/gaardhus/annox/compare/v0.2.0...v0.3.0) - 2026-09-29

### Added

- Add `annox --version` and `annox update`

### Changed

- Parse the CLI with clap

## [0.2.0](https://github.com/gaardhus/annox/compare/v0.1.1...v0.2.0) - 2026-09-29

### Added

- Add an install script for release binaries

## [0.1.1](https://github.com/gaardhus/annox/compare/v0.1.0...v0.1.1) - 2026-09-29

### Fixed

- *(nvim)* Support Neovim 0.11 again

## [0.1.0](https://github.com/gaardhus/annox/releases/tag/v0.1.0) - 2026-09-29

### Other

- Initial commit
- Add spec skeleton and draft anchoring section
- Draft suggestions section
- Draft data model section
- Draft overview section
- Draft storage section
- Draft protocol section
- Fix stale references after consistency review
- Resolve compaction and deletion-privacy questions
- Add sync section and local-only annotations
- Resolve suggestion grouping, re-targeting, and bulk accept
- Remove empty open-questions heading from protocol section
- Resolve mentions, point reflow, presence, and filesystem questions
- Fix issues from full spec review
- Add annox-core reference library with conformance runner
- Add annox language server (plain-LSP milestone)
- Allow local records to merge into any shared record
- Implement annox/* extension methods in the language server
- Add Neovim plugin for the annox server
- Complete the Neovim plugin workflow
- Watch storage for outside changes and create workspaces from the editor
- Implement live sync: hub, replica, and presence
- Add performance benchmark example
- Speed up resolution, replay, and the server; record performance findings
- Prepare spec version 0.1
- Add suggestion mode: typing makes suggestions
- Add :Annox edit for suggested text and comments
- Find insertions from either side, and close the edit window with Esc
- Relocate points by partial context, and show orphaned annotations
- Bulk accept from the plugin, with one prompt for moved suggestions
- Add a CLI and MCP server for agents, with a skill
- Warn when a workspace's hub has no credentials entry
- Place collaborators' cursors by anchoring, so they stay on the right text
- Bulk reject from the plugin, with one prompt for the batch
- Tint annotated text instead of underlining it
- Bulk resolve comment threads from the plugin
- Hover shows only open threads, like diagnostics
- Add justfile
- Keep events received from the hub in a git-ignored mirror
- Add icon and header assets and add the header to README.md
- Tint suggestion mode and expose it to statuslines
- Add a user-level config file for the author identity
- Add a LazyVim and which-key keymap example to the Neovim README
- Format markdown table
