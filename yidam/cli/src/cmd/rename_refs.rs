//! What refers to a file that moves, other than the edges into it (#3253).
//!
//! [`super::rename::respell`] rewrites a node's edges and [`super::rename_questions`] the ids in
//! the benchmark. This is the rest: a Markdown link, a `cites:` or `references:` entry, and the
//! `class:` a node declares. Each is read with the reader the check that reports it uses, so that
//! a rename and `lint` cannot disagree about what refers to the node.
//!
//! # Whose file it is
//!
//! A file that refers to the node is [`Standing::Ours`] to edit, or it is not, and then the report
//! names the line. A *sealed* file is one that stays as it was written:
//!
//! - `.yidam/constitution/`: `lint` compares each file there with the genesis commit.
//! - the positions, resolutions and commitments under `.yidam/sangha/`: a resolution names the
//!   commit of each position it rests on, and a carried position has to be the same text.
//! - the records a command leaves ([`PAST`]): each says what was so when it ran.
//!
//! A file in a region that `.yidam/authorship.yml` declares is its generator's or its upstream's.
//! The regions yidam declares itself (the vendored prelude, an unpacked dependency) are not read.
//!
//! # Edited as text, and held to a second reading
//!
//! Each edit says the bytes it replaces. The edited text is then read again, and everything in it
//! has to say what it was to say. What does not is a refusal, and nothing is written.
//!
//! Nothing here knows that one node moves at a time: [`Moved`] holds any number of files, and
//! [`Nodes`] any number of nodes. `migrate class`, `split` and `merge` move many, and
//! [`super::migrate_refs`] puts the same parts together for them (#3461).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use yidam_core::uri::{parse_reference, Kind};
use yidam_core::yaml::Value;

use super::migrate_blocks::key_of;
use super::rename::{
    join_lines, names, relative_from, slash, split_lines, Edit, Left, Spot, Unhandled, What,
};
use super::rename_questions::scalars;
use crate::authorship::Authorship;
use crate::cmd::lint::checks::source_targets;
use crate::corpus::{normalize, resolve_target};
use crate::prose_link::prose_links;
use crate::yaml_text::{key_on, quoted, scalar_on};

/// What moves, each by its absolute path, and where each goes: files, and the directories that
/// [`Moved::with_directories`] found to move with them.
pub(crate) struct Moved {
    root: PathBuf,
    to: BTreeMap<PathBuf, PathBuf>,
}

impl Moved {
    pub(crate) fn new(root: &Path, files: impl IntoIterator<Item = (PathBuf, PathBuf)>) -> Self {
        let files = files.into_iter();
        Self {
            root: normalize(root),
            to: files.map(|(a, b)| (normalize(&a), normalize(&b))).collect(),
        }
    }

    /// Follow each directory below `base` that moves whole: every file in it moves, all of them keep
    /// their place in it, and nothing is at its new name yet. A link to one still means the same
    /// files there.
    ///
    /// Gives the ones that are left empty and did not move whole, as where a merge puts the nodes
    /// of two classes in one directory. A link to one has nothing left to mean.
    pub(crate) fn with_directories(mut self, base: &Path) -> (Self, BTreeSet<PathBuf>) {
        let base = normalize(base);
        let mut each: BTreeMap<PathBuf, (usize, BTreeSet<Option<PathBuf>>)> = BTreeMap::new();
        for (from, to) in &self.to {
            let above = from.ancestors().zip(to.ancestors()).skip(1);
            for (dir, new) in above.take_while(|(d, _)| *d != base && d.starts_with(&base)) {
                let kept = from.strip_prefix(dir).ok() == to.strip_prefix(new).ok();
                let (files, goes) = each.entry(dir.to_path_buf()).or_default();
                *files += 1;
                goes.insert(kept.then(|| new.to_path_buf()));
            }
        }
        let mut gone = BTreeSet::new();
        for (dir, (files, goes)) in each {
            if crate::walk::count_files(&dir) != files {
                continue;
            }
            let goes: Vec<_> = goes.into_iter().collect();
            match &goes[..] {
                [Some(new)] if !new.exists() => {
                    self.to.insert(dir, new.clone());
                }
                _ => {
                    gone.insert(dir);
                }
            }
        }
        (self, gone)
    }

    /// The directories that move whole.
    pub(crate) fn directories(&self) -> impl Iterator<Item = &PathBuf> {
        self.to.keys().filter(|p| p.is_dir())
    }

    pub(crate) fn moves(&self, path: &Path) -> bool {
        self.to.contains_key(&normalize(path))
    }

    /// Where the file at `path` is once the command finishes.
    fn after<'a>(&'a self, path: &'a Path) -> &'a Path {
        self.to.get(path).map_or(path, PathBuf::as_path)
    }

