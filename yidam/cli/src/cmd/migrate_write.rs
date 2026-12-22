//! Writing a restructuring to disk so that a failure partway loses nothing (RFC-0093 §3).
//!
//! A restructuring rewrites, creates and deletes files as one change, and a filesystem has no
//! such operation. So [`perform`] orders its steps by what an interruption between any two of
//! them would leave:
//!
//! 1. The migration record, marked `unfinished: true`, with every file about to change or go
//!    whole under `before:`.
//! 2. Every new text, in full, in a temporary file beside its target. A full disk fails here,
//!    where undoing means deleting temporaries.
//! 3. The temporaries renamed into place, and only then the deletions.
//! 4. The finished record, renamed over the unfinished one.
//!
//! Every original is therefore on disk or in the record at every point, and a record without
//! the mark is one whose migration finished. [`unfinished`] is what reads the mark back: a run
//! that was killed printed nothing, so the next one is what has to say it.

use std::io;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use yidam_core::yaml::Value;

use super::migrate_restructure::FileChange;

/// Called before each step that touches the disk. A test makes one of them fail.
pub(super) type Step<'a> = &'a mut dyn FnMut() -> io::Result<()>;

/// A file to write, repository-relative, and its text.
pub(super) struct Text {
    pub file: String,
    pub text: String,
}

/// The migration record, as it stands while the files are being written and afterwards.
pub(super) struct Record {
    pub file: String,
    pub unfinished: String,
    pub finished: String,
}

/// A text written in full beside the file it will become.
struct Staged {
    temp: PathBuf,
    to: PathBuf,
}

impl Staged {
    fn place(&self) -> io::Result<()> {
        std::fs::rename(&self.temp, &self.to)
    }

    fn discard(&self) {
        let _ = std::fs::remove_file(&self.temp);
    }
}

fn stage(path: &Path, text: &str) -> io::Result<Staged> {
    use io::Write;
    // A rename would replace a symlink rather than write through it.
    let to = match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_symlink() => std::fs::canonicalize(path)?,
        _ => path.to_path_buf(),
    };
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    // Not `.yml` at the end: nothing that walks a corpus may read a half-written one.
    let staged = Staged {
        temp: to.with_file_name(format!(".{name}.migrating")),
        to,
    };
    let write = || -> io::Result<()> {
        let mut f = std::fs::File::create(&staged.temp)?;
        f.write_all(text.as_bytes())?;
        if let Ok(m) = std::fs::metadata(&staged.to) {
            f.set_permissions(m.permissions())?;
        }
        f.sync_all()
    };
    match write() {
        Ok(()) => Ok(staged),
        Err(e) => {
            staged.discard();
            Err(e)
        }
    }
}

/// Write one file whole: it holds its old text or all of the new one, never part of either.
pub(super) fn write_whole(path: &Path, text: &str) -> io::Result<()> {
    let staged = stage(path, text)?;
    staged.place().inspect_err(|_| staged.discard())
}

/// A record in `.yidam/migrations/` that keeps any other migration from running. `migrate`'s refusal
/// prints it whole, and `doctor` prints `what` as its finding and `undo` as the remedy.
pub(crate) struct Blocking {
    /// The record, from the repository root, and what is wrong with it.
    pub(crate) what: String,
    /// What clears it, as whole sentences.
    pub(crate) undo: &'static str,
}

impl std::fmt::Display for Blocking {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}. {}", self.what, self.undo)
    }
}

