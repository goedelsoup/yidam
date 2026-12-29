//! The exported page's graph view: the whole corpus, drawn, filtered and reachable (#1671).
//!
//! `yidam export --format web` ships `assets/web/` as it stands, so these read those three
//! files. Two kinds of check live here:
//!
//! - **The view is there.** The tab, the container, the renderer and the stylesheet rules are
//!   each named, so deleting any of them fails a test rather than shipping a page whose graph
//!   button does nothing.
//! - **The layout behaves.** `main.js` marks a span that reads no DOM, clock, network or random
//!   source. This cuts that span out, runs it under node with `Math.random`, `Date` and
//!   `performance.now` replaced by functions that throw, and grades what comes back: the same
//!   input gives the same drawing in any order, the filters hide a node's links with it, an
//!   isolated node is drawn as isolated, and the work at 2,000 nodes stays inside its stated
//!   bound.
//!
//! Node is the one process this gate starts. It is the runtime the page's code is written for,
//! and `mise.toml` provisions it for every task, as it does `kustomize` for `cluster_run.rs`.

use std::path::PathBuf;
use std::process::Command;

const START: &str = "// ── corpus graph: pure layout (#1671)";
const END: &str = "// ── end of the pure layout";

fn read(rel: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/web")
        .join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The span of `main.js` between the two markers, which must each appear once.
fn pure_span(js: &str) -> &str {
    assert_eq!(
        js.matches(START).count(),
        1,
        "main.js should open the graph's pure layout with `{START}` exactly once"
    );
    assert_eq!(
        js.matches(END).count(),
        1,
        "main.js should close the graph's pure layout with `{END}` exactly once"
    );
    let from = js.find(START).unwrap();
    let to = js.find(END).unwrap();
    assert!(
        from < to,
        "the pure layout's end marker comes before its start"
    );
    &js[from..to]
}

/// The body of `function <name>(`, to the next top-level `function`.
fn function_body<'a>(js: &'a str, name: &str) -> &'a str {
    let head = format!("\nfunction {name}(");
    let at = js
        .find(&head)
        .unwrap_or_else(|| panic!("main.js no longer defines `{name}`"));
    let rest = &js[at + 1..];
    let end = rest[1..].find("\nfunction ").map_or(rest.len(), |i| i + 1);
    &rest[..end]
}

#[test]
fn the_page_offers_a_graph_view_beside_search() {
    let html = read("index.html");
    for needle in [
        "id=\"views\"",
        "id=\"view-search\"",
        "id=\"view-graph\"",
        "id=\"search-view\"",
        "id=\"graph\"",
    ] {
        assert!(
            html.contains(needle),
            "index.html has lost `{needle}`, so the graph view has no way in"
        );
    }

    let js = read("main.js");
    assert!(
        js.contains("$('view-graph').addEventListener('click', () => switchView('graph'))"),
        "the graph tab is not wired to the graph view"
    );
    let switch = function_body(&js, "switchView");
    assert!(
        switch.contains("renderGraph()"),
        "switching to the graph view no longer draws the graph"
    );

    let render = function_body(&js, "renderGraph");
    for needle in [
        "state.nodes.values()",
        "filterGraph(",
        "layoutGraph(",
        "g.addEventListener('click', () => openDetail(p.id))",
    ] {
        assert!(
            render.contains(needle),
            "renderGraph no longer calls `{needle}`. It draws every node the bundle loaded, \
             through the filters and the layout, and a node opens its own detail view."
        );
    }

    let css = read("main.css");
    for needle in [
        "#corpus-graph",
        ".graph-edges",
        ".graph-filter",
        ".graph-node.isolated",
    ] {
        assert!(css.contains(needle), "main.css no longer styles `{needle}`");
    }
}

