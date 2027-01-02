//! What `rename` and `migrate` leave in the index (#2847), over a copy of the example corpus.
//!
//! A commit is made from the index. Both commands used `git mv`, which stages the move, and wrote
//! every other edit to the working tree alone. So the subject they printed committed a node at its
//! new path with every link to it still naming the old one. They stage nothing now, and print the
//! `git add` that stages all of it. Each half is asserted here with `graph-check --staged`, the
//! gate that reads the index.
//!
//! `--format json` lists the same paths under `to_stage` (#2898).

use crate::common;
use crate::migrate::{with_units_set, Corpus, RENAME_UNITS};
use crate::migrate_move::runs;
use crate::migrate_report::report;

const LOW_FLOW: &str = ".yidam/corpus/concept/low-flow.yml";

/// Every command that moves a node, each with a node it moves and that node's new path.
const MOVES: &[(&[&str], &str, &str)] = &[
    (
        &["rename", "concept/low-flow", "concept/low-flow-statistics"],
        LOW_FLOW,
        ".yidam/corpus/concept/low-flow-statistics.yml",
    ),
    (
        &["rename", "concept/low-flow", "gage/low-flow"],
        LOW_FLOW,
        ".yidam/corpus/gage/low-flow.yml",
    ),
    (
        &["migrate", "class", "gage", "gauge"],
        ".yidam/corpus/gage/canyon-outlet.yml",
        ".yidam/corpus/gauge/canyon-outlet.yml",
    ),
    (
        &["migrate", "split", "reach", "canyon", "lower-canyon"],
        ".yidam/corpus/reach/lower-canyon.yml",
        ".yidam/corpus/canyon/lower-canyon.yml",
    ),
    (
        &["migrate", "merge", "canyon", "reach"],
        ".yidam/corpus/canyon/lower-canyon.yml",
        ".yidam/corpus/reach/lower-canyon.yml",
    ),
];

/// The example, ready for `args`. It has no two classes that merge, so a merge undoes a split.
fn ready_for(args: &[&str]) -> Corpus {
    let c = Corpus::with_questions();
    if args[1] == "merge" {
        runs(&c, &["migrate", "split", "reach", "canyon", "lower-canyon"]);
        c.git(&["add", "-A"]);
        c.git(&["commit", "-qm", "sketch: a class to merge"]);
    }
    c
}

/// The index, entry by entry.
fn index(c: &Corpus) -> String {
    common::git::out(c.path(), &["ls-files", "--stage"])
}

/// The arguments of the `git …` command a run printed after `stage: `. None here holds a space.
fn stage_line(text: &str) -> Vec<&str> {
    let line = text
        .lines()
        .find_map(|l| l.strip_prefix("stage: git "))
        .unwrap_or_else(|| panic!("no `stage:` line in {text}"));
    line.split(' ').map(|w| w.trim_matches('\'')).collect()
}

fn subject(text: &str) -> &str {
    text.lines()
        .find_map(|l| l.strip_prefix("commit: "))
        .unwrap_or_else(|| panic!("no `commit:` line in {text}"))
}

/// `graph-check` over the index and over the working tree.
fn both_trees_pass(c: &Corpus, when: &str) {
    for args in [&["graph-check"][..], &["graph-check", "--staged"]] {
        let (ok, text) = c.run(args);
        assert!(ok, "{when}, `{}` fails: {text}", args.join(" "));
    }
}

#[test]
fn a_move_is_in_the_index_whole_or_not_at_all() {
    for (args, old, new) in MOVES {
        let c = ready_for(args);
        let when = args.join(" ");
        let before = index(&c);
        let text = runs(&c, args);
        assert!(c.path().join(new).is_file(), "{when}: {text}");
        assert!(!c.path().join(old).exists(), "{when}: {text}");
        assert_eq!(index(&c), before, "{when} changed the index");
        both_trees_pass(&c, &when);

        // What it says to run stages all of it, and the subject it prints then records all of it.
        c.git(&stage_line(&text));
        both_trees_pass(&c, &format!("{when}, staged"));
        c.git(&["commit", "-qm", subject(&text)]);
        assert!(!c.dirty(), "{when} left something out of its commit");
        let followed = common::git::out(c.path(), &["log", "--follow", "--format=%s", "--", new]);
        assert!(
            followed.contains("genesis: the example corpus"),
            "{when}: `git log --follow` stops at the move: {followed}"
        );
    }
}

