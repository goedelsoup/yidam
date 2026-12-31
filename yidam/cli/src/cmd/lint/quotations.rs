//! A property whose value is a verbatim span of a catalogued document — RFC-0046.
//!
//! # What was missing
//!
//! A corpus can say a node rests on a span of another node ([`super::local_citations`]) or of
//! a node in a dependency ([`super::citations`]). It could not say that a value **is** a span of
//! a document it catalogued, checked against the bytes it fetched. `ohio-136th-assembly-hb-96`
//! keeps 364 quotations of the Governor's veto message as `anchors`, declared `type: text`, and
//! five of them were retyped from the wrong revision of the bill in one phase. Every one still
//! read like a quotation, and nothing in the ontology could say it was not one (#1070).
//!
//! `type: quotation` is that declaration. The value names the catalog entry the words come
//! from and the words themselves:
//!
//! ```yaml
//! anchors:
//!   - of: dewine-hb96-veto-messages
//!     span: "(4) If a school district is affected"
//!     sha256: 2a985bfe…   # optional; required when the entry holds more than one artifact
//! ```
//!
//! # Three checks, one partition
//!
//! - **`quotation-unresolved`** — `of:` names no catalog entry, the entry records no artifact,
//!   the pin names none of its artifacts, or it holds several and nothing says which.
//! - **`quotation-span-drift`** — the artifact's bytes are here, and the span is not in them.
//! - **`quotation-unchecked`** — the quotation resolves and its bytes cannot be read here: not
//!   in this machine's vault cache, or not text and with no text reading recorded. Info.
//!
//! # Why the bytes are read from the cache, and what that costs
//!
//! RFC-0023's constraint is that *a vault stores bytes and git stores the record of them*, so
//! the only bytes a lint run can reach are the ones this machine has fetched. A CI runner has
//! none, and there every quotation is `quotation-unchecked`. That is reported rather than
//! passed, because a quotation nobody compared and one that was compared and held are
//! different facts, and rather than failed, because an empty cache is not a defect in the
//! corpus. The check that matters runs where the bytes are: on the machine that fetched them,
//! which is the machine where a quotation gets written.
//!
//! The cached bytes are hashed before they are read. A cache file that no longer hashes to its
//! name is not the artifact the entry records, and a drift found in it would be a finding
//! about the cache, so it is reported unchecked.
//!
//! An unchecked quotation is also handed to the drift check as [`Undecided`]. One baseline is
//! read by machines that hold the bytes and by machines that do not, and an entry this one
//! cannot compare is not an entry that stopped occurring (#3354).
//!
//! # Text media, and a PDF's recorded reading
//!
//! A span is compared with the bytes as stored, markup included, after the whitespace
//! normalization [`crate::citation::flatten`] gives every span check here. A PDF has no such
//! reading of its own, so it is compared with the text reading its record names (#1172):
//! the first `text/plain` entry of its `readings:` (#1318), or the `text: {sha256, extractor}`
//! entries wrote before that. `yidam catalog extract` takes it once and files it in the vault
//! like any artifact. Lint loads that reading by its digest and hashes it as it would
//! the PDF, and never runs an extractor, so the answer does not depend on which one this
//! binary linked. The comparison is [`crate::reading::Reading::holds`], which also accepts a
//! word the reading has broken with a line-end hyphen. A PDF with no reading recorded, and any
//! other media that is not text, is reported unchecked.
//!
//! # Why the pin is optional
//!
//! An entry holding one artifact has one revision, and a quotation of it can only mean that
//! one. An entry holding several is the hb-96 case: the words were read from one revision,
//! and a check that passed when *any* revision held them would pass the retyping that
//! motivated this. So the pin is required exactly where there is a choice to record.
//!
//! A re-fetch that changed the bytes and not the text records the new artifact with
//! `same_text_as:`, and is no second revision (#2838). An entry that holds one edition in
//! several records is read by the first, which is the one a quotation written before the
//! re-fetch was copied from (#3354). A pin names another.
//!
//! # A quotation cites its entry
//!
//! A quotation's `of:` names a catalog entry the way an edge's `source:` does, so the citation
//! count reads it too (#1174): an entry quoted and linked from nowhere is not uncited, and a
//! `[verified]` claim resting on a quotation is not unsourced. It counts whether or not the span
//! was found. A bad pin, drift and missing bytes are each reported here, and an edge's
//! `source:` is not held to its bytes either. Both readers take the quotations from
//! [`Declared`], so a quotation these checks skip is one the count skips.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::model::{Check, CheckSpec, Severity, Undecided, Violation};
use crate::citation::{flatten, truncate};
use crate::corpus::{normalize, Class, Node, Source};
use crate::parse::CatalogArtifact;
use crate::reading::Reading;
use crate::vault::{Cache, ContentHash};

