//! `yidam intersect diff`, end to end (RFC-0085 Phase 2, #2339).
//!
//! The world is `intersect.rs`'s: a host holding the subject corpus and the `evidence`
//! binding, and a rule corpus pinned at a commit and installed. Here the host is also a git
//! repository, and each test makes one change to it as a commit and reads the binding at both
//! ends. The binding binds `filing` and `exhibit`, so three nodes are bound at genesis:
//! `filing/motion`, `filing/brief` and `exhibit/deed`. `memo/note` is not.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::common::git::{git, git_at, FIXTURE_DATE};
use crate::common::{run, Run};
use crate::intersect::{commit_rules_again, pinned_world, repin, world, write};

fn commit(dir: &Path, subject: &str) {
    git(dir, &["add", "-A"]);
    git_at(
        dir,
        &["commit", "-q", "--no-gpg-sign", "-m", subject],
        FIXTURE_DATE,
    );
}

/// The pinned world with the host committed as its own repository. Returns the world and the
/// host.
fn diff_world() -> (tempfile::TempDir, PathBuf) {
    let (tmp, root, _) = pinned_world();
    write(&root, ".gitignore", ".yidam/tonpa/*/\n");
    crate::common::git::init(&root, "fixture@yidam.test", "Fixture");
    commit(&root, "genesis: host");
    (tmp, root)
}

fn diff(root: &Path, range: &str, format: &[&str]) -> Run {
    let mut argv = vec![
        "intersect",
        "--root",
        root.to_str().unwrap(),
        "diff",
        "evidence",
        range,
    ];
    argv.extend_from_slice(format);
    run(root, &argv)
}

fn diff_json(root: &Path, range: &str) -> Value {
    diff(root, range, &["--format", "json"]).ok().json()
}

/// The one layer's `nodes.<key>` rows, each spelled as one string.
fn rows(report: &Value, key: &str) -> Vec<String> {
    let nodes = &report["layers"][0]["nodes"];
    nodes[key]
        .as_array()
        .unwrap_or_else(|| panic!("no nodes.{key}: {report:#}"))
        .iter()
        .map(|r| match key {
            "moved" => format!(
                "{} -> {}",
                r["from"].as_str().unwrap(),
                r["to"].as_str().unwrap()
            ),
            "unresolved_moves" => format!(
                "{} <- {} ({})",
                r["node"].as_str().unwrap(),
                r["moved_from"].as_str().unwrap(),
                r["reason"].as_str().unwrap()
            ),
            _ => format!(
                "{} ({})",
                r["node"].as_str().unwrap(),
                r["reason"].as_str().unwrap()
            ),
        })
        .collect()
}

fn carried(report: &Value) -> u64 {
    report["layers"][0]["nodes"]["carried"].as_u64().unwrap()
}

/// A node added and a node removed, as one commit.
fn add_and_remove(root: &Path) {
    write(
        root,
        ".yidam/corpus/filing/reply.yml",
        "class: filing\nlabel: Reply\ndescription: A reply.\n",
    );
    std::fs::remove_file(root.join(".yidam/corpus/memo/note.yml")).unwrap();
    std::fs::remove_file(root.join(".yidam/corpus/exhibit/deed.yml")).unwrap();
    write(
        root,
        ".yidam/corpus/filing/motion.yml",
        "class: filing\nlabel: Motion\ndescription: A motion.\nproperties:\n  status: settled\n",
    );
}

