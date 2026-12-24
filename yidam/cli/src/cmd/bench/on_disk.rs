//! `yidam bench --scaling --write` — a generated corpus as a repository on disk (#2684).
//!
//! `--scaling` keeps its corpora in memory, because both of its arms are arithmetic over a
//! graph. A command cannot run over a graph in memory, so nothing measured `lint`, `query` or
//! `show` at a size where a loop over sources × nodes is visible. This writes the same
//! generator's graph out as the thing those commands read: ontologies, nodes, a catalog and a
//! git history.
//!
//! What is written is named in `scaling.toml`, one `[[on_disk.corpora]]` row each, and there
//! is no flag for a node count. The reason is that file's own: a benchmark whose generator can
//! be retuned at the command line is measuring the tuner, and two runs that say `16k` have to
//! have measured the same repository.
//!
//! # The shape beyond the graph
//!
//! - **Schema.** A row says how many edges a class declares and how many names they share.
//! - **Classes.** A row's class count need not be the twelve the share vector has. See
//!   [`class_sizes`].
//! - **Sources.** Each node cites one catalog entry, in rotation, so every entry is cited.
//! - **Node size.** Prose is added until the file reaches `node_chars`. A node whose links
//!   alone pass it is left as it is, which at 400 is most of them; the manifest reports the mean
//!   that was written.
//! - **History.** The first commit is the ontologies and the catalog, the second is every
//!   node, and each one after it settles the next few nodes from `open` to `inference`. The
//!   last commit's tree does not depend on how many there are, so two rows that differ only
//!   in `commits` differ only in history.

use anyhow::{bail, Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use super::scaling::{allocate, grow, Rng, ScalingConfig, Schema, SynthCorpus};

/// The `[on_disk]` table of `scaling.toml`.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct OnDisk {
    /// Nodes each commit after the second settles.
    pub revised_per_commit: usize,
    pub corpora: Vec<CorpusSpec>,
}

/// One corpus `--write` can produce.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct CorpusSpec {
    /// What the row is measured for: `table`, `schema`, `size`, `history`, `check` or `journey`.
    /// Selects a group of rows wherever a name selects one.
    pub set: String,
    pub name: String,
    pub nodes: usize,
    pub classes: usize,
    /// Edges each class may declare. It declares the ones its nodes went on to use.
    pub edges_per_class: usize,
    /// Relationship names in the whole corpus, however many classes share them.
    pub relationships: usize,
    pub sources: usize,
    pub node_chars: usize,
    pub commits: usize,
}

/// One corpus as it was written, and the arguments to measure a command over it with.
#[derive(Debug, serde::Serialize)]
pub struct WrittenCorpus {
    #[serde(flatten)]
    pub spec: CorpusSpec,
    pub dir: String,
    pub edges: usize,
    /// The mean node file, which `node_chars` is the floor of.
    pub mean_node_chars: usize,
    /// A one-hop query over the relationship and pair of classes that reach the most nodes.
    pub query: String,
    /// How many nodes that query must return.
    pub query_results: usize,
    /// A node to `show`: the last one written.
    pub node: String,
}

#[derive(Debug, serde::Serialize)]
pub struct WriteReport {
    pub source: String,
    pub mean_out_degree: f64,
    pub seed: u64,
    pub corpora: Vec<WrittenCorpus>,
}

impl OnDisk {
    /// The rows `named` selects: a set's, or the one corpus with that name.
    pub fn select(&self, named: &str) -> Result<Vec<&CorpusSpec>> {
        let rows: Vec<&CorpusSpec> = self
            .corpora
            .iter()
            .filter(|c| c.set == named || c.name == named)
            .collect();
        if rows.is_empty() {
            let sets: BTreeSet<&str> = self.corpora.iter().map(|c| c.set.as_str()).collect();
            let names: Vec<&str> = self.corpora.iter().map(|c| c.name.as_str()).collect();
            bail!(
                "no generated corpus or set is named `{named}`. The sets are {}, and the \
                 corpora are {}",
                sets.into_iter().collect::<Vec<_>>().join(", "),
                names.join(", ")
            );
        }
        Ok(rows)
    }
}