const SIBLING: &str = ".yidam/corpus/concept/hydropeaking.yml";
const RENAME: [&str; 3] = ["rename", "concept/low-flow", "concept/low-flow-statistics"];
const RENAMED: &str = ".yidam/corpus/concept/low-flow-statistics.yml";

/// Somebody's own staged edits, one of them in the node that moves, stay staged as they were.
#[test]
fn what_was_staged_before_a_move_is_left_staged() {
    let c = Corpus::with_questions();
    let add_line = |file: &str, line: &str| {
        let text = format!("{line}\n{}", c.read(file));
        std::fs::write(c.path().join(file), text).unwrap();
    };
    add_line(LOW_FLOW, "# staged by hand");
    add_line(SIBLING, "# staged by hand");
    c.git(&["add", "-A"]);
    add_line(SIBLING, "# not staged");
    let before = index(&c);
    let text = runs(&c, &RENAME);
    assert_eq!(index(&c), before);
    both_trees_pass(&c, "over a staged edit");
    assert!(c.read(RENAMED).contains("# staged by hand"));

    c.git(&stage_line(&text));
    c.git(&["commit", "-qm", subject(&text)]);
    assert!(!c.dirty());
}

/// The shells a printed line may be pasted into, each as the command that runs `line` as typed.
#[cfg(not(windows))]
fn pasted(line: &str) -> Vec<(&'static str, std::process::Command)> {
    let mut sh = common::cleared("sh");
    sh.args(["-c", line]);
    vec![("sh", sh)]
}

/// `cmd` reads its command line itself, so the line is given to it raw: `arg` would escape the
/// quotes under test. Git Bash is asked by its full path, because `bash` may be WSL's.
#[cfg(windows)]
fn pasted(line: &str) -> Vec<(&'static str, std::process::Command)> {
    use std::os::windows::process::CommandExt;
    let mut cmd = common::cleared("cmd");
    cmd.raw_arg("/D /C ").raw_arg(line);
    let mut powershell = common::cleared("powershell");
    powershell.args(["-NoProfile", "-NonInteractive", "-Command", line]);
    let mut shells = vec![("cmd", cmd), ("PowerShell", powershell)];
    let bash = r"C:\Program Files\Git\bin\bash.exe";
    if std::path::Path::new(bash).is_file() {
        let mut git_bash = common::cleared(bash);
        git_bash.args(["-c", line]);
        shells.push(("Git Bash", git_bash));
    }
    shells
}

/// #2888: the line is run by the shells it is printed for, from the top of the repository and from
/// below it. A smoke journey because those are what the Windows job runs on a pull request.
#[test]
fn journey_smoke_a_pasted_stage_line_stages_a_name_with_a_space() {
    let mut j = common::journey::Journey::example("streamflow");
    let below = j.root().join(".yidam/corpus");
    for (dir, from, to) in [
        (j.root(), "concept/low-flow", "concept/low flow"),
        (below, "concept/low flow", "concept/low flow [1]"),
    ] {
        let moved = j.yidam_in(&dir, &["rename", from, to]);
        j.expect(moved.code == 0, "the node is renamed");
        let line = moved.stdout.lines().find_map(|l| l.strip_prefix("stage: "));
        let line = line.unwrap_or_default().to_string();
        j.expect(line.contains(to), "the new name is in the `stage:` line");
        if cfg!(windows) {
            // What was printed there before, which is why the quotes changed.
            let (_, mut cmd) = pasted(&line.replace('"', "'")).remove(0);
            let run = common::Run::of(cmd.current_dir(&dir));
            j.expect(run.code != 0, "`cmd` does not read a single quote as one");
        }
        for (shell, mut run) in pasted(&line) {
            let run = common::Run::of(run.current_dir(&dir));
            let said = format!("{shell} ran `{line}`: {}{}", run.stdout, run.stderr);
            j.expect(run.code == 0, &said);
            let left = j.git(&["ls-files", "--others", "--modified", "--exclude-standard"]);
            j.expect(left.stdout.trim().is_empty(), &format!("{said}, whole"));
            j.git(&["reset", "-q"]);
        }
        j.git(&["add", "-A"]);
        j.git(&["commit", "-qm", "migrate: a node"]);
    }
}

