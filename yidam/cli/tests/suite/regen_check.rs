//! `yidam regen --check` — REGEN freshness as a verdict.
//!
//! Its own file rather than a row in the golden matrix, and the reason is the defect this
//! command exists to close. The matrix stages one fixture and runs every command over it in
//! order; `yidam status` **wrote** the REGEN block it renders until #2445, so by the time a
//! shared `regen --check` ran it would find the block current — and report the passing arm no
//! matter what the fixture held. A golden that flips when somebody reorders a list is worse
//! than no golden, and one that holds only because a command stopped writing is one edit away
//! from flipping again.
//!
//! So: stage per case, assert both arms.

use crate::common::{run, yidam};
use std::path::{Path, PathBuf};

use crate::common;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../sdks/parity/fixtures/reports/basic")
}

fn fixture() -> tempfile::TempDir {
    common::stage(&fixture_dir().join("repo"), "genesis: reports fixture")
}

fn readme(root: &Path) -> String {
    std::fs::read_to_string(root.join("README.md")).unwrap()
}

/// The fixture ships a placeholder in its `yidam status` block, so a fresh copy is stale.
#[test]
fn a_stale_block_is_named_and_gates() {
    let tmp = fixture();
    let r = run(tmp.path(), &["regen", "--check"]);
    assert_eq!(r.code, 1, "a stale block has to fail, or it is not a gate");
    assert!(r.stdout.contains("REGEN block(s) stale"), "{}", r.stdout);
    assert!(r.stdout.contains("README.md"), "{}", r.stdout);
    assert!(
        r.stdout.contains("(status)"),
        "names the generator: {}",
        r.stdout
    );
}

/// The whole promise: it reports without writing.
///
/// This is what lets it run against a tree with work in flight, which the run-and-diff step
/// it replaces cannot do — that one needs a clean tree to have anything to diff against.
#[test]
fn checking_writes_nothing() {
    let tmp = fixture();
    let before = readme(tmp.path());
    run(tmp.path(), &["regen", "--check"]);
    assert_eq!(
        readme(tmp.path()),
        before,
        "--check rewrote the file it checked"
    );

    // And the generators' own output is suppressed, or a JSON report would have thirty
    // lines of corpus index in front of it.
    let json = run(tmp.path(), &["regen", "--check", "--format", "json"]);
    assert!(
        json.stdout.trim_start().starts_with('{'),
        "not a JSON document: {}",
        &json.stdout[..json.stdout.len().min(200)]
    );
    let doc: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    assert_eq!(doc["passed"], false);
    assert_eq!(doc["stale"][0]["generator"], "status");
}

