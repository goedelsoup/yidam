//! A corpus written for a later binary than the one reading it (#2592, RFC-0099 D5).
//!
//! The config tables refuse a key they do not know, so an older binary stops at the first key a
//! later release added. serde's error names the key and not the cause. The `release` field of
//! `.yidam.toml` already says which release a repository installs, so where that is newer than
//! this binary, the refusal says so first and names what to install.
//!
//! Every strict reader of a file a person writes for a corpus asks here (#2763, #2749), and so do
//! the readers of what a re-vendor writes from the pinned release: a pack, a kuten profile and
//! `routes.yml`. `docs/versioning.md` lists the files. `doctor`'s `release` row asks too, and
//! needs no refusal to answer.
//!
//! ## How versions compare
//!
//! As releases, number by number. `cli/v0.9.0` is older than `cli/v0.10.0`.
//!
//! - **A pin past a release**, `cli/v0.23.0+5`, counts as that release. Against a 0.23.0 binary it
//!   may be newer, and there is no release to name, so a refusal keeps the plain error.
//! - **A pin on a pre-release** is not a release, and nothing here writes one.
//! - **A build from an untagged commit** carries the version its `Cargo.toml` declares, which is
//!   the last release until the next one is prepared. It counts as that version.
//! - **A pre-release binary**, `0.37.0-rc.1`, is older than `0.37.0` and newer than `0.36.0`.
//!
//! ## What this cannot tell
//!
//! A corpus with no `.yidam.toml` says nothing about its release, and a repository authored with
//! a newer binary than it pins has a pin that understates. Both get the plain error. So does a value
//! of the wrong type.
//!
//! An installed dependency carries no pin, and the pin of the corpus that installed it says nothing
//! of it. A refusal there opens with [`NoRelease`], which says the question has no answer.

use crate::provenance::{base_release, release_version, Pin, MANIFEST};
use std::path::{Path, PathBuf};

/// What `.yidam.toml` says about the running binary's age. Each holds the field as written.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Pinned {
    /// No pin, no `release` in it, `unreleased`, or a value that names no release.
    Unnamed(Option<String>),
    /// The pin names this binary's release, or an earlier one.
    Reached(String),
    /// The pin is commits past this binary's own release, so the corpus may be newer. No release
    /// holds those commits yet, so there is none to name.
    Past(String),
    /// The pin names a later release than this binary.
    Newer(NewerCorpus),
}

/// The pin names a release later than this binary. Displays as the one line a refusal opens
/// with, and is an `anyhow` context, so a caller can find it with `downcast_ref`.
///
/// The line says `may`. A mistyped key under a newer pin is refused the same way, and this binary
/// cannot tell it from one a later release added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewerCorpus {
    /// The release to install, as its tag: `cli/v0.37.0`.
    pub(crate) release: String,
    /// The pin's `release` as written: `cli/v0.37.0+5`.
    pinned: String,
    running: String,
}

impl NewerCorpus {
    /// The comparison alone, for `doctor`'s `release` row, which has no refusal to explain.
    pub(crate) fn comparison(&self) -> String {
        format!(
            "this corpus is pinned to {}, newer than this binary (yidam {})",
            self.pinned, self.running
        )
    }
}

impl std::fmt::Display for NewerCorpus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}, which may be why it is refused: install {}",
            self.comparison(),
            self.release
        )
    }
}

/// Where the `.yidam.toml` beside a refused file is. Read only once the file is refused.
#[derive(Debug, Clone)]
pub(crate) enum PinAt {
    /// The root of a corpus on disk.
    Disk(PathBuf),
    /// A corpus's root in its checkout, and the commit the file was read at.
    Commit(PathBuf, String),
    /// The copy of the dependency of this name under `.yidam/tonpa/`, which carries no pin.
    Installed(String),
    /// No corpus holds the file.
    Nowhere,
}

