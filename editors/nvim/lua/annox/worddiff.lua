--- The words that changed within a suggestion, diff-so-fancy style, and the
--- diff blocks that show a suggestion as old and new text.

local store = require("annox.store")

--- `s` split into words, runs of spaces, newlines, and single other bytes,
--- with the 0-based byte offset of each.
local function tokens(s)
  local toks, offs, pos = {}, {}, 1
  while pos <= #s do
    local tok = s:match("^[%w_\128-\255]+", pos) or s:match("^[ \t]+", pos) or s:sub(pos, pos)
    table.insert(toks, tok)
    table.insert(offs, pos - 1)
    pos = pos + #tok
  end
  return toks, offs
end

--- Whether token `t` is a word, not spaces or punctuation.
local function is_word(t)
  return t:find("^[%w_\128-\255]") ~= nil
end

--- The token diff of `old` and `new`: { ta, oa, tb, ob, hunks, shared },
--- their tokens and the byte offset of each, the hunks (`vim.diff` indices
--- into the tokens), and how many words of `old` are unchanged.
local function token_diff(old, new)
  local ta, oa = tokens(old)
  local tb, ob = tokens(new)
  -- One token per line for the line diff; a newline token can't be a line.
  local function joined(toks)
    return table.concat(
      vim.tbl_map(function(t)
        return t == "\n" and "\1" or t
      end, toks),
      "\n"
    ) .. "\n"
  end
  local diff = vim.text.diff or vim.diff
  local hunks = diff(joined(ta), joined(tb), { result_type = "indices" })
  local changed = {}
  for _, h in ipairs(hunks) do
    for i = h[1], h[1] + h[2] - 1 do
      changed[i] = true
    end
  end
  local shared = 0
  for i, t in ipairs(ta) do
    if not changed[i] and is_word(t) then
      shared = shared + 1
    end
  end
  return { ta = ta, oa = oa, tb = tb, ob = ob, hunks = hunks, shared = shared }
end

--- The byte range in `s` (tokens `toks` at offsets `offs`) of the `count`
--- tokens from `first`, or where they would go when `count` is 0, which
--- `vim.diff` gives as after token `first`.
local function token_range(toks, offs, first, count)
  if count == 0 then
    local at = first == 0 and 0 or offs[first] + #toks[first]
    return at, at
  end
  return offs[first], offs[first + count - 1] + #toks[first + count - 1]
end

