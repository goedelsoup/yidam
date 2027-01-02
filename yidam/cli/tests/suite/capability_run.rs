//! `yidam run` — the first code path in this repository that can author a `compute:` commit.
//!
//! `prelude/GRAPH.md` closes the commit vocabulary and four of its operational verbs named
//! acts nothing could perform. What makes this a vertical slice rather than a format is that
//! everything below runs the real binary against a real corpus and reads the commits it
//! wrote: a manifest with no executor would pass a schema test while asserting nothing.
//!
//! # Discovered, not listed
//!
//! Every test that runs a capability reads the declared set out of the example's own
//! manifest. A suite naming `travel-tier` in nine places would stop covering a second
//! capability the day one is declared, without ever going red — the guard-list shape #448
//! found, and the one #472 is explicitly written against.
//!
//! Discovery has the failure one level up, which is that a predicate matching nothing passes
//! everything. [`an_example_declares_a_capability_for_these_tests_to_run`] is what closes it
//! and is the test to fix first if this suite ever goes quiet.

use crate::common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use common::{examples, kind_spellings, Example};

/// One capability, in the four fields this file needs of it.
#[derive(serde::Deserialize, Default)]
struct Declared {
    #[serde(default)]
    after: Vec<String>,
    #[serde(default)]
    verb: String,
    #[serde(default)]
    reads: Vec<String>,
    /// `run`, kept as TOML because all this file asks of it is which arm it is.
    ///
    /// Not [`yidam::capabilities::Run`], deliberately. That type is the thing under test in
    /// the typed section below, and a discovery function that decided what to run by deserializing
    /// it would skip exactly the steps that type got wrong.
    #[serde(default)]
    run: Option<toml::Value>,
}

impl Declared {
    /// Whether this step declares the typed arm — `run` as a table rather than as argv.
    ///
    /// The same distinction [`yidam::capabilities::Run`]'s own deserializer draws, and drawn
    /// here by the shape of the TOML for the reason its doc comment gives: array versus table is a
    /// difference a reader can see.
    fn typed(&self) -> bool {
        matches!(self.run, Some(toml::Value::Table(_)))
    }

    /// Whether the binary under test can invoke this step at all.
    ///
    /// **This is what keeps `examples/streamflow`'s typed calculator out of the loops below in the
    /// build that cannot run it**, and it is a filter rather than a per-test skip on purpose: every
    /// loop in this file draws from one discovery function, so one answer here is one answer
    /// everywhere. What that costs is a suite narrowed in the light build, which is why
    /// [`a_typed_capability_is_shipped_and_is_run_in_one_build_and_declined_in_the_other`] exists.
    fn runnable_here(&self) -> bool {
        cfg!(feature = "calculators-gluon") || !self.typed()
    }
}

/// The capabilities an example declares, read from its manifest.
fn declared(corpus: &Path) -> BTreeMap<String, Declared> {
    #[derive(serde::Deserialize, Default)]
    struct Manifest {
        #[serde(default)]
        capability: BTreeMap<String, Declared>,
    }
    let Ok(text) = std::fs::read_to_string(corpus.join(".yidam/capabilities.toml")) else {
        return BTreeMap::new();
    };
    toml::from_str::<Manifest>(&text)
        .unwrap_or_default()
        .capability
}

/// Every `(example, step, declaration)` this repository ships, materialized one corpus at a time.
///
/// Unfiltered — including the steps this build cannot run. Only the guard test wants those; every
/// loop that invokes `yidam run` goes through [`every_capability`].
fn every_declared_capability() -> Vec<(String, String, Declared)> {
    let mut all = Vec::new();
    for name in examples() {
        let e = Example::materialize(&name);
        for (step, d) in declared(&e.path()) {
            all.push((name.clone(), step, d));
        }
    }
    all
}

/// Every `(example, step)` this repository ships **that this build can invoke**.
///
/// See [`Declared::runnable_here`] for what is left out and what asserts that it was.
fn every_capability() -> Vec<(String, String)> {
    every_declared_capability()
        .into_iter()
        .filter(|(_, _, d)| d.runnable_here())
        .map(|(example, step, _)| (example, step))
        .collect()
}

/// Every `(example, step)` this build can invoke **whose `run` is an argv**.
///
/// For the two tests that assert about `$YIDAM_GRAPH` by swapping a step's script for a probe.
/// That mutation is a string replacement on `run    = ["sh", …]`, so on a typed declaration it
/// silently does nothing and the step runs its own calculator instead — which reads as the probe
/// having written nothing. The typed arm is handed the same resolved corpus, but through
/// `marshal::project` and not through an environment variable, so it is not what those tests are
/// about; `marshal`'s own `a_link_arrives_resolved_and_a_target_that_is_no_node_says_so` is.
fn every_argv_capability() -> Vec<(String, String)> {
    every_declared_capability()
        .into_iter()
        .filter(|(_, _, d)| d.runnable_here() && !d.typed())
        .map(|(example, step, _)| (example, step))
        .collect()
}

/// Every `(example, step)` that nothing else declares itself `after`.
///
/// The verb mutations below need one of these and cannot use any capability. Making a step
/// epistemic changes where its commit goes, and a step something waits for **cannot** be
/// epistemic at all: the manifest refuses the pair, because what an epistemic run writes lands
/// on `propose/<head>` and is not in the tree a dependent would be materialized from. Mutating
/// an upstream would therefore assert something about the manifest's dependency rule rather
/// than about the route.
///
/// Discovered like everything else here. A corpus whose capabilities were all upstream of one
/// another would yield exactly one terminal step. An empty list is a panic here, so a loop over
/// the result cannot run zero times and pass having asserted nothing.
fn every_terminal_capability() -> Vec<(String, String)> {
    let mut all = Vec::new();
    for name in examples() {
        let e = Example::materialize(&name);
        let caps = declared(&e.path());
        let waited_for: BTreeSet<&str> = caps
            .values()
            .flat_map(|c| c.after.iter().map(String::as_str))
            .collect();
        for (step, d) in &caps {
            // `waited_for` is computed over every declaration and the filter applied after, so a
            // step upstream of one this build cannot run is still upstream. The dependency graph
            // is the corpus's and not this build's.
            if !waited_for.contains(step.as_str()) && d.runnable_here() {
                all.push((name.clone(), step.clone()));
            }
        }
    }
    assert!(
        !all.is_empty(),
        "no example declares a terminal capability, so the tests that walk them assert nothing"
    );
    all
}

use common::git::out as git;

/// Every file under `root` except git's own, by relative path.
///
/// The working-tree comparison is over bytes and over the *set* of paths, because the two
/// failures are different: a run that rewrote a node and a run that dropped a scratch file
/// beside it are both "the working tree moved" and only one of them is visible in a diff of
/// files that exist in both snapshots.
fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| e.file_name() != std::ffi::OsStr::new(".git") || e.depth() == 0)
    {
        let entry = entry.unwrap();
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .to_string();
        out.insert(rel, std::fs::read(entry.path()).unwrap());
    }
    out
}

/// The guard on the discovery above: a suite that runs nothing passes everything.
#[test]
fn an_example_declares_a_capability_for_these_tests_to_run() {
    let found = every_capability();
    assert!(
        !found.is_empty(),
        "no example declares a capability, so every test in this file is vacuous. \
         `.yidam/capabilities.toml` must be git-tracked — an untracked file under \
         `examples/*/.yidam/` is invisible to `Example::materialize`, which builds its \
         tree from `git ls-files`"
    );
}

/// The definition of done's first two bullets, over whatever is declared.
#[test]
fn a_run_lands_a_commit_the_vocabulary_gate_accepts() {
    for (example, step) in every_capability() {
        let e = Example::materialize(&example);
        let before = git(&e.path(), &["rev-parse", "HEAD"]);

        let (out, err, code) = e.run(&["run", &step]);
        assert_eq!(
            code, 0,
            "`yidam run {step}` failed in {example}:\n{out}{err}"
        );

        let after = git(&e.path(), &["rev-parse", "HEAD"]);
        assert_ne!(before, after, "`{step}` landed no commit in {example}");

        let subject = git(&e.path(), &["log", "-1", "--format=%s"]);
        assert!(
            subject.starts_with("compute: "),
            "`{subject}` is the commit a calculator wrote and does not lead with `compute:`"
        );

        // Asked of the gate rather than of the vocabulary constant, because the gate is what a
        // derived repository runs over its whole log — and `unrecognized-verb` is warn
        // severity, so a subject outside the vocabulary leaves the exit code at zero. The
        // finding is the answer here; the exit code is not.
        let (out, err, code) = e.run(&["lint", "--commits", "--format", "json"]);
        assert_eq!(
            code, 0,
            "`lint --commits` failed after `{step}`:\n{out}{err}"
        );
        let report: serde_json::Value = serde_json::from_str(&out).unwrap();
        let unrecognized = report["checks"]
            .as_array()
            .expect("lint checks")
            .iter()
            .find(|c| c["id"] == "unrecognized-verb")
            .expect("the vocabulary check ran");
        assert_eq!(
            unrecognized["violations"].as_array().map(Vec::len),
            Some(0),
            "`{subject}` is reported off-vocabulary: {}",
            unrecognized["violations"]
        );
    }
}

/// The invariant RFC-0026 §2 states, asserted through the classifier the CLI ships rather
/// than by re-deciding here what an epistemic verb is.
///
/// *"A run authors operational commits directly. Every epistemic commit it produces goes to a
/// proposal branch, and nothing merges itself."* On the baseline there is nothing to permit:
/// every commit a run wrote is operational, and the manifest that licensed it could not have
/// declared otherwise.
#[test]
fn no_commit_a_run_wrote_on_the_baseline_is_epistemic() {
    for (example, step) in every_capability() {
        let e = Example::materialize(&example);
        assert_eq!(e.run(&["run", &step]).2, 0);

        let authored = git(&e.path(), &["log", "--author=run@yidam", "--format=%H"]);
        let by_a_run: Vec<&str> = authored.lines().collect();
        assert!(
            !by_a_run.is_empty(),
            "no commit on the baseline is authored by a run, so this asserts nothing — \
             either the author changed or nothing was landed"
        );

        let (out, _, code) = e.run(&["log", "--format", "json"]);
        assert_eq!(code, 0);
        let report: serde_json::Value = serde_json::from_str(&out).unwrap();
        let entries = report["entries"].as_array().expect("log entries");
        for hash in &by_a_run {
            let entry = entries
                .iter()
                .find(|e| e["hash"] == *hash)
                .unwrap_or_else(|| panic!("{hash} is not in `yidam log`"));
            assert_eq!(
                entry["kind"], "operational",
                "a run wrote {hash} — {} — and it classifies as epistemic",
                entry["subject"]
            );
        }
    }
}

/// The bullet that is tested by running rather than by reading: against a **dirty** tree,
/// diffing before and after.
///
/// Tracked-and-modified, staged, and untracked all at once, because a command that touched
/// the index would be invisible to a check that only compared file bytes.
#[test]
fn a_run_leaves_a_dirty_working_tree_exactly_as_it_found_it() {
    for (example, step) in every_capability() {
        let e = Example::materialize(&example);
        let root = e.path();

        std::fs::write(
            root.join("README.md"),
            "an edit nobody asked this command to keep\n",
        )
        .unwrap();
        std::fs::write(root.join("scratch.txt"), "untracked\n").unwrap();
        std::fs::write(root.join("staged.txt"), "staged\n").unwrap();
        git(&root, &["add", "staged.txt"]);

        let before = tree(&root);
        let index_before = git(&root, &["status", "--porcelain"]);

        let (out, err, code) = e.run(&["run", &step]);
        assert_eq!(code, 0, "{out}{err}");

        assert_eq!(
            tree(&root),
            before,
            "`yidam run {step}` changed the working tree of {example}"
        );
        assert_eq!(
            git(
                &root,
                &[
                    "status",
                    "--porcelain",
                    "--",
                    ":!.yidam/computed",
                    ":!.yidam/runs"
                ]
            ),
            index_before,
            "`yidam run {step}` changed the index of {example}"
        );
    }
}

/// `format_version` in the receipt from this first commit, not added later.
///
/// The order is the bullet. A field added after release strands every producer already
/// shipped: a consumer reading it crashes against the binary that never wrote it.
#[test]
fn the_receipt_carries_a_format_version_and_the_commit_it_was_computed_from() {
    for (example, step) in every_capability() {
        let e = Example::materialize(&example);
        assert_eq!(e.run(&["run", &step]).2, 0);

        let path = format!(".yidam/runs/{step}.yml");
        // The commit this step's inputs were materialized from, which is the parent of its own
        // commit and **not** the HEAD the command was invoked at. A step that waits for another
        // is computed from the tree its dependency just landed, so pinning the pre-run HEAD
        // here would assert that dependencies do not work.
        let landed = git(&e.path(), &["log", "-1", "--format=%H", "--", &path]);
        let input = git(&e.path(), &["rev-parse", &format!("{landed}^")]);
        let text = git(&e.path(), &["show", &format!("HEAD:{path}")]);
        let r: yidam_core::yaml::Value = yidam_core::yaml::from_str(&text)
            .unwrap_or_else(|err| panic!("{path} in {example} is not YAML: {err}"));

        assert_eq!(
            r["format_version"].as_u64(),
            Some(3),
            "{path} carries no format_version"
        );
        assert_eq!(
            r["input"]["commit"].as_str(),
            Some(input.as_str()),
            "{path} in {example} names a commit other than the one its own commit was built \
             on, so the receipt is provenance for a tree the step did not read"
        );
        assert!(
            r["input"]["files"]
                .as_sequence()
                .is_some_and(|f| !f.is_empty()),
            "{path} records no input files, so it is provenance for nothing"
        );
        assert!(
            r["outputs"].as_sequence().is_some_and(|o| !o.is_empty()),
            "{path} records no outputs"
        );
    }
}

/// The report contract, on the same terms as every other surface.
#[test]
fn the_json_report_carries_the_envelope_every_other_report_carries() {
    for (example, step) in every_capability() {
        let e = Example::materialize(&example);
        let (out, err, code) = e.run(&["run", &step, "--format", "json"]);
        assert_eq!(code, 0, "{out}{err}");
        let v: serde_json::Value =
            serde_json::from_str(&out).unwrap_or_else(|e| panic!("not JSON: {e}\n{out}"));
        assert_eq!(v["format_version"], "1");
        assert!(v["yidam"]["version"].is_string());
        assert!(v["root"].is_string());
        assert_eq!(v["requested"], step.as_str());

        // The step asked for is in the plan, and so is everything it waits for. A report
        // carrying only what was named would be describing a different act from the one the
        // command performed.
        let steps = v["steps"].as_array().expect("a plan");
        let planned: Vec<&str> = steps.iter().filter_map(|s| s["step"].as_str()).collect();
        assert!(planned.contains(&step.as_str()), "{out}");

        let asked = steps
            .iter()
            .find(|s| s["step"] == step.as_str())
            .expect("the step asked for");
        assert_eq!(asked["verb"], "compute");
        assert_eq!(asked["route"], "branch");
        assert!(asked["committed"]["commit"].is_string(), "{asked}");
        assert!(asked["receipt"].is_string(), "{asked}");
    }
}