/// `git add` refuses its whole command over a path git has never seen, so the old path of an
/// untracked node is not in it.
#[test]
fn a_node_git_never_tracked_is_staged_at_its_new_path_alone() {
    let c = Corpus::with_questions();
    let node = c.read(SIBLING);
    std::fs::write(c.path().join(".yidam/corpus/concept/fresh.yml"), node).unwrap();
    let before = index(&c);
    let text = runs(&c, &["rename", "concept/fresh", "concept/fresher"]);
    assert_eq!(index(&c), before);
    assert_eq!(
        stage_line(&text),
        ["add", "-A", ".yidam/corpus/concept/fresher.yml"]
    );
    c.git(&stage_line(&text));
    assert!(index(&c).contains("concept/fresher.yml"));
}

/// A path is read from the directory git is run in, and the ones printed are from the top.
#[test]
fn the_command_works_from_the_directory_the_move_was_run_in() {
    let c = Corpus::with_questions();
    let below = c.path().join(".yidam/corpus");
    let run = common::Run::of(common::yidam().current_dir(&below).args(RENAME));
    assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
    common::git::git(&below, &stage_line(&run.stdout));
    c.git(&["commit", "-qm", subject(&run.stdout)]);
    assert!(!c.dirty(), "{}", run.stdout);
}

/// `git add` of an ignored path stages the rest and fails, which is a commit with the node gone.
#[test]
fn a_node_moved_where_git_ignores_it_is_named() {
    let c = Corpus::with_questions();
    std::fs::write(c.path().join(".gitignore"), "low-flow-statistics.yml\n").unwrap();
    let text = runs(&c, &RENAME);
    let said = format!("git ignores these, so a commit leaves them out:\n  {RENAMED}\n");
    assert!(text.contains(&said), "{text}");
    assert!(!stage_line(&text).contains(&RENAMED), "{text}");
}

/// Up to ten files are named. Past that it names the directories of `.yidam/` they are in.
#[test]
fn a_move_that_touches_many_files_names_their_directories() {
    let c = Corpus::with_questions();
    let node = c.read(SIBLING);
    for n in 0..10 {
        let file = format!(".yidam/corpus/concept/flow-{n}.yml");
        std::fs::write(c.path().join(file), &node).unwrap();
    }
    c.git(&["add", "-A"]);
    c.git(&["commit", "-qm", "observe: ten more"]);
    let text = runs(&c, &["migrate", "class", "concept", "idea"]);
    let args = stage_line(&text);
    assert_eq!(args[..3], ["add", "-A", ".yidam/bench"], "{text}");
    assert!(args.contains(&".yidam/corpus") && args.contains(&".yidam/migrations"));
    c.git(&args);
    both_trees_pass(&c, "a class rename, staged by directory");
    c.git(&["commit", "-qm", subject(&text)]);
    assert!(!c.dirty(), "{text}");
}

/// Nothing is written by a dry run, so there is nothing to stage.
#[test]
fn a_dry_run_names_nothing_to_stage() {
    let c = Corpus::with_questions();
    for args in [
        &["rename", "concept/low-flow", "concept/x", "--dry-run"][..],
        &["migrate", "--dry-run", "class", "gage", "gauge"],
    ] {
        let text = runs(&c, args);
        assert!(
            !text.contains("stage: ") && text.contains("commit: "),
            "{text}"
        );
    }
}

/// A node moved twice between two commits is tracked at a path the second move never saw.
#[test]
fn a_second_move_before_a_commit_stages_the_first_one_too() {
    let c = Corpus::with_questions();
    runs(&c, &RENAME);
    let text = runs(
        &c,
        &["rename", "concept/low-flow-statistics", "concept/flow"],
    );
    assert_eq!(stage_line(&text), ["add", "-A", ".yidam"]);
    c.git(&stage_line(&text));
    both_trees_pass(&c, "two moves, staged");
    c.git(&["commit", "-qm", subject(&text)]);
    assert!(!c.dirty(), "{text}");
    assert!(!index(&c).contains("low-flow"), "{}", index(&c));
}

/// Two nodes moved between two commits, which one file links to. Staging the second move alone
/// takes that file in with its link to the first node's new path, which is not in the index.
#[test]
fn a_move_after_another_nodes_move_stages_both() {
    let c = Corpus::with_questions();
    runs(&c, &RENAME);
    let text = runs(&c, &["rename", "concept/hydropeaking", "concept/ramping"]);
    c.git(&stage_line(&text));
    both_trees_pass(&c, "two nodes moved, staged");
    assert_eq!(stage_line(&text), ["add", "-A", ".yidam"]);
    c.git(&["commit", "-qm", subject(&text)]);
    assert!(!c.dirty(), "{text}");
}

const GAGE: &str = ".yidam/corpus/gage/canyon-outlet.yml";

