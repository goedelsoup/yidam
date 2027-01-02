//! `yidam migrate split`, `migrate merge` and `migrate retire`: one class into two, two into
//! one, and a class that nothing is an instance of, gone (RFC-0093 §6).
//!
//! A split and a merge both move instances from one class to another, which is most of what a
//! class rename does. What each adds is deciding which declarations hold afterwards. A split
//! copies every one but `aliases:`, and leaves narrowing them to `remove-property` and
//! `remove-edge`. A name belongs to one class, so the class that was there keeps its own. A merge
//! keeps `<into>`'s, and is refused where an instance would be left holding something `<into>`
//! does not declare.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use yidam_core::yaml::Value;

use super::migrate::render_edits;
use super::migrate::{
    check_class, instances_of, ont_path, read_declaration, rel, slash, MigrateReport, Violation,
};
use super::migrate_blocks::Docs;
use super::migrate_move::{mentions, resolved, text_of};
use super::migrate_op::{Counted, Kind, Migration, Site};
use super::migrate_promote::read_class;
use super::migrate_remove::take_items;
use super::rename::{relative_target, Left, Unhandled};
use super::rename_filters::Change;
use crate::walk::{walk_corpus_instances, walk_ont_files};

/// `migrate split`'s operands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Split {
    pub class: String,
    pub new: String,
    /// The instances that become `new`'s, by name.
    pub instances: Vec<String>,
}

/// `migrate merge`'s operands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merge {
    pub class: String,
    pub into: String,
}

/// `migrate retire`'s operands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Retire {
    pub classes: Vec<String>,
}

impl Split {
    pub(crate) fn summary(&self) -> String {
        format!("`{}` out of `{}`", self.new, self.class)
    }
}

impl Merge {
    pub(crate) fn summary(&self) -> String {
        format!("`{}` into `{}`", self.class, self.into)
    }
}

impl Retire {
    /// Names three classes at most: the summary is a commit subject and a filename.
    pub(crate) fn summary(&self) -> String {
        let named: Vec<String> = self.classes.iter().map(|c| format!("`{c}`")).collect();
        match named.as_slice() {
            [rest @ .., last] if named.len() <= 3 && !rest.is_empty() => {
                format!("{} and {last}", rest.join(", "))
            }
            [first, second, rest @ ..] if named.len() > 3 => {
                format!("{first}, {second} and {} more", rest.len())
            }
            _ => named.concat(),
        }
    }
}

/// The keys of a property's declaration that say what its values are.
const MEANING: [&str; 5] = ["type", "unit", "items", "fields", "values"];

fn is_in(edge: &Value) -> bool {
    text_of(edge, "direction") == Some("in")
}

fn aims_at(item: &Value, class: &str) -> bool {
    text_of(item, "target") == Some(class)
}

/// Every class file, by class name.
fn read_classes(
    root: &Path,
    corpus: &Path,
    docs: &mut Docs,
    report: &mut MigrateReport,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for path in walk_ont_files(corpus) {
        let id = slash(path.strip_prefix(corpus).unwrap_or(&path));
        let Some(name) = id.strip_suffix(".ont.yml") else {
            continue;
        };
        if let Some(file) = docs.read(root, &path, report) {
            out.insert(name.to_string(), file);
        }
    }
    out
}

/// Every instance, by corpus id.
fn read_instances(
    root: &Path,
    corpus: &Path,
    docs: &mut Docs,
    report: &mut MigrateReport,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for path in walk_corpus_instances(corpus) {
        let id = slash(path.strip_prefix(corpus).unwrap_or(&path));
        if let Some(file) = docs.read(root, &path, report) {
            out.insert(id, file);
        }
    }
    out
}

