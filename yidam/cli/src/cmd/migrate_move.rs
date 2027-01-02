//! `yidam migrate move-property` and `migrate move-edge`: a declaration, and what the
//! instances hold under it, from one class to another (RFC-0093 §4).
//!
//! What moves has to land on some instance of the new class, and the links say which: the one
//! instance the owner is linked with, in either direction. Where there is none or there are
//! several, the choice is the author's and `--assign` makes it. `grindcore`'s Birmingham scene
//! had three bands, and one `lineage` had been standing for all of them. Copying it to each would
//! have written the error its author was removing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use yidam_core::yaml::Value;

use super::migrate::render_edits;
use super::migrate::{
    check_class, instances_of, ont_path, prose_mentions, read_declaration, slash, MigrateReport,
    Violation,
};
use super::migrate::{lands, lost};
use super::migrate_blocks::{Docs, Taken};
use super::migrate_op::{Counted, Kind, Migration, Site};
use super::migrate_promote::source_class;
use super::rename::relative_target;
use super::rename_filters::{Change, Links};
use crate::corpus::resolve_target;

/// `migrate move-property`'s operands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveProperty {
    pub from: String,
    pub property: String,
    pub to: String,
    /// Only links by this relationship say where a value goes.
    pub via: Option<String>,
    /// `(instance of from, instance of to)`, by name.
    pub assign: Vec<(String, String)>,
    /// Leave the declaration, and any value with no single destination, on `from`.
    pub keep: bool,
}

/// `migrate move-edge`'s operands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveEdge {
    pub from: String,
    pub relationship: String,
    pub to: String,
    pub via: Option<String>,
    pub assign: Vec<(String, String)>,
}

impl MoveProperty {
    pub(crate) fn summary(&self) -> String {
        let kept = match self.keep {
            true => format!(", and kept on `{}`", self.from),
            false => String::new(),
        };
        format!(
            "`{}` from `{}` to `{}`{kept}",
            self.property, self.from, self.to
        )
    }
}

impl MoveEdge {
    pub(crate) fn summary(&self) -> String {
        format!(
            "`{}` from `{}` to `{}`",
            self.relationship, self.from, self.to
        )
    }
}

/// An `--assign` operand: `<from>=<to>`.
pub(super) fn assignment(text: &str) -> Result<(String, String), String> {
    match text.split_once('=') {
        Some((from, to)) if !from.is_empty() && !to.is_empty() => {
            Ok((from.to_string(), to.to_string()))
        }
        _ => Err("write it as FROM=TO, two instance names".to_string()),
    }
}

pub(super) fn text_of<'a>(item: &'a Value, key: &str) -> Option<&'a str> {
    item.get(key).and_then(Value::as_str)
}

/// The instances of the two classes, and which of `<to>` each of `<from>` goes to.
struct Ends<'a> {
    from: &'a str,
    to: &'a str,
    via: Option<&'a str>,
    /// Corpus id (`class/name.yml`) to the file as [`Docs`] holds it.
    from_files: BTreeMap<String, String>,
    to_files: BTreeMap<String, String>,
    linked: BTreeMap<String, BTreeSet<String>>,
    assigned: BTreeMap<String, String>,
}

