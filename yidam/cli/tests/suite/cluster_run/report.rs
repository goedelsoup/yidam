//! Every `yidam cluster` report but `status`, held to `report.schema.json` (#2747).
//!
//! Each prints one record under the report envelope, and the record's shape is its command's.
//! [`Cluster::yidam_in`] keeps every report a cluster printed, so what is held here is what the
//! pods of a pipeline, a gather, a collation and a sweep of drafts said along the way.

use super::*;
use common::{assert_emits, assert_shape};

/// Every report of `command` that `clusters` printed.
fn printed(command: &str, clusters: &[&Cluster]) -> Vec<Value> {
    let docs: Vec<Value> = clusters
        .iter()
        .flat_map(|c| c.printed.lock().unwrap().clone())
        .filter(|(name, _)| name == command)
        .map(|(_, doc)| doc)
        .collect();
    assert!(!docs.is_empty(), "no `{command}` ran here");
    docs
}

#[test]
fn every_cluster_report_carries_what_the_contract_declares() {
    // A step that ran and landed, and the same step again, which has nothing to do.
    let pipeline = Cluster::new();
    pipeline.push_to_main(
        "configure: cap the open proposals, and date the questions",
        |root| {
            let config = root.join(".yidam/config.toml");
            let text = std::fs::read_to_string(&config).unwrap_or_default();
            std::fs::write(
                &config,
                format!(
                    "{text}\n[cluster]\nmax_open_proposals = 3\n\n[due]\nquestions_after = 1\n"
                ),
            )
            .unwrap();
        },
    );
    pipeline.admit();
    let step = pipeline.step("travel-tier", s(&pipeline.pin()["bundle"]));
    let landed = pipeline.land(&step);
    let fresh = pipeline.step("travel-tier", s(&landed["next"]["bundle"]));
    pipeline.land(&fresh);

    let gather = Cluster::new();
    gather.with_a_gather();
    let step = gather.gather_pods(s(&gather.pin()["bundle"]));
    gather.land(&step);
    // Planned again over a peer nobody installed, and a class two of the peer's stand for.
    gather.push_to_main(
        "configure: gather from more of alpha, and from omega",
        |root| {
            let file = root.join(".yidam/gathers/units.toml");
            let text = std::fs::read_to_string(&file).unwrap();
            let text = text.replace("gage = \"station\"", "gage = [\"station\", \"weir\"]");
            let omega = "\n[peers.omega]\nclasses = { gage = \"station\" }\n";
            std::fs::write(&file, text + omega).unwrap();
        },
    );
    let bundle = gather.pin()["bundle"].clone();
    let vault = gather.vault_url();
    gather.record(&[
        "cluster",
        "survey",
        "units",
        "--bundle",
        s(&bundle),
        "--vault-url",
        &vault,
    ]);

    let collation = collate_cluster();
    collation.land_collation("reviewing", &REVIEWING, s(&collation.pin()["bundle"]));

    let drafts = drafts::swept();

    let all = [&pipeline, &gather, &collation, &drafts];
    let of = |command: &str| printed(command, &all);
    assert_emits("cluster admit", &of("cluster admit"), &[]);
    assert_shape("cluster admit", &of("cluster admit"), &[]);
    assert_emits("cluster ask", &of("cluster ask"), &[]);
    assert_shape("cluster ask", &of("cluster ask"), &[]);
    assert_emits("cluster gather", &of("cluster gather"), &[]);
    assert_shape("cluster gather", &of("cluster gather"), &[]);
    assert_emits("cluster land", &of("cluster land"), &[]);
    assert_shape("cluster land", &of("cluster land"), &[]);
    assert_emits("cluster pin", &of("cluster pin"), &[]);
    assert_shape("cluster pin", &of("cluster pin"), &[]);
    assert_emits("cluster step", &of("cluster step"), &[]);
    assert_shape("cluster step", &of("cluster step"), &[]);
    assert_emits("cluster survey", &of("cluster survey"), &[]);
    // A survey lists the peers it decided not to ask, so none was asked and none matched.
    let never = [
        "gather_peer.asked",
        "gather_peer.pin",
        "gather_peer.unquotable[]",
    ];
    assert_shape("cluster survey", &of("cluster survey"), &never);
}
