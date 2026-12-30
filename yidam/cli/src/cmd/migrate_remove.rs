//! `yidam migrate remove-property` and `migrate remove-edge`: a declaration, and everything the
//! instances hold under it, taken out (RFC-0093 §5).
//!
//! What these delete may be written nowhere else, so each value's source text goes into the
//! migration record under `removed:`, by the file it came from. The dry run prints the same.

use std::collections::BTreeSet;
use std::path::Path;

use yidam_core::yaml::Value;

use super::migrate::render_edits;
use super::migrate::{check_class, instances_of, ont_path, slash, MigrateReport};
use super::migrate::{lands, lost};
use super::migrate_blocks::Docs;
use super::migrate_move::{mentions, resolved, text_of};
use super::migrate_op::{Counted, Kind, Migration, Site};
use super::migrate_promote::source_class;
use super::rename_filters::{Change, Links};

/// `migrate remove-property`'s operands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveProperty {
    pub class: String,
    pub property: String,
}

/// `migrate remove-edge`'s operands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveEdge {
    pub class: String,
    pub relationship: String,
    /// Only the declaration that names this class, and only the links that land in it.
    pub target: Option<String>,
}

impl RemoveProperty {
    pub(crate) fn summary(&self) -> String {
        format!("`{}` from `{}`", self.property, self.class)
    }
}

impl RemoveEdge {
    pub(crate) fn summary(&self) -> String {
        match &self.target {
            Some(target) => format!("`{}` → `{target}` from `{}`", self.relationship, self.class),
            None => format!("`{}` from `{}`", self.relationship, self.class),
        }
    }
}

/// Take the items of a list block that `which` picks, by position and value, and record each one as removed.
/// Returns how many went.
pub(super) fn take_items(
    docs: &mut Docs,
    file: &str,
    block: &str,
    which: impl Fn(usize, &Value) -> bool,
    report: &mut MigrateReport,
) -> usize {
    let picked: Vec<usize> = docs.get(file).map_or_else(Vec::new, |d| {
        let items = d.items(block);
        (0..items.len()).filter(|&i| which(i, &items[i])).collect()
    });
    let mut taken = vec![];
    for i in picked.into_iter().rev() {
        taken.extend(docs.edit(file, report, |d| d.take_item(block, i)));
    }
    let n = taken.len();
    if n > 0 {
        let held = report.removed.entry(file.to_string()).or_default();
        held.extend(taken.into_iter().rev().map(|t| t.text()));
    }
    n
}

pub(super) fn plan_property(
    root: &Path,
    corpus: &Path,
    op: &RemoveProperty,
    report: &mut MigrateReport,
) {
    let property = op.property.as_str();
    if !check_class(corpus, &op.class, report) {
        return;
    }
    source_class(corpus, &op.class, property, report);
    if !report.blocked.is_empty() {
        return;
    }
    let mut docs = Docs::default();
    let Some(class) = docs.read(root, &ont_path(corpus, &op.class), report) else {
        return;
    };
    let mut values = 0;
    for path in instances_of(corpus, &op.class) {
        let Some(file) = docs.read(root, &path, report) else {
            continue;
        };
        if let Some(Some(taken)) = docs.edit(&file, report, |d| d.take_property(property)) {
            values += 1;
            report.removed.entry(file).or_default().push(taken.text());
        }
    }
    let named = |_: usize, p: &Value| text_of(p, "name") == Some(property);
    if take_items(&mut docs, &class, "properties", named, report) == 0 && report.blocked.is_empty()
    {
        report.blocked.push(format!(
            "{class}: declares `{property}` in a form this cannot edit"
        ));
    }
    docs.finish(report);
    report.units = Some((values, "value"));
    mentions(
        root,
        [format!("`{property}`"), format!("{}.{property}", op.class)],
        report,
    );
}

