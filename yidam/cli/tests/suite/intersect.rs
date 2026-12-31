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

pub(crate) fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

/// A norm node in the rule corpus.
pub(crate) fn norm(rules: &Path, name: &str, selects: &str) {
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

pub(crate) const BINDING: &str = r#"[subject]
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
pub(crate) fn world() -> tempfile::TempDir {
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
    intersect(&root, &["check", "evidence"]).refuted();
    intersect(&root, &["check"]).refuted();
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
        .refuted()
        .json();
    let failures = out["roles"][0]["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 1, "{out:#}");
    assert_eq!(failures[0]["norm"], "norm/colour");
}

// ── refusals ─────────────────────────────────────────────────────────────────

/// `run` on the host, after `mutate`, is refused with a message holding `needle`.
#[track_caller]
fn refused(mutate: impl Fn(&Path, &Path), needle: &str) -> Run {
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
    out
}

/// Assert the binding could not be read (2), where [`Run::refuted`] is a verdict on it (1).
#[track_caller]
pub(crate) fn unread(out: &Run) {
    assert_eq!(out.code, 2, "{}", out.said());
}

/// Pin the host to `release`, as `.yidam.toml` would after a re-vendor.
pub(crate) fn pin_release(root: &Path, release: &str) {
    write(
        root,
        ".yidam.toml",
        &format!("[yidam]\nrelease = \"{release}\"\n"),
    );
}

/// A release later than any this binary can be.
pub(crate) const LATER: &str = "cli/v999.0.0";

/// Under a pin on [`LATER`], `args` refuses the file with exit 2, and the error opens with the
/// line naming that release and goes on to `fault` (#2763). Under this binary's own release the
/// same file gets `fault` and no such line.
#[track_caller]
pub(crate) fn names_the_later_release(root: &Path, args: &[&str], fault: &str) {
    pin_release(root, LATER);
    let out = intersect(root, args);
    unread(&out);
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(
        out.stderr.lines().next().unwrap_or_default(),
        format!(
            "Error: this corpus is pinned to {LATER}, newer than this binary (yidam {version}), \
             which may be why it is refused: install {LATER}"
        ),
        "{args:?}: {}",
        out.said()
    );
    assert!(out.stderr.contains(fault), "{args:?}: {}", out.said());

    pin_release(root, &format!("cli/v{version}"));
    let out = intersect(root, args);
    unread(&out);
    assert!(out.stderr.contains(fault), "{args:?}: {}", out.said());
    assert!(
        !out.stderr.contains("is pinned to"),
        "{args:?}: {}",
        out.said()
    );
}

fn bind(root: &Path, body: &str) {
    write(root, ".yidam/intersections/evidence.toml", body);
}

#[test]
fn a_binding_that_does_not_exist_is_refused_by_name() {
    unread(&refused(
        |root, _| std::fs::remove_file(root.join(".yidam/intersections/evidence.toml")).unwrap(),
        "no binding `evidence`",
    ));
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
    )
    .refuted();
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
    )
    .refuted();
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
    )
    .refuted();
}

#[test]
fn a_norm_selecting_star_is_refused() {
    unread(&refused(|_, rules| norm(rules, "all", "*"), "selects `*`"));
}

#[test]
fn a_norm_selecting_by_anchor_is_refused() {
    unread(&refused(
        |_, rules| norm(rules, "near", r#"claim~"a settled claim""#),
        "semantic anchor",
    ));
}

#[test]
fn two_roles_claiming_one_norm_class_are_refused() {
    unread(&refused(
        |_, rules| write(rules, ".yidam/roles/second/role.toml", ROLE),
        "both name `norm`",
    ));
}

#[test]
fn a_subject_class_under_two_role_classes_is_refused() {
    unread(&refused(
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
    ));
}

#[test]
fn a_layer_that_is_its_own_subject_is_refused() {
    unread(&refused(
        |root, _| {
            bind(
                root,
                &BINDING.replace("corpus = \".\"", "corpus = \"rules\""),
            )
        },
        "rules",
    ));
}

// ── pinned and bundled layers (RFC-0079 §11, Phase 7) ─────────────────────────

/// `rules` committed as a git repository. Returns its commit.
pub(crate) fn commit_rules(rules: &Path) -> String {
    commit_repo(rules, "genesis: rules")
}

/// `dir` committed as a git repository, as one commit with `subject`. Returns its commit.
fn commit_repo(dir: &Path, subject: &str) -> String {
    crate::common::git::git(dir, &["init", "-q"]);
    crate::common::git::git(dir, &["config", "user.name", "t"]);
    crate::common::git::git(dir, &["config", "user.email", "t@example.invalid"]);
    crate::common::git::git(dir, &["add", "-A"]);
    crate::common::git::git_at(
        dir,
        &["commit", "-q", "--no-gpg-sign", "-m", subject],
        crate::common::git::FIXTURE_DATE,
    );
    crate::common::git::out(dir, &["rev-parse", "HEAD"])
}

/// The world with `rules` committed and the host depending on it pinned at that commit,
/// installed. Returns the world, the host and the commit.
pub(crate) fn pinned_world() -> (tempfile::TempDir, std::path::PathBuf, String) {
    let tmp = world();
    let sha = commit_rules(&tmp.path().join("rules"));
    let root = tmp.path().join("host");
    write(
        &root,
        ".yidam/tonpa.toml",
        &format!("[dependencies.rules]\npath = \"../rules\"\nrev = \"{sha}\"\n"),
    );
    let r = run(&root, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    (tmp, root, sha)
}

/// A pinned rule layer is read from its materialised copy and reported by its commit, and a
/// fetched subject beside it by its own: the report names both pins.
#[test]
fn a_pinned_layer_and_a_fetched_subject_report_both_pins() {
    let (_tmp, root, sha) = pinned_world();
    assert!(root
        .join(".yidam/tonpa/rules/roles/evidence/role.toml")
        .is_file());

    let copy = root.join(".yidam/tonpa/court");
    std::fs::create_dir_all(copy.join("corpus")).unwrap();
    crate::common::copy_tree(&root.join(".yidam/corpus"), &copy.join("corpus"));
    write(
        &copy,
        "manifest.yml",
        "bundle_version: \"1\"\ncommit: \"abc1234\"\ngenesis: \"2026-01-01\"\n",
    );
    crate::common::lock_bundle(&root, "court", "abc1234");
    bind(
        &root,
        &BINDING.replace("corpus = \".\"", "corpus = \"court\""),
    );

    let report = run_json(&root);
    assert_eq!(report["subject"]["pin"], "abc1234", "{report:#}");
    assert_eq!(report["layers"][0]["pin"], sha.as_str(), "{report:#}");
    assert_eq!(applies(&report)[3].2, s(&["exhibit/deed"]), "{report:#}");
}

/// An installed role file that is not the one the lock hashes is refused, not read.
#[test]
fn a_pinned_layer_with_an_edited_role_file_is_refused() {
    let (_tmp, root, _) = pinned_world();
    write(
        &root,
        ".yidam/tonpa/rules/roles/evidence/fixtures/small.toml",
        "# edited\n",
    );
    let out = intersect(&root, &["run", "evidence"]);
    out.failed();
    assert!(
        out.stderr.contains("not the copy tonpa.lock pins"),
        "{}",
        out.stderr
    );
}

/// A lock rewritten by a CLI from before the field hashes no role, and the layer is refused
/// until `tonpa install` locks it again.
#[test]
fn a_pinned_layer_whose_lock_hashes_no_role_is_refused_until_install() {
    let (_tmp, root, sha) = pinned_world();
    let lock_path = root.join(".yidam/tonpa/tonpa.lock");
    let mut lock = yidam::deps::load_lock(&lock_path).unwrap();
    lock.packages[0].roles.clear();
    std::fs::write(&lock_path, toml::to_string(&lock).unwrap()).unwrap();

    let out = intersect(&root, &["run", "evidence"]);
    out.failed();
    assert!(
        out.stderr.contains("hashes no role `evidence`"),
        "{}",
        out.stderr
    );

    let r = run(&root, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert_eq!(run_json(&root)["layers"][0]["pin"], sha.as_str());
}

/// A bundle built from the rule corpus carries its roles, and unpacked as a fetched copy it
/// is a rule layer, pinned by its lock.
#[test]
fn a_fetched_bundle_layer_loads_and_is_pinned() {
    let tmp = world();
    let rules = tmp.path().join("rules");
    commit_rules(&rules);
    let r = run(&rules, &["bundle"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let bytes = std::fs::read(rules.join(".yidam/bundle.yiz")).unwrap();

    let root = tmp.path().join("host");
    write(
        &root,
        ".yidam/tonpa.toml",
        "[dependencies.rules]\nurl = \"http://127.0.0.1:1/rules.yiz\"\n",
    );
    yidam::deps::extract_bundle(&bytes, &root.join(".yidam/tonpa/rules")).unwrap();
    assert!(root
        .join(".yidam/tonpa/rules/roles/evidence/role.toml")
        .is_file());
    crate::common::lock_bundle(&root, "rules", "def5678");

    let report = run_json(&root);
    assert_eq!(report["layers"][0]["pin"], "def5678", "{report:#}");
    assert_eq!(applies(&report)[3].2, s(&["exhibit/deed"]), "{report:#}");
}

/// The unpacked copy of a fetched bundle is what every reader reads, so it is held to the
/// archive the lock hashes (#2294): an edited subject file, or a role file planted beside the
/// bundle's own, is refused by name rather than read under the locked pin.
#[test]
fn a_fetched_copy_edited_after_install_is_refused() {
    let tmp = world();
    let rules = tmp.path().join("rules");
    commit_rules(&rules);
    let r = run(&rules, &["bundle"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let bytes = std::fs::read(rules.join(".yidam/bundle.yiz")).unwrap();

    let root = tmp.path().join("host");
    write(
        &root,
        ".yidam/tonpa.toml",
        "[dependencies.rules]\nurl = \"http://127.0.0.1:1/rules.yiz\"\n",
    );
    yidam::deps::extract_bundle(&bytes, &root.join(".yidam/tonpa/rules")).unwrap();
    crate::common::lock_bundle(&root, "rules", "def5678");
    let copy = root.join(".yidam/tonpa/court");
    std::fs::create_dir_all(copy.join("corpus")).unwrap();
    crate::common::copy_tree(&root.join(".yidam/corpus"), &copy.join("corpus"));
    write(
        &copy,
        "manifest.yml",
        "bundle_version: \"1\"\ncommit: \"abc1234\"\ngenesis: \"2026-01-01\"\n",
    );
    crate::common::lock_bundle(&root, "court", "abc1234");
    bind(
        &root,
        &BINDING.replace("corpus = \".\"", "corpus = \"court\""),
    );
    assert_eq!(run_json(&root)["subject"]["pin"], "abc1234");

    let brief = root.join(".yidam/tonpa/court/corpus/filing/brief.yml");
    let original = std::fs::read(&brief).unwrap();
    write(
        &root,
        ".yidam/tonpa/court/corpus/filing/brief.yml",
        "class: filing\nlabel: Brief\ndescription: A brief.\nproperties:\n  status: settled\n",
    );
    let out = intersect(&root, &["run", "evidence"]);
    out.failed();
    assert!(
        out.stderr
            .contains("subject `court` is not the copy tonpa.lock pins"),
        "{}",
        out.stderr
    );

    std::fs::write(&brief, original).unwrap();
    assert_eq!(run_json(&root)["subject"]["pin"], "abc1234");
    write(
        &root,
        ".yidam/tonpa/rules/roles/evidence/fixtures/planted.toml",
        "",
    );
    let out = intersect(&root, &["run", "evidence"]);
    out.failed();
    assert!(
        out.stderr
            .contains("`rules` is not the copy tonpa.lock pins"),
        "{}",
        out.stderr
    );
}

#[test]
fn a_fetched_layer_not_installed_is_refused() {
    refused(
        |root, _| {
            write(
                root,
                ".yidam/tonpa.toml",
                "[dependencies.rules]\nurl = \"http://127.0.0.1:1/rules.yiz\"\n",
            )
        },
        "is not installed",
    );
}

/// A bundle built before rule files travelled has no `roles/`, and is refused by name.
#[test]
fn a_bundled_copy_with_no_roles_is_refused() {
    refused(
        |root, _| {
            write(root, ".yidam/tonpa.toml", "");
            crate::common::lock_names(root, &["rules"]);
        },
        "bundle with no roles/",
    );
}

#[test]
fn a_binding_with_no_layer_is_refused() {
    refused(|root, _| bind(root, "[subject]\ncorpus = \".\"\n"), "layer");
}

// ── layers and precedence (RFC-0079 §10, Phase 6) ────────────────────────────

/// The binding's one layer, read from `corpus` and under `name` where one is given.
fn layer_section(corpus: &str, name: Option<&str>) -> String {
    let layer = BINDING[BINDING.find("[[layers]]").unwrap()..]
        .replace("corpus = \"rules\"", &format!("corpus = \"{corpus}\""));
    match name {
        Some(name) => layer.replace("[[layers]]\n", &format!("[[layers]]\nname = \"{name}\"\n")),
        None => layer,
    }
}

/// The binding with a second layer, `more`, after `rules`, and `extra` after both.
fn layered(extra: &str) -> String {
    format!("{BINDING}\n{}\n{extra}", layer_section("more", None))
}

/// The judged world with `more`, a second rule corpus: a copy of `rules`, so its `claims` is
/// judged by [`CERTAINTY`] too and every norm of either layer selects what its twin does.
/// The host binds both. Its `memo/note` is the node a `because` names.
fn layered_world() -> tempfile::TempDir {
    let tmp = judged_world();
    let more = tmp.path().join("more");
    std::fs::create_dir_all(&more).unwrap();
    crate::common::copy_tree(&tmp.path().join("rules"), &more);
    let root = tmp.path().join("host");
    write(
        &root,
        ".yidam/tonpa.toml",
        "[dependencies.rules]\npath = \"../rules\"\n\n[dependencies.more]\npath = \"../more\"\n",
    );
    bind(&root, &layered(""));
    tmp
}

const PRECEDENCE: &str =
    "[[precedence]]\nover = \"rules\"\nby = \"more:norm/claims\"\nbecause = \"memo/note\"\n";

/// One layer's row for one norm.
fn layer_row<'a>(report: &'a Value, layer: &str, norm: &str) -> &'a Value {
    report["norms"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["layer"] == layer && n["norm"] == norm)
        .unwrap_or_else(|| panic!("no row for {layer}:{norm}: {report:#}"))
}

/// Every row as `(layer, norm, node, verdict)`, sorted, with `preempted_by` left out.
fn verdict_set(report: &Value) -> Vec<(String, String, String, String)> {
    let mut rows = Vec::new();
    for n in report["norms"].as_array().unwrap() {
        for v in n["verdicts"].as_array().into_iter().flatten() {
            rows.push((
                n["layer"].as_str().unwrap().to_string(),
                n["norm"].as_str().unwrap().to_string(),
                v["node"].as_str().unwrap().to_string(),
                v["verdict"].as_str().unwrap().to_string(),
            ));
        }
    }
    rows.sort();
    rows
}

/// Every norm row as `(layer, norm, applies_to)`, sorted.
fn applies_set(report: &Value) -> Vec<(String, String, Vec<String>)> {
    let mut rows: Vec<_> = report["norms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            (
                n["layer"].as_str().unwrap().to_string(),
                n["norm"].as_str().unwrap().to_string(),
                serde_json::from_value(n["applies_to"].clone()).unwrap(),
            )
        })
        .collect();
    rows.sort();
    rows
}

/// `overlaps` as `node → {layer:norm}`.
fn overlap_set(report: &Value) -> std::collections::BTreeMap<String, Vec<String>> {
    report["overlaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            let mut norms: Vec<String> = o["norms"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| {
                    format!(
                        "{}:{}",
                        n["layer"].as_str().unwrap(),
                        n["norm"].as_str().unwrap()
                    )
                })
                .collect();
            norms.sort();
            (o["node"].as_str().unwrap().to_string(), norms)
        })
        .collect()
}

