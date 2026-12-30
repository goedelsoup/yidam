//! `yidam tonpa split --dry-run` — what dividing this corpus along class lines would cross.
//!
//! Phase 0 of RFC-0100 (#2799). A split names classes: every instance of a named class moves
//! to a new corpus and no other instance does (§1.2). This reads the corpus once and reports
//! what that cut would cross. It writes nothing. The split that moves files is phase 4, and
//! without `--dry-run` this refuses.
//!
//! **Every count is read from the one loaded [`Corpus`].** An edge is a `links:` entry that
//! [`crate::corpus::Edges`] resolves to another instance, which is the edge `query` and
//! `graph-check` walk. A citation is what [`checks::citations`] returns, the index
//! `catalog-uncited` reads. Neither is parsed a second time here, so a count in this report
//! and a count from `yidam query` cannot disagree about what an edge is.
//!
//! **A decision record, a skill, a bench set and a binding name a node in text.** None of the
//! four has a field that holds a node, so [`mentions`] reads the file for a moved node's id.
//! A binding also names classes, in a layer's `classes` table, and those are read as TOML.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use serde::Serialize;

use crate::cmd::lint::checks;
use crate::cmd::lint::quotations::Declared;
use crate::corpus::id::NodeId;
use crate::corpus::Corpus;
use crate::paths::{class_of_path, rel_to};
use crate::report::Format;

/// Which side of the cut depends on the other (RFC-0100 §1.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// The new corpus depends on the origin, and holds every seam
    Dependent,
    /// The origin depends on the new corpus, and holds every seam
    Dependency,
}

impl Side {
    fn name(self) -> &'static str {
        match self {
            Self::Dependent => "dependent",
            Self::Dependency => "dependency",
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Dependent => Self::Dependency,
            Self::Dependency => Self::Dependent,
        }
    }

    /// The corpus that writes the seams: the one that depends.
    fn holder(self) -> &'static str {
        match self {
            Self::Dependent => "new",
            Self::Dependency => "origin",
        }
    }
}

/// One class on one side of the cut.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub(crate) struct ClassCount {
    pub class: String,
    pub nodes: usize,
    /// Crossing edges its instances author.
    pub leaving: usize,
    /// Crossing edges that land on its instances.
    pub arriving: usize,
}

#[derive(Debug, Serialize, Default, PartialEq, Eq)]
pub(crate) struct Part {
    pub nodes: usize,
    pub classes: Vec<ClassCount>,
}

/// One relationship's crossing edges, by which side authors them.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub(crate) struct RelationshipCount {
    /// As the link writes it. Empty where a link names none.
    pub relationship: String,
    pub out_of_moved: usize,
    pub into_moved: usize,
}

#[derive(Debug, Serialize, Default, PartialEq, Eq)]
pub(crate) struct EdgeCounts {
    /// Every link that lands on an instance.
    pub total: usize,
    pub within_moved: usize,
    pub within_stays: usize,
    pub crossing: usize,
    pub out_of_moved: usize,
    pub into_moved: usize,
    pub by_relationship: Vec<RelationshipCount>,
}

#[derive(Debug, Serialize, Default, PartialEq, Eq)]
pub(crate) struct SourceCounts {
    /// Entries a moved node and a staying node both cite, repository-relative.
    pub both: Vec<String>,
    /// Entries only moved nodes cite.
    pub moved_only: Vec<String>,
    pub stays_only: usize,
    pub uncited: usize,
}

/// A class edge declaration whose `target` is a class on the other side.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub(crate) struct Declaration {
    pub class: String,
    pub relationship: String,
    pub target: String,
    /// `out` or `in`, as the declaration reads. `out` where it writes none.
    pub direction: String,
    /// `moved` or `stays`: the side the declaring class is on.
    pub side: &'static str,
}

/// One file that names a moved node.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub(crate) struct Naming {
    /// Repository-relative.
    pub file: String,
    /// The moved nodes it names, as `<class>/<name>`.
    pub nodes: Vec<String>,
    /// The moved classes a binding's `classes` tables name. Empty for every other file.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<String>,
}

#[derive(Debug, Serialize, Default, PartialEq, Eq)]
pub(crate) struct Names {
    pub decisions: Vec<Naming>,
    pub skills: Vec<Naming>,
    pub questions: Vec<Naming>,
    pub bindings: Vec<Naming>,
}

