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

use super::migrate::{record_file, record_text, MigrateReport, Operation, Unfinished};
use super::migrate_op::Kind;
use super::migrate_write::{perform, Record, Step, Text};
use crate::yaml_text::{needs_escape, quoted};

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

/// Write every planned change and the records of it, or nothing: `blocked` is filled where a
/// file is no longer what the plan read.
///
/// Uncommitted files do not block it: [`super::migrate_write`] keeps each original on disk or in
/// the record throughout, so nothing here is git's to recover (RFC-0093 §3).
pub(crate) fn apply(root: &Path, kind: Kind, report: &mut MigrateReport) -> Result<()> {
    apply_by(root, kind, report, &mut || Ok(()))
}

fn apply_by(
    root: &Path,
    kind: impl Into<Kind>,
    report: &mut MigrateReport,
    step: Step,
) -> Result<()> {
    let kind = kind.into();
    for c in &report.changes {
        if read(root, &c.file)? != c.was {
            report.blocked.push(format!(
                "{}: changed since it was planned, so nothing was written",
                c.file
            ));
        }
    }
    if !report.blocked.is_empty() {
        return Ok(());
    }
    report.record = record_file(&report.stem);
    let draft = drafted(report);
    let files: Vec<String> = report.changes.iter().map(|c| c.file.clone()).collect();
    let unfinished = Unfinished {
        unfinished: true,
        creating: report
            .changes
            .iter()
            .filter(|c| c.was.is_none())
            .map(|c| c.file.clone())
            .chain(draft.iter().map(|d| d.file.clone()))
            .collect(),
        before: report
            .changes
            .iter()
            .filter_map(|c| Some((c.file.clone(), c.was.clone()?)))
            .collect(),
    };
    let record = Record {
        file: report.record.clone(),
        unfinished: record_text(kind, report, files.clone(), Some(unfinished))?,
        finished: record_text(kind, report, files, None)?,
    };
    perform(root, &report.changes, draft.as_ref(), &record, step)?;
    // A class that is gone leaves no directory: an empty one reads as a class with no
    // instances. Anything still in it stays, and the directory with it.
    remove_emptied(root, report);
    for c in report.changes.iter().filter(|c| c.now.is_none()) {
        if let Some(class) = c.file.strip_suffix(".ont.yml") {
            let _ = std::fs::remove_dir(root.join(class));
        }
    }
    let files: Vec<String> = report.changes.iter().map(|c| c.file.clone()).collect();
    report.finish(root, files);
    Ok(())
}

