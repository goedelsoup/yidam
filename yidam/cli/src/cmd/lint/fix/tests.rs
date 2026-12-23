//! What the suite cannot stage through the binary: repairs that collide, a file that changes
//! under a run, and repairs that never settle.

use super::*;
use crate::cmd::lint::model::{Severity, Violation};

fn edit(start: usize, end: usize, found: &str, replacement: &str) -> FixEdit {
    FixEdit {
        path: "a.md".into(),
        line: 1,
        start,
        end,
        found: found.into(),
        replacement: replacement.into(),
    }
}

/// A report offering each repair whose text is still there, as a check would.
fn offering(fixes: Vec<Vec<FixEdit>>) -> impl Fn(&Overlay) -> Vec<Check> {
    move |_| {
        let violations = fixes
            .iter()
            .map(|f| Violation::new("a.md", "d").fixed_by(f.clone()))
            .collect();
        vec![Check::unregistered(
            "x",
            "X",
            Severity::Error,
            "r",
            violations,
        )]
    }
}

fn file(text: &str) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("a.md"), text).unwrap();
    tmp
}

#[test]
fn overlapping_repairs_make_one_and_name_the_other() {
    let tmp = file("été 123\n");
    let fixes = vec![vec![edit(6, 9, "123", "456")], vec![edit(7, 9, "23", "99")]];
    let p = plan_with(offering(fixes), tmp.path()).unwrap();
    assert_eq!(p.files["a.md"].after, "été 456\n");
    assert_eq!(p.made.len(), 1);
    // By the last round the first repair has been made, so its text is gone too.
    assert!(p
        .skipped
        .iter()
        .any(|s| s.why.contains("no longer holds `23`")));
}

#[test]
fn a_repair_is_made_whole_or_not_at_all() {
    let tmp = file("one two\n");
    let fixes = vec![vec![edit(0, 3, "one", "1"), edit(4, 7, "TWO", "2")]];
    let p = plan_with(offering(fixes), tmp.path()).unwrap();
    assert!(p.files.is_empty() && p.made.is_empty());
    assert_eq!(p.skipped.len(), 1);
}

#[test]
fn two_edits_of_one_line_land_where_they_were_measured() {
    let tmp = file("é one two\r\n");
    let fixes = vec![
        vec![edit(3, 6, "one", "eleven")],
        vec![edit(7, 10, "two", "2")],
    ];
    let p = plan_with(offering(fixes), tmp.path()).unwrap();
    assert_eq!(p.files["a.md"].after, "é eleven 2\r\n");
}

#[test]
fn a_range_inside_a_character_or_past_the_line_is_refused() {
    let e = |start, end| edit(start, end, "x", "y");
    assert_eq!(e(1, 2).made_in("é\n"), None);
    assert_eq!(e(0, 9).made_in("x\n"), None);
    assert_eq!(e(0, 1).made_in("x\n").as_deref(), Some("y\n"));
    let past = FixEdit { line: 3, ..e(0, 1) };
    assert_eq!(past.made_in("x\n"), None);
}

#[test]
fn a_file_that_changed_since_it_was_read_is_skipped_and_kept() {
    let tmp = file("one\n");
    let mut p = plan_with(offering(vec![vec![edit(0, 3, "one", "1")]]), tmp.path()).unwrap();
    std::fs::write(tmp.path().join("a.md"), "one, and more\n").unwrap();
    write(tmp.path(), &mut p).unwrap();
    let now = std::fs::read_to_string(tmp.path().join("a.md")).unwrap();
    assert_eq!(now, "one, and more\n");
    assert!(p.files.is_empty() && p.made.is_empty());
    assert!(p.skipped.iter().any(|s| s.why.contains("changed while")));
}

#[cfg(unix)]
#[test]
fn a_file_linked_from_outside_the_repository_is_not_written() {
    let outside = file("one\n");
    let tmp = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path().join("a.md"), tmp.path().join("a.md")).unwrap();
    let mut p = plan_with(offering(vec![vec![edit(0, 3, "one", "1")]]), tmp.path()).unwrap();
    write(tmp.path(), &mut p).unwrap();
    let now = std::fs::read_to_string(outside.path().join("a.md")).unwrap();
    assert_eq!(now, "one\n");
    assert!(p.skipped.iter().any(|s| s.why.contains("outside")));
}

/// What an editor is offered is what `--fix` would write: whole, over the text as it is now,
/// and in a file of this repository. A buffer with no file behind it is one of those.
#[cfg(unix)]
#[test]
fn a_repair_is_offered_where_fix_would_make_it() {
    let one = vec![edit(0, 3, "one", "1")];
    let tmp = file("one two\n");
    let mut overlay = Overlay::default();
    assert_eq!(offered(tmp.path(), &overlay, &one), Some(one.clone()));
    assert_eq!(offered(tmp.path(), &overlay, &[]), None);
    let half = [edit(0, 3, "one", "1"), edit(4, 7, "TWO", "2")];
    assert_eq!(offered(tmp.path(), &overlay, &half), None);
    overlay.set(tmp.path().join("a.md"), "typed\n".into());
    assert_eq!(offered(tmp.path(), &overlay, &one), None);

    let unsaved = tempfile::tempdir().unwrap();
    let mut overlay = Overlay::default();
    overlay.set(unsaved.path().join("a.md"), "one\n".into());
    assert_eq!(offered(unsaved.path(), &overlay, &one), Some(one.clone()));

    let linked = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(tmp.path().join("a.md"), linked.path().join("a.md")).unwrap();
    assert_eq!(offered(linked.path(), &Overlay::default(), &one), None);
}

#[test]
fn repairs_that_never_settle_are_an_error() {
    let tmp = file("a\n");
    let flips = vec![vec![edit(0, 1, "a", "b")], vec![edit(0, 1, "b", "a")]];
    let e = plan_with(offering(flips), tmp.path()).unwrap_err();
    assert!(e.to_string().contains("did not settle"), "{e}");
}

/// The ids are strings, so a renamed check would drop out of the list with nothing said.
#[test]
fn every_named_command_is_for_a_check_on_the_roster() {
    let all = crate::cmd::lint::unasked(&[]);
    for (id, _) in COMMANDS {
        assert!(all.contains(id), "{id}");
    }
}

#[test]
fn a_diff_has_a_hunk_per_change_and_marks_a_missing_last_newline() {
    let before = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16\n17";
    let p = Plan {
        files: BTreeMap::from([(
            "a.md".to_string(),
            Rewrite {
                before: before.into(),
                after: before.replace("2\n3", "two\n3").replace("17", "x"),
            },
        )]),
        ..Plan::default()
    };
    assert_eq!(
        diff(&p),
        "--- a/a.md\n+++ b/a.md\n@@ -1,5 +1,5 @@\n 1\n-2\n+two\n 3\n 4\n 5\n\
         @@ -14,4 +14,4 @@\n 14\n 15\n 16\n\
         -17\n\\ No newline at end of file\n+x\n\\ No newline at end of file\n"
    );
}
