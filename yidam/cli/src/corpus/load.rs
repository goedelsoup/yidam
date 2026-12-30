//! Paths in, records out — the one way a corpus's bytes become [`Node`], [`Class`] and
//! [`Source`].
//!
//! Every loader reads through an [`Overlay`] rather than straight from disk, so `serve --lsp`
//! can answer about the buffer somebody is typing into without any caller knowing that is
//! what it is doing. For every other caller the overlay is empty and `read` is a plain
//! `read_to_string`.

use std::path::{Path, PathBuf};

use crate::parse::parse_frontmatter_reporting;
use crate::walk::walk_ont_files;

use super::{Class, Node, Overlay, Source};

fn rel_of(root: &Path, path: &Path) -> String {
    crate::paths::rel_to(root, path)
}

/// Join contiguous slices in input order so scheduling never changes a report.
/// Bound both thread overhead for small reads and concurrent file opens.
pub(crate) fn ordered_map<T: Sync, U: Send>(items: &[T], f: impl Fn(&T) -> U + Sync) -> Vec<U> {
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(12)
        .min(items.len());
    if workers < 2 {
        return items.iter().map(f).collect();
    }
    std::thread::scope(|scope| {
        let jobs: Vec<_> = items
            .chunks(items.len().div_ceil(workers))
            .map(|chunk| scope.spawn(|| chunk.iter().map(&f).collect::<Vec<_>>()))
            .collect();
        let mut out = Vec::with_capacity(items.len());
        for job in jobs {
            out.extend(job.join().unwrap_or_else(|e| std::panic::resume_unwind(e)));
        }
        out
    })
}

pub fn load_nodes(root: &Path, paths: &[PathBuf], overlay: &Overlay) -> Vec<Node> {
    let parse = |p: &PathBuf| Node::parse(p.clone(), rel_of(root, p), overlay.read(p));
    if paths.len() < 64 {
        paths.iter().map(parse).collect()
    } else {
        ordered_map(paths, parse)
    }
}

pub fn load_sources(root: &Path, paths: &[PathBuf], overlay: &Overlay) -> Vec<Source> {
    paths
        .iter()
        .map(|p| parse_source(rel_of(root, p), p.clone(), overlay.read(p)))
        .collect()
}

/// One catalog entry's text, read as [`load_sources`] reads every entry. Also the path
/// `catalog-profile` reads its own draft back through, so the draft is held to the reading a
/// pasted fragment gets.
pub(crate) fn parse_source(rel: String, path: PathBuf, text: String) -> Source {
    let (fm, malformed) = parse_frontmatter_reporting(&text);
    Source {
        rel,
        path,
        // Absent means obtained. Only an explicit `false` claims otherwise.
        obtained: fm.obtained.unwrap_or(true),
        r#type: fm.r#type,
        // Carried as an `Option`. `unwrap_or_default()` here made `used-by: []`
        // indistinguishable from an absent key by the time the check saw it.
        used_by: fm.used_by,
        locations: fm.location.unwrap_or_default(),
        retrieved: fm.retrieved,
        ttl_days: fm.ttl_days,
        artifacts: fm.artifacts.unwrap_or_default(),
        columns: fm.columns,
        key: fm.key,
        text,
        malformed,
    }
}

pub fn load_classes(root: &Path, paths: &[PathBuf], overlay: &Overlay) -> Vec<Class> {
    paths
        .iter()
        .map(|p| Class::parse(rel_of(root, p), overlay.read(p)))
        .collect()
}

/// Every `<class>.ont.yml` directly under `corpus_dir`, parsed once.
///
/// [`super::Corpus`] is the reader for a *repository*, and four class readers could not use
/// it: `claims`, `prose` and `retrievable` are handed a corpus directory rather than a root,
/// and one of `claims`'s callers is pointed at an unpacked **dependency's** corpus, which is
/// not inside a repository at all. Each of them therefore walked `.ont.yml` and wrote its own
/// `yidam_core::yaml::from_str` — four more answers to what a class file says (#1116).
///
/// This is the same [`Class::parse`] the corpus model uses, reached without a root. What it
/// does not have is the [`Overlay`]: there is no editor buffer behind a path-only read, and a
/// caller that wants one has a [`super::Corpus`] and should ask it. [`Class::rel`] is
/// therefore relative to the corpus directory rather than the repository, which no reader
/// here prints — they read [`Class::name`] and the declarations under it.
pub fn read_classes(corpus_dir: &Path) -> Vec<Class> {
    load_classes(corpus_dir, &walk_ont_files(corpus_dir), &Overlay::default())
}