/// Why no migration may run here: each record in `.yidam/migrations/` whose run stopped partway,
/// or that cannot be read to tell. Empty where every record is a finished one.
///
/// A record that does not read is refused rather than passed over. This writes each one whole, so
/// something else has been at it, and what it can no longer say may be that its run stopped.
pub(crate) fn unfinished(root: &Path) -> Result<Vec<Blocking>> {
    let dir = root.join(".yidam/migrations");
    let reading = || format!("reading {}", dir.display());
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e).with_context(reading),
    };
    let mut names = vec![];
    for entry in entries {
        let name = entry.with_context(reading)?.file_name();
        let name = name.to_string_lossy().into_owned();
        if name.ends_with(".yml") || name.ends_with(".yaml") {
            names.push(name);
        }
    }
    names.sort();
    Ok(names
        .iter()
        .filter_map(|name| {
            let (why, undo) = match finished(&dir.join(name)) {
                Ok(true) => return None,
                Ok(false) => (
                    "is marked `unfinished: true`: that migration stopped partway".to_string(),
                    "The record holds every file the migration was changing or deleting, as it \
                     was, under `before:`. Put those back, delete the record and every file it \
                     lists under `creating:`, and run the migration again",
                ),
                Err(e) => (
                    format!(
                        "does not read as a migration record, so it cannot say whether its \
                         migration finished: {e}"
                    ),
                    "Repair the record, or restore it from git, and run the migration again",
                ),
            };
            Some(Blocking {
                what: format!(".yidam/migrations/{name} {why}"),
                undo,
            })
        })
        .collect())
}

/// Whether the record at `path` is of a run that finished, which is any without the mark. A
/// version that did not write the mark wrote its record last.
fn finished(path: &Path) -> std::result::Result<bool, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let record: Value = yidam_core::yaml::from_str(&text).map_err(|e| e.to_string())?;
    if record.as_mapping().is_none() {
        return Err("it is not a mapping".into());
    }
    match record.get("unfinished") {
        None | Some(Value::Bool(false)) => Ok(true),
        Some(Value::Bool(true)) => Ok(false),
        Some(_) => Err("`unfinished:` is neither true nor false".into()),
    }
}

/// Carry out `changes`, with `record` saying throughout how far that has got. `beside` is
/// written with them: the decision record this migration drafts.
pub(super) fn perform(
    root: &Path,
    changes: &[FileChange],
    beside: Option<&Text>,
    record: &Record,
    step: Step,
) -> Result<()> {
    let at = root.join(&record.file);
    let failed = |e: io::Error, what: &str| anyhow!("{what}: {e}. Nothing was migrated");
    step()
        .and_then(|()| write_whole(&at, &record.unfinished))
        .map_err(|e| failed(e, &format!("writing {}", record.file)))?;

    let texts = changes
        .iter()
        .filter_map(|c| Some((&c.file, c.now.as_ref()?)))
        .chain(beside.map(|t| (&t.file, &t.text)));
    let mut staged = vec![];
    for (file, text) in texts.chain([(&record.file, &record.finished)]) {
        match step().and_then(|()| stage(&root.join(file), text)) {
            Ok(s) => staged.push(s),
            Err(e) => {
                staged.iter().for_each(Staged::discard);
                let _ = std::fs::remove_file(&at);
                return Err(failed(e, &format!("writing {file}")));
            }
        }
    }

    place(root, changes, &staged, step).map_err(|e| {
        staged.iter().for_each(Staged::discard);
        anyhow!(
            "stopped partway: {e}. {} is marked `unfinished: true` and holds every file this was \
             changing or deleting, as it was, under `before:`. Put those back, delete the record \
             and every file it lists under `creating:`, and run the migration again",
            record.file
        )
    })
}

