//! Every decision a command owes, asked in one place (#2692).
//!
//! The roster of commands is clap's, and nothing restates it: [`common::command_tree`] is the
//! tree the binary parses with. What clap cannot know about a command is a judgment, and each
//! judgment is a table a person keeps:
//!
//! - which group `--help-all` lists it in, and whether it writes: `src/help.rs` `GROUPS`;
//! - what it is for, in a reader's words: its row in `docs/cli-reference.md`;
//! - for one that declares `--format`, where its report's fields are checked:
//!   `report_goldens.rs` `COMMANDS`, `LIVE` or `NO_REPORT`;
//! - for one that declares `--root`, what proves it reads the corpus named: `root_flag.rs`
//!   `INVOCATIONS`.
//!
//! Each table once had a test of its own for the command it did not cover, so a new command
//! failed four times, one build after another. The one test here asks every table and prints
//! every decision still owed. Each table keeps the other direction beside it: a row whose
//! command has gone.
//!
//! Two files change with a command and hold no decision. `surface/roster.json` and
//! `tests/goldens/coverage-matrix.{md,json}` are written from the tree, as the usage blocks of
//! `docs/cli-reference.md` are, and `UPDATE_GOLDENS=1 cargo test` writes all three.

use crate::common;
use crate::{cli_reference, report_goldens, root_flag};

/// The commands no group of `GROUPS` places.
fn ungrouped() -> Vec<String> {
    let grouped: Vec<&str> = yidam::help::GROUPS
        .iter()
        .flat_map(|g| g.commands)
        .map(|e| e.name)
        .collect();
    common::commands()
        .into_iter()
        .filter(|name| !grouped.contains(&name.as_str()))
        .map(|command| {
            format!(
                "`{command}` is in no group. In yidam/cli/src/help.rs, add it to the group of \
                 GROUPS it belongs with: `r(\"{command}\")` if running it reads, \
                 `w(\"{command}\")` if running it with no flag writes files in the repository"
            )
        })
        .collect()
}

#[test]
fn every_command_has_each_decision_made() {
    let mut owed = ungrouped();
    owed.extend(cli_reference::decisions_owed());
    owed.extend(report_goldens::decisions_owed());
    owed.extend(root_flag::decisions_owed());
    assert!(
        owed.is_empty(),
        "a command is missing a decision only a person can make:\n\n  - {}\n\nThen \
         `UPDATE_GOLDENS=1 cargo test` writes what follows from clap: the usage blocks of \
         docs/cli-reference.md, surface/roster.json and the coverage matrix.",
        owed.join("\n\n  - ")
    );
}
