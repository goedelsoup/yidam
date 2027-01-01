//! A file git ignores is in no REGEN block, and is still seen by everything else (#3232).
//!
//! A block is committed, so what it counts has to be in every checkout of the commit. Each case
//! here puts one more file in a corpus that carries every block, first as an untracked file, which
//! counts, and then as an ignored one, which does not. The first half is what shows that the file
//! is one the block reads.

use std::path::{Path, PathBuf};

use crate::common::git::{git, init, out, FIXTURE_DATE};
use crate::common::journey::{Journey, Scratch};
use crate::common::{git::git_at, repo_root, run, tracked_under, Run};

const NODE: &str = ".yidam/corpus/gage/extra.yml";

/// Which blocks each document holds.
const BLOCKS: &[(&str, &[&str])] = &[
    (
        "README.md",
        &["status", "open-questions", "vault-status", "gates"],
    ),
    ("AGENTS.md", &["kuten", "routes"]),
    (
        "NOTES.md",
        &["count gage", "signal gage/canyon-outlet share"],
    ),
    ("agents/README.md", &["agents-index"]),
    ("crates/README.md", &["crates-index"]),
    ("packages/README.md", &["packages-index"]),
    (".agents/skills/README.md", &["native-skills"]),
    (".yidam/skills/README.md", &["skills-index"]),
    (".yidam/corpus/README.md", &["corpus-index"]),
    (".yidam/catalog/README.md", &["catalog-audit"]),
    (".yidam/decisions/README.md", &["decisions-log"]),
];

const FIGURES: &str = "format_version: 1\nsignals:\n  - node: gage/canyon-outlet\n    share: 0.5\n";

/// `examples/streamflow` with every block, committed with each of them current. The corpus is at
/// `at` in the repository.
struct Corpus {
    dir: tempfile::TempDir,
    at: &'static str,
}

impl Corpus {
    fn new(at: &'static str) -> Self {
        let c = Self::unversioned(at);
        init(c.dir.path(), "t@yidam.test", "Tester");
        c.commit("genesis: a corpus");
        c.yidam(&["regen"]).ok();
        c.commit("scaffold: every block");
        c.yidam(&["regen", "--check"]).ok();
        c
    }

    /// The same files, in no repository.
    fn unversioned(at: &'static str) -> Self {
        const EXAMPLE: &str = "examples/streamflow/";
        let c = Self {
            dir: tempfile::tempdir().unwrap(),
            at,
        };
        for tracked in tracked_under(&repo_root(), EXAMPLE) {
            let bytes = std::fs::read(repo_root().join(&tracked)).unwrap();
            c.put(tracked.strip_prefix(EXAMPLE).unwrap(), bytes);
        }
        c.put(".yidam/computed/figures.yml", FIGURES);
        let profile = "prelude/kuten/inquiry/kuten.yml";
        let bytes = std::fs::read(repo_root().join("yidam").join(profile)).unwrap();
        c.put(&format!(".yidam/.vendor/{profile}"), bytes);
        for (file, blocks) in BLOCKS {
            let text = blocks.iter().fold("# Blocks\n".to_string(), |text, b| {
                format!("{text}\n<!-- REGEN: yidam {b} -->\n_Not yet._\n<!-- /REGEN -->\n")
            });
            c.put(file, text);
        }
        c
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join(self.at)
    }

    fn yidam(&self, args: &[&str]) -> Run {
        run(&self.root(), &[args, &["--root", "."]].concat())
    }

