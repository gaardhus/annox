//! Advice on a suggestion that bundles separate changes, or quotes more than
//! it changes. Agents asked to revise a paragraph tend to suggest the whole
//! paragraph, which leaves the user to take or leave every change at once.
//! The tool descriptions and the skill tell them not to; this is the backstop
//! for when they do anyway, pointing it out right away, with each change
//! spelled out as a quote and replacement to suggest instead. The suggestion
//! is still made: changes that only make sense together belong in one, and
//! the agent decides which those are.

use std::collections::BTreeSet;

use serde_json::{json, Value};

/// Unchanged words between two changes that make them separate changes.
/// Fewer are usually common words a rewrite happens to keep.
const GAP: usize = 3;
/// Unchanged words a quote may start or end with: a little context, often
/// needed to make a short quote unique, isn't worth a retarget.
const EDGE: usize = 4;
/// Longest quote or replacement, in tokens, that is compared.
const LONGEST: usize = 2000;

/// A word, or one punctuation character, as a byte range of its text.
struct Token {
    start: usize,
    end: usize,
    word: bool,
}

fn tokens(s: &str) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        if !c.is_alphanumeric() {
            out.push(Token { start: i, end: i + c.len_utf8(), word: false });
            continue;
        }
        // Apostrophes and hyphens inside a word are part of it: "wiki's".
        let mut end = i + c.len_utf8();
        while let Some(&(j, d)) = chars.peek() {
            let inner = matches!(d, '\'' | '’' | '-') && s[j + d.len_utf8()..].starts_with(char::is_alphanumeric);
            if !(d.is_alphanumeric() || inner) {
                break;
            }
            end = j + d.len_utf8();
            chars.next();
        }
        out.push(Token { start: i, end, word: true });
    }
    out
}

fn texts<'a>(s: &'a str, tokens: &[Token]) -> Vec<&'a str> {
    tokens.iter().map(|t| &s[t.start..t.end]).collect()
}

/// Each two words in a row in the tokens `from..to`, whose texts are `texts`.
fn word_pairs<'a>(texts: &[&'a str], tokens: &[Token], (from, to): (usize, usize)) -> BTreeSet<(&'a str, &'a str)> {
    let words: Vec<&str> = (from..to).filter(|&i| tokens[i].word).map(|i| texts[i]).collect();
    words.windows(2).map(|w| (w[0], w[1])).collect()
}

