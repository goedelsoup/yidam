//! Every committed scenario loads.
//!
//! `scenario::load` is reached from `harness run` and `harness judge`, and both call a model.
//! Without this test a scenario with a misspelled key, or an `id` left behind by a rename, is
//! found when someone pays for a run. This needs no model and no API key.

use std::path::PathBuf;

use yidam_harness::scenario;

fn scenarios_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scenarios")
}

fn loaded() -> Vec<(PathBuf, anyhow::Result<scenario::Scenario>)> {
    let root = scenarios_root();
    scenario::load_dir(&root).unwrap_or_else(|e| panic!("{}: {e:#}", root.display()))
}

/// The test below passes on an empty directory, so the directory is held to not being empty.
#[test]
fn there_is_at_least_one_scenario_to_check() {
    assert!(
        !loaded().is_empty(),
        "no scenario under {}. The test below has nothing to assert, and passes for that \
         reason rather than because anything is right.",
        scenarios_root().display()
    );
}

#[test]
fn every_committed_scenario_loads() {
    let failures: Vec<String> = loaded()
        .into_iter()
        .filter_map(|(_, result)| result.err().map(|e| format!("{e:#}")))
        .collect();
    assert!(
        failures.is_empty(),
        "{} scenario file(s) do not load:\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
}
