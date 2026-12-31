//! `yidam cohort` — the upstream evidence loop, held to two things it claims.
//!
//! The command reads a set of derived repositories and reports what they say about the
//! prelude. Two of its claims are worth a test and the rest is arithmetic:
//!
//! - **Every norm it scores is a rule the prelude actually states.** A list of rules in a
//!   Rust file is a second copy of the prelude, and a second copy drifts. Each row carries
//!   the sentence it is derived from, and [`every_norm_quotes_the_document_it_names`] holds
//!   the quote to the file. A norm reworded upstream fails here rather than quietly measuring
//!   a rule nobody states — which is the failure the first draft of `cohort.rs` actually
//!   made: it scored a rule GRAPH.md argues *against*, two sections below the one it cited.
//!
//! - **It is read-only against live repositories.** That is the property that made the
//!   hand-run safe, and the one most easily lost. Asserted by running it against a dirty
//!   tree and diffing, never by inspection.

use crate::common;
use crate::common::repo_root;

use std::collections::BTreeMap;
use std::path::Path;

use common::Example;

/// Every run of whitespace as one space.
///
/// Prelude documents are prose and get rewrapped. A quote matched line by line would fail on
/// a reflow that changed nothing — the exact trap `kuten::Vintage::read` records, where a
/// sentence match read `false` against this template's own prelude and all eighteen derived
/// corpora because the paragraph had been rewrapped.
fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The claim that keeps the norm list from becoming a second copy of the prelude.
#[test]
fn every_norm_quotes_the_document_it_names() {
    let prelude = repo_root().join("yidam/prelude");
    assert!(
        !yidam::PRELUDE_NORMS.is_empty(),
        "no norms are declared, so this test asserts nothing"
    );
    for n in yidam::PRELUDE_NORMS {
        let path = prelude.join(n.document);
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
            panic!(
                "`{}` names {} and it is unreadable: {e}",
                n.id,
                path.display()
            )
        });
        assert!(
            collapsed(&text).contains(&collapsed(n.statement)),
            "`{}` quotes a sentence that is not in {}:\n  {}\n\nThe rule moved or was \
             reworded. Re-read the document and either re-quote it or drop the norm — a \
             check scoring a rule its own source no longer states is worse than no check.",
            n.id,
            n.document,
            n.statement
        );
    }
}

/// Discovery's failure one level up: a roster that matches nothing passes everything.
#[test]
fn every_norm_is_scored_by_the_reading() {
    let e = Example::materialize("streamflow");
    let (out, err, code) = e.run(&[
        "cohort",
        &e.path().display().to_string(),
        "--format",
        "json",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();

    let scored: Vec<String> = v["members"][0]["readings"]
        .as_array()
        .expect("readings")
        .iter()
        .map(|r| r["norm"].as_str().unwrap_or_default().to_string())
        .collect();
    for n in yidam::PRELUDE_NORMS {
        assert!(
            scored.contains(&n.id.to_string()),
            "`{}` is declared and nothing reads it — the roster and the reading disagree",
            n.id
        );
    }
    let declared: Vec<&str> = yidam::PRELUDE_NORMS.iter().map(|n| n.id).collect();
    for s in &scored {
        assert!(
            declared.contains(&s.as_str()),
            "the reading emits `{s}`, which no norm declares"
        );
    }
}

fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| e.file_name() != std::ffi::OsStr::new(".git") || e.depth() == 0)
    {
        let entry = entry.unwrap();
        if entry.file_type().is_file() {
            let rel = entry
                .path()
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .to_string();
            out.insert(rel, std::fs::read(entry.path()).unwrap());
        }
    }
    out
}

/// The property that made the hand-run safe against repositories somebody was working in.
#[test]
fn reading_a_cohort_touches_no_working_tree() {
    let subject = Example::materialize("streamflow");
    let root = subject.path();
    std::fs::write(
        root.join("README.md"),
        "an edit nobody asked this command to keep\n",
    )
    .unwrap();
    std::fs::write(root.join("scratch.txt"), "untracked\n").unwrap();

    let before = tree(&root);
    let head_before = common::git::out(&root, &["rev-parse", "HEAD"]);

    // Run from a *different* repository, which is how a cohort is read: the subject is named
    // on the command line and is never the working directory.
    let reader = Example::materialize("journalism");
    let (out, err, code) = reader.run(&["cohort", &root.display().to_string()]);
    assert_eq!(code, 0, "{out}{err}");

    assert_eq!(
        tree(&root),
        before,
        "`yidam cohort` changed the tree it read"
    );
    assert_eq!(
        common::git::out(&root, &["rev-parse", "HEAD"]),
        head_before,
        "`yidam cohort` moved the ref of the repository it read"
    );
}

