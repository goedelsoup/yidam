//! Where a renamed node went, for a reference that still has its old name (#3254).
//!
//! `yidam rename` follows every reference it can see. It cannot see one that another branch
//! wrote: each branch passes `lint`, and their merge has a reference to a path no node is at. The
//! renamed node says where it was, in `moved-from:`. So a finding about a missing node asks here,
//! and where one node answers it names that node and carries the edit `rename` would have made.
//!
//! **For repair and never for resolution.** A reference to the old path is still a finding until
//! somebody rewrites it.
//!
//! **One answer or none.** Where two nodes say they came from a path, or a node is at that path
//! again, which one the author meant is not in the tree, and nothing is named.
//!
//! **One move back.** A second rename overwrites `moved-from:`, so only the last move is followed.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;

use yidam_core::yaml::{self, Value};

use super::model::{FixEdit, Violation};
use crate::cmd::{rename, rename_refs};
use crate::corpus::id::{NodeId, CORPUS_DIR};
use crate::corpus::Node;
use crate::prose_link::ProseLink;

/// Every node's declared move, read once and only when a finding asks.
pub(crate) struct Moves<'a> {
    nodes: &'a [Node],
    /// The repository-relative path a node left, and the node. `None` where two left it.
    by_old: OnceLock<HashMap<String, Option<usize>>>,
}

impl<'a> Moves<'a> {
    pub(crate) fn over(nodes: &'a [Node]) -> Self {
        Self {
            nodes,
            by_old: OnceLock::new(),
        }
    }

    fn by_old(&self) -> &HashMap<String, Option<usize>> {
        self.by_old.get_or_init(|| {
            let mut by_old = HashMap::new();
            for (i, n) in self.nodes.iter().enumerate() {
                let left = super::history::moved_from(&n.rel, &n.inst);
                if let Some(old) = left.filter(|p| NodeId::of_rel(p).is_some()) {
                    by_old
                        .entry(old)
                        .and_modify(|one| *one = None)
                        .or_insert(Some(i));
                }
            }
            if !by_old.is_empty() {
                let here: HashSet<&str> = self.nodes.iter().map(|n| n.rel.as_str()).collect();
                by_old.retain(|old, _| !here.contains(old.as_str()));
            }
            by_old
        })
    }

    /// The node that left `path`, a repository-relative one.
    pub(crate) fn of_path(&self, path: &str) -> Option<Went<'a>> {
        let (old, now) = self.by_old().get_key_value(path)?;
        Some(Went {
            old: old.clone(),
            now: &self.nodes[(*now)?],
        })
    }

    /// The node that a link written as `target` in the file at `rel` named.
    pub(crate) fn of_link(&self, rel: &str, target: &str) -> Option<Went<'a>> {
        let lands = crate::corpus::resolve_target(Path::new(rel), target);
        self.of_path(&crate::paths::slash(&lands))
    }

    /// The node that had `id`.
    pub(crate) fn of_id(&self, id: &str) -> Option<Went<'a>> {
        self.of_path(&format!("{CORPUS_DIR}/{id}.yml"))
    }

    /// The node that a `references:` entry named by `path`: its id, or the last two segments of
    /// one, which is all an entry has room for. `None` too where the new two are another node's.
    pub(crate) fn of_reference(&self, path: &str) -> Option<Went<'a>> {
        let ids = |rel: &str| NodeId::written(rel).into_string();
        let named = |id: &str| id == path || rename_refs::short(id) == path;
        let mut old = self.by_old().keys().filter(|old| named(&ids(old)));
        let went = self.of_path(old.next()?)?;
        let now = went.id();
        let now = rename_refs::short(&now);
        let answer = |n: &&Node| rename_refs::short(&ids(&n.rel)) == now;
        let alone = old.next().is_none() && self.nodes.iter().filter(answer).count() == 1;
        alone.then_some(went)
    }

    /// The edit that points a broken Markdown link at the node that went, spelled as `rename`
    /// spells one. The anchor is outside the edit, so it stays.
    ///
    /// `None` in a record `rename` leaves as it was written, in words quoted from another corpus
    /// or a source, and where the new path is one a link cannot hold as it stands.
    pub(crate) fn link_edit(&self, link: &ProseLink, went: &Went) -> Option<FixEdit> {
        let replacement = rename_refs::spelled(
            &link.target,
            Path::new(&link.file),
            Path::new(&went.old),
            Path::new(&went.now.rel),
        );
        let held = |c: char| !c.is_whitespace() && !"()<>#\"'\\`".contains(c);
        if rename_refs::sealed(&link.file) || !replacement.chars().all(held) {
            return None;
        }
        let edit = FixEdit {
            path: link.file.clone(),
            line: link.line,
            start: link.path.0,
            end: link.path.1,
            found: link.target.clone(),
            replacement,
        };
        let quoted = self
            .nodes
            .iter()
            .find(|n| n.rel == link.file)
            .is_some_and(|n| in_a_quotation(&n.text, &edit));
        (!quoted).then_some(edit)
    }
}

