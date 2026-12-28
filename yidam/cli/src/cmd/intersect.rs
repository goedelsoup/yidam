//! `yidam intersect`: one corpus's rules, read against another corpus through a role
//! (RFC-0079, Phases 2 to 4, 6 and 8: #2118, #2119, #2120, #2122 and #2124).
//!
//! A **role** is a directory in the rule corpus, `.yidam/roles/<role>/`, whose `role.toml`
//! declares abstract classes, their typed properties, and the relationships between them. The
//! rule corpus's **norms** are ordinary nodes of the class the role names, and each carries a
//! `selects` query written in the role's vocabulary. A **binding**,
//! `.yidam/intersections/<name>.toml`, is authored by the host and says how a **subject**
//! corpus fills the role.
//!
//! Phase 2 answers one question: which subject nodes does each norm apply to, and what
//! could not be asked. It does it with the query checker and executor `query` already has.
//! A role becomes a schema the checker reads, so a norm is typechecked with no subject in
//! sight. A norm's `selects` is translated into the subject's names, one query per
//! combination of subject classes, and each translation passes the subject's own check before
//! it runs. No executor is written here, and nothing is written to disk.
//!
//! Phase 3 evaluates a norm's `judges` module over the reduct of what the norm selected
//! ([`reduct`]), and holds the module to the equivariance law ([`judge`]): each selected node
//! is `satisfied`, `violated` or `undetermined`, and a module that breaks the law, or fails
//! any other way, gives no verdict at all and is listed under `failures`.
//!
//! Phase 4 evaluates a norm's `measures` script over the same reduct ([`measure`]) and holds
//! its rows to the same law: each selected node may carry named quantities, and a script that
//! fails gives none. A build without `calculators-gluon` evaluates no script and reports the
//! measure `declined`, which is not a failure.
//!
//! Phase 8 (#2124) lets `run --land` commit what a run returned ([`land`]): one record per
//! binding, each row naming the files and pins it rests on. Every other invocation still
//! writes nothing.
//!
//! Phase 6 (#2122) reads a subject against several layers at once. Each layer is evaluated
//! alone, and the host's `[[precedence]]` marks a preempted verdict, or quantity (RFC-0087
//! §5), without changing it.
//! Nodes that norms of two layers select with no precedence between them are listed under
//! `overlaps`, and not judged.
//!
//! This file holds the command's arguments, its entry point and `check`. The rest is in modules:
//!
//! - [`decl`]: `role.toml`, a fixture and a binding as written, and where a host keeps them.
//! - [`pins`]: a dependency seat held to `tonpa.lock`.
//! - [`opened`]: a corpus read for this command, from disk or a commit's tree.
//! - [`role`]: a role, its norms and its fixtures, loaded and checked.
//! - [`binding`]: a binding, its layers held to their role and subject, and the corpora it reads.
//! - [`report`]: the rows and reports `--format json` writes.
//! - [`evaluate`]: a role over its fixtures, and a binding over its subject.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, Result};
use clap::Subcommand;

use crate::report::Format;

mod binding;
pub(crate) mod collate;
mod decl;
pub(crate) mod diff;
mod evaluate;
mod judge;
#[cfg(test)]
pub(crate) mod keys;
pub(crate) mod land;
pub(crate) mod maps;
mod measure;
mod opened;
mod pins;
mod reduct;
mod report;
mod role;

pub(crate) use binding::Seats;
pub(crate) use decl::{binding_file, binding_names, collation_names};
use decl::{shape_on_disk, BindingFile, PrecedenceDecl, Shape};
use evaluate::{evaluate_binding, evaluate_role, LayerOutcome};
use opened::{node_id, Opened};
use report::{
    CheckReport, Failure, NormRef, NormRow, OverlapRow, ParameterRow, PreemptionRow, QuantityRow,
    RoleRow, RunReport, SummaryRow, VerdictRow, ViolationRow,
};
use role::load_roles;