impl<'a> Ends<'a> {
    /// Read both classes' instances and resolve the assignments. `moving` is a relationship
    /// whose links from `<from>` are what is being moved, so they place nothing.
    #[allow(clippy::too_many_arguments)]
    fn read(
        root: &Path,
        corpus: &Path,
        (from, to): (&'a str, &'a str),
        via: Option<&'a str>,
        assign: &[(String, String)],
        moving: Option<&str>,
        docs: &mut Docs,
        report: &mut MigrateReport,
    ) -> Self {
        let mut files = |class: &str| {
            let mut out = BTreeMap::new();
            for path in instances_of(corpus, class) {
                if let Some(file) = docs.read(root, &path, report) {
                    out.insert(slash(path.strip_prefix(corpus).unwrap_or(&path)), file);
                }
            }
            out
        };
        let from_files = files(from);
        let to_files = files(to);
        let mut ends = Self {
            from,
            to,
            via,
            from_files,
            to_files,
            linked: BTreeMap::new(),
            assigned: BTreeMap::new(),
        };
        for (authors, others, forward) in [
            (&ends.from_files, &ends.to_files, true),
            (&ends.to_files, &ends.from_files, false),
        ] {
            for (id, file) in authors {
                for link in docs.get(file).map_or(&[][..], |d| d.items("links")) {
                    let rel = text_of(link, "relationship");
                    let moved = forward && moving.is_some() && rel == moving;
                    if moved || (via.is_some() && rel != via) {
                        continue;
                    }
                    let Some(other) = text_of(link, "target").map(|t| resolved(id, t)) else {
                        continue;
                    };
                    if others.contains_key(&other) {
                        let (owner, dest) = if forward {
                            (id.clone(), other)
                        } else {
                            (other, id.clone())
                        };
                        ends.linked.entry(owner).or_default().insert(dest);
                    }
                }
            }
        }
        for (a, b) in assign {
            let owner = named(from, a, &ends.from_files);
            let dest = named(to, b, &ends.to_files);
            for (class, name, found) in [(from, a, &owner), (to, b, &dest)] {
                if found.is_none() {
                    report.blocked.push(format!(
                        "--assign {a}={b}: `{class}` has no instance `{name}`"
                    ));
                }
            }
            if let (Some(owner), Some(dest)) = (owner, dest) {
                if ends.assigned.insert(owner, dest).is_some() {
                    report.blocked.push(format!(
                        "--assign names `{a}` twice — each goes to one instance"
                    ));
                }
            }
        }
        ends
    }

    /// Where what `owner` holds goes, or why nothing says.
    fn destination(&self, owner: &str) -> Result<&str, String> {
        if let Some(dest) = self.assigned.get(owner) {
            return Ok(dest);
        }
        let linked = self.linked.get(owner);
        let by = self.via.map(|v| format!(" by `{v}`")).unwrap_or_default();
        match linked.map_or(0, BTreeSet::len) {
            0 => Err(format!(
                "is linked with no `{}`{by} — name one with --assign {}=<{}>",
                self.to,
                operand(self.from, owner),
                self.to
            )),
            1 => Ok(linked.and_then(BTreeSet::first).map_or("", String::as_str)),
            n => {
                let names: Vec<&str> = linked
                    .into_iter()
                    .flatten()
                    .map(|d| operand(self.to, d))
                    .collect();
                Err(format!(
                    "is linked with {n} instances of `{}`{by} ({}) — name one with --assign \
                     {}=<{}>",
                    self.to,
                    names.join(", "),
                    operand(self.from, owner),
                    self.to
                ))
            }
        }
    }

    /// An assignment for an instance that had nothing to move was meant for another.
    fn unused(&self, owners: &BTreeSet<&str>, what: &str, report: &mut MigrateReport) {
        for owner in self.assigned.keys() {
            if !owners.contains(owner.as_str()) {
                report.blocked.push(format!(
                    "--assign names `{}`, a `{}` that holds no `{what}`",
                    operand(self.from, owner),
                    self.from
                ));
            }
        }
    }
}

/// Where a link lands, as a corpus id where it lands in the corpus.
pub(super) fn resolved(id: &str, target: &str) -> String {
    slash(&resolve_target(Path::new(id), target))
}

/// The corpus id an operand is read as: `birmingham`, `scene/birmingham` and
/// `scene/birmingham.yml` are each `scene/birmingham.yml`.
fn read_as(class: &str, name: &str) -> String {
    let name = name.strip_prefix(&format!("{class}/")).unwrap_or(name);
    format!("{class}/{}.yml", name.strip_suffix(".yml").unwrap_or(name))
}

/// The instance an operand names, where the class has it.
fn named(class: &str, name: &str, files: &BTreeMap<String, String>) -> Option<String> {
    let id = read_as(class, name);
    files.contains_key(&id).then_some(id)
}

