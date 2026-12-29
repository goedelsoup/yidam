//! What each norm said at `base`, what it says at `head`, and the difference (RFC-0085 §4,
//! §6): Phase 3, #2340.
//!
//! Each state is evaluated as `intersect run` evaluates it, and nothing here evaluates
//! anything. The two [`RunReport`]s are joined row by row, on the subject's names, through
//! [`Identity::base_of`] and [`Identity::head_of`] and through nothing else. A token is a hash
//! of a seed and a node's id, so a moved node has two, and no token is read here.
//!
//! **A row is about one node**, named by its name at `head`, or at `base` if it left. A moved
//! node's row carries `was`. A side with no value says why, in one of the reasons [`Reason`]
//! lists.
//!
//! **A norm that failed at either state is withheld.** Its failure is listed with the state it
//! happened at, and no row of its is joined: half a pair is not a transition. Nor is a gap that
//! is about it, which is then neither opened, closed nor carried (#2830).
//!
//! **A `missing-property` gap is about a node**, and is found by asking each norm which nodes it
//! selects. One found at one state only is withheld where a norm that found it failed at the
//! other, unless a norm that did not fail there selects the node there (#3022). The failure
//! names it.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::super::report::{Failure, Gap, NormRow, RunReport, GAP_KINDS};
use super::Identity;

// ── the rows ──────────────────────────────────────────────────────────────────

/// One norm of one layer, at the two states.
#[derive(Debug, Serialize)]
pub struct NormChange {
    pub layer: String,
    pub norm: String,
    pub applies: Applies,
    /// Each node whose verdict differs. Absent where the norm gave no verdicts at either
    /// state: it names no `judges` module.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdicts: Option<Vec<VerdictChange>>,
    /// The nodes whose verdict is the same at both states. Present with `verdicts`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unchanged: Option<usize>,
    /// Each value that differs. Absent where the norm gave no quantities at either state.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantities: Option<Vec<QuantityChange>>,
    /// Present only when the norm's alignment differs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alignment: Option<AlignmentChange>,
}

impl NormChange {
    /// Whether nothing about the norm differs between the two states.
    fn is_still(&self) -> bool {
        self.applies.entered.is_empty()
            && self.applies.left.is_empty()
            && self.verdicts.as_ref().is_none_or(Vec::is_empty)
            && self.quantities.as_ref().is_none_or(Vec::is_empty)
            && self.alignment.is_none()
    }
}

/// The nodes a norm applies to at one state only, and how many it applies to at both.
#[derive(Debug, Default, Serialize)]
pub struct Applies {
    /// Applied to at `head` and not at `base`; the reason is the `base` side's.
    pub entered: Vec<Applied>,
    /// Applied to at `base` and not at `head`; the reason is the `head` side's.
    pub left: Vec<Applied>,
    /// Applied to at both, moved nodes included.
    pub carried: usize,
}

#[derive(Debug, Serialize)]
pub struct Applied {
    pub node: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    /// Why the norm did not apply to the node at the other state.
    pub reason: Reason,
}

/// A verdict that differs. `from` or `to` is null where the norm gave the node no verdict at
/// that state, and `reason` then says why.
#[derive(Debug, Serialize)]
pub struct VerdictChange {
    pub node: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    pub from: Option<&'static str>,
    pub to: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
}

/// A named quantity that differs, as [`VerdictChange`] is a verdict.
#[derive(Debug, Serialize)]
pub struct QuantityChange {
    pub node: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    pub name: String,
    pub before: Option<serde_json::Value>,
    pub after: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
}

/// A norm's alignment at each state; null where the norm does not exist there.
#[derive(Debug, Serialize)]
pub struct AlignmentChange {
    pub from: Option<&'static str>,
    pub to: Option<&'static str>,
}

/// Why one side of a row has no value (RFC-0085 §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// The node is not bound at that state.
    Absent,
    /// The node is bound there, and the norm did not apply to it.
    NotSelected,
    /// The norm did not run there: it was unaligned, did not exist, or names no rule of this
    /// kind there.
    NotEvaluated,
    /// The norm applied to the node there, and its `measures` script gave this quantity no
    /// value. A script may say nothing of a selected node (RFC-0079 §7).
    NoValue,
}

impl Reason {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::NotSelected => "not-selected",
            Self::NotEvaluated => "not-evaluated",
            Self::NoValue => "no-value",
        }
    }
}

/// The gaps opened, closed and carried. A gap is the same gap when its kind, layer, term and
/// subject class are, its node is the same node where it names one, and its norm is the same
/// where it is about one ([`about_a_norm`]). A class and a relationship of one name are two
/// terms: the one closing as the other opens is a row in each list (#2829).
#[derive(Debug, Default, Serialize)]
pub struct GapChange {
    pub opened: Vec<GapRow>,
    pub closed: Vec<GapRow>,
    pub carried: usize,
}