/// Node counts for `classes` classes.
///
/// Twelve is the committed share vector. Another count has no measured distribution to use, so
/// a class's share is one over its rank: a few large classes and a long tail of small ones,
/// smallest first, as the vector is.
///
/// `allocate` drops a class it can give no node to, and is right to where the class count is a
/// result. Here it is the parameter being measured, so when any is dropped every class is given
/// one node first and the shares divide the rest.
pub fn class_sizes(measured: &[f64], classes: usize, nodes: usize) -> Vec<usize> {
    let shares: Vec<f64> = if classes == measured.len() {
        measured.to_vec()
    } else {
        (1..=classes).rev().map(|rank| 1.0 / rank as f64).collect()
    };
    let sizes = allocate(&shares, nodes);
    if sizes.len() == classes {
        return sizes;
    }
    // `allocate` hands back a shorter vector when it drops a class, so the shares are dealt
    // here and nothing is dropped: cumulative rounding, which spends the remainder exactly.
    let total: f64 = shares.iter().sum();
    let rest = (nodes - classes) as f64;
    let (mut sum, mut dealt) = (0.0, 0usize);
    shares
        .iter()
        .map(|share| {
            sum += share;
            let upto = (sum / total * rest).round() as usize;
            let size = 1 + upto - dealt;
            dealt = upto;
            size
        })
        .collect()
}

impl CorpusSpec {
    /// Why this row cannot be generated, if it cannot.
    fn refusal(&self, revised_per_commit: usize) -> Option<String> {
        let revised = self.commits.saturating_sub(2) * revised_per_commit;
        if self.classes == 0 || self.nodes < self.classes {
            Some(format!(
                "{} classes over {} nodes leaves a class with none",
                self.classes, self.nodes
            ))
        } else if self.sources == 0 || self.nodes < self.sources {
            Some(format!(
                "{} sources over {} nodes at one citation each leaves a source uncited",
                self.sources, self.nodes
            ))
        } else if self.edges_per_class == 0 || self.relationships == 0 {
            Some("a class with no edge to declare leaves its nodes linking to nothing".to_string())
        } else if self.commits < 2 {
            Some("a corpus takes two commits: its ontologies, then its nodes".to_string())
        } else if revised > self.nodes {
            Some(format!(
                "{} commits settle {revised} nodes and it has {}",
                self.commits, self.nodes
            ))
        } else {
            None
        }
    }

    /// The graph this row's files are written from.
    ///
    /// Seeded by the class count and not the node count. Which classes link to which is the
    /// first thing drawn, so rows with the same classes have the same ontology at every size.
    /// Seeded by size, the widest hop landed on 498 nodes at 4,000 and on 3,081 at 16,000, and
    /// the sweep compared two different questions.
    pub fn graph(&self, config: &ScalingConfig) -> SynthCorpus {
        let sizes = class_sizes(&config.class_shares, self.classes, self.nodes);
        let schema = Schema {
            edges_per_class: self.edges_per_class,
            relationships: self.relationships,
        };
        grow(config, sizes, schema, config.seed ^ self.classes as u64)
    }

    /// Write the corpus into `dir`, which must be empty or absent, as a git repository.
    pub fn write(&self, config: &ScalingConfig, dir: &Path) -> Result<WrittenCorpus> {
        if let Some(why) = self.refusal(config.on_disk.revised_per_commit) {
            bail!("the corpus `{}` cannot be generated: {why}", self.name);
        }
        let occupied = std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some());
        if occupied {
            bail!(
                "{} is not empty, and a generated corpus is written only where there is nothing",
                dir.display()
            );
        }
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        let graph = self.graph(config);
        let history = History::begin(dir)?;

        let agents = crate::cmd::init::agents_file();
        put(dir, &agents.rel, &agents.body)?;
        let edges = declared(&graph);
        for (class, declared) in edges.iter().enumerate() {
            put(dir, &ontology_path(class), &ontology(class, declared))?;
        }
        for source in 0..self.sources {
            put(dir, &source_path(source), &catalog_entry(source))?;
        }
        history.commit(&["-A"], "genesis: a generated corpus")?;

