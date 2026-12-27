use anyhow::Result;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::cmd::lint::checks::classes_by_name;
use crate::git::head_commit_short;
use crate::parse::{frontmatter_body, parse_frontmatter};
use crate::paths::{
    class_of_path, resolve_root, yidam_catalog_dir, yidam_corpus_dir, yidam_embeddings_dir,
};
use crate::s3vectors::request;
use crate::walk::walk_md_files;

/// The `corpus` a dry run measures with when the repository cannot see its own root commit.
///
/// A real push refuses that repository outright — its keys would not be stable — but a
/// measurement can still be made, and the field's *length* is what the ceiling counts. Twelve
/// characters, the same as a real one, so the number does not move.
const UNKNOWN_CORPUS: &str = "000000000000";

/// The two values [`EmbedRecord::kind`] takes. Named because a dry run partitions its report
/// on them and a typo would silently file every source under `node`.
const KIND_NODE: &str = "node";
const KIND_SOURCE: &str = "source";

/// What `yidam embed` reads.
#[derive(Debug, Clone)]
pub struct EmbedOptions {
    /// Walk `.yidam/catalog/` as well as the corpus. On by default.
    ///
    /// It is on by default because leaving it off was a silent scope decision. A derived
    /// repository measured what this command would index for it and found **41.9%** — the
    /// corpus nodes — against **51.3%** sitting in the catalog and never walked at all. It
    /// declined to route through `yidam embed` for exactly that reason: the cut would have
    /// happened as a side effect of a tool boundary rather than as anyone's decision.
    ///
    /// The flag exists because a repository whose catalog holds material it does not want
    /// retrievable should be able to say so, once, rather than by not knowing.
    pub catalog: bool,
    /// Compose every record, write none of them, and report what the composed text would
    /// cost as a remote vector's metadata.
    ///
    /// It exists because the question RFC-0033 §8 left open — whether the 40 KB metadata
    /// ceiling is comfortable for real corpora — can only be answered by the thing that
    /// composes the text, and the corpora worth asking it of are not ours to write into.
    /// `text` is not a field: it is [`yidam_core::embed::compose_embed_text`] over a label,
    /// every declared prose field and the edge names, or [`compose_source_text`] over a
    /// catalog entry's whole markdown body. A grep under-measures both.
    pub dry_run: bool,
}

impl Default for EmbedOptions {
    fn default() -> Self {
        Self {
            catalog: true,
            dry_run: false,
        }
    }
}

#[derive(Serialize)]
pub struct EmbedRecord {
    pub path: String,
    /// For a node, its ontology class. For a source, the catalog `type` (one of
    /// [`crate::parse::CATALOG_TYPES`]), or `source` when it declares none.
    pub class: String,
    pub label: String,
    pub text: String,
    pub commit: String,
    /// `node` or `source`. Consumers that only want the corpus can filter on it; older
    /// ones ignore it, which is why the split is a new field rather than a changed `class`.
    pub kind: String,
    /// What this corpus's calculators worked out about this node — see [`crate::computed`].
    ///
    /// **Additive, and absent where there is none.** `skip_serializing_if` is not tidiness: a
    /// corpus with no `.yidam/computed/` writes byte-identical records to the ones it wrote
    /// before this field existed, so adopting the reader does not invalidate an index it has
    /// already built. A corpus that *does* hold computed files sees its records change, which
    /// is the change rather than a side effect of it — the same rule `retrievable` states about
    /// a corpus that flags a property.
    ///
    /// Not in `text`, and that is the decision. Concatenating `verified` into the embedded
    /// prose would make a tier a thing a sentence embedding is nudged by rather than a thing a
    /// query can *filter on*, and it would move every existing node's vector. A signal is
    /// structured metadata about the node; it is carried as structure.
    ///
    /// A source record never carries one: a signal is keyed to a corpus node, and a catalog
    /// entry is not one.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub signals: std::collections::BTreeMap<String, serde_json::Value>,
    /// The node's values for every property its class declares `date` or `number` (#1029).
    ///
    /// **Carried by type, not by flag.** A `date` or a `number` is declared ordered — the
    /// two types `query`'s `<` is defined on (RFC-0040) — and an ordered property is one a
    /// caller can bound a search by: *tenures open in 1893* is `began<=1893,ended>?1893`, and
    /// nothing a vector can be nudged by answers it. A string is not carried, for the reason
    /// `retrievable` gives about prose: it has no order, so a filter over it would be a
    /// second `~` against a column that holds the same words the embedding already does.
    ///
    /// **Absent where there is nothing to carry**, for the reason [`Self::signals`] is: a
    /// corpus declaring no ordered property writes byte-identical records to the ones it
    /// wrote before, and adopting this build invalidates no index it has already built. A
    /// property the node omits is omitted here too — an absent key is the absence
    /// `pred_holds_over` reads, and writing `null` would be a second spelling of it.
    ///
    /// Not in `text`, and that is the decision, the same one `signals` records: a bound is
    /// something a search is *filtered on*, and folding `1893` into the embedded prose would
    /// move every vector for a value the model cannot compare anyway. The index writes these
    /// as one JSON column beside the vector — see `index_build` — and `retrieve --where`
    /// reads them with the evaluator `query` uses.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub properties: std::collections::BTreeMap<String, serde_json::Value>,
    /// The installed dependency this node belongs to, and absent for this repository's own
    /// (#2333).
    ///
    /// The name [`crate::model::NodeView::origin`] already gives a dependency's node on the
    /// keyword side, carried here so a vector row can say the same thing. `path` alone does
    /// not: a live path dependency is read from a sibling checkout, and its record is
    /// written under the `.yidam/tonpa/<name>/corpus/` spelling a fetched one has, so that
    /// one node has one path whichever way it was installed.
    ///
    /// **Absent where there is none**, for the reason [`Self::signals`] is: a corpus with no
    /// dependencies writes byte-identical records to the ones it wrote before.
    ///
    /// `index-build` reads it to decide which file a row goes in. A dependency's rows are
    /// not this corpus's to publish, so they never enter `corpus.arrow`, which `bundle`,
    /// `index-push` and the sqlite export ship whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// The digest `tonpa.lock` held for [`Self::origin`] when this record was composed: the
    /// entry's `sha256`, which moves exactly when the installed content does (#2349).
    ///
    /// Stamped here and not at `index-build`, because the text is read here. A build after
    /// `tonpa update` and before `embed` would otherwise vouch for the new pin over the old
    /// text. `index-build` carries it into `index/tonpa.json`, and `index-status` compares
    /// that with the lock. Absent for this corpus's own records and for a live path
    /// dependency, which has no pin and is measured by mtime instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_pin: Option<String>,
}

