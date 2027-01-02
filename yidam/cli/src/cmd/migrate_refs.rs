//! What `migrate class`, `split` and `merge` do to the references that are not edges (#3461).
//!
//! Each moves nodes, and each operation's own plan respells the edges at them. This is the rest,
//! read off that plan: a Markdown link, a `cites:` entry and a `references:` entry. The readers,
//! and whose file each is to edit, are [`super::rename_refs`]'s, so that a migration and a rename
//! follow the same references.
//!
//! # Two kinds of plan
//!
//! A class rename is a list of line edits, made to the files as they are. A split and a merge hold
//! each file's whole new text, and a line may have moved in it. So what is read here is the text
//! the plan leaves a file with, where it has one, and the edits are made to that.
//!
//! # The lint baseline
//!
//! Its entries follow too, last of all, since they quote what the rest of the plan changes. See
//! [`super::rename_baseline`]. What a migration adds to that is a class file, whose lines a split
//! and a merge can move.
//!
//! # A class that is gone
//!
//! A merge deletes a class file, and empties its directory into another that holds other nodes. A
//! link to either one says something about a class that no longer exists, so it is named in the
//! report and not pointed at the other class.

use std::collections::{BTreeMap, BTreeSet};

use super::migrate::{moved_nodes, rel, without_own_name, MigrateReport};
use super::migrate_op::{Kind, Migration, Site};
use super::migrate_restructure::FileChange;
use super::rename::{Edit, Left, Unhandled};
use super::rename_baseline;
use super::rename_questions::{Outcome, GOALS};
use super::rename_refs::{self as refs, Called, Page, Source, Standing};
use crate::corpus::normalize;
use crate::walk::walk_corpus_instances;

/// Follow every node this moves into the references that are not edges, and name what still holds
/// an old path.
pub(super) fn plan(at: Site<'_>, op: &dyn Migration<'_>, report: &mut MigrateReport) {
    // A merge of a class with no instances moves nothing, and its file still goes.
    let concerned = !report.moves.is_empty() || report.operation == Kind::Merge;
    if !concerned || !report.blocked.is_empty() {
        return;
    }
    let Site { root, corpus } = at;
    let moves: BTreeMap<String, String> = report
        .moves
        .iter()
        .map(|m| (m.from.clone(), m.to.clone()))
        .collect();
    let files = moves.iter().map(|(a, b)| (root.join(a), root.join(b)));
    let (moved, mut gone) = refs::Moved::new(root, files).with_directories(corpus);
    let deleted = |c: &&FileChange| c.now.is_none() && !moves.contains_key(&c.file);
    gone.extend(
        report
            .changes
            .iter()
            .filter(deleted)
            .map(|c| normalize(&root.join(&c.file))),
    );
    let instances: BTreeSet<String> = walk_corpus_instances(corpus)
        .iter()
        .map(|path| rel(root, path))
        .collect();
    let ids = instances.iter().map(|file| node_id(file));
    let nodes = refs::Nodes::new(moved_nodes(report), ids);
    let named = Named::new(root, report, &moves, &moved, &gone);

    // Every edit is reported under the name its file has now, as the operation's own are.
    let mut pages = refs::follow(
        &moved,
        pages(at, report, &moves, &instances),
        &str::to_string,
    );
    // Last, since its words quote what the migration changes in every other file.
    pages.sort_by_key(|page| page.source.rel == rename_baseline::FILE);
    let mut refused = vec![];
    for mut page in pages {
        let file = page.source.rel.clone();
        if instances.contains(&file) {
            let files = (file.as_str(), file.as_str());
            for (edits, why) in [
                refs::cites(files, &page.text, &|id| nodes.cited(id)),
                refs::references(files, &page.text, yidam_core::uri::Kind::Node, &|id| {
                    nodes.referred(id)
                }),
            ] {
                page.edits.extend(edits);
                page.refused.extend(why);
            }
        }
        let ours = page.source.standing == Standing::Ours;
        if ours && file == rename_baseline::FILE {
            match baseline(at, op, &moves, report) {
                Outcome::Untouched => {}
                Outcome::Unreadable(left) => report.unhandled.push(left),
                Outcome::Edited { edits, .. } => page.edits.extend(edits),
                Outcome::Refused(why) => page.refused.extend(why),
            }
        }
        let mut left: BTreeMap<usize, Left> = BTreeMap::new();
        if !ours {
            left.extend(page.edits.drain(..).map(|e| (e.line, Left::Mention)));
            page.refused.clear();
        }
        named.lines(&page, report, &mut left);
        let goes = moves.get(&file).unwrap_or(&file);
        // An id in a set that could not be read is not prose, and the report names the set apart.
        // A goal this affects is named in a set that was.
        let goals = report.goals_left > 0 && file == GOALS.file;
        let unread = |u: &Unhandled| u.why == Left::Set && u.file == file;
        let unread = !goals && report.unhandled.iter().any(unread);
        // As the line will read, with the edits beside what is left on it made.
        let (now, _) = refs::put(&page.text, &page.edits.iter().collect::<Vec<_>>());
        for (line, why) in left {
            let mut found = refs::left(goes, line, &now, &page.source.standing);
            if unread {
                found.why = Left::Set;
            } else if ours {
                found.why = why;
            }
            report.unhandled.push(found);
        }
        refused.append(&mut page.refused);
        make(page, now, op, &moves, report);
    }
    if !refused.is_empty() {
        report.refuse(refused);
    }
}

