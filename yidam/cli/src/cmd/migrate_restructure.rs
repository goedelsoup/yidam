//! What the restructuring migrations share: planned file changes, and the decision record.
//!
//! A rename or a retype replaces spans of lines, so its plan is a list of
//! [`Edit`](super::rename::Edit)s. A restructuring (RFC-0093) creates files, deletes runs of
//! lines and may delete files, which that shape cannot express. Its plan holds each file's
//! text before and after, and [`apply`] writes the second only while the first still holds.
//!
//! The decision half is every class change's, the renames included. GRAPH.md asks that a
//! migration record and a decision record be read together, and in 182 commits touching a
//! class file no corpus wrote the pair (RFC-0093 §3).

use anyhow::Result;
use std::path::Path;

use yidam_core::yaml::Value;

use super::migrate::{MigrateReport, Operation};

/// One file as a plan read it and as it leaves it. `None` is a file that does not exist.
#[derive(Debug, Clone)]
pub struct FileChange {
    /// Repository-relative.
    pub file: String,
    pub was: Option<String>,
    pub now: Option<String>,
}

/// The decision record a class change belongs to.
#[derive(Debug, Clone, serde::Serialize)]
pub struct DecisionNote {
    pub id: String,
    /// Repository-relative.
    pub file: String,
    /// Whether this migration drafts it. False for one that already exists.
    pub drafted: bool,
}

/// Write every planned change, or nothing: `blocked` is filled where a file is no longer what
/// the plan read. Returns the files written.
pub(crate) fn apply(root: &Path, report: &mut MigrateReport) -> Result<Vec<String>> {
    for c in &report.changes {
        if read(root, &c.file)? != c.was {
            report.blocked.push(format!(
                "{}: changed since it was planned, so nothing was written",
                c.file
            ));
        }
    }
    if !report.blocked.is_empty() {
        return Ok(vec![]);
    }
    for c in &report.changes {
        let path = root.join(&c.file);
        match &c.now {
            Some(text) => {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&path, text)?;
            }
            None => std::fs::remove_file(&path)?,
        }
    }
    // A class that is gone leaves no directory: an empty one reads as a class with no
    // instances. Anything still in it stays, and the directory with it.
    for c in report.changes.iter().filter(|c| c.now.is_none()) {
        if let Some(class) = c.file.strip_suffix(".ont.yml") {
            let _ = std::fs::remove_dir(root.join(class));
        }
    }
    Ok(report.changes.iter().map(|c| c.file.clone()).collect())
}

/// A file's text, or `None` where there is no file. Any other failure is an error: read as
/// absence, it would let a plan overwrite a file it could not see.
fn read(root: &Path, file: &str) -> Result<Option<String>> {
    match std::fs::read_to_string(root.join(file)) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(anyhow::Error::new(e).context(format!("reading {file}"))),
    }
}

/// Name the decision record this migration belongs to: the one asked for, or a draft.
///
/// `stem` is the migration record's, so the pair is found together in a listing. A record
/// already at that name is somebody's argument, or an earlier run's draft that somebody may
/// have filled in, and it is cited rather than written over.
pub(crate) fn decide(
    root: &Path,
    op: &Operation,
    named: Option<&str>,
    stem: &str,
    report: &mut MigrateReport,
) {
    if !op.changes_a_class() {
        if named.is_some() {
            report.blocked.push(format!(
                "`--decision` names why a class changed, and `{}` changes no class",
                op.kind()
            ));
        }
        return;
    }
    let dir = crate::paths::yidam_decisions_dir(root);
    let found = |id: &str| super::decisions::find_decision(&dir, id);
    if let Some(id) = named {
        match found(id) {
            Some(file) => {
                report.decision = Some(DecisionNote {
                    id: id.to_string(),
                    file,
                    drafted: false,
                });
            }
            None => report.blocked.push(format!(
                "`{id}` is no decision record in .yidam/decisions/ — write it first, or leave \
                 `--decision` out and one is drafted"
            )),
        }
        return;
    }
    let file = format!(".yidam/decisions/{stem}.yml");
    let existing = found(stem).or_else(|| root.join(&file).exists().then(|| file.clone()));
    report.decision = Some(DecisionNote {
        id: stem.to_string(),
        drafted: existing.is_none(),
        file: existing.unwrap_or(file),
    });
}

/// Write the draft [`decide`] planned, once the migration itself is written.
pub(crate) fn write_draft(root: &Path, record: &str, report: &MigrateReport) -> Result<()> {
    let Some(d) = report.decision.as_ref().filter(|d| d.drafted) else {
        return Ok(());
    };
    let path = root.join(&d.file);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, draft(&d.id, record, report))?;
    Ok(())
}