/// The shortest operand that [`read_as`] takes for the instance `id`, which is how a message
/// names one (#3052). That is its path below the class, as `up/tailwater`, and the whole id where
/// that path starts with the class's own name.
fn operand<'a>(class: &str, id: &'a str) -> &'a str {
    let bare = |name: &'a str| name.strip_suffix(".yml").unwrap_or(name);
    let below = id.strip_prefix(class).and_then(|b| b.strip_prefix('/'));
    [bare(below.unwrap_or(id)), bare(id)]
        .into_iter()
        .find(|name| read_as(class, name) == id)
        .unwrap_or(id)
}

/// Both classes exist and are two.
fn check_ends(corpus: &Path, from: &str, to: &str, report: &mut MigrateReport) -> bool {
    if from == to {
        report.blocked.push(format!(
            "`{from}` is both ends of this move — name two classes"
        ));
        return false;
    }
    let found = check_class(corpus, from, report);
    check_class(corpus, to, report) && found
}

/// Every line of prose that holds one of these, reported once.
pub(super) fn mentions(
    root: &Path,
    needles: impl IntoIterator<Item = String>,
    report: &mut MigrateReport,
) {
    let mut seen = BTreeSet::new();
    for found in needles.into_iter().flat_map(|n| prose_mentions(root, &n)) {
        if seen.insert((found.file.clone(), found.line)) {
            report.unhandled.push(found);
        }
    }
}

