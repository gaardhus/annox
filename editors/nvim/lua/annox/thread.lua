--- Threads and their history, in floating windows, with the change of a
--- suggestion shown as a diff block, also in floats other code opens.

local store = require("annox.store")
local util = require("annox.util")
local worddiff = require("annox.worddiff")

local client_for = util.client_for
local first_line = util.first_line
local request = util.request
local under_cursor = util.under_cursor
local with_annotation = util.with_annotation
local find_annotation = util.find_annotation
local resolved_text = util.resolved_text
local is_unread = util.is_unread
local target_range = util.target_range
local word_changes = worddiff.word_changes
local mark_words = worddiff.mark_words
local diff_block = worddiff.diff_block

local M = {}

-- Diff blocks styled in floats, some opened by other code: kept apart from
-- `ns`, so clearing them never touches the marks of an annotated buffer.
local diff_ns = vim.api.nvim_create_namespace("annox_diff")

--- `md` with each lone `~` escaped, outside code: GFM reads a pair of them as
--- strikethrough, but authors mostly mean "approximately". `~~` is kept.
local function escape_tildes(md)
  local out, fenced = {}, false
  for _, line in ipairs(vim.split(md, "\n")) do
    if line:match("^%s*```") or line:match("^%s*~~~") then
      fenced = not fenced
    elseif not fenced then
      local parts, start, code, j = {}, 1, 0, 1
      while j <= #line do
        local c = line:sub(j, j)
        if c == "`" then
          local n = #line:match("^`+", j)
          if code == 0 then
            code = n
          elseif code == n then
            code = 0
          end
          j = j + n
        else
          local prev, next_ = line:sub(j - 1, j - 1), line:sub(j + 1, j + 1)
          if c == "~" and code == 0 and prev ~= "~" and prev ~= "\\" and next_ ~= "~" then
            table.insert(parts, line:sub(start, j - 1) .. "\\")
            start = j
          end
          j = j + 1
        end
      end
      table.insert(parts, line:sub(start))
      line = table.concat(parts)
    end
    table.insert(out, line)
  end
  return out
end

--- Hides the backslash of each Markdown escape in float `fbuf`, as Markdown
--- renderers do: Neovim's own queries only color it.
local function conceal_escapes(fbuf)
  local ok, parser = pcall(vim.treesitter.get_parser, fbuf, "markdown")
  if not ok or not parser then
    return
  end
  parser:parse(true)
  local query = vim.treesitter.query.parse("markdown_inline", "(backslash_escape) @escape")
  parser:for_each_tree(function(tree, ltree)
    if ltree:lang() == "markdown_inline" then
      for _, node in query:iter_captures(tree:root(), fbuf) do
        local row, col = node:start()
        vim.api.nvim_buf_set_extmark(fbuf, diff_ns, row, col, { end_col = col + 1, conceal = "" })
      end
    end
  end)
end

