//! A command that reads a corpus's history reads the same one wherever the corpus sits in its
//! git repository (#2826).
//!
//! Git names a changed path from the top of the repository, and reads a `<rev>:<path>` from
//! there too. `replay`, `lint`, `due` and others compared those with paths named from the corpus
//! root, so a corpus below the top had no history: no point, no age, no date.
//!
//! Each history here is written twice, commit for commit: once at the top of a repository and
//! once in `sub/`. The second repository holds another corpus at its top. It has the same file
//! names and other content, so a path read from the wrong place finds a file and not nothing.

use serde_json::Value;

use crate::common;
use crate::common::git::{git, git_at, init, out};

/// One repository, and where in it the corpus is.
struct Repo {
    dir: tempfile::TempDir,
    at: &'static str,
}

impl Repo {
    fn new(at: &'static str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        init(dir.path(), "t@t.co", "T");
        Self { dir, at }
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.dir.path().join(self.at).join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// Commit everything as made on `day` of January 2026.
    fn commit(&self, day: u32, subject: &str) {
        let root = self.dir.path();
        git(root, &["add", "-A"]);
        let args = ["commit", "-q", "--no-gpg-sign", "-m", subject];
        git_at(root, &args, &format!("2026-01-{day:02}T00:00:00Z"));
    }

    fn switch(&self, args: &[&str]) {
        git(self.dir.path(), &[&["switch", "-q"], args].concat());
    }

    /// The commit a tip or a pin names.
    fn head(&self) -> String {
        out(self.dir.path(), &["rev-parse", "HEAD"])
    }

    /// What `args` prints, with each commit named by its subject. The two repositories hold the
    /// same commits under different ids.
    fn run(&self, args: &[&str]) -> String {
        let root = self.dir.path().join(self.at);
        let mut cmd = common::yidam();
        cmd.current_dir(self.dir.path()).args(args);
        let done = cmd.arg("--root").arg(&root).output().unwrap();
        let mut text = String::from_utf8(done.stdout).unwrap();
        let err = String::from_utf8_lossy(&done.stderr);
        assert!(!text.is_empty(), "{args:?} printed nothing: {err}");
        let log = out(self.dir.path(), &["log", "--all", "--format=%H %s"]);
        for (sha, subject) in log.lines().filter_map(|l| l.split_once(' ')) {
            for n in [40, 12, 10, 8, 7] {
                text = text.replace(&sha[..n], &format!("<{subject}>"));
            }
        }
        text
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut report: Value =
            serde_json::from_str(&self.run(&[args, &["--format", "json"]].concat())).unwrap();
        // Where the corpus is, which is the one thing that differs.
        report.as_object_mut().unwrap().remove("root");
        report
    }
}

/// `history` at the top of a repository, and in `sub/` of one with a corpus above it.
fn both(history: fn(&Repo)) -> [Repo; 2] {
    let top = Repo::new("");
    history(&top);
    let sub = Repo::new("sub");
    let above = |rel: &str, text: &str| {
        let path = sub.dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    above(".yidam/corpus/concept.ont.yml", "class: concept\n");
    above(
        ".yidam/corpus/concept/a.yml",
        "class: concept\nlabel: Above\n",
    );
    above(".yidam/catalog/source.md", "# Another source\n");
    above(".yidam/decisions/kuten.yml", "kuten: other\nrevision: 9\n");
    above(".yidam/sangha/electors.md", "# Electors\n");
    above(
        ".yidam/sangha/commitments/auditor.md",
        "# Another repository's\n",
    );
    history(&sub);
    [top, sub]
}

/// Every violation, as `check: node — detail`.
fn found(lint: &Value) -> String {
    let checks = lint["checks"].as_array().unwrap().iter();
    let lines = checks.flat_map(|check| {
        let violations = check["violations"].as_array().unwrap().iter();
        violations.map(|v| format!("{}: {} — {}", check["id"], v["node"], v["detail"]))
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// The violations of one check.
fn violations(lint: &Value, id: &str) -> Vec<Value> {
    let checks = lint["checks"].as_array().unwrap();
    let check = checks.iter().find(|c| c["id"] == id);
    let check = check.unwrap_or_else(|| panic!("no check {id}"));
    check["violations"].as_array().unwrap().clone()
}

/// The state and the detail of one clock.
fn clock<'a>(due: &'a Value, name: &str) -> &'a Value {
    let clocks = due["clocks"].as_array().unwrap();
    let clock = clocks.iter().find(|c| c["id"] == name);
    clock.unwrap_or_else(|| panic!("no clock {name}: {due:#}"))
}

/// Each member of the two reports on its own, so a difference prints the part it is in.
fn assert_same(top: &Value, sub: &Value) {
    let [a, b] = [top, sub].map(|r| r.as_object().unwrap());
    assert!(a.keys().eq(b.keys()), "{a:?}\n{b:?}");
    for (key, a) in a {
        match (a, &b[key]) {
            (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
                a.iter().zip(b).for_each(|(a, b)| assert_eq!(a, b, "{key}"));
            }
            (a, b) => assert_eq!(a, b, "{key}"),
        }
    }
}

/// A source that keeps each version it was read at.
fn source(versions: &[&str]) -> String {
    let artifacts: String = versions
        .iter()
        .map(|v| format!("  - from: 0\n    sha256: {}\n", v.repeat(64)))
        .collect();
    format!(
        "---\ntype: dataset\nttl_days: 1\nlocation:\n  - kind: url\n    \
         value: https://example.org/x\nartifacts:\n{artifacts}---\n\n# A source\n"
    )
}

const CITES_B: &str = "class: claim\nlabel: A\nlinks:\n  - target: ../concept/b.yml\n    \
                       relationship: rests-on\n";

/// A corpus one person keeps: a node cited and then orphaned, an open question, a source that
/// aged out and then changed, and a kuten adopted along the way.
fn inquiry(r: &Repo) {
    r.write(
        ".yidam/config.toml",
        "[object]\npaths = [\"web/**\"]\n\n[lint]\nescalate_after = 2\n\n[due]\nsuperseded_after = 1\n",
    );
    r.write(
        ".yidam/corpus/claim.ont.yml",
        "class: claim\nlabel: Claim\nedges:\n  - relationship: rests-on\n    \
         target: concept\n    direction: out\n",
    );
    r.write(
        ".yidam/corpus/concept.ont.yml",
        "class: concept\nlabel: Concept\n",
    );
    r.write(".yidam/corpus/claim/a.yml", CITES_B);
    r.write(
        ".yidam/corpus/concept/b.yml",
        "class: concept\nlabel: B\nproperties:\n  drawn: from [s](../../catalog/source.md)\n",
    );
    r.write(".yidam/catalog/source.md", &source(&["a"]));
    r.write(
        "PRACTICE.md",
        "# Practice\n\n<!-- REGEN: yidam practice\n-->\n<!-- /REGEN -->\n",
    );
    r.commit(1, "genesis: a corpus");
    r.write(
        ".yidam/corpus/concept/q.yml",
        "class: concept\nlabel: \"? whether it holds\"\n",
    );
    r.commit(2, "open: whether it holds");
    r.write(
        ".yidam/corpus/claim/a.yml",
        "class: claim\nlabel: A\nlinks: []\n",
    );
    r.commit(3, "revise: a no longer rests on b");
    r.write(".yidam/catalog/source.md", &source(&["a", "b"]));
    r.commit(4, "refresh: the source");
    r.write("web/index.html", "<p>page</p>\n");
    r.commit(5, "feat: the page");
    let profile = common::repo_root().join("yidam/prelude/kuten/inquiry/kuten.yml");
    r.write(
        ".yidam/.vendor/prelude/kuten/inquiry/kuten.yml",
        &std::fs::read_to_string(profile).unwrap(),
    );
    r.write(
        ".yidam/decisions/kuten.yml",
        "kuten: inquiry\nrevision: 1\n",
    );
    r.commit(6, "decide: hold the inquiry kuten");
    r.write(
        ".yidam/corpus/concept/c.yml",
        "class: concept\nlabel: C\nproperties:\n  drawn: from [s](../../catalog/source.md)\n",
    );
    r.commit(7, "establish: c");
    // The practice series leaves out the commit it is for, so this one is what makes `c` a point.
    r.write("notes.md", "# Notes\n");
    r.commit(8, "revise: a note");
}

#[test]
fn replay_has_the_same_points() {
    let [top, sub] = both(inquiry).map(|r| r.json(&["replay", "--every", "0"]));
    assert_same(&top, &sub);
    assert_eq!(sub["replay"].as_array().unwrap().len(), 4, "{sub:#}");
}

#[test]
fn lint_gives_the_same_ages_and_escalates_by_them() {
    let repos = both(inquiry);
    let [top, sub] = repos
        .each_ref()
        .map(|r| r.json(&["lint", "--commits", "--warn"]));
    assert_same(&top, &sub);
    let orphans = violations(&sub, "orphan-in");
    let b = orphans
        .iter()
        .find(|v| v["node"].as_str().unwrap().contains("concept/b"))
        .unwrap_or_else(|| panic!("{}", found(&sub)));
    assert!(
        b["detail"].as_str().unwrap().contains("since 2026-01-03"),
        "{b:#}"
    );
    assert_eq!(b["age"]["commits"], 2, "{b:#}");
    let texts = repos.each_ref().map(|r| r.run(&["lint", "--warn"]));
    for text in texts {
        let line = text
            .lines()
            .find(|l| l.contains("concept/b") && l.contains("uncited since"));
        assert!(line.unwrap().ends_with("[ERROR]"), "{line:?}");
    }
    // The object register is named from the corpus root too, so the page is not a finding.
    assert_eq!(violations(&sub, "unrecognized-verb").len(), 0);
    // Its date is the source's last commit.
    let ttl = violations(&sub, "catalog-expired");
    assert_eq!(ttl.len(), 1, "{}", found(&sub));
}

#[test]
fn due_reads_the_same_clocks() {
    let [top, sub] = both(inquiry).map(|r| r.json(&["due"]));
    assert_same(&top, &sub);
    let ontology = clock(&sub, "ontology").to_string();
    assert!(
        ontology.contains("corpus commit(s) since the first class file"),
        "{ontology}"
    );
    // `b` was last touched before the source's second version, and `c` after it.
    let versions = clock(&sub, "superseded").to_string();
    assert!(versions.contains("1 node(s) past 1 day(s)"), "{versions}");
}

/// A pinned file is named from the top of the repository, not from the corpus root, so the file
/// here is above the corpus.
fn pinned(r: &Repo) {
    let file = r.dir.path().join("src/lib.rs");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "one\n").unwrap();
    r.write(".yidam/corpus/concept.ont.yml", "class: concept\n");
    r.commit(1, "genesis: a file");
    let entry = format!(
        "---\ntype: dataset\nlocation:\n  - kind: file\n    value: src/lib.rs\n    \
         commit: {}\n---\n\n# The file\n",
        r.head()
    );
    r.write(".yidam/catalog/file.md", &entry);
    std::fs::write(&file, "two\n").unwrap();
    r.commit(2, "refresh: the file");
}

#[test]
fn due_counts_the_commits_a_pinned_file_changed_in() {
    let [top, sub] = both(pinned).map(|r| r.json(&["due"]));
    assert_same(&top, &sub);
    let catalog = clock(&sub, "catalog").to_string();
    assert!(catalog.contains("changed in 1 commit since"), "{catalog}");
}

/// Three phases: one that changes the corpus, one that changes only a file outside it, and one
/// that a squash merge landed.
fn phases(r: &Repo) {
    let outside = |name: &str| {
        let path = r.dir.path().join("src").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "text\n").unwrap();
    };
    let node = |name: &str| {
        let path = format!(".yidam/corpus/concept/{name}.yml");
        r.write(&path, "class: concept\n");
    };
    r.write(".yidam/config.toml", "[due]\nphases_after = 1\n");
    r.write(".yidam/corpus/concept.ont.yml", "class: concept\n");
    r.commit(1, "genesis: a class");
    r.switch(&["-c", "phase/inside"]);
    node("inside");
    r.commit(2, "establish: a node");
    r.switch(&["-c", "phase/outside", "main"]);
    outside("lib.rs");
    r.commit(3, "feat: a file outside the corpus");
    r.switch(&["-c", "phase/squashed", "main"]);
    node("one");
    r.commit(4, "establish: one");
    node("two");
    outside("two.rs");
    r.commit(5, "establish: two");
    r.switch(&["main"]);
    git(r.dir.path(), &["merge", "-q", "--squash", "phase/squashed"]);
    r.commit(6, "phase: squashed");
}

#[test]
fn a_phase_in_flight_is_counted_as_one() {
    let repos = both(phases);
    let [top, sub] = repos.each_ref().map(|r| r.json(&["due"]));
    assert_same(&top, &sub);
    let clock = clock(&sub, "phases");
    assert_eq!(clock["overdue"], 2, "{clock:#}");
    let [top, sub] = repos.each_ref().map(|r| r.json(&["phases"]));
    assert_same(&top, &sub);
    // `diff.relative` in a user's config moves what git names a path from.
    for relative in ["false", "true"] {
        for r in &repos {
            git(r.dir.path(), &["config", "diff.relative", relative]);
            let report = r.json(&["status"]);
            let counts = ["active_phases", "rewritten_phases", "settled_phases"];
            let counts = counts.map(|key| report[key].as_u64());
            let at = (r.at, relative);
            assert_eq!(counts, [Some(2), Some(1), Some(0)], "{at:?} {report:#}");
        }
    }
}

#[test]
fn practice_and_score_read_the_same_declaration() {
    let repos = both(inquiry);
    let [top, sub] = repos.each_ref().map(|r| r.run(&["practice"]));
    assert_eq!(top, sub);
    assert!(sub.contains("<establish: c>"), "{sub}");
    let last = sub.lines().find(|l| l.contains("<establish: c>")).unwrap();
    assert!(!last.contains("no kuten"), "{sub}");
    let [top, sub] = repos.each_ref().map(|r| r.json(&["score", "HEAD~1..HEAD"]));
    assert_same(&top, &sub);
    assert!(sub.to_string().contains("inquiry"), "{sub:#}");
    // The range that spans the adoption is refused in both.
    for r in &repos {
        let root = r.dir.path().join(r.at);
        let done = common::yidam()
            .current_dir(r.dir.path())
            .args(["score", "HEAD~3..HEAD", "--root"])
            .arg(&root)
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&done.stderr);
        assert!(err.contains("spans a change of kuten"), "{err}");
    }
}

