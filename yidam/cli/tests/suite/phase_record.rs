//! `yidam phase` — the acts `prelude/PHASES.md` has specified since before anything held one.
//!
//! A phase was a convention about ref names. `cmd/phases.rs` derived `state` from a ref's
//! namespace, so *active* meant *a ref matching a glob*: a phase whose run died halfway
//! through and a phase somebody opened this morning were the same row, and neither the
//! repository nor a reader could tell them apart.
//!
//! Everything here runs the real binary against a real repository and reads the commits it
//! wrote. A record format with no writer, or a resumability claim asserted against a mock,
//! would pass while asserting nothing — the shape this repository keeps finding.
//!
//! # The fixture counts invocations
//!
//! [`corpus`] builds a two-step manifest whose steps append a line to a file outside the
//! repository before doing anything else. So *"a step already recorded is not re-invoked"* is
//! checked by counting how many times the process actually started, rather than by reading
//! the report that claims it did not — which is the assertion a resumable executor owes and
//! the one a report cannot make on its own behalf.

use crate::common::yidam;
use std::path::PathBuf;

use crate::common;

use common::git::out as git;

/// A corpus, the probe file its steps append to, and the temp dir holding both.
struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    fn root(&self) -> PathBuf {
        self.dir.path().join("repo")
    }

    fn probe(&self) -> PathBuf {
        self.dir.path().join("invocations")
    }

    /// How many times each step has been invoked, in order.
    fn invocations(&self) -> Vec<String> {
        std::fs::read_to_string(self.probe())
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn run(&self, args: &[&str]) -> (String, String, bool) {
        let r = self.outcome(args);
        (r.stdout, r.stderr, r.code == 0)
    }

    fn outcome(&self, args: &[&str]) -> common::Run {
        common::Run::of(
            yidam()
                .current_dir(self.root())
                .args(args)
                .env("PROBE", self.probe())
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_SYSTEM", "/dev/null"),
        )
    }

    /// The same, asserting it succeeded and returning stdout.
    fn ok(&self, args: &[&str]) -> String {
        let (stdout, stderr, ok) = self.run(args);
        assert!(ok, "yidam {args:?} failed:\n{stderr}\n{stdout}");
        stdout
    }

    fn json(&self, args: &[&str]) -> serde_json::Value {
        let mut with_format = args.to_vec();
        with_format.extend(["--format", "json"]);
        serde_json::from_str(&self.ok(&with_format)).expect("the report is JSON")
    }

    /// The record as the *ref* carries it.
    ///
    /// Never off the working tree. Every commit `yidam phase` lands moves the ref and leaves
    /// the checkout where it was, so the file on disk is the record from before the last act
    /// — reading it here would make this suite agree with a bug rather than catch one.
    fn record(&self, slug: &str) -> serde_json::Value {
        let text = git(
            &self.root(),
            &["show", &format!("phase/{slug}:.yidam/phases/{slug}.yml")],
        );
        yidam_core::yaml::from_str(&text).expect("the record is YAML")
    }

    /// Bring the checkout up to the commits the run landed.
    ///
    /// `cmd/run` states this rather than leaving it to be discovered: a run advances the
    /// branch and never touches the index, so afterwards your checkout is behind HEAD by as
    /// many commits as the plan landed. Not a defect — RFC-0026 §5 forbids the fix that
    /// would fail halfway on a dirty tree — but a test that switched branches without doing
    /// it would be testing git's refusal.
    fn resync(&self) {
        git(&self.root(), &["reset", "-q", "--hard", "HEAD"]);
    }

    /// Make `second` fail, or stop it failing. The mechanism an interruption is simulated by:
    /// a step that exits nonzero stops the run exactly where a kill would, and unlike a kill
    /// it is deterministic on every machine this suite runs on.
    fn second_fails(&self, fail: bool) {
        let path = self.root().join(".yidam/capabilities/second.sh");
        let body = if fail { "exit 3\n" } else { "" };
        std::fs::write(
            &path,
            format!(
                "#!/bin/sh\nset -eu\nprintf 'second\\n' >> \"$PROBE\"\n{body}\
                 mkdir -p \"$YIDAM_OUT/.yidam/computed\"\n\
                 printf 'second: done\\n' > \"$YIDAM_OUT/.yidam/computed/second.yml\"\n"
            ),
        )
        .unwrap();
        git(&self.root(), &["add", "-A"]);
        git(
            &self.root(),
            &[
                "commit",
                "-q",
                "-m",
                if fail {
                    "fix: second exits nonzero"
                } else {
                    "fix: second completes"
                },
            ],
        );
    }
}

impl Fixture {
    /// Declare a connector and a calculator that runs after it, beside the two steps that run.
    ///
    /// The shape #1463 was filed from: a derived repository whose manifest still declares a
    /// bootstrap connector. This binary refuses `kind = "connector"` by design, so there is no
    /// fix to make to the step — only a plan that has to be resolved around it. Each step
    /// would append to the probe if it ever started, which is how "never invoked" is counted.
    fn declare_connector(&self, only: bool) {
        let manifest = self.root().join(".yidam/capabilities.toml");
        let mut text = if only {
            String::new()
        } else {
            std::fs::read_to_string(&manifest).unwrap()
        };
        text.push_str(
            r#"
[capability.fetch]
kind   = "connector"
run    = ["sh", "-c", "printf 'fetch\n' >> \"$PROBE\""]
pass_env = ["PROBE"]
reads  = [".yidam/corpus/**"]
writes = [".yidam/computed/**"]
verb   = "compute"

[capability.after-fetch]
kind   = "calculator"
run    = ["sh", "-c", "printf 'after-fetch\n' >> \"$PROBE\""]
pass_env = ["PROBE"]
reads  = [".yidam/corpus/**"]
writes = [".yidam/computed/**"]
verb   = "compute"
after  = ["fetch"]
"#,
        );
        std::fs::write(&manifest, text).unwrap();
        git(&self.root(), &["add", "-A"]);
        git(
            &self.root(),
            &["commit", "-q", "-m", "fix: declare the bootstrap connector"],
        );
    }
}

/// A repository with a corpus and a two-step manifest, the second waiting on the first.
///
/// Built by hand rather than from `examples/`: the shipped examples' capabilities are real
/// calculators over a real corpus, and what this suite needs is a step it can make fail on
/// demand and count the invocations of. Mutating a shipped example to get that would make
/// every assertion here about whatever that example happens to declare tomorrow.
fn corpus() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    let caps = root.join(".yidam/capabilities");
    std::fs::create_dir_all(&caps).unwrap();
    std::fs::create_dir_all(root.join(".yidam/corpus")).unwrap();

    std::fs::write(
        root.join(".yidam/corpus/seed.yml"),
        "class: concept\nname: seed\n",
    )
    .unwrap();
    std::fs::write(
        root.join(".yidam/capabilities.toml"),
        r#"
[capability.first]
kind   = "calculator"
run    = ["sh", ".yidam/capabilities/first.sh"]
pass_env = ["PROBE"]
reads  = [".yidam/corpus/**", ".yidam/capabilities/first.sh"]
writes = [".yidam/computed/**"]
verb   = "compute"

[capability.second]
kind   = "calculator"
run    = ["sh", ".yidam/capabilities/second.sh"]
pass_env = ["PROBE"]
reads  = [".yidam/computed/first.yml", ".yidam/capabilities/second.sh"]
writes = [".yidam/computed/**"]
verb   = "compute"
after  = ["first"]
"#,
    )
    .unwrap();
    std::fs::write(
        caps.join("first.sh"),
        "#!/bin/sh\nset -eu\nprintf 'first\\n' >> \"$PROBE\"\n\
         mkdir -p \"$YIDAM_OUT/.yidam/computed\"\n\
         printf 'first: done\\n' > \"$YIDAM_OUT/.yidam/computed/first.yml\"\n",
    )
    .unwrap();
    std::fs::write(
        caps.join("second.sh"),
        "#!/bin/sh\nset -eu\nprintf 'second\\n' >> \"$PROBE\"\n\
         mkdir -p \"$YIDAM_OUT/.yidam/computed\"\n\
         printf 'second: done\\n' > \"$YIDAM_OUT/.yidam/computed/second.yml\"\n",
    )
    .unwrap();

    for args in [
        vec!["init", "-q", "-b", "main"],
        vec!["config", "user.email", "t@yidam.test"],
        vec!["config", "user.name", "Tester"],
        vec!["config", "commit.gpgsign", "false"],
    ] {
        git(&root, &args);
    }
    git(&root, &["add", "-A"]);
    git(
        &root,
        &["commit", "-q", "-m", "genesis: the fixture corpus"],
    );

    Fixture { dir }
}

// ── the snapshot ──────────────────────────────────────────────────────────────

/// `start` pins RFC-0026 §1's input state and lands it where a *ref* carries it.
#[test]
fn start_snapshots_the_input_state_onto_the_phase_branch() {
    let f = corpus();
    let baseline = git(&f.root(), &["rev-parse", "HEAD"]);

    let report = f.json(&["phase", "start", "outcome-axis", "--type", "Investigation"]);
    assert_eq!(report["phase"], "outcome-axis");
    assert_eq!(report["branch"], "phase/outcome-axis");
    assert_eq!(report["type"], "Investigation");
    assert_eq!(report["input"]["commit"], baseline);

    // The record is on the branch, readable from a ref rather than from a checkout — which is
    // what lets `yidam phases` answer for a phase held only as `origin/phase/<slug>`.
    let on_ref = git(
        &f.root(),
        &["show", "phase/outcome-axis:.yidam/phases/outcome-axis.yml"],
    );
    let rec: serde_json::Value = yidam_core::yaml::from_str(&on_ref).unwrap();
    assert_eq!(rec["format_version"], 1);
    assert_eq!(rec["type"], "Investigation");
    assert_eq!(rec["input"]["commit"], baseline);
    assert!(
        rec["input"]["manifest_sha256"].as_str().unwrap().len() == 64,
        "the manifest digest is a sha256: {rec:?}"
    );

    // Operational, so RFC-0026 §2's invariant is untouched: the one verb this layer might
    // have wanted is `phase:`, which is epistemic and which only a person writes.
    let subject = git(
        &f.root(),
        &["log", "-1", "--format=%s", "phase/outcome-axis"],
    );
    assert!(subject.starts_with("scaffold: "), "{subject}");
    assert_eq!(
        git(
            &f.root(),
            &["log", "-1", "--format=%an", "phase/outcome-axis"]
        ),
        "yidam phase"
    );
}

/// The checkout does not move, which is RFC-0026 §5's property and the reason `propose` went
/// onto a temporary index in the first place.
#[test]
fn start_moves_neither_the_checkout_nor_the_working_tree() {
    let f = corpus();
    let before = git(&f.root(), &["rev-parse", "HEAD"]);
    std::fs::write(f.root().join("scratch.txt"), "somebody's work").unwrap();

    f.ok(&["phase", "start", "outcome-axis", "--type", "Investigation"]);

    assert_eq!(git(&f.root(), &["rev-parse", "HEAD"]), before);
    assert_eq!(
        git(&f.root(), &["rev-parse", "--abbrev-ref", "HEAD"]),
        "main"
    );
    assert_eq!(
        std::fs::read_to_string(f.root().join("scratch.txt")).unwrap(),
        "somebody's work",
        "a command that updated the checkout would leave somebody's work where they did not \
         put it"
    );
    assert!(!f.root().join(".yidam/phases").exists());
}

/// A phase is opened once. The second `start` is a refusal, not a second branch.
#[test]
fn start_refuses_a_phase_that_is_already_open() {
    let f = corpus();
    f.ok(&["phase", "start", "outcome-axis", "--type", "Investigation"]);
    let (_, stderr, ok) = f.run(&["phase", "start", "outcome-axis", "--type", "Investigation"]);
    assert!(!ok);
    assert!(stderr.contains("already exists"), "{stderr}");
}

/// The name is refused rather than kebab-ified — the slug is a ref, a file stem and the
/// record's identity at once, and a command that renamed what it was given would make those
/// three agree with each other and with nothing the person typed.
#[test]
fn start_refuses_a_name_that_is_not_the_ref_it_would_become() {
    let f = corpus();
    let (_, stderr, ok) = f.run(&["phase", "start", "Outcome Axis", "--type", "Investigation"]);
    assert!(!ok);
    assert!(
        stderr.contains("outcome-axis"),
        "names the repair: {stderr}"
    );
    assert!(!f.root().join(".git/refs/heads/phase").exists());
}

// ── a name whose record the baseline holds (#3361) ────────────────────────────

const AGAIN: &str = ".yidam/phases/again.yml";

/// Every ref, and how many objects the repository holds.
fn written(f: &Fixture) -> (String, String) {
    (refs(f), git(&f.root(), &["count-objects", "-v"]))
}

/// `start again` with `more` stops with exit code 2 and says each of `says`. It writes no ref, no
/// object and no file.
#[track_caller]
fn start_refuses(f: &Fixture, more: &[&str], says: &[&str]) -> String {
    let status = |f: &Fixture| git(&f.root(), &["status", "--porcelain"]);
    let before = (written(f), status(f));
    let start = ["phase", "start", "again", "--type", "investigation"];
    let r = f.outcome(&[&start, more].concat());
    assert_eq!(r.code, 2, "{}", r.said());
    for said in [AGAIN, "under another name", "Nothing was written"] {
        assert!(r.stderr.contains(said), "missing {said:?}: {}", r.stderr);
    }
    for said in says {
        assert!(r.stderr.contains(said), "missing {said:?}: {}", r.stderr);
    }
    assert_eq!((written(f), status(f)), before);
    r.stderr
}

/// The route a person takes: a phase is settled, which deletes its branch, and its name is used
/// again. The record the first one left stays as it is, and another name opens.
#[test]
fn journey_smoke_a_settled_phase_keeps_its_record_when_its_name_is_used_again() {
    let f = corpus();
    f.ok(&["phase", "start", "again", "--type", "investigation"]);
    git(&f.root(), &["switch", "-q", "phase/again"]);
    commit_on_phase(&f, &["docs/found.md"], "docs: what the phase found");
    f.ok(&["phase", "settle", "--merge"]);
    assert!(!refs(&f).contains("phase/again"), "{}", refs(&f));
    let held = git(&f.root(), &["show", &format!("main:{AGAIN}")]);

    let stderr = start_refuses(&f, &[], &["main already holds the record of a phase named"]);
    assert!(!stderr.contains("Caused by"), "{stderr}");
    f.ok(&["phase", "start", "again-2", "--type", "investigation"]);
    for at in ["main", "phase/again-2"] {
        assert_eq!(git(&f.root(), &["show", &format!("{at}:{AGAIN}")]), held);
    }
}

/// Whatever the file holds, `start` does not write over it, and it says why it could not read it.
#[test]
fn start_refuses_a_record_it_cannot_write_back() {
    let record = |f: &Fixture| {
        f.ok(&["phase", "start", "again", "--type", "investigation"]);
        let text = git(&f.root(), &["show", &format!("phase/again:{AGAIN}")]);
        git(&f.root(), &["branch", "-q", "-D", "phase/again"]);
        text + "\n"
    };
    type Edit = fn(String) -> Vec<u8>;
    let cases: [(Edit, &[&str]); 5] = [
        (
            |_| b"format_version: 99\nphase: again\nfrom_a_later_yidam: kept\n".to_vec(),
            &["again.yml is in format 99", "reads format 1", "install "],
        ),
        (
            |ours| (ours + "owner: someone\n").into_bytes(),
            &["does not know", "`owner`", "install "],
        ),
        (
            |ours| ours.replace("input:\n", "input:\n  seed: 7\n").into_bytes(),
            &["does not know", "`input.seed`", "install "],
        ),
        (
            |_| b"format_version: 1\nphase: again\n".to_vec(),
            &["again.yml does not parse"],
        ),
        (
            |_| b"format_version: 1\nphase: \xff\n".to_vec(),
            &["again.yml is not UTF-8"],
        ),
    ];
    for (edit, says) in cases {
        let f = corpus();
        let text = edit(record(&f));
        std::fs::create_dir_all(f.root().join(".yidam/phases")).unwrap();
        std::fs::write(f.root().join(AGAIN), text).unwrap();
        crate::intersect::pin_release(&f.root(), crate::intersect::LATER);
        commit_all(&f, "scaffold: a record from elsewhere");
        start_refuses(&f, &[], says);
    }
}

/// A link, a directory and a blob this clone lacks are each something, and not an absent record.
#[test]
fn start_reads_no_other_thing_as_an_absent_record() {
    // The index takes a link where the file system may not hold one.
    let f = corpus();
    put(&f, "target", "elsewhere.yml");
    let blob = git(&f.root(), &["hash-object", "-w", "target"]);
    std::fs::remove_file(f.root().join("target")).unwrap();
    let entry = format!("120000,{blob},{AGAIN}");
    git(&f.root(), &["update-index", "--add", "--cacheinfo", &entry]);
    git(&f.root(), &["commit", "-q", "-m", "scaffold: a link"]);
    start_refuses(&f, &[], &["again.yml is a symbolic link"]);

    let f = corpus();
    put(&f, &format!("{AGAIN}/inside.yml"), "x: 1\n");
    commit_all(&f, "scaffold: a directory");
    start_refuses(&f, &[], &["again.yml is a directory"]);

    let f = corpus();
    put(&f, AGAIN, "x: 1\n");
    commit_all(&f, "scaffold: a record");
    let blob = sha(&f, &format!("HEAD:{AGAIN}"));
    let (dir, rest) = blob.split_at(2);
    let object = f.root().join(".git/objects").join(dir).join(rest);
    std::fs::rename(&object, f.dir.path().join("kept")).unwrap();
    start_refuses(&f, &[], &["git could not read", "again.yml"]);
}

/// The commit is what is read. A record only in the working tree is on no baseline, and one
/// deleted only there still is.
#[test]
fn start_asks_the_commit_for_a_record_and_not_the_working_tree() {
    let f = corpus();
    put(&f, AGAIN, "mid-edit\n");
    f.ok(&["phase", "start", "again", "--type", "investigation"]);
    git(&f.root(), &["branch", "-q", "-D", "phase/again"]);

    commit_all(&f, "scaffold: a record");
    std::fs::remove_file(f.root().join(AGAIN)).unwrap();
    start_refuses(&f, &[], &[]);
}

/// A phase abandoned with its branch leaves no record on the baseline, so its name is free.
#[test]
fn the_name_of_an_abandoned_phase_is_free_again() {
    let f = corpus();
    open_and_switch(&f);
    commit_on_phase(&f, &["docs/found.md"], "docs: half an idea");
    git(&f.root(), &["switch", "-q", "main"]);
    git(&f.root(), &["branch", "-q", "-D", "phase/outcome-axis"]);
    f.ok(&["phase", "start", "outcome-axis", "--type", "Synthesis"]);
    assert_eq!(f.record("outcome-axis")["type"], "Synthesis");
}

/// The record is read at the baseline the phase opens from: an elector's position can hold one
/// that `main` does not.
#[test]
fn start_reads_the_record_at_the_position_it_opens_from() {
    let f = collective();
    git(&f.root(), &["switch", "-q", "ma/clerk"]);
    f.ok(&["phase", "start", "again", "--type", "investigation"]);
    git(&f.root(), &["switch", "-q", "phase/again"]);
    commit_on_phase(&f, &["docs/q.md"], "docs: what the clerk found");
    f.ok(&["phase", "settle", "--merge"]);

    let held = "ma/clerk already holds the record";
    start_refuses(&f, &[], &[held]);
    git(&f.root(), &["switch", "-q", "--detach", "ma/clerk"]);
    start_refuses(&f, &["--from", "ma/clerk"], &[held]);

    git(&f.root(), &["switch", "-q", "main"]);
    f.ok(&["phase", "start", "again", "--type", "investigation"]);
}

/// A phase belongs to the corpus at the top of the repository. A record of the same name in a
/// corpus below it is another corpus's, and is not read for it from either directory.
#[test]
fn a_record_in_a_corpus_below_the_top_does_not_take_the_name() {
    let f = corpus();
    put(&f, "sub/.yidam/corpus/seed.yml", "class: concept\n");
    put(&f, &format!("sub/{AGAIN}"), "x: 1\n");
    commit_all(&f, "scaffold: a corpus below this one");
    let from_sub = || {
        let args = ["phase", "start", "again", "--type", "investigation"];
        common::run(&f.root().join("sub"), &args)
    };
    from_sub().ok();
    git(&f.root(), &["branch", "-q", "-D", "phase/again"]);

    put(&f, AGAIN, "x: 1\n");
    commit_all(&f, "scaffold: a record at the top");
    let before = written(&f);
    let r = from_sub();
    assert_eq!(r.code, 2, "{}", r.said());
    assert!(r.stderr.contains("main already holds"), "{}", r.stderr);
    assert_eq!(written(&f), before);
}