/// One gap at one state. A `missing-property` gap is one row per node.
#[derive(Debug, Clone, Serialize)]
pub struct GapRow {
    pub kind: &'static str,
    pub layer: String,
    pub term: Option<String>,
    /// In the subject's names at `head` where the class is there under another name.
    pub subject_class: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    /// The norms the gap affects at the state it is listed from. Where [`about_a_norm`], the
    /// one norm it is about.
    pub norms: Vec<String>,
    /// What each name in `term` is in the role, where the role gives a class and a relationship
    /// one of them, or where a gap in the other list has this `term` and is not this gap. The
    /// text prints it in place of `term`.
    #[serde(skip)]
    spelled: Option<String>,
}

/// A failure, as `intersect run` reports it, with the state it happened at.
#[derive(Debug, Serialize)]
pub struct StateFailure {
    /// `base` or `head`.
    pub state: &'static str,
    #[serde(flatten)]
    pub failure: Failure,
    /// The `missing-property` gaps found at the other state only, which this norm's failure
    /// leaves unknown here. Absent where there are none, and on a norm's second failure at one
    /// state, whose first lists them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub withheld: Vec<GapRow>,
}

/// A gap in neither list, and the failure that put it there: the state, and the norm.
#[derive(Debug)]
pub(crate) struct Withheld {
    state: &'static str,
    norm: String,
    row: GapRow,
}

// ── one state ─────────────────────────────────────────────────────────────────

/// One state as the join reads it: its evaluation, and the nodes each layer binds there.
pub(crate) struct Side<'a> {
    pub(crate) report: &'a RunReport,
    /// Each layer's bound nodes, by layer name.
    pub(crate) bound: &'a BTreeMap<String, BTreeSet<String>>,
}

impl Side<'_> {
    fn norm(&self, layer: &str, norm: &str) -> Option<&NormRow> {
        self.report
            .norms
            .iter()
            .find(|n| n.layer == layer && n.norm == norm)
    }

    fn failed(&self, layer: &str, norm: &str) -> bool {
        self.report.failures.iter().any(|f| f.is_of(layer, norm))
    }

    /// Whether a norm of `layer` that did not fail here selects `node` here, so that a property
    /// `node` lacks is a gap here and one it has is none.
    fn asked_of(&self, layer: &str, node: &str) -> bool {
        self.report.norms.iter().any(|n| {
            n.layer == layer
                && n.applies_to.iter().any(|a| a == node)
                && !self.failed(layer, &n.norm)
        })
    }

    /// Why `norm` gave `node` nothing here. `ran` is whether the norm's rule of the kind at
    /// issue ran here at all.
    fn reason(&self, row: Option<&NormRow>, node: Option<&str>, ran: bool) -> Reason {
        let Some(row) = row.filter(|r| r.alignment != "unaligned" && ran) else {
            return Reason::NotEvaluated;
        };
        let bound = self.bound.get(&row.layer);
        match node {
            Some(node) if bound.is_some_and(|b| b.contains(node)) => {
                match row.applies_to.iter().any(|a| a == node) {
                    true => Reason::NoValue,
                    false => Reason::NotSelected,
                }
            }
            _ => Reason::Absent,
        }
    }
}

// ── the join ──────────────────────────────────────────────────────────────────

/// A row's name: the node at `head`, else at `base`; and `was` where the two differ.
fn named(base: Option<&str>, head: Option<&str>) -> (String, Option<String>) {
    let was = match (base, head) {
        (Some(b), Some(h)) if b != h => Some(b.to_string()),
        _ => None,
    };
    (head.or(base).unwrap_or_default().to_string(), was)
}

/// One node's values at the two states: `(base id, head id, at base, at head)`.
type Paired<'a, V> = (
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a V>,
    Option<&'a V>,
);

/// Pair the keys of two maps keyed by node: each node with a value at `head`, with its
/// counterpart at `base`; then each node with a value at `base` whose counterpart has none.
fn pair<'a, V>(
    identity: &'a Identity,
    base: &'a BTreeMap<&'a str, V>,
    head: &'a BTreeMap<&'a str, V>,
) -> Vec<Paired<'a, V>> {
    let mut out = Vec::new();
    for (h, vh) in head {
        let b = identity.base_of(h);
        out.push((b, Some(*h), b.and_then(|b| base.get(b)), Some(vh)));
    }
    for (b, vb) in base {
        let h = identity.head_of(b);
        if h.is_some_and(|h| head.contains_key(h)) {
            continue;
        }
        out.push((Some(*b), h, Some(vb), None));
    }
    out
}

/// Whether `norm` failed at either state, so that nothing about it is joined.
fn withheld(base: &Side, head: &Side, layer: &str, norm: &str) -> bool {
    base.failed(layer, norm) || head.failed(layer, norm)
}

