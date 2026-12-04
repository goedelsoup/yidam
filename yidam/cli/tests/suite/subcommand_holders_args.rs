//! The arguments of `model`, `phase`, `cluster`, `tonpa`, `vault`, `policy`, `import`,
//! `source`, `derive` and `kuten` reach the subcommand through the binary.
//!
//! Each of the ten holds its `--root` (where it takes one) and its subcommand in a
//! `clap::Args` struct (#1629), and `run(self)` hands both on. A parser test holds that a flag
//! lands in its field; it cannot see `run` drop the root, answer with the wrong subcommand, or
//! put a constant where a subcommand's value was. These tests read each of the three back out
//! of what the command prints or writes:
//!
//! - **the root**: pointed at a staged repository from a directory that holds none, the
//!   command answers about the staged one; pointed at a directory that holds no repository,
//!   the refusal names that directory. A dropped `--root` fails one of the two.
//! - **the subcommand**: two subcommands of one holder answer differently, so a `run` that
//!   dispatched one in place of the other fails.
//! - **a value**: a positional or a flag is read back under two values.
//!
//! `phase` and `cluster` take no `--root`; they work on the directory they are run in, and are
//! run in the staged repository. `model` and `derive` and `import` have one subcommand each.
//!
//! Nothing here reaches a network. `model fetch` is only ever given a model name that is not
//! in the binary's list, which is refused before a cache is read or a model loaded; a build
//! without `vector-read` refuses it for want of the feature, before it reads the name. `cluster`
//! runs only `workflow` and `network-policy`, which print manifests, and `status` with
//! `--workflows`. `vault` names no store. `source` runs `check` and `list`, which fetch
//! nothing. `tonpa` removes a dependency declared by a local path that was never installed.

use crate::common;

use std::path::Path;

use common::{repo_root, Run};
use serde_json::{json, Value};

/// `examples/streamflow` as its own repository, committed once.
fn staged() -> tempfile::TempDir {
    common::stage(
        &repo_root().join("examples/streamflow"),
        "genesis: streamflow",
    )
}