/// Give each moving instance its new class, file and `moved-from:`, and respell every link
/// that either end's move breaks. `everyone` says whether a link to the old class file follows
/// it from any instance, or only from one that moves.
fn move_instances(
    docs: &mut Docs,
    instances: &BTreeMap<String, String>,
    moving: &BTreeMap<String, String>,
    ont: (&str, &str),
    everyone: bool,
    report: &mut MigrateReport,
) {
    let (from, to) = ont;
    let (old_ont, new_ont) = (format!("{from}.ont.yml"), format!("{to}.ont.yml"));
    for (id, file) in instances {
        let owner = moving.get(id).unwrap_or(id);
        let links: Vec<Option<String>> = docs.get(file).map_or_else(Vec::new, |d| {
            let targets = d.items("links").iter();
            targets
                .map(|l| text_of(l, "target").map(String::from))
                .collect()
        });
        for (i, written) in links.iter().enumerate() {
            let Some(written) = written else { continue };
            let was = resolved(id, written);
            let lands = if was == old_ont {
                match everyone || owner != id {
                    true => new_ont.clone(),
                    false => continue,
                }
            } else if let Some(moved) = moving.get(&was) {
                moved.clone()
            } else if instances.contains_key(&was) {
                was
            } else {
                // The catalog, another corpus, or nothing: the instance keeps its depth, so
                // what it wrote still says the same.
                continue;
            };
            if resolved(owner, written) != lands {
                let spelled = relative_target(owner, &lands);
                docs.edit(file, report, |d| d.set("links", i, "target", &spelled));
            }
        }
        if owner != id {
            let back = relative_target(owner, id);
            let path = format!("{}/{owner}", report.corpus_dir);
            docs.edit(file, report, |d| {
                d.set_class(to)?;
                d.move_to(path, &back)
            });
        }
    }
}

/// What is in a class's directory and is not one of its instances, which stays where it is. A
/// directory with no instance below it is one row, and not a row for each file in it.
fn left_behind(root: &Path, corpus: &Path, class: &str, report: &mut MigrateReport) {
    let held: BTreeSet<PathBuf> = instances_of(corpus, class).into_iter().collect();
    let mut left = vec![];
    let mut dirs = vec![corpus.join(class)];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if held.contains(&path) {
                continue;
            }
            match held.iter().any(|h| h.starts_with(&path)) {
                true => dirs.push(path),
                false => left.push(rel(root, &path)),
            }
        }
    }
    left.sort();
    report
        .unhandled
        .extend(left.into_iter().map(|file| Unhandled {
            why: Left::Mention,
            file,
            line: 1,
            text: format!("still in the directory of `{class}`, which is gone"),
        }));
}

/// Take `new` out of the aliases of the class it is split from, which would otherwise go on
/// declaring another class's name (#3182).
fn give_up_name(
    corpus: &Path,
    (class, new): (&str, &str),
    file: &str,
    docs: &mut Docs,
    report: &mut MigrateReport,
) {
    let gone: Vec<usize> = read_class(corpus, class)
        .aliases_that_are(new)
        .into_iter()
        .map(|(at, _)| at)
        .collect();
    if gone.is_empty() {
        return;
    }
    let Some(removed) = docs.edit(file, report, |d| d.take_aliases(&gone)) else {
        return;
    };
    let held = report.removed.entry(file.to_string()).or_default();
    held.extend(removed);
    report.unaliased.push(format!(
        "`{new}` was an alias of `{class}` and is now a class of its own, so `{class}` no longer \
         declares it."
    ));
}

