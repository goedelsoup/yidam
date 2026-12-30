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

/// Does this repository's pin predate a one-time migration this binary no longer carries
/// (#2702)?
///
/// A lift is removed twelve minor releases after the one that introduced it, and a corpus
/// pinned before the removal may never have run it. The binary that could is gone from this
/// install, so the answer names the last release that carries each: that is the release to
/// upgrade through. Read from `.yidam.toml`'s `release`, offline, like every other answer here.
///
/// A **Warn**, since this cannot tell a corpus that ran the lift from one that did not: the
/// shape it lifted from is what the removed code knew how to read.
pub(super) fn check_retired(root: &Path) -> Answer {
    retired_at(root, crate::cmd::migrate_lifts::RETIRED)
}

fn retired_at(root: &Path, retired: &[crate::cmd::migrate_lifts::Retired]) -> Answer {
    if retired.is_empty() {
        return Answer::ok("this binary carries every one-time migration a release has had");
    }
    let pin = crate::provenance::Pin::at(root).and_then(|pin| pin.release);
    let Some(pin) = pin else {
        return Answer::ok(format!(
            "{MANIFEST} records no `release` to hold to the migrations this binary has dropped"
        ));
    };
    let pin = crate::provenance::base_release(&pin);
    let left = crate::cmd::migrate_lifts::passed_over(pin, retired);
    if left.is_empty() {
        return Answer::ok(format!(
            "pinned to {pin}, past the last release of every migration this binary has dropped"
        ));
    }
    let named: Vec<String> = left
        .iter()
        .map(|r| {
            format!(
                "`{}` (introduced in {}, last carried in {})",
                r.name, r.introduced, r.last_carried_in
            )
        })
        .collect();
    let steps: Vec<String> = left
        .iter()
        .map(|r| {
            format!(
                "install {} and run its `{}` migration",
                r.last_carried_in, r.name
            )
        })
        .collect();
    Answer::warn(
        format!(
            "pinned to {pin}, and this binary no longer carries {}",
            named.join("; ")
        ),
        Some(&format!(
            "if this corpus has not run {}: {}, committing each, before it is upgraded further. \
             `yidam migrate --help` in that release names the command",
            if left.len() == 1 { "it" } else { "them" },
            steps.join(", then ")
        )),
    )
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

    use crate::cmd::migrate_lifts::Retired;

    const GONE: &[Retired] = &[
        Retired {
            name: "references",
            introduced: "cli/v0.12.0",
            last_carried_in: "cli/v0.38.0",
        },
        Retired {
            name: "pins",
            introduced: "cli/v0.27.0",
            last_carried_in: "cli/v0.40.1",
        },
    ];

    /// A corpus whose `.yidam.toml` pins `release`.
    fn pinned_to(release: &str) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let manifest = format!(
            "[yidam]\norigin = \"https://example.test/yidam\"\ncommit = \"{}\"\nrelease = \"{release}\"\n",
            "a".repeat(40)
        );
        std::fs::write(tmp.path().join(MANIFEST), manifest).unwrap();
        tmp
    }

    /// **The upgrade path.** A corpus pinned before a lift was removed is told the release that
    /// last carried it, which is the one to install first.
    #[test]
    fn a_corpus_older_than_a_retired_lift_is_told_the_release_to_install() {
        let tmp = pinned_to("cli/v0.20.0+3");
        let a = retired_at(tmp.path(), GONE);
        assert_eq!(a.verdict, Verdict::Warn);
        assert!(
            a.detail.starts_with("pinned to cli/v0.20.0, and"),
            "{}",
            a.detail
        );
        assert!(
            a.detail
                .contains("`references` (introduced in cli/v0.12.0, last carried in cli/v0.38.0)"),
            "{}",
            a.detail
        );
        let remedy = a.remedy.unwrap();
        assert!(
            remedy.contains(
                "install cli/v0.38.0 and run its `references` migration, then install \
                 cli/v0.40.1 and run its `pins` migration"
            ),
            "{remedy}"
        );
    }

    /// Only the lifts the pinned release still carried are named.
    #[test]
    fn a_corpus_past_one_removal_is_told_of_the_other_alone() {
        let tmp = pinned_to("cli/v0.39.0");
        let a = retired_at(tmp.path(), GONE);
        assert_eq!(a.verdict, Verdict::Warn);
        assert!(!a.detail.contains("references"), "{}", a.detail);
        assert!(a
            .remedy
            .unwrap()
            .starts_with("if this corpus has not run it: install cli/v0.40.1"));
    }

    #[test]
    fn a_corpus_past_every_removal_or_with_no_release_is_ok() {
        let tmp = pinned_to("cli/v0.41.0");
        assert_eq!(retired_at(tmp.path(), GONE).verdict, Verdict::Ok);
        let bare = tempfile::tempdir().unwrap();
        assert_eq!(retired_at(bare.path(), GONE).verdict, Verdict::Ok);
    }

    /// Nothing has been retired yet, so the shipped check has nothing to say of any pin.
    #[test]
    fn a_binary_that_has_dropped_nothing_is_ok() {
        let tmp = pinned_to("cli/v0.2.0");
        assert_eq!(retired_at(tmp.path(), &[]).verdict, Verdict::Ok);
    }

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
