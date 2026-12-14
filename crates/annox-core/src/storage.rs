//! Reading and writing `.annox/` (§5).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::event::Event;
use crate::replay::{self, DocumentState};

/// A source of workspace files, by path relative to the workspace root with
/// `/` separators. Implemented for real directories and in-memory maps.
pub trait FileSource {
    /// Every file under `.annox/docs/`, `.annox/local/docs/`, and
    /// `.annox/synced/docs/`.
    fn doc_files(&self) -> Vec<String>;
    fn read(&self, path: &str) -> Option<String>;
}

impl FileSource for BTreeMap<String, String> {
    fn doc_files(&self) -> Vec<String> {
        self.keys()
            .filter(|p| TREES.iter().any(|t| p.strip_prefix(".annox/").is_some_and(|r| r.starts_with(t))))
            .cloned()
            .collect()
    }

    fn read(&self, path: &str) -> Option<String> {
        self.get(path).cloned()
    }
}

/// The folder trees under `.annox/`, in reading order: when an event is in
/// several, the first copy is used (§5.4).
const TREES: [&str; 3] = ["docs/", "local/docs/", "synced/docs/"];

/// The storage format this implementation reads and writes (§5.3).
pub const FORMAT: u64 = 1;

/// Lines `.annox/.gitignore` must contain (§5.9).
const IGNORED: [&str; 3] = ["cache/", "local/", "synced/"];

/// A workspace on disk (§5.1).
#[derive(Clone, Debug)]
pub struct Workspace {
    pub root: PathBuf,
}

impl Workspace {
    /// Finds the workspace containing `file`: the nearest ancestor directory
    /// with `.annox/annox.json` (§5.1).
    pub fn find(file: &Path) -> Option<Workspace> {
        let start = if file.is_dir() { file } else { file.parent()? };
        start
            .ancestors()
            .find(|dir| dir.join(".annox").join("annox.json").is_file())
            .map(|dir| Workspace { root: dir.to_path_buf() })
    }

    /// Initializes a workspace at `root` (§5.3, §5.9).
    pub fn init(root: &Path) -> io::Result<Workspace> {
        let annox = root.join(".annox");
        fs::create_dir_all(&annox)?;
        let marker = annox.join("annox.json");
        if !marker.exists() {
            fs::write(&marker, "{ \"format\": 1 }\n")?;
        }
        let ws = Workspace { root: root.to_path_buf() };
        ws.ensure_ignored()?;
        Ok(ws)
    }

    /// Adds any line of §5.9 missing from `.annox/.gitignore`, so that
    /// workspaces created before a line was required pick it up.
    pub fn ensure_ignored(&self) -> io::Result<()> {
        self.add_ignored(&IGNORED)
    }

    /// Makes git ignore all of `.annox/`, for a workspace that isn't shared
    /// through version control (§5.10).
    pub fn ignore_all(&self) -> io::Result<()> {
        self.add_ignored(&["*"])
    }

    /// The workspace's storage format: `format` in `.annox/annox.json`, or
    /// `None` if the file is missing, isn't JSON, or has no integer `format`
    /// (§5.3).
    pub fn format(&self) -> Option<u64> {
        let marker = fs::read_to_string(self.root.join(".annox").join("annox.json")).ok()?;
        serde_json::from_str::<Value>(&marker).ok()?["format"].as_u64()
    }

    /// Fails with [`io::ErrorKind::Unsupported`] unless the workspace's
    /// format is [`FORMAT`]: a Client must not write to a workspace whose
    /// format it doesn't support (§5.3). An unreadable marker counts as
    /// unsupported, since its format can't be known.
    pub fn check_format(&self) -> io::Result<()> {
        match self.format() {
            Some(FORMAT) => Ok(()),
            Some(f) => Err(unsupported(format!("this workspace has storage format {f}, but annox supports {FORMAT}"))),
            None => Err(unsupported("this workspace's .annox/annox.json has no valid format".into())),
        }
    }

