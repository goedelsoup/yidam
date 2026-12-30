//! `yidam dispatch` end to end: registry first, the proposal route, and the exit code (#477).
//!
//! The library's own tests in `src/cmd/dispatch/tests.rs` hold the definition of done line by
//! line. This is what `report_goldens.rs`'s `NO_REPORT` entry points at: the report contract as
//! the binary emits it, against a repository built for it, because the shared fixture every
//! golden reads holds no seat and must not be handed a branch.
//!
//! The flow is the one a person follows. A seat whose row leaves `Config` blank is refused and
//! told the digest its declaration hashes to; the person records it on the seat's branch; the
//! next dispatch proposes, and the seat moves only when someone fast-forwards it.

use crate::common;

use std::fmt::Write as _;
use std::path::Path;

use common::git::{git, git_at, out, FIXTURE_DATE};
use serde_json::Value;

const ELECTOR: &str =
    "#!/bin/sh\nset -eu\nmkdir -p \"$YIDAM_OUT/$(dirname \"$YIDAM_POSITION\")\"\n\
                       printf '# %s\\n\\nA position.\\n' \"$YIDAM_SEAT\" > \
                       \"$YIDAM_OUT/$YIDAM_POSITION\"\n";

pub(crate) fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

pub(crate) fn registry(config: &str) -> String {
    let mut s = String::from(
        "# Electors\n\n| Name | Branch | Role | Kind | Model | Version | Config |\n\
         |------|--------|------|------|-------|---------|--------|\n",
    );
    for name in ["auditor", "advocate"] {
        let _ = writeln!(
            s,
            "| `{name}` | `ma/{name}` | A seat. | agent | `claude-opus-4-8` | `1` | `{config}` |"
        );
    }
    s
}

fn repo() -> tempfile::TempDir {
    repo_with(ELECTOR)
}