        let per = config.on_disk.revised_per_commit;
        let drafts = (self.commits - 2) * per;
        let mut chars = 0;
        for index in 0..self.nodes {
            let text = self.node(config, &graph, index, index < drafts);
            chars += text.len();
            put(dir, &node_path(&graph, index), &text)?;
        }
        history.commit(&["-A"], &format!("establish: {} nodes", self.nodes))?;

        for first in (0..drafts).step_by(per.max(1)) {
            let mut paths = Vec::with_capacity(per);
            for index in first..first + per {
                let path = node_path(&graph, index);
                put(dir, &path, &self.node(config, &graph, index, false))?;
                paths.push(path);
            }
            let subject = format!("revise: settle nodes {first} to {}", first + per - 1);
            let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
            history.commit(&paths, &subject)?;
        }
        history.pack()?;

        let Some(hop) = widest_hop(&graph) else {
            bail!("the corpus `{}` drew no edges to query", self.name);
        };
        Ok(WrittenCorpus {
            dir: dir.display().to_string(),
            edges: graph.nodes.iter().map(|n| n.out.len()).sum(),
            mean_node_chars: chars / self.nodes,
            query: format!("c{} -r{}-> c{}", hop.from, hop.relationship, hop.to),
            query_results: hop.targets.len(),
            node: format!("c{}/n{}", self.classes - 1, self.nodes - 1),
            spec: self.clone(),
        })
    }

    /// The text of node `index`: its class link, its drawn edges, its citation, and prose up
    /// to `node_chars`. A draft is what the node said before a later commit settled it.
    fn node(
        &self,
        config: &ScalingConfig,
        graph: &SynthCorpus,
        index: usize,
        draft: bool,
    ) -> String {
        let node = &graph.nodes[index];
        let tag = if draft { "open" } else { "inference" };
        let mut tail = format!(
            "properties:\n  claim_tag: {tag}\nlinks:\n  - target: ../c{}.ont.yml\n    \
             relationship: instance-of\n",
            node.class
        );
        for (target, relationship) in &node.out {
            let _ = write!(
                tail,
                "  - target: ../c{}/n{target}.yml\n    relationship: r{relationship}\n",
                graph.nodes[*target].class
            );
        }
        let _ = write!(
            tail,
            "  - target: ../../catalog/s{}.md\n    relationship: sourced-from\n",
            index % self.sources
        );
        let mut text = format!(
            "class: c{}\nlabel: Node {index}\ndescription: |\n  Generated node {index}. [{tag}]\n",
            node.class
        );
        let mut rng = Rng::new(config.seed ^ (index as u64).wrapping_mul(0x9e37_79b9));
        while text.len() + tail.len() < self.node_chars {
            let room = self.node_chars - text.len() - tail.len();
            text.push_str(&paragraph(&mut rng, tag, room));
        }
        text.push_str(&tail);
        text
    }
}

/// Words for generated prose. Its content is not measured by anything; what is measured is a
/// file of a real size that a tokenizer finds ordinary words in.
const WORDS: &[&str] = &[
    "the",
    "record",
    "shows",
    "a",
    "reach",
    "below",
    "gate",
    "where",
    "flow",
    "is",
    "held",
    "by",
    "an",
    "operating",
    "rule",
    "and",
    "each",
    "station",
    "reports",
    "value",
    "that",
    "differs",
    "from",
    "its",
    "neighbour",
    "after",
    "storm",
    "with",
    "no",
    "stated",
    "cause",
    "in",
    "season",
];

/// One blank line and one tagged paragraph of about `room` characters, or about 500 when there
/// is room for more than one.
fn paragraph(rng: &mut Rng, tag: &str, room: usize) -> String {
    let mut out = String::from("\n ");
    let mut column = 1;
    let target = room.min(500).saturating_sub(tag.len() + 5);
    while out.len() < target.max(8) {
        let word = WORDS[rng.below(WORDS.len())];
        if column + word.len() > 88 {
            out.push_str("\n ");
            column = 1;
        }
        out.push(' ');
        out.push_str(word);
        column += word.len() + 1;
    }
    let _ = writeln!(out, ". [{tag}]");
    out
}

/// For each class, the `(relationship, target class)` pairs its nodes author.
fn declared(graph: &SynthCorpus) -> Vec<BTreeSet<(usize, usize)>> {
    let mut out = vec![BTreeSet::new(); graph.class_sizes.len()];
    for node in &graph.nodes {
        for (target, relationship) in &node.out {
            out[node.class].insert((*relationship, graph.nodes[*target].class));
        }
    }
    out
}

