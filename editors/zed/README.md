# annox for Zed

Review annotations in Markdown, plain text, AsciiDoc, LaTeX, Typst and reStructuredText. The extension runs `annox lsp` alongside your other language servers. It uses standard LSP features (§6.5), so threads appear on hover. There is no separate review panel or tracked typing mode.

## Install from a checkout

1. Install Rust with the `wasm32-wasip2` target. Zed can add the target automatically with rustup.
2. On Linux or macOS, run `just zed` from the repository root and restart Zed. Alternatively, run [`zed: install dev extension`](https://zed.dev/docs/extensions/developing-extensions) from the command palette and select this directory (`editors/zed`).
3. Open a trusted project containing `.annox/`. For a new review, [install the CLI](../../README.md#reference-implementation) and run `annox init` at the project root.

The recipe builds the extension and links this checkout into [Zed’s extensions directory](https://zed.dev/docs/extensions/installing-extensions). Keep the checkout in place and rerun `just zed` after changes. For a custom `--user-data-dir`, run `ZED_USER_DATA_DIR=/absolute/path/to/profile just zed`.

To try server changes from this checkout, run `just build` and `just link` from the repository root, then restart the language server in Zed. The extension and language server build separately.

The extension looks for `annox` on your project’s PATH. If missing, it requests the latest stable GitHub release and downloads the server into Zed’s extension directory on Linux (x86-64 or ARM64), Apple silicon and Windows x86-64. For offline use, tasks and MCP, install the CLI on PATH. You can also set an explicit server path in Zed’s `settings.json`:

```json
{
  "inlay_hints": { "enabled": true },
  "lsp": {
    "annox": {
      "binary": { "path": "/absolute/path/to/annox" },
      "initialization_options": { "annox": { "diagnostics": "compact", "inlayHints": true } }
    }
  }
}
```

Zed defaults to `"compact"` diagnostics. The underline and diagnostics list stay visible, and the full diff appears on hover. Set `diagnostics` to `"full"` for both sides of the edit in the diagnostic or `"off"` to hide diagnostics and underlines. Explicit `true` means `"full"` and `false` means `"off"`. Remove an existing `true` override to use the Zed default.

Use [annox configuration](../../README.md#configuration) to share your identity between the server and CLI. Run `annox config` in the project to check it.

## Try a review

Open a copy of the [examples directory](../../examples/) in Zed. The copy keeps your experiments out of the committed examples.

- Enable inlay hints in Zed to see counts beside annotated passages. To hide only annox counts, set `inlayHints` to `false` in the initialization options above.
- Open the workspace symbol picker and search for `Suggestion` or a reviewer’s name to jump between open threads across files.
- Select a passage and choose **Highlight selection** from code actions. This works on unsaved text, even when the passage occurs more than once.
- In `proposal.md`, hover over “only 12 people” to read the thread.
- Put the cursor on “Keeping documentation next to the code” and open code actions. Try **Approve suggestion** and **Remove my approval** to change your vote. Choose **Accept suggestion** and save. “Solves” changes to “addresses” and annox records the decision in `.annox/`.
- Use the same menu to reject suggestions, resolve or reopen threads, or reattach an annotation when annox finds a likely match.

## Write annotations

Merge the entries from [tasks.json](tasks.json) into your project’s `.zed/tasks.json` or your global Zed tasks file. The tasks use `sh` and the CLI on PATH. They save the active document before reading it.

Select a unique passage, run `task: spawn`, and search for `annox`. Choose **comment on selection**, **highlight selection** or **suggest replacement**. Type the comment or replacement in the terminal. An empty replacement proposes a deletion. If the selection occurs more than once, expand it or use the CLI with `--occurrence N`.

**List annotations** shows the file’s open threads. **Reply** lists them and prompts for an ID and a message. **Commit annotations** previews the workspace’s pending annotation events and asks for confirmation.

**Tag thread** lists the file’s threads and the workspace’s declared tags, then prompts for an ID and a tag. Type `-TAG` to remove a tag. A tag that isn’t declared yet is declared in `.annox/annox.json` first, after asking for a description. **Link threads** lists the threads of every file and prompts for two IDs to link, or `-ID` as the second to unlink them. **Linked threads** prompts for an ID and lists the threads linked to it, in any file. **Assign thread** lists the file’s threads and the workspace’s declared people, then prompts for an ID and a handle. Type `-HANDLE` to unassign someone. Someone who isn’t declared yet is declared in `.annox/annox.json` first, after asking for their author ID, or none for you. **Assigned to me** lists the open threads assigned to you, in every file. Hover shows a thread’s tags, its assignees and how many threads are linked to it.

For shortcuts, add an entry like this to [keymap.json](https://zed.dev/docs/tasks#custom-keybindings):

```json
[
  {
    "context": "Editor",
    "bindings": {
      "alt-a c": ["task::Spawn", { "task_name": "annox: comment on selection" }],
      "alt-a s": ["task::Spawn", { "task_name": "annox: suggest replacement" }],
      "alt-a h": ["task::Spawn", { "task_name": "annox: highlight selection" }]
    }
  }
]
```

Use `task: spawn` for a new selection. Zed’s `task: rerun` can reuse the previous selection.

## Zed Agent

To let the agent review documents, add a [local MCP server](https://zed.dev/docs/ai/mcp) in the project’s `.zed/settings.json`. Replace the root with the absolute path to the review workspace. The agent gets its own author ID.

```json
{
  "context_servers": {
    "annox": {
      "command": "annox",
      "args": ["mcp", "--root", "/absolute/path/to/project", "--author", "urn:agent:zed", "--name", "Zed Agent"]
    }
  }
}
```

## Development

From this directory, build the extension and run the task tests with a local CLI:

```sh
cargo build --locked --release --target wasm32-wasip2
cargo build --locked --manifest-path ../../Cargo.toml -p annox-lsp
PATH="$PWD/../../target/debug:$PATH" python3 test_tasks.py
```
