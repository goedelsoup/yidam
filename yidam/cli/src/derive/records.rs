//! JSON span records, read through a declared mapping — RFC-0063 §3.
//!
//! A producer that computes over its corpus writes what it computed to JSON, and each value it
//! quotes carries a node and a span. `[[derive.records]]` says where those values are, by RFC
//! 6901 pointer, and each one is checked as a citation: the node resolves, the span is in its
//! file, and the governing quote sits in one paragraph that carries a standing.
//!
//! # The file text, not the prose
//!
//! An artifact's span is matched against a node's prose strings ([`super::prose_fields`]). A
//! record's is matched against the node's **file text**, and its paragraph is a blank-line block
//! of that text, because a record quotes typed properties and YAML's own line folding, which no
//! parsed string holds (RFC-0063 §3.2).
//!
//! # What a record does not get
//!
//! A record has no `claim` and no `reach`, so no reach, refusal or answer check applies, and
//! `derive-no-reach` is never reported for one.
//!
//! # A record held to its packages
//!
//! A mapping that gives `package` reads no span at all (RFC-0079, the amendment on the landed
//! record). Each record names the [`Package`]s it rests on: a corpus, its pin, and the files
//! read from it, each with its SHA-256. The check asks whether those are still the files and
//! the pins, and reports `derive-record-stale` for each one that moved. It evaluates nothing,
//! so it says the inputs are the ones the record names and not that the record is what they
//! yield.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    finding, CitedSpan, Derivation, Finding, CROSSES_PARAGRAPH, RECORD_STALE, RECORD_UNMATCHED,
    SPAN_DRIFT, TAG_DRIFT, UNRESOLVED,
};
use crate::citation::local::key_of;
use crate::citation::truncate;
use crate::claims::{bare_standing, parse_tag, standing_rank};
use crate::config::DeriveRecords;
use crate::severity::Severity;

/// How many records the mappings matched, and their derivations: one per record, one per
/// pointer that matched nothing in a file, and one per mapping that could not be read at all.
///
/// A mapping is refused, as a `derive-record-unmatched` finding against `.yidam/config.toml`,
/// when it declares both `export` and `paths` or neither, no `records`, a pointer it cannot
/// read, globs that match no JSON file, an export whose dependency is not installed at its
/// declared `rev`, or `package` beside a key that reads a span. Emitted rather than propagated,
/// so a `--format json` consumer still reads a report that names why.
pub(crate) fn check_records(root: &Path, mappings: &[DeriveRecords]) -> (usize, Vec<Derivation>) {
    let mut out = Vec::new();
    let mut matched = 0;
    let mut ground = Ground::new(root);
    for (i, mapping) in mappings.iter().enumerate() {
        let n = i + 1;
        if let Err(e) = check_mapping(&mut ground, mapping, &mut matched, &mut out) {
            out.push(unmatched(
                CONFIG,
                None,
                format!("[[derive.records]] #{n}: {e:#}"),
            ));
        }
    }
    (matched, out)
}

/// Where a mapping that cannot be read is reported: the file that declares it.
const CONFIG: &str = ".yidam/config.toml";

/// What a mapping holds each record to.
enum Held {
    /// A node and a span in the corpus at `corpus` (RFC-0063 §3).
    Span { corpus: PathBuf, parts: Parts },
    /// The packages the record names, found by this pointer (RFC-0079, the amendment).
    Packages(Relative),
}

/// One mapping's records, pushed onto `out`. An `Err` is the mapping's own refusal; anything a
/// file or record does wrong is a finding in `out` instead.
fn check_mapping(
    ground: &mut Ground,
    mapping: &DeriveRecords,
    matched: &mut usize,
    out: &mut Vec<Derivation>,
) -> Result<()> {
    let root = ground.root.clone();
    let root = root.as_path();
    let package = mapping
        .package
        .as_deref()
        .map(Relative::parse)
        .transpose()?;
    let parts = Parts::of(mapping)?;
    if mapping.records.is_empty() {
        bail!("declares no `records` pointers, so it reads nothing");
    }
    for pointer in &mapping.records {
        if !pointer.is_empty() && !pointer.starts_with('/') {
            bail!("`{pointer}` is not a JSON pointer: it does not open with `/`");
        }
    }
    let own = |globs: &[String]| {
        let files = super::files_under(root, globs, &[".json"]);
        if files.is_empty() {
            bail!(
                "`paths` {} match no .json file, so no record is read",
                globs.join(", ")
            );
        }
        Ok(files)
    };
    let (files, held) = match (package, &mapping.export, &mapping.paths) {
        (Some(package), _, _) => {
            let spans: Vec<&str> = [
                ("export", mapping.export.is_some()),
                ("node", mapping.node.is_some()),
                ("span", mapping.span.is_some()),
                ("governing", mapping.governing.is_some()),
                ("tier", mapping.tier.is_some()),
            ]
            .into_iter()
            .filter_map(|(key, given)| given.then_some(key))
            .collect();
            if !spans.is_empty() {
                bail!(
                    "gives `package` beside `{}` — a record held to its packages quotes no \
                     span; give `paths`, `records` and `package` and nothing else",
                    spans.join("`, `")
                );
            }
            let Some(globs) = &mapping.paths else {
                bail!(
                    "gives `package` and no `paths` — a record held to its packages is one of \
                     this repository's own JSON files"
                );
            };
            (own(globs)?, Held::Packages(package))
        }
        (None, Some(name), None) => {
            let (file, corpus) = installed_export(root, name)?;
            (vec![file], Held::Span { corpus, parts })
        }
        (None, None, Some(globs)) => {
            let corpus = root.join(".yidam/corpus");
            (own(globs)?, Held::Span { corpus, parts })
        }
        _ => bail!(
            "declares {} — give `export` for a dependency's export, or `paths` for this \
             repository's own JSON files",
            if mapping.export.is_some() {
                "both `export` and `paths`"
            } else {
                "neither `export` nor `paths`"
            }
        ),
    };
    for rel in files {
        let text = match std::fs::read_to_string(root.join(&rel)) {
            Ok(t) => t,
            Err(e) => {
                out.push(unmatched(
                    &rel,
                    None,
                    format!("cannot be read ({e}), so no record in it can be"),
                ));
                continue;
            }
        };
        let json: Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                out.push(unmatched(
                    &rel,
                    None,
                    format!("is not JSON ({e}), so no record in it can be read"),
                ));
                continue;
            }
        };
        check_document(ground, &rel, &json, &mapping.records, &held, matched, out)?;
    }
    Ok(())
}

