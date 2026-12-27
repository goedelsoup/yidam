//! `yidam catalog audit` — what the catalog holds, and who draws on it.
//!
//! # Two counts, kept apart
//!
//! This report and `lint` both count the corpus files citing a catalog entry, through the
//! same [`linked_paths`](crate::cmd::lint::checks::linked_paths) — a function they were
//! deliberately unified on after each had its own copy. They still disagreed, because the
//! *walk* was left duplicated: `lint` reads instances, and this read every `.md` and `.yml`
//! under the corpus, which admits class definitions and every README.
//!
//! Measured on three derived repositories, the disagreement was 2, 8 and 8 entries out of
//! 76, 21 and 41 — a number, never a verdict. It was also not noise. The files in dispute
//! are of two kinds and only one of them is decoration:
//!
//! ```text
//! education-agency.ont.yml   [verified — [the audit reports …](../catalog/…)]
//! definition/README.md       [verified], against [quietus-2009-greenway](…)
//! corpus/README.md           … [SB 11 of the 135th](../catalog/sb-11-135th-record.md) and
//!                            [HB 290 …], standalone school-choice vehicles that …
//! ```
//!
//! The first two are claims resting on a source. The third names two records to say they are
//! **out** of scope. So neither summing them nor dropping them is right, and the resolution
//! is to keep both, *so the disagreement is visible rather than averaged away.*
//!
//! **Every gate reads [`Counts::nodes`]**, which is what `catalog-uncited` has always meant
//! when it says *"no corpus node draws on this source"*. The wording was precise; the
//! single unlabelled column beside it was not.

use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::Result;

use crate::corpus::Corpus;
use crate::parse::parse_frontmatter;
use crate::paths::{yidam_catalog_dir, yidam_corpus_dir};
use crate::regen::update_file_regen;
use crate::walk::walk_md_files;

/// Who draws on one catalog entry, by repo-relative path.
///
/// The paths, not only the tally. A count answers *is this source used*; an editor placing
/// a source under the node that cites it needs to know **which** node, and the walk that
/// produces the count already knows. Discarding it here only to make a consumer walk the
/// corpus again is how a client ends up re-implementing the resolver — the failure this
/// whole report contract exists to close.
///
/// Each list is distinct files: [`crate::cmd::lint::checks::linked_paths`] returns a set per
/// file, so one file linking to the same entry twice is one citation and always was. The
/// counts are `len()` of these, which is what keeps the two from ever disagreeing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Cited {
    /// Corpus instances that cite this entry, by a link, an edge `source:` or a quotation's
    /// `of:`. **The list every gate's count reads.**
    pub(crate) nodes: Vec<String>,
    /// Other files under `.yidam/corpus/` that link here — class definitions and READMEs.
    ///
    /// Reported beside [`Self::nodes`] and never added to it. A claim resting on a source and
    /// a page linking to one are different things, and only the first is evidence.
    pub(crate) elsewhere: Vec<String>,
}

impl Cited {
    fn counts(&self) -> Counts {
        Counts {
            nodes: self.nodes.len(),
            elsewhere: self.elsewhere.len(),
        }
    }

    fn sorted(mut self) -> Self {
        self.nodes.sort();
        self.elsewhere.sort();
        self
    }
}

/// The two counts, kept exactly as the contract has always emitted them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
struct Counts {
    /// Corpus instances that cite this entry, by a link, an edge `source:` or a quotation's
    /// `of:`. **The number every gate reads.**
    nodes: usize,
    /// Other files under `.yidam/corpus/` that link here — class definitions and READMEs.
    elsewhere: usize,
}

impl Counts {
    fn total(self) -> usize {
        self.nodes + self.elsewhere
    }
}