/// The seats and the node listing, in JSON and in text.
#[test]
fn diff_lists_the_seats_and_each_layers_nodes() {
    let (_tmp, root) = diff_world();
    let pin = crate::common::git::out(&root.join("../rules"), &["rev-parse", "HEAD"]);
    add_and_remove(&root);
    commit(&root, "feat: a reply, and the deed withdrawn");

    let report = diff_json(&root, "HEAD~1..HEAD");
    assert_eq!(report["intersection"], "evidence");
    assert_eq!(
        report["head"],
        crate::common::git::out(&root, &["rev-parse", "HEAD"]).as_str()
    );
    assert_eq!(
        report["base"],
        crate::common::git::out(&root, &["rev-parse", "HEAD~1"]).as_str()
    );
    let seats = report["seats"].as_array().unwrap();
    assert_eq!(seats.len(), 3, "{report:#}");
    assert_eq!(seats[0]["seat"], "binding");
    assert_eq!(seats[0]["moved"], false);
    assert_eq!(seats[1]["seat"], "subject");
    assert_eq!(seats[1]["corpus"], ".");
    assert_eq!(seats[1]["moved"], true);
    assert_eq!(seats[2]["seat"], "layer");
    assert_eq!(seats[2]["name"], "rules");
    assert_eq!(seats[2]["role"], "evidence");
    assert_eq!(seats[2]["moved"], false);
    assert_eq!(seats[2]["pin"]["base"], pin.as_str());
    assert_eq!(seats[2]["pin"]["head"], pin.as_str());

    assert_eq!(report["layers"][0]["name"], "rules");
    // `memo/note` left too, and is not bound, so the layer does not list it.
    assert_eq!(rows(&report, "entered"), ["filing/reply (added)"]);
    assert_eq!(rows(&report, "left"), ["exhibit/deed (removed)"]);
    assert!(rows(&report, "moved").is_empty());
    assert!(rows(&report, "unresolved_moves").is_empty());
    assert_eq!(carried(&report), 2);

    let text = diff(&root, "HEAD~1..HEAD", &[]).ok().stdout.clone();
    for line in [
        "seats:",
        "  binding  unchanged",
        "  subject .  moved",
        &format!("  layer rules (rules, role evidence)  unchanged  pin {pin}"),
        "layer rules:",
        "  entered  filing/reply (added)",
        "  left     exhibit/deed (removed)",
        "  carried  2",
    ] {
        assert!(text.contains(line), "no `{line}` in:\n{text}");
    }

    // An unchanged pair has nothing to list, and says so.
    let same = diff(&root, "HEAD..HEAD", &[]).ok().stdout.clone();
    assert!(
        same.contains("  subject .  unchanged") && same.contains("no bound node entered"),
        "{same}"
    );
}

/// A change to the binding is a seat that moved, and a class it stops binding takes its
/// nodes out of the layer without removing them from the corpus.
#[test]
fn a_class_the_binding_stops_binding_leaves_as_unbound() {
    let (_tmp, root) = diff_world();
    let binding = root.join(".yidam/intersections/evidence.toml");
    let text = std::fs::read_to_string(&binding).unwrap();
    std::fs::write(&binding, text.replace("source = [\"exhibit\"]\n", "")).unwrap();
    commit(&root, "fix: the evidence binding reads no exhibit");

    let report = diff_json(&root, "HEAD~1..");
    assert_eq!(report["seats"][0]["moved"], true, "{report:#}");
    assert_eq!(report["seats"][1]["moved"], false, "{report:#}");
    assert_eq!(rows(&report, "left"), ["exhibit/deed (unbound)"]);
    assert!(rows(&report, "entered").is_empty());
    assert_eq!(carried(&report), 2);
}

/// A host whose root is below the git top level reads both states from its own prefix.
#[test]
fn a_host_below_the_git_top_level_reads_both_states() {
    let (tmp, root, _) = pinned_world();
    let top = tmp.path();
    write(top, ".gitignore", "rules/\nhost/.yidam/tonpa/*/\n");
    crate::common::git::init(top, "fixture@yidam.test", "Fixture");
    commit(top, "genesis: host, below the top");
    add_and_remove(&root);
    commit(top, "feat: a reply, and the deed withdrawn");

    let report = diff_json(&root, "HEAD~1..HEAD");
    assert_eq!(
        rows(&report, "entered"),
        ["filing/reply (added)"],
        "{report:#}"
    );
    assert_eq!(rows(&report, "left"), ["exhibit/deed (removed)"]);
    assert_eq!(carried(&report), 2);
}

