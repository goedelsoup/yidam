//! `yidam intersect diff <name> <base>..<head>`: a binding read at two commits of the host
//! (RFC-0085, Phase 2: #2339).
//!
//! Each commit is read as a [`State`]: the binding, `tonpa.toml` and `tonpa.lock`, the host's
//! own corpus and roles from that commit's tree, and each dependency seat from its installed
//! copy, held to that state's pin. Neither commit is checked out, and nothing is written.
//!
//! The report lists the seats, each with whether it moved, and per layer which bound nodes
//! entered, left or moved, read through [`Identity`]. Each state is then evaluated as
//! `intersect run` evaluates it, and [`transitions`] joins the two evaluations on identity:
//! each norm's transitions, the gaps and the failures (Phase 3, #2340). Bound links and
//! values (#2341) are read in `links`, on [`LayerChange`].
//!
//! **Dependency seats are held still.** A seat whose pin differs between the two states is
//! refused by name: reading it means a copy of the dependency at each pin, and one is
//! installed (Phase 6, #2343). A live path seat is refused as `--land` refuses one.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{anyhow, bail, Result};
use serde::Serialize;

use crate::cmd::query::at::{self, Blobs};
use crate::report::Format;

use super::{class_of, node_id, Opened};

pub(crate) mod identity;
pub(crate) mod links;
pub(crate) mod state;
pub(crate) mod transitions;

pub(crate) use identity::{Declared, Identity, UnresolvedMove};
pub use links::{LinkChange, ValueChange};
pub(crate) use state::State;
pub(crate) use transitions::{GapChange, NormChange, StateFailure};

// ── the report ────────────────────────────────────────────────────────────────

/// What `intersect diff` reports (RFC-0085 §8).
#[derive(Debug, Serialize)]
pub struct DiffReport {
    /// The binding's name.
    pub intersection: String,
    /// The commit `base` resolved to.
    pub base: String,
    /// The commit `head` resolved to.
    pub head: String,
    /// The binding, the subject and each layer, in the binding's order.
    pub seats: Vec<SeatRow>,
    /// Each layer's change, in the binding's order.
    pub layers: Vec<LayerChange>,
    /// Each norm's transitions, joined on identity: the norms at `head` in their order, then
    /// any at `base` only. A norm that failed at either state is not listed.
    pub norms: Vec<NormChange>,
    /// The gaps opened and closed, and how many are carried.
    pub gaps: GapChange,
    /// Each failure at either state, with the state. Non-empty fails the command.
    pub failures: Vec<StateFailure>,
}

/// One seat and whether it moved between the two states.
#[derive(Debug, Serialize)]
pub struct SeatRow {
    /// `binding`, `subject` or `layer`.
    pub seat: &'static str,
    /// A layer's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// `.` or a dependency's name. Absent for the binding.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corpus: Option<String>,
    /// A layer's role.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    pub moved: bool,
    /// A dependency seat's pin at each state. Absent for a local seat, which is the commit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin: Option<PinPair>,
}

#[derive(Debug, Serialize)]
pub struct PinPair {
    pub base: String,
    pub head: String,
}

/// One layer's change, seen through its binding.
#[derive(Debug, Serialize)]
pub struct LayerChange {
    pub name: String,
    pub nodes: NodeChange,
    /// The bound links lost and gained, in the role's words (RFC-0085 §5).
    pub links: LinkChange,
    /// Each bound property of a carried node that differs.
    pub values: Vec<ValueChange>,
}

/// The subject nodes a layer binds, at the two states, joined on [`Identity`].
#[derive(Debug, Default, Serialize)]
pub struct NodeChange {
    pub entered: Vec<Entered>,
    pub left: Vec<Left>,
    pub moved: Vec<Moved>,
    /// Nodes bound at both states, the moved ones included (RFC-0085 §5).
    pub carried: usize,
    /// Each `moved-from:` on a node that entered this layer, which pairs nothing.
    pub unresolved_moves: Vec<UnresolvedMove>,
}

