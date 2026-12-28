//! A norm's `measures` script, evaluated over the reduct (RFC-0079 §7).
//!
//! The script is a `.glu` beside `role.toml` with the entry point RFC-0042 already defines,
//! `Corpus -> Computed`, and it goes through that arm's one door,
//! [`crate::gluon_arm::evaluate`]: the closed prelude, the macro refusal and the call budget
//! are that function's and are not restated here. What it is applied to is the reduct
//! ([`super::reduct::Reduct::to_corpus`]), so a measure reads what a judge reads and nothing
//! else.
//!
//! **What comes back.** Each row is keyed by a token, and a row keyed by a token the norm did
//! not select is the rule failing, as a verdict on one is. A text value that is exactly a
//! token of the reduct is read back as the node it names, so a measure may answer with a
//! node. A signal's name is the norm's own: it is written under the norm in the report and
//! claims nothing corpus-wide. `Computed::summary` is carried as the norm's summary.
//!
//! **The law.** The rows are computed under the three variations a judge's verdicts are, by
//! the same loop ([`super::judge::law`]), and compared after the read-back. The comparison is
//! exact: a script that sums fractions in the order the nodes were written answers
//! differently in the last digit when the order moves, and that is the encoding being read.
//!
//! **A build without `calculators-gluon`** evaluates nothing and says so: the measure is
//! [`Outcome::Declined`], with the sentence the capability plan prints for the same missing
//! feature. That is not a failure. The role is correct and this binary is not the one that
//! runs it.

use std::collections::BTreeMap;

use serde_json::Value as Json;

use super::binding::Layer;
use super::decl::RoleFile;
use super::judge::{Refusal, RuleFile, Selected};
use super::report::ParameterRow;

/// A norm's `measures` script.
#[derive(Debug, Clone)]
pub(super) struct Measure {
    pub script: RuleFile,
}

/// Read the script a norm names, from beside `role.toml`.
///
/// A bare file name ending `.glu`, for the reason a judge's is bare: a role does not reach
/// outside its own directory for a rule. A missing file is a load error in every build, so a
/// light build and a full one agree on which roles load.
pub(super) fn load(
    files: &super::opened::RoleFiles,
    role: &str,
    norm: &str,
    name: &str,
) -> anyhow::Result<Measure> {
    let bare = !name.contains('/')
        && crate::paths::foreign_path(name).is_none()
        && name != ".."
        && name != ".";
    if !bare || !name.ends_with(".glu") {
        anyhow::bail!(
            "norm `{norm}` of role `{role}` is measured by `{name}`; a measure is the name of a \
             `.glu` script beside role.toml, not a path"
        );
    }
    match RuleFile::read(files, role, name)? {
        Some(script) => Ok(Measure { script }),
        None => anyhow::bail!(
            "norm `{norm}` of role `{role}` is measured by `{name}`, and \
             .yidam/roles/{role}/{name} does not exist"
        ),
    }
}

/// What a measure said, read back into node ids.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(not(feature = "calculators-gluon"), allow(dead_code))]
pub(super) struct Rows {
    /// `(node id, signal name)` → value.
    pub quantities: BTreeMap<(String, String), Json>,
    pub summary: BTreeMap<String, Json>,
}

/// A measure's answer, or why this binary gave none.
///
/// Each build constructs one variant and reads both, so each leaves one unconstructed.
#[derive(Debug)]
#[allow(dead_code)]
pub(super) enum Outcome {
    Measured(Rows),
    /// Not evaluated, and the reason, which names the feature.
    Declined(&'static str),
}

/// Evaluate `measure` over `baseline` and hold it to the law.
///
/// `parameters` are the norm's (RFC-0087 §3): written on every selected token's signal row,
/// beside `selected`, the same under every variation, because the law's group does not act
/// on the norm.
#[cfg(feature = "calculators-gluon")]
pub(super) fn measure(
    measure: &Measure,
    parameters: &[ParameterRow],
    layer: &Layer,
    role: &RoleFile,
    baseline: Selected<'_>,
    unbound: Selected<'_>,
) -> std::result::Result<Outcome, Refusal> {
    super::judge::law(
        baseline,
        unbound,
        |at, seed, order| typed::once(&measure.script, parameters, layer, role, at, seed, order),
        typed::first_difference,
    )
    .map(Outcome::Measured)
}

/// Decline: this build carries no engine for the script.
#[cfg(not(feature = "calculators-gluon"))]
pub(super) fn measure(
    _measure: &Measure,
    _parameters: &[ParameterRow],
    _layer: &Layer,
    _role: &RoleFile,
    _baseline: Selected<'_>,
    _unbound: Selected<'_>,
) -> std::result::Result<Outcome, Refusal> {
    Ok(Outcome::Declined(
        crate::capabilities::TYPED_ARM_COMPILED_OUT,
    ))
}

#[cfg(feature = "calculators-gluon")]
mod typed {
    use std::collections::BTreeSet;

    use serde_json::Value as Json;

    use super::{Layer, ParameterRow, Refusal, RoleFile, Rows, RuleFile, Selected};
    use crate::cmd::intersect::judge::code;
    use crate::cmd::intersect::reduct::{self, Order, Reduct};
    use crate::gluon_arm::{budget, marshal};

    /// The rows of `at` under one seed and one order.
    pub fn once(
        script: &RuleFile,
        parameters: &[ParameterRow],
        layer: &Layer,
        role: &RoleFile,
        at: Selected<'_>,
        seed: &str,
        order: Order,
    ) -> std::result::Result<Rows, Refusal> {
        let reduct = reduct::build(at.view, layer, role, at.ids, seed, order)
            .map_err(|m| Refusal::new(code::TOKEN_COLLISION, m))?;
        let outcome = crate::gluon_arm::evaluate(
            &script.name,
            &script.source,
            reduct.to_corpus(role, parameters),
            budget::DEFAULT_CALLS,
        )
        .map_err(|e| Refusal::new(code::EVALUATION_FAILED, format!("{e:#}").trim()))?;
        read_back(&reduct, &outcome.computed)
    }