    /// Adds any of `lines` missing from `.annox/.gitignore`.
    fn add_ignored(&self, lines: &[&str]) -> io::Result<()> {
        let ignore = self.root.join(".annox").join(".gitignore");
        let existing = fs::read_to_string(&ignore).unwrap_or_default();
        let missing: Vec<&str> = lines.iter().copied().filter(|l| !existing.lines().any(|e| e.trim() == *l)).collect();
        if missing.is_empty() {
            return Ok(());
        }
        self.check_format()?;
        let mut text = existing;
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        for line in missing {
            text.push_str(line);
            text.push('\n');
        }
        fs::write(ignore, text)
    }

    /// The tags declared in `.annox/annox.json` (§5.3.1), each with its
    /// declaration: an object that may have a `description`. Entries that
    /// aren't tags are left out.
    pub fn tags(&self) -> BTreeMap<String, Value> {
        let marker = fs::read_to_string(self.root.join(".annox").join("annox.json")).unwrap_or_default();
        let file: Value = serde_json::from_str(&marker).unwrap_or_default();
        let declared = file["tags"].as_object().into_iter().flatten();
        declared
            .filter(|(tag, _)| replay::is_tag(tag))
            .map(|(tag, d)| (tag.clone(), if d.is_object() { d.clone() } else { Value::Object(Default::default()) }))
            .collect()
    }

    /// Declares `tag` in `.annox/annox.json`, with `description` if given,
    /// or with `removed` takes its declaration away (§5.3.1). Every other
    /// field of the file is kept.
    pub fn declare_tag(&self, tag: &str, description: Option<&str>, removed: bool) -> io::Result<()> {
        if !replay::is_tag(tag) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{tag:?} isn't a tag: use no spaces or commas"),
            ));
        }
        self.rewrite_declarations("tags", |tags| {
            if removed {
                tags.remove(tag);
                return;
            }
            let declaration = tags.entry(tag).or_insert_with(|| Value::Object(Default::default()));
            if !declaration.is_object() {
                *declaration = Value::Object(Default::default());
            }
            if let Some(description) = description {
                let description = description.trim();
                if description.is_empty() {
                    declaration.as_object_mut().expect("an object").remove("description");
                } else {
                    declaration["description"] = Value::String(description.to_owned());
                }
            }
        })
    }

    /// The people declared in `.annox/annox.json` (§5.3.2), by handle, each
    /// an Author. Entries whose handle isn't one, or that aren't an Author,
    /// are left out.
    pub fn people(&self) -> BTreeMap<String, Value> {
        let marker = fs::read_to_string(self.root.join(".annox").join("annox.json")).unwrap_or_default();
        let file: Value = serde_json::from_str(&marker).unwrap_or_default();
        let declared = file["people"].as_object().into_iter().flatten();
        declared
            .filter(|(handle, p)| replay::is_handle(handle) && replay::is_author(p))
            .map(|(h, p)| (h.clone(), p.clone()))
            .collect()
    }

    /// The declared person (§5.3.2) that `who` names, by handle, `@handle`
    /// or author id, as `(handle, author)`.
    pub fn person(&self, who: &str) -> Option<(String, Value)> {
        let people = self.people();
        let handle = who.strip_prefix('@').unwrap_or(who);
        if let Some(p) = people.get(handle) {
            return Some((handle.to_owned(), p.clone()));
        }
        people.into_iter().find(|(_, p)| p["id"] == who)
    }

    /// Declares the person `author` under `handle` in `.annox/annox.json`, or
    /// with `removed` takes the declaration of `handle` away (§5.3.2). A
    /// handle names one person, and a person has one handle, so declaring
    /// `author`'s id again under a new handle renames it. Every other field
    /// of the file is kept.
    pub fn declare_person(&self, handle: &str, author: &Value, removed: bool) -> io::Result<()> {
        if !replay::is_handle(handle) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{handle:?} isn't a handle: use no spaces or commas, and don't start it with @"),
            ));
        }
        if !removed && !replay::is_author(author) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "a person needs a non-empty id"));
        }
        self.rewrite_declarations("people", |people| {
            if removed {
                people.remove(handle);
                return;
            }
            people.retain(|h, p| h == handle || p.get("id") != author.get("id"));
            let mut person = serde_json::Map::new();
            person.insert("id".into(), author["id"].clone());
            if let Some(name) = author.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()) {
                person.insert("name".into(), Value::String(name.to_owned()));
            }
            people.insert(handle.to_owned(), Value::Object(person));
        })
    }

    /// Rewrites the object `field` of `.annox/annox.json` with `change`,
    /// creating it if needed and keeping every other field of the file.
    fn rewrite_declarations(
        &self,
        field: &str,
        change: impl FnOnce(&mut serde_json::Map<String, Value>),
    ) -> io::Result<()> {
        self.check_format()?;
        // Lock a stable file, since replacing the marker changes its inode.
        // Hold the lock across the read too, or concurrent declarations can
        // both succeed while one silently overwrites the other. The lock is
        // best effort, as for read state: it only guards against two
        // processes on this copy declaring at once, and a declaration lost
        // that way shows when it is next refused, so a filesystem without
        // locks mustn't stop anyone from declaring.
        let local = self.root.join(".annox/local");
        fs::create_dir_all(&local)?;
        let lock = fs::OpenOptions::new().create(true).write(true).truncate(false).open(local.join("annox.json.lock"));
        // Released when the file is closed.
        let _lock = lock.ok().filter(|f| f.lock().is_ok());
        let path = self.root.join(".annox").join("annox.json");
        let mut file: Value = serde_json::from_str(&fs::read_to_string(&path)?).map_err(io::Error::other)?;
        let Some(fields) = file.as_object_mut() else {
            return Err(io::Error::other(".annox/annox.json isn't a JSON object"));
        };
        if !fields.get(field).is_some_and(Value::is_object) {
            fields.insert(field.into(), Value::Object(Default::default()));
        }
        change(fields[field].as_object_mut().expect("just made an object"));
        let tmp = local.join("annox.json.tmp");
        let mut json = serde_json::to_string_pretty(&file).map_err(io::Error::other)?;
        json.push('\n');
        fs::write(&tmp, json)?;
        fs::rename(&tmp, &path)
    }

    /// The document path (§3.1) of `file`, relative to the workspace root.
    pub fn relative(&self, file: &Path) -> Option<String> {
        let rel = file.strip_prefix(&self.root).ok()?;
        let parts: Vec<&str> = rel.components().map(|c| c.as_os_str().to_str()).collect::<Option<_>>()?;
        Some(parts.join("/"))
    }

    /// Writes `event` into `folder` (relative to `.annox/`, e.g.
    /// `docs/paper.tex~<id>` or `docs/paper.tex~<id>/document`), atomically
    /// (§5.4).
    pub fn write_event(&self, folder: &str, event: &Event) -> io::Result<()> {
        self.check_format()?;
        let dir = self.root.join(".annox").join(folder);
        fs::create_dir_all(&dir)?;
        let tmp = dir.join(format!(".{}.json.tmp", event.id));
        let mut json = serde_json::to_string_pretty(event).map_err(io::Error::other)?;
        json.push('\n');
        {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(json.as_bytes())?;
            f.sync_all()?;
        }
        fs::rename(&tmp, dir.join(format!("{}.json", event.id)))
    }
}

