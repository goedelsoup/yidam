//! `yidam migrate --format json`, held to `report.schema.json` (#2747).
//!
//! A migration's report is one struct and every operation fills a different part of it, so no
//! single run carries it. Each operation here runs with `--dry-run`, over a corpus made to give
//! it something to say, and one is applied, because a dry run has nothing to stage. Between them
//! they carry every field the contract declares.

use crate::common::{assert_emits, assert_shape};
use crate::migrate::{carrying_a_legacy_paragraph, with_old_agents, with_old_scaffold};
use crate::migrate::{Corpus, NODE, OLD_AGENTS, QUESTIONS};
use crate::migrate_move::{edit, forked};
use crate::migrate_restructure::{listed, LOWER_LIST, PROMOTE, TAILWATER_LIST};

const LOWER: &str = ".yidam/corpus/reach/lower-canyon.yml";
const ENTRY: &str = ".yidam/catalog/usgs-nwis.md";

/// `migrate <operation> --dry-run --format json`: the report, whatever the exit status.
fn plan(c: &Corpus, operation: &[&str]) -> serde_json::Value {
    report(c, &[&["migrate", "--dry-run"], operation].concat())
}

/// `args` with `--format json` after the command: the report, whatever the exit status.
pub(crate) fn report(c: &Corpus, args: &[&str]) -> serde_json::Value {
    let args = [&args[..1], &["--format", "json"], &args[1..]].concat();
    let out = crate::common::yidam()
        .current_dir(c.path())
        .args(&args)
        .output()
        .unwrap();
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        let stderr = String::from_utf8_lossy(&out.stderr);
        panic!("{args:?} did not print JSON: {e}\n{stderr}")
    })
}

#[test]
fn every_migration_reports_what_the_contract_declares() {
    let mut docs = Vec::new();

    // The operations that change a class, over the example as it ships.
    let c = Corpus::with_questions();
    for operation in [
        "class gage station",
        "property gage parameter parameter_code",
        "edge reach measured-by concept",
        "remove-property reach regulated",
        "split reach canyon lower-canyon",
        "remove-edge reach measured-by",
        "locations",
        "pins",
        // Refused, so `blocked` holds the reason and `applied` is false.
        "retype gage units date",
        "merge gage reach",
        "retire gage",
        "move-edge reach measured-by gage",
        "value reach claim_tag a b",
    ] {
        docs.push(plan(&c, &operation.split(' ').collect::<Vec<_>>()));
    }
    // A question set that does not read is named and left alone.
    let broken = c.read(QUESTIONS).replace("version: 1\n", "version: 9\n");
    std::fs::write(c.path().join(QUESTIONS), broken).unwrap();
    docs.push(plan(&c, &["class", "gage", "station"]));

    docs.push(plan(
        &listed(LOWER_LIST, TAILWATER_LIST),
        PROMOTE.split_first().unwrap().1,
    ));
    let keep = ["move-property", "reach", "regulated", "gage", "--keep"];
    docs.push(plan(&forked(), &keep));

    // The operations that change data, each over the data it changes.
    let c = Corpus::new();
    edit(
        &c,
        LOWER,
        "\nproperties:\n",
        "\n  It is cut off [verified — #362], and stays so [verified — by its own account].\n\
         properties:\n",
    );
    docs.push(plan(&c, &["references"]));

    let c = Corpus::new();
    carrying_a_legacy_paragraph(&c);
    docs.push(plan(&c, &["findings"]));
    let reworded = c
        .read(NODE)
        .replace("What follows\n  from that", "What\n  follows");
    std::fs::write(c.path().join(NODE), reworded).unwrap();
    docs.push(plan(&c, &["findings"]));

    let c = Corpus::new();
    with_old_agents(&c, OLD_AGENTS, true);
    docs.push(plan(&c, &["routes"]));

    let c = Corpus::new();
    with_old_scaffold(&c);
    docs.push(plan(&c, &["scaffold"]));

    let c = Corpus::new();
    let entry = c.read(ENTRY);
    let at = entry.find("location:").expect("the entry has a location");
    let (head, tail) = entry.split_at(at);
    let claims = "used-by:\n  - ../corpus/reach/withdrawn.yml\n";
    std::fs::write(c.path().join(ENTRY), format!("{head}{claims}{tail}")).unwrap();
    docs.push(plan(&c, &["used-by"]));

    let c = Corpus::new();
    docs.push(report(&c, &["migrate", "class", "gage", "station"]));

    assert_emits("migrate", &docs, &[]);
    assert_shape("migrate", &docs, &[]);
}