pub(super) fn plan_property(
    root: &Path,
    corpus: &Path,
    op: &MoveProperty,
    report: &mut MigrateReport,
) {
    if !check_ends(corpus, &op.from, &op.to, report) {
        return;
    }
    let property = op.property.as_str();
    if op.keep {
        // The declaration stays, so a metric or an alias that reads it still does.
        let Some(contract) = read_declaration(corpus, &op.from, report) else {
            return;
        };
        if !contract.properties.iter().any(|p| p.name == property) {
            report
                .blocked
                .push(format!("`{}` declares no property `{property}`", op.from));
        }
    } else {
        source_class(corpus, &op.from, property, report);
    }
    let Some(target) = read_declaration(corpus, &op.to, report) else {
        return;
    };
    if target.properties.iter().any(|p| p.name == property) {
        report.blocked.push(format!(
            "`{}` already declares `{property}` — reconcile the two declarations first",
            op.to
        ));
    }
    if target.metrics.iter().any(|m| m.name == property) {
        report.blocked.push(format!(
            "`{}` has a metric named `{property}`, which the property would collide with",
            op.to
        ));
    }
    if !report.blocked.is_empty() {
        return;
    }

    let mut docs = Docs::default();
    let classes = [&op.from, &op.to].map(|c| docs.read(root, &ont_path(corpus, c), report));
    let ends = Ends::read(
        root,
        corpus,
        (&op.from, &op.to),
        op.via.as_deref(),
        &op.assign,
        None,
        &mut docs,
        report,
    );
    let [Some(from_class), Some(to_class)] = classes else {
        return;
    };

    // What each instance holds, before anything moves.
    let mut owners = BTreeSet::new();
    let mut going: Vec<(&str, &str, &str)> = vec![];
    let mut nulls: Vec<&str> = vec![];
    for (id, file) in &ends.from_files {
        match docs.get(file).and_then(|d| d.property(property)) {
            None => continue,
            Some(Value::Null) => {
                nulls.push(file);
                continue;
            }
            Some(_) => {}
        }
        owners.insert(id.as_str());
        match ends.destination(id) {
            Ok(dest) => going.push((id, file, dest)),
            Err(why) if op.keep => report.kept.push(Violation {
                node: file.clone(),
                detail: format!("keeps `{property}`: it {why}"),
            }),
            Err(why) => report
                .blocked
                .push(format!("{file}: holds `{property}` and {why}")),
        }
    }
    ends.unused(&owners, property, report);
    if !report.blocked.is_empty() {
        return;
    }

    // A null says nothing, so it has nowhere to go. A comment on it does.
    if !op.keep {
        for file in nulls {
            if let Some(Some(null)) = docs.edit(file, report, |d| d.take_property(property)) {
                if null.text().contains('#') {
                    dropped(file, null.text(), report);
                }
            }
        }
    }
    let mut placed: BTreeMap<&str, &str> = BTreeMap::new();
    let mut moved = 0;
    for (id, file, dest) in going {
        let Some(Some(taken)) = docs.edit(file, report, |d| d.take_property(property)) else {
            continue;
        };
        moved += 1;
        let Some(into) = ends.to_files.get(dest) else {
            continue;
        };
        if let Some(there) = docs.get(into).and_then(|d| d.property(property)) {
            match placed.get(dest) {
                Some(_) if *there == taken.value => dropped(file, taken.text(), report),
                Some(first) => report.blocked.push(format!(
                    "{into}: `{}` and `{}` both send it a `{property}`, and the two differ",
                    operand(&op.from, first),
                    operand(&op.from, id)
                )),
                None => report.blocked.push(format!(
                    "{into}: already holds a `{property}`, which `{}` does not declare",
                    op.to
                )),
            }
            continue;
        }
        placed.insert(dest, id);
        docs.edit(into, report, |d| {
            d.insert("properties", Some(property), &taken)
        });
    }

    let at = docs.get(&from_class).and_then(|d| {
        d.items("properties")
            .iter()
            .position(|p| text_of(p, "name") == Some(property))
    });
    let declaration = at.and_then(|i| {
        docs.edit(&from_class, report, |d| match op.keep {
            true => d.copy_item("properties", i),
            false => d.take_item("properties", i),
        })
    });
    let Some(declaration) = declaration else {
        if report.blocked.is_empty() {
            report.blocked.push(format!(
                "{from_class}: declares `{property}` in a form this cannot edit"
            ));
        }
        return;
    };
    docs.edit(&to_class, report, |d| {
        d.insert("properties", None, &declaration)
    });

    if declaration.value.get("required").and_then(Value::as_bool) == Some(true) {
        let classes = [(&op.to, &ends.to_files), (&op.from, &ends.from_files)];
        for (class, files) in classes.into_iter().take(1 + usize::from(op.keep)) {
            for file in files.values() {
                let held = docs.get(file).and_then(|d| d.property(property));
                if held.is_none_or(Value::is_null) {
                    report.violations.push(Violation {
                        node: file.clone(),
                        detail: format!("`{class}` requires `{property}`, and this holds none"),
                    });
                }
            }
        }
    }
    docs.finish(report);
    report.units = Some((moved, "value"));
    mentions(
        root,
        [format!("`{property}`"), format!("{}.{property}", op.from)],
        report,
    );
}

