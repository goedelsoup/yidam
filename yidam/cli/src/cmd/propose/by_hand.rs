//! Adding a question to a file a person writes by hand, or taking one out, and changing nothing
//! else there: a class file (RFC-0020) or a decision record (#2963).
//!
//! [`findings::write`] renders the whole `yidam:` block. On a file like these a comment, a key or
//! a rewording in the block is a person's, and rendering it afresh would lose it. So each edit
//! here is made as text and then read back as data, and is refused where anything but the one
//! record differs. The drafter and the lander both ask, so neither takes what the other would not.

use yidam_core::yaml::Mapping;

use crate::findings::{self, Finding};

/// Why a record whose finding is gone is left where it stands.
pub(super) fn is_a_persons(id: &str) -> String {
    format!(
        "its finding is gone, and record `{id}` or the block holding it is not as `yidam propose` \
         wrote it. Removing it is a person's"
    )
}

/// `text` with `record` added, or `None` where that would change anything else.
pub(super) fn add(text: &str, record: &Finding) -> Option<String> {
    let mut want = as_written(text)?;
    want.push(record.clone());
    exactly(text, findings::add(text, record)?, &want)
}

/// `text` without `record`, or `None` where that would change anything else, or where the record
/// is not as this tool wrote it.
pub(super) fn remove(text: &str, record: &Finding) -> Option<String> {
    let mut want = as_written(text)?;
    let at = want
        .iter()
        .position(|f| f == record && f.is_open() && f.id_is_ours())?;
    want.remove(at);
    exactly(text, findings::remove(text, &record.id)?, &want)
}

/// The records in `text`, where its block is byte for byte what [`findings::write`] makes of them.
fn as_written(text: &str) -> Option<Vec<Finding>> {
    let held = findings::parse(text);
    (findings::write(text, &held)? == text).then_some(held)
}

/// `written`, where it holds `want` and every other key of `text` as it was.
fn exactly(text: &str, written: String, want: &[Finding]) -> Option<String> {
    let others = |text: &str| -> Option<Mapping> {
        let mut m: Mapping = yidam_core::yaml::from_str(text).ok()?;
        m.remove(findings::CONTAINER);
        Some(m)
    };
    (others(&written)? == others(text)? && findings::parse(&written) == want).then_some(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECORD: &str =
        "id: d\nsummary: |   # as it was said\n  A choice.\n\n# Who asked.\nby: me\n";

    fn asked(detail: &str) -> Finding {
        Finding::open("broken-prose-link", detail, "abc1234")
    }

    #[test]
    fn a_question_goes_in_and_comes_out_and_the_file_is_as_it_was() {
        for eol in ["\n", "\r\n"] {
            let bare = RECORD.replace('\n', eol);
            let one = add(&bare, &asked("one")).unwrap();
            let two = add(&one, &asked("two")).unwrap();
            assert!(two.starts_with(&bare), "{two}");
            assert_eq!(remove(&two, &asked("two")).as_deref(), Some(&*one));
            assert_eq!(remove(&one, &asked("one")).as_deref(), Some(&*bare));
            assert_eq!(add(&one, &asked("one")), None, "it is there already");
        }
    }

    /// Each of these is a person's, and rendering the block afresh would lose it.
    #[test]
    fn a_block_a_person_wrote_in_is_left_alone() {
        let held = add(RECORD, &asked("one")).unwrap();
        for (from, to) in [
            ("yidam:\n", "yidam:\n  # Mine.\n"),
            ("yidam:\n", "yidam:\n  note: mine\n"),
            ("      check:", "      seen: yes\n      check:"),
            ("detail: 'one'", "detail: one"),
        ] {
            let theirs = held.replacen(from, to, 1);
            assert_ne!(theirs, held);
            assert_eq!(add(&theirs, &asked("two")), None, "{theirs}");
            assert_eq!(remove(&theirs, &asked("one")), None, "{theirs}");
        }
        let unread = format!("{RECORD}yidam:\n  findings: words\n");
        assert_eq!(add(&unread, &asked("one")), None);
    }

    #[test]
    fn a_record_a_person_settled_or_reworded_is_left_alone() {
        let settled = Finding {
            standing: "answered".into(),
            ..asked("one")
        };
        let reworded = Finding {
            detail: "other words".into(),
            ..asked("one")
        };
        for f in [settled, reworded] {
            let held = findings::add(RECORD, &f).unwrap();
            assert_eq!(remove(&held, &f), None, "{held}");
        }
    }

    /// Blank lines at the end are a `|+` block's own, and the block goes in place of them.
    #[test]
    fn a_question_that_would_change_another_key_is_refused() {
        let kept = "id: d\nsummary: |+\n  A choice.\n\n\n";
        assert!(findings::add(kept, &asked("one")).is_some());
        assert_eq!(add(kept, &asked("one")), None);
    }
}
