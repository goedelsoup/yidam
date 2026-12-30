# The domain computer layer

Connectors and calculators are the computational substrate agents use during phases.

## Connectors

Reach for a [source pack](source-packs.md) before a crate. A pack names a family of sources by
identifier, and `catalog fetch` resolves them through it. It needs no code of your own.
`yidam source search` finds an identifier, and `yidam source add` writes the catalog entry.
Write a crate when no pack's scheme matches the source, or when the source needs more than a fetch.

A connector crate is:

- External-facing async adapters
- Fetch data from APIs, databases, external sources
- May fail; results cached locally and refreshed on TTL or on demand
- Must support offline mode (falling back to committed fixtures)
- Named by what they fetch: `nwis`, `echo`, `census`

**Opportunistic retrieval threshold**: when 5+ instances share a missing property from a
single connector source, invoke the connector inline rather than deferring.

## Calculators

[See the repository layout](visual-guide.md#the-repository) or [run a calculator over an inventory](walkthroughs/corpus-to-warehouse.md#a-calculator-over-the-inventory).

- Pure, deterministic transforms
- No network, no filesystem; same input always produces same output
- Named by what they compute: `lowflow`, `curve-number`, `et`
- The right home for domain-specific math
- Written as a command, or as a typed function of the corpus
  ([RFC-0042](rfcs/0042-typed-calculator-arm.md))
- The first two properties above are a norm for a command. For a typed calculator they are a
  refusal. Its entry point is declared `Corpus -> Computed`. It is applied in process. The names an
  effect would need are not bound
- That arm sits behind a cargo feature outside the default set. A build without it declines the step
  by name

## Feature engineering

- Transforms corpus data into embeddings and feature vectors
- Bridges corpus and the semantic index (Arrow IPC, `corpus.arrow`)
- Distinct from calculators: outputs optimized for retrieval quality, not domain correctness

## Declaring one, so something can run it

The three kinds above are a vocabulary until a repository declares which of them it has.
`.yidam/capabilities.toml` is where it does. An entry names the kind, how to invoke it, what it
reads, what it writes, and the verb a run of it authors. `yidam run` invokes the stale ones in
dependency order, committing what each produced with a receipt.

Declaring is also what makes a crate visible as a capability. `yidam crates-index` and
`yidam packages-index` name the capability that runs each crate. An undeclared crate gets an em
dash: a directory with a Cargo manifest is a scaffold until something can invoke it.

See [capabilities and runs](../yidam/prelude/guidelines/directories.md) for the fields, and
[RFC-0026](rfcs/0026-orchestrator-layer.md) for what a run may author and why.

## The index layer

A vector index over corpus embeddings enables semantic retrieval. The index is not the
corpus — it is a derived representation. Maintaining a fresh index reduces token consumption
by letting agents retrieve only relevant nodes rather than loading the full corpus.

Beside each row's text and vector the index carries a `properties` column: the row's
declared `date` and `number` values, as one JSON object. That is what lets `retrieve --where`
narrow a ranked answer by the predicate `query` evaluates over the YAML
([RFC-0041](rfcs/0041-typed-property-columns.md)). `meta.json` lists the `columns` the
file was written with. An index built before the column still reads; a `where` against it is
refused with the re-index named.

## Embedding reproducibility

The CLI, browser agent and MCP server must embed queries in the same vector space as the index.
Differences in pooling, normalization or weight precision can reduce retrieval quality even when cosine scores look plausible.

The contract lives in `embed.config.json`, written next to `meta.json` by
`yidam index build` and carried into every index-bearing export:

```json
{
  "format_version": "3",
  "model_id": "Xenova/all-MiniLM-L6-v2",
  "embedding_dim": 384,
  "model_file": "onnx/model_quantized.onnx",
  "pooling": "mean",
  "normalize": true,
  "fastembed_model_enum": "AllMiniLML6V2Q",
  "passages": { "splitter": "lines", "max_chars": 1200 },
  "aliases": "after-label"
}
```

`aliases` says where the embed text carries a node's other names. They follow its label as
`(also <names>)`, in the first passage only. An index without the key was built before that.
It still reads, `yidam doctor` warns, and `yidam index push` refuses to mix the two. Rebuild
it with `yidam embed && yidam index build`.

Check both `model_id` and `model_file`. Quantized and fp32 exports of the same model can differ by about `1e-2` per vector element.
That difference exceeds the tolerance for retrieval. In transformers.js, the filename determines the `dtype`.
For example, `model_quantized.onnx` maps to `q8`.

The parity test embeds the same sentence with fastembed (Rust), transformers.js (TypeScript) and sentence-transformers (Python).
It compares the resulting vectors using tolerances in `yidam/sdks/parity/fixtures/embed_config/`.
The Python library cannot load the quantized ONNX export.
The fixture’s `[known_delta]` section records the wider tolerance for that comparison.

Run `mise run embed-parity` separately from the default `parity` task. The first run downloads the model weights.

If a runtime cannot meet the embedding contract, it must fall back to keyword search.
This includes cases where the model or weights file is unavailable.

## The web agent

`yidam export --format web [--out <dir>] [--webllm-model <id>]` produces a static,
offline-capable browser agent (default output: `.yidam/web/`): `index.html`, assets, a
`web.config.json` pinning model IDs and CDN URLs, and the `.yiz` bundle itself. The assets
include the design system's fonts, so those CDN URLs are the page's only remote loads. Serve the
directory, or open `index.html` directly.

The exporter reads the corpus and writes what it read into `index.html`, so the page parses no
YAML. It fetches the bundle only for its vector index. A browser refuses that fetch to a page
opened from disk, so search by meaning needs the directory to be served.

The page lists every node by class, then every catalog source. Opening one shows its text, its
properties and its links, each named by its relationship. A citation opens the source it names.
Each has an address: `#concept/low-flow` for a node and `#catalog/usgs-nwis.md` for a source. The
panel and the header name the commit the page was written from, and say if files had changed since.

A node also has a path, `node/concept/low-flow`, with a small file there that opens the page at the
node. That is the node's locator when the site is published at the corpus's
[`public_base`](configuration.md#public_base). So a [ChatGPT citation](mcp-server.md#as-two-tools-for-chatgpt-deep-research)
and an RDF subject both open the node. The path works only from a server.

**The web format publishes the catalog.** `index.html` holds each `.yidam/catalog/` entry in full.
The bundle holds none of them.

Opening the page asks nothing of another host. Search matches words. Where the bundle holds a vector
index, a button offers search by meaning and says what it downloads. Query embedding then follows
`embed.config.json` (transformers.js, matching dtype), and retrieval is in-memory cosine over the
Arrow index. When WebGPU is available, a chat panel offers generation via WebLLM, grounded in the
index's rows, after explicit download consent. Where no index is loaded, chat is grounded in the
nodes that share words with the question, then in the rest, up to 8,000 bytes. Without WebGPU the
panel says so. A graph view beside search draws every node
and link in the corpus. It filters by class and by standing, and a node opens its detail
view. Standing is drawn by shape as well as colour. A node left without links is drawn in a
band below the rest. The layout is deterministic, so one corpus draws one picture. The UI
contract lives in
`yidam/design/ui_kits/web-agent/DESIGN.md`.

## Ontology interchange

`yidam export --format rdf [--rdf-format turtle|jsonld]` serializes the corpus as RDF —
Turtle (`corpus.ttl`) and JSON-LD (`corpus.jsonld`), both by default, carrying identical
triple sets. Classes become `owl:Class`, carrying `yidam:foundationalOntology` and
`yidam:foundationalType` when the `.ont.yml` declares a `foundational_type:`, plus
`skos:exactMatch` when that declaration supplies an `iri:`. Instances are typed individuals at
`yidam://corpus/<class>/<name>`, links are `yidam:linksTo` triples (named relationships
become `rdfs:subPropertyOf yidam:linksTo` properties), and the `owl:Ontology` header
carries provenance (`prov:generatedAtTime`, commit, genesis date). A node or class that
declares `aliases:` gets a `skos:altLabel` for each alias. A `former` alias gets a
`skos:hiddenLabel` instead. A node's labels include its class's `alias_properties:` values. A class's
own are not inherited. Example SPARQL:

```sparql
PREFIX yidam: <https://yidam.dev/ontology#>
SELECT ?node ?label WHERE { ?node a yidam:concept ; rdfs:label ?label . }
```

`yidam export --format graphml` writes `corpus.graphml` for Gephi, Cytoscape and yEd.
Each instance becomes a node with a stable `<class>/<name>` ID and attributes for its class and description.
Each resolved link becomes a directed edge with the relationship as its `type`.
The exporter warns about dangling links and skips them.

## The portable vector DB

`yidam export --format sqlite [--out corpus.db]` writes the vector index to a single SQLite file using [sqlite-vec](https://github.com/asg017/sqlite-vec).
Build the Arrow index first with `yidam embed && yidam index build`.
The exporter copies the existing vectors into a database with two tables.

- `corpus_vec` is a `vec0` virtual table with columns for `path`, `class`, `label`, `passage`, `text` and `embedding`.
- `corpus_meta` stores the embedding contract. It takes `model`, `dim`, `pooling` and `normalize` from `embed.config.json`.

A long node is embedded as several passages, one row each, numbered by `passage` from 0.
A `vec0` query returns rows, so group by `path` to get one answer per node.
The examples ask for 40 rows to get 5 nodes; raise `k` when a few long nodes fill all 40.

Query from Python:

```python
import sqlite3, struct
import sqlite_vec  # pip install sqlite-vec

conn = sqlite3.connect("corpus.db")
conn.enable_load_extension(True)
sqlite_vec.load(conn)

model_id, dim, pooling, normalize = conn.execute(
    "SELECT model_id, embedding_dim, pooling, normalize FROM corpus_meta").fetchone()
# Embed the query with the SAME settings (see "Embedding reproducibility" above),
# e.g. via sentence-transformers, then:
blob = struct.pack(f"{dim}f", *query_vector)
rows = conn.execute(
    "WITH knn AS MATERIALIZED (SELECT path, label, distance FROM corpus_vec "
    "  WHERE embedding MATCH ? AND k = 40) "
    "SELECT path, label, min(distance) AS d FROM knn GROUP BY path ORDER BY d LIMIT 5",
    (blob,)).fetchall()
```

Query from JS (WASM SQLite in the browser or Node):

```js
// npm install sqlite-vec  (loadable into better-sqlite3, node:sqlite, or wa-sqlite)
import * as sqliteVec from "sqlite-vec";
import Database from "better-sqlite3";

const db = new Database("corpus.db");
sqliteVec.load(db);
const rows = db.prepare(
  `WITH knn AS MATERIALIZED (SELECT path, label, distance FROM corpus_vec
     WHERE embedding MATCH ? AND k = 40)
   SELECT path, label, min(distance) AS d FROM knn GROUP BY path ORDER BY d LIMIT 5`
).all(new Float32Array(queryVector));
```

## The llms.txt context pack

`yidam export --format llms [--out llms.txt] [--token-budget <tokens>]` flattens the corpus
into a single plaintext file for dropping into any LLM's context window — the zero-dependency,
maximum-reach export. Each node becomes a short named section (`## <class>/<name>`, label,
description, `[[link]]` targets) under a provenance header (domain, generation date, commit,
node count).

Without `--out` the pack goes to stdout and the summary to stderr, so
`yidam export --format llms | pbcopy` copies the pack alone. Reading a corpus this way writes
nothing into it. Pass `--out llms.txt` to keep a file.

The `--token-budget` option limits the output to roughly four characters per token.
The exporter estimates the token count from the character count.

When space runs short, the exporter drops descriptions first. Each node keeps its label and `[[link]]` targets.
If even the labels exceed the budget, the exporter selects nodes in rounds.
Each class contributes one node before any class contributes a second.

Open-question nodes get first priority for descriptions. The exporter then favors nodes with more outgoing links.
If only part of a description fits, the exporter marks the cutoff with `[truncated]`.

The file ends with a summary of what the budget excluded.

```
# Omitted: 22 nodes (concept: 22)
# Elided: 177 descriptions (label and links kept)
```

so header count always equals sections emitted plus omitted, and a budgeted pack is never
mistakable for the whole corpus. The header reads `Nodes: 177 of 199` whenever it is a slice,
and `yidam export` reports what it wrote rather than what it was given.

## The MCP server

`yidam serve --mcp` exposes the domain computer to any MCP-capable agent over stdio.
Register it in the consuming project's `.mcp.json`:

```json
{
  "mcpServers": {
    "yidam": {
      "command": "yidam",
      "args": ["serve", "--mcp"],
      "cwd": "/path/to/derived-repo"
    }
  }
}
```

**Resources** — `yidam://graph/summary` (classes, node count, open questions),
`yidam://corpus/<class>` (class listing), `yidam://corpus/<class>/<name>` (one instance),
`yidam://skills/<name>`, and `yidam://decisions/<name>`.

**Tools.** The [MCP server guide](mcp-server.md#3-choose-the-right-tool) explains when to use each tool.
The [tool list](../yidam/sdks/parity/mcp/tools.json) defines the names clients can call.

You can search for nodes, read individual claims and follow typed links or walk the graph in either direction.
You can also estimate a request’s cost or build a context pack that lists what it omitted.
Other tools explain commit verbs, evidence tags and the rules for a class.

The server reads the corpus and index from disk without running live git operations.
Without a vector index, `retrieve` uses keyword search and marks responses with `"degraded": true`.
If HEAD has advanced past the indexed commit, the server warns on stderr at startup and continues using the stale index.
Run `yidam index build` to refresh it.