/// Keyboard reach, accessible names, and a standing that does not rest on colour.
#[test]
fn every_graph_node_is_named_focusable_and_drawn_by_shape() {
    let js = read("main.js");
    let render = function_body(&js, "renderGraph");
    for (needle, why) in [
        ("tabindex: 0", "a node can be reached with Tab"),
        ("'aria-label': name", "a node has an accessible name"),
        (
            "'keydown'",
            "a focused node can be activated from the keyboard",
        ),
        ("e.key === 'Enter'", "Enter activates a focused node"),
        ("svgEl('title'", "the drawing and its nodes carry a <title>"),
        (
            "'aria-label': `Corpus graph",
            "the drawing is labelled as a whole",
        ),
        (
            "standingShape(node.standing",
            "a node's shape follows its standing",
        ),
        (
            "standingShape(standing",
            "the standing filter's legend shows each shape",
        ),
    ] {
        assert!(
            render.contains(needle),
            "renderGraph lost `{needle}`: {why}"
        );
    }

    let css = read("main.css");
    for standing in ["verified", "inference", "open", "untagged"] {
        let rule = format!("#graph .shape.{standing} {{");
        let at = css
            .find(&rule)
            .unwrap_or_else(|| panic!("main.css has no `{rule}` rule"));
        let body = &css[at..at + css[at..].find('}').unwrap()];
        assert!(
            body.contains("var(--"),
            "`{rule}` should take its colour from a design token, not spell one"
        );
    }
}

#[test]
fn the_pure_layout_reads_no_dom_clock_network_or_random_source() {
    let js = read("main.js");
    let span = pure_span(&js);
    for needle in [
        "document",
        "window",
        "fetch(",
        "import(",
        "XMLHttpRequest",
        "localStorage",
        "Math.random",
        "Date",
        "performance",
        "http:",
        "https:",
        "setTimeout",
    ] {
        assert!(
            !span.contains(needle),
            "the graph's pure layout names `{needle}`. The same bundle has to draw the same \
             graph on every load, offline, so the layout reads only what it is handed."
        );
    }
    for name in [
        "claimStandings",
        "filterGraph",
        "layoutGraph",
        "standingShape",
    ] {
        assert!(
            span.contains(&format!("function {name}(")),
            "`{name}` has moved out of the pure layout, so the run below no longer tests it"
        );
    }
}

/// The driver node runs. It loads the pure span as a CommonJS module, after replacing every
/// clock and random source with one that throws, then prints one JSON object.
const DRIVER: &str = r#"
const fs = require('fs');
const path = require('path');
const hrtime = process.hrtime.bigint;
const refuse = (what) => () => { throw new Error(`the layout read ${what}`); };
Math.random = refuse('Math.random');
Date.now = refuse('Date.now');
globalThis.Date = new Proxy(Date, { construct: refuse('new Date'), apply: refuse('Date()') });
globalThis.performance.now = refuse('performance.now');
const g = require(path.join(__dirname, 'graph.cjs'));
// The same span with the neighbour cap lowered until it binds on the synthetic corpus.
const tight = require(path.join(__dirname, 'graph-tight.cjs'));

// `standings` is what the CLI wrote for the node: its claims', and `?` for one it counts open.
const node = (id, label, standings, targets) => ({
  id, class: id.split('/')[0], label,
  claims: standings.filter((s) => s !== '?').map((standing) => ({ standing })),
  open: standings.includes('?') || standings.includes('open'),
  links: targets.map((target) => ({ target, relationship: 'link' })),
});
const fixture = [
  node('concept/a', 'A', ['verified'], ['concept/b', 'question/q']),
  node('concept/b', 'B', ['inference'], ['concept/a', 'concept/missing', 'concept/b']),
  node('concept/c', 'C', [], ['source/s']),
  node('question/q', '?why', ['?'], ['concept/a']),
  node('question/r', 'R', ['open'], ['concept/c']),
  node('source/s', 'S', ['verified', 'open'], []),
  node('source/lonely', 'Lonely', [], []),
];
const STANDINGS = new Set(g.GRAPH_STANDINGS);
const CLASSES = new Set(['concept', 'question', 'source']);

const view = (classes, standings, nodes = fixture) => {
  const f = g.filterGraph(nodes, classes, standings);
  const layout = g.layoutGraph(f.nodes, f.edges);
  return {
    nodes: f.nodes.map((n) => n.id),
    edges: f.edges.map((e) => `${e.source} ${e.target}`),
    isolated: layout.nodes.filter((p) => p.isolated).map((p) => p.id).sort(),
    layout,
  };
};

