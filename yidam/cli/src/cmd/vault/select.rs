//! Which of the artifacts the corpus names a command is about (#2399).
//!
//! A **selection** is a list of targets, each a way a person names something in the vault:
//!
//! - a content address — 64 hex characters — names the artifacts carrying that digest;
//! - anything else names one catalog entry. `pearl-2009`, `pearl-2009.md` and
//!   `.yidam/catalog/pearl-2009.md` are the same entry.
//!
//! The catalog is flat — [`crate::walk::walk_md_files`] reads its top level and nothing
//! beneath — so an entry's slug is its whole name, and no two entries share one.
//!
//! # Every target must name something
//!
//! A selection only ever **narrows**: it is applied to [`crate::vault::named_artifacts`] before
//! anything is routed, so there is no path by which typing a target adds an artifact the
//! catalog does not record. And a target that matches nothing is refused rather than quietly
//! dropped — a typo in one of three targets would otherwise run the command over the other two
//! and report success.
//!
//! # Filters narrow what the targets chose
//!
//! `--media-type` and `--readings` / `--no-readings` keep only some of the artifacts the
//! targets chose — or, with no targets, some of everything. A selection that asked for
//! something and admits nothing is refused too, for the reason a target is: a run over zero
//! artifacts reads exactly like a run with nothing left to do.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{bail, Result};
use clap::Args;

use crate::vault::{self, ContentHash, Role};

/// The catalog's location relative to the repository root, as [`vault::Named::rel`] spells it.
const CATALOG_PREFIX: &str = ".yidam/catalog/";

/// One way of naming artifacts, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Target {
    /// Every artifact carrying this digest.
    Hash(ContentHash),
    /// One catalog entry: the text as typed, and the slug it reduces to.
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
            bail!("{typed:?} names no catalog entry: give a sha256, or an entry's slug or path.");
        }
        Ok(Self::Entry {
            typed: t.to_string(),
            key,
        })
    }
}

/// Which of an entry's artifacts a selection keeps.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Readings {
    /// The bytes and their readings alike.
    #[default]
    Both,
    /// Only readings.
    Only,
    /// Only the bytes the records name.
    Without,
}

/// A `--media-type` as typed: an exact type, or `type/*` for every subtype.
#[derive(Debug, Clone, PartialEq, Eq)]
struct MediaType(String);

impl MediaType {
    fn parse(typed: &str) -> Result<Self> {
        let t = essence(typed);
        match t.split_once('/') {
            Some((top, sub)) if !top.is_empty() && !sub.is_empty() && top != "*" => Ok(Self(t)),
            _ => bail!(
                "`--media-type {typed}` is not a media type: give `type/subtype`, such as \
                 `application/pdf`, or `type/*`, such as `text/*`."
            ),
        }
    }

    /// Whether an artifact recording `recorded` is of this type. One that records none is of
    /// no type, and no pattern admits it.
    fn admits(&self, recorded: Option<&str>) -> bool {
        let Some(recorded) = recorded.map(essence) else {
            return false;
        };
        match self.0.strip_suffix("/*") {
            Some(top) => recorded.split_once('/').is_some_and(|(t, _)| t == top),
            None => recorded == self.0,
        }
    }
}

