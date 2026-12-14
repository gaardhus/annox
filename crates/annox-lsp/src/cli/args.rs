//! The annotation commands' arguments.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

/// The annotation commands. `annox` flattens these into its own subcommands.
#[derive(Subcommand, Debug)]
pub enum Command {
    /// Print what everyone did to the annotations of FILE, or of every document, oldest first
    Log {
        /// A document in the workspace
        file: Option<String>,
        /// Keep running, and print new events as they're written, instead of the ones so far
        #[arg(short, long)]
        follow: bool,
    },
    /// Create a workspace in DIR (default: the current directory)
    Init {
        /// The project root
        dir: Option<PathBuf>,
        /// Keep `.annox/` out of version control, so annotations aren't shared
        #[arg(long)]
        local: bool,
    },
    /// Print the threads on FILE, or on every document
    List {
        /// A document in the workspace
        file: Option<String>,
        /// Also list resolved, accepted, rejected, withdrawn and deleted annotations
        #[arg(long)]
        all: bool,
        /// Also list resolved, accepted, rejected and withdrawn annotations, but not deleted ones
        #[arg(long, conflicts_with = "all")]
        closed: bool,
        /// Whose read state `unread` uses, and who `--mine` and `--others` mean [default: the identity write
        /// commands use]
        #[arg(long = "as", value_name = "ID")]
        reader: Option<String>,
        #[command(flatten)]
        filter: Filter,
    },
    /// Summarize the annotations of FILE, or of every document, one line per document or author
    Report {
        /// A document in the workspace
        file: Option<String>,
        /// Break each line's counts down by status, one line per kind
        #[arg(short, long)]
        verbose: bool,
        /// Group by document or by author; comma-separated to nest, as in `author,document`. An author counts
        /// the suggestions, comments and replies they wrote [default: document]
        #[arg(long, value_name = "GROUP", value_delimiter = ',', value_parser = ["document", "author"])]
        by: Vec<String>,
        /// Whose read state `unread` uses, and who `--mine` and `--others` mean [default: the identity write
        /// commands use]
        #[arg(long = "as", value_name = "ID")]
        reader: Option<String>,
        #[command(flatten)]
        filter: Filter,
    },
    /// Print one annotation and its thread
    Show {
        /// The annotation's id, as printed by `annox list`; a reply's shows its thread
        id: String,
    },
    /// Print who did what to a thread (the annotation and its replies), and when, oldest first
    History {
        /// The annotation's id, as printed by `annox list`; a reply's shows its thread
        id: String,
    },
    /// Print each line of FILE with its last git commit, and who suggested and accepted the suggestions in it
    ///
    /// The commit is the one `git blame` names, which is whoever committed the line, not who suggested it;
    /// a line not committed yet has none, and outside git no line has one. A suggestion is on the lines its
    /// replacement is found on now, as `annox list --quote` finds it, as long as that text hasn't been
    /// edited since. Finding it is a best guess: the same text put in elsewhere can be taken for it.
    Blame {
        /// A document in the workspace
        file: String,
        /// Only these lines: N, N,M, or N, for N to the end
        #[arg(short = 'L', long, value_name = "N[,M]")]
        lines: Option<Lines>,
    },
    /// Comment on a quote in FILE
    Comment {
        /// The document to annotate
        file: String,
        #[command(flatten)]
        at: Quote,
        /// The comment
        #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
        body: String,
        #[command(flatten)]
        meta: Meta,
        #[command(flatten)]
        author: Author,
    },
    /// Highlight a quote in FILE: a comment with no body
    Highlight {
        /// The document to annotate
        file: String,
        #[command(flatten)]
        at: Quote,
        #[command(flatten)]
        meta: Meta,
        #[command(flatten)]
        author: Author,
    },
    /// Suggest a replacement for a quote in FILE
    Suggest {
        /// The document to annotate
        file: String,
        #[command(flatten)]
        at: Quote,
        /// The text to put in place of the quote
        #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
        replace: String,
        /// An explanation of the suggestion
        #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
        body: Option<String>,
        #[command(flatten)]
        meta: Meta,
        #[command(flatten)]
        author: Author,
    },
    /// Reply to a comment or suggestion
    Reply {
        /// The annotation's id, as printed by `annox list`
        id: String,
        /// The reply
        #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
        body: String,
        #[command(flatten)]
        author: Author,
    },
    /// Change the body of an annotation or reply
    Edit {
        /// The annotation's id, as printed by `annox list`
        id: String,
        /// The new body
        #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
        body: String,
        #[command(flatten)]
        author: Author,
    },
    /// Tag a comment or suggestion, or remove tags; a tag must be declared first (see `annox tags`)
    Tag {
        /// The annotation's id, as printed by `annox list`
        id: String,
        /// The tags (or comma-separated)
        #[arg(required = true, value_delimiter = ',')]
        tags: Vec<String>,
        /// Remove the tags instead
        #[arg(long)]
        remove: bool,
        #[command(flatten)]
        author: Author,
    },
    /// Assign a comment or suggestion to people, or unassign them; a person must be declared first (see
    /// `annox people`)
    Assign {
        /// The annotation's id, as printed by `annox list`
        id: String,
        /// The people: handles (or @handles) or author ids (or comma-separated)
        #[arg(required = true, value_delimiter = ',')]
        people: Vec<String>,
        /// Unassign them instead
        #[arg(long)]
        remove: bool,
        #[command(flatten)]
        author: Author,
    },
    /// Link two threads (comments or suggestions) as related, or unlink them
    Link {
        /// The annotation's id, as printed by `annox list`
        id: String,
        /// The id of the thread to link it to
        target: String,
        /// Unlink them instead
        #[arg(long)]
        remove: bool,
        #[command(flatten)]
        author: Author,
    },
    /// Print the workspace's declared tags and how many threads have each, or declare one
    ///
    /// Tags are declared in .annox/annox.json, which is shared with the workspace's files, so that
    /// everyone tags with the same words. A tag that annotations have but that isn't declared is
    /// marked as such.
    Tags {
        /// Declare this tag, so it can be used
        #[arg(long, value_name = "TAG", conflicts_with = "undeclare")]
        declare: Option<String>,
        /// What the declared tag is for
        #[arg(long, value_name = "TEXT", requires = "declare", allow_hyphen_values = true)]
        description: Option<String>,
        /// Remove this tag's declaration; annotations keep the tag
        #[arg(long, value_name = "TAG")]
        undeclare: Option<String>,
    },
    /// Print the workspace's declared people and how many open threads are assigned to each, or declare one
    ///
    /// People are declared in .annox/annox.json, which is shared with the workspace's files, under a
    /// handle such as `ada`, so that threads can be assigned to them by handle. Someone with open
    /// threads assigned who isn't declared is marked as such.
    People {
        /// Declare a person under this handle, or rename one when --id is already declared
        #[arg(long, value_name = "HANDLE", conflicts_with = "undeclare")]
        declare: Option<String>,
        /// The person's author id [default: the identity write commands use]
        #[arg(long, value_name = "ID", requires = "declare")]
        id: Option<String>,
        /// The person's display name [default: with --id, none; without, the identity's name]
        #[arg(long, value_name = "NAME", requires = "declare", allow_hyphen_values = true)]
        name: Option<String>,
        /// Remove this handle's declaration; threads stay assigned
        #[arg(long, value_name = "HANDLE")]
        undeclare: Option<String>,
    },
    /// Set a status: open or resolved (comments), open, rejected or withdrawn (suggestions)
    Status {
        /// The annotation's id, as printed by `annox list`
        id: String,
        /// The new status
        status: String,
        #[command(flatten)]
        author: Author,
    },
    /// Apply a suggestion to its file and mark it accepted
    Accept {
        /// The annotation's id, as printed by `annox list`
        id: String,
        /// Accept a suggestion that was relocated, after checking where it now applies
        #[arg(long)]
        confirmed: bool,
        #[command(flatten)]
        author: Author,
    },
    /// Undo an accepted suggestion with a new suggestion that restores the original text, or the open one
    /// that already does
    Revert {
        /// The accepted suggestion's id, as printed by `annox list --closed`
        id: String,
        /// Accept the new suggestion right away, instead of leaving it open for review
        #[arg(long)]
        accept: bool,
        /// Why it's being reverted, in Markdown
        #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
        body: Option<String>,
        #[command(flatten)]
        author: Author,
    },
    /// Move an open suggestion to new text, with a reviewed replacement
    Retarget {
        /// The annotation's id, as printed by `annox list`
        id: String,
        #[command(flatten)]
        at: MoveTo,
        /// The replacement, reviewed against the new text
        #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
        replace: String,
        #[command(flatten)]
        author: Author,
    },
    /// Move an open comment to new text
    Reattach {
        /// The annotation's id, as printed by `annox list`
        id: String,
        #[command(flatten)]
        at: MoveTo,
        #[command(flatten)]
        author: Author,
    },
    /// Hide an annotation (its events are kept)
    Delete {
        /// The annotation's id, as printed by `annox list`
        id: String,
        #[command(flatten)]
        author: Author,
    },
    /// Undo a delete
    Restore {
        /// The annotation's id, as printed by `annox list`
        id: String,
        #[command(flatten)]
        author: Author,
    },
    /// React to an annotation or reply with an emoji; 👍 on a suggestion approves it
    React {
        /// The annotation's id, as printed by `annox list`
        id: String,
        /// The emoji, such as 👍 or 👀
        reaction: String,
        /// Remove the reaction instead
        #[arg(long)]
        remove: bool,
        #[command(flatten)]
        author: Author,
    },
    /// Mark threads read, so `annox list --unread` stops listing them until someone changes them again
    Read {
        /// Annotation ids, as printed by `annox list`; a reply's marks its thread
        #[arg(required_unless_present = "all")]
        ids: Vec<String>,
        /// Mark every thread read
        #[arg(long, conflicts_with = "ids")]
        all: bool,
        #[command(flatten)]
        author: Author,
    },
    /// Commit the uncommitted annotation events to git, and nothing else
    Commit {
        /// The commit message [default: a summary of what's being committed]
        #[arg(long, short, value_name = "TEXT", allow_hyphen_values = true)]
        message: Option<String>,
        /// Print what would be committed, without committing
        #[arg(long)]
        dry_run: bool,
    },
    /// Print the settings in effect here, such as who write commands write as, and where each comes from
    ///
    /// The settings are read from ~/.config/annox/config.json, ~/.config/annox/credentials.json,
    /// the workspace's .annox/annox.json, and the environment. A file that's missing or invalid is
    /// listed as such.
    Config,
}

