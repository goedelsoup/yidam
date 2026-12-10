//! Which of the artifacts the corpus names a command is about (#2399).
//!
//! A **selection** is a list of targets, each a way a person names something in the vault:
//!
//! - a content address — 64 hex characters — names the artifacts carrying that digest;
//! - anything else names catalog entries, by path. `.yidam/catalog/papers/pearl-2009.md`,
//!   `papers/pearl-2009.md` and `papers/pearl-2009` are one entry; `papers` or `papers/` is
//!   every entry beneath that directory; and a bare `pearl-2009` that is neither an entry nor
//!   a directory at the top of the catalog is the entry with that file stem, wherever it sits.
//!
//! # Every target must name something
//!
//! A selection only ever **narrows**: it is applied to [`crate::vault::named_artifacts`] before
//! anything is routed, so there is no path by which typing a target adds an artifact the
//! catalog does not record. And a target that matches nothing is refused rather than quietly
//! dropped — a typo in one of three targets would otherwise run the command over the other two
//! and report success.
//!
//! # A stem is a name only while it is unique
//!
//! Catalog entries may sit in subdirectories, so two entries can share a stem. A bare stem
//! that two entries carry is refused with both paths, because guessing between them would
//! move or fetch bytes nobody asked for.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{bail, Result};

use crate::vault::{self, ContentHash};

/// The catalog's location relative to the repository root, as [`vault::Named::rel`] spells it.
const CATALOG_PREFIX: &str = ".yidam/catalog/";

/// One way of naming artifacts, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Target {
    /// Every artifact carrying this digest.
    Hash(ContentHash),
    /// Catalog entries, by path or stem: the text as typed, and its catalog-relative key.
    Entry { typed: String, key: String },
}

impl Target {
    /// Read one target. A 64-character hex string is a digest — uppercase is refused with the
    /// lowercase spelling, as everywhere else a digest is typed — and anything else is a name.
    pub(super) fn parse(root: &Path, typed: &str) -> Result<Self> {
        let t = typed.trim();
        if t.len() == 64 && t.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok(Self::Hash(ContentHash::parse(t)?));
        }
        let key = entry_key(root, t);
        if key.is_empty() {
            bail!(
                "{typed:?} names no catalog entry: give a sha256, an entry's path or slug, or a \
                 directory under `{CATALOG_PREFIX}`."
            );
        }
        Ok(Self::Entry {
            typed: t.to_string(),
            key,
        })
    }

    /// The entries (by `rel`) a name admits, settled against everything the catalog records.
    ///
    /// An exact entry or a directory wins over a stem: `papers` is the directory when there is
    /// one, and only a name that is neither falls back to matching stems.
    /// The second value says the match was by stem, where more than one is an ambiguity
    /// rather than a directory.
    fn entries<'a>(key: &str, rels: &BTreeSet<&'a str>) -> (Vec<&'a str>, bool) {
        let under = format!("{key}/");
        let by_path: Vec<&str> = rels
            .iter()
            .copied()
            .filter(|rel| {
                let k = rel_key(rel);
                k == key || k.starts_with(&under)
            })
            .collect();
        if !by_path.is_empty() || key.contains('/') {
            return (by_path, false);
        }
        let by_stem = rels
            .iter()
            .copied()
            .filter(|rel| rel_key(rel).rsplit('/').next() == Some(key))
            .collect();
        (by_stem, true)
    }
}

/// What a command is asked to act on. Empty is everything the catalog names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Selection {
    targets: Vec<Target>,
}

impl Selection {
    /// Every artifact the catalog names.
    pub(super) fn all() -> Self {
        Self::default()
    }