// The shape of a quotation value moved to `crate::corpus::quotation` (#1635).
pub(crate) use crate::corpus::quotation::read;
pub use crate::corpus::quotation::{Quotation, QUOTATION_PROPERTY_TYPE};

/// The three check ids, named once, for the reason [`super::local_citations`] names its four.
pub const UNRESOLVED: CheckSpec = CheckSpec {
    id: "quotation-unresolved",
    title: "A quotation names no artifact the catalog records",
    severity: Severity::Error,
    rationale:
        "A property declared `type: quotation` states that its words are in a document this \
         corpus catalogued, and a quotation whose `of:` names no entry, or an entry that \
         records no artifact, names no bytes those words could be in. An entry holding \
         several artifacts is several revisions, unless each later one records that it reads \
         the same, and a quotation that does not pin one with `sha256:` would be satisfied by \
         whichever revision happens to hold the words — the retyping from the wrong revision \
         that motivated the type. Error: the population is empty in a corpus that declares no \
         quotation, so no repository that predates it is put in debt.",
};
pub const SPAN_DRIFT: CheckSpec = CheckSpec {
    id: "quotation-span-drift",
    title: "A quotation's span is not in the artifact it names",
    severity: Severity::Error,
    rationale: "The artifact's bytes are in this machine's vault cache, they hash to the digest the \
         catalog records, and the span is not in them. Whitespace is normalized on both sides \
         and nothing else is, so a re-wrapped quotation compares equal and a retyped one does \
         not. A span read from a rendered page is compared with the bytes as stored, markup \
         included. A PDF is compared with the text reading its record names, where a word \
         broken by a line-end hyphen also matches written whole. The repair is to read the document again and copy the words from it; \
         editing the span until the finding clears is the one response that destroys what \
         the check is for.",
};
pub const UNCHECKED: CheckSpec = CheckSpec {
    id: "quotation-unchecked",
    title: "A quotation whose artifact cannot be read here",
    severity: Severity::Info,
    rationale: "A vault stores bytes and git stores the record of them, so a lint run can compare \
         only the bytes this machine has fetched, and only when they are text. On a CI runner \
         every quotation lands here. Reported rather than passed, because a quotation nobody \
         compared and one that held are different facts; Info, because an empty cache is not \
         a defect in the corpus. `yidam vault pull` fetches the bytes, and \
         `yidam catalog extract` takes the text reading a PDF is compared with.",
};

/// Which properties hold quotations, class by class.
///
/// **The one reading of the declaration, and two things ask it.** [`checks`] holds each
/// quotation to the bytes it names. [`super::checks::citations`] counts its `of:` as a citation
/// of the entry (#1174). If each walked the ontology on its own, a quotation could be counted
/// and never checked, and a `[verified]` claim would rest on a value lint never read.
///
/// The class first, then `universal.yml`, which is `property-type`'s order, so a property read
/// here is one that check holds to the same type. A node whose class the corpus does not define
/// declares no quotation, as `property-type` checks nothing on it. The precedence itself is
/// [`crate::universal::Universal::declared_type_for`]'s (#1186).
pub struct Declared<'a> {
    classes: HashMap<&'a str, &'a Class>,
    universal: &'a crate::universal::Universal,
}

impl<'a> Declared<'a> {
    pub fn new(classes: &'a [Class], universal: &'a crate::universal::Universal) -> Self {
        Self {
            classes: classes.iter().map(|c| (c.name.as_str(), c)).collect(),
            universal,
        }
    }

