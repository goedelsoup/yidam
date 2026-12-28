use super::*;

/// What the GitHub runner does with a line, from `ActionCommand.cs`: `::` counts after leading
/// whitespace, `##[` counts anywhere.
fn is_command(line: &str) -> bool {
    line.trim_start().starts_with("::") || line.contains("##[")
}

fn finding(level: Level, path: Option<&str>, detail: &str) -> Finding {
    Finding {
        rule: "dangling-edge",
        level,
        baselined: false,
        node: path.unwrap_or("abc1234").to_string(),
        path: path.map(str::to_string),
        line: None,
        detail: detail.to_string(),
    }
}

fn run_of(findings: Vec<Finding>) -> Run {
    Run {
        gate: "lint",
        rules: vec![Rule {
            id: "dangling-edge",
            title: "Edge pointing at nothing",
            rationale: "It asserts a relationship to something that is not there.",
            level: Level::Error,
        }],
        findings,
        notes: vec![],
        verdict: "lint: done".to_string(),
        passed: false,
    }
}

const HOSTILE: &str =
    "a title\n::error::forged\r::stop-commands::x\n  ##[error]old form %0A::warning::late";

/// The commands in `out`, less the group's own two lines.
fn commands(out: &str) -> Vec<&str> {
    out.split(['\n', '\r'])
        .filter(|l| is_command(l))
        .filter(|l| !l.starts_with("::group::") && *l != "::endgroup::")
        .collect()
}

#[test]
fn a_finding_is_one_command_with_its_path_line_check_and_rationale() {
    let mut f = finding(
        Level::Error,
        Some("a/b.yml"),
        "target does not exist: gone.yml",
    );
    f.line = Some(7);
    let out = github(&run_of(vec![f]));
    assert_eq!(
        commands(&out),
        [
            "::error file=a/b.yml,line=7,title=dangling-edge%3A Edge pointing at nothing::target \
          does not exist: gone.yml%0A%0AIt asserts a relationship to something that is not there."
        ]
    );
    // The runner drops the path from the line it prints, so the log carries its own.
    assert!(
        out.starts_with("error [dangling-edge] a/b.yml:7: target does not exist: gone.yml\n"),
        "{out}"
    );
    assert!(out.ends_with("::endgroup::\nlint: done\n"), "{out}");
}

#[test]
fn hostile_text_issues_no_second_command() {
    let mut run = run_of(vec![
        finding(Level::Error, Some("a.yml"), HOSTILE),
        finding(Level::Error, None, HOSTILE),
        finding(Level::Error, Some("x\n::error::p,line=9:y.yml"), "d"),
    ]);
    run.findings[1].node = HOSTILE.to_string();
    run.notes = vec![format!("lint: {HOSTILE}")];
    run.verdict = format!("lint: {HOSTILE}");
    let out = github(&run);
    let commands = commands(&out);
    assert_eq!(commands.len(), 3, "{commands:#?}");
    for c in &commands {
        assert!(c.starts_with("::error "), "{c}");
    }
    assert!(
        commands[2].starts_with("::error file=x%0A%3A%3Aerror%3A%3Ap%2Cline=9%3Ay.yml,title="),
        "{}",
        commands[2]
    );
    // Unescaped, the message is the text that went in: the percent sign was escaped too.
    let message = commands[0].splitn(3, "::").nth(2).unwrap();
    let read = message
        .replace("%0D", "\r")
        .replace("%0A", "\n")
        .replace("%25", "%");
    assert!(read.starts_with(HOSTILE), "{read:?}");
}

#[test]
fn the_old_command_form_is_defused_past_characters_that_do_not_print() {
    assert_eq!(log_text("a ##[error]b"), "a ## [error]b");
    assert_eq!(
        log_text("#\u{200b}#\u{200b}[error]b"),
        "#\u{200b}#\u{200b} [error]b"
    );
    // Ordinary brackets are left alone.
    assert_eq!(log_text("# [a](b) #[test]"), "# [a](b) #[test]");
    assert_eq!(log_text("a\r\nb\u{1b}[31m"), "a\\r\\nb\\u{1b}[31m");
}

