//! `yidam catalog fetch` and `migrate used-by`, through the binary (#720, RFC-0053).
//!
//! Integration tests rather than unit tests, because what matters is what a repository looks
//! like afterwards: which bytes are in the cache, what the entry says, what commit exists and
//! who authored it. `cmd::catalog`'s own tests hold the planner, the splice and the invariant;
//! this holds the loop.
//!
//! ```text
//!   an address nothing has followed
//!     → fetch → bytes under their digest, a record in the entry, a `refresh:` commit
//!     → fetch again → nothing, because nothing changed
//!   a `used-by` list an entry still declares
//!     → migrate used-by → the list deleted, the stale claim recorded, a `migrate:` subject
//! ```
//!
//! # The cache is redirected, always
//!
//! Every test sets `YIDAM_CACHE_DIR` into its own temp directory. Without it these would
//! write into the developer's real `~/.cache/yidam/vault` and, worse, would pass or fail
//! depending on what was already in it — `Obtained::cached` is one of the things asserted.

use crate::common::yidam;
use std::path::{Path, PathBuf};

use crate::common;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/catalog-fetch")
}

/// Every commit this file makes carries the same timestamp, so a report's dates are the
/// fixture's and not the run's.
fn git(dir: &Path, args: &[&str]) -> String {
    common::git::out_at(dir, args, "@1700000000 +0000")
}

/// A staging area holding the fixture as its own git repository, plus a private cache.
struct Staged {
    dir: tempfile::TempDir,
    root: PathBuf,
}

impl Staged {
    fn root(&self) -> &Path {
        &self.root
    }

    fn cache(&self) -> PathBuf {
        self.dir.path().join("cache")
    }

    fn entry(&self) -> PathBuf {
        self.root().join(".yidam/catalog/local-registry.md")
    }

    fn entry_text(&self) -> String {
        std::fs::read_to_string(self.entry()).unwrap()
    }

    fn run(&self, args: &[&str]) -> Run {
        self.run_env(args, &[])
    }

    /// `YIDAM_CONTACT` is always cleared first, so a developer's own does not reach a test
    /// that asserts its absence.
    fn run_env(&self, args: &[&str], env: &[(&str, &str)]) -> Run {
        let out = yidam()
            .current_dir(self.root())
            .args(args)
            .env_remove("YIDAM_CONTACT")
            .envs(env.iter().copied())
            .env("NO_PROXY", "127.0.0.1")
            .env("YIDAM_CACHE_DIR", self.cache())
            .env("GIT_AUTHOR_DATE", "@1700000000 +0000")
            .env("GIT_COMMITTER_DATE", "@1700000000 +0000")
            .output()
            .unwrap();
        Run {
            stdout: String::from_utf8_lossy(&out.stdout).to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).to_string(),
            ok: out.status.success(),
            code: out.status.code(),
        }
    }

    fn head_subject(&self) -> String {
        git(self.root(), &["log", "-1", "--format=%s"])
    }

    fn head_body(&self) -> String {
        git(self.root(), &["log", "-1", "--format=%b"])
    }

    /// Write a decision onto the entry's latest record and commit it, as an operator would.
    ///
    /// Spliced textually rather than by rewriting the file, because what the next fetch reads
    /// has to be a record a person actually typed — the same four lines, in the same place.
    fn decide(&self, field: &str) {
        let text = self.entry_text();
        let at = text.rfind("    from: ").expect("a record to decide about");
        let eol = text[at..].find('\n').unwrap() + at + 1;
        let mut out = text.clone();
        out.insert_str(eol, &format!("    {field}\n"));
        std::fs::write(self.entry(), &out).unwrap();
        git(self.root(), &["add", "-A"]);
        git(
            self.root(),
            &["commit", "-q", "-m", "note: the publisher's terms"],
        );
    }

    fn head_author(&self) -> String {
        git(self.root(), &["log", "-1", "--format=%an <%ae>"])
    }

    fn commit_count(&self) -> usize {
        git(self.root(), &["rev-list", "--count", "HEAD"])
            .parse()
            .unwrap()
    }
}

struct Run {
    stdout: String,
    stderr: String,
    ok: bool,
    code: Option<i32>,
}

impl Run {
    fn ok(self) -> String {
        assert!(self.ok, "command failed:\n{}\n{}", self.stdout, self.stderr);
        self.stdout
    }
}

/// Copy the shipped fixture into a temp directory and make it a repository.
///
/// The same recipe `mcp_serve.rs` uses — copy, `git init`, one commit — and for the reason it
/// gives: the corpus ships as files somebody can read, and staging it is ten lines.
fn stage() -> Staged {
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).unwrap();
    copy_dir(&fixture_dir(), &root);

    common::git::init(&root, "runner@test", "Runner");
    git(&root, &["add", "."]);
    git(
        &root,
        &["commit", "-q", "-m", "scaffold: catalog-fetch fixture"],
    );
    Staged { dir, root }
}

fn copy_dir(from: &Path, to: &Path) {
    for entry in walkdir::WalkDir::new(from)
        .into_iter()
        .filter_map(Result::ok)
    {
        let rel = entry.path().strip_prefix(from).unwrap();
        if rel.as_os_str().is_empty() {
            continue;
        }
        let dest = to.join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&dest).unwrap();
        } else {
            std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
            std::fs::copy(entry.path(), &dest).unwrap();
        }
    }
}

/// The digest of the fixture's own bytes, computed rather than pasted.
///
/// Through the CLI's own [`yidam::vault::ContentHash`], which is what files the artifact, so
/// this asserts that the fetch agrees with the addressing scheme rather than that both agree
/// with a hex string somebody transcribed. A literal would also go stale silently the first
/// time a row is added to the CSV.
fn registry_digest() -> String {
    yidam::vault::ContentHash::of_file(&fixture_dir().join("sources/registry-2026.csv"))
        .unwrap()
        .as_str()
        .to_string()
}

// ── the fetch loop ────────────────────────────────────────────────────────────

/// The whole of #720's missing middle, in one run: address → bytes → cache → record → commit.
#[test]
fn a_file_location_is_followed_cached_recorded_and_committed() {
    let s = stage();
    let before = s.commit_count();
    let out = s
        .run(&["catalog", "fetch", "local-registry", "--location", "0"])
        .ok();

    let digest = registry_digest();
    assert!(out.contains(&digest), "the digest is reported:\n{out}");
    assert!(out.contains("local-registry"), "{out}");

    // The bytes are in the cache, under their content address.
    let cached = s.cache().join("sha256").join(&digest[..2]).join(&digest);
    assert!(cached.is_file(), "{} was not cached", cached.display());
    assert_eq!(
        std::fs::read(&cached).unwrap(),
        std::fs::read(fixture_dir().join("sources/registry-2026.csv")).unwrap()
    );

    // The record is in the entry, and the entry still parses.
    let text = s.entry_text();
    assert!(text.contains(&format!("sha256: {digest}")), "{text}");
    assert!(text.contains("from: 0"), "{text}");
    assert!(text.contains("bytes: "), "{text}");

    // The prose survived.
    assert!(text.contains("# The county hydrant registry"), "{text}");
    assert!(text.contains("It does not say whether it was"), "{text}");
    assert!(text.contains("kind: url_template"), "{text}");

    // And a `refresh:` commit records it, authored by the tool and committed by the person.
    assert_eq!(s.commit_count(), before + 1);
    let subject = s.head_subject();
    assert!(subject.starts_with("refresh: local-registry"), "{subject}");
    assert_eq!(s.head_author(), "yidam catalog <catalog@yidam>");
    assert_eq!(
        git(s.root(), &["log", "-1", "--format=%ce"]),
        "runner@test",
        "the committer is whoever ran it"
    );
    // The body carries what the subject cannot.
    let body = git(s.root(), &["log", "-1", "--format=%b"]);
    assert!(body.contains(&digest), "{body}");
    assert!(body.contains("from location 0"), "{body}");
}

/// An entry whose name git reads as a pattern is refreshed on its own: an edit to an entry the
/// pattern matches neither stops the run nor lands in its commit (#2952). The variables that
/// change how git reads a path change none of it.
#[test]
fn an_entry_named_with_a_wildcard_is_committed_without_its_neighbour() {
    for var in [
        None,
        Some("GIT_LITERAL_PATHSPECS"),
        Some("GIT_GLOB_PATHSPECS"),
        Some("GIT_NOGLOB_PATHSPECS"),
        Some("GIT_ICASE_PATHSPECS"),
    ] {
        let s = stage();
        let odd = ".yidam/catalog/local-registr[y].md";
        let text = s.entry_text();
        std::fs::write(
            s.root().join(odd),
            text.replacen("name: local-registry", "name: local-registr[y]", 1),
        )
        .unwrap();
        git(s.root(), &["add", "-A"]);
        git(s.root(), &["commit", "-qm", "catalog: a second name"]);
        std::fs::write(s.entry(), format!("{text}\nBy hand.\n")).unwrap();

        let env: Vec<(&str, &str)> = var.iter().map(|v| (*v, "1")).collect();
        s.run_env(
            &["catalog", "fetch", "local-registr[y]", "--location", "0"],
            &env,
        )
        .ok();
        let committed = git(s.root(), &["show", "--name-only", "--format=", "HEAD"]);
        assert_eq!(committed, odd, "{var:?}");
        let left = git(s.root(), &["status", "--porcelain"]);
        assert_eq!(left, "M .yidam/catalog/local-registry.md", "{var:?}");
    }
}