/// Remove each directory below the corpus that the moves left empty, and no other.
pub(super) fn remove_emptied(root: &Path, report: &MigrateReport) {
    let corpus = Path::new(&report.corpus_dir);
    for m in &report.moves {
        let above = Path::new(&m.from).ancestors().skip(1);
        for dir in above.take_while(|d| *d != corpus && d.starts_with(corpus)) {
            // Refused for one that holds anything, and then so is each above it.
            if std::fs::remove_dir(root.join(dir)).is_err() {
                break;
            }
        }
    }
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
/// It takes the migration record's name, so the pair is found together in a listing. No earlier
/// run has that name, so a decision already at it was written for this one, and it is cited
/// rather than written over.
pub(crate) fn decide(root: &Path, op: &Operation, named: Option<&str>, report: &mut MigrateReport) {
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
    let stem = report.stem.as_str();
    let file = format!(".yidam/decisions/{stem}.yml");
    let existing = found(stem).or_else(|| root.join(&file).exists().then(|| file.clone()));
    report.decision = Some(DecisionNote {
        id: stem.to_string(),
        drafted: existing.is_none(),
        file: existing.unwrap_or(file),
    });
}

/// The draft [`decide`] planned, which cites `report.record`.
pub(super) fn drafted(report: &MigrateReport) -> Option<Text> {
    let d = report.decision.as_ref().filter(|d| d.drafted)?;
    Some(Text {
        file: d.file.clone(),
        text: draft(&d.id, &report.record, report),
    })
}

/// The drafted record. It states what was done, which the command knows, and leaves the
/// rationale `[open]`, which it cannot know.
fn draft(id: &str, record: &str, report: &MigrateReport) -> String {
    let did = format!("`{}`: {}.", report.operation, report.summary);
    let summary = token(&format!("Ontology change, {did}"));
    // A block holds any text but a line break of its own, or a character only an escape can write.
    let decision = match did.contains(needs_escape) {
        true => quoted(&format!("{did}\n")),
        false => format!("|\n  {did}"),
    };
    format!(
        "id: {id}\n\
         summary: {summary}\n\
         context: |\n  \
           Drafted by `yidam migrate`, which performed the change and wrote `{record}`.\n\
         decision: {decision}\n\
         rationale: |\n  \
           [open] Nobody has written why yet. `yidam migrate` knows what changed and not why:\n  \
           say what the class got wrong, and what else was considered.\n"
    )
}

/// `value` as a YAML scalar on one line that reads back as exactly that text.
pub(super) fn token(value: &str) -> String {
    crate::yaml_text::scalar(value)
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
    use crate::cmd::migrate::plan;
    use crate::cmd::migrate_remove::RemoveProperty;
    use crate::cmd::rename::{join_lines, split_lines};
    use std::collections::BTreeMap;

    const COEF: &str =
        "class: reach\nproperties:\n  # by hand\n  coef: -0.00920 # surveyed twice\n  km: 6\n";

    fn reaches() -> (tempfile::TempDir, Operation) {
        let tmp = tempfile::tempdir().unwrap();
        let corpus = tmp.path().join(".yidam/corpus");
        std::fs::create_dir_all(corpus.join("reach")).unwrap();
        let class = "class: reach\ndescription: A reach.\nproperties:\n  - name: coef\n    \
                     type: number\n  - name: km\n    type: number\n";
        std::fs::write(corpus.join("reach.ont.yml"), class).unwrap();
        for name in ["a", "b"] {
            std::fs::write(corpus.join(format!("reach/{name}.yml")), COEF).unwrap();
        }
        let op = Operation::RemoveProperty(RemoveProperty {
            class: "reach".into(),
            property: "coef".into(),
        });
        (tmp, op)
    }

    fn files(root: &Path) -> BTreeMap<String, String> {
        walkdir::WalkDir::new(root.join(".yidam"))
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_file())
            .map(|e| {
                let file = crate::paths::slash(e.path().strip_prefix(root).unwrap());
                (file, std::fs::read_to_string(e.path()).unwrap())
            })
            .collect()
    }

    /// The real record, over a real plan: stopped anywhere, following what it says puts the
    /// corpus back byte for byte.
    #[test]
    fn a_run_that_stops_partway_can_be_put_back_from_its_record() {
        let mut stopped = 0;
        for at in 1.. {
            let (tmp, op) = reaches();
            let root = tmp.path();
            let original = files(root);
            let mut report = plan(root, &root.join(".yidam/corpus"), &op);
            decide(root, &op, None, &mut report);
            assert!(report.blocked.is_empty(), "{:?}", report.blocked);
            let mut n = 0;
            let ran = apply_by(root, &op, &mut report, &mut || {
                n += 1;
                match n == at {
                    true => Err(std::io::Error::other("no space left on device")),
                    false => Ok(()),
                }
            });
            if ran.is_ok() {
                assert!(n < at && report.applied);
                let record = files(root).remove(&report.record).unwrap();
                assert!(!record.contains("unfinished:"), "{record}");
                assert!(!record.contains("before:"), "{record}");
                assert!(
                    record.contains("coef: -0.00920 # surveyed twice"),
                    "{record}"
                );
                assert!(record.contains("# by hand"), "{record}");
                break;
            }
            assert!(!report.applied);
            let mut now = files(root);
            if let Some(record) = now.remove(&report.record) {
                stopped += 1;
                let held: Value = yidam_core::yaml::from_str(&record).unwrap();
                assert_eq!(held.get("unfinished"), Some(&Value::Bool(true)));
                for file in held.get("creating").and_then(Value::as_sequence).unwrap() {
                    now.remove(file.as_str().unwrap());
                }
                for (file, text) in held.get("before").and_then(Value::as_mapping).unwrap() {
                    now.insert(file.as_str().unwrap().into(), text.as_str().unwrap().into());
                }
            }
            assert_eq!(now, original, "stopped at step {at}");
        }
        assert!(stopped > 0, "no step left a record behind");
    }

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
