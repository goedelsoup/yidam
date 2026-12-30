# Across repositories

**Who owns the earlier readings at Canyon Outlet?** The station registry
attributes them to Canyon Outlet. A second repository holds an installation
log that puts the station's opening after those readings.

The agent can read both records, quote the disputed sentence and explain
why it doubts the attribution. Each maintainer controls their own history.
A correction published upstream reaches the consumer when the consumer
updates its dependency.

![The registry supplies a pinned copy. One search in analysis finds two Canyon Outlet records with different origins.](../yidam/web/docs/public/diagrams/tonpa-boundary.png)

[Enlarge the repository boundary](../yidam/web/docs/public/diagrams/tonpa-boundary.svg)

## Run the two-repository lab

From the template root, run the [citation lab](../scripts/citation-lab.py)
with Python 3, Git and the [yidam CLI](installation.md) on your path.

```sh
python3 scripts/citation-lab.py
```

The script creates two temporary repositories, starts local MCP servers
and saves five `check_citation` replies. The records and editorial decisions
are fictional. The searches, commits, checks and failed lint run are real.
The lab uses keyword search and needs no model or network connection.

Change into the `analysis` directory printed at the end. The lab leaves
it on the reviewed version. The following commands work from there.

```sh
git log --oneline --decorate --graph --all
git -C ../registry log --oneline --decorate
ls ../*.json
```

| Directory | Who writes here | What to inspect |
| --- | --- | --- |
| `../registry` | Producer | Three upstream commits tagged `edition-1` through `edition-3` |
| `analysis` | Consumer | The local installation record, argument, citation, question and dependency lock |
| `.yidam/tonpa/registry/` inside analysis | The dependency installer | The copy at the selected upstream commit. Edit the local argument in `.yidam/corpus/`. |

## 1. Discover two accounts of one station