/// `yidam rename` writes `moved-from:`, and the renamed node is one node: one `moved` row and
/// neither an `entered` nor a `left`. Without the line it is two nodes, one of each.
#[test]
fn a_rename_is_one_moved_row_and_without_its_line_two() {
    let (_tmp, root) = diff_world();
    run(&root, &["rename", "filing/brief", "filing/summary"]).ok();
    let moved = root.join(".yidam/corpus/filing/summary.yml");
    assert!(
        std::fs::read_to_string(&moved)
            .unwrap()
            .contains("moved-from: ../filing/brief.yml"),
        "rename wrote no moved-from line"
    );
    commit(&root, "fix: the brief is a summary");

    let report = diff_json(&root, "HEAD~1..HEAD");
    assert_eq!(
        rows(&report, "moved"),
        ["filing/brief -> filing/summary"],
        "{report:#}"
    );
    assert!(rows(&report, "entered").is_empty(), "{report:#}");
    assert!(rows(&report, "left").is_empty(), "{report:#}");
    assert_eq!(carried(&report), 2);
    let text = diff(&root, "HEAD~1..HEAD", &[]).ok().stdout.clone();
    assert!(
        text.contains("  moved    filing/brief -> filing/summary"),
        "{text}"
    );

    let kept: String = std::fs::read_to_string(&moved)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with("moved-from:"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&moved, kept).unwrap();
    commit(&root, "fix: the summary forgets where it came from");

    let report = diff_json(&root, "HEAD~2..HEAD");
    assert!(rows(&report, "moved").is_empty(), "{report:#}");
    assert_eq!(rows(&report, "entered"), ["filing/summary (added)"]);
    assert_eq!(rows(&report, "left"), ["filing/brief (removed)"]);
}

/// A copy that names the node it was copied from, which is still there, is a second node:
/// listed `still-at-head`, entered, and not a move.
#[test]
fn a_copy_is_listed_still_at_head_and_is_not_a_move() {
    let (_tmp, root) = diff_world();
    write(
        &root,
        ".yidam/corpus/filing/copy.yml",
        "class: filing\nlabel: Brief\ndescription: A brief.\nmoved-from: ../filing/brief.yml\n",
    );
    commit(&root, "feat: a copy of the brief");

    let report = diff_json(&root, "HEAD~1..HEAD");
    assert_eq!(
        rows(&report, "unresolved_moves"),
        ["filing/copy <- filing/brief (still-at-head)"],
        "{report:#}"
    );
    assert!(rows(&report, "moved").is_empty());
    assert_eq!(rows(&report, "entered"), ["filing/copy (added)"]);
    assert!(rows(&report, "left").is_empty());
    assert_eq!(carried(&report), 3);
    let text = diff(&root, "HEAD~1..HEAD", &[]).ok().stdout.clone();
    assert!(
        text.contains("  unresolved move  filing/copy moved-from filing/brief (still-at-head)"),
        "{text}"
    );
}

/// A live path seat has no state at a past commit, and is refused by name.
#[test]
fn a_live_path_seat_is_refused_by_name() {
    let tmp = world();
    let root = tmp.path().join("host");
    crate::common::git::init(&root, "fixture@yidam.test", "Fixture");
    commit(&root, "genesis: host");
    add_and_remove(&root);
    commit(&root, "feat: a reply");

    let out = diff(&root, "HEAD~1..HEAD", &[]);
    out.failed();
    assert!(
        out.stderr
            .contains("the layer `rules` is a live path dependency")
            && out.stderr.contains("a working tree is not a pin"),
        "{}",
        out.stderr
    );
}