/// The whole of a run's report, held to `report.schema.json` (#2747): a run that committed, one
/// that found everything fresh, and one that reproduced a receipt and wrote a note.
fn hold_capability_run_reports() {
    let e = Example::materialize_runnable("streamflow");
    let json = |args: &[&str]| -> serde_json::Value {
        let (out, err, code) = e.run(&[args, &["--format", "json"]].concat());
        assert_eq!(code, 0, "{out}{err}");
        serde_json::from_str(&out).unwrap()
    };
    let first = json(&["run"]);
    settle(&e);
    let fresh = json(&["run"]);
    with_ageing(&e, "travel-tier", 0);
    settle(&e);
    let noted = json(&["run", "travel-tier"]);
    // Nothing is committed, so a dry run plans every step and cannot say how fresh the last is.
    let staged = Example::materialize_runnable("streamflow");
    let (planned, err, code) = staged.run(&["run", "--dry-run", "--format", "json"]);
    assert_eq!(code, 0, "{planned}{err}");
    let planned = serde_json::from_str(&planned).unwrap();
    // A step nothing waits for, under an epistemic verb, whose result is a proposal.
    with_verb(&e, "disclosure-envelope", "revise");
    let proposed = json(&["run", "disclosure-envelope"]);
    let docs = [&first, &fresh, &noted, &planned, &proposed];
    common::assert_emits("run", docs, &[]);
    // The typed step is the one here that writes to stderr, and only a build with Gluon runs it.
    // Every build prints the key, null where a step wrote nothing.
    let unreached: &[&str] = match cfg!(feature = "calculators-gluon") {
        true => &[],
        false => &["run_step.step_stderr"],
    };
    common::assert_shape("run", docs, unreached);
}

#[test]
#[cfg(not(feature = "calculators-gluon"))]
fn a_run_reports_what_the_contract_declares() {
    hold_capability_run_reports();
}

/// The same in a build with Gluon. The name is this build's own, so a pull request runs it
/// (`feature_tests.rs`).
#[test]
#[cfg(feature = "calculators-gluon")]
fn a_run_with_gluon_reports_what_the_contract_declares() {
    hold_capability_run_reports();
}

/// A re-run against an unchanged corpus records that nothing happened by writing nothing.
#[test]
fn a_second_run_against_an_unchanged_corpus_writes_no_commit() {
    for (example, step) in every_capability() {
        let e = Example::materialize(&example);
        assert_eq!(e.run(&["run", &step]).2, 0);
        let after_first = git(&e.path(), &["rev-parse", "HEAD"]);

        let (out, err, code) = e.run(&["run", &step]);
        assert_eq!(code, 0, "{out}{err}");
        assert_eq!(
            git(&e.path(), &["rev-parse", "HEAD"]),
            after_first,
            "a second `run {step}` in {example} wrote a commit, so the log records how often \
             somebody ran the command rather than what changed"
        );
    }
}

/// `writes` is load-bearing rather than documentation — RFC-0026 §4.
///
/// Built by mutation rather than by a fixture manifest: the step that overreaches is the one
/// the example actually declares, edited to write one file more, so the refusal is shown
/// against the real path and not against a case invented to be refused.
#[test]
fn a_step_that_writes_outside_its_declaration_is_refused_and_lands_nothing() {
    for (example, step) in every_capability() {
        let e = Example::materialize(&example);
        let root = e.path();

        let script = root.join(format!(".yidam/capabilities/{step}.sh"));
        if !script.exists() {
            continue; // a capability implemented some other way; #472 generalises this
        }
        let mut text = std::fs::read_to_string(&script).unwrap();
        text.push_str(
            "mkdir -p \"$YIDAM_OUT/docs\"\nprintf 'overreach\\n' > \"$YIDAM_OUT/docs/oops.md\"\n",
        );
        std::fs::write(&script, text).unwrap();
        git(
            &root,
            &[
                "commit",
                "-qam",
                "fix: the step now writes where it may not",
            ],
        );
        let before = git(&root, &["rev-parse", "HEAD"]);

        let (out, err, code) = e.run(&["run", &step]);
        assert_ne!(code, 0, "an overreaching `{step}` was accepted:\n{out}");
        assert!(
            err.contains("docs/oops.md") && err.contains("declared"),
            "the refusal names neither what was written nor what was declared:\n{err}"
        );

        // The refused step landed nothing, and neither did the plan it was in: an upstream
        // this step comes `after` finished, and is discarded with it (RFC-0067 §4).
        assert!(
            err.contains("nothing in this plan was landed"),
            "the refusal does not say the plan landed nothing:\n{err}"
        );
        assert_eq!(
            git(&root, &["rev-parse", "HEAD"]),
            before,
            "a refused `{step}` in {example} left the branch moved"
        );
    }
}

// ── what #472 added ───────────────────────────────────────────────────────────

/// Dependency order, asserted through what the downstream step read.
///
/// The claim is not that the report printed the steps in an order — it is that the downstream
/// step was materialized from a tree that **held its upstream's output**, which is the whole
/// of what `after` buys. The plan lands as one commit per verb run (RFC-0067), so the evidence
/// is the receipts: a file the upstream wrote is in the downstream's `input.files`, with the
/// digest the upstream's receipt gives it — and the plan moved the branch once, past a commit
/// whose parent is the one it started from.
#[test]
fn a_dependent_step_runs_against_what_its_dependency_wrote() {
    for name in examples() {
        let e = Example::materialize_runnable(&name);
        let caps = declared(&e.path());
        let dependents: Vec<(&String, &String)> = caps
            .iter()
            .flat_map(|(step, c)| c.after.iter().map(move |dep| (step, dep)))
            .collect();
        if dependents.is_empty() {
            continue;
        }
        let genesis = git(&e.path(), &["rev-parse", "HEAD"]);
        let moves_before = branch_moves(&e.path());
        let (out, err, code) = e.run(&["run"]);
        assert_eq!(code, 0, "`yidam run` failed in {name}:\n{out}{err}");
        assert_eq!(
            branch_moves(&e.path()),
            moves_before + 1,
            "the plan did not move the branch exactly once in {name}"
        );

        let receipt = |s: &str| -> yidam_core::yaml::Value {
            let text = git(&e.path(), &["show", &format!("HEAD:.yidam/runs/{s}.yml")]);
            yidam_core::yaml::from_str(&text).unwrap_or_else(|e| panic!("`{s}`'s receipt: {e}"))
        };
        let files = |r: &yidam_core::yaml::Value, key: &str| -> Vec<(String, String)> {
            let list = match key {
                "outputs" => &r["outputs"],
                _ => &r["input"]["files"],
            };
            list.as_sequence()
                .into_iter()
                .flatten()
                .map(|f| {
                    (
                        f["path"].as_str().unwrap_or_default().to_string(),
                        f["sha256"].as_str().unwrap_or_default().to_string(),
                    )
                })
                .collect()
        };
        for (step, dep) in dependents {
            let read = files(&receipt(step), "input");
            let wrote = files(&receipt(dep), "outputs");
            assert!(
                wrote.iter().any(|w| read.contains(w)),
                "`{step}` read nothing `{dep}` wrote in {name}, so it was computed from a tree \
                 that did not hold what it declares it reads:\nread {read:?}\nwrote {wrote:?}"
            );
        }
        // Every commit the plan landed is one group, built on the one before it, from where
        // the plan began: walking first parents back from HEAD reaches genesis through exactly
        // the commits the range holds, and none of them merges anything.
        let landed = git(&e.path(), &["rev-list", &format!("{genesis}..HEAD")]);
        assert!(!landed.is_empty(), "the plan landed nothing in {name}");
        let chain = git(
            &e.path(),
            &[
                "rev-list",
                "--first-parent",
                "--no-merges",
                &format!("{genesis}..HEAD"),
            ],
        );
        assert_eq!(
            chain, landed,
            "the plan's commits are not one chain on where it began in {name}"
        );
        let oldest = landed.lines().last().expect("a landed commit");
        assert_eq!(
            git(&e.path(), &["rev-parse", &format!("{oldest}^")]),
            genesis,
            "the plan's first commit is not built on where it began in {name}"
        );
    }
}

/// A plan whose every landing step is one verb lands one commit (RFC-0067 §2), whose body
/// names every step it carries.
#[test]
fn a_plan_of_one_verb_lands_one_commit() {
    let mut exercised = 0;
    for name in examples() {
        let e = Example::materialize_runnable(&name);
        let caps = declared(&e.path());
        // `compute` is operational, so a plan of nothing else is one group.
        if caps.len() < 2
            || caps
                .values()
                .any(|c| c.verb != "compute" || !c.runnable_here())
        {
            continue;
        }
        let genesis = git(&e.path(), &["rev-parse", "HEAD"]);
        let (out, err, code) = e.run(&["run"]);
        assert_eq!(code, 0, "`yidam run` failed in {name}:\n{out}{err}");
        let landed = git(&e.path(), &["rev-list", &format!("{genesis}..HEAD")]);
        assert_eq!(
            landed.lines().count(),
            1,
            "a plan of one verb landed more than one commit in {name}:\n{landed}"
        );
        let body = git(&e.path(), &["log", "-1", "--format=%B"]);
        for step in caps.keys() {
            assert!(
                body.contains(&format!("({step}):")) || body.contains(&format!(": {step} ")),
                "the commit does not name `{step}` in {name}:\n{body}"
            );
        }
        assert!(
            out.contains("1 commit(s) written."),
            "the summary counts commits by step in {name}:\n{out}"
        );
        exercised += 1;
    }
    // Without this the filter above could skip every example and the test would pass having
    // run nothing.
    assert!(
        exercised > 0,
        "no example declares a plan of two or more runnable `compute` steps, so nothing here \
         was asserted"
    );
}

/// How many times the checked-out branch has moved, read from its reflog.
fn branch_moves(root: &Path) -> usize {
    let branch = git(root, &["symbolic-ref", "--short", "HEAD"]);
    git(
        root,
        &[
            "reflog",
            "show",
            "--format=%H",
            &format!("refs/heads/{branch}"),
        ],
    )
    .lines()
    .count()
}

/// A step with another verb ends the group before it (RFC-0067 §2), and the commit it lands
/// is built on the group's, so the branch still moves once, from where the plan began.
#[test]
fn a_change_of_verb_lands_a_commit_per_verb_run() {
    let e = Example::materialize_runnable("streamflow");
    with_verb(&e, "disclosure-envelope", "reconcile");
    common::git::git(
        &e.path(),
        &["commit", "-qam", "fix: the envelope reconciles"],
    );
    let genesis = git(&e.path(), &["rev-parse", "HEAD"]);
    let (out, err, code) = e.run(&["run", "disclosure-envelope"]);
    assert_eq!(code, 0, "{out}{err}");
    let log = git(
        &e.path(),
        &[
            "log",
            "--reverse",
            "--format=%s",
            &format!("{genesis}..HEAD"),
        ],
    );
    let subjects: Vec<&str> = log.lines().collect();
    assert_eq!(subjects.len(), 2, "{log}");
    assert!(subjects[0].starts_with("compute: travel-tier — "), "{log}");
    assert!(
        subjects[1].starts_with("reconcile: disclosure-envelope — "),
        "{log}"
    );
    // The reconcile step names the compute commit as its input, which is on the branch.
    let receipt = git(
        &e.path(),
        &["show", "HEAD:.yidam/runs/disclosure-envelope.yml"],
    );
    let first = git(&e.path(), &["rev-parse", "HEAD^"]);
    assert!(receipt.contains(&first), "{receipt}");
    assert_eq!(git(&e.path(), &["rev-parse", "HEAD~2"]), genesis);
}

/// Asking for one step brings what it waits for up to date first.
///
/// Against a corpus where nothing has run, which is the case that would otherwise fail at
/// `materialize` — a dependent's declared `reads` resolve to a file only its dependency writes.
#[test]
fn asking_for_a_dependent_step_runs_its_dependency_first() {
    for name in examples() {
        let e = Example::materialize(&name);
        let caps = declared(&e.path());
        let Some((step, deps)) = caps
            .iter()
            .find(|(_, c)| !c.after.is_empty())
            .map(|(s, c)| (s.clone(), c.after.clone()))
        else {
            continue;
        };

        let genesis = git(&e.path(), &["rev-parse", "HEAD"]);
        let (out, err, code) = e.run(&["run", &step]);
        assert_eq!(code, 0, "`yidam run {step}` failed in {name}:\n{out}{err}");

        let log = git(
            &e.path(),
            &["log", "--format=%s", &format!("{genesis}..HEAD")],
        );
        for dep in deps {
            assert!(
                common::git::succeeded(
                    &e.path(),
                    &["cat-file", "-e", &format!("HEAD:.yidam/runs/{dep}.yml")]
                ),
                "`yidam run {step}` landed no receipt for `{dep}`, which it declares it comes \
                 after:\n{log}"
            );
        }
    }
}

/// A fresh step is skipped and a stale one is re-run, and the report says which and why.
#[test]
fn the_report_says_which_steps_were_fresh_and_which_were_stale() {
    for name in examples() {
        let e = Example::materialize_runnable(&name);
        if declared(&e.path()).is_empty() {
            continue;
        }
        let (out, err, code) = e.run(&["run", "--format", "json"]);
        assert_eq!(code, 0, "{out}{err}");
        let first: serde_json::Value = serde_json::from_str(&out).unwrap();
        let steps = first["steps"].as_array().expect("a plan");
        assert!(!steps.is_empty(), "{out}");
        for s in steps {
            assert_eq!(s["freshness"], "stale", "nothing has run yet: {s}");
            assert_eq!(s["outcome"], "ran", "{s}");
            assert!(
                s["because"].as_str().is_some_and(|w| !w.is_empty()),
                "a verdict with no reason: {s}"
            );
        }

        // And again, against the corpus those commits left behind.
        let (out, err, code) = e.run(&["run", "--format", "json"]);
        assert_eq!(code, 0, "{out}{err}");
        let second: serde_json::Value = serde_json::from_str(&out).unwrap();
        for s in second["steps"].as_array().expect("a plan") {
            assert_eq!(
                s["freshness"], "fresh",
                "a second run against an unchanged corpus found a step stale: {s}"
            );
            assert_eq!(
                s["outcome"], "skipped",
                "a fresh step was invoked anyway: {s}"
            );
        }
        assert_eq!(second["ran"], 0, "{out}");
        assert_eq!(second["committed"], 0, "{out}");
    }
}

