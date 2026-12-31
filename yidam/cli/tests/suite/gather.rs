//! `yidam gather` end to end: the envelope, the peers, the branch, and a repeat that writes
//! nothing (#476).
//!
//! The library's own tests in `src/cmd/gather/tests.rs` hold the definition of done line by
//! line. This is what `report_goldens.rs`'s `NO_REPORT` entry points at: the report contract as
//! the binary emits it, against a repository built for it, because the shared fixture every
//! golden reads holds no peer and must not be handed a branch.

use crate::common;

use std::fmt::Write as _;
use std::path::Path;

use common::git::{git, git_at, out, FIXTURE_DATE};
use serde_json::Value;

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

/// A peer installed at `commit`, locked as `tonpa install` leaves it (#1995).
fn peer(root: &Path, name: &str, commit: &str, peak: &str) {
    let base = format!(".yidam/tonpa/{name}");
    write(
        root,
        &format!("{base}/manifest.yml"),
        &format!("commit: \"{commit}\"\n"),
    );
    write(
        root,
        &format!("{base}/corpus/station.ont.yml"),
        "class: station\nproperties:\n  - name: usgs_id\n    type: string\n  - name: flood_peak\n    \
         type: number\n",
    );
    write(
        root,
        &format!("{base}/corpus/station/lf.yml"),
        &format!("class: station\nlabel: lf\nproperties:\n  usgs_id: \"01646500\"\n  flood_peak: {peak}\n"),
    );
    common::lock_bundle(root, name, commit);
}

pub(crate) fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.name", "Fixture"]);
    git(root, &["config", "user.email", "fixture@example.invalid"]);
    write(
        root,
        ".yidam/corpus/gage.ont.yml",
        "class: gage\nproperties:\n  - name: station\n    type: string\n  - name: peak_cfs\n    \
         type: number\n",
    );
    write(root, ".yidam/corpus/question.ont.yml", "class: question\n");
    peer(root, "alpha", "aaa1111", "12000");
    peer(root, "beta", "bbb2222", "15500");
    let mut spec = String::from(
        "question = \"What peak has each gage recorded?\"\nquery = \"gage\"\nanswer = \
         \"peak_cfs\"\nkey = \"station\"\nlands_as = \"question\"\n",
    );
    for p in ["alpha", "beta", "omega"] {
        let _ = write!(
            spec,
            "\n[peers.{p}]\nclasses = {{ gage = \"station\" }}\nproperties = {{ station = \
             \"usgs_id\", peak_cfs = \"flood_peak\" }}\n"
        );
    }
    write(root, ".yidam/gathers/peaks.toml", &spec);
    git(root, &["add", "-A"]);
    git_at(root, &["commit", "-q", "-m", "genesis: seed"], FIXTURE_DATE);
    dir
}

pub(crate) fn yidam(root: &Path, args: &[&str]) -> (String, String, i32) {
    let o = crate::common::yidam()
        .current_dir(root)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&o.stdout).to_string(),
        String::from_utf8_lossy(&o.stderr).to_string(),
        o.status.code().unwrap_or(-1),
    )
}

pub(crate) fn json(root: &Path, args: &[&str]) -> Value {
    let (stdout, stderr, code) = yidam(root, args);
    assert_eq!(code, 0, "yidam {args:?} failed:\n{stdout}{stderr}");
    serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("not JSON: {e}\n{stdout}"))
}