/// The values [`EmbedRecord::properties`] carries for one node: every property its class
/// declares `date` or `number` that the instance actually wrote.
///
/// The declaration comes from the class file and the universal declarations — the same two
/// places `query`'s check reads a type from, in the same order — so what the index carries is
/// exactly what a `--where` can be typechecked against. The value is copied as the file
/// wrote it: a `date` is a string, a `number` a number, and a quoted `"24"` stays a string,
/// which `property-type` reports and which the evaluator then declines to order — the rule a
/// `query` over the file already follows, met on the row instead.
pub(crate) fn ordered_properties(
    inst: &crate::parse::CorpusInstance,
    declared: Option<&crate::corpus::Class>,
    universal: &crate::universal::Universal,
) -> std::collections::BTreeMap<String, serde_json::Value> {
    let mut out = std::collections::BTreeMap::new();
    let Some(props) = inst.properties.as_ref() else {
        return out;
    };
    for (key, value) in props {
        let Some(name) = key.as_str() else {
            continue;
        };
        // The class first, then `universal.yml` — the one precedence rule
        // [`crate::universal::Universal::declared_type_for`] states (#1186). `declared` is
        // `None` for a class this corpus does not define, and universal's declarations
        // still apply: this function indexes for `--where` to filter on, not for a defect
        // report, and `unknown-class` is the finding for the undefined class itself. See
        // that function's doc for why `lint`'s checks never take this arm.
        let r#type = universal.declared_type_for(declared, name);
        if !matches!(r#type, Some("date") | Some("number")) {
            continue;
        }
        // A YAML scalar or list of scalars is a JSON one; a mapping under a `date` is a
        // corpus defect `property-type` already names, and is not carried rather than guessed.
        if let Ok(json) = serde_json::to_value(value) {
            if !json.is_null() && !json.is_object() {
                out.insert(name.to_string(), json);
            }
        }
    }
    out
}

/// Compose the embedding target text for a catalog entry.
///
/// The body carries the substance — what the source holds, what was retrieved from it,
/// what it does not answer — so it is the bulk of what is worth retrieving on. Location
/// *descriptions* are included and location URLs are not: a URL contributes no meaning to
/// a sentence embedding and dilutes the vector it sits in.
fn compose_source_text(
    name: &str,
    description: &str,
    kind: &str,
    locations: &[crate::parse::CatalogLocation],
    body: &str,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !name.is_empty() {
        parts.push(name.to_string());
    }
    if !kind.is_empty() {
        parts.push(format!("A {kind} source."));
    }
    if !description.is_empty() {
        parts.push(description.to_string());
    }
    for loc in locations {
        if let Some(d) = loc.description.as_deref() {
            let d = d.trim();
            if !d.is_empty() {
                parts.push(d.to_string());
            }
        }
    }
    let body = body.trim();
    if !body.is_empty() {
        parts.push(body.to_string());
    }
    parts.join(" ")
}

/// What the composed records would cost as one remote vector's metadata each.
///
/// Measured with [`request::metadata`] itself and not by adding up field
/// lengths: the ceiling is on a JSON body, and a body's length is its escaping as much as its
/// content — a node whose prose is full of quotes is larger on the wire than `text.len()`.
#[derive(Default)]
struct Footprints {
    /// Composed `text` bytes, before any cut, and whether the record was a node or a source.
    ///
    /// Split because the two are composed by different functions over different material —
    /// a node's declared prose against a catalog entry's whole markdown body — and the
    /// question of whether a ceiling binds is answered differently for each. A merged figure
    /// would hide which half is near it.
    text: Vec<(usize, bool)>,
    /// Whole-row metadata bytes, as the request renders them.
    row: Vec<usize>,
    /// The largest whole row seen, and whose it was. The figure the 40 KB ceiling is on —
    /// larger than any `text` by the other four fields and by JSON escaping.
    row_max: (usize, String),
    /// The largest filterable half seen, and whose it was.
    filterable_max: (usize, String),
    /// Passages per record (RFC-0060 §2.4): each one is a remote row of its own, and the
    /// whole-row figures above are measured per passage.
    passages: Vec<usize>,
    /// The record that split into the most passages, and how many.
    passages_max: (usize, String),
    /// Rows a push would refuse outright, and why.
    refused: Vec<(String, String)>,
}

/// The bucket edges the row histogram counts into, in bytes.
///
/// Counts rather than percentiles because counts **merge**: a figure computed per repository
/// can be added across a set of them, and a median cannot. The cross-corpus number RFC-0033
/// §8 wanted is the sum of these columns.
const ROW_BUCKETS: &[usize] = &[
    256,
    1024,
    4 * 1024,
    16 * 1024,
    crate::s3vectors::MAX_METADATA_BYTES,
];

impl Footprints {
    fn observe(&mut self, corpus: &str, commit: &str, rec: &EmbedRecord) {
        let text_bytes = rec.text.len();
        self.text.push((text_bytes, rec.kind == KIND_NODE));
        let passages = yidam_core::embed::split_passages(
            &rec.label,
            &rec.text,
            yidam_core::embed::PASSAGE_MAX_CHARS,
        );
        self.passages.push(passages.len());
        if passages.len() > self.passages_max.0 {
            self.passages_max = (passages.len(), rec.path.clone());
        }
        for (n, passage) in passages.iter().enumerate() {
            let ordinal = u32::try_from(n).unwrap_or(u32::MAX);
            match request::metadata(corpus, &rec.class, &rec.label, commit, ordinal, passage) {
                Ok((m, _)) => {
                    let bytes = serde_json::to_vec(&m).map_or(0, |b| b.len());
                    self.row.push(bytes);
                    if bytes > self.row_max.0 {
                        self.row_max = (bytes, rec.path.clone());
                    }
                    let filterable = request::filterable_len(&m);
                    if filterable > self.filterable_max.0 {
                        self.filterable_max = (filterable, rec.path.clone());
                    }
                }
                // Recorded rather than propagated: a push refuses the whole run on the first
                // bad row, which is right for a push and wrong for a measurement — the point
                // of running this is to find out how many there are.
                Err(e) => {
                    self.refused.push((rec.path.clone(), e.to_string()));
                    break;
                }
            }
        }
    }

