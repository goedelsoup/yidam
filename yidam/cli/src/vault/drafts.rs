//! The drafts area: the one part of a vault that can be listed (RFC-0029 §2.2, #429).
//!
//! A server off loopback holds no git write key, so it leaves a proposal here and a scheduled
//! `cluster land --drafts` lands it. The two never speak. Every other artifact is named by a
//! committed record, so [`super::Store`] is asked only about a digest somebody already has. A
//! draft is named by nobody until it lands, so whoever lands it has to be able to look.
//!
//! ```text
//! <vault>/drafts/incoming/<id>.json         a draft's record, named by the digest of its bytes
//! <vault>/drafts/incoming/<digest>.bundle   the git bundle it names
//! <vault>/drafts/settled/<id>.json          what became of it
//! ```
//!
//! # Two directories, because two principals write
//!
//! A server writes `incoming/` and only reads `settled/`. The lander writes `settled/` alone.
//! So a store's own permissions can hold a server to one prefix, which holds no artifact and
//! no outcome. A bundle is kept here rather than under `sha256/` for the same reason: a server
//! that could write there could replace the bytes a later pod trusts by digest.
//!
//! # Nothing here deletes
//!
//! A draft is settled by a second object, not by removing the first, so no principal needs a
//! delete permission. Expiry is the store's: a lifecycle rule over `drafts/`.
//!
//! # A name says nothing about who wrote it
//!
//! Whatever is listed was put there by something the lander does not trust. A read takes a
//! ceiling, and a file store opens only a regular file.

use std::path::PathBuf;

use anyhow::{Context, Result};

use super::store::FileStore;

/// The prefix every draft object is under.
pub(super) const ROOT: &str = "drafts";

/// Which half of the area: what a server wrote, or what a lander said about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    Incoming,
    Settled,
}

impl Area {
    pub fn dir(self) -> &'static str {
        match self {
            Self::Incoming => "incoming",
            Self::Settled => "settled",
        }
    }
}

/// What a read found under a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Absent,
    Bytes(Vec<u8>),
    /// Something is there and it is not a draft object: over the ceiling, or not a file. Told
    /// apart from an error, because reading it again gives the same answer.
    Unreadable(String),
}

/// A store's drafts area.
pub trait Drafts {
    /// Every name directly under `area`, sorted. Empty where nothing was ever written.
    fn list(&self, area: Area) -> Result<Vec<String>>;

    /// The object's bytes, unless they pass `max`.
    fn read(&self, area: Area, name: &str, max: u64) -> Result<Found>;

    /// Write the object whole. A reader finds all of it or none of it.
    fn write(&self, area: Area, name: &str, bytes: &[u8]) -> Result<()>;
}

/// Why an object over the ceiling is not read, in the words every store uses.
pub(super) fn too_large(name: &str, max: u64) -> Found {
    Found::Unreadable(format!("{name} is over the {max}-byte limit for a draft"))
}

fn dir(store: &FileStore, area: Area) -> PathBuf {
    store.root().join(ROOT).join(area.dir())
}

