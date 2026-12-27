# From question to answer

**Which units apply to 7Q10 at Canyon Outlet?** An agent can work that out by
reading two files. Can the next agent answer from the Low flow concept alone?

Try the same reads before and after a reviewed change. Keep an eye on three
things that can move independently — the Git commit, the index and the snapshot
held by a running MCP server.

## Start with a disposable checkout

From the template root, copy the [streamflow example](../examples/streamflow/README.md).
Use a shell with a Git identity and a [CLI](installation.md) that supports
`propose accept` and local indexing. Enable writes only in this scratch copy.
The first index build may download the embedding model.

```sh
lab=$(mktemp -d)
cp -R examples/streamflow/.yidam "$lab/"
cd "$lab"
printf '[serve]\nact = true\n' > .yidam/config.toml
printf '/.fastembed_cache/\n/.yidam/embeddings/\n/.yidam/index/\n' > .gitignore
git init -q -b main
git add .gitignore .yidam
git commit -m 'genesis: trace a question through the streamflow example'
base=$(git rev-parse HEAD)
yidam embed && yidam index build
```

Keep this shell for review. Connect a [local MCP client](mcp-server.md) to
`yidam serve --mcp` in the same directory. Check `capabilities.yidam.act`
and look for `doubt` in `tools/list`. Each JSON block below gives the
`params` for one `tools/call`. Save the first two replies for comparison.

## 1. The agent checks what is missing

![Low flow defines the statistic. The gage supplies the discharge units. The reviewer can connect the two.](../yidam/web/docs/public/diagrams/agent-gap.png)

[Enlarge the evidence diagram](../yidam/web/docs/public/diagrams/agent-gap.svg)

Find the concept by name and return the whole matching passage.

```json
{ "name": "retrieve", "arguments": { "query": "7Q10 units", "class": "concept", "k": 2, "text": "passage" } }
```

In this run, `results[0].id` is `concept/low-flow`. Its text defines 7Q10
using the annual minimum seven-day mean discharge. It leaves out the units.
Now check which concepts use the station's record.

```json
{ "name": "pack", "arguments": { "query": "gage~\"Canyon Outlet\" -sources-from-> concept", "budget": 800 } }
```