/// Pairs of indices of tokens of `a` and `b` that a longest common
/// subsequence keeps unchanged, in order.
fn common(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let mut lcs = vec![0u16; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[at(i, j)] =
                if a[i] == b[j] { lcs[at(i + 1, j + 1)] + 1 } else { lcs[at(i + 1, j)].max(lcs[at(i, j + 1)]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n && j < m {
        if a[i] == b[j] {
            out.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if lcs[at(i + 1, j)] >= lcs[at(i, j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// A changed stretch: token ranges of the quote and of the replacement.
#[derive(Clone, Copy)]
struct Hunk {
    old: (usize, usize),
    new: (usize, usize),
}

/// Advice when replacing `quote` with `replacement` makes separate changes,
/// or keeps more than a few words of the quote at either end: a `hint`, and
/// the `changes` it should be split into, each a `quote` and `replacement`.
pub fn advice(quote: &str, replacement: &str) -> Option<Value> {
    let (a, b) = (tokens(quote), tokens(replacement));
    if a.is_empty() || b.is_empty() || a.len() > LONGEST || b.len() > LONGEST {
        return None;
    }
    let (ta, tb) = (texts(quote, &a), texts(replacement, &b));
    let kept = common(&ta, &tb);
    let words = |from: usize, to: usize| a[from..to].iter().filter(|t| t.word).count();

    // The stretches between kept tokens, joined when only a few words apart.
    let mut hunks: Vec<Hunk> = Vec::new();
    let mut prev = (0, 0);
    for &(i, j) in kept.iter().chain([&(a.len(), b.len())]) {
        if i > prev.0 || j > prev.1 {
            let hunk = Hunk { old: (prev.0, i), new: (prev.1, j) };
            match hunks.last_mut() {
                Some(last) if words(last.old.1, prev.0) < GAP => (last.old.1, last.new.1) = (i, j),
                _ => hunks.push(hunk),
            }
        }
        prev = (i + 1, j + 1);
    }
    // A change of punctuation alone joins the change before it, or after: it
    // usually goes with it, like the commas around a clause that's removed.
    let punctuation = |h: &Hunk| !a[h.old.0..h.old.1].iter().chain(&b[h.new.0..h.new.1]).any(|t| t.word);
    let mut joined: Vec<Hunk> = Vec::new();
    for h in hunks {
        match joined.last_mut() {
            Some(last) if punctuation(&h) || punctuation(last) => (last.old.1, last.new.1) = (h.old.1, h.new.1),
            _ => joined.push(h),
        }
    }
    let mut hunks = joined;
    // Words moved from one change to another make them one change: accepting
    // either alone would drop the words, or repeat them. Two words in a row
    // make a move; one could be a common word that two changes happen to use.
    while let Some((x, y)) = (0..hunks.len()).flat_map(|x| (x + 1..hunks.len()).map(move |y| (x, y))).find(|&(x, y)| {
        let moved = |from: &Hunk, to: &Hunk| !word_pairs(&ta, &a, from.old).is_disjoint(&word_pairs(&tb, &b, to.new));
        moved(&hunks[x], &hunks[y]) || moved(&hunks[y], &hunks[x])
    }) {
        (hunks[x].old.1, hunks[x].new.1) = (hunks[y].old.1, hunks[y].new.1);
        hunks.drain(x + 1..=y);
    }
    let (first, last) = (hunks.first()?, hunks.last()?);
    let (lead, trail) = (words(0, first.old.0), words(last.old.1, a.len()));
    if hunks.len() == 1 && lead <= EDGE && trail <= EDGE {
        return None;
    }

    let slice = |s: &str, t: &[Token], (from, to): (usize, usize)| {
        if from < to {
            s[t[from].start..t[to - 1].end].to_owned()
        } else {
            String::new()
        }
    };
    let changes: Vec<Value> = hunks
        .iter()
        .map(|&h| {
            // An insertion needs a word to quote, and a deletion one to keep
            // the spacing right: the word before it, or the one after.
            let mut h = h;
            if h.old.0 == h.old.1 || h.new.0 == h.new.1 {
                if h.old.0 > 0 {
                    (h.old.0, h.new.0) = (h.old.0 - 1, h.new.0 - 1);
                } else {
                    (h.old.1, h.new.1) = (h.old.1 + 1, h.new.1 + 1);
                }
            }
            // So does a change that adds or removes a space next to it, as
            // in "practice this means that," → "practice,".
            let spaced = |t: &[Token], i: usize| t[i - 1].end < t[i].start;
            if h.old.0 > 0 && h.new.0 > 0 && spaced(&a, h.old.0) != spaced(&b, h.new.0) {
                (h.old.0, h.new.0) = (h.old.0 - 1, h.new.0 - 1);
            }
            if h.old.1 < a.len() && h.new.1 < b.len() && spaced(&a, h.old.1) != spaced(&b, h.new.1) {
                (h.old.1, h.new.1) = (h.old.1 + 1, h.new.1 + 1);
            }
            json!({ "quote": slice(quote, &a, h.old), "replacement": slice(replacement, &b, h.new) })
        })
        .collect();
    let hint = if hunks.len() > 1 {
        format!(
            "This suggestion makes {} separate changes, which the user can only accept or reject together. \
             Unless they only make sense together, retarget it to the first of the `changes` listed and \
             suggest each of the others on its own.",
            hunks.len()
        )
    } else {
        let edges = [(lead, "starts"), (trail, "ends")]
            .iter()
            .filter(|(n, _)| *n > EDGE)
            .map(|(n, edge)| format!("{edge} with {n} unchanged words"))
            .collect::<Vec<_>>()
            .join(" and ");
        format!(
            "The quote {edges}, which the user sees as deleted and re-added. \
             Retarget the suggestion to quote only the words that change, as listed in `changes`."
        )
    };
    Some(json!({ "hint": hint, "changes": changes }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changes(quote: &str, replacement: &str) -> Vec<(String, String)> {
        let Some(advice) = advice(quote, replacement) else { return Vec::new() };
        let pair = |c: &Value| (c["quote"].as_str().unwrap().to_owned(), c["replacement"].as_str().unwrap().to_owned());
        advice["changes"].as_array().unwrap().iter().map(pair).collect()
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(q, r)| (q.to_string(), r.to_string())).collect()
    }

    #[test]
    fn a_focused_suggestion_needs_no_advice() {
        assert!(advice("teh bound", "the bound").is_none());
        assert!(advice("roughly about two weeks", "about two weeks").is_none());
        assert!(advice("The bound is tight.", "We conjecture the bound is tight.").is_none());
        assert!(advice("same text", "same text").is_none());
    }

    #[test]
    fn a_complete_rewrite_needs_no_advice() {
        assert!(advice("The cat sat on the mat today.", "Felines prefer rugs, it seems.").is_none());
    }

    #[test]
    fn separate_changes_are_listed() {
        let quote = "The migration is expected to take roughly about two weeks of work for one person, \
                     most of it spent on converting the existing pages.";
        let replacement = "The migration should take about two weeks of work for one person, \
                           most of it spent on converting pages.";
        assert_eq!(
            changes(quote, replacement),
            pairs(&[("is expected to take roughly", "should take"), ("converting the existing", "converting")])
        );
    }

    #[test]
    fn nearby_changes_are_one() {
        // Two words apart: one change, not two.
        assert!(advice("a quick brown fox jumps", "a slow brown dog jumps").is_none());
    }

    #[test]
    fn unchanged_edges_are_pointed_out() {
        let advice = advice(
            "Most of the time will be spent on converting pages.",
            "Most of the time will go to converting pages.",
        )
        .unwrap();
        assert!(advice["hint"].as_str().unwrap().contains("starts with 5 unchanged words"), "{advice}");
        assert_eq!(advice["changes"][0]["quote"], "be spent on");
        assert_eq!(advice["changes"][0]["replacement"], "go to");
    }

    #[test]
    fn deletions_and_insertions_quote_a_neighbour() {
        let quote = "pages are often out of date, because nobody remembers to update the wiki when they change code";
        let replacement =
            "pages are out of date, because nobody remembers to update the old wiki when they change code";
        assert_eq!(changes(quote, replacement), pairs(&[("are often", "are"), ("the", "the old")]));
    }

    #[test]
    fn punctuation_goes_with_the_change_next_to_it() {
        // The commas go with the clause, not separately.
        assert!(advice(
            "pages, which are written in the wiki's own markup format, and",
            "pages from the wiki's own markup format and"
        )
        .is_none());
    }

    #[test]
    fn moved_words_make_one_change() {
        let quote = "The migration is expected to take roughly about two weeks of work for one person.";
        assert!(advice(quote, "The migration should take one person about two weeks.").is_none());
    }

    #[test]
    fn a_change_of_spacing_takes_a_neighbour() {
        let quote = "In practice this means that, in a lot of cases, pages are out of date because nobody \
                     remembers to update the wiki when they change code";
        let replacement = "In practice, many pages are out of date because nobody remembers to update the old wiki \
                           when they change code";
        assert_eq!(
            changes(quote, replacement),
            pairs(&[("practice this means that, in a lot of cases,", "practice, many"), ("the", "the old")])
        );
    }

    #[test]
    fn words_keep_their_apostrophes_and_hyphens() {
        let words: Vec<_> = tokens("the wiki's third-party 'markup'.").iter().map(|t| t.word).collect();
        assert_eq!(words, [true, true, true, false, true, false, false]);
    }
}