pub(super) fn plan_edge(root: &Path, corpus: &Path, op: &MoveEdge, report: &mut MigrateReport) {
    if !check_ends(corpus, &op.from, &op.to, report) {
        return;
    }
    let mut docs = Docs::default();
    let classes = [&op.from, &op.to].map(|c| docs.read(root, &ont_path(corpus, c), report));
    let [Some(from_class), Some(to_class)] = classes else {
        return;
    };
    let relationship = op.relationship.as_str();
    let is_in = |e: &Value| text_of(e, "direction") == Some("in");
    let named = |e: &Value| text_of(e, "relationship") == Some(relationship);
    let edges = |docs: &Docs, file: &str| -> Vec<Value> {
        docs.get(file)
            .map_or_else(Vec::new, |d| d.items("edges").to_vec())
    };

    let declared = edges(&docs, &from_class);
    let moving: Vec<usize> = (0..declared.len())
        .filter(|&i| named(&declared[i]) && !is_in(&declared[i]))
        .collect();
    let targets: BTreeSet<String> = moving
        .iter()
        .filter_map(|&i| text_of(&declared[i], "target").map(String::from))
        .collect();
    if moving.is_empty() {
        let authors: Vec<String> = declared
            .iter()
            .filter(|e| named(e))
            .filter_map(|e| text_of(e, "target").map(|t| format!("`{t}`")))
            .collect();
        report.blocked.push(if authors.is_empty() {
            format!("`{}` declares no relationship `{relationship}`", op.from)
        } else {
            format!(
                "`{}` declares `{relationship}` `direction: in`: {} authors it — move it from there",
                op.from,
                authors.join(" and ")
            )
        });
    }
    for e in edges(&docs, &to_class) {
        let target = text_of(&e, "target").unwrap_or_default();
        if named(&e) && !is_in(&e) && targets.contains(target) {
            report.blocked.push(format!(
                "`{}` already declares `{relationship}` → `{target}` — reconcile the two \
                 declarations first",
                op.to
            ));
        }
    }
    let ends = Ends::read(
        root,
        corpus,
        (&op.from, &op.to),
        op.via.as_deref(),
        &op.assign,
        Some(relationship),
        &mut docs,
        report,
    );
    if !report.blocked.is_empty() {
        return;
    }

    let mut owners = BTreeSet::new();
    let mut going: Vec<(&str, &str, &str, Vec<usize>)> = vec![];
    for (id, file) in &ends.from_files {
        let links = docs.get(file).map_or(&[][..], |d| d.items("links"));
        let held: Vec<usize> = (0..links.len()).filter(|&i| named(&links[i])).collect();
        if held.is_empty() {
            continue;
        }
        owners.insert(id.as_str());
        match ends.destination(id) {
            Ok(dest) => going.push((id, file, dest, held)),
            Err(why) => report
                .blocked
                .push(format!("{file}: links by `{relationship}` and {why}")),
        }
    }
    ends.unused(&owners, relationship, report);
    if !report.blocked.is_empty() {
        return;
    }

    let mut moved = 0;
    for (id, file, dest, held) in going {
        let mut taken = vec![];
        for &i in held.iter().rev() {
            taken.extend(docs.edit(file, report, |d| d.take_item("links", i)));
        }
        moved += taken.len();
        for link in taken.into_iter().rev() {
            place_link(
                relationship,
                (id, file),
                dest,
                link,
                &ends,
                &mut docs,
                report,
            );
        }
    }

    // The mirror at the other end names the class that authors the link. Before the
    // declarations move, so an index read here is still good.
    for target in &targets {
        let path = ont_path(corpus, target);
        if !path.is_file() {
            continue;
        }
        let Some(file) = docs.read(root, &path, report) else {
            continue;
        };
        let there = edges(&docs, &file);
        let mirrors = |class: &str| -> Vec<usize> {
            (0..there.len())
                .filter(|&i| {
                    named(&there[i])
                        && is_in(&there[i])
                        && text_of(&there[i], "target") == Some(class)
                })
                .collect()
        };
        let already = !mirrors(&op.to).is_empty();
        for i in mirrors(&op.from).into_iter().rev() {
            let gone = docs.edit(&file, report, |d| match already {
                true => d.take_item("edges", i).map(Some),
                false => d.set("edges", i, "target", &op.to).map(|()| None),
            });
            if let Some(Some(gone)) = gone {
                dropped(&file, gone.text(), report);
            }
        }
    }
    // Found again rather than remembered: a self-edge's mirror is in this same file.
    let mut declarations = vec![];
    for i in (0..edges(&docs, &from_class).len()).rev() {
        let e = &edges(&docs, &from_class)[i];
        if named(e) && !is_in(e) {
            declarations.extend(docs.edit(&from_class, report, |d| d.take_item("edges", i)));
        }
    }
    for d in declarations.iter().rev() {
        docs.edit(&to_class, report, |doc| doc.insert("edges", None, d));
    }

    docs.finish(report);
    report.units = Some((moved, "link"));
    mentions(
        root,
        [
            format!("`{relationship}`"),
            format!("{}.{relationship}", op.from),
        ],
        report,
    );
}