/// A node bound at `head` and not at `base`.
#[derive(Debug, Serialize)]
pub struct Entered {
    pub node: String,
    /// `added`: no node at `base` is this node. `bound`: it was a node at `base`, of a class
    /// this layer did not bind there.
    pub reason: &'static str,
}

/// A node bound at `base` and not at `head`.
#[derive(Debug, Serialize)]
pub struct Left {
    pub node: String,
    /// `removed`: no node at `head` is this node. `unbound`: it is a node at `head`, of a
    /// class this layer does not bind there.
    pub reason: &'static str,
}

/// A node bound at both states under two paths: a resolved move.
#[derive(Debug, Serialize)]
pub struct Moved {
    pub from: String,
    pub to: String,
}

// ── the command ───────────────────────────────────────────────────────────────

/// Read `name` at both ends of `range` and print what changed.
pub(super) fn run(root: &Path, name: &str, range: &str, format: Format) -> Result<()> {
    let report = diff(root, name, range)?;
    // A transition to `violated` is a row, and passes; a failure leaves the report
    // incomplete (RFC-0085 §8).
    let passed = report.failures.is_empty();
    crate::report::gate(root, format, report, passed, print)
}

/// The report for `name` over `range`, or the reason a state could not be read.
pub(crate) fn diff(root: &Path, name: &str, range: &str) -> Result<DiffReport> {
    let (base_rev, head_rev) = split(range)?;
    let mut blobs = Blobs::default();
    let mut base = State::read(root, name, at::resolve(root, base_rev)?, &mut blobs)?;
    let mut head = State::read(root, name, at::resolve(root, head_rev)?, &mut blobs)?;
    require_same_seats(&base, &head)?;
    let pins = hold_dependencies(&base, &head)?;
    base.open_dependencies(root)?;
    head.open_dependencies(root)?;

    let seats = seat_rows(&base, &head, &pins);
    let (Some(at_base), Some(at_head)) = (
        base.corpora.get(base.binding.subject()),
        head.corpora.get(head.binding.subject()),
    ) else {
        bail!("the subject `{}` was not read", base.binding.subject());
    };
    let identity = Identity::read(&Declared::of(at_base), &Declared::of(at_head));
    let mut layers = Vec::new();
    for (layer, _, _) in base.binding.layers() {
        let (read_base, read_head) = (
            links::Read::of(&base, layer, at_base)?,
            links::Read::of(&head, layer, at_head)?,
        );
        let (link_change, values) = links::change(&identity, &read_base, &read_head);
        layers.push(LayerChange {
            name: layer.to_string(),
            nodes: node_change(
                &identity,
                &bound(at_base, &base.binding.bound_classes(layer)),
                &bound(at_head, &head.binding.bound_classes(layer)),
            ),
            links: link_change,
            values,
        });
    }
    let (norms, gaps, failures) = evaluate_both(&base, &head, &identity)?;
    Ok(DiffReport {
        intersection: name.to_string(),
        base: base.revision.commit.clone(),
        head: head.revision.commit.clone(),
        seats,
        layers,
        norms,
        gaps,
        failures,
    })
}