/// A media type without its parameters, in lowercase: `Text/Plain; charset=utf-8` is
/// `text/plain`.
fn essence(m: &str) -> String {
    m.split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

/// The selection flags every catalog form of `push`, `pull`, `status` and `materialize` takes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Args)]
pub(crate) struct SelectArgs {
    /// What to act on: a content address, or a catalog entry's slug or path. Several are a
    /// union; none is everything the catalog names.
    #[arg(value_name = "TARGET")]
    pub(crate) targets: Vec<String>,
    /// Keep only artifacts of this media type, or `type/*` for every subtype
    #[arg(long, value_name = "TYPE")]
    pub(crate) media_type: Option<String>,
    /// Keep only the readings of what the catalog names
    #[arg(long, conflicts_with = "no_readings")]
    pub(crate) readings: bool,
    /// Keep only the bytes the catalog names, without their readings
    #[arg(long)]
    pub(crate) no_readings: bool,
}

impl SelectArgs {
    /// The digests these arguments name, when they name nothing else: every target a sha256
    /// and no filter. Such a selection needs no catalog, so `verify` can answer it without a
    /// repository. `None` when any target is a name or any filter is set.
    pub(super) fn digests_only(&self) -> Result<Option<Vec<ContentHash>>> {
        if self.media_type.is_some() || self.readings || self.no_readings {
            return Ok(None);
        }
        let mut out = Vec::new();
        for t in &self.targets {
            match Target::parse(Path::new(""), t)? {
                Target::Hash(h) => out.push(h),
                Target::Entry { .. } => return Ok(None),
            }
        }
        Ok(Some(out))
    }

    /// Whether any of these flags or targets was given.
    pub(super) fn is_given(&self) -> bool {
        *self != Self::default()
    }

    /// The selection these arguments ask for, with `alias` — `push --artifact`'s or
    /// `materialize --entry`'s value — read as one more target.
    pub(super) fn selection(&self, root: &Path, alias: Option<&str>) -> Result<Selection> {
        let mut s = Selection::parse(root, self.targets.iter().map(String::as_str).chain(alias))?;
        s.media_type = self
            .media_type
            .as_deref()
            .map(MediaType::parse)
            .transpose()?;
        s.readings = match (self.readings, self.no_readings) {
            (true, _) => Readings::Only,
            (_, true) => Readings::Without,
            _ => Readings::Both,
        };
        Ok(s)
    }
}

/// What a command is asked to act on. Empty is everything the catalog names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Selection {
    targets: Vec<Target>,
    media_type: Option<MediaType>,
    readings: Readings,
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
        Ok(Self {
            targets,
            ..Self::default()
        })
    }

    /// Whether an artifact passes the filters. Targets are settled separately, in [`apply`].
    ///
    /// [`apply`]: Self::apply
    fn filters_admit(&self, a: &vault::Named) -> bool {
        let role = match self.readings {
            Readings::Both => true,
            Readings::Only => a.role == Role::Reading,
            Readings::Without => a.role == Role::Artifact,
        };
        role && self
            .media_type
            .as_ref()
            .is_none_or(|m| m.admits(a.media_type.as_deref()))
    }

    /// The filters, said the way they were typed, for a refusal.
    fn describe_filters(&self) -> String {
        let mut parts = Vec::new();
        if let Some(m) = &self.media_type {
            parts.push(format!("`--media-type {}`", m.0));
        }
        match self.readings {
            Readings::Both => {}
            Readings::Only => parts.push("`--readings`".to_string()),
            Readings::Without => parts.push("`--no-readings`".to_string()),
        }
        parts.join(" and ")
    }

    /// Keep what the selection admits, in the order given, or say which target named nothing.
    ///
    /// A target is checked against the whole list, not against what an earlier target left,
    /// because targets are a union: `papers pearl-2009` is both, not the second within the
    /// first.
    pub(super) fn apply(&self, named: Vec<vault::Named>) -> Result<Vec<vault::Named>> {
        if *self == Self::all() {
            return Ok(named);
        }
        let chosen = self.targeted(named)?;
        let chosen_count = chosen.len();
        let kept: Vec<vault::Named> = chosen
            .into_iter()
            .filter(|a| self.filters_admit(a))
            .collect();
        if kept.is_empty() {
            let of = if self.targets.is_empty() {
                "the catalog names".to_string()
            } else {
                "the targets chose".to_string()
            };
            bail!(
                "{} admits none of the {chosen_count} artifact{} {of}.\n  \
                 A selection that admits nothing is refused rather than run over nothing.",
                self.describe_filters(),
                if chosen_count == 1 { "" } else { "s" },
            );
        }
        Ok(kept)
    }

    /// What the targets choose, before any filter; everything when there are none.
    fn targeted(&self, named: Vec<vault::Named>) -> Result<Vec<vault::Named>> {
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
                    let Some(rel) = rels.iter().find(|r| rel_key(r) == *key) else {
                        bail!(
                            "no catalog entry is {typed:?}, or none that records an artifact.\n  \
                             A target is an entry's slug or path, or a sha256."
                        );
                    };
                    entries.insert((*rel).to_string());
                }
            }
        }
        Ok(named
            .into_iter()
            .filter(|a| hashes.contains(&a.hash) || entries.contains(&a.rel))
            .collect())
    }
}