/// Absence is a result. A path that is not a corpus is reported, never dropped.
#[test]
fn a_path_that_is_not_a_derived_repository_is_reported_rather_than_skipped_in_silence() {
    let e = Example::materialize("streamflow");
    let nowhere = e.path().join("not-a-corpus-at-all");
    std::fs::create_dir_all(&nowhere).unwrap();

    let (out, err, code) = e.run(&[
        "cohort",
        &e.path().display().to_string(),
        "/definitely/not/here",
        "--format",
        "json",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["read"], 1);
    assert_eq!(
        v["skipped"].as_array().map(Vec::len),
        Some(1),
        "a path that read nothing is missing from the report: {out}"
    );
}

/// Lettered, not named — the disclosure rule, asserted rather than documented.
#[test]
fn a_repository_is_not_named_unless_the_caller_asks() {
    let e = Example::materialize("streamflow");
    let path = e.path().display().to_string();

    let (quiet, _, _) = e.run(&["cohort", &path]);
    assert!(
        !quiet.contains(&path),
        "the default report names the repository it read:\n{quiet}"
    );
    assert!(quiet.contains("  A "), "no member was lettered:\n{quiet}");

    let (named, _, _) = e.run(&["cohort", &path, "--paths"]);
    assert!(named.contains(&path), "--paths did not name it:\n{named}");
}

/// The same rule, on the row for a member that was **not** read.
///
/// A skip carries a reason as well as a letter, and the reason comes from `resolve_root`,
/// whose refusal quotes the directory — it is written for somebody at a terminal who needs to
/// see which path was wrong. Pasted into a public issue it discloses a private checkout just
/// as surely as a member row would, and the test above cannot see it: every member it uses is
/// one that *was* read.
#[test]
fn a_skipped_path_is_not_named_unless_the_caller_asks() {
    let e = Example::materialize("streamflow");
    // Outside every corpus, not merely without one of its own: a subdirectory *inside* the
    // example resolves up to it and is read rather than skipped, which is `resolve_root`
    // behaving correctly and this test measuring nothing.
    let nowhere = tempfile::tempdir().unwrap();
    let path = nowhere.path().display().to_string();

    let (quiet, err, code) = e.run(&["cohort", &path]);
    assert_eq!(code, 0, "{quiet}{err}");
    assert!(
        !quiet.contains(&path),
        "the default report names a path it skipped:\n{quiet}"
    );
    assert!(
        quiet.contains("not a yidam repository"),
        "redacting the path dropped the reason with it:\n{quiet}"
    );

    // The other direction. This is satisfied by the row's own `path` field rather than by the
    // reason, so it is not the redaction's falsifier — the assertion above is. It is here
    // because a redaction applied unconditionally would drop the skipped path from the report
    // altogether, and then `--paths` would be a flag that does nothing for a skip.
    let (named, _, _) = e.run(&["cohort", &path, "--paths"]);
    assert!(
        named.contains(&path),
        "--paths did not name the skipped path:\n{named}"
    );
}

/// A cohort of one is not evidence about a prelude, and the report must not read as if it is.
#[test]
fn one_repository_produces_no_finding_about_the_prelude() {
    let e = Example::materialize("streamflow");
    let (out, _, code) = e.run(&["cohort", &e.path().display().to_string()]);
    assert_eq!(code, 0);
    assert!(
        !out.contains("What this says about the prelude"),
        "a single repository was generalised into a finding about the prelude:\n{out}"
    );
}

/// The envelope every other report carries.
#[test]
fn the_json_report_carries_the_contract_envelope() {
    let e = Example::materialize("streamflow");
    let (out, err, code) = e.run(&[
        "cohort",
        &e.path().display().to_string(),
        "--format",
        "json",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["format_version"], "1");
    assert!(v["yidam"]["version"].is_string());
    assert!(v["norms"].as_array().is_some_and(|n| !n.is_empty()));
}

/// A derived repository of `commits` commits, whose corpus gains a node on every `every`th.
///
/// By `fast-import`: a fit reads three histories longer than its window, and that many commits
/// one at a time would be most of this file's run.
fn grown(commits: usize, every: usize) -> tempfile::TempDir {
    use std::fmt::Write as _;
    let dir = tempfile::tempdir().unwrap();
    common::git::init(dir.path(), "cohort@example.invalid", "Cohort");
    let mut stream = String::new();
    for i in 0..commits {
        let at = 1_700_000_000 + i * 60;
        stream.push_str("commit refs/heads/main\n");
        writeln!(
            stream,
            "committer Cohort <cohort@example.invalid> {at} +0000"
        )
        .unwrap();
        stream.push_str("data <<EOM\nestablish: one more\nEOM\n");
        let node = format!(".yidam/corpus/topic/n{i}.yml");
        let file = match i {
            0 => ".yidam/corpus/topic.ont.yml",
            _ if i % every == 0 => &node,
            _ => "notes.md",
        };
        writeln!(stream, "M 100644 inline {file}").unwrap();
        write!(
            stream,
            "data <<EOF\nclass: topic\nlabel: Topic {i}\nEOF\n\n"
        )
        .unwrap();
    }
    let input = dir.path().join("stream");
    std::fs::write(&input, stream).unwrap();
    common::git::git_from(dir.path(), &["fast-import", "--quiet"], &input);
    std::fs::remove_file(&input).unwrap();
    common::git::git(dir.path(), &["reset", "-q", "--hard", "main"]);
    // A band is fitted only over repositories whose prelude has a `phase` verb to follow.
    let prelude = dir.path().join(".yidam/.vendor/prelude");
    std::fs::create_dir_all(&prelude).unwrap();
    let graph = repo_root().join("yidam/prelude/GRAPH.md");
    std::fs::copy(graph, prelude.join("GRAPH.md")).unwrap();
    dir
}

/// The whole report, held to `report.schema.json` (#2747): three repositories old enough to fit,
/// one path that is no repository, with the paths named and without.
#[test]
fn the_report_carries_what_the_contract_declares() {
    let members = [grown(40, 2), grown(55, 3), grown(70, 7)];
    let e = Example::materialize("streamflow");
    let mut args = vec!["cohort".to_string(), "/definitely/not/here".to_string()];
    args.push(e.path().display().to_string());
    args.extend(members.iter().map(|m| m.path().display().to_string()));
    // One member with a norm git cannot be asked about, so that a reading says so.
    let unread = lapsed();
    lose(unread.path(), "HEAD^{tree}");
    args.push(unread.path().display().to_string());
    let report = |more: &[&str]| -> serde_json::Value {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let (out, err, code) = e.run(&[&args, more, &["--format", "json"][..]].concat());
        assert_eq!(code, 0, "{out}{err}");
        serde_json::from_str(&out).unwrap()
    };
    let docs = [report(&[]), report(&["--paths"])];
    common::assert_emits("cohort", &docs, &[]);
    common::assert_shape("cohort", &docs, &[]);
}

/// Delete the loose object `rev` names.
fn lose(root: &Path, rev: &str) {
    let oid = common::git::out(root, &["rev-parse", rev]);
    let object = format!(".git/objects/{}/{}", &oid[..2], &oid[2..]);
    std::fs::remove_file(root.join(object)).unwrap();
}

/// A derived repository that ran a phase and merged its branch, left the branch standing, and
/// edited its vendored prelude: it loses both norms that ask git a question of their own.
fn lapsed() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    common::git::init(root, "cohort@example.invalid", "Cohort");
    let git = |args: &[&str]| common::git::git(root, args);
    let put = |file: &str, text: &str, subject: &str| {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", subject]);
    };
    let graph = repo_root().join("yidam/prelude/GRAPH.md");
    let graph = std::fs::read_to_string(graph).unwrap();
    let vendored = ".yidam/.vendor/prelude/GRAPH.md";
    put(
        ".yidam/corpus/topic.ont.yml",
        "class: topic\n",
        "genesis: a",
    );
    put(vendored, &graph, "vendor: the prelude");
    git(&["switch", "-q", "-c", "phase/one"]);
    put("one.md", "one\n", "phase: one");
    git(&["switch", "-q", "main"]);
    put(
        vendored,
        &format!("{graph}\nMine.\n"),
        "revise: the vendored copy",
    );
    git(&["merge", "-q", "--no-ff", "--no-edit", "phase/one"]);
    dir
}

/// `cohort` over `member`, as JSON and as text, with any more arguments and environment.
fn survey(member: &Path, more: &[&str], env: &[(&str, &str)]) -> (serde_json::Value, String) {
    let reader = tempfile::tempdir().unwrap();
    let run = |format: &[&str]| {
        let run = common::Run::of(
            common::yidam()
                .current_dir(reader.path())
                .arg("cohort")
                .arg(member)
                .args(more)
                .args(format)
                .envs(env.iter().copied()),
        );
        run.ok();
        run
    };
    let text = run(&[]).said();
    (run(&["--format", "json"]).json(), text)
}

/// The member's reading of `norm`, and how the norm stands across the cohort.
fn norm<'a>(
    report: &'a serde_json::Value,
    norm: &str,
) -> (&'a serde_json::Value, &'a serde_json::Value) {
    let of = |rows: &'a serde_json::Value| {
        let mut rows = rows.as_array().unwrap().iter();
        rows.find(|r| r["norm"] == norm).unwrap()
    };
    (of(&report["members"][0]["readings"]), of(&report["norms"]))
}

