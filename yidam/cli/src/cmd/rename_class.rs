//! The half of a rename that moves a node from one class to another (#3253).
//!
//! The node's `class:` and its `instance-of` edge name the class it is leaving, and follow it. The
//! rest of what a class says is not a name to change: the new one may not declare a property the
//! node has, or may ask for one it does not. What to do with the value is the author's to decide,
//! so nothing is dropped and nothing is invented. [`Reclassed::not_allowed`] names each finding
//! the move makes, from the checks that will report it.
//!
//! `migrate merge` refuses such a move. That command moves every node of a class at once, and
//! this one moves the node a person named, who is about to be told what is left to do.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::lint::checks;
use super::rename::{slash, Edit, Left, Unhandled, What};
use super::rename_refs as refs;
use crate::corpus::{load_classes, load_nodes, resolve_target, Edges, Node, Overlay};
use crate::walk::{walk_corpus_instances, walk_ont_files};

const INSTANCE_OF: &str = "instance-of";

/// One node, and the two classes it moves between.
pub(crate) struct Reclassed {
    /// Each class's name, and the absolute path of its file.
    from: (String, PathBuf),
    to: (String, PathBuf),
    /// The node, corpus-relative, before and after.
    old: String,
    new: String,
}

/// What a node's `class:` does.
pub(crate) enum Declared {
    /// The node has none.
    Absent,
    Set(Edit),
    /// It names a class that is not the one the node was in.
    Left(Unhandled),
    Refused(String),
}

impl Reclassed {
    /// None where the two names are in one class.
    pub(crate) fn of(corpus: &Path, old: &str, new: &str) -> Option<Self> {
        let class = |id: &str| {
            let name = crate::paths::class_of_path(Path::new(id));
            let file = corpus.join(format!("{name}.ont.yml"));
            (name, file)
        };
        let (from, to) = (class(old), class(new));
        (from.0 != to.0).then(|| Self {
            from,
            to,
            old: old.to_string(),
            new: new.to_string(),
        })
    }

    /// The `target:` values of the node that are its `instance-of` edge to the class it leaves.
    ///
    /// A link to that class under another relationship says something about the class, and stays.
    /// Where the two are written the same way, which of them a line is cannot be told.
    pub(crate) fn edges(&self, node: &Path, text: &str) -> Result<BTreeSet<String>, String> {
        let links = crate::parse::parse_instance(text).links.unwrap_or_default();
        let (mut own, mut other) = (BTreeSet::new(), BTreeSet::new());
        for link in links {
            let Some(target) = link.target else { continue };
            if resolve_target(node, &target) != self.from.1 {
                continue;
            }
            match link.relationship.as_deref() == Some(INSTANCE_OF) {
                true => own.insert(target),
                false => other.insert(target),
            };
        }
        match own.intersection(&other).next() {
            None => Ok(own),
            Some(target) => Err(format!(
                "`{target}` is the target of its `{INSTANCE_OF}` link and of another — write one \
                 of them another way, and run this again"
            )),
        }
    }

    /// The target of an `instance-of` edge, written from where the node is going.
    pub(crate) fn spelled(&self, written: &str, owner: &Path) -> String {
        refs::spelled(written, owner, &self.from.1, &self.to.1)
    }

    /// The node's `class:` line.
    pub(crate) fn declared(&self, files: (&str, &str), text: &str) -> Declared {
        let read = |text: &str| crate::parse::parse_instance(text).class;
        let Some(class) = read(text).filter(|c| !c.is_empty()) else {
            return Declared::Absent;
        };
        if class == self.to.0 {
            return Declared::Absent;
        }
        if class != self.from.0 {
            let key = |line: &str| super::migrate_blocks::key_of(line) == Some("class");
            return Declared::Left(Unhandled {
                file: files.0.to_string(),
                line: text.lines().position(key).unwrap_or(0) + 1,
                text: format!(
                    "`class: {class}` is not the class it was in, `{}`, so it was left",
                    self.from.0
                ),
                why: Left::Class,
            });
        }
        let key = refs::Key {
            key: "class",
            within: 0..usize::MAX,
            what: What::Class,
            read: &read,
        };
        match refs::header(files, text, &key, (&self.from.0, &self.to.0)) {
            Ok(edit) => Declared::Set(edit),
            Err(why) => Declared::Refused(why),
        }
    }