/// Three seats. The auditor's row says nothing of what its hash covers, so only the dispatch
/// declaration at its tip does.
fn registry(advocate: &str) -> String {
    let row = |name: &str, config: &str, covers: &str| {
        format!(
            "| `{name}` | `ma/{name}` | A seat. | agent | `m-1` | `1` | `{config}` | {covers} |\n"
        )
    };
    let rows = [
        row("auditor", "c0ffee0", ""),
        row("advocate", advocate, "all"),
        row("scout", "decafba", "all"),
    ];
    format!(
        "# Electors\n\n| Name | Branch | Role | Kind | Model | Version | Config | Covers |\n\
         |---|---|---|---|---|---|---|---|\n{}",
        rows.concat()
    )
}

/// A resolution that read the tips `seats`, and says they were distinct.
fn resolution(evolution: &str, seats: [(&str, &str); 2]) -> String {
    let tips = seats.map(|(name, tip)| format!("  - ma/{name}@{}\n", &tip[..8]));
    format!(
        "---\nevolution: {evolution}\ndate: 2026-01-04\nindependence: distinct-seats\ntips:\n{}\
         ---\n\n## What was resolved\n\nSomething.\n\n## What remains open\n\nNothing.\n",
        tips.concat()
    )
}

fn commitments(holds: &[&str]) -> String {
    let holds = holds
        .iter()
        .map(|p| format!("- a ground — [{p}](../positions/{p}.md)\n"))
        .collect::<String>();
    format!(
        "# Commitments: ma/auditor\n\n## What this seat holds\n\n{holds}\n\
         ## What this seat has withdrawn\n\n"
    )
}