/// Everything from the first change to an existing file on. The last of `staged` is the
/// finished record, which goes last.
fn place(root: &Path, changes: &[FileChange], staged: &[Staged], step: Step) -> io::Result<()> {
    let Some((record, files)) = staged.split_last() else {
        return Ok(());
    };
    for s in files {
        step()?;
        s.place()?;
    }
    for gone in changes.iter().filter(|c| c.now.is_none()) {
        step()?;
        std::fs::remove_file(root.join(&gone.file))
            .map_err(|e| io::Error::new(e.kind(), format!("deleting {}: {e}", gone.file)))?;
    }
    step()?;
    record.place()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const RECORD: &str = ".yidam/migrations/remove-x.yml";

    fn change(file: &str, was: Option<&str>, now: Option<&str>) -> FileChange {
        FileChange {
            file: file.into(),
            was: was.map(String::from),
            now: now.map(String::from),
        }
    }

    /// One file rewritten, one moved with its deletion listed first, one deleted outright.
    fn changes() -> Vec<FileChange> {
        vec![
            change("old/a.yml", Some("a: -0.00920 # twice\n"), None),
            change("new/a.yml", None, Some("a: -0.00920 # twice\nb: 1\n")),
            change("kept.yml", Some("k: 1\n"), Some("k: 2\n")),
            change("gone.yml", Some("g: \"tab\\t\"\r\n# end"), None),
        ]
    }

    fn record() -> Record {
        let before: BTreeMap<&str, &str> = BTreeMap::from([
            ("old/a.yml", "a: -0.00920 # twice\n"),
            ("kept.yml", "k: 1\n"),
            ("gone.yml", "g: \"tab\\t\"\r\n# end"),
        ]);
        let before = yidam_core::yaml::to_string(&before).unwrap();
        Record {
            file: RECORD.into(),
            unfinished: format!(
                "unfinished: true\nbefore:\n{}",
                before
                    .lines()
                    .map(|l| format!("  {l}\n"))
                    .collect::<String>()
            ),
            finished: "summary: done\n".into(),
        }
    }

    fn corpus() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        for c in changes() {
            if let Some(was) = c.was {
                write_whole(&tmp.path().join(&c.file), &was).unwrap();
            }
        }
        tmp
    }

    /// What must hold however far it got.
    fn nothing_is_lost(root: &Path, when: &str) {
        let text = std::fs::read_to_string(root.join(RECORD)).ok();
        let held = text.as_deref().map(|t| {
            yidam_core::yaml::from_str::<Value>(t)
                .unwrap_or_else(|e| panic!("{when}: a torn record: {e}\n{t}"))
        });
        let unfinished = held.as_ref().is_some_and(|h| h.get("unfinished").is_some());
        for c in changes() {
            let there = std::fs::read_to_string(root.join(&c.file)).ok();
            assert!(
                there == c.was || there == c.now,
                "{when}: {} is torn: {there:?}",
                c.file
            );
            if held.is_some() && !unfinished {
                assert_eq!(there, c.now, "{when}: the record claims it finished");
            }
            let Some(was) = c.was else { continue };
            let kept = held
                .as_ref()
                .and_then(|h| h.get("before")?.get(c.file.as_str())?.as_str());
            assert!(
                there.as_ref() == Some(&was) || !unfinished || kept == Some(&was),
                "{when}: {} is on disk nowhere and in no record",
                c.file
            );
            if held.is_none() {
                assert_eq!(there, Some(was), "{when}: changed with no record");
            }
        }
    }

    fn temporaries(root: &Path) -> Vec<PathBuf> {
        walkdir::WalkDir::new(root)
            .into_iter()
            .filter_map(Result::ok)
            .map(|e| e.into_path())
            .filter(|p| p.extension().is_some_and(|x| x == "migrating"))
            .collect()
    }

    fn steps() -> usize {
        let tmp = corpus();
        let mut n = 0;
        let mut count = || {
            n += 1;
            Ok(())
        };
        perform(tmp.path(), &changes(), None, &record(), &mut count).unwrap();
        nothing_is_lost(tmp.path(), "finished");
        assert!(temporaries(tmp.path()).is_empty());
        let text = std::fs::read_to_string(tmp.path().join(RECORD)).unwrap();
        assert_eq!(text, "summary: done\n");
        n
    }

    #[test]
    fn a_step_that_fails_loses_nothing_and_claims_nothing() {
        let all = steps();
        // The record, three stagings, two placings, two deletions, the finished record.
        assert_eq!(all, 9);
        for at in 1..=all {
            let tmp = corpus();
            let mut n = 0;
            let mut fail = || {
                n += 1;
                match n == at {
                    true => Err(io::Error::other("no space left on device")),
                    false => Ok(()),
                }
            };
            let err = perform(tmp.path(), &changes(), None, &record(), &mut fail)
                .unwrap_err()
                .to_string();
            let when = format!("failed at step {at}");
            nothing_is_lost(tmp.path(), &when);
            assert!(temporaries(tmp.path()).is_empty(), "{when}");
            let recorded = tmp.path().join(RECORD).exists();
            assert_eq!(recorded, at > 4, "{when}: {err}");
            assert_eq!(err.contains("Nothing was migrated"), at <= 4, "{err}");
            assert_eq!(err.contains("`before:`"), at > 4, "{err}");
        }
    }

    #[test]
    fn a_kill_between_any_two_steps_loses_nothing() {
        for at in 1..=steps() {
            let tmp = corpus();
            let mut n = 0;
            // Unwinds past every cleanup, which is what a kill skips.
            let mut kill = || {
                n += 1;
                if n == at {
                    std::panic::resume_unwind(Box::new("killed"));
                }
                Ok(())
            };
            let run = std::panic::AssertUnwindSafe(|| {
                perform(tmp.path(), &changes(), None, &record(), &mut kill)
            });
            assert!(std::panic::catch_unwind(run).is_err());
            nothing_is_lost(tmp.path(), &format!("killed at step {at}"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_rewrite_keeps_the_mode_and_writes_through_a_link() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("real.yml");
        std::fs::write(&real, "a: 1\n").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o640)).unwrap();
        let link = tmp.path().join("link.yml");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write_whole(&link, "a: 2\n").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "a: 2\n");
        let mode = std::fs::metadata(&real).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
    }

    /// What each text left in `.yidam/migrations/` does to the next run.
    #[test]
    fn a_record_blocks_unless_it_reads_as_finished() {
        let blocks = |name: &str, text: &[u8]| {
            let tmp = tempfile::tempdir().unwrap();
            let dir = tmp.path().join(".yidam/migrations");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(name), text).unwrap();
            let found = unfinished(tmp.path()).unwrap();
            found.iter().map(Blocking::to_string).collect::<Vec<_>>()
        };
        // As every version before the mark wrote one, and as this one does.
        let old = "# One ontology migration, as performed.\noperation: class-rename\n\
                   summary: a to b\nfiles:\n- x.yml\nedits: 1\nmoves: 0\n";
        assert!(blocks("a.yml", old.as_bytes()).is_empty());
        assert!(blocks("a.yml", b"unfinished: false\noperation: retire\n").is_empty());
        // The mark counts where it is a key, and not where a value quotes it.
        let quoting = b"operation: retire\nremoved:\n  a: ['unfinished: true']\n";
        assert!(blocks("a.yml", quoting).is_empty());
        assert!(blocks("README.md", b"unfinished: true\n").is_empty());
        assert!(blocks(".a.yml.migrating", b"unfinished: true\n").is_empty());

        for name in ["a.yml", "a.yaml"] {
            let why = blocks(name, b"unfinished: true\noperation: retire\n");
            assert_eq!(why.len(), 1);
            let marked = format!(".yidam/migrations/{name} is marked `unfinished: true`");
            assert!(why[0].starts_with(&marked), "{why:?}");
            assert!(why[0].contains("partway. The record holds"), "{why:?}");
        }
        for unreadable in [
            &b"<<<<<<< HEAD\nunfinished: true\n=======\n"[..],
            b"unfinished: true\nbefore: {\n",
            b"unfinished: 'true'\n",
            b"",
            b"operation: \xff\xfe\n",
        ] {
            let why = blocks("a.yml", unreadable);
            assert_eq!(why.len(), 1, "{unreadable:?}");
            assert!(why[0].contains("cannot say whether"), "{why:?}");
        }
        assert!(unfinished(tempfile::tempdir().unwrap().path())
            .unwrap()
            .is_empty());
    }
}