// ── the type, and the kuten it is validated against ───────────────────────────

/// RFC-0028 §3 puts the enforcing consumer here: *"#473's `phase start`, validating a declared
/// type against the vendored list."*
#[test]
fn a_declared_type_is_checked_against_the_vendored_kuten() {
    let f = corpus();
    let root = f.root();
    std::fs::create_dir_all(root.join(".yidam/decisions")).unwrap();
    std::fs::create_dir_all(root.join(".yidam/.vendor/prelude/kuten/inquiry")).unwrap();
    std::fs::write(
        root.join(".yidam/decisions/kuten.yml"),
        "kuten: inquiry\nrevision: 2\n",
    )
    .unwrap();
    std::fs::write(
        root.join(".yidam/.vendor/prelude/kuten/inquiry/kuten.yml"),
        "kuten: inquiry\nrevision: 2\nphases:\n  types: [Investigation, Synthesis]\n  \
         commit_share: {low: 0.12, high: 0.27}\n",
    )
    .unwrap();
    git(&root, &["add", "-A"]);
    git(
        &root,
        &["commit", "-q", "-m", "decide: adopt the inquiry kuten"],
    );

    let (_, stderr, ok) = f.run(&["phase", "start", "outcome-axis", "--type", "Extraction"]);
    assert!(!ok, "a type the vendored list omits is refused");
    assert!(stderr.contains("Investigation, Synthesis"), "{stderr}");

    f.ok(&["phase", "start", "outcome-axis", "--type", "Synthesis"]);
    // The revision is recorded beside the sha although the sha already pins it: comparing two
    // integers is RFC-0026's equality check, where re-reading the profile out of a commit is
    // the heuristic in a costume.
    assert_eq!(f.record("outcome-axis")["input"]["kuten"], "inquiry");
    assert_eq!(f.record("outcome-axis")["input"]["kuten_revision"], 2);
}

/// Every repository today holds no kuten — 0 of 18 derived corpora at A0 — and a layer that
/// refused to open a phase without one would be unusable in all of them. RFC-0028 Erratum 1
/// is why there is no default list to fall back to: implementing one is the only way to
/// create the four-element phase-type list in the binary that the section objects to.
#[test]
fn a_repository_holding_no_kuten_records_the_type_and_validates_it_against_nothing() {
    let f = corpus();
    f.ok(&["phase", "start", "outcome-axis", "--type", "Excavation"]);
    let rec = f.record("outcome-axis");
    assert_eq!(rec["type"], "Excavation");
    assert!(rec["input"]["kuten"].is_null(), "{rec:?}");
}

// ── the snapshot is of the commit, not of the checkout (#2851) ─────────────────

const CONFIG: &str = ".yidam/config.toml";
const CAPABILITIES: &str = ".yidam/capabilities.toml";