    /// Each finding about a class's properties and edges that the corpus has after the move and
    /// did not have before, at the node it is about.
    pub(crate) fn not_allowed(&self, root: &Path, corpus: &Path, edits: &[Edit]) -> Vec<Unhandled> {
        let disk = Overlay::default();
        let before = load_nodes(root, &walk_corpus_instances(corpus), &disk);
        let classes = load_classes(root, &walk_ont_files(corpus), &disk);
        let universal = crate::universal::Universal::load(root);
        let mut by_file: BTreeMap<&str, Vec<&Edit>> = BTreeMap::new();
        for e in edits {
            by_file.entry(&e.file).or_default().push(e);
        }
        let (old, new) = (corpus.join(&self.old), corpus.join(&self.new));
        let (was, now) = (rel(root, &old), rel(root, &new));
        let after: Vec<Node> = before
            .iter()
            .map(|n| {
                let (path, rel) = match n.path == old {
                    true => (new.clone(), now.clone()),
                    false => (n.path.clone(), n.rel.clone()),
                };
                let made = by_file.get(rel.as_str()).map_or(&[][..], Vec::as_slice);
                let text = match made.is_empty() {
                    true => n.text.clone(),
                    false => refs::put(&n.text, made).0,
                };
                Node::parse(path, rel, text)
            })
            .collect();
        let findings = |nodes: &[Node]| {
            let edges = Edges::build(nodes);
            [
                checks::undeclared_property(nodes, &classes, &universal),
                checks::missing_property(nodes, &classes),
                checks::property_type(nodes, &classes, &universal),
                checks::claim_property_undeclared(nodes, &classes),
                checks::orphan_out(nodes, &classes),
                checks::only_instance_of(nodes, &edges, &classes),
                checks::unlicensed_edge(nodes, &edges, &classes),
                checks::edge_key_undeclared(nodes, &edges, &classes),
                checks::edge_qualifier_value(nodes, &edges, &classes),
                checks::edge_target_class(nodes, &edges, &classes),
                checks::edge_cardinality_exceeded(nodes, &edges, &classes),
                checks::edge_cardinality_unmet(nodes, &edges, &classes),
            ]
            .into_iter()
            .flat_map(|c| {
                c.violations
                    .into_iter()
                    .map(move |v| (c.id, v.node, v.detail))
            })
            .collect::<Vec<_>>()
        };
        // A finding the node had before says the old name, or the old class, in its words.
        let had: BTreeSet<(&str, String, String)> = findings(&before)
            .into_iter()
            .map(|(id, node, detail)| (id, node.replace(&was, &now), self.renamed(&detail)))
            .collect();
        let mut out: Vec<Unhandled> = findings(&after)
            .into_iter()
            .filter(|(id, node, detail)| !had.contains(&(*id, node.clone(), self.renamed(detail))))
            .map(|(id, node, detail)| Unhandled {
                file: node,
                line: 1,
                text: format!("{id}: {detail}"),
                why: Left::Class,
            })
            .collect();
        out.sort_by(|a, b| (a.file != now, &a.file).cmp(&(b.file != now, &b.file)));
        out
    }

    /// A finding's words with the names this move changes taken as the new ones.
    fn renamed(&self, detail: &str) -> String {
        let id = |file: &str| file.strip_suffix(".yml").unwrap_or(file).to_string();
        let ont = |class: &str| format!("{class}.ont.yml");
        detail
            .replace(&id(&self.old), &id(&self.new))
            .replace(&ont(&self.from.0), &ont(&self.to.0))
    }
}

fn rel(root: &Path, path: &Path) -> String {
    slash(path.strip_prefix(root).unwrap_or(path))
}