Yidam's dependency manager, `tonpa`, can install a published
[`.yiz` bundle](sharing-derivations.md#fetched-dependencies) or read a
[sibling repository at a commit](sharing-derivations.md#pinned-path-dependencies).
The lab uses the latter. This is the initial setup it already performed.

```sh
first=$(git -C ../registry rev-parse edition-1)
yidam tonpa add "../registry@$first" --name registry
```

The consumer commits `.yidam/tonpa.toml` and `.yidam/tonpa/tonpa.lock`.
The declaration names the sibling and revision. The lock records the identity
and digest. `tonpa verify` checks the installed content against the lock.
It cannot establish whether the station history is accurate.

Run these reads on the completed lab.

```sh
yidam tonpa verify
yidam retrieve 'Canyon Outlet' --class gage --k 2 --format json
yidam query gage --across --select label --format json
yidam query gage --dependency registry --select description --format json
```

| Read | How the agent keeps the sources apart |
| --- | --- |
| `retrieve` | `gage/canyon-outlet` has `origin: null`. `registry::gage/canyon-outlet` has `origin: "registry"`. |
| `query --across` | Each corpus runs its own walk. The labels match, but each row retains its origin. |
| `query --dependency registry` | This reads the sibling at its locked commit. The result is local to that query and can show `origin: null`. Keep the dependency name and revision with it. |

With MCP, call `retrieve` and pass the returned qualified ID to `get_node`.
Each JSON block gives the `params` of a [`tools/call` request](mcp-server.md).

```json
{ "name": "retrieve", "arguments": { "query": "Canyon Outlet", "k": 5 } }
```

```json
{ "name": "get_node", "arguments": { "id": "registry::gage/canyon-outlet" } }
```

Read `gage/canyon-outlet` separately. A shared class, slug or label alone
cannot establish identity. In this exercise both logs concern the same
station and regulation change. In a real review, check identifiers, time
windows, units and definitions before treating different statements as a conflict.

## 2. Cite a claim you dispute

Inspect the consumer's original position.

```sh
git show disputed:.yidam/corpus/gage/canyon-outlet.yml
git show disputed:.yidam/asks/registry/coverage.md
```

The local log directly supports the installation date relative to the change.
The agent infers that the earlier rows are in doubt. It records the producer's
exact sentence beside its own argument. The hash here comes from one run.

```yaml
description: |
  Our log dates installation after the change. [verified]

  We dispute the registry. Our installation log puts the earlier rows in doubt. [inference]
links:
  - target: ../gage.ont.yml
    relationship: instance-of
  - target: ../../catalog/log.md
    relationship: sourced-from
cites:
  - package: registry
    node: gage/canyon-outlet
    commit: 34ca4c211fb2b139d090278573ca3384ccba7b0b
    tag: verified
    span: Canyon Outlet covers both sides of the regulation change.
```

**The distinction between `links` and `cites` matters.** Graph edges resolve
within a corpus. A citation identifies evidence across the boundary. Use the
unqualified node ID inside `cites` because `package` already identifies the owner.
A graph walk cannot follow that citation into the producer's graph.

The foreign `tag` records the producer's standing as observed. The local
`[inference]` expresses the consumer's judgment. The citation format is the
same for agreement and disagreement. The local prose makes the disagreement
explicit. A clean citation check can coexist with a disputed claim.

The agent also leaves a question in `.yidam/asks/registry/coverage.md`.
It records `pin`, `node` and `status: open`. The file belongs to the consumer.
It sends no message and creates no upstream issue.

## 3. Follow the upstream correction

![The first pin stays in use after publication. Installing the notice produces a warning. Installing a correction breaks the old quote until review.](../yidam/web/docs/public/diagrams/tonpa-pin.png)

[Enlarge the version comparison](../yidam/web/docs/public/diagrams/tonpa-pin.svg)

<!-- replay: citations -->

The lab advances the registry twice. On the consumer's review branch,
`yidam tonpa update registry` moves the pinned path to the sibling's current
`HEAD`. It updates the declaration, lock and installed copy. Check the upstream
tip before running this command in your own repository.

**How does the agent notice an upstream change?** Compare the lock with
the sibling's available history. In the lab, reconstruct that comparison
from the disputed version.

```sh
git show disputed:.yidam/tonpa/tonpa.lock
git -C ../registry log --oneline edition-1..HEAD
git -C ../registry diff edition-1 HEAD -- .yidam/corpus/gage/canyon-outlet.yml
```

For another pinned sibling, substitute its locked `rev` for `edition-1`.
A local checkout only shows the upstream history available on that machine.
The `asks` clock tracks a change to the consumer's pin. It does not poll
the producer for releases.

To test a proposed citation over MCP, send the fields from one `cites` entry
as the arguments. Substitute the commit from your own `disputed` version.
On the completed lab this old citation should fail.

```json
{
  "name": "check_citation",
  "arguments": {
    "package": "registry",
    "node": "gage/canyon-outlet",
    "commit": "34ca4c211fb2b139d090278573ca3384ccba7b0b",
    "tag": "verified",
    "span": "Canyon Outlet covers both sides of the regulation change."
  }
}
```

Compare `citation.commit` with the matching package's `pin` in `dependencies`.
Inspect `findings` for the reason. Each saved reply comes from a fresh MCP server with the
dependency installed at that step.

```sh
cat ../notice.json
cat ../correction.json
```

| Saved reply | Installed edition | `holds` | `gates` | Interpretation |
| --- | --- | --- | --- | --- |
| `first-read.json` | 1 | true | false | The citation accurately quotes a claim the consumer rejects. |
| `upstream-moved.json` | 1 | true | false | The producer committed edition 2. The consumer still reads edition 1. |
| `notice.json` | 2 | false | false | An archive review is under way. The quote survives. The recorded pin differs. |
| `correction.json` | 3 | false | true | The producer reassigned the earlier rows. The old sentence disappeared. |
| `reviewed.json` | 3 | true | false | The consumer reconsidered its conclusion and cited the correction. |

**Read both booleans.** `holds` means there were no findings. `gates`
means at least one finding would fail lint. A successful MCP request can
return a failing citation. The [handler](../yidam/cli/src/cmd/serve/claims.rs)
and [lint](../yidam/cli/src/cmd/lint/citations.rs) use the same citation checks.

- `external-citation-pin-moved` warns when the recorded and installed commits differ.
- `external-citation-span-drift` blocks when the quoted words disappear.
  Line wrapping is tolerated. A changed assertion needs another reading.
- A live unpinned path can report `external-citation-unpinned`. Use a pinned
  path or versioned bundle when you need to reconstruct an exact reading.

The lab sets `[due] asks_after = 0`. Run `yidam due --format json` after
a re-pin to find questions that need another reading. Edition 2 put the
`asks` clock into `due`. Its review notice did not answer the question,
so the lab kept the original pin on the ask.

<details>
<summary>Can a citation still pass when the meaning has changed?</summary>

Yes. Imagine the publisher keeps the original sentence under a heading
called “Withdrawn interpretation”. The words can still match. If you update
the hash without reading the surrounding text, the new citation can appear
clean while the local argument misrepresents the producer. Inspect the
whole node and its history before changing a pin, tag or span.

</details>

## 4. Reconcile the evidence without erasing the dispute

![The original local position cites edition 1. The revised position cites edition 3. The answered question keeps both commit IDs.](../yidam/web/docs/public/diagrams/tonpa-history.png)

[Enlarge the two histories](../yidam/web/docs/public/diagrams/tonpa-history.svg)

Read the upstream correction alongside the evidence held locally.

```sh
git -C ../registry diff edition-1 edition-3 -- .yidam/corpus/gage/canyon-outlet.yml
git show disputed:.yidam/catalog/log.md
git diff disputed answered -- .yidam/corpus .yidam/asks .yidam/tonpa.toml .yidam/tonpa/tonpa.lock
```

The registry now says “Canyon Outlet began after the change. Earlier rows
belong to another station.” This resolves the attribution question. It supplies
no observations and identifies no replacement station.

The reviewer changes the local conclusion from **doubt the earlier rows**
to **exclude them from this station**. It remains an inference. They record
the new span and commit together, keep the original `pin` on the ask and
set `answered_at` to edition 3's commit. The final `asks` clock reads `ok`.

**If the evidence still conflicts**, keep the local disagreement explicit.
Record the sentence you actually contest and why the local evidence matters.
Keep an unanswered question open. Only move its pin after reading the new edition.
If the old span disappeared, reassess the argument before changing the citation.
Leave the proposed update off the baseline while the citation fails.

Each repository governs its own conclusion. A [collective resolution](when-agents-disagree.md)
can settle the consumer's position. It has no authority over the producer.
The two histories may continue to disagree.

## 5. Verify the original reading

The command below reconstructs what the consumer cited, even though the
installed copy now holds edition 3.

```sh
git show disputed:.yidam/tonpa/tonpa.lock
git -C ../registry show edition-1:.yidam/corpus/gage/canyon-outlet.yml
git show answered:.yidam/asks/registry/coverage.md
```

Compare the lock's `rev` with `git -C ../registry rev-parse edition-1`.
The local `disputed` commit preserves the argument and the producer's
commit ID. The producer's Git objects preserve the text. Keep those objects
or an authorized archive available. A hash alone cannot restore lost content.

For an indexed consumer, [rebuild the index](inside-retrieval.md) after
updating dependencies and restart the MCP server. The lab deliberately
uses keyword search so a stale vector index cannot obscure the pin change.

[Trace the downstream memo](trace-a-claim.md) to see how a third repository uses the analysis and reacts to the correction.
