//! What `intersect run` and `intersect check` report, as the rows `--format json` writes, and the
//! files a landed record says each row rests on.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::decl::RoleFile;
use super::maps::Maps;
use super::{collate, land};

/// A name with what it is in the role, for a term `maps` leaves unbound. A name that is both is
/// the one left unbound, since `refuse_two_unbound` lets one be. A term that is neither, such
/// as a filter on a hop, is itself.
fn spell_term(term: &str, role: &RoleFile, maps: &Maps) -> String {
    if role.classes.contains_key(term) && maps.subject_classes(term).is_empty() {
        format!("class {term}")
    } else if role.relationships.contains_key(term) {
        format!("relationship {term}")
    } else {
        term.to_string()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct FileRow {
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Serialize)]
pub struct SubjectRow {
    pub corpus: String,
    pub pin: String,
}

#[derive(Debug, Serialize)]
pub struct LayerRow {
    /// The layer's `name` in the binding, or its corpus where it gives none.
    pub name: String,
    pub corpus: String,
    pub role: String,
    pub pin: String,
    pub files: Vec<FileRow>,
}

#[derive(Debug, Serialize)]
pub struct NormRow {
    pub layer: String,
    pub norm: String,
    /// `aligned`, `partial` or `unaligned`.
    pub alignment: &'static str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unasked: Vec<String>,
    pub applies_to: Vec<String>,
    /// The declared parameters the norm holds, each passed to its `measures` script. Absent
    /// where it holds none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<ParameterRow>,
    /// One row per selected node, where the norm has a `judges` module and it obeyed the law.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdicts: Option<Vec<VerdictRow>>,
    /// What the norm's `measures` script said, where it ran and obeyed the law.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantities: Option<Vec<QuantityRow>>,
    /// The script's own summary: about the norm and no one node.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub summary: Vec<SummaryRow>,
    /// Why this binary did not evaluate the norm's `measures` script. Not a failure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declined: Option<String>,
}

/// One parameter a norm holds: a property its role declares, and the number it holds
/// (RFC-0087 §2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParameterRow {
    pub name: String,
    /// An integer or a finite decimal.
    pub value: serde_json::Value,
}

/// One named quantity a `measures` script gives a selected node (RFC-0079 §7).
#[derive(Debug, Serialize, Deserialize)]
pub struct QuantityRow {
    pub node: String,
    /// The signal's name, which is the norm's own and claims nothing corpus-wide.
    pub name: String,
    /// Text, an integer, a number or a flag. A text that named a node is its id.
    pub value: serde_json::Value,
    /// The other side's norms the host's `[[precedence]]` follows over this one on this node,
    /// where they measure it too. The row stands: precedence changes no value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preempted_by: Vec<PreemptionRow>,
}

/// One entry of a `measures` script's summary.
#[derive(Debug, Serialize, Deserialize)]
pub struct SummaryRow {
    pub name: String,
    pub value: serde_json::Value,
}

/// What a `judges` module says of one selected node (RFC-0079 §6).
#[derive(Debug, Serialize, Deserialize)]
pub struct VerdictRow {
    pub node: String,
    /// `satisfied`, `violated` or `undetermined`.
    #[serde(deserialize_with = "verdict_word")]
    pub verdict: Word,
    /// The other side's verdicts the host's `[[precedence]]` follows over this one. The row
    /// stands: precedence changes no verdict.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preempted_by: Vec<PreemptionRow>,
}

/// A norm on the `by` side of a `[[precedence]]` entry that judges, or measures, the node an
/// `over` row judges, or measures.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PreemptionRow {
    pub layer: String,
    pub norm: String,
    /// The host's node that says why.
    pub because: String,
}

/// One norm of one layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NormRef {
    pub layer: String,
    pub norm: String,
}

/// A node that norms of more than one layer select, with no `[[precedence]]` between them.
/// Listed, and not judged.
#[derive(Debug, Serialize)]
pub struct OverlapRow {
    pub node: String,
    pub norms: Vec<NormRef>,
}