pub(super) fn plan_edge(root: &Path, corpus: &Path, op: &RemoveEdge, report: &mut MigrateReport) {
    if !check_class(corpus, &op.class, report) {
        return;
    }
    let mut docs = Docs::default();
    let Some(class) = docs.read(root, &ont_path(corpus, &op.class), report) else {
        return;
    };
    let relationship = op.relationship.as_str();
    let named = |e: &Value| text_of(e, "relationship") == Some(relationship);
    let is_in = |e: &Value| text_of(e, "direction") == Some("in");
    let at = |e: &Value| {
        let target = text_of(e, "target");
        op.target.is_none() || target == op.target.as_deref()
    };
    let declared = docs
        .get(&class)
        .map_or_else(Vec::new, |d| d.items("edges").to_vec());
    let targets: BTreeSet<String> = declared
        .iter()
        .filter(|e| named(e) && !is_in(e) && at(e))
        .filter_map(|e| text_of(e, "target").map(String::from))
        .collect();
    if targets.is_empty() {
        let authors: Vec<String> = declared
            .iter()
            .filter(|e| named(e) && is_in(e) && at(e))
            .filter_map(|e| text_of(e, "target").map(|t| format!("`{t}`")))
            .collect();
        let to = op.target.as_ref().map(|t| format!(" → `{t}`"));
        report.blocked.push(if authors.is_empty() {
            format!(
                "`{}` declares no relationship `{relationship}`{}",
                op.class,
                to.unwrap_or_default()
            )
        } else {
            format!(
                "`{}` declares `{relationship}` `direction: in`: {} authors it — remove it from \
                 there",
                op.class,
                authors.join(" and ")
            )
        });
        return;
    }

    let mut links = 0;
    for path in instances_of(corpus, &op.class) {
        let Some(file) = docs.read(root, &path, report) else {
            continue;
        };
        let id = slash(path.strip_prefix(corpus).unwrap_or(&path));
        let lands = |link: &Value| match (&op.target, text_of(link, "target")) {
            (None, _) => true,
            (Some(class), Some(t)) => resolved(&id, t).split('/').next() == Some(class),
            (Some(_), None) => false,
        };
        let which = |_: usize, link: &Value| named(link) && lands(link);
        links += take_items(&mut docs, &file, "links", which, report);
    }
    take_items(
        &mut docs,
        &class,
        "edges",
        |_, e| named(e) && !is_in(e) && at(e),
        report,
    );
    // The mirror at the other end, which for an edge from a class to itself is in this file.
    for target in &targets {
        let path = ont_path(corpus, target);
        if !path.is_file() {
            continue;
        }
        let Some(file) = docs.read(root, &path, report) else {
            continue;
        };
        let mirror = |_: usize, e: &Value| {
            named(e) && is_in(e) && text_of(e, "target") == Some(op.class.as_str())
        };
        take_items(&mut docs, &file, "edges", mirror, report);
    }
    docs.finish(report);
    report.units = Some((links, "link"));
    mentions(
        root,
        [
            format!("`{relationship}`"),
            format!("{}.{relationship}", op.class),
        ],
        report,
    );
}

/// The removed values, as the dry run prints them.
pub(super) fn render(report: &MigrateReport) -> String {
    if report.removed.is_empty() {
        return String::new();
    }
    let held = match report.applied {
        true => "kept in the migration record",
        false => "to be kept in the migration record",
    };
    let mut out = format!("\nRemoved, and {held}:\n");
    for (file, values) in &report.removed {
        out.push_str("  ");
        out.push_str(file);
        out.push('\n');
        for line in values.iter().flat_map(|v| v.lines()) {
            out.push_str("    ");
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

impl<'a> Migration<'a> for &'a RemoveProperty {
    fn kind(&self) -> Kind {
        Kind::RemoveProperty
    }
    fn summary(&self) -> String {
        RemoveProperty::summary(self)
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
        let op: &'a RemoveProperty = self;
        vec![lost(&op.class, &op.property, "was removed".to_string())]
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

impl<'a> Migration<'a> for &'a RemoveEdge {
    fn kind(&self) -> Kind {
        Kind::RemoveEdge
    }
    fn summary(&self) -> String {
        RemoveEdge::summary(self)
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
        let op: &'a RemoveEdge = self;
        let from = format!("was removed from `{}`", op.class);
        let (targets, links, what) = match &op.target {
            Some(t) => {
                let what = format!("{from} where it targets `{t}`");
                (vec![t.clone()], Links::Landing, what)
            }
            None => (
                lands(at, self, &op.class, &op.relationship),
                Links::All,
                from,
            ),
        };
        vec![Change::Edge {
            class: &op.class,
            relationship: &op.relationship,
            targets,
            links,
            what,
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