/// Options of `annox watch`, and of the channel of `annox mcp`.
#[derive(clap::Args, Debug, Clone, Default)]
pub struct Watch {
    /// A document in the workspace [default: every document]
    pub file: Option<String>,
    /// Whose read state to follow; their own changes don't count [default: the identity write commands use]
    #[arg(long = "as", value_name = "ID")]
    pub reader: Option<String>,
    /// Only threads containing TEXT (case-insensitive), such as "@claude", or that the reader wrote in
    /// (repeatable)
    #[arg(long, value_name = "TEXT")]
    pub mention: Vec<String>,
    /// Only threads assigned to the reader, or that match --mention or the reader wrote in
    #[arg(long)]
    pub assigned: bool,
    /// How long a thread must stay unchanged before it's printed, in milliseconds, so a reply still being
    /// written isn't picked up half done
    #[arg(long, value_name = "MS", default_value_t = 2000)]
    pub settle: u64,
}

/// The text a command targets.
#[derive(clap::Args, Debug)]
pub struct Quote {
    /// The text to target, exactly as it appears in the file
    #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
    pub(super) quote: String,
    /// Which occurrence of the quote to target (1-based), when it appears more than once
    #[arg(long, value_name = "N")]
    pub(super) occurrence: Option<usize>,
}