/// A receipt recorded under format 2 is stale for its format, and one run re-records it (#991).
///
/// Format 2 hashed the input state over YAML, and no input state hashed then can be recomputed.
/// The receipt here keeps the input state this build wrote and says `format_version: 2`, so the
/// only thing old about it is the format: a reader that compared input states first would call
/// it fresh, and one that did not know about formats would blame moved inputs. Neither is right.
#[test]
fn a_format_2_receipt_is_stale_for_its_format_and_re_recorded_once() {
    let e = Example::materialize_runnable("streamflow");
    let root = e.path();
    let (out, err, code) = e.run(&["run"]);
    assert_eq!(code, 0, "{out}{err}");
    // A run commits without touching the checkout, so the tree is brought up to it first.
    git(
        &root,
        &[
            "restore",
            "--source=HEAD",
            "--worktree",
            "--staged",
            "--",
            ".",
        ],
    );
    let receipts: Vec<String> = git(
        &root,
        &["ls-tree", "-r", "--name-only", "HEAD", ".yidam/runs/"],
    )
    .lines()
    .map(str::to_string)
    .collect();
    assert!(!receipts.is_empty());
    let aged = &receipts[0];
    let text = git(&root, &["show", &format!("HEAD:{aged}")]);
    let old = text.replacen("format_version: 3\n", "format_version: 2\n", 1);
    assert_ne!(old, text, "{aged} is not a format-3 receipt:\n{text}");
    std::fs::write(root.join(aged), old).unwrap();
    git(&root, &["add", "--", aged]);
    git(
        &root,
        &[
            "commit",
            "-q",
            "-m",
            "compute: a receipt from an older yidam",
        ],
    );
    let step = aged
        .trim_start_matches(".yidam/runs/")
        .trim_end_matches(".yml");

    let (out, err, code) = e.run(&["run", "--dry-run", "--format", "json"]);
    assert_eq!(code, 0, "{out}{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let row = v["steps"]
        .as_array()
        .expect("a plan")
        .iter()
        .find(|s| s["step"] == step)
        .unwrap_or_else(|| panic!("no `{step}` in {out}"))
        .clone();
    assert_eq!(row["freshness"], "stale", "{row}");
    assert!(
        row["because"]
            .as_str()
            .is_some_and(|w| w.contains("receipt format 2")),
        "the reason is not the format: {row}"
    );

    let before = git(&root, &["rev-parse", "HEAD"]);
    let (out, err, code) = e.run(&["run"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_ne!(
        git(&root, &["rev-parse", "HEAD"]),
        before,
        "nothing was re-recorded"
    );
    let again = git(&root, &["show", &format!("HEAD:{aged}")]);
    assert!(again.starts_with("format_version: 3\n"), "{again}");
    let settled = git(&root, &["rev-parse", "HEAD"]);
    let (out, err, code) = e.run(&["run"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        git(&root, &["rev-parse", "HEAD"]),
        settled,
        "re-recorded twice"
    );
}

/// Commit `path` with `edit` applied to what HEAD holds, and return the text committed.
fn commit_edited(root: &Path, path: &str, edit: impl Fn(&str) -> String) -> String {
    let text = git(root, &["show", &format!("HEAD:{path}")]);
    let edited = edit(&text);
    assert_ne!(edited, text, "the edit matched nothing in {path}:\n{text}");
    std::fs::write(root.join(path), &edited).unwrap();
    git(root, &["add", "--", path]);
    let subject = "compute: a receipt from another yidam";
    git(root, &["commit", "-q", "-m", subject]);
    edited
}

/// What a later yidam might have written: another number, a key this one has not heard of, a
/// `format` that is no number (#3336), and the input state as it was or hashed another way.
fn in_format_4(text: &str, moved: bool) -> String {
    let added = "format_version: 4\nby: later\nformat: pdf\n";
    let later = text.replacen("format_version: 3\n", added, 1);
    match moved {
        true => later.replacen("input_state: ", "input_state: '0' #", 1),
        false => later,
    }
}

/// #3281: a receipt a later yidam wrote stops the run before any step, and is left as it is.
///
/// Asked with the same input state and with another, because the first used to read as fresh and
/// the second as moved. Another step of the plan is stale for its format, so a run that met the
/// later receipt partway would have moved the branch.
#[test]
fn a_receipt_in_a_later_format_stops_the_run_and_is_left_as_it_is() {
    let e = Example::materialize_runnable("streamflow");
    let root = e.path();
    settle(&e);
    sync_to_head(&e);
    let plan: Vec<String> = {
        let (out, err, code) = e.run(&["run", "--dry-run", "--format", "json"]);
        assert_eq!(code, 0, "{out}{err}");
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        let steps = v["steps"].as_array().expect("a plan");
        steps
            .iter()
            .map(|s| s["step"].as_str().unwrap().to_string())
            .collect()
    };
    let (first, last) = (&plan[0], &plan[plan.len() - 1]);
    assert_ne!(
        first, last,
        "one step cannot show that the others did not run"
    );
    let receipt = |step: &str| format!(".yidam/runs/{step}.yml");
    commit_edited(&root, &receipt(first), |t| {
        t.replacen("format_version: 3\n", "format_version: 2\n", 1)
    });
    let ours = git(&root, &["show", &format!("HEAD:{}", receipt(last))]);
    crate::intersect::pin_release(&root, crate::intersect::LATER);
    let install = format!("install {}", crate::intersect::LATER);

    for moved in [false, true] {
        let later = commit_edited(&root, &receipt(last), |_| in_format_4(&ours, moved));
        let before = git(&root, &["rev-parse", "HEAD"]);
        for args in [&["run"][..], &["run", last], &["run", "--dry-run"]] {
            let (out, err, code) = e.run(args);
            assert_eq!(code, 2, "{args:?}, moved {moved}: {out}{err}");
            let said = "is in format 4, and this yidam reads format 3";
            for wanted in ["nothing was run", &receipt(last), said, &install] {
                assert!(
                    err.contains(wanted),
                    "{args:?} does not say {wanted}: {err}"
                );
            }
        }
        assert_eq!(git(&root, &["rev-parse", "HEAD"]), before);
        assert_eq!(
            git(&root, &["show", &format!("HEAD:{}", receipt(last))]),
            later.trim_end()
        );

        // Neither reader calls the step fresh, nor sends anyone to `yidam run`.
        let check = doctor_check(&e, "computed");
        assert_eq!(check["verdict"], "warn", "{check}");
        let detail = check["detail"].as_str().unwrap();
        assert!(
            detail.contains(last) && detail.contains("in format 4"),
            "{detail}"
        );
        assert!(check["remedy"].is_null(), "{check}");
        let (out, err, _) = e.run(&["cycle", "--format", "json"]);
        let v: serde_json::Value =
            serde_json::from_str(&out).unwrap_or_else(|x| panic!("{x}{err}"));
        let unread = v["stale_steps_unread"].as_str().unwrap_or_default();
        assert!(unread.contains("in format 4"), "{v:#}");
        assert_eq!(v["stale_steps"].as_array().map(Vec::len), Some(0), "{v:#}");
    }
}

/// #3281: an epistemic step's receipt stands on the proposal for this head, and the branch holds
/// none. One a later yidam wrote there stops the run, and the proposal does not move.
#[test]
fn a_later_receipt_on_a_proposal_stops_the_run() {
    let (example, step) = every_terminal_capability().remove(0);
    let e = Example::materialize_runnable(&example);
    let root = e.path();
    with_verb(&e, &step, "establish");
    settle_until_the_branch_holds(&e);
    git(&root, &["stash", "-q", "--include-untracked"]);
    let branch = git(&root, &["rev-parse", "--abbrev-ref", "HEAD"]);
    let proposal = format!("propose/{}", git(&root, &["rev-parse", "--short", "HEAD"]));
    git(&root, &["switch", "-q", &proposal]);
    commit_edited(&root, &format!(".yidam/runs/{step}.yml"), |t| {
        in_format_4(t, true)
    });
    let tip = git(&root, &["rev-parse", "HEAD"]);
    git(&root, &["switch", "-q", &branch]);
    git(&root, &["stash", "pop", "-q"]);

    let (out, err, code) = e.run(&["run"]);
    assert_eq!(code, 2, "{out}{err}");
    assert!(
        err.contains(&format!("{proposal}:.yidam/runs/{step}.yml")),
        "{err}"
    );
    assert_eq!(git(&root, &["rev-parse", &proposal]), tip);
}

/// `--dry-run` plans and writes nothing — no commit, no ref, no file.
///
/// Every ref rather than just HEAD, because an epistemic step's commit would land on
/// `propose/*` and leave the branch exactly where a narrower check would look for it.
#[test]
fn a_dry_run_writes_nothing_at_all() {
    for name in examples() {
        let e = Example::materialize_runnable(&name);
        if declared(&e.path()).is_empty() {
            continue;
        }
        let root = e.path();
        let refs_before = git(&root, &["show-ref"]);
        let tree_before = tree(&root);
        let status_before = git(&root, &["status", "--porcelain"]);

        let (out, err, code) = e.run(&["run", "--dry-run"]);
        assert_eq!(code, 0, "a dry run failed in {name}:\n{out}{err}");

        assert_eq!(
            git(&root, &["show-ref"]),
            refs_before,
            "a dry run moved a ref in {name}"
        );
        assert_eq!(tree(&root), tree_before, "a dry run wrote a file in {name}");
        assert_eq!(
            git(&root, &["status", "--porcelain"]),
            status_before,
            "a dry run touched the index in {name}"
        );

        let report: serde_json::Value = {
            let (out, _, code) = e.run(&["run", "--dry-run", "--format", "json"]);
            assert_eq!(code, 0);
            serde_json::from_str(&out).unwrap()
        };
        assert_eq!(report["dry_run"], true, "{report}");
        for s in report["steps"].as_array().expect("a plan") {
            assert_ne!(s["outcome"], "ran", "a dry run invoked something: {s}");
            assert!(
                s["committed"].is_null(),
                "a dry run committed something: {s}"
            );
        }
    }
}

/// Every kind is declarable, and one this binary cannot invoke is refused before any of it runs.
///
/// Two properties, over every kind rather than over the one that was unrunnable when this was
/// written (#1027).
///
/// **Declarable.** The manifest parses whatever kind it names. A kind the enum lacked did not
/// get a named refusal, it got a parse error against the whole file — and a corpus reading a
/// published taxonomy of three cannot tell that from a typo. So the refusal must not be a parse
/// failure, and this asserts which one it is.
///
/// **Refused before anything runs.** The failure that is against is a partial run: a step this
/// binary cannot invoke, declared behind two calculators, would land two commits and then
/// refuse, leaving the corpus advanced by a run that never had a chance of finishing. So the
/// evidence is that HEAD did not move — not merely that the exit code was nonzero.
///
/// Which kinds are executable is the binary's answer, not this test's. A kind that runs is
/// held to having run; a kind that is refused is held to a refusal naming the step and the
/// kind. The day feature engineering becomes executable, this test moves with it.
#[test]
fn every_kind_is_declarable_and_an_unrunnable_one_is_refused_before_anything_runs() {
    for name in examples() {
        for kind in kind_spellings() {
            let e = Example::materialize_runnable(&name);
            let caps = declared(&e.path());
            // The last step in the plan, so there is something ahead of it that would otherwise
            // have run and committed before the refusal was reached.
            let Some(step) = caps
                .iter()
                .find(|(_, c)| !c.after.is_empty())
                .map(|(s, _)| s.clone())
                .or_else(|| caps.keys().next().cloned())
            else {
                continue;
            };

            let manifest = e.path().join(".yidam/capabilities.toml");
            let text = std::fs::read_to_string(&manifest).unwrap();
            let head = format!("[capability.{step}]");
            let at = text.find(&head).expect("the step is declared");
            let rest = &text[at + head.len()..];
            let end = at + head.len() + rest.find("\n[").unwrap_or(rest.len());
            let table =
                text[at..end].replace(r#"kind   = "calculator""#, &format!(r#"kind   = "{kind}""#));
            assert!(
                table.contains(&format!(r#""{kind}""#)),
                "the kind was not mutated to `{kind}`, so this asserts nothing"
            );
            std::fs::write(&manifest, format!("{}{table}{}", &text[..at], &text[end..])).unwrap();

            let before = git(&e.path(), &["rev-parse", "HEAD"]);
            let (out, err, code) = e.run(&["run"]);

            // Declarable, whichever way the run went: a kind the enum does not know fails in
            // serde, against the file, without ever reaching the plan.
            assert!(
                !err.contains("unknown variant") && !err.contains("parsing .yidam/capabilities"),
                "`{kind}` is not declarable — the manifest did not parse in {name}:\n{err}"
            );

            if code == 0 {
                assert_ne!(
                    git(&e.path(), &["rev-parse", "HEAD"]),
                    before,
                    "`{kind}` succeeded without landing anything in {name}:\n{out}"
                );
                continue;
            }
            // `does not invoke` rather than the `calculators only` this read until #1091. The
            // pre-pass used to ask the kind alone, so "this binary invokes calculators only" was
            // the whole rule; a calculator declarable in two arms made it false — the typed arm is
            // a calculator this build may still decline. What the refusal owes a reader is
            // unchanged and is what this asserts: the step, the part of the declaration that
            // stopped it, and why.
            assert!(
                err.contains("does not invoke")
                    && err.contains(step.as_str())
                    && err.contains(kind.as_str()),
                "the refusal of `{kind}` does not name the step, the kind, or why:\n{err}"
            );
            assert_eq!(
                git(&e.path(), &["rev-parse", "HEAD"]),
                before,
                "a plan that could not finish landed a commit anyway in {name}"
            );
        }
    }
}

/// A calculator declared with no `run` — what bootstrap step 7 leaves when the seeded corpus is
/// too thin to compute it (#1184) — refuses the whole plan by name, and nothing runs.
///
/// Refused rather than skipped, which is the decision #1184 records: a bare `yidam run` that
/// passed over it would report success on a corpus whose declared computation never happened. So
/// this is the connector's pre-pass rule, and held to the same evidence — HEAD did not move.
#[test]
fn an_unbuilt_calculator_refuses_the_plan_by_name() {
    for name in examples() {
        let e = Example::materialize_runnable(&name);
        let caps = declared(&e.path());
        let Some(step) = caps.keys().last().cloned() else {
            continue;
        };
        let manifest = e.path().join(".yidam/capabilities.toml");
        let text = std::fs::read_to_string(&manifest).unwrap();
        let head = format!("[capability.{step}]");
        let at = text.find(&head).expect("the step is declared");
        let rest = &text[at + head.len()..];
        let end = at + head.len() + rest.find("\n[").unwrap_or(rest.len());
        let table: String = text[at..end]
            .lines()
            .filter(|l| !l.trim_start().starts_with("run "))
            .map(|l| format!("{l}\n"))
            .collect();
        assert_ne!(
            table,
            text[at..end],
            "no `run` was removed, so this asserts nothing"
        );
        std::fs::write(&manifest, format!("{}{table}{}", &text[..at], &text[end..])).unwrap();

        let before = git(&e.path(), &["rev-parse", "HEAD"]);
        let (_, err, code) = e.run(&["run"]);
        assert_ne!(code, 0, "a plan holding an unbuilt step ran in {name}");
        assert!(
            err.contains(&format!("`{step}` declares no `run`")) && err.contains("not built"),
            "the refusal does not name the step or say it is unbuilt in {name}:\n{err}"
        );
        assert_eq!(
            git(&e.path(), &["rev-parse", "HEAD"]),
            before,
            "a plan that could not finish landed a commit anyway in {name}"
        );
    }
}

/// A cycle is refused, the cycle is named, and nothing runs.
///
/// Built by mutation against the manifest the example ships rather than against a fixture
/// written to be refused: the steps in the message are the corpus's own, so a reader meeting
/// this failure meets it in the words their manifest uses.
#[test]
fn a_cycle_in_the_manifest_is_refused_with_the_cycle_named() {
    for name in examples() {
        let e = Example::materialize_runnable(&name);
        let caps = declared(&e.path());
        let Some((step, dep)) = caps
            .iter()
            .find_map(|(s, c)| c.after.first().map(|d| (s.clone(), d.clone())))
        else {
            continue;
        };

        // Close the loop: the step its dependency already waits for now waits for it back.
        let manifest = e.path().join(".yidam/capabilities.toml");
        let text = std::fs::read_to_string(&manifest).unwrap();
        let head = format!("[capability.{dep}]");
        let at = text.find(&head).expect("the dependency is declared");
        let end = at + head.len();
        std::fs::write(
            &manifest,
            format!(
                "{}{head}\nafter  = [{:?}]{}",
                &text[..at],
                step,
                &text[end..]
            ),
        )
        .unwrap();

        let before = git(&e.path(), &["rev-parse", "HEAD"]);
        let (out, err, code) = e.run(&["run"]);
        assert_ne!(code, 0, "a cycle was accepted in {name}:\n{out}");
        assert!(
            err.contains("cycle"),
            "the refusal does not say it is a cycle:\n{err}"
        );
        for named in [&step, &dep] {
            assert!(
                err.contains(named.as_str()),
                "the refusal does not name `{named}`:\n{err}"
            );
        }
        assert_eq!(
            git(&e.path(), &["rev-parse", "HEAD"]),
            before,
            "a manifest that cannot be ordered ran something anyway in {name}"
        );
    }
}

/// Re-declare **one** capability's verb, leaving everything else the example ships.
///
/// Scoped to the named step, which a plain `replace` over the file is not: with two
/// capabilities declared, re-declaring every verb at once would also move an upstream into the
/// epistemic family, and the manifest refuses a step that comes `after` one of those. The test
/// would then be asserting the dependency rule while claiming to assert the route.
///
/// The mutation is asserted rather than assumed — an edit that matched nothing would hand every
/// test below an unmutated manifest and a green run about the wrong thing, which is a failure
/// this suite has seen in other shapes.
fn with_verb(e: &Example, step: &str, verb: &str) {
    let manifest = e.path().join(".yidam/capabilities.toml");
    let before = std::fs::read_to_string(&manifest).unwrap();

    // The capability's own table, and nothing past it. TOML closes a table at the next header,
    // so the slice from this step's header to the following one is exactly its declaration.
    let head = format!("[capability.{step}]");
    let at = before
        .find(&head)
        .unwrap_or_else(|| panic!("{} declares no `{step}`", manifest.display()));
    let rest = &before[at + head.len()..];
    let end = at + head.len() + rest.find("\n[").unwrap_or(rest.len());

    let table = &before[at..end];
    let mutated = table.replace("verb   = \"compute\"", &format!("verb   = \"{verb}\""));
    assert_ne!(
        table,
        mutated,
        "`{step}` in {} declares no `compute` verb to re-declare, so the test asserts nothing",
        manifest.display()
    );
    std::fs::write(
        &manifest,
        format!("{}{mutated}{}", &before[..at], &before[end..]),
    )
    .unwrap();
}

/// `text` with `step`'s own table passed through `edit`, and everything around it as it was.
///
/// Scoped to the table because two steps can declare the same line: a `replacen` over the
/// whole manifest edits whichever comes first, which may not be the step under test.
fn in_table(text: &str, step: &str, edit: impl Fn(&str) -> String) -> String {
    let head = format!("[capability.{step}]");
    let at = text
        .find(&head)
        .unwrap_or_else(|| panic!("the manifest declares no `{step}`"));
    let rest = &text[at + head.len()..];
    // A table ends at the next header, or at the blank line before that header's comment.
    let end = at
        + head.len()
        + ["\n[", "\n\n"]
            .iter()
            .filter_map(|sep| rest.find(sep))
            .min()
            .unwrap_or(rest.len());
    format!("{}{}{}", &text[..at], edit(&text[at..end]), &text[end..])
}

/// A table with its `run` line, whatever it invokes, replaced by `run`.
fn with_run(table: &str, run: &str) -> String {
    table
        .lines()
        .map(|l| if l.starts_with("run ") { run } else { l })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Run everything the manifest declares, so the next run has only the epistemic step to do.
///
/// Called **after** the verb is re-declared and not before, because the edit is what makes
/// settling necessary: the manifest's digest is in every capability's input state, so changing
/// one line makes every step in the corpus stale. Without this, the run being measured would
/// bring an operational dependency up to date and advance the branch — and the assertion that
/// the branch did not move would fail for a reason that is nothing to do with the route.
///
/// The epistemic step runs here too, and lands on the proposal branch for *this* HEAD. The
/// measured run stands at a later HEAD, finds no receipt for it on the branch, and does it
/// again — which is the act being measured.
fn settle(e: &Example) {
    let (out, err, code) = e.run(&["run"]);
    assert_eq!(code, 0, "settling the corpus failed:\n{out}{err}");
}

/// [`settle`] until a run leaves the branch where it found it, so the proposal is for this HEAD.
///
/// One settle drafts the epistemic step's proposal at the head it stood on, and a terminal step
/// that runs after it can still advance the branch. `streamflow` has one under
/// `calculators-gluon`: `travel-tier-typed` declares no `after` and commits once
/// `disclosure-envelope` has proposed, so the proposal names a head that is no longer HEAD. A
/// run that holds the branch has proposed at the head it ended on.
fn settle_until_the_branch_holds(e: &Example) {
    for _ in 0..3 {
        let before = git(&e.path(), &["rev-parse", "HEAD"]);
        settle(e);
        if git(&e.path(), &["rev-parse", "HEAD"]) == before {
            return;
        }
    }
    panic!("three runs each advanced the branch, so the corpus never settled");
}

/// Delete every proposal branch, so an epistemic step has its act to perform again.
///
/// [`settle`] runs the epistemic step too, and its result is then committed on `propose/<head>`
/// — which is a landed result like any other, so the next run reads the receipt there and
/// reports the step **fresh**. That is correct behaviour and it leaves nothing for the measured
/// run to do.
///
/// Deleting the branch is the act a person performs to reject a proposal, and it is what makes
/// the step owed again. Discovered from the refs rather than composed from a head sha: the
/// branch name is `propose`'s to decide, and a test that rebuilt it here would be a second
/// implementation of that rule.
fn discard_proposals(e: &Example) {
    let refs = git(
        &e.path(),
        &["for-each-ref", "--format=%(refname)", "refs/heads/propose/"],
    );
    let mut found = 0;
    for name in refs.lines().filter(|l| !l.trim().is_empty()) {
        git(&e.path(), &["update-ref", "-d", name]);
        found += 1;
    }
    assert!(
        found > 0,
        "settling landed no proposal, so the epistemic step never ran and the measured run \
         below asserts nothing"
    );
}

/// The whole safety argument, asserted where it is enforced — **and it is now a destination
/// rather than a refusal**.
///
/// This replaces `a_capability_declaring_an_epistemic_verb_does_not_load`, which pinned the
/// holding action: for as long as nothing could route an epistemic commit anywhere, refusing
/// the verb at load was the only way to hold RFC-0026 §2's second sentence. It also made the
/// epistemic half of the vocabulary undeclarable.
///
/// What must not weaken is the property, not the refusal: **no path, and no config value, by
/// which a run advances the current branch with an epistemic commit.** So this asserts the run
/// succeeds, the commit exists, it is epistemic, it is on `propose/*` — and the branch the run
/// was invoked from is byte-for-byte where it was.
#[test]
fn an_epistemic_run_lands_on_a_proposal_branch_and_the_branch_does_not_move() {
    for (example, step) in every_terminal_capability() {
        let e = Example::materialize_runnable(&example);
        with_verb(&e, &step, "establish");
        settle(&e);
        discard_proposals(&e);

        let branch = git(&e.path(), &["rev-parse", "--abbrev-ref", "HEAD"]);
        let before = git(&e.path(), &["rev-parse", "HEAD"]);
        let short = git(&e.path(), &["rev-parse", "--short", "HEAD"]);

        let (out, err, code) = e.run(&["run", &step, "--format", "json"]);
        assert_eq!(code, 0, "an epistemic run failed in {example}:\n{out}{err}");

        // The branch is exactly where it was. This is the invariant; everything else below is
        // evidence that something nonetheless happened.
        assert_eq!(
            before,
            git(&e.path(), &["rev-parse", "HEAD"]),
            "an epistemic run advanced {branch} in {example}"
        );

        let report: serde_json::Value = serde_json::from_str(&out).unwrap();
        let entry = report["steps"]
            .as_array()
            .expect("a plan")
            .iter()
            .find(|s| s["step"] == step.as_str())
            .unwrap_or_else(|| panic!("`{step}` is not in the plan in {example}:\n{out}"));
        assert_eq!(entry["route"], "proposal", "{out}");
        let landed = entry["committed"]["branch"]
            .as_str()
            .unwrap_or_else(|| panic!("nothing was committed in {example}:\n{out}"));
        assert_eq!(landed, format!("propose/{short}"), "{out}");

        // Every other step in the plan was fresh, so the branch had nothing to do. Asserted so
        // that this test fails loudly rather than vacuously if `settle` ever stops settling.
        for other in report["steps"].as_array().expect("a plan") {
            if other["step"] != step.as_str() {
                assert_eq!(
                    other["outcome"], "skipped",
                    "`{}` ran during the measured run, so the branch was free to move for a \
                     reason this test is not about: {out}",
                    other["step"]
                );
            }
        }

        // The commit is there, it is a run's, and it is epistemic — decided by the classifier
        // the CLI ships rather than by re-reading the verb here.
        let subject = git(&e.path(), &["log", "-1", "--format=%s", landed]);
        assert!(subject.starts_with("establish: "), "{subject}");
        assert_eq!(
            git(&e.path(), &["log", "-1", "--format=%ae", landed]),
            "run@yidam"
        );
        assert_eq!(
            yidam_core::git::classify_commit("", &subject).kind,
            yidam_core::git::CommitKind::Epistemic,
            "{subject}"
        );

        // And nothing merged itself: the proposal is not reachable from the branch.
        let tip = git(&e.path(), &["rev-parse", landed]);
        let merged =
            common::git::succeeded(&e.path(), &["merge-base", "--is-ancestor", &tip, &before]);
        assert!(
            !merged,
            "{landed} is an ancestor of {branch} in {example} — something merged itself"
        );
    }
}

/// Declare `ageing_days` on one capability, so every re-run of it is owed.
///
/// Zero rather than a real interval: the age is measured in whole days from a committer date,
/// and a test cannot wait one. Asserted like [`with_verb`], for the same reason.
fn with_ageing(e: &Example, step: &str, days: u32) {
    let manifest = e.path().join(".yidam/capabilities.toml");
    let before = std::fs::read_to_string(&manifest).unwrap();
    let head = format!("[capability.{step}]\n");
    let after = before.replacen(&head, &format!("{head}ageing_days = {days}\n"), 1);
    assert_ne!(
        before,
        after,
        "{} declares no `{step}` to age, so the test asserts nothing",
        manifest.display()
    );
    std::fs::write(&manifest, after).unwrap();
}

/// One step's entry in a JSON run report.
fn entry<'a>(report: &'a serde_json::Value, step: &str) -> &'a serde_json::Value {
    report["steps"]
        .as_array()
        .expect("a plan")
        .iter()
        .find(|s| s["step"] == step)
        .unwrap_or_else(|| panic!("`{step}` is not in the plan:\n{report}"))
}

/// The note on a step's committed receipt (RFC-0052 §2.1), or `None` where it has none.
fn note_on(e: &Example, step: &str) -> Option<String> {
    let out = common::git::raw(
        &e.path(),
        &[
            "notes",
            "--ref=refs/notes/yidam-runs",
            "show",
            &format!("HEAD:.yidam/runs/{step}.yml"),
        ],
    );
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// RFC-0052 §2.2 on the branch: an aged re-run whose answer had not moved writes a note on the
/// committed receipt, and no commit.
///
/// The receipt it would write differs from the committed one only in the head and the input
/// state, so a commit would record nothing a reviewer reads. The note is the record that
/// somebody looked, and the branch does not move.
#[test]
fn an_aged_step_on_the_branch_writes_a_note_and_no_commit() {
    for (example, step) in every_terminal_capability() {
        let e = Example::materialize_runnable(&example);
        with_ageing(&e, &step, 0);
        settle(&e);
        let before = git(&e.path(), &["rev-parse", "HEAD"]);

        let (out, err, code) = e.run(&["run", &step, "--format", "json"]);
        assert_eq!(code, 0, "an aged run failed in {example}:\n{out}{err}");
        let report: serde_json::Value = serde_json::from_str(&out).unwrap();
        let s = entry(&report, &step);
        assert_eq!(s["freshness"], "stale", "{out}");
        assert_eq!(s["outcome"], "ran", "{out}");
        assert_eq!(s["unchanged_outputs"], true, "{out}");
        assert!(s["committed"].is_null(), "{out}");
        assert_eq!(s["noted"]["notes_ref"], "refs/notes/yidam-runs", "{out}");
        assert_eq!(report["committed"], 0, "{out}");

        assert_eq!(
            git(&e.path(), &["rev-parse", "HEAD"]),
            before,
            "an aged re-run of `{step}` in {example} that reproduced its receipt moved the branch"
        );
        let note = note_on(&e, &step)
            .unwrap_or_else(|| panic!("no note on `{step}`'s receipt in {example}:\n{out}"));
        assert!(note.starts_with("format_version 1\n"), "{note}");
        assert!(
            note.lines()
                .any(|l| l.starts_with("reproduced ") && l.ends_with(&before)),
            "the note names no run at {before}:\n{note}"
        );
    }
}

/// RFC-0052 §2.3: an input that moved without effect is fresh on the next run, by its note.
///
/// Editing the manifest moves every step's input state, because the manifest's digest is in it.
/// A step whose outputs and receipt are otherwise unchanged reproduces its receipt, writes a note
/// for the new state, and the run after it finds that state listed and runs nothing.
#[test]
fn a_moved_input_that_reproduced_the_receipt_is_fresh_by_its_note() {
    for (example, step) in every_terminal_capability() {
        let e = Example::materialize_runnable(&example);
        settle(&e);
        with_ageing(&e, &step, 9_999);
        let before = git(&e.path(), &["rev-parse", "HEAD"]);

        let (out, err, code) = e.run(&["run", &step, "--format", "json"]);
        assert_eq!(code, 0, "{example}:\n{out}{err}");
        let report: serde_json::Value = serde_json::from_str(&out).unwrap();
        let s = entry(&report, &step);
        assert_eq!(
            s["freshness"], "stale",
            "the manifest edit moved nothing:\n{out}"
        );
        assert!(s["noted"].is_object(), "{out}");
        assert_eq!(git(&e.path(), &["rev-parse", "HEAD"]), before, "{out}");

        let (out, err, code) = e.run(&["run", &step, "--format", "json"]);
        assert_eq!(code, 0, "{example}:\n{out}{err}");
        let report: serde_json::Value = serde_json::from_str(&out).unwrap();
        let s = entry(&report, &step);
        assert_eq!(
            s["freshness"], "fresh",
            "the note lists this input state, so `{step}` in {example} is owed nothing:\n{out}"
        );
        assert!(
            s["because"]
                .as_str()
                .unwrap_or_default()
                .contains("refs/notes/yidam-runs"),
            "{out}"
        );
        assert_eq!(report["ran"], 0, "{out}");
    }
}

/// Bring `.yidam/` in the index and the checkout up to HEAD.
///
/// A run commits without touching either, so a commit made from the index afterwards would
/// revert everything the run landed, and `doctor` would report the outputs missing from the
/// checkout before it reached the finding under test.
fn sync_to_head(e: &Example) {
    git(
        &e.path(),
        &[
            "restore",
            "--source=HEAD",
            "--worktree",
            "--staged",
            "--",
            ".yidam/",
        ],
    );
}

/// One check's entry in a JSON `doctor` report.
fn doctor_check(e: &Example, id: &str) -> serde_json::Value {
    let (out, err, _) = e.run(&["doctor", "--format", "json"]);
    let v: serde_json::Value =
        serde_json::from_str(&out).unwrap_or_else(|x| panic!("not JSON: {x}\n{out}{err}"));
    v["checks"]
        .as_array()
        .expect("checks")
        .iter()
        .find(|c| c["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("`doctor` asks no `{id}`:\n{out}"))
}

/// RFC-0052 §2.6: `doctor` warns about a committed output that contains its receipt's
/// `input.commit`, and says nothing about one that does not.
///
/// The stamp is written into the output by hand and committed, rather than by a step that
/// echoes `YIDAM_INPUT_COMMIT`: the check reads what is committed, and how it got there is not
/// its business.
#[test]
fn doctor_warns_about_an_output_that_stamps_its_input_commit() {
    for (example, step) in every_terminal_capability() {
        let e = Example::materialize_runnable(&example);
        settle(&e);
        let id = "run-output-stamps-input-commit";
        assert_eq!(doctor_check(&e, id)["verdict"], "ok", "{example}");

        let receipt = git(
            &e.path(),
            &["show", &format!("HEAD:.yidam/runs/{step}.yml")],
        );
        let commit = receipt
            .lines()
            .find_map(|l| l.trim().strip_prefix("commit: "))
            .map(|c| c.trim().trim_matches('\'').to_string())
            .unwrap_or_else(|| panic!("`{step}`'s receipt names no commit:\n{receipt}"));
        let output = receipt
            .lines()
            .skip_while(|l| !l.starts_with("outputs:"))
            .find_map(|l| l.trim().strip_prefix("- path: "))
            .map(|p| p.trim().trim_matches('\'').to_string())
            .unwrap_or_else(|| panic!("`{step}`'s receipt lists no output:\n{receipt}"));

        sync_to_head(&e);
        let file = e.path().join(&output);
        let text = std::fs::read_to_string(&file).unwrap();
        let text = format!("{text}\n# computed at {commit}\n");
        std::fs::write(&file, text).unwrap();
        git(&e.path(), &["add", "--", &output]);
        git(
            &e.path(),
            &["commit", "-q", "-m", "record: stamp an output"],
        );

        let c = doctor_check(&e, id);
        assert_eq!(c["verdict"], "warn", "{example}: {c}");
        assert!(
            c["detail"].as_str().unwrap_or_default().contains(&output),
            "the warning does not name {output}: {c}"
        );
    }
}

/// RFC-0052 §2.4: a notes ref that no remote fetches is a warning, and a fetch refspec that
/// names it clears the warning.
#[test]
fn doctor_warns_about_a_notes_ref_no_remote_fetches() {
    let Some((example, step)) = every_terminal_capability().into_iter().next() else {
        panic!("no example declares a terminal capability, so this asserts nothing");
    };
    let e = Example::materialize_runnable(&example);
    settle(&e);
    sync_to_head(&e);
    // An edit that moves every step's input state and none of their answers, committed so
    // that syncing `.yidam/` to HEAD below keeps the declaration the runs used.
    with_ageing(&e, &step, 9_999);
    git(&e.path(), &["add", "--", ".yidam/capabilities.toml"]);
    git(&e.path(), &["commit", "-q", "-m", "record: age a step"]);
    let (out, err, code) = e.run(&["run"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        note_on(&e, &step).is_some(),
        "the re-run wrote no note:\n{out}"
    );
    sync_to_head(&e);

    assert!(
        !doctor_check(&e, "computed")["detail"]
            .as_str()
            .unwrap_or_default()
            .contains("refs/notes/yidam-runs"),
        "a clone with no remote has nothing to share its notes with"
    );

    let _ = common::git::raw(&e.path(), &["remote", "add", "shared", "/nowhere"]);
    let c = doctor_check(&e, "computed");
    assert_eq!(c["verdict"], "warn", "{c}");
    assert!(
        c["detail"]
            .as_str()
            .unwrap_or_default()
            .contains("refs/notes/yidam-runs"),
        "{c}"
    );

    // Follow the printed remedy (#2077) against a remote that has never held the ref: its
    // leading `git` steps, run as printed, must clear the warning and must not fail.
    let remedy = c["remedy"].as_str().expect("a warning with a remedy");
    let remote = tempfile::tempdir().unwrap();
    common::git::git(remote.path(), &["init", "-q", "--bare"]);
    common::git::git(
        &e.path(),
        &[
            "remote",
            "set-url",
            "shared",
            remote.path().to_str().unwrap(),
        ],
    );
    let steps: Vec<&str> = remedy
        .split("; ")
        .take_while(|s| s.starts_with("git "))
        .collect();
    assert_eq!(steps.len(), 2, "{remedy}");
    for step in steps {
        let argv: Vec<&str> = step
            .split_whitespace()
            .skip(1)
            .map(|w| w.trim_matches('\''))
            .collect();
        let o = common::git::raw(&e.path(), &argv);
        assert!(
            o.status.success(),
            "`{step}` failed: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
    assert!(
        !doctor_check(&e, "computed")["detail"]
            .as_str()
            .unwrap_or_default()
            .contains("refs/notes/yidam-runs"),
        "the remedy was followed, and the warning stayed"
    );
    git(&e.path(), &["config", "--unset-all", "remote.shared.fetch"]);
    git(
        &e.path(),
        &[
            "config",
            "--add",
            "remote.shared.fetch",
            "+refs/notes/*:refs/notes/*",
        ],
    );
    assert!(
        !doctor_check(&e, "computed")["detail"]
            .as_str()
            .unwrap_or_default()
            .contains("refs/notes/yidam-runs"),
        "a fetch refspec reads the notes ref, and the warning stayed"
    );
}

/// RFC-0026 §6 on a proposal: an aged re-run that reproduces the pending proposal lands
/// nothing, and says so without claiming a commit (#1162).
///
/// The branch has not moved, so the receipt names the same head and the tree is the one already
/// proposed. The proposal is the answer until a person merges or deletes it.
#[test]
fn an_aged_step_on_a_proposal_reproduces_it_and_lands_nothing() {
    for (example, step) in every_terminal_capability() {
        let e = Example::materialize_runnable(&example);
        with_verb(&e, &step, "revise");
        with_ageing(&e, &step, 0);
        settle_until_the_branch_holds(&e);

        let head = git(&e.path(), &["rev-parse", "HEAD"]);
        let short = git(&e.path(), &["rev-parse", "--short", "HEAD"]);
        let proposal = format!("propose/{short}");
        let tip = git(&e.path(), &["rev-parse", &proposal]);

        let (out, err, code) = e.run(&["run", &step, "--format", "json"]);
        assert_eq!(code, 0, "an aged run failed in {example}:\n{out}{err}");
        let report: serde_json::Value = serde_json::from_str(&out).unwrap();
        let s = entry(&report, &step);
        assert_eq!(s["route"], "proposal", "{out}");
        assert_eq!(
            s["freshness"], "stale",
            "the step was not aged, so nothing below is about #1162:\n{out}"
        );
        assert_eq!(s["outcome"], "ran", "{out}");
        assert_eq!(s["unchanged_outputs"], true, "{out}");
        assert!(s["committed"].is_null(), "{out}");
        assert_eq!(report["committed"], 0, "{out}");

        assert_eq!(git(&e.path(), &["rev-parse", "HEAD"]), head);
        assert_eq!(git(&e.path(), &["rev-parse", &proposal]), tip);

        // The text says where the tree was matched, and claims no commit.
        let (text, err, code) = e.run(&["run", &step]);
        assert_eq!(code, 0, "{text}{err}");
        assert!(
            text.contains(&format!("it reproduced what {proposal} already proposes")),
            "{text}"
        );
        assert!(!text.contains("noted on receipt"), "{text}");
    }
}

/// The same property over the **whole** epistemic family, not over one verb.
///
/// `establish` is the verb the argument is usually made about, and a test that only ever ran
/// that one would stop covering a family member the day the vocabulary gained one — the
/// guard-list shape this suite's own header warns about. Every epistemic verb is tried, and
/// the branch must be untouched by all of them.
///
/// One example rather than every example: the claim is about the verb partition, and the
/// per-example behaviour is what the test above establishes.
#[test]
fn no_epistemic_verb_in_the_vocabulary_can_advance_the_branch() {
    let Some((example, step)) = every_terminal_capability().into_iter().next() else {
        panic!("no example declares a terminal capability, so this asserts nothing");
    };
    assert!(
        !yidam_core::git::EPISTEMIC_VERBS.is_empty(),
        "the epistemic family is empty, so the loop below runs zero times"
    );
    for verb in yidam_core::git::EPISTEMIC_VERBS {
        let e = Example::materialize_runnable(&example);
        with_verb(&e, &step, verb);
        settle(&e);
        discard_proposals(&e);
        let before = git(&e.path(), &["rev-parse", "HEAD"]);

        let (out, err, code) = e.run(&["run", &step]);
        assert_eq!(code, 0, "`{verb}` was refused in {example}:\n{out}{err}");
        assert_eq!(
            before,
            git(&e.path(), &["rev-parse", "HEAD"]),
            "`{verb}` advanced the branch in {example}"
        );
    }
}

/// A manifest cannot state where its output goes, end to end.
///
/// The unit test pins that the field does not deserialize. This pins what that buys: the three
/// shapes somebody would reach for to license the old behaviour all stop the run rather than
/// being read as effective, which is the difference between a refused permission and an
/// ignored one.
#[test]
fn a_manifest_that_tries_to_declare_a_destination_does_not_run() {
    for (example, step) in every_terminal_capability() {
        for line in [
            "route  = \"branch\"",
            "allow_direct = true",
            "epistemic = false",
        ] {
            let e = Example::materialize(&example);
            with_verb(&e, &step, "establish");
            let manifest = e.path().join(".yidam/capabilities.toml");
            let text = std::fs::read_to_string(&manifest).unwrap();
            std::fs::write(&manifest, format!("{text}{line}\n")).unwrap();

            let (out, err, code) = e.run(&["run", &step]);
            assert_ne!(
                code, 0,
                "`{line}` was accepted in {example}, so a corpus can write a destination the \
                 executor does not read:\n{out}{err}"
            );
        }
    }
}

/// A script that is on disk and not committed stops the dry run as well as the real run (#2071).
///
/// The manifest is read from the working tree and the step's files from the commit, so an
/// uncommitted script used to be planned and then exit 127 blaming the shell.
#[test]
fn an_uncommitted_script_stops_the_dry_run_and_the_real_run() {
    // A step with no `after`: the dry run reports one that waits on another as `unknown`
    // without materializing it, so only a root step reaches the guard there.
    let (example, step) = every_argv_capability()
        .into_iter()
        .find(|(example, step)| {
            let e = Example::materialize_runnable(example);
            let text = std::fs::read_to_string(e.path().join(".yidam/capabilities.toml"))
                .expect("the manifest");
            let has_after = std::cell::Cell::new(false);
            in_table(&text, step, |t| {
                has_after.set(t.lines().any(|l| l.starts_with("after")));
                t.to_string()
            });
            !has_after.get()
        })
        .expect("an example declares an argv capability with no `after`");
    let e = Example::materialize_runnable(&example);
    let script = ".yidam/capabilities/uncommitted-probe.sh";
    std::fs::write(e.path().join(script), "exit 0\n").expect("writing the script");
    let manifest = e.path().join(".yidam/capabilities.toml");
    let text = std::fs::read_to_string(&manifest).expect("the manifest");
    let rewritten = in_table(&text, &step, |t| {
        with_run(t, &format!("run    = [\"sh\", \"{script}\"]"))
    });
    assert_ne!(
        rewritten, text,
        "`{step}` in {example} spells its `run` differently"
    );
    std::fs::write(&manifest, rewritten).expect("rewriting the manifest");
    git(&e.path(), &["add", ".yidam/capabilities.toml"]);
    git(
        &e.path(),
        &[
            "commit",
            "-m",
            "scaffold: a manifest naming an uncommitted script",
        ],
    );

    for args in [vec!["run", "--dry-run", &step], vec!["run", &step]] {
        let (out, err, code) = e.run(&args);
        assert_ne!(
            code, 0,
            "{args:?} accepted an uncommitted script:\n{out}{err}"
        );
        assert!(
            err.contains("Commit it") && err.contains(script),
            "{args:?} did not say to commit the script:\n{out}{err}"
        );
    }
}

// ── the resolved corpus (#1080) ───────────────────────────────────────────────

/// A step is handed the CLI's answer, and that answer is the one the CLI gives everywhere.
///
/// Built by mutation for the reason the `writes` test above gives: the capability is the one
/// the example actually declares, with its `run` swapped for a script that copies what it was
/// handed. Asserting against a fixture manifest would be asserting about a corpus invented to
/// satisfy the assertion.
///
/// The three lines this checks are the three #1080 counted in `travel-tier.sh`: the node's
/// class arrives parsed rather than regexed out of the YAML, a relative link target arrives
/// resolved rather than re-resolved in `awk`, and the records arrive in corpus order rather
/// than in whatever order a `find` produced.
#[test]
fn a_step_is_handed_the_resolved_corpus_it_would_otherwise_re_derive() {
    let mut covered = 0;
    for (example, step) in every_argv_capability() {
        let e = Example::materialize(&example);
        let copy = ".yidam/capabilities/copy-graph.sh";
        std::fs::write(
            e.path().join(copy),
            "set -eu\nmkdir -p \"$YIDAM_OUT/.yidam/computed\"\n\
             if [ -n \"${YIDAM_GRAPH:-}\" ]; then\n\
             \x20 cp \"$YIDAM_GRAPH\" \"$YIDAM_OUT/.yidam/computed/graph.tsv\"\n\
             else\n\
             \x20 printf 'absent\\n' > \"$YIDAM_OUT/.yidam/computed/graph.tsv\"\n\
             fi\n",
        )
        .expect("writing the probe");
        let manifest = e.path().join(".yidam/capabilities.toml");
        let text = std::fs::read_to_string(&manifest).expect("the manifest");
        // Asserted rather than assumed. A replacement that matched nothing leaves the step running
        // its own script, and every assertion below then reads as the probe having been handed
        // nothing — which is the reverse of what happened.
        let rewritten = in_table(&text, &step, |t| {
            with_run(t, &format!("run    = [\"sh\", \"{copy}\"]"))
        });
        assert_ne!(
            rewritten, text,
            "`{step}` in {example} does not spell its `run` the way this mutation looks for, so \
             the probe was never installed"
        );
        std::fs::write(&manifest, rewritten).expect("rewriting the manifest");
        git(&e.path(), &["add", "-A"]);
        git(&e.path(), &["commit", "-m", "scaffold: a probe step"]);

        let (out, err, code) = e.run(&["run", &step]);
        assert_eq!(code, 0, "{out}{err}");
        let doc = git(&e.path(), &["show", "HEAD:.yidam/computed/graph.tsv"]);

        let row = |kind: &str| -> Vec<Vec<String>> {
            doc.lines()
                .filter(|l| l.split('\t').next() == Some(kind))
                .map(|l| l.split('\t').map(str::to_string).collect())
                .collect()
        };

        // A step whose `reads` admit no corpus node is handed none, and that is the contract
        // the test below asserts. Counted so this one cannot go quiet by covering only those.
        if doc.trim() == "absent" {
            continue;
        }
        covered += 1;

        let nodes = row("node");
        assert!(
            !nodes.is_empty(),
            "{example} handed `{step}` a resolved corpus with no nodes in it:\n{doc}"
        );
        assert!(
            nodes.iter().all(|n| !n[2].is_empty()),
            "a node arrived with no class, so the step would still have to read the file:\n{doc}"
        );
        assert!(
            nodes.windows(2).all(|w| w[0][1] <= w[1][1]),
            "the records are not in corpus order, so a consumer still needs a `sort`:\n{doc}"
        );

        // Resolution is the CLI's, so a target written relative to its own file arrives as a
        // path from the repository root — which is the awk `function resolve(base, t)` this
        // change exists to delete.
        let links = row("link");
        assert!(
            !links.is_empty(),
            "{example}'s corpus has no links, so this assertion covers nothing:\n{doc}"
        );
        assert!(
            links
                .iter()
                .all(|l| l[5].is_empty() || l[5].starts_with(".yidam/")),
            "a link target arrived unresolved, relative to the file that wrote it:\n{doc}"
        );
    }
    assert!(
        covered > 0,
        "no declared capability reads the corpus, so this test asserted nothing"
    );
}

/// A step's process is handed the base, its contract and what it declares, and nothing else of
/// the caller's (#2237, RFC-0082 #2245).
///
/// The AWS SDK's, the vault's, the index's, the serve token, an installed pack's `auth` variable
/// and an ordinary variable are all set on the run, and the probe writes the environment it was
/// handed. Undeclared, none of them arrives while `PATH` does. Declared in `pass_env`, the
/// ordinary variable and one credential arrive and the rest still do not.
#[test]
fn a_step_is_handed_only_the_base_and_what_it_declares() {
    let (example, step) = every_argv_capability()
        .into_iter()
        .next()
        .expect("no argv capability runs here, so this test asserted nothing");
    let e = Example::materialize(&example);
    let probe = ".yidam/capabilities/probe.sh";
    std::fs::write(
        e.path().join(probe),
        "set -eu\nmkdir -p \"$YIDAM_OUT/.yidam/computed\"\n\
         env | sort > \"$YIDAM_OUT/.yidam/computed/probe.txt\"\n",
    )
    .expect("writing the probe");
    let pack = e.path().join(".yidam/sources/probe-pack");
    std::fs::create_dir_all(&pack).expect("the pack directory");
    std::fs::write(
        pack.join("pack.toml"),
        "[pack]\nname = \"probe-pack\"\nversion = \"0.1.0\"\n\n\
         [scheme.probe]\npattern = '^rec-\\d+$'\ntype = \"dataset\"\n\
         resolve = { template = \"https://example.org/records/{id}.csv\" }\n\n\
         [transport]\nauth = [{ env = \"PROBE_PACK_TOKEN\", header = \"X-Api-Key\" }]\n",
    )
    .expect("writing the pack");
    let manifest = e.path().join(".yidam/capabilities.toml");
    let original = std::fs::read_to_string(&manifest).expect("the manifest");
    let declare = |pass_env: &str| {
        std::fs::write(
            &manifest,
            in_table(&original, &step, |t| {
                with_run(t, &format!("run    = [\"sh\", \"{probe}\"]{pass_env}"))
            }),
        )
        .expect("rewriting the manifest");
        git(&e.path(), &["add", "-A"]);
        git(&e.path(), &["commit", "-m", "scaffold: a probe step"]);
    };

    let secrets = [
        "AWS_SECRET_ACCESS_KEY",
        "YIDAM_VAULT_SOURCES_SECRET_ACCESS_KEY",
        "YIDAM_INDEX_ACCESS_KEY_ID",
        "YIDAM_SERVE_TOKEN",
        "PROBE_PACK_TOKEN",
    ];
    let mut env: Vec<(String, String)> = secrets
        .iter()
        .map(|k| ((*k).to_string(), "s3cret-2237".to_string()))
        .collect();
    env.push(("YIDAM_TEST_CONTROL".to_string(), "declared".to_string()));
    let seen = |e: &Example| {
        let (out, err, code) = e.run_with_env(&["run", &step], &env);
        assert_eq!(code, 0, "{out}{err}");
        git(&e.path(), &["show", "HEAD:.yidam/computed/probe.txt"])
    };
    let has = |seen: &str, k: &str| seen.lines().any(|l| l.starts_with(&format!("{k}=")));

    declare("");
    let undeclared = seen(&e);
    assert!(
        has(&undeclared, "PATH"),
        "the probe was not handed `PATH`, so this test asserted nothing:\n{undeclared}"
    );
    for k in secrets.iter().chain(&["YIDAM_TEST_CONTROL"]) {
        assert!(
            !has(&undeclared, k),
            "`{k}` reached the step's process undeclared:\n{undeclared}"
        );
    }

    declare("\npass_env = [\"YIDAM_TEST_CONTROL\", \"AWS_SECRET_ACCESS_KEY\"]");
    let declared = seen(&e);
    assert!(
        declared.lines().any(|l| l == "YIDAM_TEST_CONTROL=declared"),
        "a variable named in `pass_env` did not reach the step:\n{declared}"
    );
    assert!(
        declared
            .lines()
            .any(|l| l == "AWS_SECRET_ACCESS_KEY=s3cret-2237"),
        "a credential named in `pass_env` did not reach the step:\n{declared}"
    );
    for k in &secrets[1..] {
        assert!(
            !has(&declared, k),
            "`{k}` reached the step's process undeclared:\n{declared}"
        );
    }
}

/// A step whose `reads` admit no corpus node is handed no resolved corpus.
///
/// An empty document and *a corpus with nothing in it* are different answers, and a step
/// should not have to tell them apart. Asserted through the variable's absence, which is the
/// contract `guidelines/directories.md` states, rather than through an empty file.
#[test]
fn a_step_that_reads_no_corpus_is_handed_no_resolved_corpus() {
    // The step that *does* read the corpus, with its corpus glob taken away. Picked by what it
    // declares rather than by position: taking the first capability took a step that reads no
    // corpus already, and the `reads` rewrite below then landed on a different entry — the one
    // it came `after` — so the run asserted nothing about the step it named.
    let (example, step) = every_argv_capability()
        .into_iter()
        .find(|(name, step)| {
            let e = Example::materialize(name);
            declared(&e.path())[step]
                .reads
                .iter()
                .any(|g| g.starts_with(".yidam/corpus"))
        })
        .expect("no declared capability reads the corpus, so this test asserted nothing");
    let e = Example::materialize(&example);
    let probe = ".yidam/capabilities/probe.sh";
    std::fs::write(
        e.path().join(probe),
        "set -eu\nmkdir -p \"$YIDAM_OUT/.yidam/computed\"\n\
         printf '%s\\n' \"${YIDAM_GRAPH:-absent}\" > \"$YIDAM_OUT/.yidam/computed/probe.txt\"\n",
    )
    .expect("writing the probe");
    let manifest = e.path().join(".yidam/capabilities.toml");
    let text = std::fs::read_to_string(&manifest).expect("the manifest");
    std::fs::write(
        &manifest,
        in_table(&text, &step, |t| {
            let edited = with_run(t, &format!("run    = [\"sh\", \"{probe}\"]")).replace(
                "reads  = [\".yidam/corpus/**\", \".yidam/capabilities/**\"]",
                "reads  = [\".yidam/capabilities/**\"]",
            );
            assert!(
                !edited.contains(".yidam/corpus"),
                "`{step}` still reads the corpus after the rewrite:\n{edited}"
            );
            edited
        }),
    )
    .expect("rewriting the manifest");
    git(&e.path(), &["add", "-A"]);
    git(&e.path(), &["commit", "-m", "scaffold: a probe step"]);

    let (out, err, code) = e.run(&["run", &step]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        git(&e.path(), &["show", "HEAD:.yidam/computed/probe.txt"]).trim(),
        "absent",
        "a step reading no corpus was still handed a resolved one"
    );
}

/// The run and `doctor` must build the resolved corpus the same way, or nothing is ever fresh.
///
/// Its digest is part of the input state, and the two sides compute it from different places
/// by design — the run from a scratch tree checked out of a commit, `doctor` from the working
/// tree filtered by the declaration. A single mismatch in either the node set or the rendering
/// makes every step report stale forever, and it would read as a freshness bug rather than as
/// the hashing one it is. This is the test that would say so.
#[test]
fn the_run_and_the_doctor_agree_about_the_resolved_corpus() {
    for (example, step) in every_capability() {
        let e = Example::materialize(&example);
        assert_eq!(e.run(&["run", &step]).2, 0);
        // A run commits and leaves the checkout alone, so the outputs are at HEAD and not on
        // disk. `doctor` says so as a separate finding; syncing first is what gets the
        // freshness answer rather than that one.
        git(
            &e.path(),
            &[
                "restore",
                "--source=HEAD",
                "--worktree",
                "--staged",
                "--",
                ".yidam/",
            ],
        );

        let (out, err, _) = e.run(&["doctor", "--format", "json"]);
        let v: serde_json::Value =
            serde_json::from_str(&out).unwrap_or_else(|x| panic!("not JSON: {x}\n{out}{err}"));
        let text = serde_json::to_string(&v).expect("re-serialising");
        assert!(
            !text.contains(
                "what it reads, or what it declares, is not what its receipt was \
                            computed from"
            ),
            "{example} reports `{step}` stale immediately after running it, so the run and \
             `doctor` do not agree about the resolved corpus:\n{out}"
        );
    }
}

// ── the typed arm (RFC-0042, #1091) ───────────────────────────────────────────
//
// Declared into an example rather than shipped by one. The arm is behind a non-default feature,
// and `examples/streamflow`'s capabilities are run by every test above in the default build, so
// a gluon capability committed there would be a step the released binary declines — the whole
// suite would go red in the build that matters. What is portable is the *declaration*, so both
// tests below write one into whatever the example already declares and assert from the build
// they are compiled in.

/// The script both tests declare: one signal per node, naming the class it is an instance of.
///
/// The signal is `class_of`, not `class`: `class` is a field every embedding record already
/// carries, and `computed::RESERVED` refuses a signal that would shadow it.
///
/// Deliberately the smallest thing that is still a function of the corpus. A calculator
/// returning `{ signals = [] }` would commit a document with no rows, and a run that writes an
/// empty answer is indistinguishable from one whose projection handed it nothing.
const TYPED_SCRIPT: &str = "\\c -> { signals = array.functor.map \
     (\\n -> { node = n.id, values = [{ name = \"class_of\", value = Text n.class }] }) c.nodes, \
     summary = [] }";

/// Declare a typed calculator in `example`'s manifest and commit it.
///
/// Returns the materialized example and the step's name. The `reads` cover
/// `.yidam/capabilities/**`, which is what puts the script itself in the input state — the
/// manifest refuses the declaration otherwise, and [`a_typed_step_is_stale_when_its_script_changes`]
/// is what that rule buys.
fn with_typed_step(example: &str) -> (Example, String) {
    let e = Example::materialize(example);
    let step = "class-of";
    std::fs::write(
        e.path().join(".yidam/capabilities/class-of.glu"),
        format!("{TYPED_SCRIPT}\n"),
    )
    .expect("writing the calculator");
    let manifest = e.path().join(".yidam/capabilities.toml");
    let text = std::fs::read_to_string(&manifest).expect("the manifest");
    std::fs::write(
        &manifest,
        format!(
            "{text}\n[capability.{step}]\nkind   = \"calculator\"\n\
             run    = {{ gluon = \".yidam/capabilities/class-of.glu\" }}\n\
             reads  = [\".yidam/corpus/**\", \".yidam/capabilities/**\"]\n\
             writes = [\".yidam/computed/**\"]\nverb   = \"compute\"\n"
        ),
    )
    .expect("declaring the calculator");
    git(&e.path(), &["add", "-A"]);
    git(&e.path(), &["commit", "-m", "scaffold: a typed calculator"]);
    agrees_about_the_arm(&e);
    (e, step.to_string())
}

/// Assert the binary under test was built with the same feature set as this harness.
///
/// Not paranoia — a measured failure. `CARGO_BIN_EXE_yidam` is the uplifted path
/// `target/debug/yidam`, and cargo copies an artifact there only when it rebuilds it. Alternating
/// feature sets against one target directory therefore leaves a binary from the *previous* run
/// standing while cargo calls this run's fingerprint fresh, and both typed tests then fail on a
/// refusal that is correct for the binary they actually ran. That reads as a defect in the arm and
/// is a defect in the build, so it is worth one assertion that says which.
///
/// Asked of the binary rather than of the filesystem: the report's envelope names the features it
/// was compiled with, which is the same question from the only side that can answer it.
fn agrees_about_the_arm(e: &Example) {
    let (out, err, _) = e.run(&["lint", "--format", "json"]);
    let report: serde_json::Value =
        serde_json::from_str(&out).unwrap_or_else(|x| panic!("not JSON: {x}\n{out}{err}"));
    let features = report["yidam"]["features"]
        .as_array()
        .expect("the report envelope names the features")
        .iter()
        .filter_map(|f| f.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        features.contains(&"calculators-gluon"),
        cfg!(feature = "calculators-gluon"),
        "the binary under test reports {features:?} and this harness was compiled with \
         calculators-gluon = {}. They are the same package, so this is a stale artifact at \
         `target/debug/yidam`: cargo uplifts a binary only when it rebuilds it, and alternating \
         feature sets against one target directory leaves the previous run's copy in place. \
         `touch yidam/cli/src/lib.rs` and run again",
        cfg!(feature = "calculators-gluon")
    );
}

/// The repository ships the reference case, and no build quietly stops exercising it.
///
/// **This is the DoD's second bullet.** [`Declared::runnable_here`] narrows every loop above in the
/// light build, and a narrowing nothing asserts is the failure shape this file's own note is about:
/// the suite would go green by running less. So the typed capability is discovered here from the
/// manifests — not named — and then each build says what it does with it. In the gluon build it is
/// in [`every_capability`], which is to say every loop above ran it for real. In the light build it
/// is not, and this test is what ran it instead: the plan is refused by name, and nothing is
/// committed.
///
/// One test and not two, because the two halves are each other's control. A `runnable_here` stuck
/// at `true` fails the light half; one stuck at `false` fails the gluon half.
#[test]
fn a_typed_capability_is_shipped_and_is_run_in_one_build_and_declined_in_the_other() {
    let all = every_declared_capability();
    let typed: Vec<(String, String)> = all
        .iter()
        .filter(|(_, _, d)| d.typed())
        .map(|(e, s, _)| (e.clone(), s.clone()))
        .collect();
    assert!(
        !typed.is_empty(),
        "no example declares `run = {{ gluon = … }}`, so RFC-0042's downstream reference case is \
         not in this repository and the typed arm is exercised only by declarations the tests \
         below write themselves. Among {} declared capabilities",
        all.len()
    );

    let runnable: BTreeSet<(String, String)> = every_capability().into_iter().collect();
    for (example, step) in &typed {
        let included = runnable.contains(&(example.clone(), step.clone()));
        assert_eq!(
            included,
            cfg!(feature = "calculators-gluon"),
            "`{step}` in {example} is a typed calculator and `every_capability` {} it in a build \
             compiled with calculators-gluon = {}. The loops above draw from that function, so \
             this is either a suite running a step the binary must decline or a suite silently \
             skipping the reference case",
            if included { "yields" } else { "omits" },
            cfg!(feature = "calculators-gluon")
        );
    }

    // What ran instead, in the build that omits them: the refusal itself, asked of the shipped
    // declaration rather than of one this file wrote. `with_typed_step`'s `class-of` proves the
    // refusal works; this proves it covers what the repository actually commits.
    #[cfg(not(feature = "calculators-gluon"))]
    for (example, step) in &typed {
        let e = Example::materialize(example);
        agrees_about_the_arm(&e);
        let before = git(&e.path(), &["rev-parse", "HEAD"]);
        let (out, err, code) = e.run(&["run", step]);
        assert_ne!(code, 0, "this build ran `{step}` in {example}:\n{out}{err}");
        assert!(
            err.contains(step.as_str())
                && err.contains("gluon")
                && err.contains("calculators-gluon"),
            "the refusal of `{step}` names neither the step, the arm, nor the feature:\n{err}"
        );
        assert_eq!(
            git(&e.path(), &["rev-parse", "HEAD"]),
            before,
            "`{step}` could not run in {example} and landed a commit anyway"
        );
    }
}

/// The example every typed test below runs in: the one that declares a capability at all.
///
/// A manifest is appended to, so an example with none is an example where `.yidam/capabilities/`
/// may not exist either. Discovered rather than named, and the `expect` is the guard.
fn an_example_with_capabilities() -> String {
    every_capability()
        .into_iter()
        .map(|(example, _)| example)
        .next()
        .expect("no example declares a capability, so the typed tests below assert nothing")
}

/// End to end: a declared gluon calculator runs, commits, and the reader of the contract reads
/// back what it wrote.
///
/// The last clause is the one worth having. `marshal::render` is the first Rust writer of the
/// `signals:` contract, and a document only this arm can read would be a second format wearing
/// the first one's name — so the assertion is made through [`yidam lint`], which loads computed
/// signals the way every other consumer does.
#[cfg(feature = "calculators-gluon")]
#[test]
fn a_typed_calculator_runs_and_writes_what_the_reader_reads() {
    let (e, step) = with_typed_step(&an_example_with_capabilities());
    let before = git(&e.path(), &["rev-parse", "HEAD"]);

    let (out, err, code) = e.run(&["run", &step]);
    assert_eq!(code, 0, "`yidam run {step}` failed:\n{out}{err}");
    assert_ne!(
        git(&e.path(), &["rev-parse", "HEAD"]),
        before,
        "`{step}` landed no commit:\n{out}{err}"
    );
    assert!(
        git(&e.path(), &["log", "-1", "--format=%s"]).starts_with("compute: "),
        "a calculator's commit does not lead with its declared verb"
    );

    // Committed, and a function of the corpus: one row per node, each naming its class.
    let doc = git(
        &e.path(),
        &["show", &format!("HEAD:.yidam/computed/{step}.yml")],
    );
    assert!(
        doc.contains("format_version: 1") && doc.contains("arm: gluon"),
        "the document does not say which contract or which arm wrote it:\n{doc}"
    );
    let rows = doc.matches("- node: ").count();
    assert!(
        rows > 0,
        "the calculator wrote no rows, so the corpus it was applied to was empty:\n{doc}"
    );

    // The receipt carries the digest of the program, which is what makes an edited calculator a
    // stale step rather than a silently reused answer.
    let receipt = git(
        &e.path(),
        &["show", &format!("HEAD:.yidam/runs/{step}.yml")],
    );
    assert!(
        receipt.contains("script_sha256:") && receipt.contains("gluon:"),
        "the receipt does not record the program it ran:\n{receipt}"
    );

    // Read back by the consumer, not by this arm. `lint` loads the computed signals for every
    // node it checks, and reports a document it cannot read as a problem of its own.
    git(
        &e.path(),
        &[
            "restore",
            "--source=HEAD",
            "--worktree",
            "--staged",
            "--",
            ".yidam/",
        ],
    );
    let (out, err, _) = e.run(&["lint", "--format", "json"]);
    let report: serde_json::Value =
        serde_json::from_str(&out).unwrap_or_else(|x| panic!("not JSON: {x}\n{out}{err}"));
    let text = serde_json::to_string(&report).expect("re-serialising");
    assert!(
        !text.contains(&format!(".yidam/computed/{step}.yml")),
        "the reader of the `signals:` contract reports the document this arm wrote:\n{out}"
    );
}

/// An unchanged corpus and an unchanged program recompute nothing; an edited program re-runs.
///
/// Both halves in one test because each is the other's control: freshness that never re-runs and
/// freshness that always re-runs both pass a one-sided assertion.
#[cfg(feature = "calculators-gluon")]
#[test]
fn a_typed_step_is_stale_when_its_script_changes() {
    let (e, step) = with_typed_step(&an_example_with_capabilities());
    assert_eq!(e.run(&["run", &step]).2, 0);
    let first = git(&e.path(), &["rev-parse", "HEAD"]);

    let (out, err, code) = e.run(&["run", &step]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(
        git(&e.path(), &["rev-parse", "HEAD"]),
        first,
        "a second run against an unchanged corpus and an unchanged program committed again"
    );

    // A different answer from the same corpus, so only the program moved.
    std::fs::write(
        e.path().join(".yidam/capabilities/class-of.glu"),
        format!(
            "{}\n",
            TYPED_SCRIPT.replace("\"class_of\"", "\"instance_of\"")
        ),
    )
    .expect("editing the calculator");
    git(&e.path(), &["add", "-A"]);
    git(
        &e.path(),
        &["commit", "-m", "refine: what the signal is called"],
    );

    let (out, err, code) = e.run(&["run", &step]);
    assert_eq!(code, 0, "{out}{err}");
    let doc = git(
        &e.path(),
        &["show", &format!("HEAD:.yidam/computed/{step}.yml")],
    );
    assert!(
        doc.contains("instance_of:"),
        "an edited calculator did not re-run — its script is not in the input state:\n{doc}"
    );
}

/// The light build declines the declaration by name, before anything runs and with nothing
/// committed.
///
/// This is the half of #1091 that is easy to get wrong in a way no test in the gluon build can
/// see: put the `Run` sum behind the feature and every assertion above still passes, while the
/// released binary cannot parse a manifest that merely *mentions* a typed calculator. So the
/// manifest has to parse here, the plan has to be refused here, and the refusal has to name the
/// step and the arm.
#[cfg(not(feature = "calculators-gluon"))]
#[test]
fn the_light_build_parses_a_typed_declaration_and_declines_the_plan() {
    let (e, step) = with_typed_step(&an_example_with_capabilities());
    let before = git(&e.path(), &["rev-parse", "HEAD"]);

    let (out, err, code) = e.run(&["run", &step]);
    assert_ne!(
        code, 0,
        "the light build ran a gluon calculator:\n{out}{err}"
    );
    assert!(
        !err.contains("parsing .yidam/capabilities") && !err.contains("did not match any variant"),
        "the declaration did not parse, so this build cannot read a manifest that declares a \
         typed calculator at all:\n{err}"
    );
    assert!(
        err.contains(step.as_str()) && err.contains("gluon") && err.contains("calculators-gluon"),
        "the refusal does not name the step, the arm, or the feature that provides it:\n{err}"
    );
    assert_eq!(
        git(&e.path(), &["rev-parse", "HEAD"]),
        before,
        "a plan that could not run landed a commit anyway"
    );
}

// ── refused from the manifest, without invoking one (#1099) ────────────────────

/// Every check `yidam lint` reported, and the details it reported under each.
///
/// Keyed by id and carrying the details rather than a count, because the point of the three
/// calculator checks is *which* of them fires: a scope failure and a shape failure both come out
/// of the typechecker, and a report that only said "one finding" would not distinguish them.
fn lint_checks(e: &Example) -> BTreeMap<String, Vec<String>> {
    let (out, err, _) = e.run(&["lint", "--format", "json"]);
    let report: serde_json::Value =
        serde_json::from_str(&out).unwrap_or_else(|x| panic!("not JSON: {x}\n{out}{err}"));
    report["checks"]
        .as_array()
        .expect("the report carries a checks array")
        .iter()
        .map(|c| {
            let id = c["id"].as_str().unwrap_or_default().to_string();
            let details = c["violations"]
                .as_array()
                .map(|vs| {
                    vs.iter()
                        .map(|v| {
                            format!(
                                "{} {}",
                                v["node"].as_str().unwrap_or_default(),
                                v["detail"].as_str().unwrap_or_default()
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            (id, details)
        })
        .collect()
}

/// Declare one more typed calculator in `e`'s manifest, and commit it.
///
/// `script` is written to `.yidam/capabilities/<step>.glu`, or left unwritten to declare a
/// calculator that is not there — the commonest authoring mistake, and the one refusal every
/// build can reach. The `reads` cover `.yidam/capabilities/**` so the declaration is valid and the
/// only thing under test is what `lint` makes of the script.
fn declare_typed(e: &Example, step: &str, script: Option<&str>) {
    if let Some(script) = script {
        std::fs::write(
            e.path().join(format!(".yidam/capabilities/{step}.glu")),
            format!("{script}\n"),
        )
        .expect("writing the calculator");
    }
    let manifest = e.path().join(".yidam/capabilities.toml");
    let text = std::fs::read_to_string(&manifest).expect("the manifest");
    std::fs::write(
        &manifest,
        format!(
            "{text}\n[capability.{step}]\nkind   = \"calculator\"\n\
             run    = {{ gluon = \".yidam/capabilities/{step}.glu\" }}\n\
             reads  = [\".yidam/corpus/**\", \".yidam/capabilities/**\"]\n\
             writes = [\".yidam/computed/**\"]\nverb   = \"compute\"\n"
        ),
    )
    .expect("declaring the calculator");
    git(&e.path(), &["add", "-A"]);
    git(&e.path(), &["commit", "-m", &format!("scaffold: {step}")]);
}

/// The one refusal both builds reach, and the reason it is not behind the feature.
///
/// A declaration naming a file that is not there, and a script reaching for a macro, are both
/// decidable from text — so `calculator-script` is in the report of the light binary `install.sh`
/// downloads exactly as it is in one built with the engine. That is the whole of the split RFC-0042
/// open question 5 asked about: a gate whose verdict depends on which build the reader holds is the
/// divergence the RFC calls worse than no gate.
#[test]
fn lint_refuses_a_calculator_no_build_could_run() {
    let e = Example::materialize(&an_example_with_capabilities());
    agrees_about_the_arm(&e);
    declare_typed(&e, "not-there", None);
    declare_typed(
        &e,
        "reopens-the-prelude",
        Some(&format!("let d = import! std.debug\n{TYPED_SCRIPT}")),
    );

    let checks = lint_checks(&e);
    let found = checks
        .get("calculator-script")
        .expect(
            "`calculator-script` is in the report of every build, whatever it was compiled with",
        )
        .join("\n");
    assert!(
        found.contains("not-there") && found.contains("does not read"),
        "a declaration naming a script that is not there was not refused:\n{found}"
    );
    assert!(
        found.contains("reopens-the-prelude") && found.contains("macro"),
        "a script invoking a macro was not refused:\n{found}"
    );
}

/// The shipped reference calculator is admitted by the gate, and by the typechecker where there
/// is one.
///
/// The example's own declaration rather than one this file wrote, so the assertion is that
/// RFC-0042's downstream reference case still typechecks — which is what `lint` now says without
/// invoking it. `calculator-scope` and `calculator-type` are **absent** from a light build's
/// report rather than reported empty, because a check reporting zero findings would say the
/// corpus was held to the closed prelude by a binary that has no typechecker to hold it with.
#[test]
fn lint_admits_a_declared_calculator_and_reports_the_typed_checks_only_where_it_can() {
    let all = every_declared_capability();
    let typed: Vec<(String, String)> = all
        .iter()
        .filter(|(_, _, d)| d.typed())
        .map(|(example, step, _)| (example.clone(), step.clone()))
        .collect();
    assert!(
        !typed.is_empty(),
        "no example declares a typed calculator, so this test asserts nothing"
    );

    for (example, step) in &typed {
        let e = Example::materialize(example);
        agrees_about_the_arm(&e);
        let checks = lint_checks(&e);
        for id in ["calculator-scope", "calculator-type"] {
            assert_eq!(
                checks.contains_key(id),
                cfg!(feature = "calculators-gluon"),
                "`{id}` is {} the report of a build with calculators-gluon = {}; absent and \
                 empty are not the same thing to a baseline",
                if checks.contains_key(id) {
                    "in"
                } else {
                    "not in"
                },
                cfg!(feature = "calculators-gluon")
            );
        }
        for id in ["calculator-script", "calculator-scope", "calculator-type"] {
            let found = checks.get(id).cloned().unwrap_or_default();
            assert!(
                found.is_empty(),
                "`{step}` in {example} is this repository's reference calculator and `{id}` \
                 refuses it:\n{}",
                found.join("\n")
            );
        }
    }
}

/// The two refusals that both come out of the typechecker are reported as two different things.
///
/// The issue's third point: an unbound name *is* refused by the typechecker, but it is a scope
/// failure and not a type failure, and it read as one. A script that named a module the closed
/// prelude does not bind and a script of the wrong shape landed under one heading, with the wrong
/// preamble on the commoner of the two.
#[cfg(feature = "calculators-gluon")]
#[test]
fn lint_tells_a_scope_failure_from_a_shape_failure() {
    let e = Example::materialize(&an_example_with_capabilities());
    agrees_about_the_arm(&e);
    // `io` is not in the prelude and cannot be brought in — the arm has no `import!` — so this is
    // a name that is not there rather than a shape that is wrong.
    declare_typed(&e, "unbound", Some("\\c -> io.println \"x\""));
    // Every name bound, and not a calculator: a number is not `Corpus -> Computed`.
    declare_typed(&e, "wrong-shape", Some("\\c -> 1"));

    let checks = lint_checks(&e);
    let scope = checks
        .get("calculator-scope")
        .expect("scope check")
        .join("\n");
    let shape = checks
        .get("calculator-type")
        .expect("type check")
        .join("\n");
    assert!(
        scope.contains("unbound") && !scope.contains("wrong-shape"),
        "the scope check does not report exactly the unbound name:\n{scope}"
    );
    assert!(
        shape.contains("wrong-shape") && !shape.contains("unbound"),
        "the type check does not report exactly the wrong shape:\n{shape}"
    );
    assert!(
        scope.contains("scope failure") && scope.contains("prelude"),
        "an unbound name is reported without saying it is a scope failure, or without naming \
         what the prelude does bind — which is the list the author needs:\n{scope}"
    );
}

/// **#1452.** `run`'s proposal route opens a `propose/*` head like `propose` does, so it is
/// held to `[cluster] max_open_proposals` the same way: at the cap, the epistemic step is
/// refused before it is invoked and no head is opened.
#[test]
fn an_epistemic_run_at_the_proposal_cap_opens_no_new_branch() {
    let (example, step) = every_terminal_capability()
        .into_iter()
        .next()
        .expect("a terminal capability");
    let e = Example::materialize_runnable(&example);
    with_verb(&e, &step, "establish");
    let config = e.path().join(".yidam/config.toml");
    let mut text = std::fs::read_to_string(&config).unwrap_or_default();
    text.push_str("\n[cluster]\nmax_open_proposals = 1\n");
    std::fs::write(&config, text).unwrap();
    settle(&e);
    discard_proposals(&e);
    git(&e.path(), &["branch", "propose/someone-elses"]);

    let (out, err, code) = e.run(&["run", &step]);
    assert_ne!(
        code, 0,
        "a run opened a head at the cap in {example}:\n{out}"
    );
    assert!(err.contains("max_open_proposals is 1"), "{err}");
    assert!(err.contains(&format!("`{step}` was not run")), "{err}");
    assert_eq!(
        git(
            &e.path(),
            &["for-each-ref", "--format=%(refname)", "refs/heads/propose/"]
        ),
        "refs/heads/propose/someone-elses",
        "the refused run left a head"
    );
}

/// **A `compute:` commit carries the REGEN blocks it makes stale** (RFC-0054 §2.2), so no
/// `regen:` commit has to follow it, and `regen --check` passes on the commit the run landed.
///
/// No example ships a block, so one is added: the practice block, whose content is a function
/// of history, so the commit a run lands moves it.
#[test]
fn a_compute_commit_carries_the_blocks_it_made_stale() {
    let (example, last) = every_capability()
        .into_iter()
        .next()
        .expect("a capability to run");
    let e = Example::materialize(&example);
    let root = e.path();
    // The plan's first step, so no step ahead of it in the run has folded the block already.
    let (out, err, code) = e.run(&["run", &last, "--dry-run", "--format", "json"]);
    assert_eq!(code, 0, "{out}{err}");
    let plan: serde_json::Value = serde_json::from_str(&out).unwrap();
    let step = plan["steps"][0]["step"]
        .as_str()
        .expect("a step in the plan")
        .to_string();
    std::fs::write(
        root.join("PRACTICE.md"),
        "# Practice\n\n<!-- REGEN: yidam practice\n-->\n_placeholder_\n<!-- /REGEN -->\n",
    )
    .unwrap();
    common::git::git(&root, &["add", "PRACTICE.md"]);
    common::git::git(&root, &["commit", "-q", "-m", "docs: a status block"]);
    let (out, err, code) = e.run(&["regen", "--commit"]);
    assert_eq!(code, 0, "{out}{err}");
    // A commit after the refresh, so the block is stale for whatever lands next. The plan's
    // commit is its first, so nothing it lands moves the block on its own (RFC-0067 §2).
    common::git::git(
        &root,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "docs: after the refresh",
        ],
    );
    let before = git(&root, &["rev-parse", "HEAD"]);

    let (out, err, code) = e.run(&["run", &step]);
    assert_eq!(
        code, 0,
        "`yidam run {step}` failed in {example}:\n{out}{err}"
    );
    assert!(
        !err.contains("landed without"),
        "the fold was skipped: {err}"
    );

    let landed = git(&root, &["rev-list", &format!("{before}..HEAD")]);
    let subjects = git(&root, &["log", "--format=%s", &format!("{before}..HEAD")]);
    assert!(
        !subjects.lines().any(|s| s.starts_with("regen:")),
        "a run authored a `regen:` commit:\n{subjects}"
    );
    assert!(!landed.is_empty(), "`{step}` landed nothing");
    let files = git(&root, &["show", "--name-only", "--format=", "HEAD"]);
    assert!(
        files.lines().any(|f| f == "PRACTICE.md"),
        "the compute commit does not carry the practice block:\n{files}"
    );
    let body = git(&root, &["log", "-1", "--format=%b"]);
    assert!(body.contains("PRACTICE.md  (yidam practice)"), "{body}");

    git(
        &root,
        &[
            "restore",
            "--source=HEAD",
            "--worktree",
            "--staged",
            "--",
            ".",
        ],
    );
    let (out, err, code) = e.run(&["regen", "--check"]);
    assert_eq!(code, 0, "stale after the run:\n{out}{err}");
}

/// A submodule that a block reads, at a commit this clone lacks, is said to be left out of what the
/// run folds (#2974).
#[test]
fn a_run_names_the_submodule_its_blocks_were_generated_without() {
    let (example, last) = every_capability().into_iter().next().unwrap();
    let e = Example::materialize(&example);
    let root = e.path();
    let (out, err, code) = e.run(&["run", &last, "--dry-run", "--format", "json"]);
    assert_eq!(code, 0, "{out}{err}");
    let plan: serde_json::Value = serde_json::from_str(&out).unwrap();
    let step = plan["steps"][0]["step"].as_str().unwrap();
    let block = "# Crates\n\n<!-- REGEN: yidam crates-index -->\nx\n<!-- /REGEN -->\n";
    std::fs::create_dir_all(root.join("crates/held")).unwrap();
    std::fs::write(root.join("crates/README.md"), block).unwrap();
    common::git::git(&root, &["add", "crates/README.md"]);
    let link = format!("160000,{},crates/held", "1".repeat(40));
    common::git::git(&root, &["update-index", "--add", "--cacheinfo", &link]);
    common::git::git(&root, &["commit", "-q", "-m", "scaffold: crates"]);
    // Files are here, so what this checkout says of the block is not what the commit would.
    std::fs::write(
        root.join("crates/held/Cargo.toml"),
        "[package]\nname = \"held\"\n",
    )
    .unwrap();
    let (out, err, code) = e.run(&["run", step]);
    assert_eq!(code, 0, "{out}{err}");
    let said = "the submodule at crates/held at 11111111, read by the `crates-index` block in \
                crates/README.md, could not be read whole";
    assert_eq!(err.matches(said).count(), 1, "{err}");
}

/// **#2072. A step whose `reads` cover a file the fold refreshes is fresh as of its own commit.**
///
/// The fold rewrites the block after the step has read the file, so a receipt computed over the
/// file as it stood named bytes the commit no longer holds: `doctor` called the step stale, and
/// the next run invoked it again only to reproduce the receipt and write a note on it. The run
/// invokes it again itself, over the file as its commit lands it.
///
/// The practice block, because its content is a function of history: any commit moves it. Every
/// step in a plan of two reads it: the first reads it before any fold, and the second after the
/// first step's commit on the tip, whose history is not the group commit's.
#[test]
fn a_step_reading_a_block_its_commit_refreshes_is_fresh_as_of_that_commit() {
    let plan_of = |out: &str| -> Vec<serde_json::Value> {
        let report: serde_json::Value = serde_json::from_str(out).unwrap();
        report["steps"].as_array().expect("a steps array").clone()
    };
    // The first capability whose plan holds two steps. Not simply the first capability: an
    // example may declare a single calculator with nothing ahead of it (#2141), and a plan of
    // one is the group this test is not about.
    let (e, example, last, steps) = every_capability()
        .into_iter()
        .find_map(|(example, last)| {
            let e = Example::materialize(&example);
            let (out, err, code) = e.run(&["run", &last, "--dry-run", "--format", "json"]);
            assert_eq!(code, 0, "{out}{err}");
            let steps: Vec<String> = plan_of(&out)
                .iter()
                .map(|s| s["step"].as_str().expect("a step name").to_string())
                .collect();
            (steps.len() >= 2).then_some((e, example, last, steps))
        })
        .expect("no capability in any example has a step ahead of it, so one group is not tested");
    let root = e.path();

    std::fs::write(
        root.join("PRACTICE.md"),
        "# Practice\n\n<!-- REGEN: yidam practice\n-->\n_placeholder_\n<!-- /REGEN -->\n",
    )
    .unwrap();
    let manifest = root.join(".yidam/capabilities.toml");
    let mut text = std::fs::read_to_string(&manifest).unwrap();
    for step in &steps {
        let after = in_table(&text, step, |t| {
            t.replacen("reads  = [", "reads  = [\"PRACTICE.md\", ", 1)
        });
        assert_ne!(text, after, "`{step}` declares no `reads` to extend");
        text = after;
    }
    std::fs::write(&manifest, text).unwrap();
    common::git::git(&root, &["add", "PRACTICE.md", ".yidam/capabilities.toml"]);
    common::git::git(
        &root,
        &["commit", "-q", "-m", "scaffold: read a practice block"],
    );
    let (out, err, code) = e.run(&["regen", "--commit"]);
    assert_eq!(code, 0, "{out}{err}");
    common::git::git(
        &root,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "docs: after the refresh",
        ],
    );

    let (out, err, code) = e.run(&["run", &last]);
    assert_eq!(
        code, 0,
        "`yidam run {last}` failed in {example}:\n{out}{err}"
    );
    assert!(
        !err.contains("landed without"),
        "the fold was skipped: {err}"
    );
    let files = git(&root, &["show", "--name-only", "--format=", "HEAD"]);
    assert!(
        files.lines().any(|f| f == "PRACTICE.md"),
        "the commit does not carry the block the steps read, so this asserts nothing:\n{files}"
    );

    let (out, err, code) = e.run(&["run", &last, "--dry-run", "--format", "json"]);
    assert_eq!(code, 0, "{out}{err}");
    for s in plan_of(&out) {
        assert_eq!(
            s["freshness"], "fresh",
            "`{}` is stale as of the commit that ran it:\n{out}",
            s["step"]
        );
    }
}

/// **`examples/cloud-inventory` carries one calculator, and it runs as the example ships** (#2141).
///
/// The tests above discover every capability and assert what any step must do. This one asserts
/// what this step computes, because a calculator that ran and wrote the wrong rows passes all of
/// them. Placement is a fact the graph already holds through two typed paths: the account that
/// owns an instance, and the account that owns the network it is attached to. Both instances in
/// the inventory sit in a network their own account owns, so neither crosses an account.
#[test]
fn the_cloud_inventory_examples_calculator_places_each_instance() {
    let e = Example::materialize("cloud-inventory");
    let root = &e.path();
    let (out, err, code) = e.run(&["run", "placement", "--format", "json"]);
    assert_eq!(code, 0, "`yidam run placement` failed:\n{out}{err}");
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    let steps = report["steps"].as_array().expect("a steps array");
    assert_eq!(steps.len(), 1, "placement has nothing ahead of it: {out}");
    assert_eq!(steps[0]["outcome"], "ran", "{out}");
    assert_eq!(
        steps[0]["outputs"],
        serde_json::json!([".yidam/computed/placement.yml"]),
        "{out}"
    );
    let subject = common::git::out(root, &["log", "-1", "--format=%s"]);
    assert!(
        subject.starts_with("compute: placement"),
        "the run landed `{subject}`"
    );

    let text = common::git::out(root, &["show", "HEAD:.yidam/computed/placement.yml"]);
    let table: yidam_core::yaml::Value = yidam_core::yaml::from_str(&text).unwrap();
    let rows: Vec<(String, String, String, bool)> = table["signals"]
        .as_sequence()
        .expect("a signals list")
        .iter()
        .map(|r| {
            let s = |k: &str| {
                r[k].as_str()
                    .unwrap_or_else(|| panic!("{k}: {r:?}"))
                    .to_string()
            };
            (
                s("node"),
                s("account"),
                s("network_account"),
                r["crosses_account"].as_bool().expect("a bool"),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (
                "compute-instance/api-host".to_string(),
                "account/workloads-prod".to_string(),
                "account/workloads-prod".to_string(),
                false
            ),
            (
                "compute-instance/build-runner".to_string(),
                "account/platform-prod".to_string(),
                "account/platform-prod".to_string(),
                false
            ),
        ],
        "{text}"
    );
    assert_eq!(table["summary"]["instances"], 2, "{text}");
    assert_eq!(table["summary"]["crossing_accounts"], 0, "{text}");

    common::git::git(
        root,
        &[
            "restore",
            "--source=HEAD",
            "--worktree",
            "--staged",
            "--",
            ".",
        ],
    );
    let (out, err, code) = e.run(&["lint"]);
    assert_eq!(code, 0, "the computed table leaves a finding:\n{out}{err}");
}

// ── a step's deadline (#2698) ────────────────────────────────────────────────

/// Swap the first argv step's script for `script`, add `declaration` to its table, and commit.
///
/// The step and its example are discovered, as everywhere in this file.
fn a_step_running(script: &str, declaration: &str) -> (Example, String) {
    let (example, step) = every_argv_capability()
        .into_iter()
        .next()
        .expect("no argv capability runs here, so this test asserted nothing");
    let e = Example::materialize(&example);
    let slow = ".yidam/capabilities/slow.sh";
    std::fs::write(e.path().join(slow), script).expect("writing the script");
    let manifest = e.path().join(".yidam/capabilities.toml");
    let original = std::fs::read_to_string(&manifest).expect("the manifest");
    std::fs::write(
        &manifest,
        in_table(&original, &step, |t| {
            with_run(t, &format!("run    = [\"sh\", \"{slow}\"]{declaration}"))
        }),
    )
    .expect("rewriting the manifest");
    git(&e.path(), &["add", "-A"]);
    git(&e.path(), &["commit", "-m", "scaffold: a slow step"]);
    (e, step)
}

/// A step that runs past the deadline its capability declares is killed, and the run says which
/// step, what the deadline was, how long it ran and where the number is declared.
///
/// A smoke journey, so the Windows job runs it. There the step's own process is killed and the
/// `sleep` it started runs on, which is the narrower promise `docs/cli-reference.md` states. The
/// sleep is short for that reason.
///
/// The run's stderr goes to a file and not to a pipe. On Windows a process inherits every
/// inheritable handle of the one that starts it, so the surviving `sleep` holds whatever pipe
/// `yidam` was given. A caller reading that pipe to its end waits for the sleep, though `yidam`
/// has exited: the first run of this test on Windows measured 45 s that way.
#[test]
fn journey_smoke_a_step_past_its_declared_deadline_is_killed_and_named() {
    let (e, step) = a_step_running("sleep 45\n", "\ndeadline_seconds = 1");
    let before = git(&e.path(), &["rev-parse", "HEAD"]);
    let said = tempfile::NamedTempFile::new().expect("a file for the run's stderr");
    let start = std::time::Instant::now();
    let status = common::yidam()
        .current_dir(e.path())
        .args(["run", &step])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(said.reopen().expect("reopening the stderr file"))
        .status()
        .expect("running yidam");
    let took = start.elapsed();
    let (out, err, code) = (
        String::new(),
        std::fs::read_to_string(said.path()).expect("reading the run's stderr"),
        status.code().unwrap_or(-1),
    );
    assert_eq!(
        code, 2,
        "a step that timed out is a run that could not finish:\n{out}{err}"
    );
    assert!(
        took < std::time::Duration::from_secs(30),
        "the run waited {took:?} for a step with a 1 s deadline:\n{err}"
    );
    for said in [
        format!("`{step}` timed out"),
        "ran past its deadline of 1 s".to_string(),
        "was killed after 1.".to_string(),
        "nothing was committed".to_string(),
        "`deadline_seconds = 1` in .yidam/capabilities.toml".to_string(),
    ] {
        assert!(
            err.contains(&said),
            "the refusal does not say {said:?}:\n{err}"
        );
    }
    assert_eq!(
        git(&e.path(), &["rev-parse", "HEAD"]),
        before,
        "a step that timed out landed a commit"
    );
}

/// The reason the deadline kills a process group. The step's own process exits at once, and a
/// job it started holds the step's output open. Before #2698 `yidam run` waited on that job for
/// as long as it lived. Now the run ends at the deadline, and the job is gone with it.
#[cfg(unix)]
#[test]
fn a_job_a_step_leaves_running_is_killed_at_the_deadline() {
    let sleep = format!("sleep 75.{:07}", std::process::id());
    let (e, step) = a_step_running(&format!("{sleep} &\nexit 0\n"), "\ndeadline_seconds = 2");
    let start = std::time::Instant::now();
    let (out, err, code) = e.run(&["run", &step]);
    assert_eq!(code, 2, "{out}{err}");
    assert!(
        start.elapsed() < std::time::Duration::from_secs(40),
        "the run waited on the job the step left behind:\n{err}"
    );
    assert!(err.contains(&format!("`{step}` timed out")), "{err}");
    assert!(
        err.contains("The step's own process had exited"),
        "the refusal does not say the step had exited and left something running:\n{err}"
    );
    assert!(
        err.contains("Every process in the step's process group was killed"),
        "{err}"
    );
    // A killed process stays in the table until the system gets to it.
    let listed = || {
        let out = std::process::Command::new("ps")
            .args(["-A", "-ww", "-o", "stat=,command="])
            .output()
            .expect("ps");
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter(|l| l.contains(&sleep) && !l.trim_start().starts_with('Z'))
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    let waited = std::time::Instant::now();
    while !listed().is_empty() && waited.elapsed() < std::time::Duration::from_secs(5) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_eq!(listed(), Vec::<String>::new(), "the job outlived the run");
}

/// A step inside the deadline it declares runs, lands and reports as it did with none.
#[test]
fn a_step_inside_its_declared_deadline_is_unaffected() {
    let (example, step) = every_argv_capability()
        .into_iter()
        .next()
        .expect("no argv capability runs here, so this test asserted nothing");
    let e = Example::materialize(&example);
    let manifest = e.path().join(".yidam/capabilities.toml");
    let original = std::fs::read_to_string(&manifest).expect("the manifest");
    std::fs::write(
        &manifest,
        in_table(&original, &step, |t| format!("{t}\ndeadline_seconds = 300")),
    )
    .expect("rewriting the manifest");
    git(&e.path(), &["add", "-A"]);
    git(
        &e.path(),
        &["commit", "-m", "scaffold: a declared deadline"],
    );
    let before = git(&e.path(), &["rev-parse", "HEAD"]);
    let (out, err, code) = e.run(&["run", &step]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(!err.contains("timed out"), "{err}");
    assert_ne!(
        git(&e.path(), &["rev-parse", "HEAD"]),
        before,
        "the step ran inside its deadline and landed nothing:\n{out}{err}"
    );
}

/// A deadline that is not a whole number of seconds above zero is refused when the manifest is
/// loaded, before any step runs, and the refusal names the file and the key.
#[test]
fn a_bad_deadline_is_refused_at_load_with_the_file_and_the_key() {
    let (example, step) = every_argv_capability()
        .into_iter()
        .next()
        .expect("no argv capability runs here, so this test asserted nothing");
    let e = Example::materialize(&example);
    let manifest = e.path().join(".yidam/capabilities.toml");
    let original = std::fs::read_to_string(&manifest).expect("the manifest");
    for bad in ["0", "-5", "1.5", "\"ten minutes\""] {
        std::fs::write(
            &manifest,
            in_table(&original, &step, |t| {
                format!("{t}\ndeadline_seconds = {bad}")
            }),
        )
        .expect("rewriting the manifest");
        let (out, err, code) = e.run(&["run", "--dry-run", &step]);
        assert_eq!(
            code, 2,
            "`deadline_seconds = {bad}` was accepted:\n{out}{err}"
        );
        for said in [".yidam/capabilities.toml", "deadline_seconds"] {
            assert!(
                err.contains(said),
                "the refusal of `deadline_seconds = {bad}` does not name {said}:\n{err}"
            );
        }
    }
}
