# Inside a yidam query

How can the CLI find two concepts while an agent still finds three in the same repository?
Both use the same query engine. **Which graph did each one read, and when?**

![An ordinary CLI query loads files. A historical query rebuilds a graph from Git. An MCP call uses the server snapshot. All three feed the same evaluator.](../yidam/web/docs/public/diagrams/query-engine.png)

[Enlarge the query engine](../yidam/web/docs/public/diagrams/query-engine.svg)

Follow one question through the three paths. **Which concepts do the gages supply data for?**
The example uses one local corpus and the standard MCP tools. Use the link below each diagram to enlarge it.

## Two ways into the engine

Start in a fresh directory with the [CLI installed](installation.md). Keep this copy
separate from the [rename exercise](visual-guide.md).

```sh
git init -q -b main streamflow-query && cd streamflow-query
yidam init --example streamflow
yidam query 'gage -sources-from-> concept' --select label --format json
```

The [CLI](../yidam/cli/src/main.rs) parses flags and dispatches the command.
For this query, [`Graph::load`](../yidam/cli/src/cmd/query/mod.rs) reads the working tree.
Saved edits count, even before you stage them.

An MCP client launches `yidam serve --mcp` in the same repository. The
[server](../yidam/cli/src/cmd/serve/mod.rs) loads its graph into `ServerState`
and stays running. After initialization, the client can send this JSON-RPC request
over standard input.

```json
{
  "jsonrpc": "2.0",
  "id": 2,
  "method": "tools/call",
  "params": {
    "name": "query",
    "arguments": {
      "query": "gage -sources-from-> concept",
      "select": "label"
    }
  }
}
```

The [tool handler](../yidam/cli/src/cmd/serve/graph.rs) calls `query::run_on`
directly in the server process. The handler passes the stored graph and query options.
Each call reuses that graph without launching another CLI process.

Compare the CLI JSON with the MCP reply's `result.structuredContent`.
Both carry the query report. Look for `results`, `matched`, `returned` and `cost`.
The CLI also reports the build and repository root. The server wraps the answer
in an MCP tool result and provides a text rendering.

## From YAML to a graph in memory

![Two gages lead to three concepts. Canyon Outlet points to Hydropeaking and Low flow. Valley Bridge points to Base-flow separation.](../yidam/web/docs/public/diagrams/query-walk.png)

[Enlarge the graph walk](../yidam/web/docs/public/diagrams/query-walk.svg)

Start with [Canyon Outlet](../examples/streamflow/.yidam/corpus/gage/canyon-outlet.yml).
Its file contains four links. Why do only two appear in the diagram?

The [corpus reader](../yidam/cli/src/corpus/read.rs) loads each part of the corpus
on demand. A typed query needs the class definitions, instance records and resolved
edges. The [edge builder](../yidam/cli/src/corpus/edges.rs) maps each instance path
to its position in the node list. It then resolves each target relative to the
file containing the link.

| Target written in the gage file | Relationship | What the lookup finds |
| --- | --- | --- |
| `../gage.ont.yml` | `instance-of` | Class definition |
| `../../catalog/usgs-nwis.md` | `sourced-from` | Source record |
| `../concept/hydropeaking.yml` | `sources-from` | Concept instance |
| `../concept/low-flow.yml` | `sources-from` | Concept instance |

Look closely at `sourced-from`. That link documents provenance.
The [gage class](../examples/streamflow/.yidam/corpus/gage.ont.yml) declares
`sources-from` for the concepts a station's record helps compute.

Each resolved link keeps its target path and its position in the author's link list.
A matching instance also gets a destination index. The builder records incoming
references so readers can find the other end. Only links with a destination instance
enter this walk. A missing file also has no destination index, which is why
[`graph-check`](../yidam/cli/src/corpus/graph_check.rs) checks the path separately.

## The four stages of a query

1. **[Parse](../yidam/cli/src/cmd/query/lang.rs).** The parser reads two class steps and one hop.
   Spaces around `-sources-from->` keep the hyphenated name inside one token.
2. **[Check](../yidam/cli/src/cmd/query/check.rs).** The checker compares the path with the
   class definitions, shared properties and relationships used in the corpus.
   An unknown class rejects the query. An undeclared relationship can produce a warning,
   depending on the class's `edge_policy`.
3. **[Walk](../yidam/cli/src/cmd/query/exec.rs).** Start at both gages. Follow outgoing
   `sources-from` links and keep concept destinations. If two paths reach the same
   instance, it appears once. A reverse hop swaps the ends during traversal.
4. **[Project](../yidam/cli/src/cmd/query/mod.rs).** Count all matches, apply the limit,
   then copy the requested fields into the result rows.

Try reversing the hop, then limiting the original answer.

```sh
yidam query 'concept <-sources-from- gage' --select label
yidam query 'gage -sources-from-> concept' --select label --limit 1 --format json
```