/// Replace `from` in a file, which has to hold it.
fn edit(c: &Corpus, file: &str, from: &str, to: &str) {
    let text = c.read(file);
    assert!(text.contains(from), "{file} has no {from:?}:\n{text}");
    std::fs::write(c.path().join(file), text.replacen(from, to, 1)).unwrap();
}

/// Run the `stage:` line of a second change, and hold what it staged to both gates.
fn stages_an_earlier_change_too(c: &Corpus, text: &str, when: &str) {
    c.git(&stage_line(text));
    both_trees_pass(c, when);
    let (ok, lint) = c.run(&["lint", "--staged"]);
    assert!(ok, "{when}, `lint --staged` fails: {lint}");
    assert_eq!(stage_line(text), ["add", "-A", ".yidam"], "{when}");
    c.git(&["commit", "-qm", subject(text)]);
    assert!(!c.dirty(), "{when}: {text}");
}

/// A node `low-flow` is not linked from, so that a move of `low-flow` has no reason to write it.
const UNLINKED: &str = ".yidam/corpus/concept/base-flow-separation.yml";

/// Write `concept/n1`, which git does not track and which does not link to `low-flow`.
fn draft(c: &Corpus) {
    let node = c.read(UNLINKED);
    std::fs::write(c.path().join(".yidam/corpus/concept/n1.yml"), node).unwrap();
}

/// The draft, with a link to it from `canyon-outlet`, which also links to `low-flow`.
fn with_a_linked_draft(c: &Corpus) {
    draft(c);
    edit(
        c,
        GAGE,
        "links:\n",
        "links:\n  - target: ../concept/n1.yml\n    relationship: sources-from\n",
    );
}

/// #2894: the first move deletes no tracked file. All it leaves to see is the edit in a file the
/// second one names too. A smoke journey, so that Windows runs it on a pull request.
#[test]
fn journey_smoke_a_move_after_an_untracked_nodes_move_stages_both() {
    let c = Corpus::with_questions();
    with_a_linked_draft(&c);
    runs(&c, &["rename", "concept/n1", "concept/n2"]);
    let text = runs(&c, &["rename", "concept/low-flow", "concept/lf"]);
    stages_an_earlier_change_too(&c, &text, "a move after an untracked node's");
}

/// #2894: a migration that moves nothing leaves no file missing either. `graph-check` passes over
/// what the old line staged here, and `lint` does not.
#[test]
fn a_move_after_a_migration_that_moves_nothing_stages_both() {
    let units = "cubic feet per second";
    // By its constant: the operation's own word is an example's name, and the coverage matrix would
    // credit that example.
    let declared: Vec<&str> = RENAME_UNITS.split(' ').collect();
    let value = ["value", "gage", "units", units, "cfs"];
    for operation in [&declared[..], &value] {
        let c = Corpus::with_questions();
        with_units_set(&c, &format!("    values: [{units}]\n"));
        runs(&c, &[&["migrate"], operation].concat());
        let text = runs(&c, &["rename", "gage/canyon-outlet", "gage/outlet"]);
        let when = format!("a move after `migrate {}`", operation[0]);
        stages_an_earlier_change_too(&c, &text, &when);
    }
}

/// A file outside `.yidam/` can be what two changes both edit, and it is still named.
#[test]
fn a_page_outside_the_corpus_that_two_moves_edit_stages_both() {
    let c = Corpus::with_questions();
    let page = "docs/flows.md";
    std::fs::create_dir_all(c.path().join("docs")).unwrap();
    let low_flow = "[low flow](../.yidam/corpus/concept/low-flow.yml)\n";
    std::fs::write(c.path().join(page), low_flow).unwrap();
    c.git(&["add", "-A"]);
    c.git(&["commit", "-qm", "observe: a page"]);
    draft(&c);
    let both = format!("{low_flow}[a draft](../.yidam/corpus/concept/n1.yml)\n");
    std::fs::write(c.path().join(page), both).unwrap();
    runs(&c, &["rename", "concept/n1", "concept/n2"]);
    let text = runs(&c, &RENAME);
    assert_eq!(stage_line(&text), ["add", "-A", ".yidam", page]);
    c.git(&stage_line(&text));
    c.git(&["commit", "-qm", subject(&text)]);
    assert!(!c.dirty(), "{text}");
}

