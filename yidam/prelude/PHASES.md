# Analysis Phases

After genesis, agent inquiry has shape. A **phase** is a named unit of work — a bounded
investigation with a declared input state, a body of agent activity, and a set of committed
outputs. Phases make the corpus's growth legible in the git log and give agents a unit of
accountability beyond the individual commit.

## Anatomy of a phase

| Element | What it is |
|---|---|
| **Name** | A short, declarative label: what question or task this phase addresses |
| **Input state** | The corpus state (branch tip, node set, open questions) at phase start |
| **Agent work** | Retrieval, calculation, synthesis, or assessment — using the domain computer |
| **Outputs** | New or revised nodes, new edges, resolved or opened questions |
| **Commit pattern** | One or more commits forming a coherent unit; the final commit names the phase |

## Phase types

**Investigation** — An agent explores a question using connectors and calculators. It reads
the corpus — with `yidam query`, `neighbors` and `pack`, not with `grep`; see
[Reading the corpus](guidelines/reading-the-corpus.md) — queries external sources, and
produces findings. Output: new corpus nodes, new catalog edges, updated open-question nodes.
The investigation → distill → commit cycle is the standard pattern. It is the one type
with no verb of its own: each output commits under its own verb, and `phase:` names it.

**Extraction** — Structured data is pulled from a primary source and committed as corpus
nodes. Output: validated authored or generated nodes linked to catalog entries. Extraction
phases are often automated; the commit is operational but the node is permanent.

**Synthesis** — Existing nodes are linked or merged across inquiry threads. Output: new
edge-bearing nodes, synthesis notes, resolved tensions. A synthesis phase is a first-class
knowledge contribution — it can be the primary output of a branch.

**Assessment** — Competing hypotheses are evaluated against evidence. Output: hypothesis
nodes updated with evidence cells, open questions narrowed or closed. Assessment phases
often follow a period of investigation and extraction.

## Where a phase starts

Every phase type above opens by reading, and reading the corpus is a step with commands rather
than a disposition. `yidam due` says what is owed; `yidam query` finds the gap and, when it
matches nothing, says *which kind* of nothing — a class nobody has written into, a class with
instances that lack the value, a relationship nothing authors. That is what an investigation
is looking for, and a `grep` returning zero lines reports none of it.

[Reading the corpus](guidelines/reading-the-corpus.md) is the surface. The input state a phase
declares is what those commands answered.

## The commands

The discipline below is what a phase *is*; `yidam phase` is what holds it. Three acts, and a
phase run by hand is still a phase — `git switch -c phase/<name>` remains this document's flow
and nothing here refuses it.

```
yidam phase start outcome-axis --type Investigation
git switch phase/outcome-axis
yidam phase run
yidam phase settle
```

`start` opens the branch and commits the **input state** the anatomy table above names: the
baseline and its commit, the digests of the manifest and the config, and the kuten revision the
declared type was checked against, each as that commit holds it. It lands at
`.yidam/phases/<name>.yml`, on the phase's own branch, so somebody else's phase is just as
legible from a fresh clone.

`run` invokes the manifest's runnable steps, recording the plan before the first step and each
step as it completes. A step already recorded is not re-invoked, so a run killed partway
completes rather than restarts — and until every step is recorded, `yidam phases` reads the
phase as **interrupted** rather than active. That is the state nothing could say before: a
phase whose run died and a phase opened this morning were the same row.

`settle` refreshes the REGEN blocks and stages them, checks the phase produced outputs
beyond its own record and drafts the merge subject. A block still stale after that, or one no
generator writes, is not ready: closing over it is a merge that fails its first build. It merges
only under `--merge` (see the next section).

A phase without a record is listed as it always was, with its state read from the ref
and the table saying how many rows are an inference.

## Phase discipline

- **One phase, one branch — `phase/<name>`.** Open a branch when a phase begins; settle its
  outputs onto the baseline when they are ready. The branch name is the phase name in
  kebab-case: `phase/outcome-axis`, `phase/the-local-half`. The baseline is `main` in a
  single-elector repository, or the elector's `ma/<name>` position in a collective one (see
  [GRAPH.md](GRAPH.md)). Branches carry in-progress phases; the baseline carries settled
  knowledge.