/// The drafted record. It states what was done, which the command knows, and leaves the
/// rationale `[open]`, which it cannot know.
fn draft(id: &str, record: &str, report: &MigrateReport) -> String {
    let summary = token(&format!(
        "Ontology change, `{}`: {}.",
        report.operation, report.summary
    ));
    format!(
        "id: {id}\n\
         summary: {summary}\n\
         context: |\n  \
           Drafted by `yidam migrate`, which performed the change and wrote `{record}`.\n\
         decision: |\n  \
           `{}`: {}.\n\
         rationale: |\n  \
           [open] Nobody has written why yet. `yidam migrate` knows what changed and not why:\n  \
           say what the class got wrong, and what else was considered.\n",
        report.operation, report.summary
    )
}

/// `value` as a YAML scalar on one line that reads back as exactly that text.
pub(super) fn token(value: &str) -> String {
    super::migrate::yaml_token(value)
}

/// Whether `text` reads as `want`: the check every rewritten file passes before it is planned.
pub(super) fn reads_as(text: &str, want: &Value) -> bool {
    yidam_core::yaml::from_str::<Value>(text).is_ok_and(|v| v == *want)
}

/// The half-open run of lines `at..` holds: the key's own line, and the lines of its value.
///
/// `indent` is the key's column. The run ends at the first line at or left of it that is not
/// blank or a comment, a `- ` item in the key's own column excepted, which YAML reads as the
/// key's value. Where the run is a list item itself (`at` opens with `- `), that exception is
/// the next item, and ends it. Blank and comment lines at the end belong to whatever follows them, unless a
/// comment is indented past the key.
pub(super) fn block_end(lines: &[(String, &'static str)], at: usize, indent: usize) -> usize {
    let item = |body: &str| body == "-" || body.starts_with("- ");
    let own = lines.get(at).is_some_and(|(l, _)| item(l.trim_start()));
    let mut end = at + 1;
    for (i, (line, _)) in lines.iter().enumerate().skip(at + 1) {
        let body = line.trim_start();
        let col = line.len() - body.len();
        if body.is_empty() {
            continue;
        }
        if col > indent {
            end = i + 1;
            continue;
        }
        if body.starts_with('#') {
            continue;
        }
        if col == indent && !own && item(body) {
            end = i + 1;
            continue;
        }
        break;
    }
    end
}

/// Remove `from..to`, and one of the two blank lines a removal would leave touching.
pub(super) fn cut(lines: &mut Vec<(String, &'static str)>, from: usize, to: usize) {
    lines.drain(from..to);
    let blank = |i: usize| lines.get(i).is_none_or(|(l, _)| l.trim().is_empty());
    if from > 0 && from < lines.len() && blank(from) && blank(from - 1) {
        lines.remove(from);
    }
}

/// Remove a top-level `key:` line left with nothing under it.
pub(super) fn drop_if_empty(lines: &mut Vec<(String, &'static str)>, key: &str) {
    let Some(at) = lines
        .iter()
        .position(|(l, _)| l.starts_with(key) && super::migrate::opens_block(l, key))
    else {
        return;
    };
    if block_end(lines, at, 0) == at + 1 {
        cut(lines, at, at + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::rename::{join_lines, split_lines};

    #[test]
    fn a_block_ends_before_the_next_key_and_the_comment_above_it() {
        let text = "properties:\n  a:\n    - x\n\n    # inside\n    - y\n  # about b\n  b: 1\n";
        let lines = split_lines(text);
        assert_eq!(block_end(&lines, 1, 2), 6);
        // An item ends at the next one.
        assert_eq!(block_end(&split_lines("- a: 1\n  b: 2\n- a: 3\n"), 0, 0), 2);
        // A list written in its key's own column is still that key's value.
        let lines = split_lines("p:\n  a:\n  - x\n  - y\n  b: 1\n");
        assert_eq!(block_end(&lines, 1, 2), 4);
    }

    #[test]
    fn a_cut_leaves_one_blank_line_and_not_two() {
        let mut lines = split_lines("a\n\nb\n\nc\n");
        cut(&mut lines, 2, 3);
        assert_eq!(join_lines(&lines), "a\n\nc\n");
    }

    #[test]
    fn an_emptied_key_goes_and_a_filled_one_stays() {
        let mut lines = split_lines("class: a\nproperties:\nlinks:\n  - target: x\n");
        drop_if_empty(&mut lines, "properties");
        drop_if_empty(&mut lines, "links");
        assert_eq!(join_lines(&lines), "class: a\nlinks:\n  - target: x\n");
    }
}
