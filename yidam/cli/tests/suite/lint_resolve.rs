//! `yidam lint --resolve`: a merge's two baselines, merged rather than blessed again (#2607).
//!
//! Every conflict here is made with `git merge`. Whether two entries conflict at all depends on
//! where they sort, and which lines git puts in a hunk is half of what is under test.

use crate::common::git::{git_at, init, out, raw_at};
use crate::common::{run, Run};
use std::path::Path;

const BASELINE: &str = ".yidam/lint-baseline.yml";

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

fn write(root: &Path, rel: &str, text: &str) {
    std::fs::write(root.join(rel), text).unwrap();
}

fn on(day: u8) -> String {
    format!("2026-01-{day:02}T00:00:00Z")
}

fn commit(root: &Path, subject: &str, day: u8) {
    git_at(root, &["add", "-A"], &on(day));
    git_at(root, &["commit", "-q", "-m", subject], &on(day));
}

/// A concept linked to each of `targets`, or to an observation that exists.
fn node(root: &Path, name: &str, targets: &[&str]) {
    let links: String = targets
        .iter()
        .map(|t| format!("  - target: {t}.yml\n    relationship: relates-to\n"))
        .collect();
    let links = if links.is_empty() {
        "  - target: ../observation/example.yml\n    relationship: relates-to\n".to_string()
    } else {
        links
    };
    write(
        root,
        &format!(".yidam/corpus/concept/{name}.yml"),
        &format!(
            "class: concept\nlabel: {name}\ndescription: A thing called {name}. [open]\n\
             links:\n{links}"
        ),
    );
}

/// Add `text` after the first line that holds `after`.
fn insert(root: &Path, after: &str, text: &str) {
    let file = read(root, BASELINE);
    let at = file
        .find(after)
        .unwrap_or_else(|| panic!("{after}: {file}"));
    let end = at + file[at..].find('\n').unwrap() + 1;
    write(
        root,
        BASELINE,
        &format!("{}{text}{}", &file[..end], &file[end..]),
    );
}

/// Commit the nodes first, bless at that commit, and write a note on `name`'s entry.
fn bless(root: &Path, name: &str, note: &str, day: u8) -> String {
    commit(root, &format!("establish: {name}"), day);
    let since = out(root, &["rev-parse", "HEAD"]);
    run(root, &["lint", "--bless"]).ok();
    insert(root, &format!("{name}.yml"), &format!("    note: {note}\n"));
    since
}

/// `yidam init`, and one dangling link blessed on `main`.
fn corpus() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    init(root, "fixture@yidam.test", "Fixture");
    git_at(root, &["config", "core.autocrlf", "false"], &on(1));
    run(root, &["init"]).ok();
    node(root, "aaa", &["./gone"]);
    commit(root, "genesis: a corpus", 1);
    run(root, &["lint", "--bless"]).ok();
    commit(root, "fix: accept what is there", 2);
    tmp
}

/// On a new branch from `main`: a node with a dangling link, blessed with a note, then `edit`.
/// The commit the entry was recorded at.
fn branch(root: &Path, name: &str, new: &str, day: u8, edit: impl Fn(&Path)) -> String {
    git_at(root, &["switch", "-q", "-c", name, "main"], &on(day));
    node(root, new, &["./gone"]);
    let since = bless(root, new, &format!("why {new} stands"), day);
    edit(root);
    commit(root, "fix: accept it", day + 1);
    since
}

fn merge(root: &Path, style: &str) {
    let style = format!("merge.conflictStyle={style}");
    let o = raw_at(root, &["-c", &style, "merge", "a"], &on(20));
    assert!(!o.status.success(), "the merge has to conflict");
    let unmerged = out(root, &["diff", "--name-only", "--diff-filter=U"]);
    assert!(unmerged.contains(BASELINE), "{unmerged}");
}

fn resolve(root: &Path) -> Run {
    run(root, &["lint", "--resolve"])
}

/// `(since, note)` of the entry for `name`.
fn entry(text: &str, name: &str) -> (Option<String>, Option<String>) {
    let file: yidam_core::yaml::Value = yidam_core::yaml::from_str(text).unwrap();
    let entries = file["violations"]["dangling-edge"].as_sequence().unwrap();
    let of: Vec<_> = entries
        .iter()
        .filter(|e| {
            e["node"]
                .as_str()
                .unwrap()
                .ends_with(&format!("/{name}.yml"))
        })
        .collect();
    assert_eq!(of.len(), 1, "one entry for {name}:\n{text}");
    let field = |k: &str| of[0].get(k).and_then(|v| v.as_str()).map(str::to_string);
    (field("since"), field("note"))
}