pub(super) fn plan_split(root: &Path, corpus: &Path, op: &Split, report: &mut MigrateReport) {
    let (class, new) = (op.class.as_str(), op.new.as_str());
    if !check_class(corpus, class, report) {
        return;
    }
    if !yidam_core::uri::is_slug(new) {
        report.blocked.push(format!(
            "`{new}` is not a class name — lowercase letters, digits and single hyphens"
        ));
    } else {
        super::migrate::check_new_name("class", new, report);
        super::migrate::check_no_alias(corpus, new, Some(class), report);
        if ont_path(corpus, new).exists() || corpus.join(new).exists() {
            report.blocked.push(format!(
                "`{new}` already exists — a split writes a new class"
            ));
        }
    }
    let ids: BTreeSet<String> = instances_of(corpus, class)
        .iter()
        .map(|p| slash(p.strip_prefix(corpus).unwrap_or(p)))
        .collect();
    let mut moving = BTreeMap::new();
    for name in &op.instances {
        let bare = name.strip_prefix(&format!("{class}/")).unwrap_or(name);
        let bare = bare.strip_suffix(".yml").unwrap_or(bare);
        let id = format!("{class}/{bare}.yml");
        if ids.contains(&id) {
            moving.insert(id, format!("{new}/{bare}.yml"));
        } else {
            report
                .blocked
                .push(format!("`{name}` is no instance of `{class}`"));
        }
    }
    if !ids.is_empty() && moving.len() == ids.len() {
        report.blocked.push(format!(
            "this names every instance of `{class}`, which is a rename: `yidam migrate class \
             {class} {new}`"
        ));
    }
    if !report.blocked.is_empty() {
        return;
    }

    let mut docs = Docs::default();
    let classes = read_classes(root, corpus, &mut docs, report);
    let instances = read_instances(root, corpus, &mut docs, report);
    if !report.blocked.is_empty() {
        return;
    }
    if let Some(file) = classes.get(class) {
        give_up_name(corpus, (class, new), file, &mut docs, report);
    }
    if !report.blocked.is_empty() {
        return;
    }
    // Every edge at the class is declared at the new one too: the instances that moved keep
    // each link they had, and each link at them.
    for file in classes.values() {
        let edges = docs
            .get(file)
            .map_or_else(Vec::new, |d| d.items("edges").to_vec());
        for i in (0..edges.len()).filter(|&i| aims_at(&edges[i], class)) {
            docs.edit(file, report, |d| {
                let mut copy = d.copy_item("edges", i)?;
                if !copy.retarget(new) {
                    return Err(format!(
                        "{file}: an edge at `{class}` is written in a form this cannot edit"
                    ));
                }
                d.insert("edges", None, &copy)
            });
        }
    }
    if let Some(file) = classes.get(class) {
        let copy = rel(root, &ont_path(corpus, new));
        docs.copy(file, &copy);
        let aliases = docs.edit(&copy, report, |d| {
            d.set_class(new)?;
            Ok(d.drop_key("aliases"))
        });
        // A list with nothing in it was no name, and there is nothing to say of it.
        let named = |v: Value| !v.is_null() && v.as_sequence().is_none_or(|s| !s.is_empty());
        if aliases.flatten().is_some_and(named) {
            report.unaliased.push(format!(
                "`{new}` is written without `aliases:`. `{class}` keeps the ones it declares."
            ));
        }
        report.created.push(copy);
    }
    move_instances(&mut docs, &instances, &moving, (class, new), false, report);
    docs.finish(report);
    report.units = Some((moving.len(), "instance"));
}

/// Who says that instances of one class link to another by a relationship.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Said {
    /// Nobody.
    Not,
    /// Only the class linked to, by a mirror. The gate does not read it for the link.
    There,
    /// The class that writes the link. This is what the gate reads: any declaration of the
    /// relationship there, whichever way it runs, that names the class linked to or none.
    Here,
}

fn said(
    docs: &Docs,
    classes: &BTreeMap<String, String>,
    from: &str,
    relationship: &str,
    to: &str,
) -> Said {
    let edges = |class: &str| {
        let doc = classes.get(class).and_then(|file| docs.get(file));
        doc.map_or(&[][..], |d| d.items("edges"))
    };
    let named = |e: &Value| text_of(e, "relationship") == Some(relationship);
    let at = |e: &Value| text_of(e, "target").is_none_or(|t| t.is_empty() || t == to);
    if edges(from).iter().any(|e| named(e) && at(e)) {
        Said::Here
    } else if edges(to)
        .iter()
        .any(|e| named(e) && is_in(e) && aims_at(e, from))
    {
        Said::There
    } else {
        Said::Not
    }
}

/// Every kind of link with an instance of `class` at either end that some declaration covers:
/// who declares it, and a file that has one. Keyed by class, relationship and class.
fn links_at<'a>(
    docs: &Docs,
    classes: &BTreeMap<String, String>,
    instances: &'a BTreeMap<String, String>,
    class: &str,
) -> BTreeMap<(String, String, String), (Said, &'a String)> {
    let mut out = BTreeMap::new();
    for (id, file) in instances {
        let Some((from, _)) = id.split_once('/') else {
            continue;
        };
        for link in docs.get(file).map_or(&[][..], |d| d.items("links")) {
            let (Some(relationship), Some(target)) =
                (text_of(link, "relationship"), text_of(link, "target"))
            else {
                continue;
            };
            let lands = resolved(id, target);
            let Some((to, _)) = lands.split_once('/') else {
                continue;
            };
            if !instances.contains_key(&lands) || (from != class && to != class) {
                continue;
            }
            let by = said(docs, classes, from, relationship, to);
            if by != Said::Not {
                let key = (from.to_string(), relationship.to_string(), to.to_string());
                out.entry(key).or_insert((by, file));
            }
        }
    }
    out
}