/// Run the generators for real, then ask again. The gate has to be satisfiable.
#[test]
fn regen_then_check_passes() {
    let tmp = fixture();
    let wrote = run(tmp.path(), &["regen"]);
    assert_eq!(wrote.code, 0, "{}", wrote.stdout);
    assert_ne!(readme(tmp.path()), "", "regen wrote something");

    let r = run(tmp.path(), &["regen", "--check"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout.contains("Every REGEN block is current"),
        "{}",
        r.stdout
    );

    let json = run(tmp.path(), &["regen", "--check", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    assert_eq!(doc["passed"], true);
    assert_eq!(doc["stale"].as_array().unwrap().len(), 0);
}

// ── `regen --commit`: the `regen:` commit (#1215) ──────────────────────────────

fn git_out(root: &Path, args: &[&str]) -> String {
    common::git::out(root, args)
}

/// **The `regen:` verb has an author.** The commit holds exactly the files `--check` named,
/// classifies as operational, and satisfies the gate. A re-run authors nothing.
#[test]
fn regen_commit_authors_the_regen_commit_and_a_rerun_authors_none() {
    let tmp = fixture();
    let stale = run(tmp.path(), &["regen", "--check", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_str(&stale.stdout).unwrap();
    let mut named: Vec<String> = doc["stale"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["file"].as_str().unwrap().to_string())
        .collect();
    named.sort();
    named.dedup();
    assert!(!named.is_empty(), "the fixture starts stale");

    let r = run(tmp.path(), &["regen", "--commit"]);
    assert_eq!(r.code, 0, "{}", r.stdout);

    let subject = git_out(tmp.path(), &["log", "-1", "--format=%s"]);
    assert!(subject.starts_with("regen: refresh "), "{subject}");
    assert_eq!(
        yidam_core::git::classify_commit("", &subject).kind,
        yidam_core::git::CommitKind::Operational,
        "`{subject}` must classify as operational"
    );
    assert_eq!(
        git_out(tmp.path(), &["log", "-1", "--format=%an <%ae>"]),
        "yidam regen <regen@yidam>"
    );
    let mut committed: Vec<String> =
        git_out(tmp.path(), &["show", "--name-only", "--format=", "HEAD"])
            .lines()
            .map(str::to_string)
            .collect();
    committed.sort();
    assert_eq!(committed, named, "the commit is exactly what --check named");
    assert!(
        git_out(tmp.path(), &["status", "--porcelain"]).is_empty(),
        "nothing is left uncommitted"
    );
    assert_eq!(run(tmp.path(), &["regen", "--check"]).code, 0);

    let before = git_out(tmp.path(), &["rev-parse", "HEAD"]);
    let again = run(tmp.path(), &["regen", "--commit"]);
    assert_eq!(again.code, 0, "{}", again.stdout);
    assert!(
        again.stdout.contains("Nothing to commit"),
        "{}",
        again.stdout
    );
    assert_eq!(
        git_out(tmp.path(), &["rev-parse", "HEAD"]),
        before,
        "current blocks are no commit"
    );
}

/// A hand edit in a file whose block is stale is refused before any block is written. After
/// the write, the edit and the refreshed block would be one diff under one `regen:` subject.
#[test]
fn regen_commit_refuses_a_hand_edited_file_before_writing() {
    let tmp = fixture();
    let edited = format!("{}\nA note nobody has committed.\n", readme(tmp.path()));
    std::fs::write(tmp.path().join("README.md"), &edited).unwrap();
    let before = git_out(tmp.path(), &["rev-parse", "HEAD"]);

    let out = yidam()
        .current_dir(tmp.path())
        .args(["regen", "--commit"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "a dirty target has to refuse");
    assert!(said.contains("uncommitted changes"), "{said}");
    assert!(said.contains("README.md"), "names the file: {said}");
    assert_eq!(git_out(tmp.path(), &["rev-parse", "HEAD"]), before);
    assert_eq!(readme(tmp.path()), edited, "no block was written");
}

/// A person's staged work elsewhere stays staged and stays out of the `regen:` commit.
#[test]
fn regen_commit_leaves_work_staged_elsewhere_alone() {
    let tmp = fixture();
    std::fs::write(tmp.path().join("notes.txt"), "half-finished\n").unwrap();
    common::git::git(tmp.path(), &["add", "notes.txt"]);

    let r = run(tmp.path(), &["regen", "--commit"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    let committed = git_out(tmp.path(), &["show", "--name-only", "--format=", "HEAD"]);
    assert!(!committed.contains("notes.txt"), "{committed}");
    assert_eq!(
        git_out(tmp.path(), &["diff", "--cached", "--name-only"]),
        "notes.txt",
        "the person's work is still staged"
    );
}

// ── `regen --fold`: the blocks ride in HEAD (RFC-0054 §2.3) ───────────────────

fn stderr_of(root: &Path, args: &[&str]) -> (i32, String) {
    let out = yidam().current_dir(root).args(args).output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

/// **The fold is the commit, refreshed.** Author, author date and subject stay; the body gains
/// a `Regen:` trailer; no commit is added; and the gate passes on the amended `HEAD`.
#[test]
fn regen_fold_amends_head_and_leaves_the_gate_passing() {
    let tmp = fixture();
    let root = tmp.path();
    std::fs::write(root.join("notes.md"), "A note.\n").unwrap();
    common::git::git(root, &["add", "notes.md"]);
    common::git::git_at(
        root,
        &["commit", "-q", "-m", "work: a note"],
        common::git::FIXTURE_DATE,
    );
    let before = git_out(root, &["log", "-1", "--format=%an <%ae>|%ad|%s|%P"]);
    let count = git_out(root, &["rev-list", "--count", "HEAD"]);

    let r = run(root, &["regen", "--fold"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(r.stdout.contains("folded into"), "{}", r.stdout);

    assert_eq!(
        git_out(root, &["log", "-1", "--format=%an <%ae>|%ad|%s|%P"]),
        before,
        "the fold keeps the author, the date, the subject and the parent"
    );
    assert_eq!(git_out(root, &["rev-list", "--count", "HEAD"]), count);
    let trailers = git_out(
        root,
        &["log", "-1", "--format=%(trailers:key=Regen,valueonly)"],
    );
    assert!(trailers.contains("status"), "a Regen trailer: {trailers}");
    let files = git_out(root, &["show", "--name-only", "--format=", "HEAD"]);
    assert!(
        files.contains("notes.md") && files.contains("README.md"),
        "{files}"
    );
    assert!(git_out(root, &["status", "--porcelain"]).is_empty());
    assert_eq!(run(root, &["regen", "--check"]).code, 0);

    // Current blocks are nothing to fold, and that is not a failure.
    let head = git_out(root, &["rev-parse", "HEAD"]);
    let again = run(root, &["regen", "--fold"]);
    assert_eq!(again.code, 0, "{}", again.stdout);
    assert!(again.stdout.contains("Nothing to fold"), "{}", again.stdout);
    assert_eq!(git_out(root, &["rev-parse", "HEAD"]), head);
}

/// **The practice block converges when it rides in the commit it describes** (RFC-0054 §2.4).
///
/// Folded into `HEAD`, the block reads `HEAD`'s parents, so `--check` passes on the amended
/// commit. Written but not committed, it reads `HEAD` itself, the parent of the commit it will
/// ride in, so `regen` then `--check` passes on the dirty tree as well.
#[test]
fn the_practice_block_reads_the_strict_ancestors_of_its_carrier() {
    let tmp = fixture();
    let root = tmp.path();
    let block = "# Practice\n\n<!-- REGEN: yidam practice\n-->\n_placeholder_\n<!-- /REGEN -->\n";
    std::fs::write(root.join("PRACTICE.md"), block).unwrap();
    common::git::git(root, &["add", "PRACTICE.md"]);
    common::git::git_at(
        root,
        &["commit", "-q", "-m", "docs: a practice block"],
        common::git::FIXTURE_DATE,
    );

    // Written, not committed: the carrier is the next commit.
    let wrote = run(root, &["regen"]);
    assert_eq!(wrote.code, 0, "{}", wrote.stdout);
    assert_eq!(
        run(root, &["regen", "--check"]).code,
        0,
        "dirty, after regen"
    );
    common::git::git(root, &["checkout", "--", "."]);

    // Folded: the carrier is HEAD, and the block does not count it.
    let folded = run(root, &["regen", "--fold"]);
    assert_eq!(folded.code, 0, "{}", folded.stdout);
    let files = git_out(root, &["show", "--name-only", "--format=", "HEAD"]);
    assert!(files.lines().any(|f| f == "PRACTICE.md"), "{files}");
    let check = run(root, &["regen", "--check"]);
    assert_eq!(
        check.code, 0,
        "the fold did not converge:\n{}",
        check.stdout
    );
    let again = run(root, &["regen", "--fold"]);
    assert!(again.stdout.contains("Nothing to fold"), "{}", again.stdout);
}

/// A commit another ref holds is not this branch's to rewrite.
#[test]
fn regen_fold_refuses_a_commit_another_ref_holds() {
    let tmp = fixture();
    let root = tmp.path();
    common::git::git(root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let head = git_out(root, &["rev-parse", "HEAD"]);
    let (code, said) = stderr_of(root, &["regen", "--fold"]);
    assert_ne!(code, 0, "a pushed commit has to refuse");
    assert!(said.contains("refs/remotes/origin/main"), "{said}");
    assert!(
        said.contains("regen --commit"),
        "names the other route: {said}"
    );
    assert_eq!(git_out(root, &["rev-parse", "HEAD"]), head);
}

/// A merge has two parents, and an amend would be a different merge.
#[test]
fn regen_fold_refuses_a_merge() {
    let tmp = fixture();
    let root = tmp.path();
    let git = |args: &[&str]| common::git::git_at(root, args, common::git::FIXTURE_DATE);
    git(&["switch", "-q", "-c", "side"]);
    std::fs::write(root.join("side.md"), "side\n").unwrap();
    git(&["add", "side.md"]);
    git(&["commit", "-q", "-m", "work: side"]);
    git(&["switch", "-q", "main"]);
    git(&["merge", "-q", "--no-ff", "-m", "merge side", "side"]);
    git(&["branch", "-q", "-D", "side"]);
    let (code, said) = stderr_of(root, &["regen", "--fold"]);
    assert_ne!(code, 0);
    assert!(said.contains("HEAD is a merge"), "{said}");
}

/// A hand edit to a block file is refused before anything is written, as `--commit` does.
#[test]
fn regen_fold_refuses_a_hand_edited_block_file() {
    let tmp = fixture();
    let root = tmp.path();
    let edited = format!("{}\nA note nobody has committed.\n", readme(root));
    std::fs::write(root.join("README.md"), &edited).unwrap();
    let head = git_out(root, &["rev-parse", "HEAD"]);
    let (code, said) = stderr_of(root, &["regen", "--fold"]);
    assert_ne!(code, 0);
    assert!(said.contains("uncommitted changes"), "{said}");
    assert_eq!(git_out(root, &["rev-parse", "HEAD"]), head);
    assert_eq!(readme(root), edited, "no block was written");
}

/// A `vault-status` block is one this gate reports, which it was not until #831.
///
/// The block sat outside the generator list, so `yidam regen` did not populate it and
/// `--check` did not call it stale. In the corpus that reported it, the block held its "run
/// this to populate" placeholder from genesis through sixty-two phases and every CI run —
/// empty at first, and simply *wrong* from the day a vault was declared.
///
/// Staged onto the fixture rather than added to it: the fixture is the parity corpus the SDKs
/// are graded against, and a block here is not a fact about `update_regen`.
#[test]
fn a_vault_status_block_is_reported_stale_and_can_be_satisfied() {
    let tmp = fixture();
    let staged = format!(
        "{}\n## Artifacts\n\n<!-- REGEN: yidam vault-status\n-->\n\
         _Run `yidam regen` to populate._\n<!-- /REGEN -->\n",
        readme(tmp.path())
    );
    std::fs::write(tmp.path().join("README.md"), &staged).unwrap();

    let json = run(tmp.path(), &["regen", "--check", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    let stale: Vec<&str> = doc["stale"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["generator"].as_str().unwrap())
        .collect();
    assert_eq!(json.code, 1, "{}", json.stdout);
    assert!(stale.contains(&"vault-status"), "stale: {stale:?}");

    // Satisfiable, and by the command the gate's own message prescribes.
    assert_eq!(run(tmp.path(), &["regen"]).code, 0);
    assert_eq!(run(tmp.path(), &["regen", "--check"]).code, 0);
    assert!(
        readme(tmp.path()).contains("No vault configured"),
        "the block holds what the generator renders: {}",
        readme(tmp.path())
    );
}

/// Both formats agree on the verdict, as every other gate in this contract does.
#[test]
fn exit_codes_are_identical_across_formats() {
    let tmp = fixture();
    for expected in [1, 0] {
        let text = run(tmp.path(), &["regen", "--check"]);
        let json = run(tmp.path(), &["regen", "--check", "--format", "json"]);
        assert_eq!(text.code, expected);
        assert_eq!(text.code, json.code);
        if expected == 1 {
            run(tmp.path(), &["regen"]);
        }
    }
}

/// Every path the report emits is declared in the committed schema.
///
/// The golden matrix's own version of this check only sees fields that appear in a golden,
/// and this report has none — see the module comment for why.
///
/// **Two arms, and item fields as well as top-level ones.** `unclaimed[]` is emitted only by a
/// repository that holds a block naming no generator, so a version of this test that staged
/// nothing would hold the array's declaration and neither of its members. The shared
/// fixture may not carry a broken marker, so this is the only place the declaration is held
/// against a real document (#1062).
#[test]
fn every_emitted_field_is_declared_in_the_schema() {
    let schema: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(fixture_dir().parent().unwrap().join("report.schema.json"))
            .unwrap(),
    )
    .unwrap();

    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for typo in [None, Some("statsu")] {
        let tmp = fixture();
        if let Some(name) = typo {
            let staged = format!(
                "{}\n<!-- REGEN: yidam {name}\n-->\n_placeholder_\n<!-- /REGEN -->\n",
                readme(tmp.path())
            );
            std::fs::write(tmp.path().join("README.md"), &staged).unwrap();
            common::git::git_at(tmp.path(), &["add", "-A"], common::git::FIXTURE_DATE);
        }
        let json = run(tmp.path(), &["regen", "--check", "--format", "json"]);
        let doc: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();

        let mut emitted = std::collections::BTreeSet::new();
        common::paths_of(&doc, "", &mut emitted);
        for path in &emitted {
            assert!(
                common::declares(&schema, path),
                "`regen --check` emits `{path}`, which report.schema.json does not declare"
            );
        }
        for required in schema["required"].as_array().unwrap() {
            assert!(doc.get(required.as_str().unwrap()).is_some(), "{required}");
        }
        seen.extend(emitted);
    }

    // `declares` can say yes to everything and the loop above still passes — the failure
    // this repository keeps finding in a scanner that looks at nothing. So it is asked about
    // a top-level name and an item field the schema does not carry, at the same two depths.
    for absent in ["nonesuch", "unclaimed[].nonesuch"] {
        assert!(
            !common::declares(&schema, absent),
            "`{absent}` is not in the schema and the walk said it was, so the check above \
             holds nothing"
        );
    }

    // The walk descended, and the second arm produced a member rather than an empty array.
    // Without this the assertion above is satisfied by a document with nothing in it, and by
    // a `paths_of` that stops at the envelope.
    for witness in ["stale", "unclaimed[].file", "unclaimed[].generator"] {
        assert!(
            seen.contains(witness),
            "the runs never emitted `{witness}`, so this test describes the depth it stopped \
             at rather than the contract: {seen:?}"
        );
    }
}

/// The gate's verdict does not move when a build artifact appears in the tree.
///
/// **This is the whole of #895.** Three generators decided what to write by stat-ing a path
/// nothing commits: `status` rendered `index present` / `index not initialized`,
/// `index-status` rendered a build date and a stale-node count, and `bundle-status` rendered
/// a byte size. All three blocks are committed and all three are gated here, so
/// `regen --check` answered about the machine rather than about the commit. Measured on the
/// reporting corpus, same tree and same commit: `mv .yidam/index /tmp` took it from exit 1 to
/// exit 0. CI never has either artifact and so never saw the failure — it landed on the
/// contributors who had adopted `--features index`, which the repository's own decision
/// record had invited them to do.
///
/// Two artifacts and not one: `bundle-status` was found by asking #895's question of the
/// other generators, and a test covering only the index would have gone green over it.
///
/// The arms are asserted in this order on purpose. Green-then-green proves nothing on its
/// own — a check that had stopped looking at these blocks would pass both. So the first arm
/// stages the blocks stale and requires all three to be *named*, which is what establishes
/// that the gate can see them at all; only then is the artifact introduced.
#[test]
fn a_built_index_or_bundle_does_not_move_the_gate() {
    let tmp = fixture();
    let root = tmp.path();

    // Both blocks, staged onto the fixture rather than added to it: the fixture is the parity
    // corpus the SDKs are graded against, and a block here is not a fact about `update_regen`.
    let placeholder = |marker: &str| {
        format!("\n<!-- REGEN: yidam {marker}\n-->\n_placeholder_\n<!-- /REGEN -->\n")
    };
    let corpus_readme = root.join(".yidam/corpus/README.md");
    let staged = std::fs::read_to_string(&corpus_readme).unwrap() + &placeholder("index-status");
    std::fs::write(&corpus_readme, staged).unwrap();
    std::fs::create_dir_all(root.join("web")).unwrap();
    std::fs::write(
        root.join("web/README.md"),
        format!("# web\n{}", placeholder("bundle-status")),
    )
    .unwrap();

    // The gate sees all three, or the rest of this test is vacuous.
    let stale_now = |root: &Path| -> Vec<String> {
        let json = run(root, &["regen", "--check", "--format", "json"]);
        let doc: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
        doc["stale"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["generator"].as_str().unwrap().to_string())
            .collect()
    };
    let named = stale_now(root);
    for generator in ["status", "index-status", "bundle-status"] {
        assert!(
            named.iter().any(|g| g == generator),
            "`{generator}`'s block is staged stale and the gate did not name it, so this test \
             is not watching it: {named:?}"
        );
    }

    assert_eq!(run(root, &["regen"]).code, 0);
    assert_eq!(
        run(root, &["regen", "--check"]).code,
        0,
        "the gate has to be satisfiable before it can be shown to be stable"
    );

    // Now the artifacts. Neither is in any commit; both are what `--features index` and
    // `yidam export --format bundle` leave in a working tree.
    std::fs::create_dir_all(root.join(".yidam/index")).unwrap();
    std::fs::write(
        root.join(".yidam/index/meta.json"),
        r#"{"generated_at":1780000000,"model_name":"bge-small-en-v1.5",
            "embedding_dim":384,"node_count":4,"indexed_commit":"deadbeef"}"#,
    )
    .unwrap();
    std::fs::write(root.join(".yidam/bundle.yiz"), b"not really a bundle").unwrap();

    let after = run(root, &["regen", "--check"]);
    assert_eq!(
        after.code, 0,
        "building an index and a bundle moved the gate, so its verdict is a fact about the \
         machine and not about the commit:\n{}",
        after.stdout
    );

    // And the committed `status` line no longer carries the cell that said so.
    let line = readme(root);
    assert!(
        !line.contains("index present") && !line.contains("index not initialized"),
        "the status block still reports index state:\n{line}"
    );
}

/// The line the fixture's `yidam status` block holds.
fn status_block(root: &Path) -> String {
    let text = readme(root);
    let (_, rest) = text.split_once("<!-- REGEN: yidam status").unwrap();
    let (_, rest) = rest.split_once("-->\n").unwrap();
    rest.split_once("\n<!-- /REGEN -->").unwrap().0.to_string()
}

/// [`fixture`] with a source that has a TTL and no `retrieved:`, so the commit that last touched
/// its file dates it, and every block current. The fixture's commits are at a fixed date long
/// past, so the source has expired.
fn with_an_aged_source() -> tempfile::TempDir {
    let tmp = fixture();
    let root = tmp.path();
    aged_source(root, "As first read.");
    commit_current(root, "establish: a source with a TTL");
    tmp
}

fn aged_source(root: &Path, body: &str) {
    std::fs::write(
        root.join(".yidam/catalog/aged.md"),
        format!(
            "---\nname: aged\ndescription: A source.\nobtained: true\nttl_days: 30\n---\n\n\
             # aged\n\n{body}\n"
        ),
    )
    .unwrap();
}

/// Commit the work tree at the fixed date with every block regenerated into the same commit.
fn commit_current(root: &Path, message: &str) {
    use common::git::{git, git_at, FIXTURE_DATE};
    git(root, &["add", "-A"]);
    git_at(root, &["commit", "-q", "-m", message], FIXTURE_DATE);
    assert_eq!(run(root, &["regen"]).code, 0);
    git(root, &["add", "-A"]);
    git_at(
        root,
        &["commit", "-q", "--amend", "-m", message],
        FIXTURE_DATE,
    );
}

fn catalog_expired(root: &Path) -> u64 {
    let report = run(root, &["status", "--format", "json"]).json();
    report["catalog_expired"].as_u64().unwrap()
}

/// One tree, two commit dates, one block (#3180).
///
/// A pull request edits a source that has a TTL and no `retrieved:`. Its blocks are current and
/// `--check` passes on the branch. A squash merge puts the same tree on `main` under today's date,
/// and the source is then as old as that commit. While the block held the count of expired
/// sources, `--check` passed on the pull request and failed on `main`.
#[test]
fn a_squash_merge_leaves_the_status_block_current() {
    use common::git::{git, out};
    let tmp = with_an_aged_source();
    let root = tmp.path();
    git(root, &["switch", "-q", "-c", "edit"]);
    aged_source(root, "As read again.");
    commit_current(root, "revise: the source");
    let check = run(root, &["regen", "--check"]);
    assert_eq!(check.code, 0, "on the branch: {}", check.stdout);
    let tree = out(root, &["rev-parse", "HEAD^{tree}"]);
    let on_branch = catalog_expired(root);

    git(root, &["switch", "-q", "main"]);
    git(root, &["merge", "-q", "--squash", "edit"]);
    git(root, &["commit", "-q", "-m", "revise: the source (#1)"]);
    assert_eq!(out(root, &["rev-parse", "HEAD^{tree}"]), tree);
    assert_eq!(
        (on_branch, catalog_expired(root)),
        (1, 0),
        "the squash did not move the source's age, so nothing here was varied"
    );
    let check = run(root, &["regen", "--check"]);
    assert_eq!(check.code, 0, "after the squash merge: {}", check.stdout);
}

/// The count left the block and nothing else (#3180): `status` still prints it, as prose and as
/// JSON, and still names no stale block.
#[test]
fn an_expired_source_is_counted_on_demand_and_not_in_the_block() {
    let tmp = with_an_aged_source();
    let root = tmp.path();
    let block = status_block(root);
    assert!(block.contains(" · 3 sources · claims "), "{block}");
    let said = run(root, &["status"]);
    assert_eq!(
        said.stdout.trim_end(),
        block.replace("3 sources", "3 sources · 1 expired")
    );
    assert_eq!(said.stderr, "");
    assert_eq!(catalog_expired(root), 1);
}

/// A README written before #3180 holds the cell. It reads stale until `regen` writes it once.
#[test]
fn a_block_holding_the_expired_cell_is_stale_once() {
    let tmp = with_an_aged_source();
    let root = tmp.path();
    let old = status_block(root).replace("3 sources · claims", "3 sources · 1 expired · claims");
    let text = readme(root).replace(&status_block(root), &old);
    std::fs::write(root.join("README.md"), text).unwrap();
    assert!(status_block(root).contains("1 expired"));

    let check = run(root, &["regen", "--check"]);
    assert_eq!(check.code, 1, "{}", check.stdout);
    assert!(
        check.stdout.contains("README.md  (status)"),
        "{}",
        check.stdout
    );
    assert_eq!(run(root, &["regen", "status"]).code, 0);
    assert!(!status_block(root).contains("expired"), "{}", readme(root));
    assert_eq!(run(root, &["regen", "--check"]).code, 0);
}

/// The measurement is not lost — it moved to stdout, where being current is the point.
///
/// The other half of the repair above, and the one that keeps it from being a deletion. A
/// block that stopped depending on the tree would be just as green if the commands had
/// stopped looking at the tree altogether, and then `yidam doctor`'s index check and the
/// editor's status line would be answering from nothing.
#[test]
fn the_live_commands_still_report_what_the_block_no_longer_does() {
    let tmp = fixture();
    let root = tmp.path();

    let absent = run(root, &["index", "status"]);
    assert!(
        absent.stdout.contains("not initialized"),
        "index-status with no index: {}",
        absent.stdout
    );

    std::fs::create_dir_all(root.join(".yidam/index")).unwrap();
    std::fs::write(
        root.join(".yidam/index/meta.json"),
        r#"{"generated_at":1780000000,"model_name":"bge-small-en-v1.5",
            "embedding_dim":384,"node_count":4}"#,
    )
    .unwrap();

    // Built before the corpus files were staged, so this is the stale arm — and it is the
    // arm that proves the command still walks the tree rather than reading meta.json alone.
    let stale = run(root, &["index", "status"]);
    assert!(
        stale.stdout.contains("2026-05-28") && stale.stdout.contains("Stale nodes"),
        "index-status over an out-of-date index has to say so: {}",
        stale.stdout
    );

    // The fresh arm, which is the one that names the model. Far enough ahead that no staged
    // file can be newer.
    std::fs::write(
        root.join(".yidam/index/meta.json"),
        r#"{"generated_at":4102444800,"model_name":"bge-small-en-v1.5",
            "embedding_dim":384,"node_count":4}"#,
    )
    .unwrap();
    let fresh = run(root, &["index", "status"]);
    assert!(
        fresh.stdout.contains("bge-small-en-v1.5")
            && fresh.stdout.contains("384")
            && fresh.stdout.contains("up-to-date"),
        "index-status over a current index has to describe it: {}",
        fresh.stdout
    );

    let json = run(root, &["index", "status", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    assert_eq!(doc["index_present"], true);
    assert_eq!(doc["model"], "bge-small-en-v1.5");

    // `status --format json` keeps the field its block gave up.
    let status: serde_json::Value =
        serde_json::from_str(&run(root, &["status", "--format", "json"]).stdout).unwrap();
    assert_eq!(status["index_present"], true);
}

/// A block whose name no generator carries is reported, and the gate says so (#1062).
///
/// **The defect was silence, not a wrong answer.** Every other part of this contract is
/// pushed: a generator names a file and a command, and the block is recorded when the two
/// disagree. A command no generator carries is never anybody's tag, so nothing reaches the
/// block and nothing records it — measured on this fixture at `3111beb`, a
/// `<!-- REGEN: yidam statsu -->` block survived `yidam regen` unchanged and
/// `yidam regen --check` printed *"Every REGEN block is current."* A typo in a marker name
/// turned a generated block into a hand-maintained one with nothing saying so.
///
/// Three arms, and the second and third are the ones that make the first mean anything:
/// the block must not be *written* by anything either, and the gate must be satisfiable.
#[test]
fn a_block_naming_no_generator_is_reported_and_gates() {
    let tmp = fixture();
    let staged = format!(
        "{}\n## Typo\n\n<!-- REGEN: yidam statsu\n-->\n\
         _Run `yidam regen` to populate._\n<!-- /REGEN -->\n",
        readme(tmp.path())
    );
    std::fs::write(tmp.path().join("README.md"), &staged).unwrap();
    common::git::git_at(tmp.path(), &["add", "-A"], common::git::FIXTURE_DATE);

    assert_eq!(run(tmp.path(), &["regen"]).code, 0);
    assert!(
        readme(tmp.path()).contains("<!-- REGEN: yidam statsu"),
        "the block was rewritten out of existence, which is not what happens: {}",
        readme(tmp.path())
    );
    assert!(
        readme(tmp.path()).contains("_Run `yidam regen` to populate._"),
        "some generator wrote into a block that is not its own — `update_regen` matches its \
         open tag by prefix, so this is the failure that looks like success:\n{}",
        readme(tmp.path())
    );

    let r = run(tmp.path(), &["regen", "--check"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    // Reworded when `count` was registered (#1071): the list this heading introduces now
    // contains a generator that *does* exist and still does not write this block, so the old
    // wording contradicted the remedy printed two lines under it.
    assert!(
        r.stdout.contains("name a command no generator writes"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("README.md  (yidam statsu)"),
        "{}",
        r.stdout
    );
    // The remedy has to be one that clears the gate. `yidam regen` is not it, and saying so
    // is half the finding.
    assert!(
        r.stdout.contains("Correct the command or delete the block"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("The generators are: status,"),
        "the remedy names no generators, so a reader cannot tell what the name should be: {}",
        r.stdout
    );

    let json = run(tmp.path(), &["regen", "--check", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    assert_eq!(doc["passed"], false);
    assert_eq!(doc["unclaimed"][0]["file"], "README.md");
    assert_eq!(doc["unclaimed"][0]["generator"], "statsu");
    common::assert_field_printed("regen", "unclaimed", [&doc], &[]);

    // Satisfiable, by the remedy the gate prescribes.
    std::fs::write(
        tmp.path().join("README.md"),
        readme(tmp.path()).replace("yidam statsu", "yidam vault-status"),
    )
    .unwrap();
    common::git::git_at(tmp.path(), &["add", "-A"], common::git::FIXTURE_DATE);
    assert_eq!(run(tmp.path(), &["regen"]).code, 0);
    let after = run(tmp.path(), &["regen", "--check"]);
    assert_eq!(after.code, 0, "{}", after.stdout);
}

/// The marker namespace is not yidam's, and a block another program writes is not a finding.
///
/// `ohio-education-funding` carries fourteen blocks under thirteen `edfund-connect <name>`
/// commands — `repository-overview`, `claim-totals`, `connector-registry` and ten more —
/// each refreshed by its own domain binary. Judging a command yidam does not own would
/// report a working repository as broken, with no remedy yidam could print that would be
/// true.
///
/// The `yidam`-prefixed block beside it is the control: without it, a check that had stopped
/// scanning altogether would pass this test.
#[test]
fn a_block_belonging_to_another_program_is_left_alone() {
    let tmp = fixture();
    let staged = format!(
        "{}\n<!-- REGEN: edfund-connect claim-totals\n-->\n_theirs_\n<!-- /REGEN -->\n\
         <!-- REGEN: yidam statsu\n-->\n_ours, misspelled_\n<!-- /REGEN -->\n",
        readme(tmp.path())
    );
    std::fs::write(tmp.path().join("README.md"), &staged).unwrap();
    common::git::git_at(tmp.path(), &["add", "-A"], common::git::FIXTURE_DATE);

    let json = run(tmp.path(), &["regen", "--check", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    let named: Vec<&str> = doc["unclaimed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["generator"].as_str().unwrap())
        .collect();
    assert_eq!(
        named,
        ["statsu"],
        "the scan either missed the misspelling or claimed another program's block: {named:?}"
    );
}

/// A block a document *shows* is not a block the repository *has*.
///
/// `malformed-regen-block` warns rather than errors for exactly this reason — it does not
/// mask, so it cannot tell a documented example from a damaged file. This is a gate, so it
/// masks, and the fenced example below is what that buys.
#[test]
fn a_documented_example_is_not_a_block() {
    let tmp = fixture();
    let staged = format!(
        "{}\n## How markers work\n\nWrite one like this:\n\n```markdown\n\
         <!-- REGEN: yidam demo-index\n-->\n_placeholder_\n<!-- /REGEN -->\n```\n\n\
         The inline form is `<!-- REGEN: yidam other-index -->`.\n",
        readme(tmp.path())
    );
    std::fs::write(tmp.path().join("README.md"), &staged).unwrap();
    common::git::git_at(tmp.path(), &["add", "-A"], common::git::FIXTURE_DATE);

    let json = run(tmp.path(), &["regen", "--check", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    assert_eq!(
        doc["unclaimed"].as_array().unwrap().len(),
        0,
        "a shown block was read as a said one: {}",
        json.stdout
    );
}

/// The scan reaches the files the generators reach, which the prose walk does not.
///
/// `lint`'s `regen_files()` reads `.yidam/`, `docs/` and the root `README.md`. Five
/// generators write outside all three — `crates-index`, `packages-index`, `bundle-status`,
/// `kuten` and `practice` — so a scan built on that walk would be blind to a misnamed block
/// in any of them. `crates/README.md` and `AGENTS.md` are one of each.
#[test]
fn the_scan_reaches_beyond_the_prose_walk() {
    let tmp = fixture();
    let root = tmp.path();
    std::fs::create_dir_all(root.join("crates")).unwrap();
    std::fs::write(
        root.join("crates/README.md"),
        "# crates\n\n<!-- REGEN: yidam crates-idx\n-->\n_x_\n<!-- /REGEN -->\n",
    )
    .unwrap();
    std::fs::write(
        root.join("AGENTS.md"),
        "# agents\n\n<!-- REGEN: yidam kuten-block\n-->\n_x_\n<!-- /REGEN -->\n",
    )
    .unwrap();
    common::git::git_at(root, &["add", "-A"], common::git::FIXTURE_DATE);

    let json = run(root, &["regen", "--check", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    let files: Vec<&str> = doc["unclaimed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["file"].as_str().unwrap())
        .collect();
    assert!(
        files.contains(&"crates/README.md") && files.contains(&"AGENTS.md"),
        "the scan did not reach both files: {files:?}"
    );
}

/// An untracked document is not yet a block this repository has.
///
/// The gate answers about the commit — the same argument
/// [`a_built_index_or_bundle_does_not_move_the_gate`] makes about a build artifact. Stated
/// as a test because it is a real boundary a reader will hit: a misnamed block goes red on
/// `git add`, not on save.
#[test]
fn an_untracked_document_is_not_scanned() {
    let tmp = fixture();
    std::fs::write(
        tmp.path().join("DRAFT.md"),
        "# draft\n\n<!-- REGEN: yidam statsu\n-->\n_x_\n<!-- /REGEN -->\n",
    )
    .unwrap();

    let json = run(tmp.path(), &["regen", "--check", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    assert_eq!(doc["unclaimed"].as_array().unwrap().len(), 0);

    common::git::git_at(tmp.path(), &["add", "-A"], common::git::FIXTURE_DATE);
    let after = run(tmp.path(), &["regen", "--check", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_str(&after.stdout).unwrap();
    assert_eq!(doc["unclaimed"][0]["file"], "DRAFT.md");
}

/// `doctor` and the gate agree.
///
/// A report that calls a repository sound while the gate fails it is the disagreement
/// `stale_blocks` was extracted to prevent, and a second half added to the gate and not to
/// the report reopens it.
#[test]
fn doctor_reports_what_the_gate_gates_on() {
    let tmp = fixture();
    let staged = format!(
        "{}\n<!-- REGEN: yidam statsu\n-->\n_x_\n<!-- /REGEN -->\n",
        readme(tmp.path())
    );
    std::fs::write(tmp.path().join("README.md"), &staged).unwrap();
    common::git::git_at(tmp.path(), &["add", "-A"], common::git::FIXTURE_DATE);

    let d = run(tmp.path(), &["doctor", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_str(&d.stdout).unwrap();
    let regen = doc["checks"]
        .as_array()
        .expect("doctor reports checks")
        .iter()
        .find(|c| c["id"] == "regen")
        .expect("doctor has a regen check");
    assert_eq!(regen["verdict"], "fail", "{}", d.stdout);
    assert!(
        regen["detail"]
            .as_str()
            .unwrap_or_default()
            .contains("yidam statsu"),
        "{regen}"
    );
}

/// A repository that tracks nothing is read, not refused.
///
/// The scan borrows the tracked set, and the accessor it first borrowed was the one
/// `clone` and `overlay` copy from — which refuses an empty set, because a copy of nothing
/// is not a template. A *read* of nothing is an answer. Measured against an initialised
/// derived repository before its first commit, the gate printed *"cannot read the template
/// … Run this from a git checkout of yidam"*, which is untrue of everywhere it was run.
///
/// It still reports the stale blocks, which is the half that says the command got past the
/// scan rather than bailing before it.
#[test]
fn a_repository_with_nothing_committed_is_still_reported_on() {
    let tmp = fixture();
    // Back to before the genesis commit, keeping the working tree.
    std::fs::remove_dir_all(tmp.path().join(".git")).unwrap();
    let git = |args: &[&str]| common::git::git_at(tmp.path(), args, common::git::FIXTURE_DATE);
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.email", "fixture@yidam.test"]);
    git(&["config", "user.name", "Fixture"]);

    let r = run(tmp.path(), &["regen", "--check", "--format", "json"]);
    let doc: serde_json::Value = serde_json::from_str(&r.stdout)
        .unwrap_or_else(|e| panic!("the gate did not report at all ({e}): {}", r.stdout));
    assert_eq!(doc["unclaimed"].as_array().unwrap().len(), 0);
    assert!(
        !doc["stale"].as_array().unwrap().is_empty(),
        "the fixture's placeholder block went unreported, so the scan bailed early: {}",
        r.stdout
    );
}

/// A repository whose `main` holds a practice block and is pushed, and a pull-request branch
/// `pr` of three commits, the middle one empty, with the blocks refreshed in a fourth.
///
/// The shape #3111 was found on: an overlay's pull request, whose empty `consume:` commit a
/// rebase merge drops.
fn a_pull_request_carrying_a_practice_block() -> tempfile::TempDir {
    let tmp = fixture();
    let root = tmp.path();
    let at = |hour: u32| format!("2026-01-02T{hour:02}:00:00Z");
    let block = "# Practice\n\n<!-- REGEN: yidam practice\n-->\n_placeholder_\n<!-- /REGEN -->\n";
    std::fs::write(root.join("PRACTICE.md"), block).unwrap();
    assert_eq!(run(root, &["regen"]).code, 0);
    common::git::git(root, &["add", "-A"]);
    common::git::git_at(
        root,
        &["commit", "-q", "-m", "establish: a practice"],
        &at(1),
    );
    common::git::git(root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);

    common::git::git(root, &["switch", "-q", "-c", "pr"]);
    std::fs::write(root.join("a.md"), "a\n").unwrap();
    common::git::git(root, &["add", "a.md"]);
    common::git::git_at(root, &["commit", "-q", "-m", "establish: a"], &at(2));
    common::git::git_at(
        root,
        &["commit", "-q", "--allow-empty", "-m", "consume: nothing"],
        &at(3),
    );
    std::fs::write(root.join("b.md"), "b\n").unwrap();
    common::git::git(root, &["add", "b.md"]);
    common::git::git_at(root, &["commit", "-q", "-m", "establish: b"], &at(4));
    // What a contributor does before pushing: refresh, and commit what moved.
    assert_eq!(run(root, &["regen"]).code, 0);
    common::git::git(root, &["add", "-A"]);
    common::git::git_at(
        root,
        &["commit", "-q", "--allow-empty", "-m", "regen: blocks"],
        &at(5),
    );
    let check = run(root, &["regen", "--check"]);
    assert_eq!(check.code, 0, "the pull request is green: {}", check.said());
    tmp
}

/// `main` after each of GitHub's three merge buttons has landed `pr`.
fn land(root: &Path, button: &str) {
    let later = "2026-01-03T00:00:00Z";
    common::git::git(root, &["switch", "-q", "main"]);
    match button {
        "merge" => common::git::git_at(
            root,
            &[
                "merge",
                "-q",
                "--no-ff",
                "-m",
                "Merge pull request #1 from pr",
                "pr",
            ],
            later,
        ),
        // Every commit again with a new committer date, so a new id, and the empty one dropped.
        "rebase" => {
            for commit in ["pr~3", "pr~1", "pr"] {
                common::git::git_at(root, &["cherry-pick", "--allow-empty", commit], later);
            }
        }
        "squash" => {
            common::git::git(root, &["merge", "-q", "--squash", "pr"]);
            common::git::git_at(root, &["commit", "-q", "-m", "A pull request (#1)"], later);
        }
        other => panic!("no merge button `{other}`"),
    }
}

/// **#3111: a pull request that is green on `regen` leaves `main` green, whichever button
/// merges it.** The block a branch carries reads through where the branch left the base
/// branch, so it names no commit a merge button rewrites or drops.
#[test]
fn no_merge_button_makes_a_green_practice_block_stale() {
    let mut red = Vec::new();
    for button in ["merge", "rebase", "squash"] {
        let tmp = a_pull_request_carrying_a_practice_block();
        let root = tmp.path();
        let on_the_branch = std::fs::read_to_string(root.join("PRACTICE.md")).unwrap();
        let base = git_out(root, &["rev-parse", "origin/main"]);
        land(root, button);
        if button == "rebase" {
            let landed = git_out(root, &["rev-list", "--count", "origin/main..HEAD"]);
            assert_eq!(landed, "3", "four pushed, and the empty one dropped");
        }
        let check = run(root, &["regen", "--check"]);
        if check.code != 0 {
            red.push(format!("after a {button} merge:\n{}", check.said()));
        }
        if !on_the_branch.contains(&format!("Read through commit `{base}`.")) {
            red.push(format!(
                "and the {button} branch's block does not read through the base branch"
            ));
        }
    }
    assert!(red.is_empty(), "`main` is red {}", red.join("\n"));
}

/// The gate asks for no newer table, and `yidam regen` still writes one: on `main` after the
/// merge, the pull request's commits have landed and become points.
#[test]
fn regen_brings_a_practice_block_forward_after_the_merge() {
    let tmp = a_pull_request_carrying_a_practice_block();
    let root = tmp.path();
    land(root, "rebase");
    let before = std::fs::read_to_string(root.join("PRACTICE.md")).unwrap();
    assert!(!before.contains("| 4 |"), "{before}");
    assert_eq!(run(root, &["regen", "practice"]).code, 0);
    let after = std::fs::read_to_string(root.join("PRACTICE.md")).unwrap();
    let head = git_out(root, &["rev-parse", "HEAD"]);
    assert!(
        after.contains(&format!("Read through commit `{head}`.")),
        "{after}"
    );
    assert!(after.contains("| 4 |"), "{after}");
    assert_eq!(run(root, &["regen", "--check"]).code, 0, "dirty, refreshed");
}

/// **Where no base branch is known the block names the branch's own commits, and the gate
/// says what happened to them.** The remedy printed for a stale block is to run `regen`, which
/// is right and does not say why a green pull request turned `main` red.
#[test]
fn a_practice_block_naming_a_rewritten_commit_says_so() {
    let tmp = fixture();
    let root = tmp.path();
    let block = "# Practice\n\n<!-- REGEN: yidam practice\n-->\n_placeholder_\n<!-- /REGEN -->\n";
    std::fs::write(root.join("PRACTICE.md"), block).unwrap();
    common::git::git(root, &["add", "-A"]);
    common::git::git_at(
        root,
        &["commit", "-q", "-m", "establish: a practice"],
        "2026-01-02T01:00:00Z",
    );
    // On the base branch, so the block reads through `HEAD`.
    assert_eq!(run(root, &["regen"]).code, 0);
    let named = git_out(root, &["rev-parse", "HEAD"]);
    common::git::git(root, &["add", "-A"]);
    common::git::git_at(
        root,
        &["commit", "-q", "-m", "regen: blocks"],
        "2026-01-02T02:00:00Z",
    );
    assert_eq!(run(root, &["regen", "--check"]).code, 0);

    // The named commit again, with a new id: what a rebase does to it.
    let carried = git_out(root, &["rev-parse", "HEAD"]);
    common::git::git(root, &["reset", "-q", "--hard", "HEAD~1"]);
    common::git::git_at(
        root,
        &["commit", "-q", "--amend", "--no-edit"],
        "2026-01-03T00:00:00Z",
    );
    common::git::git_at(root, &["cherry-pick", &carried], "2026-01-03T01:00:00Z");
    let check = run(root, &["regen", "--check"]);
    assert_eq!(check.code, 1, "{}", check.said());
    assert!(
        check.stdout.contains("PRACTICE.md  (practice)"),
        "{}",
        check.stdout
    );
    assert!(
        check.stderr.contains(&format!("reads through `{named}`"))
            && check.stderr.contains("rebase or squash merge"),
        "the gate does not name the cause: {}",
        check.stderr
    );
    // And the remedy it names clears it.
    assert_eq!(run(root, &["regen", "practice"]).code, 0);
    let check = run(root, &["regen", "--check"]);
    assert_eq!(check.code, 0, "{}", check.said());
    assert_eq!(check.stderr, "", "a current block is noted as lost");
}