/// A corpus kept by a sangha. The auditor drops a ground. One commit lands two resolutions, a
/// node that no tip holds, and a node and an edge that the auditor's does.
fn sangha(r: &Repo) {
    r.write(".yidam/corpus/concept.ont.yml", "class: concept\n");
    r.write(".yidam/corpus/concept/a.yml", "class: concept\nlabel: A\n");
    r.write(".yidam/sangha/electors.md", &registry("c0ffee0"));
    for p in ["auditor-x", "auditor-y"] {
        let text = format!("# Position: {p}\n\nThe case.\n");
        r.write(&format!(".yidam/sangha/positions/{p}.md"), &text);
    }
    r.commit(1, "genesis: three seats");
    git(r.dir.path(), &["branch", "ma/advocate"]);
    git(r.dir.path(), &["branch", "ma/scout"]);
    let genesis = r.head();
    r.switch(&["-c", "ma/auditor"]);
    let held = ".yidam/sangha/commitments/auditor.md";
    r.write(held, &commitments(&["auditor-x", "auditor-y"]));
    r.commit(2, "open: the auditor holds two grounds");
    r.write(held, &commitments(&["auditor-x"]));
    r.write(".yidam/sangha/dispatch/auditor.toml", "model = \"m-1\"\n");
    let hold = |r: &Repo| {
        r.write(".yidam/corpus/concept/proposed.yml", "class: concept\n");
        r.write(
            ".yidam/corpus/concept/a.yml",
            "class: concept\nlabel: A\nlinks:\n  - target: ../concept/proposed.yml\n    \
             relationship: rests-on\n",
        );
    };
    hold(r);
    r.write(
        ".yidam/runs/elector/auditor.yml",
        "format_version: 2\nstep: elector/auditor\nkind: elector\nmodel: m-2\nversion: '1'\n",
    );
    r.commit(3, "revise: the auditor drops one");
    let auditor = r.head();
    r.switch(&["main"]);
    r.write(".yidam/corpus/concept/seated.yml", "class: concept\n");
    hold(r);
    for (evolution, other) in [("e", "advocate"), ("f", "scout")] {
        r.write(
            &format!(".yidam/sangha/resolutions/{evolution}.md"),
            &resolution(evolution, [("auditor", &auditor), (other, &genesis)]),
        );
    }
    r.commit(4, "synthesize: e and f");
    r.write(".yidam/sangha/electors.md", &registry("decafba"));
    r.commit(5, "update: the advocate's configuration");
}

/// `lint` reads the seats' branches and the commits resolutions landed in.
#[test]
fn lint_reads_a_sanghas_history() {
    let [top, sub] = both(sangha).map(|r| r.json(&["lint", "--warn"]));
    assert_same(&top, &sub);
    // How many findings, and what the first of them names.
    for (id, count, names) in [
        ("resolution-scope-unheld", 2, "concept/seated"),
        ("resolution-independence-mismatch", 1, "resolutions/e.md"),
        ("elector-receipt-disagrees", 1, "m-2"),
        ("elector-commitment-vanished", 1, "auditor-y"),
    ] {
        let got = violations(&sub, id);
        assert_eq!(got.len(), count, "{id}\n{}", found(&sub));
        assert!(got[0].to_string().contains(names), "{id}: {}", got[0]);
    }
}
