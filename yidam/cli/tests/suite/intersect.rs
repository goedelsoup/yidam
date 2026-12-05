//! `yidam intersect`, end to end (RFC-0079 Phase 2).
//!
//! A role is written once, in its own vocabulary, in a rule corpus. A binding in the subject's
//! repository says which of the subject's classes, properties and relationships each of the
//! role's terms means. These tests hold the command to the three things a reader of its report
//! acts on: which subject nodes each norm applies to, what the binding left unasked and why,
//! and that a binding the command cannot read faithfully is refused rather than half-read.
//!
//! The world is two sibling repositories: `host`, which holds the subject corpus and the
//! binding, and `rules`, a live path dependency holding the role.

use crate::common::{run, Run};
use serde_json::Value;
use std::path::Path;

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

/// A norm node in the rule corpus.
fn norm(rules: &Path, name: &str, selects: &str) {
    write(
        rules,
        &format!(".yidam/corpus/norm/{name}.yml"),
        &format!(
            "class: norm\nlabel: {name}\ndescription: {name}\nproperties:\n  selects: '{selects}'\n"
        ),
    );
}

const ROLE: &str = r#"description = "What a claim rests on."

[norms]
class = "norm"
selects = "selects"

[classes.claim]
description = "Something asserted."
[classes.claim.properties]
certainty = { type = "string", description = "How settled it is." }

[classes.source]
description = "What a claim rests on."

[classes.witness]
description = "Somebody who saw it."

[relationships.rests-on]
from = "claim"
to = "source"
description = "The claim rests on the source."
"#;

const FIXTURE: &str = r#"[[nodes]]
id = "a"
class = "claim"
properties = { certainty = "settled" }
links = [{ relationship = "rests-on", to = "s" }]

[[nodes]]
id = "s"
class = "source"
"#;

const BINDING: &str = r#"[subject]
corpus = "."

[[layers]]
corpus = "rules"
role = "evidence"

[layers.classes]
claim = ["filing"]
source = ["exhibit"]

[layers.properties.claim.filing]
certainty = "status"

[layers.relationships.rests-on]
relationship = "cites"
direction = "same"
"#;

/// The rule corpus: the `evidence` role, five norms and one fixture.
fn rules(rules: &Path) {
    write(
        rules,
        ".yidam/corpus/norm.ont.yml",
        "class: norm\nlabel: Norm\ndescription: A rule.\nproperties:\n  - name: selects\n    type: string\n    required: true\nedge_policy: exhaustive\n",
    );
    norm(rules, "claims", "claim");
    norm(rules, "disputed", r#"claim[certainty = "disputed"]"#);
    norm(rules, "settled", r#"claim[certainty = "settled"]"#);
    norm(rules, "sourced", "claim -rests-on-> source");
    norm(rules, "witnessed", "witness");
    write(rules, ".yidam/roles/evidence/role.toml", ROLE);
    write(rules, ".yidam/roles/evidence/fixtures/small.toml", FIXTURE);
}

/// The subject corpus: two filings, one exhibit, one memo, and the binding.
fn host(host: &Path) {
    write(
        host,
        ".yidam/corpus/filing.ont.yml",
        "class: filing\nlabel: Filing\ndescription: A filing.\nproperties:\n  - name: status\n    type: string\n  - name: pages\n    type: number\nedges:\n  - relationship: cites\n    target: exhibit\n    direction: out\nedge_policy: exhaustive\n",
    );
    write(
        host,
        ".yidam/corpus/exhibit.ont.yml",
        "class: exhibit\nlabel: Exhibit\ndescription: An exhibit.\nedges:\n  - relationship: cites\n    target: filing\n    direction: in\nedge_policy: exhaustive\n",
    );
    write(
        host,
        ".yidam/corpus/memo.ont.yml",
        "class: memo\nlabel: Memo\ndescription: A memo.\nedge_policy: exhaustive\n",
    );
    write(
        host,
        ".yidam/corpus/filing/motion.yml",
        "class: filing\nlabel: Motion\ndescription: A motion.\nproperties:\n  status: settled\nlinks:\n  - target: ../exhibit/deed.yml\n    relationship: cites\n",
    );
    write(
        host,
        ".yidam/corpus/filing/brief.yml",
        "class: filing\nlabel: Brief\ndescription: A brief.\n",
    );
    write(
        host,
        ".yidam/corpus/exhibit/deed.yml",
        "class: exhibit\nlabel: Deed\ndescription: A deed.\n",
    );
    write(
        host,
        ".yidam/corpus/memo/note.yml",
        "class: memo\nlabel: Note\ndescription: A note.\n",
    );
    write(
        host,
        ".yidam/tonpa.toml",
        "[dependencies.rules]\npath = \"../rules\"\n",
    );
    write(host, ".yidam/intersections/evidence.toml", BINDING);
}

/// `host` and `rules`, side by side. Returns the directory holding both.
fn world() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    rules(&tmp.path().join("rules"));
    host(&tmp.path().join("host"));
    tmp
}

fn intersect(root: &Path, args: &[&str]) -> Run {
    let mut argv = vec!["intersect", "--root", root.to_str().unwrap()];
    argv.extend_from_slice(args);
    run(root, &argv)
}

fn run_json(root: &Path) -> Value {
    intersect(root, &["run", "evidence", "--format", "json"])
        .ok()
        .json()
}

/// `norm → applies_to`, for a row-by-row comparison.
fn applies(report: &Value) -> Vec<(String, String, Vec<String>)> {
    report["norms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            (
                n["norm"].as_str().unwrap().to_string(),
                n["alignment"].as_str().unwrap().to_string(),
                n["applies_to"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_str().unwrap().to_string())
                    .collect(),
            )
        })
        .collect()
}