/// Every record `records` names in one parsed file, pushed onto `out`.
fn check_document(
    ground: &mut Ground,
    rel: &str,
    doc: &Value,
    records: &[String],
    held: &Held,
    matched: &mut usize,
    out: &mut Vec<Derivation>,
) -> Result<()> {
    for pointer in records {
        let matches = matching(doc, pointer)?;
        if matches.is_empty() {
            out.push(unmatched(
                rel,
                Some(pointer),
                format!(
                    "pointer {pointer} matches nothing in this file — a key the \
                     producer renamed or dropped; re-pin and update the pointer together"
                ),
            ));
        }
        *matched += matches.len();
        for m in matches {
            out.push(match held {
                Held::Span { corpus, parts } => check_record(rel, corpus, &m, parts),
                Held::Packages(pointer) => check_packages(ground, rel, &m, pointer),
            });
        }
    }
    Ok(())
}

/// The export file `export = "<name>"` reads, relative to `root`, and the corpus it cites —
/// both only when the dependency is installed at its declared `rev`.
fn installed_export(root: &Path, name: &str) -> Result<(String, PathBuf)> {
    let config = crate::deps::load_config(&crate::paths::tonpa_config_path(root))?;
    let Some(dep) = config.dependencies.get(name) else {
        bail!("no dependency named '{name}' in .yidam/tonpa.toml");
    };
    let (Some((_, rev)), Some(export)) = (dep.pinned_path(), dep.export.as_deref()) else {
        bail!(
            "'{name}' declares no export at a pin\n  `export = \"{name}\"` reads a pinned path \
             dependency's export; add one with `yidam tonpa add <path>@<commit> --export \
             <file>`"
        );
    };
    let lock = crate::deps::load_lock(&crate::paths::tonpa_lock_path(root))?;
    let locked = lock.packages.iter().find(|p| p.name == name);
    let tonpa = crate::paths::tonpa_dir(root);
    let installed = match locked {
        Some(p) if p.rev.as_deref() == Some(rev) && p.export.as_deref() == Some(export) => {
            p.export_sha256.is_some() && crate::deps::verify_installed(name, &tonpa, p)?
        }
        _ => false,
    };
    let file = crate::deps::export_file(name, &tonpa, export);
    let (true, Some(file)) = (installed, file) else {
        bail!(
            "'{name}' is not installed at its declared rev {rev} with its export {export}\n  \
             run `yidam tonpa install`"
        );
    };
    let rel = crate::paths::slash(
        &file
            .strip_prefix(root)
            .map_or_else(|_| file.clone(), Path::to_path_buf),
    );
    Ok((rel, tonpa.join(name).join("corpus")))
}

// ── pointers ──────────────────────────────────────────────────────────────────

/// A relative JSON pointer: up `levels` from a record, then down `path`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Relative {
    levels: usize,
    path: Vec<String>,
    written: String,
}

impl Relative {
    fn parse(written: &str) -> Result<Self> {
        let digits = written.bytes().take_while(u8::is_ascii_digit).count();
        let (n, rest) = written.split_at(digits);
        let Ok(levels) = n.parse::<usize>() else {
            bail!("`{written}` is not a relative JSON pointer: it opens with no level count");
        };
        if !(rest.is_empty() || rest.starts_with('/')) {
            bail!("`{written}` is not a relative JSON pointer: `{rest}` follows the level count");
        }
        Ok(Self {
            levels,
            path: segments(rest),
            written: written.to_string(),
        })
    }

    /// The value this pointer names from the record at the end of `chain`.
    fn resolve<'a>(&self, chain: &[&'a Value]) -> Option<&'a Value> {
        let at = chain.len().checked_sub(self.levels + 1)?;
        self.path.iter().try_fold(chain[at], |v, seg| child(v, seg))
    }
}

/// The four relative pointers a mapping declares, defaulted.
struct Parts {
    node: Relative,
    span: Relative,
    governing: Option<Relative>,
    tier: Option<Relative>,
}

impl Parts {
    fn of(m: &DeriveRecords) -> Result<Self> {
        let read = |p: Option<&str>| p.map(Relative::parse).transpose();
        Ok(Self {
            node: Relative::parse(m.node.as_deref().unwrap_or("0/node"))?,
            span: Relative::parse(m.span.as_deref().unwrap_or("0/span"))?,
            governing: read(m.governing.as_deref())?,
            tier: read(m.tier.as_deref())?,
        })
    }
}

/// RFC 6901 reference tokens, unescaped: `~1` is `/` and `~0` is `~`.
fn segments(pointer: &str) -> Vec<String> {
    pointer
        .split('/')
        .skip(1)
        .map(|s| s.replace("~1", "/").replace("~0", "~"))
        .collect()
}

fn escape(seg: &str) -> String {
    seg.replace('~', "~0").replace('/', "~1")
}

