-- Tags and links (§2.5.8): `:Annox tag`, `:Annox link` and `:Annox related`,
-- with declaring a tag on the way.
-- Run: ANNOX_BIN=target/debug/annox nvim --headless --clean -l editors/nvim/tests/relate.lua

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
vim.fn.writefile({ "", "Tightness follows from Lemma 2." }, root .. "/notes.md")
vim.system({ bin, "init" }, { cwd = root }):wait()
local function cli(args)
  local r = vim.system(vim.list_extend({ bin, "--json" }, args), { cwd = root }):wait()
  check(r.code == 0, table.concat(args, " ") .. ": " .. (r.stderr or ""))
  return vim.json.decode(r.stdout)
end
cli({ "tags", "--declare", "proof", "--description", "Needs a proof" })
local bound = cli({ "highlight", "paper.md", "--quote", "bound", "--author", "mailto:bob@example.org" })
local lemma =
  cli({ "comment", "notes.md", "--quote", "Lemma 2", "--body", "Which one?", "--author", "mailto:bob@example.org" })

vim.cmd.cd(root)
local annox = require("annox")
annox.setup({ cmd = { bin, "lsp" }, author = { id = "mailto:ada@example.org", name = "Ada" } })
vim.cmd.edit(root .. "/paper.md")
local buf = vim.api.nvim_get_current_buf()
local function thread()
  for _, a in ipairs((annox.state[buf] or {}).annotations or {}) do
    if a.id == bound.id then
      return a
    end
  end
end
local function has(list, value)
  return vim.tbl_contains(list or {}, value)
end
wait("the highlight", function()
  return thread() ~= nil
end)
vim.api.nvim_win_set_cursor(0, { 1, 20 })

-- Completion offers the declared tags.
check(has(vim.fn.getcompletion("Annox tag ", "cmdline"), "proof"), "completing declared tags")

-- Picking a declared tag, shown with its description.
answer(index_of("#proof"))
vim.cmd("Annox tag")
answered()
check(has(prompts[#prompts].shown, "#proof  Needs a proof"), "tag menu: " .. vim.inspect(prompts[#prompts]))
wait("the proof tag", function()
  return has(thread().tags, "proof")
end)

-- An undeclared tag is declared first, after asking.
answer(index_of("Declare #lemma"))
answer(typed("Cites a lemma"))
vim.cmd("Annox tag #lemma")
answered()
wait("the lemma tag", function()
  return has(thread().tags, "lemma")
end)
local config = vim.json.decode(table.concat(vim.fn.readfile(root .. "/.annox/annox.json"), "\n"))
check(config.tags.lemma.description == "Cites a lemma", "declared lemma: " .. vim.inspect(config))

-- A new tag from the menu, with no description.
answer(index_of("Declare a new tag"))
answer(typed("claim"))
answer(typed(""))
vim.cmd("Annox tag")
answered()
check(not has(prompts[#prompts - 2].shown, "#proof  Needs a proof"), "a tag already on the thread isn't offered")
wait("the claim tag", function()
  return has(thread().tags, "claim")
end)

answer(index_of("#claim"))
vim.cmd("Annox! tag")
answered()
wait("claim removed", function()
  return not has(thread().tags, "claim") and has(thread().tags, "proof")
end)

-- Links go to a thread in any file, the thread itself not offered.
answer(index_of("notes.md:2"))
vim.cmd("Annox link")
answered()
for _, s in ipairs(prompts[#prompts].shown) do
  check(not s:find("paper.md", 1, true), "the thread itself offered as a link target: " .. s)
end
wait("the link", function()
  return has(thread().links, lemma.id)
end)

-- Related opens the linked thread at its text.
answer(index_of("Which one?"))
vim.cmd("Annox related")
answered()
check(
  vim.api.nvim_buf_get_name(0) == vim.uv.fs_realpath(root .. "/notes.md"),
  "jumped to " .. vim.api.nvim_buf_get_name(0)
)
check(vim.deep_equal(vim.api.nvim_win_get_cursor(0), { 2, 23 }), "cursor on the linked text")

-- Unlinking from the other side.
local notes = vim.api.nvim_get_current_buf()
wait("notes loaded", function()
  return annox.state[notes] ~= nil
end)
answer(index_of("paper.md:1"))
vim.cmd("Annox! link")
answered()
wait("the link removed", function()
  return #thread().links == 0
end)

-- Publishing all drafts in notes.md needs confirmation for a draft in a
-- closed file, even after the link has been removed.
vim.fn.writefile({ "Private notes" }, root .. "/extra.md")
local function draft(file, quote, body)
  return cli({ "comment", file, "--quote", quote, "--body", body, "--local", "--author", "mailto:ada@example.org" })
end
local extra = draft("extra.md", "Private", "Check assumptions")
local selected = draft("notes.md", "Tightness", "Check bounds")
cli({ "link", selected.id, extra.id, "--author", "mailto:ada@example.org" })
cli({ "link", selected.id, extra.id, "--remove", "--author", "mailto:ada@example.org" })
wait("new draft", function()
  return require("annox.util").find_annotation(notes, selected.id)
end)
local confirm = vim.fn.confirm
local dialogs = 0
vim.fn.confirm = function(message, buttons, default)
  check(message:find("extra.md", 1, true) and message:find("Check assumptions", 1, true), message)
  check(buttons == "&Publish together\n&Cancel" and default == 2, "cancel by default")
  dialogs = dialogs + 1
  return dialogs == 1 and 2 or 1
end
vim.cmd("Annox! publish")
wait("cancel publication", function()
  return dialogs == 1
end)
check(cli({ "show", selected.id })["local"] and cli({ "show", extra.id })["local"], "cancel kept both local")
annox.publish({ annotation = selected.id })
wait("publish together", function()
  local a = require("annox.util").find_annotation(notes, selected.id)
  return a and not a["local"]
end)
vim.fn.confirm = confirm
check(dialogs == 2 and not cli({ "show", extra.id })["local"], "confirmed both drafts")

print("annox nvim relate: OK")
vim.cmd.qall({ bang = true })