    fn rel(&self, path: &Path) -> String {
        slash(path.strip_prefix(&self.root).unwrap_or(path))
    }
}

/// The nodes that move, by id, and how an entry that names one names it afterwards.
pub(crate) struct Nodes {
    to: BTreeMap<String, String>,
    /// The short id of each that has one no other node has.
    short: BTreeMap<String, String>,
}

impl Nodes {
    /// `to` holds each old id and its new one, and `all` every id in the corpus as it is, all of
    /// them without `.yml`.
    pub(crate) fn new(to: BTreeMap<String, String>, all: impl IntoIterator<Item = String>) -> Self {
        // A `references:` entry has room for two segments, and names a node in a directory below
        // its class by its last two. Where another node has them too, it is not this one's to
        // answer.
        let mut short: BTreeMap<String, String> = BTreeMap::new();
        for (old, new) in &to {
            short.insert(self::short(old).to_string(), self::short(new).to_string());
        }
        let mut held = BTreeSet::new();
        for id in all {
            let id = self::short(&id);
            if short.contains_key(id) && !held.insert(id.to_string()) {
                short.remove(id);
            }
        }
        Self { to, short }
    }

    /// What a `cites:` entry that names `id` names now.
    pub(crate) fn cited(&self, id: &str) -> Option<String> {
        self.to.get(id).cloned()
    }

    /// What a `references:` entry that names `id` names now. None where the name still holds, as a
    /// short one does for a node that keeps its directory and its file name.
    pub(crate) fn referred(&self, id: &str) -> Option<String> {
        let whole = self.to.get(id).map(|new| short(new).to_string());
        let new = whole.or_else(|| self.short.get(id).cloned());
        new.filter(|new| new != id)
    }
}

/// Whether a command may edit a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Standing {
    Ours,
    Sealed,
    /// In a region this repository declares, and why it is not ours.
    Region(String),
}

/// A file that may refer to a node.
pub(crate) struct Source {
    /// Repository-relative, at the name it has now.
    pub rel: String,
    pub path: PathBuf,
    pub standing: Standing,
    /// Whether a name in its words counts, or only a link: code names paths for other reasons.
    pub words: bool,
}

/// The directories under `.yidam/` that hold records of commands that have finished. Each says
/// what was so when it ran, so a name in one is not a reference to follow. A link in one is a link,
/// and `lint` reads it, so it is named.
const PAST: [&str; 4] = [
    ".yidam/loop/",
    ".yidam/migrations/",
    ".yidam/phases/",
    ".yidam/runs/",
];

/// Whether the file stays as it was written. The reasons are at the top.
pub(crate) fn sealed(rel: &str) -> bool {
    if past(rel) {
        return true;
    }
    if rel
        .strip_prefix(super::lint::articles::DIR)
        .is_some_and(|r| r.starts_with('/'))
    {
        return true;
    }
    rel.strip_prefix(".yidam/sangha/")
        .and_then(|r| r.split_once('/'))
        .is_some_and(|(dir, name)| {
            matches!(dir, "positions" | "resolutions" | "commitments") && name != "README.md"
        })
}

fn past(rel: &str) -> bool {
    PAST.iter().any(|dir| rel.starts_with(dir))
}

/// Every file that may refer to a node: what `broken-prose-link` walks, what `broken-object-link`
/// reads, and every other Markdown file git tracks, the README at the root among them.
pub(crate) fn sources(root: &Path) -> Vec<Source> {
    let authorship = Authorship::load_or_default(root);
    let mut words = BTreeSet::new();
    for dir in [".yidam", "docs"] {
        for path in crate::walk::walk_linkable_files(&root.join(dir)) {
            words.insert(slash(path.strip_prefix(root).unwrap_or(&path)));
        }
    }
    let below = crate::git::prefix(root);
    for rel in crate::tracked::list(root).unwrap_or_default() {
        if let Some(rel) = rel.strip_prefix(&below).filter(|r| r.ends_with(".md")) {
            words.insert(rel.to_string());
        }
    }
    words.insert("README.md".to_string());
    let config = crate::config::Config::at(root);
    let registers = crate::kuten::Registers::of_globs(config.lenient().object.paths.clone());
    let links = match crate::coupling::applies(root, &registers) {
        true => crate::coupling::object_files(root, &registers, &authorship),
        false => vec![],
    };
    let links: Vec<String> = links.into_iter().filter(|l| !words.contains(l)).collect();
    let all = words.into_iter().map(|rel| {
        let words = !past(&rel);
        (rel, words)
    });
    all.chain(links.into_iter().map(|rel| (rel, false)))
        .filter_map(|(rel, words)| {
            let standing = match authorship.covering(&rel) {
                // Ours in any region. A corpus can declare that `lint --bless` generates it, and
                // that is yidam.
                _ if rel == super::rename_baseline::FILE => Standing::Ours,
                Some(r) if r.builtin || !r.kind.reportable() => return None,
                Some(r) => Standing::Region(r.explain()),
                None if sealed(&rel) => Standing::Sealed,
                None => Standing::Ours,
            };
            let path = root.join(&rel);
            // Not a symbolic link: what it points at is read under its own name.
            let plain = std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file());
            plain.then_some(Source {
                rel,
                path,
                standing,
                words,
            })
        })
        .collect()
}

