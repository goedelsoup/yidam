//! `yidam doctor` — the one command you can point at a repository you did not write.
//!
//! Two properties are asserted here rather than in the unit tests, because both are about
//! the *process*: what it leaves behind on disk, and what it returns to a shell.
//!
//! The first is the reason this command exists in the shape it does. Ten subcommands
//! rewrite a README block in whatever repository they are run against — `status` most
//! notably, which reads like a read and is not. `doctor` calls the same generators, in the
//! same order, through `regen --check`'s non-writing mode. If that mode ever stops holding,
//! `doctor` silently becomes a writer, and the first person to find out will be someone who
//! ran it against a checkout they only meant to inspect.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::common;
use crate::common::run;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sdks/parity/fixtures/reports/basic")
}

/// A derived repository with a deliberately stale `yidam status` REGEN block — the fixture
/// ships a placeholder, so a fresh copy is stale by construction. That is the case where a
/// writing `doctor` would be caught.
fn fixture() -> tempfile::TempDir {
    common::stage(&fixture_dir().join("repo"), "genesis: reports fixture")
}

/// Every file's content, keyed by relative path. `.git/` is excluded — running any git
/// command churns it, and it is not what "writes nothing" is about.
fn contents(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| e.file_name() != ".git")
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            (
                e.path().strip_prefix(root).unwrap().to_path_buf(),
                std::fs::read(e.path()).unwrap(),
            )
        })
        .collect()
}

/// The property the command is built around.
#[test]
fn doctor_changes_nothing_on_disk() {
    let tmp = fixture();
    let before = contents(tmp.path());
    assert!(!before.is_empty(), "the fixture staged nothing");

    let r = run(tmp.path(), &["doctor"]);
    assert_eq!(
        contents(tmp.path()),
        before,
        "doctor wrote to the repository it was pointed at"
    );

    // And it did find the stale block — otherwise the assertion above passes for the
    // uninteresting reason that nothing needed writing.
    assert!(r.stdout.contains("regen"), "{}", r.stdout);
    assert_eq!(r.code, 1, "a stale REGEN block is a failing check");
}

/// `regen --check` and `doctor` must reach the same verdict about the same repository.
/// They share a generator list precisely so they cannot drift; this is the assertion that
/// the sharing survived.
#[test]
fn doctor_and_regen_check_agree_about_staleness() {
    let tmp = fixture();
    let stale = run(tmp.path(), &["regen", "--check"]);
    assert_eq!(stale.code, 1, "the fixture's status block ships stale");

    let doctor = run(tmp.path(), &["doctor"]);
    assert!(
        doctor.stdout.contains("fail ") && doctor.stdout.contains("block(s) stale"),
        "doctor did not report the staleness regen --check found:\n{}",
        doctor.stdout
    );

    // Refresh, and both must go green on the regen question.
    assert_eq!(run(tmp.path(), &["regen"]).code, 0);
    assert_eq!(run(tmp.path(), &["regen", "--check"]).code, 0);
    let after = run(tmp.path(), &["doctor", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&after.stdout).unwrap();
    let regen = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "regen")
        .expect("a regen check");
    assert_eq!(regen["verdict"], "ok", "{}", after.stdout);
}