#[test]
fn a_finding_with_no_file_names_its_subject_and_claims_no_file() {
    let out = github(&run_of(vec![finding(
        Level::Warning,
        None,
        "`fixed` is not a verb",
    )]));
    assert_eq!(
        commands(&out),
        [
            "::warning title=dangling-edge%3A Edge pointing at nothing::abc1234: `fixed` is not a \
          verb%0A%0AIt asserts a relationship to something that is not there."
        ]
    );
}

#[test]
fn a_baselined_finding_says_so_and_follows_the_ones_that_are_new() {
    let mut old = finding(Level::Notice, Some("old.yml"), "d");
    old.baselined = true;
    let run = run_of(vec![
        old,
        finding(Level::Notice, Some("info.yml"), "d"),
        finding(Level::Error, Some("new.yml"), "d"),
    ]);
    let out = github(&run);
    let commands = commands(&out);
    assert!(commands[0].starts_with("::error file=new.yml,"), "{out}");
    assert!(commands[1].starts_with("::notice file=info.yml,"), "{out}");
    assert!(
        commands[2]
            .starts_with("::notice file=old.yml,title=dangling-edge (already in the baseline)"),
        "{out}"
    );
    assert!(
        out.contains("\nbaselined [dangling-edge] old.yml: d\n"),
        "{out}"
    );
}

#[test]
fn passing_the_limit_is_reported_in_the_log_and_in_an_annotation() {
    let many = |n: usize, level| -> Vec<Finding> {
        (0..n)
            .map(|i| finding(level, Some(&format!("{i}.yml")), "d"))
            .collect()
    };
    let at = github(&run_of(many(10, Level::Error)));
    assert!(!at.contains("GitHub keeps"), "{at}");
    assert_eq!(commands(&at).len(), 10);

    let mut findings = many(11, Level::Error);
    findings.extend(many(10, Level::Notice));
    let out = github(&run_of(findings));
    let said = "10 of 11 error(s), 0 of 0 warning(s), 9 of 10 notice(s). Every finding is in";
    let commands = commands(&out);
    // Every finding still has its command. The runner does the dropping.
    assert_eq!(commands.len(), 22);
    assert!(commands[0].starts_with("::notice "), "{}", commands[0]);
    assert!(commands[0].contains(said), "{}", commands[0]);
    assert!(
        out.lines()
            .any(|l| l.starts_with("lint: ") && l.contains(said)),
        "{out}"
    );
}

#[test]
fn an_error_is_annotated_and_keeps_the_exit_code() {
    let no = || anyhow::bail!("no");
    let failed = || Err(crate::report::GateFailed::saying("no").into());
    let code = |e: &anyhow::Error| (crate::report::exit_code(e), e.to_string());

    let e = reported(GateFormat::Github, no).unwrap_err();
    assert!(crate::report::already_reported(&e));
    assert_eq!(code(&e).0, 2);
    let e = reported(GateFormat::Github, failed).unwrap_err();
    assert!(crate::report::already_reported(&e));
    assert_eq!(code(&e).0, 1);

    let e = reported(GateFormat::Sarif, no).unwrap_err();
    assert_eq!(code(&e), (2, "no".to_string()));
    let e = reported(GateFormat::Sarif, failed).unwrap_err();
    assert_eq!(code(&e), (1, "no".to_string()));
}

#[test]
fn a_path_is_a_uri_reference() {
    assert_eq!(
        uri_path("a b/c#d?é:%.yml"),
        "a%20b/c%23d%3F%C3%A9%3A%25.yml"
    );
}

#[test]
fn sarif_text_quotes_a_link_and_does_not_make_one() {
    assert_eq!(sarif_text("[x](1)"), "[x\\](1)");
    assert_eq!(sarif_text("a[0]"), "a[0]");
}

/// A forge reads a path from the top of the repository, and a directory's name may start with a
/// space (#2952).
#[cfg(unix)]
#[test]
fn a_directory_that_starts_with_a_space_is_kept_in_a_placed_path() {
    let tmp = tempfile::tempdir().unwrap();
    crate::git::fixture::init(tmp.path());
    let root = &tmp.path().join(" sub");
    crate::git::fixture::write(root, "a.yml", "class: concept\n");
    let placed = Placer::new(root).place("a.yml");
    assert_eq!(placed.as_deref(), Some(" sub/a.yml"));
}