/// Where `retarget` and `reattach` move an annotation.
#[derive(clap::Args, Debug)]
pub struct MoveTo {
    /// The text to target, exactly as it appears in the file
    #[arg(long, value_name = "TEXT", allow_hyphen_values = true, required_unless_present = "suggested")]
    pub(super) quote: Option<String>,
    /// Which occurrence of the quote to target (1-based), when it appears more than once
    #[arg(long, value_name = "N", requires = "quote")]
    pub(super) occurrence: Option<usize>,
    /// Target the suggested location `annox list` shows for an orphaned annotation
    #[arg(long, conflicts_with = "quote")]
    pub(super) suggested: bool,
}

/// Which annotations `list` prints and `report` counts. Filters combine with AND.
#[derive(clap::Args, Debug, Default)]
#[command(next_help_heading = "Filters")]
pub struct Filter {
    /// Only comments, only highlights (comments with no body) or only suggestions
    #[arg(long, value_name = "KIND", value_parser = ["comment", "highlight", "suggestion"])]
    pub(super) kind: Option<String>,
    /// Only these statuses (repeatable or comma-separated) [default: open, or any with --all, --closed or --quote;
    /// any in `report`]
    #[arg(long, value_name = "S", value_delimiter = ',',
          value_parser = ["open", "resolved", "accepted", "rejected", "withdrawn"])]
    pub(super) status: Vec<String>,
    /// Only annotations by this author id (repeatable)
    #[arg(long, value_name = "ID")]
    pub(super) author: Vec<String>,
    /// Skip annotations by this author id (repeatable)
    #[arg(long, value_name = "ID")]
    pub(super) not_author: Vec<String>,
    /// Only your own annotations (the identity write commands use)
    #[arg(long, conflicts_with = "others")]
    pub(super) mine: bool,
    /// Skip your own annotations (the identity write commands use)
    #[arg(long)]
    pub(super) others: bool,
    /// Only annotations with these tags, all of them (repeatable or comma-separated)
    #[arg(long, value_name = "TAG", value_delimiter = ',')]
    pub(super) tag: Vec<String>,
    /// Only threads assigned to any of these people: handles or author ids (repeatable or comma-separated)
    #[arg(long, value_name = "PERSON", value_delimiter = ',')]
    pub(super) assignee: Vec<String>,
    /// Only threads assigned to you (the identity write commands use)
    #[arg(long, conflicts_with = "unassigned")]
    pub(super) assigned: bool,
    /// Only threads assigned to no one
    #[arg(long, conflicts_with = "assignee")]
    pub(super) unassigned: bool,
    /// Only annotations created on or after this UTC date (YYYY-MM-DD) or timestamp (YYYY-MM-DDTHH:MM:SSZ)
    #[arg(long, value_name = "WHEN")]
    pub(super) since: Option<When>,
    /// Only annotations created on or before this UTC date (the whole day) or timestamp
    #[arg(long, value_name = "WHEN")]
    pub(super) until: Option<When>,
    /// Only threads linked to this annotation id, in either direction
    #[arg(long, value_name = "ID")]
    pub(super) linked: Option<String>,
    /// Only open annotations that need fixing: orphaned, or suggestions that can't be applied
    #[arg(long)]
    pub(super) broken: bool,
    /// Only threads others changed since you last read them (see `annox read`), closed ones included
    #[arg(long)]
    pub(super) unread: bool,
    /// Only annotations on this text in FILE, closed ones included. An accepted suggestion is on the text it put in
    #[arg(long, value_name = "TEXT", allow_hyphen_values = true, requires = "file")]
    pub(super) quote: Option<String>,
    /// Which occurrence of the quote to look at (1-based), when it appears more than once
    #[arg(long, value_name = "N", requires = "quote")]
    pub(super) occurrence: Option<usize>,
    /// Only annotations on these lines of FILE, closed ones included, as with --quote: N, N,M, or N, for N to
    /// the end
    #[arg(long, value_name = "N[,M]", requires = "file", conflicts_with = "quote")]
    pub(super) lines: Option<Lines>,
}

