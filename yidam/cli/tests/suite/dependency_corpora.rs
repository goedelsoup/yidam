//! An installed dependency is readable, and is not an edge target.
//!
//! `yidam tonpa` resolved a source, fetched a bundle, hashed it, wrote a lock, verified
//! against it — and unpacked a whole corpus into `.yidam/tonpa/<pkg>/` that nothing in the
//! CLI ever read. A repository could declare a dependency, verify it, commit the lock, and
//! observe no difference in anything the tool could tell it.
//!
//! These tests pin the read layer, and the boundary around it. The boundary is the part
//! worth stating twice: an edge in this model is a claim, and the constitution governs who
//! may assert one. A citation into a corpus with a different ontology, its own electors, and
//! its own revision history is a different object from a local edge, and it wants its own
//! argument rather than arriving as a side effect of a package manager.

use std::path::Path;

/// Write an installed dependency the way `tonpa install` leaves one: a manifest beside a
/// corpus laid out exactly like this repository's own, and the lock entry naming it (#1995).
fn install_dep(root: &Path, pkg: &str, class: &str, name: &str, label: &str) {
    crate::common::lock_names(root, &[pkg]);
    let base = root.join(".yidam").join("tonpa").join(pkg);
    std::fs::create_dir_all(base.join("corpus").join(class)).unwrap();
    std::fs::write(
        base.join("manifest.yml"),
        "bundle_version: \"1\"\ncommit: \"abc1234\"\ngenesis: \"2026-01-01\"\n",
    )
    .unwrap();
    std::fs::write(
        base.join("corpus").join(class).join(format!("{name}.yml")),
        format!("class: {class}\nlabel: {label}\ndescription: about {label}\n"),
    )
    .unwrap();
}

#[test]
fn an_installed_dependency_is_discovered_and_parsed() {
    let tmp = tempfile::tempdir().unwrap();
    install_dep(
        tmp.path(),
        "watermarks",
        "concept",
        "tailwater",
        "Tailwater",
    );

    assert_eq!(
        yidam::model::dependency_names(tmp.path()).unwrap(),
        vec!["watermarks"]
    );

    let nodes = yidam::model::dependency_nodes(tmp.path(), "watermarks").unwrap();
    assert_eq!(nodes.len(), 1, "expected one node, got {nodes:?}");
    assert_eq!(nodes[0].id, "concept/tailwater");
    assert_eq!(nodes[0].label, "Tailwater");
    assert_eq!(nodes[0].origin.as_deref(), Some("watermarks"));
    assert!(!nodes[0].is_local());
}

/// A directory without a manifest is not an installed package.
///
/// `.yidam/tonpa/` also holds `tonpa.lock`, and a half-extracted or hand-made directory
/// should not be reported as a dependency — "what is on disk" has to mean something
/// stricter than "what is in this folder".
#[test]
fn a_directory_without_a_manifest_is_not_a_package() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join(".yidam/tonpa/junk/corpus/concept")).unwrap();
    std::fs::write(tmp.path().join(".yidam/tonpa/tonpa.lock"), "packages = []").unwrap();
    assert!(yidam::model::dependency_names(tmp.path())
        .unwrap()
        .is_empty());
}

/// Two corpora may hold the same `class/name`, and a bare id cannot tell them apart.
#[test]
fn a_foreign_node_is_qualified_by_its_package() {
    let tmp = tempfile::tempdir().unwrap();
    install_dep(tmp.path(), "alpha", "concept", "shared", "Alpha's");
    install_dep(tmp.path(), "beta", "concept", "shared", "Beta's");

    let nodes = yidam::model::all_dependency_nodes(tmp.path()).unwrap();
    let ids: Vec<String> = nodes.iter().map(|n| n.qualified_id()).collect();
    assert_eq!(ids, vec!["alpha::concept/shared", "beta::concept/shared"]);

    // The bare ids collide, which is exactly why the qualified form has to exist.
    let bare: Vec<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(bare, vec!["concept/shared", "concept/shared"]);
}

/// A repository with no dependencies reads as none, not as an error.
#[test]
fn no_dependencies_is_an_empty_answer() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(yidam::model::dependency_names(tmp.path())
        .unwrap()
        .is_empty());
    assert!(yidam::model::all_dependency_nodes(tmp.path())
        .unwrap()
        .is_empty());
    assert!(yidam::model::dependency_nodes(tmp.path(), "absent")
        .unwrap()
        .is_empty());
}

/// Class schema files sit beside the class directories and are not instances.
#[test]
fn ont_schema_files_are_not_read_as_nodes() {
    let tmp = tempfile::tempdir().unwrap();
    install_dep(tmp.path(), "pkg", "concept", "real", "Real");
    std::fs::write(
        tmp.path().join(".yidam/tonpa/pkg/corpus/concept.ont.yml"),
        "class: concept\n",
    )
    .unwrap();

    let nodes = yidam::model::dependency_nodes(tmp.path(), "pkg").unwrap();
    assert_eq!(
        nodes.len(),
        1,
        "a .ont.yml schema is not an instance: {:?}",
        nodes.iter().map(|n| &n.id).collect::<Vec<_>>()
    );
}

// ── path dependencies ─────────────────────────────────────────────────────────
//
// A sibling repository read where it sits. Not fetched, not hashed, not locked — hashing a
// working tree that changes under you records nothing. It is the only form that supports a
// development loop, which is also the common case for one person with several derivations
// on one machine.

/// Write a yidam repository at `dir` holding one corpus node.
fn sibling_repo(dir: &Path, class: &str, name: &str, label: &str) {
    let corpus = dir.join(".yidam").join("corpus").join(class);
    std::fs::create_dir_all(&corpus).unwrap();
    std::fs::write(
        corpus.join(format!("{name}.yml")),
        format!("class: {class}\nlabel: {label}\ndescription: about {label}\n"),
    )
    .unwrap();
}

fn declare(root: &Path, body: &str) {
    std::fs::create_dir_all(root.join(".yidam")).unwrap();
    std::fs::write(root.join(".yidam").join("tonpa.toml"), body).unwrap();
}

#[test]
fn a_path_dependency_is_read_from_where_it_sits() {
    let tmp = tempfile::tempdir().unwrap();
    let consumer = tmp.path().join("consumer");
    std::fs::create_dir_all(&consumer).unwrap();
    sibling_repo(&tmp.path().join("producer"), "concept", "weir", "Weir");
    declare(
        &consumer,
        "[dependencies.producer]\npath = \"../producer\"\n",
    );

    assert_eq!(
        yidam::model::dependency_names(&consumer).unwrap(),
        vec!["producer"]
    );
    let nodes = yidam::model::dependency_nodes(&consumer, "producer").unwrap();
    assert_eq!(nodes.len(), 1, "{nodes:?}");
    assert_eq!(nodes[0].qualified_id(), "producer::concept/weir");
    assert_eq!(nodes[0].origin.as_deref(), Some("producer"));
}

/// An edit in the producer is visible in the consumer with no fetch, no lock, no reinstall.
///
/// This is the entire reason path dependencies exist. If it needed a release cycle the
/// mechanism would not support the loop it is for, and the fastest way to iterate on
/// cross-corpus work would remain "do not use the mechanism".
#[test]
fn an_edit_in_the_producer_is_visible_immediately() {
    let tmp = tempfile::tempdir().unwrap();
    let consumer = tmp.path().join("consumer");
    let producer = tmp.path().join("producer");
    std::fs::create_dir_all(&consumer).unwrap();
    sibling_repo(&producer, "concept", "weir", "Weir");
    declare(
        &consumer,
        "[dependencies.producer]\npath = \"../producer\"\n",
    );

    assert_eq!(
        yidam::model::dependency_nodes(&consumer, "producer").unwrap()[0].label,
        "Weir"
    );

    // Edit the producer in place — no republish, no reinstall.
    sibling_repo(&producer, "concept", "weir", "Weir (revised)");
    assert_eq!(
        yidam::model::dependency_nodes(&consumer, "producer").unwrap()[0].label,
        "Weir (revised)",
        "a path dependency that caches is not a path dependency"
    );
}

/// A path declaration wins over an unpacked directory of the same name.
///
/// Silently preferring a stale fetched copy would make an edit appear to have no effect,
/// which is the one failure a development loop must not have.
#[test]
fn a_path_declaration_shadows_a_fetched_copy_of_the_same_name() {
    let tmp = tempfile::tempdir().unwrap();
    let consumer = tmp.path().join("consumer");
    std::fs::create_dir_all(&consumer).unwrap();
    sibling_repo(
        &tmp.path().join("producer"),
        "concept",
        "weir",
        "from the path",
    );
    install_dep(&consumer, "producer", "concept", "weir", "from the bundle");
    declare(
        &consumer,
        "[dependencies.producer]\npath = \"../producer\"\n",
    );

    // The name must appear ONCE. Asserting only through `dependency_nodes` would not catch
    // a missing dedup: that function takes the first match and path declarations are pushed
    // first, so ordering alone would keep it looking right while the dependency was listed
    // twice everywhere else.
    assert_eq!(
        yidam::model::dependency_names(&consumer).unwrap(),
        vec!["producer"],
        "a name declared as a path and also unpacked must resolve to one dependency"
    );
    assert_eq!(
        yidam::model::all_dependency_nodes(&consumer).unwrap().len(),
        1,
        "the shadowed copy must not contribute nodes of its own"
    );

    let nodes = yidam::model::dependency_nodes(&consumer, "producer").unwrap();
    assert_eq!(
        nodes.len(),
        1,
        "the name must resolve once, not twice: {nodes:?}"
    );
    assert_eq!(nodes[0].label, "from the path");
}

/// A sibling that is not on this machine is a normal state, not an error.
///
/// Someone else clones the consumer without the producer beside it. "What can be read" is a
/// different question from "what is declared", and only the second is `tonpa status`'s.
#[test]
fn a_path_that_does_not_exist_is_skipped_not_fatal() {
    let tmp = tempfile::tempdir().unwrap();
    declare(tmp.path(), "[dependencies.absent]\npath = \"../nowhere\"\n");
    assert!(yidam::model::dependency_names(tmp.path())
        .unwrap()
        .is_empty());
    assert!(yidam::model::all_dependency_nodes(tmp.path())
        .unwrap()
        .is_empty());
}

// ── path dependencies, through the commands rather than the read layer ────────
//
// `deps::resolved` read a path dependency correctly from the day #202 landed. The three
// `tonpa` query commands did not, and they disagreed with it and with each other:
//
//   tonpa status   →  [missing lock] producer — run `yidam tonpa install`
//   tonpa install  →  Error: local path dependencies not yet supported: ../producer
//
// So the command that diagnosed the problem prescribed the command that refused to fix it,
// about a dependency that was working. Worse, `install`'s failure was a `?` on the first
// path dependency in name order, which aborted the run — one path dependency stopped every
// *fetched* dependency after it from installing.
//
// These go through the binary on purpose. The bug was never in the read layer, and a test
// that called `deps::resolved` would have passed throughout.

use crate::common;
use crate::common::run;

/// A consumer repository declaring `producer` as a path dependency, and the producer beside
/// it. Returns the tempdir (kept alive by the caller) and the consumer's path.
fn producer_and_consumer(extra_toml: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let producer = tmp.path().join("producer");
    std::fs::create_dir_all(producer.join(".yidam/corpus/concept")).unwrap();
    std::fs::write(
        producer.join(".yidam/corpus/concept/alpha.yml"),
        "class: concept\nlabel: Alpha\ndescription: about Alpha\n",
    )
    .unwrap();

    let consumer = tmp.path().join("consumer");
    std::fs::create_dir_all(consumer.join(".yidam")).unwrap();
    // A real git repository: `repo_root` resolves the path relative to the toplevel, and a
    // fallback to the working directory would make this test pass for the wrong reason.
    common::git::git(&consumer, &["init", "-q"]);
    std::fs::write(
        consumer.join(".yidam/tonpa.toml"),
        format!("[dependencies.producer]\npath = \"../producer\"\n{extra_toml}"),
    )
    .unwrap();
    (tmp, consumer)
}

