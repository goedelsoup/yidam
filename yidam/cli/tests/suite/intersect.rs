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

    let mut emitted = std::collections::BTreeSet::new();
    for (command, report) in [
        ("intersect check", &roles),
        ("intersect run", &full),
        ("intersect check", &checked),
        ("intersect run", &partial),
        ("intersect check", &partial_checked),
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

    // `failures` under a binding: a translated query the subject's check refuses. Every
    // refusal this command can hit before evaluating is a load error instead, so no world
    // here reaches it; `roles[].failures[]` holds the same `$defs` shape.
    let unreached = [
        "failures[]",
        "intersections[].failures[]",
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
