use super::*;

/// Did every `yidam migrate` that started also finish (#2550)?
///
/// A run that was killed prints nothing, and `migrate`'s own refusal is heard only by whoever runs
/// it next. Until then the corpus is part old and part new, which is a **Fail**: wrong now, whether
/// or not anyone means to migrate again. The records are read by the refusal's own reader, so the
/// two cannot come apart.
///
/// Not a `lint` check: that judges what the corpus says, and this is a command that was stopped.
pub(super) fn check_migration(root: &Path) -> Answer {
    let blocking = match crate::cmd::migrate_write::unfinished(root) {
        Err(e) => return Answer::fail(format!("{e:#}"), None),
        Ok(blocking) => blocking,
    };
    if blocking.is_empty() {
        return Answer::ok("no unfinished migration recorded");
    }
    let what: Vec<&str> = blocking.iter().map(|b| b.what.as_str()).collect();
    // Two stopped runs are undone the same way, so each way is said once.
    let mut undo: Vec<&str> = vec![];
    for b in &blocking {
        if !undo.contains(&b.undo) {
            undo.push(b.undo);
        }
    }
    Answer::fail(what.join("; "), Some(&undo.join(". ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(records: &[(&str, &str)]) -> Answer {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".yidam/migrations");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, text) in records {
            std::fs::write(dir.join(name), text).unwrap();
        }
        check_migration(tmp.path())
    }

    const STOPPED: &str = "unfinished: true\noperation: retire\n";

    #[test]
    fn no_record_or_a_finished_one_is_ok() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(check_migration(tmp.path()).verdict, Verdict::Ok);
        assert_eq!(
            with(&[("a.yml", "operation: retire\n")]).verdict,
            Verdict::Ok
        );
    }

    #[test]
    fn a_records_directory_that_cannot_be_read_is_not_ok() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".yidam")).unwrap();
        std::fs::write(tmp.path().join(".yidam/migrations"), "").unwrap();
        assert_eq!(check_migration(tmp.path()).verdict, Verdict::Fail);
    }

    #[test]
    fn every_blocking_record_is_named_and_each_remedy_said_once() {
        let a = with(&[
            ("a.yml", STOPPED),
            ("b.yml", "operation: retire\n"),
            ("c.yml", STOPPED),
            ("d.yml", "unfinished: maybe\n"),
        ]);
        assert_eq!(a.verdict, Verdict::Fail);
        for name in ["a.yml", "c.yml", "d.yml"] {
            assert!(a.detail.contains(name), "{}", a.detail);
        }
        assert!(!a.detail.contains("b.yml"), "{}", a.detail);
        let remedy = a.remedy.unwrap();
        assert_eq!(remedy.matches("Put those back").count(), 1, "{remedy}");
        assert_eq!(remedy.matches("Repair the record").count(), 1, "{remedy}");
    }
}