fn put(f: &Fixture, rel: &str, text: &str) {
    let path = f.root().join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn commit_all(f: &Fixture, subject: &str) {
    git(&f.root(), &["add", "-A"]);
    git(&f.root(), &["commit", "-q", "-m", subject]);
}

/// The sha256 of `rel` as `commit` holds it, or of nothing where it holds no such file.
fn digest_at(f: &Fixture, commit: &str, rel: &str) -> String {
    use sha2::Digest as _;
    let held = common::git::raw(&f.root(), &["cat-file", "blob", &format!("{commit}:{rel}")]);
    let bytes = if held.status.success() {
        held.stdout
    } else {
        Vec::new()
    };
    hex::encode(sha2::Sha256::digest(bytes))
}

/// Open `slug`, hold its record's digests to `input.commit`, and return what stderr said.
#[track_caller]
fn start_records_its_commit(f: &Fixture, slug: &str) -> String {
    let (_, stderr, ok) = f.run(&["phase", "start", slug, "--type", "Investigation"]);
    assert!(ok, "{stderr}");
    let input = f.record(slug)["input"].clone();
    let commit = input["commit"].as_str().unwrap();
    for (key, rel) in [("manifest_sha256", CAPABILITIES), ("config_sha256", CONFIG)] {
        assert_eq!(
            input[key].as_str().unwrap(),
            digest_at(f, commit, rel),
            "{key} is not the digest of {rel} at {commit}"
        );
    }
    stderr
}

/// An edit that is in the checkout and not in the commit is not what the phase began from,
/// whichever of git's three places it is in. The command says which file differs, in one line.
#[test]
fn start_digests_the_commit_and_names_what_the_working_tree_changed() {
    let f = corpus();
    let differs = |stderr: &str| -> Vec<String> {
        stderr
            .lines()
            .filter(|l| l.starts_with("note: "))
            .map(str::to_string)
            .collect()
    };

    // A clean checkout with no config at all: the digest of nothing, and nothing to say.
    let stderr = start_records_its_commit(&f, "clean");
    assert!(differs(&stderr).is_empty(), "{stderr}");

    // Untracked: the commit has no such file, so the record says absent as it always has.
    put(&f, CONFIG, "# untracked\n");
    let stderr = start_records_its_commit(&f, "untracked");
    assert_eq!(differs(&stderr).len(), 1, "{stderr}");
    assert!(differs(&stderr)[0].contains(CONFIG), "{stderr}");
    assert!(!stderr.contains(CAPABILITIES), "{stderr}");
    let of_nothing = f.record("clean")["input"]["config_sha256"].clone();
    assert_eq!(f.record("untracked")["input"]["config_sha256"], of_nothing);

    // Staged and not committed is still not in the commit.
    git(&f.root(), &["add", CONFIG]);
    let stderr = start_records_its_commit(&f, "staged");
    assert!(differs(&stderr)[0].contains(CONFIG), "{stderr}");

    // Committed, and the digest is of the file; then edited, and it stays the commit's.
    commit_all(&f, "scaffold: a config");
    let stderr = start_records_its_commit(&f, "committed");
    assert!(differs(&stderr).is_empty(), "{stderr}");
    assert_ne!(f.record("committed")["input"]["config_sha256"], of_nothing);
    put(&f, CONFIG, "# edited\n");
    let manifest = std::fs::read_to_string(f.root().join(CAPABILITIES)).unwrap();
    put(&f, CAPABILITIES, &format!("{manifest}\n# edited\n"));
    let stderr = start_records_its_commit(&f, "edited");
    let said = differs(&stderr);
    assert_eq!(said.len(), 1, "one line, however many files: {stderr}");
    assert!(
        said[0].contains(CONFIG) && said[0].contains(CAPABILITIES),
        "{stderr}"
    );
    assert_eq!(f.record("edited")["input"], f.record("committed")["input"]);

    // Deleted from the checkout, and the commit still holds it.
    f.resync();
    std::fs::remove_file(f.root().join(CONFIG)).unwrap();
    let stderr = start_records_its_commit(&f, "deleted");
    assert!(differs(&stderr)[0].contains(CONFIG), "{stderr}");
    assert_eq!(f.record("deleted")["input"], f.record("committed")["input"]);
}

/// A file git calls unmodified is not one the note names, though its bytes are not the blob's:
/// a blob committed with CRLF, read under `core.autocrlf` set later.
#[test]
fn start_says_nothing_of_a_file_git_calls_unmodified() {
    let f = corpus();
    git(&f.root(), &["config", "core.autocrlf", "false"]);
    put(&f, CONFIG, "# one\r\n# two\r\n");
    commit_all(&f, "scaffold: a config");
    git(&f.root(), &["config", "core.autocrlf", "true"]);
    let stderr = start_records_its_commit(&f, "converted");
    assert!(!stderr.contains("note: "), "{stderr}");
}

/// A symlinked config is digested as the file it reaches at the commit, not as the link's text.
#[cfg(unix)]
#[test]
fn start_follows_a_committed_symlink_within_the_commit() {
    const TARGET: &str = ".yidam/shared.toml";
    let config_sha = |f: &Fixture, slug: &str| {
        f.record(slug)["input"]["config_sha256"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let start = |f: &Fixture, slug: &str| {
        let (_, stderr, ok) = f.run(&["phase", "start", slug, "--type", "Investigation"]);
        assert!(ok, "{stderr}");
        stderr
    };
    let f = corpus();
    put(&f, TARGET, "# shared\n");
    std::os::unix::fs::symlink("shared.toml", f.root().join(CONFIG)).unwrap();
    commit_all(&f, "scaffold: a shared config");

    let stderr = start(&f, "linked");
    assert!(!stderr.contains("note: "), "{stderr}");
    let held = digest_at(&f, "HEAD", TARGET);
    assert_eq!(config_sha(&f, "linked"), held);

    // An edit to what the link reaches is an edit to the config.
    put(&f, TARGET, "# edited\n");
    let stderr = start(&f, "retargeted");
    assert!(
        stderr.contains("note: ") && stderr.contains(CONFIG),
        "{stderr}"
    );
    assert_eq!(config_sha(&f, "retargeted"), held);

    // A link to nothing the commit holds is a config the commit does not hold.
    std::fs::remove_file(f.root().join(TARGET)).unwrap();
    commit_all(&f, "scaffold: a dangling config");
    let stderr = start(&f, "dangling");
    assert!(!stderr.contains("note: "), "{stderr}");
    assert_eq!(
        config_sha(&f, "dangling"),
        digest_at(&f, "HEAD", "no/such/file")
    );
}

/// The kuten is an input too: the revision recorded, and the list the type is checked against,
/// are the commit's and not an uncommitted adoption's.
#[test]
fn start_reads_the_kuten_at_the_commit_it_records() {
    const DECISION: &str = ".yidam/decisions/kuten.yml";
    const PROFILE: &str = ".yidam/.vendor/prelude/kuten/inquiry/kuten.yml";
    let profile = |types: &str| {
        format!(
            "kuten: inquiry\nrevision: 2\nphases:\n  types: [{types}]\n  \
             commit_share: {{low: 0.12, high: 0.27}}\n"
        )
    };
    let start =
        |f: &Fixture, slug: &str, kind: &str| f.run(&["phase", "start", slug, "--type", kind]);
    let f = corpus();
    put(&f, DECISION, "kuten: inquiry\nrevision: 2\n");
    put(&f, PROFILE, &profile("Investigation"));

    // Adopted in the working tree only: the commit holds no kuten.
    let (_, stderr, ok) = start(&f, "unadopted", "Extraction");
    assert!(ok, "{stderr}");
    assert!(stderr.contains(DECISION), "{stderr}");
    assert!(f.record("unadopted")["input"]["kuten"].is_null());

    commit_all(&f, "decide: adopt the inquiry kuten");
    put(&f, DECISION, "kuten: inquiry\nrevision: 3\n");
    put(&f, PROFILE, &profile("Extraction"));
    let (_, stderr, ok) = start(&f, "widened", "Extraction");
    assert!(!ok, "an uncommitted list admitted the type");
    assert!(stderr.contains(PROFILE), "the refusal says why: {stderr}");
    assert!(
        stderr.contains("inquiry declares: Investigation"),
        "{stderr}"
    );
    let (_, stderr, ok) = start(&f, "held", "Investigation");
    assert!(ok, "{stderr}");
    assert!(
        stderr.contains(DECISION) && stderr.contains(PROFILE),
        "{stderr}"
    );
    assert_eq!(f.record("held")["input"]["kuten_revision"], 2);
}

// ── the run record, and resumption ────────────────────────────────────────────

fn open_and_switch(f: &Fixture) {
    f.ok(&["phase", "start", "outcome-axis", "--type", "Investigation"]);
    git(&f.root(), &["switch", "-q", "phase/outcome-axis"]);
}

/// The plan is recorded before the first step runs, and each step as it completes.
#[test]
fn a_run_records_its_plan_and_then_its_steps() {
    let f = corpus();
    open_and_switch(&f);

    let report = f.json(&["phase", "run"]);
    assert_eq!(
        report["plan"].as_array().unwrap().len(),
        2,
        "the plan orders every dependency before what declares it: {report:?}"
    );
    assert_eq!(report["plan"][0], "first");
    assert_eq!(report["plan"][1], "second");
    assert!(report["remaining"].as_array().unwrap().is_empty());
    assert_eq!(f.invocations(), ["first", "second"]);

    let rec = f.record("outcome-axis");
    let completed: Vec<&str> = rec["completed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["step"].as_str().unwrap())
        .collect();
    assert_eq!(completed, ["first", "second"]);
}

/// #3280: a record a later yidam wrote stops the command that needs it, which names the release
/// the pin does. No step starts and the branch keeps the record. `phases` names it and goes on.
#[test]
fn a_record_in_a_later_format_stops_the_run_and_is_left_as_it_is() {
    let f = corpus();
    open_and_switch(&f);
    let rel = ".yidam/phases/outcome-axis.yml";
    let ours = std::fs::read_to_string(f.root().join(rel)).unwrap();
    assert!(ours.starts_with("format_version: 1\n"), "{ours}");
    let later = ours.replace("format_version: 1\n", "format_version: 2\nby: x\n");
    put(&f, rel, &later);
    commit_all(&f, "phase: a later yidam wrote this record");
    crate::intersect::pin_release(&f.root(), crate::intersect::LATER);
    let tip = git(&f.root(), &["rev-parse", "HEAD"]);

    let said = "HEAD:.yidam/phases/outcome-axis.yml is in format 2, and this yidam reads format 1";
    let install = format!("install {}", crate::intersect::LATER);
    for args in [["phase", "run"], ["phase", "settle"]] {
        let r = f.outcome(&args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stderr);
        assert!(r.stderr.contains(said), "{args:?}: {}", r.stderr);
        assert!(r.stderr.contains(&install), "{args:?}: {}", r.stderr);
    }
    assert!(f.invocations().is_empty());
    assert_eq!(git(&f.root(), &["rev-parse", "HEAD"]), tip);
    assert_eq!(std::fs::read_to_string(f.root().join(rel)).unwrap(), later);

    let r = f.outcome(&["phases"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("phase/outcome-axis"), "{}", r.stdout);
    assert!(
        r.stderr.contains("a phase record was not read"),
        "{}",
        r.stderr
    );
    assert!(
        r.stderr.contains("outcome-axis.yml is in format 2"),
        "{}",
        r.stderr
    );
    assert!(r.stderr.contains(&install), "{}", r.stderr);
}

/// Commit the record on the branch checked out, with `edit` made to it, and return its text.
fn edit_record(f: &Fixture, edit: impl FnOnce(String) -> String) -> String {
    let rel = ".yidam/phases/outcome-axis.yml";
    let text = edit(std::fs::read_to_string(f.root().join(rel)).unwrap());
    put(f, rel, &text);
    commit_all(f, "phase: a later yidam added to this record");
    text
}

/// Hold `phase run` to a stop that names each of `keys` and the release the pin does, and that
/// leaves every ref, the record, the index and the working tree as they were. No step starts.
#[track_caller]
fn the_run_stops_over(f: &Fixture, keys: &str) {
    let rel = ".yidam/phases/outcome-axis.yml";
    let at = |f: &Fixture| {
        let status = git(&f.root(), &["status", "--porcelain"]);
        let record = git(&f.root(), &["show", &format!("HEAD:{rel}")]);
        let on_disk = std::fs::read_to_string(f.root().join(rel)).unwrap();
        (refs(f), status, record, on_disk, f.invocations())
    };
    crate::intersect::pin_release(&f.root(), crate::intersect::LATER);
    let before = at(f);
    let r = f.outcome(&["phase", "run"]);
    assert_eq!(r.code, 2, "{}", r.said());
    let said = format!(
        "HEAD:{rel} holds what this yidam does not know, and writing the file would drop it: \
         {keys}. A later yidam may have written it, so the file is left as it is"
    );
    assert!(r.stderr.contains(&said), "{}", r.stderr);
    let install = format!("install {}", crate::intersect::LATER);
    let first = r.stderr.lines().next().unwrap_or_default();
    assert!(first.ends_with(&install), "{}", r.stderr);
    assert_eq!(at(f), before);
}

/// #3431: a run stops before its first commit where the record holds a key this yidam does not
/// know, because each commit of a run writes the record whole. What only reads goes on.
#[test]
fn a_key_this_yidam_does_not_know_stops_the_run_and_nothing_that_only_reads() {
    for (key, edit) in [
        (
            "`owner`",
            (
                "phase: outcome-axis\n",
                "phase: outcome-axis\nowner: someone\n",
            ),
        ),
        (
            "`input.seed`",
            ("  baseline: main\n", "  baseline: main\n  seed: [1, 2]\n"),
        ),
    ] {
        let f = corpus();
        open_and_switch(&f);
        let text = edit_record(&f, |ours| ours.replace(edit.0, edit.1));
        assert!(text.contains(edit.1), "{text}");
        the_run_stops_over(&f, key);
        assert!(f.invocations().is_empty());

        let plan = f.json(&["phase", "run", "--dry-run"]);
        assert_eq!(plan["remaining"].as_array().unwrap().len(), 2, "{plan}");
        let listed = f.outcome(&["phases", "--format", "json"]);
        assert_eq!(listed.code, 0, "{}", listed.said());
        assert!(!listed.stderr.contains("not read"), "{}", listed.stderr);
        let listed: serde_json::Value = serde_json::from_str(&listed.stdout).unwrap();
        assert_eq!(listed["phases"][0]["source"], "record", "{listed}");
        f.ok(&["phase", "settle"]);
    }
}

/// #3431: a run that was interrupted is stopped in the same way, for a key in any step it has
/// recorded. The step that is left does not start. With the key gone the run completes.
#[test]
fn a_key_in_a_recorded_step_stops_the_run_that_would_resume() {
    let f = corpus();
    f.second_fails(true);
    open_and_switch(&f);
    assert!(!f.run(&["phase", "run"]).2, "the second step fails");
    f.resync();
    f.second_fails(false);

    let ours = f.record("outcome-axis");
    edit_record(&f, |ours| {
        ours.replace("- step: first\n", "- step: first\n  host: a-machine\n") + "owner: someone\n"
    });
    the_run_stops_over(&f, "`completed.host`, `owner`");
    assert_eq!(f.invocations(), ["first", "second"]);

    edit_record(&f, |text| {
        text.replace("  host: a-machine\n", "")
            .replace("owner: someone\n", "")
    });
    assert_eq!(f.record("outcome-axis"), ours);
    f.ok(&["phase", "run"]);
    assert_eq!(f.invocations(), ["first", "second", "second"]);
}

/// #3431: a phase that has got through its plan is not written again, so its run has nothing to
/// drop and goes on. A step added to the manifest gives it something to write.
#[test]
fn a_finished_phase_keeps_an_unknown_key_and_stops_once_its_plan_grows() {
    let f = corpus();
    open_and_switch(&f);
    f.ok(&["phase", "run"]);
    f.resync();
    edit_record(&f, |ours| ours + "owner: someone\n");
    let tip = git(&f.root(), &["rev-parse", "HEAD"]);
    f.ok(&["phase", "run"]);
    assert_eq!(git(&f.root(), &["rev-parse", "HEAD"]), tip);

    let manifest = std::fs::read_to_string(f.root().join(CAPABILITIES)).unwrap();
    let third = "\n[capability.third]\nkind = \"calculator\"\nrun = [\"false\"]\n\
                 reads = [\".yidam/corpus/**\"]\nwrites = [\".yidam/computed/**\"]\n\
                 verb = \"compute\"\n";
    put(&f, CAPABILITIES, &format!("{manifest}{third}"));
    commit_all(&f, "fix: a third step");
    the_run_stops_over(&f, "`owner`");
}

/// #3281: a later step receipt stops the phase before its plan is recorded, so no commit lands.
#[test]
fn a_later_step_receipt_stops_the_phase_before_it_records_a_plan() {
    let f = corpus();
    put(
        &f,
        ".yidam/runs/second.yml",
        "format_version: 4\ninput_state: x\n",
    );
    commit_all(&f, "compute: a receipt from a later yidam");
    open_and_switch(&f);
    let tip = git(&f.root(), &["rev-parse", "HEAD"]);

    let r = f.outcome(&["phase", "run"]);
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(
        r.stderr.contains("second.yml is in format 4"),
        "{}",
        r.stderr
    );
    assert!(f.invocations().is_empty());
    assert_eq!(git(&f.root(), &["rev-parse", "HEAD"]), tip);
}

/// **The resumability claim, counted rather than reported.**
///
/// #473's definition of done: *"`phase run` is resumable: killing it mid-run and re-running
/// completes rather than restarting, with a test."* A step that exits nonzero stops the run
/// exactly where a kill would and is deterministic on every machine, and the probe file says
/// how many times each step's process actually started.
#[test]
fn an_interrupted_run_resumes_at_the_step_it_stopped_on() {
    let f = corpus();
    f.second_fails(true);
    open_and_switch(&f);

    let (_, stderr, ok) = f.run(&["phase", "run"]);
    assert!(!ok, "the run stops where the step failed:\n{stderr}");
    assert_eq!(f.invocations(), ["first", "second"]);

    // The first step's completion is committed before the second is invoked, so the record
    // survives the failure. A record written at the end of a run would have nothing here.
    let rec = f.record("outcome-axis");
    assert_eq!(rec["completed"].as_array().unwrap().len(), 1);
    assert_eq!(rec["completed"][0]["step"], "first");
    assert_eq!(rec["plan"][1], "second");

    // The checkout is behind HEAD by the commits the run landed, so the fixture syncs before
    // it commits again — a `git add -A` over a stale tree would stage the record from before
    // the run and silently undo the very thing this test is about.
    f.resync();
    f.second_fails(false);
    let report = f.json(&["phase", "run"]);
    assert_eq!(report["resumed"], 1);
    let recorded: Vec<&str> = report["completed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["step"].as_str().unwrap())
        .collect();
    assert_eq!(
        recorded,
        ["second"],
        "only the outstanding step is recorded"
    );

    assert_eq!(
        f.invocations(),
        ["first", "second", "second"],
        "`first` was invoked once across both runs — a restart would show it twice"
    );
    assert!(report["remaining"].as_array().unwrap().is_empty());
}

/// #1463: a manifest declaring a step this binary refuses still runs a phase, and the phase
/// can finish.
///
/// Before, the plan was committed with the connector in it and the run stopped on reaching
/// it, so the phase read `interrupted` and nothing could move it on. Now the refused step and
/// its dependent are named in the report, left out of the record's plan, and never started.
#[test]
fn a_refused_step_is_reported_and_left_out_of_the_plan_it_records() {
    let f = corpus();
    f.declare_connector(false);
    open_and_switch(&f);

    let report = f.json(&["phase", "run"]);
    assert_eq!(report["plan"], serde_json::json!(["first", "second"]));
    let refused: Vec<&str> = report["refused"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["step"].as_str().unwrap())
        .collect();
    assert_eq!(refused, ["fetch", "after-fetch"], "{report}");
    assert!(
        report["refused"][0]["because"]
            .as_str()
            .unwrap()
            .contains(r#"`kind = "connector"`"#),
        "{report}"
    );
    assert_eq!(
        f.invocations(),
        ["first", "second"],
        "a refused step, and the step after it, were started"
    );

    let rec = f.record("outcome-axis");
    assert_eq!(rec["plan"], serde_json::json!(["first", "second"]));
    let rows = f.json(&["phases"]);
    assert_eq!(rows["phases"][0]["state"], "active", "{rows}");
}

/// A plan in which nothing can run is refused before the plan commit, so it lands nothing.
#[test]
fn a_plan_nothing_can_run_lands_no_commit() {
    let f = corpus();
    f.declare_connector(true);
    open_and_switch(&f);

    let before = git(&f.root(), &["rev-parse", "HEAD"]);
    let (_, stderr, ok) = f.run(&["phase", "run"]);
    assert!(!ok, "a plan nothing can run succeeded");
    assert!(stderr.contains("nothing was written"), "{stderr}");
    assert!(
        stderr.contains("fetch"),
        "the refusal names the step: {stderr}"
    );
    assert_eq!(git(&f.root(), &["rev-parse", "HEAD"]), before);
    assert!(f.invocations().is_empty());
}

/// A run that stops partway says its commits are not in the checkout, and how to take them.
///
/// The ref moves and the index does not, so after the failure the index reads as a staged
/// revert of the plan commit — the thing #1463 found easy to commit by accident.
#[test]
fn a_run_that_stops_says_how_to_take_what_it_committed() {
    let f = corpus();
    f.second_fails(true);
    open_and_switch(&f);

    let (_, stderr, ok) = f.run(&["phase", "run"]);
    assert!(!ok);
    let line = stderr
        .lines()
        .find(|l| l.contains("git restore --source=HEAD --worktree --staged --"))
        .unwrap_or_else(|| panic!("no restore line:\n{stderr}"));
    for path in [
        ".yidam/phases/outcome-axis.yml",
        ".yidam/computed/first.yml",
    ] {
        assert!(line.contains(path), "`{path}` is not named: {line}");
    }

    // The line it prints is the repair: run it and the checkout is HEAD again.
    let args: Vec<&str> = line.split_whitespace().skip(1).collect();
    git(&f.root(), &args);
    assert_eq!(git(&f.root(), &["status", "--porcelain"]), "");
}

/// The legibility half: an interrupted phase says so where a reader looks.
#[test]
fn an_interrupted_phase_reads_interrupted_and_a_finished_one_reads_active() {
    let f = corpus();
    f.second_fails(true);
    open_and_switch(&f);
    let (_, _, ok) = f.run(&["phase", "run"]);
    assert!(!ok);

    let rows = f.json(&["phases"]);
    let row = &rows["phases"][0];
    assert_eq!(row["ref_name"], "phase/outcome-axis");
    assert_eq!(
        row["state"], "interrupted",
        "ref shape cannot see this — the record is the only evidence there is"
    );
    assert_eq!(row["source"], "record");
    assert_eq!(row["type"], "Investigation");

    let interrupted = rows;
    f.resync();
    f.second_fails(false);
    f.ok(&["phase", "run"]);
    let rows = f.json(&["phases"]);
    assert_eq!(rows["phases"][0]["state"], "active");
    common::assert_prints(
        "phases",
        [&interrupted, &rows],
        &[
            "phases[].source = record",
            "phases[].state = active",
            "phases[].state = interrupted",
            "phases[].type",
        ],
    );

    // A phase whose commit the branch holds as another commit, as a rebase merge leaves it.
    f.resync();
    let root = f.root();
    git(&root, &["switch", "-q", "main"]);
    f.ok(&["phase", "start", "rebased", "--type", "Investigation"]);
    git(&root, &["switch", "-q", "phase/rebased"]);
    commit_on_phase(&f, &["mirror/a.yml"], "scaffold: a mirror");
    git(&root, &["switch", "-q", "main"]);
    commit_on_phase(&f, &["mirror/b.yml"], "scaffold: another");
    git(&root, &["cherry-pick", "main..phase/rebased"]);
    let rebased = f.json(&["phases"]);
    common::assert_prints("phases", [&rebased], &["phases[].state = rewritten"]);
}

/// RFC-0028 §3's ranking, in the case that decides it: the record is authoritative only where
/// ref shape says `active`. A record is committed on the phase's own branch, strictly before
/// the merge that settles it, so it could claim settlement only by predicting one.
#[test]
fn a_merged_phase_reads_settled_however_its_record_stands() {
    let f = corpus();
    f.second_fails(true);
    open_and_switch(&f);
    let (_, _, ok) = f.run(&["phase", "run"]);
    assert!(!ok, "the record is left mid-plan on purpose");

    f.resync();
    git(&f.root(), &["switch", "-q", "main"]);
    git(
        &f.root(),
        &[
            "merge",
            "--no-ff",
            "-q",
            "-m",
            "phase: outcome-axis — what it produced",
            "phase/outcome-axis",
        ],
    );

    let row = &f.json(&["phases"])["phases"][0];
    assert_eq!(row["state"], "settled");
    assert_eq!(
        row["source"], "ref",
        "settlement is a fact about the baseline, which is the question the ref answers"
    );
}

/// The arm every phase in every existing repository is in, and which RFC-0028 §3 keeps
/// forever: *"refs without run records exist forever."*
#[test]
fn a_phase_opened_by_hand_is_still_listed_and_says_its_state_is_inferred() {
    let f = corpus();
    git(&f.root(), &["switch", "-q", "-c", "phase/by-hand"]);
    std::fs::write(f.root().join(".yidam/corpus/note.yml"), "class: concept\n").unwrap();
    git(&f.root(), &["add", "-A"]);
    git(&f.root(), &["commit", "-q", "-m", "establish: a note"]);
    git(&f.root(), &["switch", "-q", "main"]);

    let report = f.json(&["phases"]);
    let row = &report["phases"][0];
    assert_eq!(row["state"], "active");
    assert_eq!(row["source"], "ref");
    assert!(row.get("type").is_none(), "nothing invents a type: {row:?}");

    assert!(
        f.ok(&["phases"]).contains("inferred"),
        "the table says how many rows are an inference and what writes the evidence instead"
    );
}

/// A branch with no record cannot be run: nothing snapshotted what it began from.
#[test]
fn run_refuses_a_phase_branch_carrying_no_record() {
    let f = corpus();
    git(&f.root(), &["switch", "-q", "-c", "phase/by-hand"]);
    let (_, stderr, ok) = f.run(&["phase", "run"]);
    assert!(!ok);
    assert!(stderr.contains("phase start"), "{stderr}");
}

/// RFC-0028 §2 applied to a phase in flight across a re-vendor: annotate, never silently
/// proceed, and never re-validate the type against a list that changed under it.
#[test]
fn a_kuten_that_moves_under_a_phase_is_reported_and_the_phase_still_runs() {
    let f = corpus();
    let root = f.root();
    std::fs::create_dir_all(root.join(".yidam/decisions")).unwrap();
    std::fs::write(
        root.join(".yidam/decisions/kuten.yml"),
        "kuten: inquiry\nrevision: 2\n",
    )
    .unwrap();
    git(&root, &["add", "-A"]);
    git(
        &root,
        &["commit", "-q", "-m", "decide: adopt the inquiry kuten"],
    );
    open_and_switch(&f);

    std::fs::write(
        root.join(".yidam/decisions/kuten.yml"),
        "kuten: inquiry\nrevision: 3\n",
    )
    .unwrap();
    git(&root, &["add", "-A"]);
    git(
        &root,
        &[
            "commit",
            "-q",
            "-m",
            "vendor: the prelude at a later revision",
        ],
    );

    let report = f.json(&["phase", "run"]);
    assert_eq!(report["revision_skew"]["recorded"], 2);
    assert_eq!(report["revision_skew"]["held"], 3);
    assert!(
        report["remaining"].as_array().unwrap().is_empty(),
        "annotated, not refused — refusing would strand the work rather than the mismatch"
    );
}

// ── settle ────────────────────────────────────────────────────────────────────

/// **The invariant, on this layer's second surface.** `phase:` is epistemic, RFC-0026 §2
/// forbids a run authoring one, and `cmd/due.rs` reached the same limit first: *"A person.
/// Merging a phase, or abandoning it, is not a mechanical consequence of a finding."*
#[test]
fn settle_authors_no_commit_and_moves_no_ref() {
    let f = corpus();
    open_and_switch(&f);
    f.ok(&["phase", "run"]);

    let refs_before = git(
        &f.root(),
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    );
    let stdout = f.ok(&["phase", "settle"]);
    let refs_after = git(
        &f.root(),
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    );
    assert_eq!(refs_before, refs_after, "settle moved a ref");

    // Not one `phase:` commit anywhere in the repository — the assertion #473's definition of
    // done asks for, made over the whole object graph rather than over the branch.
    let subjects = git(&f.root(), &["log", "--all", "--format=%s"]);
    assert!(
        !subjects.lines().any(|s| s.starts_with("phase:")),
        "a run wrote a `phase:` commit:\n{subjects}"
    );

    assert!(stdout.contains("git merge --no-ff"), "{stdout}");
    assert!(stdout.contains("a person writes"), "{stdout}");
}

/// The draft is checked against the closed vocabulary, because a subject this tool hands a
/// person to paste is one it is answerable for.
#[test]
fn settle_drafts_a_subject_in_the_commit_vocabulary() {
    let f = corpus();
    open_and_switch(&f);
    f.ok(&["phase", "run"]);

    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["ready"], true);
    let subject = report["subject"].as_str().unwrap();
    assert!(subject.starts_with("phase: outcome-axis — "), "{subject}");
    assert!(report["commits"].as_u64().unwrap() > 0);
    assert!(!report["outputs"].as_array().unwrap().is_empty());
}

/// `PHASES.md`: *a phase that never produces commits is an open inquiry thread, not a settled
/// phase.* And a phase whose plan never completed is one whose outputs are not all there.
#[test]
fn settle_reports_a_phase_that_produced_nothing_as_not_ready() {
    let f = corpus();
    f.second_fails(true);
    open_and_switch(&f);
    let (_, _, ok) = f.run(&["phase", "run"]);
    assert!(!ok);

    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["ready"], false);
    assert_eq!(report["remaining"][0], "second");
    assert!(
        f.ok(&["phase", "settle"]).contains("open inquiry thread"),
        "the refusal names PHASES.md's own remedy"
    );
}

// ── settle and the upstream question (#1469) ──────────────────────────────────

/// Commit `files` on the open phase branch under `subject`.
fn commit_on_phase(f: &Fixture, files: &[&str], subject: &str) {
    for p in files {
        let path = f.root().join(p);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "x\n").unwrap();
        git(&f.root(), &["add", p]);
    }
    git(&f.root(), &["commit", "-q", "-m", subject]);
}

/// **#1469.** One corpus carried four workarounds across ~4,500 commits and filed none,
/// because the norm was prose read at session start and nothing asked when a workaround was
/// written. A phase that adds files outside every laid-out directory is asked at settle, with
/// a drafted `from:derived-repo` body — and still files nothing, moves no ref and gates nothing.
#[test]
fn settle_asks_about_files_added_outside_the_laid_out_directories() {
    let f = corpus();
    open_and_switch(&f);
    f.ok(&["phase", "run"]);
    commit_on_phase(
        &f,
        &[
            "mirror/claim.ont.yml",
            "mirror/source.ont.yml",
            "corpora.toml",
        ],
        "scaffold: mirror the sibling's ontology",
    );

    let refs_before = git(
        &f.root(),
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    );
    let report = f.json(&["phase", "settle"]);
    let up = &report["upstream"];
    assert_eq!(
        report["ready"], true,
        "the question is not a gate: {report}"
    );
    assert_eq!(up["repository"], "rigpai/yidam", "{up}");
    assert_eq!(
        up["unlaid"],
        serde_json::json!([
            "corpora.toml",
            "mirror/claim.ont.yml",
            "mirror/source.ont.yml"
        ]),
        "{up}"
    );
    let draft = up["draft"].as_str().expect("a draft when nothing is cited");
    assert!(draft.contains("- `mirror/` (2 file(s))"), "{draft}");

    let text = f.ok(&["phase", "settle"]);
    assert!(text.contains("nothing was filed"), "{text}");
    assert!(
        text.contains("gh issue create --repo rigpai/yidam --label \"from:derived-repo\""),
        "{text}"
    );
    let refs_after = git(
        &f.root(),
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    );
    assert_eq!(refs_before, refs_after, "settle moved a ref");
}

/// A phase whose commits already cite the template's tracker has reported, and is asked
/// nothing. The tracker is `.yidam.toml`'s `origin`, so a derivation of a fork cites the fork.
#[test]
fn settle_asks_nothing_of_a_phase_that_cites_the_templates_tracker() {
    let f = corpus();
    std::fs::write(
        f.root().join(".yidam.toml"),
        "[yidam]\norigin = \"git@github.com:someone/fork.git\"\ncommit = \"abc123\"\n",
    )
    .unwrap();
    git(&f.root(), &["add", ".yidam.toml"]);
    git(&f.root(), &["commit", "-q", "-m", "vendor: pin the fork"]);
    open_and_switch(&f);
    f.ok(&["phase", "run"]);

    // Cites the wrong tracker: still asked, and the draft carries this repository's pin.
    commit_on_phase(
        &f,
        &["tools/fetch.sh"],
        "scaffold: fetch around rigpai/yidam#1466",
    );
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["upstream"]["repository"], "someone/fork");
    assert!(
        report["upstream"]["draft"]
            .as_str()
            .unwrap()
            .contains("commit = \"abc123\""),
        "{report}"
    );

    commit_on_phase(
        &f,
        &["tools/pin.sh"],
        "scaffold: pin until someone/fork#7 lands",
    );
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["upstream"]["cited"], serde_json::json!([7]));
    assert!(report["upstream"].get("draft").is_none(), "{report}");
    assert!(
        !f.ok(&["phase", "settle"]).contains("nothing was filed"),
        "a phase that reported is asked nothing"
    );
}

/// Domain tooling in a laid-out directory is the corpus's own compute layer, not a workaround,
/// and asking about it would have fired on half the phases of a working corpus.
#[test]
fn settle_asks_nothing_of_a_phase_that_added_only_laid_out_paths() {
    let f = corpus();
    open_and_switch(&f);
    f.ok(&["phase", "run"]);
    commit_on_phase(
        &f,
        &[
            "crates/ground/src/lib.rs",
            "web/index.html",
            "docs/notes.md",
        ],
        "scaffold: a crate, a page, a note",
    );
    let report = f.json(&["phase", "settle"]);
    assert_eq!(
        report["upstream"]["unlaid"],
        serde_json::json!([]),
        "{report}"
    );
    assert!(report["upstream"].get("draft").is_none());
}

// ── settle and the REGEN blocks ───────────────────────────────────────────────

/// A README carrying one REGEN block with its placeholder, committed on the baseline before
/// the phase opens — the state every scaffolded block is in until something refreshes it.
/// A `phase run` folds the block into its `compute:` commit (RFC-0054 §2.2), so a test that
/// needs it stale at `settle` puts the placeholder back afterwards with [`stale_again`].
fn with_block(f: &Fixture, command: &str) {
    std::fs::write(
        f.root().join("README.md"),
        format!(
            "# fixture\n\n<!-- REGEN: yidam {command} -->\n_Run `yidam regen` to populate._\n\
             <!-- /REGEN -->\n"
        ),
    )
    .unwrap();
    git(&f.root(), &["add", "README.md"]);
    git(
        &f.root(),
        &[
            "commit",
            "-q",
            "-m",
            "scaffold: a README with a REGEN block",
        ],
    );
}

/// The placeholder recommitted on the phase branch after a `phase run`, which refreshed the
/// block in its own commit. What a hand edit to a block file leaves behind.
fn stale_again(f: &Fixture, command: &str) {
    let readme = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    assert!(
        !readme.contains("_Run `yidam regen` to populate._"),
        "the run did not fold the block it made stale:\n{readme}"
    );
    with_block(f, command);
}

/// **#1066.** Closing a phase requires the blocks to be current, and `settle` never touched
/// them, so every repository ran `regen` by hand one commit before the phase commit — 101 of
/// 118 phase commits in the reporting corpus. Now `settle` refreshes what is stale, stages
/// it, and prints the `regen:` commit ahead of the merge. It still writes no commit and
/// moves no ref, which is the invariant the test above pins and this one re-asserts.
#[test]
fn settle_refreshes_a_stale_block_stages_it_and_writes_no_commit() {
    let f = corpus();
    with_block(&f, "status");
    open_and_switch(&f);
    f.ok(&["phase", "run"]);
    f.resync();
    stale_again(&f, "status");

    // The block is stale before settle, or nothing below measures anything.
    let (_, _, current) = f.run(&["regen", "--check"]);
    assert!(!current, "the placeholder block passes `regen --check`");

    let head = git(&f.root(), &["rev-parse", "HEAD"]);
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["ready"], true, "{report}");
    assert_eq!(report["regen"]["passed"], true, "{report}");
    assert_eq!(report["regen"]["staged"], serde_json::json!(["README.md"]));
    assert!(report["regen"]["stale"].as_array().unwrap().is_empty());
    assert!(report["regen"]["dirty"].as_array().unwrap().is_empty());

    assert_eq!(
        git(&f.root(), &["rev-parse", "HEAD"]),
        head,
        "settle wrote a commit"
    );
    assert_eq!(
        git(&f.root(), &["diff", "--cached", "--name-only"]).trim(),
        "README.md",
        "the refreshed block is staged, and nothing else is"
    );
    f.ok(&["regen", "--check"]);

    // The merge carries the `regen:` commit, so the draft counts it: the branch's commits
    // plus one. The README is in `regen.staged` and not among the outputs (#2852).
    let on_branch: usize = git(&f.root(), &["rev-list", "--count", "HEAD", "^main"])
        .parse()
        .unwrap();
    assert_eq!(report["commits"], on_branch + 1, "{report}");
    assert!(
        !report["outputs"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("README.md")),
        "{report}"
    );
    assert!(
        report["subject"]
            .as_str()
            .unwrap()
            .contains(&format!("{} commits", on_branch + 1)),
        "{report}"
    );

    let stdout = f.ok(&["phase", "settle"]);
    let lines: Vec<&str> = stdout.lines().map(str::trim).collect();
    let commit = lines
        .iter()
        .position(|l| l.starts_with("git commit -m \"regen:"))
        .unwrap_or_else(|| panic!("no `regen:` commit in the sequence:\n{stdout}"));
    let switch = lines
        .iter()
        .position(|l| l.starts_with("git switch main"))
        .unwrap();
    assert!(
        commit < switch,
        "the `regen:` commit goes before the merge:\n{stdout}"
    );
}

/// A second `settle` before the person has run the sequence finds nothing stale — the
/// refresh is on disk — and still prints the `regen:` commit, because the index holds it and
/// `git merge --no-ff` refuses a dirty index. A sequence that dropped the line would hand
/// back a merge git refuses.
#[test]
fn settle_keeps_printing_the_regen_commit_while_it_is_staged() {
    let f = corpus();
    with_block(&f, "status");
    open_and_switch(&f);
    f.ok(&["phase", "run"]);
    f.resync();
    stale_again(&f, "status");
    f.ok(&["phase", "settle"]);

    let report = f.json(&["phase", "settle"]);
    assert!(report["regen"]["stale"].as_array().unwrap().is_empty());
    assert_eq!(report["regen"]["staged"], serde_json::json!(["README.md"]));
    assert!(
        f.ok(&["phase", "settle"])
            .contains("git commit -m \"regen:"),
        "the staged refresh dropped out of the sequence"
    );
}

/// A block is generated from the tree, and CI checks it against the commit's. A checkout
/// that differs from `HEAD` — here, the one `phase run` leaves behind — would yield a block
/// the gate calls stale, so nothing is refreshed and the sync is named instead.
#[test]
fn settle_refuses_to_refresh_over_a_checkout_that_is_not_the_commit() {
    let f = corpus();
    with_block(&f, "status");
    open_and_switch(&f);
    f.ok(&["phase", "run"]);
    f.resync();
    stale_again(&f, "status");
    // A checkout that is not the commit, as `phase run` leaves one behind.
    let readme = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    std::fs::write(f.root().join("README.md"), format!("{readme}\nMid-edit.\n")).unwrap();

    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["ready"], false, "{report}");
    assert_eq!(report["regen"]["passed"], false);
    assert!(!report["regen"]["stale"].as_array().unwrap().is_empty());
    assert!(!report["regen"]["dirty"].as_array().unwrap().is_empty());
    assert!(report["regen"]["staged"].as_array().unwrap().is_empty());
    assert!(
        std::fs::read_to_string(f.root().join("README.md"))
            .unwrap()
            .contains("_Run `yidam regen` to populate._"),
        "the block was refreshed from a tree that is not the commit's"
    );
    assert!(
        git(&f.root(), &["diff", "--cached", "--name-only"])
            .lines()
            .all(|l| l != "README.md"),
        "settle staged a block it did not refresh"
    );
    let stdout = f.ok(&["phase", "settle"]);
    assert!(stdout.contains("Not ready"), "{stdout}");
    assert!(stdout.contains("git reset --hard HEAD"), "{stdout}");

    f.resync();
    assert_eq!(f.json(&["phase", "settle"])["ready"], true);
}