#[test]
fn status_reports_a_path_dependency_as_linked_rather_than_missing() {
    let (_tmp, consumer) = producer_and_consumer("");
    let r = run(&consumer, &["tonpa", "status"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains("[linked]") && r.stdout.contains("../producer"),
        "a readable path dependency must report as linked: {}",
        r.stdout
    );
    assert!(
        !r.stdout.contains("[missing lock]"),
        "a path dependency has nothing to lock, so it must not be reported as unlocked: {}",
        r.stdout
    );
}

/// `lint` refuses a `tonpa.toml` that does not parse, naming the file and the line (#1616).
/// Its checks read the declarations leniently, so the typo used to lint as a corpus that
/// depends on nothing. The control is the same repository before the typo, in both formats.
#[test]
fn lint_refuses_a_tonpa_toml_that_does_not_parse() {
    let (_tmp, consumer) = producer_and_consumer("");
    for args in [&["lint"][..], &["lint", "--format", "json"][..]] {
        let r = run(&consumer, args);
        assert!(
            !r.stderr.contains("tonpa.toml"),
            "control, {args:?}: stdout: {}\nstderr: {}",
            r.stdout,
            r.stderr
        );
    }

    let path = consumer.join(".yidam/tonpa.toml");
    let declared = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{declared}\n[broken\n")).unwrap();
    for args in [&["lint"][..], &["lint", "--format", "json"][..]] {
        let r = run(&consumer, args);
        assert_ne!(r.code, 0, "{args:?}: stdout: {}", r.stdout);
        assert!(
            r.stderr.contains("parsing") && r.stderr.contains("tonpa.toml: line 4, column "),
            "{args:?}: stderr: {}",
            r.stderr
        );
    }
}

#[test]
fn status_reports_a_path_dependency_that_does_not_resolve() {
    let (_tmp, consumer) = producer_and_consumer("");
    std::fs::write(
        consumer.join(".yidam/tonpa.toml"),
        "[dependencies.gone]\npath = \"../nope\"\n",
    )
    .unwrap();
    let r = run(&consumer, &["tonpa", "status"]);
    assert!(
        r.stdout.contains("[path missing]"),
        "a path that resolves to no corpus is the one path-dependency state worth flagging: {}",
        r.stdout
    );
}

#[test]
fn install_skips_a_path_dependency_instead_of_failing_on_it() {
    let (_tmp, consumer) = producer_and_consumer("");
    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        !r.stderr.contains("not yet supported"),
        "install must not claim path dependencies are unsupported: {}",
        r.stderr
    );
}

#[test]
fn a_path_dependency_does_not_abort_the_install_of_a_fetched_one() {
    // `aaa` sorts before `producer` in the BTreeMap this iterates, so before the fix the
    // path dependency was reached second — and the run still had to survive it to report on
    // the fetched one. Naming the fetched dependency `zzz` puts it *after* the path one,
    // which is the ordering that actually aborted.
    let (_tmp, consumer) = producer_and_consumer(
        "\n[dependencies.zzz]\nurl = \"https://example.invalid/bundle.yiz\"\n",
    );
    let r = run(&consumer, &["tonpa", "install"]);
    // The fetch of `zzz` fails: the host does not resolve, deliberately — this test must not
    // touch the network. What matters is that the run got *to* it, so the failure names the
    // fetched dependency rather than the path one.
    assert!(
        !r.stderr.contains("not yet supported"),
        "the path dependency must not be what stops the run: {}",
        r.stderr
    );
}

#[test]
fn update_declines_a_named_path_dependency_with_a_reason() {
    let (_tmp, consumer) = producer_and_consumer("");
    let r = run(&consumer, &["tonpa", "update", "producer"]);
    assert_ne!(
        r.code, 0,
        "naming a path dependency is an error, not a no-op"
    );
    assert!(
        r.stderr.contains("path dependency") && r.stderr.contains("editing it"),
        "the error must say why nothing happened and what to do instead: {}",
        r.stderr
    );
}

#[test]
fn update_with_only_path_dependencies_says_so_rather_than_exiting_silently() {
    let (_tmp, consumer) = producer_and_consumer("");
    let r = run(&consumer, &["tonpa", "update"]);
    assert_eq!(r.code, 0, "stderr: {}", r.stderr);
    assert!(
        r.stdout.contains("Nothing to update"),
        "silence here reads as 'updated, no changes': {}",
        r.stdout
    );
}

// ── a path dependency pinned to a commit (#1466) ──────────────────────────────
//
// city-engine read six sibling corpora at commits and had neither form: fetched needs a
// release, path is unpinned. It built a `corpora.toml` of pins, copied packs, and a binary
// that mirrored 65 sibling class files into its own corpus so `check-diff` would know the
// names. These go through the binary, for the reason the section above gives.

/// A git repository producing a corpus with one class and one instance, committed. Returns
/// the commit.
fn committed_producer(dir: &Path, class: &str, node: &str) -> String {
    let corpus = dir.join(".yidam/corpus");
    std::fs::create_dir_all(corpus.join(class)).unwrap();
    std::fs::write(
        corpus.join(format!("{class}.ont.yml")),
        format!("class: {class}\nlabel: {class}\n"),
    )
    .unwrap();
    std::fs::write(
        corpus.join(class).join(format!("{node}.yml")),
        format!("class: {class}\nlabel: {node}\n"),
    )
    .unwrap();
    common::git::git(dir, &["init", "-q"]);
    common::git::git(dir, &["config", "user.name", "t"]);
    common::git::git(dir, &["config", "user.email", "t@example.invalid"]);
    common::git::git(dir, &["add", "-A"]);
    common::git::git_at(
        dir,
        &["commit", "-q", "--no-gpg-sign", "-m", "genesis: producer"],
        common::git::FIXTURE_DATE,
    );
    common::git::out(dir, &["rev-parse", "HEAD"])
}

/// A consumer beside a committed producer, with nothing declared yet.
fn pinned_fixture() -> (
    tempfile::TempDir,
    std::path::PathBuf,
    std::path::PathBuf,
    String,
) {
    let tmp = tempfile::tempdir().unwrap();
    let producer = tmp.path().join("producer");
    let sha = committed_producer(&producer, "gauge-station", "alpha");
    let consumer = tmp.path().join("consumer");
    std::fs::create_dir_all(consumer.join(".yidam/corpus")).unwrap();
    common::git::git(&consumer, &["init", "-q"]);
    (tmp, consumer, producer, sha)
}

fn node_names(root: &Path) -> Vec<String> {
    yidam::model::all_dependency_nodes(root)
        .unwrap()
        .into_iter()
        .map(|n| n.label)
        .collect()
}

#[test]
fn add_with_a_commit_pins_locks_and_reads_the_corpus_at_that_commit() {
    let (_tmp, consumer, producer, sha) = pinned_fixture();

    let r = run(
        &consumer,
        &["tonpa", "add", &format!("../producer@{}", &sha[..8])],
    );
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);

    // Declared at the *full* commit, whatever abbreviation was typed.
    let toml = std::fs::read_to_string(consumer.join(".yidam/tonpa.toml")).unwrap();
    assert!(toml.contains(&format!("rev = \"{sha}\"")), "{toml}");
    let lock = std::fs::read_to_string(consumer.join(".yidam/tonpa/tonpa.lock")).unwrap();
    assert!(lock.contains(&format!("rev = \"{sha}\"")), "{lock}");

    // The producer moves on — an uncommitted edit and a new commit. Neither is read.
    std::fs::write(
        producer.join(".yidam/corpus/gauge-station/beta.yml"),
        "class: gauge-station\nlabel: beta\n",
    )
    .unwrap();
    common::git::git(&producer, &["add", "-A"]);
    common::git::git_at(
        &producer,
        &["commit", "-q", "--no-gpg-sign", "-m", "add beta"],
        common::git::FIXTURE_DATE,
    );
    assert_eq!(node_names(&consumer), vec!["alpha".to_string()]);

    let r = run(&consumer, &["tonpa", "status"]);
    assert!(
        r.stdout.contains("[ok]") && r.stdout.contains("pinned"),
        "{}",
        r.stdout
    );
    let r = run(&consumer, &["tonpa", "verify"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
}

/// The node count `tonpa add` locks for a pinned path is the number of nodes the graph gets
/// from it (#1945). The producer has three nodes in two classes, and a class file for each;
/// the class files used to be counted, so the lock, `tonpa list` and the `add` line said 5.
#[test]
fn add_locks_the_node_count_the_graph_reads_not_the_class_files() {
    let tmp = tempfile::tempdir().unwrap();
    let producer = tmp.path().join("producer");
    let corpus = producer.join(".yidam/corpus");
    for (file, body) in [
        ("gage.ont.yml", "class: gage\nlabel: gage\n"),
        (
            "gage/canyon-outlet.yml",
            "class: gage\nlabel: Canyon outlet\n",
        ),
        ("gage/mill-creek.yml", "class: gage\nlabel: Mill creek\n"),
        ("site.ont.yml", "class: site\nlabel: site\n"),
        ("site/dam.yml", "class: site\nlabel: Dam\n"),
    ] {
        let path = corpus.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    common::git::git(&producer, &["init", "-q"]);
    common::git::git(&producer, &["config", "user.name", "t"]);
    common::git::git(&producer, &["config", "user.email", "t@example.invalid"]);
    common::git::git(&producer, &["add", "-A"]);
    common::git::git_at(
        &producer,
        &["commit", "-q", "--no-gpg-sign", "-m", "genesis: producer"],
        common::git::FIXTURE_DATE,
    );
    let sha = common::git::out(&producer, &["rev-parse", "HEAD"]);
    let consumer = tmp.path().join("consumer");
    std::fs::create_dir_all(consumer.join(".yidam/corpus")).unwrap();
    common::git::git(&consumer, &["init", "-q"]);

    let r = run(&consumer, &["tonpa", "add", &format!("../producer@{sha}")]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);

    // What the graph reads, two ways: the model's reader, and a query across the dependency.
    let read = yidam::model::dependency_nodes(&consumer, "producer")
        .unwrap()
        .len();
    let r = run(&consumer, &["query", "--across", "*", "--format", "json"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let doc: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
    common::assert_prints("query", [&doc], &["scope = across"]);
    let queried = doc["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["origin"] == "producer")
        .count();
    assert_eq!((read, queried), (3, 3));

    let lock = std::fs::read_to_string(consumer.join(".yidam/tonpa/tonpa.lock")).unwrap();
    assert!(lock.contains("\nnodes = 3\n"), "{lock}");
    let r = run(&consumer, &["tonpa", "list"]);
    let row = r
        .stdout
        .lines()
        .find(|l| l.starts_with("producer "))
        .unwrap_or_else(|| panic!("no row for producer: {}", r.stdout));
    assert_eq!(
        row.split_whitespace().nth(1),
        Some("3"),
        "tonpa list: {}",
        r.stdout
    );
}

/// The installed copy is a build product: deleted, `install` writes it back from the
/// producer's objects at the locked commit — even with the producer's HEAD elsewhere.
#[test]
fn install_restores_a_pinned_path_at_its_commit() {
    let (_tmp, consumer, producer, sha) = pinned_fixture();
    assert_eq!(
        run(&consumer, &["tonpa", "add", &format!("../producer@{sha}")]).code,
        0
    );
    std::fs::write(
        producer.join(".yidam/corpus/gauge-station/beta.yml"),
        "label: b\n",
    )
    .unwrap();
    common::git::git(&producer, &["add", "-A"]);
    common::git::git(&producer, &["commit", "-q", "--no-gpg-sign", "-m", "beta"]);

    std::fs::remove_dir_all(consumer.join(".yidam/tonpa/producer")).unwrap();
    let r = run(&consumer, &["tonpa", "status"]);
    assert!(r.stdout.contains("[not installed]"), "{}", r.stdout);

    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert_eq!(node_names(&consumer), vec!["alpha".to_string()]);
    assert_eq!(run(&consumer, &["tonpa", "verify"]).code, 0);
}

// ── a pinned path fetched from its remote (#3088) ─────────────────────────────
//
// A derived repository pinned a sibling and cited a node in it. The copy under
// `.yidam/tonpa/` is ignored, so a CI runner had the declaration, the lock and no sibling,
// and `tonpa install` had nothing to read the commit out of.

/// `url` for a repository on this disk, as git reads a `file://` remote.
fn file_remote(dir: &Path) -> String {
    let dir = std::fs::canonicalize(dir).unwrap();
    format!("file://{}", dir.to_string_lossy().replace('\\', "/"))
}

/// A consumer that pinned `../producer` with a remote, then lost the sibling and the copy:
/// what a runner has after checking out the consumer alone. The remote is the producer,
/// moved to where no path dependency points.
fn runner_fixture() -> (tempfile::TempDir, std::path::PathBuf, String, String) {
    let (tmp, consumer, producer, sha) = pinned_fixture();
    let elsewhere = tmp.path().join("served");
    let remote = file_remote(&producer).replace("/producer", "/served");
    let r = run(
        &consumer,
        &[
            "tonpa",
            "add",
            &format!("../producer@{sha}"),
            "--remote",
            &remote,
        ],
    );
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    std::fs::rename(&producer, &elsewhere).unwrap();
    std::fs::remove_dir_all(consumer.join(".yidam/tonpa/producer")).unwrap();
    (tmp, consumer, sha, remote)
}

/// With no sibling, install fetches the locked commit from the declared remote, and the copy
/// is the one the lock already described: the lock does not move.
#[test]
fn install_fetches_a_pinned_path_from_its_remote_when_the_sibling_is_absent() {
    let (_tmp, consumer, sha, remote) = runner_fixture();
    let toml = std::fs::read_to_string(consumer.join(".yidam/tonpa.toml")).unwrap();
    assert!(toml.contains(&format!("remote = \"{remote}\"")), "{toml}");
    let lock_path = consumer.join(".yidam/tonpa/tonpa.lock");
    let before = std::fs::read_to_string(&lock_path).unwrap();

    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains(&format!("fetched from {remote}")),
        "{}",
        r.stdout
    );
    assert_eq!(node_names(&consumer), vec!["alpha".to_string()]);
    assert_eq!(run(&consumer, &["tonpa", "verify"]).code, 0);
    assert_eq!(std::fs::read_to_string(&lock_path).unwrap(), before);
    let manifest =
        std::fs::read_to_string(consumer.join(".yidam/tonpa/producer/manifest.yml")).unwrap();
    assert!(manifest.contains(&sha), "{manifest}");
    // The repository the commit was fetched into is gone, and so is its parent.
    assert!(!consumer.join(".yidam/tonpa/.fetch").exists());
}

/// Without a remote the same runner fails as it did, and says where it looked.
#[test]
fn install_without_a_remote_still_needs_the_sibling() {
    let (_tmp, consumer, _sha, remote) = runner_fixture();
    let toml_path = consumer.join(".yidam/tonpa.toml");
    let toml = std::fs::read_to_string(&toml_path).unwrap();
    std::fs::write(
        &toml_path,
        toml.replace(&format!("remote = \"{remote}\"\n"), ""),
    )
    .unwrap();

    let r = run(&consumer, &["tonpa", "install"]);
    assert_ne!(r.code, 0, "{}", r.stdout);
    assert!(r.stderr.contains("FAIL producer"), "{}", r.stderr);
    assert!(!consumer.join(".yidam/tonpa/producer").exists());
}

/// A commit fetched from the remote is held to the lock like one read from the sibling. A
/// remote that serves another corpus at the pin installs nothing.
#[test]
fn a_remote_that_does_not_match_the_lock_installs_nothing() {
    let (_tmp, consumer, _sha, _remote) = runner_fixture();
    let lock_path = consumer.join(".yidam/tonpa/tonpa.lock");
    let lock = std::fs::read_to_string(&lock_path).unwrap();
    let digest = lock
        .lines()
        .find_map(|l| l.strip_prefix("sha256 = \""))
        .and_then(|l| l.strip_suffix('"'))
        .unwrap()
        .to_string();
    std::fs::write(&lock_path, lock.replace(&digest, &"0".repeat(digest.len()))).unwrap();

    let r = run(&consumer, &["tonpa", "install"]);
    assert_ne!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stderr.contains("does not match tonpa.lock"),
        "{}",
        r.stderr
    );
    assert!(!consumer.join(".yidam/tonpa/producer").exists());
    assert!(!consumer.join(".yidam/tonpa/.fetch").exists());
}

/// The sibling is read whenever it is there, so a development loop never reaches for the
/// network: a remote that cannot be reached changes nothing.
#[test]
fn install_reads_the_sibling_before_the_remote() {
    let (tmp, consumer, _sha, _remote) = runner_fixture();
    std::fs::rename(tmp.path().join("served"), tmp.path().join("producer")).unwrap();

    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(!r.stdout.contains("fetched from"), "{}", r.stdout);
    assert_eq!(node_names(&consumer), vec!["alpha".to_string()]);
}

/// A remote is where a pin is fetched from. An unpinned path has no commit to fetch, and git
/// would run the command an `ext::` remote names.
#[test]
fn a_remote_is_refused_off_a_pinned_path_and_in_a_transport_git_would_run() {
    let (_tmp, consumer, _producer, sha) = pinned_fixture();
    let r = run(
        &consumer,
        &[
            "tonpa",
            "add",
            "../producer",
            "--remote",
            "https://example.invalid/p",
        ],
    );
    assert_ne!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stderr.contains("needs a pinned path dependency"),
        "{}",
        r.stderr
    );

    let r = run(
        &consumer,
        &[
            "tonpa",
            "add",
            &format!("../producer@{sha}"),
            "--remote",
            "ext::sh -c true",
        ],
    );
    assert_ne!(r.code, 0, "{}", r.stdout);
    assert!(r.stderr.contains("is not fetched from"), "{}", r.stderr);
    assert!(!consumer.join(".yidam/tonpa.toml").exists());
}

/// An installed copy that holds a git directory is not installed cleanly, and each command that
/// looks at the copy says so and what to do. None of them deletes it (#2955).
#[test]
fn a_copy_that_holds_a_git_directory_is_reported_and_left_in_place() {
    let (_tmp, consumer, _producer, sha) = pinned_fixture();
    assert_eq!(
        run(&consumer, &["tonpa", "add", &format!("../producer@{sha}")]).code,
        0
    );
    let copy = consumer.join(".yidam/tonpa/producer");
    let git = copy.join("roles/x.git");
    for file in ["HEAD", "objects/x", "refs/x"] {
        std::fs::create_dir_all(git.join(file).parent().unwrap()).unwrap();
        std::fs::write(git.join(file), "x").unwrap();
    }
    for args in [
        &["tonpa", "verify"][..],
        &["tonpa", "status"],
        &["tonpa", "install"],
        &["tonpa", "update"],
        &["doctor"],
    ] {
        let r = run(&consumer, args);
        let said = format!("{}{}", r.stdout, r.stderr);
        // `status` prints what it finds and exits 0 for all of it.
        assert_eq!(r.code == 0, args.contains(&"status"), "{args:?}: {said}");
        assert!(
            said.contains("git directory at roles/x.git"),
            "{args:?}: {said}"
        );
        assert!(
            said.contains("delete .yidam/tonpa/producer"),
            "{args:?}: {said}"
        );
        assert!(git.join("HEAD").is_file(), "{args:?} deleted it");
    }

    std::fs::remove_dir_all(&copy).unwrap();
    for args in [
        ["tonpa", "install"],
        ["tonpa", "verify"],
        ["tonpa", "status"],
    ] {
        let r = run(&consumer, &args);
        assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
    }
}

/// `add`, `install` and `update` install through no link: each names it and exits 2, and what the
/// link leads to is as it was. With the link gone, the same `install` installs.
#[test]
#[cfg(unix)]
fn a_dependency_is_not_installed_through_a_link() {
    for link in [
        ".yidam",
        ".yidam/tonpa",
        ".yidam/tonpa/producer",
        ".yidam/tonpa/.swap",
    ] {
        let (tmp, consumer, _, sha) = pinned_fixture();
        let away = tmp.path().join("away");
        let declared =
            format!("[dependencies.producer]\npath = \"../producer\"\nrev = \"{sha}\"\n");
        std::fs::remove_dir_all(consumer.join(".yidam")).unwrap();
        for at in ["producer", "producer.new", "tonpa/producer"] {
            std::fs::create_dir_all(away.join(at)).unwrap();
            std::fs::write(away.join(at).join("kept.txt"), "kept").unwrap();
        }
        let at = consumer.join(link);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&away, &at).unwrap();

        let said = format!("`{link}` is a symlink, so nothing is installed, written or removed");
        let refused = |args: &[&str]| {
            let before = linked_to(&away);
            let r = run(&consumer, args);
            assert_eq!(r.code, 2, "{link}, {args:?}: {}", r.said());
            assert!(r.stderr.contains(&said), "{link}, {args:?}: {}", r.said());
            assert_eq!(linked_to(&away), before, "{link}, {args:?}");
        };
        refused(&["tonpa", "add", &format!("../producer@{sha}")]);
        std::fs::write(consumer.join(".yidam/tonpa.toml"), &declared).unwrap();
        refused(&["tonpa", "install"]);
        refused(&["tonpa", "update"]);

        std::fs::remove_file(&at).unwrap();
        std::fs::create_dir_all(consumer.join(".yidam")).unwrap();
        std::fs::write(consumer.join(".yidam/tonpa.toml"), &declared).unwrap();
        let r = run(&consumer, &["tonpa", "install"]);
        assert_eq!(r.code, 0, "{link}: {}", r.said());
        assert!(consumer.join(".yidam/tonpa/producer/corpus").is_dir());
    }
}

/// Every path under `dir`, with a file's bytes.
#[cfg(unix)]
fn linked_to(dir: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Option<Vec<u8>>> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .map(|e| e.unwrap())
        .map(|e| (e.path().to_path_buf(), std::fs::read(e.path()).ok()))
        .collect()
}

/// A fetched dependency that is installed, with one part of it then moved away and linked back:
/// `install`, `update` and `remove` each name the link and exit 2, and change neither what it
/// leads to nor the declaration. With the part back in its place, `remove` removes the dependency.
#[test]
#[cfg(unix)]
fn a_fetched_dependency_is_not_changed_through_a_link() {
    for (name, link) in [
        ("upstream", ".yidam"),
        ("upstream", ".yidam/tonpa"),
        ("upstream", ".yidam/tonpa/upstream"),
        ("upstream", ".yidam/tonpa/tonpa.lock"),
        ("upstream", ".yidam/tonpa.toml"),
        ("upstream", ".yidam/tonpa/.swap/upstream.new"),
        ("org/up", ".yidam/tonpa"),
        ("org/up", ".yidam/tonpa/org"),
        ("org/up", ".yidam/tonpa/.swap/org"),
    ] {
        let (tmp, consumer, _) = fetched_added_as(name);
        let away = tmp.path().join("away");
        std::fs::create_dir(&away).unwrap();
        let (at, moved) = (consumer.join(link), away.join("moved"));
        let staging = link.contains(".swap");
        if staging {
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::create_dir_all(moved.join("up.new")).unwrap();
            std::fs::write(moved.join("up.new/kept.txt"), "kept").unwrap();
        } else {
            std::fs::rename(&at, &moved).unwrap();
        }
        std::os::unix::fs::symlink(&moved, &at).unwrap();

        let toml = consumer.join(".yidam/tonpa.toml");
        let before = (linked_to(&away), std::fs::read(&toml).unwrap());
        for command in ["install", "update", "remove"] {
            let mut args = vec!["tonpa", command];
            if command == "remove" {
                args.push(name);
            }
            let r = run(&consumer, &args);
            // `install` reads the declaration and does not write it.
            let reads = command == "install" && link.ends_with(".toml");
            assert_eq!(
                r.code,
                if reads { 0 } else { 2 },
                "{link}, {command}: {}",
                r.said()
            );
            assert_eq!(
                r.stderr.contains(&format!("`{link}` is a symlink")),
                !reads,
                "{link}, {command}: {}",
                r.said()
            );
            let after = (linked_to(&away), std::fs::read(&toml).unwrap());
            assert_eq!(after, before, "{link}, {command}");
            assert!(at.is_symlink(), "{link}, {command}");
        }

        std::fs::remove_file(&at).unwrap();
        if !staging {
            std::fs::rename(&moved, &at).unwrap();
        }
        let r = run(&consumer, &["tonpa", "remove", name]);
        assert_eq!(r.code, 0, "{link}: {}", r.said());
        assert!(!consumer.join(".yidam/tonpa").join(name).exists(), "{link}");
    }
}

/// A `tonpa.lock` or `tonpa.toml` that leads to no file is not made there, by a `path` dependency
/// with no `rev` either, which writes the declaration alone.
#[test]
#[cfg(unix)]
fn a_link_to_no_file_is_not_written_through() {
    for link in [".yidam/tonpa/tonpa.lock", ".yidam/tonpa.toml"] {
        let (tmp, consumer, producer, sha) = pinned_fixture();
        let made = tmp.path().join("made");
        let at = consumer.join(link);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&made, &at).unwrap();
        let mut runs = vec![vec![
            "tonpa".to_string(),
            "add".into(),
            format!("../producer@{sha}"),
        ]];
        if link.ends_with(".toml") {
            runs.push(vec!["tonpa".into(), "add".into(), "../producer".into()]);
        } else {
            std::fs::write(
                consumer.join(".yidam/tonpa.toml"),
                format!("[dependencies.up]\npath = \"../producer\"\nrev = \"{sha}\"\n"),
            )
            .unwrap();
            for args in [&["install"][..], &["update"], &["remove", "up"]] {
                let args = args.iter().map(|a| a.to_string());
                runs.push(std::iter::once("tonpa".to_string()).chain(args).collect());
            }
        }
        for args in runs {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let r = run(&consumer, &args);
            assert_eq!(r.code, 2, "{link}, {args:?}: {}", r.said());
            assert!(
                r.stderr.contains(&format!("`{link}` is a symlink")),
                "{link}, {args:?}: {}",
                r.said()
            );
            assert!(!made.exists(), "{link}, {args:?}");
        }
        assert!(producer.join(".yidam/corpus").is_dir());
    }
}

/// `update` moves the pin to the producer's HEAD, in the declaration and the lock at once —
/// the refresh commit city-engine made by hand across 58 files.
#[test]
fn update_moves_a_pinned_path_to_the_producers_head() {
    let (_tmp, consumer, producer, sha) = pinned_fixture();
    assert_eq!(
        run(&consumer, &["tonpa", "add", &format!("../producer@{sha}")]).code,
        0
    );
    std::fs::write(
        producer.join(".yidam/corpus/gauge-station/beta.yml"),
        "class: gauge-station\nlabel: beta\n",
    )
    .unwrap();
    common::git::git(&producer, &["add", "-A"]);
    common::git::git(&producer, &["commit", "-q", "--no-gpg-sign", "-m", "beta"]);
    let head = common::git::out(&producer, &["rev-parse", "HEAD"]);

    let r = run(&consumer, &["tonpa", "update", "producer"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let toml = std::fs::read_to_string(consumer.join(".yidam/tonpa.toml")).unwrap();
    assert!(toml.contains(&format!("rev = \"{head}\"")), "{toml}");
    let mut names = node_names(&consumer);
    names.sort();
    assert_eq!(names, vec!["alpha".to_string(), "beta".to_string()]);
    assert_eq!(run(&consumer, &["tonpa", "verify"]).code, 0);

    let r = run(&consumer, &["tonpa", "update", "producer"]);
    assert!(r.stdout.contains("already at"), "{}", r.stdout);
}

/// A `rev` that does not name a commit is refused before anything is written.
#[test]
fn add_refuses_a_rev_that_is_not_a_commit() {
    let (_tmp, consumer, _producer, _) = pinned_fixture();
    let r = run(&consumer, &["tonpa", "add", "../producer@no-such-ref"]);
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("is not a commit"), "{}", r.stderr);
    assert!(!consumer.join(".yidam/tonpa.toml").exists());
}

/// `check-diff` asks about a type named for nothing the ontology declares. A class the
/// pinned dependency declares is declared, and the question goes away — the control is the
/// same commit asked about before the dependency was added.
#[test]
fn check_diff_knows_a_class_a_dependency_declares() {
    let (_tmp, consumer, _producer, sha) = pinned_fixture();
    common::git::git(&consumer, &["config", "user.name", "t"]);
    common::git::git(&consumer, &["config", "user.email", "t@example.invalid"]);
    std::fs::write(consumer.join(".yidam/corpus/.keep"), "").unwrap();
    common::git::git(&consumer, &["add", "-A"]);
    common::git::git(
        &consumer,
        &["commit", "-q", "--no-gpg-sign", "-m", "genesis: consumer"],
    );
    std::fs::create_dir_all(consumer.join("crates/a/src")).unwrap();
    std::fs::write(
        consumer.join("crates/a/src/lib.rs"),
        "pub struct GaugeStation;\n",
    )
    .unwrap();
    common::git::git(&consumer, &["add", "-A"]);
    common::git::git(&consumer, &["commit", "-q", "--no-gpg-sign", "-m", "code"]);

    let asked = |consumer: &Path| {
        let r = run(
            consumer,
            &["check-diff", "HEAD~1..HEAD", "--format", "json"],
        );
        assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
        r.stdout.contains("\"name\":\"gauge-station\"")
            || r.stdout.contains("\"name\": \"gauge-station\"")
    };
    assert!(
        asked(&consumer),
        "the control: unknown before the dependency"
    );

    assert_eq!(
        run(&consumer, &["tonpa", "add", &format!("../producer@{sha}")]).code,
        0
    );
    assert!(!asked(&consumer), "known once the dependency declares it");
}

// ── a fetch that is never answered fails by a time limit (#1984) ──────────────

/// How a loopback server misbehaves once a client has connected.
#[derive(Clone, Copy)]
enum StallShape {
    /// Accepts and never writes.
    Silent,
    /// Sends a response head and part of the body, then goes quiet.
    HeadThenSilent,
    /// Sends a response head, then one byte every 100 ms without end.
    Trickle,
}

/// A loopback listener that stalls, and ends with the test: every thread watches `stop`, which
/// the drop sets.
struct StallServer {
    url: String,
    connections: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Drop for StallServer {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

fn stall_server(shape: StallShape) -> StallServer {
    use std::io::{Read, Write};
    use std::sync::atomic::Ordering::SeqCst;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/bundle.yiz", listener.local_addr().unwrap());
    let connections = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (seen, halt) = (connections.clone(), stop.clone());
    std::thread::spawn(move || {
        while !halt.load(SeqCst) {
            let Ok((mut sock, _)) = listener.accept() else {
                std::thread::sleep(std::time::Duration::from_millis(20));
                continue;
            };
            seen.fetch_add(1, SeqCst);
            let halt = halt.clone();
            std::thread::spawn(move || {
                sock.set_nonblocking(false).unwrap();
                if matches!(shape, StallShape::Silent) {
                    while !halt.load(SeqCst) {
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                    return;
                }
                let mut got = Vec::new();
                let mut buf = [0u8; 4096];
                while !String::from_utf8_lossy(&got).contains("\r\n\r\n") {
                    match sock.read(&mut buf) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => got.extend_from_slice(&buf[..n]),
                    }
                }
                let head = "HTTP/1.1 200 OK\r\ncontent-type: application/gzip\r\n\
                            content-length: 100000000\r\n\r\n";
                if sock.write_all(head.as_bytes()).is_err() {
                    return;
                }
                if matches!(shape, StallShape::HeadThenSilent) {
                    let _ = sock.write_all(&[0x1f; 100]);
                }
                while !halt.load(SeqCst) {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    if matches!(shape, StallShape::Trickle) && sock.write_all(&[0x1f]).is_err() {
                        return;
                    }
                }
            });
        }
    });
    StallServer {
        url,
        connections,
        stop,
    }
}

/// The consumer of [`fetched_added`], its dependency declared at `url` instead of the server
/// that answered. Returns the lock as `add` wrote it.
fn stall_consumer(url: &str) -> (tempfile::TempDir, std::path::PathBuf, String) {
    let (tmp, consumer, lock) = fetched_added();
    let toml = consumer.join(".yidam/tonpa.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    assert_eq!(text.matches("url = \"").count(), 1, "{text}");
    let edited: String = text
        .lines()
        .map(|l| {
            if l.trim_start().starts_with("url = ") {
                format!("url = \"{url}\"\n")
            } else {
                format!("{l}\n")
            }
        })
        .collect();
    std::fs::write(&toml, edited).unwrap();
    (tmp, consumer, lock)
}

/// `tonpa <sub>` in `consumer` with the two limits set on the command alone; how long it took.
/// A command still going after a minute is killed and fails the test, so a fetch that never
/// ends cannot hold the suite.
fn stall_run(
    consumer: &Path,
    sub: &str,
    idle: &str,
    total: &str,
) -> (common::Run, std::time::Duration) {
    stall_run_args(consumer, &["tonpa", sub], idle, total)
}

/// [`stall_run`] for any command line, in `dir`.
fn stall_run_args(
    dir: &Path,
    args: &[&str],
    idle: &str,
    total: &str,
) -> (common::Run, std::time::Duration) {
    let sub = args.join(" ");
    let started = std::time::Instant::now();
    let (out, err) = (dir.join("stall.out"), dir.join("stall.err"));
    let mut child = common::yidam()
        .current_dir(dir)
        .args(args)
        .env("YIDAM_FETCH_IDLE_SECS", idle)
        .env("YIDAM_FETCH_TOTAL_SECS", total)
        .stdout(std::fs::File::create(&out).unwrap())
        .stderr(std::fs::File::create(&err).unwrap())
        .spawn()
        .unwrap();
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        if started.elapsed() > std::time::Duration::from_secs(60) {
            child.kill().unwrap();
            let _ = child.wait();
            panic!("`{sub}` was still waiting after 60 s with the limits at {idle}/{total}");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let run = common::Run {
        stdout: std::fs::read_to_string(&out).unwrap(),
        stderr: std::fs::read_to_string(&err).unwrap(),
        code: status.code().unwrap_or(-1),
    };
    std::fs::remove_file(out).unwrap();
    std::fs::remove_file(err).unwrap();
    (run, started.elapsed())
}

/// A stalled fetch failed inside `bound` seconds and said which address and which limit.
fn stall_assert_timed_out(
    r: &common::Run,
    took: std::time::Duration,
    bound: u64,
    url: &str,
    phrases: &[&str],
) {
    assert_ne!(r.code, 0, "{}", r.said());
    assert!(
        took < std::time::Duration::from_secs(bound),
        "took {took:?}\n{}",
        r.said()
    );
    for p in std::iter::once(&url).chain(phrases) {
        assert!(r.stderr.contains(p), "no {p:?} in:\n{}", r.said());
    }
    assert!(r.stderr.contains("timed out"), "{}", r.said());
}

#[test]
fn update_fails_by_the_idle_limit_on_a_server_that_never_answers() {
    let server = stall_server(StallShape::Silent);
    let (_tmp, consumer, lock) = stall_consumer(&server.url);
    let (r, took) = stall_run(&consumer, "update", "2", "60");
    stall_assert_timed_out(
        &r,
        took,
        20,
        &server.url,
        &["no bytes for 2 s", "idle limit", "YIDAM_FETCH_IDLE_SECS"],
    );
    assert!(took >= std::time::Duration::from_secs(2), "{took:?}");
    assert_eq!(
        std::fs::read_to_string(consumer.join(LOCK)).unwrap(),
        lock,
        "a fetch that failed must leave the lock as it was"
    );
}

#[test]
fn install_fails_by_the_idle_limit_on_a_server_that_never_answers() {
    let server = stall_server(StallShape::Silent);
    let (_tmp, consumer, lock) = stall_consumer(&server.url);
    std::fs::remove_dir_all(consumer.join(".yidam/tonpa/upstream")).unwrap();
    let (r, took) = stall_run(&consumer, "install", "2", "60");
    stall_assert_timed_out(
        &r,
        took,
        20,
        &server.url,
        &["no bytes for 2 s", "idle limit", "YIDAM_FETCH_IDLE_SECS"],
    );
    assert_eq!(std::fs::read_to_string(consumer.join(LOCK)).unwrap(), lock);
}

#[test]
fn update_fails_by_the_idle_limit_when_the_body_stops_arriving() {
    let server = stall_server(StallShape::HeadThenSilent);
    let (_tmp, consumer, lock) = stall_consumer(&server.url);
    let (r, took) = stall_run(&consumer, "update", "2", "60");
    stall_assert_timed_out(
        &r,
        took,
        20,
        &server.url,
        &["no bytes for 2 s", "idle limit", "YIDAM_FETCH_IDLE_SECS"],
    );
    assert!(
        server.connections.load(std::sync::atomic::Ordering::SeqCst) >= 1,
        "the head and part of the body came from the listener"
    );
    assert_eq!(std::fs::read_to_string(consumer.join(LOCK)).unwrap(), lock);
}

#[test]
fn update_fails_by_the_whole_fetch_limit_when_bytes_keep_arriving() {
    let server = stall_server(StallShape::Trickle);
    let (_tmp, consumer, lock) = stall_consumer(&server.url);
    let (r, took) = stall_run(&consumer, "update", "30", "3");
    stall_assert_timed_out(
        &r,
        took,
        20,
        &server.url,
        &[
            "more than 3 s in all",
            "whole-fetch limit",
            "YIDAM_FETCH_TOTAL_SECS",
        ],
    );
    assert!(!r.stderr.contains("idle limit"), "{}", r.said());
    assert_eq!(std::fs::read_to_string(consumer.join(LOCK)).unwrap(), lock);
}

#[test]
fn a_limit_that_is_not_a_positive_whole_number_is_refused_before_any_request() {
    let server = stall_server(StallShape::Silent);
    let (_tmp, consumer, lock) = stall_consumer(&server.url);
    for (var, bad) in [
        ("YIDAM_FETCH_IDLE_SECS", "0"),
        ("YIDAM_FETCH_IDLE_SECS", "soon"),
        ("YIDAM_FETCH_TOTAL_SECS", "-5"),
        ("YIDAM_FETCH_TOTAL_SECS", "1.5"),
    ] {
        let (idle, total) = if var == "YIDAM_FETCH_IDLE_SECS" {
            (bad, "60")
        } else {
            ("2", bad)
        };
        let (r, _took) = stall_run(&consumer, "update", idle, total);
        assert_ne!(r.code, 0, "{}", r.said());
        assert!(
            r.stderr.contains(var) && r.stderr.contains(bad),
            "{var}={bad}: {}",
            r.said()
        );
        assert!(!r.stderr.contains("timed out"), "{}", r.said());
    }
    assert_eq!(
        server.connections.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "a refused limit sends no request"
    );
    assert_eq!(std::fs::read_to_string(consumer.join(LOCK)).unwrap(), lock);
}

/// `cluster ask` fetches a peer's bundle through the same function, so a silent server ends
/// that fetch too, and the asker records the peer as refused with the reason.
#[test]
fn cluster_ask_fails_its_bundle_fetch_by_the_idle_limit() {
    let server = stall_server(StallShape::Silent);
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("vault")).unwrap();
    let ask = format!(
        "{{\"gather\":\"g\",\"peer\":\"alpha\",\"pin\":\"abc1234\",\"lock\":{{\"url\":\"{}\",\
         \"sha256\":\"{}\"}},\"query\":\"q\",\"class\":\"c\",\"answer\":\"a\"}}",
        server.url,
        "a".repeat(64)
    );
    let record = tmp.path().join("asked.json");
    let (record_arg, vault) = (
        record.display().to_string(),
        format!("file://{}", tmp.path().join("vault").display()),
    );
    let (r, took) = stall_run_args(
        tmp.path(),
        &[
            "cluster",
            "ask",
            "--ask",
            &ask,
            "--out",
            &record_arg,
            "--vault-url",
            &vault,
        ],
        "2",
        "60",
    );
    assert!(took < std::time::Duration::from_secs(20), "{took:?}");
    assert!(r.said().contains("refused"), "{}", r.said());
    // The reason is in the peer's record, which the vault holds under its digest.
    let out: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
    let digest = out["record"].as_str().unwrap();
    let asked = std::fs::read_to_string(
        tmp.path()
            .join("vault/sha256")
            .join(&digest[..2])
            .join(digest),
    )
    .unwrap();
    for p in [
        &server.url,
        "timed out",
        "idle limit",
        "YIDAM_FETCH_IDLE_SECS",
    ] {
        assert!(asked.contains(p), "no {p:?} in:\n{asked}");
    }
}

// ── a pinned path's export, and `query --dependency` (RFC-0063) ───────────────

const PACK: &str = ".yidam/computed/pack.json";

/// Commit `body` as the producer's pack, touching nothing in its corpus — a `compute:`
/// commit, as RFC-0063 §0.2 found in all six siblings. Returns the commit.
fn compute(producer: &Path, body: &str) -> String {
    std::fs::create_dir_all(producer.join(".yidam/computed")).unwrap();
    std::fs::write(producer.join(PACK), body).unwrap();
    common::git::git(producer, &["add", "-A"]);
    common::git::git(
        producer,
        &["commit", "-q", "--no-gpg-sign", "-m", "compute: pack"],
    );
    common::git::out(producer, &["rev-parse", "HEAD"])
}

fn commit_beta(producer: &Path) {
    std::fs::write(
        producer.join(".yidam/corpus/gauge-station/beta.yml"),
        "class: gauge-station\nlabel: beta\n",
    )
    .unwrap();
    common::git::git(producer, &["add", "-A"]);
    common::git::git(producer, &["commit", "-q", "--no-gpg-sign", "-m", "beta"]);
}

fn add_with_export(consumer: &Path, sha: &str) {
    let r = run(
        consumer,
        &[
            "tonpa",
            "add",
            &format!("../producer@{sha}"),
            "--export",
            PACK,
        ],
    );
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
}

/// Declared, read at the pin, unpacked beside the corpus, locked and verified.
#[test]
fn add_with_an_export_unpacks_and_locks_it_at_the_pin() {
    let (_tmp, consumer, producer, _) = pinned_fixture();
    let sha = compute(&producer, "{\"v\":1}\n");
    std::fs::write(producer.join(PACK), "{\"v\":\"working tree\"}\n").unwrap();
    add_with_export(&consumer, &sha);

    let toml = std::fs::read_to_string(consumer.join(".yidam/tonpa.toml")).unwrap();
    assert!(toml.contains(&format!("export = \"{PACK}\"")), "{toml}");
    let lock = std::fs::read_to_string(consumer.join(".yidam/tonpa/tonpa.lock")).unwrap();
    assert!(lock.contains("export_sha256 = "), "{lock}");
    let unpacked = consumer.join(".yidam/tonpa/producer/export/pack.json");
    assert_eq!(std::fs::read_to_string(&unpacked).unwrap(), "{\"v\":1}\n");
    assert_eq!(run(&consumer, &["tonpa", "verify"]).code, 0);

    std::fs::write(&unpacked, "{}\n").unwrap();
    assert_eq!(run(&consumer, &["tonpa", "verify"]).code, 1);
    assert_eq!(run(&consumer, &["tonpa", "install"]).code, 0);
    assert_eq!(std::fs::read_to_string(&unpacked).unwrap(), "{\"v\":1}\n");
}

/// What an older CLI's `install` leaves: the declaration, and a lock entry with no export.
#[test]
fn verify_fails_an_export_the_lock_does_not_hash() {
    let (_tmp, consumer, producer, _) = pinned_fixture();
    let sha = compute(&producer, "{}\n");
    add_with_export(&consumer, &sha);
    let lock_path = consumer.join(".yidam/tonpa/tonpa.lock");
    let lock: String = std::fs::read_to_string(&lock_path)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with("export"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&lock_path, lock).unwrap();

    let r = run(&consumer, &["tonpa", "verify"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains("no hash for it") && r.stderr.contains("tonpa install"),
        "stdout: {}\nstderr: {}",
        r.stdout,
        r.stderr
    );
}

/// RFC-0079 §11: a pinned path carries the sibling's roles, the lock hashes each one,
/// `verify` names the role that moved, and a lock an older CLI rewrote without the hashes
/// fails `verify` until `install` writes them again.
#[test]
fn a_pinned_path_carries_and_locks_each_role() {
    let (_tmp, consumer, producer, _) = pinned_fixture();
    let role = producer.join(".yidam/roles/court/role.toml");
    std::fs::create_dir_all(role.parent().unwrap()).unwrap();
    std::fs::write(&role, "description = \"c\"\n").unwrap();
    common::git::git(&producer, &["add", "-A"]);
    common::git::git_at(
        &producer,
        &["commit", "-q", "--no-gpg-sign", "-m", "add court"],
        common::git::FIXTURE_DATE,
    );
    let sha = common::git::out(&producer, &["rev-parse", "HEAD"]);

    let r = run(&consumer, &["tonpa", "add", &format!("../producer@{sha}")]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let lock_path = consumer.join(".yidam/tonpa/tonpa.lock");
    let lock = std::fs::read_to_string(&lock_path).unwrap();
    assert!(
        lock.contains(".roles]") && lock.contains("court = "),
        "{lock}"
    );
    let installed = consumer.join(".yidam/tonpa/producer/roles/court/role.toml");
    assert!(installed.is_file());
    assert_eq!(run(&consumer, &["tonpa", "verify"]).code, 0);

    std::fs::write(&installed, "edited\n").unwrap();
    let r = run(&consumer, &["tonpa", "verify"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains("role court does not match"),
        "{}",
        r.stdout
    );
    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert_eq!(run(&consumer, &["tonpa", "verify"]).code, 0);

    // What a CLI from before the field leaves when it rewrites the lock.
    let stripped: String = std::fs::read_to_string(&lock_path)
        .unwrap()
        .lines()
        .filter(|l| !l.contains(".roles]") && !l.starts_with("court = "))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&lock_path, stripped).unwrap();
    let r = run(&consumer, &["tonpa", "verify"]);
    assert_eq!(r.code, 1);
    assert!(r.stdout.contains("has roles at"), "{}", r.stdout);
    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(std::fs::read_to_string(&lock_path)
        .unwrap()
        .contains("court = "));
    assert_eq!(run(&consumer, &["tonpa", "verify"]).code, 0);
}

#[test]
fn an_export_older_than_the_corpus_at_the_pin_is_refused() {
    let (_tmp, consumer, producer, _) = pinned_fixture();
    let written = compute(&producer, "{}\n");
    commit_beta(&producer);
    let head = common::git::out(&producer, &["rev-parse", "HEAD"]);
    let r = run(
        &consumer,
        &[
            "tonpa",
            "add",
            &format!("../producer@{head}"),
            "--export",
            PACK,
        ],
    );
    assert_ne!(r.code, 0);
    assert!(
        r.stderr.contains(&written) && r.stderr.contains(&head),
        "{}",
        r.stderr
    );
    assert!(!consumer.join(".yidam/tonpa.toml").exists());
}

#[test]
fn an_export_on_an_unpinned_path_is_refused() {
    let (_tmp, consumer, producer, _) = pinned_fixture();
    compute(&producer, "{}\n");
    let r = run(
        &consumer,
        &["tonpa", "add", "../producer", "--export", PACK],
    );
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("pinned path dependency"), "{}", r.stderr);
}

/// With an export, `update` moves to the commit that last wrote it, not to HEAD, and refuses
/// once the corpus has moved past it.
#[test]
fn update_with_an_export_moves_to_the_last_compute_commit() {
    let (_tmp, consumer, producer, _) = pinned_fixture();
    let first = compute(&producer, "{\"v\":1}\n");
    add_with_export(&consumer, &first);

    let second = compute(&producer, "{\"v\":2}\n");
    std::fs::write(producer.join("README.md"), "not the corpus\n").unwrap();
    common::git::git(&producer, &["add", "-A"]);
    common::git::git(&producer, &["commit", "-q", "--no-gpg-sign", "-m", "docs"]);

    let r = run(&consumer, &["tonpa", "update", "producer"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let toml = std::fs::read_to_string(consumer.join(".yidam/tonpa.toml")).unwrap();
    assert!(toml.contains(&format!("rev = \"{second}\"")), "{toml}");
    assert_eq!(
        std::fs::read_to_string(consumer.join(".yidam/tonpa/producer/export/pack.json")).unwrap(),
        "{\"v\":2}\n"
    );

    commit_beta(&producer);
    let r = run(&consumer, &["tonpa", "update", "producer"]);
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("recompute the export"), "{}", r.stderr);
}

/// Updating everything, one stale export refuses that dependency alone: the others still move,
/// and the lock and declaration record what is on disk.
#[test]
fn update_all_records_what_moved_when_one_export_is_refused() {
    let (_tmp, consumer, producer, sha) = pinned_fixture();
    let first = compute(&producer, "{\"v\":1}\n");
    add_with_export(&consumer, &first);
    let r = run(
        &consumer,
        &[
            "tonpa",
            "add",
            &format!("../producer@{sha}"),
            "--name",
            "plain",
        ],
    );
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);

    commit_beta(&producer);
    let head = common::git::out(&producer, &["rev-parse", "HEAD"]);
    let r = run(&consumer, &["tonpa", "update"]);
    assert_ne!(r.code, 0, "{}", r.stdout);
    assert!(r.stderr.contains("recompute the export"), "{}", r.stderr);
    let toml = std::fs::read_to_string(consumer.join(".yidam/tonpa.toml")).unwrap();
    assert!(
        toml.contains(&format!("rev = \"{head}\"")),
        "plain moved: {toml}"
    );
    assert!(
        toml.contains(&format!("rev = \"{first}\"")),
        "producer stayed: {toml}"
    );
    let r = run(&consumer, &["tonpa", "verify"]);
    assert_eq!(r.code, 0, "the lock matches the disk: {}", r.stdout);
}

/// `--root <path> --at <locked rev>`, by name: the producer's later commit is not read.
#[test]
fn query_dependency_reads_the_pin_at_its_locked_commit() {
    let (_tmp, consumer, producer, sha) = pinned_fixture();
    assert_eq!(
        run(&consumer, &["tonpa", "add", &format!("../producer@{sha}")]).code,
        0
    );
    commit_beta(&producer);

    let r = run(
        &consumer,
        &["query", "gauge-station", "--dependency", "producer"],
    );
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains("alpha") && !r.stdout.contains("beta"),
        "{}",
        r.stdout
    );

    let r = run(
        &consumer,
        &["query", "gauge-station", "--dependency", "nobody"],
    );
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("no dependency named"), "{}", r.stderr);

    // Declared at one commit, locked at another.
    let toml_path = consumer.join(".yidam/tonpa.toml");
    let head = common::git::out(&producer, &["rev-parse", "HEAD"]);
    let toml = std::fs::read_to_string(&toml_path)
        .unwrap()
        .replace(&sha, &head);
    std::fs::write(&toml_path, toml).unwrap();
    let r = run(
        &consumer,
        &["query", "gauge-station", "--dependency", "producer"],
    );
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("tonpa install"), "{}", r.stderr);
}

#[test]
fn query_dependency_refuses_a_live_path_and_names_the_root() {
    let (_tmp, consumer) = producer_and_consumer("");
    let r = run(&consumer, &["query", "concept", "--dependency", "producer"]);
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("--root"), "{}", r.stderr);

    let r = run(
        &consumer,
        &[
            "query",
            "concept",
            "--dependency",
            "producer",
            "--root",
            ".",
        ],
    );
    assert_ne!(r.code, 0, "clap refuses the pair");
}