/// Run the binary from a directory that holds no repository.
fn elsewhere(args: &[&str]) -> Run {
    let dir = tempfile::tempdir().unwrap();
    common::run(dir.path(), args)
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// `command --root <root> rest…`, run from a directory that holds no repository.
fn at(command: &str, root: &Path, rest: &[&str]) -> Run {
    let mut argv = vec![command, "--root", path(root)];
    argv.extend_from_slice(rest);
    elsewhere(&argv)
}

/// `at` against a directory that holds nothing: the refusal names that directory.
#[track_caller]
fn refuses_naming_the_root(command: &str, rest: &[&str]) {
    let nowhere = tempfile::tempdir().unwrap();
    let r = at(command, nowhere.path(), rest);
    r.failed();
    assert!(r.stderr.contains(path(nowhere.path())), "{r:?}");
}

// ── model ─────────────────────────────────────────────────────────────────────

/// The model named is the one looked up, in the staged root's configuration. A name the binary
/// does not list is refused by name before any cache is read, so nothing is downloaded.
#[test]
#[cfg(feature = "vector-read")]
fn model_fetch_looks_up_the_model_it_is_given_in_the_staged_root() {
    let s = staged();
    for name in ["no-such/model", "other/unlisted"] {
        let r = at("model", s.path(), &["fetch", "--model", name]);
        r.failed();
        assert!(
            r.stderr.contains(&format!("unknown model \"{name}\"")),
            "{r:?}"
        );
    }
    refuses_naming_the_root("model", &["fetch", "--model", "no-such/model"]);
}

/// What the build without `vector-read` holds of the same command: `fetch` resolves the root
/// and then refuses for want of the feature, quoting the root it was given. It never reads the
/// model name, so the name is **not held here**; the test above holds it in the build that
/// reads it. An empty root is refused before the feature is asked about, and that order is what
/// the last assertion holds. The path printed is the path passed, with no canonicalizing in
/// between, so the two compare as they are.
#[test]
#[cfg(not(feature = "vector-read"))]
fn model_fetch_without_vector_read_refuses_for_the_feature_and_names_the_staged_root() {
    let s = staged();
    let r = at("model", s.path(), &["fetch", "--model", "no-such/model"]);
    r.failed();
    assert!(
        r.stderr.contains("needs the `vector-read` feature"),
        "{r:?}"
    );
    assert!(r.stderr.contains(path(s.path())), "{r:?}");
    let nowhere = tempfile::tempdir().unwrap();
    let r = at(
        "model",
        nowhere.path(),
        &["fetch", "--model", "no-such/model"],
    );
    r.failed();
    assert!(r.stderr.contains(path(nowhere.path())), "{r:?}");
    assert!(!r.stderr.contains("vector-read"), "{r:?}");
}

// ── phase ─────────────────────────────────────────────────────────────────────

/// `start` opens the branch it is named for; `settle`, on the baseline, opens nothing.
#[test]
fn phase_start_opens_the_phase_it_is_named_and_settle_does_not() {
    let s = staged();
    let branches = || common::git::out(s.path(), &["branch", "--list", "phase/*"]);
    for name in ["first-axis", "second-axis"] {
        let r = common::run(
            s.path(),
            &[
                "phase",
                "start",
                name,
                "--type",
                "Investigation",
                "--format",
                "json",
            ],
        );
        r.ok();
        let v = r.json();
        assert_eq!(v["phase"], json!(name), "{v}");
        assert_eq!(v["branch"], json!(format!("phase/{name}")), "{v}");
        assert_eq!(v["type"], json!("Investigation"), "{v}");
    }
    let before = branches();
    assert!(before.contains("phase/first-axis"), "{before}");
    assert!(before.contains("phase/second-axis"), "{before}");

    let r = common::run(s.path(), &["phase", "settle", "--format", "json"]);
    r.failed();
    assert_eq!(branches(), before);
}

// ── cluster ───────────────────────────────────────────────────────────────────

const REMOTE: &str = "git@example.com:corpus.git";
const VAULT_URL: &str = "file:///var/yidam/vault";

fn manifests(text: &str) -> Vec<serde_yaml::Value> {
    serde_yaml::Deserializer::from_str(text)
        .map(|d| serde::Deserialize::deserialize(d).unwrap())
        .collect()
}

fn kinds(text: &str) -> Vec<String> {
    manifests(text)
        .iter()
        .filter_map(|m| m["kind"].as_str().map(str::to_string))
        .collect()
}

/// `workflow` prints a Workflow on the image it is given; `network-policy` prints
/// NetworkPolicies.
#[test]
fn cluster_workflow_and_network_policy_print_different_manifests() {
    let s = staged();
    for image in ["ghcr.io/example/one:a", "ghcr.io/example/two:b"] {
        let r = common::run(
            s.path(),
            &[
                "cluster",
                "workflow",
                "--remote",
                REMOTE,
                "--image",
                image,
                "--vault-url",
                VAULT_URL,
            ],
        );
        r.ok();
        assert_eq!(kinds(&r.stdout), ["Workflow"], "{r:?}");
        assert!(r.stdout.contains(image), "{r:?}");
    }

    let r = common::run(
        s.path(),
        &[
            "cluster",
            "network-policy",
            "--vault-url",
            VAULT_URL,
            "--executor",
            "10.0.0.1/32",
            "--remote-cidr",
            "10.0.0.2/32",
        ],
    );
    r.ok();
    let k = kinds(&r.stdout);
    assert!(!k.is_empty(), "{r:?}");
    assert!(k.iter().all(|k| k == "NetworkPolicy"), "{k:?}");
}

/// #1255: `--flavour cilium` prints CiliumNetworkPolicies naming the host of the remote it is
/// given, and needs no CIDR. It refuses the flags and the absence that would make it guess.
#[test]
fn cluster_network_policy_names_the_host_of_the_remote_it_is_given() {
    let s = staged();
    let cilium = |more: &[&str]| {
        let base = ["cluster", "network-policy", "--vault-url", VAULT_URL];
        common::run(s.path(), &[&base[..], more].concat())
    };
    for (remote, host) in [
        (REMOTE, "example.com"),
        ("https://git.example.org/c.git", "git.example.org"),
    ] {
        let r = cilium(&["--flavour", "cilium", "--remote", remote]);
        r.ok();
        let k = kinds(&r.stdout);
        assert_eq!(k.len(), 4, "{r:?}");
        assert!(k.iter().all(|k| k == "CiliumNetworkPolicy"), "{k:?}");
        let names: Vec<String> = manifests(&r.stdout)
            .iter()
            .flat_map(|m| {
                m["spec"]["egress"]
                    .as_sequence()
                    .cloned()
                    .unwrap_or_default()
            })
            .flat_map(|rule| rule["toFQDNs"].as_sequence().cloned().unwrap_or_default())
            .filter_map(|n| n["matchName"].as_str().map(str::to_string))
            .collect();
        assert_eq!(names, [host], "{r:?}");
    }

    // A CIDR for a place Cilium names without one is refused, not dropped.
    for flag in ["--executor", "--vault-cidr", "--sts-cidr"] {
        let r = cilium(&[
            "--flavour",
            "cilium",
            "--remote",
            REMOTE,
            flag,
            "10.0.0.1/32",
        ]);
        assert!(!r.success(), "{flag} was accepted: {r:?}");
        assert!(
            r.stderr.contains(flag) && r.stderr.contains("Drop the flag"),
            "{r:?}"
        );
    }
    // No remote, no host to name.
    let r = cilium(&["--flavour", "cilium"]);
    assert!(
        !r.success() && r.stderr.contains("[cluster] remote"),
        "{r:?}"
    );
    // The plain form matches addresses, so a url is no use to it.
    let r = cilium(&["--executor", "10.0.0.1/32", "--remote", REMOTE]);
    assert!(!r.success() && r.stderr.contains("--remote-cidr"), "{r:?}");
}

/// `status` reads the workflows file it is given and the refs of the remote it is given,
/// which here is the staged repository itself.
#[test]
fn cluster_status_reads_the_workflows_and_remote_it_is_given() {
    let s = staged();
    let files = tempfile::tempdir().unwrap();
    let empty = files.path().join("none.json");
    std::fs::write(&empty, r#"{"items":[]}"#).unwrap();
    let r = common::run(
        s.path(),
        &[
            "cluster",
            "status",
            "--workflows",
            path(&empty),
            "--remote",
            path(s.path()),
            "--format",
            "json",
        ],
    );
    r.ok();
    let v = r.json();
    assert_eq!(v["runs"], json!([]), "{v}");
    assert_eq!(v["refs"]["remote"], json!(path(s.path())), "{v}");
    let tip = common::git::out(s.path(), &["rev-parse", "HEAD"]);
    assert_eq!(v["refs"]["tip"], json!(tip.trim()), "{v}");

    let missing = files.path().join("missing.json");
    let r = common::run(
        s.path(),
        &["cluster", "status", "--workflows", path(&missing)],
    );
    r.failed();
    assert!(r.stderr.contains(path(&missing)), "{r:?}");
}

// ── tonpa ─────────────────────────────────────────────────────────────────────

/// The dependency named is the one removed, from the staged root's `tonpa.toml`.
#[test]
fn tonpa_remove_removes_the_dependency_it_is_named_in_the_staged_root() {
    let s = staged();
    let config = s.path().join(".yidam/tonpa.toml");
    std::fs::write(
        &config,
        "[dependencies.dep-a]\npath = \"../dep-a\"\n\n[dependencies.dep-b]\npath = \"../dep-b\"\n",
    )
    .unwrap();

    let r = at("tonpa", s.path(), &["remove", "dep-a"]);
    r.ok();
    assert!(r.stdout.contains("Removed dependency 'dep-a'"), "{r:?}");
    let after = std::fs::read_to_string(&config).unwrap();
    assert!(!after.contains("dep-a"), "{after}");
    assert!(after.contains("dep-b"), "{after}");

    let r = at("tonpa", s.path(), &["remove", "dep-c"]);
    r.failed();
    assert!(
        r.stderr.contains("no declared dependency named 'dep-c'"),
        "{r:?}"
    );

    refuses_naming_the_root("tonpa", &["list"]);
}

/// `list` reads the lock; `status` reads the declarations.
#[test]
fn tonpa_list_and_status_answer_differently() {
    let s = staged();
    std::fs::write(
        s.path().join(".yidam/tonpa.toml"),
        "[dependencies.dep-b]\npath = \"../dep-b\"\n",
    )
    .unwrap();
    let list = at("tonpa", s.path(), &["list"]);
    list.ok();
    assert_eq!(list.stdout, "No installed packages.\n", "{list:?}");
    let status = at("tonpa", s.path(), &["status"]);
    status.ok();
    assert!(status.stdout.contains("dep-b"), "{status:?}");
}

// ── vault ─────────────────────────────────────────────────────────────────────

/// `list` and `status` answer about the staged root, and differently; `path` is asked about
/// the hash it is given.
#[test]
fn vault_answers_about_the_staged_root_and_the_hash_it_is_given() {
    let s = staged();
    let list = at("vault", s.path(), &["list"]);
    list.ok();
    let status = at("vault", s.path(), &["status"]);
    status.ok();
    assert_ne!(list.stdout, status.stdout);
    refuses_naming_the_root("vault", &["list"]);
    refuses_naming_the_root("vault", &["status"]);

    for hash in ["0".repeat(64), "1".repeat(64)] {
        let r = at("vault", s.path(), &["path", &hash]);
        r.failed();
        assert!(
            r.stderr
                .contains(&format!("{hash} is not in the local cache")),
            "{r:?}"
        );
    }
}

// ── policy ────────────────────────────────────────────────────────────────────

/// A `--root` naming no repository is refused, where the inferred root falls back to the
/// compiled-in rules; `gate` is asked the decision it is given.
#[test]
fn policy_answers_from_the_root_and_the_decision_it_is_given() {
    elsewhere(&["policy", "check"]).ok();
    refuses_naming_the_root("policy", &["check"]);

    let s = staged();
    for decision in ["no/such", "other/unknown"] {
        let r = at("policy", s.path(), &["gate", decision]);
        r.failed();
        assert!(
            r.stderr.contains(&format!(
                "`{decision}` is not a decision this binary asks about"
            )),
            "{r:?}"
        );
    }
}

/// `check` compiles the rules; `test` runs the tests among them. The two reports differ.
#[test]
fn policy_check_and_test_answer_differently() {
    let s = staged();
    let check = at("policy", s.path(), &["check", "--format", "json"]);
    check.ok();
    let test = at("policy", s.path(), &["test", "--format", "json"]);
    test.ok();
    assert_ne!(check.json(), test.json());
}

// ── import ────────────────────────────────────────────────────────────────────

/// The folder named is the one read and the class named is the one checked, in the staged
/// root; `--dry-run` writes no branch.
#[test]
fn import_notes_drafts_the_folder_and_class_it_is_given() {
    let s = staged();
    let notes = tempfile::tempdir().unwrap();
    std::fs::write(notes.path().join("first-note.md"), "A note.\n").unwrap();

    let r = at(
        "import",
        s.path(),
        &[
            "notes",
            path(notes.path()),
            "--class",
            "concept",
            "--dry-run",
            "--format",
            "json",
        ],
    );
    r.ok();
    assert!(r.stdout.contains("first-note"), "{r:?}");
    assert!(r.stdout.contains("concept"), "{r:?}");
    let branches = common::git::out(s.path(), &["branch", "--list", "propose/*"]);
    assert_eq!(branches.trim(), "", "{branches}");

    let r = at(
        "import",
        s.path(),
        &[
            "notes",
            path(notes.path()),
            "--class",
            "nosuchclass",
            "--dry-run",
        ],
    );
    r.failed();
    assert!(r.stderr.contains("nosuchclass"), "{r:?}");

    refuses_naming_the_root(
        "import",
        &[
            "notes",
            path(notes.path()),
            "--class",
            "concept",
            "--dry-run",
        ],
    );
}

// ── source ────────────────────────────────────────────────────────────────────

/// `check` and `list` answer about the staged root, and differently.
#[test]
fn source_check_and_list_answer_differently_about_the_staged_root() {
    let s = staged();
    let check = at("source", s.path(), &["check", "--format", "json"]);
    check.ok();
    let list = at("source", s.path(), &["list", "--format", "json"]);
    list.ok();
    assert_ne!(check.json(), list.json());
    refuses_naming_the_root("source", &["check"]);
    refuses_naming_the_root("source", &["list"]);
}

// ── derive ────────────────────────────────────────────────────────────────────

/// `check` answers about the staged root, as a report with `--format json` and as prose
/// without it.
#[test]
fn derive_check_answers_about_the_staged_root_in_the_format_it_is_given() {
    let s = staged();
    let json = at("derive", s.path(), &["check", "--format", "json"]);
    json.ok();
    let _: Value = json.json();
    let text = at("derive", s.path(), &["check"]);
    text.ok();
    assert!(
        serde_json::from_str::<Value>(&text.stdout).is_err(),
        "{text:?}"
    );
    refuses_naming_the_root("derive", &["check"]);
}

// ── kuten ─────────────────────────────────────────────────────────────────────

/// With no subcommand `kuten` prints the `AGENTS.md` block; `check` prints the report; `adopt`
/// is asked about the profile it is named.
#[test]
fn kuten_answers_with_the_subcommand_it_is_given_or_none() {
    let s = staged();
    let block = at("kuten", s.path(), &[]);
    block.ok();
    let check = at("kuten", s.path(), &["check", "--format", "json"]);
    check.ok();
    let v = check.json();
    assert_eq!(v["kuten"]["held"], json!(false), "{v}");
    assert!(
        serde_json::from_str::<Value>(&block.stdout).is_err(),
        "{block:?}"
    );

    // One profile vendored, so `adopt` gets as far as looking up the one it is named.
    let vendored = s.path().join(".yidam/.vendor/prelude/kuten/inquiry");
    std::fs::create_dir_all(&vendored).unwrap();
    std::fs::write(vendored.join("kuten.yml"), "").unwrap();
    for name in ["no-such-profile", "other-profile"] {
        let r = at("kuten", s.path(), &["adopt", name]);
        r.failed();
        assert!(
            r.stderr
                .contains(&format!("no profile named `{name}` is vendored here")),
            "{r:?}"
        );
    }

    refuses_naming_the_root("kuten", &[]);
    refuses_naming_the_root("kuten", &["check"]);
}