    fn put(&self, rel: &str, text: impl AsRef<[u8]>) {
        let path = self.root().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn commit(&self, subject: &str) {
        git(self.dir.path(), &["add", "-A"]);
        git_at(
            self.dir.path(),
            &["commit", "-q", "-m", subject],
            FIXTURE_DATE,
        );
    }

    /// Have git ignore the one file at `rel`, by a rule no commit holds.
    fn ignore(&self, rel: &str) {
        let at = Path::new("/").join(self.at).join(rel);
        std::fs::write(
            self.dir.path().join(".git/info/exclude"),
            format!("{}\n", at.display()).replace('\\', "/"),
        )
        .unwrap();
    }

    /// The blocks `regen --check` calls stale, by the command each names.
    fn stale(&self) -> Vec<String> {
        let ran = self.yidam(&["regen", "--check", "--format", "json"]);
        if ran.stdout.is_empty() {
            return vec![ran.said()];
        }
        let report = ran.json();
        let stale = report["stale"].as_array().unwrap().iter();
        stale
            .map(|s| s["generator"].as_str().unwrap().to_string())
            .collect()
    }
}

/// One more file for each generator that reads files a person may keep to themselves.
fn cases() -> Vec<(&'static str, &'static str, String)> {
    let node = "class: gage\nname: Extra\nlabel: Extra\n".to_string();
    let skill = "---\nname: extra\ndescription: One more.\nstatus: built\n---\n\nDo it.\n";
    let source = format!(
        "---\nname: Extra\nartifacts:\n  - sha256: {}\n---\n",
        "a".repeat(64)
    );
    let routes = std::fs::read_to_string(repo_root().join("yidam/prelude/routes.yml")).unwrap();
    let kuten = "kuten: inquiry\nrevision: 1\n";
    let ci = "on: push\njobs:\n  lint:\n    steps:\n      - run: yidam lint\n";
    let vault = "[vault.archive]\nurl = \"file:///nowhere\"\naudience = \"private\"\n";
    let own = |text: &str| text.to_string();
    vec![
        ("status", NODE, node.clone()),
        ("count gage", NODE, node.clone()),
        ("corpus-index", NODE, node),
        (
            "open-questions",
            ".yidam/asks/up/q.md",
            own("---\nstatus: open\npin: abc\n---\n# Why?\n"),
        ),
        ("catalog-audit", ".yidam/catalog/extra.md", source.clone()),
        ("vault-status", ".yidam/catalog/extra.md", source),
        ("vault-status", ".yidam/config.toml", own(vault)),
        (
            "agents-index",
            "agents/extra.md",
            own("---\nname: extra\nrole: One more.\n---\n"),
        ),
        ("skills-index", ".yidam/skills/extra.md", own(skill)),
        ("native-skills", ".yidam/skills/extra.md", own(skill)),
        (
            "crates-index",
            "crates/extra/Cargo.toml",
            own("[package]\nname = \"extra\"\n"),
        ),
        (
            "packages-index",
            "packages/extra/package.json",
            own("{\"name\": \"extra\"}\n"),
        ),
        (
            "decisions-log",
            ".yidam/decisions/extra.yml",
            own("decision: extra\nsummary: One.\n"),
        ),
        ("kuten", ".yidam/decisions/kuten.yml", own(kuten)),
        ("gates", ".github/workflows/ci.yml", own(ci)),
        ("routes", ".yidam/.vendor/prelude/routes.yml", routes),
    ]
}

#[track_caller]
fn no_block_counts_an_ignored_file(at: &'static str) {
    let c = Corpus::new(at);
    let mut wrong = Vec::new();
    for (block, rel, text) in cases() {
        // No `count` block is found below the top of a repository, ignored file or not (#3389).
        if block.starts_with("count") && !at.is_empty() {
            continue;
        }
        c.put(rel, text);
        let untracked = c.stale();
        if !untracked.iter().any(|b| b == block) {
            wrong.push(format!(
                "{block}: an untracked {rel} is not counted: {untracked:?}"
            ));
        }
        c.ignore(rel);
        let ignored = c.stale();
        if !ignored.is_empty() {
            wrong.push(format!(
                "{block}: an ignored {rel} is counted by {ignored:?}"
            ));
        }
        c.yidam(&["regen"]).ok();
        let changed = out(c.dir.path(), &["status", "--porcelain"]);
        if !changed.is_empty() {
            wrong.push(format!(
                "{block}: `regen` counted an ignored {rel}: {changed}"
            ));
            git(c.dir.path(), &["checkout", "-q", "--", "."]);
            git(c.dir.path(), &["clean", "-fdq"]);
        }
        std::fs::remove_file(c.root().join(rel)).unwrap();
        std::fs::write(c.dir.path().join(".git/info/exclude"), "").unwrap();
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn no_block_counts_an_ignored_file_at_the_top_of_a_repository() {
    no_block_counts_an_ignored_file("");
}

#[test]
fn no_block_counts_an_ignored_file_below_the_top_of_a_repository() {
    no_block_counts_an_ignored_file("a corpus");
}

/// A signal has no value in a clone where the table it is in, or the node it is about, is ignored.
/// So it has none here, and the refusal says why.
#[test]
fn a_signal_from_an_ignored_file_is_refused_and_says_so() {
    for rel in [
        ".yidam/computed/figures.yml",
        ".yidam/corpus/gage/canyon-outlet.yml",
    ] {
        let c = Corpus::new("");
        git(&c.root(), &["rm", "-q", "--cached", rel]);
        c.ignore(rel);
        let said = c.yidam(&["regen", "signal", "--check"]).failed().said();
        assert!(said.contains(&format!("git ignores {rel}")), "{said}");
    }
}

/// An ignored class file declares nothing in a block either. Its `type: claim` would put a claim
/// in the index that every clone, which has no such file, leaves out (#3271).
#[test]
fn an_ignored_class_file_declares_no_claim_the_index_counts() {
    const CLASS: &str = ".yidam/corpus/lead.ont.yml";
    let c = Corpus::new("");
    c.put(
        ".yidam/corpus/lead/paid.yml",
        "class: lead\nlabel: Paid\nproperties:\n  standing: open\n",
    );
    c.yidam(&["regen"]).ok();
    c.commit("establish: a node whose class has no file");
    c.put(
        CLASS,
        "class: lead\nlabel: Lead\nproperties:\n  - name: standing\n    type: claim\n",
    );
    let untracked = c.stale();
    assert!(
        untracked.iter().any(|b| b == "corpus-index"),
        "{untracked:?}"
    );
    c.ignore(CLASS);
    assert_eq!(c.stale(), [""; 0]);
}

/// A rule does not apply to a file git tracks, and neither does this.
#[test]
fn a_tracked_file_that_matches_a_rule_still_counts() {
    let c = Corpus::new("");
    c.put(NODE, "class: gage\nname: Extra\nlabel: Extra\n");
    c.ignore(NODE);
    assert!(c.stale().is_empty());
    git(&c.root(), &["add", "-f", NODE]);
    assert!(c.stale().contains(&"status".to_string()), "{:?}", c.stale());
}

/// What the fault cost: a commit whose own check failed in every clone.
#[test]
fn a_clone_agrees_with_what_regen_commits_beside_an_ignored_file() {
    let c = Corpus::new("");
    c.put(".gitignore", "*.local.yml\n");
    c.put(
        ".yidam/corpus/gage/mine.local.yml",
        "class: gage\nname: Mine\n",
    );
    c.put(NODE, "class: gage\nname: Extra\nlabel: Extra\n");
    c.commit("establish: one more gage");
    c.yidam(&["regen", "--commit"]).ok();
    let to = tempfile::tempdir().unwrap();
    let clone = to.path().join("clone");
    let from = c.root();
    git(
        to.path(),
        &[
            "clone",
            "-q",
            from.to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    );
    run(&clone, &["regen", "--check"]).ok();
}

/// The rules of a submodule are its own, and git says where the submodules are. A journey, so that
/// Windows runs it on every pull request: git there did not open the path it was handed, and no
/// submodule was asked (#3403).
#[test]
fn journey_smoke_a_file_a_submodule_ignores_is_in_no_block() {
    const PACKAGE: &str = "packages/held/package.json";
    let c = Corpus::new("");
    let root = c.root();
    let held = root.join("packages/held");
    let mut j = Journey::over(Scratch::kept(c.root(), c), "a corpus with every block");
    j.act("add a submodule with no package in it", |_| {
        std::fs::create_dir_all(&held).unwrap();
        init(&held, "t@yidam.test", "Tester");
        std::fs::write(held.join("README.md"), "# Held\n").unwrap();
        git(&held, &["add", "-A"]);
        git(&held, &["commit", "-q", "-m", "establish: held"]);
        let modules = "[submodule \"held\"]\n\tpath = packages/held\n\turl = ../held\n";
        std::fs::write(root.join(".gitmodules"), modules).unwrap();
    });
    j.git(&["add", "packages/held", ".gitmodules"]);
    j.git(&["commit", "-q", "-m", "scaffold: a submodule"]);
    j.ok(&["regen"]);
    j.act("put a package in it", |_| {
        std::fs::write(root.join(PACKAGE), "{\"name\": \"held\"}\n").unwrap();
    });
    let counted = j.fails(&["regen", "--check"]);
    j.expect(
        counted.said().contains("packages-index"),
        "a package the submodule does not ignore is counted",
    );
    j.act("have the submodule ignore it", |_| {
        std::fs::write(held.join(".gitignore"), "package.json\n").unwrap();
    });
    j.ok(&["regen", "--check"]);
}

#[test]
fn a_corpus_in_no_repository_ignores_nothing() {
    let c = Corpus::unversioned("");
    c.put(".gitignore", "*\n");
    c.put(NODE, "class: gage\nname: Extra\nlabel: Extra\n");
    c.yidam(&["regen"]).ok();
    let readme = std::fs::read_to_string(c.root().join("README.md")).unwrap();
    assert!(readme.contains("9 nodes"), "{readme}");
    c.yidam(&["regen", "--check"]).ok();
}

/// The blocks alone leave it out. A gate, a query and a report still read every file here, and a
/// report is not told that the block beside it is stale.
#[test]
fn everything_but_a_block_still_sees_an_ignored_file() {
    let c = Corpus::new("");
    let broken = "class: gage\nname: Extra\nlabel: Extra\nedges:\n  - rel: located-on\n    \
                  target: ../reach/nowhere.yml\n";
    c.put(NODE, broken);
    c.ignore(NODE);
    let said = |args: &[&str]| c.yidam(args).said();
    for gate in ["lint", "graph-check"] {
        let said = said(&[gate]);
        assert!(said.contains("gage/extra"), "{gate}: {said}");
        c.yidam(&[gate]).failed();
    }
    assert_eq!(c.yidam(&["count", "gage"]).ok().stdout.trim(), "3");
    for (report, names) in [("status", "9 nodes"), ("corpus-index", "gage/extra.yml")] {
        let ran = c.yidam(&[report]);
        assert!(ran.ok().stdout.contains(names), "{report}: {}", ran.said());
        assert!(!ran.stderr.contains("stale"), "{report}: {}", ran.said());
    }
    assert!(c.stale().is_empty(), "{:?}", c.stale());
}