fn held(since: &str, note: &str) -> (Option<String>, Option<String>) {
    (Some(since.to_string()), Some(note.to_string()))
}

/// **The issue's reproduction**, through each conflict style and both line endings.
#[test]
fn both_branches_entries_keep_their_since_and_note() {
    for (style, crlf) in [("merge", false), ("diff3", false), ("merge", true)] {
        let tmp = corpus();
        let root = tmp.path();
        let a = branch(root, "a", "bbb", 3, |_| ());
        let b = branch(root, "b", "ccc", 6, |_| ());
        merge(root, style);
        if crlf {
            write(root, BASELINE, &read(root, BASELINE).replace('\n', "\r\n"));
        }

        // Where a person meets it: the gate, a bless, and the block generator.
        for args in [&["lint"][..], &["lint", "--bless"], &["regen", "--resolve"]] {
            let r = run(root, args);
            r.failed();
            assert!(r.said().contains("yidam lint --resolve"), "{}", r.said());
        }
        let staged = out(root, &["diff", "--cached", "--name-only"]);

        resolve(root).ok();
        let text = read(root, BASELINE);
        assert_eq!(entry(&text, "bbb"), held(&a, "why bbb stands"));
        assert_eq!(entry(&text, "ccc"), held(&b, "why ccc stands"));
        assert!(entry(&text, "aaa").0.is_some());
        assert_eq!(text.contains("\r\n"), crlf);
        assert_eq!(text.matches('\n').count(), text.lines().count());

        assert_eq!(out(root, &["diff", "--cached", "--name-only"]), staged);
        run(root, &["lint"]).ok();
        commit(root, "adopt: both", 21);
        run(root, &["lint"]).ok();
    }
}

/// Both branches record the same node. The one entry keeps the earlier commit and both notes,
/// whichever side it is on.
#[test]
fn an_entry_both_sides_recorded_keeps_the_older_since() {
    for (day_a, day_b) in [(3, 6), (6, 3)] {
        let tmp = corpus();
        let root = tmp.path();
        let record = |name: &str, day: u8| {
            git_at(root, &["switch", "-q", "-c", name, "main"], &on(day));
            node(root, "bbb", &["./gone"]);
            let since = bless(root, "bbb", &format!("said on {name}"), day);
            commit(root, "fix: accept it", day + 1);
            since
        };
        let (a, b) = (record("a", day_a), record("b", day_b));
        // The same tree on the same day is a different commit only by its date.
        assert_ne!(a, b);
        merge(root, "merge");

        let r = resolve(root);
        r.ok();
        assert!(r.stdout.contains("a note from each side"), "{}", r.stdout);
        let older = if day_a < day_b { &a } else { &b };
        assert_eq!(
            entry(&read(root, BASELINE), "bbb"),
            held(older, "said on b\nsaid on a")
        );
    }
}

/// `expire_after` is a person's, so a disagreement stays in conflict, and nothing else does.
#[test]
fn a_disagreement_about_expiry_is_the_only_conflict_left() {
    let tmp = corpus();
    let root = tmp.path();
    let expire = |n: u8| {
        move |root: &Path| {
            let text = read(root, BASELINE);
            let text = text.replacen(
                "\nviolations:",
                &format!("\nexpire_after: {n}\nviolations:"),
                1,
            );
            write(root, BASELINE, &text);
        }
    };
    let a = branch(root, "a", "bbb", 3, expire(50));
    let b = branch(root, "b", "ccc", 6, expire(90));
    merge(root, "merge");

    // Twice: a second run before anybody chose changes nothing.
    for _ in 0..2 {
        let r = resolve(root);
        r.failed();
        assert!(
            r.stderr.contains("disagree on `expire_after`"),
            "{}",
            r.stderr
        );
        let text = read(root, BASELINE);
        assert_eq!(text.matches("<<<<<<< ").count(), 1, "{text}");
        let hunk = "<<<<<<< ours\nexpire_after: 90\n=======\nexpire_after: 50\n>>>>>>> theirs\n";
        assert!(text.contains(hunk), "{text}");
    }
    let text = read(root, BASELINE);
    let start = text.find("<<<<<<< ").unwrap();
    let end = text.find(">>>>>>> theirs\n").unwrap() + ">>>>>>> theirs\n".len();
    let settled = format!(
        "{}expire_after: 90\nexpire_record: ninety\n{}",
        &text[..start],
        &text[end..]
    );
    std::fs::create_dir_all(root.join(".yidam/decisions")).unwrap();
    write(
        root,
        ".yidam/decisions/ninety.yml",
        "id: ninety\nsummary: Ninety.\nrationale: Enough.\nexpire_after: 90\n",
    );
    assert_eq!(entry(&settled, "bbb"), held(&a, "why bbb stands"));
    assert_eq!(entry(&settled, "ccc"), held(&b, "why ccc stands"));
    write(root, BASELINE, &settled);
    run(root, &["lint"]).ok();
}