/// The commit a run writes must be one the vocabulary calls operational — RFC-0026's
/// invariant, checked against the parity function on the commit that actually landed.
#[test]
fn the_commit_a_run_authors_is_operational() {
    let s = stage();
    s.run(&["catalog", "fetch", "local-registry", "--location", "0"])
        .ok();
    let subject = s.head_subject();
    assert_eq!(
        yidam_core::git::classify_commit("", &subject).kind,
        yidam_core::git::CommitKind::Operational,
        "{subject}"
    );

    // And nothing it wrote is on a proposal branch, because it had no epistemic commit to
    // put there. Stated as an assertion so that a future change producing one goes red here.
    let branches = git(
        s.root(),
        &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
    );
    assert_eq!(branches, "main", "a fetch creates no branch");
}

/// What makes the command safe to put on a clock. The second run finds the same bytes, so
/// there is nothing to record and no commit to write.
#[test]
fn fetching_again_with_nothing_changed_writes_no_second_commit() {
    let s = stage();
    s.run(&["catalog", "fetch", "local-registry", "--location", "0"])
        .ok();
    let after_first = s.commit_count();
    let text_after_first = s.entry_text();

    let out = s
        .run(&["catalog", "fetch", "local-registry", "--location", "0"])
        .ok();
    assert_eq!(s.commit_count(), after_first, "no second commit");
    assert_eq!(s.entry_text(), text_after_first, "the entry is untouched");
    assert!(
        out.contains("already held") || out.contains("nothing new to record"),
        "the run says why it did nothing:\n{out}"
    );
}

/// A source that changed produces a second record beside the first rather than replacing it —
/// overwriting would delete the provenance of any claim resting on the older bytes.
#[test]
fn a_changed_source_appends_a_second_record() {
    let s = stage();
    s.run(&["catalog", "fetch", "local-registry", "--location", "0"])
        .ok();
    let first = registry_digest();

    std::fs::write(
        s.root().join("sources/registry-2026.csv"),
        "asset_id,placed_year,static_psi\nVC-0001,1974,62\nVC-0005,2026,70\n",
    )
    .unwrap();
    git(s.root(), &["add", "-A"]);
    git(s.root(), &["commit", "-q", "-m", "extract: a new edition"]);

    s.run(&["catalog", "fetch", "local-registry", "--location", "0"])
        .ok();
    let text = s.entry_text();
    assert!(text.contains(&first), "the first digest survives:\n{text}");
    assert_eq!(
        text.matches("sha256: ").count(),
        2,
        "two records, not one replaced:\n{text}"
    );
}

/// #1200, end to end. A re-fetch that records a new version names the node that read the
/// old one — in the report and in the commit it makes — and `due` holds that node until a
/// commit touches it. The first fetch has nothing to supersede and names nobody.
#[test]
fn a_new_version_names_the_nodes_that_read_the_old_one() {
    const NODE: &str = ".yidam/corpus/record/hydrant-count.yml";
    let s = stage();
    let first = s
        .run(&["catalog", "fetch", "local-registry", "--location", "0"])
        .ok();
    assert!(
        !first.contains(NODE),
        "a first fetch supersedes nothing:\n{first}"
    );
    assert!(!s.head_body().contains(NODE), "{}", s.head_body());

    std::fs::write(
        s.root().join("sources/registry-2026.csv"),
        "asset_id,placed_year,static_psi\nVC-0001,1974,62\nVC-0005,2026,70\n",
    )
    .unwrap();
    git(s.root(), &["add", "-A"]);
    git(s.root(), &["commit", "-q", "-m", "extract: a new edition"]);

    let second = s
        .run(&["catalog", "fetch", "local-registry", "--location", "0"])
        .ok();
    assert!(second.contains("a new version"), "{second}");
    assert!(
        second.contains(NODE),
        "the report names the citing node:\n{second}"
    );
    let body = s.head_body();
    assert!(body.contains(NODE), "the commit names it too:\n{body}");

    // And `due` carries it from here, once the corpus has said how long a re-read may wait.
    let config = s.root().join(".yidam/config.toml");
    let mut toml = std::fs::read_to_string(&config).unwrap();
    toml.push_str("\n[due]\nsuperseded_after = 0\n");
    std::fs::write(&config, toml).unwrap();
    git(s.root(), &["add", "-A"]);
    git(
        s.root(),
        &["commit", "-q", "-m", "config: a re-read may not wait"],
    );
    let due = s.run(&["due"]).ok();
    assert!(due.contains(NODE), "due holds the node:\n{due}");

    // A commit to the node discharges it.
    let node = s.root().join(NODE);
    let mut text = std::fs::read_to_string(&node).unwrap();
    text.push_str("properties_note: re-read against the new edition\n");
    std::fs::write(&node, text).unwrap();
    git(s.root(), &["add", "-A"]);
    git(
        s.root(),
        &["commit", "-q", "-m", "revise: hydrant count, re-read"],
    );
    let due = s.run(&["due"]).ok();
    assert!(!due.contains(NODE), "the commit discharged it:\n{due}");
}

/// #1074, end to end. An operator cleared this source for redistribution; the next edition
/// arrives carrying that decision rather than a blank where `vault push` reads a refusal.
///
/// Through the real command against a real repository, because the unit tests exercise
/// `artifact_for` and the defect was in what the *fetch loop* handed it: nothing read the
/// entry's existing records at all.
#[test]
fn a_re_fetch_carries_the_licence_the_entry_already_recorded() {
    let s = stage();
    s.run(&["catalog", "fetch", "local-registry", "--location", "0"])
        .ok();
    let first = registry_digest();
    s.decide("redistributable: true");

    std::fs::write(
        s.root().join("sources/registry-2026.csv"),
        "asset_id,placed_year,static_psi\nVC-0001,1974,62\nVC-0005,2026,70\n",
    )
    .unwrap();
    git(s.root(), &["add", "-A"]);
    git(s.root(), &["commit", "-q", "-m", "extract: a new edition"]);

    s.run(&["catalog", "fetch", "local-registry", "--location", "0"])
        .ok();
    let text = s.entry_text();
    assert_eq!(
        text.matches("redistributable: true").count(),
        2,
        "the new record carries the licence the old one stated:\n{text}"
    );
    assert!(
        s.head_body().contains(&format!(
            "carried forward from sha256:{first}: redistributable: true"
        )),
        "the commit says the licence was continued and not established:\n{}",
        s.head_body()
    );
}

/// The other half, and the one that loses bytes rather than time. `vault: none` is bytes an
/// operator chose to keep in the local cache — RFC-0023 calls it *"the local cache and nowhere
/// else, by decision — for which the cache is the only copy there will ever be."* A hold-back
/// that lapsed at the next edition would route the new bytes to a store the operator held the
/// previous ones back from.
#[test]
fn a_re_fetch_carries_a_local_only_hold_back() {
    let s = stage();
    s.run(&["catalog", "fetch", "local-registry", "--location", "0"])
        .ok();
    s.decide("vault: none");

    std::fs::write(
        s.root().join("sources/registry-2026.csv"),
        "asset_id,placed_year,static_psi\nVC-0009,2019,58\n",
    )
    .unwrap();
    git(s.root(), &["add", "-A"]);
    git(s.root(), &["commit", "-q", "-m", "extract: a new edition"]);

    s.run(&["catalog", "fetch", "local-registry", "--location", "0"])
        .ok();
    let text = s.entry_text();
    assert_eq!(
        text.matches("vault: none").count(),
        2,
        "the hold-back survives the edition:\n{text}"
    );
}

/// A first capture is still silent, and the record shows it. This is the assertion the carry
/// must not cost: a fetch of a source nobody has ruled on says nothing about its licence.
///
/// Read off the `artifacts:` block rather than the whole file. The entry is a document whose
/// prose is the substance, and a page that came to discuss its own licensing would make a
/// whole-file `contains` fail over a sentence.
#[test]
fn a_first_capture_records_neither_field() {
    let s = stage();
    s.run(&["catalog", "fetch", "local-registry", "--location", "0"])
        .ok();
    let text = s.entry_text();
    let at = text.find("artifacts:").expect("a record was written");
    let records = &text[at..text[at..].find("\n---").unwrap() + at];
    assert!(!records.contains("redistributable"), "{records}");
    assert!(!records.contains("vault:"), "{records}");
    assert!(
        !s.head_body().contains("carried forward"),
        "{}",
        s.head_body()
    );
}

// ── what it refuses ───────────────────────────────────────────────────────────

/// The case the whole issue is named after: `url_template` is validated by the linter and
/// followed by nothing. It is followable now — but only once its slots are bound, and the
/// refusal has to say which.
#[test]
fn an_unbound_template_is_refused_by_name() {
    let s = stage();
    let out = s
        .run(&["catalog", "fetch", "local-registry", "--location", "1"])
        .ok();
    assert!(
        out.contains("--bind year="),
        "the refusal repairs itself:\n{out}"
    );
    assert_eq!(s.commit_count(), 1, "nothing was written");
}

/// A physical address is a real way to hold a source, not a failure. Asked for by index it is
/// explained; sitting beside a followable location it is passed over in silence.
#[test]
fn an_address_is_explained_when_named_and_silent_when_not() {
    let s = stage();
    let named = s
        .run(&["catalog", "fetch", "local-registry", "--location", "2"])
        .ok();
    assert!(named.contains("place rather than an endpoint"), "{named}");

    let all = s
        .run(&["catalog", "fetch", "local-registry", "--dry-run"])
        .ok();
    assert!(
        !all.contains("Court Street"),
        "an address beside a followable location is not reported:\n{all}"
    );
}

/// `--dry-run` resolves every address and writes nothing — no bytes, no record, no commit.
#[test]
fn a_dry_run_writes_nothing() {
    let s = stage();
    let before = s.entry_text();
    let out = s
        .run(&["catalog", "fetch", "local-registry", "--dry-run"])
        .ok();
    assert!(out.contains("would fetch"), "{out}");
    assert_eq!(s.entry_text(), before);
    assert_eq!(s.commit_count(), 1);
    assert!(!s.cache().join("sha256").exists(), "nothing was cached");
}