/// `[[derive.records]]` over an export cites the dependency's corpus as installed at the pin,
/// and is refused until `tonpa install` has written it (RFC-0063 §3.3).
#[test]
fn derive_records_read_an_export_against_the_corpus_at_the_pin() {
    let (_tmp, consumer, producer, _) = pinned_fixture();
    std::fs::write(
        producer.join(".yidam/corpus/gauge-station/alpha.yml"),
        "class: gauge-station\nlabel: alpha\nnote: Read weekly by the district [verified].\n",
    )
    .unwrap();
    common::git::git(&producer, &["add", "-A"]);
    common::git::git(
        &producer,
        &["commit", "-q", "--no-gpg-sign", "-m", "tag alpha"],
    );
    let sha = compute(
        &producer,
        r#"{"r": [{"node": "gauge-station/alpha", "span": "Read weekly", "tier": "verified"}]}"#,
    );
    add_with_export(&consumer, &sha);
    std::fs::write(
        consumer.join(".yidam/config.toml"),
        "[[derive.records]]\nexport = \"producer\"\nrecords = [\"/r/*\"]\ntier = \"0/tier\"\n",
    )
    .unwrap();

    let r = run(&consumer, &["derive", "check", "--format", "json"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let doc: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
    assert_eq!(doc["records"], 1, "{doc}");
    let d = &doc["derivations"][0];
    assert_eq!(d["path"], ".yidam/tonpa/producer/export/pack.json");
    assert_eq!(d["record"], "/r/0");
    assert_eq!(d["tier"], "verified");

    // The producer's working tree is never read: an edit there changes nothing.
    std::fs::write(
        producer.join(".yidam/corpus/gauge-station/alpha.yml"),
        "class: gauge-station\nlabel: alpha\n",
    )
    .unwrap();
    assert_eq!(run(&consumer, &["derive", "check"]).code, 0);

    std::fs::remove_dir_all(consumer.join(".yidam/tonpa/producer/export")).unwrap();
    // Reported, not propagated: the refusal is a finding on stdout, in either format.
    let r = run(&consumer, &["derive", "check"]);
    assert_eq!(r.code, 1);
    assert!(r.stdout.contains("tonpa install"), "stdout: {}", r.stdout);
    let r = run(&consumer, &["derive", "check", "--format", "json"]);
    assert_eq!(r.code, 1);
    let doc: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
    assert_eq!(
        doc["derivations"][0]["findings"][0]["check"],
        "derive-record-unmatched"
    );
}

// ── a fetched copy, replaced whole and only once the bundle reads (#1982, #1983) ──
//
// `install`, `update` and `add` unpacked the fetched bytes over `.yidam/tonpa/<name>/` as they
// read them. Bytes that were not a bundle replaced the cached `bundle.yiz` and failed, so the
// copy no longer verified; a bundle that lacked a node left the old node's file, and the lock
// counted it. The bundle is now unpacked under `.yidam/tonpa/.swap/` and moved into place.

/// Every file under `.yidam/tonpa/`, the lock included, with its bytes.
fn swap_tree(consumer: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    let dir = consumer.join(".yidam/tonpa");
    walkdir::WalkDir::new(&dir)
        .into_iter()
        .map(|e| e.unwrap())
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            let rel = e.path().strip_prefix(&dir).unwrap();
            (
                rel.to_string_lossy().into_owned(),
                std::fs::read(e.path()).unwrap(),
            )
        })
        .collect()
}

/// `.yidam/tonpa.toml` with the one url it declares replaced by `url`.
fn swap_point_at(consumer: &Path, url: &str) {
    let path = consumer.join(".yidam/tonpa.toml");
    let toml = std::fs::read_to_string(&path).unwrap();
    let at = toml.find("http://127.0.0.1:").unwrap();
    let end = at + toml[at..].find('"').unwrap();
    std::fs::write(&path, format!("{}{url}{}", &toml[..at], &toml[end..])).unwrap();
}

fn swap_assert_no_staging(consumer: &Path) {
    assert!(
        !consumer.join(".yidam/tonpa/.swap").exists(),
        "{:?}",
        swap_tree(consumer).keys().collect::<Vec<_>>()
    );
}

