--- Tags and links (§2.5.8): tag a thread, link it to another, and open the
--- threads linked to it.

local util = require("annox.util")

local request = util.request
local with_annotation = util.with_annotation
local find_annotation = util.find_annotation

local M = {}

-- The server's error for a tag the workspace hasn't declared (§6.6.4).
local UNDECLARED_TAG = 1010

local function doc(bufnr)
  return { uri = vim.uri_from_bufnr(bufnr) }
end

--- Declares a tag in the workspace (§5.3.1), asking for its name unless
--- given and for an optional description, then calls `fn(tag)`.
local function declare(bufnr, name, fn)
  local function describe_it(tag)
    vim.ui.input({ prompt = "Describe #" .. tag .. " (optional): " }, function(description)
      -- Nil is a cancel; an empty answer declares it without a description.
      if description == nil then
        return
      end
      description = vim.trim(description)
      local params = { textDocument = doc(bufnr), tag = tag, description = description ~= "" and description or nil }
      request(bufnr, "annox/declareTag", params, function()
        fn(tag)
      end)
    end)
  end
  if name then
    return describe_it(name)
  end
  vim.ui.input({ prompt = "New tag: " }, function(tag)
    tag = tag and vim.trim(tag)
    if tag and tag ~= "" then
      describe_it((tag:gsub("^#", "")))
    end
  end)
end

--- Adds or removes `tag` on thread `id`. A tag the workspace hasn't declared
--- is refused, so offer to declare it and try again (§6.6.4).
local function send_tag(bufnr, id, tag, removed)
  local client = util.client_for(bufnr)
  if not client then
    return request(bufnr)
  end
  local params = { annotation = id, tag = tag, removed = removed }
  client:request("annox/tag", params, function(err)
    if err and err.code == UNDECLARED_TAG then
      local yes = "Declare #" .. tag
      vim.ui.select({ yes, "Cancel" }, { prompt = "#" .. tag .. " isn't declared in this workspace" }, function(choice)
        if choice == yes then
          declare(bufnr, tag, function()
            send_tag(bufnr, id, tag, removed)
          end)
        end
      end)
    elseif err then
      vim.notify("annox: annox/tag failed: " .. err.message, vim.log.levels.ERROR)
    end
  end, bufnr)
end

local function sorted(list)
  local out = vim.deepcopy(list or {})
  table.sort(out)
  return out
end

--- Tags the thread under the cursor with `opts.tag`, or one picked from the
--- workspace's declared tags, where "Declare a new tag…" adds one first.
--- With `opts.removed`, removes one of its tags instead.
--- opts: { annotation?, tag?, removed? }
function M.tag(opts)
  opts = opts or {}
  local bufnr = vim.api.nvim_get_current_buf()
  with_annotation(opts, nil, function(id)
    local a = find_annotation(bufnr, id) or {}
    if opts.tag then
      return send_tag(bufnr, id, (opts.tag:gsub("^#", "")), opts.removed == true)
    end
    if opts.removed then
      local tags = sorted(a.tags)
      if #tags == 0 then
        return vim.notify("annox: no tags to remove", vim.log.levels.INFO)
      end
      return vim.ui.select(tags, {
        prompt = "Remove tag",
        format_item = function(t)
          return "#" .. t
        end,
      }, function(tag)
        if tag then
          send_tag(bufnr, id, tag, true)
        end
      end)
    end
    request(bufnr, "annox/tags", { textDocument = doc(bufnr) }, function(result)
      local declared = result.declared or {}
      local have = {}
      for _, t in ipairs(a.tags or {}) do
        have[t] = true
      end
      local choices = {}
      for t in pairs(declared) do
        if not have[t] then
          table.insert(choices, t)
        end
      end
      table.sort(choices)
      local new = "Declare a new tag…"
      table.insert(choices, new)
      local function format(t)
        if t == new then
          return t
        end
        local d = type(declared[t]) == "table" and declared[t].description
        return "#" .. t .. (type(d) == "string" and ("  " .. d) or "")
      end
      vim.ui.select(choices, { prompt = "Tag", format_item = format }, function(tag)
        if tag == new then
          declare(bufnr, nil, function(t)
            send_tag(bufnr, id, t, false)
          end)
        elseif tag then
          send_tag(bufnr, id, tag, false)
        end
      end)
    end)
  end)
end

--- The ids linked to thread `a` in either direction. Concurrent links can be
--- stored on both sides.
local function linked(a)
  local ids = {}
  for _, list in ipairs({ a.links or {}, a.linkedFrom or {} }) do
    for _, id in ipairs(list) do
      ids[id] = true
    end
  end
  return ids
end

--- `path:line` of a file and a 0-based line, the path relative to the
--- working directory when it's inside it.
local function place(fname, line)
  local path = vim.fn.fnamemodify(fname, ":~:.")
  return line and string.format("%s:%d", path, line + 1) or path