/// Each state evaluated as `intersect run` evaluates it, and the two joined on `identity`
/// (RFC-0085 §4). A load error at either state is the command's error, naming the state.
fn evaluate_both(
    base: &State,
    head: &State,
    identity: &Identity,
) -> Result<(Vec<NormChange>, GapChange, Vec<StateFailure>)> {
    let evaluated = |state: &State, which: &str| {
        super::evaluate(&state.binding, &state.corpora)
            .map(|(report, _)| report)
            .map_err(|e| anyhow!("at {which} ({}): {e:#}", state.short()))
    };
    let at_base = evaluated(base, "base")?;
    let at_head = evaluated(head, "head")?;
    fn subject(s: &State) -> Option<&Opened> {
        s.corpora.get(s.binding.subject())
    }
    let (Some(subject_base), Some(subject_head)) = (subject(base), subject(head)) else {
        bail!("the subject `{}` was not read", base.binding.subject());
    };
    let bound_by_layer = |s: &State, subject: &Opened| -> BTreeMap<String, BTreeSet<String>> {
        s.binding
            .layers()
            .map(|(layer, _, _)| {
                (
                    layer.to_string(),
                    bound(subject, &s.binding.bound_classes(layer)),
                )
            })
            .collect()
    };
    let (bound_base, bound_head) = (
        bound_by_layer(base, subject_base),
        bound_by_layer(head, subject_head),
    );
    let norms = transitions::norms(
        identity,
        &transitions::Side {
            report: &at_base,
            bound: &bound_base,
        },
        &transitions::Side {
            report: &at_head,
            bound: &bound_head,
        },
    );
    let classes =
        |o: &Opened| -> BTreeSet<String> { o.classes.iter().map(|c| c.name.clone()).collect() };
    let head_nodes: Vec<String> = Declared::of(subject_head)
        .into_iter()
        .map(|d| d.id)
        .collect();
    let renames = transitions::class_renames(
        identity,
        &classes(subject_base),
        &classes(subject_head),
        &head_nodes,
    );
    let gaps = transitions::gaps(identity, &renames, &at_base.gaps, &at_head.gaps);
    let failures = transitions::failures(at_base.failures, at_head.failures);
    Ok((norms, gaps, failures))
}

/// `<base>..<head>`, as `query --between` takes a range. An empty side is `HEAD`, as git
/// reads it.
fn split(range: &str) -> Result<(&str, &str)> {
    let Some((base, head)) = range.split_once("..") else {
        bail!(
            "`{range}` is not a range: `intersect diff` takes `<base>..<head>`, two commits of \
             the host"
        );
    };
    if head.starts_with('.') {
        bail!(
            "`{range}` is a symmetric difference: `intersect diff` takes `<base>..<head>`, two \
             commits of the host"
        );
    }
    Ok((
        if base.is_empty() { "HEAD" } else { base },
        if head.is_empty() { "HEAD" } else { head },
    ))
}

