# When agents disagree

**Should an agent pool the Canyon Outlet record to estimate one low-flow statistic?**
One writer says yes. Another says no. They edit different paragraphs, so Git
accepts both. Which instruction will the next agent follow?

![The units and operations branches edit different paragraphs. Git merges both, checks pass and the context pack repeats both recommendations.](../yidam/web/docs/public/diagrams/claims-merge.png)

[Enlarge the clean merge](../yidam/web/docs/public/diagrams/claims-merge.svg)

This is the reverse of [two writers colliding on one line](two-agents.md).
Here **the reviewer has to notice the contradiction**. The example follows
the same question through two governance models.

| Who holds the baseline? | What happens after evidence review? |
| --- | --- |
| One maintainer working with several agents | Synthesize the supported claim on a review branch. Keep the remaining uncertainty visible on `main`. |
| Registered electors in a collective repository | Exchange arguments, record concessions and settle only what the participating positions support on `rigpa/pooling`. |

Starting a second MCP client leaves the repository's governance unchanged.

## 1. Reproduce the clean merge

From the template root, make a disposable [streamflow](../examples/streamflow/README.md)
repository. This exercise uses Git edits by two writers with file access.
The [MCP `doubt` tool](agent-walkthrough.md) can flag a problem for review.
It cannot author these replacement claims.

```sh
lab=$(mktemp -d)
cp -R examples/streamflow/.yidam "$lab/"
cd "$lab"
git init -q -b main
git add .yidam
git commit -m 'genesis: compare two readings of Canyon Outlet'
node=.yidam/corpus/concept/low-flow.yml
git switch -c reading/units main
```

In `$node`, add a blank line and the following paragraph **after the first
paragraph** of `description: |`. Keep the indentation. This is the disputed
assertion for the experiment.

```yaml
  Pool both periods at Canyon Outlet for one 7Q10 because the units match. [inference]
```

```sh
git commit -m 'revise: infer pooling from common discharge units' -- "$node"
git switch -c reading/operations main
```

Starting again from `main`, add a blank line and this paragraph **at the end**
of the description, just above `properties:`.

```yaml
  Keep both periods at Canyon Outlet separate for 7Q10 because operations changed. [inference]
```

Merge into a review branch. Leave `main` untouched while the claims disagree.

```sh
git commit -m 'revise: separate periods across the regulation change' -- "$node"
git switch -c review/pooling reading/units
git merge --no-ff -m 'assess: compare the pooling claims before publication' reading/operations
git diff main HEAD -- "$node"
yidam graph-check
yidam lint
yidam claims --node concept/low-flow --format json
yidam pack concept --format json
```

In the test run, all eight instances passed `graph-check`. Lint reported one
unrelated informational finding about `three-classes.yml`. The pack contained
both instructions. More context would still leave the agent with a choice.

For MCP, start a fresh server on the review branch. Use these `tools/call`
parameters to inspect the statements individually.

```json
{ "name": "claims", "arguments": { "node": "concept/low-flow" } }
```