/// An edit in a file this move does not name has nothing to do with it, tracked or not.
#[test]
fn an_unrelated_edit_does_not_widen_the_line() {
    let c = Corpus::with_questions();
    edit(&c, UNLINKED, "label: ", "label: My ");
    std::fs::write(c.path().join(".yidam/notes.txt"), "mine\n").unwrap();
    let text = runs(&c, &RENAME);
    let args = stage_line(&text);
    assert!(
        args.contains(&LOW_FLOW) && args.contains(&RENAMED) && !args.contains(&".yidam"),
        "{text}"
    );
    c.git(&args);
    both_trees_pass(&c, "a move beside an unrelated edit, staged");
}

/// A reader's edit in a named file looks like an earlier change. The line widens for it only where
/// there is another change under `.yidam/` for it to rest on: else the files it names are all of it.
#[test]
fn an_edit_in_a_named_file_widens_the_line_only_beside_another() {
    for (other, wide) in [(false, false), (true, true)] {
        let c = Corpus::with_questions();
        edit(&c, GAGE, "label: ", "label: The ");
        if other {
            std::fs::write(c.path().join(".yidam/notes.txt"), "mine\n").unwrap();
        }
        let text = runs(&c, &RENAME);
        let args = stage_line(&text);
        assert!(args.contains(&GAGE) != wide, "{text}");
        assert_eq!(args.contains(&".yidam"), wide, "{text}");
        c.git(&args);
        c.git(&["commit", "-qm", subject(&text)]);
        assert!(!c.dirty(), "{text}");
    }
}

/// #2894: a link that points nowhere is in the tree all the same. One that was deleted is not.
#[cfg(unix)]
#[test]
fn a_dangling_symlink_is_not_a_missing_file() {
    for deleted in [false, true] {
        let c = Corpus::with_questions();
        let link = c.path().join(".yidam/dangling");
        std::os::unix::fs::symlink("nowhere", &link).unwrap();
        c.git(&["add", "-A"]);
        c.git(&["commit", "-qm", "sketch: a link to nothing"]);
        if deleted {
            std::fs::remove_file(&link).unwrap();
        }
        let text = runs(&c, &RENAME);
        assert_eq!(stage_line(&text).contains(&".yidam"), deleted, "{text}");
    }
}

/// #2909: git prints the bytes of a name, and one that is not UTF-8 decodes to a name no file has.
/// APFS and Windows refuse such a name.
#[cfg(target_os = "linux")]
#[test]
fn a_name_that_is_not_utf_8_is_not_a_missing_file() {
    use std::os::unix::ffi::OsStrExt as _;
    let c = Corpus::with_questions();
    let name = std::ffi::OsStr::from_bytes(b".yidam/caf\xe9.txt");
    std::fs::write(c.path().join(name), "a\n").unwrap();
    c.git(&["add", "-A"]);
    c.git(&["commit", "-qm", "sketch: a name in Latin-1"]);
    let text = runs(&c, &RENAME);
    assert!(!stage_line(&text).contains(&".yidam"), "{text}");
}

/// Git reads `[1]` in a path as a pattern, which `flow1.yml` matches and `flow[1].yml` need not.
#[test]
fn a_name_git_would_read_as_a_pattern_stages_that_file_alone() {
    for below in ["", ".yidam/corpus"] {
        let c = Corpus::with_questions();
        let other = ".yidam/corpus/concept/flow1.yml";
        let node = c.read(UNLINKED);
        std::fs::write(c.path().join(other), node).unwrap();
        let dir = c.path().join(below);
        let to = ["rename", "concept/low-flow", "concept/flow[1]"];
        let run = common::Run::of(common::yidam().current_dir(&dir).args(to));
        assert_eq!(run.code, 0, "{}{}", run.stdout, run.stderr);
        common::git::git(&dir, &stage_line(&run.stdout));
        assert!(index(&c).contains("concept/flow[1].yml"), "{}", run.stdout);
        assert!(!index(&c).contains("concept/flow1.yml"), "{}", run.stdout);
    }
}

/// `to_stage`. It fails where the field is absent, which is not the same as empty.
fn to_stage(report: &serde_json::Value) -> Vec<&str> {
    let paths = report["to_stage"].as_array();
    let paths = paths.unwrap_or_else(|| panic!("no `to_stage` array in {report}"));
    paths.iter().map(|p| p.as_str().expect("a path")).collect()
}

/// Stage `paths` the way a script does, which passes each one as it was printed.
fn add_literally(c: &Corpus, paths: &[&str]) {
    let add = ["--literal-pathspecs", "add", "-A", "--"];
    c.git(&[&add[..], paths].concat());
}

