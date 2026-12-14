# annox.nvim

A thin Neovim client for the annox language server. The server does all the annox work: storage, replay, anchoring, and conflicts. The plugin draws annotations and sends your actions.

![Replying to a comment, commenting on a selection, accepting a suggestion, and suggesting edits in suggestion mode](../../assets/nvim-demo.gif)

Requires Neovim 0.11+ and the `annox` binary on your `PATH` (see [the install script](../../README.md#reference-implementation)).

## Setup

With [lazy.nvim](https://github.com/folke/lazy.nvim). The plugin lives in `editors/nvim` of the annox repository, so `config` adds that directory to the runtimepath:

```lua
{
  "gaardhus/annox",
  -- tag = "v0.20.0",  -- pin the plugin to the release of your binary
  lazy = false,
  config = function(plugin)
    vim.opt.rtp:append(plugin.dir .. "/editors/nvim")
    require("annox").setup({
      -- cmd = { "/path/to/annox/target/release/annox", "lsp" },  -- defaults to `annox lsp` from PATH
      -- author = { id = "mailto:you@example.org", name = "You" },  -- defaults to ~/.config/annox/config.json, then git
      -- presence = false,  -- stop sharing your cursor with collaborators on a sync hub
      -- inline_suggestions = true,  -- always draw suggestions inline, not only in suggestion mode
      -- suggestion_view = "blocks",  -- inline, all old text then all new text, not each change in place ("interleaved"); or a fraction, e.g. 0.5, of words a suggestion must keep to be drawn in place; default "auto" (0.25)
      -- suggest_undo_key = false,  -- keep `u` as plain undo in suggestion mode
      -- suggest_tint = false,  -- don't tint line numbers and cursor line in suggestion mode
      -- word_diff = false,  -- don't mark the words that changed within a suggestion
      -- strikethrough = false,  -- show deleted text of inline suggestions in red, not struck through
      -- unread = false,  -- don't track which threads others changed since you read them
    })
  end,
}
```

To work on the plugin, use `dir = "/path/to/annox/editors/nvim"` and `name = "annox"` in place of `"gaardhus/annox"`, and drop the `rtp` line. Without `name`, lazy.nvim names the plugin after the directory, `nvim`.

The server attaches to files inside a directory that contains `.annox/`. To start annotating a project, run `:Annox init`. It creates the workspace at the git root, or the working directory if there's no git repository, after asking you to confirm.

Changes others make to `.annox/`, such as a `git pull`, show up within a second without reloading.

## Commands

Tags sort threads into kinds the workspace declares, such as `question` or `blocking`, and links join threads about the same thing, in one file or across files. Assigning a thread to people, declared in the workspace under handles such as `ada`, says who should deal with it, and makes it unread for them. Open a thread with `:Annox thread` to see its tags, its assignees and the IDs of linked threads. Tagged highlights show their tags at the end of the line when virtual text is enabled.

| Command                                   | Does                                                                                                                                                                                                                                                                                     |
| ----------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `:Annox init`                             | Create an annox workspace for this project and attach the server.                                                                                                                                                                                                                        |
| `:Annox comment`                          | Comment on the cursor position, or on the selection when run from visual mode (`:'<,'>Annox comment`). You write the comment in a Markdown float that wraps and grows as you type; Esc (in normal mode) or Ctrl+Enter submits, `:q!` cancels.                                                                                                                                                                                   |
| `:'<,'>Annox highlight`                   | Highlight the selection: a comment with no body. Add a body later with `:Annox edit`.                                                                                                                                                                                                    |
| `:Annox suggest`                          | Suggest a replacement for the selection. The prompt is pre-filled with the current text.                                                                                                                                                                                                 |
| `:Annox edit`                              | Edit, in a floating window, the text of the comment under the cursor, or the suggested text or explanation of the suggestion, or one of their replies. If there's more than one, you pick which. A suggestion's original text is shown read-only above its suggested text. Esc (in normal mode) or Ctrl+Enter saves and closes, `:w` saves, `:q!` discards. |
| `:Annox suggesting`                       | Turn suggestion mode on or off for the buffer (see below).                                                                                                                                                                                                                               |
| `:Annox overlay [on\|off]`                | Hide or show annotations and others' cursors in every buffer, toggling with no argument. Commands still act on hidden annotations, and a buffer in suggestion mode keeps showing its own.                                                                                                |
| `:Annox view [interleaved\|blocks\|auto\|0.0-1.0]` / `:Annox! view` | Switch how the suggestion under the cursor is drawn inline: each change in place, or all of its old text and then all of its new text. With `!`, switch every suggestion in the buffer: to blocks if any is drawn in place, otherwise all in place. With an argument, draw every suggestion in every buffer that way (see `suggestion_view`). |
| `:Annox reply`                            | Reply to the thread under the cursor, in a float like `comment`'s, under the thread.                                                                                                                                                                                                                                                    |
| `:Annox delete`                            | Delete the comment or suggestion under the cursor, or one of its replies, asking which. Deleting hides it: its events are kept. |
| `:Annox restore`                           | Bring back a deleted comment, suggestion or reply of the buffer, asking which. |
| `:Annox approve` / `:Annox! approve`      | Approve the open suggestion under the cursor with a 👍, telling other reviewers you read it and agree, without accepting it. With `!`, withdraw the approval. Approvals show in the thread, and as a count after the suggestion. Once the suggestion is re-targeted, the thread says who approved an earlier version. |
| `:Annox react [EMOJI]` / `:Annox! react`  | React to the comment or suggestion under the cursor, or one of its replies, asking which, and which emoji unless given. With `!`, remove one of your reactions. |
| `:Annox tag [TAG]` / `:Annox! tag`        | Tag the comment or suggestion under the cursor with `TAG`, or with one picked from the workspace's declared tags. Pick **Declare a new tag…**, or give a tag that isn't declared yet, to declare it in `.annox/annox.json` first, with an optional description. With `!`, remove one of its tags. |
| `:Annox assign [PERSON]` / `:Annox! assign` | Assign the comment or suggestion under the cursor to `PERSON` (a handle, `@handle`, author ID or `me`), or to someone picked from the workspace's declared people. Pick **Declare someone…**, or give someone who isn't declared yet, to declare them in `.annox/annox.json` first, under a handle and with an author ID, or none for you. With `!`, unassign one of its assignees. |
| `:Annox link` / `:Annox! link`            | Link the thread under the cursor to another open thread, picked from every file in the workspace. Both threads show the link. With `!`, unlink one of the threads linked to it. |
| `:Annox related`                           | List the threads linked to the one under the cursor, in any file, and open the one you pick at its text. |
| `:Annox thread`                            | Show the thread under the cursor in a floating window, with the cursor in it. Press `e` to edit the message under the cursor (on a suggestion, its diff edits the suggested text and the rest its explanation), `r` to reply, `+` or `-` to add or remove a reaction to the message, `a` to approve a suggestion, `t` to tag the thread, `A` to assign it, `L` to link it, `o` to open a linked thread, `d` to delete the message, or `q` to close the window. |
| `:Annox accept` / `reject`                | Accept or reject the suggestion under the cursor. Accepting edits the buffer, and you can undo as usual.                                                                                                                                                                                 |
| `:'<,'>Annox accept` / `:Annox! accept`   | Accept every suggestion touching the selection, or in the whole buffer, as one edit that a single undo reverts. If some suggestions moved because the text around them changed, you're asked once whether to accept them too. Stale or overlapping suggestions are skipped and reported. |
| `:'<,'>Annox reject` / `:Annox! reject`   | Reject every suggestion touching the selection, or in the whole buffer, after one confirmation. Rejected suggestions can be reopened one by one.                                                                                                                                         |
| `:Annox resolve` / `reopen`               | Resolve or reopen a thread.                                                                                                                                                                                                                                                              |
| `:'<,'>Annox resolve` / `:Annox! resolve` | Resolve every comment thread touching the selection, or in the whole buffer, after one confirmation.                                                                                                                                                                                     |
| `:Annox revert`                           | Undo an accepted suggestion in the buffer: pick it, then revert it now or leave the revert open as a suggestion for review.                                                                                                                                                              |
| `:Annox orphans`                          | Fix annotations whose text could no longer be found: move one to its suggested location or, from visual mode, the selection; resolve or reject it; or resolve every orphaned comment at once. With the cursor on where one probably went (the dashed underline), it goes straight to that one.                                                                                                                                                                                                            |
| `:Annox reattach`                         | Attach an orphaned comment to the selection.                                                                                                                                                                                                                                             |
| `:Annox retarget`                         | Point a stale suggestion at the selection, and review its replacement.                                                                                                                                                                                                                   |
| `:Annox draft`                            | Like `comment`, but local-only: stored in the git-ignored `.annox/local/` and shown with ✎.                                                                                                                                                                                              |
| `:Annox publish`                          | Publish the draft under the cursor. `:Annox! publish` publishes every draft in the buffer. If link history requires other drafts, review their files and summaries and choose **Publish together** or **Cancel**.                                                                        |
| `:Annox conflicts`                        | Resolve a conflicting field by picking one of the competing values or writing a merged version. Run it again for any other conflicting fields. If an accepted suggestion loses, you're offered to revert its edit.                                                                       |
| `:Annox history`                          | Show every event of the thread under the cursor.                                                                                                                                                                                                                                         |
| `:Annox here`                             | Show every annotation on the text under the cursor, or on the selection with `:'<,'>Annox here`, oldest first: resolved, accepted, rejected and withdrawn ones too, with their threads. An accepted suggestion shows on the text it put in.                                              |
| `:Annox list [filter…]`                   | Put the buffer's annotations in the quickfix list, in document order. It updates as they are accepted, resolved, or moved. Filters are `kind=KIND` (`comment`, `highlight`, a comment with no body, or `suggestion`; repeatable or comma-separated: any of them), `tag=NAME` (repeatable or comma-separated: all of them), `author=ID_OR_NAME` (repeatable: any of them), `assignee=PERSON` (a handle, author ID, name, `me` or `none`; repeatable or comma-separated: any of them), and `since=DATE` and `until=DATE`, each a UTC date such as `2026-09-28`, which `until` takes as the whole day, or a timestamp such as `2026-09-28T14:33:00Z`, e.g. `:Annox list tag=proof author=Ada since=2026-09-01` or `:Annox list assignee=me`.                                                                                                                                                               |
| `:Annox filter [filter…]`                 | Show only the annotations that match, in the document, hiding the rest (the same filters as `:Annox list`, which only affects the quickfix list). Give them as in `:Annox filter tag=proof`. `:Annox filter clear` shows everything again. Without any, it warns, or tells you the filter in effect. Press `<Tab>` to complete keys, kinds, declared tags, authors, people and dates, here and in `:Annox list`. |
| `:Annox unread` | Put every thread others changed since you last read it in the quickfix list, across the workspace, open files or not: new comments and suggestions, replies, edits, and status changes. Opening a thread with `:Annox thread` marks it read (set `mark_read_on_open = false` to stop that), and so does writing to it. |
| `:Annox read` / `:Annox read all` | Mark the unread thread under the cursor read, or every thread in the workspace. |
| `:Annox commit`                           | Commit the workspace's annotation files to git, and nothing else. It shows how many there are and asks you to confirm or edit the message, which summarizes them. It doesn't push.                                                                                                       |

Suggested keymaps:

```lua
vim.keymap.set({ "n", "x" }, "<leader>ac", ":Annox comment<cr>")
vim.keymap.set("x", "<leader>ah", ":Annox highlight<cr>")
vim.keymap.set("x", "<leader>as", ":Annox suggest<cr>")
vim.keymap.set("n", "<leader>at", "<cmd>Annox thread<cr>")
vim.keymap.set("n", "<leader>ar", "<cmd>Annox reply<cr>")
vim.keymap.set("n", "<leader>aa", "<cmd>Annox accept<cr>")
vim.keymap.set("x", "<leader>aa", ":Annox accept<cr>")
```

With lazy.nvim, as in LazyVim, you can put the keymaps in the plugin spec instead. which-key shows each `desc` as the label, and the second spec names the `<leader>a` group and gives every key a Nerd Font icon. Set `lazy = false`, because a spec with `keys` otherwise loads only when you press one of them. Visual-mode keymaps use `:` rather than `<cmd>` so that the selection is passed as a range. Some LazyVim extras also use `<leader>a`, so pick another prefix if yours does.

```lua
return {
  {
    "gaardhus/annox",
    lazy = false,
    opts = {},
    config = function(plugin, opts)
      vim.opt.rtp:append(plugin.dir .. "/editors/nvim")
      require("annox").setup(opts)
    end,
    keys = {
      { "<leader>ac", ":Annox comment<cr>", mode = { "n", "x" }, desc = "Comment" },
      { "<leader>ad", ":Annox draft<cr>", mode = { "n", "x" }, desc = "Draft comment" },
      { "<leader>ah", ":Annox highlight<cr>", mode = "x", desc = "Highlight" },
      { "<leader>as", ":Annox suggest<cr>", mode = "x", desc = "Suggest replacement" },
      { "<leader>as", ":Annox suggest<cr>", desc = "Add suggestion" },
      { "<leader>aS", "<cmd>Annox suggesting<cr>", desc = "Toggle suggestion mode" },
      { "<leader>aT", "<cmd>Annox overlay<cr>", desc = "Toggle overlay" },
      { "<leader>av", "<cmd>Annox view<cr>", desc = "Toggle suggestion view" },
      { "<leader>aV", "<cmd>Annox! view<cr>", desc = "Toggle suggestion view in buffer" },
      { "<leader>ae", "<cmd>Annox edit<cr>", desc = "Edit annotation" },
      { "<leader>at", "<cmd>Annox thread<cr>", desc = "Show thread" },
      { "<leader>ar", "<cmd>Annox reply<cr>", desc = "Reply" },
      { "<leader>aa", "<cmd>Annox accept<cr>", desc = "Accept suggestion" },
      { "<leader>aa", ":Annox accept<cr>", mode = "x", desc = "Accept suggestions in selection" },
      { "<leader>aA", "<cmd>Annox! accept<cr>", desc = "Accept all in buffer" },
      { "<leader>ax", "<cmd>Annox reject<cr>", desc = "Reject suggestion" },
      { "<leader>ax", ":Annox reject<cr>", mode = "x", desc = "Reject suggestions in selection" },
      { "<leader>aR", "<cmd>Annox resolve<cr>", desc = "Resolve thread" },
      { "<leader>ao", "<cmd>Annox reopen<cr>", desc = "Reopen thread" },
      { "<leader>ap", "<cmd>Annox publish<cr>", desc = "Publish draft" },
      { "<leader>al", "<cmd>Annox list<cr>", desc = "List in quickfix" },
      { "<leader>aH", "<cmd>Annox history<cr>", desc = "History" },
      { "<leader>aO", "<cmd>Annox orphans<cr>", desc = "Orphans" },
      { "<leader>aC", "<cmd>Annox conflicts<cr>", desc = "Resolve conflicts" },
      { "<leader>ag", "<cmd>Annox commit<cr>", desc = "Commit annotations" },
    },
  },
  {
    "folke/which-key.nvim",
    opts = {
      spec = {
        { "<leader>a", group = "annox", icon = { icon = "\u{f086}", color = "green" }, mode = { "n", "x" } },
        { "<leader>ac", icon = "\u{f0e5}", mode = { "n", "x" } },
        { "<leader>ad", icon = "\u{f24a}", mode = { "n", "x" } },
        { "<leader>ah", icon = { icon = "\u{f0652}", color = "yellow" }, mode = "x" },
        { "<leader>as", icon = "\u{f040}" },
        { "<leader>aS", icon = { icon = "\u{f205}", color = "green" } },
        { "<leader>aT", icon = "\u{f06e}" },
        { "<leader>ae", icon = "\u{f044}" },
        { "<leader>at", icon = "\u{f0e6}" },
        { "<leader>ar", icon = "\u{f112}" },
        { "<leader>aa", icon = { icon = "\u{f00c}", color = "green" }, mode = { "n", "x" } },
        { "<leader>aA", icon = { icon = "\u{f058}", color = "green" } },
        { "<leader>ax", icon = { icon = "\u{f00d}", color = "red" }, mode = { "n", "x" } },
        { "<leader>aR", icon = "\u{f05d}" },
        { "<leader>ao", icon = "\u{f0e2}" },
        { "<leader>ap", icon = "\u{f1d8}" },
        { "<leader>al", icon = "\u{f03a}" },
        { "<leader>aH", icon = "\u{f1da}" },
        { "<leader>aO", icon = { icon = "\u{f127}", color = "yellow" } },
        { "<leader>aC", icon = { icon = "\u{f126}", color = "orange" } },
        { "<leader>ag", icon = { icon = "\u{e729}", color = "orange" } },
      },
    },
  },
}
```

## Suggestion mode

`:Annox suggesting` turns the buffer into suggestion mode, like "Suggesting" in online editors. You edit as usual, and each time you leave insert mode or finish a normal-mode change such as `dw`, your edits become suggestions and the buffer goes back to its original text. The file never contains suggested text, so saving is always safe.

- Suggestions are drawn inline: deleted text struck through, inserted text after it in green. When at least a quarter of the words are kept (`suggestion_view` sets that fraction), each change is drawn in place, like tracked changes, and the kept words are left as they are. Otherwise all the old text is struck through and all the new text follows it, with the words that changed in a stronger tint, diff-so-fancy style, as they are in the thread, hover (`K`) and edit windows. `:Annox view` switches the suggestion under the cursor between the two, `:Annox! view` every suggestion in the buffer, and `suggestion_view = "interleaved"` or `"blocks"` picks one for all. Set `word_diff = false` to turn off the stronger tint, or `strikethrough = false` to keep the deleted text red but not struck through.
- Changes are widened to whole words: changing `pd` to `pl` suggests `pd` → `pl`, not `d` → `l`.
- Typing next to a suggestion you made in this session extends it. Delete a word and type its replacement right there, and you get one suggestion.
- To change text you've already suggested, run `:Annox edit` on it and pick the suggested text. The inline green text can't hold the cursor.
- `u` undoes your last suggestion, instead of undoing buffer changes. Set `suggest_undo_key` to change or disable this.
- Accepting a suggestion still edits the buffer.
- Suggestions are shared right away. Suggestion mode has no private-draft variant.

While suggestion mode is on, the buffer's line numbers and cursor line are tinted green (`AnnoxSuggestingLineNr`, `AnnoxSuggestingCursorLineNr`, `AnnoxSuggestingCursorLine`, set through `'winhighlight'`). Set `suggest_tint = false` to turn this off.

For a statusline, `require("annox").statusline()` returns `"SUGGESTING"` in suggestion mode and `""` otherwise, and `require("annox").is_suggesting()` returns the same as a boolean. The buffer variable `b:annox_suggesting` holds it too, and toggling fires `User AnnoxSuggesting` with `data = { buf, enabled }`. With lualine:

```lua
lualine_x = { { require("annox").statusline, color = "Added" } }
```

With a plain `'statusline'`:

```vim
set statusline+=%{get(b:,'annox_suggesting',0)?'SUGGESTING\ ':''}
```

`require("annox").overlay_shown` and `g:annox_overlay` tell whether the overlay is on, and `:Annox overlay` fires `User AnnoxOverlay` with `data = { enabled }`.

Threads with changes by others that you haven't read get their sign and a `●` before their virtual text in `AnnoxUnread`, and the thread window marks each new message **new**. `require("annox").unread_count()` counts them in the buffer, e.g. for a statusline. What you've read is kept per author id in the git-ignored `.annox/local/read.json`, so agents working in the same copy have their own. Set `unread = false` to turn this off; the server then forgets what you've read, so turning it back on starts with nothing unread.

`require("annox").orphan_count()` tells how many annotations could not be located. They are reported as diagnostics (source `annox`), so they show in `vim.diagnostic.open_float()`, `]d`, and diagnostic lists: a warning on the first line, and a hint where each one probably went, when its text was reworded rather than removed. That passage also gets a dashed underline, hovering it (`K`) shows the thread, and `:Annox orphans` offers to move the annotation there.

When the workspace syncs through a hub, collaborators' cursors appear as `▏Name` tags, and your own cursor is shared unless `presence = false`.

Highlight groups: `AnnoxComment`, `AnnoxHighlight`, `AnnoxSuggestion`, and `AnnoxLocal` tint the background of annotated text in the matching diagnostic color, and `AnnoxStale` and `AnnoxConflict` undercurl it. `AnnoxComment` is also underlined, so you can tell a comment from a highlight (a comment with no body or replies). The full list: `AnnoxComment`, `AnnoxHighlight`, `AnnoxSuggestion`, `AnnoxStale`, `AnnoxConflict`, `AnnoxLocal`, `AnnoxVirtualText`, `AnnoxSign`, `AnnoxUnread`, `AnnoxPresence`, `AnnoxPresenceRange`, `AnnoxMention` for @mentions such as `@claude` in a thread, for inline suggestions, `AnnoxDeletion` and `AnnoxInsertion`, `AnnoxWordDeletion` and `AnnoxWordInsertion` for the words that changed within a suggestion (a background only, so the text keeps its color), `AnnoxEditOriginal` for the old text above the suggestion edit window, `AnnoxSuggested` (dashed underline) for where an orphaned annotation probably went, `AnnoxSuggestingLineNr`, `AnnoxSuggestingCursorLineNr` and `AnnoxSuggestingCursorLine` for the suggestion mode tint, and `AnnoxPick1` to `AnnoxPick4` for the numbered spans shown while you pick between overlapping annotations.

## Demo

`just nvim-demo` re-records the GIF above in `assets/nvim-demo.gif`, from the script in `demo/demo.lua`. It needs [asciinema](https://asciinema.org) 3 and [agg](https://github.com/asciinema/agg).

## Tests

```sh
just test-nvim
# or, for some of them:
cargo build -p annox-lsp
ANNOX_BIN=target/debug/annox editors/nvim/tests/run.sh editors/nvim/tests/suggesting.lua
```

A test passes only if it prints its `annox nvim <name>: OK` line, since headless Neovim can stop a script early with exit code 0, for example at a prompt the test didn't answer.
