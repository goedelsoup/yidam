//! A binding's `[[precedence]]`, and the overlaps no entry covers (RFC-0079 §10).
//!
//! The entries are held to the binding when it is parsed, and to the layers' norms once each
//! layer is evaluated. They annotate rows and change no verdict and no quantity.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use anyhow::{bail, Result};

use super::decl::{BindingFile, PrecedenceDecl};
use super::evaluate::LayerOutcome;
use super::opened::{node_id, Opened};
use super::report::{NormRef, NormRow, OverlapRow, PreemptionRow, ViolationRow};
use super::{judge, names_missing};

/// One side of a `[[precedence]]` entry: a layer, or one norm in it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Side {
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
pub(super) fn refuse_circle(
    file: &str,
    decls: &[PrecedenceDecl],
    layers: &BTreeSet<String>,
) -> Result<()> {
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
pub(super) type Step<'a> = (usize, Place<'a>, Place<'a>);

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
pub(super) struct Precedence {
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
pub(super) fn refuse_sides(file: &str, binding: &BindingFile) -> Result<()> {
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
pub(super) fn resolve_precedence(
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
pub(super) fn pairs_nothing(
    file: &str,
    decl: &PrecedenceDecl,
    outcomes: &[LayerOutcome],
) -> Option<String> {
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
pub(super) fn preempt(norms: &mut [NormRow], precedence: &[Precedence]) {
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
pub(super) fn overlaps(norms: &[NormRow], precedence: &[Precedence]) -> Vec<OverlapRow> {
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
pub(super) fn violations(norms: &[NormRow]) -> Vec<ViolationRow> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_precedence_side_is_a_layer_or_a_norm_split_on_the_first_colon() {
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
            let decls: Vec<PrecedenceDecl> = entries
                .iter()
                .map(|(over, by)| PrecedenceDecl {
                    over: over.to_string(),
                    by: by.to_string(),
                    because: "ruling/x".to_string(),
                })
                .collect();
            let layers = ["a", "b", "c"].map(String::from).into();
            refuse_circle("f", &decls, &layers).is_err()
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
    /// it is refused exactly where [`Sides::pairs`], which marks the rows, leads some norm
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
        let loops = |entries: &[Sides]| {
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
                    let decls: Vec<PrecedenceDecl> = [i, j, k]
                        .iter()
                        .map(|n| PrecedenceDecl {
                            over: all[*n].0.clone(),
                            by: all[*n].1.clone(),
                            because: "ruling/x".to_string(),
                        })
                        .collect();
                    let entries: Vec<_> = decls.iter().map(Sides::parse).collect();
                    let refused = refuse_circle("f", &decls, &layers).is_err();
                    assert_eq!(refused, loops(&entries), "{decls:?}");
                    *(if refused { &mut circles } else { &mut ends }) += 1;
                }
            }
        }
        assert!(circles > 100 && ends > 100, "{circles} {ends}");
    }
}