#[test]
fn the_report_names_every_peer_and_the_branch_it_landed() {
    let dir = repo();
    let root = dir.path();
    let v = json(root, &["gather", "peaks", "--format", "json"]);
    assert_eq!(v["format_version"], "1");
    assert_eq!(v["kind"], "gather");
    let outcomes: Vec<(String, String)> = v["peers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["package"].as_str().unwrap().into(),
                p["outcome"].as_str().unwrap().into(),
            )
        })
        .collect();
    assert_eq!(
        outcomes,
        [
            ("alpha", "answered"),
            ("beta", "answered"),
            ("omega", "missing")
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
    );
    assert_eq!(v["disagreements"].as_array().unwrap().len(), 1);
    let branch = v["landed"]["branch"].as_str().unwrap();
    assert!(branch.starts_with("propose/gather/peaks/"), "{branch}");
    assert_eq!(v["landed"]["commits"].as_array().unwrap().len(), 2);
    // Written as git objects and one ref; the checkout is where it was.
    assert_eq!(out(root, &["status", "--porcelain"]), "");
    assert_eq!(out(root, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");

    let again = json(root, &["gather", "peaks", "--format", "json"]);
    assert_eq!(again["landed"]["unchanged"], true);
    let (text, _, code) = yidam(root, &["gather", "peaks"]);
    assert_eq!(code, 0);
    assert!(text.contains("unchanged"), "{text}");

    // A peer's value its own file spells with an escape cannot be quoted from it.
    write(
        root,
        ".yidam/tonpa/beta/corpus/station/spelled.yml",
        "class: station\nlabel: spelled\nproperties:\n  usgs_id: \"01646502\"\n  \
         flood_peak: \"9\\x3170\"\n",
    );
    common::lock_bundle(root, "beta", "bbb2222");
    git(root, &["add", "-A"]);
    let change = [
        "commit",
        "-q",
        "-m",
        "vendor: a value spelled with an escape",
    ];
    git_at(root, &change, FIXTURE_DATE);
    let unquoted = json(root, &["gather", "peaks", "--dry-run", "--format", "json"]);

    // One peer for each way of not answering: none of its nodes match, its maps leave the class
    // out, its copy names no commit, and the gather does not name it.
    let peaks = root.join(".yidam/gathers/peaks.toml");
    let mut spec = std::fs::read_to_string(&peaks).unwrap();
    for (name, class) in [("dry", "gage"), ("other", "well"), ("bare", "gage")] {
        let _ = write!(
            spec,
            "\n[peers.{name}]\nclasses = {{ {class} = \"station\" }}\nproperties = {{ station = \
             \"usgs_id\", peak_cfs = \"flood_peak\" }}\n"
        );
    }
    std::fs::write(&peaks, spec).unwrap();
    for name in ["dry", "other", "bare", "unnamed"] {
        peer(root, name, "ccc3333", "1");
    }
    std::fs::remove_file(root.join(".yidam/tonpa/dry/corpus/station/lf.yml")).unwrap();
    common::lock_bundle(root, "dry", "ccc3333");
    write(root, ".yidam/tonpa/bare/manifest.yml", "{}\n");
    git(root, &["add", "-A"]);
    let change = ["commit", "-q", "-m", "vendor: four peers with no answer"];
    git_at(root, &change, FIXTURE_DATE);
    let silent = json(root, &["gather", "peaks", "--dry-run", "--format", "json"]);
    let (_dir, left) = answered();
    let docs = [&v, &again, &unquoted, &silent, &left];
    common::assert_emits("gather", docs, &[]);
    common::assert_shape("gather", docs, &[]);
}

/// **#2225.** A gather's head counts against `[cluster] max_open_proposals`, so a gather is held
/// to the cap like every other writer: at the cap it opens no new branch, and a repeat onto the
/// head it opened is not refused.
/// #3292: a peer's receipt that a later yidam wrote stops the gather and nothing is proposed, on
/// the branch or on the proposal `--force` would replace. A dry run writes none, so it answers.
#[test]
fn a_later_receipt_stops_the_gather_and_is_left_as_it_is() {
    let rel = ".yidam/runs/gather/peaks/alpha.yml";
    let later = "format_version: 4\nby: later\n";
    let install = format!("install {}", crate::intersect::LATER);
    let commit = |root: &Path| {
        write(root, rel, later);
        git(root, &["add", "-A"]);
        git(
            root,
            &["commit", "-q", "-m", "open: a later yidam gathered this"],
        );
    };
    let refused = |root: &Path| {
        let (stdout, stderr, code) = yidam(root, &["gather", "peaks", "--force"]);
        assert_eq!(code, 2, "{stdout}{stderr}");
        let said = format!("{rel} is in format 4, and this yidam reads format 3");
        for wanted in ["no peer was asked", said.as_str(), install.as_str()] {
            assert!(stderr.contains(wanted), "no {wanted}: {stderr}");
        }
        let dry = json(root, &["gather", "peaks", "--dry-run", "--format", "json"]);
        assert_eq!(dry["dry_run"], true);
    };

    let dir = repo();
    let root = dir.path();
    crate::intersect::pin_release(root, crate::intersect::LATER);
    commit(root);
    refused(root);
    assert!(out(root, &["branch", "--list", "propose/gather/*"]).is_empty());

    let dir = repo();
    let root = dir.path();
    let v = json(root, &["gather", "peaks", "--format", "json"]);
    let branch = v["landed"]["branch"].as_str().unwrap();
    git(root, &["switch", "-q", branch]);
    commit(root);
    let tip = out(root, &["rev-parse", "HEAD"]);
    git(root, &["switch", "-q", "main"]);
    crate::intersect::pin_release(root, crate::intersect::LATER);
    refused(root);
    assert_eq!(out(root, &["rev-parse", branch]), tip);
}

#[test]
fn a_gather_at_the_proposal_cap_opens_no_new_branch() {
    let dir = repo();
    let root = dir.path();
    write(
        root,
        ".yidam/config.toml",
        "[cluster]\nmax_open_proposals = 1\n",
    );
    git(root, &["add", "-A"]);
    git_at(
        root,
        &["commit", "-q", "-m", "scaffold: cap the open proposals"],
        FIXTURE_DATE,
    );
    git(root, &["branch", "propose/elsewhere"]);

    let (stdout, stderr, code) = yidam(root, &["gather", "peaks"]);
    assert_ne!(code, 0, "a gather opened a head at the cap:\n{stdout}");
    assert!(stderr.contains("max_open_proposals is 1"), "{stderr}");
    assert!(
        out(root, &["branch", "--list", "propose/gather/*"]).is_empty(),
        "the refusal wrote a branch"
    );
    assert_eq!(
        json(root, &["gather", "peaks", "--dry-run", "--format", "json"])["dry_run"],
        true,
        "a dry run writes nothing, so is not capped"
    );

    git(root, &["branch", "-D", "propose/elsewhere"]);
    let landed = json(root, &["gather", "peaks", "--format", "json"]);
    assert_eq!(landed["landed"]["unchanged"], false, "{landed}");
    git(root, &["branch", "propose/elsewhere"]);
    let again = json(root, &["gather", "peaks", "--format", "json"]);
    assert_eq!(
        again["landed"]["unchanged"], true,
        "a repeat onto the standing head is not a new one: {again}"
    );
}

#[test]
fn a_gather_that_does_not_exist_fails_and_says_where_it_looked() {
    let dir = repo();
    let (_, stderr, code) = yidam(dir.path(), &["gather", "nope"]);
    assert_eq!(code, 2);
    assert!(stderr.contains(".yidam/gathers/nope.toml"), "{stderr}");
}

const ANSWERED: &str = ".yidam/corpus/question/gather-peaks-01646500.yml";

fn commit(root: &Path, message: &str) {
    git(root, &["add", "-A"]);
    git_at(root, &["commit", "-q", "-m", message], FIXTURE_DATE);
}

/// Gather `peaks` and merge what it proposed.
fn accept(root: &Path) -> Value {
    let v = json(root, &["gather", "peaks", "--format", "json"]);
    let branch = v["landed"]["branch"].as_str().unwrap();
    git(root, &["merge", "-q", "--no-ff", "--no-edit", branch]);
    v
}

/// A corpus in which a person answered the disagreement, and the report of the next gather.
fn answered() -> (tempfile::TempDir, Value) {
    let dir = repo();
    let root = dir.path();
    assert_eq!(accept(root)["landed"]["left"], serde_json::json!([]));
    let own = "class: question\nlabel: Alpha has it\ndescription: Settled by hand.\n";
    write(root, ANSWERED, own);
    commit(root, "resolve: alpha has it");
    let v = json(root, &["gather", "peaks", "--format", "json"]);
    (dir, v)
}

/// #3375: a person answers the disagreement, and the next runs name the file and leave it. Then
/// the message's own steps, as it words them.
#[test]
fn an_answered_question_is_named_and_left_and_comes_back_once_removed() {
    let (dir, first) = answered();
    let root = dir.path();
    let again = json(root, &["gather", "peaks", "--format", "json"]);
    for v in [first, again] {
        assert_eq!(v["landed"]["left"], serde_json::json!([ANSWERED]));
        assert_eq!(v["landed"]["unchanged"], true);
        let main = serde_json::json!([".yidam/corpus/question/gather-peaks.yml"]);
        assert_eq!(v["landed"]["nodes"], main);
    }
    let (text, stderr, code) = yidam(root, &["gather", "peaks"]);
    assert_eq!(code, 0, "{stderr}");
    let how = "remove its file, commit that, and run `yidam gather peaks`";
    for wanted in ["unchanged", ANSWERED, how] {
        assert!(text.contains(wanted), "no {wanted} in: {text}");
    }

    git(root, &["rm", "-q", ANSWERED]);
    commit(root, "retract: ask it again");
    assert_eq!(accept(root)["landed"]["left"], serde_json::json!([]));
    let back = std::fs::read_to_string(root.join(ANSWERED)).unwrap();
    assert!(back.contains("disagree on peak_cfs"), "{back}");
}

/// #3376: `lint` refuses the files a gather called `a--b` writes, so the gather is refused.
#[test]
fn a_gather_whose_files_lint_would_refuse_is_refused() {
    let dir = repo();
    let root = dir.path();
    let spec = std::fs::read_to_string(root.join(".yidam/gathers/peaks.toml")).unwrap();
    write(root, ".yidam/gathers/a--b.toml", &spec);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "configure: a second gather"]);
    for (name, rename) in [("a--b", true), ("a-", false)] {
        let (stdout, stderr, code) = yidam(root, &["gather", name]);
        assert_eq!((stdout.as_str(), code), ("", 2), "{stderr}");
        let said = format!("`{name}` is not a gather name");
        for wanted in [said.as_str(), "with single hyphens between them"] {
            assert!(stderr.contains(wanted), "no {wanted} in: {stderr}");
        }
        assert_eq!(
            stderr.contains("Rename `.yidam/gathers/"),
            rename,
            "{stderr}"
        );
    }
    assert_eq!(out(root, &["branch", "--list", "propose/*"]), "");
}