#[derive(serde::Serialize)]
struct SourceRow {
    entry: String,
    #[serde(rename = "type")]
    kind: String,
    description: String,
    obtained: bool,
    /// Every corpus file linking here, of whatever kind.
    ///
    /// Retained, and retained with exactly its previous meaning and value: this field is the
    /// report contract's, and narrowing what a field means is the same break as removing it.
    /// `nodes` and `elsewhere` decompose it rather than replacing it.
    citations: usize,
    #[serde(flatten)]
    counts: Counts,
    /// The corpus instances linking here, repo-relative and sorted.
    ///
    /// Instances only, and deliberately asymmetric with [`Counts::elsewhere`], which stays a
    /// count. A class definition or a README is not a node, so it has no row in a corpus
    /// view to sit under — listing those paths would be a field with no reader, and the
    /// count already tells you they exist.
    cited_by: Vec<String>,
    /// The entry's declared `used-by`, verbatim. Empty when it declares none — which, once
    /// `yidam migrate used-by` has run, is every entry (RFC-0053 §2.6).
    used_by: Vec<String>,
    /// Always `null`. It compared that list to the citations; with the citations the only
    /// record there is nothing to compare. Kept so a reader of the report keeps parsing.
    drift: Option<crate::cmd::lint::checks::UsedByDrift>,
    /// What the entry says it has obtained, verbatim. Empty when it says nothing.
    ///
    /// The records rather than a count, for the reason [`Cited`] gives about paths: a count
    /// answers *has this been obtained*, and a client placing an artifact under the source
    /// that names it needs the digest, which this walk already has. Discarding it here only
    /// to make a consumer re-parse the entry is how a client ends up re-implementing the
    /// resolver.
    ///
    /// **Nothing here reports whether the bytes exist.** That is a fact about the machine
    /// asking, and this report — like every check in `lint` — reads the working tree and
    /// nothing else. `yidam vault verify` is where a per-machine answer belongs.
    artifacts: Vec<crate::parse::CatalogArtifact>,
}

#[derive(serde::Serialize)]
struct CatalogReport {
    sources: Vec<SourceRow>,
}

/// Every corpus file's links, resolved once and tallied by whether the file is a node.
///
/// One pass over the corpus, links resolved once per file — the shape
/// [`crate::cmd::lint::checks::citations`] already uses. This used to re-read the whole
/// corpus for *every* catalog entry, which on the largest instrumented repository is 76
/// entries against 308 files: twenty-three thousand reads to print one table.
///
/// Keyed by every link target, not only catalog entries. Filtering to the catalog would mean
/// deciding here what a catalog path looks like, and the caller already holds the entries.
pub(crate) fn draws_on(read: &Corpus) -> HashMap<PathBuf, Cited> {
    let root = read.root();
    let corpus = read.dir();
    // Membership is the corpus's own answer (#925) rather than a walk repeated here and a
    // predicate written beside it. The walk below is wider on purpose — a `README.md` in the
    // corpus directory cites the catalog too, and it is not a node.
    let graph = read.edges();
    // Which properties are quotations, whose `of:` cites an entry (#1174), read from the same
    // declarations lint reads them from.
    let universal = crate::universal::Universal::load(root);
    let quotations = crate::cmd::lint::quotations::Declared::new(read.classes(), &universal);

    let mut out: HashMap<PathBuf, Cited> = HashMap::new();
    for entry in walkdir::WalkDir::new(corpus)
        .into_iter()
        .filter_entry(crate::walk::not_git)
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
    {
        let path = entry.path();
        if !path.extension().is_some_and(|x| x == "md" || x == "yml") {
            continue;
        }
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let rel = crate::paths::rel_to(root, path);
        let is_node = graph.holds(path);
        for target in crate::cmd::lint::checks::linked_paths(
            path,
            &rel,
            &text,
            read.catalog_dir(),
            &quotations,
        ) {
            let c = out.entry(target).or_default();
            if is_node {
                c.nodes.push(rel.to_string());
            } else {
                c.elsewhere.push(rel.to_string());
            }
        }
    }
    // Sorted here rather than at each use: the walk order is `walkdir`'s, which is neither
    // stable across platforms nor meaningful, and a report field whose order moves between
    // machines is one no golden can pin.
    out.into_iter().map(|(k, v)| (k, v.sorted())).collect()
}

/// How many obtained artifacts an entry records, and how many of those name bytes.
///
/// **This is the column the template README has specified since it was written** — "integrity
/// status (hash present/absent)" — and it went unemitted for the whole life of the report
/// because there was nothing to hash. It is deliberately the weaker half of that phrase.
///
/// It reports *hash present or absent*, and not integrity. Integrity would mean the bytes are
/// what the digest says, and no report reading only the working tree can know that: the bytes
/// sit in a machine-local cache or a remote store, and neither is a function of `HEAD`.
/// `yidam vault verify` answers the stronger question, per machine, which is the only place
/// that answer means anything.
///
/// `1 of 2` is a real state rather than a rounding: an entry can record two artifacts and give
/// a digest for only one. `catalog-artifact-malformed` reports that as an error; this says how
/// much of the entry it affects.
fn artifact_cell(artifacts: &[crate::parse::CatalogArtifact]) -> String {
    if artifacts.is_empty() {
        return "—".to_string();
    }
    let named = artifacts
        .iter()
        .filter(|a| a.sha256.as_deref().is_some_and(|h| !h.trim().is_empty()))
        .count();
    if named == artifacts.len() {
        named.to_string()
    } else {
        format!("{named} of {}", artifacts.len())
    }
}