/// What stops `class` from being read as `into`: one property declared two ways, or a value
/// `into` has no property for.
fn check_properties(
    docs: &Docs,
    classes: &BTreeMap<String, String>,
    held: &BTreeMap<&String, &String>,
    op: &Merge,
    report: &mut MigrateReport,
) {
    let of = |class: &str| -> Vec<Value> {
        let doc = classes.get(class).and_then(|f| docs.get(f));
        doc.map_or_else(Vec::new, |d| d.items("properties").to_vec())
    };
    let (ours, theirs) = (of(&op.class), of(&op.into));
    let known: BTreeMap<&str, &Value> = theirs
        .iter()
        .filter_map(|p| Some((text_of(p, "name")?, p)))
        .collect();
    for p in &ours {
        let Some(name) = text_of(p, "name") else {
            continue;
        };
        let Some(other) = known.get(name) else {
            continue;
        };
        for key in MEANING.iter().filter(|k| p.get(**k) != other.get(**k)) {
            report.blocked.push(format!(
                "`{}` and `{}` both declare `{name}`, with a different `{key}:` — make them one \
                 first",
                op.class, op.into
            ));
        }
    }
    for file in held.values() {
        let Some(values) = docs.get(file).and_then(|d| d.properties()) else {
            continue;
        };
        for key in values.keys().filter_map(Value::as_str) {
            if !known.contains_key(key) {
                report.blocked.push(format!(
                    "{file}: holds `{key}`, which `{}` does not declare — declare it there, or \
                     remove it from `{}`, first",
                    op.into, op.class
                ));
            }
        }
    }
}

pub(super) fn plan_merge(root: &Path, corpus: &Path, op: &Merge, report: &mut MigrateReport) {
    let (class, into) = (op.class.as_str(), op.into.as_str());
    if class == into {
        report.blocked.push(format!(
            "`{class}` is both ends of this merge — name two classes"
        ));
        return;
    }
    let found = check_class(corpus, class, report);
    if !check_class(corpus, into, report) || !found {
        return;
    }
    let Some(contract) = read_declaration(corpus, into, report) else {
        return;
    };
    let mut docs = Docs::default();
    let mut classes = read_classes(root, corpus, &mut docs, report);
    let instances = read_instances(root, corpus, &mut docs, report);
    if !report.blocked.is_empty() {
        return;
    }
    let own = format!("{class}/");
    let held: BTreeMap<&String, &String> = instances
        .iter()
        .filter(|(id, _)| id.starts_with(&own))
        .collect();
    let mut moving = BTreeMap::new();
    for (id, file) in &held {
        // The whole path below the class directory, which is part of the node's id (#3046).
        let to = format!("{into}/{}", id.strip_prefix(&own).unwrap_or(id));
        if let Some(there) = instances.get(&to) {
            report.blocked.push(format!(
                "{file}: `{into}` already has an instance of that name, {there} — rename one of \
                 them first"
            ));
        }
        moving.insert((*id).clone(), to);
    }
    check_properties(&docs, &classes, &held, op, report);

    // Which links the old declarations license, before any of them is edited.
    let used = links_at(&docs, &classes, &instances, class);

    // The class goes, and its whole declaration into the record.
    if let Some(file) = classes.remove(class) {
        docs.delete(&file, report);
    }
    // What other classes declare at it is declared at `into`, once.
    for file in classes.values() {
        let edges = docs
            .get(file)
            .map_or_else(Vec::new, |d| d.items("edges").to_vec());
        let mut dropped = vec![];
        for (i, e) in edges.iter().enumerate() {
            if !aims_at(e, class) || is_in(e) {
                continue;
            }
            let twin = |o: &Value| {
                aims_at(o, into)
                    && !is_in(o)
                    && text_of(o, "relationship") == text_of(e, "relationship")
            };
            if edges.iter().any(twin) {
                dropped.push(i);
            } else {
                docs.edit(file, report, |d| d.set("edges", i, "target", into));
            }
        }
        take_items(
            &mut docs,
            file,
            "edges",
            |i, _| dropped.contains(&i),
            report,
        );
    }
    // A mirror says that `class` authors the edge. It holds for `into` where `into` does.
    for (name, file) in &classes {
        let edges = docs
            .get(file)
            .map_or_else(Vec::new, |d| d.items("edges").to_vec());
        let authored = |e: &Value| {
            let relationship = text_of(e, "relationship").unwrap_or_default();
            let out = classes.get(into).and_then(|f| docs.get(f));
            out.is_some_and(|d| {
                d.items("edges").iter().any(|o| {
                    !is_in(o)
                        && aims_at(o, name)
                        && text_of(o, "relationship") == Some(relationship)
                })
            })
        };
        let twin = |e: &Value| {
            edges.iter().any(|o| {
                is_in(o)
                    && aims_at(o, into)
                    && text_of(o, "relationship") == text_of(e, "relationship")
            })
        };
        let (mut kept, mut dropped) = (vec![], vec![]);
        for (i, e) in edges.iter().enumerate() {
            if aims_at(e, class) && is_in(e) {
                match authored(e) && !twin(e) {
                    true => kept.push(i),
                    false => dropped.push(i),
                }
            }
        }
        for i in kept {
            docs.edit(file, report, |d| d.set("edges", i, "target", into));
        }
        take_items(
            &mut docs,
            file,
            "edges",
            |i, _| dropped.contains(&i),
            report,
        );
    }
    let after = |c: &str| if c == class { into } else { c }.to_string();
    for ((from, relationship, to), (before, file)) in &used {
        let now = said(&docs, &classes, &after(from), relationship, &after(to));
        if now == Said::Here || now == *before {
            continue;
        }
        let why = if from == class {
            format!("`{into}` does not declare — declare it there, or remove it from `{class}`")
        } else if *before == Said::Here {
            format!("`{from}` would no longer declare — declare it there, at `{into}`")
        } else {
            format!("only `{class}` declares — declare it on `{from}`, at `{into}`")
        };
        report.blocked.push(format!(
            "{file}: links to a `{to}` by `{relationship}`, which {why}, first"
        ));
    }
    for p in contract.properties.iter().filter(|p| p.required) {
        for (id, file) in &held {
            if docs
                .get(file)
                .is_some_and(|d| d.property(&p.name).is_none())
            {
                report.violations.push(Violation {
                    node: moving.get(*id).cloned().unwrap_or_default(),
                    detail: format!("`{into}` requires `{}`, and it holds none", p.name),
                });
            }
        }
    }
    move_instances(&mut docs, &instances, &moving, (class, into), true, report);
    docs.finish(report);
    report.units = Some((moving.len(), "instance"));
    left_behind(root, corpus, class, report);
}

