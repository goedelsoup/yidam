//! A corpus written for a later binary than the one reading it (#2592, RFC-0099 D5).
//!
//! The config tables refuse a key they do not know, so an older binary stops at the first key a
//! later release added. serde's error names the key and not the cause. The `release` field of
//! `.yidam.toml` already says which release a repository installs, so where that is newer than
//! this binary, the refusal says so first and names what to install.
//!
//! The strict readers of `.yidam/config.toml`, `.yidam/tonpa.toml` and `role.toml` ask here, and
//! so does `doctor`'s `release` row, which needs no refusal to answer.
//!
//! ## How versions compare
//!
//! As releases, number by number. `cli/v0.9.0` is older than `cli/v0.10.0`.
//!
//! - **A pin past a release**, `cli/v0.23.0+5`, counts as that release. No later one is named.
//! - **A pin on a pre-release** is not a release, and nothing here writes one.
//! - **A build from an untagged commit** carries the version its `Cargo.toml` declares, which is
//!   the last release until the next one is prepared. It counts as that version.
//! - **A pre-release binary**, `0.37.0-rc.1`, is older than `0.37.0` and newer than `0.36.0`.
//!
//! ## What this cannot tell
//!
//! A corpus with no `.yidam.toml` says nothing about its release, and a repository authored with
//! a newer binary than it pins has a pin that understates. Both get the plain error.

use crate::provenance::{base_release, release_version, MANIFEST};
use std::path::Path;

/// What `.yidam.toml` says about the running binary's age.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Pinned {
    /// No pin, no `release` in it, `unreleased`, or a value that names no release. The field as
    /// written, where there is one.
    Unnamed(Option<String>),
    /// The pin names this binary's release, or an earlier one.
    Reached(String),
    /// The pin names a later release than this binary.
    Newer(NewerCorpus),
}

/// The pin names a release later than this binary. Displays as the one line a refusal opens
/// with, and is an `anyhow` context, so a caller can find it with `downcast_ref`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewerCorpus {
    /// The release to install, as its tag: `cli/v0.37.0`.
    pub(crate) release: String,
    running: String,
}

impl std::fmt::Display for NewerCorpus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { release, running } = self;
        write!(
            f,
            "this corpus is pinned to {release}, newer than this binary (yidam {running}): \
             install {release} to read it"
        )
    }
}

/// This binary's version, and whether it is the release of that number. `false` sorts first, so
/// a pre-release is older than the release it leads to.
fn running_version(version: &str) -> Option<((u64, u64, u64), bool)> {
    let version = version.split_once('+').map_or(version, |(v, _)| v);
    let (numbers, released) = match version.split_once('-') {
        Some((numbers, _)) => (numbers, false),
        None => (version, true),
    };
    Some((release_version(&format!("cli/v{numbers}"))?, released))
}

/// Compare the pin in `manifest`, the text of a `.yidam.toml`, with this binary.
pub(crate) fn pinned(manifest: Option<&str>) -> Pinned {
    compare(manifest, env!("CARGO_PKG_VERSION"))
}

fn compare(manifest: Option<&str>, running: &str) -> Pinned {
    let field = manifest
        .and_then(|text| toml::from_str::<toml::Value>(text).ok())
        .and_then(|v| Some(v.get("yidam")?.get("release")?.as_str()?.trim().to_string()));
    let named = field.as_deref().map(base_release);
    let (Some(release), Some(pin), Some(running_at)) = (
        named,
        named.and_then(release_version),
        running_version(running),
    ) else {
        return Pinned::Unnamed(field);
    };
    if (pin, true) > running_at {
        Pinned::Newer(NewerCorpus {
            release: release.to_string(),
            running: running.to_string(),
        })
    } else {
        Pinned::Reached(release.to_string())
    }
}

/// The text of the `.yidam.toml` at `root`, or `None` where there is none to read.
pub(crate) fn manifest(root: &Path) -> Option<String> {
    std::fs::read_to_string(root.join(MANIFEST)).ok()
}

