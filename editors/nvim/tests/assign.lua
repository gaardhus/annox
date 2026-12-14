-- Assignees (§2.5.9): `:Annox assign`, with declaring people on the way,
-- the thread view, and the `assignee=` filter.
-- Run: ANNOX_BIN=target/debug/annox nvim --headless --clean -l editors/nvim/tests/assign.lua

local here = vim.fs.dirname(vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p"))
vim.opt.rtp:prepend(vim.fs.dirname(here))

local bin = assert(os.getenv("ANNOX_BIN"), "set ANNOX_BIN")

local function check(cond, msg)
  if not cond then
    io.stderr:write("FAIL: " .. msg .. "\n")
    vim.cmd("cquit 1")
  end
end

local function wait(msg, cond)
  check(vim.wait(5000, cond, 20), "timed out waiting for " .. msg)
end

vim.notify = function(msg, level)
  check(not level or level < vim.log.levels.WARN, "unexpected warning: " .. msg)
end

-- Each prompt takes the next scripted answer: a function of the choices
-- that returns the one to pick, or the text to type.
local answers = {}
local prompts = {}
local function answer(fn)
  table.insert(answers, fn)
end
vim.ui.select = function(items, opts, on_choice)
  local fn = table.remove(answers, 1)
  check(fn ~= nil, "unexpected menu: " .. tostring(opts.prompt))
  local shown = vim.tbl_map(opts.format_item or tostring, items)
  table.insert(prompts, { prompt = opts.prompt, shown = shown })
  local i = fn(shown)
  on_choice(items[i], i)
end
vim.ui.input = function(opts, on_confirm)
  local fn = table.remove(answers, 1)
  check(fn ~= nil, "unexpected input: " .. tostring(opts.prompt))
  table.insert(prompts, { prompt = opts.prompt })
  on_confirm(fn())
end
local function index_of(text)
  return function(shown)
    for i, s in ipairs(shown) do
      if s:find(text, 1, true) then
        return i
      end
    end
    check(false, "no choice with " .. text .. " in " .. table.concat(shown, " | "))
  end
end
-- Menus open once the server answers.
local function answered()
  wait("the prompts", function()
    return #answers == 0
  end)
end
local function typed(text)
  return function()
    return text
  end
end

local root = vim.fn.tempname()
vim.fn.mkdir(root, "p")
vim.fn.writefile({ "We prove that the bound is tight." }, root .. "/paper.md")
vim.system({ bin, "init" }, { cwd = root }):wait()
local function cli(args)
  local r = vim.system(vim.list_extend({ bin, "--json" }, args), { cwd = root }):wait()
  check(r.code == 0, table.concat(args, " ") .. ": " .. (r.stderr or ""))
  return vim.json.decode(r.stdout)
end
cli({ "people", "--declare", "bob", "--id", "mailto:bob@example.org", "--name", "Bob" })
local bound = cli({ "highlight", "paper.md", "--quote", "bound", "--author", "mailto:bob@example.org" })
local tight =
  cli({ "comment", "paper.md", "--quote", "tight", "--body", "Really?", "--author", "mailto:bob@example.org" })

vim.cmd.cd(root)
local annox = require("annox")
annox.setup({ cmd = { bin, "lsp" }, author = { id = "mailto:ada@example.org", name = "Ada" } })
vim.cmd.edit(root .. "/paper.md")
local buf = vim.api.nvim_get_current_buf()
local function thread(id)
  for _, a in ipairs((annox.state[buf] or {}).annotations or {}) do
    if a.id == (id or bound.id) then
      return a
    end
  end
end
local function ids(a)
  return vim.tbl_map(function(p)
    return p.id
  end, a.assignees or {})
end
wait("the highlight", function()
  return thread() ~= nil
end)
vim.api.nvim_win_set_cursor(0, { 1, 20 })

-- Completion offers `me` and the declared handles.
local completed = vim.fn.getcompletion("Annox assign ", "cmdline")
check(vim.deep_equal(completed, { "me", "bob" }), "completing people: " .. vim.inspect(completed))

-- Picking a declared person.
answer(index_of("@bob  Bob"))
vim.cmd("Annox assign")
answered()
wait("bob assigned", function()
  return vim.deep_equal(ids(thread()), { "mailto:bob@example.org" })
end)

-- Assigning yourself before you're declared asks for a handle first.
answer(index_of("Declare Ada"))
answer(typed("ada"))
vim.cmd("Annox assign me")
answered()
wait("ada assigned", function()
  return vim.deep_equal(ids(thread()), { "mailto:ada@example.org", "mailto:bob@example.org" })
end)
local config = vim.json.decode(table.concat(vim.fn.readfile(root .. "/.annox/annox.json"), "\n"))
check(vim.deep_equal(config.people.ada, { id = "mailto:ada@example.org", name = "Ada" }), vim.inspect(config))

-- People already assigned aren't offered.
answer(function() end)
vim.cmd("Annox assign")
answered()
check(vim.deep_equal(prompts[#prompts].shown, { "Declare someone…" }), vim.inspect(prompts[#prompts]))

-- Someone new from the menu, by author id and name.
answer(index_of("Declare someone"))
answer(typed("carol"))
answer(typed("mailto:carol@example.org"))
answer(typed("Carol"))
vim.api.nvim_win_set_cursor(0, { 1, 30 })
vim.cmd("Annox assign")
answered()
wait("carol assigned", function()
  return vim.deep_equal(ids(thread(tight.id)), { "mailto:carol@example.org" })
end)

-- Unassigning picks among the assignees.
vim.api.nvim_win_set_cursor(0, { 1, 20 })
answer(index_of("Ada (you)"))
vim.cmd("Annox! assign")
answered()
wait("ada unassigned", function()
  return vim.deep_equal(ids(thread()), { "mailto:bob@example.org" })
end)

-- The thread view names the assignees, and history says who assigned whom.
vim.cmd("Annox thread")
local float = vim.api.nvim_get_current_buf()
local text = table.concat(vim.api.nvim_buf_get_lines(float, 0, -1, false), "\n")
check(text:find("Assigned to Bob", 1, true), "thread view: " .. text)
vim.cmd.close()
local history = cli({ "history", bound.id })
check(#vim.tbl_filter(function(e)
  return e.type == "assign"
end, history) == 3, "assign events: " .. vim.inspect(history))

-- The filter takes handles, ids, names, `me` and `none`, any of them.
local function listed(...)
  vim.fn.setqflist({}, "f")
  vim.cmd("Annox list " .. table.concat({ ... }, " "))
  local n = #vim.fn.getqflist()
  vim.cmd.cclose()
  return n
end
check(listed("assignee=bob") == 1, "by handle")
check(listed("assignee=@carol") == 1, "by @handle")
check(listed("assignee=Bob,mailto:carol@example.org") == 2, "any of several")
check(listed("assignee=me") == 0, "me, after unassigning")
check(listed("assignee=none") == 0, "none: both threads are assigned")
local complete = require("annox.qflist").complete_filter
local found = complete("assignee=")
check(
  vim.deep_equal(found, { "assignee=me", "assignee=none", "assignee=ada", "assignee=bob", "assignee=carol" }),
  vim.inspect(found)
)

print("annox nvim assign: OK")
vim.cmd.qall({ bang = true })
