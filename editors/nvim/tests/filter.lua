-- `:Annox list` filters by kind, tag, author, assignee and creation date, and `:Annox filter` asks for them.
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

-- A highlight is a comment with no body, and a kind of its own.
local qflist = require("annox.qflist")
local function kinds(...)
  local f = assert(qflist.parse_filter({ ... }))
  local out = {}
  for _, a in ipairs({
    { kind = "comment", body = "note" },
    { kind = "comment", body = vim.NIL },
    { kind = "comment" },
    { kind = "suggestion" },
  }) do
    table.insert(out, qflist.matches(f, a))
  end
  return out
end
check(vim.deep_equal(kinds("kind=comment"), { true, false, false, false }), "comments exclude highlights")
check(vim.deep_equal(kinds("kind=highlight"), { false, true, true, false }), "highlights have no body")
check(vim.deep_equal(kinds("kind=suggestion,comment"), { true, false, false, true }), "any of several kinds")
check(select(2, qflist.parse_filter({ "kind=reply" })):find("isn't a kind"), "unknown kind is refused")

vim.cmd("Annox list since=yesterday")
check(#errors == 1 and errors[1]:find("isn't a UTC date"), "bad date is refused")

-- `:Annox filter` hides what doesn't match, rather than listing it.
local ns = vim.api.nvim_get_namespaces().annox
local function drawn()
  local n = 0
  for _, m in ipairs(vim.api.nvim_buf_get_extmarks(buf, ns, 0, -1, { details = true })) do
    n = n + (m[4].sign_text and 1 or 0)
  end
  return n
end
check(drawn() == 2, "both annotations are drawn")
infos, errors = {}, {}
vim.cmd("Annox filter")
check(drawn() == 2, "no filter hides nothing")
check(#infos == 1 and infos[1]:find("no filter given") and not errors[1], "no filter is only a warning")
vim.cmd("Annox filter author=urn:test:bob")
check(drawn() == 1, "filter hides what doesn't match")
vim.cmd("Annox filter tag=proof author=urn:test:bob")
check(drawn() == 0, "filters combine")
vim.cmd("Annox filter clear")
check(drawn() == 2, "clear shows everything")
check(#vim.fn.getqflist() == 0, "filter doesn't touch the quickfix list")

local complete = require("annox.qflist").complete_filter
check(vim.deep_equal(complete("ta"), { "tag=" }), "completes filter keys")
check(vim.deep_equal(complete("kind=comment,h"), { "kind=comment,highlight" }), "completes kinds")
check(vim.deep_equal(complete("tag=pr"), { "tag=proof" }), "completes declared tags")
check(vim.deep_equal(complete("author=urn:test:b"), { "author=urn:test:bob" }), "completes authors")
check(vim.deep_equal(complete("since="), { "since=" .. today }), "suggests today's date")
check(
  vim.deep_equal(complete("", "since=2000-01-01 "), { "kind=", "tag=", "author=", "assignee=", "until=" }),
  "a bound is offered once"
)
check(vim.deep_equal(complete("since=", "since=2000-01-01 since="), {}), "no second since")
check(
  vim.deep_equal(complete("author=urn:test:", "author=urn:test:ada author=urn:test:"), { "author=urn:test:bob" }),
  "typed authors are skipped"
)
check(vim.deep_equal(complete("tag=proof,", "tag=proof,"), {}), "chosen tags are skipped")
check(vim.deep_equal(vim.fn.getcompletion("Annox list ta", "cmdline"), { "tag=" }), ":Annox list completes filters")
check(vim.deep_equal(vim.fn.getcompletion("Annox filter ta", "cmdline"), { "tag=" }), ":Annox filter completes filters")
check(vim.tbl_contains(vim.fn.getcompletion("Annox filter c", "cmdline"), "clear"), ":Annox filter completes clear")

print("annox nvim filter: OK")
vim.cmd.qall({ bang = true })