impl PinAt {
    fn read(&self) -> Option<String> {
        match self {
            Self::Disk(root) => manifest(root),
            // The `./` names it from the corpus's root, which may be below the repository's.
            Self::Commit(root, sha) => crate::git::Git::new(root)
                .args(["cat-file", "blob"])
                .rev(format!("{sha}:./{MANIFEST}"))
                .try_run(),
            Self::Installed(_) | Self::Nowhere => None,
        }
    }
}

/// A file refused in an installed copy, whose release nothing records (#2749). Displays as the
/// line the refusal opens with, in place of a [`NewerCorpus`].
///
/// The host's pin is left out. It names what the host installs, and the dependency's author chose
/// their own release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NoRelease {
    dependency: String,
}

impl std::fmt::Display for NoRelease {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the installed copy of `{}` does not record the yidam release it was written for, so \
             this binary (yidam {}) cannot tell whether a later one added what it refuses",
            self.dependency,
            env!("CARGO_PKG_VERSION")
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
        .and_then(|text| Pin::parse(text).ok())
        .and_then(|pin| pin.release);
    let named = field.as_deref().map(base_release);
    let (Some(release), Some(pin), Some(running_at)) = (
        named,
        named.and_then(release_version),
        running_version(running),
    ) else {
        return Pinned::Unnamed(field);
    };
    let written = field.clone().unwrap_or_default();
    if (pin, true) > running_at {
        Pinned::Newer(NewerCorpus {
            release: release.to_string(),
            pinned: written,
            running: running.to_string(),
        })
    } else if (pin, true) == running_at && written != release {
        Pinned::Past(written)
    } else {
        Pinned::Reached(written)
    }
}

/// The text of the `.yidam.toml` at `root`, or `None` where there is none to read.
pub(crate) fn manifest(root: &Path) -> Option<String> {
    std::fs::read_to_string(root.join(MANIFEST)).ok()
}

/// A parser's refusal, as the message it gives. Neither parser gives a kind.
pub(crate) trait Refusal {
    fn said(&self) -> std::borrow::Cow<'_, str>;
}

/// The message alone. Its `Display` opens with a source excerpt.
impl Refusal for toml::de::Error {
    fn said(&self) -> std::borrow::Cow<'_, str> {
        self.message().into()
    }
}

impl Refusal for yidam_core::yaml::Error {
    fn said(&self) -> std::borrow::Cow<'_, str> {
        self.to_string().into()
    }
}

/// A YAML refusal a reader kept as text, as [`crate::corpus::Class::malformed`] is.
impl Refusal for str {
    fn said(&self) -> std::borrow::Cow<'_, str> {
        self.into()
    }
}

/// Whether a file was refused for a key, a table or a word this binary does not know. A word is
/// one of a closed set, such as a binding's `direction`, which a later release may add to.
///
/// The parsers give no kind, so this reads the message. The third form is what serde
/// says of the same fault in `except` under `[[due.coverage]]`, an `untagged` table: it tries each
/// shape, drops why each failed, and names none of the keys. So a wrong value there reads as an
/// unknown key too. `[serve] act` is untagged as well and holds no keys, so it is not matched.
///
/// A capability's `run` table is read by hand and words the same two faults itself.
fn is_unknown_name(message: &str) -> bool {
    message.starts_with("unknown field ")
        || message.starts_with("unknown variant ")
        || message.starts_with("data did not match any variant of untagged enum CoverageExcept")
        || crate::capabilities::is_unknown_run_key(message)
}

/// Why `error` may have happened, where the pin names a later release than this binary.
pub(crate) fn cause(error: &(impl Refusal + ?Sized), pin: &PinAt) -> Option<NewerCorpus> {
    if !is_unknown_name(&error.said()) {
        return None;
    }
    release(pin)
}

/// The later release the pin names, if it names one. For a caller that refuses with no parser's
/// error to read, such as `lint` on a file this binary does not read (#3332).
pub(crate) fn release(pin: &PinAt) -> Option<NewerCorpus> {
    match pinned(pin.read().as_deref()) {
        Pinned::Newer(newer) => Some(newer),
        Pinned::Unnamed(_) | Pinned::Reached(_) | Pinned::Past(_) => None,
    }
}