/// `written` names the file at `old`. What names `new` from the file at `owner`, in the author's
/// spelling where that still can: only the end of the path that changed is replaced.
pub(crate) fn spelled(written: &str, owner: &Path, old: &Path, new: &Path) -> String {
    let (was, now) = (slash(old), slash(new));
    // A link to a directory may end in a `/`, and keeps it.
    let (body, slashed) = match written.strip_suffix('/') {
        Some(body) => (body, "/"),
        None => (written, ""),
    };
    let same = was
        .split('/')
        .zip(now.split('/'))
        .take_while(|(a, b)| a == b)
        .count();
    let tail = |path: &str| path.split('/').skip(same).collect::<Vec<_>>().join("/");
    let (from, to) = (tail(&was), tail(&now));
    if !from.is_empty() {
        let head = body.strip_suffix(from.as_str());
        if let Some(head) = head.filter(|h| h.is_empty() || h.ends_with('/')) {
            let kept = format!("{head}{to}{slashed}");
            if resolve_target(owner, &kept) == new {
                return kept;
            }
        }
    }
    format!("{}{slashed}", relative_from(&slash(owner), &now))
}

/// A moved node's `source:` or `of:`, where it is a path and the move breaks it. One that is the
/// name of a catalog entry means the same from anywhere.
pub(crate) fn source_path(root: &Path, file: (&Path, &Path), written: &str) -> Option<String> {
    let (here, owner) = file;
    let lands = resolve_target(here, written);
    if resolve_target(owner, written) == lands || !lands.is_file() {
        return None;
    }
    let dir = here.parent().unwrap_or(root);
    let [by_name, _] = source_targets(dir, &root.join(".yidam/catalog"), written);
    (!by_name.is_file()).then(|| relative_from(&slash(owner), &slash(&lands)))
}

/// An id as a `references:` entry has room for it: its last two segments.
pub(crate) fn short(id: &str) -> &str {
    let mut slashes = id.rmatch_indices('/').map(|(at, _)| at);
    slashes.nth(1).map_or(id, |at| &id[at + 1..])
}

/// What one file's references become: the edits, and a refusal for each that cannot be made.
pub(crate) type Edits = (Vec<Edit>, Vec<String>);

/// The Markdown links in the file at `path` that a move breaks: each that lands on a file that
/// moves, and, where the file itself moves, each that no longer lands where it did.
///
/// A link in a code span or a fence is an example, and [`prose_links`] does not read it. One in a
/// REGEN block is read: the block's command writes the same link when it next runs, and until
/// then the page would have a broken one.
fn links(moved: &Moved, path: &Path, text: &str) -> Edits {
    let here = normalize(path);
    let owner = moved.after(&here);
    let (rel, file) = (moved.rel(&here), moved.rel(owner));
    let dir = |p: &Path| p.parent().unwrap_or(&moved.root).to_path_buf();
    let moves = owner != here;
    let mut edits = vec![];
    let mut want = vec![];
    for link in prose_links(&rel, &dir(&here), text) {
        let landed = normalize(&link.resolved);
        // A `\` is a separator, as it is in a `target:` (#1951).
        let landed = match moved.to.contains_key(&landed) {
            true => landed,
            false => match resolve_target(&here, &link.target) {
                there if moved.to.contains_key(&there) => there,
                _ => landed,
            },
        };
        let lands = moved.after(&landed);
        let stays = normalize(&dir(owner).join(&link.target)) == lands;
        // A link that was broken before the move is not the move's to mend.
        if stays || (lands == landed && !(moves && landed.exists())) {
            want.push(None);
            continue;
        }
        want.push(Some(lands.to_path_buf()));
        edits.push(Edit {
            file: file.clone(),
            line: link.line,
            to: spelled(&link.target, owner, &landed, lands),
            from: link.target,
            place: Spot {
                at: Some(link.path),
                what: What::Prose,
            },
        });
    }
    if edits.is_empty() {
        return (edits, vec![]);
    }

    let (edited, _) = put(text, &edits.iter().collect::<Vec<_>>());
    let after = prose_links(&file, &dir(owner), &edited);
    let yaml = |t: &str| yidam_core::yaml::from_str::<Value>(t).is_ok();
    let reads =
        after.len() == want.len() && (!rel.ends_with(".yml") || !yaml(text) || yaml(&edited));
    let lands =
        |i: usize, to: &PathBuf| after.get(i).is_some_and(|l| normalize(&l.resolved) == *to);
    let refused = want
        .iter()
        .enumerate()
        .filter_map(|(i, to)| Some((i, to.as_ref()?)))
        .zip(&edits)
        .filter(|((i, to), _)| !reads || !lands(*i, to))
        .map(|(_, e)| {
            format!(
                "{rel}:{}: the link to `{}` would not land written as `{}` — \
                 choose a name a link can hold, or write the link in another form, and run this \
                 again",
                e.line, e.from, e.to
            )
        })
        .collect();
    (edits, refused)
}

