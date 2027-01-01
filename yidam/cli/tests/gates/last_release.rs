//! The release `record_compat` compares this tree with is the last one (#3284).
//!
//! `[tasks.record-compat]` in `mise.toml` pins it, and a step of the release process moves the
//! pin. A step is forgotten in silence, and the job would then go on passing against a release
//! nobody has. This is what fails.
//!
//! It reads files and nothing else. CI's checkout has no tags, and `cargo test` does not reach the
//! network. `docs/upgrading.md` and the pages it links have a `## cli/v<version>` heading for each
//! release that had notes, and the pull request that prepares a release files its own. So the pin
//! may be no older than the newest heading below this tree's version, and no newer than that
//! version.
//!
//! - **While a release is prepared**, this tree has its version, and it is not out. The heading
//!   below it is the last release, which is what the pin says.
//! - **After it is published**, the pin may still name the one before. `scripts/record-compat.sh`
//!   warns on every run from then on. Failing here would turn `main` red at the moment of a
//!   release, for a change that can only be made after it.
//! - **When the next is prepared**, the heading below is the release the pin missed, and this fails.

use crate::common::{note_headings, repo_root};

type Version = (u64, u64, u64);

/// A final version. A release candidate is none, and nobody is asked to stay on one.
fn version(text: &str) -> Option<Version> {
    let mut parts = text.split('.').map(|p| p.parse().ok());
    let v = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(v)
}

fn pinned(mise: &str) -> String {
    let mise: toml::Value = toml::from_str(mise).expect("mise.toml");
    mise["tasks"]["record-compat"]["env"]["YIDAM_PREVIOUS_VERSION"]
        .as_str()
        .expect("[tasks.record-compat] pins a version")
        .to_string()
}

/// Every release the upgrade notes name.
fn filed() -> Vec<Version> {
    let docs = repo_root().join("docs");
    let mut all = Vec::new();
    for entry in std::fs::read_dir(&docs).expect("docs/").flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("upgrading") && name.ends_with(".md") {
            let text = std::fs::read_to_string(entry.path()).expect("a page of notes");
            let headings = note_headings(&text);
            let tags = headings
                .iter()
                .filter_map(|(_, h)| h.strip_prefix("## cli/v"));
            all.extend(tags.filter_map(version));
        }
    }
    all
}

/// Why `pin` is not the last release before, or at, the version `here`.
fn behind(pin: &str, here: &str, filed: &[Version]) -> Option<String> {
    let Some(at) = version(pin) else {
        return Some(format!("`{pin}` is not a final version, as `0.39.0` is"));
    };
    // What a release candidate comes before is its own final version.
    let here = version(here.split('-').next().unwrap()).expect("the manifest has a version");
    if at > here {
        return Some(format!("{pin} is later than this tree, which is {here:?}"));
    }
    let last = *filed.iter().filter(|v| **v < here).max()?;
    (at < last).then(|| {
        let (major, minor, patch) = last;
        format!("{pin} is not the last release: {major}.{minor}.{patch} is out")
    })
}

#[test]
fn record_compat_is_pinned_to_the_last_release() {
    let filed = filed();
    assert!(
        filed.len() > 30,
        "{} releases in the notes, which named more than 30 when this was written",
        filed.len()
    );
    let mise = std::fs::read_to_string(repo_root().join("mise.toml")).expect("mise.toml");
    if let Some(why) = behind(&pinned(&mise), env!("CARGO_PKG_VERSION"), &filed) {
        panic!(
            "{why}.\nMove `YIDAM_PREVIOUS_VERSION` in `[tasks.record-compat]` of mise.toml, run \
             `mise run record-compat`, and take out each line of `EXPECTED` in \
             tests/suite/record_compat.rs that no longer holds."
        );
    }
}

/// The moments the module doc names, and the two ways a pin is wrong.
#[test]
fn a_pin_left_behind_is_seen_when_the_next_release_is_prepared() {
    let filed = [(0, 38, 0), (0, 39, 0)];
    assert_eq!(behind("0.39.0", "0.39.0", &filed), None);
    let with_next = [&filed[..], &[(0, 40, 0)]].concat();
    assert_eq!(behind("0.39.0", "0.40.0", &with_next), None, "prepared");
    assert_eq!(behind("0.40.0", "0.40.0", &with_next), None, "moved");
    assert!(behind("0.39.0", "0.41.0", &with_next).is_some(), "missed");
    // A patch release with nothing to say has no heading, and may be the pin.
    assert_eq!(behind("0.40.1", "0.41.0", &with_next), None);
    assert!(behind("0.41.0", "0.40.0", &with_next).is_some(), "ahead");
    assert!(behind("0.40.0-rc.1", "0.40.0", &with_next).is_some());
    assert_eq!(behind("0.39.0", "0.40.0-rc.1", &with_next), None);
}