/// The lint baseline with its entries following the plan.
fn baseline(
    at: Site<'_>,
    op: &dyn Migration<'_>,
    moves: &BTreeMap<String, String>,
    report: &MigrateReport,
) -> Outcome {
    // A split and a merge add edges to a class file and take them from it, and a class rename drops
    // an alias. An instance keeps its lines.
    let line = |file: &str, line: usize| {
        let was = || std::fs::read_to_string(at.root.join(file)).unwrap_or_default();
        let goes = moves.get(file).map_or(file, String::as_str);
        let planned = report.changes.iter().find(|c| c.file == goes);
        if let Some(now) = planned.and_then(|c| c.now.as_ref()) {
            return rename_baseline::line_in(&was(), now, line);
        }
        let renamed = op.renames_class().filter(|_| file.ends_with(".ont.yml"));
        let Some((_, new)) = renamed.filter(|_| moves.contains_key(file)) else {
            return line;
        };
        match without_own_name(file, &was(), new) {
            Ok(Some(dropped)) => rename_baseline::line_in(&was(), &dropped.text, line),
            _ => line,
        }
    };
    let change = rename_baseline::Change {
        files: moves,
        edits: report.edits.iter().collect(),
        line: &line,
    };
    rename_baseline::follow(at.root, &change)
}

fn node_id(file: &str) -> String {
    crate::corpus::NodeId::written(file).into_string()
}

/// Every file to read, with the text the plan leaves it: the ones [`refs::sources`] gives, less
/// what the plan deletes, and the class file a split creates.
fn pages(
    at: Site<'_>,
    report: &MigrateReport,
    moves: &BTreeMap<String, String>,
    instances: &BTreeSet<String>,
) -> Vec<(Source, String)> {
    let planned: BTreeMap<&str, &FileChange> = report
        .changes
        .iter()
        .map(|c| (c.file.as_str(), c))
        .collect();
    let mut sources = refs::sources(at.root);
    let source = |rel: &str, standing: Standing| Source {
        rel: rel.to_string(),
        path: at.root.join(rel),
        words: standing == Standing::Ours,
        standing,
    };
    // An instance in a region that is not to be read for links. `lint` reads its citations.
    let have: BTreeSet<String> = sources.iter().map(|s| s.rel.clone()).collect();
    let unread = instances.iter().filter(|file| !have.contains(*file));
    sources.extend(unread.map(|file| source(file, Standing::Region(String::new()))));
    sources.extend(
        report
            .created
            .iter()
            .map(|file| source(file, Standing::Ours)),
    );
    sources
        .into_iter()
        .filter_map(|source| {
            let goes = moves.get(&source.rel).unwrap_or(&source.rel);
            let text = match planned.get(goes.as_str()) {
                Some(change) => change.now.clone()?,
                None => std::fs::read_to_string(&source.path).unwrap_or_default(),
            };
            Some((source, text))
        })
        .collect()
}

/// Put a page's edits in the plan: in its list, and, where the plan holds whole files, as `now`,
/// the page's text with them made.
fn make(
    page: Page,
    now: String,
    op: &dyn Migration<'_>,
    moves: &BTreeMap<String, String>,
    report: &mut MigrateReport,
) {
    if page.edits.is_empty() {
        return;
    }
    let file = page.source.rel;
    if op.restructures() {
        let goes = moves.get(&file).unwrap_or(&file);
        match report.changes.iter_mut().find(|c| c.file == *goes) {
            Some(change) => change.now = Some(now),
            None => report.changes.push(FileChange {
                file: file.clone(),
                was: Some(page.text),
                now: Some(now),
            }),
        }
    }
    // A file this creates is reported as that, and not by where it differs from another.
    if !report.created.contains(&file) {
        report.edits.extend(page.edits);
    }
}