fn ontology(class: usize, edges: &BTreeSet<(usize, usize)>) -> String {
    let mut text = format!(
        "class: c{class}\nlabel: Class {class}\ndescription: A generated class.\nproperties:\n  - \
         name: claim_tag\n    type: claim\n    description: Evidence standing.\n"
    );
    if !edges.is_empty() {
        text.push_str("edges:\n");
    }
    for (relationship, target) in edges {
        let _ = write!(
            text,
            "  - relationship: r{relationship}\n    target: c{target}\n    direction: out\n    \
             description: Generated relationship {relationship}.\n"
        );
    }
    text
}

fn catalog_entry(source: usize) -> String {
    format!(
        "---\nname: Source {source}\ndescription: A generated source.\ntype: document\n\
         obtained: true\nlocation:\n  - kind: url\n    value: \
         https://example.invalid/source/{source}\n    description: Where a real source would \
         be.\n---\n\n# Source {source}\n\nA generated catalog entry.\n"
    )
}

fn ontology_path(class: usize) -> String {
    format!(".yidam/corpus/c{class}.ont.yml")
}

fn source_path(source: usize) -> String {
    format!(".yidam/catalog/s{source}.md")
}

fn node_path(graph: &SynthCorpus, index: usize) -> String {
    format!(".yidam/corpus/c{}/n{index}.yml", graph.nodes[index].class)
}

fn put(dir: &Path, rel: &str, text: &str) -> Result<()> {
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))
}

struct Hop {
    from: usize,
    relationship: usize,
    to: usize,
    targets: BTreeSet<usize>,
}

/// The hop that reaches the most nodes. A hop pays for each edge it matches and again for each
/// node it lands on, so the one to measure is the widest the corpus has and not whichever the
/// first node happened to draw. It is a relationship between two classes, since classes may
/// share a relationship name.
fn widest_hop(graph: &SynthCorpus) -> Option<Hop> {
    let mut hops: BTreeMap<(usize, usize, usize), BTreeSet<usize>> = BTreeMap::new();
    for node in &graph.nodes {
        for (target, relationship) in &node.out {
            hops.entry((*relationship, node.class, graph.nodes[*target].class))
                .or_default()
                .insert(*target);
        }
    }
    let ((relationship, from, to), targets) =
        hops.into_iter().max_by_key(|(_, targets)| targets.len())?;
    Some(Hop {
        from,
        relationship,
        to,
        targets,
    })
}

/// The generated repository's git side.
///
/// Every commit has a fixed author and a date derived from its position, so the same row gives
/// the same hashes. Automatic maintenance is off, since it would start a repack behind the
/// first command measured.
struct History {
    root: PathBuf,
    made: std::cell::Cell<u64>,
}