/// The warning about skipped event files `paths`, naming the first few, or
/// `None` if there are none.
pub fn unreadable_warning<S: AsRef<str>>(paths: &[S]) -> Option<String> {
    const NAMED: usize = 3;
    let mut names: Vec<&str> = paths.iter().take(NAMED).map(AsRef::as_ref).collect();
    let what = match paths.len() {
        0 => return None,
        1 => "event file that isn't a valid event",
        _ => "event files that aren't valid events",
    };
    if paths.len() > NAMED {
        names.push("…");
    }
    Some(format!("ignoring {} {what}: {}", paths.len(), names.join(", ")))
}

fn unsupported(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, message)
}

impl FileSource for Workspace {
    fn doc_files(&self) -> Vec<String> {
        let mut out = Vec::new();
        for tree in TREES {
            walk(&self.root, &self.root.join(".annox").join(tree), &mut out);
        }
        out
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.root.join(path)).ok()
    }
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(root, &path, out);
        } else if let Some(rel) = path.strip_prefix(root).ok().and_then(|p| p.to_str()) {
            out.push(rel.replace(std::path::MAIN_SEPARATOR, "/"));
        }
    }
}

/// Whether `s` is a canonical lowercase UUID.
fn is_uuid(s: &str) -> bool {
    s.len() == 36
        && s.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_digit() || ('a'..='f').contains(&c),
        })
}

