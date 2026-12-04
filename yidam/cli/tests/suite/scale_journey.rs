//! One journey at scale: the first-run journey's `lint`, `regen`, `query` and `export`, over a
//! corpus of four thousand nodes (#2144, part of #2138).
//!
//! Every example is between 6 and 13 nodes, so every other journey runs at that size and a
//! cost that grows with the corpus, or a hand-off that only breaks on a large one, has no test
//! that goes over it. The corpus here is the one `yidam bench --scaling` measures: the same
//! generator, with the same committed parameters (`src/cmd/bench/scaling.toml`), reached
//! through the library's hidden re-export. `--scaling` keeps its corpora in memory, as a graph
//! and a per-node size, so this test writes the graph out as a directory of nodes and
//! ontologies. The generator is not copied: the shape of the corpus is its, and only the
//! rendering to YAML is here.
//!
//! Tagged `full`, by the name. It is skipped in `ci (cli)` and run by `cli-full`.
//!
//! The counts asserted are the ones the generator's output implies: nodes per class, edges per
//! node, and the number of results a query over one relationship must return. The wall-clock
//! bound is generous by design. It is for a step that has gone from seconds to minutes, not
//! for a slowdown of tens of per cent.

use crate::common;
use common::journey::{Journey, Scratch};

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The steps of the journey must finish inside this. Measured at 32s on an M-series laptop
/// with the 4096 nodes in the config, so this is ten times that: room for a runner a third as
/// fast and an instrumented build, and still short of what a quadratic step would take.
const BOUND: std::time::Duration = std::time::Duration::from_secs(300);

/// The ontology of class `c`: one outgoing edge for each relationship its nodes author.
fn ontology(corpus: &yidam::SynthCorpus, class: usize) -> String {
    let mut edges = BTreeSet::new();
    for node in corpus.nodes.iter().filter(|n| n.class == class) {
        for (target, relationship) in &node.out {
            edges.insert((*relationship, corpus.nodes[*target].class));
        }
    }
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

/// The node at `index`, with its class link and each edge the generator drew for it.
fn node(corpus: &yidam::SynthCorpus, index: usize) -> String {
    let n = &corpus.nodes[index];
    let mut text = format!(
        "class: c{class}\nlabel: Node {index}\ndescription: |\n  Generated node {index}. \
         [inference]\nproperties:\n  claim_tag: inference\nlinks:\n  - target: ../c{class}.ont.yml\n    \
         relationship: instance-of\n",
        class = n.class
    );
    for (target, relationship) in &n.out {
        let _ = write!(
            text,
            "  - target: ../c{}/n{target}.yml\n    relationship: r{relationship}\n",
            corpus.nodes[*target].class
        );
    }
    text
}

#[test]
fn journey_full_a_corpus_of_thousands_lints_regenerates_queries_and_exports() {
    let config = yidam::scaling_config().unwrap();
    let size = *config.sizes.iter().max().unwrap();
    let corpus = yidam::generate_scaling_corpus(&config, size);
    let classes = corpus.class_sizes.len();
    let edges: usize = corpus.nodes.iter().map(|n| n.out.len()).sum();
    assert!(
        size >= 2000,
        "a few thousand nodes, and the config says {size}"
    );

    let mut j = Journey::over(
        Scratch::empty(),
        &format!("a generated corpus of {size} nodes in {classes} classes"),
    );
    j.git(&["init", "-q", "-b", "main"]);
    j.git(&["config", "user.name", "Scale"]);
    j.git(&["config", "user.email", "scale@example.invalid"]);
    let names: Vec<String> = (0..classes).map(|c| format!("c{c}")).collect();
    let mut init = vec!["init"];
    for name in &names {
        init.extend(["--class", name]);
    }
    j.ok(&init);
    j.act(
        "write the generated corpus out as nodes and ontologies",
        |root| {
            for class in 0..classes {
                write(
                    root,
                    &format!(".yidam/corpus/c{class}.ont.yml"),
                    &ontology(&corpus, class),
                );
            }
            for index in 0..size {
                write(
                    root,
                    &format!(".yidam/corpus/c{}/n{index}.yml", corpus.nodes[index].class),
                    &node(&corpus, index),
                );
            }
        },
    );
    j.ok(&["graph-check"]);
    j.git(&["add", "-A"]);
    j.git(&["commit", "-q", "-m", "genesis: a generated corpus"]);

    j.ok(&["lint"]);

    j.ok(&["regen"]);
    j.ok(&["regen", "--check"]);

    // One relationship the generator drew, and the nodes it pointed at: the query must return
    // each of them, once.
    let relationship = corpus.nodes.iter().find_map(|n| n.out.first()).unwrap().1;
    let class = corpus
        .nodes
        .iter()
        .find(|n| n.out.iter().any(|(_, r)| *r == relationship))
        .unwrap()
        .class;
    let targets: BTreeSet<usize> = corpus
        .nodes
        .iter()
        .flat_map(|n| n.out.iter())
        .filter(|(_, r)| *r == relationship)
        .map(|(t, _)| *t)
        .collect();
    let target_class = corpus.nodes[*targets.iter().next().unwrap()].class;
    let query = format!("c{class} -r{relationship}-> c{target_class}");
    let r = j.ok(&["query", &query]);
    let wanted: BTreeSet<String> = targets
        .iter()
        .map(|t| format!("c{}/n{t}.yml", corpus.nodes[*t].class))
        .collect();
    let found: BTreeSet<String> = r
        .stdout
        .lines()
        .filter_map(|l| l.rsplit_once("(")?.1.strip_suffix(".yml)"))
        .map(|l| format!("{l}.yml"))
        .collect();
    j.expect(
        r.stdout.contains(&format!("{} result(s)", wanted.len())) && found == wanted,
        &format!(
            "`{query}` reaches the {} nodes the generator pointed `r{relationship}` at, and no \
             others",
            wanted.len()
        ),
    );

    // Every generated node is in the export once, and carries the links the generator drew for
    // it, plus the one to its class.
    let r = j.ok(&["export", "--format", "llms"]);
    let mut headings = 0;
    let mut links = 0;
    let mut in_node = false;
    for line in r.stdout.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            in_node = h.contains("/n");
            headings += usize::from(in_node);
        } else if in_node {
            if let Some(l) = line.strip_prefix("Links: ") {
                links += l.matches("[[").count();
            }
        }
    }
    j.expect(
        headings == size,
        &format!("the export carries every node once: {headings} headings for {size} nodes"),
    );
    j.expect(
        links == edges + size,
        &format!(
            "the export names each edge the generator drew and each node's class: {links} links \
             for {edges} edges and {size} nodes"
        ),
    );

    let total: std::time::Duration = j.steps().iter().map(|s| s.took).sum();
    j.expect(
        total < BOUND,
        &format!("the journey's steps took {total:?}, over the {BOUND:?} bound"),
    );
}