    /// Every property an instance of `class` declares `type: quotation`, with its reading.
    pub(crate) fn in_node<'n>(
        &self,
        class: &str,
        inst: &'n crate::parse::CorpusInstance,
    ) -> Vec<(&'n str, Result<Vec<Quotation>, String>)> {
        let Some(class) = self.classes.get(class) else {
            return Vec::new();
        };
        inst.properties
            .iter()
            .flatten()
            .filter_map(|(k, value)| {
                let key = k.as_str()?;
                let declared = self.universal.declared_type_for(Some(*class), key);
                (declared == Some(QUOTATION_PROPERTY_TYPE)).then(|| (key, read(value)))
            })
            .collect()
    }

    /// The `of:` of every quotation an instance of `class` holds, as written.
    ///
    /// A malformed value names nothing. `property-type` reports it and [`checks`] skips it, so
    /// a claim cannot rest on a value lint could not read.
    pub(crate) fn named_entries(
        &self,
        class: &str,
        inst: &crate::parse::CorpusInstance,
    ) -> Vec<String> {
        self.in_node(class, inst)
            .into_iter()
            .filter_map(|(_, quotations)| quotations.ok())
            .flatten()
            .map(|q| q.of)
            .collect()
    }

    /// Every `source` an evidenced list entry of an instance of `class` writes (RFC-0050).
    ///
    /// Here rather than beside the claim readers because this is what the citation count
    /// holds the ontology through: an entry's `source` is a citation for the reason an
    /// edge's is, and only a class declaration can say which lists are evidenced.
    pub(crate) fn entry_sources(
        &self,
        class: &str,
        inst: &crate::parse::CorpusInstance,
    ) -> Vec<String> {
        let Some(class) = self.classes.get(class) else {
            return Vec::new();
        };
        super::edge_claims::entry_sources(
            &crate::claims::declared_claim_fields(class),
            inst.properties.as_ref(),
        )
        .into_iter()
        .map(|(_, source)| source)
        .collect()
    }
}

/// A media type whose bytes are text a span can be found in.
///
/// Absent is not refused here: an entry written by hand may not record one, and the bytes
/// are then tried as UTF-8, which is the question the type would have answered.
fn is_text(media: &str) -> bool {
    let m = media.split(';').next().unwrap_or_default().trim();
    let m = m.to_ascii_lowercase();
    m.starts_with("text/")
        || m.ends_with("+xml")
        || m.ends_with("+json")
        || matches!(
            m.as_str(),
            "application/json" | "application/xml" | "application/yaml" | "application/x-yaml"
        )
}

/// What reading one artifact came to, kept per digest so a document quoted 364 times is
/// hashed once.
enum Bytes {
    Text(String),
    /// A PDF's recorded text reading, and its digest for the finding.
    Read(Reading, ContentHash),
    /// Why these bytes cannot be compared here, as the tail of a sentence.
    Unreadable(String),
}

fn load(cache: Option<&Cache>, artifact: &CatalogArtifact, hash: &ContentHash) -> Bytes {
    let media = artifact.media_type.as_deref().filter(|m| !is_text(m));
    if let Some(media) = media.filter(|m| !crate::reading::is_pdf(m)) {
        return Bytes::Unreadable(format!("is `{media}`, which lint cannot read as text"));
    }
    if let Some(media) = media {
        let text = artifact.text_reading();
        let Some(reading) = text.as_ref().and_then(|t| t.sha256.as_deref()) else {
            return Bytes::Unreadable(format!(
                "is `{media}` and records no text reading — `yidam catalog extract` takes one"
            ));
        };
        let Ok(reading) = ContentHash::parse(reading) else {
            return Bytes::Unreadable(format!(
                "records a text reading `{reading}` that is not a digest"
            ));
        };
        return match cached(cache, &reading) {
            Ok(raw) => match String::from_utf8(raw) {
                Ok(text) => Bytes::Read(Reading::new(&text), reading),
                Err(_) => Bytes::Unreadable(format!(
                    "has a text reading {} that is not UTF-8",
                    short(&reading)
                )),
            },
            Err(why) => {
                Bytes::Unreadable(format!("has a text reading {} that {why}", short(&reading)))
            }
        };
    }
    match cached(cache, hash).map(String::from_utf8) {
        Ok(Ok(text)) => Bytes::Text(flatten(&text)),
        Ok(Err(_)) => Bytes::Unreadable("is not UTF-8 text".to_string()),
        Err(why) => Bytes::Unreadable(why),
    }
}

/// The cached bytes under `hash`, verified, or why there are none, as the tail of a sentence.
fn cached(cache: Option<&Cache>, hash: &ContentHash) -> Result<Vec<u8>, String> {
    let Some(cache) = cache else {
        return Err(
            "cannot be looked for: this machine has no vault cache — set YIDAM_CACHE_DIR"
                .to_string(),
        );
    };
    let Ok(raw) = std::fs::read(cache.path_of(hash)) else {
        return Err(
            "is not in this machine's vault cache — `yidam vault pull` fetches it".to_string(),
        );
    };
    let found = ContentHash::of_bytes(&raw);
    if &found != hash {
        return Err(format!(
            "is corrupt in this machine's vault cache: the file hashes to {}",
            found.as_str()
        ));
    }
    Ok(raw)
}

/// One finding, before it is filed under a check.
struct Finding {
    check: &'static str,
    rel: String,
    message: String,
}