pub(super) fn plan_retire(root: &Path, corpus: &Path, op: &Retire, report: &mut MigrateReport) {
    let mut going: BTreeSet<&str> = BTreeSet::new();
    for class in &op.classes {
        if !check_class(corpus, class, report) || !going.insert(class) {
            continue;
        }
        let n = instances_of(corpus, class).len();
        if n > 0 {
            report.blocked.push(format!(
                "`{class}` has {n} instance(s) — merge it, or remove them, first"
            ));
        }
    }
    if !report.blocked.is_empty() {
        return;
    }
    let mut docs = Docs::default();
    let classes = read_classes(root, corpus, &mut docs, report);
    let instances = read_instances(root, corpus, &mut docs, report);
    for (id, file) in &instances {
        for link in docs.get(file).map_or(&[][..], |d| d.items("links")) {
            let lands = text_of(link, "target").map(|t| resolved(id, t));
            let class = lands.as_deref().and_then(|l| l.strip_suffix(".ont.yml"));
            if let Some(class) = class.filter(|c| going.contains(c)) {
                report.blocked.push(format!(
                    "{file}: links to `{class}` — remove that link first"
                ));
            }
        }
    }
    if !report.blocked.is_empty() {
        return;
    }
    let mut edges = 0;
    for (name, file) in &classes {
        if going.contains(name.as_str()) {
            docs.delete(file, report);
            continue;
        }
        let at = |_: usize, e: &Value| text_of(e, "target").is_some_and(|t| going.contains(t));
        edges += take_items(&mut docs, file, "edges", at, report);
    }
    docs.finish(report);
    report.units = Some((edges, "edge"));
    let dir = report.corpus_dir.clone();
    mentions(root, going.iter().map(|c| format!("{dir}/{c}")), report);
    for class in going {
        left_behind(root, corpus, class, report);
    }
}

