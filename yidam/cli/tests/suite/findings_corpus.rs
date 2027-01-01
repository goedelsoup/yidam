//! Every lint check in the registry has a positive case, or a reason it has none (#2142).
//!
//! `tests/fixtures/findings-corpus/` holds five small repositories, each broken on purpose:
//! `structure`, `declarations`, `citations`, `catalog` and `deliberation`. Each is staged in a
//! temporary directory as a git repository, `lint --warn --commits` runs over it, and every
//! finding is recorded in `tests/goldens/findings-corpus.json`, keyed by check id. Each
//! corpus's `README.md` says which file is there for which check.
//!
//! **What is fixed is which checks fire, on which node, in which corpus, at which severity.**
//! A `detail` is free to change (`catalog-expired` counts days to today, and some name a
//! sha), so the golden drops it, as `conformance_cases` does. A node that names a staged
//! commit by its hash has the hash replaced by that commit's subject, because the hash of a
//! commit made from the fixture moves whenever any file in the corpus does.
//!
//! **The roster is the product's, not a list kept here.** The ids that exist are
//! `checks.json`, which is written from the registry and held to it by
//! `every_rationale_matches_the_registry_golden`. A check with neither a finding in the
//! golden nor an entry in [`EXEMPT`] fails [`every_check_has_a_finding_or_a_reason`].
//!
//! `UPDATE_GOLDENS=1` rewrites the golden.
//!
//! ## Staging
//!
//! Commits are made by `Findings <findings@yidam.test>` at [`common::git::FIXTURE_DATE`]:
//!
//! 1. The corpus, less `subjects.txt`, `branches.txt` and `later/`, and less every file that
//!    holds `@BASE@` or `@BASE7@`: `establish: the findings corpus`.
//! 2. If any file was held back, it is written with `@BASE@` replaced by the full hash of the
//!    first commit and `@BASE7@` by its first seven digits: `establish: the pinned reads`.
//! 3. If there is a `later/`, its tree is laid over the root with the same replacement:
//!    `establish: the later reads`.
//! 4. Each line of `subjects.txt` is an empty commit, with a literal `\n` read as a newline so
//!    a line can carry a message body.
//! 5. Each line of `branches.txt` is `<branch> <subject>`: the branch is created at the newest
//!    commit with exactly that subject, or at `HEAD` when the subject is `HEAD`.
//!
//! A corpus with a `vault-cache/` is linted with `YIDAM_CACHE_DIR` pointing at it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::common;
use crate::common::git::{git_at, out, FIXTURE_DATE};

const NAME: &str = "Findings";
const EMAIL: &str = "findings@yidam.test";

/// Not staged as files of the repository: they say how to stage it.
const RECIPE: &[&str] = &["subjects.txt", "branches.txt", "later"];

/// Checks this build may or may not report, depending on a feature: present with
/// `calculators-gluon`, absent without it. They are left out of the golden so that one
/// golden holds for every build, and are exempt below.
const CONDITIONAL: &[&str] = &["calculator-scope", "calculator-type"];

/// The checks with no finding in the golden, each with the reason.
///
/// A reason either names the test that does produce the finding, or says that no positive
/// case exists and why one cannot be built as a fixture. A check is listed here only once the
/// corpus has been tried for it; one nobody reached would read as covered.
const EXEMPT: &[(&str, &str)] = &[
    (
        "calculator-scope",
        "covered elsewhere: reported only by a build with `calculators-gluon`, so absent from \
         the default build this golden is recorded with. Produced by \
         `suite::capability_run::lint_tells_a_scope_failure_from_a_shape_failure` and \
         `cmd::lint::calculators::tests::scope_and_shape_are_reported_by_different_checks`",
    ),
    (
        "calculator-type",
        "covered elsewhere: reported only by a build with `calculators-gluon`, so absent from \
         the default build this golden is recorded with. Produced by \
         `suite::capability_run::lint_tells_a_scope_failure_from_a_shape_failure` and \
         `cmd::lint::calculators::tests::scope_and_shape_are_reported_by_different_checks`",
    ),
    (
        "domain-article-unverifiable",
        "covered elsewhere: fires only where the genesis commit cannot be read, which is a \
         shallow clone, and a corpus is staged as a full history. Produced by \
         `cmd::lint::articles::tests::a_shallow_clone_evaluates_nothing_and_says_so`",
    ),
    (
        "resolution-tip-unreachable",
        "covered elsewhere: every readable pin in the staged history names its first commit, \
         which every staged branch contains. Produced by \
         `cmd::lint::scope::tests::tip_provenance_warns_without_disabling_the_scope_gate`",
    ),
    (
        "catalog-pin-ambiguous",
        "no positive case: it needs a pin whose abbreviation two commits share, and a commit's \
         hash moves with every byte of the corpus, so a colliding pair found by search would \
         stop colliding at the next edit to any fixture file. No test produces the finding; \
         `cmd::lint::pins::tests::an_ambiguous_name_parses_as_ambiguous` covers only the \
         parse of git's answer",
    ),
];