/// The group's checks, one field per spec and named for it, so the roster reaches each
/// by the name of what it reports rather than by its place in a list (#1630).
pub(crate) struct Checks {
    pub(crate) unresolved: Check,
    pub(crate) span_drift: Check,
    pub(crate) unchecked: Check,
}

/// The three checks, over one walk of the corpus.
///
/// `cache` is `None` where this machine has none to resolve, which is a reason every
/// resolving quotation is unchecked rather than a reason lint fails.
#[must_use]
pub fn checks(
    nodes: &[Node],
    declared: &Declared,
    sources: &[Source],
    catalog: &Path,
    cache: Option<&Cache>,
) -> Checks {
    let entries: HashMap<PathBuf, &Source> =
        sources.iter().map(|s| (normalize(&s.path), s)).collect();
    let mut read_once: HashMap<ContentHash, Bytes> = HashMap::new();
    let mut found = Vec::new();
    let mut undecided = Vec::new();

    for n in nodes {
        let dir = n.path.parent().unwrap_or(&n.path);
        for (key, quotations) in declared.in_node(&super::checks::class_of(n), &n.inst) {
            // A malformed value is `property-type`'s finding, and one finding is enough.
            let Ok(quotations) = quotations else {
                continue;
            };
            for q in quotations {
                let mut report = |check, message: String| {
                    found.push(Finding {
                        check,
                        rel: n.rel.clone(),
                        message: format!("`{key}` quoting `{}`: {message}", q.of),
                    })
                };
                let Some(entry) = super::checks::source_targets(dir, catalog, &q.of)
                    .iter()
                    .find_map(|p| entries.get(p))
                else {
                    report(UNRESOLVED.id, "names no catalog entry".to_string());
                    continue;
                };
                let mut recorded: Vec<(&CatalogArtifact, ContentHash)> = entry
                    .artifacts
                    .iter()
                    .filter_map(|a| Some((a, ContentHash::parse(a.sha256.as_deref()?).ok()?)))
                    .collect();
                // Several records of one edition leave an unpinned quotation nothing to choose.
                if q.sha256.is_none()
                    && crate::cmd::catalog::superseded::one_edition(&entry.artifacts)
                {
                    recorded.truncate(1);
                }
                let artifact = match (&q.sha256, recorded.as_slice()) {
                    (_, []) => {
                        report(
                            UNRESOLVED.id,
                            format!(
                                "`{}` records no artifact, so there are no bytes to quote — \
                                 `yidam catalog fetch` records one",
                                entry.rel
                            ),
                        );
                        continue;
                    }
                    (Some(pin), _) => match recorded.iter().find(|(_, h)| h.as_str() == pin) {
                        Some(a) => a,
                        None => {
                            report(
                                UNRESOLVED.id,
                                format!(
                                    "pins `sha256: {pin}`, and `{}` records no artifact \
                                     under it",
                                    entry.rel
                                ),
                            );
                            continue;
                        }
                    },
                    (None, [only]) => only,
                    (None, many) => {
                        report(
                            UNRESOLVED.id,
                            format!(
                                "`{}` records {} artifacts and this quotation pins none — add \
                                 `sha256:` naming the one the span was read from",
                                entry.rel,
                                many.len()
                            ),
                        );
                        continue;
                    }
                };
                let (meta, hash) = artifact;
                let bytes = read_once
                    .entry(hash.clone())
                    .or_insert_with(|| load(cache, meta, hash));
                match bytes {
                    Bytes::Unreadable(why) => {
                        report(UNCHECKED.id, format!("the artifact {} {why}", short(hash)));
                        undecided.push(Undecided {
                            node: n.rel.clone(),
                            // The entry may have been renamed since the words were recorded.
                            says: [
                                format!("quoting `{}`: {}", q.of, absent(&q.span)),
                                absent(&q.span),
                            ],
                        });
                    }
                    Bytes::Text(text) if text.contains(&flatten(&q.span)) => {}
                    Bytes::Read(reading, _) if reading.holds(&q.span) => {}
                    Bytes::Read(_, of) => report(
                        SPAN_DRIFT.id,
                        format!(
                            "{} the text reading {} of artifact {}",
                            absent(&q.span),
                            short(of),
                            short(hash)
                        ),
                    ),
                    Bytes::Text(_) => report(
                        SPAN_DRIFT.id,
                        format!("{} artifact {}", absent(&q.span), short(hash)),
                    ),
                }
            }
        }
    }

    let file = |id: &str| -> Vec<Violation> {
        found
            .iter()
            .filter(|f| f.check == id)
            .map(|f| Violation::new(&f.rel, f.message.clone()))
            .collect()
    };
    Checks {
        unresolved: quotation_unresolved(file(UNRESOLVED.id)),
        span_drift: quotation_span_drift(file(SPAN_DRIFT.id)).leaving(undecided),
        unchecked: quotation_unchecked(file(UNCHECKED.id)),
    }
}

