//! Every `yidam` command the scaffold's workflows spell is one this binary has (#2601).
//!
//! A test of the binary rather than of `tests/suite`, because the command tree is built here
//! and reading `--help` back would see neither hidden commands nor aliases.
//! `doctor`'s `workflows` check reads a derived repository through the same
//! [`yidam::scan_workflows`].

use std::path::Path;

use clap::CommandFactory as _;

#[test]
fn every_command_a_scaffold_workflow_calls_is_one_this_binary_has() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sadhana/github/workflows");
    let found = yidam::scan_workflows(&dir, &yidam::cli::Cli::command());
    assert!(
        !found.files.is_empty() && found.calls > 0,
        "no `yidam` call found in {}: {:?}",
        dir.display(),
        found.files,
    );
    assert!(
        found.unknown.is_empty(),
        "a scaffold workflow calls what this binary does not have. Every new repository \
         would carry it, and no re-vendor would take it out:\n{:#?}",
        found.unknown,
    );
    assert!(
        found.skipped.is_empty(),
        "{} call(s) in the scaffold could not be read, so nothing holds them to the binary. \
         Spell the command out, or teach `workflow_calls` to read it:\n{:#?}",
        found.skipped.len(),
        found.skipped,
    );
}