impl<'a> Migration<'a> for &'a Split {
    fn kind(&self) -> Kind {
        Kind::Split
    }
    fn summary(&self) -> String {
        Split::summary(self)
    }
    fn changes_a_class(&self) -> bool {
        true
    }
    fn lifts(&self) -> &'static [&'static super::migrate_lifts::Lift] {
        &[]
    }
    fn restructures(&self) -> bool {
        true
    }
    fn plan(&self, at: Site<'_>, report: &mut MigrateReport) {
        plan_split(at.root, at.corpus, self, report)
    }
    fn goal_changes(&self, _: Site<'_>, report: &MigrateReport) -> Vec<Change<'a>> {
        let op: &'a Split = self;
        let moved = report.units.map_or(0, |(n, _)| n);
        vec![Change::Class {
            class: &op.class,
            what: format!(
                "which no longer has the {moved} instance(s) that are now `{}`",
                op.new
            ),
        }]
    }
    fn renames_class(&self) -> Option<(&'a str, &'a str)> {
        None
    }
    fn counted(&self, report: &MigrateReport) -> Counted {
        Counted::units(report)
    }
    fn apply(&self, at: Site<'_>, report: &mut MigrateReport) -> anyhow::Result<()> {
        super::migrate_restructure::apply(at.root, self.kind(), report)
    }
    // It moves nodes, so what a bench set it could not follow names is ids.
    fn render(report: &MigrateReport) -> String {
        render_edits(report, "ids")
    }
}

impl<'a> Migration<'a> for &'a Merge {
    fn kind(&self) -> Kind {
        Kind::Merge
    }
    fn summary(&self) -> String {
        Merge::summary(self)
    }
    fn changes_a_class(&self) -> bool {
        true
    }
    fn lifts(&self) -> &'static [&'static super::migrate_lifts::Lift] {
        &[]
    }
    fn restructures(&self) -> bool {
        true
    }
    fn plan(&self, at: Site<'_>, report: &mut MigrateReport) {
        plan_merge(at.root, at.corpus, self, report)
    }
    fn goal_changes(&self, _: Site<'_>, report: &MigrateReport) -> Vec<Change<'a>> {
        let op: &'a Merge = self;
        let moved = report.units.map_or(0, |(n, _)| n);
        let mut out = vec![Change::Class {
            class: &op.class,
            what: format!("which was merged into `{}`", op.into),
        }];
        if moved > 0 {
            out.push(Change::Class {
                class: &op.into,
                what: format!(
                    "which now has the {moved} instance(s) of `{}` too",
                    op.class
                ),
            });
        }
        out
    }
    fn renames_class(&self) -> Option<(&'a str, &'a str)> {
        None
    }
    fn counted(&self, report: &MigrateReport) -> Counted {
        Counted::units(report)
    }
    fn apply(&self, at: Site<'_>, report: &mut MigrateReport) -> anyhow::Result<()> {
        super::migrate_restructure::apply(at.root, self.kind(), report)
    }
    // It moves nodes, so what a bench set it could not follow names is ids.
    fn render(report: &MigrateReport) -> String {
        render_edits(report, "ids")
    }
}

impl<'a> Migration<'a> for &'a Retire {
    fn kind(&self) -> Kind {
        Kind::Retire
    }
    fn summary(&self) -> String {
        Retire::summary(self)
    }
    fn changes_a_class(&self) -> bool {
        true
    }
    fn lifts(&self) -> &'static [&'static super::migrate_lifts::Lift] {
        &[]
    }
    fn restructures(&self) -> bool {
        true
    }
    fn plan(&self, at: Site<'_>, report: &mut MigrateReport) {
        plan_retire(at.root, at.corpus, self, report)
    }
    // It had no instance, so a `*` step answers as it did. Only a step at the class is lost,
    // and a hop that ends at it has one.
    fn goal_changes(&self, _: Site<'_>, _: &MigrateReport) -> Vec<Change<'a>> {
        let op: &'a Retire = self;
        let gone = |class: &'a String| Change::Class {
            class,
            what: "which was retired".to_string(),
        };
        op.classes.iter().map(gone).collect()
    }
    fn renames_class(&self) -> Option<(&'a str, &'a str)> {
        None
    }
    fn counted(&self, report: &MigrateReport) -> Counted {
        Counted::units(report)
    }
    fn apply(&self, at: Site<'_>, report: &mut MigrateReport) -> anyhow::Result<()> {
        super::migrate_restructure::apply(at.root, self.kind(), report)
    }
    fn render(report: &MigrateReport) -> String {
        render_edits(report, "queries")
    }
}