impl History {
    fn begin(dir: &Path) -> Result<Self> {
        let git = |args: &[&str]| crate::git::Git::new(dir).args(args).run();
        git(&["init", "-q", "-b", "main"])?;
        for (key, value) in [
            ("user.name", "Scale"),
            ("user.email", "scale@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
            ("gc.auto", "0"),
            ("maintenance.auto", "false"),
        ] {
            git(&["config", key, value])?;
        }
        Ok(Self {
            root: dir.to_path_buf(),
            made: std::cell::Cell::new(0),
        })
    }

    /// Stage `what` — paths, or `-A` — and commit it.
    fn commit(&self, what: &[&str], subject: &str) -> Result<()> {
        crate::git::Git::new(&self.root)
            .arg("add")
            .args(what)
            .run()?;
        // 2026-01-01T00:00:00Z, and an hour for each commit before this one.
        let date = format!("{} +0000", 1_767_225_600 + 3_600 * self.made.get());
        self.made.set(self.made.get() + 1);
        crate::git::Git::new(&self.root)
            .args(["commit", "-q", "-m", subject])
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .run()
            .map(|_| ())
    }

    /// One pack, as a clone has. Tens of thousands of loose objects are how the writer left the
    /// repository and not a property of a corpus that size.
    fn pack(&self) -> Result<()> {
        crate::git::Git::new(&self.root)
            .args(["repack", "-a", "-d", "-q"])
            .run()
            .map(|_| ())
    }
}

/// Write every corpus `named` selects, each into its own directory under `dir`.
pub fn run(dir: &Path, named: &str) -> Result<WriteReport> {
    let config = super::scaling::config()?;
    let mut corpora = Vec::new();
    for spec in config.on_disk.select(named)? {
        corpora.push(spec.write(&config, &dir.join(&spec.name))?);
    }
    Ok(WriteReport {
        source: config.source,
        mean_out_degree: config.mean_out_degree,
        seed: config.seed,
        corpora,
    })
}

pub fn render(report: &WriteReport) -> String {
    let mut out = format!(
        "generated corpora — parameters from {}\n  mean out-degree {:.2}  seed {}\n\n\
         {:<16} {:>7} {:>8} {:>8} {:>11} {:>8} {:>8}\n",
        report.source,
        report.mean_out_degree,
        report.seed,
        "corpus",
        "nodes",
        "classes",
        "sources",
        "chars/node",
        "commits",
        "edges",
    );
    for c in &report.corpora {
        let _ = writeln!(
            out,
            "{:<16} {:>7} {:>8} {:>8} {:>11} {:>8} {:>8}",
            c.spec.name,
            c.spec.nodes,
            c.spec.classes,
            c.spec.sources,
            c.mean_node_chars,
            c.spec.commits,
            c.edges
        );
    }
    for c in &report.corpora {
        let _ = write!(
            out,
            "\n{}\n  yidam query '{}'   # {} result(s)\n  yidam show {}\n",
            c.dir, c.query, c.query_results, c.node
        );
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::bench::scaling;

    fn tiny() -> CorpusSpec {
        let config = scaling::config().unwrap();
        config.on_disk.select("tiny").unwrap()[0].clone()
    }

    fn head(dir: &Path, rev: &str) -> String {
        crate::git::Git::new(dir)
            .arg("rev-parse")
            .rev(rev)
            .run()
            .unwrap()
            .lines()
            .last()
            .unwrap()
            .to_string()
    }

    /// The two class rows are the same count of classes as each other and unlike in one thing:
    /// how many declarations one relationship name gathers. That is what `lint` pays for.
    #[test]
    fn the_dense_schema_puts_every_declaration_under_one_name() {
        let config = scaling::config().unwrap();
        let declarations = |name: &str| {
            let graph = config.on_disk.select(name).unwrap()[0].graph(&config);
            let mut by_name: BTreeMap<usize, usize> = BTreeMap::new();
            for (relationship, _) in declared(&graph).into_iter().flatten() {
                *by_name.entry(relationship).or_default() += 1;
            }
            (by_name.len(), by_name.values().copied().max().unwrap())
        };
        let (names, most) = declarations("16k-classes");
        assert!(names == 1 && most > 40_000, "{names} names, {most}");
        let (names, most) = declarations("16k-classes-sparse");
        assert!(names == 36 && most < 200, "{names} names, {most}");
    }

    /// Every committed row, since a run that reaches the fifth of five and refuses it has
    /// spent the first four.
    #[test]
    fn every_committed_corpus_can_be_generated_and_has_a_name_of_its_own() {
        let on_disk = scaling::config().unwrap().on_disk;
        let mut names = BTreeSet::new();
        for spec in &on_disk.corpora {
            assert_eq!(spec.refusal(on_disk.revised_per_commit), None, "{spec:?}");
            assert!(names.insert(&spec.name), "`{}` is two rows", spec.name);
        }
        for spec in &on_disk.corpora {
            assert!(
                !names.contains(&spec.set),
                "`{}` is a set and a row",
                spec.set
            );
        }
    }

    #[test]
    fn a_row_that_would_leave_something_empty_is_refused() {
        let refused = |edit: fn(&mut CorpusSpec)| {
            let mut spec = tiny();
            edit(&mut spec);
            spec.refusal(8).is_some()
        };
        assert!(!refused(|_| {}));
        assert!(refused(|s| s.classes = 65));
        assert!(refused(|s| s.classes = 0));
        assert!(refused(|s| s.sources = 65));
        assert!(refused(|s| s.sources = 0));
        assert!(refused(|s| s.edges_per_class = 0));
        assert!(refused(|s| s.relationships = 0));
        assert!(refused(|s| s.commits = 1));
        assert!(refused(|s| s.commits = 11));
    }

    #[test]
    fn a_class_count_is_met_exactly_and_twelve_is_the_vector_itself() {
        let shares = scaling::config().unwrap().class_shares;
        assert_eq!(class_sizes(&shares, 12, 4096), allocate(&shares, 4096));
        for (classes, nodes) in [
            (12, 12),
            (16, 64),
            (2000, 2000),
            (2000, 4096),
            (2000, 16_000),
        ] {
            let sizes = class_sizes(&shares, classes, nodes);
            assert_eq!(sizes.len(), classes, "{classes} over {nodes}");
            assert_eq!(sizes.iter().sum::<usize>(), nodes, "{classes} over {nodes}");
            assert!(sizes.iter().all(|s| *s > 0), "{classes} over {nodes}");
        }
    }

    /// A sweep over nodes asks one question at each size, and its answer grows with the corpus.
    #[test]
    fn rows_that_differ_in_nodes_share_an_ontology_and_a_widest_hop() {
        let config = scaling::config().unwrap();
        let hop = |name: &str| {
            let spec = config.on_disk.select(name).unwrap()[0];
            let hop = widest_hop(&spec.graph(&config)).unwrap();
            ((hop.from, hop.relationship, hop.to), hop.targets.len())
        };
        let (small, large) = (hop("4k"), hop("16k"));
        assert_eq!(small.0, large.0);
        let growth = large.1 as f64 / small.1 as f64;
        assert!((3.5..4.5).contains(&growth), "{small:?} to {large:?}");
    }

    /// The same row is the same repository, and `commits` changes how it got there and not
    /// what is there. Without the second, `4k-history` against `4k` would compare two corpora.
    #[test]
    fn a_row_writes_the_same_hashes_twice_and_the_same_tree_at_any_commit_count() {
        let config = scaling::config().unwrap();
        let (a, b, short) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        tiny().write(&config, a.path()).unwrap();
        tiny().write(&config, b.path()).unwrap();
        let two = CorpusSpec {
            commits: 2,
            ..tiny()
        };
        two.write(&config, short.path()).unwrap();
        assert_eq!(head(a.path(), "HEAD"), head(b.path(), "HEAD"));
        assert_eq!(
            head(a.path(), "HEAD^{tree}"),
            head(short.path(), "HEAD^{tree}")
        );
        let commits = |dir: &Path| {
            let count = crate::git::Git::new(dir).args(["rev-list", "--count", "HEAD"]);
            count.run().unwrap()
        };
        assert_eq!(commits(a.path()), "6");
        assert_eq!(commits(short.path()), "2");
    }

    #[test]
    fn a_node_reaches_the_size_asked_for_and_the_manifest_reports_what_was_written() {
        let config = scaling::config().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let wrote = tiny().write(&config, dir.path()).unwrap();
        assert!(
            (5900..6000).contains(&wrote.mean_node_chars),
            "{}",
            wrote.mean_node_chars
        );
        assert!(dir.path().join(".yidam/catalog/s7.md").exists());
        assert!(!dir.path().join(".yidam/catalog/s8.md").exists());
        assert!(dir
            .path()
            .join(format!(".yidam/corpus/{}.yml", wrote.node))
            .exists());
    }

    /// It commits with `add -A`, so writing beside somebody's files would commit them.
    #[test]
    fn a_directory_with_anything_in_it_is_refused_and_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("notes.txt"), "mine").unwrap();
        let config = scaling::config().unwrap();
        let refused = tiny().write(&config, dir.path()).unwrap_err();
        assert!(refused.to_string().contains("not empty"), "{refused}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn an_unknown_name_is_answered_with_the_names_there_are() {
        let on_disk = scaling::config().unwrap().on_disk;
        let refused = on_disk.select("40k").unwrap_err().to_string();
        assert!(
            refused.contains("table") && refused.contains("16k-classes"),
            "{refused}"
        );
        assert_eq!(on_disk.select("table").unwrap().len(), 5);
    }
}
