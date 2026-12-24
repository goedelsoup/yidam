//! Journeys at scale: the commands of the first-run journey, over generated corpora of
//! thousands of nodes, classes and sources (#2144, #2684).
//!
//! Every example is between 6 and 13 nodes, so every other journey runs at that size and a
//! cost that grows with the corpus, or a hand-off that only breaks on a large one, has no test
//! that goes over it. The corpora here are the ones `yidam bench --scaling --write` writes, by
//! the same code and from rows of the same committed file (`src/cmd/bench/scaling.toml`).
//!
//! # One journey an axis
//!
//! | Journey | Corpus | What it can see |
//! |---|---|---|
//! | the whole route | `journey-nodes` | a hand-off that breaks on thousands of nodes |
//! | classes | `journey-classes` | a loop over classes × nodes |
//! | sources | `journey-sources` | a loop over sources × nodes |
//! | the largest | `16k` | a step quadratic in nodes, at a size of #2684's table |
//!
//! They are separate tests because nextest runs them side by side and stops any one at its
//! own limit.
//!
//! # The bounds
//!
//! Each step has one, in **CPU time as a multiple of what `status` took over the same corpus in
//! the same journey**. `status` is close to the bare load every command starts with, so the
//! multiple says how much a command adds to it.
//!
//! The one bound this replaced was 300 s of wall clock over a whole journey. It failed on a
//! busy laptop and passed a query that had gone quadratic. With other builds running, `status`
//! has been measured at eight times its quiet wall time and at twice its quiet CPU time. The
//! doubling falls on every step alike, which is why the bound is a ratio and not in seconds.
//!
//! `status` has nothing to be a multiple of, so it has a ceiling in seconds.
//!
//! What was measured is beside each multiple below.
//!
//! Tagged `full`, by the name. They are skipped in `ci (cli)` and run by `cli-full`.
//!
//! The counts asserted are the ones the generator's graph implies: nodes per class, edges per
//! node, and the number of results a query over one relationship must return.

use crate::common;
use common::journey::{Journey, Scratch};
use common::Run;

use std::collections::BTreeSet;
use std::time::Duration;

/// A step's name and the most `status`es of CPU it may take.
type Bounds = &'static [(&'static str, f64)];

/// The most CPU `status` itself may take over 4,096 nodes, and over 16,000. Ten times what a
/// debug build took on an M-series laptop, 6 s and 19 s.
const STATUS_4K: Duration = Duration::from_secs(60);
const STATUS_16K: Duration = Duration::from_secs(190);

// Each multiple below is about twice the one measured, which stands beside it: a debug build on
// an M-series laptop, one journey at a time, December 2026, before #2685. They hold the slow
// paths where they are and do not say that they are acceptable. #2685 removes four of them, and
// is what should bring these down:
//
// - `query` in `LARGEST`. It is the quadratic step, and `CLASSES` shows what is left without
//   it: a query that reaches five nodes costs 0.31. A bound of 2 would then fail on today's.
// - `lint` in `SOURCES`, to the `NODES` bound. The difference is the sources × nodes loop.
// - `lint` in `CLASSES`, held to the `NODES` bound already. At 4,096 nodes the class effect is
//   too small to see here; `mise run bench-commands` shows it at 16,000.
// - `show`, in all three. It reads one node and costs a whole load and more.
const NODES: Bounds = &[
    ("graph-check", 0.5), // 0.16
    ("lint", 7.0),        // 3.5
    ("query", 3.0),       // 1.5
    ("show", 2.5),        // 1.1
    ("regen", 5.0),       // 2.3
    ("export", 11.0),     // 5.4
];
const CLASSES: Bounds = &[
    ("lint", 7.0),  // 3.4
    ("query", 1.0), // 0.31
    ("show", 4.0),  // 2.0
    ("regen", 5.5), // 2.7
];
const SOURCES: Bounds = &[
    ("lint", 12.0), // 6.0
    ("query", 3.0), // 1.4
    ("show", 8.0),  // 3.8
    ("regen", 5.0), // 2.5
];
const LARGEST: Bounds = &[
    ("lint", 8.0),   // 4.0
    ("query", 13.0), // 6.7
];

/// A journey over one generated corpus, and the graph the corpus was written from.
struct Scale {
    j: Journey,
    graph: yidam::SynthCorpus,
    wrote: yidam::WrittenScalingCorpus,
    status: Duration,
    bounds: Bounds,
    /// Each bounded step's multiple, for the line a passing journey prints.
    took: Vec<String>,
}

impl Scale {
    fn over(name: &str, ceiling: Duration, bounds: Bounds) -> Self {
        let config = yidam::scaling_config().unwrap();
        let spec = config.on_disk.select(name).unwrap()[0].clone();
        assert!(spec.nodes >= 4000, "{} nodes is not a scale", spec.nodes);
        let mut j = Journey::over(
            Scratch::empty(),
            &format!(
                "a generated corpus of {} nodes, {} classes and {} sources",
                spec.nodes, spec.classes, spec.sources
            ),
        );
        let graph = spec.graph(&config);
        let wrote = j.act("write the generated corpus as a repository", |root| {
            spec.write(&config, root).unwrap()
        });
        // Twice, and the slower: one run that landed in a quiet moment would tighten every
        // bound below it.
        let first = j.ok_cpu(&["status"]).1;
        let status = j.ok_cpu(&["status"]).1.max(first);
        j.expect(
            status < ceiling,
            &format!("`status` took {status:?} of CPU, over its {ceiling:?} ceiling"),
        );
        Self {
            j,
            graph,
            wrote,
            status,
            bounds,
            took: vec![format!("status {:.1}s", status.as_secs_f64())],
        }
    }

