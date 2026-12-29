//! Whether this binary has every command the repository's workflows call (#2601).
//!
//! The workflows are the owner's from genesis, and a re-vendor rewrites only the marked
//! region of `ci.yml`, so a command removed here is still spelled there until a job fails.
//! [`crate::workflow_calls`] reads them; this words what it found.
//!
//! **A `warn` and never a `fail`.** A workflow installs its own `yidam`, which may be a
//! version that has the command this one lacks, so the finding says what is true here and
//! leaves the comparison to the reader.
//!
//! The same row names a workflow that declares no `permissions:` (#3115). Its jobs run with
//! the repository's default token, which the owner may have left able to write, and the
//! scaffold's `ci.yml` shipped without one until cli/v0.38.0. The line sits above `jobs:`,
//! outside the region a re-vendor rewrites, so a repository made before then keeps the gap
//! until somebody is told.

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

/// Whether a workflow says what its token may do: at the top, or on every job.
///
/// A workflow with no job runs nothing, and one that is not a mapping is not judged here.
fn declares_permissions(workflow: &yidam_core::yaml::Value) -> bool {
    if workflow.get("permissions").is_some() {
        return true;
    }
    match workflow.get("jobs").and_then(|jobs| jobs.as_mapping()) {
        Some(jobs) => jobs.values().all(|job| job.get("permissions").is_some()),
        None => true,
    }
}

/// The workflows among `files` that declare no permissions. One that cannot be read or parsed
/// is left out: the runner refuses it before any token is issued.
fn undeclared(dir: &Path, files: &[String]) -> Vec<String> {
    files
        .iter()
        .filter(|file| {
            std::fs::read_to_string(dir.join(file))
                .ok()
                .and_then(|text| yidam_core::yaml::from_str(&text).ok())
                .is_some_and(|workflow| !declares_permissions(&workflow))
        })
        .cloned()
        .collect()
}

const CALL_REMEDY: &str = "change the call to match the yidam the workflow installs — a \
                           re-vendor does not rewrite these lines";
const PERMISSIONS_REMEDY: &str = "add `permissions:` holding `contents: read` above `jobs:`, \
                                  and give a job more only where it needs it — a re-vendor \
                                  does not write that line";

pub(super) fn check_workflows(root: &Path, tree: &clap::Command) -> Answer {
    let dir = root.join(DIR);
    let found = scan(&dir, tree);
    if found.files.is_empty() {
        return Answer::skipped(format!("no workflow in `{DIR}/`"));
    }
    let open = undeclared(&dir, &found.files);
    if found.unknown.is_empty() && open.is_empty() {
        return Answer::ok(format!(
            "{} `yidam` call(s) in {} workflow(s), none this binary lacks, and each declares \
             its token's permissions{}",
            found.calls,
            found.files.len(),
            unread(&found.skipped),
        ));
    }
    let mut detail = Vec::new();
    if !found.unknown.is_empty() {
        let findings: Vec<String> = found.unknown.iter().map(finding).collect();
        detail.push(format!(
            "yidam {} does not have what is called here: {}",
            env!("CARGO_PKG_VERSION"),
            findings.join("; "),
        ));
    }
    if !open.is_empty() {
        let places: Vec<String> = open
            .iter()
            .map(|f| format!("`{}`", place(f, None)))
            .collect();
        detail.push(format!(
            "no `permissions:` in {}, so each job there runs with the repository's default \
             token, which may write",
            places.join(", "),
        ));
    }
    let remedy = match (found.unknown.is_empty(), open.is_empty()) {
        (false, true) => CALL_REMEDY.to_string(),
        (true, _) => PERMISSIONS_REMEDY.to_string(),
        (false, false) => format!("{CALL_REMEDY}; {PERMISSIONS_REMEDY}"),
    };
    Answer::warn(
        format!("{}{}", detail.join("; "), unread(&found.skipped)),
        Some(&remedy),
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
                format!(
                    "permissions:\n  contents: read\njobs:\n  a:\n    steps:\n      - run: {run}\n"
                ),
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
            "`.github/workflows/index.yml:6` calls `yidam index-build`",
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
            answer.detail.contains(".github/workflows/index.yml:6: "),
            "{}",
            answer.detail
        );
    }

    /// #3115: a workflow that declares no permissions is named, and one that declares them
    /// at the top or on every job is not.
    #[test]
    fn a_workflow_that_declares_no_permissions_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let workflows = dir.path().join(DIR);
        std::fs::create_dir_all(&workflows).unwrap();
        let write = |name: &str, text: &str| std::fs::write(workflows.join(name), text).unwrap();
        let step = "    steps:\n      - run: yidam embed\n";
        write("ci.yml", &format!("jobs:\n  a:\n{step}"));
        write(
            "half.yml",
            &format!("jobs:\n  a:\n    permissions: {{}}\n{step}  b:\n{step}"),
        );
        write(
            "each.yml",
            &format!("jobs:\n  a:\n    permissions:\n      contents: read\n{step}"),
        );
        write(
            "top.yml",
            &format!("permissions: read-all\njobs:\n  a:\n{step}"),
        );
        write("broken.yml", "jobs: [\n");

        let answer = check_workflows(dir.path(), &tree());
        assert_eq!(answer.verdict, Verdict::Warn);
        assert!(
            answer.detail.starts_with(
                "no `permissions:` in `.github/workflows/ci.yml`, `.github/workflows/half.yml`, \
                 so each job there"
            ),
            "{}",
            answer.detail
        );
        for declared in ["each.yml", "top.yml"] {
            assert!(!answer.detail.contains(declared), "{}", answer.detail);
        }
        // A file the runner would refuse is not judged, and the scan already says so.
        assert!(
            answer
                .detail
                .contains("not judged: .github/workflows/broken.yml"),
            "{}",
            answer.detail
        );
        let remedy = answer.remedy.unwrap();
        assert!(remedy.contains("contents: read"), "{remedy}");
        assert!(!remedy.contains("the workflow installs"), "{remedy}");

        // Both findings in one answer, each with its remedy.
        write(
            "index.yml",
            "jobs:\n  a:\n    steps:\n      - run: yidam index-build\n",
        );
        let both = check_workflows(dir.path(), &tree());
        assert!(
            both.detail.contains("calls `yidam index-build`"),
            "{}",
            both.detail
        );
        assert!(
            both.detail
                .contains("`.github/workflows/index.yml`, so each job"),
            "{}",
            both.detail
        );
        let remedy = both.remedy.unwrap();
        assert!(
            remedy.contains("the workflow installs") && remedy.contains("contents: read"),
            "{remedy}"
        );
    }

    #[test]
    fn workflows_that_all_declare_permissions_are_ok() {
        let answer = check_workflows(repo(Some("yidam embed")).path(), &tree());
        assert_eq!(answer.verdict, Verdict::Ok);
        assert!(
            answer
                .detail
                .contains("each declares its token's permissions"),
            "{}",
            answer.detail
        );
    }
}
