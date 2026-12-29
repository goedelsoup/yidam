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
//! | the largest, classes | `16k-classes` | what `lint` pays for a class that declares many edges |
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

/// The most CPU `status` itself may take over 4,096 nodes, and over 16,000. An M-series laptop
/// took 7 s and 24 s. The `cli-full` runner's speed varies by more than three times between runs
/// an hour apart: the slowest journey of each size took 13.8 s and 46.8 s in run 51653784753, and
/// 47.7 s and 164.7 s in run 51654852914. These are twice the slowest.
const STATUS_4K: Duration = Duration::from_secs(100);
const STATUS_16K: Duration = Duration::from_secs(330);

// Beside each multiple is what was measured, on an M-series laptop with three journeys running and
// on the `cli-full` runner with four: debug builds, December 2026. After it is what the same step
// cost before #2685, on the runner. A bound sits between the two.
//
// That issue removed one loop that each of three bounds is there for: nodes × results from `query`
// in `LARGEST`, nodes × sources from `lint` in `SOURCES`, and links × declared edges from `lint` in
// `LARGEST_CLASSES`. The last two are the tightest, because one loop alone is a small part of
// what `lint` cost before. `regen`, `export` and `graph-check` were not changed.
const NODES: Bounds = &[
    ("graph-check", 0.5), // 0.16, 0.14
    ("lint", 3.0),        // 1.4, 1.3; was 3.4
    ("query", 0.5),       // 0.17, 0.15; was 1.1
    ("show", 0.1),        // 0.01, 0.01; was 0.8
    ("regen", 5.0),       // 2.3, 2.1
    ("export", 11.0),     // 5.4, 5.0
];
const CLASSES: Bounds = &[
    ("lint", 3.0),  // 1.8, 1.7; was 3.3
    ("query", 1.0), // 0.4, 0.4; was 0.4, over a relationship that reaches few nodes
    ("show", 0.1),  // 0.01, 0.01; was 2.4
    ("regen", 5.5), // 2.8, 2.6
];
const SOURCES: Bounds = &[
    ("lint", 2.0),  // 1.4, 1.3; was 4.2
    ("query", 0.5), // 0.16, 0.14; was 1.1
    ("show", 0.1),  // 0.01, 0.01; was 1.8
    ("regen", 5.0), // 2.3, 2.2
];
const LARGEST: Bounds = &[
    ("lint", 2.6),  // 1.4, 1.2; was 2.8
    ("query", 0.5), // 0.17, 0.08; was 3.0
];
// #2743 took four of the five parses of each class file out of `lint`. On the laptop, with the
// five journeys side by side, that moved this step from 1.47 to 1.25, and the bound moved in
// the same proportion. It has not been measured on the runner since. `status` parses each class
// file too, and once where it was twice, so the multiple understates what `lint` stopped doing.
const LARGEST_CLASSES: Bounds = &[
    ("lint", 2.1), // 1.25, and 0.8 before #2743; was 3.7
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
        let wanted: BTreeSet<String> = self
            .graph
            .nodes
            .iter()
            .flat_map(|n| n.out.iter().map(|(t, r)| (n.class, *t, *r)))
            .map(|(from, t, r)| (from, t, r, self.graph.nodes[t].class))
            .filter(|(from, _, r, to)| format!("c{from} -r{r}-> c{to}") == query)
            .map(|(_, t, _, to)| format!("c{to}/n{t}.yml"))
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
                "`{query}` reaches the {} nodes the generator pointed it at, and no others",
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

/// The `16k` row of #2684's table. A `query` quadratic in nodes hides under the load at 4,096 of
/// them, so its bound is held here, where that would stand clear.
#[test]
fn journey_full_the_largest_corpus_lints_and_answers_a_one_hop_query() {
    let mut s = Scale::over("16k", STATUS_16K, LARGEST);
    s.step(&["lint"]);
    s.query();
    s.finish();
}

/// The `16k-classes` row, whose largest class declares over a thousand edges.
#[test]
fn journey_full_the_largest_corpus_of_many_classes_lints() {
    let mut s = Scale::over("16k-classes", STATUS_16K, LARGEST_CLASSES);
    s.step(&["lint"]);
    s.finish();
}