/// An entry edited and not committed is refused *before* anything moves, so the message names
/// a person's work rather than the edit this command was about to make.
#[test]
fn an_uncommitted_entry_is_refused() {
    let s = stage();
    let text = s.entry_text();
    std::fs::write(s.entry(), text.replace("obtained: true", "obtained: false")).unwrap();

    let run = s.run(&["catalog", "fetch", "local-registry", "--location", "0"]);
    assert!(!run.ok, "should refuse: {}", run.stdout);
    assert!(run.stderr.contains("uncommitted changes"), "{}", run.stderr);
    assert!(!s.cache().join("sha256").exists(), "nothing was fetched");
}

#[test]
fn an_unknown_entry_says_where_to_look() {
    let s = stage();
    let run = s.run(&["catalog", "fetch", "no-such-source"]);
    assert!(!run.ok);
    assert!(run.stderr.contains("catalog audit"), "{}", run.stderr);
}

// ── the migration that replaced reconcile ─────────────────────────────────────

/// Give the staged entry a `used-by:` list, as an unmigrated repository's would, and commit it.
///
/// Wrong in both directions: it claims `withdrawn-survey.yml`, which no longer exists, and
/// omits `hydrant-count.yml`, which cites the entry. Only the first is a claim the migration
/// records — the citation is the record, so an omission loses nothing.
fn declare_used_by(s: &Staged) {
    let text = s.entry_text();
    let at = text.find("\n---\n").expect("a closing fence") + 1;
    let mut out = text.clone();
    out.insert_str(at, "used-by:\n  - ../corpus/record/withdrawn-survey.yml\n");
    std::fs::write(s.entry(), out).unwrap();
    git(s.root(), &["add", "-A"]);
    git(
        s.root(),
        &["commit", "-q", "-m", "catalog: an unmigrated list"],
    );
}

/// The migration's dry run names the list and the stale claim, and writes nothing.
#[test]
fn a_used_by_migration_dry_run_writes_nothing() {
    let s = stage();
    declare_used_by(&s);
    let before = (s.commit_count(), s.entry_text());
    let out = s.run(&["migrate", "--dry-run", "used-by"]).ok();
    assert!(out.contains("local-registry.md"), "{out}");
    assert!(out.contains("withdrawn-survey.yml"), "{out}");
    assert_eq!((s.commit_count(), s.entry_text()), before);
}

/// The migration deletes the list and nothing else, writes the stale claim into its record,
/// and names the `migrate:` subject to commit under — it commits nothing itself, as no
/// `migrate` operation does. `catalog-used-by-declared` is left with nothing to report, and a
/// second run has nothing to do.
#[test]
fn a_used_by_migration_deletes_the_list_and_records_what_it_claimed() {
    let s = stage();
    let pristine = s.entry_text();
    declare_used_by(&s);
    let lint = |s: &Staged| -> usize {
        let v: serde_json::Value =
            serde_json::from_str(&s.run(&["lint", "--format", "json"]).stdout).unwrap();
        v["checks"]
            .as_array()
            .map(|cs| {
                cs.iter()
                    .filter(|c| c["id"] == "catalog-used-by-declared")
                    .map(|c| c["violations"].as_array().map_or(0, Vec::len))
                    .sum()
            })
            .unwrap_or(0)
    };
    assert_eq!(
        lint(&s),
        1,
        "the declared list is reported before the migration"
    );

    let before = s.commit_count();
    let out = s.run(&["migrate", "used-by"]).ok();
    assert_eq!(
        s.entry_text(),
        pristine,
        "only the list's lines are deleted"
    );
    assert_eq!(
        s.commit_count(),
        before,
        "the author commits, not the migration"
    );
    assert!(out.contains("commit: migrate:"), "{out}");

    let record = out
        .lines()
        .find_map(|l| l.strip_prefix("record: "))
        .unwrap_or_else(|| panic!("a migration record:\n{out}"));
    let text = std::fs::read_to_string(s.root().join(record)).unwrap();
    assert!(text.contains("claimed_not_citing"), "{text}");
    assert!(text.contains("withdrawn-survey.yml"), "{text}");
    assert!(
        !text.contains("hydrant-count"),
        "an omission is not recorded:\n{text}"
    );

    assert_eq!(lint(&s), 0, "nothing declares a list afterwards");
    let again = s.run(&["migrate", "used-by"]).ok();
    assert!(again.contains("Nothing to migrate"), "{again}");
}

// ── identifiers, through a source pack (RFC-0048 §5) ──────────────────────────

/// Answer each of `answers` on a loopback port in turn, and hand back what each request said.
///
/// The listener closes once it has answered them all, so a client that retried would get a
/// refused connection and fail, which the test sees.
fn serve(answers: Vec<String>) -> (u16, std::thread::JoinHandle<Vec<String>>) {
    serve_bytes(answers.into_iter().map(String::into_bytes).collect())
}

/// [`serve`], for answers whose body is not text: a compressed one.
pub(crate) fn serve_bytes(answers: Vec<Vec<u8>>) -> (u16, std::thread::JoinHandle<Vec<String>>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let mut seen = Vec::new();
        for answer in answers {
            let (mut sock, _) = listener.accept().unwrap();
            let mut got = Vec::new();
            let mut buf = [0u8; 4096];
            while !String::from_utf8_lossy(&got).contains("\r\n\r\n") {
                let n = sock.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                got.extend_from_slice(&buf[..n]);
            }
            sock.write_all(&answer).unwrap();
            seen.push(String::from_utf8_lossy(&got).to_string());
        }
        seen
    });
    (port, handle)
}

const PAPER: &str = "\
---
name: loopback-paper
description: A record a source pack resolves, served from loopback.
type: dataset
location:
  - kind: identifier
    value: lb:rec-1
    description: The record, by its identifier.
---

# A record resolved through a pack
";

/// Stage the fixture plus an authored pack declaring `lb:` against `port`, and an entry that
/// cites `lb:rec-1`.
fn stage_pack(port: u16, transport: &str) -> Staged {
    let s = stage();
    let pack = s.root().join(".yidam/sources/loopback");
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::write(
        pack.join("pack.toml"),
        format!(
            "[pack]\nname = \"loopback\"\nversion = \"0.1.0\"\n\n\
             [scheme.lb]\npattern = '^rec-\\d+$'\ntype = \"dataset\"\n\
             resolve = {{ template = \"http://127.0.0.1:{port}/records/{{id}}.csv\" }}\n\n\
             [transport]\n{transport}\n"
        ),
    )
    .unwrap();
    std::fs::write(s.root().join(".yidam/catalog/loopback-paper.md"), PAPER).unwrap();
    git(s.root(), &["add", "-A"]);
    git(
        s.root(),
        &["commit", "-q", "-m", "scaffold: a loopback pack"],
    );
    s
}

fn ok(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/csv\r\ncontent-length: {}\r\n\
         connection: close\r\n\r\n{body}",
        body.len()
    )
}

/// [`stage_pack`], with the host taken from the identifier and the entry citing `local`.
fn stage_bound(local: &str, auth: &str) -> Staged {
    let s = stage();
    let pack = s.root().join(".yidam/sources/loopback");
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::write(
        pack.join("pack.toml"),
        format!(
            "[pack]\nname = \"loopback\"\nversion = \"0.1.0\"\n\n\
             [scheme.lb]\npattern = '^(?P<host>\\S+)/(?P<rec>rec-\\d+)$'\ntype = \"dataset\"\n\
             resolve = {{ template = \"http://{{host}}/records/{{rec}}.csv\" }}\n\n\
             [transport]\nauth = [{auth}]\n"
        ),
    )
    .unwrap();
    std::fs::write(
        s.root().join(".yidam/catalog/loopback-paper.md"),
        PAPER.replace("lb:rec-1", &format!("lb:{local}")),
    )
    .unwrap();
    git(s.root(), &["add", "-A"]);
    git(s.root(), &["commit", "-q", "-m", "scaffold: a bound pack"]);
    s
}

const FETCH_BOUND: &[&str] = &["catalog", "fetch", "loopback-paper", "--format", "json"];

/// A loopback port, and whether anything connected to it. It never blocks, so a request that
/// is refused does not leave a test waiting.
struct Unasked(std::net::TcpListener);

impl Unasked {
    fn new() -> (u16, Self) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        (l.local_addr().unwrap().port(), Self(l))
    }

    fn assert(self) {
        let asked = self.0.accept().map(|_| ());
        assert_eq!(
            asked.unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock,
            "the host was asked"
        );
    }
}

/// Over the wire: a host the identifier names is not asked where the pack's credential is for
/// another, and the run fails naming both (#2901). The second spelling reads as `good.example`
/// to anyone who does not end a host at a backslash, and would be sent to loopback.
#[test]
fn a_host_no_scoped_credential_names_is_refused_and_not_asked() {
    for form in ["header = \"X-Api-Key\"", "query = \"key\""] {
        for after in ["", "\\@good.example"] {
            let (port, unasked) = Unasked::new();
            let s = stage_bound(
                &format!("127.0.0.1:{port}{after}/rec-1"),
                &format!("{{ env = \"LB_TOKEN\", {form}, host = \"good.example\" }}"),
            );
            let before = s.commit_count();
            // The credential's variable is not what the refusal turns on.
            for env in [&[("LB_TOKEN", "s3cret")][..], &[]] {
                let out = s.run_env(FETCH_BOUND, env);
                assert_eq!(out.code, Some(1), "{}\n{}", out.stdout, out.stderr);
                let v: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
                let why = v["fetched"][0]["skipped"][0]["why"].as_str().unwrap();
                assert!(
                    why.contains("`127.0.0.1`") && why.contains("`good.example`"),
                    "{why}"
                );
                assert!(!format!("{}{}", out.stdout, out.stderr).contains("s3cret"));
            }
            unasked.assert();
            assert_eq!(s.commit_count(), before, "nothing is recorded");
        }
        // The control: the same pack hands it to the host it is for.
        let (port, server) = serve(vec![ok("id,n\n1,2\n")]);
        let s = stage_bound(
            &format!("127.0.0.1:{port}/rec-1"),
            &format!("{{ env = \"LB_TOKEN\", {form}, host = \"127.0.0.1\" }}"),
        );
        s.run_env(FETCH_BOUND, &[("LB_TOKEN", "s3cret")]).ok();
        assert!(server.join().unwrap().remove(0).contains("s3cret"));
    }
}