/// A file that may refer to what moves, and what the move does to it.
pub(crate) struct Page {
    pub source: Source,
    pub text: String,
    /// Each reference that changes, whoever's the file is. Only the caller that reads
    /// [`Source::standing`] may make them.
    pub edits: Vec<Edit>,
    pub refused: Vec<String>,
}

/// Every Markdown link in `pages` that the move breaks, respelled, and every `cites:` span that
/// quotes one. `named` gives the name the edits to the file at a path are reported under.
pub(crate) fn follow(
    moved: &Moved,
    pages: impl IntoIterator<Item = (Source, String)>,
    named: &dyn Fn(&str) -> String,
) -> Vec<Page> {
    let mut pages: Vec<Page> = pages
        .into_iter()
        .map(|(source, text)| {
            let (mut edits, refused) = links(moved, &source.path, &text);
            for e in &mut edits {
                e.file = named(&source.rel);
            }
            Page {
                source,
                text,
                edits,
                refused,
            }
        })
        .collect();
    // What a `cites:` span quotes has to change as the text it is quoted from did.
    let ours = pages
        .iter()
        .filter(|page| page.source.standing == Standing::Ours && !page.edits.is_empty())
        .map(|page| {
            let made = page.edits.iter().map(|e| (e.from.clone(), e.to.clone()));
            (page.source.rel.clone(), made.collect())
        });
    let respelled: Respelled = ours.collect();
    for page in &mut pages {
        let file = named(&page.source.rel);
        requote(
            &respelled,
            (&file, &page.source),
            &page.text,
            &mut page.edits,
        );
    }
    pages
}

/// The lines of a page whose Markdown link lands on one of `gone`, which nothing takes the place
/// of. Each once.
pub(crate) fn landing(source: &Source, text: &str, gone: &BTreeSet<PathBuf>) -> BTreeSet<usize> {
    if gone.is_empty() {
        return BTreeSet::new();
    }
    let here = normalize(&source.path);
    let dir = here.parent().unwrap_or(&here);
    let links = prose_links(&source.rel, dir, text).into_iter();
    links
        .filter(|l| {
            gone.contains(&normalize(&l.resolved))
                || gone.contains(&resolve_target(&here, &l.target))
        })
        .map(|l| l.line)
        .collect()
}

/// `edits` made to `text`, each at the bytes it names, and the edits that could not be placed:
/// the line is gone, or those bytes are not what the plan read there.
///
/// From the end of each line back, so that no edit moves the place of another.
pub(crate) fn put<'a>(text: &str, edits: &[&'a Edit]) -> (String, Vec<&'a Edit>) {
    let mut lines = split_lines(text);
    let mut placed = vec![];
    let mut missed = vec![];
    for &e in edits {
        let line = e.line.checked_sub(1).and_then(|i| lines.get(i));
        let held = line
            .zip(e.place.at)
            .filter(|((line, _), (start, end))| line.get(*start..*end) == Some(e.from.as_str()));
        match held {
            Some((_, at)) => placed.push((e.line - 1, at, e)),
            None => missed.push(e),
        }
    }
    placed.sort_by_key(|(line, at, _)| std::cmp::Reverse((*line, *at)));
    for (line, (start, end), e) in placed {
        lines[line].0.replace_range(start..end, &e.to);
    }
    (join_lines(&lines), missed)
}

/// A list of entries at the top of a node, and how one names what it refers to.
struct List<'a> {
    key: &'static str,
    /// The keys whose scalar is the name.
    under: &'static [&'static str],
    what: What,
    /// The name an entry holds.
    read: &'a dyn Fn(&Value) -> Option<&str>,
    /// What an entry's name becomes, where the entry names what moves.
    to: &'a dyn Fn(&Value) -> Option<String>,
}

