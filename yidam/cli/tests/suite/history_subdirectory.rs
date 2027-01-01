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
    /// Whether the files in [`NAMED`] have names git quotes.
    odd: bool,
}

/// The files [`Repo::odd`] renames, each without its extension.
const NAMED: &[&str] = &[
    "claim/a",
    "concept/b",
    "concept/c",
    "concept/proposed",
    "concept/q",
    "concept/seated",
    "catalog/source",
    "resolutions/e",
    "resolutions/f",
    "web/index",
];

/// What an odd name ends in. git writes a name that holds a `"` as a C string.
const ODD: &str = "\"~";

impl Repo {
    fn new(at: &'static str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        init(dir.path(), "t@t.co", "T");
        let odd = false;
        Self { dir, at, odd }
    }

    /// `text` with every name in [`NAMED`] as this repository has it.
    fn named(&self, text: &str) -> String {
        let names = NAMED.iter().filter(|_| self.odd);
        names.fold(text.to_string(), |text, name| {
            text.replace(&format!("{name}."), &format!("{name}{ODD}."))
        })
    }

    fn write(&self, rel: &str, text: &str) {
        let (rel, text) = (self.named(rel), self.named(text));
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
    /// same commits under different ids. An odd name is printed as the plain one it stands for.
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
        text.replace("\\\"~", "").replace(ODD, "")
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
    [top, below("sub", false, history)]
}

/// `history` in the directory `at` of a repository with a corpus above it.
fn below(at: &'static str, odd: bool, history: fn(&Repo)) -> Repo {
    let mut sub = Repo::new(at);
    sub.odd = odd;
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
    sub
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

/// [`inquiry`], then a sweep over `b`, a rename of it, and a re-read and a rename of a second
/// citing node. The repository above the corpus then revises a node of the same new name.
fn swept_and_moved(r: &Repo) {
    inquiry(r);
    let b = "class: concept\nlabel: B\nproperties:\n  drawn: from [s](../../catalog/source.md)\n";
    let c = b.replace("label: B", "label: C");
    r.write(".yidam/catalog/source.md", &source(&["a", "b", "c"]));
    r.commit(9, "refresh: the source again");
    r.write(".yidam/corpus/concept/b.yml", &format!("{b}\n"));
    r.write(".yidam/corpus/concept/c.yml", &format!("{c}\n"));
    r.commit(10, "fix: a blank line");
    r.write(".yidam/corpus/concept/c.yml", &format!("{c}# read again\n"));
    r.commit(11, "revise: c, against the source");
    let corpus = r.dir.path().join(r.at).join(".yidam/corpus/concept");
    for (from, to) in [("b.yml", "proposed.yml"), ("c.yml", "seated.yml")] {
        std::fs::rename(corpus.join(from), corpus.join(to)).unwrap();
    }
    r.commit(12, "migrate: b and c move");
    let above = r.dir.path().join(".yidam/corpus/concept/proposed.yml");
    if !r.at.is_empty() {
        std::fs::write(above, "class: concept\nlabel: Above, revised\n").unwrap();
        r.commit(13, "revise: the corpus above");
    }
}

#[test]
fn a_re_read_is_followed_through_a_rename_in_both_layouts() {
    for r in both(swept_and_moved) {
        let due = r.json(&["due"]);
        let row = clock(&due, "superseded");
        let subjects = row["subjects"].as_array().unwrap();
        assert_eq!(subjects.len(), 1, "{row:#}");
        let owed = subjects[0].as_str().unwrap();
        assert!(
            owed.starts_with(".yidam/corpus/concept/proposed.yml"),
            "{owed}"
        );
    }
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

/// The four variables that change how git reads a path it is given.
const PATHSPECS: [&str; 4] = [
    "GIT_LITERAL_PATHSPECS",
    "GIT_GLOB_PATHSPECS",
    "GIT_NOGLOB_PATHSPECS",
    "GIT_ICASE_PATHSPECS",
];

/// [`pinned`], of a file whose name git reads as a pattern. One more commit changes a file that
/// the pattern matches.
fn pinned_pattern(r: &Repo) {
    let write = |name: &str, text: &str| {
        let file = r.dir.path().join("src").join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
    };
    write("l[i]b.rs", "one\n");
    r.write(".yidam/corpus/concept.ont.yml", "class: concept\n");
    r.commit(1, "genesis: a file");
    let entry = format!(
        "---\ntype: dataset\nlocation:\n  - kind: file\n    value: src/l[i]b.rs\n    \
         commit: {}\n---\n\n# The file\n",
        r.head()
    );
    r.write(".yidam/catalog/file.md", &entry);
    write("l[i]b.rs", "two\n");
    r.commit(2, "refresh: the file");
    write("lib.rs", "a neighbour\n");
    r.commit(3, "refresh: another file");
}

/// A pinned file is that file, whatever its name would match and whatever the reader's
/// environment says of patterns (#2952).
#[test]
fn a_pinned_file_named_with_a_wildcard_counts_its_own_commits() {
    for r in &both(pinned_pattern) {
        let root = r.dir.path().join(r.at);
        for var in std::iter::once(None).chain(PATHSPECS.map(Some)) {
            let mut cmd = common::yidam();
            cmd.args(["due", "--format", "json", "--root"]).arg(&root);
            cmd.envs(var.map(|v| (v, "1")));
            let done = common::Run::of(&mut cmd);
            let report: Value = serde_json::from_str(&done.stdout).unwrap();
            let catalog = clock(&report, "catalog").to_string();
            let counted = catalog.contains("changed in 1 commit since");
            assert!(counted, "{var:?}, {:?}: {catalog}", r.at);
        }
    }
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

type History = fn(&Repo);

/// Every report above, over each history it reads.
const REPORTS: &[(History, &[&[&str]])] = &[
    (
        inquiry,
        &[
            &["replay", "--every", "0"],
            &["lint", "--commits", "--warn"],
            &["due"],
            &["score", "HEAD~1..HEAD"],
            &["diff", "HEAD~7..HEAD"],
        ],
    ),
    (sangha, &[&["lint", "--warn"]]),
    (phases, &[&["due"], &["phases"]]),
];

/// Each report over a history at the top of a repository, and over the same one in `other`.
fn reported_alike(other: impl Fn(History) -> Repo) {
    for (history, reports) in REPORTS {
        let top = Repo::new("");
        history(&top);
        let other = other(*history);
        for args in *reports {
            let [top, other] = [&top, &other].map(|r| but_for_the_name(r.json(args)));
            assert_same(&top, &other);
        }
    }
}

/// `report` without the check whose finding is that a node's name is an odd one.
fn but_for_the_name(mut report: Value) -> Value {
    let Some(checks) = report["checks"].as_array_mut() else {
        return report;
    };
    let Some(at) = checks.iter().position(|c| c["id"] == "name-not-a-slug") else {
        return report;
    };
    let named = checks.remove(at)["violations"].as_array().unwrap().len() as u64;
    let gate = &mut report["gate"]["new_violations"];
    *gate = (gate.as_u64().unwrap() - named).into();
    report
}

/// git answers for a file it does not hold with the name it was asked for and `missing`. The
/// second word of this directory's name is a type and the third a size, which is what a reader
/// of that answer looks for there (#2915).
#[test]
fn a_directory_with_spaces_in_its_name_reads_the_same() {
    reported_alike(|history| below("x blob 2026 v2", false, history));
}

/// A directory whose name starts with a space, which a trimmed answer loses.
#[cfg(unix)]
#[test]
fn a_directory_whose_name_starts_with_a_space_reads_the_same() {
    reported_alike(|history| below(" sub", false, history));
}

/// git quotes these names, and a quoted name matches no path (#2827).
#[cfg(unix)]
#[test]
fn a_file_whose_name_git_quotes_reads_the_same() {
    reported_alike(|history| below("sub", true, history));
    reported_alike(|history| {
        let mut top = Repo::new("");
        top.odd = true;
        history(&top);
        top
    });
}

/// A node moved into the corpus from beside it, and one moved out.
fn crossing(r: &Repo) {
    let beside = |name: &str| r.dir.path().join("drafts").join(name);
    let node = |name: &str| {
        let corpus = r.dir.path().join(r.at).join(".yidam/corpus/concept");
        corpus.join(format!("{name}.yml"))
    };
    std::fs::create_dir_all(beside("")).unwrap();
    let text = "class: concept\nlabel: Moved\nproperties:\n  drawn: from a long enough text\n";
    std::fs::write(beside("in.yml"), text).unwrap();
    r.write(".yidam/config.toml", "[lint]\nescalate_after = 9\n");
    r.write(".yidam/corpus/concept.ont.yml", "class: concept\n");
    r.write(
        ".yidam/corpus/concept/out.yml",
        &text.replace("Moved", "Out"),
    );
    r.commit(1, "genesis: a node and a draft");
    std::fs::rename(beside("in.yml"), node("in")).unwrap();
    r.commit(2, "establish: the draft");
    std::fs::rename(node("out"), beside("out.yml")).unwrap();
    r.commit(3, "revise: a node goes back to the drafts");
}

/// git pairs the two halves of a move, and one half here is not a file of the corpus.
#[test]
fn a_file_renamed_across_the_corpus_s_boundary_is_added_or_removed() {
    let repos = both(crossing);
    for args in [
        &["replay", "--every", "0"][..],
        &["lint", "--warn", "--commits"],
        &["due"],
        &["diff", "HEAD~1..HEAD"],
    ] {
        let [top, sub] = repos.each_ref().map(|r| r.json(args));
        assert_same(&top, &sub);
    }
    let changed = |range: &str| {
        let report = repos[1].json(&["diff", range]);
        let nodes = report["nodes"].as_array().unwrap().iter();
        let of = |n: &Value| format!("{} {}", n["status"], n["node"]).replace('"', "");
        nodes.map(of).collect::<Vec<_>>()
    };
    assert_eq!(changed("HEAD~2..HEAD~1"), ["added corpus/concept/in.yml"]);
    assert_eq!(changed("HEAD~1..HEAD"), ["removed corpus/concept/out.yml"]);
    // It has been uncited since the commit that moved it in, and not since it was a draft.
    let lint = repos[1].json(&["lint", "--warn"]);
    let orphans = violations(&lint, "orphan-in");
    assert_eq!(orphans.len(), 1, "{}", found(&lint));
    let detail = orphans[0]["detail"].as_str().unwrap();
    assert!(detail.contains("since 2026-01-02"), "{detail}");
}

/// Branches of files whose names are patterns to git, or that git quotes: each `/open` one is
/// in flight, and a squash merge landed each `/landed` one.
#[cfg(unix)]
fn named_phases(r: &Repo) {
    r.write(".yidam/corpus/concept.ont.yml", "class: concept\n");
    r.commit(1, "genesis: a class");
    let branches = [
        ("phase/pattern", "a*"),
        ("phase/quoted", "back\\slash"),
        ("rigpa/quoted", "a \"word\""),
        ("phase/magic", ":(top)x"),
    ];
    for (branch, name) in branches {
        for state in ["open", "landed"] {
            r.switch(&["-c", &format!("{branch}-{state}"), "main"]);
            for part in ["one", "two"] {
                let node = format!(".yidam/corpus/concept/{name}-{state}-{part}.yml");
                r.write(&node, "class: concept\n");
                r.commit(2, &format!("establish: {branch} {state} {part}"));
            }
        }
        r.switch(&["main"]);
        let landed = format!("{branch}-landed");
        git(r.dir.path(), &["merge", "-q", "--squash", &landed]);
        r.commit(3, &format!("phase: {landed}"));
    }
    // What `a*-landed-one.yml` matches as a pattern, changed after that branch was merged.
    r.write(
        ".yidam/corpus/concept/ab-landed-one.yml",
        "class: concept\n",
    );
    r.commit(4, "establish: another");
}

#[cfg(unix)]
#[test]
fn a_branch_s_state_does_not_depend_on_what_its_files_are_called() {
    for r in &both(named_phases) {
        for literal in [None, Some("1")] {
            let root = r.dir.path().join(r.at);
            let mut cmd = common::yidam();
            cmd.args(["phases", "--format", "json", "--root"])
                .arg(&root);
            cmd.envs(literal.map(|on| ("GIT_LITERAL_PATHSPECS", on)));
            let done = cmd.output().unwrap();
            let report: Value = serde_json::from_slice(&done.stdout).unwrap();
            let phases = report["phases"].as_array().unwrap();
            assert_eq!(phases.len(), 8, "{report:#}");
            for phase in phases {
                let name = phase["name"].as_str().unwrap();
                let state = if name.ends_with("open") {
                    "active"
                } else {
                    "rewritten"
                };
                assert_eq!(phase["state"], state, "{name}, {:?}, {literal:?}", r.at);
            }
        }
    }
}
