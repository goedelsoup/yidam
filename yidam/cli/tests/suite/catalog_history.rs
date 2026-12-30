//! The catalog's commit history is read once per run (#2256).
//!
//! `lint::ttl::committed_dates` is one `git log` over `.yidam/catalog`, and a `cycle` used to
//! run it twice: once for the `due` clock that asks which sources have aged out, once for the
//! lint check that asks the same thing. The cost grows with history, so it is counted in git
//! processes rather than timed, as `phase_record` counts the phases read.
//!
//! The superseded clock's walk of the same directory is that read too (#2724), and so is the
//! catalog a dry run checks out for its table declarations, once however many steps it plans.

use std::path::Path;

use crate::common;
use common::git::{git, git_at, out, FIXTURE_DATE};

fn repo() -> tempfile::TempDir {
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    let corpus = root.join(".yidam/corpus/concept");
    std::fs::create_dir_all(&corpus).unwrap();
    std::fs::write(corpus.join("lonely.yml"), "class: concept\nlabel: Lonely\n").unwrap();
    let catalog = root.join(".yidam/catalog");
    std::fs::create_dir_all(&catalog).unwrap();
    std::fs::write(catalog.join("source.md"), "# A source\n").unwrap();
    common::git::init(root, "t@t.co", "Test");
    git(root, &["add", "."]);
    git_at(
        root,
        &["commit", "-q", "-m", "establish: a source"],
        FIXTURE_DATE,
    );
    tmp
}

/// The git commands `yidam <args>` starts, one trace line each.
fn spawned(root: &Path, args: &[&str]) -> Vec<String> {
    // Its own directory: git appends to the file it is given, and the repository is not the
    // place to leave one.
    let scratch = tempfile::TempDir::new().unwrap();
    let trace = scratch.path().join("trace");
    let out = common::yidam()
        .args(args)
        .current_dir(root)
        .env("GIT_TRACE", &trace)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read_to_string(&trace)
        .unwrap()
        .lines()
        .filter(|l| l.contains("trace: built-in: git "))
        .map(str::to_string)
        .collect()
}

/// How many `git log` processes over the catalog `yidam <args>` starts, whatever they print.
fn catalog_log_spawns(root: &Path, args: &[&str]) -> usize {
    spawned(root, args)
        .iter()
        .filter(|l| l.contains("built-in: git log") && l.contains(".yidam/catalog"))
        .count()
}

/// An entry holding `digests`, each fetched from its one location, and a node citing it.
fn cite_versions(root: &Path, digests: &[char]) {
    let records: String = digests
        .iter()
        .map(|d| format!("  - sha256: {}\n    from: 0\n", d.to_string().repeat(64)))
        .collect();
    std::fs::write(
        root.join(".yidam/catalog/feed.md"),
        format!(
            "---\nname: feed\ndescription: A feed.\nobtained: true\nttl_days: 30\nlocation:\n  \
             - kind: url\n    value: https://example.org/feed\nartifacts:\n{records}---\n\n# Feed\n"
        ),
    )
    .unwrap();
    std::fs::write(
        root.join(".yidam/corpus/concept/cites.yml"),
        "class: concept\nlabel: Cites\ndescription: See [feed](../../catalog/feed.md).\n",
    )
    .unwrap();
}

/// [`repo`], with a source on its second version since a node cited it.
fn versioned() -> tempfile::TempDir {
    let tmp = repo();
    let root = tmp.path();
    for (digests, at) in [
        (&['a'][..], "2026-01-02T00:00:00Z"),
        (&['a', 'b'][..], "2026-01-03T00:00:00Z"),
    ] {
        cite_versions(root, digests);
        git(root, &["add", "."]);
        git_at(root, &["commit", "-q", "-m", "refresh: the feed"], at);
    }
    tmp
}

/// The clock `id` of `yidam due --format json`.
fn clock(root: &Path, id: &str) -> serde_json::Value {
    let done = common::yidam()
        .args(["due", "--format", "json"])
        .current_dir(root)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&done.stdout).unwrap();
    let clocks = report["clocks"].as_array().unwrap();
    clocks.iter().find(|c| c["id"] == id).unwrap().clone()
}

/// The superseded clock reads what each entry held at each commit, from the log that dates it.
#[test]
fn a_source_with_two_versions_costs_no_second_read() {
    let tmp = versioned();
    let root = tmp.path();
    let detail = clock(root, "superseded")["detail"].to_string();
    assert!(
        detail.contains("1 node(s) cite 1 of 1 source(s)"),
        "{detail}"
    );
    assert_eq!(catalog_log_spawns(root, &["due"]), 1);
    assert_eq!(catalog_log_spawns(root, &["cycle"]), 1);
}

