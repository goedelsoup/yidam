//! `--format github` and `--format sarif` on `lint` and `graph-check` (#2540).
//!
//! The unit tests in `src/annotate/tests.rs` hold the escaping. This file holds what only the
//! binary can show: that a corpus holding hostile text issues no command of its own, that no
//! exit code moved, that a path is read from the top of the repository, and that the SARIF is
//! SARIF. The 2.1.0 schema is vendored, so no test reaches the network.

use std::path::{Path, PathBuf};

use crate::common;

fn fixture() -> tempfile::TempDir {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../sdks/parity/fixtures/reports/basic/repo");
    common::stage(&src, "fixed: a subject outside the vocabulary")
}

/// A node with one edge to `target`, written as a YAML double-quoted string.
fn node(root: &Path, name: &str, target: &str) {
    let dir = root.join(".yidam/corpus/concept");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(name),
        format!(
            "class: concept\nlabel: A node\ndescription: One.\nlinks:\n  - relationship: refines\n    \
             target: \"{target}\"\n"
        ),
    )
    .unwrap();
}

/// The lines the GitHub runner executes: `::` after leading whitespace, `##[` anywhere.
fn commands(said: &str) -> Vec<&str> {
    said.split(['\n', '\r'])
        .filter(|l| l.trim_start().starts_with("::") || l.contains("##["))
        .collect()
}

const GATES: [&[&str]; 3] = [&["lint"], &["lint", "--commits"], &["graph-check"]];