/// [`repo`], with the elector's script given. `orchestration_args.rs` needs one whose position
/// differs from run to run.
pub(crate) fn repo_with(elector: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.name", "Fixture"]);
    git(root, &["config", "user.email", "fixture@example.invalid"]);
    git(root, &["config", "commit.gpgsign", "false"]);
    write(root, ".yidam/corpus/topic.ont.yml", "class: topic\n");
    write(root, "elector.sh", elector);
    write(root, ".yidam/sangha/electors.md", &registry(""));
    for name in ["auditor", "advocate"] {
        write(
            root,
            &format!(".yidam/sangha/dispatch/{name}.toml"),
            "model = \"claude-opus-4-8\"\nversion = \"1\"\nrun = [\"sh\", \"elector.sh\"]\n\
             reads = [\"elector.sh\", \".yidam/corpus/**\"]\nconfig = [\"elector.sh\"]\n",
        );
    }
    git(root, &["add", "-A"]);
    git_at(
        root,
        &["commit", "-q", "-m", "genesis: a sangha"],
        FIXTURE_DATE,
    );
    git(root, &["branch", "ma/auditor"]);
    git(root, &["branch", "ma/advocate"]);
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

const ARGS: &[&str] = &[
    "dispatch", "budget", "--seat", "auditor", "--seat", "advocate", "--format", "json",
];

/// What the person does with a refusal: record on each seat the digest that `refused` names.
fn record_occupants(root: &Path, refused: &Value) {
    let digest = refused["seats"][0]["config"].as_str().unwrap();
    for name in ["auditor", "advocate"] {
        git(root, &["switch", "-q", &format!("ma/{name}")]);
        write(root, ".yidam/sangha/electors.md", &registry(&digest[..12]));
        git(root, &["add", "-A"]);
        let change = ["commit", "-q", "-m", "update: record the occupant"];
        git_at(root, &change, FIXTURE_DATE);
    }
    git(root, &["switch", "-q", "main"]);
}

#[test]
fn a_blank_row_is_refused_then_recorded_then_proposed() {
    // One that says something on stderr, which the report carries for the seat.
    let dir = repo_with(&format!("{ELECTOR}echo 'one note' >&2\n"));
    let root = dir.path();

    let (stdout, stderr, code) = yidam(root, ARGS);
    assert_ne!(
        code, 0,
        "a refused seat fails the command:\n{stdout}{stderr}"
    );
    let v: Value = serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("{e}\n{stdout}"));
    assert_eq!(v["kind"], "dispatch");
    assert_eq!(v["format_version"], "1");
    let seats = v["seats"].as_array().unwrap();
    assert_eq!(seats.len(), 2);
    for s in seats {
        assert_eq!(s["outcome"], "refused", "{s}");
        assert!(
            s["reason"].as_str().unwrap().contains("`Config` is blank"),
            "{s}"
        );
    }
    assert!(v["independence"].is_null());
    assert!(out(root, &["branch", "--list", "propose/*"]).is_empty());

    // Registry first: the person records the digest on each seat, and only then does it run.
    record_occupants(root, &v);
    let auditor_tip = out(root, &["rev-parse", "ma/auditor"]);

    let (stdout, stderr, code) = yidam(root, ARGS);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let refused = v;
    let v: Value = serde_json::from_str(&stdout).unwrap();
    // The same again, which proposes nothing new. Then one seat alone and dry, two whose
    // elector fails.
    let more = |root: &Path, args: &[&str]| -> Value {
        let (stdout, stderr, _) = yidam(root, args);
        serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("{e}\n{stdout}{stderr}"))
    };
    let again = more(root, ARGS);
    let alone = more(
        root,
        &[&ARGS[..4], &["--format", "json", "--dry-run"]].concat(),
    );
    let broken = repo_with("#!/bin/sh\nexit 3\n");
    let blank = more(broken.path(), ARGS);
    record_occupants(broken.path(), &blank);
    let failed = more(broken.path(), ARGS);
    let docs = [&refused, &v, &again, &alone, &failed];
    crate::common::assert_emits("dispatch", docs, &[]);
    crate::common::assert_shape("dispatch", docs, &[]);
    for s in v["seats"].as_array().unwrap() {
        assert_eq!(s["outcome"], "proposed", "{s}");
        assert_eq!(s["verb"], "open");
        assert!(s["proposal"]
            .as_str()
            .unwrap()
            .starts_with("propose/elector/"));
    }
    assert_eq!(v["independence"]["value"], "shared-configuration");

    // Nothing moved but two proposal refs.
    assert_eq!(out(root, &["rev-parse", "ma/auditor"]), auditor_tip);
    assert_eq!(out(root, &["status", "--porcelain"]), "");
    assert_eq!(out(root, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");

    let (text, _, code) = yidam(
        root,
        &[
            "dispatch", "budget", "--seat", "auditor", "--seat", "advocate",
        ],
    );
    assert_eq!(code, 0);
    assert!(text.contains("unchanged"), "{text}");
    assert!(
        text.contains("independence: shared-configuration"),
        "{text}"
    );
}

/// #3292: a seat whose receipt a later yidam wrote is refused before its elector runs, and the
/// other seat is still dispatched. A dry run writes no receipt, so it runs both.
#[test]
fn a_later_receipt_refuses_the_seat_and_not_the_dispatch() {
    let dir = repo_with(&format!("{ELECTOR}echo \"ran $YIDAM_SEAT\" >&2\n"));
    let root = dir.path();
    let dispatch = |args: &[&str]| -> (Value, i32) {
        let (stdout, stderr, code) = yidam(root, args);
        let v = serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("{e}\n{stdout}{stderr}"));
        (v, code)
    };
    record_occupants(root, &dispatch(ARGS).0);
    let rel = ".yidam/runs/elector/auditor.yml";
    git(root, &["switch", "-q", "ma/auditor"]);
    write(root, rel, "format_version: 4\nby: later\n");
    crate::intersect::pin_release(root, crate::intersect::LATER);
    git(root, &["add", "-A"]);
    git(
        root,
        &["commit", "-q", "-m", "open: a later yidam ran this seat"],
    );
    git(root, &["switch", "-q", "main"]);

    let (v, code) = dispatch(ARGS);
    assert_ne!(code, 0, "a refused seat fails the command: {v}");
    let (auditor, advocate) = (&v["seats"][0], &v["seats"][1]);
    assert_eq!(auditor["outcome"], "refused", "{v}");
    assert!(
        auditor.get("stderr").is_none(),
        "its elector ran: {auditor}"
    );
    let reason = auditor["reason"].as_str().unwrap();
    let said = format!("{rel} is in format 4, and this yidam reads format 3");
    let install = format!("install {}", crate::intersect::LATER);
    for wanted in ["the elector was not run", said.as_str(), install.as_str()] {
        assert!(reason.contains(wanted), "no {wanted}: {reason}");
    }
    assert_eq!(advocate["outcome"], "proposed", "{v}");
    assert!(out(root, &["branch", "--list", "propose/elector/auditor/*"]).is_empty());

    let (dry, code) = dispatch(&[ARGS, &["--dry-run"]].concat());
    assert_eq!(code, 0, "{dry}");
    assert_eq!(dry["seats"][0]["outcome"], "dry-run", "{dry}");
}