/// A node's `cites:` entries that name a node of this corpus, each respelled by `renamed`, which
/// takes and gives an id without its `.yml`.
///
/// An entry with a `package:` names a node of another corpus, whose id may be the same.
pub(crate) fn cites(
    (file, on_disk): (&str, &str),
    text: &str,
    renamed: &dyn Fn(&str) -> Option<String>,
) -> Edits {
    fn read(entry: &Value) -> Option<&str> {
        entry.get("node").and_then(Value::as_str)
    }
    entries(
        (file, on_disk),
        text,
        &List {
            key: "cites",
            under: &["node"],
            what: What::Cite,
            read: &read,
            to: &|entry| {
                let cited: crate::parse::ExternalCitation =
                    yidam_core::yaml::from_value(entry.clone()).ok()?;
                if !super::lint::local_citations::is_local(&cited) {
                    return None;
                }
                let written = read(entry)?;
                let id = crate::citation::local::key_of(written);
                let at = written.rfind(&id)?;
                let (before, after) = (&written[..at], &written[at + id.len()..]);
                Some(format!("{before}{}{after}", renamed(&id)?))
            },
        },
    )
}

/// The links each file respells, as they were and as they are now.
type Respelled = BTreeMap<String, Vec<(String, String)>>;

/// The links a local `cites:` entry quotes in its `span:`, respelled as the node it cites now has
/// them, and added to `edits`.
///
/// `local-citation-span-drift` compares a span with the text of the cited node, and a move into
/// another class respells the moved node's own links.
fn requote(
    respelled: &Respelled,
    (file, source): (&str, &Source),
    text: &str,
    edits: &mut Vec<Edit>,
) {
    if respelled.is_empty() || !source.rel.ends_with(".yml") || !text.contains("cites:") {
        return;
    }
    let cites = block(&crate::findings::mask(text), "cites");
    let indent = |l: &str| l.len() - l.trim_start().len();
    let item = |l: &str| l.trim_start().starts_with("- ").then(|| indent(l));
    let Some(depth) = cites.lines().find_map(item) else {
        return;
    };
    let starts: Vec<usize> = (1..)
        .zip(cites.lines())
        .filter(|(_, l)| item(l) == Some(depth))
        .map(|(n, _)| n)
        .collect();
    let parsed = yidam_core::yaml::from_str::<Value>(text).unwrap_or(Value::Null);
    let entries = parsed.get("cites").and_then(Value::as_sequence);
    let Some(entries) = entries.filter(|e| e.len() == starts.len()) else {
        return;
    };
    let dir = source.path.parent().unwrap_or(&source.path);
    for link in prose_links(&source.rel, dir, text) {
        let at = starts.partition_point(|n| *n <= link.line);
        let inside = at > 0
            && cites
                .lines()
                .nth(link.line - 1)
                .is_some_and(|l| !l.is_empty());
        let Some(entry) = entries.get(at.wrapping_sub(1)).filter(|_| inside) else {
            continue;
        };
        let text_of = |key: &str| entry.get(key).and_then(Value::as_str).unwrap_or_default();
        if entry.get("package").is_some_and(|p| !p.is_null())
            || !text_of("span").contains(&link.target)
            || edits
                .iter()
                .any(|e| (e.line, e.place.at) == (link.line, Some(link.path)))
        {
            continue;
        }
        let id = crate::citation::local::key_of(text_of("node"));
        let now = respelled
            .get(&format!(".yidam/corpus/{id}.yml"))
            .and_then(|made| made.iter().find(|(was, _)| *was == link.target));
        if let Some((_, now)) = now {
            edits.push(Edit {
                file: file.to_string(),
                line: link.line,
                from: link.target,
                to: now.clone(),
                place: Spot {
                    at: Some(link.path),
                    what: What::Prose,
                },
            });
        }
    }
}

/// The places in `text` where a `cites:` entry names a node of another corpus, each with its line.
/// Its id may be the one that moves here, and it is not that node.
fn cited_elsewhere(text: &str) -> Vec<(usize, (usize, usize))> {
    if !text.contains("package:") {
        return vec![];
    }
    let parsed = yidam_core::yaml::from_str::<Value>(text).unwrap_or(Value::Null);
    let entries = parsed.get("cites").and_then(Value::as_sequence);
    let named: Vec<&Value> = entries
        .into_iter()
        .flatten()
        .filter(|e| e.get("node").is_some_and(Value::is_string))
        .collect();
    let spans = scalars(&block(&crate::findings::mask(text), "cites"), &["node"]);
    if spans.len() != named.len() {
        return vec![];
    }
    let foreign = |entry: &Value| entry.get("package").is_some_and(|p| !p.is_null());
    spans
        .iter()
        .zip(named)
        .filter(|(_, entry)| foreign(entry))
        .map(|(span, _)| (span.line, (span.start, span.end)))
        .collect()
}