fn with<'a>(gate: &[&'a str], more: &[&'a str]) -> Vec<&'a str> {
    gate.iter().chain(more).copied().collect()
}

#[test]
fn corpus_text_cannot_issue_a_workflow_command() {
    let tmp = fixture();
    let root = tmp.path();
    node(
        root,
        "hostile.yml",
        "gone\\n::error::FORGED\\r\\n  ::stop-commands::FORGED\\n##[error]FORGED ##[error]FORGED",
    );
    for gate in GATES {
        let r = common::run(root, &with(gate, &["--format", "github"]));
        // Stderr is read by the runner too.
        let said = format!("{}\n{}", r.stdout, r.stderr);
        assert!(
            said.contains("FORGED"),
            "the text is not here to escape: {said}"
        );
        for c in commands(&said) {
            let ours = ["::error ", "::warning ", "::notice ", "::group::yidam "]
                .iter()
                .any(|p| c.starts_with(p))
                || c == "::endgroup::";
            assert!(ours && !c.starts_with("::error::"), "{gate:?} issued {c:?}");
        }
        assert!(
            said.contains(
                "::error file=.yidam/corpus/concept/hostile.yml,line=5,title=dangling-edge%3A "
            ) || said
                .contains("::error file=.yidam/corpus/concept/hostile.yml,title=dangling-edge%3A "),
            "{gate:?}: {said}"
        );
    }
}

/// The gate could not run, and the parser's message quotes the file.
#[test]
fn a_gate_that_could_not_run_is_annotated_and_escaped() {
    let tmp = fixture();
    let root = tmp.path();
    std::fs::write(
        root.join(".yidam/config.toml"),
        "[lint]\n\"x\\n::error::FORGED ##[error]\" = 1\n",
    )
    .unwrap();
    let text = common::run(root, &["lint"]);
    let r = common::run(root, &["lint", "--format", "github"]);
    assert_eq!(text.code, 2, "{}", text.said());
    assert_eq!(r.code, text.code, "{}", r.said());
    assert_eq!(r.stderr, "");
    assert_eq!(r.stdout.lines().count(), 1, "{}", r.stdout);
    assert!(
        r.stdout.starts_with("::error title=yidam::"),
        "{}",
        r.stdout
    );
}

#[test]
fn no_format_moves_an_exit_code() {
    // The fixture fails `graph-check` as it ships, so passing takes another corpus.
    let clean = common::stage(
        &common::repo_root().join("examples/streamflow"),
        "genesis: a clean corpus",
    );
    let blessed = fixture();
    common::run(blessed.path(), &["lint", "--bless"]).ok();
    let broken = fixture();
    node(broken.path(), "broken.yml", "gone.yml");
    // Blessed, and then the entry's violation goes away: red with nothing found.
    let stale = fixture();
    node(stale.path(), "broken.yml", "gone.yml");
    common::run(stale.path(), &["lint", "--bless"]).ok();
    node(stale.path(), "broken.yml", "broken.yml");
    let unreadable = fixture();
    std::fs::write(
        unreadable.path().join(".yidam/lint-baseline.yml"),
        "entries: [unclosed\n",
    )
    .unwrap();

    let mut seen = std::collections::BTreeSet::new();
    for dir in [&clean, &blessed, &broken, &stale, &unreadable] {
        for args in [
            &["lint"][..],
            &["lint", "--warn"],
            &["lint", "--commits"],
            &["graph-check"],
        ] {
            let text = common::run(dir.path(), args).code;
            seen.insert((args.join(" "), text));
            for format in ["json", "github", "sarif"] {
                let r = common::run(dir.path(), &with(args, &["--format", format]));
                assert_eq!(r.code, text, "{args:?} --format {format}: {}", r.said());
            }
        }
    }
    // Both gates answered both ways, or the comparison held nothing.
    for gate in ["lint", "graph-check"] {
        for code in [0, 1] {
            assert!(seen.contains(&(gate.to_string(), code)), "{seen:?}");
        }
    }
    let doc = common::run(unreadable.path(), &["lint", "--warn", "--format", "json"]).json();
    common::assert_field_printed("lint", "gate.baseline_unreadable", [&doc], &[]);
}

#[test]
fn a_stale_baseline_entry_is_annotated_on_the_baseline() {
    let tmp = fixture();
    let root = tmp.path();
    node(root, "broken.yml", "gone.yml");
    common::run(root, &["lint", "--bless"]).ok();
    let r = common::run(root, &["lint", "--format", "github"]);
    assert_eq!(r.code, 0, "{}", r.said());
    // Inherited debt is a notice that says so, and no error at all.
    assert!(!r.stdout.contains("::error "), "{}", r.stdout);
    assert!(
        r.stdout
            .contains("title=dangling-edge (already in the baseline)%3A "),
        "{}",
        r.stdout
    );
    std::fs::remove_file(root.join(".yidam/corpus/concept/broken.yml")).unwrap();
    let r = common::run(root, &["lint", "--format", "github"]);
    assert_eq!(r.code, 1, "{}", r.said());
    assert!(
        r.stdout
            .contains("::error file=.yidam/lint-baseline.yml,title=baseline-stale%3A "),
        "{}",
        r.stdout
    );
}

/// Two findings on one node, blessed one commit apart, with the first out of time (#2846).
///
/// Every report has to say the same of them. Repairing the finding whose entry ran out clears
/// the expiry, and repairing the other and blessing does not.
#[test]
fn one_expired_entry_does_not_expire_the_other_on_its_node() {
    let tmp = fixture();
    let root = tmp.path();
    let broken = |targets: &[&str]| {
        node(root, "broken.yml", targets[0]);
        let path = root.join(".yidam/corpus/concept/broken.yml");
        let text = std::fs::read_to_string(&path).unwrap();
        let more: String = targets[1..]
            .iter()
            .map(|t| format!("  - relationship: refines\n    target: \"{t}\"\n"))
            .collect();
        std::fs::write(path, text + &more).unwrap();
    };
    let commit = |message: &str| {
        common::git::git(root, &["add", "-A"]);
        common::git::git(root, &["commit", "-q", "-m", message]);
    };
    let baseline = root.join(".yidam/lint-baseline.yml");
    let bless = || {
        common::run(root, &["lint", "--bless"]).ok();
    };
    // One commit for the node, then its blessing, which is stamped with that commit.
    let _ = std::fs::remove_file(&baseline);
    broken(&["gone-a.yml"]);
    commit("establish: a node with one broken edge");
    bless();
    broken(&["gone-a.yml", "gone-b.yml"]);
    commit("establish: a second broken edge");
    bless();
    let text = std::fs::read_to_string(&baseline).unwrap();
    std::fs::write(
        &baseline,
        text.replacen(
            "violations:",
            "expire_after: 2\nexpire_record: two-commits\nviolations:",
            1,
        ),
    )
    .unwrap();
    std::fs::create_dir_all(root.join(".yidam/decisions")).unwrap();
    std::fs::write(
        root.join(".yidam/decisions/two-commits.yml"),
        "id: two-commits\nsummary: Two.\nrationale: Enough.\nexpire_after: 2\n",
    )
    .unwrap();

    // The fixture has inherited debt of its own, so only this node's lines are read.
    let ours = "[dangling-edge] .yidam/corpus/concept/broken.yml";
    let lint = |under: &str| {
        let r = common::run(root, &["lint"]);
        assert_eq!(r.code, 1, "{}", r.said());
        let (_, listed) = r.stderr.split_once(under).unwrap_or_default();
        let listed = listed.split("\n\n").next().unwrap_or_default();
        let ours = listed.lines().filter(|l| l.contains(ours));
        ours.map(|l| l.trim().to_string()).collect::<Vec<_>>()
    };
    let oldest = [format!("{ours} — baselined 2 commit(s) ago")];
    assert_eq!(lint("out of time"), oldest);
    let r = common::run(root, &["lint", "--format", "github"]);
    let marked: Vec<&str> = r
        .stdout
        .lines()
        .filter(|l| l.starts_with("::error ") && l.contains("gone-"))
        .collect();
    assert_eq!(marked.len(), 1, "{marked:?}");
    assert!(
        marked[0].contains("gone-a.yml (baselined 2 commit(s) ago, and out of time)"),
        "{marked:?}"
    );

    // The newer entry goes first in the file, as `--resolve` can leave it.
    let mut b: yidam_core::yaml::Value =
        yidam_core::yaml::from_str(&std::fs::read_to_string(&baseline).unwrap()).unwrap();
    b["violations"]["dangling-edge"]
        .as_sequence_mut()
        .unwrap()
        .reverse();
    let both = yidam_core::yaml::to_string(&b).unwrap();
    std::fs::write(&baseline, &both).unwrap();
    // Repairing the newer one leaves the older out of time, and blessing does not clear it.
    broken(&["gone-a.yml"]);
    assert_eq!(lint("out of time"), oldest);
    assert_eq!(lint("the baseline is stale"), [ours]);
    bless();
    assert_eq!(lint("out of time"), oldest);
    assert!(lint("the baseline is stale").is_empty());

    // Repairing the older one, with both still held, does clear it.
    std::fs::write(&baseline, &both).unwrap();
    broken(&["gone-b.yml"]);
    assert!(lint("out of time").is_empty());
    assert_eq!(lint("the baseline is stale"), [ours]);
}

/// A blessing with nothing changed changes nothing, whatever order a node's entries are in. Each
/// finding keeps its own `since` and `note`.
#[test]
fn a_bless_with_nothing_changed_leaves_the_file_as_it_was() {
    let tmp = fixture();
    let root = tmp.path();
    let head = common::git::out(root, &["log", "-1", "--format=%H"]);
    let said = |t: &str| format!("target does not exist: gone-{t}.yml");
    let path = root.join(".yidam/corpus/concept/broken.yml");
    let edges: String = ["b", "c"]
        .iter()
        .map(|t| format!("  - relationship: refines\n    target: \"gone-{t}.yml\"\n"))
        .collect();
    node(root, "broken.yml", "gone-a.yml");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text + &edges).unwrap();
    common::git::git(root, &["add", "-A"]);
    common::git::git(
        root,
        &["commit", "-q", "-m", "establish: three broken edges"],
    );
    common::run(root, &["lint", "--bless"]).ok();
    let newest = common::git::out(root, &["log", "-1", "--format=%H"]);
    assert_ne!(head, newest);

    let baseline = root.join(".yidam/lint-baseline.yml");
    let held = std::fs::read_to_string(&baseline).unwrap();
    let lines: Vec<&str> = held.lines().collect();
    let at = |t: &str| {
        let i = lines.iter().position(|l| l.contains(&said(t))).unwrap();
        i - 1
    };
    let (first, node_line) = (at("a"), lines[at("a")]);
    let entry = |t: &str, since: &str, note: &str| {
        format!(
            "{node_line}\n    detail: \"{}\"\n    since: {since}\n{note}",
            said(t)
        )
    };
    // In the history and not among the commits that touch the corpus, so it has no age. One that
    // names no commit at all is a different case: a blessing starts its clock again (#3270).
    common::git::git(
        root,
        &["commit", "-q", "--allow-empty", "-m", "note: nothing"],
    );
    let ageless = common::git::out(root, &["rev-parse", "HEAD"]);
    let (a, b, c) = (
        entry("a", &newest, ""),
        entry("b", &head, "    note: why b\n"),
        entry("c", &ageless, "    note: why c\n"),
    );
    for order in [[&a, &b, &c], [&c, &b, &a], [&b, &a, &c], [&c, &a, &b]] {
        let mut text = lines[..first].join("\n") + "\n";
        text.extend(order.map(String::as_str));
        text += &(lines[first + 9..].join("\n") + "\n");
        std::fs::write(&baseline, &text).unwrap();
        common::run(root, &["lint", "--bless"]).ok();
        assert_eq!(std::fs::read_to_string(&baseline).unwrap(), text);
    }
}

