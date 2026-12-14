--- The quickfix list of a buffer's annotations, which follows them as they change.

local store = require("annox.store")
local util = require("annox.util")

local client_for = util.client_for
local byte_col = util.byte_col
local describe = util.describe

local M = {}

--- Quickfix list ids made by `M.list`, by buffer, so they can follow edits.
local lists = {}

--- Filters of the lists made by `M.list`, by buffer, so a refresh keeps them.
local filters = {}

--- The kinds `kind=` takes. A highlight is a comment with no body: kept apart
--- from comments because it's shown and made as one (`:Annox highlight`), as
--- `annox list --kind highlight` does.
local KINDS = { comment = true, highlight = true, suggestion = true }

local function kind_of(a)
  if a.kind == "comment" and (type(a.body) ~= "string" or a.body == "") then
    return "highlight"
  end
  return a.kind
end

local function is_when(s)
  return s:match("^%d%d%d%d%-%d%d%-%d%d$") ~= nil or s:match("^%d%d%d%d%-%d%d%-%d%dT%d%d:%d%d:%d%dZ$") ~= nil
end

--- Parses `key=value` words into a filter: `kind` (`comment`, `highlight`
--- or `suggestion`, repeatable or comma-separated, any of), `tag` (repeatable
--- or comma-separated, all required), `author` (id or name, any of),
--- `assignee` (repeatable or comma-separated, any of: `me`, `none`, a
--- handle, an author id or a name), `since` and `until` (UTC date or
--- timestamp). Returns nil and a message if invalid.
function M.parse_filter(words)
  local f = { kinds = {}, tags = {}, authors = {}, assignees = {} }
  for _, word in ipairs(words) do
    local key, value = word:match("^(%w+)=(.+)$")
    if key == "kind" then
      for _, k in ipairs(vim.split(value, ",", { trimempty = true })) do
        if not KINDS[k] then
          return nil, string.format("%s isn't a kind (use comment, highlight or suggestion)", k)
        end
        table.insert(f.kinds, k)
      end
    elseif key == "tag" then
      vim.list_extend(f.tags, vim.split(value, ",", { trimempty = true }))
    elseif key == "assignee" then
      vim.list_extend(f.assignees, vim.split(value, ",", { trimempty = true }))
    elseif key == "author" then
      table.insert(f.authors, value)
    elseif key == "since" or key == "until" then
      if not is_when(value) then
        return nil, string.format("%s isn't a UTC date (2026-09-28) or timestamp (2026-09-28T14:33:00Z)", value)
      end
      f[key] = value
    else
      return nil, "unknown filter " .. word .. " (use kind=, tag=, author=, assignee=, since= or until=)"
    end
  end
  if #f.kinds == 0 and #f.tags == 0 and #f.authors == 0 and #f.assignees == 0 and not f.since and not f["until"] then
    return nil
  end
  -- Handles and `me` are the workspace's, so look them up once, now.
  if #f.assignees > 0 then
    f.people = require("annox.assign").people(vim.api.nvim_get_current_buf()) or {}
  end
  return f
end