/// The question a new collaborator asks first, asked from the wrong directory. One answer,
/// not seven — and a nonzero exit, because a gate that cannot see its repository must never
/// report that the repository is fine.
#[test]
fn outside_a_derived_repository_it_says_so_and_exits_nonzero() {
    let tmp = tempfile::tempdir().unwrap();
    let r = run(tmp.path(), &["doctor"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stdout.contains("fail  repository"), "{}", r.stdout);
    // The build line is answerable anywhere, and is what a person debugging this needs.
    assert!(r.stdout.contains("build"), "{}", r.stdout);
    assert!(r.stdout.contains("skip"), "{}", r.stdout);
}

/// **The same questions on both paths**, compared between two runs of the real binary
/// rather than against a list written down anywhere.
///
/// `doctor` had two constructors — a healthy one and an early-return one that built a
/// hand-written roster of ids to report as `skipped` — and `policy` was in the first and not
/// the second. So on a directory that is not a derived repository the check did not appear
/// at all, which the report contract says must be distinguishable from one that ran and
/// found nothing (#656). A list in this test would be a third copy that agrees with whichever
/// one it was written from; two runs compared to each other cannot be.
#[test]
fn both_paths_ask_the_same_questions_and_the_unanswerable_ones_say_skipped() {
    let ids = |v: &serde_json::Value| -> Vec<String> {
        v["checks"]
            .as_array()
            .expect("checks")
            .iter()
            .map(|c| c["id"].as_str().unwrap().to_string())
            .collect()
    };
    let report = |root: &Path| -> serde_json::Value {
        let r = run(root, &["doctor", "--format", "json"]);
        serde_json::from_str(&r.stdout).expect("valid JSON")
    };

    let answered = report(fixture().path());
    let outside = report(tempfile::tempdir().unwrap().path());
    assert_eq!(
        ids(&answered),
        ids(&outside),
        "a question answered in a repository and absent outside one cannot be told from a \
         question that never ran"
    );

    // And absent is not what they are: every question that needs a repository says so.
    for check in outside["checks"].as_array().unwrap() {
        let id = check["id"].as_str().unwrap();
        if id == "repository" || id == "build" {
            continue;
        }
        assert_eq!(check["verdict"], "skipped", "{check:#?}");
        assert!(check["remedy"].is_null(), "{check:#?}");
    }
}

/// The report contract, not the prose. A consumer keys on `id` and `verdict`.
#[test]
fn the_json_report_carries_the_envelope_and_every_check() {
    let tmp = fixture();
    let r = run(tmp.path(), &["doctor", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).expect("valid JSON");
    assert_eq!(v["format_version"], "1");
    assert!(v["yidam"]["commit"].is_string());
    assert_eq!(v["passed"], false);

    let ids: Vec<&str> = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    let mut want = [
        "repository",
        "config",
        "env",
        "mode",
        "provenance",
        "binary",
        "commit",
        "release",
        "path",
        "prelude",
        "index",
        "computed",
        "run-output-stamps-input-commit",
        "regen",
        "routes",
        "scaffold",
        "ci",
        "workflows",
        "catalog",
        "corpora",
        "corpus",
        "contract",
        "migration",
        "retired",
        "vault",
        "vault-kx",
        "remote-index",
        "policy",
        "governance",
        "kuten",
        "kuten-read",
        "hook-stop",
        "build",
    ];
    let mut got = ids.clone();
    got.sort_unstable();
    want.sort_unstable();
    assert_eq!(got, want, "the set of questions changed: {ids:?}");
}

/// **Where a broken policy is caught**, decided on RFC-0024's fourth open question.
///
/// Not a new mise task and not a new CI job in every derived repository: `doctor` is already
/// offline and read-only, and derived CI already runs it. A rule that cannot be evaluated
/// refuses nothing, so this fails rather than warns.
#[test]
fn a_policy_that_does_not_compile_fails_the_doctor() {
    let tmp = fixture();
    let dir = tmp.path().join(".yidam/policy");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("record.rego"),
        "package yidam.disclose.record\n{{{\n",
    )
    .unwrap();

    let r = run(tmp.path(), &["doctor", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).expect("doctor emits JSON");
    let policy = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "policy")
        .expect("doctor asks about policy");
    assert_eq!(policy["verdict"], "fail", "{policy:#?}");
}

/// An override is reported and is **not** a failure. The repository decided; `lint`'s
/// `policy-override` is what makes the decision visible, at `Info`, gating nothing.
#[test]
fn an_overridden_decision_is_named_and_does_not_fail_the_doctor() {
    let tmp = fixture();
    let dir = tmp.path().join(".yidam/policy");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("record.rego"),
        "package yidam.disclose.record\n\ndecision := {\"allow\": true, \"deny\": []}\n",
    )
    .unwrap();

    let r = run(tmp.path(), &["doctor", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).expect("doctor emits JSON");
    let policy = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "policy")
        .unwrap();
    assert_eq!(policy["verdict"], "ok", "{policy:#?}");
    assert!(
        policy["detail"]
            .as_str()
            .unwrap()
            .contains("disclose/record"),
        "the overridden decision must be named: {policy:#?}"
    );
}