/// The first version's revision is lost, so nothing shows that the second followed it. Read
/// without it, the entry had one version and was superseded by nothing (#3138).
#[test]
fn a_source_with_a_lost_revision_is_not_one_with_no_new_version() {
    let tmp = versioned();
    let root = tmp.path();
    let first = common::git::out(root, &["rev-parse", "HEAD~:.yidam/catalog/feed.md"]);
    let object = format!(".git/objects/{}/{}", &first[..2], &first[2..]);
    std::fs::remove_file(root.join(object)).unwrap();
    let detail = clock(root, "superseded")["detail"].to_string();
    assert!(detail.contains("1 with no readable history"), "{detail}");
}

/// What rests on a citing node, end to end (#2874): both reports carry the rows, `cycle` hands
/// them to the act as targets, `--strict` fails on them, and they add no git process.
#[test]
fn a_conclusion_resting_on_a_reviewed_citation_is_owed() {
    let tmp = versioned();
    let root = tmp.path();
    let config = |body: &str| std::fs::write(root.join(".yidam/config.toml"), body).unwrap();
    let corpus = root.join(".yidam/corpus/concept");
    std::fs::write(
        corpus.join("rests.yml"),
        "class: concept\nlabel: Rests\nlinks:\n  - target: cites.yml\n    relationship: depends-on\n",
    )
    .unwrap();
    git(root, &["add", "."]);
    git_at(
        root,
        &["commit", "-q", "-m", "add: a conclusion"],
        "2026-01-04T00:00:00Z",
    );
    let cites = corpus.join("cites.yml");
    let read = std::fs::read_to_string(&cites).unwrap();
    std::fs::write(&cites, format!("{read}# read again\n")).unwrap();
    git(root, &["add", "."]);
    git_at(
        root,
        &["commit", "-q", "-m", "revise: the citation"],
        "2026-01-05T00:00:00Z",
    );

    config("[due]\nsuperseded_after = 0\n");
    assert_eq!(clock(root, "superseded")["state"], "ok");
    let without = spawned(root, &["due"]).len();
    config("[due]\nsuperseded_after = 0\nrests_on = [\"depends-on\"]\n");
    assert_eq!(spawned(root, &["due"]).len(), without);

    let due = common::run(root, &["due", "--format", "json"]).stdout;
    let due: serde_json::Value = serde_json::from_str(&due).unwrap();
    let row = clock(root, "superseded");
    assert_eq!(row["state"], "due", "{row}");
    assert!(row.get("subjects").is_none(), "{row}");
    let rests = ".yidam/corpus/concept/rests.yml";
    assert_eq!(row["dependents"][0]["node"], rests, "{row}");
    assert_eq!(
        row["dependents"][0]["path"],
        serde_json::json!([".yidam/corpus/concept/cites.yml", rests]),
        "{row}"
    );
    common::assert_prints(
        "due",
        [&due],
        &[
            "clocks[].dependents",
            "clocks[].dependents[].changed_days",
            "clocks[].dependents[].entry",
            "clocks[].dependents[].node",
            "clocks[].dependents[].path",
        ],
    );

    let cycle = common::run(root, &["cycle", "--format", "json"]).stdout;
    let cycle: serde_json::Value = serde_json::from_str(&cycle).unwrap();
    common::assert_prints(
        "cycle",
        [&cycle],
        &[
            "owed[].dependents",
            "owed[].dependents[].changed_days",
            "owed[].dependents[].entry",
            "owed[].dependents[].node",
            "owed[].dependents[].path",
        ],
    );
    let next = cycle["next"].as_array().unwrap();
    assert!(
        next.iter()
            .flat_map(|a| a["targets"].as_array().into_iter().flatten())
            .any(|t| t
                .as_str()
                .is_some_and(|t| t.starts_with(rests) && t.contains("rests on concept/cites"))),
        "{cycle}"
    );
    assert_eq!(common::run(root, &["due"]).code, 0);
    assert_eq!(common::run(root, &["due", "--strict"]).code, 1);
}

/// While a merge is open the ages are those of the commit about to be made, and the versions
/// are still `HEAD`'s. The two logs differ, so each is read.
#[test]
fn an_open_merge_dates_the_catalog_from_both_parents() {
    let tmp = versioned();
    let root = tmp.path();
    let trunk = out(root, &["branch", "--show-current"]);
    git(root, &["switch", "-q", "-c", "side"]);
    let entry = "---\nttl_days: 30\n---\n\n# From the side\n";
    std::fs::write(root.join(".yidam/catalog/side.md"), entry).unwrap();
    git(root, &["add", "."]);
    let args = ["commit", "-q", "-m", "establish: a side source"];
    git_at(root, &args, "2026-01-04T00:00:00Z");
    git(root, &["switch", "-q", &trunk]);
    git(root, &["merge", "-q", "--no-ff", "--no-commit", "side"]);

    let detail = clock(root, "catalog")["detail"].to_string();
    assert!(detail.contains("2 expired"), "{detail}");
    assert!(!detail.contains("no date to measure"), "{detail}");
    let detail = clock(root, "superseded")["detail"].to_string();
    assert!(
        detail.contains("1 node(s) cite 1 of 1 source(s)"),
        "{detail}"
    );
    assert_eq!(catalog_log_spawns(root, &["due"]), 2);
}