fn layer_names(report: &Value) -> Vec<String> {
    report["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["name"].as_str().unwrap().to_string())
        .collect()
}

fn layered_refused(extra: &str, needle: &str) -> Run {
    let tmp = layered_world();
    let root = tmp.path().join("host");
    bind(&root, &layered(extra));
    let out = intersect(&root, &["run", "evidence"]);
    out.failed();
    assert!(
        out.stderr.contains(needle),
        "expected `{needle}` in:\n{}",
        out.stderr
    );
    out
}

#[test]
fn two_layers_emit_both_layers_verdicts_for_a_node_both_select() {
    let tmp = layered_world();
    let report = run_json(&tmp.path().join("host"));
    assert_eq!(layer_names(&report), s(&["rules", "more"]), "{report:#}");
    assert_eq!(report["layers"][1]["corpus"], "more");
    for layer in ["rules", "more"] {
        let row = layer_row(&report, layer, "norm/claims");
        let appeal = row["verdicts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["node"] == "filing/appeal")
            .unwrap_or_else(|| panic!("{layer} gives no verdict on the appeal: {report:#}"));
        assert_eq!(appeal["verdict"], "violated");
        assert!(appeal.get("preempted_by").is_none(), "{report:#}");
    }
    // Each layer's gaps are its own, and the first layer's come first.
    let gap_layers: Vec<&str> = report["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["layer"].as_str().unwrap())
        .collect();
    let first_more = gap_layers.iter().position(|l| *l == "more").unwrap();
    assert!(gap_layers[..first_more].iter().all(|l| *l == "rules"));
    assert!(gap_layers[first_more..].iter().all(|l| *l == "more"));
}

#[test]
fn a_node_both_layers_select_with_no_precedence_is_an_overlap_without_a_verdict() {
    let tmp = layered_world();
    let report = run_json(&tmp.path().join("host"));
    let overlaps = overlap_set(&report);
    let appeal = overlaps
        .get("filing/appeal")
        .unwrap_or_else(|| panic!("the appeal is not an overlap: {report:#}"));
    assert!(
        appeal.contains(&"rules:norm/claims".to_string()),
        "{report:#}"
    );
    assert!(
        appeal.contains(&"more:norm/claims".to_string()),
        "{report:#}"
    );
    // Listed, and not judged: an overlap carries no verdict of its own.
    for o in report["overlaps"].as_array().unwrap() {
        assert!(
            o.get("verdict").is_none() && o.get("verdicts").is_none(),
            "{o:#}"
        );
    }
    // The memo is bound by neither layer and selected by no norm.
    assert!(!overlaps.contains_key("memo/note"));
    // `run` passes over an overlap.
    let text = intersect(&tmp.path().join("host"), &["run", "evidence"]);
    text.ok();
    assert!(text.stdout.contains("overlaps"), "{}", text.stdout);
}

#[test]
fn precedence_adds_preempted_by_and_removes_no_row() {
    let tmp = layered_world();
    let root = tmp.path().join("host");
    let plain = run_json(&root);
    bind(&root, &layered(PRECEDENCE));
    let ruled = run_json(&root);

    assert_eq!(verdict_set(&plain), verdict_set(&ruled), "{ruled:#}");
    assert_eq!(applies_set(&plain), applies_set(&ruled));
    let over = layer_row(&ruled, "rules", "norm/claims");
    for v in over["verdicts"].as_array().unwrap() {
        assert_eq!(
            v["preempted_by"],
            serde_json::json!([{ "layer": "more", "norm": "norm/claims", "because": "memo/note" }]),
            "{ruled:#}"
        );
    }
    let by = layer_row(&ruled, "more", "norm/claims");
    for v in by["verdicts"].as_array().unwrap() {
        assert!(v.get("preempted_by").is_none(), "{ruled:#}");
    }
    // `claims` alone selects the brief, and the entry stands between that pair. The appeal is
    // also `disputed` in each layer, which no entry pairs with `claims`.
    assert!(overlap_set(&plain).contains_key("filing/brief"));
    let overlaps = overlap_set(&ruled);
    assert!(!overlaps.contains_key("filing/brief"), "{ruled:#}");
    assert!(
        overlaps["filing/appeal"].contains(&"more:norm/disputed".to_string()),
        "{ruled:#}"
    );
    let text = intersect(&root, &["run", "evidence"]);
    text.ok();
    assert!(
        text.stdout
            .contains("preempted by more:norm/claims (because memo/note)"),
        "{}",
        text.stdout
    );

    // A whole layer over a whole layer pairs each norm with the one of its name, and no other.
    bind(
        &root,
        &layered("[[precedence]]\nover = \"rules\"\nby = \"more\"\nbecause = \"memo/note\"\n"),
    );
    let whole = run_json(&root);
    assert_eq!(verdict_set(&plain), verdict_set(&whole));
    let unranked: Vec<String> = overlap_set(&whole).into_keys().collect();
    assert_eq!(
        unranked,
        s(&["filing/appeal", "filing/motion"]),
        "{whole:#}"
    );
    assert_eq!(layer_row(&whole, "rules", "norm/claims"), over);
}

#[test]
fn a_precedence_whose_because_is_not_a_local_node_is_refused() {
    layered_refused(
        &PRECEDENCE.replace("memo/note", "ruling/nowhere"),
        "because = \"ruling/nowhere\" is not a node",
    )
    .refuted();
}

#[test]
fn a_precedence_naming_no_layer_or_norm_or_one_layer_twice_is_refused() {
    unread(&layered_refused(
        &PRECEDENCE.replace("over = \"rules\"", "over = \"elsewhere\""),
        "names no layer",
    ));
    layered_refused(
        &PRECEDENCE.replace("more:norm/claims", "more:norm/absent"),
        "has no norm `norm/absent`",
    )
    .refuted();
    unread(&layered_refused(
        &PRECEDENCE.replace("more:norm/claims", "rules:norm/claims"),
        "are both in layer `rules`",
    ));
}

/// [`layered_world`] with `last`, a third copy of `rules`, bound after the other two: three
/// layers that each find `filing/appeal` violated under `norm/claims`.
fn three_layers(entries: &[(&str, &str)]) -> tempfile::TempDir {
    let tmp = layered_world();
    let last = tmp.path().join("last");
    crate::common::copy_tree(&tmp.path().join("rules"), &last);
    let root = tmp.path().join("host");
    let deps = std::fs::read_to_string(root.join(".yidam/tonpa.toml")).unwrap();
    let deps = format!("{deps}\n[dependencies.last]\npath = \"../last\"\n");
    write(&root, ".yidam/tonpa.toml", &deps);
    let entries: String = entries.iter().map(|(over, by)| entry(over, by)).collect();
    let extra = format!("{}\n{entries}", layer_section("last", None));
    bind(&root, &enforced(&layered(&extra)));
    tmp
}

/// Every command that reads a binding holding `entries` refuses it, naming each entry but the
/// first `outside`, which lead to the circle and are not in it.
#[track_caller]
fn circle_refused(entries: &[(&str, &str)], outside: usize) {
    let tmp = three_layers(entries);
    let root = tmp.path().join("host");
    for args in RESOLVE {
        for format in ["text", "json"] {
            let out = intersect(&root, &[args, &["--format", format]].concat());
            unread(&out);
            assert_eq!(out.stdout, "", "{args:?}");
            assert!(out.stderr.contains("form a circle"), "{}", out.said());
            assert!(out.stderr.contains("Remove one, or name"), "{}", out.said());
            for (i, (over, by)) in entries.iter().enumerate() {
                let line = format!("over = \"{over}\", by = \"{by}\"");
                assert_eq!(out.stderr.contains(&line), i >= outside, "{}", out.said());
            }
        }
    }
}

/// Each verdict in a circle is preempted by the next, so the host follows none of them and an
/// opted-in run would pass over every violation (#2761). The binding is wrong on its own, so no
/// command that reads it gives a verdict.
#[test]
fn two_entries_that_preempt_each_other_are_refused() {
    circle_refused(&[("rules", "more"), ("more", "rules")], 0);
}

#[test]
fn a_precedence_circle_of_three_layers_is_refused() {
    circle_refused(&[("rules", "more"), ("more", "last"), ("last", "rules")], 0);
}

/// A narrowed side still meets its whole layer, so it is no exception to the wider entry.
#[test]
fn a_narrower_entry_against_a_wider_one_is_a_circle() {
    circle_refused(
        &[("rules", "more"), ("more:norm/claims", "rules:norm/claims")],
        0,
    );
}

/// Only the entries in the circle are named, not one that leads into it.
#[test]
fn an_entry_that_leads_into_a_circle_is_not_named() {
    circle_refused(
        &[("last", "rules"), ("rules", "more"), ("more", "rules")],
        1,
    );
}

/// Entries that lead somewhere are followed to the end: only the last layer's violation counts.
/// Two entries that name different norms of one layer do not meet there, and form no circle.
#[test]
fn a_chain_of_precedence_is_followed_to_its_last_layer() {
    let chain = three_layers(&[("rules", "more"), ("more", "last"), ("rules", "last")]);
    let root = chain.path().join("host");
    // `check` reads it too, and fails on the gaps the maps leave rather than on the chain.
    let check = intersect(&root, &["check", "evidence", "--format", "json"]);
    assert_eq!(check.refuted().json()["passed"], false);
    let (report, _) = run_exits(&root, 1);
    assert_eq!(violations(&report), appeal_under(&["last"]), "{report:#}");

    let apart = three_layers(&[
        ("rules:norm/claims", "more:norm/claims"),
        ("more:norm/settled", "rules:norm/claims"),
    ]);
    let (report, _) = run_exits(&apart.path().join("host"), 1);
    assert_eq!(
        violations(&report),
        appeal_under(&["more", "last"]),
        "{report:#}"
    );
}

/// A general rule with an exception on another question is no circle: the wider entry pairs
/// `claims` with `claims`, and the narrower one takes `more`'s `claims` to `settled`, which
/// leads to `more`'s `settled` and stops (#2769).
#[test]
fn entries_that_meet_on_no_one_norm_are_not_a_circle() {
    let tmp = three_layers(&[
        ("rules", "more"),
        ("more:norm/claims", "rules:norm/settled"),
    ]);
    let (report, _) = run_exits(&tmp.path().join("host"), 1);
    assert_eq!(violations(&report), appeal_under(&["more", "last"]));
}

/// A layer's bare name beside a named norm is that norm, so it is in a circle on that name.
#[test]
fn a_mixed_entry_forms_a_circle_on_the_norm_it_names() {
    circle_refused(&[("rules", "more"), ("more:norm/claims", "rules")], 0);
    circle_refused(
        &[("rules", "more:norm/claims"), ("more:norm/claims", "rules")],
        0,
    );
}

/// A circle that needs the bare entry twice, once for each norm, names it once.
#[test]
fn a_circle_through_two_norms_names_each_entry_once() {
    circle_refused(
        &[
            ("rules", "more"),
            ("more:norm/claims", "rules:norm/settled"),
            ("more:norm/settled", "rules:norm/claims"),
        ],
        0,
    );
}

/// What the docs give in place of a general entry with an exception: one entry per norm, each
/// following the layer the host goes by there.
#[test]
fn one_entry_per_norm_follows_a_different_layer_on_each() {
    let tmp = three_layers(&[
        ("rules:norm/claims", "more:norm/claims"),
        ("more:norm/settled", "rules:norm/settled"),
    ]);
    let (report, _) = run_exits(&tmp.path().join("host"), 1);
    let followed = appeal_under(&["more", "last"]);
    assert_eq!(violations(&report), followed, "{report:#}");
}

/// The commands that resolve a binding, which give one defect in it one exit code (#2596).
const RESOLVE: [&[&str]; 4] = [
    &["check"],
    &["check", "evidence"],
    &["run", "evidence"],
    &["run", "evidence", "--land"],
];

/// An ordinary edit to a corpus takes away what the binding names. The binding still loads, so
/// this is the repository's to fix: a verdict, in either format, that names what is gone.
#[test]
fn a_binding_that_names_something_gone_is_a_verdict_in_every_command() {
    type Edit = fn(&Path, &Path);
    let edits: [(&str, Edit, &str); 5] = [
        (
            "a deleted node",
            |host, _| std::fs::remove_file(host.join(".yidam/corpus/memo/note.yml")).unwrap(),
            "because = \"memo/note\" is not a node",
        ),
        (
            "a renamed subject class",
            |host, _| {
                let was = host.join(".yidam/corpus/exhibit.ont.yml");
                let schema = std::fs::read_to_string(&was).unwrap();
                std::fs::remove_file(&was).unwrap();
                write(
                    host,
                    ".yidam/corpus/item.ont.yml",
                    &schema.replace("class: exhibit", "class: item"),
                );
            },
            "`exhibit` is not a class the subject",
        ),
        (
            "a renamed role class",
            |_, rules| {
                let role = ROLE.replace("source", "origin");
                write(rules, ".yidam/roles/evidence/role.toml", &role);
                let fixture = FIXTURE.replace("\"source\"", "\"origin\"");
                write(rules, ".yidam/roles/evidence/fixtures/small.toml", &fixture);
            },
            "`source` is not a class of role `evidence`",
        ),
        (
            "a renamed role",
            |_, rules| {
                let roles = rules.join(".yidam/roles");
                std::fs::rename(roles.join("evidence"), roles.join("proof")).unwrap();
            },
            "carries no role `evidence`",
        ),
        (
            "a deleted norm",
            |host, _| {
                let more = host.with_file_name("more");
                std::fs::remove_file(more.join(".yidam/corpus/norm/claims.yml")).unwrap();
            },
            "has no norm `norm/claims`",
        ),
    ];
    for (what, edit, needle) in edits {
        let tmp = layered_world();
        let root = tmp.path().join("host");
        bind(&root, &layered(PRECEDENCE));
        edit(&root, &tmp.path().join("rules"));
        for args in RESOLVE {
            for format in ["text", "json"] {
                let out = intersect(&root, &[args, &["--format", format]].concat());
                assert_eq!(out.code, 1, "{what}, {args:?}: {}", out.said());
                assert!(
                    out.stderr.contains(needle),
                    "{what}, {args:?}: {}",
                    out.said()
                );
                if args[0] == "check" && format == "json" {
                    assert_eq!(out.json()["passed"], false, "{what}");
                }
            }
        }
    }
}

/// A binding that cannot be read gives no verdict, and is not hidden behind one that can.
#[test]
fn a_binding_that_does_not_parse_could_not_be_checked() {
    let tmp = layered_world();
    let root = tmp.path().join("host");
    bind(&root, "[subject\n");
    for args in RESOLVE {
        let out = intersect(&root, args);
        unread(&out);
        assert!(out.stderr.contains("does not load"), "{}", out.said());
    }

    bind(
        &root,
        &layered(&PRECEDENCE.replace("memo/note", "memo/gone")),
    );
    intersect(&root, &["check"]).refuted();
    write(&root, ".yidam/intersections/later.toml", "[subject\n");
    unread(&intersect(&root, &["check"]));
}

#[test]
fn reordering_layers_changes_the_order_of_the_report_and_no_row() {
    let tmp = layered_world();
    let root = tmp.path().join("host");
    bind(&root, &layered(PRECEDENCE));
    let first = run_json(&root);
    bind(
        &root,
        &format!(
            "[subject]\ncorpus = \".\"\n\n{}\n{}\n{PRECEDENCE}",
            layer_section("more", None),
            layer_section("rules", None)
        ),
    );
    let second = run_json(&root);
    assert_eq!(layer_names(&second), s(&["more", "rules"]), "{second:#}");
    assert_eq!(second["norms"][0]["layer"], "more");
    assert_eq!(verdict_set(&first), verdict_set(&second));
    assert_eq!(applies_set(&first), applies_set(&second));
    assert_eq!(overlap_set(&first), overlap_set(&second));
    let preempted = |r: &Value| layer_row(r, "rules", "norm/claims")["verdicts"].clone();
    assert_eq!(preempted(&first), preempted(&second));
}

#[test]
fn the_law_holds_for_each_layer_alone() {
    let tmp = layered_world();
    let root = tmp.path().join("host");
    let more = tmp.path().join("more");
    write(&more, ".yidam/roles/evidence/certainty.rego", READS_FIRST);
    std::fs::remove_file(more.join(".yidam/roles/evidence/certainty_test.rego")).unwrap();
    let report = intersect(&root, &["run", "evidence", "--format", "json"])
        .refuted()
        .json();
    let failures = report["failures"].as_array().unwrap();
    assert!(
        failures
            .iter()
            .any(|f| f["layer"] == "more" && f["code"] == "intersection-not-equivariant"),
        "{report:#}"
    );
    assert!(failures.iter().all(|f| f["layer"] == "more"), "{report:#}");
    assert!(layer_row(&report, "more", "norm/claims")
        .get("verdicts")
        .is_none());
    assert!(
        layer_row(&report, "rules", "norm/claims")["verdicts"]
            .as_array()
            .is_some_and(|v| !v.is_empty()),
        "{report:#}"
    );
}

#[test]
fn two_layers_on_one_corpus_need_a_name_each() {
    let tmp = world();
    let root = tmp.path().join("host");
    let twice = format!("{BINDING}\n{}", layer_section("rules", None));
    bind(&root, &twice);
    let out = intersect(&root, &["run", "evidence"]);
    out.failed();
    assert!(
        out.stderr.contains("two layers are named `rules`"),
        "{}",
        out.stderr
    );

    bind(
        &root,
        &format!("{BINDING}\n{}", layer_section("rules", Some("again"))),
    );
    let report = run_json(&root);
    assert_eq!(layer_names(&report), s(&["rules", "again"]), "{report:#}");
    assert_eq!(report["layers"][1]["corpus"], "rules");
    assert_eq!(
        layer_row(&report, "again", "norm/claims")["applies_to"],
        layer_row(&report, "rules", "norm/claims")["applies_to"]
    );

    bind(
        &root,
        &format!("{BINDING}\n{}", layer_section("rules", Some("a:b"))),
    );
    let out = intersect(&root, &["run", "evidence"]);
    out.failed();
    assert!(out.stderr.contains("not a layer's name"), "{}", out.stderr);
}

/// The host holds rules about a dependency: its own role read against `court`.
#[test]
fn the_host_is_a_layer_over_a_dependency_subject() {
    let tmp = world();
    court_sibling(tmp.path());
    let root = tmp.path().join("host");
    let rules = tmp.path().join("rules");
    crate::common::copy_tree(&rules.join(".yidam/roles"), &root.join(".yidam/roles"));
    crate::common::copy_tree(
        &rules.join(".yidam/corpus/norm"),
        &root.join(".yidam/corpus/norm"),
    );
    std::fs::copy(
        rules.join(".yidam/corpus/norm.ont.yml"),
        root.join(".yidam/corpus/norm.ont.yml"),
    )
    .unwrap();
    write(
        &root,
        ".yidam/tonpa.toml",
        "[dependencies.court]\npath = \"../court\"\n",
    );
    bind(
        &root,
        &BINDING
            .replace("corpus = \".\"", "corpus = \"court\"")
            .replace("corpus = \"rules\"", "corpus = \".\""),
    );
    let report = run_json(&root);
    assert_eq!(report["subject"]["corpus"], "court", "{report:#}");
    assert_eq!(report["layers"][0]["name"], ".");
    assert_eq!(report["layers"][0]["pin"], "local");
    assert!(
        report["layers"][0]["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["path"] == ".yidam/roles/evidence/role.toml"),
        "{report:#}"
    );
    assert_eq!(
        layer_row(&report, ".", "norm/claims")["applies_to"],
        serde_json::json!(["filing/brief", "filing/motion"]),
        "{report:#}"
    );
}

// ── a dependency subject is held to its pin (#2285) ──────────────────────────

/// `court`, a sibling of `host` holding a copy of the host's subject corpus. Returns it.
fn court_sibling(tmp: &Path) -> std::path::PathBuf {
    let court = tmp.join("court");
    std::fs::create_dir_all(court.join(".yidam/corpus")).unwrap();
    crate::common::copy_tree(
        &tmp.join("host/.yidam/corpus"),
        &court.join(".yidam/corpus"),
    );
    court
}

/// The binding pointed at `court`, and `tonpa.toml` declaring `rules` and then `court` as
/// `court_decl`. Returns the host.
fn court_world(tmp: &Path, court_decl: &str) -> std::path::PathBuf {
    let root = tmp.join("host");
    write(
        &root,
        ".yidam/tonpa.toml",
        &format!("[dependencies.rules]\npath = \"../rules\"\n\n[dependencies.court]\n{court_decl}"),
    );
    bind(
        &root,
        &BINDING.replace("corpus = \".\"", "corpus = \"court\""),
    );
    root
}

/// A live path subject is read from the sibling's working tree as it stands, and says so.
#[test]
fn a_live_path_subject_is_read_in_place_and_unpinned() {
    let tmp = world();
    court_sibling(tmp.path());
    let root = court_world(tmp.path(), "path = \"../court\"\n");
    let report = run_json(&root);
    assert_eq!(report["subject"]["corpus"], "court");
    assert_eq!(report["subject"]["pin"], "unpinned", "{report:#}");
    assert_eq!(applies(&report)[3].2, s(&["exhibit/deed"]), "{report:#}");
}

/// An installed subject copy edited after the lock was written is refused, as a layer is,
/// rather than read under a pin that does not cover it.
#[test]
fn a_pinned_subject_whose_copy_was_edited_is_refused() {
    let tmp = world();
    let sha = commit_repo(&court_sibling(tmp.path()), "genesis: court");
    let root = court_world(
        tmp.path(),
        &format!("path = \"../court\"\nrev = \"{sha}\"\n"),
    );
    let r = run(&root, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert_eq!(run_json(&root)["subject"]["pin"], sha.as_str());

    write(
        &root,
        ".yidam/tonpa/court/corpus/filing/brief.yml",
        "class: filing\nlabel: Brief\ndescription: A brief.\nproperties:\n  status: settled\n",
    );
    let out = intersect(&root, &["run", "evidence"]);
    out.failed();
    assert!(
        out.stderr
            .contains("subject `court` is not the copy tonpa.lock pins"),
        "{}",
        out.stderr
    );
}

/// A subject declared but never installed is refused, pointing at the command that installs
/// it, rather than read as `unpinned` or refused as unknown.
#[test]
fn a_fetched_subject_not_installed_is_refused() {
    let tmp = world();
    let root = court_world(tmp.path(), "url = \"http://127.0.0.1:1/court.yiz\"\n");
    let out = intersect(&root, &["run", "evidence"]);
    out.failed();
    assert!(
        out.stderr.contains("subject `court` is not installed")
            && out.stderr.contains("yidam tonpa install"),
        "{}",
        out.stderr
    );
}

// ── the landed record (RFC-0079, the landed record; #2124) ────────────────────

pub(crate) const RECORD: &str = ".yidam/runs/intersect/evidence/record.json";

/// The mapping `derive check` holds a landed record through.
pub(crate) const HELD: &str = "[[derive.records]]\npaths = [\".yidam/runs/intersect/**\"]\n\
                    records = [\"/rows/*\"]\npackage = \"0/rests_on\"\n";

fn commit_host(root: &Path, subject: &str) {
    crate::common::git::git(root, &["add", "-A"]);
    crate::common::git::git_at(
        root,
        &["commit", "-q", "--no-gpg-sign", "-m", subject],
        crate::common::git::FIXTURE_DATE,
    );
}

fn head(root: &Path) -> String {
    crate::common::git::out(root, &["rev-parse", "HEAD"])
}

/// [`pinned_world`], with the host a committed repository that declares the mapping. Every
/// seat is pinned or local at `HEAD`, so a landing is not refused.
fn landable_world() -> (tempfile::TempDir, std::path::PathBuf, String) {
    let (tmp, root, sha) = pinned_world();
    write(&root, ".gitignore", ".yidam/tonpa/*/\n");
    write(&root, ".yidam/config.toml", HELD);
    crate::common::git::init(&root, "fixture@yidam.test", "Fixture");
    commit_host(&root, "genesis: host");
    (tmp, root, sha)
}

fn land(root: &Path) -> Run {
    intersect(root, &["run", "evidence", "--land", "--format", "json"])
}

fn record(root: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(root.join(RECORD)).unwrap()).unwrap()
}

fn derive_check(root: &Path) -> Run {
    run(root, &["derive", "check", "--format", "json"])
}

/// Every `derive-record-stale` message `derive check` reports, in order. Panics on any other
/// finding: a stale record is stale, and nothing else.
fn stale(root: &Path) -> Vec<String> {
    let out = derive_check(root);
    let doc = out.json();
    let mut messages = Vec::new();
    for d in doc["derivations"].as_array().unwrap() {
        for f in d["findings"].as_array().unwrap() {
            assert_eq!(f["check"], "derive-record-stale", "{doc:#}");
            messages.push(f["message"].as_str().unwrap().to_string());
        }
    }
    assert_eq!(out.code == 0, messages.is_empty(), "{doc:#}");
    messages
}

/// A plain run commits nothing and writes nothing, whatever the tree would allow.
#[test]
fn a_run_without_land_writes_nothing() {
    let (_tmp, root, _) = landable_world();
    let before = head(&root);
    let report = run_json(&root);
    assert!(report.get("landed").is_none(), "{report:#}");
    assert_eq!(head(&root), before);
    assert!(!root.join(".yidam/runs").exists());
    assert!(crate::common::git::out(&root, &["status", "--porcelain"]).is_empty());
}

/// `lint` reads the corpus, and the record is not corpus: a tree that holds one is linted
/// exactly as the tree before it was. `.yidam/runs/` already holds receipts of other shapes,
/// and a check that walked it would have to learn this one.
#[test]
fn a_landed_record_changes_nothing_lint_reports() {
    let (_tmp, root, _) = landable_world();
    let lint = |root: &Path| run(root, &["lint", "--format", "json"]).json();
    let before = lint(&root);
    assert!(before["checks"].is_array(), "{}", before["gate"]);
    land(&root).ok();
    assert!(root.join(RECORD).exists());
    assert_eq!(lint(&root), before);
}

/// The landing is one operational commit of one file, and each row names what it rests on:
/// this repository, with the binding and one digest over its corpus, and the layer at its
/// pin, with the role and that norm's own node.
#[test]
fn land_commits_the_rows_with_what_each_rests_on() {
    let (_tmp, root, sha) = landable_world();
    let before = head(&root);
    let report = land(&root).ok().json();

    assert_eq!(report["landed"]["path"], RECORD, "{report:#}");
    let landed = report["landed"]["commit"].as_str().expect("a commit");
    assert!(head(&root).starts_with(landed), "{report:#}");
    assert_eq!(
        crate::common::git::out(&root, &["rev-parse", "HEAD~1"]),
        before
    );
    assert_eq!(
        crate::common::git::out(&root, &["log", "-1", "--format=%an|%s"]),
        "yidam intersect|compute: intersect evidence — 5 row(s) landed"
    );
    assert_eq!(
        crate::common::git::out(&root, &["show", "--name-only", "--format=", "HEAD"]),
        RECORD
    );
    assert!(crate::common::git::out(&root, &["status", "--porcelain"]).is_empty());

    let record = record(&root);
    assert_eq!(record["format_version"], 1);
    assert_eq!(record["intersection"], "evidence");
    assert_eq!(record["gaps"], report["gaps"]);
    let rows = record["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 5, "{record:#}");
    for (row, norm) in rows.iter().zip(report["norms"].as_array().unwrap()) {
        assert_eq!(row["norm"], norm["norm"]);
        assert_eq!(row["applies_to"], norm["applies_to"]);
        let rests_on = row["rests_on"].as_array().unwrap();
        assert_eq!(rests_on.len(), 2, "{row:#}");
        let (host, layer) = (&rests_on[0], &rests_on[1]);
        assert_eq!(host["corpus"], ".");
        assert_eq!(host["pin"], "local");
        assert_eq!(host["digest"].as_str().map(str::len), Some(64), "{host:#}");
        assert_eq!(
            host["files"][0]["path"],
            ".yidam/intersections/evidence.toml"
        );
        assert_eq!(layer["corpus"], "rules");
        assert_eq!(layer["pin"], sha.as_str());
        let files: Vec<&str> = layer["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["path"].as_str().unwrap())
            .collect();
        let node = format!(".yidam/corpus/{}.yml", row["norm"].as_str().unwrap());
        assert_eq!(
            files,
            [".yidam/roles/evidence/role.toml", node.as_str()],
            "{row:#}"
        );
    }

    assert_eq!(stale(&root), Vec::<String>::new());
    assert_eq!(derive_check(&root).json()["records"], 5);
}

/// Landing what is already landed is a result, not a second commit and not a failure.
#[test]
fn landing_unchanged_rows_commits_nothing_and_passes() {
    let (_tmp, root, _) = landable_world();
    land(&root).ok();
    let before = head(&root);
    let bytes = std::fs::read(root.join(RECORD)).unwrap();

    let again = land(&root).ok().json();
    assert_eq!(again["landed"]["path"], RECORD);
    assert_eq!(again["landed"]["commit"], Value::Null, "{again:#}");
    assert_eq!(head(&root), before);
    assert_eq!(std::fs::read(root.join(RECORD)).unwrap(), bytes);

    let text = intersect(&root, &["run", "evidence", "--land"]);
    text.ok();
    assert!(
        text.stdout.contains("already holds these rows"),
        "{}",
        text.stdout
    );
}

/// Put `path` in a later format, commit that under a pin on [`LATER`], and hold `land` to it
/// (#3301): exit 2, the format and the release named, the record and `HEAD` as they were.
#[track_caller]
pub(crate) fn a_later_record_stops(root: &Path, path: &str, land: impl Fn(&Path) -> Run) {
    let text = std::fs::read_to_string(root.join(path)).unwrap();
    let mut later: Value = serde_json::from_str(&text).unwrap();
    later["format_version"] = 2.into();
    later["ledger"] = "a later yidam's".into();
    let later = format!("{later:#}\n");
    write(root, path, &later);
    pin_release(root, LATER);
    commit_host(root, "compute: a later yidam landed");
    let before = head(root);

    let out = land(root);
    assert_eq!(out.code, 2, "{}", out.said());
    let found = format!("{path} is in format 2, and this yidam reads format 1");
    let install = format!("install {LATER}");
    for wanted in [found.as_str(), &install, "nothing was landed"] {
        assert!(out.stderr.contains(wanted), "no {wanted}: {}", out.stderr);
    }
    assert_eq!(std::fs::read_to_string(root.join(path)).unwrap(), later);
    assert_eq!(head(root), before);
}

#[test]
fn a_record_in_a_later_format_stops_the_landing_and_is_left_as_it_is() {
    let (_tmp, root, _) = landable_world();
    land(&root).ok();
    a_later_record_stops(&root, RECORD, land);
    // It is the landing that stops: a run that writes nothing goes on.
    run_json(&root);
}

/// With no mapping declared, the landing still lands, and says what would hold the record.
#[test]
fn land_prints_the_mapping_when_none_holds_the_record() {
    let (_tmp, root, _) = landable_world();
    std::fs::remove_file(root.join(".yidam/config.toml")).unwrap();
    commit_host(&root, "revise: no mapping");
    let out = intersect(&root, &["run", "evidence", "--land"]);
    out.ok();
    assert!(out.stdout.contains("landed "), "{}", out.stdout);
    assert!(
        out.stdout.contains("package = \"0/rests_on\""),
        "{}",
        out.stdout
    );
}

/// `--land` after `mutate` is refused with `needle`, and nothing was written or committed.
#[track_caller]
fn land_refused(mutate: impl Fn(&Path, &Path), needle: &str) -> Run {
    let (tmp, root, _) = landable_world();
    mutate(&root, &tmp.path().join("rules"));
    let before = head(&root);
    let out = land(&root);
    out.failed();
    assert!(
        out.stderr.contains(needle),
        "expected `{needle}` in:\n{}",
        out.stderr
    );
    assert_eq!(head(&root), before);
    assert!(!root.join(RECORD).exists());
    out
}

#[test]
fn land_refuses_a_live_path_layer_by_name() {
    land_refused(
        |root, _| {
            write(
                root,
                ".yidam/tonpa.toml",
                "[dependencies.rules]\npath = \"../rules\"\n",
            );
            commit_host(root, "revise: unpin rules");
        },
        "the layer `rules` is a live path dependency",
    );
}

#[test]
fn land_refuses_a_live_path_subject_by_name() {
    land_refused(
        |root, _| {
            let court = root.parent().unwrap().join("court");
            crate::common::copy_tree(&root.join(".yidam/corpus"), &court.join(".yidam/corpus"));
            let pinned = std::fs::read_to_string(root.join(".yidam/tonpa.toml")).unwrap();
            write(
                root,
                ".yidam/tonpa.toml",
                &format!("{pinned}\n[dependencies.court]\npath = \"../court\"\n"),
            );
            bind(
                root,
                &BINDING.replace("corpus = \".\"", "corpus = \"court\""),
            );
            commit_host(root, "revise: a live subject");
        },
        "the subject `court` is a live path dependency",
    );
}

#[test]
fn land_refuses_a_binding_that_differs_from_head() {
    land_refused(
        |root, _| bind(root, &format!("{BINDING}\n# edited\n")),
        ".yidam/intersections/evidence.toml",
    );
}

#[test]
fn land_refuses_a_subject_node_that_differs_from_head() {
    land_refused(
        |root, _| {
            write(
                root,
                ".yidam/corpus/memo/second.yml",
                "class: memo\nlabel: Second\ndescription: A second note.\n",
            )
        },
        "--land records what a commit holds",
    );
}

#[test]
fn land_refuses_a_run_with_a_norm_that_could_not_be_evaluated() {
    land_refused(
        |root, rules| {
            norm(rules, "colour", r#"claim[colour = "red"]"#);
            let sha = commit_rules_again(rules, "revise: a norm the role cannot read");
            repin(root, &sha);
            commit_host(root, "revise: repin rules");
        },
        "norm/colour",
    )
    .refuted();
}

#[test]
fn land_refuses_a_name_that_is_not_one_segment() {
    let (_tmp, root, _) = landable_world();
    let out = intersect(&root, &["run", "../evidence", "--land"]);
    out.failed();
    assert!(
        out.stderr.contains("is not a binding's name"),
        "{}",
        out.stderr
    );
}

/// Another commit in the already-committed rule corpus. Returns it.
pub(crate) fn commit_rules_again(rules: &Path, subject: &str) -> String {
    crate::common::git::git(rules, &["add", "-A"]);
    crate::common::git::git_at(
        rules,
        &["commit", "-q", "--no-gpg-sign", "-m", subject],
        crate::common::git::FIXTURE_DATE,
    );
    crate::common::git::out(rules, &["rev-parse", "HEAD"])
}

/// Pin the host's `rules` dependency at `sha` and install it.
pub(crate) fn repin(root: &Path, sha: &str) {
    write(
        root,
        ".yidam/tonpa.toml",
        &format!("[dependencies.rules]\npath = \"../rules\"\nrev = \"{sha}\"\n"),
    );
    let r = run(root, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
}

/// A subject node changed: every row rests on the corpus digest, so every row is stale, and
/// landing again clears it.
#[test]
fn a_changed_subject_makes_the_record_stale_until_it_is_landed_again() {
    let (_tmp, root, _) = landable_world();
    land(&root).ok();
    write(
        &root,
        ".yidam/corpus/memo/second.yml",
        "class: memo\nlabel: Second\ndescription: A second note.\n",
    );
    let messages = stale(&root);
    assert_eq!(messages.len(), 5, "{messages:#?}");
    assert!(
        messages[0].contains(".yidam/corpus is now at"),
        "{messages:#?}"
    );

    commit_host(&root, "revise: a second memo");
    let again = land(&root).ok().json();
    assert!(again["landed"]["commit"].is_string(), "{again:#}");
    assert_eq!(stale(&root), Vec::<String>::new());
}

/// The binding changed: the finding names it.
#[test]
fn a_changed_binding_makes_the_record_stale() {
    let (_tmp, root, _) = landable_world();
    land(&root).ok();
    bind(&root, &format!("{BINDING}\n# edited\n"));
    let messages = stale(&root);
    assert_eq!(messages.len(), 5, "{messages:#?}");
    assert!(
        messages[0].contains("`.yidam/intersections/evidence.toml` of this repository"),
        "{messages:#?}"
    );
}

/// The pin moved and no rule file did: every row says the pin moved, and none names a file.
#[test]
fn a_moved_pin_makes_the_record_stale() {
    let (tmp, root, sha) = landable_world();
    land(&root).ok();
    let rules = tmp.path().join("rules");
    write(&rules, "README.md", "# Rules\n");
    let moved = commit_rules_again(&rules, "revise: a readme");
    assert_ne!(moved, sha);
    repin(&root, &moved);

    let messages = stale(&root);
    assert_eq!(messages.len(), 5, "{messages:#?}");
    for m in &messages {
        assert!(m.contains("the pin moved"), "{messages:#?}");
    }
}

/// A rule file changed under a new pin: the one row that read it names the file beside the
/// pin, and the rows that did not read it name the pin alone.
#[test]
fn a_changed_rule_file_is_named_by_the_row_that_read_it() {
    let (tmp, root, _) = landable_world();
    land(&root).ok();
    let rules = tmp.path().join("rules");
    norm(&rules, "settled", r#"claim[certainty = "disputed"]"#);
    let moved = commit_rules_again(&rules, "revise: settled reads disputed");
    repin(&root, &moved);

    let messages = stale(&root);
    assert_eq!(messages.len(), 6, "{messages:#?}");
    let named: Vec<&String> = messages
        .iter()
        .filter(|m| m.contains("`.yidam/corpus/norm/settled.yml` of `rules`"))
        .collect();
    assert_eq!(named.len(), 1, "{messages:#?}");
}

/// A record whose layer is no longer the locked copy cannot be held to anything, and `derive
/// check` says to install it rather than calling the record stale.
#[test]
fn a_record_whose_layer_is_not_the_locked_copy_is_unmatched() {
    let (_tmp, root, _) = landable_world();
    land(&root).ok();
    write(
        &root,
        ".yidam/tonpa/rules/roles/evidence/role.toml",
        "# edited\n",
    );
    let out = derive_check(&root);
    assert_ne!(out.code, 0, "{}", out.stdout);
    let doc = out.json();
    let f = &doc["derivations"][0]["findings"][0];
    assert_eq!(f["check"], "derive-record-unmatched", "{doc:#}");
    assert!(
        f["message"]
            .as_str()
            .unwrap()
            .contains("yidam tonpa install"),
        "{doc:#}"
    );
}

// ── the report contract ──────────────────────────────────────────────────────

/// Every path a schema declares under `prefix`, following `items`, `properties`, `oneOf`
/// and local `$ref`.
fn declared(schema: &Value, node: &Value, prefix: &str, out: &mut Vec<String>) {
    let node = match node.get("$ref").and_then(|r| r.as_str()) {
        Some(r) => schema.pointer(r.trim_start_matches('#')).unwrap(),
        None => node,
    };
    for branch in node
        .get("oneOf")
        .and_then(|b| b.as_array())
        .into_iter()
        .flatten()
    {
        declared(schema, branch, prefix, out);
    }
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
fn hold_intersect_reports() {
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

    // A measured norm reaches `quantities` and `summary` in a build that evaluates the script,
    // and `declined` in one that does not.
    let measured_tmp = measured_world();
    let measured_run = run_json(&measured_tmp.path().join("host"));
    let measured_check = intersect(
        &measured_tmp.path().join("rules"),
        &["check", "--format", "json"],
    )
    .ok()
    .json();
    let measured_checked = intersect(
        &measured_tmp.path().join("host"),
        &["check", "--format", "json"],
    )
    .failed()
    .json();

    // A norm holding a declared parameter reaches `parameters`, in every build.
    let parametered_tmp = parametered_world();
    let parametered_run = run_json(&parametered_tmp.path().join("host"));
    let parametered_check = intersect(
        &parametered_tmp.path().join("rules"),
        &["check", "--format", "json"],
    )
    .ok()
    .json();
    let parametered_checked = intersect(
        &parametered_tmp.path().join("host"),
        &["check", "--format", "json"],
    )
    .failed()
    .json();

    // Two layers with a precedence entry reach `layers[].name`, `preempted_by` and
    // `overlaps[]`, under a run and under a check.
    let layered_tmp = layered_world();
    let layered_root = layered_tmp.path().join("host");
    bind(&layered_root, &layered(PRECEDENCE));
    let layered_run = run_json(&layered_root);
    let layered_checked = intersect(&layered_root, &["check", "--format", "json"])
        .failed()
        .json();

    // Two measured layers with an entry reach a quantity's `preempted_by`, in a build that
    // evaluates the scripts.
    let measured_layers_tmp = measured_layers();
    let measured_layers_root = measured_layers_tmp.path().join("host");
    bind(
        &measured_layers_root,
        &layered(&entry("rules", "more:norm/claims")),
    );
    let measured_layers_run = run_json(&measured_layers_root);
    let measured_layers_checked = intersect(&measured_layers_root, &["check", "--format", "json"])
        .failed()
        .json();

    // A landing reaches `landed`, with a commit and, landed again, without one.
    let (_landed_tmp, landed_root, _) = landable_world();
    let landed = land(&landed_root).ok().json();
    let landed_again = land(&landed_root).ok().json();

    // A binding that opts in reaches `violations` under a run, and never under a check.
    bind(&judged_root, &enforced(BINDING));
    write(&judged_rules, module, CERTAINTY);
    let enforced_run = intersect(&judged_root, &["run", "evidence", "--format", "json"])
        .refuted()
        .json();
    let enforced_checked = intersect(&judged_root, &["check", "--format", "json"])
        .failed()
        .json();

    // What a role's own fixtures are said to be by a rule that refuses each, and by one that
    // decides nothing.
    let [refusing, silent] = ["{t | some t in input.selected}", "set()"].map(|violated| {
        let tmp = world();
        let rules = tmp.path().join("rules");
        let module = format!("package norm\nviolated := {violated}\nsatisfied := set()\n");
        judged(&rules, "claims", "claim", "planted.rego", &module);
        intersect(&rules, &["check", "--format", "json"]).json()
    });

    let mut emitted = std::collections::BTreeSet::new();
    let reports = [
        ("intersect check", &refusing),
        ("intersect check", &silent),
        ("intersect run", &enforced_run),
        ("intersect check", &enforced_checked),
        ("intersect run", &layered_run),
        ("intersect check", &layered_checked),
        ("intersect run", &measured_layers_run),
        ("intersect check", &measured_layers_checked),
        ("intersect run", &landed),
        ("intersect run", &landed_again),
        ("intersect run", &measured_run),
        ("intersect check", &measured_check),
        ("intersect check", &measured_checked),
        ("intersect run", &parametered_run),
        ("intersect check", &parametered_check),
        ("intersect check", &parametered_checked),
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
    ];
    for (command, report) in reports {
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

    let of = |command| {
        let mine = reports.iter().filter(move |(c, _)| *c == command);
        mine.map(|(_, report)| *report)
    };
    crate::common::assert_emits("intersect run", of("intersect run"), &[]);
    // `unbound-nodes` holds this binary to the law, and no rule can see what it varies: `judge.rs`
    // breaks the binary to show it. `intersect_collate.rs` has a rule that reads the order.
    let varied = |at: &str, of: &[&str]| -> Vec<String> {
        let one = |v: &&str| format!("{at}failures[].variation = {v}");
        of.iter().map(one).collect()
    };
    let mut of_a_run = varied("", &["order", "unbound-nodes"]);
    of_a_run.extend(crate::common::unmeasured("norms[]", true));
    crate::common::assert_printed(
        "intersect run",
        of("intersect run"),
        &crate::common::borrowed(&of_a_run),
    );
    // `collations` needs a collation, and `intersect_collate.rs` holds it.
    crate::common::assert_emits("intersect check", of("intersect check"), &["collations"]);
    let mut of_a_check = varied("intersections[].", &["order", "unbound-nodes"]);
    // `check_fails_both_planted_rules_that_read_the_encoding` has the rule that reads tokens.
    of_a_check.extend(varied("roles[].", &["tokens", "unbound-nodes"]));
    of_a_check.extend(crate::common::unmeasured("intersections[].norms[]", true));
    of_a_check.extend(crate::common::unmeasured(
        "roles[].norms[].fixtures[]",
        false,
    ));
    crate::common::assert_printed(
        "intersect check",
        of("intersect check"),
        &crate::common::borrowed(&of_a_check),
    );

    let mut unreached = vec![
        // `intersect diff`'s layer, which `intersect_diff.rs` holds to this schema.
        "layers[].nodes".to_string(),
        "layers[].links".to_string(),
        "layers[].values".to_string(),
        // `intersect diff`'s norm and gaps, the same.
        "norms[].applies".to_string(),
        "norms[].unchanged".to_string(),
        "norms[].alignment.".to_string(),
        "norms[].verdicts[].was".to_string(),
        "norms[].verdicts[].from".to_string(),
        "norms[].verdicts[].to".to_string(),
        "norms[].verdicts[].reason".to_string(),
        "norms[].quantities[].was".to_string(),
        "norms[].quantities[].before".to_string(),
        "norms[].quantities[].after".to_string(),
        "norms[].quantities[].reason".to_string(),
        "gaps.".to_string(),
        // `intersect collate`'s norm, gap and failure, which `intersect_collate.rs` holds to
        // this schema.
        "norms[].cells".to_string(),
        "gaps[].seat".to_string(),
        "failures[].seat".to_string(),
        // `cohort`'s norm, `migrate`'s violation and `gather`'s landing, which their own suites
        // hold to this schema (#2747).
        "norms[].document".to_string(),
        "norms[].reads".to_string(),
        "norms[].held".to_string(),
        "norms[].lost".to_string(),
        "norms[].vintage".to_string(),
        "norms[].unmeasurable".to_string(),
        "norms[].unread".to_string(),
        "violations[].detail".to_string(),
        "landed.branch".to_string(),
        "landed.commits".to_string(),
        "landed.left".to_string(),
        "landed.nodes".to_string(),
        "landed.receipts".to_string(),
        "landed.unchanged".to_string(),
    ];
    let other_build: &[&str] = match cfg!(feature = "calculators-gluon") {
        true => &["declined"],
        false => &["quantities", "summary"],
    };
    for row in [
        "norms[]",
        "intersections[].norms[]",
        "roles[].norms[].fixtures[]",
    ] {
        unreached.extend(other_build.iter().map(|field| format!("{row}.{field}")));
    }
    let mut paths = Vec::new();
    for key in [
        "intersection",
        "layers",
        "norms",
        "gaps",
        "failures",
        "overlaps",
        "violations",
        "landed",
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
        .filter(|p| !unreached.iter().any(|u| p.starts_with(u.as_str())))
        .collect();
    assert!(
        missing.is_empty(),
        "the schema declares these and nothing here emits them: {missing:?}"
    );
}

#[test]
#[cfg(not(feature = "calculators-gluon"))]
fn every_emitted_field_is_declared_in_the_schema() {
    hold_intersect_reports();
}

/// The same in a build with Gluon. The name is this build's own, so a pull request runs it
/// (`feature_tests.rs`).
#[test]
#[cfg(feature = "calculators-gluon")]
fn every_field_a_build_with_gluon_emits_is_declared() {
    hold_intersect_reports();
}

// ── judges (RFC-0079 Phase 3) ────────────────────────────────────────────────

/// Says `violated` of a disputed claim and `satisfied` of a settled one.
pub(crate) const CERTAINTY: &str = r#"package norm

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
pub(crate) fn judged(rules: &Path, name: &str, selects: &str, file: &str, module: &str) {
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

// ── `fail_on_violated` (#2624) ───────────────────────────────────────────────

/// `binding`, opted in to failing on a violation.
pub(crate) fn enforced(binding: &str) -> String {
    format!("fail_on_violated = true\n\n{binding}")
}

/// `run evidence` in both formats, exiting `code` in each: the JSON report and the text.
#[track_caller]
fn run_exits(root: &Path, code: i32) -> (Value, String) {
    let json = intersect(root, &["run", "evidence", "--format", "json"]);
    assert_eq!(json.code, code, "{}", json.said());
    let text = intersect(root, &["run", "evidence"]);
    assert_eq!(text.code, code, "{}", text.said());
    (json.json(), text.stdout)
}

/// The report's `violations`, as `(layer, norm, node)`. `None` where it carries none.
fn violations(report: &Value) -> Option<Vec<(String, String, String)>> {
    let cell = |v: &Value, key: &str| v[key].as_str().unwrap().to_string();
    report.get("violations").map(|v| {
        v.as_array()
            .unwrap()
            .iter()
            .map(|v| (cell(v, "layer"), cell(v, "norm"), cell(v, "node")))
            .collect()
    })
}

fn appeal_under(layers: &[&str]) -> Option<Vec<(String, String, String)>> {
    let row = |l: &&str| (l.to_string(), "norm/claims".into(), "filing/appeal".into());
    Some(layers.iter().map(row).collect())
}

#[test]
fn a_binding_that_opts_in_fails_on_a_violated_verdict_and_names_it() {
    let tmp = judged_world();
    let root = tmp.path().join("host");
    let (plain, _) = run_exits(&root, 0);
    bind(&root, &enforced(BINDING));
    let (report, text) = run_exits(&root, 1);

    assert_eq!(report["intersection"], "evidence");
    assert_eq!(violations(&report), appeal_under(&["rules"]), "{report:#}");
    // The whole report is still printed, and nothing else in it moved.
    let mut rest = report.clone();
    rest.as_object_mut().unwrap().remove("violations");
    assert_eq!(rest, plain);
    assert!(text.contains("filing/brief  undetermined"), "{text}");
    assert!(text.contains("filing/appeal  rules:norm/claims"), "{text}");
}

#[test]
fn a_binding_that_opts_in_passes_where_nothing_is_violated() {
    let tmp = judged_world();
    let root = tmp.path().join("host");
    // What is left is satisfied or undetermined, and neither is a violation.
    std::fs::remove_file(root.join(".yidam/corpus/filing/appeal.yml")).unwrap();
    bind(&root, &enforced(BINDING));
    let (report, text) = run_exits(&root, 0);
    assert_eq!(violations(&report), Some(Vec::new()), "{report:#}");
    assert!(!text.contains("violations"), "{text}");
}

/// Absent and false are the same, and neither says anything of violations.
#[test]
fn a_binding_that_does_not_opt_in_never_fails_on_a_violation() {
    let tmp = judged_world();
    let root = tmp.path().join("host");
    let absent = run_exits(&root, 0);
    assert_eq!(violations(&absent.0), None, "{:#}", absent.0);
    bind(&root, &format!("fail_on_violated = false\n\n{BINDING}"));
    assert_eq!(run_exits(&root, 0), absent);

    // Another binding's key is its own: this one still passes beside it.
    write(
        &root,
        ".yidam/intersections/strict.toml",
        &enforced(BINDING),
    );
    assert_eq!(run_exits(&root, 0), absent);
    let strict = intersect(&root, &["run", "strict", "--format", "json"]);
    assert_eq!(strict.refuted().json()["intersection"], "strict");
}

/// The host has said it follows the other side, so a preempted violation does not count. The
/// side it follows does.
#[test]
fn a_preempted_violation_does_not_fail_the_run() {
    let tmp = layered_world();
    let root = tmp.path().join("host");
    bind(&root, &enforced(&layered("")));
    let (both, _) = run_exits(&root, 1);
    assert_eq!(violations(&both), appeal_under(&["rules", "more"]));
    bind(&root, &enforced(&layered(PRECEDENCE)));
    let (followed, _) = run_exits(&root, 1);
    assert_eq!(violations(&followed), appeal_under(&["more"]));

    // The layer it follows finds nothing violated, so nothing is left to fail on.
    let module = CERTAINTY.replace("== \"disputed\"", "== \"withdrawn\"");
    let more = tmp.path().join("more");
    write(&more, ".yidam/roles/evidence/certainty.rego", &module);
    let (report, _) = run_exits(&root, 0);
    assert_eq!(violations(&report), Some(Vec::new()), "{report:#}");
    let over = layer_row(&report, "rules", "norm/claims");
    assert_eq!(over["verdicts"][0]["verdict"], "violated", "{over:#}");
}

/// A violation in one layer, and another layer that did not answer. A rule that failed is a
/// verdict (1) and the report holds both. A layer that cannot be read is not (2), and it wins:
/// there is no whole report to give a verdict on.
#[test]
fn a_violation_beside_a_layer_that_could_not_run_exits_with_the_layers_code() {
    let tmp = layered_world();
    let root = tmp.path().join("host");
    let more = tmp.path().join("more");
    bind(&root, &enforced(&layered("")));

    let module = ".yidam/roles/evidence/certainty.rego";
    write(&more, module, "package norm\nviolated := [1]\n");
    let (report, text) = run_exits(&root, 1);
    assert_eq!(violations(&report), appeal_under(&["rules"]), "{report:#}");
    assert_eq!(report["failures"][0]["layer"], "more", "{report:#}");
    assert!(
        text.contains("failures:") && text.contains("violations ("),
        "{text}"
    );

    write(&more, ".yidam/roles/evidence/role.toml", "[norms\n");
    for format in ["text", "json"] {
        let out = intersect(&root, &["run", "evidence", "--format", format]);
        unread(&out);
        assert_eq!(out.stdout, "", "{}", out.said());
    }
}

/// A record says what the rules returned, so a violation is landed and then fails the run.
#[test]
fn a_violation_is_landed_before_it_fails_the_run() {
    let (tmp, root, _) = landable_world();
    let rules = tmp.path().join("rules");
    judged(&rules, "claims", "claim", "certainty.rego", CERTAINTY);
    let appeal =
        "class: filing\nlabel: Appeal\ndescription: An appeal.\nproperties:\n  status: disputed\n";
    write(&root, ".yidam/corpus/filing/appeal.yml", appeal);
    repin(&root, &commit_rules_again(&rules, "revise: judge a claim"));
    bind(&root, &enforced(BINDING));
    commit_host(&root, "revise: fail on a violation");

    let report = land(&root).refuted().json();
    assert_eq!(violations(&report), appeal_under(&["rules"]), "{report:#}");
    assert!(report["landed"]["commit"].is_string(), "{report:#}");
    assert!(record(&root).get("violations").is_none());
    assert_eq!(stale(&root), Vec::<String>::new());
    // Landed again, it commits nothing and still fails.
    let again = land(&root).refuted().json();
    assert_eq!(again["landed"]["commit"], Value::Null, "{again:#}");
}

/// `check` asks whether the binding is sound, and gives the same answer with the key or not.
#[test]
fn check_does_not_read_the_key() {
    let tmp = judged_world();
    let root = tmp.path().join("host");
    let check = || {
        let out = intersect(&root, &["check", "evidence", "--format", "json"]);
        (out.code, out.stdout)
    };
    let before = check();
    bind(&root, &enforced(BINDING));
    assert_eq!(check(), before);
}

/// The key is the binding's, above its tables: written under one, it is refused.
#[test]
fn the_key_is_refused_anywhere_but_the_top_of_a_binding() {
    let out = refused(
        |root, _| bind(root, &format!("{BINDING}fail_on_violated = true\n")),
        "fail_on_violated",
    );
    unread(&out);
}

/// Misspelled, it is refused too, and not read as a binding that did not opt in.
#[test]
fn a_misspelled_key_is_refused() {
    let out = refused(
        |root, _| bind(root, &format!("fail_on_violation = true\n\n{BINDING}")),
        "unknown field `fail_on_violation`",
    );
    unread(&out);
}

/// A key, a table or a word a later release's binding may hold is refused with the release to
/// install, by every command that reads the binding and in either format (#2763). So is a
/// misspelling, which reads the same: the line says "may".
#[test]
fn a_binding_a_later_release_wrote_names_the_release_to_install() {
    let tmp = world();
    let root = tmp.path().join("host");
    for (body, fault) in [
        (
            format!("a_later_key = true\n\n{BINDING}"),
            "unknown field `a_later_key`",
        ),
        (
            format!("{BINDING}\n[a_later_table]\nx = 1\n"),
            "unknown field `a_later_table`",
        ),
        (
            BINDING.replace("\"same\"", "\"a_later_word\""),
            "unknown variant `a_later_word`",
        ),
        (
            format!("fail_on_violation = true\n\n{BINDING}"),
            "unknown field `fail_on_violation`",
        ),
    ] {
        bind(&root, &body);
        for args in RESOLVE {
            names_the_later_release(&root, args, fault);
        }
        names_the_later_release(&root, &["run", "evidence", "--format", "json"], fault);
        names_the_later_release(&root, &["check", "--format", "json"], fault);
    }
}

/// `cluster workflow` reads a binding's seats and evaluates nothing, through a reader of its own
/// (#2763).
#[test]
fn a_cluster_workflow_over_a_later_releases_binding_names_the_release_to_install() {
    let tmp = world();
    let root = tmp.path().join("host");
    write(&root, ".yidam/capabilities.toml", "");
    let argv = [
        &["cluster", "workflow", "--remote", "r", "--image", "i"][..],
        &["--vault-url", "file:///var/yidam/vault"],
    ]
    .concat();
    let collation = "a_later_key = 1\n[template]\ncorpus = \".\"\nrole = \"evidence\"\n";
    for body in [format!("a_later_key = 1\n{BINDING}"), collation.to_string()] {
        bind(&root, &body);
        for (release, named) in [(LATER, true), ("cli/v0.9.0", false)] {
            pin_release(&root, release);
            let out = run(&root, &argv);
            unread(&out);
            let line = format!("which may be why it is refused: install {release}\n");
            assert_eq!(out.stderr.contains(&line), named, "{}", out.said());
            assert!(out.stderr.contains("unknown field `a_later_key`"));
        }
    }
}

/// A fault no release explains keeps the plain error under a newer pin.
#[test]
fn a_binding_refused_for_another_reason_names_no_release() {
    let tmp = world();
    let root = tmp.path().join("host");
    pin_release(&root, LATER);
    for body in [
        "[subject\n".to_string(),
        format!("fail_on_violated = 3\n\n{BINDING}"),
        "[subject]\ncorpus = \".\"\n".to_string(),
    ] {
        bind(&root, &body);
        let out = intersect(&root, &["run", "evidence"]);
        unread(&out);
        assert!(!out.stderr.contains("is pinned to"), "{}", out.said());
    }
}

/// A role's fixture is read as strictly as its `role.toml`, and against the pin of the corpus
/// that holds the role (#2763).
#[test]
fn a_fixture_a_later_release_wrote_names_the_release_to_install() {
    let tmp = world();
    let rules = tmp.path().join("rules");
    write(
        &rules,
        ".yidam/roles/evidence/fixtures/small.toml",
        &format!("a_later_key = 1\n{FIXTURE}"),
    );
    names_the_later_release(&rules, &["check"], "unknown field `a_later_key`");

    // Read as a live path layer, it is the rule corpus's pin that explains it, and not the host's.
    pin_release(&rules, LATER);
    let host = intersect(&tmp.path().join("host"), &["run", "evidence"]);
    unread(&host);
    assert!(
        host.stderr.contains(&format!("install {LATER}")),
        "{}",
        host.said()
    );
}

/// The side the host follows need not decide: preempted by `undetermined`, a violation still
/// does not count.
#[test]
fn a_violation_preempted_by_an_undetermined_verdict_does_not_count() {
    let tmp = layered_world();
    let root = tmp.path().join("host");
    bind(&root, &enforced(&layered(PRECEDENCE)));
    let silent = "package norm\n\nviolated := set()\n\nsatisfied := set()\n";
    let more = tmp.path().join("more");
    write(&more, ".yidam/roles/evidence/certainty.rego", silent);
    let (report, _) = run_exits(&root, 0);
    assert_eq!(violations(&report), Some(Vec::new()), "{report:#}");
    let by = layer_row(&report, "more", "norm/claims");
    assert_eq!(by["verdicts"][0]["verdict"], "undetermined", "{by:#}");
}

// ── a bare layer name pairs norms by name (#2769) ────────────────────────────

/// A module that finds every selected node `word`, one of `satisfied` and `violated`.
fn always(word: &str) -> String {
    let other = ["satisfied", "violated"].into_iter().find(|w| *w != word);
    let other = other.unwrap();
    format!(
        "package norm\n\nimport rego.v1\n\n{other} := set()\n\n\
         {word} contains id if some id in input.selected\n"
    )
}

/// The issue's reproduction, over the shipped examples: `single-owner` finds every asset
/// violated, and an unrelated norm of a second corpus finds each satisfied. A bare entry
/// between the two layers used to drop all of them and exit 0.
#[test]
fn an_unrelated_norm_does_not_preempt_a_violation() {
    let ex = inventory();
    let root = &ex.path();
    let fleet = root.join("../fleet-controls");
    let other = root.join("../other-controls");
    crate::common::copy_tree(&fleet, &other);
    let module = ".yidam/roles/fleet/single-owner.rego";
    write(&fleet, module, &always("violated"));
    write(&other, module, &always("satisfied"));
    let control = other.join(".yidam/corpus/control");
    std::fs::rename(control.join("single-owner.yml"), control.join("tagged.yml")).unwrap();
    let deps = std::fs::read_to_string(root.join(".yidam/tonpa.toml")).unwrap();
    let deps = format!("{deps}\n[dependencies.other-controls]\npath = \"../other-controls\"\n");
    write(root, ".yidam/tonpa.toml", &deps);

    let controls =
        std::fs::read_to_string(root.join(".yidam/intersections/controls.toml")).unwrap();
    let layer = &controls[controls.find("[[layers]]").unwrap()..];
    let second = layer.replace("\"fleet-controls\"", "\"other-controls\"");
    let run = |over: &str, by: &str| {
        let entry = entry(over, by).replace("memo/note", "ruling/site-limit-prevails");
        bind(root, &enforced(&format!("{controls}\n{second}\n{entry}")));
        run_exits(root, 1)
    };

    let (bare, text) = run("fleet-controls", "other-controls");
    let owned = |n: &str| {
        (
            "fleet-controls".into(),
            "control/single-owner".into(),
            n.into(),
        )
    };
    let found = violations(&bare).unwrap();
    assert!(
        found.contains(&owned("compute-instance/api-host")),
        "{text}"
    );
    assert_eq!(found.len(), 4, "{text}");
    assert!(
        !text.contains("preempted by other-controls:control/tagged"),
        "{text}"
    );
    // Naming two norms that agree on nothing but the nodes changes no violation either.
    let ceiling = "control/holding-ceiling";
    let (scoped, _) = run(
        &format!("fleet-controls:{ceiling}"),
        &format!("other-controls:{ceiling}"),
    );
    assert_eq!(violations(&scoped), Some(found));
}

/// [`layered_world`] with `more` calling its norms `rule`, not `norm`: a rule corpus's class is
/// its own word. Every norm keeps its name.
fn reclassed_world() -> tempfile::TempDir {
    let tmp = layered_world();
    let more = tmp.path().join("more/.yidam");
    std::fs::rename(more.join("corpus/norm"), more.join("corpus/rule")).unwrap();
    std::fs::rename(
        more.join("corpus/norm.ont.yml"),
        more.join("corpus/rule.ont.yml"),
    )
    .unwrap();
    let mut files = vec![
        more.join("corpus/rule.ont.yml"),
        more.join("roles/evidence/role.toml"),
    ];
    let norms = std::fs::read_dir(more.join("corpus/rule")).unwrap();
    files.extend(norms.map(|e| e.unwrap().path()));
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        let text = text
            .replace("class: norm", "class: rule")
            .replace("class = \"norm\"", "class = \"rule\"");
        std::fs::write(&file, text).unwrap();
    }
    tmp
}

/// The same norm is the one of the same name, whatever class each corpus files it under.
#[test]
fn a_bare_entry_pairs_norms_by_name_across_classes() {
    let tmp = reclassed_world();
    let root = tmp.path().join("host");
    bind(&root, &enforced(&layered(&entry("rules", "more"))));
    let (report, text) = run_exits(&root, 1);
    let more = ("more".into(), "rule/claims".into(), "filing/appeal".into());
    assert_eq!(violations(&report), Some(vec![more]), "{report:#}");
    assert!(
        text.contains("violated  preempted by more:rule/claims"),
        "{text}"
    );

    // And so a circle on one name is refused across classes too, as RFC-0079 shows it.
    let exception = [
        entry("rules", "more"),
        entry("more:rule/claims", "rules:norm/claims"),
    ];
    bind(&root, &layered(&exception.concat()));
    let out = intersect(&root, &["run", "evidence"]);
    unread(&out);
    assert!(out.stderr.contains("form a circle"), "{}", out.said());
}

/// A norm in a subdirectory of its class, `norm/s/claims`, is paired by all that follows the
/// class, and a circle through it is refused as a flat one is. Loaded, each side would preempt
/// the other, and an opted-in run would pass over both violations.
#[test]
fn a_nested_norm_is_paired_and_its_circle_refused() {
    let tmp = layered_world();
    let root = tmp.path().join("host");
    for layer in ["rules", "more"] {
        let norms = tmp.path().join(layer).join(".yidam/corpus/norm");
        std::fs::create_dir_all(norms.join("s")).unwrap();
        std::fs::rename(norms.join("claims.yml"), norms.join("s/claims.yml")).unwrap();
    }
    for by in ["more", "more:norm/s/claims"] {
        bind(&root, &enforced(&layered(&entry("rules", by))));
        let (report, _) = run_exits(&root, 1);
        let more = (
            "more".into(),
            "norm/s/claims".into(),
            "filing/appeal".into(),
        );
        assert_eq!(violations(&report), Some(vec![more]), "{report:#}");
    }
    for entries in [
        [("rules", "more"), ("more:norm/s/claims", "rules")],
        [("rules", "more"), ("more", "rules:norm/s/claims")],
        [
            ("rules", "more:norm/s/claims"),
            ("more:norm/s/claims", "rules"),
        ],
    ] {
        let circle = entries.map(|(over, by)| entry(over, by)).concat();
        bind(&root, &enforced(&layered(&circle)));
        let out = intersect(&root, &["run", "evidence"]);
        unread(&out);
        assert!(out.stderr.contains("form a circle"), "{}", out.said());
    }
}

/// `disputed` is judged beside `claims` in each layer, and all four find the appeal violated.
/// Each entry is given with the verdicts it leaves to count.
#[test]
fn an_entry_reaches_the_norms_it_pairs_and_no_other() {
    let tmp = layered_world();
    let root = tmp.path().join("host");
    for layer in ["rules", "more"] {
        let selects = r#"claim[certainty = "disputed"]"#;
        let dir = tmp.path().join(layer);
        judged(&dir, "disputed", selects, "certainty.rego", CERTAINTY);
    }
    let all = [
        "rules:claims",
        "rules:disputed",
        "more:claims",
        "more:disputed",
    ];
    for (over, by, preempted) in [
        ("rules", "more", &all[..2]),
        // Mixed: the bare side is the norm the other side names.
        ("rules", "more:norm/claims", &["rules:claims"][..]),
        ("rules:norm/claims", "more", &["rules:claims"]),
        ("more", "rules:norm/disputed", &["more:disputed"]),
        // Scoped on both sides: exactly those two, of one name or not.
        ("rules:norm/claims", "more:norm/claims", &["rules:claims"]),
        ("rules:norm/claims", "more:norm/disputed", &["rules:claims"]),
    ] {
        bind(&root, &enforced(&layered(&entry(over, by))));
        let (report, _) = run_exits(&root, 1);
        let counted = violations(&report).unwrap();
        let mut counted: Vec<String> = counted
            .iter()
            .map(|(layer, norm, _)| format!("{layer}:{}", norm.replace("norm/", "")))
            .collect();
        let mut left: Vec<&str> = all.into_iter().filter(|n| !preempted.contains(n)).collect();
        counted.sort();
        left.sort();
        assert_eq!(counted, left, "{over} over {by}: {report:#}");
        // Each mark names one norm, the paired one.
        let claims = &layer_row(&report, "rules", "norm/claims")["verdicts"][0];
        if let Some(marks) = claims["preempted_by"].as_array() {
            assert_eq!(marks.len(), 1, "{over} over {by}: {report:#}");
        }
    }
}

/// Two layers with no norm name in common: a bare entry between them preempts nothing. The
/// binding still loads, and stderr says the entry does nothing.
#[test]
fn an_entry_that_pairs_no_norm_warns_and_preempts_nothing() {
    let tmp = layered_world();
    let root = tmp.path().join("host");
    let norms = tmp.path().join("more/.yidam/corpus/norm");
    for name in ["claims", "disputed", "settled", "sourced", "witnessed"] {
        let to = norms.join(format!("site-{name}.yml"));
        std::fs::rename(norms.join(format!("{name}.yml")), to).unwrap();
    }
    bind(&root, &enforced(&layered("")));
    let (plain, _) = run_exits(&root, 1);
    let warned = |args: &[&str]| {
        let out = intersect(&root, &[args, &["--format", "json"]].concat());
        assert_eq!(out.code, 1, "{}", out.said());
        (out.json(), out.stderr.matches("preempts nothing").count())
    };
    for (over, by) in [
        ("rules", "more"),
        ("rules", "more:norm/site-claims"),
        ("rules:norm/claims", "more"),
    ] {
        bind(&root, &enforced(&layered(&entry(over, by))));
        assert_eq!(warned(&["run", "evidence"]), (plain.clone(), 1));
        assert_eq!(warned(&["check", "evidence"]).1, 1);
    }

    // Named on each side, the same two norms are paired, and nothing is left to warn of.
    let scoped = entry("rules:norm/claims", "more:norm/site-claims");
    bind(&root, &enforced(&layered(&scoped)));
    let (report, warnings) = warned(&["run", "evidence"]);
    assert_eq!(warnings, 0);
    assert_eq!(violations(&report).unwrap().len(), 1, "{report:#}");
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
pub(crate) const READS_FIRST: &str = r#"package norm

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
    let mut docs = Vec::new();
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
        docs.push(out);
    }
    let tokens = ["roles[].failures[].variation = tokens"];
    crate::common::assert_prints("intersect check", &docs, &tokens);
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

// ── what a rule reads (#2511) ────────────────────────────────────────────────

/// The norm `name` lists `list` as what its rule reads, under a role that names the property.
pub(crate) fn reads(rules: &Path, name: &str, list: &str) {
    let role = rules.join(".yidam/roles/evidence/role.toml");
    let text = std::fs::read_to_string(&role).unwrap();
    if !text.contains("reads = \"reads\"") {
        let declared = "selects = \"selects\"\nreads = \"reads\"\n";
        std::fs::write(&role, text.replace("selects = \"selects\"\n", declared)).unwrap();
    }
    let node = rules.join(format!(".yidam/corpus/norm/{name}.yml"));
    let text = std::fs::read_to_string(&node).unwrap();
    std::fs::write(&node, format!("{text}  reads: {list}\n")).unwrap();
}

/// Bind `memo` as a second kind of claim, with no property bound for it.
fn memos_are_claims(root: &Path) {
    write(
        root,
        ".yidam/corpus/memo.ont.yml",
        "class: memo\nlabel: Memo\ndescription: A memo.\nedges:\n  - relationship: cites\n    target: exhibit\n    direction: out\nedge_policy: exhaustive\n",
    );
    bind(
        root,
        &BINDING.replace("claim = [\"filing\"]", "claim = [\"filing\", \"memo\"]"),
    );
}

/// The gap for `claim.certainty` on `class`.
fn certainty_gap<'a>(report: &'a Value, class: &str) -> &'a Value {
    report["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| {
            g["kind"] == "unbound-term"
                && g["term"] == "claim.certainty"
                && g["subject_class"] == class
        })
        .unwrap_or_else(|| panic!("no gap for {class}: {report:#}"))
}

#[test]
fn a_class_that_leaves_a_listed_property_unbound_is_not_judged() {
    let tmp = judged_world();
    let (root, rules) = (tmp.path().join("host"), tmp.path().join("rules"));
    memos_are_claims(&root);

    // The control: with no list the memo is handed to the rule without its certainty.
    let before = run_json(&root);
    let row = norm_row(&before, "norm/claims");
    assert_eq!(row["alignment"], "aligned", "{before:#}");
    assert!(verdicts(&before, "norm/claims")
        .unwrap()
        .contains(&("memo/note".into(), "undetermined".into())));
    let named = |r: &Value| certainty_gap(r, "memo")["norms"].clone();
    assert_eq!(
        named(&before),
        serde_json::json!(["norm/disputed", "norm/settled"])
    );

    // One name and a list of one say the same thing.
    let mut runs = Vec::new();
    let node = rules.join(".yidam/corpus/norm/claims.yml");
    let unlisted = std::fs::read_to_string(&node).unwrap();
    for list in ["[certainty]", "certainty"] {
        std::fs::write(&node, &unlisted).unwrap();
        reads(&rules, "claims", list);
        let report = run_json(&root);
        let row = norm_row(&report, "norm/claims");
        assert_eq!(row["alignment"], "partial", "{report:#}");
        assert_eq!(row["unasked"], serde_json::json!(["memo"]));
        assert_eq!(
            verdicts(&report, "norm/claims"),
            Some(pairs(&[
                ("filing/appeal", "violated"),
                ("filing/brief", "undetermined"),
                ("filing/motion", "satisfied"),
            ])),
            "{report:#}"
        );
        assert_eq!(
            named(&report),
            serde_json::json!(["norm/claims", "norm/disputed", "norm/settled"])
        );
        runs.push(row.clone());
    }
    assert_eq!(runs[0], runs[1]);
}

/// A binding that leaves the property unbound for every class asks the norm of nothing.
#[test]
fn a_listed_property_no_class_binds_leaves_the_norm_partial_and_empty() {
    let tmp = judged_world();
    let root = tmp.path().join("host");
    reads(&tmp.path().join("rules"), "claims", "[certainty]");
    bind(
        &root,
        &BINDING.replace(
            "[layers.properties.claim.filing]\ncertainty = \"status\"\n\n",
            "",
        ),
    );
    let report = run_json(&root);
    let row = norm_row(&report, "norm/claims");
    assert_eq!(row["alignment"], "partial", "{report:#}");
    assert_eq!(row["unasked"], serde_json::json!(["filing"]));
    assert_eq!(row["applies_to"], serde_json::json!([]));
    assert!(report["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .any(|g| g["kind"] == "empty-norm" && g["norms"] == serde_json::json!(["norm/claims"])));
}

/// A name the role does not declare on the class the norm selects is refused as the same
/// mistake in a `selects` is: a failure in `check` of the role and in `run` of a binding.
#[test]
fn a_listed_property_the_role_does_not_declare_is_a_failure() {
    for (selects, list, class) in [
        ("claim", "[certainty, colour]", "claim"),
        // Declared on `claim`, and the norm selects a `source`.
        ("claim -rests-on-> source", "[certainty]", "source"),
    ] {
        let tmp = judged_world();
        let rules = tmp.path().join("rules");
        judged(&rules, "claims", selects, "certainty.rego", CERTAINTY);
        reads(&rules, "claims", list);
        let checked = intersect(&rules, &["check", "--format", "json"])
            .failed()
            .json();
        let ran = intersect(
            &tmp.path().join("host"),
            &["run", "evidence", "--format", "json"],
        )
        .failed()
        .json();
        for failures in [&checked["roles"][0]["failures"], &ran["failures"]] {
            let failures = failures.as_array().unwrap();
            assert_eq!(failures.len(), 1, "{failures:#?}");
            assert_eq!(failures[0]["norm"], "norm/claims");
            assert_eq!(failures[0]["code"], "undeclared-property");
            let said = failures[0]["message"].as_str().unwrap();
            assert!(said.contains(&format!("on `{class}`")), "{said}");
        }
    }
}

#[test]
fn a_list_that_cannot_be_read_or_has_no_rule_is_a_load_error() {
    for (name, list, needle) in [
        ("claims", "3", "not a property's name or a list of them"),
        ("claims", "[certainty, 3]", "not a property's name"),
        ("claims", "{certainty: true}", "not a property's name"),
        ("settled", "[certainty]", "names no rule"),
    ] {
        let tmp = judged_world();
        reads(&tmp.path().join("rules"), name, list);
        let out = intersect(&tmp.path().join("host"), &["run", "evidence"]);
        out.failed();
        assert!(
            out.stderr.contains(needle) && out.stderr.contains(&format!("norm/{name}")),
            "{list}: {}",
            out.stderr
        );
    }
}

/// A measure is held to the same list, in every build: what it is asked of does not depend on
/// whether this binary can run it.
#[test]
fn a_class_that_leaves_a_listed_property_unbound_is_not_measured() {
    let tmp = measured_world();
    let root = tmp.path().join("host");
    memos_are_claims(&root);
    let before = run_json(&root);
    let applies = |r: &Value| norm_row(r, "norm/claims")["applies_to"].clone();
    assert_eq!(
        applies(&before),
        serde_json::json!(["filing/brief", "filing/motion", "memo/note"])
    );
    reads(&tmp.path().join("rules"), "claims", "[certainty]");
    let report = run_json(&root);
    let row = norm_row(&report, "norm/claims");
    assert_eq!(row["alignment"], "partial", "{report:#}");
    assert_eq!(row["unasked"], serde_json::json!(["memo"]));
    assert_eq!(
        applies(&report),
        serde_json::json!(["filing/brief", "filing/motion"])
    );
    #[cfg(feature = "calculators-gluon")]
    {
        let nodes: Vec<&str> = row["quantities"]
            .as_array()
            .unwrap()
            .iter()
            .map(|q| q["node"].as_str().unwrap())
            .collect();
        assert_eq!(nodes, ["filing/brief", "filing/motion"], "{report:#}");
        assert_eq!(row["summary"][0]["value"], 2, "{report:#}");
    }
}

// ── measures (RFC-0079 Phase 4) ──────────────────────────────────────────────

/// For each selected claim, how many sources it rests on; and how many claims there were.
///
/// Line 1 and the indentation are the typed arm's own rule (`gluon_arm::prelude`).
pub(crate) const SUPPORT: &str = r#"\corpus ->
    let same : String -> String -> Bool = \a b -> a == b

    let selected : String -> Bool = \id ->
        foldable.foldl (\acc row -> if same row.node id then True else acc) False corpus.signals

    let sources node =
        foldable.foldl
            (\n link -> if same link.relationship "rests-on" then n + 1 else n)
            0
            node.links

    let rows =
        foldable.foldl
            (\acc node ->
                if selected node.id then
                    array.append
                        acc
                        [{ node = node.id,
                           values = [{ name = "sources", value = Int (sources node) }] }]
                else acc)
            []
            corpus.nodes

    { signals = rows, summary = [{ name = "claims", value = Int (array.len rows) }] }
"#;

/// The role reads a `measures` property, and the norm `name` names `file` beside `role.toml`.
pub(crate) fn measured(rules: &Path, name: &str, selects: &str, file: &str, script: &str) {
    write(
        rules,
        ".yidam/corpus/norm.ont.yml",
        "class: norm\nlabel: Norm\ndescription: A rule.\nproperties:\n  - name: selects\n    type: string\n    required: true\n  - name: measures\n    type: string\nedge_policy: exhaustive\n",
    );
    write(
        rules,
        ".yidam/roles/evidence/role.toml",
        &ROLE.replace(
            "selects = \"selects\"\n",
            "selects = \"selects\"\nmeasures = \"measures\"\n",
        ),
    );
    write(
        rules,
        &format!(".yidam/corpus/norm/{name}.yml"),
        &format!(
            "class: norm\nlabel: {name}\ndescription: {name}\nproperties:\n  selects: '{selects}'\n  measures: {file}\n"
        ),
    );
    write(rules, &format!(".yidam/roles/evidence/{file}"), script);
}

/// The world, with `claims` measured by [`SUPPORT`].
fn measured_world() -> tempfile::TempDir {
    let tmp = world();
    measured(
        &tmp.path().join("rules"),
        "claims",
        "claim",
        "support.glu",
        SUPPORT,
    );
    tmp
}

/// [`landable_world`], with `claims` measured by [`SUPPORT`] at the pin.
fn landable_measured_world() -> (tempfile::TempDir, std::path::PathBuf) {
    let (tmp, root, _) = landable_world();
    let rules = tmp.path().join("rules");
    measured(&rules, "claims", "claim", "support.glu", SUPPORT);
    let sha = commit_rules_again(&rules, "revise: claims are measured");
    repin(&root, &sha);
    commit_host(&root, "revise: repin rules");
    (tmp, root)
}

/// A build without the typed arm reports the row without the quantities its role says to
/// measure. A record of that row would be held to files it did not evaluate, so none lands.
#[cfg(not(feature = "calculators-gluon"))]
#[test]
fn land_refuses_a_run_whose_measure_this_build_declined() {
    let (_tmp, root) = landable_measured_world();
    let before = head(&root);
    let out = land(&root);
    out.failed();
    assert!(
        out.stderr
            .contains("declined the measure of 1 norm(s) (norm/claims)"),
        "{}",
        out.stderr
    );
    assert_eq!(head(&root), before);
    assert!(!root.join(RECORD).exists());
}

/// A measured row rests on its script as it rests on its node: the record names the `.glu`
/// file with the role, and `derive check` holds the row to it.
#[cfg(feature = "calculators-gluon")]
#[test]
fn a_measured_row_lands_resting_on_its_script() {
    let (_tmp, root) = landable_measured_world();
    land(&root).ok();
    let record = record(&root);
    let row = record["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["norm"] == "norm/claims")
        .unwrap_or_else(|| panic!("{record:#}"));
    assert!(row.get("quantities").is_some(), "{row:#}");
    let files: Vec<&str> = row["rests_on"][1]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert!(
        files.contains(&".yidam/roles/evidence/support.glu"),
        "{files:?}"
    );
    assert_eq!(stale(&root), Vec::<String>::new());
}

/// One norm's row of a run.
fn norm_row<'a>(report: &'a Value, norm: &str) -> &'a Value {
    report["norms"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["norm"] == norm)
        .unwrap_or_else(|| panic!("no row for {norm}: {report:#}"))
}

/// One norm's row of a role's check.
fn role_norm<'a>(out: &'a Value, norm: &str) -> &'a Value {
    out["roles"][0]["norms"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["norm"] == norm)
        .unwrap_or_else(|| panic!("no row for {norm}: {out:#}"))
}

/// Collapse what only one build writes about a measure into one marker, so that a report reads
/// the same from a build that evaluated the script and from one that declined it.
fn redact_measure(v: &mut Value) -> bool {
    match v {
        Value::Array(items) => items
            .iter_mut()
            .fold(false, |any, i| redact_measure(i) || any),
        Value::Object(map) => {
            let mut any = false;
            for key in ["quantities", "summary", "declined"] {
                any |= map.remove(key).is_some();
            }
            if any {
                map.insert("measure".to_string(), Value::String("<MEASURE>".into()));
            }
            map.values_mut()
                .fold(any, |any, i| redact_measure(i) || any)
        }
        _ => false,
    }
}

/// A report as its golden holds it: the measure redacted and the world's own directory named.
#[track_caller]
fn golden(name: &str, mut report: Value, world: &Path) {
    assert!(
        redact_measure(&mut report),
        "the measure redaction matched nothing, so `{name}` holds no measure:\n{report:#}"
    );
    // The build's own header is not what these goldens are about, and its feature list is
    // the one line that must differ between the two builds held to them.
    report["yidam"] = serde_json::json!({
        "version": "<VERSION>",
        "commit": "<COMMIT>",
        "features": ["<FEATURES>"],
    });
    let text = serde_json::to_string_pretty(&report).unwrap() + "\n";
    let canon = world.canonicalize().unwrap();
    let text = text
        .replace(&canon.display().to_string(), "<WORLD>")
        .replace(&world.display().to_string(), "<WORLD>");
    crate::common::golden::assert(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/goldens/intersect")
            .join(name),
        &text,
    );
}

/// The same bytes from a build that evaluates the script and from one that declines it: the
/// goldens are recorded once and both builds are held to them.
#[test]
fn a_measured_report_is_the_same_in_every_build_once_the_measure_is_redacted() {
    let tmp = measured_world();
    golden("run.json", run_json(&tmp.path().join("host")), tmp.path());
    golden(
        "check.json",
        intersect(&tmp.path().join("rules"), &["check", "--format", "json"])
            .ok()
            .json(),
        tmp.path(),
    );
}

#[test]
fn the_report_records_the_hash_of_a_measures_script_in_every_build() {
    let tmp = measured_world();
    let report = run_json(&tmp.path().join("host"));
    let rel = ".yidam/roles/evidence/support.glu";
    let want = {
        use sha2::Digest as _;
        hex::encode(sha2::Sha256::digest(SUPPORT.as_bytes()))
    };
    let files = report["layers"][0]["files"].as_array().unwrap();
    let row = files
        .iter()
        .find(|f| f["path"] == rel)
        .unwrap_or_else(|| panic!("no row for {rel}: {files:#?}"));
    assert_eq!(row["sha256"], want.as_str());
}

#[test]
fn a_measure_that_is_not_a_bare_glu_name_is_refused() {
    for (file, needle) in [
        ("support.rego", "`.glu` script beside role.toml"),
        ("../support.glu", "not a path"),
    ] {
        let tmp = measured_world();
        let rules = tmp.path().join("rules");
        let path = rules.join(".yidam/corpus/norm/claims.yml");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, text.replace("support.glu", file)).unwrap();
        let said = intersect(&rules, &["check"]).failed().said();
        assert!(said.contains(needle), "{file}: {said}");
    }
}

#[test]
fn a_measure_whose_script_does_not_exist_is_refused_in_every_build() {
    let tmp = measured_world();
    let rules = tmp.path().join("rules");
    std::fs::remove_file(rules.join(".yidam/roles/evidence/support.glu")).unwrap();
    let said = intersect(&rules, &["check"]).failed().said();
    assert!(
        said.contains(".yidam/roles/evidence/support.glu does not exist"),
        "{said}"
    );
}

/// A build without the typed arm says so and fails nothing: the role is correct, and this
/// binary is not the one that evaluates it.
#[cfg(not(feature = "calculators-gluon"))]
#[test]
fn run_declines_a_measure_this_build_cannot_evaluate() {
    let tmp = measured_world();
    let root = tmp.path().join("host");
    let report = run_json(&root);
    let row = norm_row(&report, "norm/claims");
    let why = row["declined"]
        .as_str()
        .unwrap_or_else(|| panic!("{report:#}"));
    assert!(why.contains("calculators-gluon"), "{why}");
    assert!(row.get("quantities").is_none(), "{report:#}");
    assert!(row.get("summary").is_none(), "{report:#}");
    assert!(
        report["failures"].as_array().unwrap().is_empty(),
        "{report:#}"
    );
    // A norm that names no measure declines nothing.
    assert!(norm_row(&report, "norm/settled").get("declined").is_none());

    let said = intersect(&root, &["run", "evidence"]).ok().said();
    let line = said
        .lines()
        .find(|l| l.trim_start().starts_with("measures declined: "))
        .unwrap_or_else(|| panic!("no declined line:\n{said}"));
    assert!(line.contains("calculators-gluon"), "{line}");
}

#[cfg(not(feature = "calculators-gluon"))]
#[test]
fn check_prints_a_declined_measure_on_its_own_line_and_passes() {
    let tmp = measured_world();
    let rules = tmp.path().join("rules");
    let out = intersect(&rules, &["check", "--format", "json"])
        .ok()
        .json();
    let fixture = &role_norm(&out, "norm/claims")["fixtures"][0];
    assert!(
        fixture["declined"]
            .as_str()
            .unwrap()
            .contains("calculators-gluon"),
        "{out:#}"
    );
    assert!(fixture.get("quantities").is_none(), "{out:#}");
    assert!(out["roles"][0]["failures"].as_array().unwrap().is_empty());

    let said = intersect(&rules, &["check"]).ok().said();
    let lines: Vec<&str> = said
        .lines()
        .filter(|l| l.trim_start().starts_with("measures declined: "))
        .collect();
    assert_eq!(lines.len(), 1, "{said}");
    assert!(lines[0].contains("calculators-gluon"), "{said}");
}

/// A planted measure that fails the law in a full build is declined here like any other: this
/// build does not run it, so it cannot say what it would have answered.
#[cfg(not(feature = "calculators-gluon"))]
#[test]
fn a_script_this_build_cannot_evaluate_is_not_judged_by_it() {
    let tmp = world();
    let rules = tmp.path().join("rules");
    measured(&rules, "claims", "claim", "planted.glu", "\\corpus -> 1\n");
    intersect(&rules, &["check"]).ok();
}

#[cfg(feature = "calculators-gluon")]
mod typed {
    use super::*;

    /// `(node, name, value)` for one row's quantities.
    fn quantities(row: &Value) -> Option<Vec<(String, String, Value)>> {
        row.get("quantities").map(|q| {
            q.as_array()
                .unwrap()
                .iter()
                .map(|r| {
                    (
                        r["node"].as_str().unwrap().to_string(),
                        r["name"].as_str().unwrap().to_string(),
                        r["value"].clone(),
                    )
                })
                .collect()
        })
    }

    fn q(node: &str, name: &str, value: impl Into<Value>) -> (String, String, Value) {
        (node.to_string(), name.to_string(), value.into())
    }

    #[test]
    fn run_writes_a_quantity_for_what_a_measure_says() {
        let tmp = measured_world();
        let root = tmp.path().join("host");
        let report = run_json(&root);
        let row = norm_row(&report, "norm/claims");
        assert_eq!(
            quantities(row),
            Some(vec![
                q("filing/brief", "sources", 0),
                q("filing/motion", "sources", 1),
            ]),
            "{report:#}"
        );
        assert_eq!(
            row["summary"],
            serde_json::json!([{"name": "claims", "value": 2}]),
            "{report:#}"
        );
        assert!(row.get("declined").is_none(), "{report:#}");
        // A norm with no `measures` script gives no quantities at all, not an empty list.
        assert_eq!(quantities(norm_row(&report, "norm/settled")), None);
        assert!(
            report["failures"].as_array().unwrap().is_empty(),
            "{report:#}"
        );

        let said = intersect(&root, &["run", "evidence"]).ok().said();
        assert!(said.contains("filing/motion  sources=1"), "{said}");
        assert!(said.contains("summary: claims=2"), "{said}");
        assert!(!said.contains("measures declined"), "{said}");
    }

    #[test]
    fn check_writes_the_fixtures_quantities() {
        let tmp = measured_world();
        let rules = tmp.path().join("rules");
        let out = intersect(&rules, &["check", "--format", "json"])
            .ok()
            .json();
        let fixture = &role_norm(&out, "norm/claims")["fixtures"][0];
        assert_eq!(
            quantities(fixture),
            Some(vec![q("claim/a", "sources", 1)]),
            "{out:#}"
        );
        assert!(fixture.get("declined").is_none(), "{out:#}");
        let said = intersect(&rules, &["check"]).ok().said();
        assert!(said.contains("claim/a  sources=1"), "{said}");
    }

    /// `run` on a world whose `claims` is measured by `script`: the one failure, and the report.
    #[track_caller]
    fn script_failure(script: &str) -> (Value, Value) {
        let tmp = world();
        measured(
            &tmp.path().join("rules"),
            "claims",
            "claim",
            "planted.glu",
            script,
        );
        let report = intersect(
            &tmp.path().join("host"),
            &["run", "evidence", "--format", "json"],
        )
        .failed()
        .json();
        let row = norm_row(&report, "norm/claims");
        assert_eq!(quantities(row), None, "{report:#}");
        assert!(row.get("summary").is_none(), "{report:#}");
        let failures = report["failures"].as_array().unwrap();
        assert_eq!(failures.len(), 1, "{report:#}");
        assert_eq!(failures[0]["norm"], "norm/claims");
        assert_eq!(
            failures[0]["query"], ".yidam/roles/evidence/planted.glu",
            "{report:#}"
        );
        (failures[0].clone(), report)
    }

    /// A script whose rows are `rows`, an expression over `node`, for every selected node.
    fn per_selected(rows: &str) -> String {
        format!(
            r#"\corpus ->
    let same : String -> String -> Bool = \a b -> a == b

    let selected : String -> Bool = \id ->
        foldable.foldl (\acc row -> if same row.node id then True else acc) False corpus.signals

    let rows =
        foldable.foldl
            (\acc node ->
                if selected node.id then
                    array.append
                        acc
                        {rows}
                else acc)
            []
            corpus.nodes

    {{ signals = rows, summary = [] }}
"#
        )
    }

    #[test]
    fn a_row_keyed_by_a_token_outside_the_selection_is_a_rule_failure() {
        let (f, _) = script_failure(
            "\\corpus ->\n    { signals = [{ node = \"0000000000000000\", values = [{ name = \"n\", value = Int 1 }] }],\n      summary = [] }\n",
        );
        assert_eq!(f["code"], "token-outside-selection", "{f:#}");
        assert!(
            f["message"].as_str().unwrap().contains("0000000000000000"),
            "{f:#}"
        );
    }

    /// A node the norm did not select is in the reduct, and a row on it is refused all the
    /// same: `sourced` reaches the exhibit, and `claims` did not select it.
    #[test]
    fn a_row_on_a_node_the_norm_only_reached_is_a_rule_failure() {
        let (f, _) = script_failure(
            "\\corpus ->\n    { signals =\n        array.functor.map\n            (\\node -> { node = node.id, values = [{ name = \"n\", value = Int 1 }] })\n            corpus.nodes,\n      summary = [] }\n",
        );
        assert_eq!(f["code"], "token-outside-selection", "{f:#}");
    }

    #[test]
    fn a_row_that_cannot_be_read_is_a_rule_failure() {
        for (rows, needle) in [
            (
                r#"[{ node = node.id, values = [{ name = "n", value = Int 1 }] }, { node = node.id, values = [] }]"#,
                "two rows",
            ),
            (
                r#"[{ node = node.id, values = [{ name = "n", value = Int 1 }, { name = "n", value = Int 2 }] }]"#,
                "said twice",
            ),
            (
                r#"[{ node = node.id, values = [{ name = "", value = Int 1 }] }]"#,
                "no name",
            ),
            (
                r#"[{ node = node.id, values = [{ name = "n", value = Empty }] }]"#,
                "empty",
            ),
        ] {
            let (f, _) = script_failure(&per_selected(rows));
            assert_eq!(f["code"], "malformed-row", "{rows}: {f:#}");
            assert!(
                f["message"].as_str().unwrap().contains(needle),
                "{rows}: {f:#}"
            );
        }
    }

    #[test]
    fn a_script_that_does_not_typecheck_is_a_rule_failure() {
        let (f, _) = script_failure("\\corpus -> 1\n");
        assert_eq!(f["code"], "evaluation-failed", "{f:#}");
    }

    /// A text that is a token names a node, and the report writes the node.
    #[test]
    fn a_quantity_that_names_a_node_is_written_as_its_id() {
        let tmp = world();
        measured(
            &tmp.path().join("rules"),
            "claims",
            "claim",
            "itself.glu",
            &per_selected(
                r#"[{ node = node.id, values = [{ name = "itself", value = Text node.id }] }]"#,
            ),
        );
        let report = run_json(&tmp.path().join("host"));
        assert_eq!(
            quantities(norm_row(&report, "norm/claims")),
            Some(vec![
                q("filing/brief", "itself", "filing/brief"),
                q("filing/motion", "itself", "filing/motion"),
            ]),
            "{report:#}"
        );
    }

    /// Reads position: says of each selected node whether it was the first one handed over.
    fn reads_first() -> String {
        r#"\corpus ->
    let same : String -> String -> Bool = \a b -> a == b

    let selected : String -> Bool = \id ->
        foldable.foldl (\acc row -> if same row.node id then True else acc) False corpus.signals

    let first =
        foldable.foldl
            (\acc node -> if acc.seen then acc else { seen = True, id = node.id })
            { seen = False, id = "" }
            corpus.nodes

    { signals =
        foldable.foldl
            (\acc node ->
                if selected node.id then
                    array.append
                        acc
                        [{ node = node.id,
                            values = [{ name = "first", value = Flag (same node.id first.id) }] }]
                else acc)
            []
            corpus.nodes,
      summary = [] }
"#
        .to_string()
    }

    /// The planted measure: it reads how the subject was encoded, and `check` must catch it.
    #[test]
    fn check_fails_a_planted_measure_that_reads_the_first_node() {
        let tmp = world();
        let rules = tmp.path().join("rules");
        measured(&rules, "claims", "claim", "planted.glu", &reads_first());
        write(
            &rules,
            ".yidam/roles/evidence/fixtures/many.toml",
            &many_claims(),
        );
        let out = intersect(&rules, &["check", "--format", "json"])
            .failed()
            .json();
        let failures = out["roles"][0]["failures"].as_array().unwrap();
        assert_eq!(
            failures.len(),
            1,
            "the planted measure passed check:\n{out:#}"
        );
        let f = &failures[0];
        assert_eq!(f["code"], "intersection-not-equivariant", "{f:#}");
        assert_eq!(f["query"], ".yidam/roles/evidence/planted.glu", "{f:#}");
        assert!(
            ["tokens", "order"].contains(&f["variation"].as_str().unwrap()),
            "{f:#}"
        );
        assert!(f["row"].as_str().unwrap().starts_with("claim/"), "{f:#}");
        assert!(f["fixture"].is_string(), "{f:#}");
        // Every fixture or none: no fixture carries a quantity of a measure that failed on one.
        for fixture in role_norm(&out, "norm/claims")["fixtures"]
            .as_array()
            .unwrap()
        {
            assert!(fixture.get("quantities").is_none(), "{out:#}");
        }
    }

    #[test]
    fn run_withholds_the_quantities_of_a_measure_that_fails_the_law() {
        let (f, _) = script_failure(&reads_first());
        assert_eq!(f["code"], "intersection-not-equivariant", "{f:#}");
        assert_eq!(f["layer"], "rules", "{f:#}");
        assert!(f["variation"].is_string(), "{f:#}");
        assert!(f["row"].as_str().unwrap().starts_with("filing/"), "{f:#}");
    }

    /// A summary that reads the encoding differs in no node's row, and is caught all the same.
    #[test]
    fn a_summary_that_reads_the_encoding_fails_the_law() {
        let (f, _) = script_failure(
            r#"\corpus ->
    let first =
        foldable.foldl
            (\acc node -> if acc.seen then acc else { seen = True, id = node.id })
            { seen = False, id = "" }
            corpus.nodes

    { signals = [], summary = [{ name = "first", value = Text first.id }] }
"#,
        );
        assert_eq!(f["code"], "intersection-not-equivariant", "{f:#}");
        assert_eq!(f["row"], "summary", "{f:#}");
    }

    /// A judge and a measure on one norm answer side by side, and one failing withholds only
    /// its own rows.
    #[test]
    fn a_norm_may_be_judged_and_measured() {
        let tmp = judged_world();
        let rules = tmp.path().join("rules");
        let role = rules.join(".yidam/roles/evidence/role.toml");
        let text = std::fs::read_to_string(&role).unwrap();
        std::fs::write(
            &role,
            text.replace(
                "judges = \"judges\"\n",
                "judges = \"judges\"\nmeasures = \"measures\"\n",
            ),
        )
        .unwrap();
        let ont = rules.join(".yidam/corpus/norm.ont.yml");
        let text = std::fs::read_to_string(&ont).unwrap();
        std::fs::write(
            &ont,
            text.replace(
                "  - name: judges\n    type: string\n",
                "  - name: judges\n    type: string\n  - name: measures\n    type: string\n",
            ),
        )
        .unwrap();
        let node = rules.join(".yidam/corpus/norm/claims.yml");
        let text = std::fs::read_to_string(&node).unwrap();
        std::fs::write(&node, format!("{text}  measures: support.glu\n")).unwrap();
        write(&rules, ".yidam/roles/evidence/support.glu", SUPPORT);

        let root = tmp.path().join("host");
        let report = run_json(&root);
        let row = norm_row(&report, "norm/claims");
        assert_eq!(row["verdicts"].as_array().unwrap().len(), 3, "{report:#}");
        assert_eq!(row["quantities"].as_array().unwrap().len(), 3, "{report:#}");
        let said = intersect(&root, &["run", "evidence"]).ok().said();
        assert!(
            said.contains("filing/motion  satisfied  sources=1"),
            "{said}"
        );

        write(
            &rules,
            ".yidam/roles/evidence/support.glu",
            "\\corpus -> 1\n",
        );
        let report = intersect(&root, &["run", "evidence", "--format", "json"])
            .failed()
            .json();
        let row = norm_row(&report, "norm/claims");
        assert_eq!(row["verdicts"].as_array().unwrap().len(), 3, "{report:#}");
        assert!(row.get("quantities").is_none(), "{report:#}");
    }

    /// Renaming a subject class, and the binding to match, changes no quantity but the node ids.
    #[test]
    fn renaming_a_subject_class_and_its_binding_changes_no_quantity() {
        let tmp = measured_world();
        let root = tmp.path().join("host");
        let before = run_json(&root);
        let before_row = norm_row(&before, "norm/claims");
        let want: Vec<_> = quantities(before_row)
            .unwrap()
            .into_iter()
            .map(|(node, name, v)| (node.replace("filing/", "pleading/"), name, v))
            .collect();
        let corpus = root.join(".yidam/corpus");
        std::fs::remove_file(corpus.join("filing.ont.yml")).unwrap();
        std::fs::rename(corpus.join("filing"), corpus.join("pleading")).unwrap();
        host_class_renamed(&root);
        let after = run_json(&root);
        let after_row = norm_row(&after, "norm/claims");
        assert_eq!(quantities(after_row).unwrap(), want, "{after:#}");
        assert_eq!(after_row["summary"], before_row["summary"], "{after:#}");
    }

    /// The redaction the goldens rest on fires on what this build writes, and takes all of it.
    #[test]
    fn the_measure_redaction_takes_every_field_a_full_build_writes() {
        let tmp = measured_world();
        let mut report = run_json(&tmp.path().join("host"));
        assert!(norm_row(&report, "norm/claims").get("quantities").is_some());
        assert!(redact_measure(&mut report));
        let row = norm_row(&report, "norm/claims");
        assert_eq!(row["measure"], "<MEASURE>", "{report:#}");
        for key in ["quantities", "summary", "declined"] {
            assert!(row.get(key).is_none(), "{report:#}");
        }
        assert!(norm_row(&report, "norm/settled").get("measure").is_none());
    }
}

// ── parameters (RFC-0087 Phase 2) ────────────────────────────────────────────

/// For each selected claim that is passed a `ceiling`: the ceiling less the sources it rests
/// on, and how many signals its row carried. A claim passed no ceiling gets no row.
const HEADROOM: &str = r#"\corpus ->
    let same : String -> String -> Bool = \a b -> a == b

    let ceiling : String -> { seen : Bool, n : Int } = \id ->
        foldable.foldl
            (\acc row ->
                if same row.node id then
                    foldable.foldl
                        (\held v ->
                            if same v.name "ceiling" then
                                match v.value with
                                | Int c -> { seen = True, n = c }
                                | _ -> held
                            else held)
                        acc
                        row.values
                else acc)
            { seen = False, n = 0 }
            corpus.signals

    let passed : String -> Int = \id ->
        foldable.foldl
            (\acc row -> if same row.node id then array.len row.values else acc)
            0
            corpus.signals

    let sources node =
        foldable.foldl
            (\k link -> if same link.relationship "rests-on" then k + 1 else k)
            0
            node.links

    let rows =
        foldable.foldl
            (\acc node ->
                let c = ceiling node.id
                if c.seen then
                    array.append
                        acc
                        [{ node = node.id,
                           values = [{ name = "headroom", value = Int (c.n - sources node) },
                                     { name = "signals", value = Int (passed node.id) }] }]
                else acc)
            []
            corpus.nodes

    { signals = rows, summary = [] }
"#;

/// The scratch pair: the role declares `ceiling` under `[norms.parameters]`, and `norm/claims`,
/// measured by `script`, holds `ceiling: <ceiling>` beside a `bonus` the role does not declare.
pub(crate) fn parametered(rules: &Path, ceiling: &str, script: &str) {
    measured(rules, "claims", "claim", "headroom.glu", script);
    write(
        rules,
        ".yidam/corpus/norm.ont.yml",
        "class: norm\nlabel: Norm\ndescription: A rule.\nproperties:\n  - name: selects\n    type: string\n    required: true\n  - name: measures\n    type: string\n  - name: ceiling\n    type: number\n  - name: bonus\n    type: number\nedge_policy: exhaustive\n",
    );
    let role = rules.join(".yidam/roles/evidence/role.toml");
    let text = std::fs::read_to_string(&role).unwrap();
    std::fs::write(
        &role,
        format!(
            "{text}\n[norms.parameters.ceiling]\ntype = \"number\"\ndescription = \"The most sources a claim may rest on. A count.\"\n"
        ),
    )
    .unwrap();
    let node = rules.join(".yidam/corpus/norm/claims.yml");
    let text = std::fs::read_to_string(&node).unwrap();
    std::fs::write(&node, format!("{text}  ceiling: {ceiling}\n  bonus: 100\n")).unwrap();
}

/// [`world`], with `norm/claims` holding `ceiling: 5`, measured by [`HEADROOM`].
fn parametered_world() -> tempfile::TempDir {
    let tmp = world();
    parametered(&tmp.path().join("rules"), "5", HEADROOM);
    tmp
}

/// Set `norm/claims`'s ceiling to `value`, and nothing else.
fn set_ceiling(rules: &Path, from: &str, to: &str) {
    let node = rules.join(".yidam/corpus/norm/claims.yml");
    let text = std::fs::read_to_string(&node).unwrap();
    std::fs::write(
        &node,
        text.replace(&format!("ceiling: {from}\n"), &format!("ceiling: {to}\n")),
    )
    .unwrap();
}

/// What a role check or a run says when the pair is mutated: the one load error.
#[track_caller]
fn parameter_refused(mutate: impl Fn(&Path), needles: &[&str]) {
    let tmp = parametered_world();
    let rules = tmp.path().join("rules");
    mutate(&rules);
    for dir in [rules.clone(), tmp.path().join("host")] {
        let args: &[&str] = match dir == rules {
            true => &["check"],
            false => &["run", "evidence"],
        };
        let said = intersect(&dir, args).failed().said();
        for needle in needles {
            assert!(said.contains(needle), "{args:?} lacks {needle:?}:\n{said}");
        }
    }
}

/// The three load errors, each naming what is wrong, in every build: a light build reads the
/// declaration and each value though it runs no script.
#[test]
fn a_parameter_of_another_type_or_value_or_named_selected_is_a_load_error() {
    parameter_refused(
        |rules| {
            let role = rules.join(".yidam/roles/evidence/role.toml");
            let text = std::fs::read_to_string(&role).unwrap();
            std::fs::write(
                &role,
                text.replace(
                    "type = \"number\"\ndescription = \"The most",
                    "type = \"string\"\ndescription = \"The most",
                ),
            )
            .unwrap();
        },
        &["parameter `ceiling`", "of type `string`", "numbers only"],
    );
    parameter_refused(
        |rules| set_ceiling(rules, "5", "'five'"),
        &["norm `norm/claims`", "`ceiling` that is not a number"],
    );
    parameter_refused(
        |rules| set_ceiling(rules, "5", "[5]"),
        &["norm `norm/claims`", "`ceiling` that is not a number"],
    );
    parameter_refused(
        |rules| {
            let role = rules.join(".yidam/roles/evidence/role.toml");
            let text = std::fs::read_to_string(&role).unwrap();
            std::fs::write(
                &role,
                format!("{text}\n[norms.parameters.selected]\ntype = \"number\"\n"),
            )
            .unwrap();
        },
        &["parameter `selected`", "selection already arrives as"],
    );
}

/// The `evidence` role with its relationship named `witness`, as its unbound class is (#2829).
pub(crate) fn share_a_name(rules: &Path) {
    for file in [
        ".yidam/roles/evidence/role.toml",
        ".yidam/roles/evidence/fixtures/small.toml",
        ".yidam/corpus/norm/sourced.yml",
    ] {
        let text = std::fs::read_to_string(rules.join(file)).unwrap();
        assert!(text.contains("rests-on"), "{file}");
        write(rules, file, &text.replace("rests-on", "witness"));
    }
}

/// [`BINDING`] over the role [`share_a_name`] leaves, with its class `witness`, its relationship
/// `witness`, both or neither bound.
pub(crate) fn bind_witness(root: &Path, class: bool, relationship: bool) {
    let mut text = BINDING.replace("rests-on", "witness");
    if !relationship {
        text.truncate(text.find("[layers.relationships.witness]").unwrap());
    }
    if class {
        text = text.replace(
            "source = [\"exhibit\"]\n",
            "source = [\"exhibit\"]\nwitness = [\"memo\"]\n",
        );
    }
    write(root, ".yidam/intersections/evidence.toml", &text);
}

/// A role that gives a class and a relationship one name is read where a binding binds either,
/// and refused where it binds neither: a gap names a term by its name alone, so only then would
/// two gaps read the same (#2829).
#[test]
fn a_name_that_is_a_class_and_a_relationship_is_refused_only_with_both_unbound() {
    let tmp = world();
    let (rules, root) = (tmp.path().join("rules"), tmp.path().join("host"));
    share_a_name(&rules);
    // The role alone has no binding to leave anything unbound.
    intersect(&rules, &["check"]).ok();

    let unbound = || -> Vec<(String, Value)> {
        run_json(&root)["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g["kind"] == "unbound-term")
            .map(|g| (g["term"].as_str().unwrap().to_string(), g["norms"].clone()))
            .collect()
    };
    let one = |norm: &str| vec![("witness".to_string(), serde_json::json!([norm]))];
    // The text of `run` and of `check` says which of the two is unbound.
    let says = |which: &str, norm: &str| {
        for args in [["run", "evidence"], ["check", "evidence"]] {
            let text = intersect(&root, &args).stdout;
            for kind in ["unbound-term", "unaligned-norm"] {
                let row = format!("    {kind}  {which} witness  ({norm})\n");
                assert!(text.contains(&row), "{args:?} lacks {row:?}:\n{text}");
            }
        }
    };
    bind_witness(&root, true, true);
    assert_eq!(unbound(), vec![]);
    let applied = applies(&run_json(&root));
    assert_eq!(applied[3].2, ["exhibit/deed"], "{applied:?}");
    assert_eq!(applied[4].2, ["memo/note"], "{applied:?}");
    bind_witness(&root, true, false);
    assert_eq!(unbound(), one("norm/sourced"));
    says("relationship", "norm/sourced");
    bind_witness(&root, false, true);
    assert_eq!(unbound(), one("norm/witnessed"));
    says("class", "norm/witnessed");

    bind_witness(&root, false, false);
    for args in [["run", "evidence"], ["check", "evidence"]] {
        let refused = intersect(&root, &args);
        assert_eq!(refused.code, 2, "{args:?}: {}", refused.said());
        // The host's own roles sit at the same path, so the message says whose role it is.
        let needle = ".yidam/roles/evidence/role.toml in `rules`: `witness` is both a class and \
                      a relationship, and .yidam/intersections/evidence.toml binds neither";
        let said = refused.said();
        assert!(said.contains(needle), "{args:?} lacks {needle:?}:\n{said}");
        assert!(said.contains("bind one of them, or give one"), "{said}");
    }
}

/// A role that declares no parameter writes no `parameters`, and a norm with no value for a
/// declared one is passed nothing: its row has no `parameters` either.
#[test]
fn a_norm_holding_no_declared_value_writes_no_parameters() {
    let tmp = parametered_world();
    let report = run_json(&tmp.path().join("host"));
    assert_eq!(
        norm_row(&report, "norm/claims")["parameters"],
        serde_json::json!([{"name": "ceiling", "value": 5}]),
        "{report:#}"
    );
    for norm in ["norm/settled", "norm/sourced", "norm/witnessed"] {
        assert!(
            norm_row(&report, norm).get("parameters").is_none(),
            "{report:#}"
        );
    }
    let measured = measured_world();
    let report = run_json(&measured.path().join("host"));
    assert!(
        norm_row(&report, "norm/claims").get("parameters").is_none(),
        "{report:#}"
    );
}

/// A light build reads the parameters, reports them, and still declines the measure.
#[cfg(not(feature = "calculators-gluon"))]
#[test]
fn a_light_build_reports_the_parameters_and_declines_the_measure() {
    let tmp = parametered_world();
    let root = tmp.path().join("host");
    let report = run_json(&root);
    let row = norm_row(&report, "norm/claims");
    assert!(
        row["declined"]
            .as_str()
            .unwrap_or_else(|| panic!("{report:#}"))
            .contains("calculators-gluon"),
        "{report:#}"
    );
    assert!(row.get("quantities").is_none(), "{report:#}");
    assert_eq!(
        row["parameters"],
        serde_json::json!([{"name": "ceiling", "value": 5}]),
        "{report:#}"
    );
    let said = intersect(&root, &["run", "evidence"]).ok().said();
    assert!(said.contains("    parameters: ceiling=5\n"), "{said}");
    assert!(said.contains("measures declined: "), "{said}");
}

#[cfg(feature = "calculators-gluon")]
mod parameters {
    use super::*;

    /// `(node, name, value)` of one row's quantities.
    fn rows(row: &Value) -> Vec<(String, String, Value)> {
        row["quantities"]
            .as_array()
            .unwrap_or_else(|| panic!("no quantities: {row:#}"))
            .iter()
            .map(|r| {
                (
                    r["node"].as_str().unwrap().to_string(),
                    r["name"].as_str().unwrap().to_string(),
                    r["value"].clone(),
                )
            })
            .collect()
    }

    fn q(node: &str, name: &str, value: i64) -> (String, String, Value) {
        (node.to_string(), name.to_string(), Value::from(value))
    }

    /// The quantity is computed from the norm's 5, in JSON and in text, under a run and under
    /// the role's own check.
    #[test]
    fn a_quantity_is_computed_from_the_value_its_norm_holds() {
        let tmp = parametered_world();
        let root = tmp.path().join("host");
        let report = run_json(&root);
        let row = norm_row(&report, "norm/claims");
        assert_eq!(
            rows(row),
            vec![
                q("filing/brief", "headroom", 5),
                q("filing/brief", "signals", 2),
                q("filing/motion", "headroom", 4),
                q("filing/motion", "signals", 2),
            ],
            "{report:#}"
        );
        assert_eq!(
            row["parameters"],
            serde_json::json!([{"name": "ceiling", "value": 5}]),
            "{report:#}"
        );
        assert!(
            report["failures"].as_array().unwrap().is_empty(),
            "{report:#}"
        );

        let said = intersect(&root, &["run", "evidence"]).ok().said();
        let block = said
            .split("  norm/claims  aligned\n")
            .nth(1)
            .unwrap_or_else(|| panic!("{said}"));
        // The parameters above the quantities they were computed with.
        assert!(
            block.starts_with(
                "    parameters: ceiling=5\n    filing/brief  headroom=5  signals=2\n    filing/motion  headroom=4  signals=2\n"
            ),
            "{said}"
        );

        let rules = tmp.path().join("rules");
        let out = intersect(&rules, &["check", "--format", "json"])
            .ok()
            .json();
        let norm = role_norm(&out, "norm/claims");
        assert_eq!(
            norm["parameters"],
            serde_json::json!([{"name": "ceiling", "value": 5}]),
            "{out:#}"
        );
        assert_eq!(
            rows(&norm["fixtures"][0]),
            vec![q("claim/a", "headroom", 4), q("claim/a", "signals", 2)],
            "{out:#}"
        );
        let said = intersect(&rules, &["check"]).ok().said();
        assert!(
            said.contains("  norm/claims\n    parameters: ceiling=5\n"),
            "{said}"
        );
        assert!(said.contains("claim/a  headroom=4  signals=2"), "{said}");
    }

    /// A decimal arrives as a `Number`, and is reported as the decimal it was.
    #[test]
    fn a_decimal_parameter_is_reported_as_written() {
        let tmp = world();
        let rules = tmp.path().join("rules");
        parametered(&rules, "2.5", HEADROOM);
        let report = run_json(&tmp.path().join("host"));
        let row = norm_row(&report, "norm/claims");
        assert_eq!(
            row["parameters"],
            serde_json::json!([{"name": "ceiling", "value": 2.5}]),
            "{report:#}"
        );
        // HEADROOM reads only an `Int` ceiling, so a decimal one gives it no row.
        assert_eq!(rows(row), vec![], "{report:#}");
    }

    /// Changing only the norm's value changes its quantities and no other row: every other
    /// norm, gap and failure is as it was, and of the layer's files only the norm's hash moves.
    #[test]
    fn changing_only_the_value_changes_only_the_quantity() {
        let tmp = parametered_world();
        let root = tmp.path().join("host");
        let rules = tmp.path().join("rules");
        let mut before = run_json(&root);
        set_ceiling(&rules, "5", "7");
        let mut after = run_json(&root);

        let changed = |report: &mut Value| -> (Value, Vec<(String, String, Value)>) {
            let norms = report["norms"].as_array_mut().unwrap();
            let i = norms
                .iter()
                .position(|n| n["norm"] == "norm/claims")
                .unwrap();
            let row = norms.remove(i);
            (row["parameters"].clone(), rows(&row))
        };
        let (was, before_rows) = changed(&mut before);
        let (now, after_rows) = changed(&mut after);
        assert_eq!(was, serde_json::json!([{"name": "ceiling", "value": 5}]));
        assert_eq!(now, serde_json::json!([{"name": "ceiling", "value": 7}]));
        assert_eq!(
            after_rows,
            vec![
                q("filing/brief", "headroom", 7),
                q("filing/brief", "signals", 2),
                q("filing/motion", "headroom", 6),
                q("filing/motion", "signals", 2),
            ]
        );
        assert_ne!(before_rows, after_rows);

        // The norm's node file is the one input that moved.
        let files = |report: &mut Value| report["layers"][0]["files"].take();
        let (before_files, after_files) = (files(&mut before), files(&mut after));
        let moved: Vec<&str> = before_files
            .as_array()
            .unwrap()
            .iter()
            .zip(after_files.as_array().unwrap())
            .filter(|(a, b)| a != b)
            .map(|(a, _)| a["path"].as_str().unwrap())
            .collect();
        assert_eq!(moved, [".yidam/corpus/norm/claims.yml"]);
        assert_eq!(before, after);
    }

    /// The law's group does not act on the norm: renaming a subject class and its binding
    /// changes no quantity of a parametered norm but the renamed node ids.
    #[test]
    fn renaming_a_subject_class_and_its_binding_changes_no_parametered_quantity() {
        let tmp = parametered_world();
        let root = tmp.path().join("host");
        let before = run_json(&root);
        let want: Vec<_> = rows(norm_row(&before, "norm/claims"))
            .into_iter()
            .map(|(node, name, v)| (node.replace("filing/", "pleading/"), name, v))
            .collect();
        let corpus = root.join(".yidam/corpus");
        std::fs::remove_file(corpus.join("filing.ont.yml")).unwrap();
        std::fs::rename(corpus.join("filing"), corpus.join("pleading")).unwrap();
        host_class_renamed(&root);
        let after = run_json(&root);
        let row = norm_row(&after, "norm/claims");
        assert_eq!(rows(row), want, "{after:#}");
        assert_eq!(
            row["parameters"],
            norm_row(&before, "norm/claims")["parameters"]
        );
    }

    /// A property the role does not declare never reaches the script: `bonus` is on the norm
    /// and each row carries two signals, `selected` and `ceiling`. Declared, it is a third.
    #[test]
    fn a_norm_property_the_role_does_not_declare_does_not_reach_the_script() {
        let tmp = parametered_world();
        let root = tmp.path().join("host");
        let signals = |report: &Value| -> Vec<Value> {
            rows(norm_row(report, "norm/claims"))
                .into_iter()
                .filter(|(_, name, _)| name == "signals")
                .map(|(_, _, v)| v)
                .collect()
        };
        let report = run_json(&root);
        assert_eq!(signals(&report), [Value::from(2), Value::from(2)]);
        assert_eq!(
            norm_row(&report, "norm/claims")["parameters"],
            serde_json::json!([{"name": "ceiling", "value": 5}])
        );

        let rules = tmp.path().join("rules");
        let role = rules.join(".yidam/roles/evidence/role.toml");
        let text = std::fs::read_to_string(&role).unwrap();
        std::fs::write(
            &role,
            format!("{text}\n[norms.parameters.bonus]\ntype = \"number\"\n"),
        )
        .unwrap();
        let report = run_json(&root);
        assert_eq!(signals(&report), [Value::from(3), Value::from(3)]);
        assert_eq!(
            norm_row(&report, "norm/claims")["parameters"],
            serde_json::json!([{"name": "bonus", "value": 100}, {"name": "ceiling", "value": 5}])
        );
    }

    /// The planted formula: it reads its parameter as a position in `corpus.nodes` and answers
    /// about the node there. Its two claims' tokens sort alike under both seeds, so a new seed
    /// hands it the same node, and only `order` can catch it.
    const AT_POSITION: &str = r#"\corpus ->
    let same : String -> String -> Bool = \a b -> a == b

    let equal : Int -> Int -> Bool = \a b -> a == b

    let selected : String -> Bool = \id ->
        foldable.foldl (\acc row -> if same row.node id then True else acc) False corpus.signals

    let position : Int =
        foldable.foldl
            (\acc row ->
                foldable.foldl
                    (\p v ->
                        if same v.name "position" then
                            match v.value with
                            | Int n -> n
                            | _ -> p
                        else p)
                    acc
                    row.values)
            0
            corpus.signals

    let picked =
        foldable.foldl
            (\acc node ->
                if equal acc.at position then { at = acc.at + 1, id = node.id }
                else { at = acc.at + 1, id = acc.id })
            { at = 0, id = "" }
            corpus.nodes

    { signals =
        foldable.foldl
            (\acc node ->
                if selected node.id then
                    array.append
                        acc
                        [{ node = node.id,
                            values = [{ name = "picked", value = Flag (same node.id picked.id) }] }]
                else acc)
            []
            corpus.nodes,
      summary = [] }
"#;

    #[test]
    fn a_formula_reading_its_parameter_as_a_position_fails_the_order_variation() {
        let tmp = world();
        let rules = tmp.path().join("rules");
        parametered(&rules, "5", AT_POSITION);
        let role = rules.join(".yidam/roles/evidence/role.toml");
        let text = std::fs::read_to_string(&role).unwrap();
        std::fs::write(
            &role,
            format!("{text}\n[norms.parameters.position]\ntype = \"number\"\n"),
        )
        .unwrap();
        let node = rules.join(".yidam/corpus/norm/claims.yml");
        let text = std::fs::read_to_string(&node).unwrap();
        std::fs::write(&node, format!("{text}  position: 1\n")).unwrap();
        write(
            &rules,
            ".yidam/roles/evidence/fixtures/small.toml",
            "[[nodes]]\nid = \"c1\"\nclass = \"claim\"\n\n[[nodes]]\nid = \"c2\"\nclass = \"claim\"\n",
        );
        let out = intersect(&rules, &["check", "--format", "json"])
            .failed()
            .json();
        let failures = out["roles"][0]["failures"].as_array().unwrap();
        assert_eq!(
            failures.len(),
            1,
            "the planted formula passed check:\n{out:#}"
        );
        let f = &failures[0];
        assert_eq!(f["code"], "intersection-not-equivariant", "{f:#}");
        assert_eq!(f["variation"], "order", "{f:#}");
        assert_eq!(f["query"], ".yidam/roles/evidence/headroom.glu", "{f:#}");
        assert!(f["row"].as_str().unwrap().starts_with("claim/"), "{f:#}");
        // The parameters were present and unchanged under every variation it ran.
        assert_eq!(
            role_norm(&out, "norm/claims")["parameters"],
            serde_json::json!([{"name": "ceiling", "value": 5}, {"name": "position", "value": 1}])
        );
    }
}

// ── precedence over quantities (RFC-0087 §5, Phase 3) ────────────────────────

/// `more`'s count of what a claim rests on: [`SUPPORT`] under a name of its own, since two
/// rule corpora agree on no name.
fn spare() -> String {
    SUPPORT.replace("\"sources\"", "\"spare\"")
}

/// `rules` measures `claims` and `settled` by [`SUPPORT`]; `more`, a second rule corpus,
/// measures the same two by [`spare`]. `filing/motion` is the one settled claim, and
/// `filing/brief` a claim `settled` does not select.
fn two_measures(rules: &Path, more: &Path) {
    for norm in ["claims", "settled"] {
        let selects = if norm == "claims" {
            "claim"
        } else {
            r#"claim[certainty = "settled"]"#
        };
        measured(rules, norm, selects, "support.glu", SUPPORT);
        measured(more, norm, selects, "spare.glu", &spare());
    }
}

/// `host`, `rules` and `more`, with the host binding both as live path layers.
fn measured_layers() -> tempfile::TempDir {
    let tmp = world();
    let (rules, more) = (tmp.path().join("rules"), tmp.path().join("more"));
    crate::common::copy_tree(&rules, &more);
    two_measures(&rules, &more);
    let root = tmp.path().join("host");
    write(
        &root,
        ".yidam/tonpa.toml",
        "[dependencies.rules]\npath = \"../rules\"\n\n[dependencies.more]\npath = \"../more\"\n",
    );
    bind(&root, &layered(""));
    tmp
}

fn entry(over: &str, by: &str) -> String {
    format!("[[precedence]]\nover = \"{over}\"\nby = \"{by}\"\nbecause = \"memo/note\"\n")
}

#[cfg(feature = "calculators-gluon")]
mod preempted_quantities {
    use super::*;

    /// Every quantity as `(layer, norm, node, name, value)`, sorted, `preempted_by` left out.
    fn quantity_set(report: &Value) -> Vec<(String, String, String, String, String)> {
        let mut rows = Vec::new();
        for n in report["norms"].as_array().unwrap() {
            for q in n["quantities"].as_array().into_iter().flatten() {
                rows.push((
                    n["layer"].as_str().unwrap().to_string(),
                    n["norm"].as_str().unwrap().to_string(),
                    q["node"].as_str().unwrap().to_string(),
                    q["name"].as_str().unwrap().to_string(),
                    q["value"].to_string(),
                ));
            }
        }
        rows.sort();
        rows
    }

    /// `node → preempted_by` for one norm's quantities: `None` where a row carries none.
    fn marked(report: &Value, layer: &str, norm: &str) -> Vec<(String, Option<Value>)> {
        let row = layer_row(report, layer, norm);
        let quantities = row["quantities"]
            .as_array()
            .unwrap_or_else(|| panic!("{layer}:{norm} measured nothing: {report:#}"));
        assert!(!quantities.is_empty(), "{report:#}");
        quantities
            .iter()
            .map(|q| {
                (
                    q["node"].as_str().unwrap().to_string(),
                    q.get("preempted_by").cloned(),
                )
            })
            .collect()
    }

    fn by(layer: &str, norm: &str) -> Option<Value> {
        Some(serde_json::json!([{ "layer": layer, "norm": norm, "because": "memo/note" }]))
    }

    /// Every quantity row's annotation, keyed by `(layer, norm, node, name)`.
    fn annotations(report: &Value) -> Vec<(String, Value)> {
        let mut rows = Vec::new();
        for n in report["norms"].as_array().unwrap() {
            for q in n["quantities"].as_array().into_iter().flatten() {
                rows.push((
                    format!("{}:{} {} {}", n["layer"], n["norm"], q["node"], q["name"]),
                    q.get("preempted_by").cloned().unwrap_or(Value::Null),
                ));
            }
        }
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        rows
    }

    /// Both layers measure the motion and the brief. The host follows `more:norm/claims` over
    /// `rules`, so each quantity of `rules`' own `claims` carries it, under another name than
    /// `more`'s. `settled` is another norm and carries nothing (#2769), and neither do `more`'s
    /// rows. No row goes or changes value.
    #[test]
    fn precedence_marks_the_over_sides_quantities_and_changes_no_value() {
        let tmp = measured_layers();
        let root = tmp.path().join("host");
        let plain = run_json(&root);
        assert!(!quantity_set(&plain).is_empty(), "{plain:#}");
        bind(&root, &layered(&entry("rules", "more:norm/claims")));
        let ruled = run_json(&root);

        assert_eq!(quantity_set(&plain), quantity_set(&ruled), "{ruled:#}");
        assert_eq!(
            marked(&ruled, "rules", "norm/claims"),
            vec![
                ("filing/brief".to_string(), by("more", "norm/claims")),
                ("filing/motion".to_string(), by("more", "norm/claims")),
            ],
            "{ruled:#}"
        );
        assert_eq!(
            marked(&ruled, "rules", "norm/settled"),
            vec![("filing/motion".to_string(), None)],
            "{ruled:#}"
        );
        for norm in ["norm/claims", "norm/settled"] {
            for (node, mark) in marked(&ruled, "more", norm) {
                assert_eq!(mark, None, "more:{norm} on {node}: {ruled:#}");
            }
        }

        let text = intersect(&root, &["run", "evidence"]);
        text.ok();
        let brief = text
            .stdout
            .lines()
            .find(|l| l.contains("filing/brief") && l.contains("sources="))
            .unwrap_or_else(|| panic!("{}", text.stdout));
        assert!(
            brief.contains("preempted by more:norm/claims (because memo/note)"),
            "{}",
            text.stdout
        );
    }

    /// Naming the norm on either side marks only that norm's rows; and a node only one side
    /// measures is marked on neither.
    #[test]
    fn an_entry_narrowed_to_a_norm_marks_only_that_norms_rows() {
        let tmp = measured_layers();
        let root = tmp.path().join("host");

        bind(&root, &layered(&entry("rules:norm/settled", "more")));
        let over_one = run_json(&root);
        assert_eq!(
            marked(&over_one, "rules", "norm/claims"),
            vec![
                ("filing/brief".to_string(), None),
                ("filing/motion".to_string(), None),
            ],
            "{over_one:#}"
        );
        assert_eq!(
            marked(&over_one, "rules", "norm/settled"),
            vec![("filing/motion".to_string(), by("more", "norm/settled"))],
            "{over_one:#}"
        );

        // `more:norm/settled` measures the motion and not the brief: the brief, which only
        // the `over` side measures here, is marked on neither side.
        bind(
            &root,
            &layered(&entry("rules:norm/claims", "more:norm/settled")),
        );
        let by_one = run_json(&root);
        assert_eq!(
            marked(&by_one, "rules", "norm/claims"),
            vec![
                ("filing/brief".to_string(), None),
                ("filing/motion".to_string(), by("more", "norm/settled")),
            ],
            "{by_one:#}"
        );
        assert_eq!(
            marked(&by_one, "rules", "norm/settled"),
            vec![("filing/motion".to_string(), None)],
            "{by_one:#}"
        );
        for norm in ["norm/claims", "norm/settled"] {
            for (node, mark) in marked(&by_one, "more", norm) {
                assert_eq!(mark, None, "more:{norm} on {node}: {by_one:#}");
            }
        }
    }

    /// `rules` measures the claims and `more` judges them. Either way round, a verdict marks
    /// no quantity and a quantity marks no verdict: a verdict and a number are not two answers
    /// to one question.
    #[test]
    fn a_verdict_marks_no_quantity_and_a_quantity_no_verdict() {
        let tmp = world();
        let (rules, more) = (tmp.path().join("rules"), tmp.path().join("more"));
        crate::common::copy_tree(&rules, &more);
        measured(&rules, "claims", "claim", "support.glu", SUPPORT);
        judged(&more, "claims", "claim", "certainty.rego", CERTAINTY);
        let root = tmp.path().join("host");
        write(
            &root,
            ".yidam/tonpa.toml",
            "[dependencies.rules]\npath = \"../rules\"\n\n[dependencies.more]\npath = \"../more\"\n",
        );

        bind(&root, &layered(&entry("rules", "more")));
        let report = run_json(&root);
        assert!(
            layer_row(&report, "more", "norm/claims")["verdicts"]
                .as_array()
                .is_some_and(|v| !v.is_empty()),
            "{report:#}"
        );
        for (node, mark) in marked(&report, "rules", "norm/claims") {
            assert_eq!(mark, None, "{node}: {report:#}");
        }

        bind(&root, &layered(&entry("more", "rules")));
        let report = run_json(&root);
        assert!(!marked(&report, "rules", "norm/claims").is_empty());
        for v in layer_row(&report, "more", "norm/claims")["verdicts"]
            .as_array()
            .unwrap()
        {
            assert!(v.get("preempted_by").is_none(), "{report:#}");
        }
    }

    /// The order of `[[layers]]` decides nothing: reversed, every quantity carries the same
    /// annotation, with two marks on one row in the same order.
    #[test]
    fn reversing_the_layers_changes_no_quantitys_annotation() {
        let tmp = measured_layers();
        let root = tmp.path().join("host");
        let entries = format!(
            "{}\n{}",
            entry("rules:norm/claims", "more:norm/settled"),
            entry("rules:norm/claims", "more:norm/claims")
        );
        bind(&root, &layered(&entries));
        let first = run_json(&root);
        bind(
            &root,
            &format!(
                "[subject]\ncorpus = \".\"\n\n{}\n{}\n{entries}",
                layer_section("more", None),
                layer_section("rules", None)
            ),
        );
        let second = run_json(&root);
        assert_eq!(layer_names(&second), s(&["more", "rules"]), "{second:#}");
        assert_eq!(annotations(&first), annotations(&second));
        let motion = annotations(&first)
            .into_iter()
            .find(|(k, _)| k.contains("rules\":\"norm/claims\" \"filing/motion\""))
            .unwrap_or_else(|| panic!("{first:#}"));
        assert_eq!(motion.1.as_array().map(Vec::len), Some(2), "{first:#}");
    }

    /// A norm row can carry both phases' fields: its `parameters`, and quantities the host
    /// preempts. Each layer's `claims` holds its own ceiling (the group's 3, the site's 1) and
    /// is measured by [`HEADROOM`]. Under the entry, every `rules` quantity on a node `more`
    /// measures is marked, and each row's parameters and values are those of the run without it.
    #[test]
    fn a_row_with_parameters_carries_preempted_quantities_beside_them() {
        let tmp = world();
        let (rules, more) = (tmp.path().join("rules"), tmp.path().join("more"));
        crate::common::copy_tree(&rules, &more);
        parametered(&rules, "3", HEADROOM);
        parametered(&more, "1", HEADROOM);
        let root = tmp.path().join("host");
        write(
            &root,
            ".yidam/tonpa.toml",
            "[dependencies.rules]\npath = \"../rules\"\n\n[dependencies.more]\npath = \"../more\"\n",
        );
        bind(&root, &layered(""));
        let plain = run_json(&root);
        bind(&root, &layered(&entry("rules", "more:norm/claims")));
        let ruled = run_json(&root);

        assert_eq!(quantity_set(&plain), quantity_set(&ruled), "{ruled:#}");
        for (layer, ceiling) in [("rules", 3), ("more", 1)] {
            let row = layer_row(&ruled, layer, "norm/claims");
            assert_eq!(
                row["parameters"],
                layer_row(&plain, layer, "norm/claims")["parameters"],
                "{ruled:#}"
            );
            assert_eq!(
                row["parameters"],
                serde_json::json!([{ "name": "ceiling", "value": ceiling }]),
                "{ruled:#}"
            );
        }
        let over = layer_row(&ruled, "rules", "norm/claims")["quantities"]
            .as_array()
            .unwrap_or_else(|| panic!("{ruled:#}"));
        assert!(over.iter().any(|q| q["name"] == "headroom"), "{ruled:#}");
        for q in over {
            assert_eq!(
                q.get("preempted_by").cloned(),
                by("more", "norm/claims"),
                "{ruled:#}"
            );
        }
        for (node, mark) in marked(&ruled, "more", "norm/claims") {
            assert_eq!(mark, None, "more on {node}: {ruled:#}");
        }
    }

    /// The record lands each row as the report writes it, so a quantity's annotation is
    /// inside the row it marks.
    #[test]
    fn a_landed_record_carries_the_annotation_inside_the_row() {
        let tmp = world();
        let (rules, more) = (tmp.path().join("rules"), tmp.path().join("more"));
        crate::common::copy_tree(&rules, &more);
        two_measures(&rules, &more);
        let (rules_sha, more_sha) = (commit_rules(&rules), commit_repo(&more, "genesis: more"));
        let root = tmp.path().join("host");
        write(
            &root,
            ".yidam/tonpa.toml",
            &format!(
                "[dependencies.rules]\npath = \"../rules\"\nrev = \"{rules_sha}\"\n\n\
                 [dependencies.more]\npath = \"../more\"\nrev = \"{more_sha}\"\n"
            ),
        );
        let r = run(&root, &["tonpa", "install"]);
        assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
        write(&root, ".gitignore", ".yidam/tonpa/*/\n");
        write(&root, ".yidam/config.toml", HELD);
        bind(&root, &layered(&entry("rules", "more:norm/claims")));
        crate::common::git::init(&root, "fixture@yidam.test", "Fixture");
        commit_host(&root, "genesis: host");

        let report = land(&root).ok().json();
        let record = record(&root);
        let row = record["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["layer"] == "rules" && r["norm"] == "norm/claims")
            .unwrap_or_else(|| panic!("{record:#}"));
        assert_eq!(
            row["quantities"],
            layer_row(&report, "rules", "norm/claims")["quantities"],
            "{record:#}"
        );
        for q in row["quantities"].as_array().unwrap() {
            assert_eq!(
                q.get("preempted_by").cloned(),
                by("more", "norm/claims"),
                "{record:#}"
            );
        }
        assert_eq!(stale(&root), Vec::<String>::new());
    }
}

// ── The reference case: `examples/fleet-controls` read against `examples/cloud-inventory` ──
//
// RFC-0079's Falsifier names this pair. The three controls are written in the `fleet` role's
// vocabulary alone, and the inventory meets them through `.yidam/intersections/controls.toml`
// and nothing else. These tests hold the example to that, against the tracked files.

/// `examples/cloud-inventory` materialised, with `fleet-controls` beside it as its path
/// dependency.
fn inventory() -> crate::common::Example {
    crate::common::Example::materialize("cloud-inventory")
}

fn controls_json(root: &Path) -> Value {
    intersect(root, &["run", "controls", "--format", "json"])
        .ok()
        .json()
}

fn norm_of<'a>(report: &'a Value, name: &str) -> &'a Value {
    report["norms"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["norm"] == name)
        .unwrap_or_else(|| panic!("no {name} in {report:#}"))
}

/// Every control yields rows, through a binding that is unpinned because the layer is a live
/// path dependency. `commissioning-review` is partial: `network` declares no creation date, so
/// it is left unasked and the report says what that cost.
#[test]
fn the_reference_case_yields_rows_for_every_control() {
    let example = inventory();
    let report = controls_json(&example.path());

    assert_eq!(report["subject"]["pin"], "local", "{report:#}");
    assert_eq!(report["layers"][0]["corpus"], "fleet-controls");
    assert_eq!(report["layers"][0]["pin"], "unpinned");
    assert!(
        report["failures"].as_array().unwrap().is_empty(),
        "{report:#}"
    );

    assert_eq!(
        applies(&report),
        vec![
            (
                "control/commissioning-review".to_string(),
                "partial".to_string(),
                s(&["compute-instance/api-host", "compute-instance/build-runner"]),
            ),
            (
                "control/holding-ceiling".to_string(),
                "aligned".to_string(),
                s(&["account/platform-prod", "account/workloads-prod"]),
            ),
            (
                "control/holdings".to_string(),
                "aligned".to_string(),
                s(&["account/platform-prod", "account/workloads-prod"]),
            ),
            (
                "control/single-owner".to_string(),
                "aligned".to_string(),
                s(&[
                    "compute-instance/api-host",
                    "compute-instance/build-runner",
                    "network/platform-default",
                    "network/workloads-main",
                ]),
            ),
        ],
        "{report:#}"
    );
    assert_eq!(
        norm_of(&report, "control/holding-ceiling")["parameters"],
        serde_json::json!([{ "name": "ceiling", "value": 3 }]),
        "{report:#}"
    );
    assert_eq!(
        norm_of(&report, "control/commissioning-review")["unasked"],
        serde_json::json!(["network"])
    );

    let verdicts: Vec<_> = norm_of(&report, "control/single-owner")["verdicts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["verdict"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(verdicts, vec!["satisfied"; 4], "{report:#}");

    let gaps: Vec<_> = report["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| {
            (
                g["kind"].as_str().unwrap().to_string(),
                g["term"].as_str().unwrap_or_default().to_string(),
                g["subject_class"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect();
    // `ruling` holds the inventory's own rulings between rule corpora (`ceilings.toml`), and
    // no class of the `fleet` role is filled by it.
    assert_eq!(
        gaps,
        vec![
            (
                "unbound-term".to_string(),
                "asset.commissioned".to_string(),
                "network".to_string()
            ),
            (
                "unbound-term".to_string(),
                "asset.placement".to_string(),
                "network".to_string()
            ),
            (
                "unbound-subject-class".to_string(),
                String::new(),
                "ruling".to_string()
            ),
        ],
        "{report:#}"
    );
}

/// In a build without the typed arm, `holdings` and `holding-ceiling` name their owners and
/// decline the number. `holding-ceiling` still reports the ceiling it holds.
#[cfg(not(feature = "calculators-gluon"))]
#[test]
fn the_reference_measure_is_declined_without_the_typed_arm() {
    let example = inventory();
    let report = controls_json(&example.path());
    for name in ["control/holdings", "control/holding-ceiling"] {
        let norm = norm_of(&report, name);
        assert!(norm["declined"].is_string(), "{norm:#}");
        assert!(norm.get("quantities").is_none(), "{norm:#}");
    }
    assert_eq!(
        norm_of(&report, "control/holding-ceiling")["parameters"],
        serde_json::json!([{ "name": "ceiling", "value": 3 }])
    );
}

/// With it, `holding-ceiling` gives each account a headroom of one: its ceiling of three less
/// the two assets the account holds. The one-layer binding has no precedence, so no row is
/// marked.
#[cfg(feature = "calculators-gluon")]
#[test]
fn the_reference_ceiling_leaves_each_owner_a_headroom_of_one() {
    let example = inventory();
    let report = controls_json(&example.path());
    assert_eq!(
        norm_of(&report, "control/holding-ceiling")["quantities"],
        serde_json::json!([
            { "node": "account/platform-prod", "name": "headroom", "value": 1 },
            { "node": "account/workloads-prod", "name": "headroom", "value": 1 }
        ]),
        "{report:#}"
    );
}

/// With it, each account answers for one instance and one network.
#[cfg(feature = "calculators-gluon")]
#[test]
fn the_reference_measure_counts_what_each_owner_holds() {
    let example = inventory();
    let report = controls_json(&example.path());
    let holdings = norm_of(&report, "control/holdings");
    let quantities: Vec<_> = holdings["quantities"]
        .as_array()
        .unwrap_or_else(|| panic!("{holdings:#}"))
        .iter()
        .map(|q| {
            (
                q["node"].as_str().unwrap().to_string(),
                q["name"].as_str().unwrap().to_string(),
                q["value"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        quantities,
        vec![
            (
                "account/platform-prod".to_string(),
                "assets_held".to_string(),
                2
            ),
            (
                "account/workloads-prod".to_string(),
                "assets_held".to_string(),
                2
            ),
        ],
        "{holdings:#}"
    );
}

/// The names a `.ont.yml` declares: its class, its properties and its edges. Parsed rather than
/// scanned by line, so a name written in flow style or quoted is still a name.
fn declared_names(file: &str, text: &str) -> Vec<String> {
    let schema: yidam_core::yaml::Value =
        yidam_core::yaml::from_str(text).unwrap_or_else(|e| panic!("{file}: {e}"));
    let name = |v: &yidam_core::yaml::Value, what: &str| {
        v.as_str()
            .unwrap_or_else(|| panic!("{file}: {what} is not a string: {v:?}"))
            .to_string()
    };
    let listed = |key: &str, field: &str| -> Vec<String> {
        schema[key]
            .as_sequence()
            .into_iter()
            .flatten()
            .map(|item| name(&item[field], &format!("{key}[].{field}")))
            .collect()
    };
    let mut names = vec![name(&schema["class"], "class")];
    names.extend(listed("properties", "name"));
    names.extend(listed("edges", "relationship"));
    names
}

/// Whether `word` occurs in `text` delimited by characters a name cannot contain.
fn names_word(text: &str, word: &str) -> bool {
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(is_name) && !after.is_some_and(is_name)
    })
}

/// RFC-0079's Falsifier, first check: no control, and nothing in the role, names a class, a
/// property or a relationship of the inventory it is read against, and the inventory's schema
/// declares none of the role's terms. Each side is written in its own vocabulary, and the
/// binding is the only file that holds both.
///
/// The scan covers what a rule is evaluated from: everything under the role, and the `control`
/// schema and nodes. It leaves out the objective, the catalog entry, the decisions and the
/// skill on purpose. They are prose about the rules, and they name inventory terms to explain
/// why the rules do not — `norms-name-the-role-not-the-inventory` quotes `compute-instance`,
/// and the catalog weighs whether a network is an asset.
///
/// `examples/site-controls`, the second rule corpus `ceilings.toml` reads (RFC-0087 Phase 4),
/// is held to the same, with its `rule` schema and nodes, and shares no term with `fleet`.
#[test]
fn the_reference_controls_name_no_inventory_term() {
    let root = crate::common::repo_root();
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();

    let inventory_terms: Vec<String> =
        crate::common::tracked_under(&root, "examples/cloud-inventory/.yidam/corpus/")
            .into_iter()
            .filter(|f| f.ends_with(".ont.yml"))
            .flat_map(|f| declared_names(&f, &read(&f)))
            // Universal: every class in every example declares it, and so does the norm class.
            .filter(|n| n != "claim_tag")
            .collect();
    assert!(inventory_terms.contains(&"compute-instance".to_string()));
    assert!(inventory_terms.contains(&"owned-by".to_string()));

    // Both rule corpora the inventory reads, each with its role and its norm class. Neither
    // names the inventory, the inventory names neither, and the two roles share no term: the
    // site's rule is a second authority in its own words, not a copy of the group's.
    let mut seen_roles: Vec<(String, Vec<String>)> = Vec::new();
    for (corpus, role_name, norms) in [
        ("fleet-controls", "fleet", "control"),
        ("site-controls", "site", "rule"),
    ] {
        let rule_files: Vec<String> =
            crate::common::tracked_under(&root, &format!("examples/{corpus}/.yidam/"))
                .into_iter()
                .filter(|f| {
                    f.contains("/.yidam/roles/") || f.contains(&format!("/.yidam/corpus/{norms}"))
                })
                .collect();
        assert!(rule_files.len() >= 4, "{rule_files:?}");
        for file in &rule_files {
            let text = read(file);
            for term in &inventory_terms {
                assert!(
                    !names_word(&text, term),
                    "{file} names `{term}`, a term of the inventory it is read against: a \
                     rule written in a subject's vocabulary is the failure RFC-0079's \
                     Falsifier names"
                );
            }
        }

        let role: toml::Table = toml::from_str(&read(&format!(
            "examples/{corpus}/.yidam/roles/{role_name}/role.toml"
        )))
        .unwrap();
        let mut role_terms: Vec<String> = Vec::new();
        for (class, decl) in role["classes"].as_table().unwrap() {
            role_terms.push(class.clone());
            if let Some(props) = decl.get("properties").and_then(|p| p.as_table()) {
                role_terms.extend(props.keys().cloned());
            }
        }
        role_terms.extend(role["relationships"].as_table().unwrap().keys().cloned());
        for term in &role_terms {
            assert!(
                !inventory_terms.contains(term),
                "the inventory's schema declares `{term}`, a term of the `{role_name}` role: \
                 the binding was meant to be the only place the two vocabularies meet"
            );
        }
        seen_roles.push((role_name.to_string(), role_terms));
    }
    let [(_, fleet), (_, site)] = &seen_roles[..] else {
        unreachable!()
    };
    assert!(
        fleet.iter().all(|t| !site.contains(t)),
        "the `fleet` and `site` roles share a term: {fleet:?} and {site:?}"
    );
}

/// Every row of a report as one line: a norm's alignment and what it left unasked, each node
/// it applies to with its verdict and quantities, and each gap. A set, because node ids sort by
/// class name and a renamed class sorts somewhere else.
fn rows(report: &Value) -> std::collections::BTreeSet<String> {
    let mut rows = std::collections::BTreeSet::new();
    for n in report["norms"].as_array().unwrap() {
        let norm = n["norm"].as_str().unwrap();
        rows.insert(format!(
            "{norm} {} unasked={}",
            n["alignment"], n["unasked"]
        ));
        for node in n["applies_to"].as_array().unwrap() {
            rows.insert(format!("{norm} applies {node}"));
        }
        for v in n["verdicts"].as_array().into_iter().flatten() {
            rows.insert(format!("{norm} verdict {} {}", v["node"], v["verdict"]));
        }
        for q in n["quantities"].as_array().into_iter().flatten() {
            rows.insert(format!(
                "{norm} quantity {} {}={}",
                q["node"], q["name"], q["value"]
            ));
        }
        for q in n["summary"].as_array().into_iter().flatten() {
            rows.insert(format!("{norm} summary {}={}", q["name"], q["value"]));
        }
        if !n["declined"].is_null() {
            rows.insert(format!("{norm} declined"));
        }
    }
    for g in report["gaps"].as_array().unwrap() {
        rows.insert(format!("gap {g}"));
    }
    rows
}

/// Renaming an inventory class, and the binding to match, changes no row but the renamed ids.
#[test]
fn renaming_an_inventory_class_and_its_binding_changes_no_row() {
    let example = inventory();
    let root = example.path();
    let renamed = |text: &str| text.replace("compute-instance", "vm");
    let before: std::collections::BTreeSet<String> = rows(&controls_json(&root))
        .iter()
        .map(|r| renamed(r))
        .collect();

    let corpus = root.join(".yidam/corpus");
    let schema = std::fs::read_to_string(corpus.join("compute-instance.ont.yml")).unwrap();
    std::fs::remove_file(corpus.join("compute-instance.ont.yml")).unwrap();
    write(&root, ".yidam/corpus/vm.ont.yml", &renamed(&schema));
    std::fs::rename(corpus.join("compute-instance"), corpus.join("vm")).unwrap();
    for node in ["api-host", "build-runner"] {
        let path = corpus.join(format!("vm/{node}.yml"));
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, renamed(&text)).unwrap();
    }
    let binding = root.join(".yidam/intersections/controls.toml");
    let text = std::fs::read_to_string(&binding).unwrap();
    std::fs::write(&binding, renamed(&text)).unwrap();

    let after = rows(&controls_json(&root));
    assert!(
        after.iter().any(|r| r.contains("vm/api-host")),
        "{after:#?}"
    );
    assert_eq!(after, before);
}

/// The rule corpus checks itself with no inventory installed: every control over both
/// fixtures, and `single-owner` fails the asset nobody holds in `orphan` and the asset two
/// owners hold in `shared`, and passes the other asset in each.
#[test]
fn the_reference_rule_corpus_checks_its_fixtures() {
    let example = crate::common::Example::materialize("fleet-controls");
    let said = intersect(&example.path(), &["check"]).ok().said();
    assert!(said.contains("passed"), "{said}");
    let single_owner = said
        .split("  control/single-owner\n")
        .nth(1)
        .unwrap_or_else(|| panic!("{said}"));
    // Each fixture's verdicts, from its heading to the next fixture's or to the blank line.
    let fixture = |name: &str| -> Vec<String> {
        single_owner
            .split(&format!("    {name}:\n"))
            .nth(1)
            .unwrap_or_else(|| panic!("no {name} under single-owner: {said}"))
            .lines()
            .take_while(|l| l.starts_with("      "))
            .map(|l| l.trim().to_string())
            .collect()
    };
    assert_eq!(
        fixture("orphan"),
        ["asset/a1  satisfied", "asset/a2  violated"],
        "{said}"
    );
    assert_eq!(
        fixture("shared"),
        ["asset/a1  violated", "asset/a2  satisfied"],
        "{said}"
    );
}

// ── The two-ceilings reference case (RFC-0087 Phase 4) ──────────────────────────────────
//
// `examples/cloud-inventory` read against `examples/fleet-controls` and
// `examples/site-controls` at once, through `.yidam/intersections/ceilings.toml`. Each rule
// corpus holds a ceiling as a parameter of one norm: the group's `ceiling: 3` per owner, the
// site's `limit: 1` per custodian. The binding's one `[[precedence]]` entry follows the site's,
// because of `ruling/site-limit-prevails`. `docs/walkthroughs/two-ceilings-over-one-inventory.md`
// reads the same report, and `walkthrough_transcripts` re-runs it.

fn ceilings_json(root: &Path) -> Value {
    intersect(root, &["run", "ceilings", "--format", "json"])
        .ok()
        .json()
}

/// The rows every build gives: both layers, unpinned, each norm's selection and the parameters
/// it holds, the overlaps the entry leaves, and the gaps. No row fails.
#[test]
fn the_two_ceilings_case_reads_both_layers_and_their_parameters() {
    let example = inventory();
    let report = ceilings_json(&example.path());

    let layers: Vec<_> = report["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            (
                l["corpus"].as_str().unwrap().to_string(),
                l["role"].as_str().unwrap().to_string(),
                l["pin"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        layers,
        vec![
            ("fleet-controls".into(), "fleet".into(), "unpinned".into()),
            ("site-controls".into(), "site".into(), "unpinned".into()),
        ],
        "{report:#}"
    );
    assert!(
        report["failures"].as_array().unwrap().is_empty(),
        "{report:#}"
    );

    let accounts = s(&["account/platform-prod", "account/workloads-prod"]);
    let selected: Vec<_> = report["norms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            (
                format!(
                    "{}:{}",
                    n["layer"].as_str().unwrap(),
                    n["norm"].as_str().unwrap()
                ),
                n["applies_to"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_str().unwrap().to_string())
                    .collect::<Vec<_>>(),
                n["parameters"].clone(),
            )
        })
        .collect();
    assert_eq!(
        selected,
        vec![
            (
                "fleet-controls:control/commissioning-review".to_string(),
                s(&["compute-instance/api-host", "compute-instance/build-runner"]),
                Value::Null,
            ),
            (
                "fleet-controls:control/holding-ceiling".to_string(),
                accounts.clone(),
                serde_json::json!([{ "name": "ceiling", "value": 3 }]),
            ),
            (
                "fleet-controls:control/holdings".to_string(),
                accounts.clone(),
                Value::Null,
            ),
            (
                "fleet-controls:control/single-owner".to_string(),
                s(&[
                    "compute-instance/api-host",
                    "compute-instance/build-runner",
                    "network/platform-default",
                    "network/workloads-main",
                ]),
                Value::Null,
            ),
            (
                "site-controls:rule/custody-limit".to_string(),
                accounts.clone(),
                serde_json::json!([{ "name": "limit", "value": 1 }]),
            ),
        ],
        "{report:#}"
    );

    // The entry stands between the two ceilings only. `holdings` and the site's rule select
    // the same accounts with nothing between them, so the pair is listed, and not judged.
    let pair = serde_json::json!([
        { "layer": "fleet-controls", "norm": "control/holdings" },
        { "layer": "site-controls", "norm": "rule/custody-limit" }
    ]);
    assert_eq!(
        report["overlaps"],
        serde_json::json!([
            { "node": "account/platform-prod", "norms": pair },
            { "node": "account/workloads-prod", "norms": pair }
        ]),
        "{report:#}"
    );

    let gaps: Vec<_> = report["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| {
            format!(
                "{} {} {} {}",
                g["layer"].as_str().unwrap(),
                g["kind"].as_str().unwrap(),
                g["term"].as_str().unwrap_or("-"),
                g["subject_class"].as_str().unwrap_or("-"),
            )
        })
        .collect();
    assert_eq!(
        gaps,
        [
            "fleet-controls unbound-term asset.commissioned network",
            "fleet-controls unbound-term asset.placement network",
            "fleet-controls unbound-subject-class - ruling",
            "site-controls unbound-subject-class - ruling",
        ],
        "{report:#}"
    );
}

/// Each rule corpus checks its own fixtures with no inventory installed, passes, and prints the
/// parameter its norm holds, in every build.
#[test]
fn each_reference_rule_corpus_checks_and_prints_its_parameter() {
    for (corpus, norm, parameter) in [
        ("fleet-controls", "control/holding-ceiling", "ceiling=3"),
        ("site-controls", "rule/custody-limit", "limit=1"),
    ] {
        let example = crate::common::Example::materialize(corpus);
        let said = intersect(&example.path(), &["check"]).ok().said();
        assert!(said.trim_end().ends_with("passed"), "{said}");
        assert!(
            said.contains(&format!("  {norm}\n    parameters: {parameter}\n")),
            "{corpus}: {said}"
        );
    }
}

/// Under the typed arm: the rows RFC-0087 §5 names, from the examples as they sit.
#[cfg(feature = "calculators-gluon")]
mod two_ceilings {
    use super::*;

    fn quantities(report: &Value, norm: &str) -> Value {
        report["norms"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["norm"] == norm)
            .unwrap_or_else(|| panic!("no {norm} in {report:#}"))["quantities"]
            .clone()
    }

    fn site_mark() -> Value {
        serde_json::json!([{
            "layer": "site-controls",
            "norm": "rule/custody-limit",
            "because": "ruling/site-limit-prevails"
        }])
    }

    /// Two headrooms for each account: the group's `1`, marked as the one the host does not
    /// follow, and the site's `-1`, unmarked. `holdings` counts the same assets and is not
    /// marked, because the entry names `control/holding-ceiling` and not the layer.
    #[test]
    fn each_account_has_both_headrooms_and_the_group_s_is_preempted() {
        let example = inventory();
        let root = example.path();
        let report = ceilings_json(&root);
        assert_eq!(
            quantities(&report, "control/holding-ceiling"),
            serde_json::json!([
                {
                    "node": "account/platform-prod", "name": "headroom", "value": 1,
                    "preempted_by": site_mark()
                },
                {
                    "node": "account/workloads-prod", "name": "headroom", "value": 1,
                    "preempted_by": site_mark()
                }
            ]),
            "{report:#}"
        );
        assert_eq!(
            quantities(&report, "rule/custody-limit"),
            serde_json::json!([
                { "node": "account/platform-prod", "name": "spare", "value": -1 },
                { "node": "account/workloads-prod", "name": "spare", "value": -1 }
            ]),
            "{report:#}"
        );
        assert_eq!(
            quantities(&report, "control/holdings"),
            serde_json::json!([
                { "node": "account/platform-prod", "name": "assets_held", "value": 2 },
                { "node": "account/workloads-prod", "name": "assets_held", "value": 2 }
            ]),
            "{report:#}"
        );

        let said = intersect(&root, &["run", "ceilings"]).ok().said();
        for account in ["platform-prod", "workloads-prod"] {
            assert!(
                said.contains(&format!(
                    "    account/{account}  headroom=1  preempted by \
                     site-controls:rule/custody-limit (because ruling/site-limit-prevails)\n"
                )),
                "{said}"
            );
            assert!(
                said.contains(&format!("    account/{account}  spare=-1\n")),
                "{said}"
            );
        }
    }

    /// RFC-0087's Falsifier, second paragraph, on the reference case. An entry over the group's
    /// layer alone used to mark `holdings`' count, which answers a different question than the
    /// site's limit (#2769). The two ceilings share no name, so it now pairs neither, and every
    /// norm of the two layers on an account is an overlap.
    #[test]
    fn an_entry_over_the_layer_alone_marks_neither_measure() {
        let example = inventory();
        let root = example.path();
        let binding = root.join(".yidam/intersections/ceilings.toml");
        let text = std::fs::read_to_string(&binding).unwrap();
        let narrowed = "over = \"fleet-controls:control/holding-ceiling\"\n";
        assert!(text.contains(narrowed), "{text}");
        std::fs::write(
            &binding,
            text.replace(narrowed, "over = \"fleet-controls\"\n"),
        )
        .unwrap();

        let report = ceilings_json(&root);
        for norm in ["control/holding-ceiling", "control/holdings"] {
            for q in quantities(&report, norm).as_array().unwrap() {
                assert!(q.get("preempted_by").is_none(), "{norm}: {report:#}");
            }
        }
        let norms = [
            "fleet-controls:control/holding-ceiling",
            "fleet-controls:control/holdings",
            "site-controls:rule/custody-limit",
        ];
        assert_eq!(
            overlap_set(&report)["account/platform-prod"],
            s(&norms),
            "{report:#}"
        );
    }

    /// Each rule corpus's measure over its own fixtures, computed from the parameter it holds.
    #[test]
    fn each_reference_rule_corpus_measures_its_fixtures_from_its_parameter() {
        for (corpus, norm, rows) in [
            (
                "fleet-controls",
                "control/holding-ceiling",
                &[
                    "    orphan:",
                    "      owner/o1  headroom=2",
                    "    shared:",
                    "      owner/o1  headroom=1",
                    "      owner/o2  headroom=2",
                ][..],
            ),
            (
                "site-controls",
                "rule/custody-limit",
                &[
                    "    handover:",
                    "      custodian/c1  spare=0",
                    "      custodian/c2  spare=-1",
                ][..],
            ),
        ] {
            let example = crate::common::Example::materialize(corpus);
            let said = intersect(&example.path(), &["check"]).ok().said();
            let after = said
                .split(&format!("  {norm}\n"))
                .nth(1)
                .unwrap_or_else(|| panic!("{said}"));
            let got: Vec<&str> = after.lines().skip(1).take(rows.len()).collect();
            assert_eq!(got, rows, "{corpus}: {said}");
        }
    }
}