Check `result.structuredContent`. The [anchor](inside-retrieval.md#the-anchor-and-the-graph-walk)
is Canyon Outlet. Both **Hydropeaking** and **Low flow** fit. The receipt shows
`written: 2`, `omitted: 0` and `elided: 0`. There is no `[truncated]` marker.
More budget would give the agent the same two descriptions.

The [graph walk](inside-a-query.md) returns the concepts at the ends of the links.
Read the starting gage separately and check the complete concept for overlooked evidence.

```json
{ "name": "get_node", "arguments": { "id": "gage/canyon-outlet" } }
```

```json
{ "name": "get_node", "arguments": { "id": "concept/low-flow" } }
```

The [gage](../examples/streamflow/.yidam/corpus/gage/canyon-outlet.yml)
gives `units: cubic feet per second`. The [concept](../examples/streamflow/.yidam/corpus/concept/low-flow.yml)
never connects those units to 7Q10. That is the gap. This fictional station
supplies no observations from which to calculate a numeric 7Q10.

## 2. The agent proposes a question

![MCP drafts a question. A reviewer accepts it, adds an explanation, closes the question and advances main.](../yidam/web/docs/public/diagrams/agent-review.png)

[Enlarge the review sequence](../yidam/web/docs/public/diagrams/agent-review.svg)

Use [`doubt`](../yidam/cli/src/cmd/serve/doubt.rs) for a reader's question.
[`propose`](inside-a-proposal.md) drafts changes licensed by automated findings.
Neither tool accepts an arbitrary replacement description.

```json
{ "name": "doubt", "arguments": { "id": "concept/low-flow", "detail": "Which units apply to 7Q10 at Canyon Outlet?", "dry_run": true } }
```

Check the node path, `head`, `finding.check: "reader-doubt"` and `written: null`.
If `already` is true, inspect the existing question. Otherwise make the write.

```json
{ "name": "doubt", "arguments": { "id": "concept/low-flow", "detail": "Which units apply to 7Q10 at Canyon Outlet?" } }
```

The receipt names `written.branch` and `written.commits[0]`. The draft adds
one open record under `yidam.findings`. The description on `main` is unchanged.
Stop the server before switching branches.

## 3. A reviewer answers on a branch

In the original shell, compare the branch and commit below with the receipt.
This fresh exercise has exactly one draft. Inspect the patch before accepting it.

```sh
node=.yidam/corpus/concept/low-flow.yml
proposal="propose/doubt/$(git rev-parse --short "$base")"
draft=$(git rev-parse "$proposal")
git show "$draft"
git switch -c review/units "$base"
yidam propose accept "$draft"
```

Continue only if the [acceptance gate](inside-a-proposal.md#the-validation-gate)
passes. The reviewer still has to check the reasoning. Averaging discharge
preserves its units. Selecting a low-flow statistic from those means preserves
them too. The ten-year recurrence interval describes frequency.

In `$node` add this paragraph at the end of `description: |`, just above
`properties:`. Keep the blank line and two-space indentation. Mark the deduction
as an inference and limit it to this station.

```diff
   most common way this statistic is misread.
+
+  At Canyon Outlet, the seven-day mean and its 7Q10 retain the discharge units of the
+  gage record, cubic feet per second. [inference]
 properties:
```

```sh
git diff -- "$node"
git commit -m 'revise: explain why Canyon Outlet 7Q10 retains discharge units' -- "$node"
```

Now remove the specific `reader-doubt` record matching the receipt's `finding.id`.
In this copy it is the only record, so remove the empty `findings` and `yidam`
keys too. Leave other findings intact if adapting this exercise.

```sh
git diff -- "$node"
git commit -m 'close: the Low flow description now gives the units for Canyon Outlet' -- "$node"
yidam graph-check
yidam lint
git diff "$base" HEAD
git log --oneline "$base..HEAD"
```

Expect three events — `open`, `revise` and `close` — and only the new paragraph
in the final diff. In this run all eight instances passed. Lint reported one
informational `decision-uncited` finding for `three-classes.yml`. Review the
results before merging.

```sh
git switch main
git merge --ff-only review/units
yidam index status
```

## 4. The next agent repeats the reads

![After merge the pack includes the new units. Only after rebuilding does the indexed passage include them too.](../yidam/web/docs/public/diagrams/agent-refresh.png)

[Enlarge the three checkpoints](../yidam/web/docs/public/diagrams/agent-refresh.svg)

**Pause before rebuilding.** Start a fresh server on `main`. In the initialization
reply, `capabilities.yidam.corpus.commit` names the reviewed tip. `indexed_commit`
still names the original commit and `stale` is true. Repeat the first two calls.

The gage anchor still works because its record did not change. The pack follows
its links into the newly loaded graph. The search hit still carries the old
passage from the index. An edit to the anchor itself could also change which
node the next build selects.

Stop the server. Regenerate the [text records and vectors](inside-retrieval.md#the-text-and-vector-files)
and check the exact sentence that went into the index.

```sh
yidam embed && yidam index build
yidam index status
grep -F 'cubic feet per second' .yidam/embeddings/concept/low-flow.json
yidam retrieve '7Q10 units' --class concept --k 2 --text passage --format json
yidam pack 'gage~"Canyon Outlet" -sources-from-> concept' --budget 800 --format json
```

Reconnect MCP and repeat the same two calls. Both commit IDs should agree
and `stale` should be false. These were the results with the default local model.

| Fresh session | Low flow passage includes units | Pack includes units | Estimated tokens used |
| --- | --- | --- | ---: |
| Original | No | No | 465 |
| Merged, old index | No | Yes | 498 |
| Merged, rebuilt index | Yes | Yes | 498 |

**Compare the text, even when the ranking stays the same.** Low flow ranked
first every time. The default snippet around the first mention of 7Q10 missed
the new paragraph even after rebuilding. That is why the check requests `passage`.

The next agent can now answer directly from the pack.

> At Canyon Outlet, 7Q10 is expressed in cubic feet per second. The seven-day
> mean retains the units of the discharge record. [inference]

To trace that sentence back to the question, run `git log -p "$base..main" -- "$node"`.
The current file holds the answer. Git preserves who asked, what changed and
why the reviewer closed the question.

[Two agents, one graph](two-agents.md) repeats this exercise with concurrent questions and a merge conflict.