end

--- One line for an entry of `annox/related` in a picker.
local function describe_related(entry)
  local a = entry.annotation
  if type(a) ~= "table" then
    return entry.id .. " (unavailable)"
  end
  local r = type(a.resolution) == "table" and a.resolution.range
  local where = place(vim.uri_to_fname(entry.textDocument.uri), r and r.start.line or nil)
  local state = a.deleted == true and " (deleted)" or (a.status ~= "open" and (" (" .. a.status .. ")") or "")
  return string.format("%s  %s%s", where, vim.trim(util.describe(a)), state)
end

--- Calls `fn(entries)` with the threads linked to `id` (`annox/related`).
local function related(bufnr, id, fn)
  request(bufnr, "annox/related", { annotation = id }, function(result)
    local entries = result.annotations or {}
    if #entries == 0 then
      return vim.notify("annox: no linked threads", vim.log.levels.INFO)
    end
    fn(entries)
  end)
end

--- Links the thread under the cursor to `opts.target`, or to an open thread
--- picked from the whole workspace (its workspace symbols, §6.5.5). With
--- `opts.removed`, unlinks one of the threads linked to it instead.
--- opts: { annotation?, target?, removed? }
function M.link(opts)
  opts = opts or {}
  local bufnr = vim.api.nvim_get_current_buf()
  with_annotation(opts, nil, function(id)
    local function send(target)
      request(bufnr, "annox/link", { annotation = id, target = target, removed = opts.removed == true })
    end
    if opts.target then
      return send(opts.target)
    end
    if opts.removed then
      return related(bufnr, id, function(entries)
        local prompt = "Unlink"
        vim.ui.select(entries, { prompt = prompt, format_item = describe_related }, function(entry)
          if entry then
            send(entry.id)
          end
        end)
      end)
    end
    local skip = linked(find_annotation(bufnr, id) or {})
    skip[id] = true
    request(bufnr, "workspace/symbol", { query = "", annoxDocument = doc(bufnr) }, function(symbols)
      local targets = vim.tbl_filter(function(s)
        local target = type(s.data) == "table" and s.data.annotation
        return type(target) == "string" and not skip[target]
      end, symbols or {})
      if #targets == 0 then
        return vim.notify("annox: no other open threads to link to", vim.log.levels.INFO)
      end
      local function format(s)
        return string.format("%s  %s", place(vim.uri_to_fname(s.location.uri), s.location.range.start.line), s.name)
      end
      vim.ui.select(targets, { prompt = "Link to", format_item = format }, function(s)
        if s then
          send(s.data.annotation)
        end
      end)
    end)
  end)
end

--- Opens the thread `entry` of `annox/related` names, at its text. `enc` is
--- the server's position encoding.
local function jump(entry, enc)
  if type(entry.annotation) ~= "table" then
    return vim.notify("annox: that thread isn't in this workspace's files", vim.log.levels.WARN)
  end
  local a = entry.annotation
  vim.cmd.edit(vim.fn.fnameescape(vim.uri_to_fname(entry.textDocument.uri)))
  local r = type(a.resolution) == "table" and a.resolution.range
  if r then
    local b = vim.api.nvim_get_current_buf()
    vim.api.nvim_win_set_cursor(0, { r.start.line + 1, util.byte_col(b, r.start, enc) })
  end
  if a.deleted == true then
    vim.notify("annox: that thread is deleted (:Annox restore brings it back)", vim.log.levels.INFO)
  elseif not r then
    vim.notify("annox: that thread's text wasn't found (:Annox orphans)", vim.log.levels.INFO)
  end
end

--- Lists the threads linked to the one under the cursor, in any file, and
--- opens the one picked. opts: { annotation? }
function M.related(opts)
  opts = opts or {}
  local bufnr = vim.api.nvim_get_current_buf()
  local client = util.client_for(bufnr)
  if not client then
    return request(bufnr)
  end
  local enc = client.offset_encoding
  with_annotation(opts, nil, function(id)
    related(bufnr, id, function(entries)
      vim.ui.select(entries, { prompt = "Linked thread", format_item = describe_related }, function(entry)
        if entry then
          jump(entry, enc)
        end
      end)
    end)
  end)
end

--- The workspace's declared tags, for completing `:Annox tag`, or none if the
--- server doesn't answer quickly.
function M.declared_tags(bufnr)
  local client = util.client_for(bufnr)
  if not client then
    return {}
  end
  local response = client:request_sync("annox/tags", { textDocument = doc(bufnr) }, 300, bufnr)
  local declared = response and response.result and response.result.declared
  return type(declared) == "table" and sorted(vim.tbl_keys(declared)) or {}
end

return M