// Reversed, and every node's links reversed too: the order the tar happened to hold.
const shuffled = [...fixture].reverse().map((n) => ({ ...n, links: [...n.links].reverse() }));

// A synthetic corpus of 2,000 nodes in 8 classes, about two links each, from a fixed LCG.
let seed = 12345;
const next = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const big = [];
for (let i = 0; i < 2000; i++) {
  const tag = [['verified'], ['inference'], ['open'], []][i % 4];
  big.push(node(`c${i % 8}/n${i}`, `n${i}`, tag, []));
}
for (const n of big) {
  if (next() < 0.05) continue;
  for (let k = 0; k < 2; k++) n.links.push({ target: big[Math.floor(next() * big.length)].id, relationship: 'link' });
}
const bigClasses = new Set(big.map((n) => n.class));
const t0 = hrtime();
const bigView = view(bigClasses, STANDINGS, big);
const ms = Number(hrtime() - t0) / 1e6;
const bigFiltered = tight.filterGraph(big, bigClasses, STANDINGS);
const tightWork = tight.layoutGraph(bigFiltered.nodes, bigFiltered.edges).work;

// The layout called directly, nodes and links in reverse, without filterGraph's sorting.
const f = g.filterGraph(fixture, CLASSES, STANDINGS);
const direct = g.layoutGraph([...f.nodes].reverse(), [...f.edges].reverse());
const bigDirect = g.layoutGraph([...bigFiltered.nodes].reverse(), [...bigFiltered.edges].reverse());

console.log(JSON.stringify({
  standings: Object.fromEntries(fixture.map((n) => [n.id, g.claimStandings(n)])),
  all: view(CLASSES, STANDINGS),
  again: view(CLASSES, STANDINGS),
  shuffled: view(CLASSES, STANDINGS, shuffled),
  direct,
  noSource: view(new Set(['concept', 'question']), STANDINGS),
  noUntagged: view(CLASSES, new Set(['verified', 'inference', 'open'])),
  openOnly: view(CLASSES, new Set(['open'])),
  nothing: view(new Set(), STANDINGS),
  shapes: [...g.GRAPH_STANDINGS].map((s) => g.standingShape(s, 10, 10, 5)),
  big: { nodes: bigView.nodes.length, edges: bigView.edges.length, layout: bigView.layout, ms,
         again: JSON.stringify(view(bigClasses, STANDINGS, [...big].reverse()).layout),
         direct: JSON.stringify(bigDirect) },
  tight: { work: tightWork, cap: tight.GRAPH_NEIGHBOUR_CAP },
  constants: { iterations: g.GRAPH_ITERATIONS, cap: g.GRAPH_NEIGHBOUR_CAP },
}));
"#;

/// A neighbour cap low enough that the synthetic corpus's clusters exceed it, so the run with
/// it shows the cap is enforced rather than merely never reached.
const TIGHT_CAP: u64 = 4;

