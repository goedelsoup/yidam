//! The step contract: the names `yidam run` hands a step, and what each one holds.
//!
//! A step is invoked standing in its input tree, with four names always set and two set only
//! when its `reads` cover what they describe. This module is that contract as a type, so a
//! consumer that launches, inspects or customizes a step reads it the way the CLI writes it.
//!
//! # It reads no environment
//!
//! [`read_step_contract`] is handed a lookup, not the process environment. A caller at the edge
//! passes `|name| std::env::var(name).ok()`; a runner building a child's environment passes its
//! own map. Nothing here creates a directory either: [`StepContract::computed_dir`] is a path.
//!
//! # A calculator imports the kit, not this
//!
//! A calculator's input state is the digest of what its `reads` admit, and a package installed
//! from a registry is outside it. So a calculator reads the contract through the prelude kit,
//! `.yidam/.vendor/prelude/kit/`, which it lists in `reads` (RFC-0056 §2.4). The kit and this
//! module refuse a missing name in the same words, and a CLI test holds them to it.

use std::fmt;

/// The input tree the step stands in. Always set.
pub const IN: &str = "YIDAM_IN";
/// The scratch tree the step writes into, which `yidam run` commits. Always set.
pub const OUT: &str = "YIDAM_OUT";
/// The name of the step being run. Always set.
pub const STEP: &str = "YIDAM_STEP";
/// The commit the step's inputs were read at. Always set.
pub const INPUT_COMMIT: &str = "YIDAM_INPUT_COMMIT";
/// The resolved corpus, when the step's `reads` admit a corpus node.
pub const GRAPH: &str = "YIDAM_GRAPH";
/// The declarations of the tables the step reads, when it reads any (RFC-0059 §2.4).
pub const TABLES: &str = "YIDAM_TABLES";

/// Every name in the contract: the four always set, then the two that may be absent.
pub const NAMES: [&str; 6] = [IN, OUT, STEP, INPUT_COMMIT, GRAPH, TABLES];

/// Where a calculator writes, under [`OUT`].
pub const COMPUTED: &str = ".yidam/computed";

/// The contract as one step was handed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepContract {
    pub input_dir: String,
    pub output_dir: String,
    pub step: String,
    pub input_commit: String,
    pub graph: Option<String>,
    pub tables: Option<String>,
}

/// A name the contract always sets, found unset or blank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingName {
    pub name: &'static str,
}

impl MissingName {
    /// What the name holds, in the words of the refusal.
    pub fn what(&self) -> &'static str {
        match self.name {
            IN => "input tree",
            OUT => "output tree",
            STEP => "step name",
            _ => "input commit",
        }
    }
}

impl fmt::Display for MissingName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "no {}: ${} is unset. Is this step running under `yidam run`?",
            self.what(),
            self.name
        )
    }
}

impl std::error::Error for MissingName {}

/// A value that is blank after trimming is no value.
fn present(value: Option<String>) -> Option<String> {
    value.filter(|v| !v.trim().is_empty())
}

/// Read the contract through `lookup`. The first of the four always-set names that is unset or
/// blank, in [`NAMES`] order, is refused. A blank [`GRAPH`] or [`TABLES`] is absent. Every value
/// is kept as it was set.
pub fn read_step_contract(
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<StepContract, MissingName> {
    let required = |name: &'static str| present(lookup(name)).ok_or(MissingName { name });
    Ok(StepContract {
        input_dir: required(IN)?,
        output_dir: required(OUT)?,
        step: required(STEP)?,
        input_commit: required(INPUT_COMMIT)?,
        graph: present(lookup(GRAPH)),
        tables: present(lookup(TABLES)),
    })
}

impl StepContract {
    /// [`COMPUTED`] under the output tree, joined with `/`. Nothing is created.
    pub fn computed_dir(&self) -> String {
        format!("{}/{COMPUTED}", self.output_dir.trim_end_matches('/'))
    }

    /// The JSON form the parity fixtures compare.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "input_dir": self.input_dir,
            "output_dir": self.output_dir,
            "step": self.step,
            "input_commit": self.input_commit,
            "graph": self.graph,
            "tables": self.tables,
            "computed_dir": self.computed_dir(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    #[test]
    fn a_missing_name_is_refused_in_order() {
        let e = env(&[(OUT, "/o"), (STEP, " ")]);
        let got = read_step_contract(|n| e.get(n).cloned());
        assert_eq!(got, Err(MissingName { name: IN }));
        let e = env(&[(IN, "/i"), (OUT, "/o"), (STEP, " ")]);
        let got = read_step_contract(|n| e.get(n).cloned());
        assert_eq!(
            got.map_err(|m| m.to_string()),
            Err(
                "no step name: $YIDAM_STEP is unset. Is this step running under `yidam run`?"
                    .into()
            )
        );
    }

    #[test]
    fn the_computed_dir_takes_no_second_slash() {
        let e = env(&[(IN, "/i"), (OUT, "/o/"), (STEP, "s"), (INPUT_COMMIT, "c")]);
        let got = read_step_contract(|n| e.get(n).cloned()).map(|c| c.computed_dir());
        assert_eq!(got, Ok("/o/.yidam/computed".to_string()));
    }
}