/// The document id of a document folder name `<path>~<id>` (§5.5.2).
fn folder_doc_id(name: &str) -> Option<&str> {
    let (prefix, id) = name.rsplit_once('~')?;
    (!prefix.is_empty() && is_uuid(id)).then_some(id)
}

/// Which area a folder is in (§5.11). The sync mirror (§5.12) is part of
/// the shared area.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Area {
    Shared,
    Local,
}

/// Where an event file lives: its document folder (relative to `.annox/`),
/// document id, area, whether it's in the sync mirror (§5.12), and whether
/// it's a document event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub folder: String,
    pub document: String,
    pub area: Area,
    pub synced: bool,
    pub is_document_event: bool,
}

fn classify(path: &str) -> Option<Location> {
    let path = path.strip_prefix(".annox/")?;
    let tree = TREES.into_iter().find(|t| path.starts_with(t))?;
    let rest = &path[tree.len()..];
    let area = if tree == "local/docs/" { Area::Local } else { Area::Shared };
    let (dir, file) = rest.rsplit_once('/')?;
    file.strip_suffix(".json").filter(|s| is_uuid(s))?;
    let (folder, is_document_event) = match dir.rsplit_once('/') {
        Some((parent, "document")) => (parent, true),
        None if dir == "document" => return None,
        _ => (dir, false),
    };
    let name = folder.rsplit('/').next()?;
    let document = folder_doc_id(name)?.to_owned();
    let synced = tree == "synced/docs/";
    Some(Location { folder: format!("{tree}{folder}"), document, area, synced, is_document_event })
}

/// The tree (§5.2) a folder relative to `.annox/` is in.
pub fn folder_tree(folder: &str) -> &'static str {
    TREES.into_iter().find(|t| folder.starts_with(t)).unwrap_or("docs/")
}

fn parse_event(source: &impl FileSource, path: &str) -> Option<Event> {
    let text = source.read(path)?;
    let event: Event = serde_json::from_str(&text).ok()?;
    let stem = path.rsplit('/').next()?.strip_suffix(".json")?;
    (event.id == stem).then_some(event)
}

/// Everything read from a workspace (§5.7.1): document records, and every
/// annotation event with its location.
#[derive(Clone, Debug, Default)]
pub struct Index {
    pub documents: BTreeMap<String, DocumentState>,
    /// Folders of each document id.
    pub folders: BTreeMap<String, BTreeSet<String>>,
    /// Annotation events by id, with where they were read from.
    pub events: BTreeMap<String, (Event, Location)>,
    /// Document events of each document id, with their file paths.
    pub document_events: BTreeMap<String, Vec<(Event, String)>>,
    /// The area of each document record: where its `document/` events are.
    pub areas: BTreeMap<String, Area>,
    /// Ids of events with a copy in the sync mirror (§5.12).
    pub synced: BTreeSet<String>,
    /// Event files that were skipped because they aren't a valid event
    /// named after its id (§5.4), so that tools can say so.
    pub unreadable: Vec<String>,
    backlinks: std::sync::OnceLock<replay::Backlinks>,
}