/// The legend under the table.
///
/// Generated with the block rather than written once into the README, because a REGEN block
/// that explains itself somewhere else is one a re-vendored repository never receives.
const LEGEND: &str = "\n\n**Nodes** counts corpus instances that cite this entry, by a link, \
     an edge `source:`, a quotation's `of:` or an evidenced list entry's `source` — the number every gate reads, and what `catalog-uncited` means by \
     *no corpus node draws on this source*. **Elsewhere** counts other files under \
     `.yidam/corpus/` that link here: class definitions and README prose. They are kept apart rather than summed, because a claim \
     resting on a source and a page linking to one are different things. **Artifacts** counts what an \
     entry records having obtained, by content address, and how many of those records name \
     bytes — `1 of 2` is an entry that recorded two and gave a digest for one. It says \
     nothing about whether the bytes are present or correct: that is a fact about the machine \
     asking, and `yidam vault verify` is where it is answered.";

pub fn catalog_audit(root: Option<&std::path::Path>, format: crate::report::Format) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let catalog = yidam_catalog_dir(&root);
    let entries = walk_md_files(&catalog);

    // Gathered in the same pass as the markdown rows so the two cannot disagree about
    // what the catalog holds.
    let mut source_rows: Vec<SourceRow> = Vec::new();

    let content = if entries.is_empty() {
        "_No catalog entries yet._".to_string()
    } else {
        let corpus = yidam_corpus_dir(&root);
        let draws = if corpus.exists() {
            draws_on(&Corpus::open(&root))
        } else {
            HashMap::new()
        };

        // The REGEN marker in catalog/README.md promises source type and retrieval status
        // alongside the citation count; both were specified and neither was emitted.
        let mut rows = vec![
            "| Entry | Type | Description | Obtained | Artifacts | Nodes | Elsewhere |".to_string(),
            "|---|---|---|---|---|---|---|".to_string(),
        ];
        for path in &entries {
            let text = std::fs::read_to_string(path).unwrap_or_default();
            let fm = parse_frontmatter(&text);
            let desc = fm.description.unwrap_or_else(|| "—".to_string());
            let kind = fm.r#type.unwrap_or_else(|| "—".to_string());
            // Absent means obtained; only an explicit `false` claims otherwise.
            let obtained = if fm.obtained.unwrap_or(true) {
                "yes"
            } else {
                "not yet"
            };
            let is_obtained = fm.obtained.unwrap_or(true);
            let filename = path.file_name().unwrap_or_default().to_string_lossy();
            // A citation is a link that resolves to this entry, not a sentence containing
            // its slug. `lint` had the same defect in its own copy of this count; both now
            // ask one function. See [`crate::cmd::lint::checks::linked_paths`].
            let cited = draws
                .get(&crate::corpus::normalize(path))
                .cloned()
                .unwrap_or_default();
            let counts = cited.counts();
            let artifacts = fm.artifacts.unwrap_or_default();
            let artifacts_cell = artifact_cell(&artifacts);
            let used_by = fm.used_by.unwrap_or_default();
            source_rows.push(SourceRow {
                entry: filename.to_string(),
                kind: kind.clone(),
                description: desc.clone(),
                obtained: is_obtained,
                citations: counts.total(),
                counts,
                cited_by: cited.nodes,
                used_by,
                drift: None,
                artifacts,
            });
            rows.push(format!(
                "| [{filename}]({filename}) | {kind} | {desc} | {obtained} | \
                 {artifacts_cell} | {} | {} |",
                counts.nodes, counts.elsewhere
            ));
        }
        format!("{}{LEGEND}", rows.join("\n"))
    };

    if format.is_json() {
        return crate::report::emit(
            &root,
            CatalogReport {
                sources: source_rows,
            },
        );
    }

    crate::regen::emit(&content);
    update_file_regen(&catalog.join("README.md"), "yidam catalog-audit", &content)
}

