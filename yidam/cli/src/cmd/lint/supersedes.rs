//! `supersedes-unresolved`: a decision record that replaces nothing this corpus holds (#3312).
//!
//! `supersedes:` is how a record says an earlier one no longer stands. Three readers follow it:
//! `decision-uncited`, the drafts `propose` holds back, and `source-decision-superseded`. A name
//! that reaches no record tells none of them anything, and the earlier record goes on standing.
//!
//! The names are resolved by [`Supersessions`], which reads the index `edge-source-unresolved`
//! reads. So a name reported here is one that reaches no record from a `source:` either.

use super::model::{Check, CheckSpec, Severity, Violation};
use crate::corpus::{DecisionIndex, DecisionRecord, Supersessions};

pub const SUPERSEDES_UNRESOLVED: CheckSpec = CheckSpec {
    id: "supersedes-unresolved",
    title: "A `supersedes:` that names no decision record",
    severity: Severity::Warn,
    rationale: "`supersedes:` is how a decision record says that an earlier one no longer \
         stands. A name that reaches no record replaces nothing: the earlier record goes on \
         standing, and `source-decision-superseded` says nothing of an edge that rests on it. \
         Name the record by its `id:` or by its file name without the extension. A record \
         written before this corpus kept its decisions here has no name to give, and belongs \
         in the prose. Warn, because the record still says what was decided, and nothing that \
         reads the corpus is wrong about anything but what it replaced. An empty list and a \
         blank value name nothing and are not reported.",
};

/// Each name in a `supersedes:` that reaches no record this corpus holds, once for each record.
pub fn supersedes_unresolved(decisions: &[DecisionRecord]) -> Check {
    let index = DecisionIndex::build(decisions);
    let violations = Supersessions::build(decisions, &index)
        .unresolved()
        .iter()
        .map(|(at, name)| {
            Violation::new(
                &decisions[*at].rel,
                format!(
                    "`{name}` is what this record says it `supersedes:`, and no decision record \
                     has that `id:` or file name. Correct the name, or take it out"
                ),
            )
        })
        .collect();
    Check::new(&SUPERSEDES_UNRESOLVED, violations)
}
