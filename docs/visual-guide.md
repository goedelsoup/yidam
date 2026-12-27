# How yidam works

<span id="a-visual-guide-to-yidam"></span>

Which files need to change when you rename one node? Start with the repository, follow the
arrows into **Low flow**, then check your prediction against the CLI.

[Start with the diagram](#the-repository) or [choose a question](#where-to-go-next).

[Explore streamflow in your browser](https://goedelsoup.github.io/yidam/main/corpora/streamflow/)
to follow along without installing anything. For the commands, [install the CLI](installation.md)
and start in a directory where you can create a fresh copy.

```sh
git init -q streamflow && cd streamflow
yidam init --example streamflow
```

The example includes eight instances across three classes and a first commit called **genesis**.
You can always compare your edits with that starting point.

## The repository

![A person using the CLI and an agent using MCP read the same class, instance and source files. Git records changes over time.](../yidam/web/docs/public/diagrams/repository.png)

[Enlarge the repository layout](../yidam/web/docs/public/diagrams/repository.svg)

Read the diagram from top to bottom. A person can ask the CLI a question. An agent can ask
through the [MCP server](mcp-server.md) running in the same repository. Both can follow the
links already written in the files.

The middle row shows three files you can open side by side. Start with the instance in the middle.

- **Instance** — [Canyon Outlet gage](../examples/streamflow/.yidam/corpus/gage/canyon-outlet.yml)
  describes one illustrative station. Its `properties` give the units as cubic feet per second.
- **Class** — [gage.ont.yml](../examples/streamflow/.yidam/corpus/gage.ont.yml)
  defines what every gage can say. Its `edges` allow a gage to point to a concept through
  `sources-from`.
- **Source** — [the USGS catalog entry](../examples/streamflow/.yidam/catalog/usgs-nwis.md)
  identifies the source for the measurement conventions. The station itself is fictional.

The line at the bottom shows a different kind of connection. Each commit records a state of
the files. Follow a link to see what a station relates to today. Read the history to see
when someone added that link and why.

## The neighborhood of Low flow

![Hydropeaking and Instream flow right refine Low flow. Canyon Outlet gage points to it through sources-from. Low flow refines Base-flow separation.](../yidam/web/docs/public/diagrams/low-flow.png)

[Enlarge the Low flow graph](../yidam/web/docs/public/diagrams/low-flow.svg)

Each arrow starts in the file that stores the link. The arrowhead points to the target.
This view shows only the links between instances that touch
[Low flow](../examples/streamflow/.yidam/corpus/concept/low-flow.yml).

Follow the right-hand arrow from Canyon Outlet gage. The corresponding entry in its
`links` list reads as follows.

```yaml
- target: ../concept/low-flow.yml
  relationship: sources-from
```

Resolve the path from the gage file. Go up one directory from `gage/` to `corpus/`, then
down into `concept/`. The relationship tells you how to read the connection. Here the
station record helps compute a low-flow statistic.

You can also travel against an arrow. Start at Low flow and look for a one-hop path to
Hydropeaking.

```sh
yidam query --paths concept/low-flow concept/hydropeaking --max-hops 1
```

The result includes `concept <-refines- concept`. Read the arrow from right to left.
Hydropeaking refines Low flow. The query found that connection using the link in
[Hydropeaking](../examples/streamflow/.yidam/corpus/concept/hydropeaking.yml).
You only have to write the link once.

**Try a prediction.** Cover the center box. Which three files would point at a missing
target if you moved `low-flow.yml`? Would you edit Base-flow separation?

<details>
<summary>Check your answer against the arrows</summary>

Follow the incoming arrows back to their starting points.

| File under `.yidam/corpus/` | Relationship to Low flow |
| --- | --- |
| `concept/hydropeaking.yml` | `refines` |
| `concept/instream-flow-right.yml` | `refines` |
| `gage/canyon-outlet.yml` | `sources-from` |

Base-flow separation sits at the end of the outgoing arrow. Low flow stores that
link, so the Base-flow separation file needs no edit.

</details>

## The change and the gate

![A plain move breaks three links. Restore the file and use yidam rename to update three links and two citations. Check the result before committing.](../yidam/web/docs/public/diagrams/gate.png)

[Enlarge the rename paths](../yidam/web/docs/public/diagrams/gate.svg)

The left path shows what happens if you move only the file. The
[quickstart](quickstart.md#3-watch-the-gate-stop-you--three-minutes) shows the three errors. Take the right path in your fresh copy.
Preview the change first.

```sh
yidam rename concept/low-flow concept/low-flow-statistics --dry-run
```

The plan names the three files you predicted and one more file.
[questions.yml](../examples/streamflow/.yidam/bench/questions.yml) cites the old node twice.
Those citations sit outside the instance graph. That explains why the plan rewrites five
references even though only three arrows point in.

Apply the change and inspect the result before you commit.

```sh
yidam rename concept/low-flow concept/low-flow-statistics
yidam graph-check && yidam lint
git diff HEAD -- .yidam
```

`graph-check` should report eight clean instances. `lint` checks the class rules and
other corpus conventions. In the diff, look for the rewritten targets and the
`moved-from` entry on the renamed node. The label still reads **Low flow**.
Only its address changed.

If the diff matches the plan and both checks pass, record the move in the example repository.

```sh
git add -A -- .yidam
git commit -m 'migrate: name the low-flow file for the statistics it describes'
git log --oneline -2
```

Look back at the original node without undoing your change.

```sh
git show HEAD~1:.yidam/corpus/concept/low-flow.yml
```

`HEAD~1` names the commit before the rename. Git can still show the old file because
that commit preserves its path and contents.

## From one change to an inquiry

![The baseline branches into an input record and a revision. A merge brings both commits back to main.](../yidam/web/docs/public/diagrams/phase.png)

[Enlarge the phase history](../yidam/web/docs/public/diagrams/phase.svg)

A rename changes an address. An inquiry can change what you know. For example,
two filters can yield different base-flow estimates from the same record.
Which filter produced the reported value?

The [phase walkthrough](git-branch-model.md#one-phase-on-main) starts in a separate
copy of streamflow. It shows how to record that question, keep the work on a branch
and merge it into `main`.

## Your own corpus

![Run yidam clone in the template. Work with an agent in the new repository to turn seeds and a scaffold into a linked corpus.](../yidam/web/docs/public/diagrams/bootstrap.png)

[Enlarge the bootstrap flow](../yidam/web/docs/public/diagrams/bootstrap.svg)

The diagram shows the [full bootstrap flow](bootstrap-flow.md).
For a small start, run `yidam init` in a new empty Git repository.
[Build your first corpus by hand](first-corpus-by-hand.md) to replace the placeholders
and write your own genesis commit.

For a repository with inherited guidance and CI, follow the [bootstrap dialogue](quickstart.md#4-make-your-own--the-bootstrap-dialogue).
You and an agent decide which classes belong in the domain and which relationships they allow.
Try drawing one arrow between two examples before you name the relationship.
Which file should hold the link?

## Where to go next

- **How does an agent read?** [Follow a query through the CLI and MCP](inside-a-query.md), then [build context for an agent](inside-retrieval.md).
- **How does a change reach Git?** [Trace a proposal](inside-a-proposal.md) or [run the whole loop](agent-walkthrough.md).
- **What if two agents disagree?** Compare [concurrent edits](two-agents.md) with [contradictory claims that merge cleanly](when-agents-disagree.md).
- **What if the source changes?** [Replay a correction](new-evidence.md), [compare repositories](across-repositories.md) or [trace a memo to its sources](trace-a-claim.md).
- **How do I start an inquiry?** [See how a repository begins](bootstrap-flow.md) or [follow a phase through Git](git-branch-model.md#one-phase-on-main).