/// The part of a drift finding that says which words are missing, up to what they are missing
/// from. An unchecked quotation is matched to its baseline entry by it, so the two are one
/// format string.
fn absent(span: &str) -> String {
    format!("\"{}\" is not in", truncate(span))
}

/// A digest short enough to sit in a finding — the twelve characters a person compares by
/// eye, which is all a finding needs when the entry it names holds the rest.
fn short(hash: &ContentHash) -> String {
    format!("{}…", &hash.as_str()[..12])
}

fn quotation_unresolved(violations: Vec<Violation>) -> Check {
    Check::new(&UNRESOLVED, violations)
}

fn quotation_span_drift(violations: Vec<Violation>) -> Check {
    Check::new(&SPAN_DRIFT, violations)
}

fn quotation_unchecked(violations: Vec<Violation>) -> Check {
    Check::new(&UNCHECKED, violations)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corpus::Overlay;
    use crate::walk::walk_corpus_instances;

    const CLASS: &str = "properties:\n  - name: anchors\n    type: quotation\n";

    const MESSAGE: &str = "Therefore, a veto of this item\n  is in the public interest.\n";

    fn yaml(s: &str) -> yidam_core::yaml::Value {
        yidam_core::yaml::from_str(s).unwrap()
    }

    /// A corpus with one `provision` node quoting `anchors`, a catalog entry recording the
    /// given artifacts, and a vault cache holding the given bytes.
    struct Fixture {
        dir: tempfile::TempDir,
    }

    impl Fixture {
        fn new(anchors: &str, artifacts: &str, cached: &[&[u8]]) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            std::fs::create_dir_all(root.join(".yidam/corpus/provision")).unwrap();
            std::fs::create_dir_all(root.join(".yidam/catalog")).unwrap();
            std::fs::write(root.join(".yidam/corpus/provision.ont.yml"), CLASS).unwrap();
            std::fs::write(
                root.join(".yidam/corpus/provision/item-12.yml"),
                format!("class: provision\nlabel: Item 12\nproperties:\n  anchors:\n{anchors}"),
            )
            .unwrap();
            std::fs::write(
                root.join(".yidam/catalog/veto-message.md"),
                format!("---\nname: veto-message\nartifacts:\n{artifacts}---\n\n# Veto\n"),
            )
            .unwrap();
            let cache = Cache::at(root.join("cache"));
            for bytes in cached {
                let hash = ContentHash::of_bytes(bytes);
                let path = cache.path_of(&hash);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, bytes).unwrap();
            }
            Self { dir }
        }

        fn run(&self, with_cache: bool) -> Checks {
            let root = self.dir.path();
            let corpus = crate::paths::yidam_corpus_dir(root);
            let overlay = Overlay::default();
            let nodes = crate::corpus::load_nodes(root, &walk_corpus_instances(&corpus), &overlay);
            let classes =
                crate::corpus::load_classes(root, &[corpus.join("provision.ont.yml")], &overlay);
            let sources = crate::corpus::load_sources(
                root,
                &[root.join(".yidam/catalog/veto-message.md")],
                &overlay,
            );
            let cache = Cache::at(root.join("cache"));
            let universal = crate::universal::Universal::default();
            checks(
                &nodes,
                &Declared::new(&classes, &universal),
                &sources,
                &root.join(".yidam/catalog"),
                with_cache.then_some(&cache),
            )
        }
    }

    fn artifact(bytes: &[u8], media: &str) -> String {
        format!(
            "  - sha256: {}\n    media_type: {media}\n",
            ContentHash::of_bytes(bytes).as_str()
        )
    }

    /// Every finding, as `(check, detail)`.
    fn findings(checks: &Checks) -> Vec<(String, String)> {
        let Checks {
            unresolved,
            span_drift,
            unchecked,
        } = checks;
        [unresolved, span_drift, unchecked]
            .into_iter()
            .flat_map(|c| {
                c.violations
                    .iter()
                    .map(|v| (c.id.to_string(), v.detail.clone()))
            })
            .collect()
    }

    fn only(checks: &Checks) -> (String, String) {
        let all = findings(checks);
        assert_eq!(all.len(), 1, "expected exactly one finding, got {all:?}");
        all.into_iter().next().unwrap()
    }

    #[test]
    fn a_span_the_cached_bytes_hold_reports_nothing_even_rewrapped() {
        let f = Fixture::new(
            "    of: veto-message\n    span: a veto of this item is in the public interest\n",
            &artifact(MESSAGE.as_bytes(), "text/plain"),
            &[MESSAGE.as_bytes()],
        );
        assert!(findings(&f.run(true)).is_empty());
    }

    #[test]
    fn a_retyped_span_is_drift() {
        let f = Fixture::new(
            "    - of: veto-message\n      span: a veto of this item is in the public good\n",
            &artifact(MESSAGE.as_bytes(), "text/plain"),
            &[MESSAGE.as_bytes()],
        );
        let (check, detail) = only(&f.run(true));
        assert_eq!(check, SPAN_DRIFT.id);
        assert!(detail.contains("public good"), "{detail}");
    }

    #[test]
    fn a_path_spelling_of_the_entry_resolves_like_a_stem() {
        let f = Fixture::new(
            "    of: ../../catalog/veto-message.md\n    span: veto of this item\n",
            &artifact(MESSAGE.as_bytes(), "text/plain"),
            &[MESSAGE.as_bytes()],
        );
        assert!(findings(&f.run(true)).is_empty());
    }

    #[test]
    fn an_entry_the_catalog_does_not_hold_is_unresolved() {
        let f = Fixture::new(
            "    of: veto-messages\n    span: veto\n",
            &artifact(MESSAGE.as_bytes(), "text/plain"),
            &[],
        );
        let (check, detail) = only(&f.run(true));
        assert_eq!(check, UNRESOLVED.id);
        assert!(detail.contains("names no catalog entry"), "{detail}");
    }

    #[test]
    fn an_entry_recording_no_artifact_is_unresolved() {
        let f = Fixture::new("    of: veto-message\n    span: veto\n", "  []\n", &[]);
        let (check, detail) = only(&f.run(true));
        assert_eq!(check, UNRESOLVED.id);
        assert!(detail.contains("records no artifact"), "{detail}");
    }

    /// The hb-96 case: two revisions, and the words are only in the one not read from.
    #[test]
    fn several_revisions_need_a_pin_and_the_pin_is_what_is_checked() {
        let enrolled = b"is in the public interest";
        let introduced = b"is in the public good";
        let both = format!(
            "{}{}",
            artifact(enrolled, "text/plain"),
            artifact(introduced, "text/plain")
        );
        let unpinned = Fixture::new(
            "    of: veto-message\n    span: public good\n",
            &both,
            &[enrolled, introduced],
        );
        let (check, detail) = only(&unpinned.run(true));
        assert_eq!(check, UNRESOLVED.id);
        assert!(detail.contains("records 2 artifacts"), "{detail}");

        let pinned = Fixture::new(
            &format!(
                "    of: veto-message\n    span: public good\n    sha256: {}\n",
                ContentHash::of_bytes(enrolled).as_str()
            ),
            &both,
            &[enrolled, introduced],
        );
        assert_eq!(only(&pinned.run(true)).0, SPAN_DRIFT.id);
    }

    /// `bytes`, recorded as reading the same as `named`.
    fn same_as(bytes: &[u8], named: &[u8]) -> String {
        format!(
            "{}    same_text_as: {}\n",
            artifact(bytes, "text/plain"),
            ContentHash::of_bytes(named).as_str()
        )
    }

    /// A re-fetch whose bytes changed and whose text did not adds a record and no choice
    /// (#3354). The first record is the one read: a machine with only the later bytes has not
    /// compared the quotation.
    #[test]
    fn records_that_read_the_same_need_no_pin() {
        let (a, b, c) = (
            &b"12:01 a veto"[..],
            &b"12:02 a veto"[..],
            &b"12:03 a veto"[..],
        );
        let chain = [artifact(a, "text/plain"), same_as(b, a), same_as(c, b)].concat();
        let run = |span: &str, cached: &[&[u8]]| {
            let anchors = format!("    of: veto-message\n    span: {span}\n");
            findings(&Fixture::new(&anchors, &chain, cached).run(true))
        };
        assert!(run("a veto", &[a, b, c]).is_empty());
        assert!(run("a veto", &[a]).is_empty());
        assert_eq!(run("a vote", &[a, b, c])[0].0, SPAN_DRIFT.id);
        assert_eq!(run("a veto", &[b, c])[0].0, UNCHECKED.id);
    }

    /// Anything else is a choice, and the pin is still asked for.
    #[test]
    fn a_record_that_reads_otherwise_still_needs_a_pin() {
        let (a, b, c) = (
            &b"12:01 a veto"[..],
            &b"12:02 a vote"[..],
            &b"12:03 a vote"[..],
        );
        let first = artifact(a, "text/plain");
        let from = |record: String, n: u8| record + &format!("    from: {n}\n");
        for (what, second) in [
            ("no verdict", artifact(b, "text/plain")),
            (
                "a later pair that reads the same",
                artifact(b, "text/plain") + &same_as(c, b),
            ),
            ("a verdict on something else", same_as(b, c)),
            ("another source", from(same_as(b, a), 1)),
        ] {
            let f = Fixture::new(
                "    of: veto-message\n    span: a veto\n",
                &(first.clone() + &second),
                &[a, b, c],
            );
            assert_eq!(only(&f.run(true)).0, UNRESOLVED.id, "{what}");
        }
    }

    /// The words the baseline keeps an entry by are the words the finding has.
    #[test]
    fn what_was_not_decided_is_about_the_finding_it_would_be() {
        let long = "a veto of this item that is not, on any reading of it at all, in the good";
        for f in [
            Fixture::new(
                &format!("    of: veto-message\n    span: {long}\n"),
                &artifact(MESSAGE.as_bytes(), "text/plain"),
                &[MESSAGE.as_bytes()],
            ),
            pdf_quoting(long, READ.as_bytes()),
        ] {
            let decided = f.run(true);
            assert!(decided.span_drift.undecided.is_empty());
            let (check, words) = only(&decided);
            assert_eq!(check, SPAN_DRIFT.id);
            let left = f.run(false).span_drift.undecided;
            assert_eq!(left.len(), 1);
            for phrase in 0..Undecided::PHRASES {
                assert!(left[0].is_about(&words, phrase), "{words}\n{left:?}");
            }
        }
    }

    #[test]
    fn a_pin_the_entry_does_not_record_is_unresolved() {
        let f = Fixture::new(
            &format!(
                "    of: veto-message\n    span: veto\n    sha256: {}\n",
                ContentHash::of_bytes(b"another document").as_str()
            ),
            &artifact(MESSAGE.as_bytes(), "text/plain"),
            &[MESSAGE.as_bytes()],
        );
        let (check, detail) = only(&f.run(true));
        assert_eq!(check, UNRESOLVED.id);
        assert!(detail.contains("records no artifact under it"), "{detail}");
    }

    #[test]
    fn bytes_this_machine_does_not_hold_are_unchecked_not_failed() {
        let f = Fixture::new(
            "    of: veto-message\n    span: anything at all\n",
            &artifact(MESSAGE.as_bytes(), "text/plain"),
            &[],
        );
        let (check, detail) = only(&f.run(true));
        assert_eq!(check, UNCHECKED.id);
        assert!(detail.contains("yidam vault pull"), "{detail}");
        assert_eq!(only(&f.run(false)).0, UNCHECKED.id);
    }

    #[test]
    fn a_pdf_with_no_reading_is_unchecked_and_says_how_to_take_one() {
        let f = Fixture::new(
            "    of: veto-message\n    span: veto\n",
            &artifact(b"%PDF-1.7", "application/pdf"),
            &[b"%PDF-1.7"],
        );
        let (check, detail) = only(&f.run(true));
        assert_eq!(check, UNCHECKED.id);
        assert!(detail.contains("application/pdf"), "{detail}");
        assert!(detail.contains("yidam catalog extract"), "{detail}");
    }

    #[test]
    fn media_that_is_neither_text_nor_a_pdf_is_unchecked() {
        let f = Fixture::new(
            "    of: veto-message\n    span: veto\n",
            &artifact(b"\x89PNG", "image/png"),
            &[b"\x89PNG"],
        );
        let (check, detail) = only(&f.run(true));
        assert_eq!(check, UNCHECKED.id);
        assert!(detail.contains("image/png"), "{detail}");
    }

    const PDF: &[u8] = b"%PDF-1.7 the bytes of the veto message";
    const READ: &str = "Therefore, a veto of this item is in the public inter-\nest.\n";

    /// A PDF record naming a reading, and optionally the reading itself in the cache.
    fn pdf_quoting(span: &str, reading: &[u8]) -> Fixture {
        let record = format!(
            "{}    text:\n      sha256: {}\n      extractor: {}\n",
            artifact(PDF, "application/pdf"),
            ContentHash::of_bytes(READ.as_bytes()).as_str(),
            crate::reading::EXTRACTOR
        );
        Fixture::new(
            &format!("    of: veto-message\n    span: {span}\n"),
            &record,
            &[PDF, reading],
        )
    }

    #[test]
    fn a_pdf_is_compared_with_its_recorded_reading() {
        let f = pdf_quoting(
            "a veto of this item is in the public interest",
            READ.as_bytes(),
        );
        assert!(
            findings(&f.run(true)).is_empty(),
            "{:?}",
            findings(&f.run(true))
        );
    }

    #[test]
    fn a_span_not_in_the_reading_is_drift_naming_the_reading() {
        let f = pdf_quoting("a veto of this item is in the public good", READ.as_bytes());
        let (check, detail) = only(&f.run(true));
        assert_eq!(check, SPAN_DRIFT.id);
        let reading = ContentHash::of_bytes(READ.as_bytes());
        assert!(detail.contains(&short(&reading)), "{detail}");
        assert!(detail.contains("text reading"), "{detail}");
    }

    /// The reading is an artifact like any other: absent is unchecked, and a cache file that
    /// no longer hashes to its name is unchecked, not drift.
    #[test]
    fn a_reading_not_held_or_corrupt_is_unchecked() {
        let absent = pdf_quoting("a veto of this item", b"");
        let (check, detail) = only(&absent.run(true));
        assert_eq!(check, UNCHECKED.id);
        assert!(detail.contains("text reading"), "{detail}");
        assert!(detail.contains("yidam vault pull"), "{detail}");

        let corrupt = pdf_quoting("not in the corrupted file", b"");
        let cache = Cache::at(corrupt.dir.path().join("cache"));
        let path = cache.path_of(&ContentHash::of_bytes(READ.as_bytes()));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "something else entirely").unwrap();
        let (check, detail) = only(&corrupt.run(true));
        assert_eq!(check, UNCHECKED.id);
        assert!(detail.contains("corrupt"), "{detail}");
    }

    /// The PDF itself need not be here: what lint compares is the reading.
    #[test]
    fn the_reading_is_enough_without_the_pdf() {
        let record = format!(
            "{}    text:\n      sha256: {}\n      extractor: x\n",
            artifact(PDF, "application/pdf"),
            ContentHash::of_bytes(READ.as_bytes()).as_str(),
        );
        let f = Fixture::new(
            "    of: veto-message\n    span: the public interest\n",
            &record,
            &[READ.as_bytes()],
        );
        assert!(findings(&f.run(true)).is_empty());
    }

    /// A cache file that no longer hashes to its name is not the artifact the entry records,
    /// and a drift found in it would be a finding about the cache.
    #[test]
    fn a_corrupt_cache_file_is_unchecked_not_drift() {
        let f = Fixture::new(
            "    of: veto-message\n    span: not in the corrupted file\n",
            &artifact(MESSAGE.as_bytes(), "text/plain"),
            &[],
        );
        let cache = Cache::at(f.dir.path().join("cache"));
        let path = cache.path_of(&ContentHash::of_bytes(MESSAGE.as_bytes()));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "something else entirely").unwrap();
        let (check, detail) = only(&f.run(true));
        assert_eq!(check, UNCHECKED.id);
        assert!(detail.contains("corrupt"), "{detail}");
    }

    #[test]
    fn the_shape_is_one_mapping_or_a_list_of_them() {
        assert_eq!(read(&yaml("of: a\nspan: b\n")).unwrap().len(), 1);
        assert_eq!(
            read(&yaml("- {of: a, span: b}\n- {of: c, span: d}\n"))
                .unwrap()
                .len(),
            2
        );
        for (written, says) in [
            ("just some words", "is not a quotation"),
            ("[]", "empty list"),
            ("span: b\n", "has no `of:`"),
            ("of: a\n", "has no `span:`"),
            ("of: a\nspan: '  '\n", "has no `span:`"),
            ("of: a\nspan: b\npage: 4\n", "has `page:`"),
            ("of: a\nspan: 7\n", "not text"),
            ("of: a\nspan: b\nsha256: ABC\n", "`sha256:`"),
            ("- {of: a, span: b}\n- {of: c}\n", "entry 2 has no `span:`"),
            (
                "- {of: a, span: b}\n- words\n",
                "entry 2 is not a quotation",
            ),
        ] {
            let why = read(&yaml(written)).unwrap_err();
            assert!(
                why.contains(says),
                "{written:?} said {why:?}, wanted {says:?}"
            );
        }
    }

    #[test]
    fn text_media_are_the_ones_read() {
        for m in [
            "text/plain",
            "text/html; charset=utf-8",
            "application/xhtml+xml",
            "application/json",
        ] {
            assert!(is_text(m), "{m}");
        }
        for m in ["application/pdf", "image/png", "application/octet-stream"] {
            assert!(!is_text(m), "{m}");
        }
    }
}