    /// One value as the report writes it. A text that is a token is the node it names.
    fn value(reduct: &Reduct, v: &marshal::Value, at: &str) -> std::result::Result<Json, Refusal> {
        let refuse = |what: &str| {
            Err(Refusal::new(
                code::MALFORMED_ROW,
                format!("{at} is {what}, and a quantity is text, a number or a flag"),
            ))
        };
        match v {
            marshal::Value::Text(s) => Ok(Json::String(
                reduct.ids.get(s).cloned().unwrap_or_else(|| s.clone()),
            )),
            marshal::Value::Int(i) => Ok(Json::from(*i)),
            marshal::Value::Flag(b) => Ok(Json::Bool(*b)),
            marshal::Value::Number(f) => match serde_json::Number::from_f64(*f) {
                Some(n) => Ok(Json::Number(n)),
                None => refuse("not a finite number"),
            },
            marshal::Value::Empty => refuse("empty"),
            marshal::Value::Unrepresentable => refuse("a value no property type describes"),
        }
    }

    /// What the script returned, keyed by node id, or the rule that refuses it.
    pub fn read_back(
        reduct: &Reduct,
        computed: &marshal::Computed,
    ) -> std::result::Result<Rows, Refusal> {
        let malformed = |m: String| Refusal::new(code::MALFORMED_ROW, m);
        let selected: BTreeSet<&String> = reduct.selected().iter().collect();
        let mut rows = Rows::default();
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for row in &computed.signals {
            if !selected.contains(&row.node) {
                return Err(Refusal::new(
                    code::TOKEN_OUTSIDE_SELECTION,
                    format!(
                        "a row is keyed by `{}`, which is not a token of a node this norm selected",
                        row.node
                    ),
                ));
            }
            let id = reduct
                .ids
                .get(&row.node)
                .cloned()
                .unwrap_or_else(|| row.node.clone());
            if !seen.insert(row.node.as_str()) {
                return Err(malformed(format!(
                    "two rows are keyed by `{id}`, so the answer would depend on the order the \
                     script wrote them in"
                )));
            }
            for signal in &row.values {
                if signal.name.is_empty() {
                    return Err(malformed(format!("a quantity of `{id}` has no name")));
                }
                let v = value(
                    reduct,
                    &signal.value,
                    &format!("`{}` of `{id}`", signal.name),
                )?;
                if rows
                    .quantities
                    .insert((id.clone(), signal.name.clone()), v)
                    .is_some()
                {
                    return Err(malformed(format!(
                        "`{}` is said twice of `{id}`",
                        signal.name
                    )));
                }
            }
        }
        for signal in &computed.summary {
            if signal.name.is_empty() {
                return Err(malformed("an entry of the summary has no name".to_string()));
            }
            let v = value(
                reduct,
                &signal.value,
                &format!("`{}` in the summary", signal.name),
            )?;
            if rows.summary.insert(signal.name.clone(), v).is_some() {
                return Err(malformed(format!(
                    "`{}` is said twice in the summary",
                    signal.name
                )));
            }
        }
        Ok(rows)
    }

    /// The first quantity two answers disagree on: `(row, what was said)`.
    pub fn first_difference(a: &Rows, b: &Rows) -> Option<(String, String)> {
        let say = |v: Option<&Json>| match v {
            Some(v) => v.to_string(),
            None => "not given".to_string(),
        };
        let keys: BTreeSet<&(String, String)> =
            a.quantities.keys().chain(b.quantities.keys()).collect();
        for key in keys {
            let (x, y) = (a.quantities.get(key), b.quantities.get(key));
            if x != y {
                let (id, name) = key;
                return Some((
                    id.clone(),
                    format!(
                        "`{name}` of `{id}` is {} by the baseline and {}",
                        say(x),
                        say(y)
                    ),
                ));
            }
        }
        let names: BTreeSet<&String> = a.summary.keys().chain(b.summary.keys()).collect();
        for name in names {
            let (x, y) = (a.summary.get(name), b.summary.get(name));
            if x != y {
                return Some((
                    "summary".to_string(),
                    format!(
                        "`{name}` in the summary is {} by the baseline and {}",
                        say(x),
                        say(y)
                    ),
                ));
            }
        }
        None
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn rows(q: &[(&str, &str, Json)], s: &[(&str, Json)]) -> Rows {
            Rows {
                quantities: q
                    .iter()
                    .map(|(n, k, v)| ((n.to_string(), k.to_string()), v.clone()))
                    .collect(),
                summary: s
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.clone()))
                    .collect::<std::collections::BTreeMap<_, _>>(),
            }
        }

        #[test]
        fn the_first_difference_names_the_node_or_the_summary() {
            let a = rows(&[("x/a", "n", Json::from(1))], &[("total", Json::from(1))]);
            let b = rows(&[("x/a", "n", Json::from(2))], &[("total", Json::from(1))]);
            let (row, said) = first_difference(&a, &b).expect("they differ");
            assert_eq!(row, "x/a");
            assert!(
                said.contains("`n` of `x/a` is 1") && said.contains("and 2"),
                "{said}"
            );
            let c = rows(&[("x/a", "n", Json::from(1))], &[]);
            let (row, said) = first_difference(&a, &c).expect("they differ");
            assert_eq!(row, "summary");
            assert!(said.contains("not given"), "{said}");
            assert!(first_difference(&a, &a).is_none());
        }
    }
}