--- Completions for the word `lead` being typed as a filter: the keys, then
--- the declared tags, the authors of this buffer's annotations, or the dates
--- they were created on (and today). `line` is everything typed so far, so
--- that what is already there isn't offered again. Also the `completion` of
--- the `:Annox filter` prompt.
function M.complete_filter(lead, line)
  local bufnr = vim.api.nvim_get_current_buf()
  local before = vim.split(line or "", "%s+", { trimempty = true })
  -- The word being typed is the last one, unless the line ends in a space.
  if (line or ""):match("%S$") then
    table.remove(before)
  end
  local used, typed = {}, {}
  for _, w in ipairs(before) do
    local k, v = w:match("^(%w+)=(.*)$")
    if k then
      used[k] = true
      typed[w] = true
      if k == "kind" or k == "tag" or k == "assignee" then
        for _, t in ipairs(vim.split(v, ",", { trimempty = true })) do
          typed[k .. "=" .. t] = true
        end
      end
    end
  end
  local annotations = (store.state[bufnr] or {}).annotations or {}
  local key, value = lead:match("^(%w+)=(.*)$")
  local words = {}
  if not key then
    for _, k in ipairs({ "kind", "tag", "author", "assignee", "since", "until" }) do
      -- A date bound can be given once.
      if not ((k == "since" or k == "until") and used[k]) then
        table.insert(words, k .. "=")
      end
    end
  elseif key == "kind" or key == "tag" or key == "assignee" then
    -- Kinds, tags and assignees are comma-separated, so complete the last one.
    local done, last = value:match("^(.*,)([^,]*)$")
    local prefix = key .. "=" .. (done or "")
    lead = prefix .. (last or value)
    local chosen = {}
    for _, t in ipairs(vim.split(done or "", ",", { trimempty = true })) do
      chosen[t] = true
    end
    local values = key == "kind" and { "comment", "highlight", "suggestion" }
      or key == "tag" and require("annox.relate").declared_tags(bufnr)
      or vim.list_extend({ "me", "none" }, require("annox.assign").handles(bufnr))
    for _, t in ipairs(values) do
      if not chosen[t] and not typed[key .. "=" .. t] then
        table.insert(words, prefix .. t)
      end
    end
  elseif key == "author" then
    local seen = {}
    for _, a in ipairs(annotations) do
      for _, who in ipairs({ a.author and a.author.id, a.author and a.author.name }) do
        local w = who and "author=" .. who
        if w and not seen[w] and not typed[w] then
          seen[w] = true
          table.insert(words, w)
        end
      end
    end
    table.sort(words)
  elseif (key == "since" or key == "until") and not used[key] then
    local days = { [os.date("!%Y-%m-%d")] = true }
    for _, a in ipairs(annotations) do
      if a.created then
        days[a.created:sub(1, 10)] = true
      end
    end
    for day in pairs(days) do
      table.insert(words, key .. "=" .. day)
    end
    table.sort(words)
  end
  return vim.tbl_filter(function(w)
    return vim.startswith(w, lead)
  end, words)
end