/// **#2225.** An elector's head counts against `[cluster] max_open_proposals`, so a dispatch is
/// held to the cap like every other writer. At the cap the seat is refused — not failed — which
/// is the outcome of a seat whose elector never ran: the model call is not spent on a position
/// that could not land.
#[test]
fn a_dispatch_at_the_proposal_cap_refuses_the_seat_before_its_elector_runs() {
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

    // Record the occupant, so the only reason left to refuse is the cap.
    let (stdout, _, _) = yidam(
        root,
        &[
            "dispatch", "budget", "--seat", "auditor", "--format", "json",
        ],
    );
    let v: Value = serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("{e}\n{stdout}"));
    let digest = v["seats"][0]["config"].as_str().unwrap().to_string();
    git(root, &["switch", "-q", "ma/auditor"]);
    write(root, ".yidam/sangha/electors.md", &registry(&digest[..12]));
    git(root, &["add", "-A"]);
    git_at(
        root,
        &["commit", "-q", "-m", "update: record the occupant"],
        FIXTURE_DATE,
    );
    git(root, &["switch", "-q", "main"]);
    git(root, &["branch", "propose/elsewhere"]);

    let auditor = [
        "dispatch", "budget", "--seat", "auditor", "--format", "json",
    ];
    let (stdout, stderr, code) = yidam(root, &auditor);
    assert_ne!(
        code, 0,
        "a seat at the cap fails the command:\n{stdout}{stderr}"
    );
    let v: Value = serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("{e}\n{stdout}"));
    let seat = &v["seats"][0];
    assert_eq!(seat["outcome"], "refused", "{seat}");
    assert!(
        seat["reason"]
            .as_str()
            .unwrap()
            .contains("max_open_proposals is 1"),
        "{seat}"
    );
    assert!(
        out(root, &["branch", "--list", "propose/elector/*"]).is_empty(),
        "the refusal wrote a branch"
    );

    let mut dry = auditor.to_vec();
    dry.push("--dry-run");
    let (stdout, stderr, code) = yidam(root, &dry);
    assert_eq!(
        code, 0,
        "a dry run writes nothing, so is not capped:\n{stdout}{stderr}"
    );

    git(root, &["branch", "-D", "propose/elsewhere"]);
    let (stdout, stderr, code) = yidam(root, &auditor);
    assert_eq!(code, 0, "under the cap:\n{stdout}{stderr}");
    let v: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["seats"][0]["outcome"], "proposed", "{v}");
}

#[test]
fn a_question_that_is_not_a_slug_is_an_error_before_any_seat_is_read() {
    let dir = repo();
    let (_, stderr, code) = yidam(
        dir.path(),
        &["dispatch", "Budget Premise", "--seat", "auditor"],
    );
    assert_ne!(code, 0);
    assert!(stderr.contains("not a question slug"), "{stderr}");
}
