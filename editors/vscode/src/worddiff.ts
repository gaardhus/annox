// The words that changed within a suggestion, diff-so-fancy style, the same as
// the Neovim plugin's and the PDF export's. Free of the VS Code API so it can
// be unit tested. Offsets are UTF-16 code units.

import { diffArrays } from "diff";

/** A range `[start, end)` of a string. */
export type Span = [number, number];

export type SuggestionView = "auto" | "interleaved" | "blocks" | number;
type Edit = { start: number; end: number; text: string };
type Words = { deleted: Span[]; inserted: Span[] };

function isSpace(code: number): boolean {
  return code === 0x20 || code === 0x09;
}

// Keep non-ASCII characters together with their word, as in suggestion mode.
// Treat CRLF as one token so an edit never lands between the two characters.
function tokens(s: string): string[] {
  return s.match(/[\w\x80-\uffff]+|[ \t]+|\r\n|[\s\S]/g) ?? [];
}

function isWord(token: string): boolean {
  return /^[\w\x80-\uffff]/.test(token);
}

/** Join nearby changes across punctuation, spaces or one short word. */
function shortGap(gap: string): boolean {
  if (/[\r\n]/.test(gap)) return false;
  const words = tokens(gap).filter(isWord);
  return words.length === 0 || (words.length === 1 && Buffer.byteLength(words[0]) <= 3);
}

/** Compute the layout and any stronger block tints from a single token diff.
 * Edit offsets refer to the document text, including its original line endings. */
export function suggestionDiff(old: string, replacement: string, view: SuggestionView, flipped = false, tint = true) {
  const next = replacement.replace(/\r?\n/g, old.includes("\r\n") ? "\r\n" : "\n");
  const block: Edit = { start: 0, end: old.length, text: next };
  const words: Words = { deleted: [], inserted: [] };
  const forced = view === "blocks" || view === "interleaved";
  const forcedInline = (view === "interleaved") !== flipped;
  if (!old || !next || (forced && !forcedInline && !tint)) {
    return { interleaved: forced ? forcedInline : flipped, edits: [block], words };
  }

  const a = tokens(old);
  const b = tokens(next);
  const parts = diffArrays(a, b);
  let shared = 0;
  for (const part of parts) {
    if (!part.added && !part.removed) shared += part.value.filter(isWord).length;
  }
  const threshold = typeof view === "number" ? view : 0.25;
  const readable = shared > 0 && shared >= threshold * Math.max(a.filter(isWord).length, b.filter(isWord).length);
  const interleaved = forced ? forcedInline : readable !== flipped;
  if (!interleaved && (!tint || !shared)) return { interleaved, edits: [block], words };

  const edits: Edit[] = [];
  let i = 0;
  let j = 0;
  for (const part of parts) {
    const text = part.value.join("");
    const end = i + (part.added ? 0 : text.length);
    const nextEnd = j + (part.removed ? 0 : text.length);
    if (part.added || part.removed) {
      if (interleaved) {
        const last = edits.at(-1);
        const gap = last ? old.slice(last.end, i) : "";
        if (last && shortGap(gap)) {
          last.end = end;
          last.text += gap + next.slice(j, nextEnd);
        } else {
          edits.push({ start: i, end, text: next.slice(j, nextEnd) });
        }
      } else {
        const spans = part.removed ? words.deleted : words.inserted;
        const [start, stop, source] = part.removed ? [i, end, old] : [j, nextEnd, next];
        const last = spans.at(-1);
        if (last && /^[ \t]*$/.test(source.slice(last[1], start))) last[1] = stop;
        else spans.push([start, stop]);
      }
    }
    i = end;
    j = nextEnd;
  }
  words.deleted = trim(old, words.deleted);
  words.inserted = trim(next, words.inserted);
  return { interleaved, edits: interleaved ? edits : [block], words };
}

export function wordChanges(old: string, next: string): Words {
  return suggestionDiff(old, next, "blocks").words;
}

/** `spans` without spaces at their ends: which of two equal spaces counts as
 * changed is arbitrary, so neither does. */
function trim(s: string, spans: Span[]): Span[] {
  return spans
    .map(([i, j]): Span => {
      while (i < j && isSpace(s.charCodeAt(i))) i++;
      while (j > i && isSpace(s.charCodeAt(j - 1))) j--;
      return [i, j];
    })
    .filter(([i, j]) => j > i);
}

/** `text` split at `spans` into pieces, each marked whether it changed. */
export function pieces(text: string, spans: Span[]): { text: string; changed: boolean }[] {
  const out: { text: string; changed: boolean }[] = [];
  let at = 0;
  for (const [i, j] of spans) {
    if (i > at) out.push({ text: text.slice(at, i), changed: false });
    out.push({ text: text.slice(i, j), changed: true });
    at = j;
  }
  if (at < text.length) out.push({ text: text.slice(at), changed: false });
  return out;
}