/// That `id` went unread for the one member, with git's reason, and is in no other count.
#[track_caller]
fn assert_unread(report: &serde_json::Value, text: &str, id: &str, why: &str) {
    let (reading, standing) = norm(report, id);
    assert_eq!(reading["verdict"], "unmeasurable", "{reading}");
    let said = reading["unread"].as_str().unwrap_or_default();
    assert!(said.contains(why), "{reading}");
    assert_eq!(standing["unread"], 1, "{standing}");
    for other in ["held", "lost", "vintage", "unmeasurable"] {
        assert_eq!(standing[other], 0, "{standing}");
    }
    assert!(text.contains(&format!("A — not read: {said}")), "{text}");
    assert!(text.contains("1 not read, because git failed"), "{text}");
}

/// **#3107.** What each norm says of a [`lapsed`] repository while git answers.
#[test]
fn a_repository_git_reads_loses_what_it_lost() {
    let member = lapsed();
    let (report, text) = survey(member.path(), &[], &[]);
    for id in ["phase-branch-deleted", "vendored-prelude-unedited"] {
        let (reading, standing) = norm(&report, id);
        assert_eq!(reading["verdict"], "divergent", "{reading}");
        assert!(reading.get("unread").is_none(), "{reading}");
        assert_eq!(
            (&standing["lost"], &standing["unread"]),
            (&1.into(), &0.into())
        );
    }
    assert!(!text.contains("not read"), "{text}");
}