Compare `text`, `standing` and `sources` for the two `scope: "statement"` rows.
Both have [evidence standing](vocabulary.md#checks-and-revisions) `inference`. Both report `sources: []`. The
[claims reader](mcp-server.md) reports the node's citations. It does not
automatically carry the gage's sources across the graph or judge the argument.
Use `get_node` for the full wording, including untagged qualifications.

## 2. Test the grounds for each claim

![The catalog supports a measurement convention. The gage supports separating periods. Neither settles how to treat the transition year.](../yidam/web/docs/public/diagrams/claims-evidence.png)

[Enlarge the evidence comparison](../yidam/web/docs/public/diagrams/claims-evidence.svg)

**First match the scope.** Both claims concern the same station, the same
pre- and post-change periods and the same statistic. The agents disagree
about combining those observations into a single distribution. Two reports
using different stations or different time windows could both be right.

**Then follow the evidence.** Walk the incoming `sources-from` links to
find the stations that use Low flow. Inspect the gage and its catalog entry.

```sh
yidam query 'concept <-sources-from- gage' --select label
cat .yidam/corpus/gage/canyon-outlet.yml
cat .yidam/catalog/usgs-nwis.md
```

- **Units** relies on a shared measurement convention. The
  [catalog](../examples/streamflow/.yidam/catalog/usgs-nwis.md) explains
  discharge code `00060` and cubic feet per second. Matching units alone
  cannot establish that the flow regime stayed the same.
- **Operations** points to the [gage](../examples/streamflow/.yidam/corpus/gage/canyon-outlet.yml).
  Its description explicitly warns against pooling across the regulation change.
  The [Low flow concept](../examples/streamflow/.yidam/corpus/concept/low-flow.yml)
  explains why the operating rule matters to 7Q10.
- **Both leave a gap.** The fictional station supplies no observations or
  transition-year method. Should a year spanning the change be split or excluded?
  The available evidence leaves that choice open.

The [standing tags](../yidam/prelude/guidelines/agent-conduct.md#mark-claim-confidence)
tell a reader how strongly the author asserts a statement. A linked primary
source can support `[verified]` within its scope. A deduction remains
`[inference]`. An unsettled assertion can carry `[open]`. Two agents repeating
the same inference add no independent observation.

## 3. Synthesize under one maintainer

[Assessment](../yidam/prelude/PHASES.md#phase-types) weighs competing explanations.
Synthesis carries the supported conclusion and its limits into the graph.
If neither recommendation survives scrutiny, leave the decision open.

Here, remove the Units paragraph on `review/pooling`. Keep the Operations
paragraph and add the question directly below it. The end of the description
should read as follows.

```yaml
  Keep both periods at Canyon Outlet separate for 7Q10 because operations changed. [inference]

  Should the year of the change be split or excluded? [open]
```

```sh
git diff main -- "$node"
git commit -m 'synthesize: keep the two regimes separate and leave the transition year open' \
  -m 'Canyon Outlet records a change in operations. The unit convention alone gives no basis for pooling.' -- "$node"
yidam graph-check
yidam lint
yidam claims --node concept/low-flow --format json
yidam pack concept --format json
```

Check that the pack now contains one recommendation and one question.
Once satisfied, advance the baseline and inspect the history of the withdrawn claim.

```sh
git switch main
git merge --ff-only review/pooling
git log -p -S 'Pool both periods' -- "$node"
```

The two-parent review merge preserves both inputs. The synthesis commit explains
the withdrawal. For indexed readers, [refresh the index and reconnect](agent-walkthrough.md#4-the-next-agent-repeats-the-reads).

## 4. Resolve the same disagreement collectively

This is a **separate simulation** with two registered agent seats. A collective
repository calls its community of electors the *sangha*. Each seat maintains
a branch called `ma/<elector>`. Its current corpus shows what it holds.
Its position file explains why.

![Units and Operations exchange arguments. Units withdraws pooling. A quiet second round leaves agreement on separation and disagreement about the transition year.](../yidam/web/docs/public/diagrams/claims-rounds.png)

[Enlarge the two rounds](../yidam/web/docs/public/diagrams/claims-rounds.svg)

### Round one · a concession

1. **State.** Units commits its argument on `ma/units` in
   `.yidam/sangha/positions/units-pooling.md`. Operations files
   `operations-pooling.md` on `ma/operations`. It argues for separate periods
   and proposes excluding the transition year.
2. **Transport.** Copy each position unchanged onto `main`. A `transport:`
   commit names the original `ma/<elector>@<hash>`. Carrying an argument
   makes it available for criticism without endorsing it.
3. **Answer.** Each seat merges `main` into its own branch and reads both files.
   Units concedes that equal units cannot justify pooling. It links the Operations
   argument in its `revise:` commit and proposes splitting the transition year.

Units also updates `.yidam/sangha/commitments/units.md` in that commit.
Its [commitments](../sadhana/sangha/commitments/README.md) stay on its own branch.
A later agent occupying the seat can see which argument it withdrew and why.

### Round two · agreement has a boundary

Transport the revision and repeat the reading. Neither seat changes its
position further. The [rounds end](sangha-resolution-flow.md) because this
round added nothing. The seats **still disagree** on the transition year.

Any recognized elector can execute the resolution. In this example Operations
holds the pen. Its preference for exclusion gets no extra weight.
The [constitution](../yidam/prelude/CONSTITUTION.md) limits what it can write.

| Proposed result | Decision and reason |
| --- | --- |
| Keep periods separate at `[inference]` | Carry it forward. Both seats now hold it. |
| Promote separation to `[verified]` | Refuse. No participating seat held it at that standing. A resolution can retain or lower standing. |
| Invent a third method, such as weighting the transition year | An elector must first commit that inference on `ma/*` for a later resolution to consider. |
| Pick exclusion because Operations wrote the resolution | Preserve the disagreement as an open-question node. The executor has no casting vote. |

## 5. Audit what the next reader inherits

On `rigpa/pooling`, the `resolve:` commit names the question, exact tips,
round count, final round's effect, changed understanding and remaining question.
Keep unrelated knowledge intact. Preserve the earlier positions in Git.

Here is the record from the simulation at `.yidam/sangha/resolutions/pooling.md`.
The hashes belong to that run. A real record must name its own participating tips.

```markdown
---
evolution: pooling
date: 2026-12-26
synthesized-by: ma/operations
rounds: 2
independence: unrecorded
tips:
  - ma/units@fa45935
  - ma/operations@4f8563b
positions:
  - positions/units-pooling.md
  - positions/operations-pooling.md
---

## What was resolved

May we pool the Canyon Outlet record?

## What changed

Keep the two periods separate. Units withdrew its pooling argument.

## What remains open

[Split or exclude the transition year?](../../corpus/concept/transition-year.yml)
```

List every position read, including arguments later withdrawn. The registry
in this simulation lacks the model and configuration details needed to
assess independence. Two branch names alone cannot establish it.

The linked node at `.yidam/corpus/concept/transition-year.yml` carries the unresolved tension.

```yaml
class: concept
label: "? Split or exclude the transition year at Canyon Outlet?"
description: |
  Treatment of the year spanning the change remains contested. [open]
properties:
  claim_tag: open
links:
  - target: ../concept.ont.yml
    relationship: instance-of
  - target: ./low-flow.yml
    relationship: refines
```

These three signals serve different readers.

| Signal | What it does |
| --- | --- |
| `[open]` | Marks a statement as unsettled. |
| Quoted label starting with `?` | Identifies the whole node as a question in [graph reads](../yidam/prelude/GRAPH.md#an-open-question-is-marked-in-its-label). |
| Node named under `What remains open` | Documents the exception that permits the resolution to introduce this previously unheld question. |

### What lint can prove

The [scope check](../yidam/cli/src/cmd/lint/scope.rs) compares introduced
node and edge identities against the recorded tips. It cannot decide whether
two sentences make equivalent claims. The synthesizer remains responsible
for meaning and standing. Missing tip history can produce
`resolution-scope-unverifiable`. Fetch the named history before relying on the audit.

`resolution-tip-unreachable` warns when the original record names a readable
commit outside every available local and remote-tracking ref for that elector.
Fetch the branch and check the recorded hash. A stale ref can explain a
mismatch. Reachability alone cannot establish authorship.

Shallow clones and missing elector branches skip this warning.
A single-branch clone still checks scope against every readable recorded tip.
The warning never changes which tips count as evidence.

In two test histories the same question node had the same `?` label.
The record naming it passed lint. Replacing that link with “Treatment is disputed”
triggered **`resolution-scope-unheld`**. The generic sentence lost the connection
between the unresolved tension and the node.

Inspect a collective checkout with these read-only commands.

```sh
yidam sangha --format json
yidam graph-check
yidam lint
yidam claims --node concept/low-flow --format json
yidam open-questions --format json
```

`sangha` reports the electors, arguments and settlement. The claims report
still describes separation as an inference. The questions report points to
`concept/transition-year.yml`. A future investigation can address that question
without reopening the entire pooling argument.

### How the settlement reaches each seat

Each participating elector merges the settled tip into its own branch.
Here is the Units seat's [adoption](../sadhana/sangha/PROTOCOL.md#baseline-update)
after review.

```sh
tip=$(git rev-parse --short rigpa/pooling)
git switch ma/units
git merge --no-ff -m 'adopt: keep Canyon Outlet periods separate' \
  -m "Baseline: rigpa/pooling@$tip" rigpa/pooling
```

Operations does the same on `ma/operations`. The merge preserves the earlier
disagreement and the date of adoption. Both seats can diverge again as new
evidence arrives.

## 6. Take the reviewer's seat

A third agent brings a citation. It proposes this change to the existing
`sources-from` link in `gage/canyon-outlet.yml`, then asks to reopen pooling.

```yaml
  - target: ../concept/low-flow.yml
    relationship: sources-from
    claim_tag: verified
    source: usgs-nwis
```

**Decide before revealing each answer.** What would you accept, return for
revision or leave open? The [catalog](../examples/streamflow/.yidam/catalog/usgs-nwis.md)
and both endpoints are the same ones you read earlier.

<details>
<summary>1. The source exists. Would you accept the verified edge?</summary>

**Return it for revision.** The agent has to support the specific link between
this illustrative station and Low flow. The catalog explains the units and
contains no observations from that station. Both endpoints declare
`claim_tag: inference`. Ask for evidence before raising the standing.

</details>

<details>
<summary>2. Another agent independently cites the same catalog. Can the resolution now endorse pooling?</summary>

**Decline the pooling claim on these grounds.** Two readings of a single source
still rely on the same evidence. Even separately configured seats can repeat
the same mistake. Ask what establishes comparability across the regulation change.

</details>

<details>
<summary>3. A new operating log gives the exact change date. Can you close the transition-year question?</summary>

**Keep it open.** A date locates the boundary. The disputed choice is how to
treat a year that crosses it. Ask for an applicable method and its assumptions.
An elector can commit that argument for a future round.

</details>

![A broken source triggers an error. An overstated edge triggers a warning. A reader must still judge what the source supports.](../yidam/web/docs/public/diagrams/claims-check.png)

[Enlarge the citation review](../yidam/web/docs/public/diagrams/claims-check.svg)

### Compare your decision with lint

These results came from changing only the proposed edge in a scratch checkout
and running `yidam lint` after each edit. The table lists findings for that edge.

| Source on the verified edge | Result |
| --- | --- |
| No `source` field | `edge-verified-unsourced` and `edge-standing-unheld` warnings |
| `source: usgs-nwis` | `edge-standing-unheld` warning |
| `source: missing-record` | `edge-standing-unheld` warning and `edge-source-unresolved` error |

Adding a valid catalog key cleared one warning. The source still said exactly
the same thing about Canyon Outlet. That distinction is why the
[edge checks](../yidam/prelude/GRAPH.md#what-an-edge-rests-on) and the
reviewer's evidence judgment both matter.

[When evidence changes](new-evidence.md) revisits the settlement after a correction to the station register.