/// Both states' bindings must name the same seats: the same subject, and the same layers,
/// each on the same corpus through the same role. A binding that changed what it reads is a
/// change no row of this report could attribute.
fn require_same_seats(base: &State, head: &State) -> Result<()> {
    let seats = |s: &State| -> (String, Vec<(String, String, String)>) {
        (
            s.binding.subject().to_string(),
            s.binding
                .layers()
                .map(|(n, c, r)| (n.to_string(), c.to_string(), r.to_string()))
                .collect(),
        )
    };
    let (b, h) = (seats(base), seats(head));
    if b.0 != h.0 {
        bail!(
            "{}: the subject is `{}` at {} and `{}` at {}; `intersect diff` reads one binding's \
             seats at two commits, and a binding that changed its subject is two bindings",
            base.binding.file,
            b.0,
            base.short(),
            h.0,
            head.short()
        );
    }
    if b.1 != h.1 {
        let spell = |v: &[(String, String, String)]| {
            v.iter()
                .map(|(n, c, r)| format!("{n} ({c}, role {r})"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        bail!(
            "{}: the layers are {} at {} and {} at {}; `intersect diff` reads the same layers \
             at both commits",
            base.binding.file,
            spell(&b.1),
            base.short(),
            spell(&h.1),
            head.short()
        );
    }
    Ok(())
}

/// Each dependency seat's pin at both states, by corpus. A seat whose pin differs is refused
/// by name (RFC-0085 §2), as is a live path seat at either state.
fn hold_dependencies(base: &State, head: &State) -> Result<BTreeMap<String, PinPair>> {
    let mut pins = BTreeMap::new();
    for (kind, name, _) in base.dependency_seats() {
        let at_base = base.locked(kind, name)?.pin().to_string();
        let at_head = head.locked(kind, name)?.pin().to_string();
        if at_base != at_head {
            bail!(
                "the {} `{name}` is pinned at {at_base} at {} and at {at_head} at {}: a \
                 dependency seat that moved is read at each pin, and the first version holds \
                 every dependency seat still (RFC-0085 §2). Reading a moved seat is a later \
                 phase (#2343); diff a range over which `{name}`'s pin does not move",
                kind.as_str(),
                base.short(),
                head.short()
            );
        }
        pins.insert(
            name.to_string(),
            PinPair {
                base: at_base,
                head: at_head,
            },
        );
    }
    Ok(pins)
}

/// The binding, the subject and each layer, with whether each moved.
///
/// The binding moved when its bytes did. A local seat moved when anything it rests on did:
/// the host's corpus, and for a local layer its role's files too. A dependency seat moved
/// when its pin did, which the first version refuses before this is reached.
fn seat_rows(base: &State, head: &State, pins: &BTreeMap<String, PinPair>) -> Vec<SeatRow> {
    let local_moved = |prefixes: &[&str]| base.local_under(prefixes) != head.local_under(prefixes);
    let seat = |seat: &'static str, name: Option<&str>, corpus: &str, role: Option<&str>| {
        let (moved, pin) = match corpus {
            "." => {
                let role_path = role.map(state::role_path);
                let mut prefixes = vec![state::CORPUS];
                prefixes.extend(role_path.as_deref());
                (local_moved(&prefixes), None)
            }
            dep => {
                let pin = pins.get(dep).map(|p| PinPair {
                    base: p.base.clone(),
                    head: p.head.clone(),
                });
                (pin.as_ref().is_some_and(|p| p.base != p.head), pin)
            }
        };
        SeatRow {
            seat,
            name: name.map(str::to_string),
            corpus: Some(corpus.to_string()),
            role: role.map(str::to_string),
            moved,
            pin,
        }
    };
    let mut rows = vec![SeatRow {
        seat: "binding",
        name: None,
        corpus: None,
        role: None,
        moved: base.binding.text != head.binding.text,
        pin: None,
    }];
    rows.push(seat("subject", None, base.binding.subject(), None));
    for (name, corpus, role) in base.binding.layers() {
        rows.push(seat("layer", Some(name), corpus, Some(role)));
    }
    rows
}

/// The `class/name` of each node of `corpus` whose class is in `classes`.
fn bound(corpus: &Opened, classes: &BTreeSet<&str>) -> BTreeSet<String> {
    corpus
        .nodes
        .iter()
        .filter(|n| classes.contains(class_of(n).as_str()))
        .map(|n| node_id(n, &corpus.corpus_dir))
        .collect()
}

/// One layer's nodes at the two states, joined on `identity`.
pub(crate) fn node_change(
    identity: &Identity,
    at_base: &BTreeSet<String>,
    at_head: &BTreeSet<String>,
) -> NodeChange {
    let mut change = NodeChange::default();
    for node in at_head {
        match identity.base_of(node) {
            Some(before) if at_base.contains(before) => {
                change.carried += 1;
                if before != node {
                    change.moved.push(Moved {
                        from: before.to_string(),
                        to: node.clone(),
                    });
                }
            }
            Some(_) => change.entered.push(Entered {
                node: node.clone(),
                reason: "bound",
            }),
            None => change.entered.push(Entered {
                node: node.clone(),
                reason: "added",
            }),
        }
    }
    for node in at_base {
        match identity.head_of(node) {
            Some(after) if at_head.contains(after) => {}
            Some(_) => change.left.push(Left {
                node: node.clone(),
                reason: "unbound",
            }),
            None => change.left.push(Left {
                node: node.clone(),
                reason: "removed",
            }),
        }
    }
    change.unresolved_moves = identity
        .unresolved()
        .iter()
        .filter(|u| at_head.contains(&u.node))
        .cloned()
        .collect();
    change
}

// ── text ──────────────────────────────────────────────────────────────────────

fn print(report: &DiffReport) {
    print!("{}", render(report));
}

/// The text report: the seats, then each layer's change, in the order of the JSON.
pub(crate) fn render(report: &DiffReport) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "intersect diff {}  {}..{}",
        report.intersection,
        state::short(&report.base),
        state::short(&report.head)
    );
    let _ = writeln!(out, "seats:");
    for s in &report.seats {
        let mut what = s.seat.to_string();
        if let Some(name) = &s.name {
            let _ = write!(what, " {name}");
        }
        match (&s.corpus, &s.role) {
            (Some(corpus), Some(role)) => {
                let _ = write!(what, " ({corpus}, role {role})");
            }
            (Some(corpus), None) => {
                let _ = write!(what, " {corpus}");
            }
            _ => {}
        }
        let moved = if s.moved { "moved" } else { "unchanged" };
        match &s.pin {
            Some(p) if p.base == p.head => {
                let _ = writeln!(out, "  {what}  {moved}  pin {}", p.base);
            }
            Some(p) => {
                let _ = writeln!(out, "  {what}  {moved}  pin {} -> {}", p.base, p.head);
            }
            None => {
                let _ = writeln!(out, "  {what}  {moved}");
            }
        }
    }
    for layer in &report.layers {
        let n = &layer.nodes;
        let _ = writeln!(out, "layer {}:", layer.name);
        if n.entered.is_empty()
            && n.left.is_empty()
            && n.moved.is_empty()
            && n.unresolved_moves.is_empty()
        {
            let _ = writeln!(out, "  no bound node entered, left or moved");
        }
        for e in &n.entered {
            let _ = writeln!(out, "  entered  {} ({})", e.node, e.reason);
        }
        for l in &n.left {
            let _ = writeln!(out, "  left     {} ({})", l.node, l.reason);
        }
        for m in &n.moved {
            let _ = writeln!(out, "  moved    {} -> {}", m.from, m.to);
        }
        for u in &n.unresolved_moves {
            let _ = writeln!(
                out,
                "  unresolved move  {} moved-from {} ({})",
                u.node,
                u.moved_from,
                u.reason.as_str()
            );
        }
        let _ = writeln!(out, "  carried  {}", n.carried);
        for l in &layer.links.lost {
            let _ = writeln!(
                out,
                "  link lost    {} {} -> {} ({})",
                l.relationship, l.from, l.to, l.reason
            );
        }
        for l in &layer.links.gained {
            let _ = writeln!(
                out,
                "  link gained  {} {} -> {} ({})",
                l.relationship, l.from, l.to, l.reason
            );
        }
        for v in &layer.values {
            let _ = writeln!(
                out,
                "  value    {}  {}  {} -> {}",
                v.node, v.term, v.before, v.after
            );
        }
    }
    transitions::render(&mut out, &report.norms, &report.gaps, &report.failures);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(id: &str, from: Option<&str>) -> Declared {
        Declared {
            id: id.to_string(),
            moved_from: from.map(str::to_string),
        }
    }

    fn set(v: &[&str]) -> BTreeSet<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_range_is_two_sides_and_an_empty_side_is_head() {
        assert_eq!(split("a..b").unwrap(), ("a", "b"));
        assert_eq!(split("a..").unwrap(), ("a", "HEAD"));
        assert!(split("a").is_err());
        assert!(split("a...b").is_err());
    }

    #[test]
    fn a_node_of_a_class_bound_at_one_state_only_is_bound_or_unbound() {
        let identity = Identity::read(
            &[d("a/x", None), d("b/y", None)],
            &[d("a/x", None), d("b/y", None)],
        );
        let change = node_change(&identity, &set(&["a/x"]), &set(&["b/y"]));
        assert_eq!(change.entered[0].node, "b/y");
        assert_eq!(change.entered[0].reason, "bound");
        assert_eq!(change.left[0].node, "a/x");
        assert_eq!(change.left[0].reason, "unbound");
        assert_eq!(change.carried, 0);
    }

    #[test]
    fn a_move_bound_at_both_states_is_one_moved_row() {
        let identity = Identity::read(&[d("a/old", None)], &[d("a/new", Some("a/old"))]);
        let change = node_change(&identity, &set(&["a/old"]), &set(&["a/new"]));
        assert!(change.entered.is_empty() && change.left.is_empty());
        assert_eq!(
            (change.moved[0].from.as_str(), change.moved[0].to.as_str()),
            ("a/old", "a/new")
        );
        assert_eq!(change.carried, 1, "a moved node is carried too");
    }
}