/// The merge's own tree is lost. `log` names every commit without it and cannot follow a path
/// through it, and that read as a history that never vendored a prelude.
#[test]
fn a_vendored_prelude_git_cannot_follow_is_not_one_that_was_never_vendored() {
    let member = lapsed();
    lose(member.path(), "HEAD^{tree}");
    let (report, text) = survey(member.path(), &[], &[]);
    assert_unread(
        &report,
        &text,
        "vendored-prelude-unedited",
        "`git log` failed: fatal:",
    );
}

/// Git leaves a branch it cannot read out of the listing, warns, and exits zero.
#[test]
fn a_phase_branch_git_cannot_read_is_not_one_that_was_deleted() {
    let member = lapsed();
    std::fs::write(member.path().join(".git/refs/heads/phase/one"), "junk\n").unwrap();
    let (report, text) = survey(member.path(), &[], &[]);
    assert_unread(
        &report,
        &text,
        "phase-branch-deleted",
        "`git for-each-ref` failed: ",
    );
    assert!(!report.to_string().contains("phase/one"), "{report}");
    let (named, _) = survey(member.path(), &["--paths"], &[]);
    assert!(named.to_string().contains("phase/one"), "{named}");
}

/// A root is counted on its whole history. One git cannot read is left out with git's reason,
/// where it used to be a repository of no commits: skipped as one, or counted as one.
#[test]
fn a_history_git_cannot_read_is_not_one_with_no_commits() {
    let skipped = |member: &Path, more: &[&str], env: &[(&str, &str)]| {
        let (report, text) = survey(member, more, env);
        assert_eq!(report["read"], 0, "{report}");
        let reason = report["skipped"][0]["reason"].as_str().unwrap().to_string();
        assert!(text.contains(&reason), "{text}");
        reason
    };
    let refused = [("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1")];
    let member = lapsed();
    let root = member.path();
    let name = root.file_name().unwrap().to_str().unwrap();

    let why = skipped(root, &[], &refused);
    assert!(why.contains("history was not read"), "{why}");
    assert!(why.contains("dubious ownership"), "{why}");
    assert!(
        !why.contains(name),
        "the reason names the repository: {why}"
    );
    assert!(skipped(root, &["--paths"], &refused).contains(name));

    // A commit under the head is gone, and the head still resolves.
    lose(root, "HEAD~");
    let why = skipped(root, &[], &[]);
    assert!(why.contains("`git log` failed: fatal:"), "{why}");

    // The answers that are answers.
    std::fs::remove_dir_all(root.join(".git")).unwrap();
    let why = skipped(root, &[], &[]);
    assert!(why.contains("not a git repository"), "{why}");
    common::git::init(root, "cohort@example.invalid", "Cohort");
    let why = skipped(root, &[], &[]);
    assert_eq!(why, "no commits, so there is no history to read");
}

