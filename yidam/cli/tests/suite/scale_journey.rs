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
//! A missed bound or ceiling does not stop the journey. Each is printed when it is found, so it
//! is in the output however the journey ends, and [`Scale::finish`] fails once and names them all
//! (#3209). A command that fails, or a wrong result, still stops the journey where it happens.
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
/// #3191 took `status` to 1.5 s and 5.6 s on the laptop, and these were left where they were.
const STATUS_4K: Duration = Duration::from_secs(100);
const STATUS_16K: Duration = Duration::from_secs(330);

// Beside each multiple is what was measured: on an M-series laptop with the five journeys side
// by side, then on the `cli-full` runner in run 52618019409, or in one of the two failed runs
// before it where that was more. Debug builds, December 2026. After it is what the same step cost
// before #2685, on the runner, multiplied by how far `status` has fallen there since. A bound sits
// between the two, at about twice the larger measurement.
//
// That issue removed one loop that each of three bounds is there for: nodes × results from `query`
// in `LARGEST`, nodes × sources from `lint` in `SOURCES`, and links × declared edges from `lint` in
// `LARGEST_CLASSES`.
//
// Every multiple here was restated after #3191, which changed the unit and not the steps. `status`
// parses each node once where it parsed it several times, and its CPU fell to between a quarter
// and a half of what it was: 5.0 s to 1.4 s over 4,096 nodes on the laptop, 19.1 s to 5.1 s over
// 16,000. `lint` fell by an eighth in the same change, so a multiple that reads three times what it
// did is a step that costs the same or less. The multiples before it were `lint` 1.4, `query` 0.17,
// `regen` 2.3, `export` 5.4 and `graph-check` 0.16, under bounds of 3.0, 0.5, 5.0, 11.0 and 0.5.
//
// The node load runs on up to twelve threads since that change, and CPU is summed across them.
// `graph-check` is little more than the load, and costs a quarter more CPU than it did for a
// quarter of the wall time. `status` is the same load, so the runner's four cores and the laptop's
// twelve no longer give the same multiple: the runner's are up to 1.45 times the laptop's.
const NODES: Bounds = &[
    ("graph-check", 2.0), // 0.73, 0.93
    ("lint", 12.0),       // 4.1, 6.8; was 18
    ("query", 2.0),       // 0.76, 0.97; was 5.8
    ("show", 0.1),        // 0.03, 0.01; was 4.2
    ("regen", 12.0),      // 4.1, 5.8
    ("export", 55.0),     // 18.5, 30.6
];
const CLASSES: Bounds = &[
    ("lint", 7.0),  // 2.6, 3.7; was 10
    ("query", 3.0), // 0.98, 1.1; was 1.2, over a relationship that reaches few nodes
    ("show", 0.1),  // 0.02, 0.02; was 7.3
    ("regen", 8.0), // 2.8, 3.7
];
const SOURCES: Bounds = &[
    ("lint", 10.0),  // 3.6, 5.3; was 19
    ("query", 2.0),  // 0.66, 0.68; was 5.0
    ("show", 0.1),   // 0.02, 0.00; was 8.1
    ("regen", 12.0), // 3.8, 4.8
];
const LARGEST: Bounds = &[
    ("lint", 11.0), // 4.4, 6.5; was 16
    ("query", 3.0), // 0.92, 0.89; was 17
];
// #2743 took four of the five parses of each class file out of `lint`, and moved this step by a
// seventh. `status` parses each class file too, so the multiple understates what `lint` stopped
// doing.
const LARGEST_CLASSES: Bounds = &[
    ("lint", 7.0), // 3.0, 3.7; was 12.6
];

/// A journey over one generated corpus, and the graph the corpus was written from.
struct Scale {
    j: Journey,
    graph: yidam::SynthCorpus,
    wrote: yidam::WrittenScalingCorpus,
    status: Duration,
    bounds: Bounds,
    /// Each bounded step's multiple, for the line `finish` prints.
    took: Vec<String>,
    /// Each bound or ceiling missed so far, as a sentence.
    missed: Vec<String>,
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
        let mut s = Self {
            j,
            graph,
            wrote,
            status,
            bounds,
            took: vec![format!("status {:.1}s", status.as_secs_f64())],
            missed: Vec::new(),
        };
        s.hold(
            status < ceiling,
            format!("`status` took {status:?} of CPU, over its {ceiling:?} ceiling"),
        );
        s
    }

    /// Keep a missed bound for `finish`, and print it now, for a journey that stops before that.
    fn hold(&mut self, holds: bool, missed: String) {
        if !holds {
            eprintln!("over its bound: {missed}");
            self.missed.push(missed);
        }
    }

    /// Run a bounded step, and note whether it kept to its bound.
    #[track_caller]
    fn step(&mut self, args: &[&str]) -> Run {
        let name = args[0];
        let Some((_, most)) = self.bounds.iter().find(|(step, _)| *step == name) else {
            panic!("`{name}` has no bound over this corpus");
        };
        // `regen` and `regen --check` share a bound, and the report has to tell them apart.
        let label = if args.contains(&"--check") {
            format!("{name} --check")
        } else {
            name.to_string()
        };
        let (r, cpu) = self.j.ok_cpu(args);
        let times = cpu.as_secs_f64() / self.status.as_secs_f64();
        self.took.push(format!("{label} {times:.2}x"));
        self.hold(
            times < *most,
            format!(
                "`{label}` took {cpu:?} of CPU, {times:.1} times `status`, and its bound is \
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
    /// reads as held. Then every bound was kept, or the journey fails naming each that was not.
    #[track_caller]
    fn finish(mut self) {
        println!("cost over `status`, in CPU: {}", self.took.join(" · "));
        for (step, _) in self.bounds {
            assert!(
                self.took.iter().any(|t| t.starts_with(step)),
                "`{step}` has a bound and never ran"
            );
        }
        self.j.expect(
            self.missed.is_empty(),
            &format!(
                "{} missed bound(s):\n  {}",
                self.missed.len(),
                self.missed.join("\n  ")
            ),
        );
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