    fn report(&self, corpus: &str, nodes: usize, sources: usize, skipped: usize) {
        let ceiling = crate::s3vectors::MAX_METADATA_BYTES;
        let filterable_ceiling = crate::s3vectors::MAX_FILTERABLE_METADATA_BYTES;
        println!("\nmetadata footprint — what `yidam index push` would put on the wire");
        println!("  corpus:      {corpus}");
        println!(
            "  rows:        {} ({nodes} node, {sources} source{})",
            self.text.len(),
            if skipped > 0 {
                format!("; {skipped} unparseable and skipped")
            } else {
                String::new()
            }
        );
        if self.text.is_empty() {
            return;
        }
        for (label, is_node) in [("node ", true), ("source", false)] {
            let mut text: Vec<usize> = self
                .text
                .iter()
                .filter(|(_, n)| *n == is_node)
                .map(|(b, _)| *b)
                .collect();
            if text.is_empty() {
                continue;
            }
            text.sort_unstable();
            println!(
                "  {label} text: min {}  p50 {}  p90 {}  p99 {}  max {}  total {}",
                text[0],
                quantile(&text, 50),
                quantile(&text, 90),
                quantile(&text, 99),
                text[text.len() - 1],
                text.iter().sum::<usize>(),
            );
        }

        println!("  row bytes against the {ceiling}-byte ceiling:");
        let total = self.row.len().max(1);
        let mut lower = 0usize;
        for &edge in ROW_BUCKETS {
            let n = self.row.iter().filter(|&&b| b > lower && b <= edge).count();
            println!(
                "    {:>6} < b ≤ {:>6}   {:>6}  {:>5.1}%",
                lower,
                edge,
                n,
                100.0 * n as f64 / total as f64
            );
            lower = edge;
        }
        let over = self.row.iter().filter(|&&b| b > ceiling).count();
        println!(
            "    {:>6} < b            {:>6}  {:>5.1}%",
            ceiling,
            over,
            100.0 * over as f64 / total as f64
        );
        // Zero by construction — `metadata` cuts until the row fits — and printed anyway: a
        // reader should be able to see that the bucket was counted rather than assumed, and
        // `embed_dry_run.rs` holds it to zero over every example corpus.

        println!(
            "  largest row: {} of {ceiling} ({})",
            self.row_max.0,
            if self.row_max.1.is_empty() {
                "—"
            } else {
                &self.row_max.1
            }
        );
        println!(
            "  filterable:  max {} of {filterable_ceiling} ({})",
            self.filterable_max.0,
            if self.filterable_max.1.is_empty() {
                "—"
            } else {
                &self.filterable_max.1
            }
        );
        // A passage is at most `PASSAGE_MAX_CHARS` characters, so no text is cut to fit the
        // row ceiling any more (RFC-0060 §2.4). What a reader wants instead is how many rows
        // the records become, and which record is the longest.
        let split = self.passages.iter().filter(|&&n| n > 1).count();
        println!(
            "  passages:    {} over {} record(s); {split} record(s) split, most {} ({})",
            self.passages.iter().sum::<usize>(),
            self.passages.len(),
            self.passages_max.0,
            if self.passages_max.1.is_empty() {
                "—"
            } else {
                &self.passages_max.1
            }
        );
        if !self.refused.is_empty() {
            println!(
                "  refused:     {} row(s) a push would not send",
                self.refused.len()
            );
            for (path, why) in self.refused.iter().take(10) {
                println!("    - {path}: {why}");
            }
        }
    }
}

/// The `p`th percentile of a sorted slice, by nearest rank. Empty is not a case: every caller
/// has returned already.
fn quantile(sorted: &[usize], p: usize) -> usize {
    let rank = (p * sorted.len()).div_ceil(100).max(1);
    sorted[rank - 1]
}

/// The directory under `.yidam/embeddings/` that holds catalog sources' records.
///
/// Named `_catalog` rather than `catalog`: the sibling directories here are named after
/// ontology classes, and the leading underscore is what keeps a domain that happens to define a
/// `catalog` class from colliding with this.
const CATALOG_RECORDS: &str = "_catalog";

/// The directory under `.yidam/embeddings/` that holds installed dependencies' records, as
/// `_tonpa/<name>/corpus/<class>/<stem>.json` (#2333).
///
/// Underscored for the reason [`CATALOG_RECORDS`] is. The `corpus` segment is there because a
/// dependency's name may hold a `/`: `.yidam/tonpa/` keeps `a` and `a/b` apart with it, and
/// this directory mirrors that one.
const TONPA_RECORDS: &str = "_tonpa";

/// One installed dependency's corpus, read for embedding.
///
/// Everything a record is composed from is the **dependency's own**: its class files decide
/// which fields are prose and which properties are ordered, and its `universal.yml` is read
/// from its corpus directory and not inherited from here. The rule [`crate::cmd::query::Graph::foreign`]
/// states for a query holds for the text a query is answered from.
struct DependencyCorpus {
    name: String,
    dir: PathBuf,
    nodes: Vec<crate::corpus::Node>,
    classes: Vec<crate::corpus::Class>,
    prose_fields: crate::prose::ProseFields,
    retrievable: crate::retrievable::Retrievable,
    universal: crate::universal::Universal,
    /// `tonpa.lock`'s digest for it, `None` for a live path dependency (#2349).
    pin: Option<String>,
}