/// Record an item that parses to one already where it was going, and so is written nowhere. Its
/// digits, comments or an edge's description may differ from that one's.
fn dropped(file: &str, text: String, report: &mut MigrateReport) {
    let held = report.removed.entry(file.to_string()).or_default();
    held.push(text);
}

/// Write one moved link into its new file, or say why it cannot go there.
fn place_link(
    relationship: &str,
    (id, file): (&str, &str),
    dest: &str,
    mut link: Taken,
    ends: &Ends,
    docs: &mut Docs,
    report: &mut MigrateReport,
) {
    let Some(into) = ends.to_files.get(dest) else {
        return;
    };
    let target = text_of(&link.value, "target")
        .unwrap_or_default()
        .to_string();
    let source = link.text();
    let lands = resolved(id, &target);
    if lands == dest {
        report.blocked.push(format!(
            "{file}: `{relationship}` lands on `{target}`, the instance it would move to — a node \
             cannot link to itself, so name another with --assign or drop the link"
        ));
        return;
    }
    // Most targets climb out of the class directory and read the same from another one.
    if resolved(dest, &target) != lands && !link.retarget(&relative_target(dest, &lands)) {
        report.blocked.push(format!(
            "{file}: a `{relationship}` link writes its `target:` in a form this cannot edit"
        ));
        return;
    }
    let twin = docs
        .get(into)
        .map_or(&[][..], |d| d.items("links"))
        .iter()
        .find(|l| {
            text_of(l, "relationship") == Some(relationship)
                && text_of(l, "target").is_some_and(|t| resolved(dest, t) == lands)
        });
    if let Some(twin) = twin {
        let rest = |v: &Value| {
            let mut m = v.as_mapping().cloned().unwrap_or_default();
            m.shift_remove("target");
            m
        };
        if rest(twin) != rest(&link.value) {
            report.blocked.push(format!(
                "{into}: would hold two `{relationship}` links to `{target}` that say different \
                 things — reconcile them first"
            ));
        }
        dropped(file, source, report);
        return;
    }
    docs.edit(into, report, |d| d.insert("links", None, &link));
}

impl<'a> Migration<'a> for &'a MoveProperty {
    fn kind(&self) -> Kind {
        Kind::MoveProperty
    }
    fn summary(&self) -> String {
        MoveProperty::summary(self)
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
        plan_property(at.root, at.corpus, self, report)
    }
    fn goal_changes(&self, _: Site<'_>, _: &MigrateReport) -> Vec<Change<'a>> {
        let op: &'a MoveProperty = self;
        vec![lost(
            &op.from,
            &op.property,
            format!("moved to `{}`", op.to),
        )]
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

impl<'a> Migration<'a> for &'a MoveEdge {
    fn kind(&self) -> Kind {
        Kind::MoveEdge
    }
    fn summary(&self) -> String {
        MoveEdge::summary(self)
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
        plan_edge(at.root, at.corpus, self, report)
    }
    fn goal_changes(&self, at: Site<'_>, _: &MigrateReport) -> Vec<Change<'a>> {
        let op: &'a MoveEdge = self;
        vec![Change::Edge {
            class: &op.from,
            relationship: &op.relationship,
            targets: lands(at, self, &op.from, &op.relationship),
            links: Links::All,
            what: format!("moved from `{}` to `{}`", op.from, op.to),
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
    fn render(report: &MigrateReport) -> String {
        render_edits(report, "queries")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a message calls an instance is read back as that instance (#3052).
    #[test]
    fn an_operand_names_the_instance_it_was_made_from() {
        for (id, name) in [
            ("reach/tailwater.yml", "tailwater"),
            ("reach/up/tailwater.yml", "up/tailwater"),
            ("reach/reach/tailwater.yml", "reach/reach/tailwater"),
            ("reach/reach.yml", "reach"),
            ("reach/reaches/a.yml", "reaches/a"),
            ("reach/a.yml.yml", "reach/a.yml.yml"),
        ] {
            assert_eq!(operand("reach", id), name);
            assert_eq!(read_as("reach", name), id);
        }
    }
}