/// Every norm's transitions: the norms at `head` in its order, then those at `base` only. A
/// norm that failed at either state is left out; its failure says so.
pub(crate) fn norms(identity: &Identity, base: &Side, head: &Side) -> Vec<NormChange> {
    let mut keys: Vec<(&str, &str)> = Vec::new();
    for n in head.report.norms.iter().chain(&base.report.norms) {
        let key = (n.layer.as_str(), n.norm.as_str());
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys.into_iter()
        .filter(|(layer, norm)| !withheld(base, head, layer, norm))
        .map(|(layer, norm)| norm_change(identity, base, head, layer, norm))
        .collect()
}

fn norm_change(
    identity: &Identity,
    base: &Side,
    head: &Side,
    layer: &str,
    norm: &str,
) -> NormChange {
    let (at_base, at_head) = (base.norm(layer, norm), head.norm(layer, norm));

    // applies
    fn set(row: Option<&NormRow>) -> BTreeMap<&str, ()> {
        row.map(|r| r.applies_to.iter().map(|n| (n.as_str(), ())).collect())
            .unwrap_or_default()
    }
    let (applied_base, applied_head) = (set(at_base), set(at_head));
    let mut applies = Applies::default();
    for (b, h, vb, vh) in pair(identity, &applied_base, &applied_head) {
        let (node, was) = named(b, h);
        match (vb, vh) {
            (Some(_), Some(_)) => applies.carried += 1,
            (None, Some(_)) => applies.entered.push(Applied {
                node,
                was,
                reason: base.reason(at_base, b, true),
            }),
            (Some(_), None) => applies.left.push(Applied {
                node,
                was,
                reason: head.reason(at_head, h, true),
            }),
            (None, None) => {}
        }
    }

    // verdicts
    fn verdicts_of(row: Option<&NormRow>) -> Option<BTreeMap<&str, &'static str>> {
        row.and_then(|r| r.verdicts.as_ref()).map(|v| {
            v.iter()
                .map(|row| (row.node.as_str(), row.verdict))
                .collect()
        })
    }
    let (vb_map, vh_map) = (verdicts_of(at_base), verdicts_of(at_head));
    let (verdicts, unchanged) = match (&vb_map, &vh_map) {
        (None, None) => (None, None),
        _ => {
            let (empty_b, empty_h) = (BTreeMap::new(), BTreeMap::new());
            let (bm, hm) = (
                vb_map.as_ref().unwrap_or(&empty_b),
                vh_map.as_ref().unwrap_or(&empty_h),
            );
            let mut rows = Vec::new();
            let mut unchanged = 0;
            for (b, h, from, to) in pair(identity, bm, hm) {
                let (from, to) = (from.copied(), to.copied());
                if from == to {
                    unchanged += 1;
                    continue;
                }
                let reason = match (from, to) {
                    (None, _) => Some(base.reason(at_base, b, vb_map.is_some())),
                    (_, None) => Some(head.reason(at_head, h, vh_map.is_some())),
                    _ => None,
                };
                let (node, was) = named(b, h);
                rows.push(VerdictChange {
                    node,
                    was,
                    from,
                    to,
                    reason,
                });
            }
            (Some(rows), Some(unchanged))
        }
    };

    // quantities: keyed by node, then by name
    type ByNode<'a> = BTreeMap<&'a str, BTreeMap<&'a str, &'a serde_json::Value>>;
    fn quantities_of(row: Option<&NormRow>) -> Option<ByNode<'_>> {
        row.and_then(|r| r.quantities.as_ref()).map(|q| {
            let mut by: ByNode = BTreeMap::new();
            for row in q {
                by.entry(row.node.as_str())
                    .or_default()
                    .insert(row.name.as_str(), &row.value);
            }
            by
        })
    }
    let (qb_map, qh_map) = (quantities_of(at_base), quantities_of(at_head));
    let quantities = match (&qb_map, &qh_map) {
        (None, None) => None,
        _ => {
            let (empty_b, empty_h) = (BTreeMap::new(), BTreeMap::new());
            let (bm, hm) = (
                qb_map.as_ref().unwrap_or(&empty_b),
                qh_map.as_ref().unwrap_or(&empty_h),
            );
            let none = BTreeMap::new();
            let mut rows = Vec::new();
            for (b, h, before, after) in pair(identity, bm, hm) {
                let (before, after) = (before.unwrap_or(&none), after.unwrap_or(&none));
                let names: BTreeSet<&str> = before.keys().chain(after.keys()).copied().collect();
                for name in names {
                    let (vb, vh) = (before.get(name).copied(), after.get(name).copied());
                    if vb == vh {
                        continue;
                    }
                    let reason = match (vb, vh) {
                        (None, _) => Some(base.reason(at_base, b, qb_map.is_some())),
                        (_, None) => Some(head.reason(at_head, h, qh_map.is_some())),
                        _ => None,
                    };
                    let (node, was) = named(b, h);
                    rows.push(QuantityChange {
                        node,
                        was,
                        name: name.to_string(),
                        before: vb.cloned(),
                        after: vh.cloned(),
                        reason,
                    });
                }
            }
            Some(rows)
        }
    };

    let (from, to) = (at_base.map(|r| r.alignment), at_head.map(|r| r.alignment));
    NormChange {
        layer: layer.to_string(),
        norm: norm.to_string(),
        applies,
        verdicts,
        unchanged,
        quantities,
        alignment: (from != to).then_some(AlignmentChange { from, to }),
    }
}