/// A typed name, reduced to the slug [`rel_key`] gives an entry: forward slashes, no `./`,
/// no root or catalog prefix, no `.md`, no trailing slash.
fn entry_key(root: &Path, typed: &str) -> String {
    let p = Path::new(typed);
    let rel = p.strip_prefix(root).unwrap_or(p);
    let mut s = crate::paths::slash_str(&rel.to_string_lossy());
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
    let s = crate::paths::slash_str(rel);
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
            role: Role::Artifact,
        }
    }

    fn typed(mut a: vault::Named, media_type: &str) -> vault::Named {
        a.media_type = Some(media_type.to_string());
        a
    }

    fn reading(entry: &str, body: &str) -> vault::Named {
        vault::Named {
            role: Role::Reading,
            ..typed(named(entry, body), "text/plain; charset=utf-8")
        }
    }

    /// Three entries: two PDFs, one of them with a reading, a CSV, and one artifact that
    /// records no media type.
    fn corpus() -> Vec<vault::Named> {
        vec![
            typed(named("pearl-2009", "pearl"), "application/pdf"),
            typed(named("rubin-1974", "rubin"), "application/pdf"),
            reading("rubin-1974", "rubin-reading"),
            typed(named("holland-1986", "holland"), "text/csv"),
            named("survey", "survey"),
        ]
    }

    /// What `args` keeps of [`corpus`], as `slug:digest-prefix`, in the corpus's order.
    fn kept(args: SelectArgs) -> Result<Vec<String>> {
        let sel = args.selection(Path::new("/repo"), None)?;
        Ok(sel
            .apply(corpus())?
            .into_iter()
            .map(|a| format!("{}:{}", rel_key(&a.rel), &a.hash.as_str()[..6]))
            .collect())
    }

    fn targets(typed: &[&str]) -> SelectArgs {
        SelectArgs {
            targets: typed.iter().map(|t| (*t).to_string()).collect(),
            ..SelectArgs::default()
        }
    }

    fn short(entry: &str, body: &str) -> String {
        format!(
            "{entry}:{}",
            &ContentHash::of_bytes(body.as_bytes()).as_str()[..6]
        )
    }

    #[test]
    fn an_empty_selection_is_everything() {
        assert_eq!(kept(SelectArgs::default()).unwrap().len(), corpus().len());
    }

    /// An entry names every artifact it records — its bytes and their reading alike.
    #[test]
    fn every_spelling_of_one_entry_is_that_entry_with_all_its_artifacts() {
        let want = [
            short("rubin-1974", "rubin"),
            short("rubin-1974", "rubin-reading"),
        ];
        for typed in [
            "rubin-1974",
            "rubin-1974.md",
            ".yidam/catalog/rubin-1974.md",
            "./.yidam/catalog/rubin-1974.md",
            "/repo/.yidam/catalog/rubin-1974.md",
        ] {
            assert_eq!(kept(targets(&[typed])).unwrap(), want, "{typed}");
        }
    }

    #[test]
    fn a_digest_names_only_the_artifact_carrying_it() {
        let h = ContentHash::of_bytes(b"rubin-reading");
        assert_eq!(
            kept(targets(&[h.as_str()])).unwrap(),
            [short("rubin-1974", "rubin-reading")]
        );
    }

    #[test]
    fn targets_are_a_union_in_the_corpus_s_order() {
        let h = ContentHash::of_bytes(b"holland");
        assert_eq!(
            kept(targets(&[h.as_str(), "pearl-2009"])).unwrap(),
            [
                short("pearl-2009", "pearl"),
                short("holland-1986", "holland")
            ]
        );
    }

    /// The catalog is flat, so a name with a directory in it is no entry. It is refused like
    /// any other name that matches nothing, not read as a prefix.
    #[test]
    fn a_name_with_a_directory_in_it_names_nothing() {
        let err = kept(targets(&["papers/rubin-1974"]))
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("no catalog entry is \"papers/rubin-1974\""),
            "{err}"
        );
    }

    /// One target that names nothing refuses the whole selection, so a typo is never a quiet
    /// run over the targets that were spelled right.
    #[test]
    fn a_target_that_names_nothing_refuses_the_selection() {
        let err = kept(targets(&["pearl-2009", "pear-2009"]))
            .unwrap_err()
            .to_string();
        assert!(err.contains("\"pear-2009\""), "{err}");

        let unrecorded = ContentHash::of_bytes(b"nobody recorded this");
        let err = kept(targets(&[unrecorded.as_str()]))
            .unwrap_err()
            .to_string();
        assert!(err.contains("no catalog entry names"), "{err}");
    }

    #[test]
    fn an_uppercase_digest_is_refused_with_its_lowercase_spelling() {
        let h = ContentHash::of_bytes(b"pearl");
        let upper = h.as_str().to_ascii_uppercase();
        let err = kept(targets(&[&upper])).unwrap_err().to_string();
        assert!(err.contains(h.as_str()), "{err}");
    }

    #[test]
    fn a_target_with_nothing_in_it_is_refused() {
        for typed in ["", "/", ".yidam/catalog/", "./"] {
            assert!(kept(targets(&[typed])).is_err(), "{typed:?}");
        }
    }

    #[test]
    fn a_media_type_filter_keeps_that_type_and_reads_only_the_essence() {
        let pdfs = SelectArgs {
            media_type: Some("Application/PDF".to_string()),
            ..SelectArgs::default()
        };
        assert_eq!(
            kept(pdfs).unwrap(),
            [short("pearl-2009", "pearl"), short("rubin-1974", "rubin")]
        );
        // `text/*` is every text subtype, the reading's parameters ignored. An artifact that
        // records no type is of none, and no pattern admits it.
        let text = SelectArgs {
            media_type: Some("text/*".to_string()),
            ..SelectArgs::default()
        };
        assert_eq!(
            kept(text).unwrap(),
            [
                short("rubin-1974", "rubin-reading"),
                short("holland-1986", "holland")
            ]
        );
    }

    #[test]
    fn readings_and_no_readings_split_an_entry_by_role() {
        let only = SelectArgs {
            readings: true,
            ..targets(&["rubin-1974"])
        };
        assert_eq!(kept(only).unwrap(), [short("rubin-1974", "rubin-reading")]);
        let without = SelectArgs {
            no_readings: true,
            ..targets(&["rubin-1974"])
        };
        assert_eq!(kept(without).unwrap(), [short("rubin-1974", "rubin")]);
    }

    /// Targets that each matched, narrowed by a filter to nothing, are refused: a run over
    /// zero artifacts would read as a run with nothing left to do.
    #[test]
    fn a_filter_that_leaves_nothing_is_refused_naming_itself() {
        let args = SelectArgs {
            readings: true,
            ..targets(&["pearl-2009"])
        };
        let err = kept(args).unwrap_err().to_string();
        assert!(
            err.contains("`--readings` admits none of the 1 artifact the targets chose"),
            "{err}"
        );
    }

    #[test]
    fn a_media_type_that_is_not_one_is_refused() {
        for bad in ["pdf", "/pdf", "application/", "*/*"] {
            let args = SelectArgs {
                media_type: Some(bad.to_string()),
                ..SelectArgs::default()
            };
            let err = kept(args).unwrap_err().to_string();
            assert!(err.contains("is not a media type"), "{bad}: {err}");
        }
    }

    /// `--artifact` and `--entry` are one more target, read the way a positional one is.
    #[test]
    fn an_alias_is_one_more_target() {
        let args = targets(&["pearl-2009"]);
        let sel = args
            .selection(Path::new("/repo"), Some("holland-1986"))
            .unwrap();
        assert_eq!(sel.apply(corpus()).unwrap().len(), 2);
        assert!(!SelectArgs::default().is_given());
        assert!(args.is_given());
    }
}