#[derive(Debug, Subcommand)]
pub enum IntersectCommand {
    /// Check every role against its fixtures, every binding against its subject, and every
    /// collation against each of its seats
    ///
    /// With a name, checks that one binding or collation. Exits nonzero on a load error, a
    /// norm the role or a subject refuses, a seat that could not be read, or any gap.
    Check {
        /// A binding or a collation under `.yidam/intersections/`, without `.toml`
        name: Option<String>,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Say which subject nodes each norm of a binding applies to, and what could not be asked
    ///
    /// Exits nonzero on a load error or a norm that could not be evaluated, and not on a gap.
    /// Exits 1 on a `violated` verdict too, where the binding sets `fail_on_violated = true`.
    /// Writes nothing unless `--land` is given.
    Run {
        /// A binding under `.yidam/intersections/`, without `.toml`
        name: String,
        /// Commit the rows as `.yidam/runs/intersect/<name>/record.json`, each with the files
        /// and pins it rests on. Refused unless every seat is pinned or committed
        #[arg(long)]
        land: bool,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Read a binding at two commits of the host and say which bound nodes entered, left or
    /// moved
    ///
    /// Each commit is read from its tree, and neither is checked out. A node is the same node
    /// at both when its path is, or when it moved with `yidam rename`. Refuses a live path
    /// seat and a dependency seat whose pin differs between the two. Writes nothing.
    Diff {
        /// A binding under `.yidam/intersections/`, without `.toml`
        name: String,
        /// Two commits of the host, `<base>..<head>`
        range: String,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Read one role against many seats and print one table: a row per norm, a column per
    /// seat
    ///
    /// Reads a collation, `[template]` and `[[seats]]`, and evaluates the template once per
    /// seat as `run` would evaluate a binding with that seat as its subject. Exits nonzero on
    /// a load error, a seat that could not be read, or a norm that could not be evaluated,
    /// and not on a gap. Writes nothing unless `--land` is given.
    Collate {
        /// A collation under `.yidam/intersections/`, without `.toml`
        name: String,
        /// Commit the table as `.yidam/runs/intersect/<name>/record.json`, a row per cell with
        /// the files and pins it rests on. Refused unless every seat is pinned or committed,
        /// and every cell was evaluated
        #[arg(long)]
        land: bool,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
}

/// `yidam intersect`'s arguments.
#[derive(clap::Args, Debug)]
pub struct IntersectArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(subcommand)]
    sub: IntersectCommand,
}

impl IntersectArgs {
    /// Run `yidam intersect` as these arguments ask.
    pub fn run(self) -> Result<()> {
        run(self.root.as_deref(), self.sub)
    }
}

pub fn run(root: Option<&Path>, sub: IntersectCommand) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    crate::paths::require_yidam_repo(&root)?;
    match sub {
        IntersectCommand::Check { name, format } => check_command(&root, name.as_deref(), format),
        IntersectCommand::Run {
            name,
            land: true,
            format,
        } => land::run(&root, &name, format),
        IntersectCommand::Diff {
            name,
            range,
            format,
        } => diff::run(&root, &name, &range, format),
        IntersectCommand::Collate {
            name,
            land: true,
            format,
        } => land::run_collation(&root, &name, format),
        IntersectCommand::Collate { name, format, .. } => {
            let report = collate::evaluate(&root, &name)?;
            let passed = report.failures.is_empty();
            crate::report::gate(&root, format, report, passed, collate::print)
        }
        IntersectCommand::Run { name, format, .. } => {
            let (report, _) = evaluate_binding(&root, &name)?;
            let passed = report.passed();
            crate::report::gate(&root, format, report, passed, print_run)
        }
    }
}

/// A binding that loads and names something its corpora do not hold. A rename or a deletion in
/// one of them is enough to cause it, so it is a verdict on the repository and exits 1, where a
/// binding that contradicts itself is a load error and exits 2 (RFC-0079, the amendment on
/// missing names; #2596).
fn names_missing(why: String) -> anyhow::Error {
    crate::report::GateFailed::saying(why).into()
}

// ── precedence and overlaps (RFC-0079 §10) ─────────────────────────────────────

/// One side of a `[[precedence]]` entry: a layer, or one norm in it.
#[derive(Debug, PartialEq, Eq)]
struct Side {
    layer: String,
    norm: Option<String>,
}

impl Side {
    /// `<layer>` or `<layer>:<norm>`, split on the first `:`.
    fn parse(text: &str) -> Self {
        match text.split_once(':') {
            Some((layer, norm)) => Self {
                layer: layer.to_string(),
                norm: Some(norm.to_string()),
            },
            None => Self {
                layer: text.to_string(),
                norm: None,
            },
        }
    }

    fn covers(&self, layer: &str, norm: &str) -> bool {
        self.layer == layer && self.norm.as_deref().is_none_or(|n| n == norm)
    }
}

/// A norm's name: its id without the class. The class is the rule corpus's own word for a rule,
/// so `control/retention` in one layer and `rule/retention` in another are the same norm. All
/// that follows the class is the name, directories included: `control/s/x` is `s/x`.
fn norm_name(id: &str) -> &str {
    id.split_once('/').map_or(id, |(_, name)| name)
}

/// `id` with its class left blank: `/s/x` for `control/s/x`. It stands for a norm of that name in
/// a layer whose class is not known, and [`norm_name`] reads the same name from it.
fn classless(id: &str) -> &str {
    id.find('/').and_then(|at| id.get(at..)).unwrap_or(id)
}

/// The two sides of a `[[precedence]]` entry, as the binding writes them.
#[derive(Debug)]
struct Sides {
    over: Side,
    by: Side,
}

impl Sides {
    fn parse(decl: &PrecedenceDecl) -> Self {
        Self {
            over: Side::parse(&decl.over),
            by: Side::parse(&decl.by),
        }
    }