/// #1303's candidates for `inquiry`'s retired `classes` slot, carried by the report.
///
/// The reading itself is unit-tested in `cohort::accretion`. What this holds is that the
/// report carries it at all, with every candidate RFC-0028 names present whether it survived
/// or not. A negative result that only a scratch script can regenerate is the failure this
/// section of the report exists to prevent.
#[test]
fn the_report_carries_every_accretion_candidate_and_its_verdict() {
    let e = Example::materialize("streamflow");
    let (out, err, code) = e.run(&[
        "cohort",
        &e.path().display().to_string(),
        "--format",
        "json",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let ids: Vec<&str> = v["accretion"]["candidates"]
        .as_array()
        .expect("accretion.candidates")
        .iter()
        .map(|c| c["id"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        ids,
        [
            "trailing-window-25",
            "trailing-window-50",
            "trailing-window-100",
            "decay-curve"
        ]
    );
    for c in v["accretion"]["candidates"].as_array().unwrap() {
        assert!(
            c.get("survives").is_some() && c.get("replay").is_some(),
            "a candidate without a verdict or a replay: {c}"
        );
    }
}

/// **#1469.** What each member has said to the template, counted from its own history and
/// printed beside it — so a population that files nothing upstream shows as one. Counts only:
/// a bare `#N` is the member's own tracker, and the issue numbers themselves are never printed.
#[test]
fn each_member_carries_its_upstream_citations_as_a_count() {
    let e = Example::materialize("streamflow");
    let path = e.path().display().to_string();
    let run = |args: &[&str]| {
        let mut all = vec!["-c", "user.name=T", "-c", "user.email=t@yidam.test"];
        all.extend(["-c", "commit.gpgsign=false"]);
        all.extend_from_slice(args);
        common::git::git(&e.path(), &all);
    };
    let json = || {
        let (out, err, code) = e.run(&["cohort", &path, "--format", "json"]);
        assert_eq!(code, 0, "{out}{err}");
        serde_json::from_str::<serde_json::Value>(&out).unwrap()["members"][0]["upstream"].clone()
    };
    let before = json();
    let base = before["citing_commits"].as_u64().unwrap();

    run(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "fix: carry it (ours #5)",
    ]);
    run(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "fix: carry the mirror until goedelsoup/yidam#1466 lands\n\nAlso goedelsoup/yidam#1466.",
    ]);
    // The template's other name, which this corpus's `origin` does not record (#3274).
    let renamed = "fix: carry the pack until rigpai/yidam#1467 lands";
    run(&["commit", "-q", "--allow-empty", "-m", renamed]);
    let after = json();
    assert_eq!(
        after["citing_commits"].as_u64().unwrap(),
        base + 2,
        "{after}"
    );
    assert!(after["issues"].as_u64().unwrap() >= 1, "{after}");
    assert!(after.get("numbers").is_none() && !after.to_string().contains("1466"));

    let (text, _, _) = e.run(&["cohort", &path]);
    assert!(text.contains("upstream issue(s)"), "{text}");
    assert!(
        text.contains("cite no issue on the template's tracker"),
        "{text}"
    );
}