--- Colors each @mention, such as `@claude`, in float `fbuf` with
--- `AnnoxMention`, outside code. An `@` inside a word, as in an email
--- address, doesn't start one.
local function mark_mentions(fbuf)
  local fenced = false
  for row, line in ipairs(vim.api.nvim_buf_get_lines(fbuf, 0, -1, false)) do
    if line:match("^%s*```") or line:match("^%s*~~~") then
      fenced = not fenced
    elseif not fenced then
      -- Code spans blanked out, keeping the columns.
      local text = line:gsub("(`+).-%1", function(m)
        return string.rep(" ", #m)
      end)
      local init = 1
      while true do
        local s, e = text:find("@[%w_][%w_.-]*", init)
        if not s then
          break
        end
        -- A mention doesn't end in "." or "-", as in "ask @ada."
        while text:sub(e, e):match("[.-]") do
          e = e - 1
        end
        if not text:sub(s - 1, s - 1):match("[%w_.@/-]") then
          vim.api.nvim_buf_set_extmark(fbuf, diff_ns, row - 1, s - 1, { end_col = e, hl_group = "AnnoxMention" })
        end
        init = e + 1
      end
    end
  end
end

--- The text suggestion `a` replaces: the quote it was made on once it's
--- closed, if the view has one (`annox/annotationsAt`), else read from `bufnr`.
local function old_text(a, bufnr)
  if a.status ~= "open" and type(a.quote) == "string" then
    return a.quote
  end
  return bufnr and resolved_text(a, bufnr) or ""
end

--- `people`' names, as in "Ada, Bob and Cy".
local function names(people)
  local out = {}
  for _, p in ipairs(people) do
    local author = type(p.author) == "table" and p.author or {}
    table.insert(out, author.name or author.id or "unknown")
  end
  if #out < 2 then
    return out[1] or ""
  end
  return table.concat(out, ", ", 1, #out - 1) .. " and " .. out[#out]
end

--- The reactions of message `x` as one line, such as "👀 Bob · 🎉 Ada and Cy",
--- leaving out `skip`, or nil if it has none.
local function reactions_line(x, skip)
  local parts = {}
  local reactions = type(x.reactions) == "table" and x.reactions or {}
  local keys = vim.tbl_keys(reactions)
  table.sort(keys)
  for _, r in ipairs(keys) do
    if r ~= skip and type(reactions[r]) == "table" and #reactions[r] > 0 then
      table.insert(parts, r .. " " .. names(reactions[r]))
    end
  end
  return #parts > 0 and table.concat(parts, " · ") or nil
end

--- Who approved suggestion `a` (§4.4.2), as lines: current approvals, then
--- those of an earlier version, after it was re-targeted.
local function approval_lines(a)
  local current, stale = {}, {}
  for _, ap in ipairs(type(a.approvals) == "table" and a.approvals or {}) do
    table.insert(ap.stale == true and stale or current, ap)
  end
  local lines = {}
  if #current > 0 then
    table.insert(lines, "👍 _approved by " .. names(current) .. "_")
  end
  if #stale > 0 then
    table.insert(lines, "_" .. names(stale) .. " approved an earlier version_")
  end
  return lines
end

--- The thread as markdown lines, and its messages as { id, header }, root
--- first, where `header` is the line that starts the message. A suggestion's
--- old text is read from `bufnr`.
local function thread_lines(a, bufnr)
  local lines, messages = {}, {}
  local function str(v)
    return type(v) == "string" and v or ""
  end
  local function person(x)
    local author = x.author or {}
    local line = string.format("**%s** · %s", author.name or author.id or "unknown", x.created or "")
    -- Edits are marked, with the editor named if it isn't the author (§2.4).
    local by = type(x.editedBy) == "table" and x.editedBy.author
    if type(by) == "table" then
      line = line .. (by.id == author.id and " · _edited_" or string.format(" · _edited by %s_", by.name or by.id))
    end
    if x.unread == true then
      line = line .. " · **new**"
    end
    return line
  end
  if a.kind == "suggestion" then
    local stale = (a.status == "open" and not a.applicable) and " (stale)" or ""
    table.insert(lines, string.format("**Suggestion%s:**", stale))
    local old = old_text(a, bufnr)
    vim.list_extend(lines, diff_block(old, type(a.edit) == "table" and str(a.edit.replacement) or ""))
    -- LSP decodes JSON null as vim.NIL, which is truthy.
    if type(a.reverts) == "string" then
      table.insert(lines, "_reverts an accepted suggestion_")
    end
    local by = type(a.retargetedBy) == "table" and a.retargetedBy.author
    if type(by) == "table" and by.id ~= (a.author or {}).id then
      table.insert(lines, string.format("_re-targeted by %s_", by.name or by.id))
    end
    vim.list_extend(lines, approval_lines(a))
    table.insert(lines, "")
  end
  if type(a.conflicts) == "table" and next(a.conflicts) then
    table.insert(lines, "⚠ **Conflicting changes:** " .. table.concat(vim.tbl_keys(a.conflicts), ", "))
    table.insert(lines, "")
  end
  local header = person(a) .. (a.status ~= "open" and ("  _" .. a.status .. "_") or "")
  table.insert(messages, { id = a.id, header = header })
  table.insert(lines, header)
  local tags = util.tag_line(a)
  if tags then
    -- Tags are plain text even inside the Markdown float.
    table.insert(lines, (tags:gsub("([\\`*_{}%[%]()<>~])", "\\%1")))
  end
  local assignees = require("annox.assign").line(a)
  if assignees then
    table.insert(lines, (("Assigned to " .. assignees):gsub("([\\`*_{}%[%]()<>~])", "\\%1")))
  end
  -- Concurrent links can be stored on both sides.
  local linked = {}
  for _, ids in ipairs({ a.links or {}, a.linkedFrom or {} }) do
    for _, id in ipairs(ids) do
      linked[id] = true
    end
  end
  if next(linked) then
    table.insert(lines, "Linked to " .. table.concat(vim.fn.sort(vim.tbl_keys(linked)), ", "))
  end
  vim.list_extend(lines, escape_tildes(str(a.body)))
  -- A suggestion's 👍 is shown as its approval, above.
  local reacted = reactions_line(a, a.kind == "suggestion" and "👍" or nil)
  if reacted then
    vim.list_extend(lines, { "", reacted })
  end
  for _, r in ipairs(a.replies or {}) do
    -- The markdown float expands a thematic break into a full-width rule.
    table.insert(lines, "---")
    table.insert(messages, { id = r.id, header = person(r) })
    table.insert(lines, person(r))
    vim.list_extend(lines, escape_tildes(str(r.body)))
    reacted = reactions_line(r)
    if reacted then
      vim.list_extend(lines, { "", reacted })
    end
  end
  return lines, messages
end

--- The old and new text of suggestion `a`, as shown in its diff block.
local function suggestion_change(a, bufnr)
  local new = type(a.edit) == "table" and a.edit.replacement
  return { old = old_text(a, bufnr), new = type(new) == "string" and new or "" }
end

--- Styles the diff blocks of `changes` ({ old, new }) wherever they show in
--- `fbuf`, as "- " and "+ " lines: the changed lines in plain text, and the
--- words that changed in a stronger tint. Found by content, so it works on
--- floats other plugins render, whose code fences may be gone.
local function style_diff_blocks(fbuf, changes)
  local lines = vim.api.nvim_buf_get_lines(fbuf, 0, -1, false)
  for _, c in ipairs(changes) do
    -- The diff colors only the background; the code block's own text color
    -- would show through, so the changed lines get theirs.
    local want, groups = {}, {}
    for _, side in ipairs({ { "- ", c.old, "AnnoxThreadDeletion" }, { "+ ", c.new, "AnnoxThreadInsertion" } }) do
      if side[2] ~= "" then
        for _, l in ipairs(vim.split(side[2], "\n")) do
          table.insert(want, side[1] .. l)
          table.insert(groups, side[3])
        end
      end
    end
    for row = 0, #lines - #want do
      local found = #want > 0
      for i, w in ipairs(want) do
        if lines[row + i] ~= w then
          found = false
          break
        end
      end
      if found then
        for i, w in ipairs(want) do
          vim.api.nvim_buf_set_extmark(
            fbuf,
            diff_ns,
            row + i - 1,
            0,
            { end_col = #w, hl_group = groups[i], priority = 200 }
          )
        end
        local del, add = word_changes(c.old, c.new)
        local old_rows = c.old == "" and 0 or #vim.split(c.old, "\n")
        mark_words(fbuf, diff_ns, del, "AnnoxWordDeletion", row, 2)
        mark_words(fbuf, diff_ns, add, "AnnoxWordInsertion", row + old_rows, 2)
      end
    end
  end
end

--- Opens `a`'s thread in a floating window.
local function open_thread(a, bufnr, opts)
  local lines, messages = thread_lines(a, bufnr)
  local fbuf, win =
    vim.lsp.util.open_floating_preview(lines, "markdown", vim.tbl_extend("force", { border = "rounded" }, opts or {}))
  -- Styled here, for `a`, which needn't be under the cursor.
  vim.b[fbuf].annox_own_float = true
  conceal_escapes(fbuf)
  mark_mentions(fbuf)
  if a.kind == "suggestion" and bufnr then
    style_diff_blocks(fbuf, { suggestion_change(a, bufnr) })
  end
  return fbuf, win, messages
end

--- The id of the message under the cursor in thread float `fbuf`: the last
--- one whose header is at or above it, matched in order. Lines above the
--- first header, such as a suggestion's diff, belong to the root, and the
--- second result is true there.
local function message_at(fbuf, messages)
  local row = vim.api.nvim_win_get_cursor(0)[1]
  local found, want = messages[1], 1
  for _, line in ipairs(vim.api.nvim_buf_get_lines(fbuf, 0, row, false)) do
    if messages[want] and line == messages[want].header then
      found, want = messages[want], want + 1
    end
  end
  return found.id, want == 1
end

--- Styles the diff blocks of the suggestions under the cursor in float
--- `win`, which some other code opened, such as the LSP hover.
local function style_hover(win, fbuf)
  local source = vim.api.nvim_get_current_buf()
  if
    not vim.api.nvim_win_is_valid(win)
    or vim.api.nvim_win_get_buf(win) ~= fbuf
    or vim.b[fbuf].annox_own_float
    or store.state[fbuf]
    or source == fbuf
    or not client_for(source)
  then
    return
  end
  local changes = {}
  for _, a in ipairs(under_cursor(source)) do
    if a.kind == "suggestion" and a.status == "open" then
      table.insert(changes, suggestion_change(a, source))
    end
  end
  vim.api.nvim_buf_clear_namespace(fbuf, diff_ns, 0, -1)
  conceal_escapes(fbuf)
  mark_mentions(fbuf)
  style_diff_blocks(fbuf, changes)
end

--- Shows the thread under the cursor in a floating window, with the cursor
--- in it, so that its keys work at once.
function M.thread(opts)
  with_annotation(opts or {}, nil, function(id)
    local bufnr = vim.api.nvim_get_current_buf()
    local a = find_annotation(bufnr, id)
    if not a then
      return
    end
    local source = vim.api.nvim_get_current_win()
    local fbuf, win, messages = open_thread(a, bufnr, { focus_id = "annox" })
    -- Shown as new this once; the server pushes the thread back as read.
    if store.config.mark_read_on_open and is_unread(a) then
      request(bufnr, "annox/markRead", { annotations = { a.id } })
    end
    -- Running it again focuses the float instead, which then needs no setup.
    if vim.b[fbuf].annox_thread_keys then
      return
    end
    vim.b[fbuf].annox_thread_keys = true
    local has_links = #(a.links or {}) + #(a.linkedFrom or {}) > 0
    local footer = (a.kind == "suggestion" and a.status == "open" and " a approve ·" or "")
      .. " + react · e edit · r reply · t tag · A assign · L link ·"
      .. (has_links and " o open linked ·" or "")
      .. " d delete · q close "
    pcall(vim.api.nvim_win_set_config, win, { footer = footer, footer_pos = "right" })
    -- The float is as wide as the thread's text, which can be narrower than
    -- the footer, and Neovim cuts a footer off on the left. Widen it to fit
    -- (Neovim moves it left to stay on screen), and fit the height again,
    -- since wider wraps less.
    local width = math.min(vim.fn.strdisplaywidth(footer), vim.o.columns - 2)
    if vim.api.nvim_win_get_width(win) < width then
      local height = vim.api.nvim_win_get_height(win)
      vim.api.nvim_win_set_width(win, width)
      vim.api.nvim_win_set_height(win, math.min(height, vim.api.nvim_win_text_height(win, {}).all))
    end
    -- Back in the annotated buffer, which the commands act on.
    local function act(fn)
      return function()
        local id, above = message_at(fbuf, messages)
        vim.api.nvim_win_close(win, true)
        if vim.api.nvim_win_is_valid(source) then
          vim.api.nvim_set_current_win(source)
        end
        fn(id, above)
      end
    end
    local map = function(lhs, fn, desc)
      vim.keymap.set("n", lhs, act(fn), { buffer = fbuf, nowait = true, desc = desc })
    end
    -- On a suggestion, the diff above its author edits the suggested text, and
    -- the rest its explanation.
    map("e", function(id, above)
      local field = a.kind == "suggestion" and id == a.id and (above and "replacement" or "body") or nil
      require("annox.edit").edit({ annotation = id, field = field })
    end, "annox: edit the message under the cursor")
    map("d", function(id)
      require("annox.actions").delete({ annotation = id })
    end, "annox: delete the message under the cursor")
    map("r", function()
      require("annox.actions").reply({ annotation = a.id })
    end, "annox: reply to the thread")
    map("+", function(id)
      require("annox.actions").react({ annotation = id })
    end, "annox: react to the message under the cursor")
    map("-", function(id)
      require("annox.actions").react({ annotation = id, removed = true })
    end, "annox: remove a reaction from the message under the cursor")
    map("t", function()
      require("annox.relate").tag({ annotation = a.id })
    end, "annox: tag the thread")
    map("A", function()
      require("annox.assign").assign({ annotation = a.id })
    end, "annox: assign the thread to someone")
    map("L", function()
      require("annox.relate").link({ annotation = a.id })
    end, "annox: link the thread to another")
    if has_links then
      map("o", function()
        require("annox.relate").related({ annotation = a.id })
      end, "annox: open a thread linked to this one")
    end
    if a.kind == "suggestion" and a.status == "open" then
      map("a", function()
        require("annox.actions").approve({ annotation = a.id })
      end, "annox: approve the suggestion")
    end
    -- Unlike a hover, entered at once: the footer's keys work only inside.
    -- Leaving the float closes it.
    vim.api.nvim_set_current_win(win)
  end)
end

local event_verbs = {
  edit = "edited",
  reanchor = "re-anchored (automatic)",
  retarget = "retargeted",
  delete = "deleted",
  restore = "restored",
}
local status_verbs = { open = "reopened", withdrawn = "withdrew" }
local create_verbs = { comment = "commented", suggestion = "suggested", reply = "replied" }

--- What a history event did, as a past-tense verb, with the first line of its
--- text if it has any. `replies` holds the thread's reply ids, so that events
--- changing a reply say so.
local function event_action(e, replies)
  local verb
  if e.type == "create" then
    verb = create_verbs[e.kind] or "created"
  elseif e.type == "tag" then
    verb = (e.removed == true and "untagged " or "tagged ") .. tostring(e.tag)
  elseif e.type == "assign" then
    local who = type(e.assignee) == "table" and (e.assignee.name or e.assignee.id) or "?"
    verb = (e.removed == true and "unassigned " or "assigned ") .. tostring(who)
  elseif e.type == "link" then
    verb = (e.removed == true and "unlinked " or "linked ") .. tostring(e.target)
  elseif e.type == "react" then
    local reaction = tostring(e.reaction)
    verb = (e.removed == true and "removed " .. reaction or "reacted " .. reaction)
      .. (replies[e.annotation] and " on reply" or "")
  elseif e.type == "status" then
    verb = status_verbs[e.status] or tostring(e.status)
  else
    verb = (event_verbs[e.type] or e.type) .. (replies[e.annotation] and " reply" or "")
  end
  local text = type(e.body) == "string" and e.body or (e.edit and e.edit.replacement)
  local detail = text and first_line(text) or ""
  return detail ~= "" and (verb .. ": " .. detail) or verb
end

--- Shows the history of the annotation under the cursor (§2.5.5).
function M.history(opts)
  opts = opts or {}
  local bufnr = vim.api.nvim_get_current_buf()
  with_annotation(opts, nil, function(id)
    request(bufnr, "annox/history", { annotation = id }, function(events)
      local function who(e)
        return e.author and (e.author.name or e.author.id) or "unknown"
      end
      local width, replies = 0, {}
      for _, e in ipairs(events) do
        width = math.max(width, vim.fn.strdisplaywidth(who(e)))
        if e.type == "create" and e.kind == "reply" then
          replies[e.id] = true
        end
      end
      local lines = {}
      for _, e in ipairs(events) do
        local name = who(e) .. string.rep(" ", width - vim.fn.strdisplaywidth(who(e)))
        table.insert(lines, string.format("%s  %s  %s", e.time, name, event_action(e, replies)))
      end
      vim.lsp.util.open_floating_preview(lines, "text", { border = "rounded", focus_id = "annox-history" })
    end)
  end)
end

--- Shows every annotation on the selection or under the cursor, closed and
--- accepted ones included, oldest first: everything said about that text.
function M.here(opts)
  opts = opts or {}
  local bufnr = vim.api.nvim_get_current_buf()
  local params = { textDocument = { uri = vim.uri_from_bufnr(bufnr) }, range = target_range(bufnr, opts) }
  request(bufnr, "annox/annotationsAt", params, function(result)
    local all = result.annotations or {}
    if #all == 0 then
      return vim.notify("annox: no annotations on this text", vim.log.levels.INFO)
    end
    table.sort(all, function(x, y)
      return (x.created or "") < (y.created or "")
    end)
    local lines, changes = {}, {}
    for i, a in ipairs(all) do
      if i > 1 then
        table.insert(lines, "")
      end
      table.insert(lines, string.format("## Line %d · %s %s", a.at.start.line + 1, a.status, a.kind))
      table.insert(lines, "")
      vim.list_extend(lines, (thread_lines(a, bufnr)))
      if a.kind == "suggestion" then
        table.insert(changes, suggestion_change(a, bufnr))
      end
    end
    local fbuf = vim.lsp.util.open_floating_preview(lines, "markdown", { border = "rounded", focus_id = "annox-here" })
    vim.b[fbuf].annox_own_float = true
    conceal_escapes(fbuf)
    mark_mentions(fbuf)
    style_diff_blocks(fbuf, changes)
  end)
end

M.open_thread = open_thread
M.style_hover = style_hover

return M