    /// Run a bounded step, and hold it to its bound.
    #[track_caller]
    fn step(&mut self, args: &[&str]) -> Run {
        let name = args[0];
        let Some((_, most)) = self.bounds.iter().find(|(step, _)| *step == name) else {
            panic!("`{name}` has no bound over this corpus");
        };
        let (r, cpu) = self.j.ok_cpu(args);
        let times = cpu.as_secs_f64() / self.status.as_secs_f64();
        self.took.push(format!("{name} {times:.2}x"));
        self.j.expect(
            times < *most,
            &format!(
                "`{name}` took {cpu:?} of CPU, {times:.1} times `status`, and its bound is \
                 {most} times"
            ),
        );
        r
    }

    /// The widest one-hop query returns each node the generator pointed the relationship at,
    /// once, and no other.
    fn query(&mut self) {
        let query = self.wrote.query.clone();
        let relationship: usize = query
            .split_once(" -r")
            .and_then(|(_, rest)| rest.split_once("-> "))
            .map(|(r, _)| r.parse().unwrap())
            .unwrap();
        let wanted: BTreeSet<String> = self
            .graph
            .nodes
            .iter()
            .flat_map(|n| n.out.iter())
            .filter(|(_, r)| *r == relationship)
            .map(|(t, _)| format!("c{}/n{t}.yml", self.graph.nodes[*t].class))
            .collect();
        let limit = wanted.len().to_string();
        let r = self.step(&["query", &query, "--limit", &limit]);
        let found: BTreeSet<String> = r
            .stdout
            .lines()
            .filter_map(|l| l.rsplit_once('(')?.1.strip_suffix(".yml)"))
            .map(|l| format!("{l}.yml"))
            .collect();
        self.j.expect(
            r.stdout.contains(&format!("{} result(s)", wanted.len())) && found == wanted,
            &format!(
                "`{query}` reaches the {} nodes the generator pointed `r{relationship}` at, \
                 and no others",
                wanted.len()
            ),
        );
    }

    /// `show` prints the node asked for, with every edge the generator drew for it.
    fn show(&mut self) {
        let node = self.wrote.node.clone();
        let r = self.step(&["show", &node]);
        let edges = &self.graph.nodes.last().unwrap().out;
        let missing: Vec<String> = edges
            .iter()
            .map(|(t, _)| format!("n{t}"))
            .filter(|t| !r.stdout.contains(t))
            .collect();
        self.j.expect(
            missing.is_empty(),
            &format!("`show {node}` names each node it links to: {missing:?} missing"),
        );
    }

    /// Every bound was used, so a step dropped from a journey does not leave one behind that
    /// reads as held.
    fn finish(self) {
        for (step, _) in self.bounds {
            assert!(
                self.took.iter().any(|t| t.starts_with(step)),
                "`{step}` has a bound and never ran"
            );
        }
        println!("cost over `status`, in CPU: {}", self.took.join(" · "));
    }
}

#[test]
fn journey_full_a_corpus_of_thousands_lints_regenerates_queries_and_exports() {
    let mut s = Scale::over("journey-nodes", STATUS_4K, NODES);
    s.step(&["graph-check"]);
    s.step(&["lint"]);
    s.query();
    s.show();
    s.step(&["regen"]);
    s.step(&["regen", "--check"]);

    // Every generated node is in the export once, and carries the links the generator drew for
    // it, plus the ones to its class and its source.
    let r = s.step(&["export", "--format", "llms"]);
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
    let (nodes, edges) = (s.graph.nodes.len(), s.wrote.edges);
    s.j.expect(
        headings == nodes,
        &format!("the export carries every node once: {headings} headings for {nodes} nodes"),
    );
    s.j.expect(
        links == edges + 2 * nodes,
        &format!(
            "the export names each edge the generator drew, and each node's class and source: \
             {links} links for {edges} edges and {nodes} nodes"
        ),
    );
    s.finish();
}

#[test]
fn journey_full_a_corpus_of_thousands_of_classes_costs_what_its_nodes_do() {
    let mut s = Scale::over("journey-classes", STATUS_4K, CLASSES);
    s.step(&["lint"]);
    s.query();
    s.show();
    s.step(&["regen"]);
    s.finish();
}

#[test]
fn journey_full_a_corpus_of_thousands_of_sources_costs_what_its_nodes_do() {
    let mut s = Scale::over("journey-sources", STATUS_4K, SOURCES);
    s.step(&["lint"]);
    s.query();
    s.show();
    s.step(&["regen"]);
    s.finish();
}

/// The `16k` row of #2684's table. `query` is quadratic in nodes, and at 4,096 of them that is
/// still hidden under the load, so its bound is held where the table's figure stands clear.
#[test]
fn journey_full_the_largest_corpus_lints_and_answers_a_one_hop_query() {
    let mut s = Scale::over("16k", STATUS_16K, LARGEST);
    s.step(&["lint"]);
    s.query();
    s.finish();
}