fn corpora_root() -> PathBuf {
    common::repo_root().join("yidam/cli/tests/fixtures/findings-corpus")
}

fn golden_path() -> PathBuf {
    common::repo_root().join("yidam/cli/tests/goldens/findings-corpus.json")
}

/// Every corpus directory, by name.
fn corpora() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(corpora_root())
        .expect("fixtures/findings-corpus")
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    assert!(
        !names.is_empty(),
        "fixtures/findings-corpus holds no corpus"
    );
    names
}

/// The files under `dir`, relative to it, skipping the top-level names in `skip`.
fn files(dir: &Path, skip: &[&str]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_entry(|e| {
            let rel = e.path().strip_prefix(dir).unwrap();
            !(rel.components().count() == 1 && skip.iter().any(|s| rel == Path::new(s)))
        })
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| e.path().strip_prefix(dir).unwrap().to_path_buf())
        .collect();
    out.sort();
    out
}

fn holds_a_pin(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes);
    text.contains("@BASE@") || text.contains("@BASE7@")
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn pinned(bytes: &[u8], base: &str) -> Vec<u8> {
    String::from_utf8(bytes.to_vec())
        .expect("a file holding @BASE@ is text")
        .replace("@BASE@", base)
        .replace("@BASE7@", &base[..7])
        .into_bytes()
}

fn commit(root: &Path, message: &str) {
    git_at(root, &["add", "-A"], FIXTURE_DATE);
    git_at(
        root,
        &["commit", "-q", "--allow-empty", "-m", message],
        FIXTURE_DATE,
    );
}

/// The corpus `name`, staged per the module's recipe: up to three commits, then the empty
/// commits and branches it names. Not [`common::stage`], which commits a tree once.
fn build_history(name: &str) -> tempfile::TempDir {
    let src = corpora_root().join(name);
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    let mut held = Vec::new();
    for rel in files(&src, RECIPE) {
        let bytes = std::fs::read(src.join(&rel)).unwrap();
        if holds_a_pin(&bytes) {
            held.push((rel, bytes));
        } else {
            write(&root.join(&rel), &bytes);
        }
    }
    common::git::init(root, EMAIL, NAME);
    commit(root, "establish: the findings corpus");
    let base = out(root, &["rev-parse", "HEAD"]);

    if !held.is_empty() {
        for (rel, bytes) in &held {
            write(&root.join(rel), &pinned(bytes, &base));
        }
        commit(root, "establish: the pinned reads");
    }

    let later = src.join("later");
    if later.is_dir() {
        for rel in files(&later, &[]) {
            let bytes = std::fs::read(later.join(&rel)).unwrap();
            write(&root.join(&rel), &pinned(&bytes, &base));
        }
        commit(root, "establish: the later reads");
    }

    if let Ok(subjects) = std::fs::read_to_string(src.join("subjects.txt")) {
        for line in subjects.lines().filter(|l| !l.is_empty()) {
            commit(root, &line.replace("\\n", "\n"));
        }
    }

    if let Ok(branches) = std::fs::read_to_string(src.join("branches.txt")) {
        let log = out(root, &["log", "--format=%H %s"]);
        for line in branches.lines().filter(|l| !l.trim().is_empty()) {
            let (branch, subject) = line
                .split_once(' ')
                .unwrap_or_else(|| panic!("{name}/branches.txt: `{line}` names no commit"));
            let at = if subject == "HEAD" {
                "HEAD".to_string()
            } else {
                log.lines()
                    .find_map(|l| {
                        let (hash, s) = l.split_once(' ')?;
                        (s == subject).then(|| hash.to_string())
                    })
                    .unwrap_or_else(|| {
                        panic!("{name}/branches.txt: no commit has the subject `{subject}`")
                    })
            };
            common::git::git(root, &["branch", branch, &at]);
        }
    }
    tmp
}

/// `lint --warn --commits --format json` over the staged corpus.
fn lint(root: &Path) -> Value {
    let mut cmd = common::yidam();
    cmd.current_dir(root)
        .args(["lint", "--warn", "--commits", "--format", "json"]);
    let cache = root.join("vault-cache");
    if cache.is_dir() {
        cmd.env("YIDAM_CACHE_DIR", &cache);
    }
    common::Run::of(&mut cmd).json()
}