The reverse walk returns both gages. The limited query reports `matched: 3` and
`returned: 1`. Its `cost` still counts three edges walked and five nodes read.
Those five are the two gages and three concepts evaluated during the walk.
The loader had to build a graph over all eight instances.

**Where does search fit?** This path starts with a class, so the CLI skips the vector
index. A similarity anchor such as `concept~"summer flows"` uses retrieval to choose
starting nodes. The same evaluator then follows the written links. The
[retrieval guide](inside-retrieval.md) compares those anchors with hybrid search and shows how to pack the results.

## Three views of one edit

![The working tree drops to two matches on save, HEAD on commit, and the running MCP server on restart. Rings mark the first change for each reader.](../yidam/web/docs/public/diagrams/query-snapshots.png)

[Enlarge the snapshot timeline](../yidam/web/docs/public/diagrams/query-snapshots.svg)

Read across a row to follow one reader. Read down a column to compare answers
at the same moment. Each ring marks the first time that reader sees two matches.

To reproduce the bottom row, [connect an MCP client](mcp-server.md) before editing.
Run the same tool call after each step. Keep the server process running until the final step.

**Edit.** In the example copy, remove just these two lines from
`.yidam/corpus/gage/canyon-outlet.yml`. Save the file.

```yaml
  - target: ../concept/low-flow.yml
    relationship: sources-from
```

```sh
yidam query 'gage -sources-from-> concept' --select label
yidam query 'gage -sources-from-> concept' --select label --at HEAD
git diff -- .yidam/corpus/gage/canyon-outlet.yml
```

Low flow disappears from the first answer. The node still exists.
You removed the only gage link that reached it. The committed graph and the server
still have that link.

**Commit.** Review the diff. If it contains only that removal and the checks pass,
record the experiment in this disposable copy.

```sh
yidam graph-check && yidam lint
git commit -m 'revise: withdraw the Low flow link for this experiment' -- .yidam/corpus/gage/canyon-outlet.yml
yidam query 'gage -sources-from-> concept' --select label --at HEAD
```

<details>
<summary>After the commit, which reader still returns three concepts?</summary>

The original MCP server. The new commit moves `HEAD`, so both CLI queries now
return two concepts. The server still holds the graph it loaded before the edit.

</details>

**Restart.** Restart the MCP server process and repeat the tool call.
The new process loads the saved files and returns two concepts.
Rebuilding a vector index would have no effect on this typed walk.

## The graph inside a commit

![Two commits select different versions of Canyon Outlet but share one Low flow blob. Only the earlier version links to Low flow.](../yidam/web/docs/public/diagrams/git-objects.png)

[Enlarge the Git object graph](../yidam/web/docs/public/diagrams/git-objects.svg)

Solid arrows show Git references, with intermediate directories omitted.
The dashed arrow is a knowledge relationship written inside the earlier YAML file.
Git stores file contents as **blobs**. A **tree** associates names with objects.
A **commit** points to a tree and records its parents.

Compare the object IDs for both files before and after the change.

```sh
git ls-tree -r HEAD~1 -- .yidam/corpus/gage/canyon-outlet.yml .yidam/corpus/concept/low-flow.yml
git ls-tree -r HEAD -- .yidam/corpus/gage/canyon-outlet.yml .yidam/corpus/concept/low-flow.yml
yidam query 'gage -sources-from-> concept' --at HEAD~1 --select label
yidam query 'gage -sources-from-> concept' --between HEAD~1..HEAD --select label
```

Only the gage blob changes. The [historical reader](../yidam/cli/src/cmd/query/at.rs)
lists paths with `git ls-tree` and reads blobs in batches with `git cat-file`.
It rebuilds classes, instances, universal properties and edges from that revision.
Your checkout stays in place.

`--at HEAD~1` returns three concepts under the earlier schema. The checker also
compares its verdict with the committed schema at `HEAD` to flag differences.
Historical queries reject similarity anchors because today's index cannot supply a historical ranking.

`--between` repeats the query at each commit touching `.yidam/corpus/` in the range,
reusing unchanged blobs. The range excludes its starting commit.
Here the series has one row with two matches. Both history options belong to the CLI.

## A proposal on a separate branch

What if the server itself writes a change? With the optional `act` tier enabled,
a branch-writing `propose` call can draft changes for review.
The [proposal writer](../yidam/cli/src/cmd/propose/write.rs) seeds a temporary Git
index from the base commit, writes trees and commits, and creates a `propose/` ref.
Your staging area, working files and current branch stay in place.

The server reloads after its own write. The checked-out graph can still give the
same answer because the draft lives on another branch. Use the branch name from
the proposal receipt in place of `<branch>`. Compare the patch with the answer
you would get from the proposed tree.

```sh
git diff HEAD..'<branch>'
yidam query 'gage -sources-from-> concept' --at '<branch>' --select label
```

A draft that only changes the catalog can leave the result unchanged.
After an external merge, restart the server to read the new baseline.
[Inside a proposal](inside-a-proposal.md) follows the draft through validation, review and merge.