impl Index {
    /// Reads every document folder in both areas, and the sync mirror.
    pub fn read(source: &impl FileSource) -> Index {
        let mut index = Index::default();
        let mut paths = source.doc_files();
        // Committed copies before mirror copies (§5.4, §5.12).
        paths.sort_by_key(|p| TREES.iter().position(|t| p.strip_prefix(".annox/").is_some_and(|r| r.starts_with(t))));
        for path in paths {
            let Some(loc) = classify(&path) else { continue };
            index.folders.entry(loc.document.clone()).or_default().insert(loc.folder.clone());
            let Some(event) = parse_event(source, &path) else {
                // Not the temporary file of a write in progress (§5.4).
                let name = path.rsplit('/').next().unwrap_or_default();
                if name.ends_with(".json") && !name.starts_with('.') {
                    index.unreadable.push(path);
                }
                continue;
            };
            if loc.synced {
                index.synced.insert(event.id.clone());
            }
            if loc.is_document_event {
                if event.document.as_deref() == Some(loc.document.as_str()) {
                    index.areas.entry(loc.document.clone()).or_insert(loc.area);
                    index.document_events.entry(loc.document.clone()).or_default().push((event, path));
                }
            } else {
                index.events.entry(event.id.clone()).or_insert((event, loc));
            }
        }
        // Merge validity depends on areas (§5.5.1).
        let areas = index.areas.clone();
        let may_merge = |doc: &str, into: &str| {
            into < doc || (areas.get(doc) == Some(&Area::Local) && areas.get(into) == Some(&Area::Shared))
        };
        for id in index.folders.keys() {
            let events: Vec<Event> =
                index.document_events.get(id).into_iter().flatten().map(|(e, _)| e.clone()).collect();
            if let Some(state) = replay::derive_document(&events, id, &may_merge) {
                index.documents.insert(id.clone(), state);
            }
        }
        // Readers ignore merges into documents they don't know (§5.5.1).
        let known: BTreeSet<String> = index.documents.keys().cloned().collect();
        for state in index.documents.values_mut() {
            if state.merged_into.as_ref().is_some_and(|m| !known.contains(m)) {
                state.merged_into = None;
            }
        }
        index
    }

    /// The canonical document of `id` (§5.5.1).
    pub fn canonical<'a>(&'a self, mut id: &'a str) -> &'a str {
        while let Some(next) = self.documents.get(id).and_then(|d| d.merged_into.as_deref()) {
            id = next;
        }
        id
    }