/// A UTC date or timestamp to compare `created` with. Both forms are
/// fixed-width, so comparing them as strings orders them in time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct When(String);

impl When {
    /// Whether `created` is on or after this moment (for `--since`).
    pub fn created_since(&self, created: &str) -> bool {
        created >= self.0.as_str()
    }

    /// Whether `created` is on or before this moment, a date covering its whole day (for `--until`).
    pub fn created_until(&self, created: &str) -> bool {
        let n = self.0.len().min(created.len());
        created.get(..n).is_some_and(|c| c <= self.0.as_str())
    }
}

impl std::str::FromStr for When {
    type Err = String;

    fn from_str(s: &str) -> Result<When, String> {
        let bad = || format!("{s:?} isn't a UTC date (2026-09-28) or timestamp (2026-09-28T14:33:00Z)");
        let b = s.as_bytes();
        let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
        let num = |r: std::ops::Range<usize>| s[r].parse::<u32>().unwrap_or(0);
        if !s.is_ascii() || !matches!(b.len(), 10 | 20) {
            return Err(bad());
        }
        let date = digits(0..4) && b[4] == b'-' && digits(5..7) && b[7] == b'-' && digits(8..10);
        let time = b.len() == 10
            || (b[10] == b'T'
                && digits(11..13)
                && b[13] == b':'
                && digits(14..16)
                && b[16] == b':'
                && digits(17..19)
                && b[19] == b'Z'
                && num(11..13) < 24
                && num(14..16) < 60
                && num(17..19) < 61);
        if !(date && time && (1..=12).contains(&num(5..7)) && (1..=31).contains(&num(8..10))) {
            return Err(bad());
        }
        Ok(When(s.to_owned()))
    }
}