/// A corpus below the top of its repository, asked from a directory inside the corpus. GitHub
/// reads a path from the top.
#[test]
fn paths_are_relative_to_the_top_of_the_repository() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../sdks/parity/fixtures/reports/basic/repo");
    let tmp = tempfile::tempdir().unwrap();
    let corpus = tmp.path().join("research/water");
    std::fs::create_dir_all(&corpus).unwrap();
    common::copy_tree(&src, &corpus);
    node(&corpus, "broken.yml", "gone.yml");
    common::git::init(tmp.path(), "fixture@yidam.test", "Fixture");
    common::git::git(tmp.path(), &["add", "-A"]);
    common::git::git(tmp.path(), &["commit", "-q", "-m", "genesis: nested"]);

    let want = "research/water/.yidam/corpus/concept/broken.yml";
    let below = corpus.join(".yidam/corpus");
    for gate in ["lint", "graph-check"] {
        for (cwd, root) in [
            (&below, "."),
            (&corpus, "."),
            (&tmp.path().into(), "research/water"),
        ] {
            let r = common::run(cwd, &[gate, "--root", root, "--format", "github"]);
            assert!(
                r.stdout.contains(&format!("::error file={want},")),
                "{gate} --root {root}: {}",
                r.said()
            );
            let r = common::run(cwd, &[gate, "--root", root, "--format", "sarif"]);
            assert!(
                r.stdout.contains(&format!("\"uri\": \"{want}\"")),
                "{}",
                r.said()
            );
        }
    }

    // `--staged` runs over a scratch worktree, and names nothing in it.
    for gate in ["lint", "graph-check"] {
        let args = [
            gate,
            "--staged",
            "--root",
            "research/water",
            "--format",
            "github",
        ];
        let r = common::run(tmp.path(), &args);
        assert!(
            r.stdout.contains(&format!("::error file={want},")),
            "{}",
            r.said()
        );
    }
}

