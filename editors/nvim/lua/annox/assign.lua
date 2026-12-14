--- Assignees (§2.5.9): assign a thread to the people declared in the
--- workspace (§5.3.2), or unassign them.

local util = require("annox.util")

local request = util.request
local with_annotation = util.with_annotation
local find_annotation = util.find_annotation

local M = {}

-- The server's error for a person the workspace hasn't declared (§6.6.4).
local UNDECLARED_PERSON = 1011

local function doc(bufnr)
  return { uri = vim.uri_from_bufnr(bufnr) }
end

--- The name to show for an Author.
local function name(person)
  return person.name or person.id or "unknown"
end

--- The person among `people` (the result of `annox/people`) that `who`
--- names: `me`, a handle, `@handle`, an author id or a name. Returns the
--- handle (nil for an undeclared `me`) and the Author, or nil.
function M.find(people, who)
  local declared = people.declared or {}
  if who == "me" and type(people.author) == "table" then
    for handle, p in pairs(declared) do
      if p.id == people.author.id then
        return handle, p
      end
    end
    return nil, people.author
  end
  local handle = who:gsub("^@", "")
  if declared[handle] then
    return handle, declared[handle]
  end
  for h, p in pairs(declared) do
    if p.id == who or p.name == who then
      return h, p
    end
  end
end

--- Declares a person in the workspace (§5.3.2), then calls `fn(person)` with
--- them. Asks for what isn't given: the handle, then the author id, where an
--- empty answer declares the user, then the display name.
local function declare(bufnr, opts, fn)
  local function send(handle, id, display)
    local params = { textDocument = doc(bufnr), handle = handle, id = id, name = display }
    request(bufnr, "annox/declarePerson", params, function(result)
      local person = (result.declared or {})[handle]
      if person then
        fn(person)
      end
    end)
  end
  local function ask_id(handle)
    if opts.id then
      return send(handle, opts.id, opts.name)
    end
    vim.ui.input({ prompt = "Author id of @" .. handle .. " (empty for you): " }, function(id)
      if id == nil then
        return
      end
      id = vim.trim(id)
      if id == "" then
        return send(handle, nil, nil)
      end
      vim.ui.input({ prompt = "Name of @" .. handle .. " (optional): " }, function(display)
        if display ~= nil then
          display = vim.trim(display)
          send(handle, id, display ~= "" and display or nil)
        end
      end)
    end)
  end
  if opts.handle then
    return ask_id(opts.handle)
  end
  vim.ui.input({ prompt = "Handle, such as ada: " }, function(handle)
    handle = handle and vim.trim(handle):gsub("^@", "")
    if handle and handle ~= "" then
      ask_id(handle)
    end
  end)
end

--- Assigns thread `id` to `person`, an Author, or with `removed` unassigns
--- them. Someone the workspace hasn't declared is refused, so offer to
--- declare them and try again (§6.6.4).
local function send_assign(bufnr, id, person, removed)
  local client = util.client_for(bufnr)
  if not client then
    return request(bufnr)
  end
  local params = { annotation = id, assignee = person.id, removed = removed }
  client:request("annox/assign", params, function(err)
    if err and err.code == UNDECLARED_PERSON then
      local yes = "Declare " .. name(person)
      vim.ui.select(
        { yes, "Cancel" },
        { prompt = name(person) .. " isn't declared in this workspace" },
        function(choice)
          if choice == yes then
            declare(bufnr, { id = person.id, name = person.name }, function(p)
              send_assign(bufnr, id, p, removed)
            end)
          end
        end
      )
    elseif err then
      vim.notify("annox: annox/assign failed: " .. err.message, vim.log.levels.ERROR)
    end
  end, bufnr)
end

--- Assigns the thread under the cursor to `opts.person` (`me`, a handle,
--- `@handle`, an author id or a name), or to one picked from the workspace's
--- declared people, where "Declare someone…" adds one first. With
--- `opts.removed`, unassigns one of its assignees instead.
--- opts: { annotation?, person?, removed? }
function M.assign(opts)
  opts = opts or {}
  local bufnr = vim.api.nvim_get_current_buf()
  with_annotation(opts, nil, function(id)
    local a = find_annotation(bufnr, id) or {}
    local assigned = a.assignees or {}
    local has = {}
    for _, p in ipairs(assigned) do
      has[p.id] = true
    end
    request(bufnr, "annox/people", { textDocument = doc(bufnr) }, function(people)
      local me = type(people.author) == "table" and people.author.id
      local function label(p)
        return name(p) .. (p.id == me and " (you)" or "")
      end
      if opts.removed then
        if #assigned == 0 then
          return vim.notify("annox: no one is assigned", vim.log.levels.INFO)
        end
        if opts.person then
          local _, p = M.find(people, opts.person)
          for _, x in ipairs(assigned) do
            if (p and x.id == p.id) or x.id == opts.person or x.name == opts.person then
              return send_assign(bufnr, id, x, true)
            end
          end
          return vim.notify("annox: " .. opts.person .. " isn't assigned", vim.log.levels.WARN)
        end
        return vim.ui.select(assigned, { prompt = "Unassign", format_item = label }, function(p)
          if p then
            send_assign(bufnr, id, p, true)
          end
        end)
      end
      if opts.person then
        local handle, p = M.find(people, opts.person)
        if p and handle then
          return send_assign(bufnr, id, p, false)
        end
        -- Not declared yet: `me` is the user, an id is kept, anything else is
        -- the handle to declare them under.
        local person = opts.person:gsub("^@", "")
        local new = (p and { name = p.name, id = p.id })
          or (person:find(":") and { id = person })
          or { handle = person }
        local who = p and name(p) or person
        local yes = "Declare " .. who
        return vim.ui.select({ yes, "Cancel" }, { prompt = who .. " isn't declared in this workspace" }, function(c)
          if c == yes then
            declare(bufnr, new, function(declared)
              send_assign(bufnr, id, declared, false)
            end)
          end
        end)
      end
      local choices = {}
      for handle, p in pairs(people.declared or {}) do
        if not has[p.id] then
          table.insert(choices, { handle = handle, person = p })
        end
      end
      table.sort(choices, function(x, y)
        return x.handle < y.handle
      end)
      local new = { new = true }
      table.insert(choices, new)
      local function format(c)
        if c.new then
          return "Declare someone…"
        end
        return string.format("@%s  %s", c.handle, label(c.person))
      end
      vim.ui.select(choices, { prompt = "Assign to", format_item = format }, function(c)
        if c and c.new then
          declare(bufnr, {}, function(p)
            send_assign(bufnr, id, p, false)
          end)
        elseif c then
          send_assign(bufnr, id, c.person, false)
        end
      end)
    end)
  end)
end

--- The result of `annox/people` for the buffer's workspace, or nil if the
--- server doesn't answer quickly.
function M.people(bufnr)
  local client = util.client_for(bufnr)
  if not client then
    return nil
  end
  local response = client:request_sync("annox/people", { textDocument = doc(bufnr) }, 300, bufnr)
  return response and type(response.result) == "table" and response.result or nil
end

--- The workspace's declared handles, for completing `:Annox assign`.
function M.handles(bufnr)
  local people = M.people(bufnr) or {}
  local out = vim.tbl_keys(people.declared or {})
  table.sort(out)
  return out
end

--- A thread's assignees as `Ada, Bob`, if it has any.
function M.line(a)
  if type(a.assignees) == "table" and #a.assignees > 0 then
    return table.concat(vim.tbl_map(name, a.assignees), ", ")
  end
end

return M