function M.matches(f, a)
  local by = a.author or {}
  local created = a.created or ""
  if #(f.kinds or {}) > 0 and not vim.tbl_contains(f.kinds, kind_of(a)) then
    return false
  end
  for _, tag in ipairs(f.tags) do
    if not vim.tbl_contains(a.tags or {}, tag) then
      return false
    end
  end
  if #f.authors > 0 then
    local ok = false
    for _, who in ipairs(f.authors) do
      ok = ok or who == by.id or who == by.name
    end
    if not ok then
      return false
    end
  end
  if #(f.assignees or {}) > 0 then
    local assigned = a.assignees or {}
    local ok = false
    for _, who in ipairs(f.assignees) do
      if who == "none" then
        ok = ok or #assigned == 0
      else
        local person
        if f.people then
          person = select(2, require("annox.assign").find(f.people, who))
        end
        for _, x in ipairs(assigned) do
          ok = ok or (person and x.id == person.id) or x.id == who or x.name == who
        end
      end
    end
    if not ok then
      return false
    end
  end
  if f.since and created < f.since then
    return false
  end
  -- A date covers its whole day.
  if f["until"] and created:sub(1, #f["until"]) > f["until"] then
    return false
  end
  return true
end

--- The buffer's annotations as quickfix items, in document order.
local function list_items(bufnr)
  local client = client_for(bufnr)
  local items = {}
  local filter = filters[bufnr]
  for _, a in ipairs((store.state[bufnr] or {}).annotations or {}) do
    if filter and not M.matches(filter, a) then
      goto continue
    end
    local r = a.resolution and a.resolution.range
    local s = a.resolution and a.resolution.suggested
    local at = r or (s and s.range)
    table.insert(items, {
      bufnr = bufnr,
      lnum = at and at.start.line + 1 or 1,
      col = at and client and byte_col(bufnr, at.start, client.offset_encoding) + 1 or 1,
      text = describe(a) .. (r and "" or s and " [orphaned, may belong here]" or " [orphaned]"),
      placed = at ~= nil,
      user_data = a.id,
    })
    ::continue::
  end
  -- Document order, with orphans that have nowhere to point last.
  table.sort(items, function(x, y)
    if x.placed ~= y.placed then
      return x.placed
    end
    if x.lnum ~= y.lnum then
      return x.lnum < y.lnum
    end
    return x.col < y.col
  end)
  return items
end

--- Rebuilds the buffer's `M.list` quickfix list, if it is still around, and
--- keeps the current entry on the same annotation or the one that followed it.
local function refresh_list(bufnr)
  local id = lists[bufnr]
  if not id then
    return
  end
  local old = vim.fn.getqflist({ id = id, items = 0, idx = 0 })
  if old.id == 0 then
    lists[bufnr] = nil
    return
  end
  local items = list_items(bufnr)
  local index = {}
  for i, item in ipairs(items) do
    index[item.user_data] = i
  end
  -- The first annotation at or after the current entry that survived, or the
  -- last one.
  local idx = #items
  for i = math.max(old.idx, 1), #old.items do
    if index[old.items[i].user_data] then
      idx = index[old.items[i].user_data]
      break
    end
  end
  vim.fn.setqflist({}, "r", { id = id, items = items, idx = math.max(idx, 1) })
end

--- Puts the buffer's annotations in the quickfix list, which then follows
--- them as they are accepted, resolved, or moved.
---
--- With `opts.filter` (see `parse_filter`), only the annotations that match.
function M.list(opts)
  local bufnr = vim.api.nvim_get_current_buf()
  local filter = opts and opts.filter
  filters[bufnr] = filter
  local items = list_items(bufnr)
  if filter and #items == 0 then
    return vim.notify("annox: no annotations match", vim.log.levels.INFO)
  end
  vim.fn.setqflist({}, " ", { title = filter and "annox: filtered" or "annox", items = items })
  lists[bufnr] = vim.fn.getqflist({ id = 0 }).id
  vim.cmd.copen()
end

--- Shows only the annotations that match `words` (see `parse_filter`) in the
--- buffer, or all of them again when the word is `clear`. Without `words` it
--- says what is shown now.
function M.filter(words)
  local bufnr = vim.api.nvim_get_current_buf()
  local usage = "use kind=, tag=, author=, assignee=, since= or until=, or `clear`"
  if not words or #words == 0 then
    local text = store.view_filter_text[bufnr]
    if text then
      return vim.notify(string.format("annox: showing only %s (`:Annox filter clear` to show all)", text))
    end
    return vim.notify("annox: no filter given (" .. usage .. ")", vim.log.levels.WARN)
  end
  local filter, err
  if not (#words == 1 and words[1] == "clear") then
    filter, err = M.parse_filter(words)
  end
  if err then
    return vim.notify("annox: " .. err, vim.log.levels.ERROR)
  end
  store.view_filter[bufnr] = filter
  store.view_filter_text[bufnr] = filter and table.concat(words, " ") or nil
  require("annox.render").render(bufnr)
  if not filter then
    return vim.notify("annox: showing every annotation")
  end
  local all = (store.state[bufnr] or {}).annotations or {}
  local shown = #vim.tbl_filter(function(a)
    return M.matches(filter, a)
  end, all)
  vim.notify(string.format("annox: showing %d of %d annotations (`:Annox filter clear` to show all)", shown, #all))
end

--- Puts every thread with changes you haven't read (§5.13) in the quickfix
--- list, across the workspace, whether its file is open or not.
function M.unread()
  local bufnr = vim.api.nvim_get_current_buf()
  require("annox.util").request(bufnr, "annox/unread", {}, function(result)
    local client = client_for(bufnr)
    local items = {}
    for _, doc in ipairs(result.documents or {}) do
      local file = vim.uri_to_fname(doc.textDocument.uri)
      local b = vim.fn.bufnr(file)
      for _, a in ipairs(doc.annotations) do
        local r = a.resolution and (a.resolution.range or (a.resolution.suggested and a.resolution.suggested.range))
        local new = {}
        if a.unread == true then
          table.insert(new, a.status ~= "open" and a.status or "new")
        end
        local replies = #vim.tbl_filter(function(x)
          return x.unread == true
        end, a.replies or {})
        if replies > 0 then
          table.insert(new, string.format("%d new repl%s", replies, replies == 1 and "y" or "ies"))
        end
        table.insert(items, {
          filename = file,
          lnum = r and r.start.line + 1 or 1,
          -- Exact for loaded buffers; elsewhere the LSP column, which is right for ASCII.
          col = r
              and (b > 0 and vim.api.nvim_buf_is_loaded(b) and client and byte_col(b, r.start, client.offset_encoding) or r.start.character) + 1
            or 1,
          text = describe(a) .. " [" .. table.concat(new, ", ") .. "]",
          user_data = a.id,
        })
      end
    end
    if #items == 0 then
      return vim.notify("annox: nothing unread", vim.log.levels.INFO)
    end
    vim.fn.setqflist({}, " ", { title = "annox: unread", items = items })
    vim.cmd.copen()
  end)
end

M.refresh_list = refresh_list

return M