/// A block no generator writes cannot be made current by a refresh, so the phase is not
/// ready with `regen --check`'s own remedy — rather than ready, and red on the first push.
#[test]
fn settle_refuses_a_block_no_generator_writes() {
    let f = corpus();
    with_block(&f, "statsu");
    open_and_switch(&f);
    f.ok(&["phase", "run"]);
    f.resync();

    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["ready"], false, "{report}");
    assert_eq!(report["regen"]["passed"], false);
    assert_eq!(report["regen"]["unclaimed"][0]["generator"], "statsu");
    let stdout = f.ok(&["phase", "settle"]);
    assert!(stdout.contains("no generator writes"), "{stdout}");
    assert!(!stdout.contains("git merge --no-ff"), "{stdout}");
}

// ── the report contract ───────────────────────────────────────────────────────

/// Every `--format json` here carries the envelope, and its fields are the documented ones.
///
/// This is `capability_run.rs`'s bargain, which `NO_REPORT` in `report_goldens.rs` states for
/// `run`: a writing command stays out of the shared fixture and asserts the envelope and its own
/// fields in its own suite, against a corpus it built. The next test holds the same reports to
/// `report.schema.json`.
#[test]
fn every_phase_report_carries_the_envelope_and_its_documented_fields() {
    let f = corpus();

    let start = f.json(&["phase", "start", "outcome-axis", "--type", "Investigation"]);
    git(&f.root(), &["switch", "-q", "phase/outcome-axis"]);
    let run = f.json(&["phase", "run"]);
    let settle = f.json(&["phase", "settle"]);

    for (name, report) in [("start", &start), ("run", &run), ("settle", &settle)] {
        assert_eq!(report["format_version"], "1", "{name}");
        assert!(report["yidam"]["version"].is_string(), "{name}");
        assert!(report["yidam"]["commit"].is_string(), "{name}");
        assert!(report["root"].is_string(), "{name}");
        // Every phase report names the phase and its type, so a consumer holding three of
        // them can key on one thing rather than on where each came from.
        assert_eq!(report["phase"], "outcome-axis", "{name}");
        assert_eq!(report["type"], "Investigation", "{name}");
        assert_eq!(report["branch"], "phase/outcome-axis", "{name}");
    }

    for key in ["from", "commit", "record", "input"] {
        assert!(
            start.get(key).is_some(),
            "start is missing `{key}`: {start}"
        );
    }
    for key in [
        "dry_run",
        "plan",
        "completed",
        "remaining",
        "resumed",
        "refused",
    ] {
        assert!(run.get(key).is_some(), "run is missing `{key}`: {run}");
    }
    for key in [
        "baseline",
        "commits",
        "baseline_ahead",
        "outputs",
        "remaining",
        "ready",
        "not_ready",
        "merge_refuses",
        "subject",
        "regen",
        "upstream",
    ] {
        assert!(
            settle.get(key).is_some(),
            "settle is missing `{key}`: {settle}"
        );
    }
    for key in ["passed", "stale", "unclaimed", "staged", "dirty"] {
        assert!(
            settle["regen"].get(key).is_some(),
            "settle's `regen` is missing `{key}`: {settle}"
        );
    }

    // `revision_skew` is absent rather than null where there is none — the distinction the
    // record's own `Option` fields keep, so a consumer never has to tell "no kuten moved"
    // from "this binary does not report it".
    assert!(settle.get("revision_skew").is_none(), "{settle}");
}

/// The whole of each phase report, held to `report.schema.json` (#2747): a phase whose kuten moved,
/// that added files outside every laid-out directory, and that `settle` refused, then merged.
#[test]
fn every_phase_report_carries_what_the_contract_declares() {
    let f = corpus();
    let root = f.root();
    let kuten = |revision: u32| {
        std::fs::create_dir_all(root.join(".yidam/decisions")).unwrap();
        let text = format!("kuten: inquiry\nrevision: {revision}\n");
        std::fs::write(root.join(".yidam/decisions/kuten.yml"), text).unwrap();
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "vendor: a kuten"]);
    };
    // A step this binary does not invoke, which `phase run` leaves out of its plan and names.
    f.declare_connector(false);
    kuten(2);
    let start = f.json(&["phase", "start", "outcome-axis", "--type", "Investigation"]);
    git(&root, &["switch", "-q", "phase/outcome-axis"]);
    kuten(3);
    let plan = f.json(&["phase", "run", "--dry-run"]);
    // The second step fails, so the phase has one left.
    f.second_fails(true);
    assert!(!f.run(&["phase", "run"]).2);
    f.resync();
    let open = f.json(&["phase", "settle"]);
    f.second_fails(false);
    let run = f.json(&["phase", "run"]);
    f.resync();
    commit_on_phase(&f, &["mirror/a.yml"], "scaffold: a mirror");
    let asked = f.json(&["phase", "settle"]);
    commit_on_phase(&f, &["mirror/b.yml"], "scaffold: until rigpai/yidam#7");

    // A block that is stale over a checkout that is not the commit, then over one that is, then
    // one nothing writes.
    with_block(&f, "status");
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    std::fs::write(root.join("README.md"), format!("{readme}\nMid-edit.\n")).unwrap();
    let dirty = f.json(&["phase", "settle"]);
    f.resync();
    let staged = f.json(&["phase", "settle"]);
    f.resync();
    with_block(&f, "statsu");
    let unclaimed = f.json(&["phase", "settle"]);
    with_block(&f, "status");
    let merged = f.json(&["phase", "settle", "--merge"]);

    common::assert_emits("phase start", [&start], &[]);
    common::assert_shape("phase start", [&start], &[]);
    // A second phase over the same input: every step's result still stands, so it runs none.
    f.resync();
    f.json(&["phase", "start", "second-axis", "--type", "Investigation"]);
    git(&root, &["switch", "-q", "phase/second-axis"]);
    let fresh = f.json(&["phase", "run"]);
    let runs = [&plan, &run, &fresh];
    common::assert_emits("phase run", runs, &[]);
    common::assert_shape("phase run", runs, &[]);
    // A block that cannot be generated, in a file `--merge` would refuse over.
    put(&f, "README.md", UNCOUNTABLE);
    let failed = f.json(&["phase", "settle"]);
    f.resync();
    // An edit staged inside a block.
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    let edited = readme.replace("<!-- /REGEN -->", "Mine.\n<!-- /REGEN -->");
    put_and_add(&f, "README.md", &edited);
    let block = f.json(&["phase", "settle"]);
    f.resync();
    let node = ".yidam/corpus/concept/extra.yml";
    put(&f, node, "class: concept\nname: extra\n");
    let counted = f.json(&["phase", "settle"]);
    std::fs::remove_file(root.join(node)).unwrap();
    git(&root, &["branch", "-f", "main", "HEAD"]);
    let level = f.json(&["phase", "settle"]);
    let settles = [
        &open, &asked, &dirty, &staged, &unclaimed, &merged, &failed, &block, &counted, &level,
    ];
    common::assert_emits("phase settle", settles, &[]);
    // Always null: the merge carries the refreshed blocks, so no commit goes before it.
    // And the reason that needs a generator reading outside the tree, which `cmd/phase/tests.rs`
    // asks of the judgement itself.
    let unmade = "not_ready[].reason = blocks-stale-after-refresh";
    // This one needs a git directory that refuses a write, which `chmod` makes on unix alone:
    // `settle_is_not_ready_where_it_cannot_check_the_commit`.
    let unchecked = "not_ready[].reason = blocks-not-checked";
    common::assert_shape(
        "phase settle",
        settles,
        &["merged.regen", unmade, unchecked],
    );
}

/// `--dry-run` resolves the plan and writes nothing — `cmd/run`'s rule, on this surface.
#[test]
fn a_dry_run_plans_and_writes_nothing() {
    let f = corpus();
    open_and_switch(&f);

    let before = git(&f.root(), &["rev-parse", "HEAD"]);
    let report = f.json(&["phase", "run", "--dry-run"]);
    assert_eq!(report["dry_run"], true);
    assert_eq!(report["plan"].as_array().unwrap().len(), 2);
    assert_eq!(report["remaining"].as_array().unwrap().len(), 2);
    assert!(report["completed"].as_array().unwrap().is_empty());

    assert_eq!(git(&f.root(), &["rev-parse", "HEAD"]), before);
    assert!(f.invocations().is_empty(), "a dry run invoked a step");
}

// ── settle --merge ────────────────────────────────────────────────────────────

/// Every ref and the sha it stands at, for asserting a refusal moved nothing.
fn refs(f: &Fixture) -> String {
    git(
        &f.root(),
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    )
}

/// **#1452, owner decision 1 on #1438.** `--merge` writes the `--no-ff` merge PHASES.md asks
/// for: two parents, the baseline first; the phase tip's tree exactly; `yidam phase` as author
/// and the person as committer. Then the checkout is on the baseline and the branch is gone.
#[test]
fn settle_merge_writes_the_merge_under_the_phase_author() {
    let f = corpus();
    open_and_switch(&f);
    f.ok(&["phase", "run"]);
    f.resync();
    let base_before = git(&f.root(), &["rev-parse", "main"]);
    let tip = git(&f.root(), &["rev-parse", "HEAD"]);

    let report = f.json(&["phase", "settle", "--merge"]);
    let merged = &report["merged"];
    assert_eq!(merged["switched"], true, "{report}");
    assert_eq!(merged["deleted"], true, "{report}");
    assert!(merged["regen"].is_null(), "{report}");

    let root = f.root();
    assert_eq!(git(&root, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    assert_eq!(
        git(&root, &["rev-parse", "main^1"]),
        base_before,
        "the baseline is the first parent"
    );
    assert_eq!(
        git(&root, &["rev-parse", "main^2"]),
        tip,
        "the phase is the second"
    );
    assert_eq!(
        git(&root, &["rev-parse", "main^{tree}"]),
        git(&root, &["rev-parse", &format!("{tip}^{{tree}}")]),
        "the merge introduced something the phase did not hold"
    );
    assert_eq!(
        git(&root, &["log", "-1", "--format=%an <%ae>|%cn", "main"]),
        "yidam phase <phase@yidam>|Tester"
    );
    let subject = git(&root, &["log", "-1", "--format=%s", "main"]);
    assert_eq!(subject, report["subject"].as_str().unwrap());
    assert!(subject.starts_with("phase: outcome-axis — "), "{subject}");
    assert!(
        git(&root, &["branch", "--list", "phase/outcome-axis"]).is_empty(),
        "the phase branch was left behind"
    );
    assert!(git(&root, &["status", "--porcelain"]).is_empty());

    // And `phases` reads it settled, from the ref shape alone.
    let phases = f.json(&["phases"]);
    assert!(
        !phases.to_string().contains("\"active\""),
        "a merged phase still reads active: {phases}"
    );
}

/// **The rework #1438 set out to remove.** After a hand merge, a `regen` on the baseline
/// followed about twice a round. `--merge` writes the merge from the index — the phase tip's
/// tree plus the blocks `settle` refreshed (RFC-0054 §2.1) — so `regen --check` holds on the
/// baseline, no `regen:` commit lands on the phase branch, and nothing follows the merge.
#[test]
fn settle_merge_leaves_the_baseline_passing_regen_check() {
    let f = corpus();
    with_block(&f, "status");
    open_and_switch(&f);
    f.ok(&["phase", "run"]);
    f.resync();
    stale_again(&f, "status");
    let tip = git(&f.root(), &["rev-parse", "HEAD"]);

    let report = f.json(&["phase", "settle", "--merge"]);
    let merged = &report["merged"];
    assert!(merged["regen"].is_null(), "{report}");

    let root = f.root();
    let (stdout, stderr, current) = f.run(&["regen", "--check"]);
    assert!(
        current,
        "the baseline is stale after --merge:\n{stdout}\n{stderr}"
    );
    assert!(git(&root, &["status", "--porcelain"]).is_empty());

    // One commit: the phase side of the merge is the tip settle checked, and the merge holds
    // the refresh and nothing else.
    assert_eq!(
        git(&root, &["rev-parse", "main^2"]),
        tip,
        "a commit landed on the phase branch before the merge"
    );
    assert_eq!(
        git(&root, &["diff", "--name-only", &tip, "main"]),
        "README.md",
        "the merge carries something besides the refreshed block"
    );
    assert_eq!(
        git(&root, &["log", "-1", "--format=%s", "main"]),
        report["merged"]["subject"].as_str().unwrap(),
        "something was committed after the merge"
    );
}

/// `--summary` replaces the tally, which PHASES.md asks a person to do with the draft.
#[test]
fn settle_merge_takes_the_summary_in_place_of_the_tally() {
    let f = corpus();
    open_and_switch(&f);
    f.ok(&["phase", "run"]);
    f.resync();
    f.ok(&[
        "phase",
        "settle",
        "--merge",
        "--summary",
        "the outcome axis is computed",
    ]);
    assert_eq!(
        git(&f.root(), &["log", "-1", "--format=%s", "main"]),
        "phase: outcome-axis — the outcome axis is computed"
    );
}

/// **Article V, the case it rules out.** A baseline that moved on since the phase branched
/// would make the merge combine two trees, and the combination is something neither side
/// held. Refused, with nothing written.
#[test]
fn settle_merge_refuses_a_baseline_that_moved_on() {
    let f = corpus();
    open_and_switch(&f);
    f.ok(&["phase", "run"]);
    f.resync();
    let root = f.root();
    git(&root, &["switch", "-q", "main"]);
    std::fs::write(root.join("NOTES.md"), "elsewhere\n").unwrap();
    git(&root, &["add", "NOTES.md"]);
    git(&root, &["commit", "-q", "-m", "scaffold: notes"]);
    git(&root, &["switch", "-q", "phase/outcome-axis"]);

    let before = refs(&f);
    let (stdout, stderr, ok) = f.run(&["phase", "settle", "--merge"]);
    assert!(!ok, "a moved baseline was merged:\n{stdout}");
    assert!(stderr.contains("has moved on"), "{stderr}");
    assert!(stderr.contains("Nothing was merged"), "{stderr}");
    assert_eq!(refs(&f), before, "a refusal moved a ref");
}

// ── a baseline that has moved on, without `--merge` (#3314) ───────────────────

const MOVED: &str = "main has moved on since phase/outcome-axis branched from it, so this merge \
                     would combine two trees rather than record one";

/// Commit `files` on `main`, one commit each, and come back to the phase.
fn move_main(f: &Fixture, files: &[&str]) {
    git(&f.root(), &["switch", "-q", "main"]);
    for file in files {
        commit_on_phase(f, &[file], "docs: written on the baseline meanwhile");
    }
    git(&f.root(), &["switch", "-q", "phase/outcome-axis"]);
}

/// The warning is in the text and the count in the JSON. Neither `ready`, `not_ready` nor the
/// exit code follows it, no ref moves, and `--merge` refuses in the same words.
#[track_caller]
fn warns_of(f: &Fixture, ahead: usize, ready: bool) -> String {
    let before = refs(f);
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["baseline_ahead"], ahead, "{report}");
    assert_eq!(report["ready"], ready, "{report}");
    assert_eq!(reasons(&report).is_empty(), ready, "{report}");
    let text = f.ok(&["phase", "settle"]);
    for said in [
        &format!("Warning: {MOVED}"),
        &format!("It has {ahead} commit(s) that the phase lacks"),
        "`git merge main` on phase/outcome-axis",
        "then run `yidam phase settle` again",
    ] {
        assert_eq!(text.matches(said).count(), 1, "{said:?} in: {text}");
    }
    assert_eq!(text.contains("Ready."), ready, "{text}");
    assert_eq!(refs(f), before);
    text
}

#[track_caller]
fn warns_of_nothing(f: &Fixture) -> String {
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["baseline_ahead"], 0, "{report}");
    let text = f.ok(&["phase", "settle"]);
    assert!(
        !text.contains("moved on") && !text.contains("Warning"),
        "{text}"
    );
    text
}

/// Plain `settle` says that the baseline moved, and what it says to do clears it.
#[test]
fn settle_warns_of_a_baseline_that_moved_on_and_is_ready_all_the_same() {
    let f = with_current_block();
    assert!(warns_of_nothing(&f).contains("or `--merge` writes it:"));

    move_main(&f, &["docs/a.md", "docs/b.md"]);
    let text = warns_of(&f, 2, true);
    assert!(
        text.contains("`--merge` refuses until the phase holds main:")
            && text.contains("git merge --no-ff"),
        "{text}"
    );
    assert!(refuses_to_merge(&f, "main").contains(MOVED));

    git(&f.root(), &["merge", "-q", "--no-edit", "main"]);
    warns_of_nothing(&f);
    f.ok(&["phase", "settle", "--merge"]);
}

/// With a refresh staged git would refuse the merge that the warning asks for, so it says to
/// commit that first. Done in that order, the next `settle` has nothing to warn of.
#[test]
fn the_warning_has_the_staged_refresh_committed_first() {
    let f = with_current_block();
    stale_again(&f, "status");
    move_main(&f, &["docs/a.md"]);
    let text = warns_of(&f, 1, true);
    let first = text.find("Commit the refreshed blocks").expect(&text);
    assert!(first < text.find("`git merge main`").unwrap(), "{text}");
    assert!(!common::git::succeeded(
        &f.root(),
        &["merge", "-q", "--no-edit", "main"]
    ));

    run_as_printed(&f, &text, "");
    git(&f.root(), &["merge", "-q", "--no-edit", "main"]);
    warns_of_nothing(&f);
}

/// The warning stands beside each other thing `settle` can say.
#[test]
fn the_warning_reads_beside_what_else_settle_says() {
    // Nothing printed to run, because something else is staged beside a refresh.
    let f = with_current_block();
    stale_again(&f, "status");
    move_main(&f, &["docs/a.md"]);
    f.ok(&["phase", "settle"]);
    put_and_add(&f, "notes.md", "Mine.\n");
    let text = warns_of(&f, 1, true);
    assert!(
        text.contains("notes.md") && !text.contains("git merge --no-ff"),
        "{text}"
    );

    // Not ready.
    let f = corpus();
    open_and_switch(&f);
    move_main(&f, &["docs/a.md"]);
    let text = warns_of(&f, 1, false);
    assert!(text.contains("Not ready to settle."), "{text}");

    // The baseline checked out in another worktree, which is where the merge is written.
    let f = with_current_block();
    move_main(&f, &["docs/a.md"]);
    let other = f.dir.path().join("other");
    git(
        &f.root(),
        &["worktree", "add", "-q", other.to_str().unwrap(), "main"],
    );
    let text = warns_of(&f, 1, true);
    assert!(
        text.contains("is checked out at") && text.contains("git -C"),
        "{text}"
    );
}