/// The argument block is a person's too.
#[test]
fn a_disagreement_about_the_argument_stays_in_conflict() {
    let tmp = corpus();
    let root = tmp.path();
    let argue = |words: &'static str| {
        move |root: &Path| insert(root, "kept by --bless, written by people", words)
    };
    branch(root, "a", "bbb", 3, argue("# theirs\n"));
    branch(root, "b", "ccc", 6, argue("# ours\n"));
    merge(root, "merge");
    let r = resolve(root);
    r.failed();
    assert!(r.stderr.contains("the argument block"), "{}", r.stderr);
    let text = read(root, BASELINE);
    assert!(text.contains("<<<<<<< ours\n# ours\n=======\n# theirs\n>>>>>>> theirs\n"));
    assert_eq!(text.matches("<<<<<<< ").count(), 1, "{text}");
}

/// Each branch is clean on its own, and the merge is not: one deletes a node, the other links
/// to it. Nobody recorded that, so it is reported and not written.
#[test]
fn a_violation_the_merge_introduced_is_reported_and_not_blessed() {
    let tmp = corpus();
    let root = tmp.path();
    let target = ".yidam/corpus/observation/target.yml";
    write(
        root,
        target,
        &read(root, ".yidam/corpus/observation/example.yml"),
    );
    commit(root, "establish: target", 3);
    branch(root, "a", "bbb", 4, |root| {
        std::fs::remove_file(root.join(target)).unwrap();
        run(root, &["lint"]).ok();
    });
    branch(root, "b", "ccc", 7, |root| {
        node(root, "linker", &["../observation/target"]);
        run(root, &["lint"]).ok();
    });
    merge(root, "merge");

    let r = resolve(root);
    r.failed();
    assert!(
        r.stderr.contains("introduced by this change"),
        "{}",
        r.stderr
    );
    assert!(r.stderr.contains("linker.yml"), "{}", r.stderr);
    let text = read(root, BASELINE);
    assert!(!text.contains("linker"), "{text}");
    entry(&text, "bbb");
    entry(&text, "ccc");
}

/// One side repaired a violation and removed its entry. It does not come back.
#[test]
fn an_entry_one_side_paid_off_stays_gone() {
    let tmp = corpus();
    let root = tmp.path();
    branch(root, "a", "bbb", 3, |root| {
        node(root, "aaa", &[]);
        run(root, &["lint", "--bless"]).ok();
    });
    branch(root, "b", "ccc", 6, |_| ());
    merge(root, "merge");
    resolve(root).ok();
    let text = read(root, BASELINE);
    assert!(!text.contains("aaa.yml"), "{text}");
    entry(&text, "bbb");
    entry(&text, "ccc");
}

/// One side took the entry out and did not repair the violation. Git merges that away with no
/// conflict, and the other side's `since` is still in the index.
#[test]
fn an_entry_git_merged_away_is_kept_while_it_occurs() {
    let tmp = corpus();
    let root = tmp.path();
    // Between the entry removed and the ones added, so the removal is not in the conflict.
    node(root, "aab", &["./gone"]);
    commit(root, "establish: aab", 3);
    run(root, &["lint", "--bless"]).ok();
    commit(root, "fix: accept it", 4);
    let before = entry(&read(root, BASELINE), "aaa");
    branch(root, "a", "bbb", 5, |root| {
        let text = read(root, BASELINE);
        let start = text
            .find("  - node: .yidam/corpus/concept/aaa.yml")
            .unwrap();
        let end = text
            .find("  - node: .yidam/corpus/concept/aab.yml")
            .unwrap();
        write(
            root,
            BASELINE,
            &format!("{}{}", &text[..start], &text[end..]),
        );
    });
    branch(root, "b", "ccc", 8, |_| ());
    merge(root, "merge");
    assert!(!read(root, BASELINE).contains("aaa.yml"));
    resolve(root).ok();
    assert_eq!(entry(&read(root, BASELINE), "aaa"), before);
}