    /// Documents at `path`: not merged, with that current path (§5.5.1).
    pub fn documents_at(&self, path: &str) -> Vec<String> {
        self.documents
            .iter()
            .filter(|(_, d)| d.merged_into.is_none() && d.path.as_deref() == Some(path))
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// For each comment or suggestion in the workspace, the others whose
    /// `links` contain it (§2.5.8), from any document.
    fn backlinks(&self) -> &replay::Backlinks {
        self.backlinks.get_or_init(|| {
            // Only annotations that were ever linked from need deriving.
            let linking: BTreeSet<&str> = self
                .events
                .values()
                .filter(|(e, _)| e.kind == "link" || (e.kind == "create" && e.has("links")))
                .filter_map(|(e, _)| e.annotation.as_deref())
                .collect();
            let mut by_annotation: BTreeMap<&str, Vec<Event>> = BTreeMap::new();
            for (e, _) in self.events.values() {
                if let Some(a) = e.annotation.as_deref().filter(|a| linking.contains(a)) {
                    by_annotation.entry(a).or_default().push(e.clone());
                }
            }
            let states = by_annotation
                .iter()
                .filter_map(|(id, events)| Some((id.to_string(), replay::derive_annotation(events, id)?)))
                .collect();
            replay::backlinks(&states)
        })
    }

    /// Incoming links for AnnotationViews exclude deleted sources (§6.6.1).
    pub fn linked_from(&self) -> &BTreeMap<String, BTreeSet<String>> {
        &self.backlinks().visible
    }

    /// All related threads, including deleted ones (§6.6.2).
    pub fn related(&self, state: &Value) -> BTreeSet<String> {
        let mut ids = self.linked(state);
        if let Some(deleted) = state["id"].as_str().and_then(|id| self.backlinks().deleted.get(id)) {
            ids.extend(deleted.iter().cloned());
        }
        ids
    }

    /// The threads linked to annotation `state` in either direction (§2.5.8).
    pub fn linked(&self, state: &Value) -> BTreeSet<String> {
        replay::linked(state, self.linked_from())
    }

    /// Loads the annotations of the file at `path` (§5.7.1).
    pub fn load(&self, path: &str) -> Loaded {
        let at = self.documents_at(path);
        let loaded: Vec<String> =
            self.documents.keys().filter(|d| at.iter().any(|a| a == self.canonical(d))).cloned().collect();
        let events: Vec<Event> =
            self.events.values().filter(|(_, loc)| loaded.contains(&loc.document)).map(|(e, _)| e.clone()).collect();
        let annotations = events
            .iter()
            .filter(|e| e.kind == "create" && e.annotation.as_deref() == Some(e.id.as_str()))
            .map(|e| e.id.clone())
            .collect();
        let folders = loaded.iter().flat_map(|d| self.folders[d].iter().cloned()).collect();
        Loaded { at, loaded, folders, events, annotations }
    }
}

/// The result of loading one document (§5.7.1).
#[derive(Clone, Debug, Default)]
pub struct Loaded {
    /// Documents at the path (*R*).
    pub at: Vec<String>,
    /// Documents whose annotations are loaded (*S*).
    pub loaded: Vec<String>,
    /// Folders read, relative to `.annox/`, sorted.
    pub folders: BTreeSet<String>,
    /// Annotation events read.
    pub events: Vec<Event>,
    /// Ids of annotations with a `create` event, sorted.
    pub annotations: BTreeSet<String>,
}

impl Loaded {
    /// Derived state of every loaded annotation (§2.5.6), by id.
    pub fn derive(&self) -> BTreeMap<String, Value> {
        // Group once, so each annotation only replays its own events.
        let mut by_annotation: BTreeMap<&str, Vec<Event>> = BTreeMap::new();
        for e in &self.events {
            if let Some(a) = e.annotation.as_deref() {
                by_annotation.entry(a).or_default().push(e.clone());
            }
        }
        self.annotations
            .iter()
            .filter_map(|id| {
                let events = by_annotation.get(id.as_str())?;
                replay::derive_annotation(events, id).map(|v| (id.clone(), v))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_unreadable_event_files() {
        let folder = ".annox/docs/a.md~01926d3a-0100-7000-8000-000000000000";
        let ev = "01926d3a-0001-7000-8000-000000000000";
        let files = BTreeMap::from([
            (format!("{folder}/{ev}.json"), "not json".to_owned()),
            (format!("{folder}/.{ev}.json.tmp"), "{".to_owned()),
        ]);
        assert_eq!(Index::read(&files).unreadable, [format!("{folder}/{ev}.json")]);
    }

    #[test]
    fn declares_people_by_handle() {
        let root = std::env::temp_dir().join(format!("annox-people-{}", crate::new_id()));
        let ws = Workspace::init(&root).unwrap();
        ws.declare_tag("typo", None, false).unwrap();
        let ada = serde_json::json!({ "id": "mailto:ada@example.org", "name": " Ada " });
        ws.declare_person("ada", &ada, false).unwrap();
        let declared = serde_json::json!({ "id": "mailto:ada@example.org", "name": "Ada" });
        assert_eq!(ws.person("@ada"), Some(("ada".into(), declared.clone())));
        assert_eq!(ws.person("mailto:ada@example.org"), Some(("ada".into(), declared)));
        // A person has one handle: declaring them again renames them.
        ws.declare_person("lovelace", &ada, false).unwrap();
        assert_eq!(ws.people().keys().collect::<Vec<_>>(), ["lovelace"]);
        assert!(ws.declare_person("@bob", &ada, false).is_err());
        assert!(ws.declare_person("bob", &serde_json::json!({ "id": "" }), false).is_err());
        ws.declare_person("lovelace", &Value::Null, true).unwrap();
        assert!(ws.people().is_empty());
        assert!(ws.tags().contains_key("typo"), "other declarations are kept");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn classifies_folders() {
        let id = "01926d3a-0100-7000-8000-000000000000";
        let ev = "01926d3a-0001-7000-8000-000000000000";
        let loc = classify(&format!(".annox/docs/ch2/intro.md~{id}/{ev}.json")).unwrap();
        assert_eq!(loc.folder, format!("docs/ch2/intro.md~{id}"));
        assert!(!loc.is_document_event);
        let loc = classify(&format!(".annox/local/docs/a.md~{id}/document/{ev}.json")).unwrap();
        assert_eq!((loc.area, loc.is_document_event), (Area::Local, true));
        let loc = classify(&format!(".annox/synced/docs/a.md~{id}/{ev}.json")).unwrap();
        assert_eq!(
            (loc.folder.as_str(), loc.area, loc.synced),
            (format!("synced/docs/a.md~{id}").as_str(), Area::Shared, true)
        );
        assert!(classify(&format!(".annox/docs/paper.tex/{ev}.json")).is_none());
        assert!(classify(&format!(".annox/docs/paper.tex~{id}/notes.json")).is_none());
    }
}