fn gap_kinds(report: &Value) -> Vec<String> {
    report["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["kind"].as_str().unwrap().to_string())
        .collect()
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

// ── run ──────────────────────────────────────────────────────────────────────

#[test]
fn run_says_which_subject_nodes_each_norm_applies_to() {
    let tmp = world();
    let report = run_json(&tmp.path().join("host"));
    assert_eq!(
        applies(&report),
        vec![
            (
                "norm/claims".into(),
                "aligned".into(),
                s(&["filing/brief", "filing/motion"])
            ),
            ("norm/disputed".into(), "aligned".into(), vec![]),
            (
                "norm/settled".into(),
                "aligned".into(),
                s(&["filing/motion"])
            ),
            (
                "norm/sourced".into(),
                "aligned".into(),
                s(&["exhibit/deed"])
            ),
            ("norm/witnessed".into(), "unaligned".into(), vec![]),
        ],
        "{report:#}"
    );
    assert_eq!(report["subject"]["corpus"], ".");
    assert_eq!(report["subject"]["pin"], "local");
    assert_eq!(report["layers"][0]["corpus"], "rules");
    assert_eq!(report["layers"][0]["pin"], "unpinned");
    let files: Vec<&str> = report["layers"][0]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert_eq!(files[0], ".yidam/roles/evidence/role.toml", "{files:?}");
    assert!(
        files.contains(&".yidam/corpus/norm/sourced.yml"),
        "{files:?}"
    );
}

/// Every kind of gap, each once, in the order RFC-0079 §9 lists them.
#[test]
fn run_lists_every_kind_of_gap_in_order() {
    let tmp = world();
    let report = run_json(&tmp.path().join("host"));
    assert_eq!(
        gap_kinds(&report),
        s(&[
            "unbound-term",
            "unaligned-norm",
            "missing-property",
            "unbound-subject-class",
            "empty-norm",
        ]),
        "{report:#}"
    );
    let gaps = report["gaps"].as_array().unwrap();
    assert_eq!(gaps[0]["term"], "witness");
    assert_eq!(gaps[0]["norms"], serde_json::json!(["norm/witnessed"]));
    assert_eq!(gaps[2]["term"], "claim.certainty");
    assert_eq!(gaps[2]["subject_class"], "filing");
    assert_eq!(gaps[2]["nodes"], serde_json::json!(["filing/brief"]));
    assert_eq!(gaps[3]["subject_class"], "memo");
    assert_eq!(gaps[4]["norms"], serde_json::json!(["norm/disputed"]));
}

/// A gap is the binding's to close, not a failure of the run; `check` is the gate.
#[test]
fn run_passes_over_gaps_and_check_does_not() {
    let tmp = world();
    let root = tmp.path().join("host");
    let said = intersect(&root, &["run", "evidence"]).ok().said();
    assert!(said.contains("unbound-subject-class"), "{said}");
    intersect(&root, &["check", "evidence"]).failed();
    intersect(&root, &["check"]).failed();
}

/// A binding with nothing left unbound and every norm selecting something passes `check`.
#[test]
fn check_passes_a_binding_that_leaves_no_gap() {
    let tmp = world();
    let rules = tmp.path().join("rules");
    let root = tmp.path().join("host");
    for gone in ["disputed", "witnessed", "claims"] {
        std::fs::remove_file(rules.join(format!(".yidam/corpus/norm/{gone}.yml"))).unwrap();
    }
    write(
        &rules,
        ".yidam/roles/evidence/role.toml",
        &ROLE.replace(
            "[classes.witness]\ndescription = \"Somebody who saw it.\"\n\n",
            "",
        ),
    );
    write(
        &root,
        ".yidam/intersections/evidence.toml",
        &BINDING.replace("source = [\"exhibit\"]", "source = [\"exhibit\", \"memo\"]"),
    );
    let said = intersect(&root, &["check", "evidence"]).ok().said();
    assert!(said.contains("passed"), "{said}");
}

/// The role's vocabulary is the role's: renaming every term of it, and the binding to match,
/// changes no row of what it applies to.
#[test]
fn renaming_the_roles_terms_changes_no_row() {
    let tmp = world();
    let root = tmp.path().join("host");
    let before = applies(&run_json(&root));

    let rules = tmp.path().join("rules");
    let rename = |text: &str| {
        text.replace("claim", "assertion")
            .replace("certainty", "standing")
            .replace("rests-on", "leans-on")
            .replace("source", "ground")
    };
    write(&rules, ".yidam/roles/evidence/role.toml", &rename(ROLE));
    write(
        &rules,
        ".yidam/roles/evidence/fixtures/small.toml",
        &rename(FIXTURE),
    );
    for (name, selects) in [
        ("claims", "claim"),
        ("disputed", r#"claim[certainty = "disputed"]"#),
        ("settled", r#"claim[certainty = "settled"]"#),
        ("sourced", "claim -rests-on-> source"),
    ] {
        norm(&rules, name, &rename(selects));
    }
    write(
        &root,
        ".yidam/intersections/evidence.toml",
        &rename(BINDING),
    );
    assert_eq!(applies(&run_json(&root)), before);
}

/// The subject's vocabulary is the subject's too: renaming one of its classes, and the binding
/// to match, changes no row but the renamed node ids.
#[test]
fn renaming_a_subject_class_changes_no_row() {
    let tmp = world();
    let root = tmp.path().join("host");
    let before: Vec<_> = applies(&run_json(&root))
        .into_iter()
        .map(|(norm, alignment, nodes)| {
            let nodes = nodes
                .iter()
                .map(|n| n.replace("filing/", "pleading/"))
                .collect::<Vec<_>>();
            (norm, alignment, nodes)
        })
        .collect();

    let corpus = root.join(".yidam/corpus");
    std::fs::remove_file(corpus.join("filing.ont.yml")).unwrap();
    std::fs::rename(corpus.join("filing"), corpus.join("pleading")).unwrap();
    host_class_renamed(&root);
    assert_eq!(applies(&run_json(&root)), before);
}

/// `host`'s files that name the class `filing`, rewritten to name it `pleading`.
fn host_class_renamed(root: &Path) {
    let corpus = root.join(".yidam/corpus");
    write(
        root,
        ".yidam/corpus/pleading.ont.yml",
        "class: pleading\nlabel: Pleading\ndescription: A pleading.\nproperties:\n  - name: status\n    type: string\n  - name: pages\n    type: number\nedges:\n  - relationship: cites\n    target: exhibit\n    direction: out\nedge_policy: exhaustive\n",
    );
    let exhibit = std::fs::read_to_string(corpus.join("exhibit.ont.yml")).unwrap();
    write(
        root,
        ".yidam/corpus/exhibit.ont.yml",
        &exhibit.replace("target: filing", "target: pleading"),
    );
    for node in ["motion", "brief"] {
        let path = corpus.join(format!("pleading/{node}.yml"));
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, text.replace("class: filing", "class: pleading")).unwrap();
    }
    bind(root, &BINDING.replace("filing", "pleading"));
}

/// A relationship the subject writes from the other end is bound `reversed`, and selects the
/// same nodes.
#[test]
fn a_reversed_relationship_selects_what_the_same_way_round_did() {
    let tmp = world();
    let root = tmp.path().join("host");
    let before = applies(&run_json(&root));

    write(
        &root,
        ".yidam/corpus/filing.ont.yml",
        "class: filing\nlabel: Filing\ndescription: A filing.\nproperties:\n  - name: status\n    type: string\n  - name: pages\n    type: number\nedges:\n  - relationship: supports\n    target: exhibit\n    direction: in\nedge_policy: exhaustive\n",
    );
    write(
        &root,
        ".yidam/corpus/exhibit.ont.yml",
        "class: exhibit\nlabel: Exhibit\ndescription: An exhibit.\nedges:\n  - relationship: supports\n    target: filing\n    direction: out\nedge_policy: exhaustive\n",
    );
    write(
        &root,
        ".yidam/corpus/filing/motion.yml",
        "class: filing\nlabel: Motion\ndescription: A motion.\nproperties:\n  status: settled\n",
    );
    write(
        &root,
        ".yidam/corpus/exhibit/deed.yml",
        "class: exhibit\nlabel: Deed\ndescription: A deed.\nlinks:\n  - target: ../filing/motion.yml\n    relationship: supports\n",
    );
    write(
        &root,
        ".yidam/intersections/evidence.toml",
        &BINDING
            .replace("relationship = \"cites\"", "relationship = \"supports\"")
            .replace("direction = \"same\"", "direction = \"reversed\""),
    );
    assert_eq!(applies(&run_json(&root)), before);
}

/// A subject read from a fetched bundle is pinned by the commit its lock records.
#[test]
fn a_fetched_subject_is_pinned_by_its_locked_commit() {
    let tmp = world();
    let root = tmp.path().join("host");
    let copy = root.join(".yidam/tonpa/court");
    crate::common::copy_tree(&root.join(".yidam/corpus"), &{
        std::fs::create_dir_all(copy.join("corpus")).unwrap();
        copy.join("corpus")
    });
    write(
        &copy,
        "manifest.yml",
        "bundle_version: \"1\"\ncommit: \"abc1234\"\ngenesis: \"2026-01-01\"\n",
    );
    crate::common::lock_bundle(&root, "court", "abc1234");
    write(
        &root,
        ".yidam/intersections/evidence.toml",
        &BINDING.replace("corpus = \".\"", "corpus = \"court\""),
    );
    let report = run_json(&root);
    assert_eq!(report["subject"]["corpus"], "court");
    assert_eq!(report["subject"]["pin"], "abc1234");
    assert_eq!(applies(&report)[3].2, s(&["exhibit/deed"]), "{report:#}");
}

// ── check, against the role's own fixtures ───────────────────────────────────

#[test]
fn check_reads_a_roles_norms_against_its_fixtures() {
    let tmp = world();
    let said = intersect(&tmp.path().join("rules"), &["check"]).ok().said();
    assert!(said.contains("role `evidence`"), "{said}");
    assert!(said.contains("small: claim/a"), "{said}");
    assert!(said.contains("small: source/s"), "{said}");
}

/// A norm the role's own schema refuses fails `check` in the rule corpus, before any subject.
#[test]
fn check_fails_a_norm_its_own_role_refuses() {
    let tmp = world();
    let rules = tmp.path().join("rules");
    norm(&rules, "colour", r#"claim[colour = "red"]"#);
    let out = intersect(&rules, &["check", "--format", "json"])
        .failed()
        .json();
    let failures = out["roles"][0]["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 1, "{out:#}");
    assert_eq!(failures[0]["norm"], "norm/colour");
}

// ── refusals ─────────────────────────────────────────────────────────────────

/// `run` on the host, after `mutate`, is refused with a message holding `needle`.
#[track_caller]
fn refused(mutate: impl Fn(&Path, &Path), needle: &str) {
    let tmp = world();
    let root = tmp.path().join("host");
    mutate(&root, &tmp.path().join("rules"));
    let out = intersect(&root, &["run", "evidence"]);
    out.failed();
    assert!(
        out.stderr.contains(needle),
        "expected `{needle}` in:\n{}",
        out.stderr
    );
}

fn bind(root: &Path, body: &str) {
    write(root, ".yidam/intersections/evidence.toml", body);
}

#[test]
fn a_binding_that_does_not_exist_is_refused_by_name() {
    refused(
        |root, _| std::fs::remove_file(root.join(".yidam/intersections/evidence.toml")).unwrap(),
        "no binding `evidence`",
    );
}

#[test]
fn a_subject_name_the_schema_does_not_declare_is_refused() {
    refused(
        |root, _| {
            bind(
                root,
                &BINDING.replace("certainty = \"status\"", "certainty = \"state\""),
            )
        },
        "state",
    );
}

#[test]
fn a_property_bound_across_types_is_refused() {
    refused(
        |root, _| {
            bind(
                root,
                &BINDING.replace("certainty = \"status\"", "certainty = \"pages\""),
            )
        },
        "pages",
    );
}

#[test]
fn a_relationship_the_subject_does_not_write_that_way_is_refused() {
    refused(
        |root, _| {
            bind(
                root,
                &BINDING.replace("direction = \"same\"", "direction = \"reversed\""),
            )
        },
        "cites",
    );
}

#[test]
fn a_norm_selecting_star_is_refused() {
    refused(|_, rules| norm(rules, "all", "*"), "selects `*`");
}

#[test]
fn a_norm_selecting_by_anchor_is_refused() {
    refused(
        |_, rules| norm(rules, "near", r#"claim~"a settled claim""#),
        "semantic anchor",
    );
}

#[test]
fn two_roles_claiming_one_norm_class_are_refused() {
    refused(
        |_, rules| write(rules, ".yidam/roles/second/role.toml", ROLE),
        "both name `norm`",
    );
}

#[test]
fn a_subject_class_under_two_role_classes_is_refused() {
    refused(
        |root, _| {
            bind(
                root,
                &BINDING.replace(
                    "source = [\"exhibit\"]",
                    "source = [\"exhibit\", \"filing\"]",
                ),
            )
        },
        "filing",
    );
}

#[test]
fn a_layer_that_is_its_own_subject_is_refused() {
    refused(
        |root, _| {
            bind(
                root,
                &BINDING.replace("corpus = \".\"", "corpus = \"rules\""),
            )
        },
        "rules",
    );
}

#[test]
fn the_host_as_a_layer_is_refused() {
    refused(
        |root, _| {
            bind(
                root,
                &BINDING
                    .replace("corpus = \"rules\"", "corpus = \"host\"")
                    .replace("corpus = \".\"", "corpus = \"rules\"")
                    .replace("corpus = \"host\"", "corpus = \".\""),
            )
        },
        "the host itself",
    );
}

#[test]
fn a_pinned_path_layer_is_refused() {
    refused(
        |root, _| {
            write(
                root,
                ".yidam/tonpa.toml",
                "[dependencies.rules]\npath = \"../rules\"\nrev = \"8d354410\"\n",
            )
        },
        "pinned path dependency",
    );
}

#[test]
fn a_fetched_layer_is_refused() {
    refused(
        |root, _| {
            write(
                root,
                ".yidam/tonpa.toml",
                "[dependencies.rules]\nurl = \"http://127.0.0.1:1/rules.yiz\"\n",
            )
        },
        "fetched bundle",
    );
}

#[test]
fn a_bundled_copy_layer_is_refused() {
    refused(
        |root, _| {
            write(root, ".yidam/tonpa.toml", "");
            crate::common::lock_names(root, &["rules"]);
        },
        "bundled copy",
    );
}

#[test]
fn a_binding_with_no_layer_is_refused() {
    refused(|root, _| bind(root, "[subject]\ncorpus = \".\"\n"), "layer");
}

#[test]
fn a_binding_with_two_layers_is_refused() {
    refused(
        |root, _| {
            let layer = &BINDING[BINDING.find("[[layers]]").unwrap()..];
            bind(root, &format!("{BINDING}\n{layer}"));
        },
        "layer",
    );
}

// ── the report contract ──────────────────────────────────────────────────────

/// Every path a schema declares under `prefix`, following `items`, `properties` and local `$ref`.
fn declared(schema: &Value, node: &Value, prefix: &str, out: &mut Vec<String>) {
    let node = match node.get("$ref").and_then(|r| r.as_str()) {
        Some(r) => schema.pointer(r.trim_start_matches('#')).unwrap(),
        None => node,
    };
    if let Some(items) = node.get("items") {
        declared(schema, items, &format!("{prefix}[]"), out);
    }
    for (key, child) in node
        .get("properties")
        .and_then(|p| p.as_object())
        .into_iter()
        .flatten()
    {
        let here = format!("{prefix}.{key}");
        out.push(here.clone());
        declared(schema, child, &here, out);
    }
}

/// `report_goldens` reaches none of this: its fixture holds no role and no binding. So the
/// paths both commands emit are held to report.schema.json here, both ways.
#[test]
fn every_emitted_field_is_declared_in_the_schema() {
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(
            crate::common::repo_root()
                .join("yidam/sdks/parity/fixtures/reports/report.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();

    let tmp = world();
    let root = tmp.path().join("host");
    let rules = tmp.path().join("rules");
    // A refused norm reaches `roles[].failures[]`.
    norm(&rules, "colour", r#"claim[colour = "red"]"#);
    let roles = intersect(&rules, &["check", "--format", "json"])
        .failed()
        .json();
    std::fs::remove_file(rules.join(".yidam/corpus/norm/colour.yml")).unwrap();
    let full = run_json(&root);
    let checked = intersect(&root, &["check", "--format", "json"])
        .failed()
        .json();
    // An unbound predicate property reaches `partial` and `unasked`.
    bind(
        &root,
        &BINDING.replace(
            "[layers.properties.claim.filing]\ncertainty = \"status\"\n",
            "",
        ),
    );
    let partial = run_json(&root);
    let partial_checked = intersect(&root, &["check", "--format", "json"])
        .failed()
        .json();
    assert!(
        partial["norms"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["alignment"] == "partial"),
        "{partial:#}"
    );

    // A judged norm reaches `verdicts`, under a binding and under a fixture.
    let judged_tmp = judged_world();
    let judged_root = judged_tmp.path().join("host");
    let judged_rules = judged_tmp.path().join("rules");
    let judged_run = run_json(&judged_root);
    let judged_check = intersect(&judged_rules, &["check", "--format", "json"])
        .ok()
        .json();
    let judged_checked = intersect(&judged_root, &["check", "--format", "json"])
        .failed()
        .json();
    // A judge that fails the law reaches `variation` and `row`, and `fixture` under a role; a
    // test that fails, or a rule that answers with no set, reaches `rule`.
    let module = ".yidam/roles/evidence/certainty.rego";
    write(&judged_rules, module, READS_FIRST);
    let untested_roles = intersect(&judged_rules, &["check", "--format", "json"])
        .failed()
        .json();
    std::fs::remove_file(judged_rules.join(".yidam/roles/evidence/certainty_test.rego")).unwrap();
    let lawless_run = intersect(&judged_root, &["run", "evidence", "--format", "json"])
        .failed()
        .json();
    let lawless_roles = intersect(&judged_rules, &["check", "--format", "json"])
        .failed()
        .json();
    let lawless_checked = intersect(&judged_root, &["check", "--format", "json"])
        .failed()
        .json();
    write(
        &judged_rules,
        module,
        "package norm\nviolated := [1]\nsatisfied := set()\n",
    );
    let setless_run = intersect(&judged_root, &["run", "evidence", "--format", "json"])
        .failed()
        .json();
    let setless_checked = intersect(&judged_root, &["check", "--format", "json"])
        .failed()
        .json();

    let mut emitted = std::collections::BTreeSet::new();
    for (command, report) in [
        ("intersect check", &roles),
        ("intersect run", &full),
        ("intersect check", &checked),
        ("intersect run", &partial),
        ("intersect check", &partial_checked),
        ("intersect run", &judged_run),
        ("intersect check", &judged_check),
        ("intersect check", &judged_checked),
        ("intersect check", &untested_roles),
        ("intersect run", &lawless_run),
        ("intersect check", &lawless_roles),
        ("intersect check", &lawless_checked),
        ("intersect run", &setless_run),
        ("intersect check", &setless_checked),
    ] {
        let mut mine = std::collections::BTreeSet::new();
        crate::common::paths_of(report, "", &mut mine);
        for path in &mine {
            assert!(
                crate::common::declares(&schema, path),
                "`{command}` emits `{path}`, which report.schema.json does not declare"
            );
        }
        emitted.extend(mine);
    }

    // A failure under a binding carries no fixture, and one under a role no layer. A judge's
    // failure under a binding is reached above; the fields only a role's check writes are not.
    let unreached = [
        "failures[].fixture",
        "intersections[].failures[].fixture",
        "roles[].failures[].layer",
    ];
    let mut paths = Vec::new();
    for key in [
        "intersection",
        "layers",
        "norms",
        "gaps",
        "failures",
        "roles",
        "intersections",
    ] {
        paths.push(key.to_string());
        declared(&schema, &schema["properties"][key], key, &mut paths);
    }
    paths.extend(["subject.corpus".to_string(), "subject.pin".to_string()]);
    let missing: Vec<&String> = paths
        .iter()
        .filter(|p| !emitted.contains(*p))
        .filter(|p| !unreached.iter().any(|u| p.starts_with(u)))
        .collect();
    assert!(
        missing.is_empty(),
        "the schema declares these and nothing here emits them: {missing:?}"
    );
}

// ── judges (RFC-0079 Phase 3) ────────────────────────────────────────────────

/// Says `violated` of a disputed claim and `satisfied` of a settled one.
const CERTAINTY: &str = r#"package norm

import rego.v1

certainty(t) := c if {
	some n in input.nodes
	n.id == t
	c := n.properties.certainty
}

violated contains t if {
	some t in input.selected
	certainty(t) == "disputed"
}

satisfied contains t if {
	some t in input.selected
	certainty(t) == "settled"
}
"#;

const CERTAINTY_TEST: &str = r#"package norm_test

import rego.v1

claim(c) := {"selected": ["t"], "nodes": [{"id": "t", "class": "claim", "properties": {"certainty": c}, "links": []}]}

test_a_disputed_claim_is_violated if {
	"t" in data.norm.violated with input as claim("disputed")
}

test_a_settled_claim_is_satisfied if {
	"t" in data.norm.satisfied with input as claim("settled")
}
"#;

/// The role reads a `judges` property, and the norm `name` names `file` beside `role.toml`.
fn judged(rules: &Path, name: &str, selects: &str, file: &str, module: &str) {
    write(
        rules,
        ".yidam/corpus/norm.ont.yml",
        "class: norm\nlabel: Norm\ndescription: A rule.\nproperties:\n  - name: selects\n    type: string\n    required: true\n  - name: judges\n    type: string\nedge_policy: exhaustive\n",
    );
    write(
        rules,
        ".yidam/roles/evidence/role.toml",
        &ROLE.replace(
            "selects = \"selects\"\n",
            "selects = \"selects\"\njudges = \"judges\"\n",
        ),
    );
    write(
        rules,
        &format!(".yidam/corpus/norm/{name}.yml"),
        &format!(
            "class: norm\nlabel: {name}\ndescription: {name}\nproperties:\n  selects: '{selects}'\n  judges: {file}\n"
        ),
    );
    write(rules, &format!(".yidam/roles/evidence/{file}"), module);
}

/// The world, with `claims` judged by [`CERTAINTY`] and its test, and a disputed filing.
fn judged_world() -> tempfile::TempDir {
    let tmp = world();
    let rules = tmp.path().join("rules");
    judged(&rules, "claims", "claim", "certainty.rego", CERTAINTY);
    write(
        &rules,
        ".yidam/roles/evidence/certainty_test.rego",
        CERTAINTY_TEST,
    );
    write(
        &tmp.path().join("host"),
        ".yidam/corpus/filing/appeal.yml",
        "class: filing\nlabel: Appeal\ndescription: An appeal.\nproperties:\n  status: disputed\n",
    );
    tmp
}

/// `node → verdict` for one norm of a run.
fn verdicts(report: &Value, norm: &str) -> Option<Vec<(String, String)>> {
    let row = report["norms"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["norm"] == norm)
        .unwrap_or_else(|| panic!("no row for {norm}: {report:#}"));
    row.get("verdicts").map(|v| {
        v.as_array()
            .unwrap()
            .iter()
            .map(|r| {
                (
                    r["node"].as_str().unwrap().to_string(),
                    r["verdict"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    })
}

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[test]
fn run_writes_a_verdict_for_every_selected_node() {
    let tmp = judged_world();
    let report = run_json(&tmp.path().join("host"));
    assert_eq!(
        verdicts(&report, "norm/claims"),
        Some(pairs(&[
            ("filing/appeal", "violated"),
            ("filing/brief", "undetermined"),
            ("filing/motion", "satisfied"),
        ])),
        "{report:#}"
    );
    // A norm with no `judges` module gives no verdicts at all, not an empty list.
    assert_eq!(verdicts(&report, "norm/settled"), None, "{report:#}");
    assert!(
        report["failures"].as_array().unwrap().is_empty(),
        "{report:#}"
    );
}

#[test]
fn a_violated_verdict_does_not_fail_run() {
    let tmp = judged_world();
    let said = intersect(&tmp.path().join("host"), &["run", "evidence"])
        .ok()
        .said();
    assert!(said.contains("filing/appeal  violated"), "{said}");
}

#[test]
fn check_runs_a_norms_test_and_writes_the_fixtures_verdicts() {
    let tmp = judged_world();
    let out = intersect(&tmp.path().join("rules"), &["check", "--format", "json"])
        .ok()
        .json();
    let role = &out["roles"][0];
    let claims = role["norms"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["norm"] == "norm/claims")
        .unwrap();
    assert_eq!(
        claims["fixtures"][0]["verdicts"],
        serde_json::json!([{"node": "claim/a", "verdict": "satisfied"}]),
        "{out:#}"
    );
}

#[test]
fn check_fails_a_test_that_does_not_answer() {
    let tmp = judged_world();
    let rules = tmp.path().join("rules");
    write(
        &rules,
        ".yidam/roles/evidence/certainty_test.rego",
        &format!(
            "{CERTAINTY_TEST}\ntest_nothing_is_asked if {{\n\tdata.norm.violated[\"nobody\"]\n}}\n"
        ),
    );
    let out = intersect(&rules, &["check", "--format", "json"])
        .failed()
        .json();
    let failures = out["roles"][0]["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 1, "{out:#}");
    assert_eq!(failures[0]["code"], "test-failed", "{out:#}");
    assert!(
        failures[0]["rule"]
            .as_str()
            .unwrap()
            .contains("test_nothing_is_asked"),
        "{out:#}"
    );
}

/// `run` on a world whose `claims` is judged by `module`: the one failure, and the report.
#[track_caller]
fn rule_failure(module: &str) -> (Value, Value) {
    let tmp = judged_world();
    let rules = tmp.path().join("rules");
    write(&rules, ".yidam/roles/evidence/certainty.rego", module);
    std::fs::remove_file(rules.join(".yidam/roles/evidence/certainty_test.rego")).unwrap();
    let report = intersect(
        &tmp.path().join("host"),
        &["run", "evidence", "--format", "json"],
    )
    .failed()
    .json();
    assert_eq!(verdicts(&report, "norm/claims"), None, "{report:#}");
    let failures = report["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 1, "{report:#}");
    assert_eq!(failures[0]["norm"], "norm/claims");
    assert_eq!(
        failures[0]["query"], ".yidam/roles/evidence/certainty.rego",
        "{report:#}"
    );
    (failures[0].clone(), report)
}

#[test]
fn a_token_in_both_sets_is_a_rule_failure() {
    let (f, _) = rule_failure(
        "package norm\nimport rego.v1\nviolated contains t if { some t in input.selected }\nsatisfied contains t if { some t in input.selected }\n",
    );
    assert_eq!(f["code"], "verdict-in-both", "{f:#}");
}

#[test]
fn a_token_outside_the_selection_is_a_rule_failure() {
    let (f, _) = rule_failure(
        "package norm\nimport rego.v1\nviolated contains \"0000000000000000\"\nsatisfied contains t if { false; t := 1 }\n",
    );
    assert_eq!(f["code"], "token-outside-selection", "{f:#}");
    assert_eq!(f["rule"], "data.norm.violated", "{f:#}");
}

#[test]
fn a_result_that_is_not_a_set_is_a_rule_failure() {
    let (f, _) = rule_failure("package norm\nviolated := [1]\nsatisfied := set()\n");
    assert_eq!(f["code"], "not-a-set", "{f:#}");
}

#[test]
fn a_module_calling_into_a_denied_namespace_is_a_rule_failure() {
    let (f, _) = rule_failure(
        "package norm\nimport rego.v1\nviolated contains t if {\n\tsome t in input.selected\n\thttp.send({\"method\": \"get\", \"url\": \"https://example.com\"})\n}\nsatisfied := set()\n",
    );
    assert_eq!(f["code"], "denied-builtin", "{f:#}");
    assert!(
        f["message"].as_str().unwrap().contains("http.send"),
        "{f:#}"
    );
}

#[test]
fn a_module_of_another_package_is_a_rule_failure() {
    let (f, _) = rule_failure("package verdicts\nviolated := set()\nsatisfied := set()\n");
    assert_eq!(f["code"], "wrong-package", "{f:#}");
}

/// Ranks tokens: the node whose token sorts first is violated.
const SORTS_FIRST: &str = r#"package norm

import rego.v1

violated contains t if {
	some t in input.selected
	every o in input.selected { t <= o }
}

satisfied := set()
"#;

/// Reads position: the first node handed to it is violated, if it was selected.
const READS_FIRST: &str = r#"package norm

import rego.v1

violated contains t if {
	t := input.nodes[0].id
	t in input.selected
}

satisfied contains t if {
	some t in input.selected
	not t in violated
}
"#;

/// Eight claims, so that a rule reading the encoding reads a different answer from it.
fn many_claims() -> String {
    (1..=8)
        .map(|i| format!("[[nodes]]\nid = \"c{i}\"\nclass = \"claim\"\n\n"))
        .collect()
}

/// The planted pair: each rule reads how the subject was encoded, and `check` must catch both.
/// The test fails if either passes.
#[test]
fn check_fails_both_planted_rules_that_read_the_encoding() {
    for (module, name) in [(SORTS_FIRST, "sorts-first"), (READS_FIRST, "reads-first")] {
        let tmp = world();
        let rules = tmp.path().join("rules");
        judged(&rules, "claims", "claim", "planted.rego", module);
        write(
            &rules,
            ".yidam/roles/evidence/fixtures/many.toml",
            &many_claims(),
        );
        let out = intersect(&rules, &["check", "--format", "json"]).json();
        let failures = out["roles"][0]["failures"].as_array().unwrap();
        assert_eq!(failures.len(), 1, "{name} passed check:\n{out:#}");
        let f = &failures[0];
        assert_eq!(f["code"], "intersection-not-equivariant", "{name}: {f:#}");
        assert!(
            ["tokens", "order"].contains(&f["variation"].as_str().unwrap()),
            "{name}: {f:#}"
        );
        assert!(
            f["row"].as_str().unwrap().starts_with("claim/"),
            "{name}: {f:#}"
        );
        assert!(f["fixture"].is_string(), "{name}: {f:#}");
        let claims = out["roles"][0]["norms"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["norm"] == "norm/claims")
            .unwrap();
        for fixture in claims["fixtures"].as_array().unwrap() {
            assert!(fixture.get("verdicts").is_none(), "{name}: {out:#}");
        }
    }
}

/// A rule that reads position, on a fixture whose two tokens sort alike under both seeds: a new
/// seed hands it the same first node, so only `order` can catch it.
#[test]
fn check_catches_a_rule_only_a_reversed_order_exposes() {
    let tmp = world();
    let rules = tmp.path().join("rules");
    judged(&rules, "claims", "claim", "planted.rego", READS_FIRST);
    write(
        &rules,
        ".yidam/roles/evidence/fixtures/small.toml",
        "[[nodes]]\nid = \"c1\"\nclass = \"claim\"\n\n[[nodes]]\nid = \"c2\"\nclass = \"claim\"\n",
    );
    let out = intersect(&rules, &["check", "--format", "json"]).json();
    let failures = out["roles"][0]["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 1, "{out:#}");
    assert_eq!(
        failures[0]["code"], "intersection-not-equivariant",
        "{out:#}"
    );
    assert_eq!(failures[0]["variation"], "order", "{out:#}");
}

#[test]
fn run_withholds_the_rows_of_a_norm_that_fails_the_law() {
    let tmp = world();
    judged(
        &tmp.path().join("rules"),
        "claims",
        "claim",
        "planted.rego",
        READS_FIRST,
    );
    let report = intersect(
        &tmp.path().join("host"),
        &["run", "evidence", "--format", "json"],
    )
    .failed()
    .json();
    assert_eq!(verdicts(&report, "norm/claims"), None, "{report:#}");
    let f = &report["failures"][0];
    assert_eq!(f["code"], "intersection-not-equivariant", "{report:#}");
    assert_eq!(f["layer"], "rules", "{report:#}");
    assert!(f["variation"].is_string(), "{report:#}");
    assert!(
        f["row"].as_str().unwrap().starts_with("filing/"),
        "{report:#}"
    );
}

/// Renaming a subject class, and the binding to match, changes no verdict but the node ids.
#[test]
fn renaming_a_subject_class_and_its_binding_changes_no_verdict() {
    let tmp = judged_world();
    let root = tmp.path().join("host");
    let before: Vec<_> = verdicts(&run_json(&root), "norm/claims")
        .unwrap()
        .into_iter()
        .map(|(node, v)| (node.replace("filing/", "pleading/"), v))
        .collect();
    let corpus = root.join(".yidam/corpus");
    std::fs::remove_file(corpus.join("filing.ont.yml")).unwrap();
    std::fs::rename(corpus.join("filing"), corpus.join("pleading")).unwrap();
    host_class_renamed(&root);
    let path = corpus.join("pleading/appeal.yml");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("class: filing", "class: pleading")).unwrap();
    assert_eq!(verdicts(&run_json(&root), "norm/claims").unwrap(), before);
}

#[test]
fn the_report_records_the_hash_of_every_rule_file() {
    let tmp = judged_world();
    let rules = tmp.path().join("rules");
    let report = run_json(&tmp.path().join("host"));
    let files = report["layers"][0]["files"].as_array().unwrap();
    for file in ["certainty.rego", "certainty_test.rego"] {
        let rel = format!(".yidam/roles/evidence/{file}");
        let text = std::fs::read(rules.join(&rel)).unwrap();
        let want = {
            use sha2::Digest as _;
            hex::encode(sha2::Sha256::digest(&text))
        };
        let row = files
            .iter()
            .find(|f| f["path"] == rel.as_str())
            .unwrap_or_else(|| panic!("no row for {rel}: {files:#?}"));
        assert_eq!(row["sha256"], want.as_str(), "{rel}");
    }
}