/// A `violated` verdict that fails the run of a binding with `fail_on_violated` (#2624).
#[derive(Debug, Serialize)]
pub struct ViolationRow {
    pub layer: String,
    pub norm: String,
    pub node: String,
}

#[derive(Debug, Serialize)]
pub struct Gap {
    /// One of [`GAP_KINDS`].
    pub kind: &'static str,
    pub layer: String,
    pub term: Option<String>,
    pub subject_class: Option<String>,
    pub norms: Vec<String>,
    /// For `missing-property`: the selected nodes that carry no value.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
    /// What each name in `term` is in the role. The text reports read it, and the JSON does not
    /// hold it (#2829).
    #[serde(skip)]
    pub(crate) spelled: Option<Spelled>,
}

impl Gap {
    /// `term` as the text reports print it: where the role gives a class and a relationship one
    /// of its names, it says which of the two is unbound.
    pub(super) fn text_term(&self) -> Option<&str> {
        match &self.spelled {
            Some(s) if s.shared => Some(&s.text),
            _ => self.term.as_deref(),
        }
    }
}

/// A gap's `term` with what each name in it is in the role. A role may give a class and a
/// relationship one name, so a diff tells two states' gaps apart by `text` and not by `term`.
/// `refuse_two_unbound` keeps it unambiguous at one state.
#[derive(Debug)]
pub(crate) struct Spelled {
    /// "class source", "relationship source", or several with a comma between.
    pub(crate) text: String,
    /// Whether one of the names is both a class and a relationship.
    pub(crate) shared: bool,
}

impl Spelled {
    pub(super) fn of<T: AsRef<str>>(names: &[T], role: &RoleFile, maps: &Maps) -> Self {
        let names = || names.iter().map(AsRef::as_ref);
        Self {
            text: names()
                .map(|n| spell_term(n, role, maps))
                .collect::<Vec<_>>()
                .join(", "),
            shared: names()
                .any(|n| role.classes.contains_key(n) && role.relationships.contains_key(n)),
        }
    }
}

/// The five kinds of gap, in the order the report lists them (RFC-0079 §9).
pub const GAP_KINDS: [&str; 5] = [
    "unbound-term",
    "unaligned-norm",
    "missing-property",
    "unbound-subject-class",
    "empty-norm",
];

/// A norm that could not be evaluated: refused by the role's check, or, translated, by the
/// subject's; or a `judges` module that failed, which gives no verdict on any node; or a
/// `measures` script that failed, which gives no quantity.
#[derive(Debug, Default, Serialize)]
pub struct Failure {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    pub norm: String,
    /// The `selects` refused, or, for a judge's or a measure's failure, its file's path.
    pub query: String,
    pub code: String,
    pub message: String,
    /// The fixture a role's check was reading when its judge failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixture: Option<String>,
    /// The rule that failed: `data.norm.violated`, or a test's path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// For `intersection-not-equivariant`: `tokens`, `order` or `unbound-nodes`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variation: Option<String>,
    /// For `intersection-not-equivariant`: the first row that differs, by node id, or
    /// `summary` where a measure's summary differs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row: Option<String>,
}

impl Failure {
    /// Whether this is a failure of `norm` in `layer`. One with no layer is of every layer's.
    pub(crate) fn is_of(&self, layer: &str, norm: &str) -> bool {
        self.norm == norm && self.layer.as_deref().is_none_or(|l| l == layer)
    }
}

/// A closed report word. Spelled through this alias where a row is read back, since serde
/// would borrow a field it sees written as `&str` from the input.
pub(crate) type Word = &'static str;

/// One of a closed set of report words, read back as the `&'static str` the report holds.
/// A collation's seat pod writes its column as JSON, and the pod that collates reads it back
/// (RFC-0086, Phase 6).
pub(crate) fn report_word<'de, D: serde::Deserializer<'de>>(
    d: D,
    words: &[&'static str],
) -> std::result::Result<&'static str, D::Error> {
    let got = String::deserialize(d)?;
    words
        .iter()
        .find(|w| **w == got)
        .copied()
        .ok_or_else(|| serde::de::Error::unknown_variant(&got, &[]))
}