/// The failures at both states, each with its state: `base`'s, then `head`'s. Each names the
/// gaps it `withheld`.
pub(crate) fn failures(
    base: Vec<Failure>,
    head: Vec<Failure>,
    mut withheld: Vec<Withheld>,
) -> Vec<StateFailure> {
    let mut out = Vec::new();
    for (state, failures) in [("base", base), ("head", head)] {
        for failure in failures {
            let (named, rest) = withheld.into_iter().partition::<Vec<_>, _>(|w| {
                w.state == state && failure.is_of(&w.row.layer, &w.norm)
            });
            withheld = rest;
            out.push(StateFailure {
                state,
                failure,
                withheld: named.into_iter().map(|w| w.row).collect(),
            });
        }
    }
    out
}

// ── gaps ──────────────────────────────────────────────────────────────────────

/// Each subject class renamed between the two states, base name → head name.
///
/// A class at `head` is a class at `base` under another name when it is not a class at
/// `base`, the other is not a class at `head`, and every node of it that is the same node as
/// one at `base` was of that class there. The pairs come from node identity alone, so a
/// renamed class with no node in it is read as one class gone and another come.
pub(crate) fn class_renames(
    identity: &Identity,
    base_classes: &BTreeSet<String>,
    head_classes: &BTreeSet<String>,
    head_nodes: &[String],
) -> BTreeMap<String, String> {
    // head class → the base classes its paired nodes came from
    let mut from: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for h in head_nodes {
        let Some(b) = identity.base_of(h) else {
            continue;
        };
        let (hc, bc) = (class(h), class(b));
        if !base_classes.contains(hc) {
            from.entry(hc).or_default().insert(bc);
        }
    }
    let mut renames: BTreeMap<String, String> = BTreeMap::new();
    let mut claimed: BTreeMap<&str, usize> = BTreeMap::new();
    for bcs in from.values() {
        for bc in bcs {
            *claimed.entry(bc).or_default() += 1;
        }
    }
    for (hc, bcs) in &from {
        let mut only = bcs.iter();
        if let (Some(bc), None) = (only.next(), only.next()) {
            if !head_classes.contains(*bc) && claimed.get(bc) == Some(&1) {
                renames.insert(bc.to_string(), hc.to_string());
            }
        }
    }
    renames
}

fn class(id: &str) -> &str {
    id.split_once('/').map_or(id, |(c, _)| c)
}

/// Whether a gap of `kind` is a fact about one norm, which its `norms` then holds alone. Of the
/// other kinds `norms` is what the gap costs, and two gaps never differ in that only.
fn about_a_norm(kind: &str) -> bool {
    matches!(kind, "unaligned-norm" | "empty-norm")
}

/// A gap's identity, in `head`'s names: `(kind, layer, term, subject class, node, norms)`. A
/// node at `base` with no counterpart at `head` is kept apart from every `head` name. The norms
/// are empty unless [`about_a_norm`], since what a gap costs may change while it is carried.
type Named = (
    &'static str,
    String,
    Option<String>,
    Option<String>,
    Option<(bool, String)>,
    Vec<String>,
);

/// [`Named`], and the text of [`Gap::spelled`], which tells a class from a relationship of its name.
type GapKey = (Named, Option<String>);