/// A node that moved, and the path it left.
pub(crate) struct Went<'a> {
    old: String,
    now: &'a Node,
}

impl Went<'_> {
    /// The node's present id.
    pub(crate) fn id(&self) -> String {
        NodeId::written(&self.now.rel).into_string()
    }

    /// The id it had.
    pub(crate) fn old_id(&self) -> String {
        NodeId::written(&self.old).into_string()
    }

    /// What a `target:` in the node at `rel` says to name it, as `rename` writes one.
    pub(crate) fn target_from(&self, rel: &str) -> String {
        let under = |rel: &str| format!("{}.yml", NodeId::written(rel));
        rename::relative_target(&under(rel), &under(&self.now.rel))
    }

    /// `written` with `was`, the end of the id it holds, changed to `now`. What is before the id
    /// and after it stays: `.yidam/corpus/`, `node/`, `.yml`, an anchor.
    pub(crate) fn respelled(written: &str, was: &str, now: &str) -> Option<String> {
        let at = written.rfind(was)?;
        Some(format!(
            "{}{now}{}",
            &written[..at],
            &written[at + was.len()..]
        ))
    }
}

/// What a finding goes on to say of a node that moved, before the path.
pub(super) const NOW_AT: &str = "; the node is now at `";

/// A finding that `words` describe, and where the node it misses is now.
///
/// It is still about `words` alone. A baseline, or a question `propose` opened, holds what the
/// finding said before the node was known to have moved (#2966).
pub(crate) fn finding(node: impl Into<String>, words: String, went: Option<&Went>) -> Violation {
    match went {
        None => Violation::new(node, words),
        Some(went) => {
            let said = format!("{words}{NOW_AT}{}`", went.now.rel);
            Violation::new(node, said).concerning(words)
        }
    }
}

/// One step into a YAML document.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Step {
    Key(&'static str),
    At(usize),
}

fn reach<'v>(from: &'v mut Value, place: &[Step]) -> Option<&'v mut Value> {
    place.iter().try_fold(from, |at, step| match step {
        Step::Key(key) => at.get_mut(*key),
        Step::At(i) => at.as_sequence_mut()?.get_mut(*i),
    })
}

/// As the reader of a node parses it: without the tags of an inline REGEN block.
fn parsed(text: &str) -> Option<Value> {
    yaml::from_str(&crate::regen::strip_markers(text)).ok()
}

/// The edit to the YAML file at `path` after which the scalar at `place` reads `to` in place of
/// `from`, and the file says nothing else that it did not say before.
///
/// Each place `from` is written is tried, those from line `near` on first, and the parse decides.
/// So a comment, a name that only ends the same way, and a second entry with the same words are
/// each passed over, and a scalar written over two lines or with an escape has no edit.
pub(crate) fn scalar_edit(
    (path, text, near): (&str, &str, usize),
    place: &[Step],
    (from, to): (&str, &str),
) -> Option<FixEdit> {
    let mut want = parsed(text)?;
    let scalar = reach(&mut want, place).filter(|v| v.as_str() == Some(from))?;
    *scalar = Value::String(to.to_string());
    let lines: Vec<(usize, &str)> = (1..).zip(text.lines()).collect();
    let (above, below) = lines.split_at(near.saturating_sub(1).min(lines.len()));
    below
        .iter()
        .chain(above)
        .flat_map(|(line, words)| {
            words.match_indices(from).map(|(start, _)| FixEdit {
                path: path.to_string(),
                line: *line,
                start,
                end: start + from.len(),
                found: from.to_string(),
                replacement: to.to_string(),
            })
        })
        .find(|e| e.made_in(text).and_then(|t| parsed(&t)).as_ref() == Some(&want))
}

/// Whether an edit to a node changes words it quotes from somewhere else: a `cites:` entry with a
/// `package:`, or a quotation of a source. Those have to stay the words of what they quote, and
/// a link in them was never to a node of this corpus.
fn in_a_quotation(text: &str, edit: &FixEdit) -> bool {
    fn quoted(was: &Value, now: &Value) -> bool {
        let has = |key: &str| was.get(key).is_some_and(|v| !v.is_null());
        match (was, now) {
            _ if was == now => false,
            (Value::Mapping(a), Value::Mapping(b)) => {
                let foreign = has("package") || (has("of") && has("span"));
                foreign || a.iter().zip(b.iter()).any(|((_, a), (_, b))| quoted(a, b))
            }
            (Value::Sequence(a), Value::Sequence(b)) => a.iter().zip(b).any(|(a, b)| quoted(a, b)),
            _ => false,
        }
    }
    let after = edit.made_in(text).and_then(|t| parsed(&t));
    match (parsed(text), after) {
        (Some(was), Some(now)) => quoted(&was, &now),
        // A node that does not parse says nothing about what its words are.
        _ => true,
    }
}

#[cfg(test)]
mod tests;