fn child<'a>(v: &'a Value, seg: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(seg),
        Value::Array(a) => seg.parse::<usize>().ok().and_then(|i| a.get(i)),
        _ => None,
    }
}

/// One value a pointer matched: the pointer with its wildcards filled, and every value from
/// the document root down to it.
struct Match<'a> {
    pointer: String,
    chain: Vec<&'a Value>,
}

/// Every value `pointer` names in `doc`, a `*` segment standing for every member.
fn matching<'a>(doc: &'a Value, pointer: &str) -> Result<Vec<Match<'a>>> {
    if !pointer.is_empty() && !pointer.starts_with('/') {
        bail!("`{pointer}` is not a JSON pointer: it does not open with `/`");
    }
    let mut found = vec![Match {
        pointer: String::new(),
        chain: vec![doc],
    }];
    for seg in segments(pointer) {
        let mut next = Vec::new();
        for m in found {
            let Some(v) = m.chain.last().copied() else {
                continue;
            };
            let members: Vec<(String, &Value)> = match (seg.as_str(), v) {
                ("*", Value::Object(o)) => o.iter().map(|(k, c)| (k.clone(), c)).collect(),
                ("*", Value::Array(a)) => a
                    .iter()
                    .enumerate()
                    .map(|(i, c)| (i.to_string(), c))
                    .collect(),
                _ => child(v, &seg)
                    .map(|c| (seg.clone(), c))
                    .into_iter()
                    .collect(),
            };
            for (key, c) in members {
                let mut chain = m.chain.clone();
                chain.push(c);
                next.push(Match {
                    pointer: format!("{}/{}", m.pointer, escape(&key)),
                    chain,
                });
            }
        }
        found = next;
    }
    Ok(found)
}

// ── one record ────────────────────────────────────────────────────────────────

fn unmatched(rel: &str, record: Option<&str>, message: String) -> Derivation {
    Derivation {
        path: rel.to_string(),
        record: record.map(str::to_string),
        claim: None,
        reach: None,
        tier: None,
        spans: Vec::new(),
        findings: vec![finding(RECORD_UNMATCHED, Severity::Error, None, message)],
    }
}

/// The byte ranges of `text`'s blank-line paragraphs: runs of lines with no blank line inside.
fn paragraphs(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let blank = line.trim().is_empty();
        match (blank, start) {
            (true, Some(s)) => {
                out.push((s, at));
                start = None;
            }
            (false, None) => start = Some(at),
            _ => {}
        }
        at += line.len();
    }
    if let Some(s) = start {
        out.push((s, text.len()));
    }
    out
}

/// The paragraph one occurrence of `quote` sits wholly inside, if any does.
fn paragraph_holding<'t>(text: &'t str, quote: &str) -> Option<&'t str> {
    let paras = paragraphs(text);
    text.match_indices(quote).find_map(|(i, _)| {
        paras
            .iter()
            .find(|(s, e)| *s <= i && i + quote.len() <= *e)
            .map(|(s, e)| &text[*s..*e])
    })
}

/// Every standing a paragraph carries, bare: each bracketed tag, and each `tag:` value.
fn standings_in(paragraph: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    let mut rest = paragraph;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let Some(close) = after.find([']', '[']) else {
            break;
        };
        if after.as_bytes()[close] == b']' {
            if let Some(tag) = parse_tag(&after[..close]) {
                out.extend(bare_standing(tag.standing));
            }
        }
        rest = &after[close..];
    }
    for line in paragraph.lines() {
        let line = line.trim().trim_start_matches("- ").trim_start();
        if let Some(value) = line.strip_prefix("tag:") {
            let value = value.trim().trim_matches(|c| c == '"' || c == '\'');
            if !value.starts_with('[') {
                if let Some(tag) = parse_tag(value) {
                    out.extend(bare_standing(tag.standing));
                }
            }
        }
    }
    out
}

/// A node key that stays inside the corpus directory.
fn node_file(corpus: &Path, key: &str) -> Option<PathBuf> {
    let rel = Path::new(key);
    let inside = !key.is_empty() && rel.components().all(|c| matches!(c, Component::Normal(_)));
    inside.then(|| corpus.join(format!("{key}.yml")))
}