impl Drafts for FileStore {
    fn list(&self, area: Area) -> Result<Vec<String>> {
        let dir = dir(self, area);
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e).with_context(|| format!("listing {}", dir.display())),
        };
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry.with_context(|| format!("listing {}", dir.display()))?;
            if let Ok(name) = entry.file_name().into_string() {
                names.push(name);
            }
        }
        names.sort();
        Ok(names)
    }

    fn read(&self, area: Area, name: &str, max: u64) -> Result<Found> {
        use std::io::Read as _;
        let path = dir(self, area).join(name);
        let reading = || format!("reading {}", path.display());
        // Without following a link. A server that writes this directory could name a link after
        // a draft, and the lander's pod holds a key a link could point at.
        let meta = match std::fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Found::Absent),
            Err(e) => return Err(e).with_context(reading),
        };
        let not_a_file = || Found::Unreadable(format!("{name} is not a regular file"));
        if !meta.is_file() {
            return Ok(not_a_file());
        }
        let file = std::fs::File::open(&path).with_context(reading)?;
        // The file opened is the file asked about, and not a link put there in between.
        if !same_file(&meta, &file.metadata().with_context(reading)?) {
            return Ok(not_a_file());
        }
        let mut bytes = Vec::new();
        file.take(max + 1)
            .read_to_end(&mut bytes)
            .with_context(reading)?;
        Ok(match bytes.len() as u64 > max {
            true => too_large(name, max),
            false => Found::Bytes(bytes),
        })
    }

    fn write(&self, area: Area, name: &str, bytes: &[u8]) -> Result<()> {
        let dir = dir(self, area);
        std::fs::create_dir_all(&dir)
            .with_context(|| format!("creating {} in the vault", dir.display()))?;
        // Beside its destination and renamed, for the reason `FileStore::put` gives. The name
        // starts with a dot and ends in no draft's suffix, so a sweep never takes it for one.
        let tmp = dir.join(format!(".{name}.{}.part", std::process::id()));
        let dest = dir.join(name);
        let written = std::fs::write(&tmp, bytes)
            .and_then(|()| std::fs::rename(&tmp, &dest))
            .with_context(|| format!("writing {}", dest.display()));
        if written.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        written
    }
}

#[cfg(unix)]
fn same_file(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

#[cfg(not(unix))]
fn same_file(_: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    b.is_file()
}

/// The path of a `file://` store's drafts area, for the test of a link.
#[cfg(all(test, unix))]
fn area_path(root: &std::path::Path, area: Area) -> PathBuf {
    root.join(ROOT).join(area.dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_store_lists_what_was_written_and_keeps_the_areas_apart() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::new(dir.path());
        assert!(store.list(Area::Incoming).unwrap().is_empty(), "no area");
        store.write(Area::Incoming, "b.json", b"two").unwrap();
        store.write(Area::Incoming, "a.json", b"one").unwrap();
        assert_eq!(store.list(Area::Incoming).unwrap(), ["a.json", "b.json"]);
        assert!(store.list(Area::Settled).unwrap().is_empty());
        assert_eq!(
            store.read(Area::Incoming, "a.json", 3).unwrap(),
            Found::Bytes(b"one".to_vec())
        );
        assert_eq!(
            store.read(Area::Settled, "a.json", 3).unwrap(),
            Found::Absent
        );
    }

    #[test]
    fn a_read_stops_at_its_ceiling() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::new(dir.path());
        store.write(Area::Incoming, "a.json", b"four").unwrap();
        let Found::Unreadable(why) = store.read(Area::Incoming, "a.json", 3).unwrap() else {
            panic!("four bytes were read under a ceiling of three")
        };
        assert!(why.contains("3-byte limit"), "{why}");
    }

    /// The lander's pod mounts a key, and a server that can write `incoming/` can write a link.
    #[cfg(unix)]
    #[test]
    fn a_link_is_never_followed() {
        let dir = tempfile::tempdir().unwrap();
        let secret = dir.path().join("key");
        std::fs::write(&secret, "PRIVATE").unwrap();
        let area = area_path(dir.path(), Area::Incoming);
        std::fs::create_dir_all(&area).unwrap();
        std::os::unix::fs::symlink(&secret, area.join("a.json")).unwrap();
        let store = FileStore::new(dir.path());
        let Found::Unreadable(why) = store.read(Area::Incoming, "a.json", 100).unwrap() else {
            panic!("the link was followed")
        };
        assert!(why.contains("not a regular file"), "{why}");
        // Nor is a directory a failure to try again on every sweep.
        std::fs::create_dir(area.join("b.json")).unwrap();
        let found = store.read(Area::Incoming, "b.json", 100).unwrap();
        assert!(matches!(found, Found::Unreadable(_)), "{found:?}");
    }
}