/// A pack that declares no credential asks the host its identifier names, as it always did.
#[test]
fn a_bound_host_is_asked_for_a_pack_with_no_credential() {
    let (port, server) = serve(vec![ok("id,n\n1,2\n")]);
    let s = stage_bound(&format!("127.0.0.1:{port}/rec-1"), "");
    let before = s.commit_count();
    s.run(FETCH_BOUND).ok();
    assert!(server
        .join()
        .unwrap()
        .remove(0)
        .contains("/records/rec-1.csv"));
    assert_eq!(s.commit_count(), before + 1);
}

/// With no `host` on the credential, the host the identifier names is not asked at all.
#[test]
fn a_bound_host_is_not_asked_for_a_pack_that_scopes_nothing() {
    let (port, unasked) = Unasked::new();
    let s = stage_bound(
        &format!("127.0.0.1:{port}/rec-1"),
        "{ env = \"LB_TOKEN\", header = \"X-Api-Key\" }",
    );
    let before = s.commit_count();
    s.run_env(FETCH_BOUND, &[("LB_TOKEN", "s3cret")]);
    unasked.assert();
    assert_eq!(s.commit_count(), before, "nothing is recorded");
}

/// The identifier resolves through the authored pack, the request names the contact and sends
/// the pack's credential, and the record and the `refresh:` commit follow as for any location.
#[test]
fn an_identifier_is_fetched_through_its_pack_as_its_transport_says() {
    let (port, server) = serve(vec![ok("id,n\n1,2\n")]);
    let s = stage_pack(
        port,
        "contact = \"required\"\nauth = [{ env = \"LB_TOKEN\", header = \"X-Api-Key\" }]",
    );
    let before = s.commit_count();
    let out = s
        .run_env(
            &["catalog", "fetch", "loopback-paper", "--format", "json"],
            &[("YIDAM_CONTACT", "ops@example.org"), ("LB_TOKEN", "s3cret")],
        )
        .ok();

    let seen = server.join().unwrap().remove(0).to_ascii_lowercase();
    assert!(seen.starts_with("get /records/rec-1.csv "), "{seen}");
    assert!(seen.contains("(+ops@example.org)"), "{seen}");
    assert!(seen.contains("x-api-key: s3cret"), "{seen}");

    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    let row = &report["fetched"][0]["obtained"][0];
    assert_eq!(row["pack"], "loopback@0.1.0", "{out}");
    assert_eq!(row["declared"], "lb:rec-1");
    assert!(
        !out.contains("s3cret"),
        "the credential is never reported:\n{out}"
    );

    assert_eq!(s.commit_count(), before + 1);
    assert!(s.head_subject().starts_with("refresh: loopback-paper"));
    assert!(!s.head_body().contains("s3cret"));
    let entry = std::fs::read_to_string(s.root().join(".yidam/catalog/loopback-paper.md")).unwrap();
    assert!(entry.contains("from: 0"), "{entry}");
}

/// The request permits gzip, and a compressed answer is held as the bytes the publisher
/// served, decoded: the digest and the cached file are of the CSV, not of its transfer encoding.
/// eCFR refuses a request that does not permit compression (#1603).
#[test]
fn a_compressed_answer_is_held_as_its_decoded_bytes() {
    use sha2::Digest as _;
    use std::io::Write as _;
    let body = b"id,n\n1,2\n";
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(body).unwrap();
    let gz = gz.finish().unwrap();
    let mut answer = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/csv\r\ncontent-encoding: gzip\r\n\
         content-length: {}\r\nconnection: close\r\n\r\n",
        gz.len()
    )
    .into_bytes();
    answer.extend_from_slice(&gz);
    let (port, server) = serve_bytes(vec![answer]);
    let s = stage_pack(port, "");
    let out = s
        .run(&["catalog", "fetch", "loopback-paper", "--format", "json"])
        .ok();

    let seen = server.join().unwrap().remove(0).to_ascii_lowercase();
    let accepts = seen
        .lines()
        .find(|l| l.starts_with("accept-encoding:"))
        .unwrap_or_else(|| panic!("no accept-encoding:\n{seen}"));
    assert!(accepts.contains("gzip"), "{seen}");

    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    let sha = report["fetched"][0]["obtained"][0]["sha256"]
        .as_str()
        .unwrap_or_else(|| panic!("{out}"));
    assert_eq!(sha, hex::encode(sha2::Sha256::digest(body)), "{out}");
    let held = std::fs::read(s.cache().join("sha256").join(&sha[..2]).join(sha)).unwrap();
    assert_eq!(held, body);
}

/// A 403 is recorded on the entry and not retried: the listener answers once and closes, so a
/// second request would fail the run with a connection error rather than a refusal.
#[test]
fn a_refusal_is_a_finding_on_the_entry_and_not_retried() {
    let (port, server) = serve(vec![
        "HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".into(),
    ]);
    let s = stage_pack(port, "");
    let before = s.commit_count();
    let run = s.run_env(
        &["catalog", "fetch", "loopback-paper", "--format", "json"],
        &[],
    );
    assert!(!run.ok, "a refusal fails the run:\n{}", run.stdout);
    assert_eq!(server.join().unwrap().len(), 1);

    let report: serde_json::Value = serde_json::from_str(&run.stdout).unwrap();
    let refused = &report["fetched"][0]["refused"][0];
    assert_eq!(refused["status"], 403, "{}", run.stdout);
    assert_eq!(refused["location"], 0);
    assert_eq!(s.commit_count(), before, "nothing was recorded");
}

/// `contact = "required"` and no `YIDAM_CONTACT`: refused before any request. No listener is
/// started, so a request would fail with a connection error rather than this message.
#[test]
fn a_pack_requiring_a_contact_is_refused_without_one() {
    let s = stage_pack(9, "contact = \"required\"");
    let out = s.run(&["catalog", "fetch", "loopback-paper"]).ok();
    assert!(out.contains("requires a contact"), "{out}");
    assert!(out.contains("YIDAM_CONTACT"), "{out}");
}

/// `--archive` writes `wayback:` locations, so it needs a pack that declares the scheme.
#[test]
fn archive_without_a_wayback_pack_is_refused_before_anything_is_asked() {
    let s = stage_pack(9, "");
    let run = s.run(&["catalog", "fetch", "loopback-paper", "--archive"]);
    assert!(!run.ok);
    assert!(run.stderr.contains("`wayback` scheme"), "{}", run.stderr);
}

/// [`stage_pack`] plus a second authored pack declaring the `wayback` scheme, so `--archive`
/// is not refused.
fn stage_wayback() -> Staged {
    let s = stage_pack(9, "");
    let pack = s.root().join(".yidam/sources/archive");
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::write(
        pack.join("pack.toml"),
        "[pack]\nname = \"archive\"\nversion = \"0.1.0\"\n\n\
         [scheme.wayback]\npattern = '^(?P<pin>\\d{14})/(?P<url>https?://\\S+)$'\n\
         type = \"document\"\n\
         resolve = { template = \"https://web.archive.org/web/{pin}id_/{url}\" }\n",
    )
    .unwrap();
    git(s.root(), &["add", "-A"]);
    git(
        s.root(),
        &["commit", "-q", "-m", "scaffold: a wayback pack"],
    );
    s
}

/// `--archive` with a `wayback` pack enabled and nothing whose pack archives: the run goes on,
/// and stderr says the lookup had nothing to ask about, naming the opt-in for url locations
/// (#1366). `--dry-run` makes no request, so no listener is started.
#[test]
fn archive_says_on_stderr_when_it_finds_nothing_to_look_up() {
    let s = stage_wayback();
    let run = s.run(&[
        "catalog",
        "fetch",
        "loopback-paper",
        "--archive",
        "--dry-run",
    ]);
    assert!(run.ok, "{}", run.stderr);
    assert!(
        run.stderr
            .contains("--archive: 0 of 1 location(s) are identifiers whose pack archives\n"),
        "{}",
        run.stderr
    );
}

const PAGE: &str = "\
---
name: county-page
description: A county office's page, which no source pack declares.
type: document
location:
  - kind: url
    value: http://127.0.0.1:9/office.html
    description: The page.
---

# A plain page
";

/// A bare `--archive` passes over a url location and names the opt-in; `--archive=url` looks
/// it up, so there is no note. `require_equals` keeps a bare `--archive` before the entry from
/// taking the entry as its value (#1366).
#[test]
fn archive_url_opts_url_locations_in() {
    let s = stage_wayback();
    std::fs::write(s.root().join(".yidam/catalog/county-page.md"), PAGE).unwrap();
    git(s.root(), &["add", "-A"]);
    git(s.root(), &["commit", "-q", "-m", "scaffold: a url entry"]);

    let bare = s.run(&["catalog", "fetch", "--archive", "county-page", "--dry-run"]);
    assert!(bare.ok, "{}", bare.stderr);
    assert!(
        bare.stderr
            .contains("1 url location(s) are looked up only with --archive=url"),
        "{}",
        bare.stderr
    );

    let url = s.run(&[
        "catalog",
        "fetch",
        "--archive=url",
        "county-page",
        "--dry-run",
    ]);
    assert!(url.ok, "{}", url.stderr);
    assert!(!url.stderr.contains("--archive"), "{}", url.stderr);

    let other = s.run(&[
        "catalog",
        "fetch",
        "--archive=all",
        "county-page",
        "--dry-run",
    ]);
    assert!(!other.ok);
}

