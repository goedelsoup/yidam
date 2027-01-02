//! Which finding of a node an entry of the baseline is for, where the finding's words changed
//! (#3468).

use crate::common;
use crate::rename_references::{commit, corpus, node, read, write};

const TAIL: &str = ".yidam/corpus/reach/tail.yml";
const EDGE: &str = "  - target: ../gage/outlet.yml\n    relationship: near\n";

/// An entry stays with its finding when `lint` adds where the node went, and a new finding above it
/// on the same node is the new one. A baseline that an earlier release wrote reads so too, since
/// its words are the ones before the addition.
#[test]
fn journey_smoke_an_entry_stays_with_the_finding_it_is_about() {
    let tmp = corpus();
    let root = tmp.path();
    write(root, TAIL, &node("reach", "The end.", EDGE, ""));
    commit(root);
    common::run(root, &["lint", "--bless"]).ok();
    let blessed = read(root, ".yidam/lint-baseline.yml");
    let moved = node("gage", "It.", "", "moved-from: ../gage/outlet.yml\n");
    write(root, ".yidam/corpus/gage/mouth.yml", &moved);
    let both = format!("  - target: ./nothing.yml\n    relationship: near\n{EDGE}");
    write(root, TAIL, &node("reach", "The end.", &both, ""));
    commit(root);

    let found = || {
        let report = common::run(root, &["lint", "--format", "json"]).json();
        let checks = report["checks"].as_array().unwrap().clone();
        let dangling = checks.iter().find(|c| c["id"] == "dangling-edge").unwrap();
        let found = dangling["violations"].as_array().unwrap().iter();
        found
            .map(|v| {
                (
                    v["detail"].as_str().unwrap().to_string(),
                    v["in_baseline"].as_bool().unwrap(),
                )
            })
            .collect::<Vec<_>>()
    };
    let said = found();
    assert_eq!(said.len(), 2, "{said:?}");
    for (detail, held) in &said {
        assert_eq!(*held, detail.contains("outlet"), "{said:?}");
    }
    assert!(
        said.iter().any(|(d, _)| d.contains("the node is now at")),
        "{said:?}"
    );

    // Blessing both keeps the old one's clock with the old one.
    common::run(root, &["lint", "--bless"]).ok();
    let since = |text: &str, of: &str| {
        let at = text.find(of).unwrap();
        let since = at + text[at..].find("since: ").unwrap();
        text[since..].lines().next().unwrap().to_string()
    };
    let now = read(root, ".yidam/lint-baseline.yml");
    assert_eq!(since(&now, "gage/outlet"), since(&blessed, "gage/outlet"));
    assert_ne!(since(&now, "nothing"), since(&blessed, "gage/outlet"));
}