/// A branch the baseline already holds has nothing to merge, so no merge is warned of. The count
/// is still a fact.
#[test]
fn a_phase_the_baseline_already_holds_is_counted_and_not_warned_of() {
    let f = corpus();
    open_and_switch(&f);
    git(&f.root(), &["branch", "-f", "main", "HEAD"]);
    move_main(&f, &["docs/a.md"]);
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["baseline_ahead"], 1, "{report}");
    assert!(
        reasons(&report).contains(&"no-commits".to_string()),
        "{report}"
    );
    let text = f.ok(&["phase", "settle"]);
    assert!(!text.contains("Warning"), "{text}");
}

/// A checkout that is not the commit — the one `phase run` leaves — is not refreshed by
/// `settle`, so it is not ready; and an edit in progress beside staged blocks is somebody's
/// work, which the switch at the end would carry onto the baseline.
#[test]
fn settle_merge_refuses_a_checkout_that_is_not_the_commit() {
    let f = corpus();
    open_and_switch(&f);
    f.ok(&["phase", "run"]);
    let before = refs(&f);
    let (_, stderr, ok) = f.run(&["phase", "settle", "--merge"]);
    assert!(!ok);
    assert!(stderr.contains("git reset --hard HEAD"), "{stderr}");
    assert_eq!(refs(&f), before);

    f.resync();
    std::fs::write(
        f.root().join(".yidam/corpus/seed.yml"),
        "class: concept\nname: edited\n",
    )
    .unwrap();
    let (_, stderr, ok) = f.run(&["phase", "settle", "--merge"]);
    assert!(!ok, "an edit in progress was carried into a merge");
    assert!(stderr.contains(".yidam/corpus/seed.yml"), "{stderr}");
    assert_eq!(refs(&f), before);
}

/// Not ready is not merged: `--merge` adds a writer, not a looser gate.
#[test]
fn settle_merge_refuses_a_phase_that_is_not_ready() {
    let f = corpus();
    f.second_fails(true);
    open_and_switch(&f);
    let (_, _, ok) = f.run(&["phase", "run"]);
    assert!(!ok);
    f.resync();
    let before = refs(&f);
    let r = f.outcome(&["phase", "settle", "--merge"]);
    let stderr = &r.refuted().stderr;
    assert!(stderr.contains("Not ready"), "{stderr}");
    assert!(stderr.contains("Nothing was merged"), "{stderr}");
    assert_eq!(refs(&f), before);
}

/// Moving the baseline's ref under a checkout of it elsewhere would leave that checkout
/// reading as a revert of the phase.
#[test]
fn settle_merge_refuses_a_baseline_checked_out_in_another_worktree() {
    let f = corpus();
    open_and_switch(&f);
    f.ok(&["phase", "run"]);
    f.resync();
    let other = f.dir.path().join("other");
    git(
        &f.root(),
        &["worktree", "add", "-q", other.to_str().unwrap(), "main"],
    );
    let before = refs(&f);
    let (_, stderr, ok) = f.run(&["phase", "settle", "--merge"]);
    assert!(!ok);
    assert!(stderr.contains("another worktree"), "{stderr}");
    assert_eq!(refs(&f), before);
}

// ── the baseline a phase settles back onto (#2840) ────────────────────────────

/// `yidam init --example rulebook`: three electors, each on an `ma/*` branch.
fn collective() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let f = Fixture { dir };
    std::fs::create_dir(f.root()).unwrap();
    common::git::init(&f.root(), "t@yidam.test", "Tester");
    git(&f.root(), &["config", "commit.gpgsign", "false"]);
    f.ok(&["init", "--example", "rulebook"]);
    f
}

/// [`collective`], with phase `q2` opened from `ma/clerk`, checked out, and one commit into it.
fn clerks_phase() -> Fixture {
    let f = collective();
    git(&f.root(), &["switch", "-q", "ma/clerk"]);
    f.ok(&["phase", "start", "q2", "--type", "investigation"]);
    git(&f.root(), &["switch", "-q", "phase/q2"]);
    commit_on_phase(&f, &["docs/q2.md"], "docs: what the clerk found");
    f
}

fn sha(f: &Fixture, rev: &str) -> String {
    git(&f.root(), &["rev-parse", rev])
}

/// The row `yidam phases` prints for phase `q2`, read at `root`.
fn row_of_q2(f: &Fixture) -> serde_json::Value {
    let report = f.json(&["phases"]);
    let rows = report["phases"].as_array().unwrap();
    rows.iter()
        .find(|r| r["ref_name"].as_str().unwrap().ends_with("phase/q2"))
        .unwrap_or_else(|| panic!("no row for q2: {report}"))
        .clone()
}

/// Rewrite the record on the phase checked out as an older binary would have written it.
fn forget_the_baseline(f: &Fixture, slug: &str) {
    let rel = format!(".yidam/phases/{slug}.yml");
    let text = std::fs::read_to_string(f.root().join(&rel)).unwrap();
    let older: String = text
        .lines()
        .filter(|l| !l.trim_start().starts_with("baseline:"))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_ne!(older, text, "the record named no baseline: {text}");
    put(f, &rel, &older);
    commit_all(f, "scaffold: a record from before the baseline was held");
}

/// A phase opened from an elector's position settles onto it, and `main` does not move.
#[test]
fn settle_merge_lands_a_phase_on_the_position_it_was_opened_from() {
    let f = clerks_phase();
    assert_eq!(f.record("q2")["input"]["baseline"], "ma/clerk");
    let (main, clerk, tip) = (sha(&f, "main"), sha(&f, "ma/clerk"), sha(&f, "HEAD"));
    // The opening commit and the one above: the clerk's own position is not the phase's work.
    let row = row_of_q2(&f);
    assert_eq!(
        (&row["state"], &row["commits"]),
        (&"active".into(), &2.into())
    );

    let report = f.json(&["phase", "settle", "--merge"]);
    assert_eq!(report["baseline"], "ma/clerk", "{report}");
    assert_eq!(report["commits"], 2, "{report}");
    assert_eq!(sha(&f, "main"), main, "main moved");
    assert_eq!(sha(&f, "ma/clerk^1"), clerk);
    assert_eq!(sha(&f, "ma/clerk^2"), tip);
    assert_eq!(
        git(&f.root(), &["branch", "--show-current"]),
        "ma/clerk",
        "the checkout is left on the baseline"
    );
    assert!(report["merged"]["deleted"].as_bool().unwrap(), "{report}");
}

/// Without `--merge` the commands name the position, and the phase they settle reads settled:
/// here, in `yidam status`, and in a clone that holds both branches only as remote ones.
#[test]
fn a_phase_settled_by_hand_onto_its_position_reads_settled() {
    let f = clerks_phase();
    let main = sha(&f, "main");
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["baseline"], "ma/clerk", "{report}");
    let text = f.ok(&["phase", "settle"]);
    assert!(text.contains("git switch ma/clerk"), "{text}");
    assert!(!text.contains("git switch main"), "{text}");

    f.resync();
    let root = f.root();
    git(&root, &["switch", "-q", "ma/clerk"]);
    let merge = "phase: q2 — what the clerk found";
    git(&root, &["merge", "-q", "--no-ff", "-m", merge, "phase/q2"]);
    assert_eq!(sha(&f, "main"), main);
    assert_eq!(row_of_q2(&f)["state"], "settled");
    let status = f.json(&["status"]);
    // The example's own resolution branch is the other one.
    assert_eq!(status["settled_phases"], 2, "{status}");
    assert_eq!(status["active_phases"], 0, "{status}");

    let clone = Fixture {
        dir: tempfile::tempdir().unwrap(),
    };
    git(&root, &["switch", "-q", "main"]);
    git(
        clone.dir.path(),
        &["clone", "-q", root.to_str().unwrap(), "repo"],
    );
    let row = row_of_q2(&clone);
    assert_eq!(row["ref_name"], "origin/phase/q2");
    assert_eq!(row["state"], "settled", "{row}");
}

/// An older record names no baseline. Where the repository has positions it could mean any of
/// them, so `settle` asks and moves nothing; where it has none it can only mean `main`.
#[test]
fn a_record_naming_no_baseline_settles_onto_main_or_asks() {
    let f = clerks_phase();
    forget_the_baseline(&f, "q2");
    let before = refs(&f);
    for args in [&["phase", "settle"][..], &["phase", "settle", "--merge"]] {
        let (_, stderr, ok) = f.run(args);
        assert!(!ok);
        assert!(
            stderr.contains("--baseline <branch>") && stderr.contains("main, ma/"),
            "{stderr}"
        );
    }
    assert_eq!(refs(&f), before, "a refusal moved a ref");
    let main = sha(&f, "main");
    let named = ["phase", "settle", "--baseline", "ma/clerk", "--merge"];
    assert_eq!(f.json(&named)["baseline"], "ma/clerk");
    assert_eq!(sha(&f, "main"), main);

    let f = corpus();
    open_and_switch(&f);
    forget_the_baseline(&f, "outcome-axis");
    commit_on_phase(&f, &["docs/a.md"], "docs: an output");
    let report = f.json(&["phase", "settle", "--merge"]);
    assert_eq!(report["baseline"], "main", "{report}");
    assert!(report["merged"].is_object(), "{report}");
}

/// The position may have been renamed or deleted since. `settle` says so rather than falling back
/// to `main`, and takes the new name; a name the record contradicts is refused.
#[test]
fn settle_takes_a_renamed_baseline_by_name_and_no_other() {
    let f = clerks_phase();
    let before = refs(&f);
    let (_, stderr, ok) = f.run(&["phase", "settle", "--baseline", "main", "--merge"]);
    assert!(!ok, "the record was overruled");
    assert!(stderr.contains("was opened from ma/clerk"), "{stderr}");
    assert_eq!(refs(&f), before);

    git(&f.root(), &["branch", "-m", "ma/clerk", "ma/registrar"]);
    let before = refs(&f);
    let (_, stderr, ok) = f.run(&["phase", "settle", "--merge"]);
    assert!(!ok, "a phase whose baseline is gone was settled");
    assert!(
        stderr.contains("ma/clerk") && stderr.contains("--baseline"),
        "{stderr}"
    );
    for (name, why) in [("docs", "not a baseline"), ("ma/clerk", "no local branch")] {
        let (_, stderr, ok) = f.run(&["phase", "settle", "--baseline", name]);
        assert!(!ok);
        assert!(stderr.contains(why), "{stderr}");
    }
    assert_eq!(refs(&f), before);
    // Compared with `main` for want of its own baseline, so it is still listed and in flight.
    assert_eq!(row_of_q2(&f)["state"], "active");

    let (main, registrar) = (sha(&f, "main"), sha(&f, "ma/registrar"));
    f.ok(&["phase", "settle", "--baseline", "ma/registrar", "--merge"]);
    assert_eq!(sha(&f, "main"), main);
    assert_eq!(sha(&f, "ma/registrar^1"), registrar);
}

/// A clone holding the position only as `origin/ma/clerk` is told how to make the branch.
#[test]
fn settle_names_the_branch_to_make_where_only_the_remote_has_the_position() {
    let f = clerks_phase();
    let root = f.root();
    git(
        &root,
        &["update-ref", "refs/remotes/origin/ma/clerk", "ma/clerk"],
    );
    git(&root, &["branch", "-q", "-D", "ma/clerk"]);
    let (_, stderr, ok) = f.run(&["phase", "settle"]);
    assert!(!ok);
    assert!(
        stderr.contains("git branch ma/clerk origin/ma/clerk"),
        "{stderr}"
    );
    assert_eq!(row_of_q2(&f)["commits"], 2);

    // The branch still exists, so `--baseline` cannot overrule the record here either.
    let before = refs(&f);
    for name in ["main", "ma/clerk"] {
        let (_, stderr, ok) = f.run(&["phase", "settle", "--baseline", name, "--merge"]);
        assert!(!ok, "{name} overruled a baseline the remote still has");
        assert!(
            stderr.contains("git branch ma/clerk origin/ma/clerk"),
            "{stderr}"
        );
        assert_eq!(refs(&f), before, "a refusal moved a ref");
    }

    // Renamed, with the old name left behind on the remote. The refusal says how to drop it.
    git(&root, &["branch", "ma/registrar", "origin/ma/clerk"]);
    let renamed = ["phase", "settle", "--baseline", "ma/registrar"];
    let (_, stderr, ok) = f.run(&renamed);
    assert!(!ok);
    assert!(
        stderr.contains("git branch -d -r origin/ma/clerk"),
        "{stderr}"
    );
    git(&root, &["branch", "-q", "-d", "-r", "origin/ma/clerk"]);
    assert_eq!(f.json(&renamed)["baseline"], "ma/registrar");
}

/// A remote's own name may hold a slash. The position it holds still outranks `--baseline`, and
/// is still listed (#2921).
#[test]
fn a_position_on_a_remote_whose_name_has_a_slash_is_found() {
    let f = clerks_phase();
    let root = f.root();
    git(&root, &["remote", "add", "team/origin", "/nowhere"]);
    git(
        &root,
        &[
            "update-ref",
            "refs/remotes/team/origin/ma/clerk",
            "ma/clerk",
        ],
    );
    git(&root, &["branch", "-q", "-D", "ma/clerk"]);

    let before = refs(&f);
    let (_, stderr, ok) = f.run(&["phase", "settle", "--baseline", "main", "--merge"]);
    assert!(!ok, "main overruled a baseline the remote still has");
    assert!(
        stderr.contains("git branch ma/clerk team/origin/ma/clerk"),
        "{stderr}"
    );
    assert_eq!(refs(&f), before, "a refusal moved a ref");

    let report = f.json(&["phases"]);
    let rows = report["phases"].as_array().unwrap();
    let held = "team/origin/ma/clerk";
    let row = rows.iter().find(|r| r["ref_name"] == held);
    assert_eq!(row.expect("not listed")["state"], "position", "{report}");
}

/// `x/ma/clerk` on a remote is a branch of that name, and not the position `ma/clerk`.
#[test]
fn a_branch_that_only_ends_like_the_position_does_not_hold_it() {
    let f = clerks_phase();
    let root = f.root();
    git(&root, &["remote", "add", "origin", "/nowhere"]);
    git(
        &root,
        &["update-ref", "refs/remotes/origin/x/ma/clerk", "ma/clerk"],
    );
    git(&root, &["branch", "-m", "ma/clerk", "ma/registrar"]);
    let settle = ["phase", "settle", "--baseline", "ma/registrar"];
    assert_eq!(f.json(&settle)["baseline"], "ma/registrar");
}

/// A phase held only on a remote whose name has a slash is listed against its position there (#2921).
#[test]
fn a_phase_on_a_remote_whose_name_has_a_slash_is_compared_with_its_position() {
    let f = clerks_phase();
    let root = f.root();
    git(
        &root,
        &["remote", "add", "team/origin", root.to_str().unwrap()],
    );
    git(&root, &["fetch", "-q", "team/origin"]);
    git(&root, &["switch", "-q", "main"]);
    git(&root, &["branch", "-q", "-D", "ma/clerk", "phase/q2"]);
    let row = row_of_q2(&f);
    assert_eq!(row["ref_name"], "team/origin/phase/q2");
    assert_eq!(row["commits"], 2, "{row}");
    assert_eq!(row["baseline_assumed"], false, "{row}");
}

/// Only a phase settles onto what a record names. A resolution branch that carries a phase's
/// record, under the same last segment, still settles onto `main`.
#[test]
fn a_resolution_branch_is_not_compared_with_a_phase_records_baseline() {
    let f = clerks_phase();
    let root = f.root();
    git(&root, &["branch", "rigpa/q2", "phase/q2"]);
    git(&root, &["switch", "-q", "main"]);
    let merge = "rigpa: q2 — what the positions agreed";
    git(&root, &["merge", "-q", "--no-ff", "-m", merge, "rigpa/q2"]);
    let report = f.json(&["phases"]);
    let rows = report["phases"].as_array().unwrap();
    let row = rows.iter().find(|r| r["ref_name"] == "rigpa/q2").unwrap();
    assert_eq!(row["state"], "settled", "{row}");
    assert_eq!(row_of_q2(&f)["state"], "active");
}

/// `phases` compares a phase with `main` where its record names no baseline, or one that is gone.
/// It says so in both formats, and says nothing where the record decided (#2895).
#[test]
fn phases_says_where_it_assumed_the_baseline() {
    const SAID: &str = "compared with main because it was assumed";
    let f = clerks_phase();
    assert_eq!(row_of_q2(&f)["baseline_assumed"], false);
    // The record names `main`, and `main` is what it is compared with.
    git(&f.root(), &["switch", "-q", "main"]);
    f.ok(&["phase", "start", "q3", "--type", "investigation"]);
    // Opened by hand, so there is no record to say either way.
    git(&f.root(), &["branch", "phase/by-hand"]);
    let report = f.json(&["phases"]);
    for row in report["phases"].as_array().unwrap() {
        let recorded = ["phase/q2", "phase/q3"].contains(&row["ref_name"].as_str().unwrap());
        let assumed = row.get("baseline_assumed");
        assert_eq!(assumed, recorded.then_some(&false.into()), "{row}");
    }
    assert!(!f.ok(&["phases"]).contains(SAID));

    git(&f.root(), &["branch", "-m", "ma/clerk", "ma/registrar"]);
    assert_eq!(row_of_q2(&f)["baseline_assumed"], true, "the name is gone");
    let text = f.ok(&["phases"]);
    let note = text.split_once(SAID).expect(&text).1;
    assert!(
        note.contains("phase/q2") && note.contains("--baseline <branch>"),
        "{text}"
    );
    git(&f.root(), &["branch", "-m", "ma/registrar", "ma/clerk"]);
    assert_eq!(row_of_q2(&f)["baseline_assumed"], false);

    git(&f.root(), &["switch", "-q", "phase/q2"]);
    forget_the_baseline(&f, "q2");
    assert_eq!(row_of_q2(&f)["baseline_assumed"], true);
    let report = f.json(&["phases"]);
    common::assert_prints("phases", [&report], &["phases[].baseline_assumed"]);
    let text = f.ok(&["phases"]);
    let note = text.split_once(SAID).expect(&text).1;
    assert!(
        note.contains("phase/q2") && !note.contains("phase/q3"),
        "{text}"
    );
    assert!(note.contains("--baseline <branch>"), "{text}");

    // A resolution branch carries the record and is not a phase that settles by it.
    git(&f.root(), &["branch", "rigpa/q2", "phase/q2"]);
    let report = f.json(&["phases"]);
    let rows = report["phases"].as_array().unwrap();
    let row = rows.iter().find(|r| r["ref_name"] == "rigpa/q2").unwrap();
    assert!(row["type"].is_string(), "{row}");
    assert!(row.get("baseline_assumed").is_none(), "{row}");
}

/// With no position, `settle` takes `main` without asking, so the note gives no advice. A settled
/// phase is not named, and its JSON row still says that the baseline was assumed (#2895).
#[test]
fn the_note_on_an_assumed_baseline_asks_for_nothing_that_settle_would_not() {
    const SAID: &str = "because it was assumed";
    let f = corpus();
    open_and_switch(&f);
    forget_the_baseline(&f, "outcome-axis");
    let assumed = || f.json(&["phases"])["phases"][0]["baseline_assumed"].clone();
    assert_eq!(assumed(), true);
    let text = f.ok(&["phases"]);
    assert!(text.contains(SAID), "{text}");
    assert!(!text.contains("--baseline"), "{text}");

    commit_on_phase(&f, &["docs/a.md"], "docs: an output");
    f.ok(&["phase", "settle"]);
    let merge = "phase: outcome-axis — an output";
    git(&f.root(), &["switch", "-q", "main"]);
    git(
        &f.root(),
        &["merge", "-q", "--no-ff", "-m", merge, "phase/outcome-axis"],
    );
    assert_eq!(assumed(), true);
    let text = f.ok(&["phases"]);
    assert!(text.contains("settled") && !text.contains(SAID), "{text}");

    // Nothing to assume, and nothing compared.
    git(&f.root(), &["branch", "-m", "main", "trunk"]);
    assert!(assumed().is_null());
}