    /// The targets as typed, in order.
    pub(super) fn parse<'s>(root: &Path, typed: impl IntoIterator<Item = &'s str>) -> Result<Self> {
        let targets = typed
            .into_iter()
            .map(|t| Target::parse(root, t))
            .collect::<Result<_>>()?;
        Ok(Self { targets })
    }

    /// Keep what the selection admits, in the order given, or say which target named nothing.
    ///
    /// A target is checked against the whole list, not against what an earlier target left,
    /// because targets are a union: `papers pearl-2009` is both, not the second within the
    /// first.
    pub(super) fn apply(&self, named: Vec<vault::Named>) -> Result<Vec<vault::Named>> {
        if self.targets.is_empty() {
            return Ok(named);
        }
        let rels: BTreeSet<&str> = named.iter().map(|a| a.rel.as_str()).collect();
        let mut hashes = BTreeSet::new();
        let mut entries: BTreeSet<String> = BTreeSet::new();
        for t in &self.targets {
            match t {
                Target::Hash(hash) => {
                    if !named.iter().any(|a| &a.hash == hash) {
                        bail!(
                            "no catalog entry names {hash}.\n  \
                             A selection narrows what is acted on; it does not reach something \
                             the corpus has not recorded. An artifact with no record carries no \
                             `redistributable` and no path to check for privacy, so there would \
                             be nothing for the guard to read."
                        );
                    }
                    hashes.insert(hash.clone());
                }
                Target::Entry { typed, key } => {
                    let (found, stem_only) = Target::entries(key, &rels);
                    match found.as_slice() {
                        [] => bail!(
                            "no catalog entry is {typed:?}, and no directory under \
                             `{CATALOG_PREFIX}` is either — or none it names records an \
                             artifact.\n  \
                             A target is an entry's path or slug, a directory, or a sha256."
                        ),
                        [_, _, ..] if stem_only => bail!(
                            "{typed:?} is the stem of {} catalog entries: {}.\n  \
                             Name the one you mean by its path.",
                            found.len(),
                            found
                                .iter()
                                .map(|r| format!("`{r}`"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        _ => entries.extend(found.iter().map(|r| (*r).to_string())),
                    }
                }
            }
        }
        Ok(named
            .into_iter()
            .filter(|a| hashes.contains(&a.hash) || entries.contains(&a.rel))
            .collect())
    }
}

/// A typed name, reduced to the catalog-relative key [`rel_key`] gives an entry: forward
/// slashes, no `./`, no root or catalog prefix, no `.md`, no trailing slash.
fn entry_key(root: &Path, typed: &str) -> String {
    let p = Path::new(typed);
    let rel = p.strip_prefix(root).unwrap_or(p);
    let mut s = rel.to_string_lossy().replace('\\', "/");
    while let Some(rest) = s.strip_prefix("./") {
        s = rest.to_string();
    }
    if let Some(rest) = s.strip_prefix(CATALOG_PREFIX) {
        s = rest.to_string();
    }
    let s = s.trim_end_matches('/');
    s.strip_suffix(".md").unwrap_or(s).to_string()
}

/// An entry's `rel`, as [`entry_key`] reduces a typed name.
fn rel_key(rel: &str) -> String {
    let s = rel.replace('\\', "/");
    let s = s.strip_prefix(CATALOG_PREFIX).unwrap_or(&s);
    s.strip_suffix(".md").unwrap_or(s).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(entry: &str, body: &str) -> vault::Named {
        vault::Named {
            hash: ContentHash::of_bytes(body.as_bytes()),
            kind: "catalog".to_string(),
            rel: format!(".yidam/catalog/{entry}.md"),
            vault: None,
            redistributable: None,
            bytes: None,
            media_type: None,
        }
    }

    /// A catalog with a top-level entry, a directory of two, and a stem two entries share.
    fn corpus() -> Vec<vault::Named> {
        vec![
            named("pearl-2009", "pearl"),
            named("papers/rubin-1974", "rubin"),
            named("papers/rubin-1974", "rubin-reading"),
            named("papers/holland-1986", "holland"),
            named("papers/survey", "survey-a"),
            named("talks/survey", "survey-b"),
        ]
    }

    fn picked(typed: &[&str]) -> Result<Vec<String>> {
        let root = Path::new("/repo");
        let sel = Selection::parse(root, typed.iter().copied())?;
        Ok(sel
            .apply(corpus())?
            .into_iter()
            .map(|a| format!("{}:{}", rel_key(&a.rel), &a.hash.as_str()[..6]))
            .collect())
    }

    fn entries(typed: &[&str]) -> BTreeSet<String> {
        picked(typed)
            .unwrap()
            .into_iter()
            .map(|s| s.split(':').next().unwrap_or_default().to_string())
            .collect()
    }

    fn set(xs: &[&str]) -> BTreeSet<String> {
        xs.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn an_empty_selection_is_everything() {
        assert_eq!(picked(&[]).unwrap().len(), corpus().len());
    }

    #[test]
    fn every_spelling_of_one_entry_is_that_entry() {
        for typed in [
            "papers/rubin-1974",
            "papers/rubin-1974.md",
            ".yidam/catalog/papers/rubin-1974.md",
            "./.yidam/catalog/papers/rubin-1974.md",
            "/repo/.yidam/catalog/papers/rubin-1974.md",
            "rubin-1974",
        ] {
            assert_eq!(entries(&[typed]), set(&["papers/rubin-1974"]), "{typed}");
        }
    }

    /// An entry names every artifact it records — its bytes and their reading alike.
    #[test]
    fn an_entry_keeps_all_its_artifacts() {
        assert_eq!(picked(&["papers/rubin-1974"]).unwrap().len(), 2);
    }

    #[test]
    fn a_directory_is_every_entry_beneath_it() {
        let want = set(&["papers/rubin-1974", "papers/holland-1986", "papers/survey"]);
        assert_eq!(entries(&["papers"]), want);
        assert_eq!(entries(&["papers/"]), want);
        assert_eq!(entries(&[".yidam/catalog/papers"]), want);
    }

    /// `papers/rubin` is not a prefix of `papers/rubin-1974`'s directory: a directory match is
    /// on whole path segments.
    #[test]
    fn a_directory_matches_whole_segments() {
        let err = picked(&["papers/rubin"]).unwrap_err().to_string();
        assert!(
            err.contains("no catalog entry is \"papers/rubin\""),
            "{err}"
        );
    }

    #[test]
    fn a_digest_names_only_the_artifact_carrying_it() {
        let h = ContentHash::of_bytes(b"rubin-reading");
        let got = picked(&[h.as_str()]).unwrap();
        assert_eq!(got, vec![format!("papers/rubin-1974:{}", &h.as_str()[..6])]);
    }

    #[test]
    fn targets_are_a_union() {
        let h = ContentHash::of_bytes(b"holland");
        assert_eq!(
            entries(&["pearl-2009", h.as_str()]),
            set(&["pearl-2009", "papers/holland-1986"])
        );
    }

    #[test]
    fn a_shared_stem_is_refused_with_both_paths() {
        let err = picked(&["survey"]).unwrap_err().to_string();
        assert!(err.contains("stem of 2 catalog entries"), "{err}");
        assert!(err.contains("`.yidam/catalog/papers/survey.md`"), "{err}");
        assert!(err.contains("`.yidam/catalog/talks/survey.md`"), "{err}");
        assert_eq!(entries(&["talks/survey"]), set(&["talks/survey"]));
    }

    /// One target that names nothing refuses the whole selection, so a typo is never a quiet
    /// run over the targets that were spelled right.
    #[test]
    fn a_target_that_names_nothing_refuses_the_selection() {
        let err = picked(&["pearl-2009", "pear-2009"])
            .unwrap_err()
            .to_string();
        assert!(err.contains("\"pear-2009\""), "{err}");

        let unrecorded = ContentHash::of_bytes(b"nobody recorded this");
        let err = picked(&[unrecorded.as_str()]).unwrap_err().to_string();
        assert!(err.contains("no catalog entry names"), "{err}");
    }

    #[test]
    fn an_uppercase_digest_is_refused_with_its_lowercase_spelling() {
        let h = ContentHash::of_bytes(b"pearl");
        let err = picked(&[&h.as_str().to_ascii_uppercase()])
            .unwrap_err()
            .to_string();
        assert!(err.contains(h.as_str()), "{err}");
    }

    #[test]
    fn a_target_with_nothing_in_it_is_refused() {
        for typed in ["", "/", ".yidam/catalog/", "./"] {
            assert!(picked(&[typed]).is_err(), "{typed:?}");
        }
    }
}
