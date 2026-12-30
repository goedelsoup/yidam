//! `yidam/design/` is a copy of a rigpai/design release, and nobody edits it here (#3295).
//!
//! `mise run design-update <version>` writes the copy and `yidam/design.lock`, which holds a
//! checksum of every file it placed. This compares the two, so a change made here and not in
//! rigpai/design fails before the next update silently undoes it.
//!
//! The checks that used to run here on the system itself (its token sets, its barrel, how
//! legible the logo is) run in rigpai/design on every change, and a copy that matches the lock
//! has passed them. That argument holds only while this file does.
//!
//! It reads no network, so it cannot tell a lock edited to match a hand edit from an honest one.
//! Both files are then in the diff, and running the update for the same version undoes them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use sha2::{Digest as _, Sha256};

use crate::common::{repo_root, repo_walk};

const LOCK: &str = "yidam/design.lock";
const DESIGN: &str = "yidam/design";

/// Where the bundle's icons land outside `yidam/design/`, and the images in each that are logos.
///
/// An image in one of these that the lock does not name is a second mark. One shipped in the
/// editor for months before anything went looking, and rigpai/design cannot see these
/// directories. `public/` holds the guides' figures as well, in `diagrams/`, which
/// `render-diagrams.mjs --check` holds.
const ICON_DIRS: &[(&str, &[&str])] = &[
    ("yidam/web/docs/public", &["svg"]),
    ("yidam/web/docs/src/assets", &["svg", "png"]),
    ("yidam/editors/vscode/resources", &["svg", "png"]),
];
const NOT_LOGOS: &str = "yidam/web/docs/public/diagrams/";

/// The version line, and each `<sha256>  <path>` line as path to checksum.
fn parse(lock: &str) -> (Option<&str>, BTreeMap<String, String>) {
    let version = lock.lines().find_map(|l| l.strip_prefix("version "));
    let files = lock
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once("  "))
        .map(|(sum, path)| (path.to_string(), sum.to_string()))
        .collect();
    (version, files)
}

/// Every way the files differ from the lock, one line each. Both map a path to a checksum.
fn drift(locked: &BTreeMap<String, String>, found: &BTreeMap<String, String>) -> Vec<String> {
    let paths: BTreeSet<&String> = locked.keys().chain(found.keys()).collect();
    paths
        .into_iter()
        .filter_map(|path| match (locked.get(path), found.get(path)) {
            (Some(want), Some(got)) if want == got => None,
            (Some(_), Some(_)) => Some(format!("  changed: {path}")),
            (Some(_), None) => Some(format!("  missing: {path}")),
            _ => Some(format!("  extra:   {path}")),
        })
        .collect()
}

fn checksum(path: &Path) -> String {
    hex::encode(Sha256::digest(
        std::fs::read(path).expect("a copied file is readable"),
    ))
}

/// Add each file the lock names that is on disk and not in `found`.
///
/// The update places whatever the bundle has for the editor, and [`ICON_DIRS`] looks only for
/// images. Without this, a font or any other type it placed would be reported as missing.
fn add_locked(
    root: &Path,
    locked: &BTreeMap<String, String>,
    found: &mut BTreeMap<String, String>,
) {
    for rel in locked.keys() {
        let path = root.join(rel);
        let is_file = path.symlink_metadata().is_ok_and(|m| m.is_file());
        if is_file && !found.contains_key(rel) {
            found.insert(rel.clone(), checksum(&path));
        }
    }
}

/// The files to hold to the lock, each with its checksum: every file it names, all of
/// `yidam/design/`, and the images in [`ICON_DIRS`]. The last two are walked rather than asked
/// of git, so an untracked file counts.
fn copied_files(locked: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let root = repo_root();
    let mut out = BTreeMap::new();
    let mut take = |dir: &str, wanted: &dyn Fn(&str) -> bool| {
        for entry in repo_walk(&root.join(dir)) {
            if !entry.file_type().is_file() {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(&root)
                .unwrap_or(entry.path())
                .to_string_lossy()
                .replace('\\', "/");
            if wanted(&rel) {
                out.insert(rel, checksum(entry.path()));
            }
        }
    };
    take(DESIGN, &|_| true);
    for (dir, extensions) in ICON_DIRS {
        take(dir, &|rel| {
            let extension = rel.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            extensions.contains(&extension.as_str()) && !rel.starts_with(NOT_LOGOS)
        });
    }
    add_locked(&root, locked, &mut out);
    out
}

#[test]
fn the_design_system_is_the_release_the_lock_names() {
    let text = std::fs::read_to_string(repo_root().join(LOCK))
        .unwrap_or_else(|e| panic!("{LOCK} is unreadable: {e}"));
    let (version, locked) = parse(&text);
    let version = version.unwrap_or_else(|| panic!("{LOCK} has no `version` line"));

    // Each place the update writes to, so that a lock cut short or a walk that found nothing
    // cannot agree with the other.
    for dir in ICON_DIRS.iter().map(|(d, _)| *d).chain([DESIGN]) {
        let prefix = format!("{dir}/");
        assert!(
            locked.keys().any(|p| p.starts_with(&prefix)),
            "{LOCK} names no file under {prefix}"
        );
    }

    let drift = drift(&locked, &copied_files(&locked));
    assert!(
        drift.is_empty(),
        "these differ from rigpai/design v{version}, which {LOCK} records:\n{}\n\n\
         The design system is a copy, and the next update would undo a change made here. Make \
         it in https://github.com/rigpai/design, release it, then run `mise run design-update \
         <version>`. To drop the change, run `mise run design-update {version}`, and delete an \
         extra file outside {DESIGN}/ by hand.",
        drift.join("\n")
    );
}

#[test]
fn a_changed_a_missing_and_an_extra_file_are_each_reported() {
    let (version, locked) = parse("# a comment  here\nversion 1.2.3\naa  d/a\nbb  d/b\n");
    assert_eq!(version, Some("1.2.3"));
    assert_eq!(drift(&locked, &locked), Vec::<String>::new());

    let files = |list: &[(&str, &str)]| -> BTreeMap<String, String> {
        list.iter()
            .map(|(p, s)| (p.to_string(), s.to_string()))
            .collect()
    };
    let cases: [(&[(&str, &str)], &str); 3] = [
        (&[("d/a", "aa"), ("d/b", "cc")], "  changed: d/b"),
        (&[("d/a", "aa")], "  missing: d/b"),
        (
            &[("d/a", "aa"), ("d/b", "bb"), ("d/c", "aa")],
            "  extra:   d/c",
        ),
    ];
    for (found, said) in cases {
        assert_eq!(drift(&locked, &files(found)), [said]);
    }
}

/// The update places every file of the bundle's `icons/vscode/`, whatever its type.
#[test]
fn a_locked_file_of_any_type_is_compared() {
    let root = tempfile::tempdir().unwrap();
    let icon = root.path().join("yidam.woff");
    std::fs::write(&icon, "font").unwrap();
    let (_, locked) = parse(&format!("{}  yidam.woff\n", checksum(&icon)));
    let against_disk = || {
        let mut found = BTreeMap::new();
        add_locked(root.path(), &locked, &mut found);
        drift(&locked, &found)
    };

    assert_eq!(against_disk(), Vec::<String>::new());
    std::fs::write(&icon, "edited").unwrap();
    assert_eq!(against_disk(), ["  changed: yidam.woff"]);
    std::fs::remove_file(&icon).unwrap();
    assert_eq!(against_disk(), ["  missing: yidam.woff"]);
}