/// Only a baseline is recorded as one. `--from` refuses any other branch, and a phase opened on
/// one records none, which in a repository with no positions still settles onto `main`.
#[test]
fn only_a_baseline_is_recorded_as_the_baseline() {
    let f = corpus();
    git(&f.root(), &["switch", "-q", "-c", "draft"]);
    let from = ["phase", "start", "a", "--type", "x", "--from", "draft"];
    let (_, stderr, ok) = f.run(&from);
    assert!(!ok);
    assert!(stderr.contains("`draft` is not a baseline"), "{stderr}");

    f.ok(&["phase", "start", "a", "--type", "x"]);
    assert!(f.record("a")["input"]["baseline"].is_null());
    git(&f.root(), &["switch", "-q", "phase/a"]);
    commit_on_phase(&f, &["docs/a.md"], "docs: an output");
    assert_eq!(f.json(&["phase", "settle"])["baseline"], "main");

    git(&f.root(), &["switch", "-q", "main"]);
    f.ok(&["phase", "start", "b", "--type", "x"]);
    assert_eq!(f.record("b")["input"]["baseline"], "main");
}

// ── what counts as the phase's own work (#2852) ───────────────────────────────

/// `settle` finds this phase not ready because nothing in it is its own, and `--merge` moves no
/// ref.
#[track_caller]
fn assert_idle(f: &Fixture) {
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["ready"], false, "{report}");
    assert_eq!(report["outputs"], serde_json::json!([]), "{report}");
    let before = refs(f);
    let r = f.outcome(&["phase", "settle", "--merge"]);
    let stderr = &r.refuted().stderr;
    assert!(
        stderr.contains("Nothing here is this phase's own work"),
        "{stderr}"
    );
    assert!(stderr.contains("question node"), "{stderr}");
    assert!(stderr.contains("Nothing was merged"), "{stderr}");
    assert_eq!(refs(f), before, "a refusal moved a ref");
}

/// The record `start` commits is not an output, and neither is a REGEN block, whether `settle`
/// staged the refresh or a person has committed it. One commit of the phase's own is enough.
#[test]
fn a_phase_whose_only_change_is_bookkeeping_is_not_ready() {
    let f = corpus();
    with_block(&f, "status");
    f.ok(&["regen", "--commit"]);
    f.ok(&["phase", "start", "outcome-axis", "--type", "Investigation"]);
    git(&f.root(), &["switch", "-q", "phase/outcome-axis"]);
    assert_idle(&f);

    stale_again(&f, "status");
    assert_idle(&f);
    assert_eq!(
        git(&f.root(), &["diff", "--cached", "--name-only"]),
        "README.md",
        "the refresh is staged and is not the phase's work"
    );
    git(&f.root(), &["commit", "-q", "-m", "regen: a refresh"]);
    assert_idle(&f);

    commit_on_phase(&f, &["docs/found.md"], "docs: what the phase found");
    let report = f.json(&["phase", "settle", "--merge"]);
    assert_eq!(report["outputs"], serde_json::json!(["docs/found.md"]));
    assert!(
        report["merged"]["subject"]
            .as_str()
            .unwrap()
            .ends_with("across 1 file"),
        "{report}"
    );
}

/// A moved file is one output, at its new path.
#[test]
fn a_moved_file_is_one_output() {
    let f = corpus();
    commit_on_phase(&f, &["docs/before.md"], "docs: a page");
    open_and_switch(&f);
    git(&f.root(), &["mv", "docs/before.md", "docs/after.md"]);
    git(&f.root(), &["commit", "-q", "-m", "docs: the page moves"]);
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["outputs"], serde_json::json!(["docs/after.md"]));
    assert!(
        report["subject"]
            .as_str()
            .unwrap()
            .ends_with("across 1 file"),
        "{report}"
    );
}

/// Text outside a block is the phase's, in a file that also holds one.
#[test]
fn prose_beside_a_block_is_an_output() {
    let f = corpus();
    with_block(&f, "status");
    f.ok(&["regen", "--commit"]);
    open_and_switch(&f);
    let readme = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    put(
        &f,
        "README.md",
        &format!("{readme}\nWhat the phase found.\n"),
    );
    commit_all(&f, "docs: a finding in the readme");
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["outputs"], serde_json::json!(["README.md"]));
    assert_eq!(report["ready"], true, "{report}");
}

/// A step that was invoked and reproduced the committed bytes is work, and the record is the only
/// place that says so. One that was skipped was not invoked, and is not.
#[test]
fn a_phase_whose_steps_ran_and_changed_nothing_is_ready_and_one_that_skipped_them_is_not() {
    let f = corpus();
    f.ok(&["run"]);
    f.resync();
    open_and_switch(&f);
    let run = f.json(&["phase", "run"]);
    assert_eq!(run["completed"][0]["outcome"], "skipped", "{run}");
    f.resync();
    assert_idle(&f);

    // What the first step reads moved, and what it writes did not.
    let f = corpus();
    f.ok(&["run"]);
    f.resync();
    put(
        &f,
        ".yidam/corpus/seed.yml",
        "class: concept\nname: moved\n",
    );
    commit_all(&f, "revise: seed is renamed");
    open_and_switch(&f);
    let run = f.json(&["phase", "run"]);
    assert_eq!(run["completed"][0]["outcome"], "ran", "{run}");
    assert!(run["completed"][0].get("commit").is_none(), "{run}");
    f.resync();
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["outputs"], serde_json::json!([]), "{report}");
    assert_eq!(report["ready"], true, "{report}");
    let text = f.ok(&["phase", "settle", "--merge"]);
    assert!(
        text.contains("1 step(s) ran and changed no file here"),
        "{text}"
    );
    assert!(
        text.contains("1 step run, no file changed on the branch"),
        "{text}"
    );
}

// ── a staged file is a refresh by its content (#2843) ─────────────────────────

/// A phase with work of its own over a README whose block is current.
fn with_current_block() -> Fixture {
    let f = corpus();
    with_block(&f, "status");
    f.ok(&["regen", "--commit"]);
    open_and_switch(&f);
    commit_on_phase(&f, &["docs/found.md"], "docs: what the phase found");
    f.ok(&["regen", "--commit"]);
    f
}

/// `--merge` refuses, names `rel`, and moves no ref.
#[track_caller]
fn refuses_to_merge(f: &Fixture, rel: &str) -> String {
    let before = refs(f);
    let (stdout, stderr, ok) = f.run(&["phase", "settle", "--merge"]);
    assert!(!ok, "somebody's text was merged as a refresh:\n{stdout}");
    assert!(stderr.contains(rel), "{stderr}");
    assert!(stderr.contains("Nothing was merged"), "{stderr}");
    assert_eq!(refs(f), before, "a refusal moved a ref");
    assert_no_scratch(f);
    stderr
}

/// The checkout `settle` generates blocks in is gone, and so is git's record of it.
#[track_caller]
fn assert_no_scratch(f: &Fixture) {
    let left: Vec<_> = std::fs::read_dir(f.root().join(".git"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with("yidam-"))
        .collect();
    assert!(left.is_empty(), "left behind: {left:?}");
    let listed = git(&f.root(), &["worktree", "list"]);
    assert_eq!(listed.lines().count(), 1, "{listed}");
}

fn put_and_add(f: &Fixture, rel: &str, text: &str) {
    put(f, rel, text);
    git(&f.root(), &["add", rel]);
}

/// Text staged beside a block is not a refresh of it, alone or with one.
#[test]
fn settle_merge_refuses_text_staged_beside_a_block() {
    let f = with_current_block();
    let readme = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    put_and_add(&f, "README.md", &format!("{readme}Personal prose\n"));
    refuses_to_merge(&f, "README.md");
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["regen"]["staged"], serde_json::json!([]), "{report}");

    // Beside a refresh that is staged in the same file.
    let f = with_current_block();
    stale_again(&f, "status");
    f.json(&["phase", "settle"]);
    let readme = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    assert!(!readme.contains("_Run `yidam regen` to populate._"));
    put_and_add(&f, "README.md", &format!("{readme}Personal prose\n"));
    refuses_to_merge(&f, "README.md");
}

/// The refresh alone merges, in a file with two blocks as in one with one.
#[test]
fn settle_merge_takes_a_staged_refresh_of_two_blocks() {
    let f = with_current_block();
    let two = "# fixture\n\n<!-- REGEN: yidam status -->\nstale\n<!-- /REGEN -->\n\nBetween.\n\n\
               <!-- REGEN: yidam decisions-log -->\nstale\n<!-- /REGEN -->\n";
    put(&f, "README.md", two);
    put(&f, ".yidam/decisions/README.md", two);
    commit_all(&f, "docs: two blocks in each");
    let staged = f.json(&["phase", "settle"])["regen"]["staged"].clone();
    assert!(!staged.as_array().unwrap().is_empty(), "{staged}");

    // Text between the blocks is refused, and without it the same index merges.
    let readme = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    put_and_add(
        &f,
        "README.md",
        &readme.replace("Between.", "Personal prose."),
    );
    refuses_to_merge(&f, "README.md");
    put_and_add(&f, "README.md", &readme);
    let report = f.json(&["phase", "settle", "--merge"]);
    assert!(report["merged"].is_object(), "{report}");
    assert_eq!(git(&f.root(), &["show", "main:README.md"]), readme.trim());
    assert_no_scratch(&f);
}

/// An untracked node changes what `regen` writes here and not what it writes from the commit. So
/// nothing is refreshed, the node is named, and committing it is the way out.
#[test]
fn settle_names_an_untracked_file_that_a_block_would_count() {
    const NODE: &str = ".yidam/corpus/concept/extra.yml";
    let f = with_current_block();
    let readme = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    put(&f, NODE, "class: concept\nname: extra\n");
    put(&f, "notes.md", "Mine.\n");
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["ready"], false, "{report}");
    assert_eq!(report["regen"]["staged"], serde_json::json!([]), "{report}");
    // The note no block reads is not named beside it.
    assert_eq!(
        report["regen"]["dirty"],
        serde_json::json!([NODE]),
        "{report}"
    );
    assert_eq!(
        std::fs::read_to_string(f.root().join("README.md")).unwrap(),
        readme,
        "a count that includes an untracked node was written"
    );
    assert_eq!(git(&f.root(), &["diff", "--cached", "--name-only"]), "");
    let stderr = refuses_to_merge(&f, NODE);
    assert!(stderr.contains("not committed"), "{stderr}");
    assert!(!stderr.contains("git reset --hard"), "{stderr}");

    // Refreshed and staged by hand, the block is refused with the same cause.
    f.ok(&["regen"]);
    git(&f.root(), &["add", "README.md"]);
    let stderr = refuses_to_merge(&f, "README.md");
    assert!(stderr.contains(NODE), "{stderr}");
    git(&f.root(), &["reset", "-q", "--hard", "HEAD"]);

    git(&f.root(), &["add", NODE]);
    git(&f.root(), &["commit", "-q", "-m", "establish: extra"]);
    let report = f.json(&["phase", "settle", "--merge"]);
    assert!(report["merged"].is_object(), "{report}");
}

/// An untracked file no block reads stops nothing.
#[test]
fn settle_refreshes_beside_an_untracked_file_no_block_reads() {
    let f = with_current_block();
    stale_again(&f, "status");
    put(&f, "notes.md", "Mine.\n");
    let report = f.json(&["phase", "settle", "--merge"]);
    assert_eq!(report["regen"]["staged"], serde_json::json!(["README.md"]));
    assert!(report["merged"].is_object(), "{report}");
    assert_no_scratch(&f);
}

/// What a killed run left is removed by the next one that needs a checkout.
#[test]
fn settle_sweeps_the_checkout_a_killed_run_left() {
    let f = with_current_block();
    let left = f.root().join(format!(".git/yidam-fold-{}-0", u32::MAX));
    let left = left.to_str().unwrap();
    git(&f.root(), &["worktree", "add", "-q", "--detach", left]);
    stale_again(&f, "status");
    f.json(&["phase", "settle", "--merge"]);
    assert_no_scratch(&f);
}

/// An edit inside a block makes it stale over a checkout that is not the commit, so the phase is
/// not ready: nothing overwrites the edit, and nothing merges it.
#[test]
fn settle_merge_refuses_an_edit_staged_inside_a_block() {
    let f = with_current_block();
    let readme = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    let edited = readme.replace("<!-- /REGEN -->", "Personal prose\n<!-- /REGEN -->");
    put_and_add(&f, "README.md", &edited);
    let stderr = refuses_to_merge(&f, "README.md");
    assert!(stderr.contains("nothing was refreshed"), "{stderr}");
    assert_eq!(
        std::fs::read_to_string(f.root().join("README.md")).unwrap(),
        edited
    );
}

/// A new file is somebody's, although it holds a block and the block is current.
#[test]
fn settle_merge_refuses_a_new_file_staged_with_a_block() {
    let f = with_current_block();
    let readme = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    put_and_add(&f, "docs/new.md", &readme);
    refuses_to_merge(&f, "docs/new.md");
}

// ── what `settle` says beside the flag (#2893, #2896, #2897) ──────────────────

/// A README whose block names a query that does not parse, which `regen` refuses.
const UNCOUNTABLE: &str = "# fixture\n\n<!-- REGEN: yidam count nope( -->\nx\n<!-- /REGEN -->\n";

/// The words `settle` gives for a phase that is not ready.
fn reasons(report: &serde_json::Value) -> Vec<String> {
    let listed = report["not_ready"].as_array().unwrap();
    assert_eq!(report["ready"], listed.is_empty(), "{report}");
    listed
        .iter()
        .map(|r| {
            assert!(!r["because"].as_str().unwrap().is_empty(), "{report}");
            r["reason"].as_str().unwrap().to_string()
        })
        .collect()
}

/// The files `settle` says `--merge` would refuse over, each with its word and its sentence.
fn refused(report: &serde_json::Value) -> Vec<(String, String, String)> {
    let word = |v: &serde_json::Value| v.as_str().unwrap().to_string();
    let files = report["merge_refuses"].as_array().unwrap();
    files
        .iter()
        .map(|r| (word(&r["file"]), word(&r["reason"]), word(&r["because"])))
        .collect()
}

/// Each way a phase is not ready has a word in the JSON, and a ready one has none (#2897).
#[test]
fn settle_gives_a_reason_for_each_way_a_phase_is_not_ready() {
    let settle = |f: &Fixture| reasons(&f.json(&["phase", "settle"]));

    let f = with_current_block();
    assert!(settle(&f).is_empty());
    // A generator reads the whole corpus into its block, so each of these is seen by one.
    with_block(&f, "statsu");
    assert_eq!(settle(&f), ["blocks-unclaimed"]);
    with_block(&f, "status");
    put(&f, "docs/found.md", "Mid-edit.\n");
    assert_eq!(settle(&f), ["blocks-stale-over-edits"]);
    f.resync();
    put(
        &f,
        ".yidam/corpus/concept/extra.yml",
        "class: concept\nname: extra\n",
    );
    assert_eq!(settle(&f), ["blocks-read-uncommitted"]);
    std::fs::remove_file(f.root().join(".yidam/corpus/concept/extra.yml")).unwrap();
    put(&f, "README.md", UNCOUNTABLE);
    assert_eq!(settle(&f), ["regen-failed"]);

    // Opened and nothing more, then opened and with no commit at all.
    let f = corpus();
    open_and_switch(&f);
    assert_eq!(settle(&f), ["nothing-produced"]);
    git(&f.root(), &["branch", "-f", "main", "HEAD"]);
    assert_eq!(settle(&f), ["nothing-produced", "no-commits"]);

    let f = corpus();
    open_and_switch(&f);
    f.second_fails(true);
    assert!(!f.run(&["phase", "run"]).2);
    f.resync();
    assert_eq!(settle(&f), ["steps-remaining"]);
}

/// A ready phase names what is staged or edited here that `--merge` refuses over, in both formats,
/// and `--merge` refuses it (#2896).
#[test]
fn a_ready_settle_names_the_files_that_merge_would_refuse() {
    let f = with_current_block();
    assert!(refused(&f.json(&["phase", "settle"])).is_empty());
    assert!(!f.ok(&["phase", "settle"]).contains("refuses"));

    put_and_add(&f, "notes.md", "Mine.\n");
    put(&f, "docs/found.md", "Mid-edit.\n");
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["ready"], true, "{report}");
    let files = refused(&report);
    assert_eq!(files.len(), 2, "{files:?}");
    assert_eq!(files[0].0, "notes.md");
    assert_eq!(files[0].1, "staged-change");
    assert_eq!(files[1].0, "docs/found.md");
    assert_eq!(files[1].1, "unstaged-change");
    let text = f.ok(&["phase", "settle"]);
    assert!(text.contains("Ready."), "{text}");
    for (file, _, because) in &files {
        assert!(text.contains(&format!("{file}  ({because})")), "{text}");
    }
    let stderr = refuses_to_merge(&f, "notes.md");
    assert!(stderr.contains("docs/found.md"), "{stderr}");
}

/// The commands `settle` prints for a person, run one after another in `dir`, up to the merge.
fn run_as_printed(f: &Fixture, text: &str, dir: &str) {
    let line = text.lines().map(str::trim);
    let line = line
        .clone()
        .find(|l| l.starts_with("git commit"))
        .expect(text);
    let (args, subject) = line.split_once(" -m ").unwrap();
    let args: Vec<&str> = args.split(' ').skip(1).collect();
    let args = [&args[..], &["-q", "-m", subject.trim_matches('"')]].concat();
    git(&f.root().join(dir), &args);
}

/// The printed `regen:` commit takes the staged refresh and no edit made since, in the same file or
/// in one of the same name below, wherever it is run.
#[test]
fn the_printed_regen_commit_takes_only_the_refresh() {
    let f = with_current_block();
    commit_on_phase(&f, &["docs/README.md"], "docs: a page of the same name");
    stale_again(&f, "status");
    f.ok(&["phase", "settle"]);
    let refreshed = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    put(&f, "README.md", &format!("{refreshed}\nMid-edit.\n"));
    put(&f, "docs/README.md", "Mid-edit.\n");

    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["ready"], true, "{report}");
    let files = refused(&report);
    let words: Vec<_> = files.iter().map(|(f, r, _)| (&f[..], &r[..])).collect();
    let edited = "unstaged-change";
    assert_eq!(words, [("README.md", edited), ("docs/README.md", edited)]);
    run_as_printed(&f, &f.ok(&["phase", "settle"]), "docs");
    let took = git(&f.root(), &["show", "--name-only", "--format=", "HEAD"]);
    assert_eq!(took, "README.md");
    let landed = git(&f.root(), &["show", "HEAD:README.md"]);
    assert_eq!(landed, refreshed.trim_end());
}

/// With something else staged, the `regen:` commit would take it and `git merge` would refuse, so
/// no command is printed until it is out of the index.
#[test]
fn settle_prints_no_commands_while_something_else_is_staged() {
    let f = with_current_block();
    stale_again(&f, "status");
    f.ok(&["phase", "settle"]);
    put_and_add(&f, "notes.md", "Mine.\n");
    let text = f.ok(&["phase", "settle"]);
    assert!(
        text.contains("Ready.") && text.contains("notes.md"),
        "{text}"
    );
    assert!(
        !text.contains("git commit") && !text.contains("git merge"),
        "{text}"
    );
    git(&f.root(), &["reset", "-q", "--", "notes.md"]);
    assert!(f.ok(&["phase", "settle"]).contains("git merge --no-ff"));
}

/// Only the file that changes a block is named, whatever lies beside it under `.yidam/`.
#[test]
fn settle_names_only_the_untracked_file_that_changes_a_block() {
    const NODES: [&str; 2] = [
        ".yidam/corpus/concept/extra.yml",
        ".yidam/corpus/concept/other.yml",
    ];
    let f = with_current_block();
    for rel in [
        ".yidam/draft.md",
        ".yidam/a.md",
        ".yidam/z.toml",
        "notes.md",
    ] {
        put(&f, rel, "");
    }
    for rel in NODES {
        put(&f, rel, "class: concept\nname: extra\n");
    }
    let report = f.json(&["phase", "settle"]);
    assert_eq!(
        report["regen"]["dirty"],
        serde_json::json!(NODES),
        "{report}"
    );
    assert_no_scratch(&f);
}

/// `regen --commit` over an untracked node commits a count no other checkout gets. The block looks
/// current here, and the phase is not ready until the node is committed.
#[test]
fn settle_refuses_a_committed_block_that_counts_an_untracked_file() {
    const NODE: &str = ".yidam/corpus/concept/extra.yml";
    let f = with_current_block();
    put(&f, NODE, "class: concept\nname: extra\n");
    put(&f, "notes.md", "Mine.\n");
    f.ok(&["regen", "--commit"]);
    f.ok(&["regen", "--check"]);
    let report = f.json(&["phase", "settle"]);
    assert_eq!(reasons(&report), ["blocks-read-uncommitted"], "{report}");
    assert_eq!(report["regen"]["dirty"], serde_json::json!([NODE]));
    assert_eq!(
        report["regen"]["stale"],
        serde_json::json!([{"file": "README.md", "generator": "status"}])
    );
    refuses_to_merge(&f, NODE);

    git(&f.root(), &["add", NODE]);
    git(&f.root(), &["commit", "-q", "-m", "establish: extra"]);
    let report = f.json(&["phase", "settle", "--merge"]);
    assert!(report["merged"].is_object(), "{report}");
    std::fs::remove_file(f.root().join("notes.md")).unwrap();
    f.ok(&["regen", "--check"]);
}