fn check_record(rel: &str, corpus: &Path, m: &Match, parts: &Parts) -> Derivation {
    let at = &m.pointer;
    let string = |p: &Relative| p.resolve(&m.chain).and_then(Value::as_str);
    let (Some(node), Some(span)) = (string(&parts.node), string(&parts.span)) else {
        let missing = if string(&parts.node).is_none() {
            &parts.node.written
        } else {
            &parts.span.written
        };
        return unmatched(
            rel,
            Some(at),
            format!("names no string at {missing} — a record that names nothing cites nothing"),
        );
    };
    let governing = match &parts.governing {
        None => span,
        Some(p) => match string(p) {
            Some(g) => g,
            None => {
                return unmatched(
                    rel,
                    Some(at),
                    format!("names no governing quote at {}", p.written),
                );
            }
        },
    };
    // A declared tier that this record leaves out is not compared; one that is there must read.
    let declared = match parts.tier.as_ref().and_then(|p| p.resolve(&m.chain)) {
        None | Some(Value::Null) => None,
        Some(v) => match v
            .as_str()
            .and_then(parse_tag)
            .and_then(|t| bare_standing(t.standing))
        {
            Some(t) => Some(t),
            None => {
                let written = parts.tier.as_ref().map_or("", |p| p.written.as_str());
                return unmatched(
                    rel,
                    Some(at),
                    format!("holds {v} at {written}, which names no standing"),
                );
            }
        },
    };

    let key = key_of(node);
    let mut out = Derivation {
        path: rel.to_string(),
        record: Some(at.clone()),
        claim: None,
        reach: None,
        tier: None,
        spans: Vec::new(),
        findings: Vec::new(),
    };
    let mut entry = CitedSpan {
        node: Some(key.clone()),
        span: Some(span.to_string()),
        standing: None,
    };
    let Some(text) = node_file(corpus, &key).and_then(|f| std::fs::read_to_string(f).ok()) else {
        out.findings.push(finding(
            UNRESOLVED,
            Severity::Error,
            Some(&key),
            format!("names `{key}`, and the cited corpus holds no such node"),
        ));
        out.spans.push(entry);
        return out;
    };
    let drift = |what: &str, quote: &str| {
        finding(
            SPAN_DRIFT,
            Severity::Error,
            Some(&key),
            format!(
                "quotes {what} that is not in `{key}`'s file — the node was edited after the \
                 export was computed. Quote: {}",
                truncate(quote)
            ),
        )
    };
    if span.trim().is_empty() || !text.contains(span) {
        out.findings.push(drift("a span", span));
    }
    if governing.trim().is_empty() || !text.contains(governing) {
        if governing != span {
            out.findings.push(drift("a governing quote", governing));
        }
        out.spans.push(entry);
        return out;
    }
    let Some(paragraph) = paragraph_holding(&text, governing) else {
        out.findings.push(finding(
            CROSSES_PARAGRAPH,
            Severity::Error,
            Some(&key),
            format!(
                "quotes `{key}` across a blank line, so no one paragraph governs it. Quote: {}",
                truncate(governing)
            ),
        ));
        out.spans.push(entry);
        return out;
    };
    let carried = standings_in(paragraph);
    let standing = carried
        .iter()
        .copied()
        .min_by_key(|s| standing_rank(s))
        .unwrap_or("open");
    if carried.is_empty() {
        out.findings.push(finding(
            TAG_DRIFT,
            Severity::Error,
            Some(&key),
            format!(
                "rests on a paragraph of `{key}` that carries no standing tag, so nothing \
                 licenses more than [open]. Quote: {}",
                truncate(governing)
            ),
        ));
    }
    if let Some(declared) = declared {
        if !carried.contains(&declared) {
            out.findings.push(finding(
                TAG_DRIFT,
                Severity::Error,
                Some(&key),
                format!(
                    "declares [{declared}], and the paragraph of `{key}` it rests on carries {} \
                     — the node's standing changed after the export was computed. Quote: {}",
                    if carried.is_empty() {
                        "none".to_string()
                    } else {
                        carried
                            .iter()
                            .map(|s| format!("[{s}]"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    },
                    truncate(governing)
                ),
            ));
        }
    }
    entry.standing = Some(standing);
    out.spans.push(entry);
    out.tier = Some(standing);
    out
}

// ── a record held to its packages ─────────────────────────────────────────────

/// What a landed record rests on in one corpus: its pin, and the files read from it (RFC-0079,
/// the amendment, decision 3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Package {
    /// `.` for this repository, or a dependency's name.
    pub corpus: String,
    /// `local` for this repository. For a dependency, [`LockedPackage::pin`].
    ///
    /// [`LockedPackage::pin`]: crate::deps::LockedPackage::pin
    pub pin: String,
    /// [`subject_digest`], given when this repository's own corpus was read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
    /// Each file read, from the corpus's own root.
    #[serde(default)]
    pub files: Vec<PackageFile>,
}

/// One file a [`Package`] names, and the SHA-256 of the bytes that were read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PackageFile {
    pub path: String,
    pub sha256: String,
}

/// The content digest of this repository's own corpus: [`crate::deps::tree_digest`], which a
/// pinned path dependency is locked by, over every file under `.yidam/corpus`.
///
/// A file or directory whose name opens with a dot is left out. Git ignores a `.DS_Store` on
/// the machine that wrote it and never shows it to another, so counting one would make a
/// record stale on every machine but the one that landed it.
pub(crate) fn subject_digest(root: &Path) -> Result<String> {
    let mut entries = crate::deps::committed_entries(&crate::paths::yidam_corpus_dir(root))?;
    entries.retain(|(path, _)| !path.split('/').any(|part| part.starts_with('.')));
    Ok(crate::deps::tree_digest(&entries))
}

/// Hold one JSON document to its packages, as a `package` mapping would once it is on disk.
///
/// `intersect run --land` reads a record back through this before it commits one (RFC-0079,
/// the landed record), so the check a landing passes is the check `derive check` runs. `rel`
/// is the path the findings name.
pub(crate) fn check_packaged(
    root: &Path,
    rel: &str,
    doc: &Value,
    records: &str,
    package: &str,
) -> Result<Vec<Derivation>> {
    let held = Held::Packages(Relative::parse(package)?);
    let (mut matched, mut out) = (0, Vec::new());
    check_document(
        &mut Ground::new(root),
        rel,
        doc,
        &[records.to_string()],
        &held,
        &mut matched,
        &mut out,
    )?;
    Ok(out)
}

/// The files and pins a package is held to, read once for a whole `derive check`.
///
/// A record has one row per norm and every row names the same corpora, so the corpus digest,
/// the dependency set and each dependency's verification are each asked for many times and
/// computed once. A read that fails is kept as its message, and every package that needed it
/// reports it.
struct Ground {
    root: PathBuf,
    digest: Option<Result<String, String>>,
    tonpa: Option<Result<(crate::deps::TonpaConfig, crate::deps::LockFile), String>>,
    installed: BTreeMap<String, Result<bool, String>>,
}

/// How a dependency a package names stands in this repository.
enum Seat {
    /// Declared with a path and no `rev`: read in place, so it has no pin.
    Live,
    /// Neither declared in `tonpa.toml` nor named in `tonpa.lock`.
    Gone,
    /// Declared, and `tonpa.lock` has no entry for it.
    Unlocked,
    Locked(Box<crate::deps::LockedPackage>),
}