#[test]
fn json_lists_the_paths_the_text_names() {
    let list: &[&str] = &["migrate", "remove-property", "reach", "regulated"];
    let moves = MOVES.iter().map(|(args, ..)| *args);
    for args in moves.chain([list]) {
        let when = args.join(" ");
        let text = runs(&ready_for(args), args);
        let c = ready_for(args);
        let report = report(&c, args);
        let paths = to_stage(&report);
        assert_eq!(stage_line(&text)[2..], paths, "{when}");
        assert!(!paths.is_empty(), "{when}");

        add_literally(&c, &paths);
        both_trees_pass(&c, &format!("{when}, staged from JSON"));
        c.git(&["commit", "-qm", report["commit_subject"].as_str().unwrap()]);
        assert!(!c.dirty(), "{when} left something out of its commit");
    }
}

/// The directories the text falls back to are what JSON lists too: `.yidam` over a move nobody
/// staged, and the areas of `.yidam/` past ten files.
#[test]
fn json_lists_a_directory_where_the_text_names_one() {
    let c = Corpus::with_questions();
    runs(&c, &RENAME);
    let after = report(&c, &["rename", "concept/hydropeaking", "concept/ramping"]);
    assert_eq!(to_stage(&after), [".yidam"]);

    let c = Corpus::with_questions();
    let node = c.read(SIBLING);
    for n in 0..10 {
        let file = format!(".yidam/corpus/concept/flow-{n}.yml");
        std::fs::write(c.path().join(file), &node).unwrap();
    }
    c.git(&["add", "-A"]);
    c.git(&["commit", "-qm", "observe: ten more"]);
    let many = report(&c, &["migrate", "class", "concept", "idea"]);
    let paths = to_stage(&many);
    assert!(paths.contains(&".yidam/corpus"), "{paths:?}");
    add_literally(&c, &paths);
    c.git(&["commit", "-qm", "migrate: many"]);
    assert!(!c.dirty(), "{paths:?}");
}

/// A shell and git each read a name their own way. The text quotes for both, and JSON for neither.
#[test]
fn json_lists_a_path_as_it_is_on_disk_and_leaves_out_an_ignored_one() {
    let c = Corpus::with_questions();
    let odd = ".yidam/corpus/concept/flow[1].yml";
    let moved = report(&c, &["rename", "concept/low-flow", "concept/flow[1]"]);
    let paths = to_stage(&moved);
    assert!(
        paths.contains(&odd) && paths.contains(&LOW_FLOW),
        "{paths:?}"
    );
    add_literally(&c, &paths);
    c.git(&["commit", "-qm", "migrate: an odd name"]);
    assert!(!c.dirty(), "{paths:?}");

    let c = Corpus::with_questions();
    std::fs::write(c.path().join(".gitignore"), "low-flow-statistics.yml\n").unwrap();
    let ignored = report(&c, &RENAME);
    let paths = to_stage(&ignored);
    assert!(
        paths.contains(&LOW_FLOW) && !paths.contains(&RENAMED),
        "{paths:?}"
    );
}

/// The array is there and empty for a dry run, a refusal, a migration with nothing to do, and a
/// corpus that is in no repository.
#[test]
fn json_has_an_empty_list_where_there_is_nothing_to_stage() {
    let c = Corpus::with_questions();
    // `scaffold --entry gemini` then has nothing to do.
    std::fs::write(c.path().join("GEMINI.md"), "@AGENTS.md\n").unwrap();
    c.git(&["add", "-A"]);
    c.git(&["commit", "-q", "-m", "scaffold: gemini"]);
    for (args, blocked) in [
        (
            &["rename", "concept/low-flow", "concept/x", "--dry-run"][..],
            false,
        ),
        (&["migrate", "--dry-run", "class", "gage", "gauge"], false),
        (
            &["rename", "concept/low-flow", "concept/hydropeaking"],
            true,
        ),
        (&["migrate", "class", "gage", "concept"], true),
        (&["migrate", "scaffold", "--entry", "gemini"], false),
    ] {
        let report = report(&c, args);
        assert_eq!(to_stage(&report), [""; 0], "{args:?}");
        assert_eq!(report["applied"], false, "{args:?}");
        let why = report["blocked"].as_array().unwrap();
        assert_eq!(!why.is_empty(), blocked, "{args:?}: {why:?}");
    }
    assert!(!c.dirty());

    std::fs::remove_dir_all(c.path().join(".git")).unwrap();
    let outside = report(&c, &RENAME);
    assert_eq!(outside["applied"], true);
    assert_eq!(to_stage(&outside), [""; 0]);
}