/// The other way out: without the node, the committed count is stale, and `settle` refreshes it.
#[test]
fn a_committed_count_is_refreshed_once_the_untracked_file_is_gone() {
    const NODE: &str = ".yidam/corpus/concept/extra.yml";
    let f = with_current_block();
    put(&f, NODE, "class: concept\nname: extra\n");
    f.ok(&["regen", "--commit"]);
    std::fs::remove_file(f.root().join(NODE)).unwrap();
    let report = f.json(&["phase", "settle", "--merge"]);
    assert_eq!(report["regen"]["staged"], serde_json::json!(["README.md"]));
    f.ok(&["regen", "--check"]);
}

/// A node git ignores is in no block, so it stands in the way of nothing (#3232).
#[test]
fn settle_has_nothing_to_say_of_an_ignored_node() {
    const NODE: &str = ".yidam/corpus/concept/extra.yml";
    let f = with_current_block();
    put(&f, ".git/info/exclude", &format!("{NODE}\n"));
    put(&f, NODE, "class: concept\nname: extra\n");
    f.ok(&["regen", "--check"]);
    let report = f.json(&["phase", "settle", "--merge"]);
    assert_eq!(report["regen"]["dirty"], serde_json::json!([]), "{report}");
    assert!(report["merged"].is_object(), "{report}");
    holds_in_a_clone(&f, "main");
}

/// A commit may still hold a count of one, made before the rule was or by an older `yidam`. That
/// block is stale here as it is in a clone, and `settle` refreshes it.
#[test]
fn settle_refreshes_a_committed_count_of_an_ignored_file() {
    const NODE: &str = ".yidam/corpus/concept/extra.yml";
    let f = with_current_block();
    put(&f, NODE, "class: concept\nname: extra\n");
    f.ok(&["regen", "--commit"]);
    let g = with_a_package();
    for (f, ignored, block) in [
        (f, NODE, "README.md"),
        (g, "packages/web/", "packages/README.md"),
    ] {
        put(&f, ".git/info/exclude", &format!("{ignored}\n"));
        assert_eq!(git(&f.root(), &["status", "--porcelain"]).trim(), "");
        let report = f.json(&["phase", "settle", "--merge"]);
        assert_eq!(report["regen"]["staged"], serde_json::json!([block]));
        f.ok(&["regen", "--check"]);
        holds_in_a_clone(&f, "main");
    }
}

/// A committed count is held to the commit, whatever lies in the checkout and however it is hidden:
/// a manifest in an untracked repository, and one git quotes the name of. The first is no file
/// `settle` lists, so it says it cannot tell which. Nothing else is here to give the wrong count
/// away (#2919).
#[test]
fn settle_refuses_a_committed_count_whatever_hides_the_file() {
    const INDEX: &str = "packages/README.md";
    let refuses = |f: &Fixture, dirty: serde_json::Value| {
        let report = f.json(&["phase", "settle"]);
        assert_eq!(reasons(&report), ["blocks-read-uncommitted"], "{report}");
        assert_eq!(report["regen"]["dirty"], dirty, "{report}");
        assert_eq!(report["regen"]["stale"][0]["file"], INDEX, "{report}");
        let text = f.ok(&["phase", "settle"]);
        assert!(text.contains("Not ready to settle"), "{text}");
        assert!(!text.contains("Ready.") && !text.contains("git merge"));
    };
    let f = with_a_package();
    let web = f.root().join("packages/web");
    common::git::init(&web, "t@yidam.test", "Tester");
    git(&web, &["add", "."]);
    git(&web, &["commit", "-q", "-m", "establish: web"]);
    assert_eq!(
        git(&f.root(), &["status", "--porcelain"]).trim(),
        "?? packages/web/"
    );
    refuses(&f, serde_json::json!([]));
    let stderr = refuses_to_merge(&f, INDEX);
    assert!(stderr.contains("cannot tell which"), "{stderr}");

    // Windows allows no `"` in a file name.
    if cfg!(not(windows)) {
        let f = with_a_package_at("packages/we\"b/package.json");
        refuses(&f, serde_json::json!(["packages/we\"b/package.json"]));
        refuses_to_merge(&f, "packages/we\"b/package.json");
    }
}

/// `HEAD`, or `branch`, passes `regen --check` in a fresh clone: what "ready" promises.
#[track_caller]
fn holds_in_a_clone(f: &Fixture, branch: &str) {
    let to = tempfile::tempdir().unwrap();
    let clone = to.path().join("clone");
    let (from, at) = (f.root(), clone.to_str().unwrap().to_string());
    let from = from.to_str().unwrap();
    git(to.path(), &["clone", "-q", "-b", branch, from, &at]);
    common::run(&clone, &["regen", "--check"]).ok();
}

/// A stale block is refreshed to what the commit gives, not to what this checkout gives, and the
/// phase is then ready. Here git ignores a manifest that the index would list, and the commit's own
/// index is a placeholder.
#[test]
fn settle_writes_no_count_the_commit_does_not_give() {
    const INDEX: &str = "packages/README.md";
    let f = with_a_package();
    put(&f, ".git/info/exclude", "packages/web/\n");
    put(&f, INDEX, PACKAGES);
    commit_all(&f, "scaffold: a placeholder");
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["ready"], true, "{report}");
    let index = std::fs::read_to_string(f.root().join(INDEX)).unwrap();
    assert!(!index.contains("web"), "{index}");
    assert_eq!(f.json(&["phase", "settle"])["ready"], true, "asked twice");
    f.ok(&["phase", "settle", "--merge"]);
    holds_in_a_clone(&f, "main");
}

/// [`corpus`] with a second folder of nodes that a sparse checkout will leave out.
fn with_nodes_to_leave_out() -> Fixture {
    let f = corpus();
    with_block(&f, "status");
    put(
        &f,
        ".yidam/corpus/concept/a.yml",
        "class: concept\nname: a\n",
    );
    put(&f, ".yidam/corpus/other/b.yml", "class: other\nname: b\n");
    commit_all(&f, "establish: two nodes");
    f.ok(&["regen", "--commit"]);
    open_and_switch(&f);
    f
}

fn leave_out(f: &Fixture) {
    let kept = [
        ".yidam/corpus/concept",
        ".yidam/capabilities",
        ".yidam/phases",
        "docs",
    ];
    let set = ["sparse-checkout", "set", "--cone"];
    git(&f.root(), &[&set[..], &kept].concat());
    assert!(!f.root().join(".yidam/corpus/other/b.yml").exists());
}

/// A sparse checkout holds part of the commit, and the blocks are held to all of it (#2919).
#[test]
fn settle_reads_what_a_sparse_checkout_leaves_out() {
    let f = with_nodes_to_leave_out();
    commit_on_phase(&f, &["docs/found.md"], "docs: what the phase found");
    f.ok(&["regen", "--commit"]);
    leave_out(&f);
    let before = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["ready"], true, "{report}");
    assert_eq!(report["regen"]["staged"], serde_json::json!([]), "{report}");
    let after = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    assert_eq!(after, before);

    // A stale block is refreshed to the whole count.
    stale_again(&f, "status");
    f.ok(&["phase", "settle", "--merge"]);
    holds_in_a_clone(&f, "main");
}

/// `yidam phase run` folds its blocks in the same checkout.
#[test]
fn a_run_reads_what_a_sparse_checkout_leaves_out() {
    let f = with_nodes_to_leave_out();
    leave_out(&f);
    f.ok(&["phase", "run"]);
    holds_in_a_clone(&f, "phase/outcome-axis");
}

/// A marker that no generator writes is the commit's until its removal is committed, with the
/// baseline here and in another worktree (#2919).
#[test]
fn settle_finds_an_unclaimed_block_on_the_commit() {
    let f = with_current_block();
    let block = "<!-- REGEN: yidam statsu -->\nx\n<!-- /REGEN -->\n";
    put(&f, "docs/d.md", block);
    commit_all(&f, "docs: d");
    let refuses = |f: &Fixture| {
        let report = f.json(&["phase", "settle"]);
        assert_eq!(reasons(&report), ["blocks-unclaimed"], "{report}");
        assert_eq!(report["regen"]["unclaimed"][0]["file"], "docs/d.md");
        let text = f.ok(&["phase", "settle"]);
        assert!(
            !text.contains("Ready.") && !text.contains("git merge") && !text.contains("git -C")
        );
        refuses_to_merge(f, "docs/d.md");
    };
    put(&f, "docs/d.md", "gone\n");
    refuses(&f);
    git(&f.root(), &["add", "docs/d.md"]);
    refuses(&f);
    git(&f.root(), &["commit", "-q", "-m", "docs: d, without it"]);
    // One written here and not committed is not the commit's.
    put(&f, "docs/d.md", block);
    assert!(reasons(&f.json(&["phase", "settle"])).is_empty());

    git(&f.root(), &["checkout", "-q", "HEAD~1", "--", "docs/d.md"]);
    git(&f.root(), &["commit", "-q", "-m", "docs: d, again"]);
    put_and_add(&f, "docs/d.md", "gone\n");
    let elsewhere = f.dir.path().join("elsewhere");
    git(
        &f.root(),
        &["worktree", "add", "-q", elsewhere.to_str().unwrap(), "main"],
    );
    let text = f.ok(&["phase", "settle"]);
    assert!(
        !text.contains("Ready.") && !text.contains("git -C"),
        "{text}"
    );
}

/// An edit that git was told not to report is kept, and named: a refresh would replace the file.
#[test]
fn settle_keeps_an_edit_that_git_does_not_show() {
    for flag in ["--skip-worktree", "--assume-unchanged"] {
        let f = with_current_block();
        stale_again(&f, "status");
        git(&f.root(), &["update-index", flag, "README.md"]);
        let unedited = std::fs::read_to_string(f.root().join("README.md")).unwrap();
        let mine = format!("{unedited}Mine.\n");
        put(&f, "README.md", &mine);
        assert_eq!(git(&f.root(), &["status", "--porcelain"]).trim(), "");
        assert_not_ready(&f, "blocks-stale-over-edits", &["README.md"]);
        assert!(f.ok(&["phase", "settle"]).contains("--no-skip-worktree"));
        refuses_to_merge(&f, "README.md");
        let now = std::fs::read_to_string(f.root().join("README.md")).unwrap();
        assert_eq!(now, mine, "{flag}");

        // So is a refresh made by hand, which leaves nothing stale here.
        f.ok(&["regen"]);
        assert_not_ready(&f, "blocks-stale-over-edits", &["README.md"]);

        // With the edit gone the flag alone stops nothing.
        put(&f, "README.md", &unedited);
        assert_eq!(f.json(&["phase", "settle"])["ready"], true, "{flag}");
        f.ok(&["phase", "settle", "--merge"]);
        holds_in_a_clone(&f, "main");
    }
}

/// [`with_current_block`], where two stale blocks are committed: one in `README.md`, and one in
/// `packages/README.md`, whose folder a sparse checkout can leave out.
fn with_two_stale_blocks() -> Fixture {
    let f = with_current_block();
    stale_again(&f, "status");
    put(&f, "packages/README.md", PACKAGES);
    commit_all(&f, "scaffold: packages");
    f
}

/// Not ready over `packages/README.md` alone, with nothing written, staged or merged. Answers the
/// text of the refusal.
#[track_caller]
fn refuses_what_is_not_here(f: &Fixture) -> String {
    let readme = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    let report = f.json(&["phase", "settle"]);
    assert_eq!(reasons(&report), ["blocks-stale-over-edits"], "{report}");
    assert_eq!(
        report["regen"]["dirty"],
        serde_json::json!([PACKAGES_INDEX])
    );
    assert_eq!(report["regen"]["staged"], serde_json::json!([]), "{report}");
    let text = f.ok(&["phase", "settle"]);
    assert!(
        !text.contains("Ready.") && !text.contains("git merge"),
        "{text}"
    );
    assert!(!text.contains("that git ignores"), "{text}");
    refuses_to_merge(f, PACKAGES_INDEX);
    assert_eq!(git(&f.root(), &["diff", "--cached", "--name-only"]), "");
    let now = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    assert_eq!(now, readme, "half a refresh was written");
    text
}

const PACKAGES_INDEX: &str = "packages/README.md";

/// A refresh replaces the tracked file and nothing else. Where a file of the person's is in the
/// place of its folder, that file is kept, and `settle` names it and says what to do (#2919).
#[test]
fn settle_writes_no_refresh_over_a_file_that_is_not_the_tracked_one() {
    let sparse = |f: &Fixture| {
        let set = ["sparse-checkout", "set", "--cone", ".yidam/corpus", "docs"];
        git(&f.root(), &set);
        assert!(!f.root().join("packages").exists());
    };
    let flagged = |f: &Fixture| {
        git(
            &f.root(),
            &["update-index", "--skip-worktree", PACKAGES_INDEX],
        );
        std::fs::remove_dir_all(f.root().join("packages")).unwrap();
    };
    for (by_flag, ignored) in [(false, ""), (false, "/packages\n"), (true, "")] {
        let f = with_two_stale_blocks();
        put(&f, ".git/info/exclude", ignored);
        if by_flag {
            flagged(&f);
        } else {
            sparse(&f);
        }
        put(&f, "packages", "MY NOTES\n");
        let text = refuses_what_is_not_here(&f);
        assert!(text.contains("something else is at packages)"), "{text}");
        let notes = std::fs::read_to_string(f.root().join("packages")).unwrap();
        assert_eq!(notes, "MY NOTES\n");

        // What it says to do is enough.
        assert!(text.contains("git sparse-checkout disable"), "{text}");
        std::fs::rename(f.root().join("packages"), f.dir.path().join("notes")).unwrap();
        git(&f.root(), &["sparse-checkout", "disable"]);
        f.ok(&["phase", "settle", "--merge"]);
        holds_in_a_clone(&f, "main");
    }
}

/// Nor is it written through a link that is in the place of the file or of its folder.
#[cfg(unix)]
#[test]
fn settle_writes_no_refresh_through_a_link_that_git_does_not_show() {
    use std::os::unix::fs::symlink;
    for folder in [true, false] {
        let f = with_two_stale_blocks();
        git(
            &f.root(),
            &["update-index", "--skip-worktree", PACKAGES_INDEX],
        );
        let mine = f.dir.path().join("mine");
        std::fs::rename(f.root().join("packages"), &mine).unwrap();
        let occupied = if folder { "packages" } else { PACKAGES_INDEX };
        if folder {
            symlink(&mine, f.root().join("packages")).unwrap();
        } else {
            std::fs::create_dir(f.root().join("packages")).unwrap();
            symlink(mine.join("README.md"), f.root().join(PACKAGES_INDEX)).unwrap();
        }
        let text = refuses_what_is_not_here(&f);
        let said = format!("something else is at {occupied})");
        assert!(text.contains(&said), "{text}");
        let link = f.root().join(occupied).symlink_metadata().unwrap();
        assert!(link.is_symlink());
        let kept = std::fs::read_to_string(mine.join("README.md")).unwrap();
        assert_eq!(kept, PACKAGES);
    }
}

/// A block that is stale only in a file the sparse checkout leaves out is not refreshed, because
/// the file would then be written here. The advice is to bring the file back, and it is enough.
#[test]
fn settle_brings_back_no_file_that_a_sparse_checkout_leaves_out() {
    let f = with_current_block();
    put(&f, PACKAGES_INDEX, PACKAGES);
    commit_all(&f, "scaffold: packages");
    let set = ["sparse-checkout", "set", "--cone", ".yidam/corpus", "docs"];
    git(&f.root(), &set);
    // An edit elsewhere does not explain it, and is not what is named.
    put(&f, "docs/found.md", "edited\n");
    let text = refuses_what_is_not_here(&f);
    assert!(text.contains("git sparse-checkout disable"), "{text}");
    assert!(!f.root().join("packages").exists());

    git(&f.root(), &["restore", "docs/found.md"]);
    git(&f.root(), &["sparse-checkout", "disable"]);
    f.ok(&["phase", "settle", "--merge"]);
    holds_in_a_clone(&f, "main");
}

/// A refresh leaves a file flagged as it was.
#[test]
fn settle_keeps_the_flags_of_a_file_it_refreshes() {
    let f = with_two_stale_blocks();
    let flag = |flag, file| git(&f.root(), &["update-index", flag, file]);
    flag("--assume-unchanged", "README.md");
    flag("--assume-unchanged", PACKAGES_INDEX);
    flag("--skip-worktree", PACKAGES_INDEX);
    let flags = || git(&f.root(), &["ls-files", "-v", "README.md", PACKAGES_INDEX]);
    let before = flags();
    assert_eq!(
        before.lines().collect::<Vec<_>>(),
        ["h README.md", "s packages/README.md"]
    );
    for _ in 0..2 {
        let report = f.json(&["phase", "settle"]);
        assert_eq!(report["ready"], true, "{report}");
        let staged = serde_json::json!(["README.md", PACKAGES_INDEX]);
        assert_eq!(report["regen"]["staged"], staged, "{report}");
        assert_eq!(flags(), before);
    }
    f.ok(&["phase", "settle", "--merge"]);
    holds_in_a_clone(&f, "main");
}

/// `core.autocrlf` writes `\r\n` in a checkout, and `regen` writes `\n`. git stores the same content
/// for both, so neither makes a block stale (#2919).
#[test]
fn settle_reads_a_block_as_git_stores_it() {
    let f = with_current_block();
    git(&f.root(), &["config", "core.autocrlf", "true"]);
    let ready = |staged: serde_json::Value| {
        let report = f.json(&["phase", "settle"]);
        assert_eq!(report["ready"], true, "{report}");
        assert_eq!(report["regen"]["staged"], staged, "{report}");
    };
    let readme = || std::fs::read_to_string(f.root().join("README.md")).unwrap();
    // As `regen` left it, and as a clone of this repository would hold it.
    assert!(!readme().contains('\r'));
    ready(serde_json::json!([]));
    std::fs::remove_file(f.root().join("README.md")).unwrap();
    git(&f.root(), &["checkout", "--", "README.md"]);
    assert!(readme().contains("\r\n"));
    ready(serde_json::json!([]));
    f.ok(&["regen", "--check"]);

    // A wrong block is still found, and refreshed.
    stale_again(&f, "status");
    ready(serde_json::json!(["README.md"]));
    git(&f.root(), &["commit", "-q", "-m", "regen: README"]);
    ready(serde_json::json!([]));
    f.ok(&["phase", "settle", "--merge"]);
    holds_in_a_clone(&f, "main");
}