/// What one choice of `--as` costs.
#[derive(Debug, Serialize, PartialEq)]
pub(crate) struct SeamCost {
    pub r#as: Side,
    /// `new` or `origin`: the corpus that would write every seam.
    pub holder: &'static str,
    /// Crossing edges the holder already authors. Each becomes a seam as written.
    pub as_written: usize,
    /// Crossing edges the other side authors. Each is rewritten from the far end, and the
    /// node that wrote it loses the link.
    pub rewritten: usize,
    /// `rewritten` over the crossing edges, 0 where nothing crosses.
    pub rewritten_share: f64,
}

#[derive(Debug, Serialize, PartialEq)]
pub(crate) struct Seams {
    #[serde(flatten)]
    pub chosen: SeamCost,
    /// The same cut under the other `--as`.
    pub other: SeamCost,
}

/// The cut report.
#[derive(Debug, Serialize, PartialEq)]
pub(crate) struct Cut {
    /// Whether anything was written. False: only the dry run is built.
    pub applied: bool,
    pub r#as: Side,
    /// `--into` as given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub into: Option<String>,
    /// Whether `--into` exists already, which the split refuses (§1.6).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub into_exists: Option<bool>,
    pub moved: Part,
    pub stays: Part,
    pub edges: EdgeCounts,
    pub sources: SourceCounts,
    pub declarations: Vec<Declaration>,
    pub names: Names,
    pub seams: Seams,
}

#[derive(Serialize)]
struct Report {
    cut: Cut,
}

/// Why `named` cannot be split off, or the classes to move.
///
/// The two class refusals of §1.6, each with its count.
fn classes_to_move(defined: &BTreeSet<String>, named: &[String]) -> Result<BTreeSet<String>> {
    let moved: BTreeSet<String> = named.iter().map(|c| c.trim().to_string()).collect();
    let unknown: Vec<&str> = moved
        .iter()
        .filter(|c| !defined.contains(*c))
        .map(String::as_str)
        .collect();
    if !unknown.is_empty() {
        bail!(
            "{} of the {} class(es) named {} not in this corpus: {}. A split names classes \
             this corpus defines ({} here); `yidam model` lists them",
            unknown.len(),
            moved.len(),
            if unknown.len() == 1 { "is" } else { "are" },
            unknown.join(", "),
            defined.len(),
        );
    }
    if moved.len() == defined.len() {
        bail!(
            "all {} classes of this corpus are named, so nothing would stay. A split moves \
             part of a corpus; `yidam clone` copies a whole one",
            defined.len()
        );
    }
    Ok(moved)
}

/// `rewritten` over `crossing`, to four places.
fn share(rewritten: usize, crossing: usize) -> f64 {
    if crossing == 0 {
        return 0.0;
    }
    (rewritten as f64 / crossing as f64 * 10_000.0).round() / 10_000.0
}

fn seam_cost(side: Side, edges: &EdgeCounts) -> SeamCost {
    // The new corpus holds the moved nodes, so under `dependent` an edge out of the moved part
    // is already written by the holder.
    let (as_written, rewritten) = match side {
        Side::Dependent => (edges.out_of_moved, edges.into_moved),
        Side::Dependency => (edges.into_moved, edges.out_of_moved),
    };
    SeamCost {
        r#as: side,
        holder: side.holder(),
        as_written,
        rewritten,
        rewritten_share: share(rewritten, edges.crossing),
    }
}

/// Whether `c` can be part of a node id's segment.
fn id_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-')
}

/// The moved nodes `text` names, each once, in id order.
///
/// A mention is a moved node's `<class>/<name>` with nothing joined to either end of it: a
/// path that ends in it counts, with or without `.yml`, and `my-class/name` does not name
/// `class/name`. An id after a `:` is another corpus's node (`package:class/name`) and is not
/// one of this corpus's.
pub(crate) fn mentions(
    text: &str,
    moved_classes: &BTreeSet<String>,
    moved_ids: &BTreeSet<String>,
) -> Vec<String> {
    let mut found = BTreeSet::new();
    for class in moved_classes {
        let lead = format!("{class}/");
        for (at, _) in text.match_indices(&lead) {
            if text[..at]
                .chars()
                .next_back()
                .is_some_and(|c| id_char(c) || c == ':')
            {
                continue;
            }
            let run: String = text[at..]
                .chars()
                .take_while(|&c| id_char(c) || matches!(c, '/' | '.'))
                .collect();
            let run = run.trim_end_matches(['.', '/']);
            let id = run.strip_suffix(".yml").unwrap_or(run);
            if moved_ids.contains(id) {
                found.insert(id.to_string());
            }
        }
    }
    found.into_iter().collect()
}

