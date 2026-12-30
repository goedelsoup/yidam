//! `scripts/fleet-check.py` tells a changed verdict from an unchanged one.
//!
//! The script compares two binaries over the derived repositories on one machine, and no runner
//! has those repositories. What can be held here is that it notices: a comparison that reads
//! nothing prints the same "0 unexplained" as one that finds nothing. So it is run over one
//! shipped example, with this build on one side and a wrapper around it on the other that
//! changes one thing about what this build says.

use crate::common;
use common::{Example, Run};

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

struct Fleet {
    dir: tempfile::TempDir,
    corpus: Example,
}

impl Fleet {
    fn new() -> Self {
        let fleet = Self {
            dir: tempfile::tempdir().unwrap(),
            corpus: Example::materialize("streamflow"),
        };
        let manifest = format!("# one repository\n{}\n", fleet.corpus.path().display());
        std::fs::write(fleet.at("fleet.txt"), manifest).unwrap();
        fleet
    }

    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// This build, reached through a script that runs `edit` over the arguments `"$@"`.
    ///
    /// `$REAL` is the build. The version is always answered as `0.34.0`, a release whose
    /// successor's upgrade notes are filed, so what the notes explain does not move.
    fn wrapped(&self, name: &str, edit: &str) -> PathBuf {
        let path = self.at(name);
        let script = format!(
            "#!/bin/sh\nREAL='{}'\n[ \"$1\" = --version ] && {{ echo 'yidam 0.34.0 (0stub0)'; exit 0; }}\n{edit}\nexec \"$REAL\" \"$@\"\n",
            common::yidam().get_program().to_string_lossy()
        );
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// The script, with an unchanged build as the base.
    fn check(&self, candidate: &Path, extra: &[&str]) -> Run {
        self.check_from(&common::repo_root(), candidate, extra)
    }

    /// [`Fleet::check`], with the script and the upgrade notes of the tree at `root`.
    fn check_from(&self, root: &Path, candidate: &Path, extra: &[&str]) -> Run {
        let base = self.wrapped("base", "");
        Run::of(
            common::cleared("python3")
                .arg(root.join("scripts/fleet-check.py"))
                .arg("--manifest")
                .arg(self.at("fleet.txt"))
                .arg("--keep")
                .arg(self.at("keep"))
                .arg("--base")
                .arg(base)
                .arg("--candidate")
                .arg(candidate)
                .args(extra),
        )
    }
}

/// A `lint` whose report gains one finding under `check`, with the exit code it had.
fn lint_gains(check: &str) -> String {
    format!(
        r#"if [ "$1" = lint ]; then "$REAL" "$@" | python3 -c '
import json, sys
report = json.load(sys.stdin)
report["checks"].append({{"id": "{check}", "violations": [{{"node": "secret-node", "detail": "", "severity": "warn"}}]}})
print(json.dumps(report))'; exit 0; fi"#
    )
}

#[test]
fn the_same_build_on_both_sides_is_no_change() {
    let fleet = Fleet::new();
    let same = fleet.wrapped("same", "");
    let run = fleet.check(&same, &[]);
    run.ok();
    assert!(
        run.said()
            .contains("1 of 1 repositories with no verdict changed")
            && !run.said().contains("the output is not"),
        "{}",
        run.said()
    );
}

#[test]
fn a_changed_exit_code_fails_until_it_is_expected() {
    let fleet = Fleet::new();
    let exits = fleet.wrapped("exits", "[ \"$1\" = claims ] && exit 3");
    let run = fleet.check(&exits, &[]);
    run.failed();
    assert!(
        run.said().contains("CHANGED  claims: exit 0 -> 3"),
        "{}",
        run.said()
    );

    fleet.check(&exits, &["--expect", "claims"]).ok();
}

/// A new finding fails, and an upgrade note naming its check explains it. The finding's node is
/// a private repository's text, so it is never printed.
#[test]
fn a_lint_change_fails_unless_an_upgrade_note_names_the_check() {
    let fleet = Fleet::new();
    let silent = fleet.wrapped("silent", &lint_gains("no-note-names-this"));
    let run = fleet.check(&silent, &[]);
    run.failed();
    let said = run.said();
    assert!(
        said.contains("CHANGED  lint no-note-names-this (new check): +1 -0"),
        "{said}"
    );
    assert!(!said.contains("secret-node"), "{said}");
    assert!(
        !said.contains(&fleet.corpus.path().display().to_string()),
        "{said}"
    );

    // The upgrade notes name this check under `cli/v0.35.0`, on whichever page holds that now,
    // and a staged note that names it answers first.
    let noted = fleet.wrapped("noted", &lint_gains("resolution-independence-mismatch"));
    let run = fleet.check(&noted, &[]);
    run.ok();
    let said = run.said();
    assert!(
        said.contains("[docs/upgrading") || said.contains("[.changes/upgrading/"),
        "{said}"
    );
}

/// A heading a note shows in a code block does not end the note, nor make an old note a new one.
#[test]
fn a_heading_in_a_code_block_does_not_date_what_follows_it() {
    let fleet = Fleet::new();
    let root = fleet.at("tree");
    std::fs::create_dir_all(root.join("scripts")).unwrap();
    std::fs::create_dir_all(root.join("docs")).unwrap();
    for script in ["fleet-check.py", "upgrade_sections.py"] {
        let from = common::repo_root().join("scripts").join(script);
        std::fs::copy(from, root.join("scripts").join(script)).unwrap();
    }
    std::fs::write(
        root.join("docs/upgrading.md"),
        "<!-- file-upgrade-notes: new release sections go below this line -->\n\n\
         ## cli/v0.35.0\n\n### New\n\n```md\n## cli/v0.1.0\n```\n\n`new-check`\n\n\
         ## cli/v0.34.0\n\n### Old\n\n~~~md\n## cli/v0.99.0\n~~~\n\n`old-check`\n",
    )
    .unwrap();

    let noted = fleet.wrapped("noted", &lint_gains("new-check"));
    let run = fleet.check_from(&root, &noted, &[]);
    run.ok();
    assert!(
        run.said().contains("noted    lint new-check"),
        "{}",
        run.said()
    );

    let shipped = fleet.wrapped("shipped", &lint_gains("old-check"));
    let run = fleet.check_from(&root, &shipped, &[]);
    run.failed();
    assert!(
        run.said().contains("CHANGED  lint old-check"),
        "{}",
        run.said()
    );
}

#[test]
fn a_command_that_writes_to_the_tree_fails() {
    let fleet = Fleet::new();
    let writes = fleet.wrapped("writes", "[ \"$1\" = due ] && : > left-behind");
    let run = fleet.check(&writes, &[]);
    run.failed();
    assert!(
        run.said()
            .contains("due: the candidate wrote 1 path(s) to the working tree"),
        "{}",
        run.said()
    );
}

/// Not comparing is its own exit code, so a report nobody could read does not pass.
#[test]
fn a_report_it_cannot_read_is_not_a_pass() {
    let fleet = Fleet::new();
    let garbled = fleet.wrapped("garbled", "[ \"$1\" = lint ] && { echo '{}'; exit 0; }");
    let run = fleet.check(&garbled, &[]);
    assert_eq!(run.code, 2, "{}", run.said());
    assert!(run.said().contains("1 not compared"), "{}", run.said());
}