fn verdict_word<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<&'static str, D::Error> {
    report_word(d, &["satisfied", "violated", "undetermined"])
}

#[derive(Debug, Serialize)]
pub struct RunReport {
    pub intersection: String,
    pub subject: SubjectRow,
    pub layers: Vec<LayerRow>,
    pub norms: Vec<NormRow>,
    pub gaps: Vec<Gap>,
    pub failures: Vec<Failure>,
    /// Nodes selected by norms of more than one layer with no `[[precedence]]` between them.
    pub overlaps: Vec<OverlapRow>,
    /// The verdicts that fail this run, where the binding sets `fail_on_violated`: empty when
    /// none does, and absent from a binding that did not opt in and from `check`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub violations: Option<Vec<ViolationRow>>,
    /// The record `--land` committed. Absent from a run that was not asked to land.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub landed: Option<land::Landed>,
}

impl RunReport {
    /// `intersect run`'s own verdict: every norm was evaluated, and no verdict the binding
    /// fails on was given.
    pub(super) fn passed(&self) -> bool {
        self.failures.is_empty() && self.violations.as_ref().is_none_or(Vec::is_empty)
    }
}

/// The files a run read, for a record that names them (RFC-0079, the landed record). The
/// report lists a layer's files once; a landed row lists the ones its own norm used.
pub(super) struct Basis {
    /// The binding file, from the host's root.
    pub(super) binding: FileRow,
    /// Each layer's files, by the layer's name.
    pub(super) layers: BTreeMap<String, LayerBasis>,
    /// What the binding says that does nothing, for stderr. No report field holds it.
    pub(super) warnings: Vec<String>,
}

/// The files one layer read.
pub(super) struct LayerBasis {
    /// The layer's `role.toml`, from the rule corpus's root.
    pub(super) role: FileRow,
    /// Each norm's own files, by norm id.
    pub(super) norms: BTreeMap<String, Vec<FileRow>>,
}

#[derive(Debug, Serialize)]
pub struct FixtureRow {
    pub fixture: String,
    pub applies_to: Vec<String>,
    /// As [`NormRow::verdicts`], for the fixture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdicts: Option<Vec<VerdictRow>>,
    /// As [`NormRow::quantities`], for the fixture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantities: Option<Vec<QuantityRow>>,
    /// As [`NormRow::summary`], for the fixture.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub summary: Vec<SummaryRow>,
    /// As [`NormRow::declined`], for the fixture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declined: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RoleNormRow {
    pub norm: String,
    /// As [`NormRow::parameters`]: what the norm's script is passed over each fixture.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<ParameterRow>,
    pub fixtures: Vec<FixtureRow>,
}

#[derive(Debug, Serialize)]
pub struct RoleRow {
    pub corpus: String,
    pub role: String,
    pub description: String,
    pub files: Vec<FileRow>,
    pub norms: Vec<RoleNormRow>,
    pub failures: Vec<Failure>,
}

#[derive(Debug, Serialize)]
pub struct CheckReport {
    pub roles: Vec<RoleRow>,
    pub intersections: Vec<RunReport>,
    /// Every collation, each as `intersect collate` would report it (RFC-0086 §7). Absent
    /// where the host authors none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub collations: Vec<collate::CollateReport>,
    /// The gate's verdict: no failure and no gap anywhere.
    pub passed: bool,
}

impl CheckReport {
    pub(super) fn is_empty(&self) -> bool {
        self.roles.is_empty() && self.intersections.is_empty() && self.collations.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gap_kinds_are_the_five_rfc_0079_names() {
        assert_eq!(
            GAP_KINDS,
            [
                "unbound-term",
                "unaligned-norm",
                "missing-property",
                "unbound-subject-class",
                "empty-norm"
            ]
        );
    }
}