/// The moved classes a binding's `classes` tables name, each once.
fn binding_classes(text: &str, moved_classes: &BTreeSet<String>) -> Vec<String> {
    fn walk(
        value: &toml::Value,
        inside: bool,
        moved: &BTreeSet<String>,
        out: &mut BTreeSet<String>,
    ) {
        match value {
            toml::Value::Table(t) => {
                for (key, v) in t {
                    walk(v, inside || key == "classes", moved, out);
                }
            }
            toml::Value::Array(items) => items.iter().for_each(|v| walk(v, inside, moved, out)),
            toml::Value::String(s) if inside && moved.contains(s.as_str()) => {
                out.insert(s.clone());
            }
            _ => {}
        }
    }
    let mut out = BTreeSet::new();
    if let Ok(value) = text.parse::<toml::Table>() {
        walk(&toml::Value::Table(value), false, moved_classes, &mut out);
    }
    out.into_iter().collect()
}

/// Every file under `dir` with one of `extensions`, sorted, at any depth.
fn files_under(dir: &Path, extensions: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() => stack.push(path),
                Ok(t) if t.is_file() => {
                    let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("");
                    if extensions.contains(&ext) {
                        out.push(path);
                    }
                }
                _ => {}
            }
        }
    }
    out.sort();
    out
}

/// The files among `paths` that name a moved node, or for a binding a moved class.
fn namings(
    root: &Path,
    paths: &[PathBuf],
    binding: bool,
    moved_classes: &BTreeSet<String>,
    moved_ids: &BTreeSet<String>,
) -> Vec<Naming> {
    paths
        .iter()
        .filter_map(|p| {
            let text = std::fs::read_to_string(p).ok()?;
            let nodes = mentions(&text, moved_classes, moved_ids);
            let classes = match binding {
                true => binding_classes(&text, moved_classes),
                false => vec![],
            };
            (!nodes.is_empty() || !classes.is_empty()).then(|| Naming {
                file: rel_to(root, p),
                nodes,
                classes,
            })
        })
        .collect()
}