/// A node's `references:` entries of one kind, each respelled by `renamed`, which takes and gives
/// the path an entry names.
///
/// An entry that names another corpus is not ours, and one that pins a revision says what was
/// there at that revision, which is still so. A fragment stays.
pub(crate) fn references(
    (file, on_disk): (&str, &str),
    text: &str,
    kind: Kind,
    renamed: &dyn Fn(&str) -> Option<String>,
) -> Edits {
    entries(
        (file, on_disk),
        text,
        &List {
            key: "references",
            under: &["references"],
            what: What::Reference,
            read: &|entry| entry.as_str(),
            to: &|entry| {
                let written = entry.as_str()?;
                let named = parse_reference(written)
                    .filter(|r| r.kind == kind && r.corpus.is_none() && r.rev.is_none())?;
                let to = renamed(&named.path)?;
                let head = written.split('#').next().unwrap_or(written);
                let at = head.rfind(&named.path)?;
                let after = &written[at + named.path.len()..];
                Some(format!("{}{to}{after}", &written[..at]))
            },
        },
    )
}

/// The lines of `text` in the block its top-level `key` opens, and every other line empty, so that
/// a place on a line is a place in the file.
fn block(text: &str, key: &str) -> String {
    let mut inside = false;
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let top = !line.starts_with([' ', '\t', '-', '#']);
        if let Some(opened) = key_of(line).filter(|_| top) {
            inside = opened == key;
        }
        if inside {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// One list's entries respelled, found in the text and held to the parse.
fn entries((file, on_disk): (&str, &str), text: &str, list: &List) -> Edits {
    let held = |t: &str| -> Vec<Value> {
        let parsed = yidam_core::yaml::from_str::<Value>(t).unwrap_or(Value::Null);
        let held = parsed.get(list.key).and_then(Value::as_sequence);
        held.cloned().unwrap_or_default()
    };
    let was = held(text);
    let want: Vec<Option<String>> = was.iter().map(|e| (list.to)(e)).collect();
    if want.iter().all(Option::is_none) {
        return (vec![], vec![]);
    }
    let found = block(&crate::findings::mask(text), list.key);
    let spans = scalars(&found, list.under);
    // One scalar for each entry that has one, in order, or the scan read the block another way.
    let named: Vec<(&Value, &Option<String>)> = was
        .iter()
        .zip(&want)
        .filter(|(e, _)| (list.read)(e).is_some())
        .collect();
    let mut edits = vec![];
    if spans.len() == named.len() {
        for (span, (entry, to)) in spans.iter().zip(named) {
            let Some(to) = to.as_ref().filter(|_| (list.read)(entry) == Some(&span.id)) else {
                continue;
            };
            edits.push(Edit {
                file: file.to_string(),
                line: span.line,
                from: span.id.clone(),
                to: to.clone(),
                place: Spot {
                    at: Some((span.start, span.end)),
                    what: list.what,
                },
            });
        }
    }
    let (edited, _) = put(text, &edits.iter().collect::<Vec<_>>());
    let now = held(&edited);
    let mut refused = vec![];
    for (i, (entry, to)) in was.iter().zip(&want).enumerate() {
        let got = now.get(i);
        let right = match to {
            Some(to) => got.and_then(|e| (list.read)(e)) == Some(to),
            None => got == Some(entry),
        };
        if right {
            continue;
        }
        let word = (list.read)(entry).unwrap_or_default();
        let taken = |n: usize| edits.iter().any(|e| e.line == n);
        let line = (1..)
            .zip(found.lines())
            .find(|(n, l)| names(l, word) && !taken(*n));
        let at = line.map_or_else(|| on_disk.to_string(), |(n, _)| format!("{on_disk}:{n}"));
        refused.push(format!(
            "{at}: the `{}:` entry naming `{word}` is written in a form this cannot rewrite — \
             write the name whole on one line of its own, and run this again",
            list.key
        ));
    }
    (edits, refused)
}

/// A key at the top of a file, and how to read it back.
pub(crate) struct Key<'a> {
    pub key: &'static str,
    /// The lines that may hold it, counted from 0.
    pub within: std::ops::Range<usize>,
    pub what: What,
    /// The key's value in a whole text.
    pub read: &'a dyn Fn(&str) -> Option<String>,
}

/// A top-level key whose value is `from` set to `new`.
///
/// The quotes and the comment stay. A plain value that would read as something other than a
/// string, `2024` for one, gets quotes.
pub(crate) fn header(
    (file, on_disk): (&str, &str),
    text: &str,
    key: &Key,
    (from, new): (&str, &str),
) -> Result<Edit, String> {
    let line = text.lines().enumerate().find_map(|(i, line)| {
        let here = key.within.contains(&i) && key_of(line) == Some(key.key);
        let (start, end, value) = scalar_on(line, key.key).filter(|_| here)?;
        (value == from).then_some((i + 1, (start, end)))
    });
    let edit = |to: String| {
        let (line, at) = line?;
        let edit = Edit {
            file: file.to_string(),
            line,
            from: from.to_string(),
            to,
            place: Spot {
                at: Some(at),
                what: key.what,
            },
        };
        let (edited, _) = put(text, &[&edit]);
        ((key.read)(&edited).as_deref() == Some(new)).then_some(edit)
    };
    edit(new.to_string())
        .or_else(|| edit(quoted(new)))
        .ok_or_else(|| {
            format!(
                "{on_disk}: `{}: {from}` is written in a form this cannot rewrite — write it on \
                 one line of its own, and run this again",
                key.key
            )
        })
}

/// What a file that moves is called in words: its name with its extension, or its id.
pub(crate) struct Called<'a> {
    /// Repository-relative, as it was.
    pub rel: &'a str,
    /// And as it is now.
    pub now: &'a str,
    /// The directory an id is relative to: `.yidam/corpus` or `.yidam`.
    pub base: &'a str,
}