/// A warning is not a failure, and `--strict` is how a CI job says it wants it to be.
/// Asserted on a repository whose only complaints are warnings.
#[test]
fn strict_is_what_turns_a_warning_into_a_nonzero_exit() {
    let tmp = fixture();
    // Clear the one real failure so warnings are all that remain.
    assert_eq!(run(tmp.path(), &["regen"]).code, 0);
    std::fs::write(
        tmp.path().join(".yidam.toml"),
        "[yidam]\ncommit = \"0123456789abcdef0123456789abcdef01234567\"\n\
         committed = \"2020-01-01\"\nrelease = \"unreleased\"\n",
    )
    .unwrap();

    let lenient = run(tmp.path(), &["doctor"]);
    assert_eq!(
        lenient.code, 0,
        "warnings alone must not gate:\n{}",
        lenient.stdout
    );
    assert!(
        lenient.stdout.contains("nothing broken"),
        "{}",
        lenient.stdout
    );

    let strict = run(tmp.path(), &["doctor", "--strict"]);
    assert_eq!(strict.code, 1, "{}", strict.stdout);
}

/// **The state #694 found in the field.** A corpus adopted `inquiry` into a repository with
/// no `AGENTS.md`, and every surface reported it as fine: `regen --check` exits 0, `doctor`
/// said `ok kuten`, and `yidam kuten` printed the block to stdout and wrote nothing.
///
/// `adopt` was right to decline the write — conjuring an `AGENTS.md` from a command asked to
/// record a decision reaches past what was asked. The defect was that nothing said so, at
/// adoption or ever after. This is the "ever after" half.
fn declaring_a_kuten(root: &Path) {
    let profile =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../prelude/kuten/inquiry/kuten.yml");
    let text = std::fs::read_to_string(&profile).expect("the shipped profile");
    // The record names the revision the profile *actually* ships at, not a literal. These two
    // tests are about whether a declaration reaches a document; a revision bumped upstream —
    // #692 bumped it to 2 — would otherwise turn both into skew-warning tests instead.
    let revision = yidam::kuten::Profile::parse(&text)
        .expect("the binary can read the shipped profile")
        .revision;
    let vendored = root.join(".yidam/.vendor/prelude/kuten/inquiry");
    std::fs::create_dir_all(&vendored).unwrap();
    std::fs::write(vendored.join("kuten.yml"), &text).unwrap();
    std::fs::create_dir_all(root.join(".yidam/decisions")).unwrap();
    std::fs::write(
        root.join(".yidam/decisions/kuten.yml"),
        format!("id: kuten\nkuten: inquiry\nrevision: {revision}\n"),
    )
    .unwrap();
}

fn check<'a>(v: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
    v["checks"]
        .as_array()
        .expect("checks")
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("doctor asks about {id}"))
}

