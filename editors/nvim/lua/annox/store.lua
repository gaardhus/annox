--- State shared by the annox modules. `require("annox")` exposes `config`,
--- `state`, `peers`, `suggesting`, `overlay_shown`, `buffer_view` and
--- `flipped` as its own fields.

local M = {}

M.ns = vim.api.nvim_create_namespace("annox")

M.config = {
  cmd = { "annox", "lsp" },
  --- Author for new events ({ id = "mailto:…", name = "…" }). Defaults to
  --- the git identity on the server side (§2.7).
  author = nil,
  --- Show the first line of each comment at the end of its line.
  virtual_text = true,
  --- Share your document and cursor with others through a sync hub (§7.8).
  --- Others' cursors are always shown.
  presence = true,
  --- Draw suggestions inline, as struck-through and inserted text, even
  --- outside suggestion mode.
  inline_suggestions = false,
  --- How inline suggestions are drawn: "interleaved" like tracked changes,
  --- each changed stretch struck through and followed by its new text;
  --- "blocks", all the old text struck through and then all the new text; or
  --- a number from 0 to 1, interleaved when at least that fraction of the
  --- words are kept. "auto" is 0.25. `:Annox view` switches the suggestion
  --- under the cursor, and `:Annox! view` every suggestion in the buffer.
  suggestion_view = "auto",
  --- Key that undoes your last suggestion while in suggestion mode, or false
  --- to leave undo alone.
  suggest_undo_key = "u",
  --- Tint the line numbers and cursor line of windows in suggestion mode.
  suggest_tint = true,
  --- Mark the words that changed within a suggestion, diff-so-fancy style,
  --- inline and in the thread, hover and edit windows.
  word_diff = true,
  --- Strike through the deleted text of inline suggestions.
  strikethrough = true,
  --- Track which threads others changed since you last read them. Off, the
  --- server forgets what you've read, so turning it back on starts fresh.
  unread = true,
  --- Mark a thread read when you open it with `:Annox thread`. Otherwise only
  --- `:Annox read` and writing to a thread do.
  mark_read_on_open = true,
}

--- Others' presence, as last pushed by the server.
M.peers = {}

--- Latest state pushed by the server, per buffer: { annotations, document }.
M.state = {}

--- Whether annotations and others' cursors are drawn. Toggled with
--- `:Annox overlay`; buffers in suggestion mode draw theirs regardless.
M.overlay_shown = true

--- How the suggestions of a buffer are drawn ("interleaved" or "blocks"),
--- in place of `config.suggestion_view`, by buffer. Toggled with
--- `:Annox! view`.
M.buffer_view = {}

--- Suggestions drawn the other way from the rest, by id. Toggled with
--- `:Annox view`.
M.flipped = {}

--- The filter of what `:Annox filter` shows in a buffer (see
--- `qflist.parse_filter`), and the text it was typed as, by buffer.
M.view_filter = {}
M.view_filter_text = {}

--- Suggestion mode state per buffer (see suggest_mode.lua).
M.suggesting = {}

return M