/// Every dependency [`crate::deps::resolved`] can read, loaded. Empty when `tonpa.toml`
/// turns `merge_imported_index` off, which is the switch (#2333).
///
/// A `tonpa.toml` or `tonpa.lock` that does not load is an error, as it is for every reader
/// of the dependency set (#2003): embedding this corpus alone over a file that failed to
/// parse would then prune every dependency record on the strength of a typo.
fn dependency_corpora(root: &Path) -> Result<Vec<DependencyCorpus>> {
    if !crate::deps::merges_imported_index(root)? {
        return Ok(Vec::new());
    }
    let overlay = crate::corpus::Overlay::default();
    let digests = crate::deps::locked_digests(root)?;
    Ok(crate::deps::resolved(root)?
        .into_iter()
        .map(|dep| {
            let pin = match dep.kind {
                crate::deps::DependencyKind::Fetched => digests.get(&dep.name).cloned(),
                crate::deps::DependencyKind::Path => None,
            };
            let dir = dep.corpus_dir;
            let owner = dir.parent().unwrap_or(&dir).to_path_buf();
            DependencyCorpus {
                nodes: crate::corpus::load_nodes(
                    &owner,
                    &crate::walk::walk_corpus_instances(&dir),
                    &overlay,
                ),
                classes: crate::corpus::read_classes(&dir),
                prose_fields: crate::prose::ProseFields::load(&dir),
                retrievable: crate::retrievable::Retrievable::load(&dir),
                universal: crate::universal::Universal::parse(
                    &std::fs::read_to_string(dir.join("universal.yml")).unwrap_or_default(),
                ),
                name: dep.name,
                dir,
                pin,
            }
        })
        .collect())
}

/// What a node's record is composed against: one corpus's declarations.
struct Declarations<'a> {
    prose_fields: &'a crate::prose::ProseFields,
    retrievable: &'a crate::retrievable::Retrievable,
    classes: HashMap<&'a str, &'a crate::corpus::Class>,
    universal: &'a crate::universal::Universal,
}

/// The record for one node, less the two things only its corpus knows: the path it is
/// reported under and whose it is.
///
/// One function for this repository's nodes and a dependency's (#2333), because the text is
/// what the vector is made from: two compositions over one model are two vector spaces, which
/// is the defect #1031 moved the assembler into the SDK to end.
fn node_record(
    inst: &crate::parse::CorpusInstance,
    class: &str,
    declared: &Declarations<'_>,
    commit: &str,
) -> EmbedRecord {
    // Every declared prose field, and since #746 the properties a class flagged too. A
    // node whose substance is in `summary` and `findings` was embedded on its label and
    // its edge names alone — retrievable by title and by nothing it says. The same was
    // true of `properties.method`, a block scalar on 341 nodes across 214 KB in the
    // measured corpora, none of which was in any embedding.
    //
    // Since #717 the retrievable axis is asked for too, because this is the one reader
    // for which prose was nearly the right question and not the same one. A gage's
    // `parameter: "00060"` and `units: cubic feet per second` are not prose — flagging
    // them as prose would make `node-too-long` count the code and `missing-description`
    // accept it — and they are exactly the strings a query is typed in. `prose::text` is
    // still what the two checks read, and the union of the two axes is taken inside the
    // assembler, so this callsite cannot ask for one and silently miss the other.
    //
    // Node text is what an index is built from, so a corpus that flags a property must
    // re-embed. That is the change rather than a side effect of it.
    //
    // Composed by the SDK and not here (#1031, RFC-0007). This repository composed
    // `label · prose · Related: <stems>.` and a downstream consumer composed something
    // else over the same corpus, which is two vector spaces from one set of weights and
    // no way to tell which was right. All this file now decides is which fields go in;
    // `compose_embed_text` is a parity function held to a shared fixture.
    //
    // Since RFC-0076 the node's other names follow its label, so a query typed as a
    // former name or an abbreviation lands where the label would. The class's alias
    // properties are read from the classes this walk already parsed.
    let text = yidam_core::embed::compose_embed_text(
        inst,
        &crate::retrievable::fields(
            declared.prose_fields,
            declared.retrievable,
            class,
            declared.classes.get(class).copied(),
        ),
    );
    EmbedRecord {
        path: String::new(),
        class: class.to_string(),
        label: inst.label.as_deref().unwrap_or("").to_string(),
        text,
        commit: commit.to_string(),
        kind: KIND_NODE.to_string(),
        signals: Default::default(),
        properties: ordered_properties(
            inst,
            declared.classes.get(class).copied(),
            declared.universal,
        ),
        origin: None,
        origin_pin: None,
    }
}

/// Where `embed` writes the record for `source`: `<embeddings>/<dir>/<stem>.json`.
fn record_path(embeddings_dir: &Path, dir: &str, source: &Path) -> PathBuf {
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    embeddings_dir.join(dir).join(format!("{stem}.json"))
}

/// Where `embed` writes the record for the corpus node at `path`, whose class is `class`.
///
/// Filed by the node's own directory under the corpus, not its class: `gage/x.yml` and
/// `gage/sub/x.yml` are one class and two nodes (#1958), and need two records.
fn node_record_path(embeddings_dir: &Path, corpus_dir: &Path, path: &Path, class: &str) -> PathBuf {
    let dir = path
        .parent()
        .and_then(|d| d.strip_prefix(corpus_dir).ok())
        .map(crate::paths::slash)
        .unwrap_or_else(|| class.to_string());
    record_path(embeddings_dir, &dir, path)
}

/// Remove every record under `embeddings_dir` that is not in `keep`, and any directory that
/// leaves empty. Returns how many records were removed.
///
/// `.yidam/embeddings/` is what `index-build` reads, all of it: every `.json` under it becomes
/// a row. So it has to hold exactly what this corpus has now. A node that was deleted, renamed
/// or moved to another class left its old record here, and the next index carried a row for a
/// node the corpus no longer had (#1625). `index-push` already mirrors the index this way, and
/// deletes the rows of nodes this corpus no longer has; this is the same rule one step earlier.
///
/// Only `.json` files are touched, because only those are records.
fn prune_stale(embeddings_dir: &Path, keep: &BTreeSet<PathBuf>) -> Result<usize> {
    if !embeddings_dir.is_dir() {
        return Ok(0);
    }
    let mut removed = 0usize;
    let mut dirs = Vec::new();
    let below = walkdir::WalkDir::new(embeddings_dir)
        .min_depth(1)
        .into_iter()
        .filter_entry(crate::walk::not_git);
    for entry in below {
        let entry = entry?;
        let p = entry.path();
        if entry.file_type().is_dir() {
            dirs.push(p.to_path_buf());
        } else if entry.file_type().is_file()
            && p.extension().is_some_and(|x| x == "json")
            && !keep.contains(p)
        {
            std::fs::remove_file(p)?;
            removed += 1;
        }
    }
    // Deepest first, so a directory emptied by removing its only subdirectory goes too.
    dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
    for d in dirs {
        if std::fs::read_dir(&d)?.next().is_none() {
            std::fs::remove_dir(&d)?;
        }
    }
    Ok(removed)
}