/// `update` fetches `body` from a second address: it fails, and the copy, its cached bundle
/// and the lock are byte for byte what they were, and still verify.
fn swap_assert_a_failed_update_leaves_the_copy(body: Vec<u8>) {
    let (_tmp, consumer, _) = fetched_added();
    let before = swap_tree(&consumer);
    swap_point_at(&consumer, &serve_bundle(body));

    let r = run(&consumer, &["tonpa", "update", "upstream"]);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert_eq!(swap_tree(&consumer), before);
    swap_assert_no_staging(&consumer);
    let r = run(&consumer, &["tonpa", "verify"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
}

/// The reproduction in #1982: a 200 answer that is a page, not a bundle.
#[test]
fn a_failed_update_on_a_body_that_is_not_a_bundle_leaves_the_copy_verifying() {
    swap_assert_a_failed_update_leaves_the_copy(
        b"<html><body>Down for maintenance</body></html>".to_vec(),
    );
}

/// Gzip around a tar cut short: entries before the cut used to be written over the copy.
#[test]
fn a_failed_update_on_a_truncated_bundle_leaves_the_copy() {
    use std::io::{Read, Write};
    let (tmp, _, _) = fetched_added();
    let whole = std::fs::read(tmp.path().join("producer/.yidam/bundle.yiz")).unwrap();
    let mut tar = Vec::new();
    flate2::read::GzDecoder::new(&whole[..])
        .read_to_end(&mut tar)
        .unwrap();
    // Not on a block boundary, so the archive does not merely end early.
    let cut = match tar.len() / 2 {
        c if c % 512 == 0 => c + 100,
        c => c,
    };
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&tar[..cut]).unwrap();
    swap_assert_a_failed_update_leaves_the_copy(gz.finish().unwrap());
}

/// A bundle whose second entry lies outside it, after a first that names a file of the copy.
#[test]
fn a_failed_update_on_a_bundle_with_an_entry_outside_itself_leaves_the_copy() {
    let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let mut tar = tar::Builder::new(gz);
    let mut first = tar::Header::new_gnu();
    first.set_size(8);
    first.set_mode(0o644);
    tar.append_data(&mut first, "corpus/site/dam.yml", &b"spoiled\n"[..])
        .unwrap();
    let mut header = tar::Header::new_gnu();
    header.set_size(1);
    header.set_mode(0o644);
    // `append_data` refuses `..`, so the name is written into the header by hand.
    header.as_gnu_mut().unwrap().name[..9].copy_from_slice(b"../escape");
    header.set_cksum();
    tar.append(&header, &b"x"[..]).unwrap();
    swap_assert_a_failed_update_leaves_the_copy(tar.into_inner().unwrap().finish().unwrap());
}

/// The producer of `fetched_added` with `site/dam` removed and bundled again, served at a
/// second address the consumer is pointed at.
fn swap_producer_drops_dam(tmp: &Path, consumer: &Path) {
    let producer = tmp.join("producer");
    std::fs::remove_file(producer.join(".yidam/corpus/site/dam.yml")).unwrap();
    let r = run(&producer, &["bundle"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let url = serve_bundle(std::fs::read(producer.join(".yidam/bundle.yiz")).unwrap());
    swap_point_at(consumer, &url);
}

/// The reproduction in #1983: the producer removes a node, and `update` removes its file and
/// locks the bundle's count.
#[test]
fn update_removes_a_node_the_new_bundle_lacks_and_locks_its_count() {
    let (tmp, consumer, _) = fetched_added();
    let dam = consumer.join(".yidam/tonpa/upstream/corpus/site/dam.yml");
    assert!(dam.is_file());
    swap_producer_drops_dam(tmp.path(), &consumer);

    let r = run(&consumer, &["tonpa", "update", "upstream"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(!dam.exists());
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    assert!(lock.contains("\nnodes = 2\n"), "{lock}");
    let mut names = node_names(&consumer);
    names.sort();
    assert_eq!(names, ["Canyon outlet", "Mill creek"]);
    assert_eq!(
        std::fs::read(consumer.join(".yidam/tonpa/upstream/bundle.yiz")).unwrap(),
        std::fs::read(tmp.path().join("producer/.yidam/bundle.yiz")).unwrap()
    );
    swap_assert_no_staging(&consumer);
    let r = run(&consumer, &["tonpa", "verify"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
}

/// The reinstall `install` does on a hash mismatch replaces the copy whole: a file the locked
/// bundle does not carry is gone after it.
#[test]
fn install_on_a_hash_mismatch_leaves_no_file_the_bundle_lacks() {
    let (tmp, consumer, written) = fetched_added();
    let copy = consumer.join(".yidam/tonpa/upstream");
    let stale = copy.join("corpus/site/stale.yml");
    std::fs::write(&stale, "class: site\nlabel: Stale\n").unwrap();
    std::fs::write(copy.join("bundle.yiz"), b"spoiled").unwrap();

    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stdout.contains("reinstalling upstream"), "{}", r.stdout);
    assert!(!stale.exists());
    assert_eq!(
        std::fs::read(copy.join("bundle.yiz")).unwrap(),
        std::fs::read(tmp.path().join("producer/.yidam/bundle.yiz")).unwrap()
    );
    assert_eq!(
        std::fs::read_to_string(consumer.join(LOCK)).unwrap(),
        written
    );
    assert!(!node_names(&consumer).contains(&"Stale".to_string()));
    swap_assert_no_staging(&consumer);
}

/// What a killed run left under `.yidam/tonpa/.swap/` is read as no dependency, and the next
/// `update` clears it.
#[test]
fn a_staging_directory_a_killed_run_left_is_not_a_dependency_and_is_cleared() {
    let (tmp, consumer, _) = fetched_added();
    for left in ["upstream.new", "upstream.old"] {
        let dir = consumer.join(".yidam/tonpa/.swap").join(left);
        std::fs::create_dir_all(dir.join("corpus/site")).unwrap();
        std::fs::write(dir.join("manifest.yml"), "instances: 1\n").unwrap();
        std::fs::write(
            dir.join("corpus/site/stale.yml"),
            "class: site\nlabel: Stale\n",
        )
        .unwrap();
    }
    assert!(!node_names(&consumer).contains(&"Stale".to_string()));
    assert_eq!(
        yidam::model::dependency_names(&consumer).unwrap(),
        ["upstream"]
    );
    let r = run(&consumer, &["tonpa", "verify"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);

    swap_producer_drops_dam(tmp.path(), &consumer);
    let r = run(&consumer, &["tonpa", "update", "upstream"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    assert!(lock.contains("\nnodes = 2\n"), "{lock}");
    swap_assert_no_staging(&consumer);
}

/// A name with a separator installs at `.yidam/tonpa/org/up/`, is replaced whole by `update`,
/// keeps its copy through a failed one, and leaves no staging after any of them.
#[test]
fn a_name_with_a_separator_is_added_updated_and_kept_through_a_failed_update() {
    let (tmp, _, _) = fetched_added();
    let bundle = std::fs::read(tmp.path().join("producer/.yidam/bundle.yiz")).unwrap();
    let consumer = tmp.path().join("org-consumer");
    std::fs::create_dir_all(consumer.join(".yidam/corpus")).unwrap();
    common::git::git(&consumer, &["init", "-q"]);
    let r = run(
        &consumer,
        &["tonpa", "add", &serve_bundle(bundle), "--name", "org/up"],
    );
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let dam = consumer.join(".yidam/tonpa/org/up/corpus/site/dam.yml");
    assert!(dam.is_file());
    swap_assert_no_staging(&consumer);

    swap_producer_drops_dam(tmp.path(), &consumer);
    let r = run(&consumer, &["tonpa", "update", "org/up"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(!dam.exists());
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    assert!(lock.contains("\nnodes = 2\n"), "{lock}");
    swap_assert_no_staging(&consumer);

    let before = swap_tree(&consumer);
    swap_point_at(&consumer, &serve_bundle(b"<html>Down</html>".to_vec()));
    let r = run(&consumer, &["tonpa", "update", "org/up"]);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert_eq!(swap_tree(&consumer), before);
    swap_assert_no_staging(&consumer);
    let r = run(&consumer, &["tonpa", "verify"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
}

// ── a lock's node count, corrected where the copy is already right (#1960) ────
//
// Since #1945 the lock's `nodes` is what the model reads from the installed copy. A lock written
// before it counted the class files too, and `install` and `update` wrote the count only when
// they unpacked a copy. On the four routes that keep a copy that verifies, the old number stayed.

const LOCK: &str = ".yidam/tonpa/tonpa.lock";

/// The lock with its one `nodes = ` line set to `to`, or removed for `None`.
fn set_locked_nodes(consumer: &Path, to: Option<u64>) {
    let path = consumer.join(LOCK);
    let lock = std::fs::read_to_string(&path).unwrap();
    assert_eq!(lock.matches("\nnodes = ").count(), 1, "{lock}");
    let edited: String = lock
        .lines()
        .filter_map(|l| match (l.starts_with("nodes = "), to) {
            (false, _) => Some(format!("{l}\n")),
            (true, Some(n)) => Some(format!("nodes = {n}\n")),
            (true, None) => None,
        })
        .collect();
    assert_ne!(edited, lock);
    std::fs::write(&path, edited).unwrap();
}

/// Run `args` again on a lock already corrected: no correction line, and the same bytes.
fn assert_settled(consumer: &Path, args: &[&str]) {
    let before = std::fs::read(consumer.join(LOCK)).unwrap();
    let r = run(consumer, args);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(!r.stdout.contains("tonpa.lock nodes"), "{}", r.stdout);
    assert!(!r.stdout.contains("tonpa.lock updated."), "{}", r.stdout);
    assert_eq!(std::fs::read(consumer.join(LOCK)).unwrap(), before);
}

/// `update`'s citation survey, which a corrected count is not a reason to print.
fn assert_no_survey(stdout: &str) {
    assert!(
        !stdout.contains("Nothing your corpus cites moved.")
            && !stdout.contains("opened by this update"),
        "{stdout}"
    );
}

/// A consumer with `producer` added at its commit: one node, so the lock says `nodes = 1`.
/// Returns the lock as `add` wrote it.
fn pinned_added() -> (tempfile::TempDir, std::path::PathBuf, String) {
    let (tmp, consumer, _, sha) = pinned_fixture();
    let r = run(&consumer, &["tonpa", "add", &format!("../producer@{sha}")]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    assert!(lock.contains("\nnodes = 1\n"), "{lock}");
    (tmp, consumer, lock)
}

/// Serve `body` for every GET on a loopback port, for as long as the test runs.
pub(super) fn serve_bundle(body: Vec<u8>) -> String {
    serve_bundle_counted(body).0
}

/// [`serve_bundle`], with the number of connections it has accepted so far.
fn serve_bundle_counted(body: Vec<u8>) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let accepted = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = std::sync::Arc::clone(&accepted);
    std::thread::spawn(move || {
        for sock in listener.incoming() {
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let Ok(mut sock) = sock else { continue };
            let mut got = Vec::new();
            let mut buf = [0u8; 4096];
            while !String::from_utf8_lossy(&got).contains("\r\n\r\n") {
                match sock.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => got.extend_from_slice(&buf[..n]),
                }
            }
            let mut answer = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/gzip\r\ncontent-length: {}\r\n\
                 connection: close\r\n\r\n",
                body.len()
            )
            .into_bytes();
            answer.extend_from_slice(&body);
            let _ = sock.write_all(&answer);
        }
    });
    (
        format!("http://127.0.0.1:{port}/upstream/bundle.yiz"),
        accepted,
    )
}

/// A consumer with `upstream` added from a bundle `yidam bundle` wrote and a loopback server
/// serves: three nodes in two classes, so the lock says `nodes = 3` where an old one said 5.
/// Returns the lock as `add` wrote it.
fn fetched_added() -> (tempfile::TempDir, std::path::PathBuf, String) {
    fetched_added_as("upstream")
}

/// [`fetched_added`], with the dependency added under `name`.
fn fetched_added_as(name: &str) -> (tempfile::TempDir, std::path::PathBuf, String) {
    let tmp = tempfile::tempdir().unwrap();
    let producer = tmp.path().join("producer");
    let corpus = producer.join(".yidam/corpus");
    for (file, body) in [
        ("gage.ont.yml", "class: gage\nlabel: gage\n"),
        (
            "gage/canyon-outlet.yml",
            "class: gage\nlabel: Canyon outlet\n",
        ),
        ("gage/mill-creek.yml", "class: gage\nlabel: Mill creek\n"),
        ("site.ont.yml", "class: site\nlabel: site\n"),
        ("site/dam.yml", "class: site\nlabel: Dam\n"),
    ] {
        let path = corpus.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    let r = run(&producer, &["bundle"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let url = serve_bundle(std::fs::read(producer.join(".yidam/bundle.yiz")).unwrap());

    let consumer = tmp.path().join("consumer");
    std::fs::create_dir_all(consumer.join(".yidam/corpus")).unwrap();
    common::git::git(&consumer, &["init", "-q"]);
    let r = run(&consumer, &["tonpa", "add", &url, "--name", name]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    assert!(lock.contains("\nnodes = 3\n"), "{lock}");
    (tmp, consumer, lock)
}

// ── a lock with a key this yidam does not know (#3282) ────────────────────────

/// Add a key no yidam has to the lock, at the top and in its last entry. Returns its text.
fn from_later(consumer: &Path) -> String {
    let path = consumer.join(LOCK);
    let text = std::fs::read_to_string(&path).unwrap();
    let (last, roles) = text.split_once("\n[package.").unwrap_or((&text, ""));
    assert_eq!(roles, "", "a table after the entry would take the key");
    let text = format!("ledger = 9\n\n{}mirror = \"m\"\n", last);
    std::fs::write(&path, &text).unwrap();
    text
}

/// `args` exits 2 naming both keys and the release to install, with the lock, the declarations
/// and the installed copies as they were.
#[track_caller]
fn assert_keeps_later_keys(consumer: &Path, args: &[&str]) {
    let before = name_tree(consumer);
    let r = run(consumer, args);
    assert_eq!(r.code, 2, "{args:?}: {}{}", r.stdout, r.stderr);
    let install = format!("install {}", crate::intersect::LATER);
    for wanted in ["`ledger`, `package.mirror`", LOCK, install.as_str()] {
        assert!(r.stderr.contains(wanted), "no {wanted}: {}", r.stderr);
    }
    assert!(name_tree(consumer) == before, "{args:?} changed a file");
}

/// Every command that would change an entry stops before it fetches or deletes, and every
/// command that only reads the lock still does.
#[test]
fn a_lock_with_an_unknown_key_is_read_and_not_rewritten() {
    let (_tmp, consumer, _) = fetched_added();
    crate::intersect::pin_release(&consumer, crate::intersect::LATER);
    from_later(&consumer);
    let dead = dead_url();
    assert_keeps_later_keys(&consumer, &["tonpa", "remove", "upstream"]);
    assert_keeps_later_keys(&consumer, &["tonpa", "update"]);
    assert_keeps_later_keys(&consumer, &["tonpa", "add", &dead, "--name", "other"]);

    for args in [["tonpa", "list"], ["tonpa", "status"], ["tonpa", "verify"]] {
        let r = run(&consumer, &args);
        assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
        assert!(!r.stderr.contains("ledger"), "{args:?}: {}", r.stderr);
    }

    // One the lock has no entry for is one `install` would have to add.
    declare_fetched(&consumer, "other", &dead);
    assert_keeps_later_keys(&consumer, &["tonpa", "install"]);
}

/// A pinned path is refused as a fetched bundle is. A live one has no entry in the lock, so it is
/// added and removed as before.
#[test]
fn a_path_dependency_beside_an_unknown_key() {
    let (_tmp, consumer, producer, sha) = pinned_fixture();
    let pinned = format!("../producer@{sha}");
    run(&consumer, &["tonpa", "add", &pinned]).ok();
    crate::intersect::pin_release(&consumer, crate::intersect::LATER);
    let lock = from_later(&consumer);
    commit_beta(&producer);
    assert_keeps_later_keys(&consumer, &["tonpa", "update"]);
    assert_keeps_later_keys(&consumer, &["tonpa", "add", &pinned, "--name", "again"]);

    run(
        &consumer,
        &["tonpa", "add", "../producer", "--name", "live"],
    )
    .ok();
    run(&consumer, &["tonpa", "remove", "live"]).ok();
    assert_eq!(std::fs::read_to_string(consumer.join(LOCK)).unwrap(), lock);
}

/// A fresh clone gets its dependencies: an install that changes no entry has nothing to write.
/// One that would correct an entry installs it and then says that the lock is left.
#[test]
fn install_restores_from_a_lock_with_an_unknown_key() {
    let (_tmp, consumer, _) = fetched_added();
    let lock = from_later(&consumer);
    let copy = consumer.join(".yidam/tonpa/upstream");
    std::fs::remove_dir_all(&copy).unwrap();
    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(!r.stdout.contains("tonpa.lock updated."), "{}", r.stdout);
    assert_verifies(&consumer);
    assert_eq!(std::fs::read_to_string(consumer.join(LOCK)).unwrap(), lock);

    let miscounted = lock.replace("\nnodes = 3\n", "\nnodes = 5\n");
    std::fs::write(consumer.join(LOCK), &miscounted).unwrap();
    std::fs::remove_dir_all(&copy).unwrap();
    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 2, "{}{}", r.stdout, r.stderr);
    assert!(r.stderr.contains("`package.mirror`"), "{}", r.stderr);
    assert_verifies(&consumer);
    assert_eq!(
        std::fs::read_to_string(consumer.join(LOCK)).unwrap(),
        miscounted
    );
}

// ── a lock that states a format (#3287) ───────────────────────────────────────

/// A lock in a later format, where `package` is no longer a list. So a reader that parsed the
/// lock first would say that, and not which format it is in.
const LATER_LOCK: &str = "format_version = 2\npackage = \"elsewhere\"\n";

/// Every command that reads the lock refuses one in a later format, whether it would write it or
/// not, and leaves every file as it was.
#[test]
fn a_lock_in_a_later_format_is_refused_and_left_as_it_is() {
    let (_tmp, consumer, _) = fetched_added();
    crate::intersect::pin_release(&consumer, crate::intersect::LATER);
    let dead = dead_url();
    declare_fetched(&consumer, "other", &dead);
    std::fs::write(consumer.join(LOCK), LATER_LOCK).unwrap();
    let before = name_tree(&consumer);
    let install = format!("install {}", crate::intersect::LATER);
    for args in [
        vec!["tonpa", "list"],
        vec!["tonpa", "status"],
        vec!["tonpa", "verify"],
        vec!["tonpa", "install"],
        vec!["tonpa", "update"],
        vec!["tonpa", "remove", "upstream"],
        vec!["tonpa", "add", &dead, "--name", "third"],
        vec!["lint"],
        vec!["lint", "--warn"],
        vec!["query", "site", "--across"],
        vec!["doctor", "--only", "corpora"],
    ] {
        let r = run(&consumer, &args);
        assert_ne!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
        let said = format!("{}{}", r.stdout, r.stderr);
        let format = "tonpa.lock is in format 2, and this yidam reads format 1";
        for wanted in [format, install.as_str()] {
            assert!(said.contains(wanted), "{args:?}: no {wanted}: {said}");
        }
        assert!(name_tree(&consumer) == before, "{args:?} changed a file");
    }
}

/// `doctor` reads the lock where nothing is declared too: `lint` refuses it there.
#[test]
fn doctor_fails_a_later_lock_beside_no_declaration() {
    let (_tmp, consumer, _) = fetched_added();
    std::fs::write(consumer.join(".yidam/tonpa.toml"), "").unwrap();
    std::fs::write(consumer.join(LOCK), LATER_LOCK).unwrap();
    let r = run(&consumer, &["doctor", "--only", "corpora"]);
    assert_ne!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(r.stdout.contains("is in format 2"), "{}", r.stdout);
}

/// The report holds no dependency to compare, and `index status` and `doctor` both say that none
/// was compared.
#[test]
fn a_later_lock_does_not_make_an_index_up_to_date() {
    let (_tmp, consumer, _) = fetched_added();
    let index = consumer.join(".yidam/index");
    std::fs::create_dir_all(&index).unwrap();
    std::fs::write(index.join("meta.json"), r#"{"generated_at": 1}"#).unwrap();
    for format in ["text", "json"] {
        let args = ["index", "status", "--format", format];
        let r = run(&consumer, &args);
        r.ok();
        assert!(!r.stderr.contains("compared"), "{}", r.stderr);
    }
    std::fs::write(consumer.join(LOCK), LATER_LOCK).unwrap();
    for format in ["text", "json"] {
        let args = ["index", "status", "--format", format];
        let r = run(&consumer, &args);
        assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
        for wanted in ["dependencies were not compared", "is in format 2"] {
            assert!(r.stderr.contains(wanted), "no {wanted}: {}", r.stderr);
        }
    }
    let r = run(&consumer, &["doctor", "--only", "index"]);
    for wanted in [
        "warn  index",
        "dependencies were not compared",
        "is in format 2",
    ] {
        assert!(r.stdout.contains(wanted), "no {wanted}: {}", r.stdout);
    }
}

/// A lock that states format 1 is the one with no number. Every command reads it, and one that
/// changes an entry writes the lock without the number, which is what 0.39.0 can rewrite.
#[test]
fn a_lock_that_states_format_1_is_read_and_rewritten() {
    for stated in ["format_version = 1", "format = 1"] {
        let (_tmp, consumer, plain) = fetched_added();
        assert!(!plain.contains("format"), "{plain}");
        let lock = format!("{stated}\n\n{plain}");
        std::fs::write(consumer.join(LOCK), &lock).unwrap();
        for args in [
            vec!["tonpa", "list"],
            vec!["tonpa", "status"],
            vec!["tonpa", "verify"],
            vec!["doctor", "--only", "corpora"],
        ] {
            run(&consumer, &args).ok();
            let held = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
            assert_eq!(held, lock, "{args:?}");
        }
        // A count the graph does not read is corrected, so this install has an entry to change.
        set_locked_nodes(&consumer, Some(5));
        std::fs::remove_dir_all(consumer.join(".yidam/tonpa/upstream")).unwrap();
        run(&consumer, &["tonpa", "install"]).ok();
        let held = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
        assert_eq!(held, plain, "{stated}");
    }
}

/// The name holds something other than this format, so it is a key like any other.
#[test]
fn a_format_that_is_no_number_stops_a_rewrite_and_not_a_read() {
    let (_tmp, consumer, plain) = fetched_added();
    let lock = format!("format_version = 1\nformat = \"pdf\"\n\n{plain}");
    std::fs::write(consumer.join(LOCK), &lock).unwrap();
    run(&consumer, &["tonpa", "list"]).ok();
    let r = run(&consumer, &["tonpa", "remove", "upstream"]);
    assert_eq!(r.code, 2, "{}{}", r.stdout, r.stderr);
    assert!(r.stderr.contains("drop it: `format`."), "{}", r.stderr);
    assert_eq!(std::fs::read_to_string(consumer.join(LOCK)).unwrap(), lock);
}

/// #2848: a consumer pins the commit of a bundle whose genesis subject YAML would misread, and
/// `doctor` has nothing to say about it.
#[test]
fn add_pins_a_bundle_whose_genesis_subject_holds_quotes_and_backslashes() {
    let tmp = tempfile::tempdir().unwrap();
    let producer = tmp.path().join("producer");
    std::fs::create_dir_all(producer.join(".yidam/corpus/site")).unwrap();
    std::fs::write(
        producer.join(".yidam/corpus/site/dam.yml"),
        "class: site\nlabel: Dam\n",
    )
    .unwrap();
    common::git::init(&producer, "t@example.org", "t");
    common::git::git(&producer, &["add", "-A"]);
    common::git::git(
        &producer,
        &[
            "commit",
            "-q",
            "--no-gpg-sign",
            "-m",
            r#"genesis: the "river" survey: a \q reach"#,
        ],
    );
    let r = run(&producer, &["bundle"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let url = serve_bundle(std::fs::read(producer.join(".yidam/bundle.yiz")).unwrap());

    let consumer = tmp.path().join("consumer");
    std::fs::create_dir_all(consumer.join(".yidam/corpus")).unwrap();
    common::git::git(&consumer, &["init", "-q"]);
    let r = run(&consumer, &["tonpa", "add", &url, "--name", "up"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(!r.stderr.contains("does not parse"), "{}", r.stderr);

    let sha = common::git::out(&producer, &["rev-parse", "--short", "HEAD"]);
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    assert!(lock.contains(&format!("commit = \"{sha}\"")), "{lock}");
    let read = yidam::deps::read_manifest(&consumer.join(".yidam/tonpa/up")).unwrap();
    assert_eq!(
        read.domain.as_deref(),
        Some(r#"the "river" survey: a \q reach"#)
    );
    let r = run(&consumer, &["doctor"]);
    assert!(!r.stdout.contains("cannot be read"), "{}", r.stdout);
}

/// #2853: a bundle over an edited node, a new one or a removed one says so in its manifest and
/// on stderr, by either command, and to whoever installs it. One of the committed tree does not.
#[test]
fn a_bundle_over_an_uncommitted_edit_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    let producer = tmp.path().join("producer");
    let corpus = producer.join(".yidam/corpus/site");
    std::fs::create_dir_all(&corpus).unwrap();
    std::fs::write(corpus.join("dam.yml"), "class: site\nlabel: Dam\n").unwrap();
    std::fs::write(producer.join(".gitignore"), ".yidam/bundle.yiz\n").unwrap();
    common::git::init(&producer, "t@example.org", "t");
    common::git::git(&producer, &["add", "-A"]);
    common::git::git(
        &producer,
        &["commit", "-q", "--no-gpg-sign", "-m", "genesis: dams"],
    );
    let sha = common::git::out(&producer, &["rev-parse", "--short", "HEAD"]);
    let built = |args: &[&str]| {
        let r = run(&producer, args);
        assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
        let bytes = std::fs::read(producer.join(".yidam/bundle.yiz")).unwrap();
        let into = tempfile::tempdir().unwrap();
        yidam::deps::extract_bundle(&bytes, &into.path().join("b")).unwrap();
        let manifest = std::fs::read_to_string(into.path().join("b/manifest.yml")).unwrap();
        assert!(
            manifest.contains(&format!("commit: \"{sha}\"\n")),
            "{manifest}"
        );
        (manifest, r.stderr, bytes)
    };
    let commands: [&[&str]; 2] = [&["bundle"], &["export", "--format", "bundle"]];

    for args in commands {
        let (manifest, stderr, _) = built(args);
        assert!(!manifest.contains("uncommitted"), "{manifest}");
        assert!(!stderr.contains("uncommitted"), "{stderr}");
    }

    let edits: [(&str, Option<&str>); 3] = [
        ("dam.yml", Some("class: site\nlabel: Moved\n")),
        ("new.yml", Some("class: site\nlabel: New\n")),
        ("dam.yml", None),
    ];
    for (file, text) in edits {
        match text {
            Some(text) => std::fs::write(corpus.join(file), text).unwrap(),
            None => std::fs::remove_file(corpus.join(file)).unwrap(),
        }
        for args in commands {
            let (manifest, stderr, _) = built(args);
            assert!(manifest.contains("\nuncommitted: true\n"), "{manifest}");
            assert!(
                stderr.contains(&format!("commit {sha} does not hold its contents"))
                    && stderr.contains(&format!(".yidam/corpus/site/{file}")),
                "{stderr}"
            );
        }
        // The site carries a bundle too.
        let r = run(&producer, &["export", "--format", "web", "--out", "../web"]);
        assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
        assert!(r.stderr.contains("uncommitted: true"), "{}", r.stderr);
        if text.is_some() {
            common::git::git(&producer, &["reset", "-q", "--hard"]);
            common::git::git(&producer, &["clean", "-q", "-fd"]);
        }
    }

    let (_, _, bytes) = built(&["bundle"]);
    let consumer = tmp.path().join("consumer");
    std::fs::create_dir_all(consumer.join(".yidam/corpus")).unwrap();
    common::git::git(&consumer, &["init", "-q"]);
    let r = run(
        &consumer,
        &["tonpa", "add", &serve_bundle(bytes), "--name", "up"],
    );
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        r.stderr.contains(&format!(
            "up was built over uncommitted edits, so commit {sha} does not hold"
        )),
        "{}",
        r.stderr
    );
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    // #2900: beside the commit it qualifies.
    assert!(
        lock.contains(&format!("commit = \"{sha}\"\nuncommitted = true\n")),
        "{lock}"
    );

    // A lock an older `tonpa` wrote has no such field. It reads, and `install` and `update` each
    // add it from the bundle installed, once.
    let older = lock.replace("uncommitted = true\n", "");
    for command in ["install", "update"] {
        std::fs::write(consumer.join(LOCK), &older).unwrap();
        let r = run(&consumer, &["tonpa", "verify"]);
        assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
        let r = run(&consumer, &["tonpa", command]);
        assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
        assert!(
            r.stdout.contains("up: tonpa.lock uncommitted false → true"),
            "{}",
            r.stdout
        );
        let now = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
        assert_eq!(now, lock, "{command}");
        let r = run(&consumer, &["tonpa", command]);
        assert!(!r.stdout.contains("tonpa.lock"), "{}", r.stdout);
    }
}

/// `install` on a pinned path whose copy verifies corrects the count, and nothing else.
#[test]
fn install_corrects_a_pinned_paths_locked_node_count() {
    let (_tmp, consumer, written) = pinned_added();
    set_locked_nodes(&consumer, Some(5));

    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stdout.contains("already installed)\n"), "{}", r.stdout);
    assert!(
        r.stdout.contains("\n  producer: tonpa.lock nodes 5 → 1\n"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("\ntonpa.lock updated.\n"), "{}", r.stdout);
    assert_eq!(
        std::fs::read_to_string(consumer.join(LOCK)).unwrap(),
        written
    );

    assert_settled(&consumer, &["tonpa", "install"]);
}

/// `install` on a fetched dependency whose copy verifies corrects the count, and nothing else.
#[test]
fn install_corrects_a_fetched_dependencys_locked_node_count() {
    let (_tmp, consumer, written) = fetched_added();
    set_locked_nodes(&consumer, Some(5));

    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains("  ok  upstream (already installed)\n"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("\n  upstream: tonpa.lock nodes 5 → 3\n"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("\ntonpa.lock updated.\n"), "{}", r.stdout);
    assert_eq!(
        std::fs::read_to_string(consumer.join(LOCK)).unwrap(),
        written
    );

    assert_settled(&consumer, &["tonpa", "install"]);
}

/// `update` on a pinned path already at the sibling's HEAD corrects the count, without the
/// citation survey an update prints.
#[test]
fn update_corrects_a_pinned_paths_locked_node_count() {
    let (_tmp, consumer, written) = pinned_added();
    set_locked_nodes(&consumer, Some(5));

    let r = run(&consumer, &["tonpa", "update", "producer"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains("  producer is already at "),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("\n  producer: tonpa.lock nodes 5 → 1\n"),
        "{}",
        r.stdout
    );
    assert_no_survey(&r.stdout);
    assert_eq!(
        std::fs::read_to_string(consumer.join(LOCK)).unwrap(),
        written
    );

    assert_settled(&consumer, &["tonpa", "update", "producer"]);
}

/// `update` on a fetched dependency with nothing new still says what it fetched, and corrects
/// the count without the citation survey an update prints.
#[test]
fn update_corrects_a_fetched_dependencys_locked_node_count() {
    let (_tmp, consumer, written) = fetched_added();
    set_locked_nodes(&consumer, Some(5));

    let r = run(&consumer, &["tonpa", "update", "upstream"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains("  installed upstream — 3 nodes, model: "),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("  upstream is already up to date\n"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("\n  upstream: tonpa.lock nodes 5 → 3\n"),
        "{}",
        r.stdout
    );
    assert_no_survey(&r.stdout);
    assert_eq!(
        std::fs::read_to_string(consumer.join(LOCK)).unwrap(),
        written
    );

    assert_settled(&consumer, &["tonpa", "update", "upstream"]);
}

/// An entry with no count at all gets one, and the line does not invent the old number.
#[test]
fn install_writes_a_node_count_the_lock_does_not_have() {
    let (_tmp, consumer, written) = pinned_added();
    set_locked_nodes(&consumer, None);

    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        r.stdout
            .contains("\n  producer: tonpa.lock nodes (none) → 1\n"),
        "{}",
        r.stdout
    );
    assert_eq!(
        std::fs::read_to_string(consumer.join(LOCK)).unwrap(),
        written
    );

    assert_settled(&consumer, &["tonpa", "install"]);
}

/// A lock whose counts are right is not rewritten by `install` or `update`, on either route:
/// the same bytes, and the same modification time.
#[test]
fn a_lock_with_the_right_counts_is_not_rewritten() {
    let (_tmp, fetched, _) = fetched_added();
    let (_ptmp, pinned, _) = pinned_added();
    let cases: [(&Path, &[&str]); 4] = [
        (&fetched, &["tonpa", "install"]),
        (&fetched, &["tonpa", "update", "upstream"]),
        (&pinned, &["tonpa", "install"]),
        (&pinned, &["tonpa", "update", "producer"]),
    ];
    for (dir, args) in cases {
        let modified = std::fs::metadata(dir.join(LOCK))
            .unwrap()
            .modified()
            .unwrap();
        assert_settled(dir, args);
        assert_eq!(
            std::fs::metadata(dir.join(LOCK))
                .unwrap()
                .modified()
                .unwrap(),
            modified,
            "{args:?} rewrote the lock with the same bytes"
        );
    }
}

/// `update producer` on a pinned path already at its commit, whose copy `spoil` left unable to
/// verify: it says so, prints no correction, and leaves the lock's bytes as they were.
fn assert_update_leaves_the_count(spoil: impl Fn(&Path)) {
    let (_tmp, consumer, _) = pinned_added();
    set_locked_nodes(&consumer, Some(5));
    spoil(&consumer);
    let before = std::fs::read(consumer.join(LOCK)).unwrap();

    let r = run(&consumer, &["tonpa", "update", "producer"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains("  producer is already at "),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("tonpa.lock nodes"), "{}", r.stdout);
    assert_eq!(std::fs::read(consumer.join(LOCK)).unwrap(), before);
}

/// `update` counts a pinned copy only when it verifies: an edited copy keeps the old count,
/// where counting it would write 1.
#[test]
fn update_leaves_the_count_of_an_edited_pinned_copy() {
    assert_update_leaves_the_count(|consumer| {
        let node = consumer.join(".yidam/tonpa/producer/corpus/gauge-station/alpha.yml");
        let body = std::fs::read_to_string(&node).unwrap();
        std::fs::write(&node, format!("{body}# edited by hand\n")).unwrap();
    });
}

/// `update` counts a pinned copy only when it verifies: a missing copy keeps the old count,
/// where counting it would write 0.
#[test]
fn update_leaves_the_count_of_a_missing_pinned_copy() {
    assert_update_leaves_the_count(|consumer| {
        std::fs::remove_dir_all(consumer.join(".yidam/tonpa/producer")).unwrap();
    });
}

// ── a fetched dependency that fails, among others (#1979) ─────────────────────
//
// A fetched dependency that cannot be fetched is collected as a refused pinned path is: the
// rest are still tried, what moved is saved, and the command exits non-zero naming it.

/// A loopback URL nothing listens on: the port is bound, read, and released.
fn dead_url() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    format!("http://127.0.0.1:{port}/bundle.yiz")
}

/// Declare `name` as a fetched dependency at `url`, beside whatever is declared already.
fn declare_fetched(consumer: &Path, name: &str, url: &str) {
    let path = consumer.join(".yidam/tonpa.toml");
    let toml = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        format!("{toml}\n[dependencies.{name}]\nurl = \"{url}\"\n"),
    )
    .unwrap();
}

/// The `could not …` line of a run that failed, as the top-level error prints it.
fn could_not_line(stderr: &str) -> &str {
    stderr
        .lines()
        .find(|l| l.contains("could not "))
        .unwrap_or_else(|| panic!("no `could not` line: {stderr}"))
}

/// `update` moves a pinned path, then fails on a fetched dependency after it: the declaration
/// and the lock record the move, and `verify` passes the pinned copy.
#[test]
fn update_records_a_moved_pin_when_a_later_fetched_dependency_fails() {
    let (_tmp, consumer, producer, sha) = pinned_fixture();
    let r = run(
        &consumer,
        &[
            "tonpa",
            "add",
            &format!("../producer@{sha}"),
            "--name",
            "aaa",
        ],
    );
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    declare_fetched(&consumer, "zzz", &dead_url());
    commit_beta(&producer);
    let head = common::git::out(&producer, &["rev-parse", "HEAD"]);

    let r = run(&consumer, &["tonpa", "update"]);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stderr.contains("  FAIL zzz: "), "{}", r.stderr);
    assert!(
        could_not_line(&r.stderr).ends_with("could not update: zzz"),
        "{}",
        r.stderr
    );
    let toml = std::fs::read_to_string(consumer.join(".yidam/tonpa.toml")).unwrap();
    assert!(toml.contains(&format!("rev = \"{head}\"")), "{toml}");
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    assert!(lock.contains(&format!("rev = \"{head}\"")), "{lock}");
    assert!(!lock.contains(&sha), "{lock}");

    let r = run(&consumer, &["tonpa", "verify"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stdout.contains("  ok    aaa\n"), "{}", r.stdout);
}

/// `install` or `update` corrects one fetched dependency's count, then fails on the next: the
/// lock holds the corrected count.
fn assert_count_saved_before_a_dead_fetch(command: &str) {
    let (_tmp, consumer, _) = fetched_added();
    set_locked_nodes(&consumer, Some(5));
    declare_fetched(&consumer, "zzz", &dead_url());

    let r = run(&consumer, &["tonpa", command]);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains("\n  upstream: tonpa.lock nodes 5 → 3\n"),
        "{}",
        r.stdout
    );
    assert!(r.stderr.contains("  FAIL zzz: "), "{}", r.stderr);
    assert!(
        could_not_line(&r.stderr).ends_with(&format!("could not {command}: zzz")),
        "{}",
        r.stderr
    );
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    assert!(lock.contains("\nnodes = 3\n"), "{lock}");
    assert!(!lock.contains("zzz"), "{lock}");
    if command == "update" {
        assert_no_survey(&r.stdout);
    }
}

/// The `[[package]]` entry of `tonpa.lock` named `name`, as written.
fn locked_entry(lock: &str, name: &str) -> String {
    let entry = lock
        .split("[[package]]\n")
        .skip(1)
        .find(|e| e.starts_with(&format!("name = \"{name}\"\n")))
        .unwrap_or_else(|| panic!("no entry for {name}: {lock}"));
    entry.trim_end().to_string()
}

/// Point `upstream`'s declared url at `dead_url()`. Returns the live url it had.
fn kill_upstream(consumer: &Path) -> String {
    let toml_path = consumer.join(".yidam/tonpa.toml");
    let toml = std::fs::read_to_string(&toml_path).unwrap();
    let live = toml
        .lines()
        .find_map(|l| l.strip_prefix("url = \""))
        .and_then(|l| l.strip_suffix('"'))
        .unwrap_or_else(|| panic!("no url: {toml}"))
        .to_string();
    std::fs::write(&toml_path, toml.replace(&live, &dead_url())).unwrap();
    live
}

/// `install` or `update` on a locked fetched dependency whose server is gone, sorting before
/// one that works: its entry is left as it was, and the later one is fetched and locked.
fn assert_dead_first_leaves_its_entry(command: &str) {
    let (_tmp, consumer, _) = fetched_added();
    let live = kill_upstream(&consumer);
    declare_fetched(&consumer, "zzz", &live);
    if command == "install" {
        std::fs::remove_dir_all(consumer.join(".yidam/tonpa/upstream")).unwrap();
    }
    let before = locked_entry(
        &std::fs::read_to_string(consumer.join(LOCK)).unwrap(),
        "upstream",
    );

    let r = run(&consumer, &["tonpa", command]);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stderr.contains("  FAIL upstream: "), "{}", r.stderr);
    assert!(!r.stderr.contains("FAIL zzz"), "{}", r.stderr);
    assert!(
        could_not_line(&r.stderr).ends_with(&format!("could not {command}: upstream")),
        "{}",
        r.stderr
    );
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    let zzz = locked_entry(&lock, "zzz");
    assert!(zzz.lines().any(|l| l == "nodes = 3"), "{lock}");
    assert_eq!(locked_entry(&lock, "upstream"), before, "{lock}");
}

#[test]
fn install_leaves_a_dead_dependencys_entry_and_installs_the_rest() {
    assert_dead_first_leaves_its_entry("install");
}

#[test]
fn update_leaves_a_dead_dependencys_entry_and_updates_the_rest() {
    assert_dead_first_leaves_its_entry("update");
}

#[test]
fn update_saves_a_corrected_count_when_a_later_fetch_fails() {
    assert_count_saved_before_a_dead_fetch("update");
}

#[test]
fn install_saves_a_corrected_count_when_a_later_fetch_fails() {
    assert_count_saved_before_a_dead_fetch("install");
}

/// `install` materialises a pinned path the lock does not hold, then fails on a fetched
/// dependency after it: the lock gains the pinned entry.
#[test]
fn install_locks_a_pinned_path_when_a_later_fetched_dependency_fails() {
    let (_tmp, consumer, _producer, sha) = pinned_fixture();
    let r = run(
        &consumer,
        &[
            "tonpa",
            "add",
            &format!("../producer@{sha}"),
            "--name",
            "aaa",
        ],
    );
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    // Declared, not locked, not installed: a clone of a consumer whose lock was not committed.
    std::fs::remove_file(consumer.join(LOCK)).unwrap();
    std::fs::remove_dir_all(consumer.join(".yidam/tonpa/aaa")).unwrap();
    declare_fetched(&consumer, "zzz", &dead_url());

    let r = run(&consumer, &["tonpa", "install"]);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains("  installed aaa (pinned path"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("\ntonpa.lock updated.\n"), "{}", r.stdout);
    assert!(r.stderr.contains("  FAIL zzz: "), "{}", r.stderr);
    assert!(
        could_not_line(&r.stderr).ends_with("could not install: zzz"),
        "{}",
        r.stderr
    );
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    assert!(lock.contains("name = \"aaa\""), "{lock}");
    assert!(lock.contains(&format!("rev = \"{sha}\"")), "{lock}");
    assert!(!lock.contains("zzz"), "{lock}");

    let r = run(&consumer, &["tonpa", "verify"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
}

/// A dead fetched dependency that sorts first does not stop `update` from fetching the next:
/// it is locked, and only the dead one is named.
#[test]
fn update_fetches_the_rest_after_a_dead_fetched_dependency() {
    let (_tmp, consumer, _) = fetched_added();
    std::fs::remove_file(consumer.join(LOCK)).unwrap();
    declare_fetched(&consumer, "aaa", &dead_url());

    let r = run(&consumer, &["tonpa", "update"]);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stderr.contains("  FAIL aaa: "), "{}", r.stderr);
    assert!(!r.stderr.contains("FAIL upstream"), "{}", r.stderr);
    assert!(
        could_not_line(&r.stderr).ends_with("could not update: aaa"),
        "{}",
        r.stderr
    );
    assert!(r.stdout.contains("Updating upstream …"), "{}", r.stdout);
    assert!(
        r.stdout.contains("  upstream added to lock\n"),
        "{}",
        r.stdout
    );
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    assert!(lock.contains("name = \"upstream\""), "{lock}");
    assert!(lock.contains("\nnodes = 3\n"), "{lock}");
    assert!(!lock.contains("name = \"aaa\""), "{lock}");
}

/// `update <name>` of one fetched dependency that fails says which, as `update` of all does.
#[test]
fn update_of_one_dead_fetched_dependency_names_it() {
    let (_tmp, consumer, _) = fetched_added();
    declare_fetched(&consumer, "zzz", &dead_url());
    let before = std::fs::read(consumer.join(LOCK)).unwrap();

    let r = run(&consumer, &["tonpa", "update", "zzz"]);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stderr.contains("  FAIL zzz: "), "{}", r.stderr);
    assert!(
        could_not_line(&r.stderr).ends_with("could not update: zzz"),
        "{}",
        r.stderr
    );
    assert_no_survey(&r.stdout);
    assert_eq!(std::fs::read(consumer.join(LOCK)).unwrap(), before);
}

/// `install` whose one fetched dependency fails says which, and does not write the lock.
#[test]
fn install_of_one_dead_fetched_dependency_names_it() {
    let (_tmp, consumer, _) = fetched_added();
    kill_upstream(&consumer);
    std::fs::remove_dir_all(consumer.join(".yidam/tonpa/upstream")).unwrap();
    let before = std::fs::read(consumer.join(LOCK)).unwrap();

    let r = run(&consumer, &["tonpa", "install"]);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stderr.contains("  FAIL upstream: "), "{}", r.stderr);
    assert!(
        could_not_line(&r.stderr).ends_with("could not install: upstream"),
        "{}",
        r.stderr
    );
    assert!(!r.stdout.contains("tonpa.lock updated."), "{}", r.stdout);
    assert_eq!(std::fs::read(consumer.join(LOCK)).unwrap(), before);
}

// ── a dependency name stays under .yidam/tonpa/ (#1986) ──────────────────────
//
// Every tonpa command joins a dependency's name onto `.yidam/tonpa/`. `add --name ..` unpacked
// the bundle into the consumer's own `.yidam/`, and `remove ..` then deleted that directory,
// the consumer's corpus with it. The name is now refused by `add` before anything is fetched,
// and by the loaders when it is already written in `tonpa.toml` or `tonpa.lock`.

/// Every file and directory under `root`, a file with its bytes.
fn name_tree(root: &Path) -> std::collections::BTreeMap<String, Option<Vec<u8>>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(|e| e.unwrap())
        .map(|e| {
            let rel = e.path().strip_prefix(root).unwrap();
            let bytes = e
                .file_type()
                .is_file()
                .then(|| std::fs::read(e.path()).unwrap());
            (rel.to_string_lossy().into_owned(), bytes)
        })
        .collect()
}

/// Give the consumer a node of its own, which a name that leaves `.yidam/tonpa/` reaches.
fn name_own_node(consumer: &Path) {
    let corpus = consumer.join(".yidam/corpus");
    std::fs::create_dir_all(corpus.join("note")).unwrap();
    std::fs::write(corpus.join("note.ont.yml"), "class: note\nlabel: note\n").unwrap();
    std::fs::write(corpus.join("note/mine.yml"), "class: note\nlabel: Mine\n").unwrap();
}

/// The names `add` refuses, one of each kind.
const REFUSED_NAMES: [&str; 10] = [
    "..",
    "../escaped",
    "",
    ".swap",
    "org/.kept",
    "a/.b/c",
    "tonpa.lock",
    "Tonpa.lock",
    "a/../b",
    "a\\b",
];

/// `args` fails without fetching, and the consumer's `.yidam/` is byte for byte what it was.
fn assert_add_refused(consumer: &Path, args: &[&str], name: &str) {
    let before = name_tree(&consumer.join(".yidam"));
    let r = run(consumer, args);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(!r.stdout.contains("fetching"), "{}", r.stdout);
    assert!(
        r.stderr
            .contains(&format!("dependency name '{name}' is refused")),
        "{}",
        r.stderr
    );
    assert_eq!(name_tree(&consumer.join(".yidam")), before, "{args:?}");
}

#[test]
fn add_refuses_a_name_that_leaves_the_tonpa_directory_before_fetching() {
    // A consumer with a lock file, which `tonpa.lock` in any case would reach.
    let (tmp, consumer, _) = fetched_added();
    assert!(consumer.join(LOCK).is_file());
    let bundle = std::fs::read(tmp.path().join("producer/.yidam/bundle.yiz")).unwrap();
    let url = serve_bundle(bundle);
    name_own_node(&consumer);
    for name in REFUSED_NAMES {
        assert_add_refused(&consumer, &["tonpa", "add", &url, "--name", name], name);
    }
}

#[test]
fn add_refuses_such_a_name_for_a_path_dependency_before_writing() {
    let (_tmp, consumer, _, sha) = pinned_fixture();
    name_own_node(&consumer);
    let pinned = format!("../producer@{sha}");
    for name in REFUSED_NAMES {
        assert_add_refused(
            &consumer,
            &["tonpa", "add", "../producer", "--name", name],
            name,
        );
        assert_add_refused(&consumer, &["tonpa", "add", &pinned, "--name", name], name);
    }
}

/// `args` fails naming `file` and `..` on one line, and the consumer's own corpus is untouched.
fn assert_loader_refused(consumer: &Path, args: &[&str], file: &str) {
    let corpus = consumer.join(".yidam/corpus");
    let before = name_tree(&corpus);
    let r = run(consumer, args);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let line = r
        .stderr
        .lines()
        .find(|l| l.contains("dependency name '..' is refused"))
        .unwrap_or_else(|| panic!("{args:?}: {}", r.stderr));
    assert!(line.contains(file), "{line}");
    assert_eq!(name_tree(&corpus), before, "{args:?}");
}

#[test]
fn a_tonpa_toml_declaring_a_name_that_leaves_the_tonpa_directory_is_refused() {
    let (_tmp, consumer, _) = fetched_added();
    name_own_node(&consumer);
    let path = consumer.join(".yidam/tonpa.toml");
    let toml = std::fs::read_to_string(&path).unwrap();
    let at = toml.find("http://127.0.0.1:").unwrap();
    let url = &toml[at..at + toml[at..].find('"').unwrap()];
    std::fs::write(
        &path,
        format!("{toml}\n[dependencies.\"..\"]\nurl = \"{url}\"\n"),
    )
    .unwrap();
    // `remove` first: it is the one that deleted the consumer's `.yidam/`.
    for args in [
        &["tonpa", "remove", ".."][..],
        &["tonpa", "install"],
        &["tonpa", "verify"],
        &["tonpa", "update"],
    ] {
        assert_loader_refused(&consumer, args, "tonpa.toml");
    }
}

#[test]
fn a_tonpa_lock_naming_a_package_that_leaves_the_tonpa_directory_is_refused() {
    let (_tmp, consumer, lock) = fetched_added();
    name_own_node(&consumer);
    let entry = locked_entry(&lock, "upstream").replacen("upstream", "..", 1);
    std::fs::write(
        consumer.join(LOCK),
        format!("{lock}\n[[package]]\n{entry}\n"),
    )
    .unwrap();
    for args in [
        &["tonpa", "list"][..],
        &["tonpa", "verify"],
        &["tonpa", "install"],
        &["tonpa", "remove", "upstream"],
    ] {
        assert_loader_refused(&consumer, args, "tonpa.lock");
    }
}

// ── overlapping dependency names (#1991) ──────────────────────────────────────
//
// A dependency named `a/b` installs inside `.yidam/tonpa/a/`, the directory of one named `a`.
// `add`, `update` and `remove` of `a` replaced or deleted that directory and the copy of `a/b`
// with it, while both files still named `a/b`. Two such names are now refused: by `add` before
// anything is fetched or written, and by the loaders when a file already holds them.

/// `args` fails with the whole refusal of `name` for overlapping `other`, already in `file`,
/// as [`assert_add_line_refused`] holds it.
fn assert_add_overlap_refused(
    consumer: &Path,
    args: &[&str],
    name: &str,
    other: &str,
    file: &str,
    fetched: Option<&std::sync::atomic::AtomicUsize>,
) {
    // The inner name is the one that continues the other past a `/`, in lowercase (#1994).
    let continues = |a: &str, b: &str| {
        a.to_lowercase()
            .starts_with(&format!("{}/", b.to_lowercase()))
    };
    let (inner, outer) = if continues(name, other) {
        (name, other)
    } else {
        assert!(continues(other, name), "{name}, {other}: no overlap");
        (other, name)
    };
    let expected = format!(
        "Error: dependency name '{name}' is refused: it overlaps '{other}', already in {file}: \
         '{inner}' would install inside the directory of '{outer}'"
    );
    assert_add_line_refused(consumer, args, &expected, fetched);
}

/// `args` fails with the whole refusal of `name` for `other`, already in `file`, that differs
/// from it only in letter case (#1994), as [`assert_add_line_refused`] holds it.
fn assert_add_case_refused(
    consumer: &Path,
    args: &[&str],
    name: &str,
    other: &str,
    file: &str,
    fetched: Option<&std::sync::atomic::AtomicUsize>,
) {
    assert!(name != other && name.to_lowercase() == other.to_lowercase());
    let expected = format!(
        "Error: dependency name '{name}' is refused: it differs only in letter case from \
         '{other}', already in {file}: on a disk that folds case they install in one directory"
    );
    assert_add_line_refused(consumer, args, &expected, fetched);
}

/// `args` fails with `expected` as one whole line of stderr, fetching nothing, and the
/// consumer's `.yidam/` is byte for byte what it was. Given `fetched`, the server it counts
/// sees no request.
fn assert_add_line_refused(
    consumer: &Path,
    args: &[&str],
    expected: &str,
    fetched: Option<&std::sync::atomic::AtomicUsize>,
) {
    let before = name_tree(&consumer.join(".yidam"));
    let requests = fetched.map(|f| f.load(std::sync::atomic::Ordering::SeqCst));
    let r = run(consumer, args);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(!r.stdout.contains("fetching"), "{}", r.stdout);
    assert!(
        r.stderr.lines().any(|line| line == expected),
        "{args:?}: no line is {expected:?}:\n{}",
        r.stderr
    );
    assert_eq!(
        fetched.map(|f| f.load(std::sync::atomic::Ordering::SeqCst)),
        requests
    );
    assert_eq!(name_tree(&consumer.join(".yidam")), before, "{args:?}");
}

fn assert_verifies(consumer: &Path) {
    let r = run(consumer, &["tonpa", "verify"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
}

/// The first reproduction in #1991: `org/up` is declared, and `add` of `org` is refused.
#[test]
fn add_refuses_a_name_holding_a_declared_one_before_fetching() {
    let (tmp, consumer, _) = fetched_added();
    let bundle = std::fs::read(tmp.path().join("producer/.yidam/bundle.yiz")).unwrap();
    let (url, fetched) = serve_bundle_counted(bundle);
    let r = run(&consumer, &["tonpa", "add", &url, "--name", "org/up"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert_eq!(fetched.load(std::sync::atomic::Ordering::SeqCst), 1);

    assert_add_overlap_refused(
        &consumer,
        &["tonpa", "add", &url, "--name", "org"],
        "org",
        "org/up",
        "tonpa.toml",
        Some(&fetched),
    );
    assert_verifies(&consumer);
}

/// `upstream` is declared, and `add` of a name inside it is refused, at any depth. A name
/// that only begins with the same letters is not inside it.
#[test]
fn add_refuses_a_name_inside_a_declared_one_before_fetching() {
    let (tmp, consumer, _) = fetched_added();
    let bundle = std::fs::read(tmp.path().join("producer/.yidam/bundle.yiz")).unwrap();
    let (url, fetched) = serve_bundle_counted(bundle);
    for name in ["upstream/x", "upstream/x/y"] {
        assert_add_overlap_refused(
            &consumer,
            &["tonpa", "add", &url, "--name", name],
            name,
            "upstream",
            "tonpa.toml",
            Some(&fetched),
        );
    }
    assert_verifies(&consumer);

    let r = run(&consumer, &["tonpa", "add", &url, "--name", "upstream-x"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert_verifies(&consumer);
}

/// A name only `tonpa.lock` holds counts too: `add` would write it back beside the new one,
/// into a lock the loader refuses.
#[test]
fn add_refuses_a_name_inside_one_only_the_lock_holds() {
    let (tmp, consumer, _) = fetched_added();
    std::fs::write(consumer.join(".yidam/tonpa.toml"), "").unwrap();
    let bundle = std::fs::read(tmp.path().join("producer/.yidam/bundle.yiz")).unwrap();
    let (url, fetched) = serve_bundle_counted(bundle);
    assert_add_overlap_refused(
        &consumer,
        &["tonpa", "add", &url, "--name", "upstream/x"],
        "upstream/x",
        "upstream",
        "tonpa.lock",
        Some(&fetched),
    );
}

/// A path dependency, live or pinned, in either position: refused before `tonpa.toml` changes.
#[test]
fn add_refuses_an_overlapping_name_for_a_path_dependency_before_writing() {
    let (_tmp, consumer, _, sha) = pinned_fixture();
    let pinned = format!("../producer@{sha}");

    let r = run(&consumer, &["tonpa", "add", "../producer", "--name", "org"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    for source in ["../producer", pinned.as_str()] {
        assert_add_overlap_refused(
            &consumer,
            &["tonpa", "add", source, "--name", "org/up"],
            "org/up",
            "org",
            "tonpa.toml",
            None,
        );
    }

    let r = run(&consumer, &["tonpa", "add", &pinned, "--name", "pin/up"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    for source in ["../producer", pinned.as_str()] {
        assert_add_overlap_refused(
            &consumer,
            &["tonpa", "add", source, "--name", "pin"],
            "pin",
            "pin/up",
            "tonpa.toml",
            None,
        );
    }
    assert_verifies(&consumer);
}

/// `args` fails naming `file`, `upstream` and `upstream/x` on one line, and nothing under the
/// consumer's `.yidam/` is written or deleted.
fn assert_pair_refused(consumer: &Path, args: &[&str], file: &str) {
    let before = name_tree(&consumer.join(".yidam"));
    let r = run(consumer, args);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let line = r
        .stderr
        .lines()
        .find(|l| l.contains("dependency names 'upstream' and 'upstream/x' overlap"))
        .unwrap_or_else(|| panic!("{args:?}: {}", r.stderr));
    assert!(line.contains(file), "{line}");
    assert_eq!(name_tree(&consumer.join(".yidam")), before, "{args:?}");
}

#[test]
fn a_tonpa_toml_declaring_overlapping_names_is_refused() {
    let (_tmp, consumer, _) = fetched_added();
    let path = consumer.join(".yidam/tonpa.toml");
    let toml = std::fs::read_to_string(&path).unwrap();
    let at = toml.find("http://127.0.0.1:").unwrap();
    let url = &toml[at..at + toml[at..].find('"').unwrap()];
    std::fs::write(
        &path,
        format!("{toml}\n[dependencies.\"upstream/x\"]\nurl = \"{url}\"\n"),
    )
    .unwrap();
    // `remove` first: it is the one that deleted the inner copy.
    for args in [
        &["tonpa", "remove", "upstream"][..],
        &["tonpa", "remove", "upstream/x"],
        &["tonpa", "install"],
        &["tonpa", "update"],
        &["tonpa", "update", "upstream"],
        &["tonpa", "verify"],
    ] {
        assert_pair_refused(&consumer, args, "tonpa.toml");
    }

    // Renamed by hand, as the upgrade note says, both install and verify.
    let toml = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, toml.replace("\"upstream/x\"", "other")).unwrap();
    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert_verifies(&consumer);
    assert!(consumer.join(".yidam/tonpa/other/bundle.yiz").is_file());
}

#[test]
fn a_tonpa_lock_naming_overlapping_packages_is_refused() {
    let (_tmp, consumer, lock) = fetched_added();
    let entry = locked_entry(&lock, "upstream").replacen("upstream", "upstream/x", 1);
    std::fs::write(
        consumer.join(LOCK),
        format!("{lock}\n[[package]]\n{entry}\n"),
    )
    .unwrap();
    for args in [
        &["tonpa", "remove", "upstream"][..],
        &["tonpa", "install"],
        &["tonpa", "update"],
        &["tonpa", "update", "upstream"],
        &["tonpa", "verify"],
        &["tonpa", "list"],
    ] {
        assert_pair_refused(&consumer, args, "tonpa.lock");
    }

    // Renamed by hand in both files, the two install and verify.
    let lock_path = consumer.join(LOCK);
    let edited = std::fs::read_to_string(&lock_path)
        .unwrap()
        .replace("name = \"upstream/x\"", "name = \"other\"");
    std::fs::write(&lock_path, edited).unwrap();
    let toml = std::fs::read_to_string(consumer.join(".yidam/tonpa.toml")).unwrap();
    let at = toml.find("http://127.0.0.1:").unwrap();
    declare_fetched(
        &consumer,
        "other",
        &toml[at..at + toml[at..].find('"').unwrap()],
    );
    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert_verifies(&consumer);
    assert!(consumer.join(".yidam/tonpa/other/bundle.yiz").is_file());
}

// ── dependency names that differ only in letter case (#1994) ──────────────────────────────
//
// `up` and `Up` are one directory on a disk that folds case, and `remove` of either deleted
// the copy the other declared. Names are now compared in Unicode lowercase on every platform,
// so each refusal below happens before a write and holds whatever the test machine's disk does.

/// `upstream` is declared, and `add` of the same name in another case is refused before the
/// server sees a request; so is a name inside it that differs in case.
#[test]
fn add_refuses_a_name_that_differs_only_in_case_before_fetching() {
    let (tmp, consumer, _) = fetched_added();
    let bundle = std::fs::read(tmp.path().join("producer/.yidam/bundle.yiz")).unwrap();
    let (url, fetched) = serve_bundle_counted(bundle);
    for name in ["Upstream", "UPSTREAM"] {
        assert_add_case_refused(
            &consumer,
            &["tonpa", "add", &url, "--name", name],
            name,
            "upstream",
            "tonpa.toml",
            Some(&fetched),
        );
    }
    assert_add_overlap_refused(
        &consumer,
        &["tonpa", "add", &url, "--name", "Upstream/x"],
        "Upstream/x",
        "upstream",
        "tonpa.toml",
        Some(&fetched),
    );
    assert_eq!(fetched.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_verifies(&consumer);
}

/// A name only `tonpa.lock` holds, in another case, is refused as well.
#[test]
fn add_refuses_a_name_that_differs_only_in_case_from_one_only_the_lock_holds() {
    let (tmp, consumer, _) = fetched_added();
    std::fs::write(consumer.join(".yidam/tonpa.toml"), "").unwrap();
    let bundle = std::fs::read(tmp.path().join("producer/.yidam/bundle.yiz")).unwrap();
    let (url, fetched) = serve_bundle_counted(bundle);
    assert_add_case_refused(
        &consumer,
        &["tonpa", "add", &url, "--name", "UPSTREAM"],
        "UPSTREAM",
        "upstream",
        "tonpa.lock",
        Some(&fetched),
    );
    assert_eq!(fetched.load(std::sync::atomic::Ordering::SeqCst), 0);
}

/// A path dependency, live or pinned, below the first segment too: refused before
/// `tonpa.toml` changes.
#[test]
fn add_refuses_a_path_dependency_name_that_differs_only_in_case_before_writing() {
    let (_tmp, consumer, _, sha) = pinned_fixture();
    let pinned = format!("../producer@{sha}");
    let r = run(&consumer, &["tonpa", "add", &pinned, "--name", "org/up"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    for source in ["../producer", pinned.as_str()] {
        assert_add_case_refused(
            &consumer,
            &["tonpa", "add", source, "--name", "Org/UP"],
            "Org/UP",
            "org/up",
            "tonpa.toml",
            None,
        );
        assert_add_overlap_refused(
            &consumer,
            &["tonpa", "add", source, "--name", "ORG"],
            "ORG",
            "org/up",
            "tonpa.toml",
            None,
        );
    }
    assert_verifies(&consumer);
}

/// The outer name is the one with fewer segments, not fewer bytes: two U+212A KELVIN SIGN
/// characters are six bytes and one segment, and lowercase to `kk`, so `kk/x`, four bytes and
/// two segments, installs inside them.
#[test]
fn add_names_the_outer_name_by_segments_not_bytes() {
    let (_tmp, consumer, _, _) = pinned_fixture();
    let kelvin = "\u{212A}\u{212A}";
    assert!(kelvin.len() > "kk/x".len());
    let r = run(
        &consumer,
        &["tonpa", "add", "../producer", "--name", kelvin],
    );
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let expected = format!(
        "Error: dependency name 'kk/x' is refused: it overlaps '{kelvin}', already in \
         tonpa.toml: 'kk/x' would install inside the directory of '{kelvin}'"
    );
    assert_add_line_refused(
        &consumer,
        &["tonpa", "add", "../producer", "--name", "kk/x"],
        &expected,
        None,
    );
}

/// `args` fails with `expected`, after `Error: <file>: `, as one whole line of stderr, and
/// nothing under the consumer's `.yidam/` is written or deleted.
fn assert_loader_line_refused(consumer: &Path, args: &[&str], file: &Path, expected: &str) {
    // Canonical, as the command finds the repository: a temp dir can sit behind a symlink.
    let line = format!(
        "Error: {}: {expected}",
        file.canonicalize().unwrap().display()
    );
    let before = name_tree(&consumer.join(".yidam"));
    let r = run(consumer, args);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        r.stderr.lines().any(|l| l == line),
        "{args:?}: no line is {line:?}:\n{}",
        r.stderr
    );
    assert_eq!(name_tree(&consumer.join(".yidam")), before, "{args:?}");
}

#[test]
fn a_tonpa_toml_declaring_names_that_differ_only_in_case_is_refused() {
    let (_tmp, consumer, _) = fetched_added();
    let path = consumer.join(".yidam/tonpa.toml");
    let toml = std::fs::read_to_string(&path).unwrap();
    let at = toml.find("http://127.0.0.1:").unwrap();
    let url = &toml[at..at + toml[at..].find('"').unwrap()];
    std::fs::write(
        &path,
        format!("{toml}\n[dependencies.Upstream]\nurl = \"{url}\"\n"),
    )
    .unwrap();
    for args in [
        &["tonpa", "remove", "upstream"][..],
        &["tonpa", "remove", "Upstream"],
        &["tonpa", "install"],
        &["tonpa", "update"],
        &["tonpa", "verify"],
    ] {
        assert_loader_line_refused(
            &consumer,
            args,
            &path,
            "dependency names 'Upstream' and 'upstream' differ only in letter case: on a disk \
             that folds case they install in one directory",
        );
    }

    // Renamed by hand, as the upgrade note says, both install and verify.
    let toml = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        toml.replace("[dependencies.Upstream]", "[dependencies.other]"),
    )
    .unwrap();
    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert_verifies(&consumer);
    assert!(consumer.join(".yidam/tonpa/other/bundle.yiz").is_file());
}

#[test]
fn a_tonpa_lock_naming_packages_that_differ_only_in_case_is_refused() {
    let (_tmp, consumer, lock) = fetched_added();
    let entry = locked_entry(&lock, "upstream").replacen("upstream", "UPSTREAM", 1);
    std::fs::write(
        consumer.join(LOCK),
        format!("{lock}\n[[package]]\n{entry}\n"),
    )
    .unwrap();
    for args in [
        &["tonpa", "remove", "upstream"][..],
        &["tonpa", "install"],
        &["tonpa", "update"],
        &["tonpa", "verify"],
        &["tonpa", "list"],
    ] {
        assert_loader_line_refused(
            &consumer,
            args,
            &consumer.join(LOCK),
            "dependency names 'UPSTREAM' and 'upstream' differ only in letter case: on a disk \
             that folds case they install in one directory",
        );
    }
}

// ── a fetched dependency under a nested name (#1992) ──────────────────────────
//
// `tonpa add --name org/up` installed at `.yidam/tonpa/org/up/`, and the graph listed only
// the direct children of `.yidam/tonpa/`. `org` has no `manifest.yml`, so the copy was
// installed, locked and verified, and nothing read it.

#[test]
fn query_across_reads_a_fetched_dependency_under_a_nested_name() {
    let (_tmp, consumer, _) = fetched_added_as("org/up");
    assert!(consumer.join(".yidam/tonpa/org/up/manifest.yml").is_file());
    let r = run(&consumer, &["query", "--across", "*"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    for node in ["org/up::gage/canyon-outlet", "org/up::site/dam"] {
        assert!(r.stdout.contains(node), "{node}: {}", r.stdout);
    }
}

#[test]
fn lint_resolves_a_citation_into_a_nested_fetched_dependency() {
    let (_tmp, consumer, _) = fetched_added_as("org/up");
    let cite = |node: &str| {
        format!(
            "class: reach\nlabel: Tailwater\ncites:\n  - package: org/up\n    node: {node}\n    \
             span: Dam\n"
        )
    };
    let reach = consumer.join(".yidam/corpus/reach");
    std::fs::create_dir_all(&reach).unwrap();
    std::fs::write(reach.join("tailwater.yml"), cite("site/dam")).unwrap();
    let r = run(&consumer, &["lint"]);
    assert!(
        !r.stdout.contains("external-citation") && !r.stderr.contains("external-citation"),
        "stdout: {}\nstderr: {}",
        r.stdout,
        r.stderr
    );

    // The control: the same package, a node it does not hold, is found and then refused.
    std::fs::write(reach.join("tailwater.yml"), cite("site/gone")).unwrap();
    let r = run(&consumer, &["lint"]);
    assert!(
        r.stdout.contains("`org/up` has no such node"),
        "stdout: {}\nstderr: {}",
        r.stdout,
        r.stderr
    );
}

#[test]
fn a_path_dependency_named_like_a_nested_fetched_copy_still_wins() {
    let (tmp, consumer, _) = fetched_added_as("org/up");
    let r = run(&consumer, &["query", "--across", "*"]);
    assert!(r.stdout.contains("org/up::site/dam"), "{}", r.stdout);

    let sibling = tmp.path().join("sibling");
    sibling_repo(&sibling, "concept", "weir", "Weir");
    std::fs::write(
        sibling.join(".yidam/corpus/concept.ont.yml"),
        "class: concept\nlabel: concept\n",
    )
    .unwrap();
    declare(
        &consumer,
        "[dependencies.\"org/up\"]\npath = \"../sibling\"\n",
    );
    assert_eq!(
        yidam::model::dependency_names(&consumer).unwrap(),
        vec!["org/up"]
    );
    let r = run(&consumer, &["query", "--across", "*"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stdout.contains("org/up::concept/weir"), "{}", r.stdout);
    assert!(
        !r.stdout.contains("org/up::site/dam"),
        "the shadowed fetched copy must contribute no nodes: {}",
        r.stdout
    );
}

// ── a declared name that shares a directory with one only the lock holds (#1997) ──────────
//
// `tonpa.toml` renamed by hand from `a` to `a/b`, or from `up` to `Up`, loads, and so does the
// lock still naming the old one. `install` and `update` kept every lock entry nothing declared,
// so they saved a lock holding both names and exited 0, and every tonpa command then refused
// that lock. They now compare the two files before anything is fetched, resolved or written.

/// Rename the declaration `from` to `to` in `tonpa.toml`, by hand, keeping its source.
fn rename_declared(consumer: &Path, from: &str, to: &str) {
    let path = consumer.join(".yidam/tonpa.toml");
    let toml = std::fs::read_to_string(&path).unwrap();
    let header = [
        format!("[dependencies.{from}]"),
        format!("[dependencies.\"{from}\"]"),
    ]
    .into_iter()
    .find(|header| toml.contains(header.as_str()))
    .unwrap_or_else(|| panic!("no declaration of {from}: {toml}"));
    std::fs::write(
        &path,
        toml.replacen(&header, &format!("[dependencies.\"{to}\"]"), 1),
    )
    .unwrap();
}

/// Serve the bundle `tmp` holds on a counting server, and point every declared url in
/// `tonpa.toml` at it. Returns the url and the count.
fn recount(
    tmp: &Path,
    consumer: &Path,
) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    let bundle = std::fs::read(tmp.join("producer/.yidam/bundle.yiz")).unwrap();
    let (url, fetched) = serve_bundle_counted(bundle);
    let path = consumer.join(".yidam/tonpa.toml");
    let toml = std::fs::read_to_string(&path).unwrap();
    if let Some(at) = toml.find("http://127.0.0.1:") {
        let old = &toml[at..at + toml[at..].find('"').unwrap()];
        std::fs::write(&path, toml.replace(old, &url)).unwrap();
    }
    (url, fetched)
}

/// `install`, `update` and `update <name>` each exit 2 with the refusal of `name` against
/// `old`, `what_why` between them, and the way out on the next line; no request reaches
/// `fetched`, `tonpa.lock` is byte for byte what it was, and nothing under `.yidam/` is
/// written, created or deleted.
fn assert_lock_overlap_refused(
    consumer: &Path,
    name: &str,
    old: &str,
    what_why: &str,
    fetched: Option<&std::sync::atomic::AtomicUsize>,
) {
    let first = format!("Error: dependency name '{name}' in tonpa.toml is refused: {what_why}");
    let way_out = format!(
        "  to drop '{old}': put it back in tonpa.toml in place of '{name}', run `yidam tonpa \
         remove {old}`, then declare '{name}' again and run `yidam tonpa install`"
    );
    for args in [
        &["tonpa", "install"][..],
        &["tonpa", "update"],
        &["tonpa", "update", name],
    ] {
        let lock = std::fs::read(consumer.join(LOCK)).unwrap();
        let tree = name_tree(&consumer.join(".yidam"));
        let requests = fetched.map(|f| f.load(std::sync::atomic::Ordering::SeqCst));
        let r = run(consumer, args);
        assert_eq!(
            r.code, 2,
            "{args:?}\nstdout: {}\nstderr: {}",
            r.stdout, r.stderr
        );
        let lines: Vec<&str> = r.stderr.lines().collect();
        let at = lines
            .iter()
            .position(|l| *l == first)
            .unwrap_or_else(|| panic!("{args:?}: no line is {first:?}:\n{}", r.stderr));
        assert_eq!(lines.get(at + 1), Some(&way_out.as_str()), "{}", r.stderr);
        assert!(!r.stdout.contains("fetching"), "{}", r.stdout);
        assert_eq!(
            fetched.map(|f| f.load(std::sync::atomic::Ordering::SeqCst)),
            requests,
            "{args:?}"
        );
        assert_eq!(
            std::fs::read(consumer.join(LOCK)).unwrap(),
            lock,
            "{args:?}"
        );
        assert_eq!(name_tree(&consumer.join(".yidam")), tree, "{args:?}");
    }
}

/// What a refusal says of a declared name and `old`, one inside the other.
fn lock_overlap(old: &str, inner: &str, outer: &str) -> String {
    format!(
        "it overlaps '{old}', which only tonpa.lock holds: '{inner}' would install inside the \
         directory of '{outer}'"
    )
}

/// The reproduction in #1997: `a` added, then renamed to `a/b` by hand.
#[test]
fn install_and_update_refuse_a_declared_name_inside_one_only_the_lock_holds() {
    let (tmp, consumer, _) = fetched_added_as("a");
    rename_declared(&consumer, "a", "a/b");
    let (_, fetched) = recount(tmp.path(), &consumer);
    let what_why = lock_overlap("a", "a/b", "a");
    assert_lock_overlap_refused(&consumer, "a/b", "a", &what_why, Some(&fetched));
    assert_eq!(fetched.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert!(!consumer.join(".yidam/tonpa/a/b").exists());
}

/// The other direction: `a/b` added, then renamed to `a`.
#[test]
fn install_and_update_refuse_a_declared_name_holding_one_only_the_lock_holds() {
    let (tmp, consumer, _) = fetched_added_as("a/b");
    rename_declared(&consumer, "a/b", "a");
    let (_, fetched) = recount(tmp.path(), &consumer);
    let what_why = lock_overlap("a/b", "a/b", "a");
    assert_lock_overlap_refused(&consumer, "a", "a/b", &what_why, Some(&fetched));
    assert_eq!(fetched.load(std::sync::atomic::Ordering::SeqCst), 0);
}

/// `up` added, then renamed to `Up`.
#[test]
fn install_and_update_refuse_a_declared_name_differing_in_case_from_one_only_the_lock_holds() {
    let (tmp, consumer, _) = fetched_added_as("up");
    rename_declared(&consumer, "up", "Up");
    let (_, fetched) = recount(tmp.path(), &consumer);
    let what_why = "it differs only in letter case from 'up', which only tonpa.lock holds: on a \
                    disk that folds case they install in one directory";
    assert_lock_overlap_refused(&consumer, "Up", "up", what_why, Some(&fetched));
    assert_eq!(fetched.load(std::sync::atomic::Ordering::SeqCst), 0);
}

/// A pinned path only the lock holds, in the locked position: renamed to a name inside it.
#[test]
fn install_and_update_refuse_a_name_inside_a_pinned_path_only_the_lock_holds() {
    let (_tmp, consumer, _, sha) = pinned_fixture();
    let pinned = format!("../producer@{sha}");
    let r = run(&consumer, &["tonpa", "add", &pinned, "--name", "pin"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    rename_declared(&consumer, "pin", "pin/x");
    let what_why = lock_overlap("pin", "pin/x", "pin");
    assert_lock_overlap_refused(&consumer, "pin/x", "pin", &what_why, None);
    assert!(!consumer.join(".yidam/tonpa/pin/x").exists());
}

/// A path dependency, pinned or live, in the declared position, against a fetched name only
/// the lock holds.
#[test]
fn install_and_update_refuse_a_path_dependency_name_inside_one_only_the_lock_holds() {
    let (tmp, consumer, _) = fetched_added_as("a");
    let sha = committed_producer(&tmp.path().join("sib"), "concept", "weir");
    let what_why = lock_overlap("a", "a/b", "a");
    for source in [format!("rev = \"{sha}\"\n"), String::new()] {
        std::fs::write(
            consumer.join(".yidam/tonpa.toml"),
            format!("[dependencies.\"a/b\"]\npath = \"../sib\"\n{source}"),
        )
        .unwrap();
        assert_lock_overlap_refused(&consumer, "a/b", "a", &what_why, None);
    }
    assert!(!consumer.join(".yidam/tonpa/a/b").exists());
}

/// A name only the lock holds and apart from every declared one is left as it was: `install`
/// and `update` proceed, and the lock keeps it.
#[test]
fn install_and_update_keep_an_unrelated_name_only_the_lock_holds() {
    let (tmp, consumer, _) = fetched_added_as("old");
    rename_declared(&consumer, "old", "new");
    let (_, fetched) = recount(tmp.path(), &consumer);
    for args in [&["tonpa", "install"][..], &["tonpa", "update"]] {
        let r = run(&consumer, args);
        assert_eq!(
            r.code, 0,
            "{args:?}\nstdout: {}\nstderr: {}",
            r.stdout, r.stderr
        );
        let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
        locked_entry(&lock, "old");
        locked_entry(&lock, "new");
    }
    assert!(fetched.load(std::sync::atomic::Ordering::SeqCst) > 0);
    assert!(consumer.join(".yidam/tonpa/old/bundle.yiz").is_file());
    assert!(consumer.join(".yidam/tonpa/new/bundle.yiz").is_file());
    assert_verifies(&consumer);
}

/// The way out the refusal gives, followed step by step, ends in a lock that verifies.
#[test]
fn the_way_out_of_a_lock_overlap_refusal_ends_verified() {
    for (old, name) in [("a", "a/b"), ("a/b", "a"), ("up", "Up")] {
        let (tmp, consumer, _) = fetched_added_as(old);
        rename_declared(&consumer, old, name);
        let (url, _) = recount(tmp.path(), &consumer);
        let r = run(&consumer, &["tonpa", "install"]);
        assert_eq!(r.code, 2, "{old} → {name}: {}", r.stderr);
        assert!(
            r.stderr
                .contains(&format!("  to drop '{old}': put it back")),
            "{}",
            r.stderr
        );

        // Put it back in tonpa.toml in place of the new name, and remove it.
        rename_declared(&consumer, name, old);
        let r = run(&consumer, &["tonpa", "remove", old]);
        assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
        // Declare the new name again, and install.
        let path = consumer.join(".yidam/tonpa.toml");
        let toml = std::fs::read_to_string(&path).unwrap();
        std::fs::write(
            &path,
            format!("{toml}\n[dependencies.\"{name}\"]\nurl = \"{url}\"\n"),
        )
        .unwrap();
        let r = run(&consumer, &["tonpa", "install"]);
        assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
        assert_verifies(&consumer);

        let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
        locked_entry(&lock, name);
        assert_eq!(lock.matches("[[package]]").count(), 1, "{lock}");
        let copy = consumer.join(".yidam/tonpa").join(name);
        assert!(copy.join("bundle.yiz").is_file(), "{name}");
        let r = run(&consumer, &["tonpa", "list"]);
        assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    }
}

/// Two declared names inside one only the lock holds: the way out names both, and followed
/// step by step it ends in a lock that verifies and no longer names the old one.
#[test]
fn the_way_out_for_two_declared_names_inside_one_only_the_lock_holds_ends_verified() {
    let (tmp, consumer, _) = fetched_added_as("a");
    rename_declared(&consumer, "a", "a/b");
    let (url, fetched) = recount(tmp.path(), &consumer);
    let path = consumer.join(".yidam/tonpa.toml");
    let toml = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        format!("{toml}\n[dependencies.\"a/c\"]\nurl = \"{url}\"\n"),
    )
    .unwrap();
    let lock = std::fs::read(consumer.join(LOCK)).unwrap();
    let tree = name_tree(&consumer.join(".yidam"));
    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 2, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let way_out = "  to drop 'a': put it back in tonpa.toml in place of 'a/b' and 'a/c', run \
                   `yidam tonpa remove a`, then declare 'a/b' and 'a/c' again and run `yidam \
                   tonpa install`";
    assert!(r.stderr.lines().any(|l| l == way_out), "{}", r.stderr);
    assert_eq!(fetched.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(std::fs::read(consumer.join(LOCK)).unwrap(), lock);
    assert_eq!(name_tree(&consumer.join(".yidam")), tree);

    // Put `a` back in place of both, and remove it.
    std::fs::write(&path, format!("[dependencies.a]\nurl = \"{url}\"\n")).unwrap();
    let r = run(&consumer, &["tonpa", "remove", "a"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    // Declare both again, and install.
    let toml = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        format!(
            "{toml}\n[dependencies.\"a/b\"]\nurl = \"{url}\"\n\n[dependencies.\"a/c\"]\nurl = \
             \"{url}\"\n"
        ),
    )
    .unwrap();
    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert_verifies(&consumer);
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    assert!(!lock.contains("name = \"a\"\n"), "{lock}");
    locked_entry(&lock, "a/b");
    locked_entry(&lock, "a/c");
}

/// An unpinned path dependency beside a stale lock entry it would sit inside passed `install`
/// and `verify` before; both commands now refuse it, and pass again after the way out.
#[test]
fn a_live_path_dependency_inside_one_only_the_lock_holds_passes_after_the_way_out() {
    let (tmp, consumer, _) = fetched_added_as("a");
    committed_producer(&tmp.path().join("sib"), "concept", "weir");
    let path = consumer.join(".yidam/tonpa.toml");
    let live = "[dependencies.\"a/b\"]\npath = \"../sib\"\n";
    std::fs::write(&path, live).unwrap();
    assert_lock_overlap_refused(&consumer, "a/b", "a", &lock_overlap("a", "a/b", "a"), None);
    // What only reads the dependency set still reads it.
    let r = run(&consumer, &["query", "--across", "*"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stdout.contains("a/b::concept/weir"), "{}", r.stdout);
    let r = run(&consumer, &["lint"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);

    // Put `a` back in place of `a/b`, remove it, declare `a/b` again.
    rename_declared(&consumer, "a/b", "a");
    let r = run(&consumer, &["tonpa", "remove", "a"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    std::fs::write(&path, live).unwrap();
    for args in [&["tonpa", "install"][..], &["tonpa", "update"]] {
        let r = run(&consumer, args);
        assert_eq!(
            r.code, 0,
            "{args:?}\nstdout: {}\nstderr: {}",
            r.stdout, r.stderr
        );
    }
    assert_verifies(&consumer);
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    assert!(!lock.contains("name = \"a\"\n"), "{lock}");
    assert!(!consumer.join(".yidam/tonpa/a").exists());
}

/// A lock an earlier build already wrote with such a pair is recovered as the upgrade note
/// says: its entry for the name `tonpa.toml` no longer declares is deleted by hand, with that
/// name's directory, and `install` restores the rest.
#[test]
fn a_lock_an_earlier_install_wrote_with_such_a_pair_is_recovered_by_hand() {
    for (old, name) in [("a", "a/b"), ("a/b", "a"), ("up", "Up")] {
        let (_tmp, consumer, lock) = fetched_added_as(old);
        rename_declared(&consumer, old, name);
        let stale = locked_entry(&lock, old);
        let entry = stale.replacen(&format!("\"{old}\""), &format!("\"{name}\""), 1);
        std::fs::write(
            consumer.join(LOCK),
            format!("{lock}\n[[package]]\n{entry}\n"),
        )
        .unwrap();
        let r = run(&consumer, &["tonpa", "list"]);
        assert_eq!(r.code, 2, "{old} → {name}: {}", r.stdout);

        let written = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
        let block = format!("[[package]]\n{stale}\n");
        assert!(written.contains(&block), "{written}");
        std::fs::write(consumer.join(LOCK), written.replacen(&block, "", 1)).unwrap();
        std::fs::remove_dir_all(consumer.join(".yidam/tonpa").join(old)).unwrap();
        let r = run(&consumer, &["tonpa", "install"]);
        assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
        assert_verifies(&consumer);
        let r = run(&consumer, &["tonpa", "list"]);
        assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
        let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
        assert_eq!(lock.matches("[[package]]").count(), 1, "{lock}");
        let copy = consumer.join(".yidam/tonpa").join(name);
        assert!(copy.join("bundle.yiz").is_file(), "{name}");
    }
}

// ── no segment of a dependency name starts with a dot (#2000) ─────────────────
//
// The walk that read fetched copies skipped a directory whose name starts with a dot at every
// depth, so `org/.kept` installed, locked and verified, and the graph never read it. Such a
// name is refused where `add` takes it and where the two files are read. The graph now reads
// the names `tonpa.lock` holds rather than walking (#1995), and the refusal stands.

/// `add` of `org/.kept` and `a/.b/c` fetches nothing and writes nothing: no entry, no lock
/// line, no directory. The server counts a GET.
#[test]
fn add_refuses_a_name_with_a_dot_segment_below_the_first_before_any_get() {
    let (tmp, consumer, _) = fetched_added();
    let bundle = std::fs::read(tmp.path().join("producer/.yidam/bundle.yiz")).unwrap();
    let (url, fetched) = serve_bundle_counted(bundle);
    for name in ["org/.kept", "a/.b/c", "a/b/.c"] {
        let expected = format!(
            "Error: dependency name '{name}' is refused: a directory whose name starts with a \
             dot is never read as a dependency, so no segment may start with a dot"
        );
        assert_add_line_refused(
            &consumer,
            &["tonpa", "add", &url, "--name", name],
            &expected,
            Some(&fetched),
        );
        assert_eq!(fetched.load(std::sync::atomic::Ordering::SeqCst), 0);
    }
    assert!(!consumer.join(".yidam/tonpa/org").exists());
    assert_verifies(&consumer);
}

/// The same for a path dependency, live and pinned: nothing is written.
#[test]
fn add_refuses_a_path_dependency_with_a_dot_segment_below_the_first() {
    let (_tmp, consumer, _, sha) = pinned_fixture();
    let pinned = format!("../producer@{sha}");
    let before = name_tree(&consumer.join(".yidam"));
    for source in ["../producer", pinned.as_str()] {
        let r = run(&consumer, &["tonpa", "add", source, "--name", "org/.kept"]);
        assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
        assert!(
            r.stderr.lines().any(|l| l.starts_with(
                "Error: dependency name 'org/.kept' is refused: a directory whose name starts"
            )),
            "{}",
            r.stderr
        );
        assert_eq!(name_tree(&consumer.join(".yidam")), before, "{source}");
    }
    assert!(!consumer.join(".yidam/tonpa.toml").exists());
    assert!(!consumer.join(LOCK).exists());
}

/// A `tonpa.toml` written by hand with such a name fails `verify`, `install` and `lint`, on
/// one line naming the file.
#[test]
fn a_tonpa_toml_declaring_a_dot_segment_below_the_first_is_refused() {
    let (_tmp, consumer) =
        producer_and_consumer("[dependencies.\"org/.kept\"]\npath = \"../producer\"\n");
    for args in [&["tonpa", "verify"][..], &["tonpa", "install"], &["lint"]] {
        let r = run(&consumer, args);
        assert_ne!(
            r.code, 0,
            "{args:?}: stdout: {}\nstderr: {}",
            r.stdout, r.stderr
        );
        let lines: Vec<&str> = r
            .stderr
            .lines()
            .filter(|l| l.contains("dependency name 'org/.kept' is refused"))
            .collect();
        assert_eq!(lines.len(), 1, "{args:?}: {}", r.stderr);
        assert!(lines[0].contains("tonpa.toml"), "{}", lines[0]);
    }
}

/// A `tonpa.lock` naming such a package is refused the same way.
#[test]
fn a_tonpa_lock_naming_a_dot_segment_below_the_first_is_refused() {
    let (_tmp, consumer, lock) = fetched_added();
    let entry = locked_entry(&lock, "upstream").replacen("upstream", "org/.kept", 1);
    std::fs::write(
        consumer.join(LOCK),
        format!("{lock}\n[[package]]\n{entry}\n"),
    )
    .unwrap();
    for args in [
        &["tonpa", "list"][..],
        &["tonpa", "verify"],
        &["tonpa", "install"],
    ] {
        let r = run(&consumer, args);
        assert_ne!(
            r.code, 0,
            "{args:?}: stdout: {}\nstderr: {}",
            r.stdout, r.stderr
        );
        let lines: Vec<&str> = r
            .stderr
            .lines()
            .filter(|l| l.contains("dependency name 'org/.kept' is refused"))
            .collect();
        assert_eq!(lines.len(), 1, "{args:?}: {}", r.stderr);
        assert!(lines[0].contains("tonpa.lock"), "{}", lines[0]);
    }
}

/// The by-hand route the upgrade note gives works: the name in `tonpa.toml`, the name in
/// `tonpa.lock`, and the directory under `.yidam/tonpa/`. The copy added as `org/kept` stands
/// in for one a release before this refusal installed as `org/.kept`.
#[test]
fn renaming_a_dot_segment_dependency_by_hand_makes_it_load_verify_and_read() {
    let (_tmp, consumer, _) = fetched_added_as("org/kept");
    let toml = consumer.join(".yidam/tonpa.toml");
    let lock = consumer.join(LOCK);
    let tonpa = consumer.join(".yidam/tonpa");
    let rename = |from: &str, to: &str| {
        for file in [&toml, &lock] {
            let text = std::fs::read_to_string(file).unwrap();
            assert!(text.contains(&format!("\"{from}\"")), "{text}");
            std::fs::write(
                file,
                text.replace(&format!("\"{from}\""), &format!("\"{to}\"")),
            )
            .unwrap();
        }
        std::fs::rename(tonpa.join(from), tonpa.join(to)).unwrap();
    };

    rename("org/kept", "org/.kept");
    let r = run(&consumer, &["tonpa", "verify"]);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stderr.contains("'org/.kept' is refused"), "{}", r.stderr);

    rename("org/.kept", "org/kept");
    assert_verifies(&consumer);
    let r = run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let r = run(&consumer, &["query", "--across", "*"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stdout.contains("org/kept::site/dam"), "{}", r.stdout);
}

/// An unpinned path dependency under such a name was read before this refusal. Its
/// `tonpa.toml` now fails to load, and renaming the table there is the only edit it needs.
#[test]
fn an_unpinned_path_dependency_under_a_dot_segment_name_is_refused_until_renamed() {
    let (tmp, consumer) =
        producer_and_consumer("[dependencies.\"org/.kept\"]\npath = \"../producer\"\n");
    std::fs::write(
        tmp.path().join("producer/.yidam/corpus/concept.ont.yml"),
        "class: concept\nlabel: concept\n",
    )
    .unwrap();
    let path = consumer.join(".yidam/tonpa.toml");
    let r = run(&consumer, &["tonpa", "verify"]);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let line = r
        .stderr
        .lines()
        .find(|l| l.contains("dependency name 'org/.kept' is refused"))
        .unwrap_or_else(|| panic!("{}", r.stderr));
    assert!(line.contains("tonpa.toml"), "{line}");

    let toml = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, toml.replace("\"org/.kept\"", "\"org/kept\"")).unwrap();
    let r = run(&consumer, &["query", "--across", "*"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stdout.contains("org/kept::concept/alpha"), "{}", r.stdout);
}

// ── the graph reads the names tonpa.lock holds (#1995) ────────────────────────
//
// The graph walked `.yidam/tonpa/` and read every directory holding a `manifest.yml`, whether
// or not `tonpa.lock` named it. A copy of an installed dependency under another name was
// read, queried and cited, and `tonpa verify` passed, because verify reads the lock.

/// `lint` over a corpus holding one citation of `package::site/dam`.
fn lint_citing(consumer: &Path, package: &str) -> common::Run {
    let reach = consumer.join(".yidam/corpus/reach");
    std::fs::create_dir_all(&reach).unwrap();
    std::fs::write(
        reach.join("tailwater.yml"),
        format!(
            "class: reach\nlabel: Tailwater\ncites:\n  - package: {package}\n    \
             node: site/dam\n    span: Dam\n"
        ),
    )
    .unwrap();
    run(consumer, &["lint"])
}

/// The issue's reproduction: an installed copy duplicated by hand under a name the lock does
/// not hold. `verify` passes, and the graph reads only the locked name.
#[test]
fn a_copy_the_lock_does_not_name_is_not_read() {
    let (_tmp, consumer, _) = fetched_added();
    let tonpa = consumer.join(".yidam/tonpa");
    std::fs::create_dir_all(tonpa.join("stray")).unwrap();
    common::copy_tree(&tonpa.join("upstream"), &tonpa.join("stray"));
    assert!(tonpa.join("stray/manifest.yml").is_file());
    assert_verifies(&consumer);

    let r = run(&consumer, &["query", "--across", "*"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stdout.contains("upstream::site/dam"), "{}", r.stdout);
    assert!(!r.stdout.contains("stray::"), "{}", r.stdout);

    let r = lint_citing(&consumer, "stray");
    assert!(
        r.stdout.contains("`stray` is not installed"),
        "stdout: {}\nstderr: {}",
        r.stdout,
        r.stderr
    );
    // The control: the locked name, the same node, lints clean.
    let r = lint_citing(&consumer, "upstream");
    assert!(
        !r.stdout.contains("external-citation") && !r.stderr.contains("external-citation"),
        "stdout: {}\nstderr: {}",
        r.stdout,
        r.stderr
    );
}

/// A `tonpa.lock` that does not parse stops every command that reads the dependency set, on
/// one stderr line naming the file, rather than reading as no dependencies. A query of a past
/// commit reads no dependencies, so it still answers beside the same lock.
#[test]
fn a_lock_that_does_not_load_stops_every_reader_of_the_dependency_set_on_one_line() {
    let (_tmp, consumer, _) = fetched_added();
    common::git::git(&consumer, &["config", "user.name", "t"]);
    common::git::git(&consumer, &["config", "user.email", "t@example.invalid"]);
    for message in ["genesis: consumer", "a second commit"] {
        std::fs::write(consumer.join("notes.txt"), message).unwrap();
        common::git::git(&consumer, &["add", "-A"]);
        common::git::git(&consumer, &["commit", "-q", "--no-gpg-sign", "-m", message]);
    }
    // The control: with the lock as `add` wrote it, none of them mentions it, and each that
    // only reads answers.
    let commands: [&[&str]; 7] = [
        &["query", "--across", "*"],
        &["query", "*"],
        &["count", "*"],
        &["pack", "*"],
        &["estimate", "*"],
        &["lint"],
        &["check-diff", "HEAD~1..HEAD"],
    ];
    let past: &[&str] = &["query", "--at", "HEAD", "*"];
    for args in commands.iter().copied().chain([past]) {
        let r = run(&consumer, args);
        assert!(
            !r.stderr.contains("tonpa.lock"),
            "{args:?}: stdout: {}\nstderr: {}",
            r.stdout,
            r.stderr
        );
        if !matches!(args[0], "lint" | "check-diff") {
            assert_eq!(
                r.code, 0,
                "{args:?}: stdout: {}\nstderr: {}",
                r.stdout, r.stderr
            );
        }
    }

    std::fs::write(consumer.join(LOCK), "[[package]\nname = \n").unwrap();
    for args in commands {
        let r = run(&consumer, args);
        assert_ne!(
            r.code, 0,
            "{args:?}: stdout: {}\nstderr: {}",
            r.stdout, r.stderr
        );
        let lines: Vec<&str> = r.stderr.lines().filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(lines.len(), 1, "{args:?}: {}", r.stderr);
        assert!(lines[0].contains("tonpa.lock"), "{args:?}: {}", lines[0]);
    }
    let r = run(&consumer, past);
    assert_eq!(
        r.code, 0,
        "a past commit reads no dependencies: stdout: {}\nstderr: {}",
        r.stdout, r.stderr
    );
}

/// Two names whose first segments differ only in case, `Org/x` then `org/y`. On a disk that
/// folds case the second lands inside the first's `Org/` directory, and a walk named it by
/// the disk's spelling, `Org/y`, a name nothing declared (#1999). The graph now names it as
/// the lock does. On a case-sensitive disk the two are separate directories and this passes
/// either way: it can only fail on a case-folding disk.
#[test]
fn a_name_reads_as_the_lock_spells_it_not_as_the_disk_does() {
    let (_tmp, consumer, lock) = fetched_added_as("Org/x");
    let url = locked_entry(&lock, "Org/x")
        .lines()
        .find_map(|l| l.strip_prefix("url = "))
        .map(|u| u.trim_matches('"').to_string())
        .unwrap_or_else(|| panic!("{lock}"));
    let r = run(&consumer, &["tonpa", "add", &url, "--name", "org/y"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);

    let r = run(&consumer, &["query", "--across", "*"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stdout.contains("org/y::site/dam"), "{}", r.stdout);
    assert!(r.stdout.contains("Org/x::site/dam"), "{}", r.stdout);
    assert!(!r.stdout.contains("Org/y::"), "{}", r.stdout);

    let r = lint_citing(&consumer, "org/y");
    assert!(
        !r.stdout.contains("external-citation") && !r.stderr.contains("external-citation"),
        "stdout: {}\nstderr: {}",
        r.stdout,
        r.stderr
    );
}

// ── a tonpa.toml that does not load stops the graph's readers too (#2003) ─────
//
// `deps::resolved` read a `tonpa.toml` that did not load as one declaring nothing, so
// `query --across` answered without the path dependency, exited 0 and said nothing, while
// `lint` and `tonpa verify` refused the same file on one line.

/// Each reader of the dependency set beside a `tonpa.toml` declaring `producer`, cited from
/// a node of this corpus: answers with the dependency's node while the file loads, stops on
/// one stderr line naming the file when it does not, and answers without it when it is gone.
#[test]
fn a_tonpa_toml_that_does_not_load_stops_every_reader_of_the_dependency_set_on_one_line() {
    let (tmp, consumer) = producer_and_consumer("");
    // Each side declares its class, so `*` names something on both.
    std::fs::write(
        tmp.path().join("producer/.yidam/corpus/concept.ont.yml"),
        "class: concept\nlabel: concept\n",
    )
    .unwrap();
    let corpus = consumer.join(".yidam/corpus");
    let reach = corpus.join("reach");
    std::fs::create_dir_all(&reach).unwrap();
    std::fs::write(corpus.join("reach.ont.yml"), "class: reach\nlabel: reach\n").unwrap();
    std::fs::write(
        reach.join("tailwater.yml"),
        "class: reach\nlabel: Tailwater\ncites:\n  - package: producer\n    \
         node: concept/alpha\n    span: Alpha\n",
    )
    .unwrap();
    common::git::git(&consumer, &["config", "user.name", "t"]);
    common::git::git(&consumer, &["config", "user.email", "t@example.invalid"]);
    for message in ["genesis: consumer", "a second commit"] {
        std::fs::write(consumer.join("notes.txt"), message).unwrap();
        common::git::git(&consumer, &["add", "-A"]);
        common::git::git(&consumer, &["commit", "-q", "--no-gpg-sign", "-m", message]);
    }
    // The last three read `due`'s clocks, which resolve a pin's `repo:` and an ask's pin
    // through the same declarations (#2009). `--strict` is here because it is the exit code
    // that went the wrong way: a clock that could not place a pin was `?`, which is not due.
    let commands: [&[&str]; 11] = [
        &["query", "--across", "*"],
        &["query", "*"],
        &["count", "*"],
        &["pack", "*"],
        &["estimate", "*"],
        &["check-diff", "HEAD~1..HEAD"],
        &["serve", "--mcp"],
        &["lint"],
        &["due"],
        &["due", "--strict"],
        &["cycle"],
    ];
    // Each that only reads answers, and none mentions the file. Run while the file loads,
    // and again once it is gone: no file is nothing declared, not an error.
    let assert_answers = |when: &str| {
        for args in commands {
            let r = run(&consumer, args);
            assert!(
                !r.stderr.contains("tonpa.toml"),
                "{when}, {args:?}: stdout: {}\nstderr: {}",
                r.stdout,
                r.stderr
            );
            if !matches!(args[0], "lint" | "check-diff") {
                assert_eq!(
                    r.code, 0,
                    "{when}, {args:?}: stdout: {}\nstderr: {}",
                    r.stdout, r.stderr
                );
            }
        }
        run(&consumer, &["query", "--across", "*"]).stdout
    };
    let across = assert_answers("loads");
    assert!(across.contains("producer::concept/alpha"), "{across}");

    let path = consumer.join(".yidam/tonpa.toml");
    let declared = std::fs::read_to_string(&path).unwrap();
    for broken in [
        format!("{declared}\n[broken\n"),
        declared.replace("dependencies.producer", "dependencies.\".producer\""),
    ] {
        std::fs::write(&path, &broken).unwrap();
        for args in commands {
            let r = run(&consumer, args);
            assert_eq!(
                r.code, 2,
                "{args:?}: stdout: {}\nstderr: {}",
                r.stdout, r.stderr
            );
            let lines: Vec<&str> = r.stderr.lines().filter(|l| !l.trim().is_empty()).collect();
            assert_eq!(lines.len(), 1, "{args:?}: {}", r.stderr);
            assert!(lines[0].contains("tonpa.toml"), "{args:?}: {}", lines[0]);
        }
    }

    std::fs::remove_file(&path).unwrap();
    let across = assert_answers("missing");
    assert!(!across.contains("producer::"), "{across}");
}

// ── `org/repo` pins its release (#2327) ─────────────────────────────────────────

/// A loopback server answering as GitHub does for `acme/prop`'s release assets: the latest
/// release's `releases/latest/download/bundle.yiz` redirects to its tagged address, and each
/// tagged address serves that release's bytes. A release whose bytes are `None` carries no
/// `bundle.yiz`.
struct FakeGitHub {
    base: String,
    releases: Releases,
    /// The token that reads `acme/prop` once it is private (#3089).
    private: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}

/// What GitHub answers for a private `acme/prop`: 404 at every release address whatever is
/// sent, and the API to a request that carries `want` as a bearer. An asset is served from the
/// API, by the tag in place of GitHub's number.
fn private_answer(
    head: &str,
    path: &str,
    host: &str,
    releases: &[(String, Option<Vec<u8>>)],
    want: &str,
) -> (&'static str, Option<String>, Vec<u8>) {
    let Some(api) = path.strip_prefix("/api/v3/repos/acme/prop/releases/") else {
        return ("404 Not Found", None, Vec::new());
    };
    let head = head.to_ascii_lowercase();
    if !head.contains(&format!("authorization: bearer {want}\r\n")) {
        return ("401 Unauthorized", None, Vec::new());
    }
    let described = |tag: &str, bundle: &Option<Vec<u8>>| {
        let assets = match bundle {
            Some(_) => format!(
                r#"{{"name":"bundle.yiz","url":"{host}/api/v3/repos/acme/prop/releases/assets/{tag}"}}"#
            ),
            None => String::new(),
        };
        format!(r#"{{"tag_name":"{tag}","assets":[{assets}]}}"#).into_bytes()
    };
    let found = if api == "latest" {
        releases.last().map(|(tag, b)| described(tag, b))
    } else if let Some(tag) = api.strip_prefix("tags/") {
        let release = releases.iter().find(|(t, _)| t == tag);
        release.map(|(tag, b)| described(tag, b))
    } else if let Some(tag) = api.strip_prefix("assets/") {
        let octets = head.contains("accept: application/octet-stream\r\n");
        let release = releases.iter().find(|(t, _)| t == tag);
        release.and_then(|(_, b)| b.clone()).filter(|_| octets)
    } else {
        None
    };
    match found {
        Some(body) => ("200 OK", None, body),
        None => ("404 Not Found", None, Vec::new()),
    }
}

/// Each release's tag and its `bundle.yiz`, oldest first.
type Releases = std::sync::Arc<std::sync::Mutex<Vec<(String, Option<Vec<u8>>)>>>;

impl FakeGitHub {
    fn start() -> Self {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let releases: Releases = std::sync::Arc::default();
        let (shared, host) = (std::sync::Arc::clone(&releases), base.clone());
        let private: std::sync::Arc<std::sync::Mutex<Option<String>>> = std::sync::Arc::default();
        let wanted = std::sync::Arc::clone(&private);
        std::thread::spawn(move || {
            for sock in listener.incoming() {
                let Ok(mut sock) = sock else { continue };
                let mut got = Vec::new();
                let mut buf = [0u8; 4096];
                while !String::from_utf8_lossy(&got).contains("\r\n\r\n") {
                    match sock.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => got.extend_from_slice(&buf[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&got).into_owned();
                let path = head.split(' ').nth(1).unwrap_or("").to_string();
                let releases = shared.lock().unwrap().clone();
                let want = wanted.lock().unwrap().clone();
                let (status, location, body) = if let Some(want) = want {
                    private_answer(&head, &path, &host, &releases, &want)
                } else if path == "/acme/prop/releases/latest/download/bundle.yiz" {
                    match releases.last() {
                        Some((tag, _)) => (
                            "302 Found",
                            Some(format!(
                                "{host}/acme/prop/releases/download/{tag}/bundle.yiz"
                            )),
                            Vec::new(),
                        ),
                        None => ("404 Not Found", None, Vec::new()),
                    }
                } else {
                    let served = path
                        .strip_prefix("/acme/prop/releases/download/")
                        .and_then(|r| r.strip_suffix("/bundle.yiz"))
                        .and_then(|tag| releases.iter().find(|(t, _)| t == tag))
                        .and_then(|(_, bytes)| bytes.clone());
                    match served {
                        Some(bytes) => ("200 OK", None, bytes),
                        None => ("404 Not Found", None, Vec::new()),
                    }
                };
                let location = location.map_or(String::new(), |l| format!("location: {l}\r\n"));
                let answer = format!(
                    "HTTP/1.1 {status}\r\n{location}content-length: {}\r\n\
                     connection: close\r\n\r\n",
                    body.len()
                );
                let mut answer = answer.into_bytes();
                answer.extend_from_slice(&body);
                let _ = sock.write_all(&answer);
            }
        });
        Self {
            base,
            releases,
            private,
        }
    }

    /// Make `acme/prop` private, readable with `token`.
    fn make_private(&self, token: &str) {
        *self.private.lock().unwrap() = Some(token.to_string());
    }

    /// [`Self::run`] with `token` in `YIDAM_TONPA_TOKEN`.
    fn run_with_token(&self, dir: &Path, args: &[&str], token: &str) -> common::Run {
        common::Run::of(
            common::yidam()
                .current_dir(dir)
                .args(args)
                .env("YIDAM_GITHUB_URL", &self.base)
                .env("YIDAM_TONPA_TOKEN", token),
        )
    }

    /// Publish `tag` as the latest release.
    fn release(&self, tag: &str, bundle: Option<Vec<u8>>) {
        self.releases
            .lock()
            .unwrap()
            .push((tag.to_string(), bundle));
    }

    /// `yidam` in `dir`, resolving `org/repo` against this server.
    fn run(&self, dir: &Path, args: &[&str]) -> common::Run {
        common::Run::of(
            common::yidam()
                .current_dir(dir)
                .args(args)
                .env("YIDAM_GITHUB_URL", &self.base),
        )
    }
}

/// A producer's bundle with `extra` nodes beyond its first, as `yidam bundle` writes it.
fn release_bundle(dir: &Path, extra: usize) -> Vec<u8> {
    let corpus = dir.join(".yidam/corpus");
    std::fs::create_dir_all(corpus.join("gage")).unwrap();
    std::fs::write(corpus.join("gage.ont.yml"), "class: gage\nlabel: gage\n").unwrap();
    for i in 0..=extra {
        std::fs::write(
            corpus.join(format!("gage/g{i}.yml")),
            format!("class: gage\nlabel: Gage {i}\n"),
        )
        .unwrap();
    }
    let r = run(dir, &["bundle"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    std::fs::read(dir.join(".yidam/bundle.yiz")).unwrap()
}

/// A producer with release `v1` published and a consumer beside it.
fn github_release_v1() -> (tempfile::TempDir, FakeGitHub, std::path::PathBuf, Vec<u8>) {
    let tmp = tempfile::tempdir().unwrap();
    let gh = FakeGitHub::start();
    let v1 = release_bundle(&tmp.path().join("producer"), 0);
    gh.release("v1", Some(v1.clone()));
    let consumer = tmp.path().join("consumer");
    std::fs::create_dir_all(consumer.join(".yidam/corpus")).unwrap();
    common::git::git(&consumer, &["init", "-q"]);
    (tmp, gh, consumer, v1)
}

/// The producer's second release: one node more than the first.
fn release_v2(tmp: &tempfile::TempDir, gh: &FakeGitHub) -> Vec<u8> {
    let v2 = release_bundle(&tmp.path().join("producer"), 1);
    gh.release("v2", Some(v2.clone()));
    v2
}

fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn tonpa_toml(consumer: &Path) -> String {
    std::fs::read_to_string(consumer.join(".yidam/tonpa.toml")).unwrap()
}

/// A private repository answers 404 at its release addresses whatever is sent. With a token,
/// `add` reads the latest tag and the bundle through the API, and locks the same tagged
/// address a public one would; `install` restores it the same way. Without one, each says
/// which variable to set, and nothing prints the token (#3089).
#[test]
fn a_private_org_repo_is_added_and_installed_with_a_token() {
    let (_tmp, gh, consumer, v1) = github_release_v1();
    gh.make_private("s3cret");

    let r = gh.run(&consumer, &["tonpa", "add", "acme/prop"]);
    assert_ne!(r.code, 0, "{}", r.stdout);
    assert!(r.stderr.contains("YIDAM_TONPA_TOKEN"), "{}", r.stderr);
    assert!(!consumer.join(".yidam/tonpa.toml").exists());

    let r = gh.run_with_token(&consumer, &["tonpa", "add", "acme/prop"], "wrong");
    assert_ne!(r.code, 0, "{}", r.stdout);
    assert!(r.stderr.contains("a token was sent"), "{}", r.stderr);

    let r = gh.run_with_token(&consumer, &["tonpa", "add", "acme/prop"], "s3cret");
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(tonpa_toml(&consumer).contains("tag = \"v1\""));
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    assert!(
        lock.contains(&format!(
            "url = \"{}/acme/prop/releases/download/v1/bundle.yiz\"",
            gh.base
        )),
        "{lock}"
    );
    assert!(lock.contains(&sha256(&v1)), "{lock}");
    assert!(!format!("{}{}{lock}", r.stdout, r.stderr).contains("s3cret"));

    // A fresh clone: the declaration and the lock, and no copy.
    std::fs::remove_dir_all(consumer.join(".yidam/tonpa/prop")).unwrap();
    let r = gh.run(&consumer, &["tonpa", "install"]);
    assert_ne!(r.code, 0, "{}", r.stdout);
    assert!(r.stderr.contains("YIDAM_TONPA_TOKEN"), "{}", r.stderr);
    let r = gh.run_with_token(&consumer, &["tonpa", "install"], "s3cret");
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert_eq!(gh.run(&consumer, &["tonpa", "verify"]).code, 0);
    assert_eq!(std::fs::read_to_string(consumer.join(LOCK)).unwrap(), lock);
}

/// `add org/repo` declares the latest release's tag and locks its address, so a fresh clone
/// installs after the producer has released again (#2327).
#[test]
fn a_dependency_added_as_org_repo_installs_in_a_fresh_clone_after_the_next_release() {
    let (tmp, gh, consumer, v1) = github_release_v1();

    let r = gh.run(&consumer, &["tonpa", "add", "acme/prop"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stdout.contains("Adding prop at v1\n"), "{}", r.stdout);
    let toml = tonpa_toml(&consumer);
    assert!(toml.contains("github = \"acme/prop\""), "{toml}");
    assert!(toml.contains("tag = \"v1\""), "{toml}");
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    assert!(
        lock.contains(&format!(
            "url = \"{}/acme/prop/releases/download/v1/bundle.yiz\"",
            gh.base
        )),
        "{lock}"
    );
    assert!(lock.contains(&sha256(&v1)), "{lock}");

    release_v2(&tmp, &gh);
    std::fs::remove_dir_all(consumer.join(".yidam/tonpa/prop")).unwrap();
    let r = gh.run(&consumer, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert_eq!(std::fs::read_to_string(consumer.join(LOCK)).unwrap(), lock);
}

/// `update` moves a `github` dependency to the latest release, in the declaration and the lock
/// together, and says so; run again, it says it is already there.
#[test]
fn update_moves_a_github_dependency_to_the_latest_release() {
    let (tmp, gh, consumer, _) = github_release_v1();
    let r = gh.run(&consumer, &["tonpa", "add", "acme/prop"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    let v2 = release_v2(&tmp, &gh);

    let r = gh.run(&consumer, &["tonpa", "update", "prop"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stdout.contains("\n  prop: v1 → v2\n"), "{}", r.stdout);
    assert!(tonpa_toml(&consumer).contains("tag = \"v2\""));
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    assert!(
        lock.contains("/acme/prop/releases/download/v2/bundle.yiz\""),
        "{lock}"
    );
    assert!(lock.contains(&sha256(&v2)), "{lock}");

    let r = gh.run(&consumer, &["tonpa", "update", "prop"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains("\n  prop is already at v2\n"),
        "{}",
        r.stdout
    );
}

/// A tag written by hand does not hold the dependency: `update` moves it (#2327).
#[test]
fn update_moves_a_dependency_added_at_a_tag() {
    let (tmp, gh, consumer, _) = github_release_v1();
    let r = gh.run(&consumer, &["tonpa", "add", "acme/prop@v1"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        consumer.join(".yidam/tonpa/prop").is_dir(),
        "named for the repository, not the tag"
    );
    release_v2(&tmp, &gh);

    let r = gh.run(&consumer, &["tonpa", "update"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(r.stdout.contains("\n  prop: v1 → v2\n"), "{}", r.stdout);
    assert!(tonpa_toml(&consumer).contains("tag = \"v2\""));
}

/// The redirect names the latest release whatever it carries; one without a `bundle.yiz` is
/// said as that, with the way to pin another.
#[test]
fn a_latest_release_without_a_bundle_is_named() {
    let (_tmp, gh, consumer, _) = github_release_v1();
    gh.release("docs-only", None);

    let r = gh.run(&consumer, &["tonpa", "add", "acme/prop"]);
    assert_ne!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        r.stderr
            .contains("acme/prop's latest release, docs-only, has no bundle.yiz"),
        "{}",
        r.stderr
    );
    assert!(r.stderr.contains("`acme/prop@<tag>`"), "{}", r.stderr);
    assert!(!consumer.join(".yidam/tonpa.toml").exists());
}

/// A declaration and lock written before #2327 name `releases/latest`. `status` says so, and
/// `update` writes the tag even though the bytes have not moved.
#[test]
fn a_lock_at_releases_latest_is_named_by_status_and_pinned_by_update() {
    let (_tmp, gh, consumer, v1) = github_release_v1();
    let r = gh.run(&consumer, &["tonpa", "add", "acme/prop"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    // As an older `add` wrote them.
    let toml = tonpa_toml(&consumer).replace("tag = \"v1\"\n", "");
    std::fs::write(consumer.join(".yidam/tonpa.toml"), &toml).unwrap();
    let lock = std::fs::read_to_string(consumer.join(LOCK))
        .unwrap()
        .replace("releases/download/v1/", "releases/latest/download/");
    std::fs::write(consumer.join(LOCK), &lock).unwrap();

    let r = gh.run(&consumer, &["tonpa", "status"]);
    assert!(
        r.stdout
            .contains("[moving]         prop  — locked at the releases/latest address"),
        "{}",
        r.stdout
    );

    let r = gh.run(&consumer, &["tonpa", "update", "prop"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains("\n  prop: releases/latest → v1\n"),
        "{}",
        r.stdout
    );
    assert!(tonpa_toml(&consumer).contains("tag = \"v1\""));
    let lock = std::fs::read_to_string(consumer.join(LOCK)).unwrap();
    assert!(
        lock.contains("/releases/download/v1/bundle.yiz\""),
        "{lock}"
    );
    assert!(lock.contains(&sha256(&v1)), "{lock}");

    let r = gh.run(&consumer, &["tonpa", "status"]);
    assert!(r.stdout.contains("[ok]             prop"), "{}", r.stdout);
}

// ── dot-named files in a role ─────────────────────────────────────────────────

/// A role's files that a bundle packs, and those beside them whose names start with a dot.
const PACKED: [&str; 2] = ["critic/fixtures/one.toml", "critic/role.toml"];
const DOT_NAMED: [&str; 4] = [
    "critic/.DS_Store",
    "critic/.hidden/x",
    "critic/.role.toml.swp",
    "critic/fixtures/.cache/y",
];

fn write_roles(roles: &Path, files: &[&str]) {
    for rel in files {
        let at = roles.join(rel);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, "# x\n").unwrap();
    }
}

/// Every file of every role below `roles`, sorted.
fn role_files(roles: &Path) -> Vec<String> {
    let mut found: Vec<String> = yidam::deps::tree_entries(roles)
        .unwrap()
        .into_iter()
        .map(|(rel, _)| rel)
        .collect();
    found.sort();
    found
}

/// A bundle holds a role's files but the dot-named ones, by each command that writes one. Those
/// it leaves out are no reason to call it uncommitted, and it installs and verifies.
#[test]
fn a_bundle_of_a_role_with_dot_named_files_holds_the_others() {
    let (_tmp, consumer, producer, _) = pinned_fixture();
    let roles = producer.join(".yidam/roles");
    write_roles(&roles, &PACKED);
    std::fs::write(producer.join(".gitignore"), "bundle.yiz\nsite/\n").unwrap();
    common::git::git(&producer, &["add", "-A"]);
    common::git::git_at(
        &producer,
        &["commit", "-q", "--no-gpg-sign", "-m", "add a role"],
        common::git::FIXTURE_DATE,
    );
    write_roles(&roles, &DOT_NAMED);

    let site = producer.join("site");
    let web = ["export", "--format", "web", "--out", site.to_str().unwrap()];
    for (args, at) in [
        (&["bundle"][..], producer.join(".yidam/bundle.yiz")),
        (
            &["export", "--format", "bundle"],
            producer.join(".yidam/bundle.yiz"),
        ),
        (&web, site.join("bundle.yiz")),
    ] {
        let _ = std::fs::remove_file(&at);
        let r = run(&producer, args);
        r.ok();
        assert!(!r.stderr.contains("uncommitted"), "{args:?}: {}", r.stderr);
        let into = tempfile::tempdir().unwrap();
        let copy = into.path().join("b");
        yidam::deps::extract_bundle(&std::fs::read(&at).unwrap(), &copy).unwrap();
        assert_eq!(role_files(&copy.join("roles")), PACKED, "{args:?}");
        assert!(!yidam::deps::read_manifest(&copy).unwrap().uncommitted);
    }

    let url = serve_bundle(std::fs::read(producer.join(".yidam/bundle.yiz")).unwrap());
    run(&consumer, &["tonpa", "add", &url, "--name", "up"]).ok();
    let copy = consumer.join(".yidam/tonpa/up/roles");
    assert_eq!(role_files(&copy), PACKED);
    run(&consumer, &["tonpa", "verify"]).ok();
}

/// A bundle built before dot-named files were left out holds them still. Its installed copy is
/// held to that archive, so it verifies with them, and installs, updates and is removed whole.
#[test]
fn a_bundle_that_holds_dot_named_role_files_still_installs() {
    let tmp = tempfile::tempdir().unwrap();
    let built = tmp.path().join("built/.yidam/tonpa/up");
    let mut held = [&PACKED[..], &DOT_NAMED[..]].concat();
    held.sort_unstable();
    write_roles(&built.join("roles"), &held);
    std::fs::create_dir_all(built.join("corpus/site")).unwrap();
    std::fs::write(built.join("corpus/site/dam.yml"), "class: site\n").unwrap();
    common::lock_bundle(&tmp.path().join("built"), "up", "abc1234");
    let url = serve_bundle(std::fs::read(built.join("bundle.yiz")).unwrap());

    let consumer = tmp.path().join("consumer");
    std::fs::create_dir_all(consumer.join(".yidam/corpus")).unwrap();
    common::git::git(&consumer, &["init", "-q"]);
    let copy = consumer.join(".yidam/tonpa/up");
    run(&consumer, &["tonpa", "add", &url, "--name", "up"]).ok();
    let whole = |after: &str| {
        assert_eq!(role_files(&copy.join("roles")), held, "{after}");
        run(&consumer, &["tonpa", "verify"]).ok();
    };
    whole("add");
    run(&consumer, &["tonpa", "install"]).ok();
    whole("install over the copy");
    // One of them is part of the copy: without it the copy is not the one that is locked.
    std::fs::remove_file(copy.join("roles/critic/.DS_Store")).unwrap();
    run(&consumer, &["tonpa", "verify"]).failed();
    run(&consumer, &["tonpa", "install"]).ok();
    whole("install over a changed copy");
    run(&consumer, &["tonpa", "update", "up"]).ok();
    whole("update");
    run(&consumer, &["tonpa", "remove", "up"]).ok();
    assert!(!copy.exists());
}

/// A pin carries a role as its commit has it, dot-named files included: `tonpa.lock` hashes those
/// files, so leaving one out would refuse a lock that is already written.
#[test]
fn a_pinned_role_keeps_the_dot_named_files_of_its_commit() {
    let (_tmp, consumer, producer, _) = pinned_fixture();
    let roles = producer.join(".yidam/roles");
    write_roles(&roles, &PACKED);
    write_roles(&roles, &["critic/fixtures/.gitkeep"]);
    common::git::git(&producer, &["add", "-A"]);
    common::git::git_at(
        &producer,
        &["commit", "-q", "--no-gpg-sign", "-m", "add a role"],
        common::git::FIXTURE_DATE,
    );
    run(&consumer, &["tonpa", "add", "../producer@HEAD"]).ok();
    assert_eq!(
        role_files(&consumer.join(".yidam/tonpa/producer/roles")),
        [
            "critic/fixtures/.gitkeep",
            "critic/fixtures/one.toml",
            "critic/role.toml"
        ]
    );
    run(&consumer, &["tonpa", "verify"]).ok();
}