#[test]
fn a_kuten_no_document_carries_is_reported_rather_than_passed() {
    let tmp = fixture();
    declaring_a_kuten(tmp.path());
    assert!(
        !tmp.path().join("AGENTS.md").exists(),
        "the fixture must be in the state the field was in"
    );

    let r = run(tmp.path(), &["doctor", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).expect("doctor emits JSON");

    // The declaration itself is sound, and that check must go on saying so — the two
    // questions are separate, which is why this is a separate id.
    assert_eq!(
        check(&v, "kuten")["verdict"],
        "ok",
        "{:#?}",
        check(&v, "kuten")
    );

    let read = check(&v, "kuten-read");
    assert_eq!(read["verdict"], "warn", "{read:#?}");
    assert!(
        read["detail"].as_str().unwrap().contains("`inquiry`"),
        "{read:#?}"
    );
    assert!(
        read["remedy"].as_str().unwrap().contains("AGENTS.md"),
        "a warning must name the repair: {read:#?}"
    );
}

/// The same repository once something carries the block. `AGENTS.md` is where `adopt` and the
/// scaffold put it, and the marker is what decides — not the filename.
#[test]
fn a_kuten_a_document_carries_reads_as_held() {
    let tmp = fixture();
    declaring_a_kuten(tmp.path());
    std::fs::write(
        tmp.path().join("AGENTS.md"),
        "# Agents\n\n<!-- REGEN: yidam kuten\n-->\n_Run `yidam kuten` to populate._\n\
         <!-- /REGEN -->\n",
    )
    .unwrap();

    let r = run(tmp.path(), &["doctor", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).expect("doctor emits JSON");
    let read = check(&v, "kuten-read");
    assert_eq!(read["verdict"], "ok", "{read:#?}");
    assert_eq!(read["remedy"], serde_json::Value::Null);
}

/// Holding no kuten skips the question rather than passing it. There is nothing to carry, and
/// an `ok` would read as *something was checked and found present* — which is the shape of
/// error this whole check exists to correct.
#[test]
fn a_repository_holding_no_kuten_is_not_asked_whether_anything_reads_one() {
    let tmp = fixture();
    let r = run(tmp.path(), &["doctor", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).expect("doctor emits JSON");
    assert_eq!(check(&v, "kuten-read")["verdict"], "skipped");
}

/// An `AGENTS.md` from before RFC-0039 has no `yidam routes` block, and `regen --check` cannot
/// see a block that is missing. This is the one surface that says so (#1135).
#[test]
fn an_agents_md_with_no_routes_block_is_reported_with_the_migration() {
    let tmp = fixture();
    std::fs::write(
        tmp.path().join("AGENTS.md"),
        "# Agents\n\n## Before taking substantive action\n\n\
         - [Identity](.yidam/.vendor/prelude/IDENTITY.md)\n",
    )
    .unwrap();
    let routes = tmp.path().join(".yidam/.vendor/prelude/routes.yml");
    std::fs::create_dir_all(routes.parent().unwrap()).unwrap();
    std::fs::write(&routes, "always: []\noccasions: []\nreference: []\n").unwrap();

    let r = run(tmp.path(), &["doctor", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).expect("doctor emits JSON");
    let c = check(&v, "routes");
    assert_eq!(c["verdict"], "warn", "{c:#?}");
    assert_eq!(
        c["remedy"],
        "install cli/v0.38.0 and run its `yidam migrate routes`, committed as a `migrate:` commit",
        "{c:#?}"
    );
}

/// Before a re-vendor there are no routes to lift to, and the remedy says to fetch them first.
///
/// The task layer is written because the remedy names its task: a repository without one is
/// what `yidam init` leaves, and there `routes` skips rather than naming a task it lacks (#2280).
#[test]
fn a_routes_warning_before_a_revendor_names_the_revendor_first() {
    let tmp = fixture();
    std::fs::write(tmp.path().join("AGENTS.md"), "# Agents\n").unwrap();
    std::fs::write(
        tmp.path().join("mise.yidam.toml"),
        "[tasks.yidam-vendor-update]\n",
    )
    .unwrap();
    let r = run(tmp.path(), &["doctor", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).expect("doctor emits JSON");
    let c = check(&v, "routes");
    assert_eq!(c["verdict"], "warn", "{c:#?}");
    assert!(
        c["remedy"]
            .as_str()
            .unwrap()
            .starts_with("mise run yidam-vendor-update"),
        "{c:#?}"
    );
}

#[test]
fn an_agents_md_carrying_the_routes_block_reads_as_held() {
    let tmp = fixture();
    std::fs::write(
        tmp.path().join("AGENTS.md"),
        "# Agents\n\n<!-- REGEN: yidam routes\n-->\n_Run `yidam routes`._\n<!-- /REGEN -->\n",
    )
    .unwrap();
    let r = run(tmp.path(), &["doctor", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).expect("doctor emits JSON");
    let c = check(&v, "routes");
    assert_eq!(c["verdict"], "ok", "{c:#?}");
    assert_eq!(c["remedy"], serde_json::Value::Null);
}

#[test]
fn a_repository_with_no_agents_md_is_not_asked_about_routes() {
    let tmp = fixture();
    let r = run(tmp.path(), &["doctor", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).expect("doctor emits JSON");
    assert_eq!(check(&v, "routes")["verdict"], "skipped");
}

/// The scaffold's two files, as genesis installed them before #1054, or with their regions.
fn with_scaffold(root: &Path, marked: bool) {
    let (ci, claude) = if marked {
        (
            "jobs:\n  # <!-- YIDAM:CI -->\n  corpus:\n    steps:\n      - run: yidam graph-check\n  # <!-- /YIDAM:CI -->\n",
            "# W\n\n<!-- YIDAM:CLAUDE -->\n\n## The short version\n\n<!-- /YIDAM:CLAUDE -->\n",
        )
    } else {
        (
            "jobs:\n  corpus:\n    steps:\n      - run: yidam graph-check\n",
            "# W\n\n## The short version\n\n- a\n",
        )
    };
    std::fs::create_dir_all(root.join(".github/workflows")).unwrap();
    std::fs::create_dir_all(root.join(".claude")).unwrap();
    std::fs::write(root.join(".github/workflows/ci.yml"), ci).unwrap();
    std::fs::write(root.join(".claude/CLAUDE.md"), claude).unwrap();
    // A marked scaffold is a current one, and a current one runs the loop's hooks (#1444).
    if marked {
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sadhana/root/claude-settings.json"),
            root.join(".claude/settings.json"),
        )
        .unwrap();
    }
}

/// Regions marked and no hooks: the session is never handed the brief, and nothing else says
/// so. A settings file holding other keys is not one that runs them.
#[test]
fn a_scaffold_without_the_loop_hooks_is_reported_with_what_to_add() {
    let tmp = fixture();
    with_scaffold(tmp.path(), true);
    std::fs::write(
        tmp.path().join(".claude/settings.json"),
        "{\"permissions\": {\"allow\": [\"Bash(yidam hook stop)\"]}}\n",
    )
    .unwrap();
    let v = doctor_json(tmp.path());
    let c = check(&v, "scaffold");
    assert_eq!(c["verdict"], "warn", "{c:#?}");
    assert!(
        c["detail"].as_str().unwrap().contains("yidam hook"),
        "{c:#?}"
    );
    let remedy = c["remedy"].as_str().unwrap();
    assert!(
        remedy.contains("sadhana/root/claude-settings.json"),
        "{c:#?}"
    );
    assert!(!remedy.contains("yidam migrate"), "{c:#?}");
}

/// A corpus that works with Antigravity alone has no `.claude/`, and is not asked for Claude
/// Code's hooks (#2554).
#[test]
fn an_antigravity_only_corpus_is_not_asked_for_claude_code_hooks() {
    let tmp = fixture();
    let root = tmp.path();
    with_scaffold(root, true);
    std::fs::remove_dir_all(root.join(".claude")).unwrap();
    std::fs::create_dir_all(root.join(".agents")).unwrap();
    std::fs::write(root.join(".agents/hooks.json"), "{}\n").unwrap();
    let v = doctor_json(root);
    let c = check(&v, "scaffold");
    assert_eq!(c["verdict"], "ok", "{c:#?}");
    assert!(!c.to_string().contains(".claude"), "{c:#?}");
}

fn doctor_json(root: &Path) -> serde_json::Value {
    let r = run(root, &["doctor", "--format", "json"]);
    serde_json::from_str(&r.stdout).expect("doctor emits JSON")
}

/// Without markers no re-vendor reaches `ci.yml` or `CLAUDE.md` (#1054), and nothing else says so.
#[test]
fn unmarked_scaffold_files_are_reported_with_the_migration() {
    let tmp = fixture();
    with_scaffold(tmp.path(), false);
    let v = doctor_json(tmp.path());
    let c = check(&v, "scaffold");
    assert_eq!(c["verdict"], "warn", "{c:#?}");
    let detail = c["detail"].as_str().unwrap();
    assert!(
        detail.contains(".github/workflows/ci.yml") && detail.contains(".claude/CLAUDE.md"),
        "{c:#?}"
    );
    assert!(
        c["remedy"]
            .as_str()
            .unwrap()
            .starts_with("install cli/v0.38.0 and run its `yidam migrate scaffold`"),
        "{c:#?}"
    );
}

#[test]
fn marked_scaffold_files_read_as_held() {
    let tmp = fixture();
    with_scaffold(tmp.path(), true);
    let v = doctor_json(tmp.path());
    assert_eq!(check(&v, "scaffold")["verdict"], "ok");
    assert_eq!(check(&v, "scaffold")["remedy"], serde_json::Value::Null);
}

/// A `CLAUDE.md` the owner wrote whole is not asked for a region no lift would
/// give it: a warning with no way to clear it is one to live with forever.
#[test]
fn an_owner_written_claude_md_is_not_asked_for_a_region() {
    let tmp = fixture();
    with_scaffold(tmp.path(), true);
    std::fs::write(
        tmp.path().join(".claude/CLAUDE.md"),
        "# Ours\n\n## Our rules\n",
    )
    .unwrap();
    let v = doctor_json(tmp.path());
    assert_eq!(
        check(&v, "scaffold")["verdict"],
        "ok",
        "{:#?}",
        check(&v, "scaffold")
    );
}

#[test]
fn a_repository_with_neither_file_is_not_asked_about_the_scaffold() {
    let tmp = fixture();
    let v = doctor_json(tmp.path());
    assert_eq!(check(&v, "scaffold")["verdict"], "skipped");
}

#[test]
fn a_workflow_that_runs_a_gate_reads_as_gated() {
    let tmp = fixture();
    with_scaffold(tmp.path(), false);
    let v = doctor_json(tmp.path());
    let c = check(&v, "ci");
    assert_eq!(c["verdict"], "ok", "{c:#?}");
    assert_eq!(c["detail"], "runs yidam graph-check", "{c:#?}");
}

/// A gate named only in prose runs nothing, and a green check then says nothing about the graph.
#[test]
fn a_workflow_that_only_mentions_a_gate_is_reported() {
    let tmp = fixture();
    with_scaffold(tmp.path(), false);
    std::fs::write(
        tmp.path().join(".github/workflows/ci.yml"),
        "jobs:\n  # the corpus gate was `yidam graph-check`\n  test:\n    steps:\n      - run: cargo test\n",
    )
    .unwrap();
    let v = doctor_json(tmp.path());
    let c = check(&v, "ci");
    assert_eq!(c["verdict"], "warn", "{c:#?}");
    assert!(
        c["detail"]
            .as_str()
            .unwrap()
            .contains("none of 1 workflow(s)"),
        "{c:#?}"
    );
}

/// ohio-budget's shape: the workflow runs `mise run ci`, and the repository's own task gates.
#[test]
fn a_gate_reached_through_the_repository_s_own_task_counts() {
    let tmp = fixture();
    with_scaffold(tmp.path(), false);
    std::fs::write(
        tmp.path().join(".github/workflows/ci.yml"),
        "jobs:\n  gate:\n    steps:\n      - run: mise run ci\n",
    )
    .unwrap();
    std::fs::write(
        tmp.path().join("mise.toml"),
        "[tasks.ci]\nrun = [\"cargo test\", \"yidam graph-check\"]\n",
    )
    .unwrap();
    let v = doctor_json(tmp.path());
    let c = check(&v, "ci");
    assert_eq!(c["verdict"], "ok", "{c:#?}");
    assert_eq!(
        c["detail"], "runs mise run ci (yidam graph-check)",
        "{c:#?}"
    );
}

#[test]
fn a_repository_with_no_workflows_is_warned_that_none_can_be_read() {
    let tmp = fixture();
    let v = doctor_json(tmp.path());
    let c = check(&v, "ci");
    assert_eq!(c["verdict"], "warn", "{c:#?}");
    assert!(
        c["detail"]
            .as_str()
            .unwrap()
            .contains("no `.github/workflows/`"),
        "{c:#?}"
    );
}

/// The line `yidam-vendor-update` runs to ask `contract` (#1078), out of the file that ships.
///
/// By content rather than by line number, and exactly one: the task keeps it on one line so
/// this test runs what a re-vendor runs, and not a copy of it.
fn vendor_contract_line() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../mise.yidam.toml");
    let doc: toml::Table = std::fs::read_to_string(path)
        .expect("mise.yidam.toml is readable")
        .parse()
        .expect("mise.yidam.toml parses");
    let body = doc["yidam-vendor-update"]["run"]
        .as_str()
        .unwrap()
        .to_string();
    let found: Vec<&str> = body
        .lines()
        .filter(|l| l.contains("doctor --only contract"))
        .collect();
    assert_eq!(found.len(), 1, "one line asks `contract`: {found:?}");
    found[0].trim().to_string()
}

/// Run the vendor task's line in `root`, under the task's own `set -eu`, with `bin` as the
/// whole of `PATH`. Returns stdout, and fails the test if the line would stop a re-vendor.
///
/// The shell is started in the environment [`crate::common::yidam`] gives the binary, because
/// the `yidam` it finds on `PATH` is a link to the build and inherits the shell's (#1638).
// Unix only, with the tests that use it: the line is a vendored task's POSIX shell.
#[cfg(unix)]
fn run_vendor_line(root: &Path, bin: &Path) -> String {
    let out = crate::common::cleared("/bin/sh")
        .args(["-euc", &vendor_contract_line()])
        .current_dir(root)
        .env("PATH", bin)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "the line must never fail a re-vendor: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// A directory holding only a `yidam` that is this build.
#[cfg(unix)]
fn bin_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_yidam"), dir.path().join("yidam")).unwrap();
    dir
}

/// **A re-vendor asks the question** (#1078). ohio-education-funding and matt-huffman both
/// re-vendored past the commit that introduced `required:`, and neither was told. The line
/// prints the warning when the ontology never answered, and prints nothing once it has.
#[cfg(unix)]
#[test]
fn a_re_vendor_asks_whether_the_ontology_stated_its_contract() {
    let tmp = fixture();
    let bin = bin_dir();

    // The warning is for an ontology in which no class states `edge_policy:`. The fixture
    // answers `required:` on one class, and since `fit` reads it too (#2131) `gauge` states a
    // policy, so that one line is taken out first to make the ontology that never answered.
    const POLICY: &str = "edge_policy: characteristic\n";
    let gauge = tmp.path().join(".yidam/corpus/gauge.ont.yml");
    let text = std::fs::read_to_string(&gauge).unwrap();
    assert_eq!(text.matches("edge_policy:").count(), 1, "{text}");
    std::fs::write(&gauge, text.replace(POLICY, "")).unwrap();

    let out = run_vendor_line(tmp.path(), bin.path());
    assert!(out.contains("warn  contract"), "{out}");
    assert!(out.contains("`edge_policy:`"), "{out}");

    for class in ["concept", "gauge"] {
        let path = tmp.path().join(format!(".yidam/corpus/{class}.ont.yml"));
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push_str(POLICY);
        std::fs::write(&path, text).unwrap();
    }
    let out = run_vendor_line(tmp.path(), bin.path());
    assert_eq!(out, "", "an ontology that answered is not told again");
}

/// With no `yidam` on `PATH`, or one too old to know `--only`, the line prints nothing and
/// the re-vendor goes on. The old binary is a stand-in that refuses the flag the way clap
/// does: usage on stderr, nothing on stdout, exit 2.
#[cfg(unix)]
#[test]
fn a_re_vendor_without_a_binary_that_knows_the_question_is_quiet() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = fixture();
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(run_vendor_line(tmp.path(), empty.path()), "");

    let old = tempfile::tempdir().unwrap();
    let yidam = old.path().join("yidam");
    std::fs::write(
        &yidam,
        "#!/bin/sh\necho \"error: unexpected argument '--only' found\" >&2\nexit 2\n",
    )
    .unwrap();
    std::fs::set_permissions(&yidam, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(run_vendor_line(tmp.path(), old.path()), "");
}

/// A misspelled key is refused (#2246), and `config` names its line and the keys the table
/// expected, the real one among them. A failure, so it gates without `--strict`.
#[test]
fn a_misspelled_config_key_fails_naming_the_line_and_the_real_key() {
    let tmp = fixture();
    std::fs::write(
        tmp.path().join(".yidam/config.toml"),
        "[due]\nquestons_after = 3\n",
    )
    .unwrap();

    let r = run(
        tmp.path(),
        &["doctor", "--only", "config", "--format", "json"],
    );
    assert_eq!(r.code, 1, "{}", r.stdout);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).expect("valid JSON");
    let check = &v["checks"][0];
    assert_eq!(check["id"], "config", "{check:#?}");
    assert_eq!(check["verdict"], "fail", "{check:#?}");
    let detail = check["detail"].as_str().unwrap();
    assert!(
        detail.starts_with(".yidam/config.toml line 2,")
            && detail.contains("questons_after")
            && detail.contains("questions_after"),
        "{detail}"
    );
}

// ── `workflows` (#2601) ──

/// The `index.yml` a repository bootstrapped on `cli/v0.31.0` still holds, byte for byte. It
/// calls `yidam index-build`, which `cli/v0.33.0` removed.
const OLD_INDEX_WORKFLOW: &str = include_str!("../fixtures/workflows/index-cli-v0.31.0.yml");

fn with_workflow(root: &Path, name: &str, text: &str) {
    let dir = root.join(".github/workflows");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), text).unwrap();
}

#[test]
fn an_index_workflow_from_an_older_release_is_reported_at_its_line() {
    let tmp = fixture();
    with_workflow(tmp.path(), "index.yml", OLD_INDEX_WORKFLOW);
    let line = OLD_INDEX_WORKFLOW
        .lines()
        .position(|l| l.trim() == "yidam index-build")
        .unwrap()
        + 1;

    let v = doctor_json(tmp.path());
    let c = check(&v, "workflows");

    assert_eq!(c["verdict"], "warn", "{c:#?}");
    let detail = c["detail"].as_str().unwrap();
    let want = format!(
        "`.github/workflows/index.yml:{line}` calls `yidam index-build` — now `yidam index build`"
    );
    assert!(detail.ends_with(&want), "{detail}");
}

/// The scaffold as it is installed today: what a new repository reads on its first `doctor`.
#[test]
fn the_scaffold_s_own_workflows_call_nothing_this_binary_lacks() {
    let tmp = fixture();
    let scaffold = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sadhana/github/workflows");
    for entry in std::fs::read_dir(&scaffold).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        with_workflow(tmp.path(), &name, &std::fs::read_to_string(&path).unwrap());
    }

    let v = doctor_json(tmp.path());
    let c = check(&v, "workflows");

    assert_eq!(c["verdict"], "ok", "{c:#?}");
    let detail = c["detail"].as_str().unwrap();
    assert!(!detail.starts_with("0 "), "{detail}");
    assert!(!detail.contains("not judged"), "{detail}");
}

#[test]
fn a_repository_with_no_workflows_is_not_judged_on_what_they_call() {
    let tmp = fixture();
    let v = doctor_json(tmp.path());
    assert_eq!(check(&v, "workflows")["verdict"], "skipped");
}

/// Reported, and left as it was: the file is the owner's.
#[test]
fn a_reported_workflow_is_not_rewritten() {
    let tmp = fixture();
    with_workflow(tmp.path(), "index.yml", OLD_INDEX_WORKFLOW);
    let r = run(tmp.path(), &["doctor", "--only", "workflows", "--strict"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    let after = std::fs::read_to_string(tmp.path().join(".github/workflows/index.yml")).unwrap();
    assert_eq!(after, OLD_INDEX_WORKFLOW);
}