/// The gaps at both states, joined. A gap [`about_a_norm`] that failed at either state is left
/// out, as [`norms`] leaves the norm out: a norm that was not evaluated has no gap to compare.
///
/// A `missing-property` gap at one state only is withheld where a norm in its `norms` failed at
/// the other and no norm that did not fail there selects its node ([`Side::asked_of`]). It is
/// returned once for each such norm.
pub(crate) fn gaps(
    identity: &Identity,
    renames: &BTreeMap<String, String>,
    base: &Side,
    head: &Side,
) -> (GapChange, Vec<Withheld>) {
    // key → (node at base, node at head, norms, whether the role shares a name in the term)
    type Value = (Option<String>, Option<String>, Vec<String>, bool);
    type Rows = BTreeMap<GapKey, Value>;
    let explode = |gaps: &[Gap], at_base: bool| -> Rows {
        let mut rows = Rows::new();
        for g in gaps {
            let failed = |norm: &String| withheld(base, head, &g.layer, norm);
            if about_a_norm(g.kind) && g.norms.iter().any(failed) {
                continue;
            }
            let about = match about_a_norm(g.kind) {
                true => g.norms.clone(),
                false => Vec::new(),
            };
            let sc = g.subject_class.as_ref().map(|c| match at_base {
                true => renames.get(c).unwrap_or(c).clone(),
                false => c.clone(),
            });
            let nodes: Vec<Option<&String>> = match g.nodes.is_empty() {
                true => vec![None],
                false => g.nodes.iter().map(Some).collect(),
            };
            for n in nodes {
                let (node_key, b, h) = match (n, at_base) {
                    (None, _) => (None, None, None),
                    (Some(n), false) => (
                        Some((true, n.clone())),
                        identity.base_of(n).map(str::to_string),
                        Some(n.clone()),
                    ),
                    (Some(n), true) => match identity.head_of(n) {
                        Some(h) => (
                            Some((true, h.to_string())),
                            Some(n.clone()),
                            Some(h.to_string()),
                        ),
                        None => (Some((false, n.clone())), Some(n.clone()), None),
                    },
                };
                rows.insert(
                    (
                        (
                            g.kind,
                            g.layer.clone(),
                            g.term.clone(),
                            sc.clone(),
                            node_key,
                            about.clone(),
                        ),
                        g.spelled.as_ref().map(|s| s.text.clone()),
                    ),
                    (
                        b,
                        h,
                        g.norms.clone(),
                        g.spelled.as_ref().is_some_and(|s| s.shared),
                    ),
                );
            }
        }
        rows
    };
    let (at_base, at_head) = (
        explode(&base.report.gaps, true),
        explode(&head.report.gaps, false),
    );
    let row = |(key, spelled): &GapKey, (b, h, norms, shared): &Value, other: &Rows| {
        let (node, was) = match key.4 {
            None => (None, None),
            Some(_) => {
                let (n, w) = named(b.as_deref(), h.as_deref());
                (Some(n), w)
            }
        };
        GapRow {
            kind: key.0,
            layer: key.1.clone(),
            term: key.2.clone(),
            subject_class: key.3.clone(),
            node,
            was,
            norms: norms.clone(),
            spelled: spelled
                .clone()
                .filter(|_| *shared || other.keys().any(|(named, _)| named == key)),
        }
    };
    let mut change = GapChange::default();
    let mut withheld = Vec::new();
    // Lists `gap`, found at one state only, in `into`, or withholds it for the norms in it that
    // failed at `other`, the state it was not found at. `there` is its node's name at `other`.
    let mut list = |gap: GapRow,
                    there: &Option<String>,
                    other: (&'static str, &Side),
                    into: &mut Vec<GapRow>| {
        let (state, side) = other;
        let known = gap.kind != "missing-property"
            || there.as_ref().is_some_and(|n| side.asked_of(&gap.layer, n));
        let failed: Vec<&String> = match known {
            true => Vec::new(),
            false => gap
                .norms
                .iter()
                .filter(|n| side.failed(&gap.layer, n))
                .collect(),
        };
        if failed.is_empty() {
            into.push(gap);
            return;
        }
        withheld.extend(failed.into_iter().map(|norm| Withheld {
            state,
            norm: norm.clone(),
            row: gap.clone(),
        }));
    };
    for (key, value) in &at_head {
        match at_base.contains_key(key) {
            true => change.carried += 1,
            false => list(
                row(key, value, &at_base),
                &value.0,
                ("base", base),
                &mut change.opened,
            ),
        }
    }
    for (key, value) in &at_base {
        if !at_head.contains_key(key) {
            list(
                row(key, value, &at_head),
                &value.1,
                ("head", head),
                &mut change.closed,
            );
        }
    }
    let order = |g: &GapRow| GAP_KINDS.iter().position(|k| *k == g.kind);
    change.opened.sort_by_key(order);
    change.closed.sort_by_key(order);
    (change, withheld)
}

// ── text ──────────────────────────────────────────────────────────────────────

/// The norms, the gaps and the failures, as the text report prints them after the layers.
pub(crate) fn render(
    out: &mut String,
    norms: &[NormChange],
    gaps: &GapChange,
    failures: &[StateFailure],
) {
    use std::fmt::Write as _;
    let spell = |node: &str, was: &Option<String>| match was {
        Some(was) => format!("{node} (was {was})"),
        None => node.to_string(),
    };
    let side = |v: Option<&str>| v.unwrap_or("-").to_string();
    let reason = |r: &Option<Reason>| match r {
        Some(r) => format!(" ({})", r.as_str()),
        None => String::new(),
    };
    let _ = writeln!(out, "norms:");
    if norms.is_empty() {
        let _ = writeln!(out, "  no norm was evaluated at both commits");
    }
    for n in norms {
        if n.is_still() {
            let _ = writeln!(
                out,
                "  {} {}  no transition, applies to {} at both",
                n.layer, n.norm, n.applies.carried
            );
            continue;
        }
        let _ = writeln!(out, "  {} {}:", n.layer, n.norm);
        if let Some(a) = &n.alignment {
            let _ = writeln!(out, "    alignment  {} -> {}", side(a.from), side(a.to));
        }
        for a in &n.applies.entered {
            let _ = writeln!(
                out,
                "    applies  entered {} ({})",
                spell(&a.node, &a.was),
                a.reason.as_str()
            );
        }
        for a in &n.applies.left {
            let _ = writeln!(
                out,
                "    applies  left {} ({})",
                spell(&a.node, &a.was),
                a.reason.as_str()
            );
        }
        let _ = writeln!(out, "    applies  carried {}", n.applies.carried);
        for v in n.verdicts.iter().flatten() {
            let _ = writeln!(
                out,
                "    verdict  {}  {} -> {}{}",
                spell(&v.node, &v.was),
                side(v.from),
                side(v.to),
                reason(&v.reason)
            );
        }
        if let Some(u) = n.unchanged {
            let _ = writeln!(out, "    verdicts unchanged {u}");
        }
        for q in n.quantities.iter().flatten() {
            let plain = |v: &Option<serde_json::Value>| match v {
                Some(v) => super::super::print::plain(v),
                None => "-".to_string(),
            };
            let _ = writeln!(
                out,
                "    quantity {} {}  {} -> {}{}",
                spell(&q.node, &q.was),
                q.name,
                plain(&q.before),
                plain(&q.after),
                reason(&q.reason)
            );
        }
    }
    let gap = |g: &GapRow| {
        let mut line = format!("{} {}", g.kind, g.layer);
        let term = g.spelled.as_ref().or(g.term.as_ref());
        for part in [term, g.subject_class.as_ref()].into_iter().flatten() {
            let _ = write!(line, " {part}");
        }
        if let Some(node) = &g.node {
            let _ = write!(line, " {}", spell(node, &g.was));
        }
        if about_a_norm(g.kind) {
            let _ = write!(line, "  ({})", g.norms.join(", "));
        }
        line
    };
    let _ = writeln!(out, "gaps:");
    for (what, rows) in [("opened", &gaps.opened), ("closed", &gaps.closed)] {
        for g in rows {
            let _ = writeln!(out, "  {what}  {}", gap(g));
        }
    }
    let _ = writeln!(out, "  carried  {}", gaps.carried);
    if !failures.is_empty() {
        let _ = writeln!(out, "failures:");
    }
    for f in failures {
        let f_ = &f.failure;
        let _ = writeln!(
            out,
            "  at {}  {}{}  {}: {}",
            f.state,
            f_.layer
                .as_deref()
                .map(|l| format!("{l} "))
                .unwrap_or_default(),
            f_.norm,
            f_.code,
            f_.message
        );
        for g in &f.withheld {
            let _ = writeln!(out, "    withheld  {}", gap(g));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::report::{QuantityRow, Spelled, SubjectRow, VerdictRow};
    use super::super::Declared;
    use super::*;
    use serde_json::json;

    fn d(id: &str, from: Option<&str>) -> Declared {
        Declared {
            id: id.to_string(),
            moved_from: from.map(str::to_string),
        }
    }

    fn row(applies: &[&str]) -> NormRow {
        NormRow {
            layer: "l".to_string(),
            norm: "n".to_string(),
            alignment: "aligned",
            unasked: Vec::new(),
            applies_to: applies.iter().map(|s| s.to_string()).collect(),
            parameters: Vec::new(),
            verdicts: None,
            quantities: None,
            summary: Vec::new(),
            declined: None,
        }
    }

    fn report(norms: Vec<NormRow>, gaps: Vec<Gap>) -> RunReport {
        RunReport {
            intersection: "i".to_string(),
            subject: SubjectRow {
                corpus: ".".to_string(),
                pin: "local".to_string(),
            },
            layers: Vec::new(),
            norms,
            gaps,
            failures: Vec::new(),
            overlaps: Vec::new(),
            violations: None,
            landed: None,
        }
    }

    fn bound(ids: &[&str]) -> BTreeMap<String, BTreeSet<String>> {
        BTreeMap::from([("l".to_string(), ids.iter().map(|s| s.to_string()).collect())])
    }

    fn q(node: &str, value: serde_json::Value) -> QuantityRow {
        QuantityRow {
            node: node.to_string(),
            name: "held".to_string(),
            value,
            preempted_by: Vec::new(),
        }
    }

    #[test]
    fn a_moved_node_is_named_at_head_and_carries_was() {
        let identity = Identity::read(&[d("a/old", None)], &[d("a/new", Some("a/old"))]);
        let mut b = row(&["a/old"]);
        b.verdicts = Some(vec![VerdictRow {
            node: "a/old".to_string(),
            verdict: "satisfied",
            preempted_by: Vec::new(),
        }]);
        let mut h = row(&["a/new"]);
        h.verdicts = Some(vec![VerdictRow {
            node: "a/new".to_string(),
            verdict: "violated",
            preempted_by: Vec::new(),
        }]);
        let (rb, rh) = (report(vec![b], vec![]), report(vec![h], vec![]));
        let (bb, bh) = (bound(&["a/old"]), bound(&["a/new"]));
        let changes = norms(
            &identity,
            &Side {
                report: &rb,
                bound: &bb,
            },
            &Side {
                report: &rh,
                bound: &bh,
            },
        );
        assert_eq!(changes[0].applies.carried, 1);
        let v = &changes[0].verdicts.as_ref().unwrap()[0];
        assert_eq!(
            (v.node.as_str(), v.was.as_deref(), v.from, v.to),
            ("a/new", Some("a/old"), Some("satisfied"), Some("violated"))
        );
        assert_eq!(changes[0].unchanged, Some(0));
    }

    #[test]
    fn a_quantity_says_why_a_side_has_none() {
        let identity = Identity::read(
            &[d("a/x", None), d("a/y", None), d("a/gone", None)],
            &[d("a/x", None), d("a/y", None)],
        );
        let mut b = row(&["a/x", "a/y", "a/gone"]);
        b.quantities = Some(vec![
            q("a/x", json!(2)),
            q("a/y", json!(1)),
            q("a/gone", json!(1)),
        ]);
        let mut h = row(&["a/x", "a/y"]);
        // The script says nothing of `a/y` at `head`, though the norm applies to it.
        h.quantities = Some(vec![q("a/x", json!(3))]);
        let (rb, rh) = (report(vec![b], vec![]), report(vec![h], vec![]));
        let (bb, bh) = (bound(&["a/x", "a/y", "a/gone"]), bound(&["a/x", "a/y"]));
        let changes = norms(
            &identity,
            &Side {
                report: &rb,
                bound: &bb,
            },
            &Side {
                report: &rh,
                bound: &bh,
            },
        );
        let rows: Vec<String> = changes[0]
            .quantities
            .as_ref()
            .unwrap()
            .iter()
            .map(|r| {
                format!(
                    "{} {:?} -> {:?} {:?}",
                    r.node,
                    r.before,
                    r.after,
                    r.reason.map(Reason::as_str)
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                "a/x Some(Number(2)) -> Some(Number(3)) None",
                "a/gone Some(Number(1)) -> None Some(\"absent\")",
                "a/y Some(Number(1)) -> None Some(\"no-value\")",
            ]
        );
        // No verdicts at either state: the field is absent, not empty.
        assert!(changes[0].verdicts.is_none() && changes[0].unchanged.is_none());
    }

    #[test]
    fn a_norm_at_one_state_only_is_not_evaluated_at_the_other() {
        let identity = Identity::read(&[d("a/x", None)], &[d("a/x", None)]);
        let (rb, rh) = (report(vec![], vec![]), report(vec![row(&["a/x"])], vec![]));
        let bb = bound(&["a/x"]);
        let changes = norms(
            &identity,
            &Side {
                report: &rb,
                bound: &bb,
            },
            &Side {
                report: &rh,
                bound: &bb,
            },
        );
        let a = &changes[0].applies.entered[0];
        assert_eq!((a.node.as_str(), a.reason), ("a/x", Reason::NotEvaluated));
        let al = changes[0].alignment.as_ref().unwrap();
        assert_eq!((al.from, al.to), (None, Some("aligned")));
    }

    /// [`gaps`] of two states that hold these gaps and no failure.
    fn joined(
        identity: &Identity,
        renames: &BTreeMap<String, String>,
        base: Gap,
        head: Gap,
    ) -> GapChange {
        let (rb, rh) = (report(vec![], vec![base]), report(vec![], vec![head]));
        let none = BTreeMap::new();
        let side = |report| Side {
            report,
            bound: &none,
        };
        let (change, withheld) = gaps(identity, renames, &side(&rb), &side(&rh));
        assert!(withheld.is_empty(), "no norm failed: {withheld:?}");
        change
    }

    fn missing(class: &str, node: &str) -> Gap {
        Gap {
            kind: "missing-property",
            layer: "l".to_string(),
            term: Some("claim.certainty".to_string()),
            subject_class: Some(class.to_string()),
            norms: vec!["n".to_string()],
            nodes: vec![node.to_string()],
            spelled: None,
        }
    }

    #[test]
    fn a_gap_on_a_renamed_class_and_a_moved_node_is_carried() {
        let identity = Identity::read(
            &[d("filing/brief", None)],
            &[d("pleading/brief", Some("filing/brief"))],
        );
        let renames = class_renames(
            &identity,
            &BTreeSet::from(["filing".to_string()]),
            &BTreeSet::from(["pleading".to_string()]),
            &["pleading/brief".to_string()],
        );
        assert_eq!(renames.get("filing").map(String::as_str), Some("pleading"));
        let change = joined(
            &identity,
            &renames,
            missing("filing", "filing/brief"),
            missing("pleading", "pleading/brief"),
        );
        assert!(change.opened.is_empty() && change.closed.is_empty());
        assert_eq!(change.carried, 1);

        // Without the class rename the same gap is one closed and one opened.
        let change = joined(
            &identity,
            &BTreeMap::new(),
            missing("filing", "filing/brief"),
            missing("pleading", "pleading/brief"),
        );
        assert_eq!((change.opened.len(), change.closed.len()), (1, 1));
        assert_eq!(change.closed[0].node.as_deref(), Some("pleading/brief"));
        assert_eq!(change.closed[0].was.as_deref(), Some("filing/brief"));
    }

    /// `n` found the gap on `filing/brief` at `base` and failed at `head`, where the brief is
    /// `filing/summary`. Whether `other` answers for the gap is read under the name at `head`, and
    /// of a norm that did not fail there (#3022).
    #[test]
    fn a_missing_property_is_known_where_another_norm_selects_the_moved_node() {
        let identity = Identity::read(
            &[d("filing/brief", None)],
            &[d("filing/summary", Some("filing/brief"))],
        );
        let failure = |norm: &str| Failure {
            layer: Some("l".to_string()),
            norm: norm.to_string(),
            ..Failure::default()
        };
        let change = |selects: &str, failed: &[&str]| {
            let rb = report(vec![], vec![missing("filing", "filing/brief")]);
            let mut other = row(&[selects]);
            other.norm = "other".to_string();
            let mut rh = report(vec![other], vec![]);
            rh.failures = failed.iter().map(|n| failure(n)).collect();
            let none = BTreeMap::new();
            let side = |report| Side {
                report,
                bound: &none,
            };
            let (change, withheld) = gaps(&identity, &BTreeMap::new(), &side(&rb), &side(&rh));
            let named: Vec<String> = failures(Vec::new(), rh.failures, withheld)
                .iter()
                .map(|f| {
                    let rows = f.withheld.iter();
                    let rows = rows.map(|g| (g.node.as_deref(), g.was.as_deref()));
                    format!(
                        "{} {} {:?}",
                        f.state,
                        f.failure.norm,
                        rows.collect::<Vec<_>>()
                    )
                })
                .collect();
            (change.closed.len(), named)
        };
        let gap = r#"[(Some("filing/summary"), Some("filing/brief"))]"#;
        assert_eq!(
            change("filing/summary", &["n"]),
            (1, vec!["head n []".to_string()])
        );
        assert_eq!(
            change("filing/brief", &["n"]),
            (0, vec![format!("head n {gap}")])
        );
        // `other` failed too, and is not in the gap's norms. A second failure of `n` lists nothing.
        assert_eq!(
            change("filing/summary", &["other", "n", "n"]),
            (
                0,
                vec![
                    "head other []".to_string(),
                    format!("head n {gap}"),
                    "head n []".to_string(),
                ]
            )
        );
    }

    /// One norm that lacks a class at `base` and the relationship of its name at `head`, with
    /// another term at both: the two gaps differ in nothing the report's fields say (#2829).
    #[test]
    fn a_norm_that_lacks_a_class_and_then_a_relationship_of_its_name_is_two_gaps() {
        let unaligned = |spelled: &str| Gap {
            kind: "unaligned-norm",
            layer: "l".to_string(),
            term: Some("claim, source".to_string()),
            subject_class: None,
            norms: vec!["n".to_string()],
            nodes: Vec::new(),
            spelled: Some(Spelled {
                text: spelled.to_string(),
                shared: false,
            }),
        };
        let (class, relationship) = (
            "class claim, class source",
            "class claim, relationship source",
        );
        let identity = Identity::read(&[], &[]);
        let change = |base: &str, head: &str| {
            joined(
                &identity,
                &BTreeMap::new(),
                unaligned(base),
                unaligned(head),
            )
        };
        let two = change(class, relationship);
        assert_eq!((two.opened.len(), two.closed.len(), two.carried), (1, 1, 0));
        let mut out = String::new();
        render(&mut out, &[], &two, &[]);
        assert!(
            out.contains("  opened  unaligned-norm l class claim, relationship source  (n)\n")
                && out.contains("  closed  unaligned-norm l class claim, class source  (n)\n"),
            "{out}"
        );
        assert_eq!(change(class, class).carried, 1);
    }

    #[test]
    fn a_class_two_head_classes_came_from_is_no_rename() {
        let identity = Identity::read(
            &[d("a/x", None), d("a/y", None)],
            &[d("b/x", Some("a/x")), d("c/y", Some("a/y"))],
        );
        let renames = class_renames(
            &identity,
            &BTreeSet::from(["a".to_string()]),
            &BTreeSet::from(["b".to_string(), "c".to_string()]),
            &["b/x".to_string(), "c/y".to_string()],
        );
        assert!(renames.is_empty(), "{renames:?}");
    }
}
