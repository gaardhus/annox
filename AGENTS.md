# Working on annox

annox is an open standard for annotating plain-text documents and a Rust reference implementation. Start with the [overview](spec/01-overview.md) for the data flow. Use the [working spec](spec/README.md) for current rules and the [decision log](spec/decisions.md) for why they exist. Check for superseding decisions before relying on an older entry.

## What to preserve

- **Files work offline.** Annotations live alongside documents in `.annox/`. The optional hub syncs shared annotation history. Never send document files, local-only annotations or per-reader read state to the hub.
- **History is immutable.** Append events and replay them to derive state. The `after` links establish causality. Preserve concurrent decisions and surface conflicts instead of picking a winner by timestamp.
- **Anchors survive edits and renames.** Document IDs establish identity. Stored offsets count Unicode code points in normalized text. Convert editor positions at the protocol boundary. Keep orphaned annotations visible.
- **Acceptance edits the document.** Approval alone leaves the text untouched. Recheck [applicability](spec/04-suggestions.md) against the current text before applying a suggestion.

## Where to work

- Keep shared rules for storage, replay, anchoring and suggestions in `crates/annox-core`. The website demo uses the same core through `crates/annox-wasm`.
- `crates/annox-lsp` builds the `annox` binary, including the CLI, LSP and MCP servers and hub command. `crates/annox-sync` implements the hub and replica.
- `editors/` and [harnesses/](harnesses/README.md) integrate editors and agents. Reserve `annox.lsp.*` for server commands and give client-side commands IDs outside it, since VS Code registers both together (D55). Use `--json`, or `ANNOX_OUTPUT=json` for a series of commands, when scripting the CLI.

## When making changes

- Change the spec and implementation together, following [Changing the spec](CONTRIBUTING.md#changing-the-spec). Update the relevant section and record the change under **Unreleased** in the [spec changelog](spec/CHANGELOG.md). Where applicable, add a dated decision entry, add [conformance vectors](spec/tests/) and update the [spec status](spec/README.md#status). We cut [spec drafts](CONTRIBUTING.md#releasing-a-spec-draft) separately from software releases. Don't move Unreleased entries under a numbered draft or bump `SPEC_VERSION` unless asked.
- For user-facing changes, follow the [contributor checklist](CONTRIBUTING.md#keeping-the-docs-and-site-up-to-date) for affected clients, docs, examples and demos. Regenerate the README command listing with `just readme`.
- Run `just` to list recipes. Use `just test` for Rust, `just test-nvim` or `just test-vscode` for those clients, and `just site` to build the site and check documentation links. `just check` combines lint, Rust and editor checks. Before committing, run `just lint` and `just test`, plus the tests for any editor client you touched.
- Use Conventional Commits for commit messages and PR titles. Choose a [scope for the release notes](CONTRIBUTING.md#commit-scopes) based on where readers will look for the change. On a branch, use `git commit --fixup` for fixes, then `git rebase -i --autosquash` before merging to fold each fix into its original commit. Explain why code works the way it does in a comment next to it, not only in the commit message.
