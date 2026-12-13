-- `:Annox list` filters by tag, author and creation date, and `:Annox filter` asks for them.
-- Run: ANNOX_BIN=target/debug/annox nvim --headless --clean -l editors/nvim/tests/filter.lua

local here = vim.fs.dirname(debug.getinfo(1, "S").source:sub(2))
vim.opt.rtp:prepend(vim.fs.dirname(here))

local bin = assert(os.getenv("ANNOX_BIN"), "set ANNOX_BIN")

local function check(cond, msg)
  if not cond then
    io.stderr:write("FAIL: " .. msg .. "\n")
    vim.cmd("cquit 1")
  end
end

local errors, infos = {}, {}
vim.notify = function(msg, level)
  table.insert(level and level >= vim.log.levels.ERROR and errors or infos, msg)
end

local root = vim.fn.tempname()
vim.fn.mkdir(root, "p")
vim.fn.writefile({ "Hello world. Goodbye moon." }, root .. "/one.md")
vim.system({ bin, "init" }, { cwd = root }):wait()

local function annox_cli(...)
  local r = vim.system({ bin, ... }, { cwd = root }):wait()
  check(r.code == 0, "annox " .. table.concat({ ... }, " ") .. ": " .. (r.stderr or ""))
end
annox_cli("tags", "--declare", "proof")
annox_cli("comment", "one.md", "--quote", "world", "--body", "tagged", "--tag", "proof", "--author", "urn:test:ada")
annox_cli("comment", "one.md", "--quote", "moon", "--body", "plain", "--author", "urn:test:bob")

local annox = require("annox")
annox.setup({ cmd = { bin, "lsp" } })
vim.cmd.edit(root .. "/one.md")
local buf = vim.api.nvim_get_current_buf()
check(
  vim.wait(5000, function()
    return annox.state[buf] and #annox.state[buf].annotations == 2
  end),
  "annotations loaded"
)

local function listed(...)
  infos = {}
  vim.fn.setqflist({}, "f")
  vim.cmd("Annox list " .. table.concat({ ... }, " "))
  local n = #vim.fn.getqflist()
  vim.cmd.cclose()
  check(n > 0 or infos[1] == "annox: no annotations match", "an empty result says so")
  return n
end
check(listed() == 2, "unfiltered")
check(listed("tag=proof") == 1, "by tag")
check(listed("author=urn:test:bob") == 1, "by author")
check(listed("author=urn:test:bob", "author=urn:test:ada") == 2, "any of several authors")
check(listed("tag=proof", "author=urn:test:bob") == 0, "filters combine")
check(listed("since=2000-01-01") == 2, "since a past date")
check(listed("since=2999-01-01") == 0, "since the future")
local today = os.date("!%Y-%m-%d")
check(listed("until=" .. today) == 2, "until today covers the whole day")
check(listed("until=2000-01-01") == 0, "until the past")

vim.cmd("Annox list since=yesterday")
check(#errors == 1 and errors[1]:find("isn't a UTC date"), "bad date is refused")

vim.ui.input = function(_, on_confirm)
  on_confirm("tag=proof")
end
vim.cmd("Annox filter")
check(#vim.fn.getqflist() == 1, "filter prompt lists the match")

print("annox nvim filter: OK")
vim.cmd.qall({ bang = true })