#[test]
fn a_commit_finding_names_the_commit_and_no_file() {
    let tmp = fixture();
    let r = common::run(tmp.path(), &["lint", "--commits", "--format", "github"]);
    let line = r
        .stdout
        .lines()
        .find(|l| l.starts_with("::") && l.contains("title=unrecognized-verb"))
        .unwrap_or_else(|| panic!("no commit finding: {}", r.said()));
    assert!(
        line.starts_with("::warning title=unrecognized-verb%3A "),
        "{line}"
    );

    let doc = common::run(tmp.path(), &["lint", "--commits", "--format", "sarif"]).json();
    let run = &doc["runs"][0];
    let is_commit = |id: &serde_json::Value| id == "unrecognized-verb";
    assert!(!run["results"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| is_commit(&r["ruleId"])));
    assert!(run["invocations"][0]["toolExecutionNotifications"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| is_commit(&n["associatedRule"]["id"])));
}

#[test]
fn the_sarif_is_valid_2_1_0() {
    let schema: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sarif-2.1.0.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let validator = jsonschema::validator_for(&schema).expect("the vendored schema compiles");

    let tmp = fixture();
    let root = tmp.path();
    node(root, "old.yml", "gone.yml");
    common::run(root, &["lint", "--bless"]).ok();
    node(root, "a b#c.yml", "gone\\n[x](1).yml");
    // Nothing in this one names a line.
    std::fs::write(root.join(".yidam/corpus/concept/bare.yml"), "label: Bare\n").unwrap();

    for gate in GATES {
        let doc = common::run(root, &with(gate, &["--format", "sarif"])).json();
        let errors: Vec<String> = validator.iter_errors(&doc).map(|e| e.to_string()).collect();
        assert!(errors.is_empty(), "{gate:?}: {errors:#?}");
        let run = &doc["runs"][0];
        let rules = run["tool"]["driver"]["rules"].as_array().unwrap();
        let results = run["results"].as_array().unwrap();
        for r in results {
            let rule = &rules[r["ruleIndex"].as_u64().unwrap() as usize];
            assert_eq!(rule["id"], r["ruleId"]);
            assert!(!rule["help"]["text"].as_str().unwrap().is_empty());
            // Code scanning refuses a result with no location.
            assert_eq!(r["locations"].as_array().unwrap().len(), 1, "{r:#}");
        }
        let physical = |r: &serde_json::Value| r["locations"][0]["physicalLocation"].clone();
        let lined = |want: bool| {
            results
                .iter()
                .any(|r| physical(r).get("region").is_some() == want)
        };
        assert!(lined(true) && lined(false), "{gate:?}: one shape only");
        assert!(
            results
                .iter()
                .any(|r| physical(r)["artifactLocation"]["uri"]
                    == ".yidam/corpus/concept/a%20b%23c.yml"),
            "{gate:?}"
        );
        let suppressed: Vec<_> = results
            .iter()
            .filter(|r| r["suppressions"].as_array().unwrap().len() == 1)
            .collect();
        assert_eq!(suppressed.is_empty(), gate[0] == "graph-check", "{gate:?}");
        assert!(suppressed.iter().all(|r| r["level"] == "note"));
    }

    // The validator can fail: a result's one required property is its message.
    let mut doc = common::run(root, &["lint", "--format", "sarif"]).json();
    doc["runs"][0]["results"][0]
        .as_object_mut()
        .unwrap()
        .remove("message");
    assert!(!validator.is_valid(&doc));
}

