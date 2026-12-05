use super::*;

/// Whether a stop hook began and never finished (#2217).
///
/// `yidam hook stop` is scaffolded with a timeout and always exits zero in silence, so Claude
/// Code killing it leaves no trace but a round record that stops advancing. The hook writes a
/// marker before it reads and removes it after; one still here past the timeout is a hook that
/// was killed. A younger marker may be a hook still running, so it is not a finding.
pub(super) fn check_hook_stop(root: &Path) -> Answer {
    let branch = crate::cmd::propose::write::current_branch(root);
    match crate::cmd::cycle::round::started_age_secs(root, branch.as_deref()) {
        None => Answer::ok("no unfinished stop hook recorded"),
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