- **Settle with a merge commit, then delete the branch.** Merging is the synthesis event —
  keep it (`--no-ff`) so the phase is visible in the log as a unit rather than dissolving
  into a run of individual commits. Then delete the branch. A merged branch left behind is
  not a record of anything: the commits and the merge are the record, and the ref is
  indistinguishable from a phase still in progress.

  Write the merge subject rather than letting git write it. `Merge branch 'phase/x'` names
  the ref that was read and says nothing about what joining it meant — which is the one
  thing a synthesis event exists to record. Give it the `phase:` verb and the summary:

  ```
  git switch main
  git merge --no-ff -m "phase: <name> — <what it produced>" phase/<name>
  git branch -d phase/<name>
  ```

  An authored merge subject is checked against the vocabulary like any other commit; a
  git-generated one is exempt. See [GRAPH.md](GRAPH.md), "Commit vocabulary".

  `yidam phase settle` drafts that subject and prints those three lines — four, when it
  refreshed a REGEN block: the `regen:` commit goes first, on the phase branch, because a
  `--no-ff` merge refuses a dirty index. A person decides a phase is finished, then runs
  them or has `--merge` write one merge, blocks included, under the `yidam phase` author.
  So the merge introduces nothing, as [Article V](CONSTITUTION.md) asks, it takes a ready
  `phase/*` ref only, onto a baseline the phase descends from, from a checkout that is the commit.

  **If you settle through a pull request, check which merge button your repository uses.**
  *Rebase and merge* and *Squash and merge* both write a single-parent commit onto the baseline
  and leave the branch tip where it was, so the phase's ref never becomes an ancestor of the
  baseline. `yidam status` reads such a phase as *settled by a rewriting merge* rather than as
  active — a count that once climbed to 22 finished phases reported as in flight, and could not
  fall from inside the repository. It is detected rather than accepted, and it is still not the
  merge this section asks for: the synthesis event is gone from the log either way. Set the
  repository's default to *Create a merge commit*.

- **Commit legibly within the phase.** Each commit in a phase should be a legible step.
  The final commit should name the phase and summarize what it produced — this is the event
  that future readers will use to understand why the corpus changed. Use the `phase:` verb
  for that commit; see the commit vocabulary in [GRAPH.md](GRAPH.md).

- **Bound phases.** A phase that never produces commits is an open inquiry thread, not a
  settled phase. If a phase stalls, mark it: open a question node naming what is blocking it
  and return to the baseline. Do not let branches accumulate without outputs.

- **Do not mix phase types in one commit.** An extraction commit and a synthesis commit
  have different semantics and different validation requirements. Keeping them separate
  preserves the graph's epistemic structure.

## Phases and the domain computer

The domain computer (crates/, packages/) provides the capabilities phases run on:

- **Connectors** are called during investigation and extraction phases to retrieve external
  data. They are side-effecting and may fail; their outputs are cached and committed as
  catalog entries or generated corpus nodes.

- **Calculators** are called during investigation and assessment phases to transform domain
  models. They are pure and deterministic; their outputs are committed as findings or
  updated nodes.

The agent orchestrates both. It does not implement retrieval or calculation — it directs
which connectors and calculators to invoke, and synthesizes their outputs into corpus nodes.

## Phases and sangha

*Applies only to repositories bootstrapped as `governance: collective`.*

Each elector's `ma/<name>` branch is their baseline; phases branch from it and settle back
onto it exactly as they do onto `main` in a single-elector repo. When positions are ready to
be resolved into collective understanding, the sangha reads the phase outputs across `ma/*`
branches and synthesizes them into a `rigpa/<evolution>`. A rigpa branch is the settled state
produced by resolving a set of completed phases.

In a single-elector repository there is no sangha and no `ma/*`: phases branch from `main`
and settle back onto it. The phase discipline above is identical in both modes — only the
name of the baseline changes.
