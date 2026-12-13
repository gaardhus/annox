--- Helpers shared by the annox modules: talking to the server, positions,
--- and picking the annotation to act on.

local store = require("annox.store")

local function client_for(bufnr)
  return vim.lsp.get_clients({ bufnr = bufnr, name = "annox" })[1]
end

--- Byte column of an LSP position in `bufnr`.
local function byte_col(bufnr, pos, encoding)
  local line = vim.api.nvim_buf_get_lines(bufnr, pos.line, pos.line + 1, false)[1] or ""
  local ok, col = pcall(vim.str_byteindex, line, encoding, pos.character, false)
  return ok and col or #line
end

local function first_line(text)
  return type(text) == "string" and text:match("^[^\n]*") or nil
end

--- Sends an `annox/*` request for the current buffer.
local function request(bufnr, method, params, done)
  local client = client_for(bufnr)
  if not client then
    vim.notify("annox: no annox server attached to this buffer", vim.log.levels.WARN)
    return
  end
  client:request(method, params, function(err, result)
    if err then
      vim.notify(string.format("annox: %s failed: %s", method, err.message), vim.log.levels.ERROR)
    elseif done then
      done(result)
    end
  end, bufnr)
end

--- The LSP position of the cursor.
local function cursor_position(bufnr, encoding)
  local row, col = unpack(vim.api.nvim_win_get_cursor(0))
  local line = vim.api.nvim_buf_get_lines(bufnr, row - 1, row, false)[1] or ""
  return { line = row - 1, character = vim.str_utfindex(line, encoding, math.min(col, #line), false) }
end

--- The LSP range of the last visual selection.
local function visual_range(bufnr, encoding)
  local s, e = vim.fn.getpos("'<"), vim.fn.getpos("'>")
  local function position(row, byte)
    local line = vim.api.nvim_buf_get_lines(bufnr, row - 1, row, false)[1] or ""
    byte = math.min(byte, #line)
    return { line = row - 1, character = vim.str_utfindex(line, encoding, byte, false) }
  end
  local end_line = vim.api.nvim_buf_get_lines(bufnr, e[2] - 1, e[2], false)[1] or ""
  local end_byte = #end_line
  if e[3] <= #end_line then
    end_byte = e[3] + vim.str_utf_end(end_line, e[3]) -- one past the last selected character
  end
  return { start = position(s[2], s[3] - 1), ["end"] = position(e[2], end_byte) }
end

local function before(a, b)
  return a.line < b.line or (a.line == b.line and a.character <= b.character)
end

--- Annotations for which `range_of(a)` contains the cursor.
local function at_cursor(bufnr, range_of)
  local state, client = store.state[bufnr], client_for(bufnr)
  if not state or not client then
    return {}
  end
  local enc = client.offset_encoding
  local pos = cursor_position(bufnr, enc)
  -- The cursor's character ends where an empty range starts: an insertion
  -- or point comment is drawn between the two characters, so both count.
  local row, col = unpack(vim.api.nvim_win_get_cursor(0))
  local line = vim.api.nvim_buf_get_lines(bufnr, row - 1, row, false)[1] or ""
  local after = col < #line and col + vim.str_utf_end(line, col + 1) + 1 or col
  local hits = {}
  for _, a in ipairs(state.annotations) do
    local r = range_of(a)
    local empty = r and r.start.line == r["end"].line and r.start.character == r["end"].character
    local touching = empty and r.start.line == row - 1 and byte_col(bufnr, r.start, enc) == after
    if r and (touching or (before(r.start, pos) and before(pos, r["end"]))) then
      table.insert(hits, a)
    end
  end
  return hits
end

--- Annotations whose range contains the cursor.
local function under_cursor(bufnr)
  return at_cursor(bufnr, function(a)
    return a.resolution and a.resolution.range
  end)
end

--- Open orphaned annotations whose suggested location contains the cursor.
local function orphans_under_cursor(bufnr)
  return at_cursor(bufnr, function(a)
    local s = a.status == "open" and a.resolution and a.resolution.state == "orphaned" and a.resolution.suggested
    return s and s.range
  end)
end

local function buffer_annotations(bufnr, keep)
  return vim.tbl_filter(keep, (store.state[bufnr] or {}).annotations or {})
end

--- Each of `roots`, followed by its replies that aren't deleted.
local function with_replies(roots)
  local out = {}
  for _, a in ipairs(roots) do
    table.insert(out, a)
    for _, r in ipairs(a.replies or {}) do
      if not r.deleted then
        table.insert(out, r)
      end
    end
  end
  return out
end

--- Whether thread `a` has changes by others you haven't read (§5.13): in
--- its root or in a reply.
local function is_unread(a)
  if a.unread == true then
    return true
  end
  for _, r in ipairs(a.replies or {}) do
    if r.unread == true then
      return true
    end
  end
  return false
end

--- The buffer text `a` resolves to, or "" when it has no range.
local function resolved_text(a, bufnr)
  local r = type(a.resolution) == "table" and a.resolution.range
  local client = client_for(bufnr)
  if type(r) ~= "table" or not client then
    return ""
  end
  local enc = client.offset_encoding
  local ok, text = pcall(
    vim.api.nvim_buf_get_text,
    bufnr,
    r.start.line,
    byte_col(bufnr, r.start, enc),
    r["end"].line,
    byte_col(bufnr, r["end"], enc),
    {}
  )
  return ok and table.concat(text, "\n") or ""
end

--- `text` on one line for a picker, quoted, with each line break as "↵":
--- whole if it fits in `max` characters, else its start and end around "…".
local function snippet(text, max)
  local flat = (text or ""):gsub("%s*\n%s*", " ↵ ")
  local len = vim.fn.strchars(flat)
  if len > max then
    local head = math.ceil((max - 1) * 0.6)
    local tail = max - 1 - head
    flat = vim.fn.strcharpart(flat, 0, head) .. "…" .. vim.fn.strcharpart(flat, len - tail, tail)
  end
  return '"' .. flat .. '"'
end

--- What suggestion `a` does, as `"old" → "new"`, `delete "old"`, or `insert
--- "new"`: the old text is its quote once closed, else read from `bufnr`.
--- Just `→ "new"` when that's unknown (no `bufnr`, or orphaned).
local function describe_edit(a, bufnr)
  local new = a.edit and a.edit.replacement or ""
  local old
  if a.status ~= "open" and type(a.quote) == "string" then
    old = a.quote
  elseif bufnr and type(a.resolution) == "table" and a.resolution.range then
    old = resolved_text(a, bufnr)
  end
  if old == nil then
    return "→ " .. snippet(new, 40)
  elseif old == "" then
    return "insert " .. snippet(new, 40)
  elseif new == "" then
    return "delete " .. snippet(old, 40)
  end
  return snippet(old, 20) .. " → " .. snippet(new, 30)
end

local function tag_line(a)
  if type(a.tags) == "table" and #a.tags > 0 then
    return "#" .. table.concat(a.tags, " #")
  end
end

--- One line describing annotation `a` in a picker or list; pass `bufnr`,
--- the buffer `a` is on, to show the text a suggestion replaces.
local function describe(a, bufnr)
  if a.kind == "reply" then
    local author = a.author or {}
    return string.format("  reply · %s: %s", author.name or author.id or "unknown", first_line(a.body) or "")
  end
  if a.kind == "suggestion" and a.field == "body" then
    return string.format("  explanation: %s", first_line(a.body) or "(none yet)")
  end
  if a.kind == "suggestion" then
    -- The author first, so a narrow picker cuts off text rather than who.
    local author = a.author or {}
    local by = author.name or author.id
    return string.format("suggestion%s: %s", by and (" · " .. by) or "", describe_edit(a, bufnr))
  end
  return string.format("comment: %s", first_line(a.body) or tag_line(a) or "(highlight)")
end

local pick_ns = vim.api.nvim_create_namespace("annox_pick")

--- Marks the span of each of `items` in `bufnr` as `[n]…[/n]`, `n` its place
--- in the menu, each in its own colour, so overlapping ones can be told apart.
local function mark_candidates(bufnr, items)
  vim.api.nvim_buf_clear_namespace(bufnr, pick_ns, 0, -1)
  local client = client_for(bufnr)
  if not client then
    return
  end
  local enc = client.offset_encoding
  for i, a in ipairs(items) do
    -- A reply or an explanation is drawn on its thread's span, not its own.
    local r = a.kind ~= "reply" and a.field ~= "body" and type(a.resolution) == "table" and a.resolution.range
    if r then
      local group = "AnnoxPick" .. ((i - 1) % 4 + 1)
      local sc, ec = byte_col(bufnr, r.start, enc), byte_col(bufnr, r["end"], enc)
      pcall(vim.api.nvim_buf_set_extmark, bufnr, pick_ns, r.start.line, sc, {
        end_row = r["end"].line,
        end_col = ec,
        hl_group = group,
        priority = 200 + i,
        virt_text = { { "[" .. i .. "]", group } },
        virt_text_pos = "inline",
        right_gravity = false,
      })
      pcall(vim.api.nvim_buf_set_extmark, bufnr, pick_ns, r["end"].line, ec, {
        virt_text = { { "[/" .. i .. "]", group } },
        virt_text_pos = "inline",
        priority = 200 + i,
      })
    end
  end
  vim.cmd.redraw()
end

--- `vim.ui.select` over annotations `items` on the current buffer, showing
--- what each is with `describe` and, while the menu is open, where.
local function select_annotation(items, prompt, fn)
  local bufnr = vim.api.nvim_get_current_buf()
  mark_candidates(bufnr, items)
  local function format(a)
    return describe(a, bufnr)
  end
  vim.ui.select(items, { prompt = prompt, format_item = format }, function(a)
    if vim.api.nvim_buf_is_valid(bufnr) then
      vim.api.nvim_buf_clear_namespace(bufnr, pick_ns, 0, -1)
    end
    if a then
      fn(a)
    end
  end)
end

--- Calls `fn(id)` with `opts.annotation`, or with the annotation under the
--- cursor (asking if there are several), filtered by `keep`.
local function with_annotation(opts, keep, fn)
  if opts.annotation then
    return fn(opts.annotation)
  end
  local hits = vim.tbl_filter(keep or function()
    return true
  end, under_cursor(vim.api.nvim_get_current_buf()))
  if #hits == 0 then
    local orphaned = #orphans_under_cursor(vim.api.nvim_get_current_buf()) > 0
    vim.notify(
      orphaned and "annox: the annotation here is orphaned, see :Annox orphans"
        or "annox: no matching annotation under the cursor",
      vim.log.levels.INFO
    )
  elseif #hits == 1 then
    fn(hits[1].id)
  else
    select_annotation(hits, "Annotation", function(a)
      fn(a.id)
    end)
  end
end

--- Calls `fn(text)` with `value`, or asks for it: on one line, or in a float
--- when `default` spans lines (a multi-line selection to suggest on) or the
--- text is a Markdown body (`opts.markdown`), which may run long or span
--- lines. `opts` goes on to `annox.edit.input`.
local function with_input(value, prompt, default, fn, opts)
  if value then
    return fn(value)
  end
  opts = opts or {}
  if opts.markdown or type(default) == "string" and default:find("\n") then
    -- Required here: annox.edit requires this module.
    return require("annox.edit").input(
      prompt,
      default,
      fn,
      vim.tbl_extend("force", opts, { filetype = opts.markdown and "markdown" or nil, markdown = nil })
    )
  end
  vim.ui.input({ prompt = prompt, default = default }, function(text)
    if text and text ~= "" then
      fn(text)
    end
  end)
end

local function target_range(bufnr, opts)
  local enc = client_for(bufnr).offset_encoding
  if opts.range then
    return opts.range
  elseif opts.visual then
    return visual_range(bufnr, enc)
  end
  local pos = cursor_position(bufnr, enc)
  return { start = pos, ["end"] = pos }
end

local function find_annotation(bufnr, id)
  for _, a in ipairs((store.state[bufnr] or {}).annotations or {}) do
    if a.id == id then
      return a
    end
  end
end

--- Calls `fn(annotation)` with `opts.annotation`'s view, the only candidate,
--- or the one the user picks.
local function pick(opts, candidates, prompt, fn)
  if opts.annotation then
    for _, a in ipairs(candidates) do
      if a.id == opts.annotation then
        return fn(a)
      end
    end
    return vim.notify("annox: that annotation doesn't apply here", vim.log.levels.WARN)
  end
  if #candidates == 0 then
    return vim.notify("annox: nothing to " .. prompt:lower(), vim.log.levels.INFO)
  elseif #candidates == 1 then
    return fn(candidates[1])
  end
  select_annotation(candidates, prompt, fn)
end

return {
  client_for = client_for,
  byte_col = byte_col,
  first_line = first_line,
  tag_line = tag_line,
  request = request,
  visual_range = visual_range,
  before = before,
  under_cursor = under_cursor,
  orphans_under_cursor = orphans_under_cursor,
  buffer_annotations = buffer_annotations,
  with_replies = with_replies,
  describe = describe,
  is_unread = is_unread,
  with_annotation = with_annotation,
  with_input = with_input,
  target_range = target_range,
  find_annotation = find_annotation,
  resolved_text = resolved_text,
  pick = pick,
}