--- Byte ranges `ranges` ({ start, end }) of `s` as { row, start_col, end_col }
--- per line (0-based, bytes), dropping empty pieces.
local function per_line(s, ranges, out)
  local lines = vim.split(s, "\n")
  local starts = { 0 }
  for i, l in ipairs(lines) do
    starts[i + 1] = starts[i] + #l + 1
  end
  local row = 1
  for _, r in ipairs(ranges) do
    while starts[row + 1] <= r[1] do
      row = row + 1
    end
    local i = row
    while i <= #lines and starts[i] < r[2] do
      local s0, s1 = math.max(r[1], starts[i]) - starts[i], math.min(r[2], starts[i] + #lines[i]) - starts[i]
      if s1 > s0 then
        table.insert(out, { i - 1, s0, s1 })
      end
      i = i + 1
    end
  end
  return out
end

--- Byte offset `at` of `s` as a 0-based row and byte column.
local function position(s, at)
  local before = s:sub(1, at)
  local row = select(2, before:gsub("\n", ""))
  return row, #before - (before:match(".*\n()") or 1) + 1
end

--- The words that differ between `old` and `new`, diff-so-fancy style:
--- { del, add }, each a list of { row, start_col, end_col } (0-based, bytes)
--- into the lines of that text. Empty when the two share no word, as then
--- everything changed.
local function word_changes(old, new)
  local del, add = {}, {}
  if not store.config.word_diff or old == "" or new == "" then
    return del, add
  end
  local d = token_diff(old, new)
  -- Without a word in common everything changed, and marking it all is noise.
  if d.shared == 0 then
    return del, add
  end
  local ra, rb = {}, {}
  local function add_range(out, s, a0, a1)
    if a0 == a1 then
      return
    end
    -- Join with the previous change when only spaces separate them.
    local last = out[#out]
    if last and s:sub(last[2] + 1, a0):match("^[ \t]*$") then
      last[2] = a1
    else
      table.insert(out, { a0, a1 })
    end
  end
  for _, h in ipairs(d.hunks) do
    add_range(ra, old, token_range(d.ta, d.oa, h[1], h[2]))
    add_range(rb, new, token_range(d.tb, d.ob, h[3], h[4]))
  end
  return per_line(old, ra, del), per_line(new, rb, add)
end

--- `new` as changes to `old` in place, like tracked changes: a list of
--- { srow, scol, erow, ecol, text }, each replacing that span of `old`
--- (0-based rows, byte columns into its lines; empty for an insertion) with
--- `text` (empty for a deletion), and whether that reads well, which is when
--- at least `min_kept` (a fraction, by default a quarter) of the words are
--- kept. A rewrite that keeps less has so little in common that the old text
--- struck through and then the new text reads better.
local function interleave(old, new, min_kept)
  if old == "" or new == "" then
    local erow, ecol = position(old, #old)
    return { { 0, 0, erow, ecol, new } }, false
  end
  local d = token_diff(old, new)
  local words = math.max(#vim.tbl_filter(is_word, d.ta), #vim.tbl_filter(is_word, d.tb))
  local readable = d.shared > 0 and d.shared >= (min_kept or 0.25) * words
  local spans = {}
  for _, h in ipairs(d.hunks) do
    local a0, a1 = token_range(d.ta, d.oa, h[1], h[2])
    local b0, b1 = token_range(d.tb, d.ob, h[3], h[4])
    -- A change only spaces, punctuation or one short word after another
    -- joins it, as "~~was~~is the ~~cat~~dog" reads choppier than
    -- "~~was the cat~~is the dog". The kept text between them goes in both.
    local last = spans[#spans]
    local gap = last and old:sub(last[2] + 1, a0)
    local gap_words = gap and vim.tbl_filter(is_word, (tokens(gap)))
    if gap and not gap:find("\n") and (#gap_words == 0 or (#gap_words == 1 and #gap_words[1] <= 3)) then
      last[2], last[4] = a1, b1
    else
      table.insert(spans, { a0, a1, b0, b1 })
    end
  end
  local out = {}
  for _, sp in ipairs(spans) do
    local srow, scol = position(old, sp[1])
    local erow, ecol = position(old, sp[2])
    table.insert(out, { srow, scol, erow, ecol, new:sub(sp[3] + 1, sp[4]) })
  end
  return out, readable
end

--- `text` as inline virtual text chunks, newlines as "↵", with the changed
--- words `add` (from `word_changes`) tinted.
local function inserted_chunks(text, add)
  local chunks = {}
  for row, line in ipairs(vim.split(text, "\n")) do
    if row > 1 then
      table.insert(chunks, { "↵", "AnnoxInsertion" })
    end
    local col = 0
    for _, c in ipairs(add) do
      if c[1] == row - 1 then
        table.insert(chunks, { line:sub(col + 1, c[2]), "AnnoxInsertion" })
        table.insert(chunks, { line:sub(c[2] + 1, c[3]), { "AnnoxInsertion", "AnnoxWordInsertion" } })
        col = c[3]
      end
    end
    table.insert(chunks, { line:sub(col + 1), "AnnoxInsertion" })
  end
  return vim.tbl_filter(function(c)
    return c[1] ~= ""
  end, chunks)
end

--- Highlights `changes` (from `word_changes`) in `buf`, offset by `row`/`col`.
local function mark_words(buf, nsid, changes, group, row, col)
  for _, c in ipairs(changes) do
    pcall(vim.api.nvim_buf_set_extmark, buf, nsid, row + c[1], col + c[2], {
      end_col = col + c[3],
      hl_group = group,
      priority = 210,
    })
  end
end

--- A change as a fenced `diff` block, so the old text shows red and the new
--- text green, like the server's hover.
local function diff_block(old, new)
  local longest = 2
  for run in (old .. "\n" .. new):gmatch("`+") do
    longest = math.max(longest, #run)
  end
  local fence = string.rep("`", longest + 1)
  local lines = { fence .. "diff" }
  for _, change in ipairs({ { "- ", old }, { "+ ", new } }) do
    if change[2] ~= "" then
      for _, line in ipairs(vim.split(change[2], "\n")) do
        table.insert(lines, change[1] .. line)
      end
    end
  end
  table.insert(lines, fence)
  return lines
end

return {
  word_changes = word_changes,
  interleave = interleave,
  inserted_chunks = inserted_chunks,
  mark_words = mark_words,
  diff_block = diff_block,
}