/// `node` with each staged commit's hash, or any abbreviation of it of seven digits or more,
/// replaced by `<subject>`.
fn redact(node: &str, commits: &[(String, String)]) -> String {
    let mut out = String::new();
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        let named = (run.len() >= 7)
            .then(|| {
                commits
                    .iter()
                    .find(|(hash, _)| hash.starts_with(run.as_str()))
            })
            .flatten();
        match named {
            Some((_, subject)) => {
                out.push('<');
                out.push_str(subject);
                out.push('>');
            }
            None => out.push_str(run),
        }
        run.clear();
    };
    for c in node.chars() {
        if c.is_ascii_hexdigit() && !c.is_ascii_uppercase() {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}

/// What the corpora produce, keyed by check id; and the ids the binary reported.
fn observe() -> (BTreeMap<String, Vec<Value>>, BTreeSet<String>) {
    let mut found: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut reported = BTreeSet::new();
    for name in corpora() {
        let staged = build_history(&name);
        let root = staged.path();
        let commits: Vec<(String, String)> = out(root, &["log", "--all", "--format=%H %s"])
            .lines()
            .filter_map(|l| l.split_once(' '))
            .map(|(h, s)| (h.to_string(), s.to_string()))
            .collect();
        let report = lint(root);
        for check in report["checks"].as_array().expect("a checks list") {
            let id = check["id"].as_str().expect("a check id").to_string();
            reported.insert(id.clone());
            if CONDITIONAL.contains(&id.as_str()) {
                continue;
            }
            for v in check["violations"].as_array().expect("a violations list") {
                found.entry(id.clone()).or_default().push(json!({
                    "corpus": name,
                    "node": redact(v["node"].as_str().expect("a node"), &commits),
                    "severity": v["severity"],
                }));
            }
        }
    }
    for rows in found.values_mut() {
        rows.sort_by_key(|r| r.to_string());
    }
    (found, reported)
}

/// The ids `checks.json` holds, which is every check the registry declares, in any build.
fn registry() -> BTreeSet<String> {
    let path = common::repo_root().join("yidam/sdks/parity/fixtures/reports/checks.json");
    let checks: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("checks.json"))
        .expect("checks.json parses");
    checks
        .as_array()
        .expect("checks.json is a list")
        .iter()
        .map(|c| c["id"].as_str().expect("checks.json id").to_string())
        .collect()
}

#[test]
fn every_check_has_a_finding_or_a_reason() {
    let (found, reported) = observe();
    let mut text = serde_json::to_string_pretty(&found).unwrap();
    text.push('\n');
    let drift = common::golden::check(&golden_path(), &text);

    let registry = registry();
    let exempt: BTreeSet<&str> = EXEMPT.iter().map(|(id, _)| *id).collect();
    let mut problems = Vec::new();
    if exempt.len() != EXEMPT.len() {
        problems.push("EXEMPT names a check twice".to_string());
    }
    for id in &reported {
        if !registry.contains(id) {
            problems.push(format!(
                "`{id}` is in the binary's report and not in checks.json, so the roster read \
                 here is stale"
            ));
        }
    }
    for id in &registry {
        let has = found.contains_key(id);
        let excused = exempt.contains(id.as_str());
        if !has && !excused {
            problems.push(format!(
                "`{id}` has no finding in the findings corpus and no entry in EXEMPT. Add a \
                 broken file that makes it fire to a corpus under tests/fixtures/findings-corpus/ \
                 (and to that corpus's README), or an EXEMPT entry naming the test that \
                 produces it or saying why no fixture can"
            ));
        }
        if has && excused {
            problems.push(format!(
                "`{id}` is in EXEMPT and the findings corpus produces it. Drop the entry"
            ));
        }
    }
    for (id, reason) in EXEMPT {
        if !registry.contains(*id) {
            problems.push(format!(
                "`{id}` is in EXEMPT and the registry has no such check. Drop the entry"
            ));
        }
        if reason.trim().is_empty() {
            problems.push(format!("`{id}` is in EXEMPT with no reason"));
        }
    }
    if let Err(diff) = drift {
        problems.push(format!("the findings differ from the golden:\n{diff}"));
    }
    assert!(
        problems.is_empty(),
        "the findings corpus does not account for every check:\n  {}",
        problems.join("\n  ")
    );
}

#[test]
fn the_staging_redacts_only_a_staged_commit() {
    let commits = vec![(
        "f1777f6d0c3e8a9b2d4f6a8c0e2b4d6f8a0c2e4b".to_string(),
        "establish: the findings corpus".to_string(),
    )];
    assert_eq!(
        redact("ma/x@f1777f6:.yidam/runs/a.yml", &commits),
        "ma/x@<establish: the findings corpus>:.yidam/runs/a.yml"
    );
    assert_eq!(redact("deadbeef", &commits), "deadbeef");
    assert_eq!(redact("f1777f", &commits), "f1777f");
}
