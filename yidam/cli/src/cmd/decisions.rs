use anyhow::Result;
use std::path::Path;

use crate::corpus::views::{records, render_decisions_log};
use crate::paths::yidam_decisions_dir;
use crate::regen::update_file_regen;

/// The record a corpus named, as a repo-relative path, or `None` when it holds no such one.
///
/// Used where a configuration key points at a decision. A pointer that resolves to nothing
/// is the interesting case, and it is why this returns an `Option` rather than a bool: the
/// caller reports the path it found, so a reader can go and read the argument.
pub(crate) fn find_decision(decisions_dir: &Path, id: &str) -> Option<String> {
    records(decisions_dir)
        .into_iter()
        .find(|d| d.id() == id)
        .map(|d| format!(".yidam/decisions/{}", d.filename()))
}

pub fn decisions_log(root: Option<&std::path::Path>) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let decisions_dir = yidam_decisions_dir(&root);
    let content = render_decisions_log(&decisions_dir);
    crate::regen::emit(&content);
    update_file_regen(
        &decisions_dir.join("README.md"),
        "yidam decisions-log",
        &content,
    )
}