fn run_layout() -> serde_json::Value {
    let js = read("main.js");
    let span = pure_span(&js);
    let dir = tempfile::tempdir().unwrap();
    let module = format!(
        "{span}\nmodule.exports = {{ claimStandings, filterGraph, layoutGraph, standingShape, \
         GRAPH_STANDINGS, GRAPH_ITERATIONS, GRAPH_NEIGHBOUR_CAP }};\n"
    );
    let cap = "const GRAPH_NEIGHBOUR_CAP = 32;";
    assert_eq!(
        module.matches(cap).count(),
        1,
        "the pure layout should declare `{cap}` once, so the run below can lower it"
    );
    let tight = module.replace(cap, &format!("const GRAPH_NEIGHBOUR_CAP = {TIGHT_CAP};"));
    std::fs::write(dir.path().join("graph-tight.cjs"), tight).unwrap();
    std::fs::write(dir.path().join("graph.cjs"), module).unwrap();
    std::fs::write(dir.path().join("driver.cjs"), DRIVER).unwrap();
    let out = Command::new("node")
        .arg(dir.path().join("driver.cjs"))
        .output()
        .unwrap_or_else(|e| {
            panic!(
                "could not run `node` ({e}). `mise.toml` provisions it for every task; running \
                 the gates outside mise needs `node` on PATH"
            )
        });
    assert!(
        out.status.success(),
        "the graph layout failed under node:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "the driver printed something other than JSON ({e}):\n{}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

fn strings(v: &serde_json::Value) -> Vec<String> {
    v.as_array()
        .unwrap_or_else(|| panic!("expected an array, got {v}"))
        .iter()
        .map(|s| s.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn the_layout_is_deterministic_and_the_filters_hide_links_with_their_nodes() {
    let r = run_layout();

    // Standing is the CLI's, and `open` is wider than an `[open]` claim.
    let standings = &r["standings"];
    assert_eq!(strings(&standings["concept/a"]), ["verified"]);
    assert_eq!(strings(&standings["concept/b"]), ["inference"]);
    assert_eq!(strings(&standings["concept/c"]), ["untagged"]);
    assert_eq!(
        strings(&standings["question/q"]),
        ["open"],
        "a node counted open with no claim, as a `?` label is, is still open"
    );
    assert_eq!(strings(&standings["source/s"]), ["verified", "open"]);

    // Every node; each link once, undirected, with no self-link and no dangling target.
    let all = &r["all"];
    assert_eq!(strings(&all["nodes"]).len(), 7);
    assert_eq!(
        strings(&all["edges"]),
        [
            "concept/a concept/b",
            "concept/a question/q",
            "concept/c question/r",
            "concept/c source/s",
        ]
    );
    assert_eq!(strings(&all["isolated"]), ["source/lonely"]);

    // Same input, same drawing; and the order the bundle lists nodes in does not matter.
    assert_eq!(
        all["layout"], r["again"]["layout"],
        "two layouts of one corpus differ"
    );
    assert_eq!(
        all["layout"], r["shuffled"]["layout"],
        "the layout depends on the order the nodes arrived in"
    );
    assert_eq!(
        all["layout"], r["direct"],
        "layoutGraph depends on the order it is handed nodes and links"
    );

    // A filtered-out class takes its links with it, and what it leaves alone is isolated.
    let no_source = &r["noSource"];
    assert!(strings(&no_source["nodes"])
        .iter()
        .all(|id| !id.starts_with("source/")));
    assert!(
        strings(&no_source["edges"])
            .iter()
            .all(|e| !e.contains("source/")),
        "a link to a filtered-out node is still drawn"
    );
    assert_eq!(
        strings(&no_source["edges"]),
        [
            "concept/a concept/b",
            "concept/a question/q",
            "concept/c question/r",
        ]
    );
    assert!(
        strings(&no_source["isolated"]).is_empty(),
        "concept/c keeps its link to question/r, so nothing is isolated"
    );

    let no_untagged = &r["noUntagged"];
    assert_eq!(
        strings(&no_untagged["nodes"]),
        [
            "concept/a",
            "concept/b",
            "question/q",
            "question/r",
            "source/s"
        ]
    );
    assert_eq!(
        strings(&no_untagged["isolated"]),
        ["question/r", "source/s"],
        "with concept/c filtered out, question/r and source/s have no link left"
    );

    let open_only = &r["openOnly"];
    assert_eq!(
        strings(&open_only["nodes"]),
        ["question/q", "question/r", "source/s"],
        "a node is kept when any one of its standings is checked"
    );
    assert!(strings(&open_only["edges"]).is_empty());
    assert_eq!(strings(&open_only["isolated"]).len(), 3);

    assert!(strings(&r["nothing"]["nodes"]).is_empty());

    // Isolated nodes sit in their own band, below every linked one.
    let layout = &all["layout"];
    let top = layout["isolatedTop"].as_f64().expect("an isolated band");
    for p in layout["nodes"].as_array().unwrap() {
        let y = p["y"].as_f64().unwrap();
        if p["isolated"].as_bool().unwrap() {
            assert!(y > top, "{p} is isolated but drawn above the isolated band");
        } else {
            assert!(y < top, "{p} is linked but drawn in the isolated band");
        }
    }

    // Four standings, four outlines.
    let shapes = strings(&r["shapes"]);
    let distinct: std::collections::BTreeSet<_> = shapes.iter().collect();
    assert_eq!(distinct.len(), 4, "two standings share a shape: {shapes:?}");
}

/// About 2,000 nodes is the size the view has to stay usable at. The bound graded here is the
/// work, which is exact, rather than the time, which is the machine's.
#[test]
fn the_layout_work_is_bounded_at_two_thousand_nodes() {
    let r = run_layout();
    let big = &r["big"];
    let nodes = big["nodes"].as_u64().unwrap();
    let edges = big["edges"].as_u64().unwrap();
    assert_eq!(nodes, 2000);
    assert!(edges > 3000, "the synthetic corpus has only {edges} links");

    let layout = &big["layout"];
    let again: serde_json::Value = serde_json::from_str(big["again"].as_str().unwrap()).unwrap();
    assert_eq!(
        layout, &again,
        "the 2,000-node layout depends on input order"
    );
    let direct: serde_json::Value = serde_json::from_str(big["direct"].as_str().unwrap()).unwrap();
    assert_eq!(
        layout, &direct,
        "the 2,000-node layout depends on the order layoutGraph is handed nodes and links"
    );
    let points = layout["nodes"].as_array().unwrap();
    assert_eq!(points.len() as u64, nodes, "a node was not placed");
    for p in points {
        let (x, y) = (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap());
        assert!(
            (0.0..=layout["width"].as_f64().unwrap()).contains(&x)
                && (0.0..=layout["height"].as_f64().unwrap()).contains(&y),
            "{p} lies outside the drawing"
        );
    }

    let iterations = r["constants"]["iterations"].as_u64().unwrap();
    let cap = r["constants"]["cap"].as_u64().unwrap();
    let work = &layout["work"];
    assert_eq!(work["iterations"].as_u64().unwrap(), iterations);
    let checks = work["pairChecks"].as_u64().unwrap();
    assert!(
        checks <= iterations * nodes * cap,
        "{checks} neighbour checks over {nodes} nodes passes the bound of \
         {iterations} × {nodes} × {cap}"
    );

    // With the cap lowered, the clusters hold more neighbours than it allows. The work still
    // stays inside the lowered bound, which only an enforced cap does.
    assert_eq!(r["tight"]["cap"].as_u64().unwrap(), TIGHT_CAP);
    let tight = r["tight"]["work"]["pairChecks"].as_u64().unwrap();
    let tight_bound = iterations * nodes * TIGHT_CAP;
    assert!(
        tight <= tight_bound,
        "with a cap of {TIGHT_CAP}, {tight} neighbour checks passes the bound of {tight_bound}"
    );
    assert!(
        checks > tight_bound,
        "the synthetic corpus is too sparse for a cap of {TIGHT_CAP} to bind, so the tight run \
         proves nothing"
    );

    eprintln!(
        "graph layout: {nodes} nodes, {edges} links, {checks} neighbour checks, {:.0} ms",
        big["ms"].as_f64().unwrap()
    );
}

/// A node's words are drawn from the same fences every other reader sees (#3085).
#[test]
fn a_longer_fence_is_one_block_on_the_page() {
    let js = read("main.js");
    let reader = function_body(&js, "fenceReader");
    let body = function_body(&js, "proseBlocks");
    let script = format!(
        "{reader}\n{body}\nconst kinds = (t) => proseBlocks(t).map((b) => b.kind + ':' + b.text).join('|');\n\
         console.log(kinds('````md\\n```\\nshown\\n```\\nstill\\n````\\nsaid'));\n\
         console.log(kinds('~~~\\nshown\\n```\\n~~~\\nsaid'));\n\
         console.log(kinds('```x``` is a span\\n\\nsaid'));\n\
         console.log(kinds('- ```md\\n  shown\\n  ```\\nsaid'));\n\
         console.log(kinds('- 1. ~~~\\n     shown\\nsaid\\n- one'));\n\
         console.log(kinds('-     ```\\n      a\\n      ```\\n\\nsaid'));\n"
    );
    let out = Command::new("node")
        .args(["-e", &script])
        .output()
        .unwrap_or_else(|e| panic!("could not run `node` ({e}); `mise.toml` provisions it"));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\n```", "/```"),
        "pre:```\nshown/```\nstill|p:said\npre:shown/```|p:said\np:```x``` is a span|p:said\n\
         pre:  shown|p:said\npre:     shown|p:said|li:one\nli:``` a /```|p:said\n",
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