/// `error` as the reader words it, under the line that explains it where there is one.
pub(crate) fn explained(error: anyhow::Error, newer: Option<NewerCorpus>) -> anyhow::Error {
    match newer {
        Some(newer) => error.context(newer),
        None => error,
    }
}

/// `error` under the line that explains it, for a reader whose error still holds the parser's.
/// Any other error comes back as it was.
///
/// A record in a later format is explained too (#3280). It needs no unknown name: the format says
/// that a later yidam wrote it. So is a file left unwritten for the keys it holds (#3282).
pub(crate) fn explain(error: anyhow::Error, pin: &PinAt) -> anyhow::Error {
    if error.is::<crate::record_format::Newer>() || error.is::<crate::record_format::UnknownKeys>()
    {
        let newer = release(pin);
        return explained(error, newer);
    }
    let refused: Option<&dyn Refusal> = error
        .downcast_ref::<toml::de::Error>()
        .map(|e| e as &dyn Refusal)
        .or_else(|| {
            let yaml = error.downcast_ref::<yidam_core::yaml::Error>();
            yaml.map(|e| e as &dyn Refusal)
        });
    let Some(refused) = refused else {
        return error;
    };
    if let PinAt::Installed(dependency) = pin {
        let dependency = dependency.clone();
        return match is_unknown_name(&refused.said()) {
            true => error.context(NoRelease { dependency }),
            false => error,
        };
    }
    let newer = cause(refused, pin);
    explained(error, newer)
}

/// `said`, a refusal a reader keeps as text, with the line that explains it in front.
pub(crate) fn explain_text(said: String, newer: Option<NewerCorpus>) -> String {
    match newer {
        Some(newer) => format!("{newer}: {said}"),
        None => said,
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
        let past = Pinned::Past("cli/v0.36.0+5".to_string());
        assert_eq!(against("cli/v0.36.0+5", "0.36.0"), past);
        reached("cli/v0.35.0+5", "0.36.0");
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

    /// Each parser's words for an unknown name, and for the faults no release explains.
    #[test]
    fn an_unknown_name_is_read_from_either_parser_and_from_kept_text() {
        #[derive(Debug, serde::Deserialize)]
        #[serde(rename_all = "lowercase")]
        enum Word {
            One,
        }
        #[derive(Debug, serde::Deserialize)]
        struct Holder {
            #[allow(dead_code)]
            known: Word,
        }
        #[track_caller]
        fn check<T: serde::de::DeserializeOwned>(at: &PinAt, toml: &str, yaml: &str, named: bool) {
            let error = toml::from_str::<T>(toml).err().unwrap();
            assert_eq!(cause(&error, at).is_some(), named, "{toml}");
            let error = yidam_core::yaml::from_str::<T>(yaml).err().unwrap();
            let kept = error.to_string();
            assert_eq!(cause(&error, at).is_some(), named, "{yaml}: {kept}");
            assert_eq!(cause(kept.as_str(), at).is_some(), named, "{yaml}: {kept}");
            // Under a context, as a reader hands it over.
            let error = explain(anyhow::Error::new(error).context("parsing a file"), at);
            assert_eq!(error.downcast_ref::<NewerCorpus>().is_some(), named);
        }
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join(MANIFEST), pin("cli/v99.0.0")).unwrap();
        let at = PinAt::Disk(tmp.path().to_path_buf());
        check::<crate::corpus::Interval>(&at, "later = 1", "later: 1", true);
        check::<Holder>(&at, "known = 'two'", "known: two", true);
        check::<Holder>(&at, "known = [", "known: [", false);
        check::<Holder>(&at, "known = [1, 2]", "known: [1, 2]", false);
    }

    /// This binary's own version must read, or every comparison would say nothing.
    #[test]
    fn this_binary_has_a_version_that_compares() {
        assert!(running_version(env!("CARGO_PKG_VERSION")).is_some());
    }
}