// ── a listing, read once and pinned (#1342) ───────────────────────────────────

/// Stage an authored pack whose `lb:` scheme reads its file names off a listing at `port`,
/// and an entry citing `value`.
fn stage_listing(port: u16, value: &str) -> Staged {
    let s = stage();
    let pack = s.root().join(".yidam/sources/loopback");
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::write(pack.join("entry.md"), "").unwrap();
    std::fs::write(
        pack.join("pack.toml"),
        format!(
            "[pack]\nname = \"loopback\"\nversion = \"0.1.0\"\n\n\
             [scheme.lb]\npattern = '^[a-z]+$'\ntype = \"dataset\"\n\
             resolve = {{ listing = \"http://127.0.0.1:{port}/files/\", \
             match = '^{{id}}-\\d{{8}}\\.csv$', pick = \"latest\" }}\n"
        ),
    )
    .unwrap();
    std::fs::write(
        s.root().join(".yidam/catalog/loopback-paper.md"),
        PAPER.replace("lb:rec-1", value),
    )
    .unwrap();
    git(s.root(), &["add", "-A"]);
    git(
        s.root(),
        &["commit", "-q", "-m", "scaffold: a listing pack"],
    );
    s
}

/// A fetch follows the pin to the file it names, and never asks the listing: the server answers
/// once, so a request for the listing first would take the answer meant for the file.
#[test]
fn a_pinned_identifier_is_fetched_from_the_file_it_pins() {
    let (port, server) = serve(vec![ok("id,n\n1,2\n")]);
    let s = stage_listing(port, "lb:rec@rec-20260901.csv");
    let out = s
        .run(&["catalog", "fetch", "loopback-paper", "--format", "json"])
        .ok();
    let seen = server.join().unwrap().remove(0).to_ascii_lowercase();
    assert!(seen.starts_with("get /files/rec-20260901.csv "), "{seen}");
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        report["fetched"][0]["obtained"][0]["declared"], "lb:rec@rec-20260901.csv",
        "{out}"
    );
}

/// An unpinned identifier names whichever file the listing shows today, so a fetch skips it,
/// as it skips every refused identifier, and says how to pin it. No listener is started: a
/// request would fail the run as a connection error.
#[test]
fn an_unpinned_identifier_is_skipped_with_how_to_pin_it() {
    let s = stage_listing(9, "lb:rec");
    let before = s.commit_count();
    let out = s.run(&["catalog", "fetch", "loopback-paper"]).ok();
    assert!(out.contains("location 0 skipped"), "{out}");
    assert!(out.contains("source add --dry-run lb:rec"), "{out}");
    let args = ["catalog", "fetch", "loopback-paper", "--format", "json"];
    let report = serde_json::from_str(&s.run(&args).ok()).unwrap();
    common::assert_field_printed("catalog fetch", "fetched[].skipped", [&report], &[]);
    assert_eq!(s.commit_count(), before, "nothing was recorded");
}

/// `source add` reads the listing over the network and writes the newest matching name as
/// the pin. The listing's link to another host is never a candidate, however new it is.
#[test]
fn source_add_reads_the_listing_and_writes_the_pin() {
    let listing = "<a href=\"../\">up</a>\n\
                   <a href=\"rec-20260901.csv\">x</a> <a href=\"rec-20261001.csv\">y</a>\n\
                   <a href=\"other-20261101.csv\">z</a>\n\
                   <a href=\"https://mirror.example/files/rec-20991231.csv\">m</a>\n";
    let (port, server) = serve(vec![format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-length: {}\r\n\
         connection: close\r\n\r\n{listing}",
        listing.len()
    )]);
    let s = stage_listing(port, "lb:other@other-20261101.csv");
    let out = s.run(&["source", "add", "lb:rec", "--format", "json"]).ok();
    let seen = server.join().unwrap().remove(0).to_ascii_lowercase();
    assert!(seen.starts_with("get /files/ "), "{seen}");
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    let located = &report["drafts"][0]["locations"][0];
    assert_eq!(located["identifier"], "lb:rec@rec-20261001.csv", "{out}");
    assert_eq!(
        located["url"],
        format!("http://127.0.0.1:{port}/files/rec-20261001.csv")
    );
    let path = report["drafts"][0]["path"].as_str().unwrap();
    let entry = std::fs::read_to_string(s.root().join(path)).unwrap();
    assert!(entry.contains("value: lb:rec@rec-20261001.csv"), "{entry}");
    assert!(entry.contains("pinned to the file"), "{entry}");

    // The same source, re-read, is the entry already written, whatever file it pins.
    let again = s.run(&["source", "add", "lb:rec@rec-20260901.csv"]);
    assert!(!again.ok);
    assert!(
        again.stderr.contains("already catalogued"),
        "{}",
        again.stderr
    );
    common::assert_prints("source add", [&report], &["drafts[].answered = network"]);
}

// ── a paged service, read to its end (#1341) ──────────────────────────────────

/// Stage an authored pack whose `lb:` scheme is an ArcGIS-style query at `port`, paged as
/// `paginate` says when it says, and an entry citing `lb:rec-1`.
fn stage_paged(port: u16, paginate: Option<&str>) -> Staged {
    let s = stage();
    let pack = s.root().join(".yidam/sources/loopback");
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::write(
        pack.join("pack.toml"),
        format!(
            "[pack]\nname = \"loopback\"\nversion = \"0.1.0\"\n\n\
             [scheme.lb]\npattern = '^rec-\\d+$'\ntype = \"dataset\"\n\
             resolve = {{ template = \"http://127.0.0.1:{port}/{{id}}/query?where=1%3D1&f=json\", \
             media = \"application/json\" }}\n{}",
            paginate
                .map(|p| format!("paginate = {p}\n"))
                .unwrap_or_default()
        ),
    )
    .unwrap();
    std::fs::write(s.root().join(".yidam/catalog/loopback-paper.md"), PAPER).unwrap();
    git(s.root(), &["add", "-A"]);
    git(s.root(), &["commit", "-q", "-m", "scaffold: a paged pack"]);
    s
}

fn json_ok(body: &str) -> String {
    ok(body).replace("content-type: text/csv", "content-type: application/json")
}

const ARCGIS: &str =
    r#"{ offset = "resultOffset", items = "features/*", until = "!exceededTransferLimit" }"#;