    /// Whether this entry puts the norm `by` before the norm `over`, each a `(layer, id)`. A side
    /// that names only its layer stands for the norm of the same name as the other side's
    /// (#2769), so only an entry that names a norm on each side pairs two of different names.
    fn pairs(&self, over: (&str, &str), by: (&str, &str)) -> bool {
        self.over.covers(over.0, over.1)
            && self.by.covers(by.0, by.1)
            && ((self.over.norm.is_some() && self.by.norm.is_some())
                || norm_name(over.1) == norm_name(by.1))
    }
}

/// Refuse `[[precedence]]` entries that lead back to where they began (#2761). Each verdict in
/// such a circle is preempted by the next, so the binding names no side the host follows.
///
/// The binding alone shows it, so this is a load error whatever the layers judge today. An entry
/// naming no layer, or one layer twice, is left to [`refuse_sides`], which says so.
fn refuse_circle(file: &str, decls: &[PrecedenceDecl], layers: &BTreeSet<String>) -> Result<()> {
    let entries: Vec<(Sides, &PrecedenceDecl)> = decls
        .iter()
        .map(|d| (Sides::parse(d), d))
        .filter(|(s, _)| {
            s.over.layer != s.by.layer
                && layers.contains(&s.over.layer)
                && layers.contains(&s.by.layer)
        })
        .collect();
    let steps = steps(&entries);
    let Some(circle) = (0..entries.len()).find_map(|start| circle_from(&steps, start)) else {
        return Ok(());
    };
    let entries: String = circle
        .iter()
        .filter_map(|i| entries.get(*i))
        .map(|(_, d)| format!("\n  over = \"{}\", by = \"{}\"", d.over, d.by))
        .collect();
    Err(Circle(format!(
        "{file}: these [[precedence]] entries form a circle, so a node they all reach would have \
         no verdict this repository follows:{entries}"
    ))
    .into())
}

/// What [`refuse_circle`] found. What to do about it depends on where the binding was read: a
/// file can be edited, and a commit cannot. So whoever read it says, with [`Circle::advise`].
#[derive(Debug)]
pub(crate) struct Circle(String);

impl std::fmt::Display for Circle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Circle {}

impl Circle {
    /// `e` with `advice` on a line of its own where it is a circle, and as it was otherwise.
    pub(crate) fn advise(e: anyhow::Error, advice: &str) -> anyhow::Error {
        match e.downcast_ref::<Self>() {
            Some(circle) => anyhow::anyhow!("{circle}\n{advice}"),
            None => e,
        }
    }
}

/// A norm as the binding alone shows it: a layer, and an id, which may be [`classless`].
type Place<'a> = (&'a str, &'a str);

/// Where one entry leads from one norm: the entry, the `over` norm and the `by` norm.
type Step<'a> = (usize, Place<'a>, Place<'a>);

/// Every step the entries take between the norms they could meet at. A layer's norms are not
/// read here, so a layer named bare is taken to have a norm of each name any entry gives, and
/// one more that none does.
fn steps<'a>(entries: &'a [(Sides, &PrecedenceDecl)]) -> Vec<Step<'a>> {
    let sides = || entries.iter().flat_map(|(s, _)| [&s.over, &s.by]);
    let mut norms: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for side in sides() {
        let ids = norms.entry(side.layer.as_str()).or_default();
        ids.extend(side.norm.as_deref());
    }
    let stand_ins: BTreeSet<&str> = sides()
        .filter_map(|s| s.norm.as_deref().map(classless))
        .chain([""])
        .collect();
    for ids in norms.values_mut() {
        let named: BTreeSet<&str> = ids.iter().map(|id| norm_name(id)).collect();
        ids.extend(stand_ins.iter().filter(|id| !named.contains(norm_name(id))));
    }
    let of = |side: &'a Side| -> Vec<Place<'a>> {
        match &side.norm {
            Some(id) => vec![(side.layer.as_str(), id.as_str())],
            None => norms
                .get(side.layer.as_str())
                .into_iter()
                .flatten()
                .map(|id| (side.layer.as_str(), *id))
                .collect(),
        }
    };
    let mut steps = Vec::new();
    for (i, (entry, _)) in entries.iter().enumerate() {
        let bys = of(&entry.by);
        for over in of(&entry.over) {
            for by in bys.iter().filter(|by| entry.pairs(over, **by)) {
                steps.push((i, over, *by));
            }
        }
    }
    steps
}

