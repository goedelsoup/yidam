# Inside retrieval

An agent asks **“Which concepts use data from Canyon Outlet?”** Finding the station
is only the first step. The answer lives in the links leaving its file. How much of
that answer reaches the agent depends on its context budget.

| What you need | CLI and MCP tool | What comes back |
| --- | --- | --- |
| Candidates for a phrase | `retrieve` | Ranked hits and snippets |
| A relationship you can check | `query` | Matching graph nodes and the walk's cost |
| Context to give a model | `pack` | Text and a receipt showing what fit |

These are separate calls. An anchored query searches for its own starting nodes
independently of any previous `retrieve` results.

## The starting point without an index

Use a fresh [streamflow example](../examples/streamflow/README.md) with the
[CLI installed](installation.md). Run both reads now so you can compare them with
the indexed answers later.

```sh
git init -q -b main streamflow-search && cd streamflow-search
yidam init --example streamflow
yidam retrieve 'Canyon Outlet' --class gage --k 2 --format json
yidam pack 'gage~"Canyon Outlet" -sources-from-> concept' --budget 200 --format json
```

Look for `degraded_reason: "no_index"` at the top of the search response and
inside the pack's `anchor`. Keyword search still works. In this example
**Valley Bridge ranks first**. Its [description](../examples/streamflow/.yidam/corpus/gage/valley-bridge.yml)
mentions Canyon Outlet to explain a comparison between the stations.

## The text and vector files

![The gage class selects fields for a JSON record. Index build splits its text into passages and writes vectors and metadata.](../yidam/web/docs/public/diagrams/retrieval-index.png)

[Enlarge the indexing diagram](../yidam/web/docs/public/diagrams/retrieval-index.svg)

```sh
yidam embed
cat .yidam/embeddings/gage/canyon-outlet.json
```

**`embed` writes text records.** The [reader](../yidam/cli/src/cmd/embed.rs)
uses the [gage class](../examples/streamflow/.yidam/corpus/gage.ont.yml) to
decide which values belong in the text. The
[composer](../yidam/sdks/rust/src/embed.rs) joins the label, aliases when present,
prose, retrievable properties and names derived from link targets.

Find `00060` and `cubic feet per second` in the JSON. The class marks both
properties `retrievable: true`. The final `Related:` sentence gives the model
words such as “low flow”. The YAML still holds the direction and relationship
that the graph evaluator checks.

