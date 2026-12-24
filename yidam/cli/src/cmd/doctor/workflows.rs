//! Whether this binary has every command the repository's workflows call (#2601).
//!
//! The workflows are the owner's from genesis, and a re-vendor rewrites only the marked
//! region of `ci.yml`, so a command removed here is still spelled there until a job fails.
//! [`crate::workflow_calls`] reads them; this words what it found.
//!
//! **A `warn` and never a `fail`.** A workflow installs its own `yidam`, which may be a
//! version that has the command this one lacks, so the finding says what is true here and
//! leaves the comparison to the reader.

use std::path::Path;

use super::Answer;
use crate::workflow_calls::{scan, Skipped, Unknown};

const DIR: &str = ".github/workflows";

fn place(file: &str, line: Option<usize>) -> String {
    match line {
        Some(line) => format!("{DIR}/{file}:{line}"),
        None => format!("{DIR}/{file}"),
    }
}

fn finding(u: &Unknown) -> String {
    let at = place(&u.file, u.line);
    if let Some(flag) = &u.flag {
        return format!("`{at}` passes `{flag}`, which `{}` does not take", u.called);
    }
    let now = match u.renamed {
        Some(Some(new)) => format!(" — now `yidam {new}`"),
        Some(None) => " — removed, with no replacement".to_string(),
        None => String::new(),
    };
    format!("`{at}` calls `{}`{now}", u.called)
}

/// What was left unjudged, so an `ok` does not claim more than was read.
fn unread(skipped: &[Skipped]) -> String {
    if skipped.is_empty() {
        return String::new();
    }
    let places: Vec<String> = skipped
        .iter()
        .map(|s| format!("{}: {}", place(&s.file, s.line), s.why))
        .collect();
    format!("; not read, so not judged: {}", places.join(", "))
}

pub(super) fn check_workflows(root: &Path, tree: &clap::Command) -> Answer {
    let found = scan(&root.join(DIR), tree);
    if found.files.is_empty() {
        return Answer::skipped(format!("no workflow in `{DIR}/`"));
    }
    if found.unknown.is_empty() {
        return Answer::ok(format!(
            "{} `yidam` call(s) in {} workflow(s), none this binary lacks{}",
            found.calls,
            found.files.len(),
            unread(&found.skipped),
        ));
    }
    let findings: Vec<String> = found.unknown.iter().map(finding).collect();
    Answer::warn(
        format!(
            "yidam {} does not have what is called here: {}{}",
            env!("CARGO_PKG_VERSION"),
            findings.join("; "),
            unread(&found.skipped),
        ),
        Some(
            "change the call to match the yidam the workflow installs — a re-vendor does not \
             rewrite these lines",
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::doctor::Verdict;
    use clap::Command;

    fn tree() -> Command {
        Command::new("yidam")
            .subcommand(Command::new("embed"))
            .subcommand(Command::new("index").subcommand(Command::new("build")))
    }

    fn repo(run: Option<&str>) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        if let Some(run) = run {
            let workflows = dir.path().join(DIR);
            std::fs::create_dir_all(&workflows).unwrap();
            std::fs::write(
                workflows.join("index.yml"),
                format!("jobs:\n  a:\n    steps:\n      - run: {run}\n"),
            )
            .unwrap();
        }
        dir
    }

    #[test]
    fn a_repository_with_no_workflows_has_nothing_to_report() {
        let answer = check_workflows(repo(None).path(), &tree());
        assert_eq!(answer.verdict, Verdict::Skipped);
    }

    #[test]
    fn a_command_this_binary_lacks_is_a_warning_naming_the_line_and_the_new_spelling() {
        let answer = check_workflows(repo(Some("yidam index-build")).path(), &tree());
        assert_eq!(answer.verdict, Verdict::Warn);
        for part in [
            "`.github/workflows/index.yml:4` calls `yidam index-build`",
            "now `yidam index build`",
            env!("CARGO_PKG_VERSION"),
        ] {
            assert!(answer.detail.contains(part), "{}", answer.detail);
        }
        assert!(answer.remedy.unwrap().contains("the workflow installs"));
    }

    #[test]
    fn a_call_that_cannot_be_read_is_named_beside_the_ok() {
        let answer = check_workflows(repo(Some("yidam $cmd")).path(), &tree());
        assert_eq!(answer.verdict, Verdict::Ok);
        assert!(
            answer.detail.contains(".github/workflows/index.yml:4: "),
            "{}",
            answer.detail
        );
    }
}