/// Whether a file was refused for a key this binary does not know.
///
/// `toml` gives the message and no kind, so this reads the message. The second form is what serde
/// says of the same fault in an `untagged` table, `except` in `[[due.coverage]]` being the one:
/// it tries each shape, drops why each failed, and names none of the keys.
fn is_unknown_key(error: &toml::de::Error) -> bool {
    let message = error.message();
    message.starts_with("unknown field ")
        || message.starts_with("data did not match any variant of untagged enum ")
}

/// Why `error` happened, where the answer is that the corpus is newer than this binary.
pub(crate) fn cause(error: &toml::de::Error, manifest: Option<&str>) -> Option<NewerCorpus> {
    if !is_unknown_key(error) {
        return None;
    }
    match pinned(manifest) {
        Pinned::Newer(newer) => Some(newer),
        Pinned::Unnamed(_) | Pinned::Reached(_) => None,
    }
}

/// `error` as the reader words it, under the line that explains it where there is one.
pub(crate) fn explained(error: anyhow::Error, newer: Option<NewerCorpus>) -> anyhow::Error {
    match newer {
        Some(newer) => error.context(newer),
        None => error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin(release: &str) -> String {
        format!("[yidam]\ncommit = \"abc\"\nrelease = \"{release}\"\n")
    }

    fn against(release: &str, running: &str) -> Pinned {
        compare(Some(&pin(release)), running)
    }

    #[track_caller]
    fn newer(release: &str, running: &str, install: &str) {
        match against(release, running) {
            Pinned::Newer(n) => assert_eq!(n.release, install),
            other => panic!("{release} against {running}: {other:?}"),
        }
    }

    #[track_caller]
    fn reached(release: &str, running: &str) {
        let got = against(release, running);
        assert!(
            matches!(got, Pinned::Reached(_)),
            "{release} against {running}: {got:?}"
        );
    }

    #[test]
    fn releases_compare_by_number_and_not_as_strings() {
        newer("cli/v0.10.0", "0.9.0", "cli/v0.10.0");
        reached("cli/v0.9.0", "0.10.0");
        newer("cli/v0.36.1", "0.36.0", "cli/v0.36.1");
        newer("cli/v1.0.0", "0.99.9", "cli/v1.0.0");
        reached("cli/v0.36.0", "0.36.0");
    }

    /// Commits past a release name no later one, and there is no other to install.
    #[test]
    fn a_pin_past_a_release_counts_as_that_release() {
        reached("cli/v0.36.0+5", "0.36.0");
        newer("cli/v0.37.0+5", "0.36.0", "cli/v0.37.0");
    }

    #[test]
    fn a_pre_release_binary_is_older_than_its_release() {
        newer("cli/v0.37.0", "0.37.0-rc.1", "cli/v0.37.0");
        reached("cli/v0.36.0", "0.37.0-rc.1");
        reached("cli/v0.37.0", "0.37.0+local");
    }

    #[test]
    fn a_pin_that_names_no_release_compares_as_nothing() {
        assert_eq!(compare(None, "0.36.0"), Pinned::Unnamed(None));
        assert_eq!(compare(Some("not toml ["), "0.36.0"), Pinned::Unnamed(None));
        assert_eq!(
            compare(Some("[yidam]\ncommit = \"abc\"\n"), "0.36.0"),
            Pinned::Unnamed(None)
        );
        for field in ["unreleased", "v9.0.0", "cli/v9.0", "cli/v9.0.0-rc.1", ""] {
            assert_eq!(
                against(field, "0.36.0"),
                Pinned::Unnamed(Some(field.to_string()))
            );
        }
    }

    /// This binary's own version must read, or every comparison would say nothing.
    #[test]
    fn this_binary_has_a_version_that_compares() {
        assert!(running_version(env!("CARGO_PKG_VERSION")).is_some());
    }
}
