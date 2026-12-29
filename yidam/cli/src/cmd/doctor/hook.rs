use super::*;

/// Whether a stop hook began and never finished (#2217).
///
/// `yidam hook stop` is scaffolded with a timeout and always exits zero in silence, so Claude
/// Code killing it leaves no trace but a round record that stops advancing. The hook writes a
/// marker before it reads and removes it after; one still here past the timeout is a hook that
/// was killed. A younger marker may be a hook still running, so it is not a finding.
///
/// A hook that stopped reading in time says so once, at that turn, and the round it left keeps
/// the parts it did not read (#2724). That is a finding for as long as the round is the last one.
pub(super) fn check_hook_stop(root: &Path) -> Answer {
    let branch = crate::cmd::propose::write::current_branch(root);
    match crate::cmd::cycle::round::started_age_secs(root, branch.as_deref()) {
        None => match crate::cmd::cycle::round::load(root, branch.as_deref()) {
            Ok(Some(round)) if !round.unread.is_empty() => Answer::warn(
                format!(
                    "the last round a hook recorded is partial: {}",
                    crate::cmd::cycle::round::parts(&round.unread)
                ),
                Some("`yidam cycle --record` reads every part, with no limit"),
            ),
            _ => Answer::ok("no unfinished stop hook recorded"),
        },
        Some(age) if age <= crate::cmd::migrate_scaffold::HOOK_TIMEOUT_SECS => {
            Answer::ok("a stop hook started moments ago and may still be running")
        }
        Some(age) => Answer::warn(
            format!(
                "a stop hook started {age}s ago and never finished — killed at its {}s timeout, \
                 so the round record is stale",
                crate::cmd::migrate_scaffold::HOOK_TIMEOUT_SECS
            ),
            Some("time `yidam hook stop` by hand; `yidam cycle --record` refreshes the round"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::cycle::round;

    fn marker(root: &Path, began: u64) {
        let p = round::started_path(root, None);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, format!("1 {began}\n")).unwrap();
    }

    fn now() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    #[test]
    fn no_marker_is_ok() {
        let d = tempfile::tempdir().unwrap();
        assert!(matches!(check_hook_stop(d.path()).verdict, Verdict::Ok));
    }

    #[test]
    fn a_partial_round_warns_and_names_the_part() {
        let d = tempfile::tempdir().unwrap();
        let text = r#"{"format":1,"branch":null,"head":"","findings":[],"due":[],
            "stale_steps":[],"in_flight":[],"proposals":[],
            "unread":[{"half":"due","why":"not started after 20 s"}]}"#;
        std::fs::create_dir_all(d.path().join(round::LOOP_DIR)).unwrap();
        std::fs::write(round::path(d.path(), None), text).unwrap();
        let a = check_hook_stop(d.path());
        assert!(matches!(a.verdict, Verdict::Warn), "{}", a.detail);
        assert!(a.detail.contains("the due clocks"), "{}", a.detail);
    }

    #[test]
    fn a_fresh_marker_is_ok() {
        let d = tempfile::tempdir().unwrap();
        marker(d.path(), now());
        assert!(matches!(check_hook_stop(d.path()).verdict, Verdict::Ok));
    }

    #[test]
    fn a_marker_past_the_timeout_warns() {
        let d = tempfile::tempdir().unwrap();
        marker(d.path(), now() - 600);
        let a = check_hook_stop(d.path());
        assert!(matches!(a.verdict, Verdict::Warn), "{}", a.detail);
        assert!(a.detail.contains("never finished"));
    }
}
