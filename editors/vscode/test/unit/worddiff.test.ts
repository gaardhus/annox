import assert from "node:assert/strict";
import { test } from "node:test";
import { pieces, suggestionDiff, wordChanges } from "../../src/worddiff.ts";

function diff(a: string, b: string): { deleted: string[]; inserted: string[] } {
  const { deleted, inserted } = wordChanges(a, b);
  return { deleted: deleted.map(([i, j]) => a.slice(i, j)), inserted: inserted.map(([i, j]) => b.slice(i, j)) };
}

test("only the changed word", () => {
  assert.deepEqual(diff("the code solves all three.", "the code addresses all three."), {
    deleted: ["solves"],
    inserted: ["addresses"],
  });
});

test("punctuation is a token of its own", () => {
  assert.deepEqual(diff("all three.", "all three!"), { deleted: ["."], inserted: ["!"] });
});

test("changes only spaces apart are one, and spaces at their ends aren't marked", () => {
  assert.deepEqual(diff("a b c d", "a x y d"), { deleted: ["b c"], inserted: ["x y"] });
  assert.deepEqual(diff("prove the old bound", "prove that the new bound"), {
    deleted: ["old"],
    inserted: ["that", "new"],
  });
});

test("nothing is marked when everything changed", () => {
  assert.deepEqual(diff("one two", "three four"), { deleted: [], inserted: [] });
  assert.deepEqual(diff("one two", ""), { deleted: [], inserted: [] });
});

test("pieces split text at the changed spans", () => {
  assert.deepEqual(pieces("a bc d", [[2, 4]]), [
    { text: "a ", changed: false },
    { text: "bc", changed: true },
    { text: " d", changed: false },
  ]);
});

test("auto uses the longer word count and requires a shared word", () => {
  assert.equal(suggestionDiff("a b c d", "a x y z", "auto").interleaved, true);
  assert.equal(suggestionDiff("a", "a v w x y", "auto").interleaved, false);
  assert.equal(suggestionDiff("a v w x y", "a", 0.2).interleaved, true);
  assert.equal(suggestionDiff("a b", "a x", 0.6).interleaved, false);
  assert.equal(suggestionDiff("a b", "a x", 0.5).interleaved, true);
  assert.equal(suggestionDiff("a!", "b!", 0).interleaved, false);
});

test("interleaved edits use UTF-16 offsets and leave unchanged CRLF alone", () => {
  const diff = suggestionDiff("😀 three\r\nfour ends", "😀 3\nfor ends", "auto");
  assert.deepEqual(diff.edits, [
    { start: 3, end: 8, text: "3" },
    { start: 10, end: 14, text: "for" },
  ]);
  assert.deepEqual(diff.words, { deleted: [], inserted: [] });
});

test("only short gaps on the same line join adjacent changes", () => {
  assert.deepEqual(suggestionDiff("was the cat near me", "is the dog near us", "interleaved").edits, [
    { start: 0, end: 11, text: "is the dog" },
    { start: 17, end: 19, text: "us" },
  ]);
});

test("flipping a view and disabling tints are independent", () => {
  const old = "one two";
  const next = "one three";
  assert.deepEqual(suggestionDiff(old, next, "auto", true, false), {
    interleaved: false, edits: [{ start: 0, end: 7, text: next }], words: { deleted: [], inserted: [] },
  });
  assert.deepEqual(suggestionDiff(old, next, "blocks", true, false).edits, [{ start: 4, end: 7, text: "three" }]);
});

test("applying interleaved edits reconstructs the replacement, including spaces", () => {
  for (const [old, next] of [["", "hello"], ["bye", ""], ["one two", "one new two"], ["one two", "two"], ["a b c!", "x b y?"], ["a\nb", "a b"]]) {
    let result = old;
    for (const { start, end, text } of suggestionDiff(old, next, "interleaved").edits.reverse()) {
      result = result.slice(0, start) + text + result.slice(end);
    }
    assert.equal(result, next);
  }
});