/// The acceptance case: a service that answers in two pages is asked for both, at the offset
/// the first page's records reach, and the entry records one artifact holding every record.
#[test]
fn a_two_page_answer_is_recorded_as_one_artifact() {
    let (port, server) = serve(vec![
        json_ok(r#"{"features":[{"id":1},{"id":2}],"exceededTransferLimit":true}"#),
        json_ok(r#"{"features":[{"id":3}]}"#),
    ]);
    let s = stage_paged(port, Some(ARCGIS));
    let before = s.commit_count();
    let out = s
        .run(&["catalog", "fetch", "loopback-paper", "--format", "json"])
        .ok();

    let seen = server.join().unwrap();
    assert_eq!(seen.len(), 2);
    assert!(
        seen[0].starts_with("GET /rec-1/query?where=1%3D1&f=json&resultOffset=0 "),
        "{}",
        seen[0]
    );
    assert!(
        seen[1].starts_with("GET /rec-1/query?where=1%3D1&f=json&resultOffset=2 "),
        "{}",
        seen[1]
    );

    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    let row = &report["fetched"][0]["obtained"];
    assert_eq!(row.as_array().unwrap().len(), 1, "{out}");
    assert_eq!(row[0]["pages"], 2, "{out}");
    assert_eq!(
        row[0]["followed"],
        format!("http://127.0.0.1:{port}/rec-1/query?where=1%3D1&f=json")
    );

    let sha = row[0]["sha256"].as_str().unwrap();
    let held = std::fs::read(s.cache().join("sha256").join(&sha[..2]).join(sha)).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&held).unwrap();
    assert_eq!(
        doc,
        serde_json::json!({"features":[{"id":1},{"id":2},{"id":3}]}),
        "every record, and nothing saying the answer was cut short"
    );

    assert_eq!(s.commit_count(), before + 1);
    assert!(s.head_body().contains(", in 2 pages)"), "{}", s.head_body());
    let entry = std::fs::read_to_string(s.root().join(".yidam/catalog/loopback-paper.md")).unwrap();
    assert_eq!(entry.matches("sha256:").count(), 1, "{entry}");
    common::assert_prints(
        "catalog fetch",
        [&report],
        &[
            "fetched[].archived",
            "fetched[].commit",
            "fetched[].commit.sha",
            "fetched[].commit.subject",
            "fetched[].entry",
            "fetched[].obtained",
            "fetched[].skipped",
            "fetched[].superseded",
            "fetched[].refused",
            "fetched[].obtained[].bytes",
            "fetched[].obtained[].cached",
            "fetched[].obtained[].declared",
            "fetched[].obtained[].followed",
            "fetched[].obtained[].location",
            "fetched[].obtained[].media_type",
            "fetched[].obtained[].pack",
            "fetched[].obtained[].pages",
            "fetched[].obtained[].route",
            "fetched[].obtained[].sha256",
        ],
    );
}

/// A `source add --fetch` for each thing a fetch can do: a document in two pages, one its publisher
/// cut short, and one the pack will not ask for without a contact.
pub(crate) fn source_add_fetches() -> [serde_json::Value; 3] {
    let add = |s: &Staged| -> serde_json::Value {
        let args = ["source", "add", "lb:rec-2", "--fetch", "--format", "json"];
        serde_json::from_str(&s.run_env(&args, &[]).stdout).unwrap()
    };
    let cut = r#"{"features":[{"id":1}],"exceededTransferLimit":true}"#;
    let (port, server) = serve(vec![json_ok(cut), json_ok(r#"{"features":[{"id":2}]}"#)]);
    let paged = add(&stage_paged(port, Some(ARCGIS)));
    server.join().unwrap();
    let (port, server) = serve(vec![json_ok(cut)]);
    let refused = add(&stage_paged(port, None));
    server.join().unwrap();
    let skipped = add(&stage_pack(9, "contact = \"required\""));
    [paged, refused, skipped]
}

/// Without `paginate`, a page that says it was cut short is refused: a finding on the entry,
/// nothing recorded, and the run fails. The listener answers once, so the fetch did not page.
#[test]
fn a_truncated_page_is_refused_without_a_paginate_declaration() {
    let (port, server) = serve(vec![json_ok(
        r#"{"features":[{"id":1}],"exceededTransferLimit":true}"#,
    )]);
    let s = stage_paged(port, None);
    let before = s.commit_count();
    let run = s.run_env(
        &["catalog", "fetch", "loopback-paper", "--format", "json"],
        &[],
    );
    assert!(!run.ok, "a truncated page fails the run:\n{}", run.stdout);
    assert_eq!(server.join().unwrap().len(), 1);

    let report: serde_json::Value = serde_json::from_str(&run.stdout).unwrap();
    let refused = &report["fetched"][0]["refused"][0];
    assert_eq!(refused["status"], 200, "{}", run.stdout);
    let why = refused["why"].as_str().unwrap();
    assert!(why.contains("exceededTransferLimit"), "{why}");
    assert!(why.contains("declares no `paginate`"), "{why}");
    assert!(report["fetched"][0]["obtained"]
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(s.commit_count(), before, "nothing was recorded");
    common::assert_prints(
        "catalog fetch",
        [&report],
        &[
            "fetched[].refused[].declared",
            "fetched[].refused[].followed",
            "fetched[].refused[].location",
            "fetched[].refused[].status",
            "fetched[].refused[].why",
        ],
    );
}

// ── a service that pages by cursor (#2837) ────────────────────────────────────

/// `answer` with a `Link` header.
fn linked(answer: &str, link: &str) -> String {
    answer.replacen("\r\n", &format!("\r\nLink: {link}\r\n"), 1)
}

const BY_LINK: &str = r#"{ link = true, items = "data/*" }"#;
const BY_CURSOR: &str = r#"{ cursor = "after", next = "meta/next", items = "data/*" }"#;

/// Fetch `loopback-paper` from a listener that gives `answers`, and hand back the run, its
/// report and the requests. Every answer is asked for.
fn fetch_paged(
    paginate: Option<&str>,
    transport: &str,
    answers: Vec<String>,
) -> (Staged, bool, serde_json::Value, Vec<String>) {
    let (port, server) = serve(answers);
    let s = stage_paged(port, paginate);
    let pack = s.root().join(".yidam/sources/loopback/pack.toml");
    let mut text = std::fs::read_to_string(&pack).unwrap();
    text.push_str("\n[transport]\n");
    text.push_str(transport);
    std::fs::write(&pack, text).unwrap();
    git(s.root(), &["commit", "-qam", "scaffold: its transport"]);
    let run = s.run_env(
        &["catalog", "fetch", "loopback-paper", "--format", "json"],
        &[("LB_TOKEN", "s3cret-key")],
    );
    let seen = server.join().unwrap();
    assert!(!run.stdout.contains("s3cret"), "{}", run.stdout);
    let report = serde_json::from_str(&run.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}\n{}", run.stdout, run.stderr));
    (s, run.ok, report, seen)
}

/// The refusal's `why`, where the run failed, recorded nothing and committed nothing.
fn refused_whole((s, ok, report, _): &(Staged, bool, serde_json::Value, Vec<String>)) -> String {
    assert!(!ok, "{report}");
    let row = &report["fetched"][0];
    assert!(row["obtained"].as_array().unwrap().is_empty(), "{report}");
    assert!(row["commit"].is_null(), "{report}");
    let entry = std::fs::read_to_string(s.root().join(".yidam/catalog/loopback-paper.md")).unwrap();
    assert!(!entry.contains("sha256"), "{entry}");
    row["refused"][0]["why"].as_str().unwrap().to_string()
}

/// The records of the one artifact a run holds, after asserting it was made of two pages.
fn held_data(s: &Staged, report: &serde_json::Value) -> serde_json::Value {
    let row = &report["fetched"][0]["obtained"];
    assert_eq!(row.as_array().unwrap().len(), 1, "{report}");
    assert_eq!(row[0]["pages"], 2, "{report}");
    let sha = row[0]["sha256"].as_str().unwrap();
    let held = std::fs::read(s.cache().join("sha256").join(&sha[..2]).join(sha)).unwrap();
    serde_json::from_slice(&held).unwrap()
}

/// The issue's case: HTTP 200, a `Link` naming a next page, and nothing declaring how to ask
/// for it. A pack's scheme and a plain `url` are both refused.
#[test]
fn a_page_whose_link_names_a_next_is_refused_without_a_paginate_declaration() {
    let next = "</rec-1/query?after=q>; rel=\"next\", </rec-1/query>; rel=\"first\"";
    let page = linked(&json_ok(r#"{"data":[1]}"#), next);
    let got = fetch_paged(None, "", vec![page.clone()]);
    let why = refused_whole(&got);
    assert!(why.contains("`Link` header naming a next page"), "{why}");
    assert!(why.contains("declares no `paginate`"), "{why}");

    // One whose next page could not be followed is still one page of a longer answer.
    let away = linked(
        &json_ok(r#"{"data":[1]}"#),
        "<http://other.example/>; rel=next",
    );
    refused_whole(&fetch_paged(None, "", vec![away]));

    let (port, server) = serve(vec![page]);
    let s = stage();
    let entry = PAPER.replace("identifier", "url").replacen(
        "lb:rec-1",
        &format!("http://127.0.0.1:{port}/x"),
        1,
    );
    std::fs::write(s.root().join(".yidam/catalog/loopback-paper.md"), entry).unwrap();
    git(s.root(), &["add", "-A"]);
    git(s.root(), &["commit", "-qm", "scaffold: a url"]);
    let run = s.run(&["catalog", "fetch", "loopback-paper"]);
    server.join().unwrap();
    assert!(!run.ok, "{}", run.stdout);
    assert!(
        run.stdout.contains("`Link` header naming a next page"),
        "{}",
        run.stdout
    );
}

/// A site sends `rel="next"` on an HTML page for navigation, and a web archive sends
/// `rel="next memento"` on every capture. Neither says the answer was cut short.
#[test]
fn a_link_that_is_not_about_paging_the_answer_is_recorded_as_before() {
    let html = ok("<p>one</p>").replace("text/csv", "text/html; charset=utf-8");
    for answer in [
        linked(&html, "</two>; rel=\"next\""),
        linked(
            &ok("a,b\n"),
            "</web/2>; rel=\"next memento\"; datetime=\"Fri, 01 Jan 2021 00:00:00 GMT\"",
        ),
        linked(&ok("a,b\n"), "</r>; rel=\"last\""),
    ] {
        let (_, ok, report, _) = fetch_paged(None, "", vec![answer]);
        assert!(ok, "{report}");
        assert_eq!(
            report["fetched"][0]["obtained"].as_array().unwrap().len(),
            1
        );
    }
}

/// Two pages by `Link`, made one artifact. The credential goes with both, once each, though
/// the service echoes it in the link.
#[test]
fn a_two_page_answer_by_link_header_is_one_artifact() {
    let (s, ok, report, seen) = fetch_paged(
        Some(BY_LINK),
        r#"auth = [{ env = "LB_TOKEN", query = "key" }]"#,
        vec![
            linked(
                &json_ok(r#"{"data":[1,2],"total":3}"#),
                "</rec-1/query?key=s3cret-key&after=a%2Bb>; rel=\"next\"",
            ),
            linked(
                &json_ok(r#"{"data":[3],"total":3}"#),
                "</rec-1/query>; rel=\"first\"",
            ),
        ],
    );
    assert!(ok, "{report}");
    let want = "GET /rec-1/query?where=1%3D1&f=json&key=s3cret-key ";
    assert!(seen[0].starts_with(want), "{}", seen[0]);
    let want = "GET /rec-1/query?after=a%2Bb&key=s3cret-key ";
    assert!(seen[1].starts_with(want), "{}", seen[1]);
    assert_eq!(
        held_data(&s, &report),
        serde_json::json!({"data": [1, 2, 3], "total": 3})
    );
}

/// Two pages by a cursor the body holds. The first request is the address as declared, the
/// credential's header goes with both, and the artifact does not say there is more.
#[test]
fn a_two_page_answer_by_body_cursor_is_one_artifact() {
    let (s, ok, report, seen) = fetch_paged(
        Some(BY_CURSOR),
        r#"auth = [{ env = "LB_TOKEN", header = "X-Api-Key" }]"#,
        vec![
            json_ok(r#"{"data":[1,2],"meta":{"next":"a+b="}}"#),
            json_ok(r#"{"data":[3],"meta":{"next":null}}"#),
        ],
    );
    assert!(ok, "{report}");
    let want = "GET /rec-1/query?where=1%3D1&f=json ";
    assert!(seen[0].starts_with(want), "{}", seen[0]);
    let want = "GET /rec-1/query?where=1%3D1&f=json&after=a%2Bb%3D ";
    assert!(seen[1].starts_with(want), "{}", seen[1]);
    for r in &seen {
        let r = r.to_ascii_lowercase();
        assert!(r.contains("x-api-key: s3cret-key"), "{r}");
    }
    assert_eq!(
        held_data(&s, &report),
        serde_json::json!({"data": [1, 2, 3], "meta": {"next": null}})
    );
}

/// A next link on another host, or another port of this one, is not asked: the other listener
/// has nothing to accept, and the run says which address it would not follow.
#[test]
fn a_next_link_on_another_host_is_refused_and_never_asked() {
    let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    other.set_nonblocking(true).unwrap();
    let port = other.local_addr().unwrap().port();
    for host in ["localhost", "127.0.0.1"] {
        let page = linked(
            &json_ok(r#"{"data":[1]}"#),
            &format!("<http://{host}:{port}/r?p=2>; rel=\"next\""),
        );
        let got = fetch_paged(
            Some(BY_LINK),
            r#"auth = [{ env = "LB_TOKEN", header = "X-Api-Key" }]"#,
            vec![page],
        );
        let why = refused_whole(&got);
        assert!(why.contains(&format!("`http://{host}:{port}`")), "{why}");
        assert_eq!(
            other.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }
}

/// A cursor that comes round again would be asked for ever.
#[test]
fn a_cursor_that_repeats_is_refused_in_each_form() {
    let body = |id: u32| format!(r#"{{"data":[{id}],"meta":{{"next":"same"}}}}"#);
    let got = fetch_paged(
        Some(BY_CURSOR),
        "",
        vec![json_ok(&body(1)), json_ok(&body(2))],
    );
    assert!(refused_whole(&got).contains("already asked for"));

    let link = "</rec-1/query?after=same>; rel=\"next\"";
    let page = |id: u32| linked(&json_ok(&format!(r#"{{"data":[{id}]}}"#)), link);
    let got = fetch_paged(Some(BY_LINK), "", vec![page(1), page(2)]);
    assert!(refused_whole(&got).contains("already asked for"));
}

/// A page refused partway records nothing of the pages before it, as paging by offset does.
#[test]
fn a_page_refused_partway_records_nothing() {
    let got = fetch_paged(
        Some(BY_CURSOR),
        "",
        vec![
            json_ok(r#"{"data":[1],"meta":{"next":"b"}}"#),
            "HTTP/1.1 429 Too Many Requests\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                .to_string(),
        ],
    );
    let why = refused_whole(&got);
    assert!(why.contains("HTTP 429") && why.contains("page 2"), "{why}");
}

/// A pack whose `paginate` is no one form is refused before anything is asked.
#[test]
fn a_paginate_that_is_no_one_form_asks_nothing() {
    let s = stage_paged(9, Some(r#"{ cursor = "after", items = "data/*" }"#));
    let out = s.run(&["catalog", "fetch", "loopback-paper"]).ok();
    assert!(
        out.contains("no `next` path") && out.contains("source check"),
        "{out}"
    );
}

/// A `next` or an `until` inside the records, or one that is no single value, reads as absent on
/// any page, so page 1 would be the whole (#2837, #2942). One above them holds them, and is never
/// `true`. Each pack is refused before anything is asked, though nothing made `source check` run.
#[test]
fn a_path_no_page_can_hold_asks_nothing() {
    for (form, needle) in [
        (
            r#"{ cursor = "after", next = "data/99/id", items = "data/*" }"#,
            "from inside the records",
        ),
        (
            r#"{ cursor = "c", next = "meta/next", items = "*" }"#,
            "from inside the records",
        ),
        (
            r#"{ cursor = "after", next = "meta/*", items = "data/*" }"#,
            "does not name one value",
        ),
        (
            r#"{ cursor = "after", next = "", items = "data/*" }"#,
            "does not name one value",
        ),
        (
            r#"{ offset = "o", until = "!data/0/more", items = "data/*" }"#,
            "`until` path `data/0/more` from inside the records",
        ),
        (
            r#"{ offset = "o", until = "!more", items = "*" }"#,
            "from inside the records",
        ),
        (
            r#"{ offset = "o", until = "!meta/*", items = "data/*" }"#,
            "does not name one value",
        ),
        (
            r#"{ offset = "o", until = "!!", items = "data/*" }"#,
            "more than one leading `!`",
        ),
        (
            r#"{ offset = "o", until = "!data", items = "data/rows/*" }"#,
            "`until` path `data` from above the records",
        ),
        (
            r#"{ cursor = "c", next = "data", items = "data/rows/*" }"#,
            "`next` path `data` from above the records",
        ),
    ] {
        let s = stage_paged(9, Some(form));
        let before = s.commit_count();
        let out = s.run(&["catalog", "fetch", "loopback-paper"]).ok();
        assert!(out.contains(needle), "{out}");
        assert_eq!(s.commit_count(), before, "{form}");
    }
}

/// A last page that says it was cut short is refused in every form. The flag on an earlier page
/// is not, and the artifact does not keep it.
#[test]
fn a_paged_answer_whose_last_page_says_it_was_cut_short_is_refused() {
    let cut = r#"{"data":[1],"exceededTransferLimit":true}"#;
    let short = r#"{ offset = "o", limit = "l", size = 9, items = "data/*" }"#;
    for form in [BY_LINK, BY_CURSOR, short] {
        let got = fetch_paged(Some(form), "", vec![json_ok(cut)]);
        let why = refused_whole(&got);
        assert!(why.contains("`exceededTransferLimit: true`"), "{why}");
        assert!(why.contains("page 1"), "{why}");
    }
    let next = "</rec-1/query?after=b>; rel=\"next\"";
    let (s, ok, report, _) = fetch_paged(
        Some(BY_LINK),
        "",
        vec![linked(&json_ok(cut), next), json_ok(r#"{"data":[2]}"#)],
    );
    assert!(ok, "{report}");
    let held = held_data(&s, &report);
    assert_eq!(held, serde_json::json!({"data": [1, 2]}));
}

/// #1491 end to end: the bytes `catalog-fetch` caches are the universe `due` reads, by the
/// same digest and the same cache, and a member nothing carries is named.
#[test]
fn a_fetched_list_is_a_universe_due_can_measure() {
    let s = stage();
    s.run(&["catalog", "fetch", "local-registry", "--location", "0"])
        .ok();
    let config = s.root().join(".yidam/config.toml");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str(
        "\n[[due.coverage]]\nsource = \"local-registry\"\ncolumn = \"asset_id\"\n\
         class = \"hydrant\"\nproperty = \"asset\"\n",
    );
    std::fs::write(&config, text).unwrap();
    let dir = s.root().join(".yidam/corpus/hydrant");
    std::fs::create_dir_all(&dir).unwrap();
    for id in ["VC-0001", "vc 0002", "VC0003"] {
        std::fs::write(
            dir.join(format!("{}.yml", id.replace(' ', "-").to_lowercase())),
            format!("class: hydrant\nlabel: {id}\nproperties:\n  asset: \"{id}\"\n"),
        )
        .unwrap();
    }

    let out = s.run(&["due", "--format", "json"]).ok();
    let v: serde_json::Value = serde_json::from_str(&out).expect("valid JSON");
    let c = v["clocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "coverage")
        .expect("a coverage clock");
    assert_eq!(c["state"], "due", "{c}");
    assert_eq!(c["overdue"], 1, "{c}");
    let subjects = c["subjects"].as_array().unwrap();
    assert_eq!(subjects.len(), 1, "{c}");
    assert!(
        subjects[0].as_str().unwrap().starts_with("VC-0004 — "),
        "{c}"
    );
    let cycle = s.run(&["cycle", "--format", "json"]).ok();
    let cycle = serde_json::from_str(&cycle).unwrap();

    common::assert_prints("due", [&v], &["clocks[].subjects"]);
    common::assert_prints("cycle", [&cycle], &["owed[].subjects"]);

    // And with the cache gone, the same declaration cannot be read — never a zero.
    std::fs::remove_dir_all(s.cache()).unwrap();
    let out = s.run(&["due", "--format", "json"]).ok();
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let c = v["clocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "coverage")
        .unwrap();
    assert_eq!(c["state"], "unmeasurable", "{c}");
    common::assert_prints("due", [&v], &["clocks[].state = unmeasurable"]);
    let cycle = s.run(&["cycle", "--format", "json"]).ok();
    let cycle = serde_json::from_str(&cycle).unwrap();
    common::assert_prints("cycle", [&cycle], &["owed[].state = unmeasurable"]);
}

/// A body past `YIDAM_FETCH_MAX_BYTES` is refused by its declared length, by its bytes where it
/// declares none, and by what it decodes to. Nothing stays staged, and an interrupted run's
/// leftover goes with the next fetch.
#[test]
fn an_answer_past_the_limit_is_refused_and_leaves_nothing() {
    use std::io::Write;
    let body = "a,b\n".repeat(100);
    let bare =
        format!("HTTP/1.1 200 OK\r\ncontent-type: text/csv\r\nconnection: close\r\n\r\n{body}");
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    gz.write_all(body.as_bytes()).unwrap();
    let gz = gz.finish().unwrap();
    assert!(gz.len() < 100);
    let mut encoded = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: text/csv\r\ncontent-encoding: gzip\r\n\
         content-length: {}\r\nconnection: close\r\n\r\n",
        gz.len()
    )
    .into_bytes();
    encoded.extend(gz);
    for answer in [ok(&body).into_bytes(), bare.into_bytes(), encoded] {
        let (port, server) = serve_bytes(vec![answer]);
        let s = stage_pack(port, "");
        let staging = s.cache().join("staging");
        std::fs::create_dir_all(&staging).unwrap();
        // No process has this pid: it is past what any system hands out.
        std::fs::write(staging.join("2147483646-1.partial"), b"half").unwrap();
        let run = s.run_env(
            &["catalog", "fetch", "loopback-paper"],
            &[("YIDAM_FETCH_MAX_BYTES", "100")],
        );
        assert!(!run.ok);
        assert!(
            run.stderr.contains("larger than 100 bytes"),
            "{}",
            run.stderr
        );
        assert!(
            run.stderr.contains("YIDAM_FETCH_MAX_BYTES"),
            "{}",
            run.stderr
        );
        let left: Vec<_> = std::fs::read_dir(&staging).unwrap().collect();
        assert!(left.is_empty(), "{left:?}");
        server.join().unwrap();
    }
}

// ── bytes that changed and text that did not (#2838) ──────────────────────────

const READER: &str = ".yidam/corpus/record/reader.yml";

/// What fetching `lb:rec-1` twice left, when the publisher answered `first` and then `second`.
struct Refetched {
    s: Staged,
    out: String,
    report: serde_json::Value,
}

impl Refetched {
    fn new(media: &str, ignore: &str, first: &[u8], second: &[u8]) -> Self {
        let answer = |body: &[u8]| {
            let mut a = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: {media}\r\ncontent-length: {}\r\n\
                 connection: close\r\n\r\n",
                body.len()
            )
            .into_bytes();
            a.extend_from_slice(body);
            a
        };
        let (port, server) = serve_bytes(vec![answer(first), answer(second)]);
        let s = stage_pack(port, "");
        let manifest = s.root().join(".yidam/sources/loopback/pack.toml");
        let toml = std::fs::read_to_string(&manifest).unwrap().replace(
            "type = \"dataset\"\n",
            &format!("type = \"dataset\"\nignore = [{ignore}]\n"),
        );
        std::fs::write(&manifest, toml).unwrap();
        std::fs::write(
            s.root().join(READER),
            "class: record\nlabel: A reader\ndescription: |\n  What it says. [verified], against \
             the [record](../../catalog/loopback-paper.md).\nlinks:\n  \
             - target: ../record.ont.yml\n    relationship: instance-of\n  \
             - target: ../../catalog/loopback-paper.md\n    relationship: sourced-from\n",
        )
        .unwrap();
        let config = s.root().join(".yidam/config.toml");
        let mut toml = std::fs::read_to_string(&config).unwrap();
        toml.push_str("\n[due]\nsuperseded_after = 0\n");
        std::fs::write(&config, toml).unwrap();
        git(s.root(), &["add", "-A"]);
        git(s.root(), &["commit", "-q", "-m", "extract: a reader"]);

        let fetch = ["catalog", "fetch", "loopback-paper", "--format", "json"];
        s.run(&fetch).ok();
        let out = s.run(&fetch).ok();
        server.join().unwrap();
        let report = serde_json::from_str(&out).unwrap();
        Self { s, out, report }
    }

    fn entry(&self) -> String {
        std::fs::read_to_string(self.s.root().join(".yidam/catalog/loopback-paper.md")).unwrap()
    }

    /// The bytes moved and no node is owed a re-read: in the report, the commit and the record,
    /// and to `due` on a machine that holds neither artifact.
    fn reads_the_same(&self) {
        let row = &self.report["fetched"][0];
        assert_eq!(row["superseded"], serde_json::json!([]), "{}", self.out);
        let entry = self.entry();
        let digests: Vec<&str> = entry
            .split("- sha256: ")
            .skip(1)
            .map(|r| &r[..64])
            .collect();
        assert_eq!(digests.len(), 2, "both digests stay recorded:\n{entry}");
        assert_eq!(
            row["obtained"][0]["same_text_as"], digests[0],
            "{}",
            self.out
        );
        assert!(
            entry.contains(&format!("same_text_as: {}\n", digests[0])),
            "{entry}"
        );
        let body = self.s.head_body();
        assert!(body.contains("bytes changed, text did not"), "{body}");
        assert!(!body.contains(READER), "{body}");
        std::fs::remove_dir_all(self.s.cache()).unwrap();
        let due = self.s.run(&["due"]).ok();
        assert!(!due.contains(READER), "{due}");
    }

    /// A new version, as a changed digest was before #2838.
    fn supersedes(&self) {
        let row = &self.report["fetched"][0];
        assert_eq!(
            row["superseded"],
            serde_json::json!([READER]),
            "{}",
            self.out
        );
        assert!(row["obtained"][0]["same_text_as"].is_null(), "{}", self.out);
        assert!(!self.entry().contains("same_text_as"), "{}", self.entry());
        let due = self.s.run(&["due"]).ok();
        assert!(due.contains(READER), "{due}");
    }
}

fn feed(built: &str, item: &str) -> Vec<u8> {
    format!(
        "<?xml version=\"1.0\"?><rss><channel><title>News</title>\
         <lastBuildDate>{built}</lastBuildDate><item><title>{item}</title></item></channel></rss>"
    )
    .into_bytes()
}

fn page(nonce: &str, said: &str) -> Vec<u8> {
    format!(
        "<!DOCTYPE html><html><body><script nonce=\"{nonce}\">track('{nonce}')</script>\
         <p>{said}</p></body></html>"
    )
    .into_bytes()
}

const BUILD_DATE: &str = "\"rss/channel/lastBuildDate\"";
const RSS: &str = "application/rss+xml; charset=utf-8";

#[test]
fn a_build_date_a_pack_ignores_supersedes_nothing() {
    let r = Refetched::new(RSS, BUILD_DATE, &feed("Mon", "Rain"), &feed("Tue", "Rain"));
    r.reads_the_same();
    let audit = r.s.run(&["catalog", "audit", "--format", "json"]).ok();
    common::assert_prints(
        "catalog fetch",
        [&r.report],
        &["fetched[].obtained[].same_text_as"],
    );
    common::assert_prints(
        "catalog audit",
        [&serde_json::from_str(&audit).unwrap()],
        &["sources[].artifacts[].same_text_as"],
    );
}

#[test]
fn a_script_nonce_supersedes_nothing() {
    let (a, b) = (page("n1", "Four hydrants."), page("n2", "Four hydrants."));
    Refetched::new("text/html; charset=utf-8", "", &a, &b).reads_the_same();
}

#[test]
fn a_changed_sentence_supersedes() {
    let (a, b) = (page("n1", "Four hydrants."), page("n2", "Five hydrants."));
    Refetched::new("text/html", "", &a, &b).supersedes();
    Refetched::new(RSS, BUILD_DATE, &feed("Mon", "Rain"), &feed("Tue", "Snow")).supersedes();
}

/// The path a pack ignores has to be the one the document has: nothing is removed for it
/// otherwise, and the date is text like any other.
#[test]
fn an_ignored_path_that_matches_nothing_removes_nothing() {
    let (a, b) = (feed("Mon", "Rain"), feed("Tue", "Rain"));
    Refetched::new(RSS, "\"channel/lastBuildDate\"", &a, &b).supersedes();
}

#[test]
fn a_json_answer_is_compared_only_past_ignored_paths() {
    let doc = |at: &str| format!("{{\"served\":\"{at}\",\"rows\":[1,2]}}").into_bytes();
    let json = "application/json";
    Refetched::new(json, "\"served\"", &doc("12:01"), &doc("12:02")).reads_the_same();
    Refetched::new(json, "", &doc("12:01"), &doc("12:02")).supersedes();
}

/// What a feed says in an attribute counts as its text does, unless the pack ignores it.
#[test]
fn a_changed_attribute_supersedes_unless_it_is_ignored() {
    let doc =
        |rate: &str| format!("<r><subject>Rates</subject><Cube rate=\"{rate}\"/></r>").into_bytes();
    let (a, b) = (doc("1.08"), doc("1.19"));
    Refetched::new("text/xml", "", &a, &b).supersedes();
    Refetched::new("text/xml", "\"r/Cube/@rate\"", &a, &b).reads_the_same();
}

/// Data a page carries for its scripts is content, and the scripts are not.
#[test]
fn changed_json_in_a_script_supersedes() {
    let doc = |nonce: &str, n: u32| {
        format!(
            "<!DOCTYPE html><title>Rates</title><script nonce=\"{nonce}\" id=\"__NEXT_DATA__\" \
             type=\"application/json\">{{\"rate\":{n}}}</script>"
        )
        .into_bytes()
    };
    Refetched::new("text/html", "", &doc("n1", 1), &doc("n2", 2)).supersedes();
    Refetched::new("text/html", "", &doc("n1", 1), &doc("n2", 1)).reads_the_same();
}

/// XML keeps its figures in attributes, which a page's reading leaves out.
#[test]
fn xml_served_as_html_supersedes() {
    let doc =
        |rate: &str| format!("<r><subject>Rates</subject><Cube rate=\"{rate}\"/></r>").into_bytes();
    Refetched::new("text/html", "", &doc("1.08"), &doc("1.19")).supersedes();
}

/// The server's `charset` is not on the record, and is read when the bytes arrive.
#[test]
fn a_page_declared_in_another_encoding_supersedes() {
    let (a, b) = (page("n1", "Four."), page("n2", "Four."));
    Refetched::new("text/html; charset=ISO-2022-JP", "", &a, &b).supersedes();
}

/// No reading, so the digest decides, as it did.
#[test]
fn what_cannot_be_read_supersedes() {
    Refetched::new(
        "application/pdf",
        "",
        b"%PDF-1.7\xff\x01",
        b"%PDF-1.7\xff\x02",
    )
    .supersedes();
    Refetched::new("text/xml", "", b"<a><b>x</a>", b"<a><b >x</a>").supersedes();
    Refetched::new("text/csv", "", b"a,b\n1,2\n", b"a,b\r\n1,2\r\n").supersedes();
}