/// The shortest circle that starts with the entry `start`: the entries in it, in the order each
/// leads to the next, and each once. [`Sides::pairs`] says where an entry leads, as it says
/// which rows one marks, so what is refused is what the report could not follow.
fn circle_from(steps: &[Step<'_>], start: usize) -> Option<Vec<usize>> {
    let mut shortest: Option<Vec<usize>> = None;
    for (_, first, next) in steps.iter().filter(|(i, _, _)| *i == start) {
        let mut seen = BTreeSet::from([*next]);
        let mut paths = VecDeque::from([(*next, vec![start])]);
        while let Some((at, path)) = paths.pop_front() {
            if at == *first {
                if shortest.as_ref().is_none_or(|s| path.len() < s.len()) {
                    shortest = Some(path);
                }
                break;
            }
            for (i, _, by) in steps.iter().filter(|(_, over, _)| *over == at) {
                if seen.insert(*by) {
                    let mut path = path.clone();
                    if !path.contains(i) {
                        path.push(*i);
                    }
                    paths.push_back((*by, path));
                }
            }
        }
    }
    shortest
}

/// A `[[precedence]]` entry, checked against the layers and the host's corpus.
struct Precedence {
    sides: Sides,
    because: String,
}

impl Precedence {
    /// Whether this entry stands between these two norms, either way round.
    fn between(&self, a: &NormRef, b: &NormRef) -> bool {
        let (a, b) = ((&*a.layer, &*a.norm), (&*b.layer, &*b.norm));
        self.sides.pairs(a, b) || self.sides.pairs(b, a)
    }
}

/// Each `[[precedence]]` entry's sides must be in two different layers of this binding. The
/// binding alone shows it, so either fault is a load error.
fn refuse_sides(file: &str, binding: &BindingFile) -> Result<()> {
    let layers: Vec<&str> = binding
        .layers
        .iter()
        .map(|l| l.name.as_deref().unwrap_or(&l.corpus))
        .collect();
    for decl in &binding.precedence {
        let Sides { over, by } = Sides::parse(decl);
        for (key, text, side) in [("over", &decl.over, &over), ("by", &decl.by, &by)] {
            if !layers.contains(&side.layer.as_str()) {
                bail!(
                    "{file}: [[precedence]] {key} = \"{text}\" names no layer of this binding \
                     (its layers are {})",
                    layers
                        .iter()
                        .map(|l| format!("`{l}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
        }
        if over.layer == by.layer {
            bail!(
                "{file}: [[precedence]] over = \"{}\" and by = \"{}\" are both in layer `{}`; \
                 precedence is between layers, and each layer is evaluated alone",
                decl.over,
                decl.by,
                over.layer
            );
        }
    }
    Ok(())
}

/// Each entry, read against the corpora once [`refuse_sides`] has passed it: a norm its side
/// names must be in that layer, and its `because` must be a node in the host's own corpus. One
/// that is not there is [`names_missing`].
/// An entry whose sides share no norm is kept and preempts nothing: [`pairs_nothing`] says so.
fn resolve_precedence(
    file: &str,
    decls: &[PrecedenceDecl],
    outcomes: &[LayerOutcome],
    host: Option<&Opened>,
) -> Result<Vec<Precedence>> {
    let host_nodes: BTreeSet<String> = host
        .map(|h| h.nodes.iter().map(|n| node_id(n, &h.corpus_dir)).collect())
        .unwrap_or_default();
    let mut resolved = Vec::new();
    for decl in decls {
        let sides = Sides::parse(decl);
        for (key, text, side) in [
            ("over", &decl.over, &sides.over),
            ("by", &decl.by, &sides.by),
        ] {
            if let Some(norm) = &side.norm {
                let holds =
                    |o: &LayerOutcome| o.row.name == side.layer && o.basis.norms.contains_key(norm);
                if !outcomes.iter().any(holds) {
                    return Err(names_missing(format!(
                        "{file}: [[precedence]] {key} = \"{text}\": layer `{}` has no norm \
                         `{norm}`",
                        side.layer
                    )));
                }
            }
        }
        if !host_nodes.contains(&decl.because) {
            return Err(names_missing(format!(
                "{file}: [[precedence]] because = \"{}\" is not a node in this repository's \
                 corpus; the host's reason for following one layer over another is a node of \
                 its own",
                decl.because
            )));
        }
        resolved.push(Precedence {
            sides,
            because: decl.because.clone(),
        });
    }
    Ok(resolved)
}

/// The warning for an entry that preempts nothing because no norm of one layer has the name of
/// a norm on its other side. Not a refusal: a binding that loads today still does, and either
/// corpus can add the norm later.
fn pairs_nothing(file: &str, decl: &PrecedenceDecl, outcomes: &[LayerOutcome]) -> Option<String> {
    let sides = Sides::parse(decl);
    let norms = |layer: &str| {
        let found = outcomes.iter().find(|o| o.row.name == layer);
        found.map(|o| o.basis.norms.keys()).into_iter().flatten()
    };
    let (over, by) = (sides.over.layer.as_str(), sides.by.layer.as_str());
    let paired = norms(over).any(|o| norms(by).any(|b| sides.pairs((over, o), (by, b))));
    (!paired).then(|| {
        format!(
            "warning: {file}: [[precedence]] over = \"{}\" and by = \"{}\" preempts nothing: a \
             layer's name alone stands for the norm of the same name in the other layer, and \
             there is none. Name a norm on each side, as `<layer>:<norm>`.",
            decl.over, decl.by
        )
    })
}

/// Where two norms an entry pairs judge one node, the `over` side's verdict there gains
/// `preempted_by`; where both measure one node, each of its quantities there does (RFC-0087
/// §5). A verdict is preempted only by a verdict and a quantity only by a quantity, and a
/// quantity is matched by its node, not its name. No row is removed and nothing changes value.
fn preempt(norms: &mut [NormRow], precedence: &[Precedence]) {
    let judged = marks(norms, precedence, |n| {
        n.verdicts
            .iter()
            .flatten()
            .map(|v| v.node.clone())
            .collect()
    });
    let measured = marks(norms, precedence, |n| {
        n.quantities
            .iter()
            .flatten()
            .map(|q| q.node.clone())
            .collect()
    });
    for (i, node, mark) in judged {
        let rows = norms.get_mut(i).and_then(|n| n.verdicts.as_mut());
        for row in rows.into_iter().flatten().filter(|v| v.node == node) {
            annotate(&mut row.preempted_by, mark.clone());
        }
    }
    for (i, node, mark) in measured {
        let rows = norms.get_mut(i).and_then(|n| n.quantities.as_mut());
        for row in rows.into_iter().flatten().filter(|q| q.node == node) {
            annotate(&mut row.preempted_by, mark.clone());
        }
    }
}

/// Each `(norm index, node, mark)` where an entry's `over` norm and a `by` norm both have a row
/// of one kind on the node: `rows` names the nodes a norm has a row of that kind on.
fn marks(
    norms: &[NormRow],
    precedence: &[Precedence],
    rows: impl Fn(&NormRow) -> BTreeSet<String>,
) -> Vec<(usize, String, PreemptionRow)> {
    let mut found = Vec::new();
    for (i, over) in norms.iter().enumerate() {
        let ours = rows(over);
        if ours.is_empty() {
            continue;
        }
        for entry in precedence {
            let pairs = |by: &&NormRow| {
                let sides = &entry.sides;
                sides.pairs((&over.layer, &over.norm), (&by.layer, &by.norm))
            };
            for by in norms.iter().filter(pairs) {
                for node in ours.intersection(&rows(by)) {
                    found.push((
                        i,
                        node.clone(),
                        PreemptionRow {
                            layer: by.layer.clone(),
                            norm: by.norm.clone(),
                            because: entry.because.clone(),
                        },
                    ));
                }
            }
        }
    }
    found
}

/// Add `mark` once, keeping the list in one order whatever the order of `[[layers]]`.
fn annotate(list: &mut Vec<PreemptionRow>, mark: PreemptionRow) {
    if let Err(at) = list.binary_search(&mark) {
        list.insert(at, mark);
    }
}

/// Every node that norms of two layers select with no entry between them, with those norms in
/// the report's order. Whether they disagree is not something the binary can know.
fn overlaps(norms: &[NormRow], precedence: &[Precedence]) -> Vec<OverlapRow> {
    let mut by_node: BTreeMap<&str, Vec<NormRef>> = BTreeMap::new();
    for n in norms {
        for node in &n.applies_to {
            by_node.entry(node.as_str()).or_default().push(NormRef {
                layer: n.layer.clone(),
                norm: n.norm.clone(),
            });
        }
    }
    let mut rows = Vec::new();
    for (node, selecting) in by_node {
        let mut listed = vec![false; selecting.len()];
        for (i, a) in selecting.iter().enumerate() {
            for (j, b) in selecting.iter().enumerate().skip(i + 1) {
                if a.layer != b.layer && !precedence.iter().any(|e| e.between(a, b)) {
                    listed[i] = true;
                    listed[j] = true;
                }
            }
        }
        let norms: Vec<NormRef> = selecting
            .into_iter()
            .zip(listed)
            .filter_map(|(n, l)| l.then_some(n))
            .collect();
        if !norms.is_empty() {
            rows.push(OverlapRow {
                node: node.to_string(),
                norms,
            });
        }
    }
    rows
}

/// Every `violated` verdict the host follows, in the report's order. One that is
/// `preempted_by` another is left out: the host has said it goes by the other side there.
fn violations(norms: &[NormRow]) -> Vec<ViolationRow> {
    norms
        .iter()
        .flat_map(|n| {
            n.verdicts
                .iter()
                .flatten()
                .filter(|v| v.verdict == judge::Verdict::Violated.as_str())
                .filter(|v| v.preempted_by.is_empty())
                .map(|v| ViolationRow {
                    layer: n.layer.clone(),
                    norm: n.norm.clone(),
                    node: v.node.clone(),
                })
        })
        .collect()
}

fn check_command(root: &Path, name: Option<&str>, format: Format) -> Result<()> {
    let (roles, names, collations) = match name {
        Some(name) if shape_on_disk(root, name) == Some(Shape::Collation) => {
            (Vec::new(), Vec::new(), vec![name.to_string()])
        }
        Some(name) => (Vec::new(), vec![name.to_string()], Vec::new()),
        None => {
            let host = Opened::host(root);
            let roles = load_roles(&host)?;
            (
                roles.iter().map(evaluate_role).collect(),
                binding_names(root)?,
                collation_names(root)?,
            )
        }
    };
    // Every binding is read before one that names something missing fails the check, so a load
    // error in any of them is not hidden behind it.
    let mut missing = Vec::new();
    let intersections = resolved(
        names.iter().map(|n| {
            // `check` asks whether the binding is sound, so what fails a `run` is not its to say.
            evaluate_binding(root, n).map(|(report, _)| RunReport {
                violations: None,
                ..report
            })
        }),
        &mut missing,
    )?;
    let collations = resolved(
        collations.iter().map(|n| collate::evaluate(root, n)),
        &mut missing,
    )?;
    let passed = roles.iter().all(|r: &RoleRow| r.failures.is_empty())
        && intersections
            .iter()
            .all(|r| r.failures.is_empty() && r.gaps.is_empty())
        && collations
            .iter()
            .all(|c| c.failures.is_empty() && c.gaps.is_empty())
        && missing.is_empty();
    let report = CheckReport {
        roles,
        intersections,
        collations,
        passed,
    };
    if missing.is_empty() {
        return crate::report::gate(root, format, report, passed, print_check);
    }
    crate::report::finish(root, format, report, |r| {
        // With nothing else read, the text would say this repository has no bindings.
        if !r.is_empty() {
            print_check(r);
        }
    })?;
    Err(names_missing(missing.join("\n")))
}

/// The reports among `read`, with what each binding [`names_missing`] added to `missing`. Any
/// other error ends the check.
fn resolved<R>(read: impl Iterator<Item = Result<R>>, missing: &mut Vec<String>) -> Result<Vec<R>> {
    let mut reports = Vec::new();
    for r in read {
        match r {
            Ok(report) => reports.push(report),
            Err(e) if e.downcast_ref::<crate::report::GateFailed>().is_some() => {
                missing.push(format!("{e:#}"))
            }
            Err(e) => return Err(e),
        }
    }
    Ok(reports)
}

// ── text ──────────────────────────────────────────────────────────────────────

fn print_failures(failures: &[Failure]) {
    if failures.is_empty() {
        return;
    }
    println!("  failures:");
    for f in failures {
        let mut at = String::new();
        if let Some(fixture) = &f.fixture {
            let _ = write!(at, " on fixture `{fixture}`");
        }
        if let Some(rule) = &f.rule {
            let _ = write!(at, " in `{rule}`");
        }
        println!(
            "    {}: `{}` refused{at} ({}): {}",
            f.norm, f.query, f.code, f.message
        );
    }
}

/// A quantity's value as a line of text writes it: a text bare, anything else as JSON.
fn plain(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// The selected nodes, each with its verdict where the norm was judged and its quantities
/// where it was measured, and then the measure's summary.
fn print_selected(
    indent: &str,
    applies_to: &[String],
    verdicts: Option<&[VerdictRow]>,
    quantities: Option<&[QuantityRow]>,
    summary: &[SummaryRow],
) {
    let by_node: BTreeMap<&str, &VerdictRow> = verdicts
        .unwrap_or_default()
        .iter()
        .map(|v| (v.node.as_str(), v))
        .collect();
    for node in applies_to {
        let mut line = format!("{indent}{node}");
        if let Some(v) = by_node.get(node.as_str()) {
            let _ = write!(line, "  {}", v.verdict);
            preempted(&mut line, &v.preempted_by);
        }
        for q in quantities
            .unwrap_or_default()
            .iter()
            .filter(|q| &q.node == node)
        {
            let _ = write!(line, "  {}={}", q.name, plain(&q.value));
            preempted(&mut line, &q.preempted_by);
        }
        println!("{line}");
    }
    if !summary.is_empty() {
        let said: Vec<String> = summary
            .iter()
            .map(|s| format!("{}={}", s.name, plain(&s.value)))
            .collect();
        println!("{indent}summary: {}", said.join(", "));
    }
}

/// The parameters a norm holds, on a line of their own.
fn print_parameters(indent: &str, parameters: &[ParameterRow]) {
    if !parameters.is_empty() {
        let held: Vec<String> = parameters
            .iter()
            .map(|p| format!("{}={}", p.name, plain(&p.value)))
            .collect();
        println!("{indent}parameters: {}", held.join(", "));
    }
}

/// A row's `preempted_by`, after the verdict or quantity it annotates.
fn preempted(line: &mut String, by: &[PreemptionRow]) {
    for p in by {
        let _ = write!(
            line,
            "  preempted by {}:{} (because {})",
            p.layer, p.norm, p.because
        );
    }
}

/// A declined measure, on a line of its own.
fn print_declined(indent: &str, declined: Option<&str>) {
    if let Some(reason) = declined {
        println!("{indent}measures declined: {reason}");
    }
}

fn print_run(report: &RunReport) {
    for layer in &report.layers {
        let named = match layer.name == layer.corpus {
            true => format!("`{}`", layer.corpus),
            false => format!("`{}` (`{}`)", layer.name, layer.corpus),
        };
        println!(
            "{}: subject `{}` ({}), layer {named} role `{}` ({})",
            report.intersection, report.subject.corpus, report.subject.pin, layer.role, layer.pin
        );
    }
    // A layer's name before each norm only where there is more than one to tell apart.
    let several = report.layers.len() > 1;
    for norm in &report.norms {
        println!();
        let id = match several {
            true => format!("{}:{}", norm.layer, norm.norm),
            false => norm.norm.clone(),
        };
        match norm.unasked.is_empty() {
            true => println!("  {id}  {}", norm.alignment),
            false => println!(
                "  {id}  {} (unasked: {})",
                norm.alignment,
                norm.unasked.join(", ")
            ),
        }
        print_parameters("    ", &norm.parameters);
        if norm.applies_to.is_empty() && norm.alignment != "unaligned" {
            println!("    (applies to nothing)");
        }
        print_selected(
            "    ",
            &norm.applies_to,
            norm.verdicts.as_deref(),
            norm.quantities.as_deref(),
            &norm.summary,
        );
        print_declined("    ", norm.declined.as_deref());
    }
    if !report.overlaps.is_empty() {
        println!();
        println!("  overlaps (each norm meets one of another layer with no precedence between them; listed, not judged):");
        for overlap in &report.overlaps {
            let norms: Vec<String> = overlap
                .norms
                .iter()
                .map(|n| format!("{}:{}", n.layer, n.norm))
                .collect();
            println!("    {}  {}", overlap.node, norms.join(", "));
        }
    }
    if !report.gaps.is_empty() {
        println!();
        println!("  gaps:");
        for gap in &report.gaps {
            let mut line = format!("    {}", gap.kind);
            if let Some(term) = gap.text_term() {
                let _ = write!(line, "  {term}");
            }
            if let Some(sc) = &gap.subject_class {
                let _ = write!(line, "  on {sc}");
            }
            if !gap.nodes.is_empty() {
                let _ = write!(line, "  at {}", gap.nodes.join(", "));
            }
            if !gap.norms.is_empty() {
                let _ = write!(line, "  ({})", gap.norms.join(", "));
            }
            println!("{line}");
        }
    }
    if !report.failures.is_empty() {
        println!();
    }
    print_failures(&report.failures);
    let violations = report.violations.as_deref().unwrap_or_default();
    if !violations.is_empty() {
        println!();
        println!("  violations (this binding sets fail_on_violated, so each fails the run):");
        for v in violations {
            println!("    {}  {}:{}", v.node, v.layer, v.norm);
        }
    }
}

fn print_check(report: &CheckReport) {
    if report.is_empty() {
        println!("No roles under .yidam/roles/ and no bindings under .yidam/intersections/.");
        return;
    }
    for role in &report.roles {
        println!("role `{}`: {}", role.role, role.description);
        for norm in &role.norms {
            println!("  {}", norm.norm);
            print_parameters("    ", &norm.parameters);
            for fixture in &norm.fixtures {
                let ruled = fixture.verdicts.is_some()
                    || fixture.quantities.is_some()
                    || !fixture.summary.is_empty();
                match (fixture.applies_to.is_empty(), ruled) {
                    (true, false) => println!("    {}: nothing", fixture.fixture),
                    (false, false) => {
                        println!("    {}: {}", fixture.fixture, fixture.applies_to.join(", "))
                    }
                    (empty, true) => {
                        match empty {
                            true => println!("    {}: nothing", fixture.fixture),
                            false => println!("    {}:", fixture.fixture),
                        }
                        print_selected(
                            "      ",
                            &fixture.applies_to,
                            fixture.verdicts.as_deref(),
                            fixture.quantities.as_deref(),
                            &fixture.summary,
                        );
                    }
                }
            }
            // Said once: what declines one fixture's measure declines every fixture's.
            print_declined(
                "    ",
                norm.fixtures.iter().find_map(|f| f.declined.as_deref()),
            );
        }
        print_failures(&role.failures);
        println!();
    }
    for run in &report.intersections {
        print_run(run);
        println!();
    }
    for collation in &report.collations {
        collate::print(collation);
        println!();
    }
    println!(
        "{}",
        match (report.passed, report.collations.is_empty()) {
            (true, _) => "passed",
            (false, true) => "failed: a norm was refused, or the binding left a gap",
            (false, false) =>
                "failed: a norm was refused, a seat was not read, or a map left a gap",
        }
    );
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::{IntersectArgs, IntersectCommand};

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: IntersectArgs,
    }

    fn parse(argv: &[&str]) -> Result<IntersectArgs, clap::Error> {
        Harness::try_parse_from(std::iter::once("intersect").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn intersect_declares_root_and_four_subcommands_one_of_which_is_required() {
        assert_eq!(
            crate::cmd::args::declared::<Harness>(),
            [crate::cmd::args::ROOT_DECLARED]
        );
        let (required, names) = crate::cmd::args::subcommands::<Harness>();
        assert!(required);
        assert_eq!(names, ["check", "run", "diff", "collate"]);
    }

    #[test]
    fn check_takes_an_optional_name_and_run_requires_one() {
        let a = parse(&["--root", "there", "check"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(matches!(a.sub, IntersectCommand::Check { name: None, .. }));
        let a = parse(&["check", "evidence", "--format", "json"]).unwrap();
        assert!(matches!(
            a.sub,
            IntersectCommand::Check { name: Some(n), format } if n == "evidence" && format.is_json()
        ));
        let a = parse(&["run", "evidence"]).unwrap();
        assert!(matches!(
            a.sub,
            IntersectCommand::Run { name, land: false, .. } if name == "evidence"
        ));
        let a = parse(&["run", "evidence", "--land"]).unwrap();
        assert!(matches!(a.sub, IntersectCommand::Run { land: true, .. }));
        assert!(parse(&["check", "evidence", "--land"]).is_err());
        assert!(parse(&["run"]).is_err());
        assert!(parse(&[]).is_err());
    }

    #[test]
    fn diff_requires_a_name_and_a_range_and_has_no_land() {
        let a = parse(&["diff", "evidence", "main..HEAD", "--format", "json"]).unwrap();
        assert!(matches!(
            a.sub,
            IntersectCommand::Diff { name, range, format }
                if name == "evidence" && range == "main..HEAD" && format.is_json()
        ));
        assert!(parse(&["diff", "evidence"]).is_err());
        assert!(parse(&["diff"]).is_err());
        assert!(parse(&["diff", "evidence", "a..b", "--land"]).is_err());
    }

    #[test]
    fn a_precedence_side_is_a_layer_or_a_norm_split_on_the_first_colon() {
        use super::Side;
        assert_eq!(
            Side::parse("site-controls"),
            Side {
                layer: "site-controls".into(),
                norm: None
            }
        );
        let side = Side::parse(".:rule/shared-custody");
        assert_eq!(side.layer, ".");
        assert_eq!(side.norm.as_deref(), Some("rule/shared-custody"));
        assert!(side.covers(".", "rule/shared-custody"));
        assert!(!side.covers(".", "rule/other"));
        assert!(Side::parse("site").covers("site", "rule/any"));
    }

    /// A refused binding is one whose entries send some norm back to itself, read as the report
    /// reads them: a bare side is the norm of the other side's name.
    #[test]
    fn a_circle_is_read_as_the_report_pairs_norms() {
        let refused = |entries: &[(&str, &str)]| {
            let decls: Vec<super::PrecedenceDecl> = entries
                .iter()
                .map(|(over, by)| super::PrecedenceDecl {
                    over: over.to_string(),
                    by: by.to_string(),
                    because: "ruling/x".to_string(),
                })
                .collect();
            let layers = ["a", "b", "c"].map(String::from).into();
            super::refuse_circle("f", &decls, &layers).is_err()
        };
        for circle in [
            &[("a", "b"), ("b", "a")][..],
            &[("a", "b"), ("b", "c"), ("c", "a")],
            &[("a", "b"), ("b:rule/x", "a:control/x")],
            &[("a", "b"), ("b:rule/x", "a")],
            &[("a", "b"), ("b", "a:control/x")],
            &[("a", "b:rule/x"), ("b", "a:control/x")],
            &[("a:control/x", "b:rule/y"), ("b:rule/y", "a:control/x")],
            &[
                ("a", "b"),
                ("b:rule/x", "c:law/y"),
                ("c:law/y", "a:control/x"),
            ],
            &[
                ("a", "b"),
                ("b:rule/x", "a:control/y"),
                ("b:rule/y", "a:control/x"),
            ],
            // A norm in a subdirectory: its name is all that follows the class.
            &[("a", "b"), ("b:rule/s/x", "a")],
            &[("a", "b"), ("b", "a:control/s/x")],
            &[("a", "b:rule/s/x"), ("b:rule/s/x", "a")],
        ] {
            assert!(refused(circle), "{circle:?}");
        }
        for ends in [
            &[("a", "b"), ("b", "c"), ("a", "c")][..],
            &[("a", "b"), ("b:rule/x", "a:control/y")],
            &[("a", "b:rule/x"), ("b:rule/y", "a")],
            &[("a", "b:rule/s/x"), ("b:rule/x", "a")],
            &[("a", "b"), ("b:rule/x", "c:law/y"), ("c", "a")],
            &[("a:control/x", "b:rule/x"), ("b:rule/y", "a:control/y")],
            // An entry between norms of two classes in one layer names one that is not there,
            // which `resolve_precedence` says better.
            &[("a:control/x", "b:rule/x"), ("b:law/x", "a:control/x")],
        ] {
            assert!(!refused(ends), "{ends:?}");
        }
    }

    /// Every binding of up to three entries over two layers, held to the norms the layers have:
    /// it is refused exactly where [`super::Sides::pairs`], which marks the rows, leads some norm
    /// back to itself. `z` is a norm no entry names.
    #[test]
    fn the_circle_check_agrees_with_the_pairs_the_report_marks() {
        let names = ["x", "s/x", "s/y", "z"];
        let norms: Vec<(&str, String)> = [("a", "control"), ("b", "rule")]
            .iter()
            .flat_map(|(layer, class)| names.map(|n| (*layer, format!("{class}/{n}"))))
            .collect();
        let sides = |layer: &str| -> Vec<String> {
            let of = norms
                .iter()
                .filter(|(l, id)| *l == layer && !id.ends_with("/z"));
            let mut sides = vec![layer.to_string()];
            sides.extend(of.map(|(l, id)| format!("{l}:{id}")));
            sides
        };
        let mut all = Vec::new();
        for a in &sides("a") {
            for b in &sides("b") {
                all.push((a.clone(), b.clone()));
                all.push((b.clone(), a.clone()));
            }
        }
        let loops = |entries: &[super::Sides]| {
            // A norm that leads nowhere is in no circle. Drop those until none is left to drop.
            let mut left: Vec<&(&str, String)> = norms.iter().collect();
            loop {
                let leads = |o: &(&str, String)| {
                    left.iter()
                        .any(|b| entries.iter().any(|e| e.pairs((o.0, &o.1), (b.0, &b.1))))
                };
                let kept: Vec<_> = left.iter().copied().filter(|o| leads(o)).collect();
                if kept.len() == left.len() {
                    return !kept.is_empty();
                }
                left = kept;
            }
        };
        let layers = ["a", "b"].map(String::from).into();
        let (mut circles, mut ends) = (0, 0);
        for i in 0..all.len() {
            for j in i..all.len() {
                for k in j..all.len() {
                    let decls: Vec<super::PrecedenceDecl> = [i, j, k]
                        .iter()
                        .map(|n| super::PrecedenceDecl {
                            over: all[*n].0.clone(),
                            by: all[*n].1.clone(),
                            because: "ruling/x".to_string(),
                        })
                        .collect();
                    let entries: Vec<_> = decls.iter().map(super::Sides::parse).collect();
                    let refused = super::refuse_circle("f", &decls, &layers).is_err();
                    assert_eq!(refused, loops(&entries), "{decls:?}");
                    *(if refused { &mut circles } else { &mut ends }) += 1;
                }
            }
        }
        assert!(circles > 100 && ends > 100, "{circles} {ends}");
    }
}