fn report_pruned(removed: usize) {
    if removed > 0 {
        println!("  removed {removed} record(s) of node(s) or source(s) no longer present");
    }
}

pub fn embed(root: Option<&std::path::Path>, opts: EmbedOptions) -> Result<()> {
    let root = resolve_root(root)?;
    let corpus_dir = yidam_corpus_dir(&root);
    let embeddings_dir = yidam_embeddings_dir(&root);
    let commit = head_commit_short(&root);

    let catalog_dir = yidam_catalog_dir(&root);
    let sources = if opts.catalog {
        walk_md_files(&catalog_dir)
    } else {
        vec![]
    };

    let prose_fields = crate::prose::ProseFields::load(&corpus_dir);
    let retrievable = crate::retrievable::Retrievable::load(&corpus_dir);
    // What this corpus's calculators worked out, read once for the whole walk (#1028). Before
    // this there was no reader at all: a calculator could commit a derived quantity under the
    // orchestrator's guarantees and nothing in the toolkit could see the file it landed in.
    //
    // Its `problems` are printed here rather than raised, because a malformed computed file is
    // not a reason to refuse to embed a corpus, and `yidam doctor` is where the question is
    // asked as a question.
    let signals = crate::computed::Signals::load(&root);
    for problem in &signals.problems {
        crate::stderr::log_line!("[warn] {problem}");
    }
    // What a `--where` may bound a search by, read from the same two declarations the query
    // check reads (#1029). Loaded once; every node's record consults them.
    let universal = crate::universal::Universal::load(&root);
    // One read of the corpus, where this loop used to be the sixth place with its own copy
    // of read-then-`yidam_core::yaml::from_str` (#925). A malformed file is still skipped with a
    // warning: `Node::malformed` carries the same parser message this printed.
    let read = crate::corpus::Corpus::open(&root);
    let instances = read.nodes();
    // Read before the empty check below, so a repository that holds nothing of its own and
    // installs a corpus still embeds what it installed (#2333).
    let dependencies = dependency_corpora(&root)?;
    if instances.is_empty()
        && sources.is_empty()
        && dependencies.iter().all(|dep| dep.nodes.is_empty())
    {
        // A corpus emptied since the last run still has that run's records, and `index-build`
        // would index every one of them.
        if !opts.dry_run {
            report_pruned(prune_stale(&embeddings_dir, &BTreeSet::new())?);
        }
        println!("No corpus instances found in {}.", corpus_dir.display());
        return Ok(());
    }

    // A dry run composes everything and writes nothing — not the directory either. These
    // corpora are read, not ours to leave an empty `.yidam/embeddings/` behind in.
    if !opts.dry_run {
        std::fs::create_dir_all(&embeddings_dir)?;
    }
    // Only a dry run asks: the corpus id shells out to git, and a plain `embed` has never
    // needed the corpus identity to write a record. A preview is not the place to refuse a
    // missing id — a projection before its producer first writes `corpus.toml` still wants
    // to see its records — so any answer short of an id is the placeholder, as no genesis is.
    let corpus = if opts.dry_run {
        crate::projection::corpus_id(&root)
            .ok()
            .flatten()
            .unwrap_or_else(|| UNKNOWN_CORPUS.to_string())
    } else {
        String::new()
    };
    let mut footprints = Footprints::default();
    // Every record this run leaves standing. Anything else under `.yidam/embeddings/` is the
    // record of a node or source this run did not find, and is removed below (#1625).
    let mut keep: BTreeSet<PathBuf> = BTreeSet::new();

    let declared = Declarations {
        prose_fields: &prose_fields,
        retrievable: &retrievable,
        classes: classes_by_name(read.classes()),
        universal: &universal,
    };
    let mut count = 0;
    let mut skipped = 0usize;
    for node in instances {
        let path = &node.path;
        // `crate::paths::class_of_path` and not a copy of its body: this value is written
        // into every index row and every remote vector, and the query path recomputes the
        // same rule from the file on disk. Two functions were what RFC-0033 §4.5 declined to
        // push a class filter on.
        let class = class_of_path(path);
        let out = node_record_path(&embeddings_dir, &corpus_dir, path, &class);
        if let Some(e) = &node.malformed {
            crate::stderr::log_line!("[warn] skipping {}: {e}", node.rel);
            skipped += 1;
            // The node is still there, only unreadable, so its last record is kept.
            keep.insert(out);
            continue;
        }
        let record = EmbedRecord {
            path: node.rel.clone(),
            signals: signals.for_node(&node.rel),
            ..node_record(&node.inst, &class, &declared, &commit)
        };

        if opts.dry_run {
            footprints.observe(&corpus, &commit, &record);
        } else {
            if let Some(dir) = out.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&out, serde_json::to_string_pretty(&record)?)?;
            keep.insert(out);
        }
        count += 1;
    }

    // ── Dependencies ─────────────────────────────────────────────────────────
    //
    // Written under [`TONPA_RECORDS`], and into `keep`. So the prune below is what removes a
    // dependency's records when it is uninstalled, and all of them when `tonpa.toml` turns
    // `merge_imported_index` off, by the rule that already removes a deleted node's.
    //
    // A dry run counts them and measures none. Its report is the metadata a push would
    // carry, and `index-push` sends this corpus's rows only.
    let mut dependency_counts: Vec<(&str, usize)> = Vec::new();
    for dep in &dependencies {
        let declared = Declarations {
            prose_fields: &dep.prose_fields,
            retrievable: &dep.retrievable,
            classes: classes_by_name(&dep.classes),
            universal: &dep.universal,
        };
        let records_dir = embeddings_dir
            .join(TONPA_RECORDS)
            .join(&dep.name)
            .join("corpus");
        let mut written = 0usize;
        for node in &dep.nodes {
            // The node's path under its corpus directory, which is the one thing a fetched
            // copy and a sibling checkout agree on.
            let under = node.path.strip_prefix(&dep.dir).unwrap_or(&node.path);
            let class = class_of_path(under);
            let out = node_record_path(&records_dir, &dep.dir, &node.path, &class);
            if let Some(e) = &node.malformed {
                crate::stderr::log_line!(
                    "[warn] skipping {}::{}: {e}",
                    dep.name,
                    crate::paths::slash(under)
                );
                skipped += 1;
                keep.insert(out);
                continue;
            }
            let record = EmbedRecord {
                // The spelling `retrieve`'s keyword rows already report a dependency's node
                // under, for a fetched dependency and a live path one alike.
                path: format!(
                    ".yidam/tonpa/{}/corpus/{}",
                    dep.name,
                    crate::paths::slash(under)
                ),
                origin: Some(dep.name.clone()),
                origin_pin: dep.pin.clone(),
                ..node_record(&node.inst, &class, &declared, &commit)
            };
            if !opts.dry_run {
                if let Some(dir) = out.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                std::fs::write(&out, serde_json::to_string_pretty(&record)?)?;
                keep.insert(out);
            }
            written += 1;
        }
        if written > 0 {
            dependency_counts.push((&dep.name, written));
        }
    }

    // ── Catalog ──────────────────────────────────────────────────────────────
    //
    // Written under [`CATALOG_RECORDS`]. With `--no-catalog` nothing is written there, so the
    // prune below removes what an earlier run left: the flag says the catalog is not to be
    // retrievable, and a record left standing would still be indexed.
    let mut source_count = 0usize;
    for path in &sources {
        let text = std::fs::read_to_string(path)?;
        let fm = parse_frontmatter(&text);
        let stem = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let name = fm.name.clone().unwrap_or_else(|| stem.replace('-', " "));
        let source_type = fm.r#type.clone().unwrap_or_default();
        let composed = compose_source_text(
            &name,
            fm.description.as_deref().unwrap_or(""),
            &source_type,
            fm.location.as_deref().unwrap_or(&[]),
            frontmatter_body(&text),
        );
        if composed.trim().is_empty() {
            continue;
        }
        let record = EmbedRecord {
            path: crate::paths::rel_to(&root, path),
            class: if source_type.is_empty() {
                "source".to_string()
            } else {
                source_type
            },
            label: name,
            text: composed,
            commit: commit.clone(),
            kind: KIND_SOURCE.to_string(),
            signals: Default::default(),
            // A catalog entry is not a corpus node and declares no properties.
            properties: Default::default(),
            origin: None,
            origin_pin: None,
        };
        if opts.dry_run {
            footprints.observe(&corpus, &commit, &record);
        } else {
            let out = record_path(&embeddings_dir, CATALOG_RECORDS, path);
            if let Some(dir) = out.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&out, serde_json::to_string_pretty(&record)?)?;
            keep.insert(out);
        }
        source_count += 1;
    }

    if signals.nodes() > 0 {
        println!(
            "  {} node(s) carry computed signal(s): {}",
            signals.nodes(),
            signals.names().join(", ")
        );
    }
    if !dependency_counts.is_empty() {
        let total: usize = dependency_counts.iter().map(|(_, n)| n).sum();
        let names: Vec<String> = dependency_counts
            .iter()
            .map(|(name, n)| format!("{name} ({n})"))
            .collect();
        println!(
            "  {total} node(s) from {} dependenc{}: {}{}",
            dependency_counts.len(),
            if dependency_counts.len() == 1 {
                "y"
            } else {
                "ies"
            },
            names.join(", "),
            if opts.dry_run {
                " — not measured below: a push carries this corpus only"
            } else {
                ""
            }
        );
    }
    if source_count > 0 {
        println!("  {source_count} catalog source(s)");
    } else if !opts.catalog {
        println!("  catalog skipped (--no-catalog)");
    }

    if opts.dry_run {
        footprints.report(&corpus, count, source_count, skipped);
        println!(
            "\nNothing was written. Drop --dry-run to write {}.",
            embeddings_dir.display()
        );
        return Ok(());
    }

    report_pruned(prune_stale(&embeddings_dir, &keep)?);

    if skipped > 0 {
        println!(
            "embedded {count} instance(s) → {} ({skipped} skipped)",
            embeddings_dir.display()
        );
    } else {
        println!(
            "embedded {count} instance(s) → {}",
            embeddings_dir.display()
        );
    }
    Ok(())
}