/// #3282: a key this yidam does not know is read past, and neither command that rewrites the file
/// drops it. `--resolve` keeps the conflict, whichever side holds the key.
#[test]
fn a_key_this_yidam_does_not_know_stops_each_rewrite() {
    let tmp = corpus();
    let root = tmp.path();
    let stops = |args: &[&str], key: &str| {
        let before = read(root, BASELINE);
        let r = run(root, args);
        assert_eq!(r.code, 2, "{args:?}: {}{}", r.stdout, r.stderr);
        let install = format!("install {}", crate::intersect::LATER);
        for wanted in [key, BASELINE, install.as_str()] {
            assert!(r.stderr.contains(wanted), "no {wanted}: {}", r.stderr);
        }
        assert_eq!(read(root, BASELINE), before);
    };
    crate::intersect::pin_release(root, crate::intersect::LATER);
    commit(root, "scaffold: pin a later release", 2);

    let plain = read(root, BASELINE);
    write(root, BASELINE, &format!("{plain}ledger: 9\n"));
    stops(&["lint", "--bless"], "`ledger`");
    stops(&["lint", "--bless", "--format", "json"], "`ledger`");
    run(root, &["lint"]).ok();
    write(root, BASELINE, &plain);

    branch(root, "a", "bbb", 3, |root| {
        insert(root, "why bbb stands", "    mirror: m\n");
    });
    branch(root, "b", "ccc", 6, |_| ());
    merge(root, "merge");
    stops(&["lint", "--resolve"], "`violations.*.mirror`");
}

/// A baseline in a later format, where `violations` is no longer a mapping. So a reader that
/// parsed the file first would say that, and not which format it is in.
const LATER_FORMAT: &str = "format_version: 2\nviolations: [elsewhere]\n";
const IN_A_LATER_FORMAT: &str =
    ".yidam/lint-baseline.yml is in format 2, and this yidam reads format 1";

/// #3287: every command that gates on the file refuses it, one that only reports says why it was
/// not judged, and none of them writes it.
#[test]
fn a_baseline_in_a_later_format_is_refused_and_left_as_it_is() {
    let tmp = corpus();
    let root = tmp.path();
    crate::intersect::pin_release(root, crate::intersect::LATER);
    write(root, BASELINE, LATER_FORMAT);
    commit(root, "scaffold: a later yidam", 2);
    let install = format!("install {}", crate::intersect::LATER);
    let says = |args: &[&str], code: i32| {
        let r = run(root, args);
        let said = format!("{}{}", r.stdout, r.stderr);
        assert_eq!(r.code, code, "{args:?}: {said}");
        for wanted in [IN_A_LATER_FORMAT, install.as_str()] {
            assert!(said.contains(wanted), "{args:?}: no {wanted}: {said}");
        }
        assert_eq!(read(root, BASELINE), LATER_FORMAT, "{args:?}");
        said
    };
    says(&["lint"], 2);
    says(&["lint", "--format", "json"], 2);
    says(&["lint", "--bless"], 2);
    says(&["lint", "--bless", "--format", "json"], 2);
    says(&["lint", "--fix"], 2);
    says(&["propose", "--dry-run"], 2);
    let said = says(&["lint", "--warn", "--format", "json"], 0);
    assert!(said.contains("\"baseline_unreadable\""), "{said}");
    says(&["lint", "--fix", "--warn"], 0);
    let said = says(&["cycle"], 0);
    assert!(!said.contains("so it parses"), "{said}");
}

/// `--resolve` refuses it on either side, and where somebody already took the line out of the
/// file by hand and only git's index still holds that side whole.
#[test]
fn a_side_in_a_later_format_is_not_merged() {
    for (from, settled) in [("a", false), ("b", false), ("a", true), ("b", true)] {
        let tmp = corpus();
        let root = tmp.path();
        for (name, new, day) in [("a", "bbb", 3), ("b", "ccc", 6)] {
            branch(root, name, new, day, |root| {
                if name == from {
                    let text = read(root, BASELINE);
                    write(root, BASELINE, &format!("{text}format_version: 2\n"));
                }
            });
        }
        merge(root, "merge");
        if settled {
            let text = read(root, BASELINE);
            write(root, BASELINE, &text.replace("format_version: 2\n", ""));
        }
        let before = read(root, BASELINE);
        let r = resolve(root);
        assert_eq!(r.code, 2, "{from} {settled}: {}{}", r.stdout, r.stderr);
        assert!(r.stderr.contains(IN_A_LATER_FORMAT), "{}", r.stderr);
        assert_eq!(read(root, BASELINE), before);
    }
}