impl Ground {
    fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            digest: None,
            tonpa: None,
            installed: BTreeMap::new(),
        }
    }

    fn digest(&mut self) -> Result<String, String> {
        let root = &self.root;
        self.digest
            .get_or_insert_with(|| subject_digest(root).map_err(|e| format!("{e:#}")))
            .clone()
    }

    fn seat(&mut self, name: &str) -> Result<Seat, String> {
        let root = &self.root;
        let (config, lock) = self
            .tonpa
            .get_or_insert_with(|| {
                let config = crate::deps::load_config(&crate::paths::tonpa_config_path(root));
                let lock = crate::deps::load_lock(&crate::paths::tonpa_lock_path(root));
                match (config, lock) {
                    (Ok(config), Ok(lock)) => Ok((config, lock)),
                    (Err(e), _) | (_, Err(e)) => Err(format!("{e:#}")),
                }
            })
            .as_ref()
            .map_err(Clone::clone)?;
        let declared = config.dependencies.get(name);
        if declared.is_some_and(crate::deps::Dependency::is_live_path) {
            return Ok(Seat::Live);
        }
        Ok(match lock.packages.iter().find(|p| p.name == name) {
            Some(locked) => Seat::Locked(Box::new(locked.clone())),
            None if declared.is_some() => Seat::Unlocked,
            None => Seat::Gone,
        })
    }

    fn installed(
        &mut self,
        name: &str,
        locked: &crate::deps::LockedPackage,
    ) -> Result<bool, String> {
        let tonpa = crate::paths::tonpa_dir(&self.root);
        self.installed
            .entry(name.to_string())
            .or_insert_with(|| {
                crate::deps::verify_installed(name, &tonpa, locked).map_err(|e| format!("{e:#}"))
            })
            .clone()
    }

    /// One package's findings: `derive-record-stale` for each thing that moved, and
    /// `derive-record-unmatched` for a package that cannot be held to anything.
    fn hold(&mut self, package: &Package, out: &mut Vec<Finding>) {
        if package.corpus == "." {
            self.hold_host(package, out);
        } else {
            self.hold_dependency(package, out);
        }
    }

    fn hold_host(&mut self, package: &Package, out: &mut Vec<Finding>) {
        if package.pin != "local" {
            out.push(not_held(format!(
                "names this repository at pin `{}`, and this repository is read at `local`",
                package.pin
            )));
            return;
        }
        if let Some(then) = &package.digest {
            match self.digest() {
                Ok(now) if now == *then => {}
                Ok(now) => out.push(stale(format!(
                    "rests on this repository's corpus at digest {}, and .yidam/corpus is now \
                     at {} — a node or a schema changed after the record was landed; land it \
                     again",
                    short(then),
                    short(&now)
                ))),
                Err(e) => out.push(not_held(format!(
                    "rests on this repository's corpus, which cannot be read: {e}"
                ))),
            }
        }
        for file in &package.files {
            if !inside(&file.path) {
                out.push(not_held(format!(
                    "names `{}`, which is not a path inside this repository",
                    file.path
                )));
                continue;
            }
            hold_file(&self.root.join(&file.path), file, "this repository", out);
        }
    }

    fn hold_dependency(&mut self, package: &Package, out: &mut Vec<Finding>) {
        let name = package.corpus.as_str();
        if !inside(name) || name.contains('/') {
            out.push(not_held(format!(
                "names a package for `{name}`, which is not `.` and not a dependency name"
            )));
            return;
        }
        let locked = match self.seat(name) {
            Ok(Seat::Locked(locked)) => locked,
            Ok(Seat::Live) => {
                out.push(stale(format!(
                    "rests on `{name}` at pin {}, and `{name}` is now a live path dependency, \
                     which has no pin; pin it and land the record again",
                    short(&package.pin)
                )));
                return;
            }
            Ok(Seat::Gone) => {
                out.push(stale(format!(
                    "rests on `{name}`, which is no longer a dependency of this repository; \
                     land the record again"
                )));
                return;
            }
            Ok(Seat::Unlocked) => {
                out.push(not_held(format!(
                    "rests on `{name}`, which is not installed: tonpa.lock has no entry for \
                     it; run `yidam tonpa install`"
                )));
                return;
            }
            Err(e) => {
                out.push(not_held(format!(
                    "rests on `{name}`, and the dependency set cannot be read: {e}"
                )));
                return;
            }
        };
        match self.installed(name, &locked) {
            Ok(true) => {}
            Ok(false) => {
                out.push(not_held(format!(
                    "rests on `{name}`, and the copy under .yidam/tonpa/ is not the one \
                     tonpa.lock pins; run `yidam tonpa install`"
                )));
                return;
            }
            Err(e) => {
                out.push(not_held(format!(
                    "rests on `{name}`, whose installed copy cannot be read: {e}"
                )));
                return;
            }
        }
        if locked.pin() != package.pin {
            out.push(stale(format!(
                "rests on `{name}` at pin {}, and tonpa.lock now pins it at {} — the pin moved \
                 after the record was landed; land it again",
                short(&package.pin),
                short(locked.pin())
            )));
        }
        let copy = crate::paths::tonpa_dir(&self.root).join(name);
        for file in &package.files {
            // A dependency's path is written from its own root, where `corpus/` and `roles/`
            // sit under `.yidam/`. The installed copy holds them directly.
            let Some(rest) = file.path.strip_prefix(".yidam/").filter(|r| inside(r)) else {
                out.push(not_held(format!(
                    "names `{}` in `{name}`, which is not a path under that corpus's .yidam/",
                    file.path
                )));
                continue;
            };
            hold_file(&copy.join(rest), file, &format!("`{name}`"), out);
        }
    }
}