/// "Ready" says that the commit was checked. Where no checkout can be made it was not (#2919).
#[cfg(unix)]
#[test]
fn settle_is_not_ready_where_it_cannot_check_the_commit() {
    use std::os::unix::fs::PermissionsExt;
    let f = with_current_block();
    let git_dir = f.root().join(".git");
    let chmod = |mode| {
        std::fs::set_permissions(&git_dir, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    chmod(0o555);
    if std::fs::write(git_dir.join("probe"), "").is_ok() {
        return; // root writes anywhere
    }
    let (text, _, _) = f.run(&["phase", "settle"]);
    let (json, _, _) = f.run(&["phase", "settle", "--format", "json"]);
    let (_, stderr, merged) = f.run(&["phase", "settle", "--merge"]);
    chmod(0o755);
    let report: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(report["ready"], false, "{report}");
    assert_eq!(reasons(&report), ["blocks-not-checked"], "{report}");
    let because = report["not_ready"][0]["because"].as_str().unwrap();
    assert!(because.contains("cannot write"), "{because}");
    assert!(
        text.contains("were not checked") && text.contains("cannot write"),
        "{text}"
    );
    assert!(
        !text.contains("Ready.") && !text.contains("git merge"),
        "{text}"
    );
    assert!(!merged && stderr.contains("Nothing was merged"), "{stderr}");
}

/// The scratch checkout holds the commit's links, and nothing is written through one: neither an
/// untracked file in the place of a link, nor a block in a file that a link leads to (#2919).
#[cfg(unix)]
#[test]
fn settle_writes_nothing_through_a_link_the_commit_holds() {
    use std::os::unix::fs::symlink;
    let f = with_a_package();
    let outside = tempfile::tempdir().unwrap();
    let victim = outside.path().join("victim.md");
    let folder = outside.path().join("folder");
    std::fs::create_dir(&folder).unwrap();
    let block = "# mine\n\n<!-- REGEN: yidam status -->\nx\n<!-- /REGEN -->\n";
    for file in [&victim, &folder.join("in.md")] {
        std::fs::write(file, block).unwrap();
    }
    symlink(&victim, f.root().join("link.md")).unwrap();
    symlink(&folder, f.root().join("dir")).unwrap();
    git(&f.root(), &["add", "link.md", "dir"]);
    git(&f.root(), &["commit", "-q", "-m", "docs: links"]);

    git(&f.root(), &["rm", "-q", "--cached", "link.md", "dir"]);
    std::fs::remove_file(f.root().join("link.md")).unwrap();
    std::fs::remove_file(f.root().join("dir")).unwrap();
    put(&f, "link.md", "overwritten\n");
    put(&f, "dir/in.md", "overwritten\n");
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["ready"], false, "{report}");
    for file in [&victim, &folder.join("in.md")] {
        assert_eq!(std::fs::read_to_string(file).unwrap(), block);
    }
    assert_no_scratch(&f);

    // `packages-index` writes the file this link leads to, and the commit's own list differs.
    let f = with_a_package();
    let index = f.root().join("packages/README.md");
    let moved = outside.path().join("packages.md");
    std::fs::rename(&index, &moved).unwrap();
    symlink(&moved, &index).unwrap();
    git(&f.root(), &["add", "packages/README.md"]);
    git(&f.root(), &["commit", "-q", "-m", "docs: a link"]);
    let was = std::fs::read_to_string(&moved).unwrap();
    f.json(&["phase", "settle"]);
    assert_eq!(std::fs::read_to_string(&moved).unwrap(), was);
}

/// A block cannot be generated from a shallow clone, so whether one holds cannot be asked there.
/// `settle` says so where the commit carries one, and settles a commit that carries none.
#[test]
fn settle_refuses_a_shallow_clone_only_where_the_commit_holds_a_block() {
    let make_shallow = |f: &Fixture| {
        let first = git(&f.root(), &["rev-list", "--max-parents=0", "HEAD"]);
        put(f, ".git/shallow", &format!("{}\n", first.trim()));
    };
    let f = with_current_block();
    make_shallow(&f);
    let (_, stderr, ok) = f.run(&["phase", "settle"]);
    assert!(!ok && stderr.contains("shallow clone"), "{stderr}");

    let f = corpus();
    open_and_switch(&f);
    commit_on_phase(&f, &["docs/found.md"], "docs: what the phase found");
    make_shallow(&f);
    assert_eq!(f.json(&["phase", "settle"])["ready"], true);
}

/// An untracked folder in the place of a tracked file is looked at like any other (#2919).
#[test]
fn settle_reports_beside_a_folder_that_replaced_a_file() {
    let f = with_a_package();
    put(&f, "a", "a file\n");
    git(&f.root(), &["add", "a"]);
    git(&f.root(), &["commit", "-q", "-m", "docs: a"]);
    std::fs::remove_file(f.root().join("a")).unwrap();
    put(&f, "a/b.md", "a folder\n");
    let report = f.json(&["phase", "settle"]);
    assert_eq!(reasons(&report), ["blocks-read-uncommitted"], "{report}");
    assert_eq!(report["regen"]["dirty"], serde_json::json!([PACKAGE]));
}

/// A block refreshed here by `yidam regen` and not staged is an edit of the person's, and not a
/// count of something uncommitted. The commit's own block is stale, so the phase is not ready,
/// whether or not an untracked file lies beside it (#2919).
#[test]
fn a_refresh_nobody_staged_is_not_a_count_of_an_uncommitted_file() {
    let f = with_current_block();
    stale_again(&f, "status");
    f.ok(&["regen"]);
    assert_not_ready(&f, "blocks-stale-over-edits", &["README.md"]);
    put(&f, "notes.md", "Mine.\n");
    let report = assert_not_ready(&f, "blocks-stale-over-edits", &["README.md"]);
    let files = refused(&report);
    assert_eq!(files.len(), 1, "{files:?}");
    assert_eq!(
        (&files[0].0[..], &files[0].1[..]),
        ("README.md", "unstaged-change")
    );
}

/// [`with_current_block`], and an untracked `package.json` that a committed `packages-index` lists.
fn with_a_package() -> Fixture {
    with_a_package_at(PACKAGE)
}

fn with_a_package_at(manifest: &str) -> Fixture {
    let f = with_current_block();
    put(&f, "packages/README.md", PACKAGES);
    commit_all(&f, "scaffold: packages");
    put(
        &f,
        manifest,
        "{\"name\": \"web\", \"version\": \"1.0.0\"}\n",
    );
    f.ok(&["regen", "--commit"]);
    let index = std::fs::read_to_string(f.root().join("packages/README.md")).unwrap();
    assert!(index.contains("web"), "{index}");
    f
}

const PACKAGES: &str = "# packages\n\n<!-- REGEN: yidam packages-index -->\nx\n<!-- /REGEN -->\n";
const PACKAGE: &str = "packages/web/package.json";

/// A block can read a file of any kind, so any kind is looked at (#2919).
#[test]
fn settle_names_a_manifest_that_is_not_markdown_yaml_or_toml() {
    let f = with_a_package();
    let report = f.json(&["phase", "settle"]);
    assert_eq!(reasons(&report), ["blocks-read-uncommitted"], "{report}");
    assert_eq!(report["regen"]["dirty"], serde_json::json!([PACKAGE]));
    assert!(!f.ok(&["phase", "settle"]).contains("git merge"));
    refuses_to_merge(&f, PACKAGE);
    git(&f.root(), &["add", PACKAGE]);
    git(&f.root(), &["commit", "-q", "-m", "establish: web"]);
    assert_eq!(f.json(&["phase", "settle"])["ready"], true);
}

/// A count committed from a tracked node that was edited, staged, moved or deleted is explained by
/// that node, although the block's own file is clean. Both paths of a move are named (#2919).
#[test]
fn settle_names_the_tracked_node_that_a_committed_count_reads() {
    const NODE: &str = ".yidam/corpus/concept/extra.yml";
    const MOVED: &str = "docs/extra.yml";
    let node = "class: concept\nname: extra\n";
    let with_node = || {
        let f = with_current_block();
        put(&f, NODE, node);
        commit_all(&f, "establish: extra");
        f.ok(&["regen", "--commit"]);
        f
    };
    let settles = |f: &Fixture, dirty: &[&str]| {
        f.ok(&["regen", "--commit"]);
        let edits = git(&f.root(), &["diff", "--name-only", "--no-renames", "HEAD"]);
        assert_eq!(edits.lines().collect::<Vec<_>>(), dirty);
        assert_not_ready(f, "blocks-stale-over-edits", dirty);
    };

    let f = with_node();
    std::fs::remove_file(f.root().join(NODE)).unwrap();
    settles(&f, &[NODE]);

    let f = with_node();
    git(&f.root(), &["rm", "-q", NODE]);
    settles(&f, &[NODE]);

    let f = with_node();
    git(&f.root(), &["mv", NODE, MOVED]);
    settles(&f, &[NODE, MOVED]);

    // A node that is staged and new.
    let f = with_current_block();
    put_and_add(&f, NODE, node);
    put(&f, "notes.md", "Mine.\n");
    settles(&f, &[NODE]);
}

/// `settle` gives `reason` alone, names `dirty`, and prints neither "Ready" nor a command. Answers
/// the report.
#[track_caller]
fn assert_not_ready(f: &Fixture, reason: &str, dirty: &[&str]) -> serde_json::Value {
    let report = f.json(&["phase", "settle"]);
    assert_eq!(reasons(&report), [reason], "{report}");
    assert_eq!(report["regen"]["dirty"], serde_json::json!(dirty));
    assert_eq!(report["regen"]["stale"][0]["file"], "README.md", "{report}");
    let text = f.ok(&["phase", "settle"]);
    assert!(text.contains("Not ready to settle"), "{text}");
    assert!(
        !text.contains("Ready.") && !text.contains("git merge") && !text.contains("git -C"),
        "{text}"
    );
    report
}

/// A wrong count on the commit is found although its file also has something staged, with the
/// baseline here and in another worktree, where the printed merge would have landed it (#2919).
#[test]
fn a_staged_change_does_not_hide_a_wrong_committed_count() {
    const NODE: &str = ".yidam/corpus/concept/extra.yml";
    let f = with_current_block();
    put(&f, NODE, "class: concept\nname: extra\n");
    f.ok(&["regen", "--commit"]);
    let readme = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    put_and_add(&f, "README.md", &format!("{readme}Personal prose\n"));
    assert_not_ready(&f, "blocks-read-uncommitted", &[NODE]);
    let elsewhere = f.dir.path().join("elsewhere");
    let at = elsewhere.to_str().unwrap();
    git(&f.root(), &["worktree", "add", "-q", at, "main"]);
    assert_not_ready(&f, "blocks-read-uncommitted", &[NODE]);
    git(&f.root(), &["worktree", "remove", at]);
    refuses_to_merge(&f, NODE);

    // With the node committed the count is right, and only the prose is in the way.
    git(&f.root(), &["add", NODE]);
    let node = ["commit", "-q", "-m", "establish: extra", "--", NODE];
    git(&f.root(), &node);
    let report = f.json(&["phase", "settle"]);
    assert!(reasons(&report).is_empty(), "{report}");
    assert_eq!(refused(&report)[0].1, "staged-change");
}

/// Prose staged with a refresh leaves the commit's block stale, with no untracked file about. Once
/// it is committed the phase settles.
#[test]
fn prose_staged_with_a_refresh_does_not_hide_a_stale_committed_block() {
    let f = with_current_block();
    stale_again(&f, "status");
    f.ok(&["regen"]);
    let readme = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    put_and_add(&f, "README.md", &format!("{readme}Personal prose\n"));
    assert_not_ready(&f, "blocks-stale-over-edits", &["README.md"]);
    git(&f.root(), &["commit", "-q", "-m", "docs: prose"]);
    let report = f.json(&["phase", "settle", "--merge"]);
    assert!(report["merged"].is_object(), "{report}");
    f.ok(&["regen", "--check"]);
}

/// The same where the edit that mends the commit is not staged and nothing is untracked (#2919).
#[test]
fn an_unstaged_edit_does_not_hide_a_commit_that_regen_fails_on() {
    let f = with_current_block();
    let good = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    put(&f, "README.md", UNCOUNTABLE);
    commit_all(&f, "docs: a count nobody can take");
    put(&f, "README.md", &good);
    let report = f.json(&["phase", "settle"]);
    assert_eq!(reasons(&report), ["regen-failed"], "{report}");
}

/// Where `regen` fails here, a refresh staged before is not called an edit (#2919).
#[test]
fn a_refresh_staged_before_regen_failed_is_not_called_an_edit() {
    let f = with_current_block();
    stale_again(&f, "status");
    f.ok(&["phase", "settle"]);
    put(&f, "docs/found.md", UNCOUNTABLE);
    let report = f.json(&["phase", "settle"]);
    assert_eq!(reasons(&report), ["regen-failed"], "{report}");
    let files = refused(&report);
    let readme = files.iter().find(|(file, ..)| file == "README.md").unwrap();
    assert_eq!(readme.1, "staged-block");
    assert!(readme.2.contains("cannot be told"), "{files:?}");
}

/// [`with_current_block`], and a crate held in a submodule that `crates-index` lists.
fn with_a_crate_in_a_submodule() -> Fixture {
    let f = with_current_block();
    let lib = f.dir.path().join("lib");
    std::fs::create_dir(&lib).unwrap();
    common::git::init(&lib, "t@yidam.test", "Tester");
    let manifest = "[package]\nname = \"held\"\ndescription = \"In a submodule\"\n";
    std::fs::write(lib.join("Cargo.toml"), manifest).unwrap();
    git(&lib, &["add", "."]);
    git(&lib, &["commit", "-q", "-m", "establish: a crate"]);
    let block = "# crates\n\n<!-- REGEN: yidam crates-index -->\nx\n<!-- /REGEN -->\n";
    put(&f, "crates/README.md", block);
    let add = ["-c", "protocol.file.allow=always", "submodule", "--quiet"];
    let from = ["add", lib.to_str().unwrap(), "crates/held"];
    git(&f.root(), &[&add[..], &from].concat());
    commit_all(&f, "scaffold: a crate in a submodule");
    f.ok(&["regen", "--commit"]);
    let index = std::fs::read_to_string(f.root().join("crates/README.md")).unwrap();
    assert!(index.contains("In a submodule"), "{index}");
    f
}

/// A manifest in a submodule is one the commit records, so listing it is no count of something
/// uncommitted, and a refresh beside it keeps the row (#2919).
#[test]
fn settle_reads_a_submodule_that_a_block_lists() {
    let f = with_a_crate_in_a_submodule();
    put(&f, "notes.md", "Mine.\n");
    let report = f.json(&["phase", "settle"]);
    assert!(reasons(&report).is_empty(), "{report}");
    assert!(refused(&report).is_empty(), "{report}");

    stale_again(&f, "status");
    let report = f.json(&["phase", "settle", "--merge"]);
    assert_eq!(report["regen"]["staged"], serde_json::json!(["README.md"]));
    assert!(report["merged"].is_object(), "{report}");
    assert_no_scratch(&f);
    f.ok(&["regen", "--check"]);
    let held = f.root().join("crates/held");
    assert_eq!(git(&held, &["status", "--porcelain"]), "");
}

/// What the commit records is read, and not what the submodule stands at here.
#[test]
fn settle_reads_a_submodule_at_the_commit_that_is_recorded() {
    let f = with_a_crate_in_a_submodule();
    let held = f.root().join("crates/held");
    let manifest = "[package]\nname = \"held\"\ndescription = \"Moved on\"\n";
    std::fs::write(held.join("Cargo.toml"), manifest).unwrap();
    f.ok(&["regen"]);
    let index = [
        "commit",
        "-q",
        "-m",
        "regen: ahead",
        "--",
        "crates/README.md",
    ];
    git(&f.root(), &index);
    let report = f.json(&["phase", "settle"]);
    assert_eq!(
        report["regen"]["stale"][0]["file"], "crates/README.md",
        "{report}"
    );
    assert_eq!(report["ready"], false);
}

/// An entry whose skill is gone is removed by the refresh, which does not stop the search for the
/// node a block counts (#2919).
#[test]
fn an_untracked_skill_entry_does_not_stop_the_search_for_a_node() {
    const NODE: &str = ".yidam/corpus/concept/extra.yml";
    const ORPHAN: &str = ".agents/skills/gone/SKILL.md";
    let f = with_current_block();
    let readme = "# skills\n\n<!-- REGEN: yidam native-skills -->\nx\n<!-- /REGEN -->\n";
    put(&f, ".agents/skills/README.md", readme);
    commit_all(&f, "scaffold: skill entries");
    f.ok(&["regen", "--commit"]);
    put(&f, NODE, "class: concept\nname: extra\n");
    f.ok(&["regen", "--commit"]);
    let entry = "---\nname: gone\n---\n\n<!-- yidam:native-skill gone -->\n";
    put(&f, ORPHAN, entry);
    let report = f.json(&["phase", "settle"]);
    assert_eq!(report["ready"], false, "{report}");
    let dirty = report["regen"]["dirty"].as_array().unwrap();
    assert!(dirty.contains(&NODE.into()), "{report}");
}

/// Where `regen` fails on the commit and a staged edit mends it, the phase is not ready and says so.
#[test]
fn settle_reports_a_commit_that_regen_fails_on_as_not_ready() {
    let f = with_current_block();
    let good = std::fs::read_to_string(f.root().join("README.md")).unwrap();
    put(&f, "README.md", UNCOUNTABLE);
    commit_all(&f, "docs: a count nobody can take");
    put_and_add(&f, "README.md", &good);
    let report = f.json(&["phase", "settle"]);
    assert_eq!(reasons(&report), ["regen-failed"], "{report}");
    let failed = report["regen"]["failed"].as_str().unwrap();
    assert!(failed.contains("on the commit at HEAD"), "{failed}");
    assert!(failed.contains("README.md"), "{failed}");
    assert!(!failed.contains("yidam-fold"), "{failed}");
    let stderr = refuses_to_merge(&f, "README.md");
    assert!(stderr.contains("commit that on the phase"), "{stderr}");
    commit_all(&f, "docs: the count is gone");
    assert_eq!(f.json(&["phase", "settle"])["ready"], true);
}

/// A staged submodule bump is in the tree `--merge` would write, whatever the person has git hide.
#[test]
fn settle_merge_refuses_a_staged_submodule_that_git_is_told_to_ignore() {
    let f = with_current_block();
    git(&f.root(), &["config", "diff.ignoreSubmodules", "all"]);
    let link = format!("160000,{},vendored", sha(&f, "HEAD"));
    git(&f.root(), &["update-index", "--add", "--cacheinfo", &link]);
    refuses_to_merge(&f, "vendored");
}

/// No hook of the person's runs in a scratch checkout, `post-index-change` included.
#[cfg(unix)]
#[test]
fn settle_runs_no_hook_in_its_scratch_checkout() {
    use std::os::unix::fs::PermissionsExt;
    let f = with_current_block();
    stale_again(&f, "status");
    let log = f.dir.path().join("hooks");
    for name in ["post-index-change", "post-checkout"] {
        let hook = f.root().join(".git/hooks").join(name);
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(&hook, format!("#!/bin/sh\npwd >> '{}'\n", log.display())).unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // An fsmonitor program is not a hook to `core.hooksPath` (#2919).
    let monitor = f.dir.path().join("monitor");
    let script = format!("#!/bin/sh\npwd >> '{}'\nexit 1\n", log.display());
    std::fs::write(&monitor, script).unwrap();
    std::fs::set_permissions(&monitor, std::fs::Permissions::from_mode(0o755)).unwrap();
    let monitor = monitor.to_str().unwrap();
    git(&f.root(), &["config", "core.fsmonitor", monitor]);
    f.json(&["phase", "settle", "--merge"]);
    f.ok(&["regen", "--check", "--staged"]);
    let ran = std::fs::read_to_string(&log).unwrap();
    assert!(
        !ran.is_empty(),
        "the hook runs in the person's own checkout"
    );
    assert!(!ran.contains("/yidam-"), "{ran}");
}

/// A checkout killed while git was making it holds git's lock, and is swept with its record.
#[test]
fn settle_sweeps_a_checkout_that_git_still_holds_locked() {
    let f = with_current_block();
    for (n, made) in [(0, true), (1, false)] {
        let name = format!("yidam-fold-{}-{n}", u32::MAX);
        let left = f.root().join(".git").join(&name);
        let at = left.to_str().unwrap();
        git(&f.root(), &["worktree", "add", "-q", "--detach", at]);
        let lock = f.root().join(".git/worktrees").join(&name).join("locked");
        std::fs::write(lock, "initializing").unwrap();
        if !made {
            std::fs::remove_file(left.join(".git")).unwrap();
        }
    }
    stale_again(&f, "status");
    f.json(&["phase", "settle", "--merge"]);
    assert_no_scratch(&f);
}

// ── the cost of reading the table (#2261) ─────────────────────────────────────

/// How many git processes `yidam phases` starts in a repository holding `settled` refs at the
/// baseline and `positions` elector refs one commit ahead of it.
fn git_processes_for(settled: usize, positions: usize) -> usize {
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir(&root).unwrap();
    common::git::init(&root, "phases@example.invalid", "Phases");
    std::fs::write(root.join("a.txt"), "a").unwrap();
    common::git::git(&root, &["add", "."]);
    common::git::git(
        &root,
        &["commit", "-q", "--no-gpg-sign", "-m", "genesis: base"],
    );
    for i in 0..settled {
        common::git::git(&root, &["branch", &format!("phase/settled-{i}")]);
    }
    for i in 0..positions {
        let name = format!("ma/elector-{i}");
        common::git::git(&root, &["checkout", "-q", "-b", &name, "main"]);
        std::fs::write(root.join(format!("{i}.txt")), "e").unwrap();
        common::git::git(&root, &["add", "."]);
        common::git::git(
            &root,
            &[
                "commit",
                "-q",
                "--no-gpg-sign",
                "-m",
                "establish: a position",
            ],
        );
        common::git::git(&root, &["checkout", "-q", "main"]);
    }

    let trace = dir.path().join("trace");
    let out = yidam()
        .current_dir(&root)
        .args(["phases", "--format", "json"])
        .env("GIT_TRACE", &trace)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        report["phases"].as_array().map(Vec::len),
        Some(settled + positions),
        "{report}"
    );
    std::fs::read_to_string(&trace)
        .unwrap()
        .lines()
        .filter(|l| l.contains("trace: built-in: git"))
        .count()
}

/// Reading the table costs the same number of git processes for one ref as for many.
///
/// It was four to six per ref, and on a corpus of two hundred refs that was most of every
/// `cycle`, which `hook stop` runs on every turn that changed something (#2261). Settled refs
/// and positions only: a bounded ref ahead of the baseline still pays the rewritten-merge
/// check, which is a question about that one ref's patches.
#[test]
fn the_phases_table_reads_many_refs_in_as_many_git_processes_as_one() {
    let one = git_processes_for(1, 0);
    let many = git_processes_for(3, 3);
    assert_eq!(
        one, many,
        "one ref took {one} git processes and six took {many}"
    );
}