**`index build` computes the vectors.** The first build may download the model.
For an offline setup, see [model preparation](cli-reference.md#index-and-embeddings).

```sh
yidam index build
cat .yidam/index/meta.json
yidam index status
```

The [index builder](../yidam/cli/src/cmd/index_build.rs) splits long records into
passages of up to 1,200 characters, repeating the label on each. It encodes each
passage separately. In this run, eight instances and one catalog source produced
**nine records and ten passage rows**. The default `Xenova/all-MiniLM-L6-v2` model
produced 384 numbers per row.

| File in `.yidam/index/` | What to look for |
| --- | --- |
| `corpus.arrow` | Passage text, ordinal, path, class, label, properties and vector |
| `meta.json` | Model, dimensions, record and row counts, indexed Git commit |
| `embed.config.json` | How vectors were produced and a probe for checking compatibility |

## The two rankings behind local search

![Local retrieve combines a cosine ranking and a BM25 ranking by adding reciprocal rank contributions before selecting the top hits.](../yidam/web/docs/public/diagrams/retrieval-ranks.png)

[Enlarge the ranking diagram](../yidam/web/docs/public/diagrams/retrieval-ranks.svg)

Repeat the search. For MCP, start or restart `yidam serve --mcp` in this
repository after building the index. The JSON examples show the `params` of
`tools/call` after [initialization](mcp-server.md).

```sh
yidam retrieve 'Canyon Outlet' --class gage --k 2 --format json
```

```json
{ "name": "retrieve", "arguments": { "query": "Canyon Outlet", "class": "gage", "k": 2 } }
```

The [CLI](../yidam/cli/src/cmd/retrieve.rs) loads server state for this invocation
and calls the same [tool handler](../yidam/cli/src/cmd/serve/retrieve.rs) as MCP.
A running server reuses its loaded state. Compare the CLI's `results` with
`result.structuredContent.results` in the MCP reply.

- **Semantic search** embeds the phrase. The [local scan](../yidam/cli/src/retrieval/vector.rs)
  computes cosine similarity by taking the dot product of normalized vectors.
  The best passage represents each path.
- **Keyword search** scores the candidate nodes' labels, descriptions and file
  contents with [BM25](../yidam/cli/src/retrieval/mod.rs). Repetition helps with
  diminishing returns. Rare terms carry more weight. Document length matters too.
  The class filter determines which documents count toward those statistics.

Local `retrieve` uses **reciprocal rank fusion**. Each list contributes
`1 / (60 + rank)`, counting from one. An absent hit contributes zero.
Only after combining the lists does yidam take the first `k` results.

| Gage | Semantic rank | Keyword rank | Fused score |
| --- | ---: | ---: | ---: |
| Canyon Outlet | 1 | 2 | 1/61 + 1/62 ≈ 0.03252 |
| Valley Bridge | 2 | 1 | 1/62 + 1/61 ≈ 0.03252 |

The scores tie. The result key breaks the tie, putting `gage/canyon-outlet` first.
A fused score describes rank agreement. Reading it as a probability or comparing it
to a raw cosine score would be misleading. A remote vector backend uses its own
ranking without this local fusion step.

## The anchor and the graph walk

![With an index Canyon Outlet leads to Hydropeaking and Low flow. The keyword fallback selects Valley Bridge and reaches Base-flow separation.](../yidam/web/docs/public/diagrams/retrieval-anchor.png)

[Enlarge the two walks](../yidam/web/docs/public/diagrams/retrieval-anchor.svg)

```sh
yidam query 'gage~"Canyon Outlet" -sources-from-> concept' --select label --format json
```

```json
{ "name": "query", "arguments": { "query": "gage~\"Canyon Outlet\" -sources-from-> concept", "select": "label" } }
```

The [anchor resolver](../yidam/cli/src/cmd/query/anchor.rs) uses vector similarity
when available and BM25 as a fallback. It skips rank fusion. The default
`anchor_k` is one. Check `anchor.entries` to see which gage actually started the walk.

The [evaluator](inside-a-query.md#the-four-stages-of-a-query) follows only
outgoing `sources-from` links to concepts. Canyon Outlet leads to **Hydropeaking**
and **Low flow**. The station explains how the evaluator got there. The two
concepts are the results.

<details>
<summary>What changes if the agent sets anchor_k to two?</summary>

Both gages become starting points in this example. The walk also reaches
Base-flow separation. Compare with the [unanchored walk](inside-a-query.md#from-yaml-to-a-graph-in-memory)
over all gages. Increasing `retrieve`'s `k` alone leaves this query unchanged.

</details>

## The context budget

![At 100 estimated tokens only one label and its links fit. At 200 both concepts fit with partial prose. At 500 both descriptions fit.](../yidam/web/docs/public/diagrams/retrieval-budget.png)

[Enlarge the budget comparison](../yidam/web/docs/public/diagrams/retrieval-budget.svg)

```sh
yidam pack 'gage~"Canyon Outlet" -sources-from-> concept' --budget 200 --format json
```

```json
{ "name": "pack", "arguments": { "query": "gage~\"Canyon Outlet\" -sources-from-> concept", "budget": 200 } }
```

The [packer](../yidam/cli/src/cmd/pack.rs) runs the full local walk without
a result limit. It prioritizes open claims, then more links, then node ID.
The [layout algorithm](../yidam/cli/src/cmd/export_llms.rs) reserves room for
the receipt. Classes take turns placing labels and links. Remaining space goes
to descriptions in priority order.

| Budget | Estimated use | Written | Elided | Omitted |
| ---: | ---: | ---: | ---: | ---: |
| 100 | 87 | 1 | 1 | 1 |
| 200 | 192 | 2 | 1 | 0 |
| 500 | 465 | 2 | 0 | 0 |

These are measured examples. The estimate uses `chars/4`. Omitting the budget
requests an unbounded pack. A budget smaller than the receipt itself can produce
`budget.over_budget: true`.

**Read the receipt before using `text`.** At 200, `written + omitted = reachable`
gives two. One written section has no description, so `elided` is one.
Hydropeaking has partial prose marked `[truncated]`. Low flow has only a label
and links. Before explaining Low flow, fetch its full node with MCP `get_node`
using `{"id":"concept/low-flow"}`, or request the larger pack.

**What goes into the prompt?** Give the model `text` and keep the receipt
alongside it. Two counters explain different parts of the work. In the 200-token
run, `cost.nodes_read` was three and `cost.edges_walked` was two. The walk read
the gage and both concepts. The formatted context used 192 estimated tokens
(`budget.used`), including the header and links.

## When a result looks wrong

| Signal | Next check |
| --- | --- |
| `degraded_reason: no_index` | Run `yidam embed && yidam index build` and restart the server. |
| `model_unavailable` | Check the model cache and runtime. The query model could not load. |
| `stale_contract` | Rebuild with compatible embedding settings. |
| Unexpected wording in a passage | Check `yidam index status` and compare the indexed revision with your checkout. |
| Expected node missing from context | Check `anchor.entries`, then `reachable` and `omitted_by_class` before changing the budget. |

A usable index can still be old. After changing the node or its class's text
fields, rebuild both stages. A running MCP server needs a
[restart after external edits](inside-a-query.md#three-views-of-one-edit).

[Follow one agent from question to answer](agent-walkthrough.md) to see what changes when the index catches up with Git.
