//! `yidam intersect diff`, end to end (RFC-0085 Phases 2 to 5, #2339 to #2342).
//!
//! The world is `intersect.rs`'s: a host holding the subject corpus and the `evidence`
//! binding, and a rule corpus pinned at a commit and installed. Here the host is also a git
//! repository, and each test makes one change to it as a commit and reads the binding at both
//! ends. The binding binds `filing` and `exhibit`, so three nodes are bound at genesis:
//! `filing/motion`, `filing/brief` and `exhibit/deed`. `memo/note` is not.
//!
//! The transitions (Phase 3) are read in [`judged_diff_world`], where three norms are judged
//! by [`SOURCED`]: a claim is satisfied when it rests on a source, and violated when not.
//! `filing/motion` cites `exhibit/deed`, so it is satisfied; `filing/brief` is violated.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::common::git::{git, git_at, FIXTURE_DATE};
use crate::common::{run, Run};
use crate::intersect::{
    bind_witness, commit_rules_again, judged, pin_release, pinned_world, reads, repin,
    share_a_name, unread, world, write, LATER, READS_FIRST,
};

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
    diff_of(root, "evidence", range, format)
}

/// [`diff`] of the binding `name`.
fn diff_of(root: &Path, name: &str, range: &str, format: &[&str]) -> Run {
    let mut argv = vec![
        "intersect",
        "--root",
        root.to_str().unwrap(),
        "diff",
        name,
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

/// The one layer's `links.<key>` rows, each spelled as one string.
fn links(report: &Value, key: &str) -> Vec<String> {
    report["layers"][0]["links"][key]
        .as_array()
        .unwrap_or_else(|| panic!("no links.{key}: {report:#}"))
        .iter()
        .map(|r| {
            format!(
                "{} {} -> {} ({})",
                r["relationship"].as_str().unwrap(),
                r["from"].as_str().unwrap(),
                r["to"].as_str().unwrap(),
                r["reason"].as_str().unwrap()
            )
        })
        .collect()
}

/// The one layer's `values` rows, each spelled as one string.
fn values(report: &Value) -> Vec<String> {
    report["layers"][0]["values"]
        .as_array()
        .unwrap_or_else(|| panic!("no values: {report:#}"))
        .iter()
        .map(|r| {
            format!(
                "{} {}: {} -> {}",
                r["node"].as_str().unwrap(),
                r["term"].as_str().unwrap(),
                r["before"],
                r["after"]
            )
        })
        .collect()
}

/// The binding without its `rests-on` relationship.
fn unbind_rests_on(root: &Path) {
    let binding = root.join(".yidam/intersections/evidence.toml");
    let text = std::fs::read_to_string(&binding).unwrap();
    let at = text.find("[layers.relationships.rests-on]").unwrap();
    std::fs::write(&binding, &text[..at]).unwrap();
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
    // `rests-on` lands on a source, so it goes with the class.
    std::fs::write(
        &binding,
        text.replace("source = [\"exhibit\"]\n", "")
            .replace(UNBOUND_RESTS_ON, ""),
    )
    .unwrap();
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
    // The moved node is carried too: `motion`, `deed`, and the brief under its new name.
    assert_eq!(carried(&report), 3);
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

/// The rules are what changed (Phase 6, #2343): the host's lock moves the pinned `rules`
/// layer to a commit where three norms are judged, and the subject does not change. The layer
/// is the one seat that moved, each state reads `rules` at its own pin, and every transition
/// is one the new rules cause. With no copy installed at all, both pins are read from the
/// sibling and the report is the same.
#[test]
fn a_rules_pin_that_moved_reports_the_transitions_the_new_rules_cause() {
    let (tmp, root) = diff_world();
    let rules = tmp.path().join("rules");
    let before = crate::common::git::out(&rules, &["rev-parse", "HEAD"]);
    judge_all(tmp.path(), &root, SOURCED);
    let after = crate::common::git::out(&rules, &["rev-parse", "HEAD"]);

    let report = diff_json(&root, "HEAD~1..HEAD");
    let moved: Vec<(&str, bool)> = report["seats"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["seat"].as_str().unwrap(), s["moved"].as_bool().unwrap()))
        .collect();
    assert_eq!(
        moved,
        [("binding", false), ("subject", false), ("layer", true)],
        "{report:#}"
    );
    assert_eq!(report["seats"][2]["pin"]["base"], before.as_str());
    assert_eq!(report["seats"][2]["pin"]["head"], after.as_str());
    // The subject did not change: no node entered, left or moved.
    assert!(rows(&report, "entered").is_empty() && rows(&report, "left").is_empty());
    assert_eq!(carried(&report), 3, "{report:#}");
    // Every transition is the rules': a norm judged at `head` that `base` did not evaluate.
    assert_eq!(
        verdict_rows(&report, "norm/claims"),
        [
            "filing/brief: null -> violated (not-evaluated)",
            "filing/motion: null -> satisfied (not-evaluated)"
        ],
        "{report:#}"
    );
    assert_eq!(
        verdict_rows(&report, "norm/sourced"),
        ["exhibit/deed: null -> violated (not-evaluated)"]
    );
    assert_eq!(
        verdict_rows(&report, "norm/settled"),
        ["filing/motion: null -> satisfied (not-evaluated)"]
    );
    let text = diff(&root, "HEAD~1..HEAD", &[]).ok().stdout.clone();
    assert!(
        text.contains(&before[..7]) && text.contains(&after[..7]),
        "{text}"
    );

    // No copy installed: both pins are read at the sibling, and nothing is written there.
    std::fs::remove_dir_all(root.join(".yidam/tonpa/rules")).unwrap();
    let again = diff_json(&root, "HEAD~1..HEAD");
    assert_eq!(again, report);
    assert!(!root.join(".yidam/tonpa/rules").exists());
}

/// Each state's read is held to that state's own lock. A lock whose export hash is not the
/// export at its pin fails the state that names it, and so does one whose corpus digest is
/// not the corpus at its pin; each message names the lock's commit.
#[test]
fn each_state_is_read_against_its_own_lock() {
    let (tmp, root) = diff_world();
    let rules = tmp.path().join("rules");
    write(&rules, "export.json", "{\"norms\": 6}\n");
    write(
        &rules,
        ".yidam/corpus/norm/unsourced.yml",
        "class: norm\nlabel: unsourced\ndescription: unsourced\nproperties:\n  selects: 'claim'\n",
    );
    let after = commit_rules_again(&rules, "feat: a norm, and its export");
    write(
        &root,
        ".yidam/tonpa.toml",
        &format!(
            "[dependencies.rules]\npath = \"../rules\"\nrev = \"{after}\"\nexport = \"export.json\"\n"
        ),
    );
    let r = run(&root, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    commit(&root, "chore: rules moved, with an export");
    // The control: both states read.
    diff_json(&root, "HEAD~1..HEAD");

    // An export hash that is not the export at the pin.
    let lock_path = root.join(".yidam/tonpa/tonpa.lock");
    let lock = std::fs::read_to_string(&lock_path).unwrap();
    let want = yidam::deps::sha256_hex(b"{\"norms\": 6}\n");
    assert!(lock.contains(&want), "{lock}");
    std::fs::write(&lock_path, lock.replace(&want, &"0".repeat(64))).unwrap();
    commit(&root, "chore: a tampered export hash");
    let tampered = crate::common::git::out(&root, &["rev-parse", "--short=7", "HEAD"]);
    let out = diff(&root, "HEAD~2..HEAD", &[]);
    out.failed();
    assert!(
        out.stderr.contains(&format!(
            "reading the layer `rules` at {after}, the pin tonpa.lock at HEAD ({tampered})"
        )) && out.stderr.contains("rules's export export.json at")
            && out.stderr.contains("does not match tonpa.lock"),
        "{}",
        out.stderr
    );

    // A corpus digest that is not the corpus at the pin, at `base` this time.
    let genesis_lock = crate::common::git::out(&root, &["show", "HEAD~2:.yidam/tonpa/tonpa.lock"]);
    let digest = genesis_lock
        .lines()
        .find_map(|l| l.strip_prefix("sha256 = \""))
        .map(|l| l.trim_end_matches('"').to_string())
        .unwrap_or_else(|| panic!("no sha256 in {genesis_lock}"));
    std::fs::write(
        &lock_path,
        genesis_lock.replace(&digest, &"0".repeat(64)) + "\n",
    )
    .unwrap();
    let toml = crate::common::git::out(&root, &["show", "HEAD~2:.yidam/tonpa.toml"]);
    std::fs::write(root.join(".yidam/tonpa.toml"), toml + "\n").unwrap();
    commit(&root, "chore: a tampered corpus digest");
    let tampered = crate::common::git::out(&root, &["rev-parse", "--short=7", "HEAD"]);
    let out = diff(&root, "HEAD..HEAD~2", &[]);
    out.failed();
    assert!(
        out.stderr
            .contains(&format!("the pin tonpa.lock at HEAD ({tampered})"))
            && out.stderr.contains("does not match tonpa.lock"),
        "{}",
        out.stderr
    );
}

/// #3287: a commit whose lock is in a later format is refused by that format, under the release
/// its own pin names.
#[test]
fn a_state_whose_lock_is_in_a_later_format_is_refused() {
    let (_tmp, root) = diff_world();
    write(
        &root,
        ".yidam/tonpa/tonpa.lock",
        "format_version = 2\npackage = \"elsewhere\"\n",
    );
    crate::intersect::pin_release(&root, crate::intersect::LATER);
    commit(&root, "chore: a later yidam's lock");
    let at = crate::common::git::out(&root, &["rev-parse", "--short=7", "HEAD"]);
    let out = diff(&root, "HEAD~1..HEAD", &[]);
    assert_eq!(out.code, 2, "{}", out.stderr);
    for wanted in [
        "is in format 2, and this yidam reads format 1",
        at.as_str(),
        &format!("install {}", crate::intersect::LATER),
    ] {
        assert!(out.stderr.contains(wanted), "no {wanted}: {}", out.stderr);
    }
}

/// A subject that is a dependency, moved between two pins, is the same reading with the
/// seats swapped: the subject seat moved, and its nodes are joined across the two pins.
#[test]
fn a_subject_pin_that_moved_is_read_at_both_pins() {
    let (tmp, root) = diff_world();
    let court = tmp.path().join("court");
    crate::common::copy_tree(&root.join(".yidam/corpus"), &court.join(".yidam/corpus"));
    let first = crate::intersect::commit_rules(&court);
    let rules = crate::common::git::out(&tmp.path().join("rules"), &["rev-parse", "HEAD"]);
    let pin = |court_rev: &str| {
        write(
            &root,
            ".yidam/tonpa.toml",
            &format!(
                "[dependencies.rules]\npath = \"../rules\"\nrev = \"{rules}\"\n\n\
                 [dependencies.court]\npath = \"../court\"\nrev = \"{court_rev}\"\n"
            ),
        );
        let r = run(&root, &["tonpa", "install"]);
        assert_eq!(r.code, 0, "{}", r.stderr);
    };
    pin(&first);
    let binding = root.join(".yidam/intersections/evidence.toml");
    let text = std::fs::read_to_string(&binding).unwrap();
    std::fs::write(
        &binding,
        text.replacen("corpus = \".\"", "corpus = \"court\"", 1),
    )
    .unwrap();
    commit(&root, "chore: the subject is court");

    add_and_remove(&court);
    let second = commit_rules_again(&court, "feat: a reply");
    pin(&second);
    commit(&root, "chore: court moved");

    let report = diff_json(&root, "HEAD~1..HEAD");
    let subject = &report["seats"][1];
    assert_eq!(subject["corpus"], "court", "{report:#}");
    assert_eq!(subject["moved"], true, "{report:#}");
    assert_eq!(subject["pin"]["base"], first.as_str());
    assert_eq!(subject["pin"]["head"], second.as_str());
    assert_eq!(report["seats"][2]["moved"], false, "{report:#}");
    assert_eq!(rows(&report, "entered"), ["filing/reply (added)"]);
    assert_eq!(rows(&report, "left"), ["exhibit/deed (removed)"]);
}

/// A fetched bundle carries no history, and one copy is installed: a bundle pin that moved is
/// refused at the state the installed copy is not, naming the archive that is missing (RFC-0085
/// open question 6). The state the copy is still reads.
#[test]
fn a_moved_bundle_pin_is_refused_naming_the_archive_it_is_missing() {
    let (_tmp, root) = diff_world();
    let copy = root.join(".yidam/tonpa/court");
    crate::common::copy_tree(&root.join(".yidam/corpus"), &copy.join("corpus"));
    crate::common::lock_bundle(&root, "court", "abc1234");
    let lock = |root: &Path| {
        let text = std::fs::read_to_string(root.join(".yidam/tonpa/tonpa.lock")).unwrap();
        let sha = text
            .split("name = \"court\"")
            .nth(1)
            .and_then(|t| t.lines().find_map(|l| l.strip_prefix("sha256 = \"")))
            .map(|l| l.trim_end_matches('"').to_string())
            .unwrap_or_else(|| panic!("no court entry in {text}"));
        sha
    };
    let archive = lock(&root);
    let binding = root.join(".yidam/intersections/evidence.toml");
    let text = std::fs::read_to_string(&binding).unwrap();
    std::fs::write(
        &binding,
        text.replacen("corpus = \".\"", "corpus = \"court\"", 1),
    )
    .unwrap();
    commit(&root, "chore: the subject is a bundle");

    write(
        &copy,
        "corpus/filing/reply.yml",
        "class: filing\nlabel: Reply\ndescription: A reply.\n",
    );
    crate::common::lock_bundle(&root, "court", "def5678");
    commit(&root, "chore: the bundle moved");
    let base = crate::common::git::out(&root, &["rev-parse", "--short=7", "HEAD~1"]);

    let out = diff(&root, "HEAD~1..HEAD", &[]);
    out.failed();
    assert!(
        out.stderr.contains(&format!(
            "the subject `court` is a fetched bundle pinned at abc1234 by tonpa.lock at HEAD~1 \
             ({base})"
        )) && out.stderr.contains(&format!(
            "Missing: the archive http://127.0.0.1:1/court.yiz with sha256 {archive}"
        )),
        "{}",
        out.stderr
    );
    // `head` is the installed copy, and reads.
    diff_json(&root, "HEAD..HEAD");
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

/// A name gone at one end is the verdict `intersect check` gives there, naming the state.
#[test]
fn a_binding_that_names_something_gone_at_one_end_is_a_verdict() {
    let (_tmp, root) = diff_world();
    let schema = root.join(".yidam/corpus/exhibit.ont.yml");
    let text = std::fs::read_to_string(&schema).unwrap();
    std::fs::remove_file(&schema).unwrap();
    std::fs::write(
        root.join(".yidam/corpus/item.ont.yml"),
        text.replace("class: exhibit", "class: item"),
    )
    .unwrap();
    commit(&root, "revise: rename a class");
    let out = diff(&root, "HEAD~1..HEAD", &[]);
    out.refuted();
    assert!(out.stderr.contains("at head ("), "{}", out.stderr);
    assert!(
        out.stderr.contains("`exhibit` is not a class"),
        "{}",
        out.stderr
    );
}

// ── links and values (RFC-0085 §5, #2341) ─────────────────────────────────────

const MOTION_CITING: &str = "class: filing\nlabel: Motion\ndescription: A motion.\nproperties:\n  status: settled\nlinks:\n  - target: ../exhibit/deed.yml\n    relationship: cites\n";

/// A node that a bound link lands on is removed: the link is lost, `endpoint-left`, under the
/// role's name for it. The motion's file still writes the edge, and the role does not care.
#[test]
fn removing_the_node_a_bound_link_lands_on_loses_it_with_endpoint_left() {
    let (_tmp, root) = diff_world();
    std::fs::remove_file(root.join(".yidam/corpus/exhibit/deed.yml")).unwrap();
    commit(&root, "fix: the deed withdrawn");

    let report = diff_json(&root, "HEAD~1..HEAD");
    assert_eq!(
        links(&report, "lost"),
        ["rests-on filing/motion -> exhibit/deed (endpoint-left)"],
        "{report:#}"
    );
    assert!(links(&report, "gained").is_empty(), "{report:#}");
    assert!(values(&report).is_empty(), "{report:#}");
    let text = diff(&root, "HEAD~1..HEAD", &[]).ok().stdout.clone();
    assert!(
        text.contains("  link lost    rests-on filing/motion -> exhibit/deed (endpoint-left)"),
        "{text}"
    );
}

/// Both ends stay and the `links:` entry goes: `link-removed`. Writing it back is a gain.
#[test]
fn deleting_the_links_entry_with_both_ends_present_loses_it_with_link_removed() {
    let (_tmp, root) = diff_world();
    write(
        &root,
        ".yidam/corpus/filing/motion.yml",
        "class: filing\nlabel: Motion\ndescription: A motion.\nproperties:\n  status: settled\n",
    );
    commit(&root, "fix: the motion cites nothing");

    let report = diff_json(&root, "HEAD~1..HEAD");
    assert_eq!(
        links(&report, "lost"),
        ["rests-on filing/motion -> exhibit/deed (link-removed)"],
        "{report:#}"
    );
    assert_eq!(rows(&report, "left"), Vec::<String>::new());

    write(&root, ".yidam/corpus/filing/motion.yml", MOTION_CITING);
    commit(&root, "fix: the motion cites the deed again");
    let report = diff_json(&root, "HEAD~1..HEAD");
    assert!(links(&report, "lost").is_empty(), "{report:#}");
    assert_eq!(
        links(&report, "gained"),
        ["rests-on filing/motion -> exhibit/deed (link-added)"],
        "{report:#}"
    );
}

/// A binding that stops binding a relationship loses every link over it, and one that starts
/// binding it gains them.
#[test]
fn removing_the_relationship_from_the_binding_loses_every_link_over_it() {
    let (_tmp, root) = diff_world();
    write(
        &root,
        ".yidam/corpus/filing/brief.yml",
        "class: filing\nlabel: Brief\ndescription: A brief.\nlinks:\n  - target: ../exhibit/deed.yml\n    relationship: cites\n",
    );
    commit(&root, "feat: the brief cites the deed too");
    unbind_rests_on(&root);
    commit(&root, "fix: the binding reads no rests-on");

    let report = diff_json(&root, "HEAD~1..HEAD");
    assert_eq!(
        links(&report, "lost"),
        [
            "rests-on filing/brief -> exhibit/deed (relationship-unbound)",
            "rests-on filing/motion -> exhibit/deed (relationship-unbound)"
        ],
        "{report:#}"
    );
    assert!(links(&report, "gained").is_empty(), "{report:#}");
    assert!(rows(&report, "left").is_empty(), "{report:#}");

    // The same pair read the other way is the same two links gained.
    let back = diff_json(&root, "HEAD..HEAD~1");
    assert_eq!(
        links(&back, "gained"),
        [
            "rests-on filing/brief -> exhibit/deed (relationship-bound)",
            "rests-on filing/motion -> exhibit/deed (relationship-bound)"
        ],
        "{back:#}"
    );
    assert!(links(&back, "lost").is_empty(), "{back:#}");
}

/// A node that enters with a link gains it as `endpoint-entered`.
#[test]
fn a_link_from_a_node_that_entered_is_gained_with_endpoint_entered() {
    let (_tmp, root) = diff_world();
    write(
        &root,
        ".yidam/corpus/filing/reply.yml",
        "class: filing\nlabel: Reply\ndescription: A reply.\nlinks:\n  - target: ../exhibit/deed.yml\n    relationship: cites\n",
    );
    commit(&root, "feat: a reply that cites the deed");

    let report = diff_json(&root, "HEAD~1..HEAD");
    assert_eq!(
        links(&report, "gained"),
        ["rests-on filing/reply -> exhibit/deed (endpoint-entered)"],
        "{report:#}"
    );
    assert!(links(&report, "lost").is_empty(), "{report:#}");
}

/// A rename is not a change to a link, whichever end is renamed, and without the
/// `moved-from:` line it is a lost link and a gained one.
#[test]
fn renaming_an_endpoint_with_yidam_rename_lists_no_link() {
    let (_tmp, root) = diff_world();
    run(&root, &["rename", "exhibit/deed", "exhibit/title"]).ok();
    run(&root, &["rename", "filing/motion", "filing/petition"]).ok();
    commit(&root, "fix: both ends of the link are renamed");

    let report = diff_json(&root, "HEAD~1..HEAD");
    assert_eq!(
        rows(&report, "moved"),
        [
            "exhibit/deed -> exhibit/title",
            "filing/motion -> filing/petition"
        ],
        "{report:#}"
    );
    assert!(links(&report, "lost").is_empty(), "{report:#}");
    assert!(links(&report, "gained").is_empty(), "{report:#}");
    assert!(values(&report).is_empty(), "{report:#}");

    // The control: the same names with the declarations deleted are two nodes that left, two
    // that entered, and so the link is lost and gained.
    for file in ["exhibit/title", "filing/petition"] {
        let path = root.join(format!(".yidam/corpus/{file}.yml"));
        let kept: String = std::fs::read_to_string(&path)
            .unwrap()
            .lines()
            .filter(|l| !l.starts_with("moved-from:"))
            .map(|l| format!("{l}\n"))
            .collect();
        std::fs::write(path, kept).unwrap();
    }
    commit(&root, "fix: the renamed nodes forget where they came from");
    let report = diff_json(&root, "HEAD~2..HEAD");
    assert_eq!(
        links(&report, "lost"),
        ["rests-on filing/motion -> exhibit/deed (endpoint-left)"],
        "{report:#}"
    );
    assert_eq!(
        links(&report, "gained"),
        ["rests-on filing/petition -> exhibit/title (endpoint-entered)"],
        "{report:#}"
    );
}

/// A bound property that changed is one value row in the role's term, on a moved node too.
/// An unbound property, an unbound class and a label are not listed.
#[test]
fn a_bound_property_that_changed_is_one_value_row_and_an_unbound_one_is_none() {
    let (_tmp, root) = diff_world();
    write(
        &root,
        ".yidam/corpus/filing/motion.yml",
        &MOTION_CITING.replace("settled", "disputed"),
    );
    commit(&root, "fix: the motion is disputed");
    let report = diff_json(&root, "HEAD~1..HEAD");
    assert_eq!(
        values(&report),
        [r#"filing/motion claim.certainty: "settled" -> "disputed""#],
        "{report:#}"
    );
    assert!(links(&report, "lost").is_empty() && links(&report, "gained").is_empty());
    let text = diff(&root, "HEAD~1..HEAD", &[]).ok().stdout.clone();
    assert!(
        text.contains(r#"  value    filing/motion  claim.certainty  "settled" -> "disputed""#),
        "{text}"
    );

    // `pages` has no entry in the binding, the label is prose, and `memo` is not bound.
    write(
        &root,
        ".yidam/corpus/filing/motion.yml",
        &MOTION_CITING
            .replace("settled", "disputed")
            .replace("A motion.", "A longer motion.")
            .replace("status:", "pages: 12\n  status:"),
    );
    write(
        &root,
        ".yidam/corpus/memo/note.yml",
        "class: memo\nlabel: Note\ndescription: A longer note.\n",
    );
    commit(&root, "fix: an unbound property, a description and a memo");
    let report = diff_json(&root, "HEAD~1..HEAD");
    assert!(values(&report).is_empty(), "{report:#}");

    // A moved node's value is compared across the move, and says where it was.
    run(&root, &["rename", "filing/motion", "filing/petition"]).ok();
    let moved = root.join(".yidam/corpus/filing/petition.yml");
    let text = std::fs::read_to_string(&moved).unwrap();
    std::fs::write(&moved, text.replace("disputed", "settled")).unwrap();
    commit(&root, "fix: the petition is settled");
    let report = diff_json(&root, "HEAD~1..HEAD");
    assert_eq!(
        values(&report),
        [r#"filing/petition claim.certainty: "disputed" -> "settled""#],
        "{report:#}"
    );
    assert_eq!(
        report["layers"][0]["values"][0]["was"], "filing/motion",
        "{report:#}"
    );
    assert!(links(&report, "lost").is_empty(), "{report:#}");
}

// ── transitions (Phase 3) ────────────────────────────────────────────────────

/// The binding's `rests-on` section: without it the relationship is unbound.
const UNBOUND_RESTS_ON: &str =
    "[layers.relationships.rests-on]\nrelationship = \"cites\"\ndirection = \"same\"\n";

/// Satisfied of a claim that rests on a source, violated of one that does not.
const SOURCED: &str = r#"package norm

import rego.v1

rests(t) if {
	some n in input.nodes
	n.id == t
	some l in n.links
	l.relationship == "rests-on"
}

satisfied contains t if {
	some t in input.selected
	rests(t)
}

violated contains t if {
	some t in input.selected
	not rests(t)
}
"#;

/// Judge `claims`, `sourced` and `settled` by `module` at a new pin, and commit the host.
fn judge_all(tmp: &Path, root: &Path, module: &str) {
    let rules = tmp.join("rules");
    for (name, selects) in [
        ("claims", "claim"),
        ("sourced", "claim -rests-on-> source"),
        ("settled", r#"claim[certainty = "settled"]"#),
    ] {
        judged(&rules, name, selects, "judged.rego", module);
    }
    let sha = commit_rules_again(&rules, "feat: three norms judged");
    repin(root, &sha);
    commit(root, "chore: the rules judge three norms");
}

/// [`diff_world`], with three norms judged by [`SOURCED`] at the pin.
fn judged_diff_world() -> (tempfile::TempDir, PathBuf) {
    let (tmp, root) = diff_world();
    judge_all(tmp.path(), &root, SOURCED);
    (tmp, root)
}

/// One norm's transitions.
fn norm<'a>(report: &'a Value, norm: &str) -> &'a Value {
    report["norms"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["norm"] == norm)
        .unwrap_or_else(|| panic!("no transitions for {norm}: {report:#}"))
}

/// A norm's verdict rows, each spelled `node: from -> to (reason)`.
fn verdict_rows(report: &Value, name: &str) -> Vec<String> {
    norm(report, name)["verdicts"]
        .as_array()
        .unwrap_or_else(|| panic!("no verdicts for {name}: {report:#}"))
        .iter()
        .map(|r| {
            let side = |v: &Value| v.as_str().unwrap_or("null").to_string();
            let mut row = format!(
                "{}: {} -> {}",
                r["node"].as_str().unwrap(),
                side(&r["from"]),
                side(&r["to"])
            );
            if let Some(was) = r["was"].as_str() {
                row = format!("{row} [was {was}]");
            }
            if let Some(reason) = r["reason"].as_str() {
                row = format!("{row} ({reason})");
            }
            row
        })
        .collect()
}

/// A norm's `applies.<key>` rows, each spelled `node (reason)`.
fn applied(report: &Value, name: &str, key: &str) -> Vec<String> {
    norm(report, name)["applies"][key]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            format!(
                "{} ({})",
                r["node"].as_str().unwrap(),
                r["reason"].as_str().unwrap()
            )
        })
        .collect()
}

/// Whether nothing about any norm differs, and no gap opened or closed.
#[track_caller]
fn no_transition(report: &Value) {
    for n in report["norms"].as_array().unwrap() {
        assert!(
            n["applies"]["entered"].as_array().unwrap().is_empty()
                && n["applies"]["left"].as_array().unwrap().is_empty()
                && n["verdicts"].as_array().is_none_or(Vec::is_empty)
                && n["quantities"].as_array().is_none_or(Vec::is_empty)
                && n.get("alignment").is_none(),
            "a transition: {n:#}\n{report:#}"
        );
    }
    assert!(
        report["gaps"]["opened"].as_array().unwrap().is_empty()
            && report["gaps"]["closed"].as_array().unwrap().is_empty(),
        "a gap opened or closed: {report:#}"
    );
    assert!(
        report["failures"].as_array().unwrap().is_empty(),
        "{report:#}"
    );
}

/// A commit that removes the source a claim rests on reports that claim `satisfied` to
/// `violated`, and the command still exits zero: a transition to `violated` is a row.
#[test]
fn removing_what_a_claim_rests_on_turns_it_from_satisfied_to_violated() {
    let (_tmp, root) = judged_diff_world();
    std::fs::remove_file(root.join(".yidam/corpus/exhibit/deed.yml")).unwrap();
    commit(&root, "fix: the deed is withdrawn");

    let out = diff(&root, "HEAD~1..HEAD", &["--format", "json"]);
    assert_eq!(
        out.code, 0,
        "a transition to violated failed the command: {}",
        out.stderr
    );
    let report = out.json();
    assert_eq!(
        verdict_rows(&report, "norm/claims"),
        ["filing/motion: satisfied -> violated"],
        "{report:#}"
    );
    assert_eq!(norm(&report, "norm/claims")["unchanged"], 1, "{report:#}");
    assert_eq!(norm(&report, "norm/claims")["applies"]["carried"], 2);
    // `sourced` selects what a claim rests on, and the deed is gone.
    assert_eq!(
        applied(&report, "norm/sourced", "left"),
        ["exhibit/deed (absent)"]
    );
    assert_eq!(
        verdict_rows(&report, "norm/sourced"),
        ["exhibit/deed: violated -> null (absent)"]
    );
    assert!(report["failures"].as_array().unwrap().is_empty());

    let out = diff(&root, "HEAD~1..HEAD", &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    for line in [
        "norms:",
        "  rules norm/claims:",
        "    verdict  filing/motion  satisfied -> violated",
        "    verdicts unchanged 1",
        "    applies  left exhibit/deed (absent)",
        "gaps:",
    ] {
        assert!(out.stdout.contains(line), "no `{line}` in:\n{}", out.stdout);
    }
}

/// Each reason a side has no verdict, from one change that produces it.
#[test]
fn each_reason_says_why_a_side_has_no_verdict() {
    let (_tmp, root) = judged_diff_world();

    // `absent`: the node is not in the subject at `base`.
    write(
        &root,
        ".yidam/corpus/filing/reply.yml",
        "class: filing\nlabel: Reply\ndescription: A reply.\n",
    );
    commit(&root, "feat: a reply");
    let report = diff_json(&root, "HEAD~1..HEAD");
    assert_eq!(
        verdict_rows(&report, "norm/claims"),
        ["filing/reply: null -> violated (absent)"],
        "{report:#}"
    );
    assert_eq!(
        applied(&report, "norm/claims", "entered"),
        ["filing/reply (absent)"]
    );

    // `not-selected`: the motion is bound at `head`, and no longer settled.
    let motion = root.join(".yidam/corpus/filing/motion.yml");
    let text = std::fs::read_to_string(&motion).unwrap();
    std::fs::write(&motion, text.replace("status: settled", "status: disputed")).unwrap();
    commit(&root, "fix: the motion is disputed");
    let report = diff_json(&root, "HEAD~1..HEAD");
    assert_eq!(
        verdict_rows(&report, "norm/settled"),
        ["filing/motion: satisfied -> null (not-selected)"],
        "{report:#}"
    );

    // `not-evaluated`: the binding stops binding `rests-on`, so `sourced` does not run.
    let binding = root.join(".yidam/intersections/evidence.toml");
    let text = std::fs::read_to_string(&binding).unwrap();
    std::fs::write(&binding, text.replace(UNBOUND_RESTS_ON, "")).unwrap();
    commit(&root, "fix: the binding reads no rests-on");
    let report = diff_json(&root, "HEAD~1..HEAD");
    let sourced = norm(&report, "norm/sourced");
    assert_eq!(sourced["alignment"]["from"], "aligned", "{report:#}");
    assert_eq!(sourced["alignment"]["to"], "unaligned", "{report:#}");
    assert_eq!(
        verdict_rows(&report, "norm/sourced"),
        ["exhibit/deed: violated -> null (not-evaluated)"],
        "{report:#}"
    );
    assert_eq!(
        applied(&report, "norm/sourced", "left"),
        ["exhibit/deed (not-evaluated)"]
    );
    let opened: Vec<&str> = report["gaps"]["opened"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["term"].as_str().unwrap_or("-"))
        .collect();
    assert!(opened.contains(&"rests-on"), "{report:#}");
}

/// A binding that stops binding a property a norm lists leaves that norm `partial` at `head`,
/// and its nodes `not-selected`. A norm that lists nothing is still judged (#2511).
#[test]
fn unbinding_a_listed_property_leaves_the_norm_partial_and_its_nodes_unasked() {
    let (tmp, root) = judged_diff_world();
    let rules = tmp.path().join("rules");
    reads(&rules, "claims", "[certainty]");
    judged(&rules, "unlisted", "claim", "judged.rego", SOURCED);
    // `judged` writes the role again, without the key.
    let role = rules.join(".yidam/roles/evidence/role.toml");
    let text = std::fs::read_to_string(&role).unwrap();
    std::fs::write(
        &role,
        text.replace(
            "judges = \"judges\"\n",
            "judges = \"judges\"\nreads = \"reads\"\n",
        ),
    )
    .unwrap();
    let sha = commit_rules_again(&rules, "feat: claims lists what it reads");
    repin(&root, &sha);
    commit(&root, "chore: repin");
    let binding = root.join(".yidam/intersections/evidence.toml");
    let text = std::fs::read_to_string(&binding).unwrap();
    let bound = "[layers.properties.claim.filing]\ncertainty = \"status\"\n";
    assert!(text.contains(bound), "{text}");
    std::fs::write(&binding, text.replace(bound, "")).unwrap();
    commit(&root, "fix: the binding reads no certainty");

    let report = diff_json(&root, "HEAD~1..HEAD");
    let claims = norm(&report, "norm/claims");
    assert_eq!(claims["alignment"]["from"], "aligned", "{report:#}");
    assert_eq!(claims["alignment"]["to"], "partial", "{report:#}");
    assert_eq!(
        verdict_rows(&report, "norm/claims"),
        [
            "filing/brief: violated -> null (not-selected)",
            "filing/motion: satisfied -> null (not-selected)"
        ],
        "{report:#}"
    );
    let unlisted = norm(&report, "norm/unlisted");
    assert!(unlisted.get("alignment").is_none(), "{report:#}");
    assert_eq!(unlisted["unchanged"], 2, "{report:#}");
    let opened = report["gaps"]["opened"].as_array().unwrap();
    let gap = opened
        .iter()
        .find(|g| g["kind"] == "unbound-term")
        .unwrap_or_else(|| panic!("{report:#}"));
    let named = gap["norms"].as_array().unwrap();
    assert!(named.contains(&"norm/claims".into()), "{gap:#}");
    assert!(!named.contains(&"norm/unlisted".into()), "{gap:#}");
}

/// `gaps.<key>` rows, each spelled `kind term (norms)`, with `-` for a null term.
fn gaps(report: &Value, key: &str) -> Vec<String> {
    report["gaps"][key]
        .as_array()
        .unwrap_or_else(|| panic!("no gaps.{key}: {report:#}"))
        .iter()
        .map(|g| {
            let norms: Vec<&str> = g["norms"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_str().unwrap())
                .collect();
            format!(
                "{} {} ({})",
                g["kind"].as_str().unwrap(),
                g["term"].as_str().unwrap_or("-"),
                norms.join(", ")
            )
        })
        .collect()
}

/// The gaps opened, closed and carried over `range`, and over the same range read backwards,
/// where each opened gap is a closed one.
#[track_caller]
fn holds_gaps(root: &Path, range: (&str, &str), opened: &[&str], closed: &[&str], carried: u64) {
    let (base, head) = range;
    for (range, opened, closed) in [
        (format!("{base}..{head}"), opened, closed),
        (format!("{head}..{base}"), closed, opened),
    ] {
        let report = diff_json(root, &range);
        assert_eq!(gaps(&report, "opened"), opened, "{range}: {report:#}");
        assert_eq!(gaps(&report, "closed"), closed, "{range}: {report:#}");
        assert_eq!(report["gaps"]["carried"], carried, "{range}: {report:#}");
    }
}

/// `filing/<name>` with `status`, which `certainty` is bound to. It cites the deed, so that
/// `sourced` always selects it.
fn filed(root: &Path, name: &str, status: &str) {
    let text = format!(
        "class: filing\nlabel: {name}\ndescription: A filing.\nproperties:\n  status: {status}\n\
         links:\n  - target: ../exhibit/deed.yml\n    relationship: cites\n"
    );
    write(root, &format!(".yidam/corpus/filing/{name}.yml"), &text);
}

/// A norm that empties opens its own gap, whatever other norm of the layer is empty (#2817).
/// `disputed` selects nothing at genesis, where the other four gaps are the unbound `witness`,
/// the norm it leaves unaligned, `filing/brief` with no status, and the unbound `memo`.
#[test]
fn a_norm_that_empties_opens_a_gap_while_another_is_empty_at_both_states() {
    let (_tmp, root) = diff_world();
    filed(&root, "motion", "pending");
    commit(&root, "fix: the motion is pending");
    let settled = ["empty-norm - (norm/settled)"];
    holds_gaps(&root, ("HEAD~1", "HEAD"), &settled, &[], 5);
    // Both are empty at both of these: carried, each once.
    write(
        &root,
        ".yidam/corpus/memo/second.yml",
        "class: memo\nlabel: Second\ndescription: A second note.\n",
    );
    commit(&root, "feat: a second memo");
    holds_gaps(&root, ("HEAD~1", "HEAD"), &[], &[], 6);

    // The text names the norm: without it two rows of one layer would read the same.
    let text = diff(&root, "HEAD~2..HEAD", &[]).ok().stdout.clone();
    assert!(
        text.contains("gaps:\n  opened  empty-norm rules  (norm/settled)\n  carried  5\n"),
        "{text}"
    );
}

/// Two norms that empty in one change are two rows, and one that empties as another fills is
/// one opened and one closed.
#[test]
fn norms_that_empty_or_fill_in_one_change_are_a_row_each() {
    let (_tmp, root) = diff_world();
    filed(&root, "motion", "disputed");
    commit(&root, "fix: the motion is disputed");
    holds_gaps(
        &root,
        ("HEAD~1", "HEAD"),
        &["empty-norm - (norm/settled)"],
        &["empty-norm - (norm/disputed)"],
        4,
    );
    filed(&root, "brief", "settled");
    commit(&root, "fix: the brief is settled");
    filed(&root, "motion", "pending");
    filed(&root, "brief", "pending");
    commit(&root, "fix: both are pending");
    holds_gaps(
        &root,
        ("HEAD~1", "HEAD"),
        &[
            "empty-norm - (norm/disputed)",
            "empty-norm - (norm/settled)",
        ],
        &[],
        3,
    );
}

/// A norm is known by its name, as in `norms`: renamed while it selects nothing, it closes one
/// gap and opens another, and removed, it closes one.
#[test]
fn an_empty_norm_renamed_or_removed_closes_its_own_gap() {
    let (tmp, root) = diff_world();
    let rules = tmp.path().join("rules");
    let norm = |name: &str| rules.join(format!(".yidam/corpus/norm/{name}.yml"));
    let pinned = |what: &str| {
        repin(&root, &commit_rules_again(&rules, what));
        commit(&root, what);
    };
    filed(&root, "motion", "pending");
    commit(&root, "fix: the motion is pending");
    std::fs::rename(norm("disputed"), norm("contested")).unwrap();
    pinned("refactor: disputed is contested");
    holds_gaps(
        &root,
        ("HEAD~1", "HEAD"),
        &["empty-norm - (norm/contested)"],
        &["empty-norm - (norm/disputed)"],
        5,
    );
    std::fs::remove_file(norm("contested")).unwrap();
    pinned("refactor: contested is gone");
    holds_gaps(
        &root,
        ("HEAD~1", "HEAD"),
        &[],
        &["empty-norm - (norm/contested)"],
        5,
    );
}

/// Two norms that lack the same term are two `unaligned-norm` gaps, and one norm that lacks two
/// terms is one, whose `term` is both.
#[test]
fn an_unaligned_norm_opens_a_gap_while_another_lacks_the_same_term() {
    let (tmp, root) = diff_world();
    let rules = tmp.path().join("rules");
    let seen = |selects: &str, what: &str| {
        write(
            &rules,
            ".yidam/corpus/norm/seen.yml",
            &format!(
                "class: norm\nlabel: seen\ndescription: seen\nproperties:\n  selects: '{selects}'\n"
            ),
        );
        repin(&root, &commit_rules_again(&rules, what));
        commit(&root, what);
    };
    seen("witness", "feat: a second norm of a witness");
    let one = ["unaligned-norm witness (norm/seen)"];
    holds_gaps(&root, ("HEAD~1", "HEAD"), &one, &[], 5);
    let text = diff(&root, "HEAD~1..HEAD", &[]).ok().stdout.clone();
    assert!(
        text.contains("  opened  unaligned-norm rules witness  (norm/seen)\n"),
        "{text}"
    );

    // Two norms lose `rests-on` at once.
    seen("claim -rests-on-> source", "revise: what was seen");
    unbind_rests_on(&root);
    commit(&root, "fix: the binding reads no rests-on");
    holds_gaps(
        &root,
        ("HEAD~1", "HEAD"),
        &[
            "unbound-term rests-on (norm/seen, norm/sourced)",
            "unaligned-norm rests-on (norm/seen)",
            "unaligned-norm rests-on (norm/sourced)",
        ],
        &[],
        5,
    );
}

/// `norm/<name>` in the rule corpus with `selects`, pinned and committed to the host.
fn selecting(tmp: &Path, root: &Path, name: &str, selects: &str) {
    write(
        &tmp.join("rules"),
        &format!(".yidam/corpus/norm/{name}.yml"),
        &format!(
            "class: norm\nlabel: {name}\ndescription: {name}\nproperties:\n  selects: '{selects}'\n"
        ),
    );
    let what = format!("revise: what {name} selects");
    repin(root, &commit_rules_again(&tmp.join("rules"), &what));
    commit(root, &what);
}

/// Over `HEAD~1..HEAD` and the same range backwards, `norm` fails at the end `HEAD` is, with
/// `code`; no gap opened or closed, and `carried` are carried, in JSON and in text.
#[track_caller]
fn withholds_the_gap_of(root: &Path, norm: &str, code: &str, carried: u64) {
    for (range, state) in [("HEAD~1..HEAD", "head"), ("HEAD..HEAD~1", "base")] {
        let out = diff(root, range, &["--format", "json"]);
        out.failed();
        let report = out.json();
        let failures = report["failures"].as_array().unwrap();
        assert_eq!(failures.len(), 1, "{range}: {report:#}");
        assert_eq!(failures[0]["norm"], norm, "{range}: {report:#}");
        assert_eq!(failures[0]["state"], state, "{range}: {report:#}");
        assert_eq!(failures[0]["code"], code, "{range}: {report:#}");
        for key in ["opened", "closed"] {
            assert!(gaps(&report, key).is_empty(), "{range}: {report:#}");
        }
        assert_eq!(report["gaps"]["carried"], carried, "{range}: {report:#}");

        let text = diff(root, range, &[]).failed().stdout.clone();
        let rows =
            format!("gaps:\n  carried  {carried}\nfailures:\n  at {state}  rules {norm}  {code}: ");
        assert!(text.contains(&rows), "{range}: lacks {rows:?}:\n{text}");
    }
}

/// A norm that selects nothing at one state and is refused at the other has no gap to compare:
/// whether it still selects nothing is not known (#2830). The four gaps carried are the other
/// four of genesis.
#[test]
fn an_empty_norm_refused_at_the_other_state_neither_opens_nor_closes_a_gap() {
    let (tmp, root) = diff_world();
    let refused = r#"claim[nonesuch = "x"]"#;
    selecting(tmp.path(), &root, "disputed", refused);
    withholds_the_gap_of(&root, "norm/disputed", "undeclared-property", 4);
}

/// As above, of a norm the binding leaves unaligned at the state that evaluates it.
#[test]
fn an_unaligned_norm_refused_at_the_other_state_neither_opens_nor_closes_a_gap() {
    let (tmp, root) = diff_world();
    let refused = r#"witness[nonesuch = "x"]"#;
    selecting(tmp.path(), &root, "witnessed", refused);
    withholds_the_gap_of(&root, "norm/witnessed", "undeclared-property", 4);
}

/// The gap is withheld whatever failed, as the norm's `applies` is: here the norm selects nothing
/// at `base`, and at `head` it selects two nodes and its rule breaks the law. `norm/settled` fills
/// beside it, and its gap is listed.
#[test]
fn a_norm_whose_rule_failed_has_its_gap_withheld_and_another_norms_is_listed() {
    let (_tmp, root) = lawless_at_head();
    let report = diff(&root, "HEAD~1..HEAD", &["--format", "json"])
        .failed()
        .json();
    let closed = gaps(&report, "closed");
    assert!(
        closed.contains(&"empty-norm - (norm/settled)".to_string()),
        "{report:#}"
    );
    assert!(
        !closed.iter().any(|g| g.contains("norm/claims")),
        "{report:#}"
    );
}

/// `claims` refused, whatever the subject holds.
const REFUSED: &str = r#"claim[nonesuch = "x"]"#;

/// Each failure over `range`, as `state norm: withheld`, with a withheld gap spelled
/// `term class node (norms)`.
fn withheld(report: &Value) -> Vec<String> {
    let text = |v: &Value| v.as_str().unwrap().to_string();
    report["failures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            let rows: Vec<String> = f["withheld"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|g| {
                    assert_eq!(g["kind"], "missing-property", "{f:#}");
                    assert_eq!(g["layer"], "rules", "{f:#}");
                    let norms: Vec<String> =
                        g["norms"].as_array().unwrap().iter().map(text).collect();
                    format!(
                        "{} {} {} ({})",
                        text(&g["term"]),
                        text(&g["subject_class"]),
                        text(&g["node"]),
                        norms.join(", ")
                    )
                })
                .collect();
            format!(
                "{} {}: {}",
                text(&f["state"]),
                text(&f["norm"]),
                rows.join("; ")
            )
        })
        .collect()
}

/// Over `HEAD~1..HEAD` and the same range backwards: the `missing-property` gaps `closed`
/// forwards and opened backwards, how many of every kind are `carried`, and what each failure
/// withholds. `STATE` in `failures` is `head` forwards and `base` backwards, and `OTHER` the
/// reverse.
#[track_caller]
fn holds_missing(root: &Path, closed: &[&str], carried: u64, failures: &[&str]) {
    for (range, at, other, gone, come) in [
        ("HEAD~1..HEAD", "head", "base", "closed", "opened"),
        ("HEAD..HEAD~1", "base", "head", "opened", "closed"),
    ] {
        let report = diff(root, range, &["--format", "json"]).failed().json();
        let missing = |key: &str| -> Vec<String> {
            let mut rows = gaps(&report, key);
            rows.retain(|g| g.starts_with("missing-property"));
            rows
        };
        assert_eq!(missing(gone), closed, "{range}: {report:#}");
        assert!(missing(come).is_empty(), "{range}: {report:#}");
        assert_eq!(report["gaps"]["carried"], carried, "{range}: {report:#}");
        let mut expected: Vec<String> = failures
            .iter()
            .map(|f| f.replace("STATE", at).replace("OTHER", other))
            .collect();
        // `base`'s failures are listed first.
        expected.sort_by_key(|f| f.starts_with("head"));
        assert_eq!(withheld(&report), expected, "{range}: {report:#}");
    }
}

/// `filing/brief` has no status and `claims` alone selects it. Refused at the other state,
/// `claims` asks after no node there, so the gap neither closes nor opens: nothing in the
/// subject changed (#3022).
#[test]
fn a_property_a_failed_norm_found_missing_is_withheld_and_named() {
    let (tmp, root) = diff_world();
    selecting(tmp.path(), &root, "claims", REFUSED);
    let brief = "STATE norm/claims: claim.certainty filing filing/brief (norm/claims)";
    holds_missing(&root, &[], 4, &[brief]);
    withholds_the_gap_of(&root, "norm/claims", "undeclared-property", 4);
    for range in ["HEAD~1..HEAD", "HEAD..HEAD~1"] {
        let text = diff(&root, range, &[]).failed().stdout.clone();
        let last = text.lines().last().unwrap();
        assert_eq!(
            last, "    withheld  missing-property rules claim.certainty filing filing/brief",
            "{range}: {text}"
        );
    }
}

/// Another norm that selects the brief finds the gap at both commits, so it is carried, and the
/// failure withholds nothing.
#[test]
fn a_missing_property_another_norm_still_finds_is_carried() {
    let (tmp, root) = diff_world();
    selecting(tmp.path(), &root, "every", "claim");
    selecting(tmp.path(), &root, "claims", REFUSED);
    holds_missing(&root, &[], 5, &["STATE norm/claims: "]);
}

/// Two norms found the gap and one fails at the other state. The other selects the brief there
/// and finds a status, so the gap is known to be gone and is listed.
#[test]
fn a_missing_property_is_listed_where_a_norm_that_did_not_fail_selects_the_node() {
    let (tmp, root) = diff_world();
    selecting(tmp.path(), &root, "every", "claim");
    filed(&root, "brief", "pending");
    selecting(tmp.path(), &root, "claims", REFUSED);
    holds_missing(
        &root,
        &["missing-property claim.certainty (norm/claims, norm/every)"],
        4,
        &["STATE norm/claims: "],
    );
}

/// As above, but the norm that did not fail selects only settled claims there: nobody asked after
/// the brief's status, which it still lacks.
#[test]
fn a_missing_property_is_withheld_where_the_norm_that_did_not_fail_left_the_node() {
    let (tmp, root) = diff_world();
    selecting(tmp.path(), &root, "every", "claim");
    let settled = r#"claim[certainty = "settled"]"#;
    crate::intersect::norm(&tmp.path().join("rules"), "every", settled);
    selecting(tmp.path(), &root, "claims", REFUSED);
    holds_missing(
        &root,
        &[],
        4,
        &["STATE norm/claims: claim.certainty filing filing/brief (norm/claims, norm/every)"],
    );
}

/// Every norm that found the gap failed at the other state: the gap is named under each.
#[test]
fn a_missing_property_two_failed_norms_found_is_named_under_both() {
    let (tmp, root) = diff_world();
    selecting(tmp.path(), &root, "every", "claim");
    crate::intersect::norm(&tmp.path().join("rules"), "every", REFUSED);
    selecting(tmp.path(), &root, "claims", REFUSED);
    let gap = "claim.certainty filing filing/brief (norm/claims, norm/every)";
    holds_missing(
        &root,
        &[],
        4,
        &[
            &format!("STATE norm/claims: {gap}"),
            &format!("STATE norm/every: {gap}"),
        ],
    );
}

/// A norm refused at both states found no gap at either, so it withholds none: the brief's is
/// `every`'s, which was evaluated at both.
#[test]
fn a_norm_refused_at_both_states_withholds_no_missing_property() {
    let (tmp, root) = diff_world();
    crate::intersect::norm(&tmp.path().join("rules"), "claims", REFUSED);
    selecting(tmp.path(), &root, "every", "claim");
    filed(&root, "brief", "pending");
    commit(&root, "fix: the brief is pending");
    holds_missing(
        &root,
        &["missing-property claim.certainty (norm/every)"],
        4,
        &["STATE norm/claims: ", "OTHER norm/claims: "],
    );
}

/// A norm whose rule failed is a failed norm, as it is for its own gap: the brief gains a status
/// as the rule breaks the law, and the gap is withheld.
#[test]
fn a_missing_property_is_withheld_whatever_part_of_the_norm_failed() {
    let (tmp, root) = diff_world();
    let rules = tmp.path().join("rules");
    filed(&root, "brief", "pending");
    judged(&rules, "claims", "claim", "planted.rego", READS_FIRST);
    repin(
        &root,
        &commit_rules_again(&rules, "feat: claims reads position"),
    );
    commit(
        &root,
        "feat: the brief is pending, under a rule of position",
    );
    holds_missing(
        &root,
        &[],
        4,
        &["STATE norm/claims: claim.certainty filing filing/brief (norm/claims)"],
    );
}

/// A role may give a class and a relationship one name. A range over which the unbound one of the
/// two changes closes a gap and opens another, though both rows' `term` is that name (#2829).
#[test]
fn a_class_unbound_at_one_state_and_a_relationship_of_its_name_at_the_other_are_two_gaps() {
    let (tmp, root) = diff_world();
    let rules = tmp.path().join("rules");
    share_a_name(&rules);
    repin(&root, &commit_rules_again(&rules, "refactor: one name"));
    bind_witness(&root, false, true);
    commit(&root, "feat: the relationship is bound");
    bind_witness(&root, true, false);
    commit(
        &root,
        "feat: the class is bound and the relationship is not",
    );
    holds_gaps(
        &root,
        ("HEAD~1", "HEAD"),
        &[
            "unbound-term witness (norm/sourced)",
            "unaligned-norm witness (norm/sourced)",
        ],
        &[
            "unbound-term witness (norm/witnessed)",
            "unaligned-norm witness (norm/witnessed)",
            "unbound-subject-class - ()",
        ],
        2,
    );
    // The text says which is which.
    let text = diff(&root, "HEAD~1..HEAD", &[]).ok().stdout.clone();
    for row in [
        "  opened  unbound-term rules relationship witness\n",
        "  opened  unaligned-norm rules relationship witness  (norm/sourced)\n",
        "  closed  unbound-term rules class witness\n",
        "  closed  unaligned-norm rules class witness  (norm/witnessed)\n",
    ] {
        assert!(text.contains(row), "lacks {row:?}:\n{text}");
    }
    // The same one unbound at both is one gap carried.
    write(
        &root,
        ".yidam/corpus/memo/second.yml",
        "class: memo\nlabel: Second\ndescription: A second note.\n",
    );
    commit(&root, "feat: a second memo");
    holds_gaps(&root, ("HEAD~1", "HEAD"), &[], &[], 4);
    bind_witness(&root, true, true);
    commit(&root, "feat: both are bound");
    // Nothing opened to match it, and the text still says which it was.
    let text = diff(&root, "HEAD~1..HEAD", &[]).ok().stdout.clone();
    assert!(
        text.contains("  closed  unbound-term rules relationship witness\n"),
        "{text}"
    );

    // A state that binds neither is refused, by name.
    bind_witness(&root, false, false);
    commit(&root, "fix: neither is bound");
    for (range, at) in [("HEAD~1..HEAD", "at head ("), ("HEAD..HEAD~1", "at base (")] {
        let refused = diff(&root, range, &[]);
        assert_eq!(refused.code, 2, "{range}: {}", refused.stderr);
        for needle in [at, "`witness` is both a class and a relationship"] {
            assert!(
                refused.stderr.contains(needle),
                "{range}: {}",
                refused.stderr
            );
        }
    }
}

/// The pure rename: one node moved with `yidam rename`, and one bound class renamed with
/// `yidam migrate` with the binding following. Everything is under `moved`, the binding seat
/// moved, and nothing else is reported. The control deletes the `moved-from:` line from the
/// renamed node, and the same change is then one node `left` and one `entered`.
#[test]
fn a_pure_rename_yields_no_transition_and_its_control_does() {
    let (_tmp, root) = judged_diff_world();
    run(&root, &["rename", "exhibit/deed", "exhibit/record"]).ok();
    run(&root, &["migrate", "class", "filing", "pleading"]).ok();
    let binding = root.join(".yidam/intersections/evidence.toml");
    let text = std::fs::read_to_string(&binding).unwrap();
    std::fs::write(&binding, text.replace("filing", "pleading")).unwrap();
    commit(&root, "fix: the deed is a record, and a filing a pleading");

    let report = diff_json(&root, "HEAD~1..HEAD");
    assert_eq!(report["seats"][0]["moved"], true, "{report:#}");
    assert_eq!(
        rows(&report, "moved"),
        [
            "exhibit/deed -> exhibit/record",
            "filing/brief -> pleading/brief",
            "filing/motion -> pleading/motion",
        ],
        "{report:#}"
    );
    assert!(rows(&report, "entered").is_empty(), "{report:#}");
    assert!(rows(&report, "left").is_empty(), "{report:#}");
    assert!(rows(&report, "unresolved_moves").is_empty(), "{report:#}");
    no_transition(&report);
    // The verdicts are there, and unchanged: the rename is not the absence of rows.
    assert_eq!(norm(&report, "norm/claims")["unchanged"], 2, "{report:#}");
    assert!(
        report["gaps"]["carried"].as_u64().unwrap() > 0,
        "{report:#}"
    );

    // The control.
    let moved = root.join(".yidam/corpus/exhibit/record.yml");
    let kept: String = std::fs::read_to_string(&moved)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with("moved-from:"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&moved, kept).unwrap();
    commit(&root, "fix: the record forgets where it came from");
    let report = diff_json(&root, "HEAD~2..HEAD");
    assert_eq!(
        rows(&report, "left"),
        ["exhibit/deed (removed)"],
        "{report:#}"
    );
    assert_eq!(
        rows(&report, "entered"),
        ["exhibit/record (added)"],
        "{report:#}"
    );
}

/// A change to nodes of classes the binding does not bind yields nothing at all, and the
/// subject seat is still reported as moved.
#[test]
fn a_change_to_unbound_nodes_yields_nothing() {
    let (_tmp, root) = judged_diff_world();
    write(
        &root,
        ".yidam/corpus/memo.ont.yml",
        "class: memo\nlabel: Memo\ndescription: A memo.\nedges:\n  - relationship: mentions\n    target: exhibit\n    direction: out\nedge_policy: exhaustive\n",
    );
    std::fs::remove_file(root.join(".yidam/corpus/memo/note.yml")).unwrap();
    write(
        &root,
        ".yidam/corpus/memo/aside.yml",
        "class: memo\nlabel: Aside\ndescription: An aside.\nlinks:\n  - target: ../exhibit/deed.yml\n    relationship: mentions\n",
    );
    commit(&root, "feat: an aside about the deed, and the note gone");

    let report = diff_json(&root, "HEAD~1..HEAD");
    assert_eq!(report["seats"][1]["moved"], true, "{report:#}");
    for key in ["entered", "left", "moved", "unresolved_moves"] {
        assert!(rows(&report, key).is_empty(), "{key}: {report:#}");
    }
    assert_eq!(carried(&report), 3);
    no_transition(&report);
}

/// `claims` judged by [`READS_FIRST`], which fails the law where a claim is bound, over a
/// commit with no filing and then one with both again.
fn lawless_at_head() -> (tempfile::TempDir, PathBuf) {
    let (tmp, root) = diff_world();
    judged(
        &tmp.path().join("rules"),
        "claims",
        "claim",
        "planted.rego",
        READS_FIRST,
    );
    let sha = commit_rules_again(&tmp.path().join("rules"), "feat: claims reads position");
    repin(&root, &sha);
    // At `base` no claim is bound, so the rule is handed nothing to read the position of.
    for filing in ["motion", "brief"] {
        std::fs::remove_file(root.join(format!(".yidam/corpus/filing/{filing}.yml"))).unwrap();
    }
    commit(&root, "chore: no filings");
    git(&root, &["checkout", "HEAD~1", "--", ".yidam/corpus/filing"]);
    commit(&root, "feat: the filings again");
    (tmp, root)
}

/// A norm that fails the law at one state only is listed as a failure at that state, has no
/// transition rows, and fails the command.
#[test]
fn a_norm_that_fails_the_law_at_one_state_is_a_failure_naming_it() {
    let (_tmp, root) = lawless_at_head();
    let out = diff(&root, "HEAD~1..HEAD", &["--format", "json"]);
    out.failed();
    let report = out.json();
    let failures = report["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 1, "{report:#}");
    assert_eq!(failures[0]["state"], "head", "{report:#}");
    assert_eq!(failures[0]["norm"], "norm/claims", "{report:#}");
    assert_eq!(
        failures[0]["code"], "intersection-not-equivariant",
        "{report:#}"
    );
    assert!(
        report["norms"]
            .as_array()
            .unwrap()
            .iter()
            .all(|n| n["norm"] != "norm/claims"),
        "the failed norm has transitions: {report:#}"
    );
    // The other norms are joined as ever.
    assert_eq!(
        applied(&report, "norm/settled", "entered"),
        ["filing/motion (absent)"]
    );

    let text = diff(&root, "HEAD~1..HEAD", &[]).failed().stdout.clone();
    assert!(
        text.contains("failures:\n  at head  rules norm/claims  intersection-not-equivariant"),
        "{text}"
    );
}

/// A binding that does not load at one state fails the command, naming the state.
#[test]
fn a_load_error_at_one_state_names_it() {
    let (_tmp, root) = diff_world();
    let binding = root.join(".yidam/intersections/evidence.toml");
    let text = std::fs::read_to_string(&binding).unwrap();
    // `rests-on` lands on a source, and no class is one now.
    std::fs::write(&binding, text.replace("source = [\"exhibit\"]\n", "")).unwrap();
    commit(&root, "fix: the evidence binding reads no exhibit");

    let out = diff(&root, "HEAD~1..HEAD", &[]);
    out.failed();
    assert!(
        out.stderr.contains("at head (") && out.stderr.contains("declares no `cites` edge"),
        "{}",
        out.stderr
    );
}

/// A binding whose `[[precedence]]` entries form a circle is refused as `run` refuses it, at the
/// commit that holds it (#2761).
#[test]
fn a_precedence_circle_at_one_state_names_it() {
    let (_tmp, root) = diff_world();
    let binding = root.join(".yidam/intersections/evidence.toml");
    let text = std::fs::read_to_string(&binding).unwrap();
    let circle = r#"
[[layers]]
name = "twin"
corpus = "rules"
role = "evidence"

[[precedence]]
over = "rules"
by = "twin"
because = "memo/note"

[[precedence]]
over = "twin"
by = "rules"
because = "memo/note"
"#;
    std::fs::write(&binding, format!("{text}{circle}")).unwrap();
    commit(&root, "add: a twin layer and a circle");
    std::fs::write(&binding, &text).unwrap();
    commit(&root, "fix: the circle is gone");

    for (range, state) in [("HEAD~2..HEAD~1", "HEAD~1"), ("HEAD~1..HEAD", "HEAD~1")] {
        let out = diff(&root, range, &[]);
        assert_eq!(out.code, 2, "{}", out.stderr);
        assert!(
            out.stderr.contains("form a circle")
                && out
                    .stderr
                    .contains(&format!("reading the binding at {state} ("))
                && out.stderr.contains("starts at the commit that removed it")
                && !out.stderr.contains("Remove one"),
            "{}",
            out.stderr
        );
    }
    assert_eq!(diff(&root, "HEAD~2..HEAD", &[]).code, 0);

    // The same two entries, the second between two norms of different names: no node could be
    // sent round them, so `diff` reads the state as `run` does (#2769).
    let ends = circle.replace(
        "over = \"twin\"\nby = \"rules\"",
        "over = \"twin:norm/claims\"\nby = \"rules:norm/settled\"",
    );
    assert_ne!(ends, circle);
    std::fs::write(&binding, format!("{text}{ends}")).unwrap();
    commit(&root, "add: a twin layer and an exception");
    let seats = root.join(".yidam/corpus/memo/other.yml");
    std::fs::write(seats, "class: memo\nlabel: Other\ndescription: Other.\n").unwrap();
    commit(&root, "add: another memo");
    let out = diff(&root, "HEAD~1..HEAD", &[]);
    assert_eq!(out.code, 0, "{}", out.stderr);
}

/// A norm that measures each claim, and a commit that withdraws one of the two and the exhibit the
/// other rests on.
fn measured_diff_world() -> (tempfile::TempDir, PathBuf) {
    let (tmp, root) = diff_world();
    let rules = tmp.path().join("rules");
    crate::intersect::measured(
        &rules,
        "claims",
        "claim",
        "support.glu",
        crate::intersect::SUPPORT,
    );
    let sha = commit_rules_again(&rules, "feat: claims measured");
    repin(&root, &sha);
    commit(&root, "chore: claims measured");
    std::fs::remove_file(root.join(".yidam/corpus/exhibit/deed.yml")).unwrap();
    std::fs::remove_file(root.join(".yidam/corpus/filing/brief.yml")).unwrap();
    commit(&root, "fix: the deed and the brief are withdrawn");
    (tmp, root)
}

/// Under the typed calculator arm each value that differs is a `{node, name, before, after}`
/// row, and a node that left has `after` null, reason `absent`.
#[cfg(feature = "calculators-gluon")]
#[test]
fn a_measured_value_that_differs_is_a_quantity_row() {
    let (_tmp, root) = measured_diff_world();

    let report = diff_json(&root, "HEAD~1..HEAD");
    let rows: Vec<String> = norm(&report, "norm/claims")["quantities"]
        .as_array()
        .unwrap_or_else(|| panic!("no quantities: {report:#}"))
        .iter()
        .map(|q| {
            format!(
                "{} {}: {} -> {}{}",
                q["node"].as_str().unwrap(),
                q["name"].as_str().unwrap(),
                q["before"],
                q["after"],
                q["reason"]
                    .as_str()
                    .map(|r| format!(" ({r})"))
                    .unwrap_or_default()
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            "filing/motion sources: 1 -> 0",
            "filing/brief sources: 0 -> null (absent)",
        ],
        "{report:#}"
    );
}

// ── the reference case (Phase 5) ─────────────────────────────────────────────
//
// RFC-0085 §8's report, for its running example: `examples/cloud-inventory` read against
// `examples/fleet-controls`, and one commit to the inventory. The in-repository pair cannot
// serve as it sits, because its rule layer is a live path and `intersect diff` refuses one. So
// the rule corpus is committed here and pinned, and the host commits that pin before the
// change. `docs/walkthroughs/a-change-to-an-inventory.md` builds the same pair in its setup
// fence, and `walkthrough_transcripts` re-runs it.

/// `batch-worker`, the instance the change adds under `account/workloads-prod`.
const BATCH_WORKER: &str = "class: compute-instance
label: batch-worker
description: |
  The host the nightly batch jobs run on. [verified]
properties:
  provider: aws
  zone: eu-west-1a
  machine_type: c6i.xlarge
  created: 2026-11-02
  claim_tag: verified
links:
  - target: ../compute-instance.ont.yml
    relationship: instance-of
  - target: ../../catalog/aws-config.md
    relationship: sourced-from
  - target: ../account/workloads-prod.yml
    relationship: owned-by
  - target: ../network/workloads-core.yml
    relationship: attached-to
";

/// The inventory with its rule corpus pinned at a commit and installed, then the RFC's change
/// as one commit. Returns the workspace and the inventory.
fn reference_pair() -> (crate::common::Example, PathBuf) {
    let example = crate::common::Example::materialize("cloud-inventory");
    let root = example.path();
    let rules = crate::intersect::commit_rules(&root.join("../fleet-controls"));
    write(
        &root,
        ".yidam/tonpa.toml",
        &format!(
            "[dependencies.fleet-controls]\npath = \"../fleet-controls\"\nrev = \"{rules}\"\n"
        ),
    );
    run(&root, &["tonpa", "install"]).ok();
    write(&root, ".gitignore", ".yidam/tonpa/*/\n");
    commit(&root, "chore: pin the rules");

    let corpus = root.join(".yidam/corpus");
    std::fs::remove_file(corpus.join("account/platform-prod.yml")).unwrap();
    write(
        &root,
        ".yidam/corpus/compute-instance/batch-worker.yml",
        BATCH_WORKER,
    );
    run(
        &root,
        &["rename", "network/workloads-main", "network/workloads-core"],
    )
    .ok();
    let host = corpus.join("compute-instance/api-host.yml");
    let text = std::fs::read_to_string(&host).unwrap();
    assert!(text.contains("zone: eu-west-1b"), "{text}");
    std::fs::write(&host, text.replace("zone: eu-west-1b", "zone: eu-west-1c")).unwrap();
    commit(
        &root,
        "fix: platform-prod is closed, and batch-worker joins workloads-prod",
    );
    (example, root)
}

/// The whole of RFC-0085 §8's report for the reference change: every seat, row and count.
///
/// `single-owner` goes `satisfied` to `violated` on the two assets whose owner left, though
/// the commit edits neither. The renamed network is one `moved` row, one of the two unchanged
/// verdicts, and in no link listing. The quantities of `holdings` and `holding-ceiling` are
/// asserted by [`the_reference_change_counts_what_workloads_prod_now_holds`], under the build
/// that has them. The third carried gap is `ruling`, a class of the inventory no role class
/// fills.
#[test]
fn the_reference_change_reports_rfc_0085_section_8() {
    let (_example, root) = reference_pair();
    let pin = crate::common::git::out(&root.join("../fleet-controls"), &["rev-parse", "HEAD"]);
    let mut report = diff_of(&root, "controls", "HEAD~1..HEAD", &["--format", "json"])
        .ok()
        .json();

    assert_eq!(report["intersection"], "controls");
    assert_eq!(
        report["base"],
        crate::common::git::out(&root, &["rev-parse", "HEAD~1"]).as_str()
    );
    assert_eq!(
        report["head"],
        crate::common::git::out(&root, &["rev-parse", "HEAD"]).as_str()
    );
    assert_eq!(
        report["seats"],
        serde_json::json!([
            { "seat": "binding", "moved": false },
            { "seat": "subject", "corpus": ".", "moved": true },
            {
                "seat": "layer", "name": "fleet-controls", "corpus": "fleet-controls",
                "role": "fleet", "moved": false, "pin": { "base": pin, "head": pin }
            }
        ]),
        "{report:#}"
    );
    assert_eq!(
        report["layers"],
        serde_json::json!([{
            "name": "fleet-controls",
            "nodes": {
                "entered": [{ "node": "compute-instance/batch-worker", "reason": "added" }],
                "left": [{ "node": "account/platform-prod", "reason": "removed" }],
                "moved": [{ "from": "network/workloads-main", "to": "network/workloads-core" }],
                "carried": 5,
                "unresolved_moves": []
            },
            "links": {
                "lost": [
                    {
                        "relationship": "holds", "from": "account/platform-prod",
                        "to": "compute-instance/build-runner", "reason": "endpoint-left"
                    },
                    {
                        "relationship": "holds", "from": "account/platform-prod",
                        "to": "network/platform-default", "reason": "endpoint-left"
                    }
                ],
                "gained": [{
                    "relationship": "holds", "from": "account/workloads-prod",
                    "to": "compute-instance/batch-worker", "reason": "endpoint-entered"
                }]
            },
            "values": [{
                "node": "compute-instance/api-host", "term": "asset.placement",
                "before": "eu-west-1b", "after": "eu-west-1c"
            }]
        }]),
        "{report:#}"
    );

    // The measured norms' quantities depend on the build, and are held by the next test.
    for i in [1, 2] {
        let measured = report["norms"][i].as_object_mut().unwrap();
        assert_eq!(
            measured.remove("quantities").is_some(),
            cfg!(feature = "calculators-gluon"),
            "{measured:#?}"
        );
    }
    assert_eq!(
        report["norms"],
        serde_json::json!([
            {
                "layer": "fleet-controls",
                "norm": "control/commissioning-review",
                "applies": { "entered": [], "left": [], "carried": 2 }
            },
            {
                "layer": "fleet-controls",
                "norm": "control/holding-ceiling",
                "applies": {
                    "entered": [],
                    "left": [{ "node": "account/platform-prod", "reason": "absent" }],
                    "carried": 1
                }
            },
            {
                "layer": "fleet-controls",
                "norm": "control/holdings",
                "applies": {
                    "entered": [],
                    "left": [{ "node": "account/platform-prod", "reason": "absent" }],
                    "carried": 1
                }
            },
            {
                "layer": "fleet-controls",
                "norm": "control/single-owner",
                "applies": {
                    "entered": [{ "node": "compute-instance/batch-worker", "reason": "absent" }],
                    "left": [],
                    "carried": 4
                },
                "verdicts": [
                    {
                        "node": "compute-instance/batch-worker",
                        "from": null, "to": "satisfied", "reason": "absent"
                    },
                    {
                        "node": "compute-instance/build-runner",
                        "from": "satisfied", "to": "violated"
                    },
                    {
                        "node": "network/platform-default",
                        "from": "satisfied", "to": "violated"
                    }
                ],
                "unchanged": 2
            }
        ]),
        "{report:#}"
    );
    assert_eq!(
        report["gaps"],
        serde_json::json!({ "opened": [], "closed": [], "carried": 3 }),
        "{report:#}"
    );
    assert_eq!(report["failures"], serde_json::json!([]), "{report:#}");
}

/// Under the typed calculator arm, `holdings` counts three assets for `workloads-prod` where
/// it counted two, and `platform-prod`'s count has no `head` side because the account left.
/// `holding-ceiling` reads the same change against its ceiling of three: `workloads-prod`'s
/// headroom goes from one to none.
#[cfg(feature = "calculators-gluon")]
#[test]
fn the_reference_change_counts_what_workloads_prod_now_holds() {
    let (_example, root) = reference_pair();
    let report = diff_of(&root, "controls", "HEAD~1..HEAD", &["--format", "json"])
        .ok()
        .json();
    assert_eq!(
        norm(&report, "control/holding-ceiling")["quantities"],
        serde_json::json!([
            {
                "node": "account/workloads-prod", "name": "headroom",
                "before": 1, "after": 0
            },
            {
                "node": "account/platform-prod", "name": "headroom",
                "before": 1, "after": null, "reason": "absent"
            }
        ]),
        "{report:#}"
    );
    assert_eq!(
        norm(&report, "control/holdings")["quantities"],
        serde_json::json!([
            {
                "node": "account/workloads-prod", "name": "assets_held",
                "before": 2, "after": 3
            },
            {
                "node": "account/platform-prod", "name": "assets_held",
                "before": 2, "after": null, "reason": "absent"
            }
        ]),
        "{report:#}"
    );
}

// ── the report contract ──────────────────────────────────────────────────────

/// `report_goldens` reaches none of this, for `intersect run`'s reason. So every path the
/// report emits is held to report.schema.json here, both ways.
fn hold_intersect_diff_reports() {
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
    write(
        &root,
        ".yidam/corpus/filing/reply.yml",
        "class: filing\nlabel: Reply\ndescription: A reply.\nlinks:\n  - target: ../exhibit/ledger.yml\n    relationship: cites\n",
    );
    write(
        &root,
        ".yidam/corpus/exhibit/ledger.yml",
        "class: exhibit\nlabel: Ledger\ndescription: A ledger.\n",
    );
    write(
        &root,
        ".yidam/corpus/filing/motion.yml",
        &MOTION_CITING.replace("settled", "disputed"),
    );
    commit(&root, "feat: a summary, and a copy of the motion");
    let nodes = diff_json(&root, "HEAD~2..HEAD");

    // The transitions: a moved node whose verdict changes and whose gap closes, a gap that
    // opens with a norm's alignment, and a failure at one state.
    let (_judged_tmp, judged_root) = judged_diff_world();
    run(&judged_root, &["rename", "filing/brief", "filing/summary"]).ok();
    write(
        &judged_root,
        ".yidam/corpus/filing/summary.yml",
        "class: filing\nlabel: Brief\ndescription: A brief.\nmoved-from: ../filing/brief.yml\n\
         properties:\n  status: settled\nlinks:\n  - target: ../exhibit/deed.yml\n    \
         relationship: cites\n",
    );
    commit(
        &judged_root,
        "fix: the brief is a settled summary of the deed",
    );
    let moved = diff_json(&judged_root, "HEAD~1..HEAD");
    let binding = judged_root.join(".yidam/intersections/evidence.toml");
    let text = std::fs::read_to_string(&binding).unwrap();
    std::fs::write(&binding, text.replace(UNBOUND_RESTS_ON, "")).unwrap();
    commit(&judged_root, "fix: the binding reads no rests-on");
    let unaligned = diff_json(&judged_root, "HEAD~1..HEAD");
    let (_lawless_tmp, lawless) = lawless_at_head();
    let failed = diff(&lawless, "HEAD~1..HEAD", &["--format", "json"])
        .failed()
        .json();

    // A norm refused at `head` as the brief it found a gap on moves.
    let (refused_tmp, refused_root) = diff_world();
    run(&refused_root, &["rename", "filing/brief", "filing/summary"]).ok();
    selecting(refused_tmp.path(), &refused_root, "claims", REFUSED);
    let withheld = diff(&refused_root, "HEAD~1..HEAD", &["--format", "json"])
        .failed()
        .json();

    let mut emitted = std::collections::BTreeSet::new();
    for report in [&nodes, &moved, &unaligned, &failed, &withheld] {
        crate::common::paths_of(report, "", &mut emitted);
    }
    crate::common::assert_emits("intersect diff", [&nodes, &moved, &unaligned, &failed], &[]);
    let (_measured_tmp, measured_root) = measured_diff_world();
    let measured = diff_json(&measured_root, "HEAD~1..HEAD");
    // Each change that has a reason of its own, read forward and then as the change back.
    let mut both = vec![diff(&lawless, "HEAD..HEAD~1", &["--format", "json"]).json()];
    // `reply-31` has the lowest token of the nodes bound here under both seeds, so the rule that
    // reads the first node answers alike until the order is reversed.
    write(
        &lawless,
        ".yidam/corpus/filing/reply-31.yml",
        "class: filing\nlabel: Reply\ndescription: A reply.\n",
    );
    commit(
        &lawless,
        "feat: a filing whose token is the lowest under both seeds",
    );
    let order = diff(&lawless, "HEAD~1..HEAD", &["--format", "json"]).json();
    crate::common::assert_prints(
        "intersect diff",
        [&order],
        &["failures[].variation = order"],
    );
    both.push(order);
    both.push(diff_json(&measured_root, "HEAD..HEAD~1"));
    let (tmp, root) = judged_diff_world();
    let mut step = |message: &str| {
        commit(&root, message);
        both.push(diff_json(&root, "HEAD~1..HEAD"));
        both.push(diff_json(&root, "HEAD..HEAD~1"));
    };
    let filing = |name: &str, rest: &str| {
        let text = format!("class: filing\nlabel: {name}\ndescription: A filing.\n{rest}");
        write(&root, &format!(".yidam/corpus/filing/{name}.yml"), &text);
    };
    filing("brief", "properties:\n  status: disputed\n");
    step("fix: the brief is disputed");
    filing("motion", "properties:\n  status: settled\n");
    step("fix: the motion cites nothing");
    filing("reply", "moved-from: ../filing/never.yml\n");
    std::fs::remove_file(root.join(".yidam/corpus/filing/motion.yml")).unwrap();
    filing("first", "moved-from: ../filing/motion.yml\n");
    filing("second", "moved-from: ../filing/motion.yml\n");
    step("fix: a move from nowhere, and two from one filing");
    write(&root, ".yidam/corpus/filing/motion.yml", MOTION_CITING);
    commit(&root, "fix: the motion again");
    unbind_rests_on(&root);
    step("fix: the binding reads no rests-on");
    let binding = root.join(".yidam/intersections/evidence.toml");
    let text = std::fs::read_to_string(&binding).unwrap();
    std::fs::write(&binding, text.replace("source = [\"exhibit\"]\n", "")).unwrap();
    step("fix: the binding reads no exhibit");
    let silent = "package norm\nviolated := set()\nsatisfied := set()\n";
    let rules = tmp.path().join("rules");
    judged(&rules, "claims", "claim", "claims.rego", silent);
    repin(
        &root,
        &commit_rules_again(&rules, "feat: claims decides nothing"),
    );
    step("chore: the rule that decides nothing");

    // The same changes under norms that measure: a build with Gluon says why a value is gone.
    let (tmp, root) = diff_world();
    let rules = tmp.path().join("rules");
    let measure = |script: &str| {
        for (name, selects) in [
            ("claims", "claim"),
            ("sourced", "claim -rests-on-> source"),
            ("settled", r#"claim[certainty = "settled"]"#),
        ] {
            crate::intersect::measured(&rules, name, selects, "support.glu", script);
        }
        repin(&root, &commit_rules_again(&rules, "feat: three measured"));
        commit(&root, "chore: the rules that measure");
    };
    measure(crate::intersect::SUPPORT);
    let disputed = MOTION_CITING.replace("settled", "disputed");
    write(&root, ".yidam/corpus/filing/motion.yml", &disputed);
    commit(&root, "fix: the motion is disputed");
    both.push(diff_json(&root, "HEAD~1..HEAD"));
    unbind_rests_on(&root);
    commit(&root, "fix: the binding reads no rests-on");
    both.push(diff_json(&root, "HEAD~1..HEAD"));
    let nothing = crate::intersect::SUPPORT.replace("if selected node.id then", "if False then");
    assert_ne!(nothing, crate::intersect::SUPPORT);
    measure(&nothing);
    both.push(diff_json(&root, "HEAD~1..HEAD"));

    let mut excused = vec![
        // The failure here is of the law, which names no one rule.
        "failures[].rule",
        // A moved node that leaves a norm, or whose gap opens as it moves.
        "norms[].applies.left[].was",
        "gaps.opened[].was",
        // `intersect/judge.rs` breaks the binary to show it: no rule can see an unbound node.
        "failures[].variation = unbound-nodes",
    ];
    // Only a build with Gluon has a quantity, and no node here moves and is measured differently.
    excused.extend(match cfg!(feature = "calculators-gluon") {
        true => &["norms[].quantities[].was"][..],
        false => &[
            "norms[].quantities",
            "norms[].quantities[].after",
            "norms[].quantities[].before",
            "norms[].quantities[].name",
            "norms[].quantities[].node",
            "norms[].quantities[].reason",
            "norms[].quantities[].reason = absent",
            "norms[].quantities[].reason = no-value",
            "norms[].quantities[].reason = not-evaluated",
            "norms[].quantities[].reason = not-selected",
            "norms[].quantities[].was",
        ],
    });
    let mut docs = vec![&nodes, &moved, &unaligned, &failed, &withheld, &measured];
    docs.extend(&both);
    crate::common::assert_printed("intersect diff", docs, &excused);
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
        "layers[].links",
        "layers[].links.lost",
        "layers[].links.lost[].relationship",
        "layers[].links.lost[].from",
        "layers[].links.lost[].to",
        "layers[].links.lost[].reason",
        "layers[].links.gained",
        "layers[].links.gained[].relationship",
        "layers[].links.gained[].from",
        "layers[].links.gained[].to",
        "layers[].links.gained[].reason",
        "layers[].values",
        "layers[].values[].node",
        "layers[].values[].term",
        "layers[].values[].before",
        "layers[].values[].after",
        "norms",
        "norms[].layer",
        "norms[].norm",
        "norms[].applies",
        "norms[].applies.entered",
        "norms[].applies.entered[].node",
        "norms[].applies.entered[].was",
        "norms[].applies.entered[].reason",
        "norms[].applies.left",
        "norms[].applies.left[].node",
        "norms[].applies.left[].reason",
        "norms[].applies.carried",
        "norms[].verdicts",
        "norms[].verdicts[].node",
        "norms[].verdicts[].was",
        "norms[].verdicts[].from",
        "norms[].verdicts[].to",
        "norms[].verdicts[].reason",
        "norms[].unchanged",
        "norms[].alignment",
        "norms[].alignment.from",
        "norms[].alignment.to",
        "gaps",
        "gaps.opened",
        "gaps.opened[].kind",
        "gaps.opened[].layer",
        "gaps.opened[].term",
        "gaps.opened[].subject_class",
        "gaps.opened[].norms",
        "gaps.closed",
        "gaps.closed[].kind",
        "gaps.closed[].node",
        "gaps.closed[].was",
        "gaps.carried",
        "failures",
        "failures[].state",
        "failures[].layer",
        "failures[].norm",
        "failures[].query",
        "failures[].code",
        "failures[].message",
        "failures[].withheld",
        "failures[].withheld[].kind",
        "failures[].withheld[].layer",
        "failures[].withheld[].term",
        "failures[].withheld[].subject_class",
        "failures[].withheld[].node",
        "failures[].withheld[].was",
        "failures[].withheld[].norms",
    ];
    let missing: Vec<&&str> = expected.iter().filter(|p| !emitted.contains(**p)).collect();
    assert!(
        missing.is_empty(),
        "not emitted: {missing:?}\n{moved:#}\n{unaligned:#}\n{failed:#}"
    );
}

#[test]
#[cfg(not(feature = "calculators-gluon"))]
fn every_emitted_diff_field_is_declared_in_the_schema() {
    hold_intersect_diff_reports();
}

/// The same in a build with Gluon. The name is this build's own, so a pull request runs it
/// (`feature_tests.rs`).
#[test]
#[cfg(feature = "calculators-gluon")]
fn every_diff_field_a_build_with_gluon_emits_is_declared() {
    hold_intersect_diff_reports();
}

/// A binding at a past commit is compared with the pin at that commit, and not with the one
/// checked out (#2763). The error says which of the two revisions it was.
#[test]
fn a_binding_a_later_release_wrote_is_held_to_the_pin_of_its_own_commit() {
    let (_tmp, root) = diff_world();
    let path = root.join(".yidam/intersections/evidence.toml");
    let written = std::fs::read_to_string(&path).unwrap();
    let commit_with = |release: &str, subject: &str| {
        pin_release(&root, release);
        std::fs::write(&path, format!("a_later_key = 1\n{written}")).unwrap();
        commit(&root, subject);
    };
    let own = format!("cli/v{}", env!("CARGO_PKG_VERSION"));

    commit_with(LATER, "revise: a later release's key");
    pin_release(&root, &own);
    let out = diff(&root, "HEAD~1..HEAD", &[]);
    unread(&out);
    for part in [
        "reading the binding at HEAD (",
        &format!("which may be why it is refused: install {LATER}"),
        "unknown field `a_later_key`",
    ] {
        assert!(out.stderr.contains(part), "no `{part}`: {}", out.said());
    }

    commit_with(&own, "revise: the same key under this release");
    pin_release(&root, LATER);
    let out = diff(&root, "HEAD~2..HEAD", &[]);
    unread(&out);
    assert!(out.stderr.contains("`a_later_key`"), "{}", out.said());
    assert!(!out.stderr.contains("is pinned to"), "{}", out.said());
}