/// `yidam embed`'s arguments (#1629).
///
/// The flag reads in the negative and the option in the positive; the turn between them was
/// in the binary. It is `EmbedArgs::options` now, so a unit test can hold it.
#[derive(clap::Args, Debug)]
pub struct EmbedArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Do not embed `.yidam/catalog/` — corpus nodes only.
    ///
    /// The catalog is walked by default: in a real derived corpus it was 51.3% of the
    /// indexable text against the corpus's 41.9%, and leaving it out was a scope decision
    /// nobody had made on purpose.
    #[arg(long)]
    no_catalog: bool,
    /// Compose every record, write nothing, and report the metadata footprint a push would
    /// carry — against the 40 KB per-vector and 2 KB filterable ceilings.
    #[arg(long)]
    dry_run: bool,
}

impl EmbedArgs {
    /// What `embed` reads and whether it writes. Reads no corpus.
    pub(crate) fn options(&self) -> EmbedOptions {
        EmbedOptions {
            catalog: !self.no_catalog,
            dry_run: self.dry_run,
        }
    }

    /// Run `yidam embed` as these arguments ask.
    pub fn run(self) -> Result<()> {
        let options = self.options();
        embed(self.root.as_deref(), options)
    }
}

#[cfg(test)]
mod args_tests {
    use super::EmbedArgs;
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: EmbedArgs,
    }

    fn parse(argv: &[&str]) -> EmbedArgs {
        Harness::try_parse_from(std::iter::once("embed").chain(argv.iter().copied()))
            .unwrap()
            .args
    }

    #[test]
    fn no_flag_walks_the_catalog_and_writes() {
        let o = parse(&[]).options();
        assert!(o.catalog && !o.dry_run, "{o:?}");
    }

    #[test]
    fn no_catalog_turns_the_catalog_off_and_nothing_else() {
        let o = parse(&["--no-catalog"]).options();
        assert!(!o.catalog && !o.dry_run, "{o:?}");
    }

    #[test]
    fn dry_run_writes_nothing_and_keeps_the_catalog() {
        let o = parse(&["--dry-run"]).options();
        assert!(o.catalog && o.dry_run, "{o:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::CatalogLocation;

    fn loc(desc: Option<&str>) -> CatalogLocation {
        CatalogLocation {
            members: None,
            commit: None,
            repo: None,
            symbol: None,
            kind: Some("url".into()),
            value: Some("https://example.com/x".into()),
            description: desc.map(str::to_string),
        }
    }

    #[test]
    fn a_source_composes_name_type_description_and_body() {
        let t = compose_source_text(
            "Allen County Canvasses",
            "Certified county canvasses.",
            "dataset",
            &[],
            "The board posts three elections.",
        );
        assert!(t.contains("Allen County Canvasses"));
        assert!(t.contains("A dataset source."));
        assert!(t.contains("Certified county canvasses."));
        assert!(t.contains("The board posts three elections."));
    }

    /// A URL contributes no meaning to a sentence embedding and dilutes the vector it
    /// sits in; the prose beside it is what a reader was told the source holds.
    #[test]
    fn location_descriptions_are_kept_and_urls_are_not() {
        let t = compose_source_text(
            "S",
            "",
            "",
            &[loc(Some("Precinct-level SOVC for 2024.")), loc(None)],
            "",
        );
        assert!(t.contains("Precinct-level SOVC for 2024."));
        assert!(!t.contains("https://"), "{t}");
    }

    #[test]
    fn an_empty_source_composes_to_nothing() {
        assert!(compose_source_text("", "", "", &[], "").trim().is_empty());
    }

    #[test]
    fn the_body_is_everything_under_the_frontmatter() {
        let doc = "---\nname: X\ntype: dataset\n---\n\nThe body.\nTwo lines.\n";
        assert_eq!(frontmatter_body(doc).trim(), "The body.\nTwo lines.");
    }

    #[test]
    fn a_file_with_no_frontmatter_is_all_body() {
        assert_eq!(frontmatter_body("Just prose.\n").trim(), "Just prose.");
    }

    /// `---` inside the body must not be read as the end of a frontmatter that never
    /// opened.
    #[test]
    fn an_unopened_frontmatter_is_not_split() {
        let doc = "Prose first.\n\n---\n\nA horizontal rule.\n";
        assert!(frontmatter_body(doc).starts_with("Prose first."));
    }

    #[test]
    fn the_catalog_is_on_by_default_and_the_flag_turns_it_off() {
        assert!(EmbedOptions::default().catalog);
        assert!(
            !EmbedOptions {
                catalog: false,
                ..Default::default()
            }
            .catalog
        );
    }

    /// A dry run is off by default. The flag is what a measurement over a corpus that is not
    /// ours to write into asks for, and nothing else should get it by accident.
    #[test]
    fn a_dry_run_is_off_by_default() {
        assert!(!EmbedOptions::default().dry_run);
    }

    /// #1958: a nested node is its top directory's class, and its record is still filed under
    /// its own directory, so `gage/x.yml` and `gage/sub/x.yml` do not overwrite each other.
    #[test]
    fn a_nested_node_s_record_is_filed_under_its_directory_not_its_class() {
        let emb = Path::new("/r/.yidam/embeddings");
        let corpus = Path::new("/r/.yidam/corpus");
        let nested = corpus.join("gage/sub/x.yml");
        let flat = corpus.join("gage/x.yml");
        let out = node_record_path(emb, corpus, &nested, &class_of_path(&nested));
        assert_eq!(out, emb.join("gage/sub/x.json"));
        assert_ne!(
            out,
            node_record_path(emb, corpus, &flat, &class_of_path(&flat))
        );
    }

    /// A record this run did not write is removed, and so is the directory it leaves empty:
    /// `index-build` reads every `.json` under the directory, so anything left is a row (#1625).
    #[test]
    fn a_record_this_run_did_not_write_is_removed() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let kept = record_path(dir, "entity", Path::new("corpus/entity/kept.yml"));
        let renamed = record_path(dir, "entity", Path::new("corpus/entity/old-name.yml"));
        let moved = record_path(dir, "thread", Path::new("corpus/thread/moved.yml"));
        let source = record_path(dir, CATALOG_RECORDS, Path::new("catalog/gone.md"));
        let not_a_record = dir.join("entity").join("notes.txt");
        for p in [&kept, &renamed, &moved, &source, &not_a_record] {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "{}").unwrap();
        }

        let keep = BTreeSet::from([kept.clone()]);
        assert_eq!(prune_stale(dir, &keep).unwrap(), 3);
        assert!(kept.is_file());
        assert!(not_a_record.is_file(), "only records are removed");
        assert!(!renamed.exists() && !moved.exists() && !source.exists());
        assert!(
            !dir.join("thread").exists(),
            "an emptied class directory goes"
        );
        assert!(!dir.join(CATALOG_RECORDS).exists());
        assert!(dir.join("entity").is_dir());
    }

    /// Git's own empty directories, such as `refs/tags`, are not ones this emptied.
    #[test]
    fn pruning_leaves_a_nested_git_directory_as_it_is() {
        let tmp = tempfile::tempdir().unwrap();
        let tags = tmp.path().join(".git/refs/tags");
        std::fs::create_dir_all(&tags).unwrap();
        std::fs::write(tmp.path().join(".git/a.json"), "x").unwrap();
        assert_eq!(prune_stale(tmp.path(), &BTreeSet::new()).unwrap(), 0);
        assert!(tags.is_dir());
    }

    #[test]
    fn pruning_a_directory_that_is_not_there_removes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("embeddings");
        assert_eq!(prune_stale(&missing, &BTreeSet::new()).unwrap(), 0);
        assert!(!missing.exists());
    }

    /// Node composition is unchanged — this is a scope change, not a re-embedding of the
    /// corpus, and an altered node text would silently invalidate every existing index.
    ///
    /// Kept after the assembler moved to the SDK (#1031), and asserted through this file's
    /// own callsite rather than against `compose_embed_text` directly: the parity fixtures
    /// pin what the function composes, and what this file has to keep is that it is still
    /// the function being called with all four axes.
    #[test]
    fn node_text_composition_is_unchanged() {
        let inst = crate::parse::parse_instance(
            "label: A label\ndescription: A description.\nlinks:\n  - target: person/matt-huffman.yml\n",
        );
        assert_eq!(
            yidam_core::embed::compose_embed_text(
                &inst,
                &crate::retrievable::fields(
                    &crate::prose::ProseFields::default(),
                    &crate::retrievable::Retrievable::default(),
                    "note",
                    None,
                ),
            ),
            "A label A description. Related: matt huffman."
        );
    }

    // ── ordered_properties (#1186) ────────────────────────────────────────────

    fn parcel_class() -> crate::corpus::Class {
        crate::corpus::Class::parse(
            ".yidam/corpus/parcel.ont.yml",
            "properties:\n  - name: began\n    type: date\n",
        )
    }

    const UNIVERSAL_NUMBER: &str = "properties:\n  - name: scale\n    type: number\n";

    /// The class's own `date`/`number` declaration is carried.
    #[test]
    fn a_class_declared_ordered_property_is_carried() {
        let inst = crate::parse::parse_instance("properties:\n  began: 1893\n");
        let classes = vec![parcel_class()];
        let universal = crate::universal::Universal::empty();
        let out = ordered_properties(&inst, classes.first(), &universal);
        assert_eq!(out.get("began"), Some(&serde_json::json!(1893)));
    }

    /// A property only `universal.yml` declares is carried too, in the same order.
    #[test]
    fn a_universal_only_ordered_property_is_carried() {
        let inst = crate::parse::parse_instance("properties:\n  scale: 24000\n");
        let classes = vec![parcel_class()];
        let universal = crate::universal::Universal::parse(UNIVERSAL_NUMBER);
        let out = ordered_properties(&inst, classes.first(), &universal);
        assert_eq!(out.get("scale"), Some(&serde_json::json!(24000)));
    }

    /// The class's own declaration wins when both name the same key — a `string` from the
    /// class must not be laundered into an ordered field by a `universal.yml` that also
    /// names it.
    #[test]
    fn the_classs_own_declaration_overrides_universal() {
        let class = crate::corpus::Class::parse(
            ".yidam/corpus/parcel.ont.yml",
            "properties:\n  - name: scale\n    type: string\n",
        );
        let inst = crate::parse::parse_instance("properties:\n  scale: \"24000\"\n");
        let classes = vec![class];
        let universal = crate::universal::Universal::parse(UNIVERSAL_NUMBER);
        let out = ordered_properties(&inst, classes.first(), &universal);
        assert!(
            out.is_empty(),
            "`string` is not carried as an ordered field, whatever universal says: {out:?}"
        );
    }

    /// **The decision (#1186): an undefined class still gets `universal.yml`'s
    /// declarations.** `property-type` skips a node of an undefined class entirely, to
    /// leave it to `unknown-class` and avoid reporting it twice — a decision about which
    /// node gets *reported*, not about whether a type applies. This function has no
    /// reporting concern to defer to: it feeds `--where`, and a `date`/`number`
    /// `universal.yml` declares for every class should still be searchable on a node whose
    /// own class this corpus happens not to define. Pinned here because it is the one
    /// caller that can reach the `None` arm of `Universal::declared_type_for`.
    #[test]
    fn an_undefined_class_still_gets_universals_declarations() {
        let inst = crate::parse::parse_instance("properties:\n  scale: 24000\n");
        let universal = crate::universal::Universal::parse(UNIVERSAL_NUMBER);
        let out = ordered_properties(&inst, None, &universal);
        assert_eq!(out.get("scale"), Some(&serde_json::json!(24000)));
    }

    /// A fetched dependency is stamped with its lock entry's digest, and a live path one with
    /// nothing (#2349).
    #[test]
    fn a_fetched_dependency_carries_its_locked_digest_and_a_path_one_none() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        crate::deps::test_lock::lock(root, &["hydro"]);
        let copy = crate::paths::tonpa_dir(root).join("hydro");
        std::fs::create_dir_all(copy.join("corpus")).unwrap();
        std::fs::write(copy.join("manifest.yml"), "domain: hydro\n").unwrap();
        std::fs::create_dir_all(crate::paths::yidam_corpus_dir(&root.join("sib"))).unwrap();
        std::fs::write(
            crate::paths::tonpa_config_path(root),
            "[dependencies.sib]\npath = \"sib\"\n",
        )
        .unwrap();
        let pins: Vec<(String, Option<String>)> = dependency_corpora(root)
            .unwrap()
            .into_iter()
            .map(|d| (d.name, d.pin))
            .collect();
        assert_eq!(
            pins,
            [
                ("hydro".to_string(), Some("00".to_string())),
                ("sib".to_string(), None)
            ]
        );
    }

    /// [`crate::computed::RESERVED`] is a hand-written list and `EmbedRecord` is the struct it
    /// is about. The list is held to the struct by serializing one and reading its keys back,
    /// so a field added there fails here rather than becoming a signal name a corpus may take.
    #[test]
    fn reserved_covers_every_record_field() {
        use crate::computed::RESERVED;
        use serde_json::Value;
        use std::collections::BTreeMap;

        let record = EmbedRecord {
            path: "p".into(),
            class: "c".into(),
            label: "l".into(),
            text: "t".into(),
            commit: "abc".into(),
            kind: "node".into(),
            signals: BTreeMap::from([("travels_as".to_string(), Value::Bool(true))]),
            properties: BTreeMap::from([("began".to_string(), Value::from("1893"))]),
            origin: Some("pkg".into()),
            origin_pin: Some("0123".into()),
        };
        let json = serde_json::to_value(&record).unwrap();
        for key in json.as_object().unwrap().keys() {
            assert!(
                RESERVED.contains(&key.as_str()),
                "`{key}` is a field of an embedding record and is not in RESERVED, so a \
                 corpus may declare a signal that collides with it"
            );
        }
    }
}