/// What moving `moved` out of `corpus` would cross.
pub(crate) fn cut(
    corpus: &Corpus,
    moved: &BTreeSet<String>,
    side: Side,
    into: Option<&Path>,
) -> Cut {
    let root = corpus.root();
    let nodes = corpus.nodes();
    let class_of: Vec<String> = nodes.iter().map(|n| class_of_path(&n.path)).collect();
    let is_moved: Vec<bool> = class_of.iter().map(|c| moved.contains(c)).collect();

    // Every defined class is listed, with or without instances. A directory of instances with
    // no class file is listed too: its nodes stay, and a part's node count is its classes' sum.
    let mut per_class: BTreeMap<String, ClassCount> = corpus
        .defined_classes()
        .map(str::to_string)
        .chain(class_of.iter().cloned())
        .map(|class| {
            let count = ClassCount {
                class: class.clone(),
                nodes: 0,
                leaving: 0,
                arriving: 0,
            };
            (class, count)
        })
        .collect();
    for class in &class_of {
        if let Some(c) = per_class.get_mut(class) {
            c.nodes += 1;
        }
    }

    let mut edges = EdgeCounts::default();
    let mut by_relationship: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let graph = corpus.edges();
    for (i, node) in nodes.iter().enumerate() {
        for (edge, to) in graph.instance_links(i) {
            edges.total += 1;
            match (is_moved[i], is_moved[to]) {
                (true, true) => edges.within_moved += 1,
                (false, false) => edges.within_stays += 1,
                (from_moved, _) => {
                    edges.crossing += 1;
                    let relationship = edge
                        .written_as(node)
                        .relationship
                        .as_deref()
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let counts = by_relationship.entry(relationship).or_default();
                    match from_moved {
                        true => {
                            edges.out_of_moved += 1;
                            counts.0 += 1;
                        }
                        false => {
                            edges.into_moved += 1;
                            counts.1 += 1;
                        }
                    }
                    if let Some(c) = per_class.get_mut(&class_of[i]) {
                        c.leaving += 1;
                    }
                    if let Some(c) = per_class.get_mut(&class_of[to]) {
                        c.arriving += 1;
                    }
                }
            }
        }
    }
    edges.by_relationship = by_relationship
        .into_iter()
        .map(
            |(relationship, (out_of_moved, into_moved))| RelationshipCount {
                relationship,
                out_of_moved,
                into_moved,
            },
        )
        .collect();

    let (mut moved_part, mut stays_part) = (Part::default(), Part::default());
    for (class, count) in per_class {
        let part = match moved.contains(&class) {
            true => &mut moved_part,
            false => &mut stays_part,
        };
        part.nodes += count.nodes;
        part.classes.push(count);
    }

    // Citations, from the index `catalog-uncited` reads.
    let universal = crate::universal::Universal::parse(
        &std::fs::read_to_string(crate::universal::Universal::path(root)).unwrap_or_default(),
    );
    let by_rel: HashMap<&str, bool> = nodes
        .iter()
        .zip(&is_moved)
        .map(|(n, m)| (n.rel.as_str(), *m))
        .collect();
    let cited = checks::citations(
        corpus.sources(),
        nodes,
        corpus.catalog_dir(),
        &Declared::new(corpus.classes(), &universal),
    );
    let mut sources = SourceCounts::default();
    for (source, by) in corpus.sources().iter().zip(&cited) {
        let from_moved = by.iter().any(|rel| by_rel.get(rel.as_str()) == Some(&true));
        let from_stays = by
            .iter()
            .any(|rel| by_rel.get(rel.as_str()) == Some(&false));
        match (from_moved, from_stays) {
            (true, true) => sources.both.push(source.rel.clone()),
            (true, false) => sources.moved_only.push(source.rel.clone()),
            (false, true) => sources.stays_only += 1,
            (false, false) => sources.uncited += 1,
        }
    }

    // A declaration crosses when the class it names is on the other side. A target that is
    // no class of this corpus is `graph-check`'s finding and names neither side.
    let defined: BTreeSet<&str> = corpus.defined_classes().collect();
    let mut declarations = Vec::new();
    for class in corpus.classes() {
        for edge in &class.edges {
            let target = edge.target.trim();
            if !defined.contains(target) || !defined.contains(class.name.as_str()) {
                continue;
            }
            if moved.contains(&class.name) == moved.contains(target) {
                continue;
            }
            declarations.push(Declaration {
                class: class.name.clone(),
                relationship: edge.relationship.trim().to_string(),
                target: target.to_string(),
                direction: edge
                    .direction
                    .as_deref()
                    .unwrap_or("out")
                    .trim()
                    .to_string(),
                side: match moved.contains(&class.name) {
                    true => "moved",
                    false => "stays",
                },
            });
        }
    }
    declarations.sort_by(|a, b| {
        (&a.class, &a.relationship, &a.target, &a.direction).cmp(&(
            &b.class,
            &b.relationship,
            &b.target,
            &b.direction,
        ))
    });

    let moved_ids: BTreeSet<String> = nodes
        .iter()
        .zip(&is_moved)
        .filter(|(_, m)| **m)
        .filter_map(|(n, _)| NodeId::of_rel(&n.rel))
        .map(NodeId::into_string)
        .collect();
    let yidam = root.join(".yidam");
    let decisions: Vec<PathBuf> = corpus.decisions().iter().map(|d| d.path.clone()).collect();
    let naming = |paths: &[PathBuf], binding| namings(root, paths, binding, moved, &moved_ids);
    let names = Names {
        decisions: naming(&decisions, false),
        skills: naming(
            &files_under(&crate::paths::yidam_skills_dir(root), &["md"]),
            false,
        ),
        questions: naming(
            &files_under(&crate::paths::yidam_bench_dir(root), &["yml", "yaml"]),
            false,
        ),
        bindings: naming(&files_under(&yidam.join("intersections"), &["toml"]), true),
    };

    let seams = Seams {
        chosen: seam_cost(side, &edges),
        other: seam_cost(side.other(), &edges),
    };
    Cut {
        applied: false,
        r#as: side,
        into: into.map(crate::paths::slash),
        into_exists: into.map(|p| {
            // Relative to where the command was run, which is how a person wrote it.
            p.exists()
        }),
        moved: moved_part,
        stays: stays_part,
        edges,
        sources,
        declarations,
        names,
        seams,
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// `names`, at most ten of them, and how many were left off.
fn listed(names: &[String]) -> String {
    const SHOWN: usize = 10;
    let mut out = names
        .iter()
        .take(SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if names.len() > SHOWN {
        let _ = write!(out, ", and {} more", names.len() - SHOWN);
    }
    out
}

fn percent(share: f64) -> String {
    format!("{:.1}%", share * 100.0)
}

/// The human rendering. Pure, so what a person reads is held against a fixture.
pub(crate) fn render(c: &Cut) -> String {
    let mut out = String::new();
    let moved: Vec<&str> = c.moved.classes.iter().map(|k| k.class.as_str()).collect();
    let _ = writeln!(
        out,
        "tonpa split --dry-run: {} --as {} (nothing written)",
        moved.join(" "),
        c.r#as.name()
    );
    if let (Some(into), Some(exists)) = (&c.into, c.into_exists) {
        let state = match exists {
            true => "exists already, and a split refuses a directory that does",
            false => "does not exist yet",
        };
        let _ = writeln!(out, "  into {into}, which {state}");
    }

    let width = c
        .moved
        .classes
        .iter()
        .chain(&c.stays.classes)
        .map(|k| k.class.len())
        .max()
        .unwrap_or(0);
    for (verb, part) in [("moves", &c.moved), ("stays", &c.stays)] {
        let _ = writeln!(
            out,
            "\n{verb}: {} in {}",
            plural(part.nodes, "node", "nodes"),
            plural(part.classes.len(), "class", "classes")
        );
        for k in &part.classes {
            let _ = writeln!(
                out,
                "  {:width$}  {:>6} nodes  {:>6} leaving  {:>6} arriving",
                k.class, k.nodes, k.leaving, k.arriving
            );
        }
    }

    let e = &c.edges;
    let _ = writeln!(
        out,
        "\nedges: {} between nodes. {} inside the moved part, {} inside the rest, {} crossing",
        e.total, e.within_moved, e.within_stays, e.crossing
    );
    if !e.by_relationship.is_empty() {
        let label = |r: &RelationshipCount| match r.relationship.is_empty() {
            true => "(no relationship)".to_string(),
            false => r.relationship.clone(),
        };
        let width = e
            .by_relationship
            .iter()
            .map(|r| label(r).len())
            .max()
            .unwrap_or(0)
            .max("relationship".len());
        let _ = writeln!(out, "  {:width$}  out of moved  into moved", "relationship");
        for r in &e.by_relationship {
            let _ = writeln!(
                out,
                "  {:width$}  {:>12}  {:>10}",
                label(r),
                r.out_of_moved,
                r.into_moved
            );
        }
        let _ = writeln!(
            out,
            "  {:width$}  {:>12}  {:>10}",
            "total", e.out_of_moved, e.into_moved
        );
    }

    let s = &c.sources;
    let _ = writeln!(
        out,
        "\nsources: {} cited from both sides, {} from the moved part only, {} from the rest \
         only, {} uncited",
        s.both.len(),
        s.moved_only.len(),
        s.stays_only,
        s.uncited
    );
    if !s.both.is_empty() {
        let _ = writeln!(out, "  both: {}", listed(&s.both));
    }
    if !s.moved_only.is_empty() {
        let _ = writeln!(out, "  moved only: {}", listed(&s.moved_only));
    }

    let _ = writeln!(
        out,
        "\ndeclarations: {} a class on the other side",
        match c.declarations.len() {
            1 => "1 class edge declaration names".to_string(),
            n => format!("{n} class edge declarations name"),
        }
    );
    for d in &c.declarations {
        let _ = writeln!(
            out,
            "  {} ({}): {} {} {}",
            d.class,
            d.side,
            d.relationship,
            if d.direction == "in" { "<-" } else { "->" },
            d.target
        );
    }

    let n = &c.names;
    let _ = writeln!(
        out,
        "\nnames a moved node: {}, {}, {}, {}",
        plural(n.decisions.len(), "decision", "decisions"),
        plural(n.skills.len(), "skill", "skills"),
        plural(n.questions.len(), "bench set", "bench sets"),
        plural(n.bindings.len(), "binding", "bindings"),
    );
    for naming in n
        .decisions
        .iter()
        .chain(&n.skills)
        .chain(&n.questions)
        .chain(&n.bindings)
    {
        let mut what = vec![];
        if !naming.nodes.is_empty() {
            what.push(format!(
                "{}: {}",
                plural(naming.nodes.len(), "node", "nodes"),
                listed(&naming.nodes)
            ));
        }
        if !naming.classes.is_empty() {
            what.push(format!(
                "{}: {}",
                plural(naming.classes.len(), "class", "classes"),
                listed(&naming.classes)
            ));
        }
        let _ = writeln!(out, "  {} ({})", naming.file, what.join("; "));
    }

    let line = |cost: &SeamCost| {
        let holder = match cost.holder {
            "new" => "the new corpus",
            _ => "the origin",
        };
        format!(
            "--as {}: {holder} holds the seams. {} written as they are, {} rewritten from the \
             far end ({} of the crossing edges)",
            cost.r#as.name(),
            cost.as_written,
            cost.rewritten,
            percent(cost.rewritten_share)
        )
    };
    let _ = writeln!(out, "\nseams: {}", line(&c.seams.chosen));
    let _ = writeln!(out, "  the other way, {}", line(&c.seams.other));
    out
}

/// `yidam tonpa split`.
pub fn cmd_split(
    root: &Path,
    classes: &[String],
    into: Option<&Path>,
    side: Option<Side>,
    dry_run: bool,
    format: Format,
) -> Result<()> {
    if !dry_run {
        bail!(
            "`tonpa split` moves nothing in this release: only the report is built. Pass \
             `--dry-run` to read what the cut would cross (RFC-0100, phase 0)"
        );
    }
    let Some(side) = side else {
        bail!(
            "`--as dependent` or `--as dependency` is required, and there is no default. \
             `dependent` makes the new corpus depend on this one; `dependency` makes this one \
             depend on the new corpus. The side that depends holds every seam, and the report \
             gives the cost of each"
        );
    };
    let corpus = Corpus::open(root);
    let defined: BTreeSet<String> = corpus.defined_classes().map(str::to_string).collect();
    let moved = classes_to_move(&defined, classes)?;
    let report = Report {
        cut: cut(&corpus, &moved, side, into),
    };
    crate::report::finish(root, format, report, |r| print!("{}", render(&r.cut)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// Three classes. `parameter` points at `model` twice and at `finding` never, `model`
    /// points back at `parameter` once, and one source is cited from both sides of a cut
    /// around `parameter`.
    fn fixture() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let corpus = ".yidam/corpus";
        write(
            root,
            &format!("{corpus}/parameter.ont.yml"),
            "class: parameter\nedges:\n  - relationship: parameterises\n    target: model\n    direction: out\n  - relationship: refines\n    target: parameter\n",
        );
        write(
            root,
            &format!("{corpus}/model.ont.yml"),
            "class: model\nedges:\n  - relationship: parameterises\n    target: parameter\n    direction: in\n  - relationship: calibrated-by\n    target: parameter\n  - relationship: supports\n    target: finding\n",
        );
        write(
            root,
            &format!("{corpus}/finding.ont.yml"),
            "class: finding\n",
        );
        write(
            root,
            &format!("{corpus}/parameter/rate.yml"),
            "class: parameter\nlinks:\n  - target: ../model/gravity.yml\n    relationship: parameterises\n    source: shared\n  - target: ./decay.yml\n    relationship: refines\n",
        );
        write(
            root,
            &format!("{corpus}/parameter/decay.yml"),
            "class: parameter\nlinks:\n  - target: ../model/gravity.yml\n    relationship: parameterises\n    source: only-moved\n  - target: ../model/absent.yml\n    relationship: parameterises\n",
        );
        write(
            root,
            &format!("{corpus}/model/gravity.yml"),
            "class: model\nlinks:\n  - target: ../parameter/rate.yml\n    relationship: calibrated-by\n    source: shared\n  - target: ../finding/f.yml\n    relationship: supports\n    source: only-stays\n",
        );
        write(root, &format!("{corpus}/finding/f.yml"), "class: finding\n");
        for entry in ["shared", "only-moved", "only-stays", "unused"] {
            write(
                root,
                &format!(".yidam/catalog/{entry}.md"),
                "---\ntype: paper\n---\n",
            );
        }
        write(
            root,
            ".yidam/decisions/d1.yml",
            "id: d1\nsummary: kept parameter/rate apart from model/gravity\n",
        );
        write(
            root,
            ".yidam/decisions/d2.yml",
            "id: d2\nsummary: nothing\n",
        );
        write(
            root,
            ".yidam/skills/calibrate.md",
            "Read [the rate](../corpus/parameter/rate.yml), then parameter/decay.\n",
        );
        write(
            root,
            ".yidam/bench/questions.yml",
            "version: 1\nquestions:\n  - id: q1\n    cites: [parameter/decay]\n",
        );
        write(
            root,
            ".yidam/intersections/b.toml",
            "[subject]\ncorpus = \".\"\n[[layers]]\ncorpus = \"rules\"\n[layers.classes]\nasset = [\"parameter\", \"model\"]\n[[precedence]]\nover = \"rules:parameter/rate\"\nbecause = \"parameter/rate\"\n",
        );
        t
    }

    fn moved(classes: &[&str]) -> BTreeSet<String> {
        classes.iter().map(|c| c.to_string()).collect()
    }

    #[test]
    fn an_edge_is_counted_once_on_the_side_that_authors_it() {
        let t = fixture();
        let c = cut(
            &Corpus::open(t.path()),
            &moved(&["parameter"]),
            Side::Dependent,
            None,
        );
        // Five links land on a node; the one at `model/absent.yml` lands on none.
        assert_eq!(c.edges.total, 5);
        assert_eq!(c.edges.within_moved, 1);
        assert_eq!(c.edges.within_stays, 1);
        assert_eq!(c.edges.crossing, 3);
        assert_eq!(c.edges.out_of_moved, 2);
        assert_eq!(c.edges.into_moved, 1);
        assert_eq!(
            c.edges.by_relationship,
            [
                RelationshipCount {
                    relationship: "calibrated-by".into(),
                    out_of_moved: 0,
                    into_moved: 1
                },
                RelationshipCount {
                    relationship: "parameterises".into(),
                    out_of_moved: 2,
                    into_moved: 0
                },
            ]
        );
        assert_eq!(c.moved.nodes, 2);
        assert_eq!(c.stays.nodes, 2);
        assert_eq!(
            c.moved.classes,
            [ClassCount {
                class: "parameter".into(),
                nodes: 2,
                leaving: 2,
                arriving: 1
            }]
        );
        let stays: Vec<_> = c.stays.classes.iter().map(|k| k.class.as_str()).collect();
        assert_eq!(stays, ["finding", "model"]);
    }

    #[test]
    fn the_side_that_depends_writes_its_own_edges_and_rewrites_the_others() {
        let t = fixture();
        let corpus = Corpus::open(t.path());
        let c = cut(&corpus, &moved(&["parameter"]), Side::Dependent, None);
        assert_eq!(c.seams.chosen.holder, "new");
        assert_eq!(
            (c.seams.chosen.as_written, c.seams.chosen.rewritten),
            (2, 1)
        );
        assert_eq!(c.seams.chosen.rewritten_share, 0.3333);
        assert_eq!(c.seams.other.r#as, Side::Dependency);
        assert_eq!(c.seams.other.holder, "origin");
        assert_eq!((c.seams.other.as_written, c.seams.other.rewritten), (1, 2));

        // Moving the other two classes is the same cut seen from the far side.
        let c = cut(
            &corpus,
            &moved(&["model", "finding"]),
            Side::Dependent,
            None,
        );
        assert_eq!((c.edges.out_of_moved, c.edges.into_moved), (1, 2));
        assert_eq!(
            (c.seams.chosen.as_written, c.seams.chosen.rewritten),
            (1, 2)
        );
    }

    #[test]
    fn a_source_is_sorted_by_which_side_cites_it() {
        let t = fixture();
        let c = cut(
            &Corpus::open(t.path()),
            &moved(&["parameter"]),
            Side::Dependent,
            None,
        );
        assert_eq!(c.sources.both, [".yidam/catalog/shared.md"]);
        assert_eq!(c.sources.moved_only, [".yidam/catalog/only-moved.md"]);
        assert_eq!(c.sources.stays_only, 1);
        assert_eq!(c.sources.uncited, 1);
    }

    #[test]
    fn a_declaration_crosses_when_its_target_is_on_the_other_side() {
        let t = fixture();
        let c = cut(
            &Corpus::open(t.path()),
            &moved(&["parameter"]),
            Side::Dependent,
            None,
        );
        let got: Vec<_> = c
            .declarations
            .iter()
            .map(|d| {
                (
                    d.class.as_str(),
                    d.relationship.as_str(),
                    d.target.as_str(),
                    d.direction.as_str(),
                    d.side,
                )
            })
            .collect();
        // `parameter refines parameter` and `model supports finding` stay inside a side.
        assert_eq!(
            got,
            [
                ("model", "calibrated-by", "parameter", "out", "stays"),
                ("model", "parameterises", "parameter", "in", "stays"),
                ("parameter", "parameterises", "model", "out", "moved"),
            ]
        );
    }

    #[test]
    fn each_kind_of_file_that_names_a_moved_node_is_listed() {
        let t = fixture();
        let c = cut(
            &Corpus::open(t.path()),
            &moved(&["parameter"]),
            Side::Dependent,
            None,
        );
        let one = |list: &[Naming]| -> (String, Vec<String>, Vec<String>) {
            assert_eq!(list.len(), 1, "{list:?}");
            (
                list[0].file.clone(),
                list[0].nodes.clone(),
                list[0].classes.clone(),
            )
        };
        assert_eq!(
            one(&c.names.decisions),
            (
                ".yidam/decisions/d1.yml".into(),
                vec!["parameter/rate".into()],
                vec![]
            )
        );
        assert_eq!(
            one(&c.names.skills).1,
            ["parameter/decay", "parameter/rate"]
        );
        assert_eq!(one(&c.names.questions).1, ["parameter/decay"]);
        // `rules:parameter/rate` is another corpus's node; `because` names this one's.
        assert_eq!(
            one(&c.names.bindings),
            (
                ".yidam/intersections/b.toml".into(),
                vec!["parameter/rate".into()],
                vec!["parameter".into()]
            )
        );
    }

    #[test]
    fn a_mention_is_a_whole_id() {
        let classes = moved(&["parameter"]);
        let ids = moved(&["parameter/rate", "parameter/sub/deep"]);
        let found = |text: &str| mentions(text, &classes, &ids);
        assert_eq!(found("see parameter/rate."), ["parameter/rate"]);
        assert_eq!(found("../corpus/parameter/rate.yml"), ["parameter/rate"]);
        assert_eq!(found("parameter/sub/deep.yml#L3"), ["parameter/sub/deep"]);
        assert!(found("hyper-parameter/rate").is_empty());
        assert!(found("parameter/rates").is_empty());
        assert!(found("other:parameter/rate").is_empty());
        assert!(found("parameter/absent").is_empty());
    }

    #[test]
    fn into_is_reported_with_whether_it_exists() {
        let t = fixture();
        let corpus = Corpus::open(t.path());
        let there = t.path().join(".yidam");
        let c = cut(
            &corpus,
            &moved(&["parameter"]),
            Side::Dependency,
            Some(&there),
        );
        assert_eq!(c.into_exists, Some(true));
        let c = cut(
            &corpus,
            &moved(&["parameter"]),
            Side::Dependency,
            Some(&t.path().join("absent")),
        );
        assert_eq!(c.into_exists, Some(false));
        let c = cut(&corpus, &moved(&["parameter"]), Side::Dependency, None);
        assert_eq!((c.into, c.into_exists), (None, None));
    }

    #[test]
    fn an_unknown_class_and_every_class_are_refused_with_the_count() {
        let defined = moved(&["parameter", "model", "finding"]);
        let named =
            |names: &[&str]| -> Vec<String> { names.iter().map(|n| n.to_string()).collect() };
        let e = classes_to_move(&defined, &named(&["parameter", "modle", "nope"])).unwrap_err();
        let said = e.to_string();
        assert!(said.starts_with("2 of the 3 class(es) named are not in this corpus: modle, nope"));
        let e = classes_to_move(&defined, &named(&["model", "finding", "parameter"])).unwrap_err();
        assert!(e
            .to_string()
            .starts_with("all 3 classes of this corpus are named"));
        // A class named twice is one class.
        let ok = classes_to_move(&defined, &named(&["model", "model"])).unwrap();
        assert_eq!(ok, moved(&["model"]));
    }

    #[test]
    fn the_text_says_what_the_report_holds() {
        let t = fixture();
        let c = cut(
            &Corpus::open(t.path()),
            &moved(&["parameter"]),
            Side::Dependent,
            None,
        );
        let text = render(&c);
        for line in [
            "tonpa split --dry-run: parameter --as dependent (nothing written)",
            "moves: 2 nodes in 1 class",
            "stays: 2 nodes in 2 classes",
            "edges: 5 between nodes. 1 inside the moved part, 1 inside the rest, 3 crossing",
            "sources: 1 cited from both sides, 1 from the moved part only, 1 from the rest only, 1 uncited",
            "declarations: 3 class edge declarations name a class on the other side",
            "names a moved node: 1 decision, 1 skill, 1 bench set, 1 binding",
            "seams: --as dependent: the new corpus holds the seams. 2 written as they are, 1 rewritten from the far end (33.3% of the crossing edges)",
            "  the other way, --as dependency: the origin holds the seams. 1 written as they are, 2 rewritten from the far end (66.7% of the crossing edges)",
        ] {
            assert!(text.lines().any(|l| l == line), "no line {line:?} in:\n{text}");
        }
    }
}