/// The lines of the file at `path` that name the one that moved, other than where an edit already
/// takes the name. 1-based, each once.
///
/// It is named by its file name, alone or at the end of a path that can be its own, or by its id.
/// A name is whole: `other-low-flow.yml` does not name `low-flow.yml`. A path into another
/// directory, a URL, a name in another corpus, and a path at a commit name something else. So
/// does a name alone where a file of that name is beside the one that holds it. A name that the
/// move did not change still holds: `low-flow.yml`, for a node that only changed its class.
pub(crate) fn mentions(
    root: &Path,
    called: &Called,
    source: &Source,
    text: &str,
    edits: &[&Edit],
) -> Vec<usize> {
    let file = called.rel.rsplit('/').next().unwrap_or(called.rel);
    let ext = file.rfind('.').map_or("", |dot| &file[dot..]);
    let id = called.rel.strip_prefix(called.base).unwrap_or(called.rel);
    let id = id.trim_start_matches('/');
    let id = id.strip_suffix(ext).unwrap_or(id);
    let elsewhere = match source.rel.ends_with(".yml") {
        true => cited_elsewhere(text),
        false => vec![],
    };
    let taken = |line: usize, at: (usize, usize)| {
        edited(edits, line, at) || elsewhere.iter().any(|(n, to)| *n == line && over(*to, at))
    };
    let mut out = vec![];
    for (n, line) in (1..).zip(words(source, text).lines()) {
        let named = [(file, ""), (id, ext)].into_iter().any(|(word, ext)| {
            line.match_indices(word).any(|(at, _)| {
                let end = at + word.len();
                let start = path_start(line, at);
                ends_there(&line[end..], ext.is_empty())
                    && !taken(n, (at, end))
                    && names_it(root, called, source, &line[start..at], word, ext)
            })
        });
        if named {
            out.push(n);
        }
    }
    out
}

/// The lines of a page that name the directory at `dir`, repository-relative, or a path in it
/// where no file stays, and that no edit takes. The whole path, since the last part of one is a
/// word: a class is called `gage`.
pub(crate) fn directory_mentions(
    moved: &Moved,
    dir: &str,
    source: &Source,
    text: &str,
    edits: &[&Edit],
) -> Vec<usize> {
    let stays = |path: &Path| path.is_file() && !moved.moves(path);
    let names = |n: usize, line: &str, at: usize| {
        let end = at + dir.len();
        let rest = &line[end..];
        let before = crate::paths::slash_str(&line[path_start(line, at)..at]);
        let whole = before.is_empty() || before.ends_with(['/', ':']);
        let below = rest.starts_with('/');
        let part = |c: &char| c.is_alphanumeric() || "/._-".contains(*c);
        let path: String = rest.chars().take_while(part).collect();
        let path = format!("{dir}{}", path.trim_end_matches('.'));
        whole
            && (below || ends_there(rest, false))
            && !before_elsewhere(&before)
            && !edited(edits, n, (at, end))
            && !stays(&moved.root.join(path))
    };
    (1..)
        .zip(words(source, text).lines())
        .filter(|(n, line)| line.match_indices(dir).any(|(at, _)| names(*n, line, at)))
        .map(|(n, _)| n)
        .collect()
}

/// A page's text with what is not its author's words blanked, every line kept: a generated block,
/// which its command writes again, and `moved-from:`, whose line is there to say where a node was.
fn words(source: &Source, text: &str) -> String {
    if source.rel.ends_with(".md") {
        return crate::regen::blank_blocks(text);
    }
    let yaml = source.rel.ends_with(".yml");
    let held = |line: &str| !(yaml && key_on(line, "moved-from").is_some());
    let lines = text.lines().map(|l| if held(l) { l } else { "" });
    lines.collect::<Vec<_>>().join("\n")
}