/// A baseline that states format 1 is the one with no number. It is read, and both commands that
/// write the file write it without the number, which is what 0.39.0 can rewrite.
#[test]
fn a_baseline_that_states_format_1_is_read_and_rewritten() {
    let tmp = corpus();
    let root = tmp.path();
    let plain = read(root, BASELINE);
    assert!(!plain.contains("format_version"), "{plain}");
    for stated in ["format_version: 1\n", "format: 1\n"] {
        let text = format!("{plain}{stated}");
        write(root, BASELINE, &text);
        run(root, &["lint"]).ok();
        assert_eq!(read(root, BASELINE), text);
        run(root, &["lint", "--bless"]).ok();
        assert_eq!(read(root, BASELINE), plain);
    }

    branch(root, "a", "bbb", 3, |root| {
        let text = read(root, BASELINE);
        write(root, BASELINE, &format!("{text}format_version: 1\n"));
    });
    branch(root, "b", "ccc", 6, |_| ());
    merge(root, "merge");
    resolve(root).ok();
    let merged = read(root, BASELINE);
    assert!(!merged.contains("format_version"), "{merged}");
    entry(&merged, "bbb");
    entry(&merged, "ccc");
}

/// What cannot be merged is refused with the file as it was.
#[test]
fn a_refusal_leaves_the_file_as_it_was() {
    let tmp = corpus();
    let root = tmp.path();
    branch(root, "a", "bbb", 3, |root| {
        insert(root, "why bbb stands", "    broken: [unclosed\n");
    });
    branch(root, "b", "ccc", 6, |_| ());
    merge(root, "merge");
    let refused = |says: &str| {
        let before = read(root, BASELINE);
        let r = resolve(root);
        r.failed();
        assert!(r.stderr.contains(says), "{says}: {}", r.stderr);
        assert_eq!(read(root, BASELINE), before);
    };
    refused("their side of .yidam/lint-baseline.yml does not parse");

    let conflicted = read(root, BASELINE);
    write(root, BASELINE, &conflicted.replacen("=======\n", "", 1));
    refused("do not pair up");

    // The way out somebody tries first, and the way back from it.
    git_at(root, &["checkout", "-q", "--ours", BASELINE], &on(20));
    refused("git checkout -m -- .yidam/lint-baseline.yml");
}

/// A node in conflict has no findings yet, so its entry would read as paid off.
#[test]
fn another_unresolved_file_is_refused_first() {
    let tmp = corpus();
    let root = tmp.path();
    for (name, new, day) in [("a", "bbb", 3), ("b", "ccc", 6)] {
        branch(root, name, new, day, |root| {
            let rel = ".yidam/corpus/concept/aaa.yml";
            write(
                root,
                rel,
                &read(root, rel).replacen("label: aaa", &format!("label: {name}"), 1),
            );
        });
    }
    merge(root, "merge");
    let before = read(root, BASELINE);
    let r = resolve(root);
    r.failed();
    assert!(r.stderr.contains("concept/aaa.yml"), "{}", r.stderr);
    assert_eq!(read(root, BASELINE), before);

    git_at(
        root,
        &["checkout", "-q", "--ours", ".yidam/corpus/concept/aaa.yml"],
        &on(20),
    );
    git_at(root, &["add", ".yidam/corpus/concept/aaa.yml"], &on(20));
    resolve(root).ok();
}

/// One side deleted the baseline: there is one file, and nothing to merge.
#[test]
fn a_deleted_side_is_refused() {
    let tmp = corpus();
    let root = tmp.path();
    branch(root, "a", "bbb", 3, |root| {
        std::fs::remove_file(root.join(BASELINE)).unwrap();
    });
    branch(root, "b", "ccc", 6, |_| ());
    merge(root, "merge");
    let before = read(root, BASELINE);
    let r = resolve(root);
    r.failed();
    assert!(
        r.stderr.contains("one side of the merge deleted"),
        "{}",
        r.stderr
    );
    assert_eq!(read(root, BASELINE), before);
}

/// With no conflict it lints, and `--format json` still holds one report.
#[test]
fn without_a_conflict_it_lints() {
    let tmp = corpus();
    let root = tmp.path();
    let r = resolve(root);
    r.ok();
    assert!(r.stdout.contains("Nothing to resolve"), "{}", r.stdout);
    let r = run(root, &["lint", "--resolve", "--format", "json"]);
    r.ok();
    assert_eq!(r.json()["gate"]["passed"], true);
    assert!(out(root, &["status", "--porcelain"]).is_empty());
}
