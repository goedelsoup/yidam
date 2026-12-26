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
    let landed = gather.land(&step);
    // The same peers again, whose answers a person has merged.
    gather.push_to_main("merge: the gathered units", |root| {
        git(root, &["fetch", "-q", "origin", s(&landed["target"])]);
        git(root, &["checkout", "-q", "FETCH_HEAD", "--", "."]);
    });
    gather.gather_pods(s(&gather.pin()["bundle"]));
    // Planned again over a class two of the peer's stand for, a peer nobody installed, and one
    // peer for each other reason not to ask.
    gather.push_to_main(
        "configure: gather from more of alpha, and from four more",
        |root| {
            let file = root.join(".yidam/gathers/units.toml");
            let text = std::fs::read_to_string(&file).unwrap();
            let text = text.replace("gage = \"station\"", "gage = [\"station\", \"weir\"]");
            let more = "\n[peers.omega]\nclasses = { gage = \"station\" }\n\
                        \n[peers.bare]\nclasses = { gage = \"station\" }\n\
                        \n[peers.other]\nclasses = { well = \"station\" }\n";
            std::fs::write(&file, text + more).unwrap();
            let file = root.join(".yidam/tonpa/tonpa.lock");
            let mut lock = std::fs::read_to_string(&file).unwrap();
            for (name, commit) in [
                ("bare", ""),
                ("other", "commit = \"bbb2222\"\n"),
                ("unnamed", "commit = \"ccc3333\"\n"),
            ] {
                let digest = "0".repeat(64);
                let _ = write!(
                    lock,
                    "\n[[package]]\nname = \"{name}\"\nurl = \"http://127.0.0.1:9/{name}.yiz\"\n\
                     sha256 = \"{digest}\"\n{commit}"
                );
            }
            std::fs::write(&file, lock).unwrap();
            git(root, &["add", "-f", ".yidam/tonpa/tonpa.lock"]);
        },
    );
    let bundle = gather.pin()["bundle"].clone();
    let vault = gather.vault_url();
    let survey = gather.record(&[
        "cluster",
        "survey",
        "units",
        "--bundle",
        s(&bundle),
        "--vault-url",
        &vault,
    ]);

    // Alpha declares no `weir`, so the ask that names one finds a peer that is not aligned. Then
    // one that matches nothing, one whose bundle nobody serves, and one whose bundle is fetched.
    let ask = |ask: &Value| {
        let ask = ask.to_string();
        gather.record(&["cluster", "ask", "--ask", &ask, "--vault-url", &vault])
    };
    let first = &survey["asks"][0];
    ask(first);
    let mut one = first.clone();
    one.as_object_mut().unwrap().remove("also");
    one["query"] = "station[code=nothing]".into();
    ask(&one);
    let moved = peer_yiz("ddd4444");
    one["pin"] = "ddd4444".into();
    one["lock"]["sha256"] = sha256_hex(&moved).into();
    ask(&one);
    let mut answer = format!(
        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        moved.len()
    )
    .into_bytes();
    answer.extend(moved);
    let (port, served) = crate::catalog_fetch::serve_bytes(vec![answer]);
    one["lock"]["url"] = format!("http://127.0.0.1:{port}/alpha.yiz").into();
    ask(&one);
    served.join().unwrap();

    // A collation landed, and then found current; and a step whose verb is epistemic.
    let collation = collate_cluster();
    let landed = collation.land_collation("reviewing", &REVIEWING, s(&collation.pin()["bundle"]));
    collation.step("intersect/reviewing", s(&landed["next"]["bundle"]));
    let proposes = Cluster::new();
    proposes.push_to_main("scaffold: disclosure-envelope establishes", |root| {
        let manifest = root.join(".yidam/capabilities.toml");
        let text = std::fs::read_to_string(&manifest).unwrap();
        let at = text.find("[capability.disclosure-envelope]").unwrap();
        let (head, tail) = text.split_at(at);
        let tail = tail.replacen("verb   = \"compute\"", "verb   = \"establish\"", 1);
        std::fs::write(manifest, format!("{head}{tail}")).unwrap();
    });
    let up = proposes.step("travel-tier", s(&proposes.pin()["bundle"]));
    let landed = proposes.land(&up);
    proposes.step("disclosure-envelope", s(&landed["next"]["bundle"]));

    let drafts = drafts::swept();

    let all = [&pipeline, &gather, &collation, &proposes, &drafts];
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
    // A survey lists the peers it decided not to ask, so none matched and could not be quoted.
    let never = ["cluster_survey_peer.unquotable[]"];
    assert_shape("cluster survey", &of("cluster survey"), &never);
}