/// A dependency seat whose pin differs between the two states is refused by name, pointing
/// at the phase that reads one.
#[test]
fn a_dependency_seat_whose_pin_moved_is_refused_by_name() {
    let (tmp, root) = diff_world();
    let rules = tmp.path().join("rules");
    let before = crate::common::git::out(&rules, &["rev-parse", "HEAD"]);
    write(
        &rules,
        ".yidam/corpus/norm/unsourced.yml",
        "class: norm\nlabel: unsourced\ndescription: unsourced\nproperties:\n  selects: 'claim'\n",
    );
    let after = commit_rules_again(&rules, "feat: a norm");
    repin(&root, &after);
    commit(&root, "chore: rules moved");

    let out = diff(&root, "HEAD~1..HEAD", &[]);
    out.failed();
    assert!(
        out.stderr
            .contains(&format!("the layer `rules` is pinned at {before} at"))
            && out.stderr.contains(&format!("and at {after} at"))
            && out.stderr.contains("#2343"),
        "{}",
        out.stderr
    );

    // The head alone, against itself, is read from the copy now installed.
    diff_json(&root, "HEAD..HEAD");
    // The base alone is not: its lock pins a copy no longer installed.
    let out = diff(&root, "HEAD~1..HEAD~1", &[]);
    out.failed();
    assert!(
        out.stderr.contains("the layer `rules` is pinned at")
            && out.stderr.contains("is not that pin"),
        "{}",
        out.stderr
    );
}

/// A range that is not `<base>..<head>`, and a binding absent at one end, are refused.
#[test]
fn a_range_and_a_binding_must_be_readable_at_both_ends() {
    let (_tmp, root) = diff_world();
    let out = diff(&root, "HEAD", &[]);
    out.failed();
    assert!(out.stderr.contains("is not a range"), "{}", out.stderr);

    let out = run(
        &root,
        &[
            "intersect",
            "--root",
            root.to_str().unwrap(),
            "diff",
            "absent",
            "HEAD..HEAD",
        ],
    );
    out.failed();
    assert!(
        out.stderr.contains("no binding `absent` at HEAD"),
        "{}",
        out.stderr
    );
}

// ── the report contract ──────────────────────────────────────────────────────

/// `report_goldens` reaches none of this, for `intersect run`'s reason. So every path the
/// report emits is held to report.schema.json here, both ways.
#[test]
fn every_emitted_diff_field_is_declared_in_the_schema() {
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(
            crate::common::repo_root()
                .join("yidam/sdks/parity/fixtures/reports/report.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();

    let (_tmp, root) = diff_world();
    add_and_remove(&root);
    commit(&root, "feat: a reply, and the deed withdrawn");
    run(&root, &["rename", "filing/brief", "filing/summary"]).ok();
    write(
        &root,
        ".yidam/corpus/filing/copy.yml",
        "class: filing\nlabel: Motion\ndescription: A motion.\nmoved-from: ../filing/motion.yml\n",
    );
    commit(&root, "feat: a summary, and a copy of the motion");
    let report = diff_json(&root, "HEAD~2..HEAD");

    let mut emitted = std::collections::BTreeSet::new();
    crate::common::paths_of(&report, "", &mut emitted);
    for path in &emitted {
        assert!(
            crate::common::declares(&schema, path),
            "`intersect diff` emits `{path}`, which report.schema.json does not declare"
        );
    }
    let expected = [
        "intersection",
        "base",
        "head",
        "seats",
        "seats[].seat",
        "seats[].name",
        "seats[].corpus",
        "seats[].role",
        "seats[].moved",
        "seats[].pin",
        "seats[].pin.base",
        "seats[].pin.head",
        "layers",
        "layers[].name",
        "layers[].nodes",
        "layers[].nodes.entered",
        "layers[].nodes.entered[].node",
        "layers[].nodes.entered[].reason",
        "layers[].nodes.left",
        "layers[].nodes.left[].node",
        "layers[].nodes.left[].reason",
        "layers[].nodes.moved",
        "layers[].nodes.moved[].from",
        "layers[].nodes.moved[].to",
        "layers[].nodes.carried",
        "layers[].nodes.unresolved_moves",
        "layers[].nodes.unresolved_moves[].node",
        "layers[].nodes.unresolved_moves[].moved_from",
        "layers[].nodes.unresolved_moves[].reason",
    ];
    let missing: Vec<&&str> = expected.iter().filter(|p| !emitted.contains(**p)).collect();
    assert!(missing.is_empty(), "not emitted: {missing:?}\n{report:#}");
}