/// `yidam catalog audit`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct CatalogAuditArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl CatalogAuditArgs {
    /// Run `yidam catalog audit` as these arguments ask.
    pub fn run(self) -> Result<()> {
        crate::regen::reading(|| catalog_audit(self.root.as_deref(), self.format.value))
    }
}

#[cfg(test)]
mod args_tests {
    use super::CatalogAuditArgs;
    use clap::Parser;
    use std::path::Path;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: CatalogAuditArgs,
    }

    fn try_parse(argv: &[&str]) -> Result<CatalogAuditArgs, clap::Error> {
        Harness::try_parse_from(std::iter::once("catalog-audit").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn a_bare_audit_reads_here_and_writes_as_text() {
        let a = try_parse(&[]).unwrap();
        assert!(a.root.as_deref().is_none());
        assert!(!a.format.value.is_json());
    }

    #[test]
    fn each_flag_lands_in_its_own_field() {
        let a = try_parse(&["--format", "json", "--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(a.format.value.is_json());
    }

    #[test]
    fn an_audit_takes_no_entry() {
        let e = try_parse(&["usgs-gage"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::UnknownArgument);
    }
}

#[cfg(test)]
mod artifact_cell_tests {
    use super::artifact_cell;
    use crate::parse::CatalogArtifact;

    fn with(digests: &[Option<&str>]) -> Vec<CatalogArtifact> {
        digests
            .iter()
            .map(|d| CatalogArtifact {
                sha256: d.map(str::to_string),
                ..Default::default()
            })
            .collect()
    }

    /// An entry that records nothing is the common case and must read as absence, not zero.
    #[test]
    fn no_records_is_an_em_dash_rather_than_a_count() {
        assert_eq!(artifact_cell(&[]), "—");
    }

    #[test]
    fn every_record_naming_bytes_is_just_the_count() {
        assert_eq!(artifact_cell(&with(&[Some("a")])), "1");
        assert_eq!(artifact_cell(&with(&[Some("a"), Some("b")])), "2");
    }

    /// The state the column exists to make visible: an entry that recorded two artifacts and
    /// gave a digest for one. `catalog-artifact-malformed` reports it as an error; this says
    /// how much of the entry it affects.
    #[test]
    fn a_record_without_a_digest_is_counted_apart() {
        assert_eq!(artifact_cell(&with(&[Some("a"), None])), "1 of 2");
        assert_eq!(artifact_cell(&with(&[None, None])), "0 of 2");
    }

    /// A blank digest is no digest. Whitespace here would otherwise report a record as naming
    /// bytes when it names nothing.
    #[test]
    fn a_blank_digest_does_not_count_as_naming_bytes() {
        assert_eq!(artifact_cell(&with(&[Some("   ")])), "0 of 1");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn corpus(root: &Path) -> PathBuf {
        let c = root.join(".yidam/corpus");
        std::fs::create_dir_all(c.join("concept")).unwrap();
        std::fs::create_dir_all(root.join(".yidam/catalog")).unwrap();
        std::fs::write(root.join(".yidam/catalog/source.md"), "# Source\n").unwrap();
        c
    }

    fn write(root: &Path, rel: &str, body: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }

    fn cited(root: &Path) -> Cited {
        draws_on(&Corpus::open(root))
            .get(&crate::corpus::normalize(
                &root.join(".yidam/catalog/source.md"),
            ))
            .cloned()
            .unwrap_or_default()
    }

    fn counts(root: &Path) -> Counts {
        cited(root).counts()
    }

    #[test]
    fn an_instance_linking_to_an_entry_is_a_node_citation() {
        let tmp = tempfile::tempdir().unwrap();
        corpus(tmp.path());
        write(
            tmp.path(),
            ".yidam/corpus/concept/low-flow.yml",
            "class: concept\ndescription: |\n  Drawn from [it](../../catalog/source.md).\n",
        );
        assert_eq!(
            counts(tmp.path()),
            Counts {
                nodes: 1,
                elsewhere: 0
            }
        );
    }

    /// The defect #346 reports: a README is not a node, and counting it as one made this
    /// report and `lint` disagree about a number they compute with the same function.
    #[test]
    fn a_readme_linking_to_an_entry_is_counted_elsewhere() {
        let tmp = tempfile::tempdir().unwrap();
        corpus(tmp.path());
        write(
            tmp.path(),
            ".yidam/corpus/concept/README.md",
            "Obtained from [it](../../catalog/source.md).\n",
        );
        let c = counts(tmp.path());
        assert_eq!(
            c,
            Counts {
                nodes: 0,
                elsewhere: 1
            }
        );
        assert_eq!(c.total(), 1, "the old field keeps its old value");
    }

    /// A class description carrying `[verified — [source](…)]` is real provenance, and the
    /// narrow reading would have stopped counting it anywhere at all.
    #[test]
    fn a_class_definition_linking_to_an_entry_is_counted_elsewhere() {
        let tmp = tempfile::tempdir().unwrap();
        corpus(tmp.path());
        write(
            tmp.path(),
            ".yidam/corpus/concept.ont.yml",
            "class: concept\ndescription: |\n  Rests on [it](../catalog/source.md).\n",
        );
        assert_eq!(
            counts(tmp.path()),
            Counts {
                nodes: 0,
                elsewhere: 1
            }
        );
    }

    /// The two are reported apart and summed nowhere but in the retained wire field.
    #[test]
    fn the_two_kinds_are_counted_separately_and_sum_to_the_old_number() {
        let tmp = tempfile::tempdir().unwrap();
        corpus(tmp.path());
        write(
            tmp.path(),
            ".yidam/corpus/concept/low-flow.yml",
            "class: concept\ndescription: |\n  Drawn from [it](../../catalog/source.md).\n",
        );
        write(
            tmp.path(),
            ".yidam/corpus/concept/README.md",
            "Indexed from [it](../../catalog/source.md).\n",
        );
        let c = counts(tmp.path());
        assert_eq!(
            c,
            Counts {
                nodes: 1,
                elsewhere: 1
            }
        );
        assert_eq!(c.total(), 2);
    }

    #[test]
    fn an_entry_nothing_links_to_counts_zero_of_each() {
        let tmp = tempfile::tempdir().unwrap();
        corpus(tmp.path());
        write(
            tmp.path(),
            ".yidam/corpus/concept/low-flow.yml",
            "class: concept\ndescription: |\n  Nothing here.\n",
        );
        assert_eq!(counts(tmp.path()), Counts::default());
    }

    /// The count is the list's length, which is the only arrangement in which they cannot
    /// come to disagree — the defect this whole module's header describes, in miniature.
    #[test]
    fn the_citing_instances_are_named_sorted_and_the_count_is_their_number() {
        let tmp = tempfile::tempdir().unwrap();
        corpus(tmp.path());
        for name in ["tailwater", "low-flow"] {
            write(
                tmp.path(),
                &format!(".yidam/corpus/concept/{name}.yml"),
                "class: concept\ndescription: |\n  Drawn from [it](../../catalog/source.md).\n",
            );
        }
        let c = cited(tmp.path());
        assert_eq!(
            c.nodes,
            vec![
                ".yidam/corpus/concept/low-flow.yml",
                ".yidam/corpus/concept/tailwater.yml",
            ],
            "sorted, because walkdir's order is neither stable nor meaningful"
        );
        assert_eq!(c.counts().nodes, c.nodes.len());
    }

    /// A README is not a node, so it has no row to sit under. Counted, never named.
    #[test]
    fn a_non_instance_is_counted_and_not_named() {
        let tmp = tempfile::tempdir().unwrap();
        corpus(tmp.path());
        write(
            tmp.path(),
            ".yidam/corpus/concept/README.md",
            "Indexed from [it](../../catalog/source.md).\n",
        );
        let c = cited(tmp.path());
        assert!(c.nodes.is_empty());
        assert_eq!(c.counts().elsewhere, 1);
        assert_eq!(
            c.elsewhere,
            vec![".yidam/corpus/concept/README.md"],
            "the walk knows which file it was; only the report withholds it"
        );
    }

    /// One file linking twice is one citation, which is what the count meant before.
    #[test]
    fn a_file_linking_twice_is_counted_once() {
        let tmp = tempfile::tempdir().unwrap();
        corpus(tmp.path());
        write(
            tmp.path(),
            ".yidam/corpus/concept/low-flow.yml",
            "class: concept\ndescription: |\n  [a](../../catalog/source.md) and \
             [b](../../catalog/source.md).\n",
        );
        assert_eq!(
            counts(tmp.path()),
            Counts {
                nodes: 1,
                elsewhere: 0
            }
        );
    }
}