/// Every step of a plan is held to the same commit's table declarations, and reading them
/// checks out the whole catalog.
#[test]
fn a_dry_run_reads_the_catalog_once_however_many_steps_it_plans() {
    let tmp = repo();
    let root = tmp.path();
    let manifest = ["one", "two", "three"].map(|step| {
        format!(
            "[capability.{step}]\nkind = \"calculator\"\nrun = [\"true\"]\n\
             reads = [\"data/**\"]\nwrites = [\".yidam/catalog/{step}.md\"]\n\
             verb = \"compute\"\n"
        )
    });
    std::fs::write(root.join(".yidam/capabilities.toml"), manifest.join("\n")).unwrap();
    std::fs::create_dir_all(root.join("data")).unwrap();
    std::fs::write(root.join("data/in.tsv"), "a\n1\n").unwrap();
    git(root, &["add", "."]);
    let args = ["commit", "-q", "-m", "establish: three steps"];
    git_at(root, &args, FIXTURE_DATE);

    for args in [&["run", "--dry-run"][..], &["cycle"][..]] {
        let spawned = spawned(root, args);
        let checkouts = |of: &str| {
            spawned
                .iter()
                .filter(|l| l.contains("git checkout-index") && l.contains(of))
                .count()
        };
        assert_eq!(checkouts("yidam-run-in-"), 3, "{args:?}: {spawned:#?}");
        assert_eq!(checkouts("yidam-run-catalog-"), 1, "{args:?}: {spawned:#?}");
    }
}

#[test]
fn a_cycle_reads_the_catalog_history_once() {
    let tmp = repo();
    assert_eq!(catalog_log_spawns(tmp.path(), &["cycle"]), 1);
}

#[test]
fn lint_and_due_each_read_it_once() {
    let tmp = repo();
    assert_eq!(catalog_log_spawns(tmp.path(), &["lint", "--warn"]), 1);
    assert_eq!(catalog_log_spawns(tmp.path(), &["due"]), 1);
}

/// Commit everything, with an author line that holds no date. `git log` prints an empty `%ad`
/// for such a commit, and `commit` will not write one.
fn commit_undated(root: &Path) {
    git(root, &["add", "."]);
    git_at(
        root,
        &["commit", "-q", "-m", "revise: undated"],
        FIXTURE_DATE,
    );
    let written = out(root, &["cat-file", "commit", "HEAD"]);
    let object: String = written
        .lines()
        .map(|line| match line.strip_prefix("author ") {
            Some(who) => format!("author {}>\n", who.split_once('>').unwrap().0),
            None => format!("{line}\n"),
        })
        .collect();
    let scratch = tempfile::TempDir::new().unwrap();
    let file = scratch.path().join("commit");
    std::fs::write(&file, object).unwrap();
    let args = ["hash-object", "-t", "commit", "-w", "--literally"];
    let sha = out(root, &[&args[..], &[file.to_str().unwrap()]].concat());
    git(root, &["update-ref", "HEAD", &sha]);
    assert_eq!(out(root, &["log", "-1", "--format=%ad"]), "");
}

/// A commit whose author date git cannot read dates none of its paths, and the first of them is
/// not taken for the date of the others (#2956).
#[test]
fn a_commit_without_an_author_date_dates_nothing() {
    let tmp = repo();
    let root = tmp.path();
    let write = |name: &str, text: &str| {
        let text = format!("---\nttl_days: 30\n---\n\n# {text}\n");
        std::fs::write(root.join(".yidam/catalog").join(name), text).unwrap();
    };
    write("a.md", "One");
    write("b.md", "One");
    git(root, &["add", "."]);
    let args = ["commit", "-q", "-m", "revise: two sources"];
    git_at(root, &args, "2026-01-02T00:00:00Z");
    write("a.md", "Two");
    write("b.md", "Two");
    write("c.md", "New");
    write("d.md", "New");
    commit_undated(root);

    let done = common::yidam()
        .args(["lint", "--warn", "--format", "json"])
        .current_dir(root)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&done.stdout).unwrap();
    let checks = report["checks"].as_array().unwrap();
    let check = checks.iter().find(|c| c["id"] == "catalog-expired");
    let found: Vec<(&str, &str)> = check.unwrap()["violations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v["node"].as_str().unwrap(), v["detail"].as_str().unwrap()))
        .collect();
    let starts = [
        ("a.md", "retrieved 2026-01-02 (from git), "),
        ("b.md", "retrieved 2026-01-02 (from git), "),
        ("c.md", "declares a 30-day TTL and nothing records"),
        ("d.md", "declares a 30-day TTL and nothing records"),
    ];
    assert_eq!(found.len(), starts.len(), "{found:?}");
    for ((node, detail), (name, start)) in found.iter().zip(starts) {
        assert!(node.ends_with(name), "{found:?}");
        assert!(detail.starts_with(start), "{found:?}");
    }
}