/// A relative path that stays where it is joined: no root, no `..`, and not empty.
fn inside(path: &str) -> bool {
    !path.is_empty()
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

/// The first twelve characters of a pin or a digest, which is enough to tell two apart.
fn short(hash: &str) -> &str {
    hash.get(..12).unwrap_or(hash)
}

fn stale(message: String) -> Finding {
    finding(RECORD_STALE, Severity::Error, None, message)
}

fn not_held(message: String) -> Finding {
    finding(RECORD_UNMATCHED, Severity::Error, None, message)
}

/// `file` as it is at `at` now: a finding when it is gone, or when its bytes are not the ones
/// the record hashed.
fn hold_file(at: &Path, file: &PackageFile, of: &str, out: &mut Vec<Finding>) {
    match std::fs::read(at) {
        Ok(bytes) if crate::deps::sha256_hex(&bytes) == file.sha256 => {}
        Ok(_) => out.push(stale(format!(
            "rests on `{}` of {of}, which changed after the record was landed; land it again",
            file.path
        ))),
        Err(_) => out.push(stale(format!(
            "rests on `{}` of {of}, which is no longer there; land the record again",
            file.path
        ))),
    }
}

/// One record held to the packages `pointer` finds from it.
fn check_packages(ground: &mut Ground, rel: &str, m: &Match, pointer: &Relative) -> Derivation {
    let at = &m.pointer;
    let listed: Vec<&Value> = match pointer.resolve(&m.chain) {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(members)) => members.iter().collect(),
        Some(one) => vec![one],
    };
    if listed.is_empty() {
        return unmatched(
            rel,
            Some(at),
            format!(
                "names no package at {} — a record that rests on nothing is held to nothing",
                pointer.written
            ),
        );
    }
    let mut findings = Vec::new();
    for value in listed {
        match Package::deserialize(value) {
            Ok(package) => ground.hold(&package, &mut findings),
            Err(e) => findings.push(not_held(format!(
                "holds a value at {} that is not a package ({e})",
                pointer.written
            ))),
        }
    }
    Derivation {
        path: rel.to_string(),
        record: Some(at.clone()),
        claim: None,
        reach: None,
        tier: None,
        spans: Vec::new(),
        findings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NODE: &str = "class: model\nlabel: Signal timing\n\
                        description: >\n  Cycle length is 90 s at\n  the arterial [verified].\n\n\
                        notes: The offset is a guess [inference].\n\
                        cycle_s: 90\n\nunit: seconds\n";

    fn corpus() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("model")).unwrap();
        std::fs::write(d.path().join("model/timing.yml"), NODE).unwrap();
        d
    }

    fn mapping(records: &[&str]) -> DeriveRecords {
        DeriveRecords {
            records: records.iter().map(|s| (*s).to_string()).collect(),
            ..DeriveRecords::default()
        }
    }

    fn run(doc: &Value, m: &DeriveRecords) -> Vec<Derivation> {
        let c = corpus();
        let parts = Parts::of(m).unwrap();
        let mut out = Vec::new();
        for p in &m.records {
            let found = matching(doc, p).unwrap();
            if found.is_empty() {
                out.push(unmatched("pack.json", Some(p), "none".into()));
            }
            for f in found {
                out.push(check_record("pack.json", c.path(), &f, &parts));
            }
        }
        out
    }

    fn ids(d: &Derivation) -> Vec<&str> {
        d.findings.iter().map(|f| f.check).collect()
    }

    #[test]
    fn a_wildcard_fills_the_pointer_and_escapes_its_keys() {
        let doc = serde_json::json!({"m": [{"a/b": {"x": 1}}, {"a/b": {"x": 2}}]});
        let found = matching(&doc, "/m/*/a~1b").unwrap();
        let pointers: Vec<_> = found.iter().map(|m| m.pointer.as_str()).collect();
        assert_eq!(pointers, ["/m/0/a~1b", "/m/1/a~1b"]);
        assert_eq!(found[1].chain.len(), 4);
    }

    #[test]
    fn a_relative_pointer_climbs_then_descends() {
        let doc = serde_json::json!({"p": {"tier": "verified", "src": {"node": "n"}}});
        let m = &matching(&doc, "/p/src").unwrap()[0];
        let up = Relative::parse("1/tier").unwrap();
        assert_eq!(up.resolve(&m.chain), Some(&Value::from("verified")));
        assert_eq!(Relative::parse("9/tier").unwrap().resolve(&m.chain), None);
        assert!(Relative::parse("node").is_err());
        assert!(Relative::parse("0node").is_err());
    }

    #[test]
    fn a_record_quoting_a_typed_property_holds_at_its_paragraph() {
        let doc = serde_json::json!({"r": [{"node": "model/timing", "span": "cycle_s: 90",
                                           "tier_span": "The offset is a guess"}]});
        let mut m = mapping(&["/r/*"]);
        m.governing = Some("0/tier_span".into());
        let d = &run(&doc, &m)[0];
        assert_eq!(ids(d), Vec::<&str>::new());
        assert_eq!(d.tier, Some("inference"));
        assert_eq!(d.record.as_deref(), Some("/r/0"));
    }

    #[test]
    fn a_folded_quote_matches_the_file_text_and_its_tier_is_compared() {
        let doc = serde_json::json!({"r": {"tier": "[inference]",
            "s": {"node": "model/timing.yml", "span": "Cycle length is 90 s at\n  the arterial"}}});
        let mut m = mapping(&["/r/s"]);
        m.tier = Some("1/tier".into());
        let d = &run(&doc, &m)[0];
        assert_eq!(ids(d), [TAG_DRIFT]);
        assert_eq!(d.tier, Some("verified"));
    }

    #[test]
    fn each_way_a_record_fails_has_its_id() {
        let doc = serde_json::json!({"r": [
            {"node": "model/gone", "span": "x"},
            {"node": "model/timing", "span": "not in the file"},
            {"node": "model/timing", "span": "the arterial [verified].\n\nnotes"},
            {"node": "model/timing", "span": "unit: seconds"},
            {"node": "../timing", "span": "x"},
            {"node": 3, "span": "x"},
        ]});
        let out = run(&doc, &mapping(&["/r/*", "/missing/*"]));
        let got: Vec<Vec<&str>> = out.iter().map(ids).collect();
        assert_eq!(
            got,
            [
                vec![UNRESOLVED],
                vec![SPAN_DRIFT],
                vec![CROSSES_PARAGRAPH],
                vec![TAG_DRIFT],
                vec![UNRESOLVED],
                vec![RECORD_UNMATCHED],
                vec![RECORD_UNMATCHED],
            ]
        );
        assert_eq!(out[3].tier, Some("open"));
        assert_eq!(out[0].tier, None);
    }

    // ── packages ──────────────────────────────────────────────────────────────

    const BINDING: &str = ".yidam/intersections/evidence.toml";
    const ROLE: &str = ".yidam/roles/fleet/role.toml";
    const RULE: &str = ".yidam/corpus/control/encrypt.yml";

    fn write(root: &Path, rel: &str, text: &str) {
        let file = root.join(rel);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    /// Lock `controls` at `commit`, over whatever its installed copy holds now.
    fn lock(root: &Path, commit: &str) {
        let copy = root.join(".yidam/tonpa/controls");
        let entry = crate::deps::LockedPackage {
            name: "controls".into(),
            url: "../controls".into(),
            sha256: crate::deps::corpus_digest(&copy.join("corpus")).unwrap(),
            commit: Some(commit.into()),
            uncommitted: false,
            genesis: None,
            model: None,
            dims: None,
            nodes: None,
            rev: Some(commit.into()),
            export: None,
            export_sha256: None,
            roles: crate::deps::roles_digests(&copy.join("roles")).unwrap(),
            public_base: None,
        };
        let lock = crate::deps::LockFile {
            packages: vec![entry],
        };
        write(
            root,
            ".yidam/tonpa/tonpa.lock",
            &toml::to_string(&lock).unwrap(),
        );
    }

    /// A host with a binding and one node, and `controls` pinned and installed beside it.
    fn host() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        write(root, ".yidam/corpus/volume/db-1.yml", "class: volume\n");
        write(root, BINDING, "subject = \".\"\n");
        write(
            root,
            ".yidam/tonpa.toml",
            "[dependencies.controls]\npath = \"../controls\"\nrev = \"aaaa1111\"\n",
        );
        write(
            root,
            ".yidam/tonpa/controls/roles/fleet/role.toml",
            "role\n",
        );
        write(
            root,
            ".yidam/tonpa/controls/corpus/control/encrypt.yml",
            "rule\n",
        );
        lock(root, "aaaa1111");
        d
    }

    fn file(at: &Path, path: &str) -> Value {
        let bytes = std::fs::read(at).unwrap();
        serde_json::json!({"path": path, "sha256": crate::deps::sha256_hex(&bytes)})
    }

    /// The record `host()` would land: one row resting on the host and on `controls`.
    fn landed(root: &Path) -> Value {
        let copy = root.join(".yidam/tonpa/controls");
        serde_json::json!({"rows": [{"norm": "control/encrypt", "rests_on": [
            {"corpus": ".", "pin": "local", "digest": subject_digest(root).unwrap(),
             "files": [file(&root.join(BINDING), BINDING)]},
            {"corpus": "controls", "pin": "aaaa1111", "files": [
                file(&copy.join("roles/fleet/role.toml"), ROLE),
                file(&copy.join("corpus/control/encrypt.yml"), RULE),
            ]},
        ]}]})
    }

    /// What the check reports of `doc`, as `(finding id, message)` pairs.
    fn held(root: &Path, doc: &Value) -> Vec<(&'static str, String)> {
        let held = Held::Packages(Relative::parse("0/rests_on").unwrap());
        let (mut matched, mut out) = (0, Vec::new());
        let records = ["/rows/*".to_string()];
        check_document(
            &mut Ground::new(root),
            "record.json",
            doc,
            &records,
            &held,
            &mut matched,
            &mut out,
        )
        .unwrap();
        out.into_iter()
            .flat_map(|d| d.findings)
            .map(|f| (f.check, f.message))
            .collect()
    }

    #[test]
    fn a_record_whose_packages_have_not_moved_has_no_finding() {
        let d = host();
        assert_eq!(held(d.path(), &landed(d.path())), []);
    }

    #[test]
    fn each_thing_that_moves_is_stale_and_the_message_names_it() {
        let d = host();
        let root = d.path();
        let doc = landed(root);
        let one = |want: &str| {
            let got = held(root, &doc);
            assert_eq!(got.len(), 1, "{got:?}");
            assert_eq!(got[0].0, RECORD_STALE);
            assert!(got[0].1.contains(want), "{want:?} is not in {:?}", got[0].1);
        };

        write(root, BINDING, "subject = \".\"\n# edited\n");
        one(BINDING);
        write(root, BINDING, "subject = \".\"\n");

        write(root, ".yidam/corpus/volume/db-2.yml", "class: volume\n");
        one("this repository's corpus");
        std::fs::remove_file(root.join(".yidam/corpus/volume/db-2.yml")).unwrap();

        // A dot-file is no part of the corpus, so it moves nothing.
        write(root, ".yidam/corpus/volume/.DS_Store", "finder\n");
        assert_eq!(held(root, &doc), []);

        // The pin alone: the same files, locked at another commit.
        lock(root, "bbbb2222");
        one("now pins it at bbbb2222");

        // A re-pin that brought a changed rule file: the pin and the file each say so.
        write(
            root,
            ".yidam/tonpa/controls/corpus/control/encrypt.yml",
            "rule, revised\n",
        );
        lock(root, "bbbb2222");
        let got = held(root, &doc);
        let ids: Vec<_> = got.iter().map(|g| g.0).collect();
        assert_eq!(ids, [RECORD_STALE, RECORD_STALE], "{got:?}");
        assert!(got[1].1.contains(RULE) && got[1].1.contains("`controls`"));
    }

    #[test]
    fn a_dependency_that_is_not_the_locked_copy_is_unmatched_and_says_to_install() {
        let d = host();
        let root = d.path();
        let doc = landed(root);
        // Edited in place under .yidam/tonpa/, with the lock left alone.
        write(
            root,
            ".yidam/tonpa/controls/roles/fleet/role.toml",
            "moved\n",
        );
        let got = held(root, &doc);
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].0, RECORD_UNMATCHED);
        assert!(got[0].1.contains("yidam tonpa install"));

        std::fs::remove_file(root.join(".yidam/tonpa/tonpa.lock")).unwrap();
        let got = held(root, &doc);
        assert_eq!(got[0].0, RECORD_UNMATCHED);
        assert!(got[0].1.contains("tonpa.lock has no entry"));
    }

    #[test]
    fn a_dependency_that_lost_its_pin_or_its_declaration_is_stale() {
        let d = host();
        let root = d.path();
        let doc = landed(root);
        write(
            root,
            ".yidam/tonpa.toml",
            "[dependencies.controls]\npath = \"../controls\"\n",
        );
        let got = held(root, &doc);
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].0, RECORD_STALE);
        assert!(got[0].1.contains("live path dependency"));

        write(root, ".yidam/tonpa.toml", "");
        std::fs::remove_file(root.join(".yidam/tonpa/tonpa.lock")).unwrap();
        let got = held(root, &doc);
        assert_eq!(got[0].0, RECORD_STALE);
        assert!(got[0].1.contains("no longer a dependency"));
    }

    #[test]
    fn a_value_that_is_not_a_package_is_unmatched() {
        let d = host();
        let doc = serde_json::json!({"rows": [
            {"norm": "a"},
            {"norm": "b", "rests_on": []},
            {"norm": "c", "rests_on": [{"corpus": ".", "pin": "local", "extra": 1}]},
            {"norm": "d", "rests_on": {"corpus": ".", "pin": "abc"}},
            {"norm": "e", "rests_on": {"corpus": ".", "pin": "local",
                "files": [{"path": "../outside", "sha256": "00"}]}},
            {"norm": "f", "rests_on": {"corpus": "../controls", "pin": "aaaa1111"}},
            {"norm": "g", "rests_on": {"corpus": "controls", "pin": "aaaa1111",
                "files": [{"path": "roles/fleet/role.toml", "sha256": "00"}]}},
        ]});
        let got = held(d.path(), &doc);
        let ids: Vec<_> = got.iter().map(|g| g.0).collect();
        assert_eq!(ids, [RECORD_UNMATCHED; 7], "{got:?}");
    }

    #[test]
    fn a_package_mapping_takes_paths_and_no_span_pointer() {
        let d = host();
        let root = d.path();
        write(
            root,
            ".yidam/runs/intersect/evidence/record.json",
            &landed(root).to_string(),
        );
        let package = |edit: fn(&mut DeriveRecords)| {
            let mut m = mapping(&["/rows/*"]);
            m.paths = Some(vec![".yidam/runs/intersect/**".into()]);
            m.package = Some("0/rests_on".into());
            edit(&mut m);
            check_records(root, &[m])
        };

        let (matched, out) = package(|_| {});
        assert_eq!(matched, 1);
        assert_eq!(out.iter().map(Derivation::errors).sum::<usize>(), 0);
        assert_eq!(out[0].record.as_deref(), Some("/rows/0"));
        assert_eq!(out[0].tier, None);

        let refused = |out: &[Derivation], want: &str| {
            assert_eq!(out.len(), 1, "{out:?}");
            assert_eq!(out[0].path, CONFIG);
            assert_eq!(ids(&out[0]), [RECORD_UNMATCHED]);
            let message = &out[0].findings[0].message;
            assert!(message.contains(want), "{want:?} is not in {message:?}");
        };
        refused(&package(|m| m.tier = Some("0/tier".into())).1, "`tier`");
        refused(
            &package(|m| m.export = Some("controls".into())).1,
            "`export`",
        );
        refused(&package(|m| m.paths = None).1, "no `paths`");
        refused(
            &package(|m| m.package = Some("rests_on".into())).1,
            "relative JSON pointer",
        );
    }

    #[test]
    fn a_tag_value_is_a_standing_and_a_citing_bracket_is_not() {
        assert_eq!(standings_in("- claim: x\n  tag: verified\n"), ["verified"]);
        assert_eq!(
            standings_in("see [Pearl 2009] and [open] [inference — as proposed]"),
            ["open", "inference"]
        );
        assert!(standings_in("[[verified").is_empty());
    }

    #[test]
    fn a_paragraph_is_a_blank_line_block_of_the_file() {
        let text = "a\nb\n\n  \nc\n";
        assert_eq!(paragraphs(text), [(0, 4), (8, 10)]);
        assert_eq!(paragraph_holding(text, "a\nb"), Some("a\nb\n"));
        assert_eq!(paragraph_holding(text, "b\n\n  \nc"), None);
    }
}