/// What the plan takes the name of away, and how to find a line that still has it.
struct Named<'a> {
    root: &'a std::path::Path,
    corpus_dir: String,
    moved: &'a refs::Moved,
    gone: &'a BTreeSet<std::path::PathBuf>,
    /// Each moving node's id, and where its file was and goes.
    nodes: BTreeMap<String, (String, String)>,
    /// The classes those nodes leave.
    classes: BTreeSet<String>,
    /// Each class file that moves, or is deleted.
    onts: Vec<(String, String)>,
    /// Each directory that moves whole, or is gone.
    dirs: BTreeSet<String>,
}

impl<'a> Named<'a> {
    fn new(
        root: &'a std::path::Path,
        report: &MigrateReport,
        moves: &BTreeMap<String, String>,
        moved: &'a refs::Moved,
        gone: &'a BTreeSet<std::path::PathBuf>,
    ) -> Self {
        let is_class = |file: &str| file.ends_with(".ont.yml");
        let (onts, nodes): (Vec<_>, Vec<_>) = moves
            .iter()
            .map(|(a, b)| (a.clone(), b.clone()))
            .partition(|(from, _)| is_class(from));
        let nodes: BTreeMap<_, _> = nodes
            .into_iter()
            .map(|(from, to)| (node_id(&from), (from, to)))
            .collect();
        let classes = nodes.keys().filter_map(|id| id.split_once('/'));
        let classes = classes.map(|(class, _)| class.to_string()).collect();
        let deleted = gone.iter().map(|p| rel(&normalize(root), p));
        let (files, dirs): (Vec<_>, Vec<_>) = deleted.partition(|p| is_class(p));
        let mut dirs: BTreeSet<String> = dirs.into_iter().collect();
        let onts: Vec<_> = onts
            .into_iter()
            .chain(files.into_iter().map(|f| (f, String::new())))
            .collect();
        dirs.extend(moved.directories().map(|p| rel(&normalize(root), p)));
        // The class's own directory too, where a file that is not a node stays in it.
        dirs.extend(
            onts.iter()
                .filter_map(|(f, _)| f.strip_suffix(".ont.yml").map(String::from)),
        );
        Self {
            root,
            corpus_dir: report.corpus_dir.clone(),
            moved,
            gone,
            nodes,
            classes,
            onts,
            dirs,
        }
    }

    /// The lines of a page that still name what is no longer there, with why each was left.
    fn lines(&self, page: &Page, report: &MigrateReport, left: &mut BTreeMap<usize, Left>) {
        let Page { source, text, .. } = page;
        for line in refs::landing(source, text, self.gone) {
            left.insert(line, Left::Gone);
        }
        if !source.words {
            return;
        }
        // A class rename's own edits are to the text this reads. A split's are in it already.
        let own = report.changes.is_empty().then(|| report.edits.iter());
        let own = own.into_iter().flatten().filter(|e| e.file == source.rel);
        let edits: Vec<&Edit> = page.edits.iter().chain(own).collect();
        let base = self.corpus_dir.as_str();
        let called = |(rel, now): &(String, String)| {
            refs::mentions(self.root, &Called { rel, now, base }, source, text, &edits)
        };
        for ont in self.onts.iter().filter(|(f, _)| text.contains(name(f))) {
            let why = match ont.1.is_empty() {
                true => Left::Gone,
                false => Left::Mention,
            };
            for line in called(ont) {
                left.entry(line).or_insert(why);
            }
        }
        for dir in self.dirs.iter().filter(|d| text.contains(d.as_str())) {
            let why = match self.gone.contains(&normalize(&self.root.join(dir))) {
                true => Left::Gone,
                false => Left::Mention,
            };
            for line in refs::directory_mentions(self.moved, dir, source, text, &edits) {
                left.entry(line).or_insert(why);
            }
        }
        for id in self.held(text) {
            for line in self.nodes.get(&id).map(called).unwrap_or_default() {
                left.entry(line).or_insert(Left::Mention);
            }
        }
    }

    /// The ids of the moving nodes that `text` has in it somewhere. A migration moves every node of
    /// a class, and reading each page for each of them is too slow: a page that names one has the
    /// class it left in front of it.
    fn held(&self, text: &str) -> BTreeSet<String> {
        let text = crate::paths::slash_str(text);
        let part = |c: &char| c.is_alphanumeric() || "/._-".contains(*c);
        let mut out = BTreeSet::new();
        for class in &self.classes {
            let front = format!("{class}/");
            for (at, _) in text.match_indices(&front) {
                let path: String = text[at..].chars().take_while(part).collect();
                let path = path.split(".yml").next().unwrap_or(&path);
                let id = path.trim_end_matches(['.', '-', '/']);
                if self.nodes.contains_key(id) {
                    out.insert(id.to_string());
                }
            }
        }
        out
    }
}

fn name(file: &str) -> &str {
    let name = file.rsplit('/').next().unwrap_or(file);
    name.strip_suffix(".yml").unwrap_or(name)
}