#[test]
fn a_flag_that_writes_is_refused_beside_either_format() {
    let tmp = fixture();
    let baseline = tmp.path().join(".yidam/lint-baseline.yml");
    let before = std::fs::read(&baseline).ok();
    for flag in ["--bless", "--init-baseline", "--fix", "--resolve"] {
        for format in ["github", "sarif"] {
            let r = common::run(tmp.path(), &["lint", flag, "--format", format]);
            assert_eq!(r.code, 2, "{flag} {format}: {}", r.said());
            assert!(r.said().contains(flag), "{}", r.said());
        }
    }
    assert_eq!(std::fs::read(&baseline).ok(), before);
}

/// The scaffold asks for annotations, and does not send its reader to an upload it lacks.
#[test]
fn the_scaffolds_gate_steps_annotate() {
    let ci = std::fs::read_to_string(common::repo_root().join("sadhana/github/workflows/ci.yml"))
        .unwrap();
    for gate in ["graph-check", "lint"] {
        let runs: Vec<&str> = ci
            .lines()
            .map(str::trim)
            .filter(|l| l.starts_with(&format!("run: yidam gates run {gate}")))
            .collect();
        assert_eq!(runs.len(), 1, "{gate}: {runs:?}");
        assert!(runs[0].ends_with("--format github"), "{}", runs[0]);
    }
}