fn over((start, end): (usize, usize), at: (usize, usize)) -> bool {
    start < at.1 && at.0 < end
}

/// Whether an edit takes any of the bytes at `at` on a line.
fn edited(edits: &[&Edit], line: usize, at: (usize, usize)) -> bool {
    let takes = |e: &&Edit| e.line == line && e.place.at.is_some_and(|to| over(to, at));
    edits.iter().any(takes)
}

/// Whether a path as somebody writes one can hold `c`.
pub(super) fn in_a_path(c: char) -> bool {
    c.is_alphanumeric() || "/._-:~@%+#&$\\^".contains(c)
}

/// Where the path that ends at `at` starts.
fn path_start(line: &str, at: usize) -> usize {
    line[..at]
        .char_indices()
        .rev()
        .take_while(|(_, c)| in_a_path(*c))
        .last()
        .map_or(at, |(i, _)| i)
}

/// Whether a name ends where `rest` starts. An id with no extension goes on past a `-`, as a file
/// name with one does not, and a `@` pins either to a revision.
fn ends_there(rest: &str, whole: bool) -> bool {
    let mut chars = rest.chars();
    match chars.next() {
        None => true,
        Some('.') => !chars.next().is_some_and(char::is_alphanumeric),
        Some('-') => whole,
        Some(c) => !(c.is_alphanumeric() || matches!(c, '_' | '/' | '@')),
    }
}

/// Whether what comes before a path puts it in another place: a URL, another corpus, or a commit.
fn before_elsewhere(before: &str) -> bool {
    if before.contains("://") || before.contains("::") {
        return true;
    }
    before.rsplit_once(':').is_some_and(|(rev, _)| {
        let hex = rev.len() >= 7 && rev.chars().all(|c| c.is_ascii_hexdigit());
        hex || rev.contains(['^', '~']) || rev == "HEAD"
    })
}

/// Whether `before` and then `word` is a way to write the file as it was, and not as it is now.
fn names_it(
    root: &Path,
    called: &Called,
    source: &Source,
    before: &str,
    word: &str,
    ext: &str,
) -> bool {
    let before = crate::paths::slash_str(before);
    if before_elsewhere(&before) {
        return false;
    }
    let path = before.rsplit_once(':').map_or(&*before, |(_, path)| path);
    // A name's own first half: `other-` before `low-flow.yml`.
    if !path.is_empty() && !path.ends_with('/') {
        return false;
    }
    let path = path.strip_prefix("node/").unwrap_or(path);
    let written = format!("{path}{word}{ext}");
    let mut tail = written.trim_start_matches('/');
    while let Some(rest) = tail.strip_prefix("./").or_else(|| tail.strip_prefix("../")) {
        tail = rest;
    }
    let ends =
        |rel: &str| rel == tail || rel.strip_suffix(tail).is_some_and(|dir| dir.ends_with('/'));
    if ends(called.now) {
        return false;
    }
    let there = resolve_target(&source.path, &written);
    there == normalize(&root.join(called.rel)) || (!there.exists() && ends(called.rel))
}

/// A line that names what moved and was not edited, for the report.
pub(crate) fn left(file: &str, line: usize, text: &str, standing: &Standing) -> Unhandled {
    let words = text.lines().nth(line - 1).unwrap_or_default().trim();
    Unhandled {
        file: file.to_string(),
        line,
        text: words.to_string(),
        why: match standing {
            Standing::Ours => Left::Mention,
            Standing::Sealed => Left::Sealed,
            Standing::Region(_) => Left::Region,
        },
    }
}

/// What a report prints for the lines it left, each list under why it was. A bench set's are not
/// here: [`super::rename_questions`] prints those.
pub(crate) fn render_left(left: &[&Unhandled]) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for (why, heading) in [
        (
            Left::Mention,
            "prose reference(s) NOT rewritten — check these by hand:",
        ),
        (
            Left::Gone,
            "reference(s) NOT rewritten, to a class file or a directory that is gone — decide what \
             each one names now:",
        ),
        (
            Left::Sealed,
            "reference(s) NOT rewritten, in a record that stays as it was written:",
        ),
        (
            Left::Region,
            "reference(s) NOT rewritten, in a region `.yidam/authorship.yml` says is not yours:",
        ),
        (
            Left::Class,
            "finding(s) the new class makes, NOT fixed — `yidam lint` will report them:",
        ),
    ] {
        let under: Vec<_> = left.iter().filter(|u| u.why == why).collect();
        if !under.is_empty() {
            let _ = writeln!(out, "\n{} {heading}", under.len());
        }
        for u in under {
            let _ = writeln!(out, "  {}:{}  {}", u.file, u.line, u.text);
        }
    }
    out
}