/// A range of lines, numbered from 1: `N`, `N,M`, or `N,` for line N to the
/// last line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lines {
    pub start: usize,
    /// The last line, or None for the end of the file.
    pub end: Option<usize>,
}

impl std::str::FromStr for Lines {
    type Err = String;

    fn from_str(s: &str) -> Result<Lines, String> {
        let number = |n: &str| match n.trim().parse::<usize>() {
            Ok(n) if n > 0 => Ok(n),
            _ => Err(format!("{n:?} isn't a line number; lines are numbered from 1")),
        };
        let (start, end) = match s.split_once(',') {
            None => (number(s)?, Some(number(s)?)),
            Some((start, "")) => (number(start)?, None),
            Some((start, end)) => (number(start)?, Some(number(end)?)),
        };
        if end.is_some_and(|end| end < start) {
            return Err(format!("{s:?} ends before it starts"));
        }
        Ok(Lines { start, end })
    }
}

/// Options of a new comment or suggestion.
#[derive(clap::Args, Debug)]
pub struct Meta {
    /// Tags, which must be declared (repeatable or comma-separated; see `annox tags`)
    #[arg(long, value_name = "TAG", value_delimiter = ',')]
    pub(super) tag: Vec<String>,
    /// Link it to this comment or suggestion (repeatable or comma-separated)
    #[arg(long, value_name = "ID", value_delimiter = ',')]
    pub(super) link: Vec<String>,
    /// Assign it to these declared people: handles or author ids (repeatable or comma-separated; see
    /// `annox people`)
    #[arg(long, value_name = "PERSON", value_delimiter = ',')]
    pub(super) assign: Vec<String>,
    /// Keep it in the local area, which isn't shared
    #[arg(long)]
    pub(super) local: bool,
}

/// Who a write command writes as.
#[derive(clap::Args, Debug)]
#[command(next_help_heading = "Author")]
pub struct Author {
    /// Author id [default: ANNOX_AUTHOR, then ~/.config/annox/config.json, then git's identity]
    #[arg(long, value_name = "ID")]
    pub(super) author: Option<String>,
    /// Display name [default: ANNOX_AUTHOR_NAME, then the config file, then git]
    #[arg(long, value_name = "NAME", allow_hyphen_values = true)]
    pub(super) name: Option<String>,
}

#[derive(Parser)]
#[command(name = "annox")]
pub(super) struct Cli {
    #[command(subcommand)]
    pub(super) command: Command,
}
