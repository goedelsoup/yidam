# The git branch model

In the default single-elector model, `main` holds settled work. A **phase** is one
investigation, extraction, synthesis or assessment on its own branch.
[Two agents, one graph](two-agents.md) shows how separate worktrees let two writers edit one node safely.

## One phase on main

![A phase branches from main, records its input, revises a node and returns to main through a merge commit.](../yidam/web/docs/public/diagrams/phase.png)

[Enlarge the phase history](../yidam/web/docs/public/diagrams/phase.svg)

Read the numbered commits from left to right. The upper line connects the states of
`main`. The lower line shows the work behind the merge.

### 1. The baseline

Try this in a fresh copy of the [streamflow example](../examples/streamflow/README.md).
The first commit gives you a baseline. In this example, you want to know how someone
calculated a base-flow index.

```sh
git init -q -b main streamflow-phase && cd streamflow-phase
yidam init --example streamflow
```

### 2. The input record

```sh
yidam phase start base-flow-method --type Investigation
git switch phase/base-flow-method
git log --oneline -2
```

`start` creates the branch and records the starting state in
`.yidam/phases/base-flow-method.yml`. It leaves your checkout on `main`, so switch
before editing. The `scaffold:` commit records where you started.

### 3. The revision

Open [base-flow-separation.yml](../examples/streamflow/.yidam/corpus/concept/base-flow-separation.yml)
in your copy. Its description explains why two filters can give different results
for the same record. Add this question at the end of `description: |`, just above
`properties:`. Keep the two leading spaces.

```yaml
  Which filter and parameters produced the reported index? [open]
```

The `[open]` tag keeps the missing information visible. Review the diff and commit
the revision if both checks pass.

```sh
git diff
yidam graph-check && yidam lint
git commit -m 'revise: ask which filter produced the base-flow index' -- .yidam/corpus/concept/base-flow-separation.yml
yidam phase settle
```

### 4. The merge

`settle` drafts a merge. Check its summary before you proceed. In this example,
the two commits on the phase branch are the input record and your revision.
The merge subject should tell the next reader what the investigation produced.

```sh
git switch main
git merge --no-ff -m 'phase: base-flow-method — ask for the missing filter and parameters' phase/base-flow-method
git branch -d phase/base-flow-method
git log --graph --oneline -4
```

Compare the graph with the diagram. Git prints the newest commit first, so start
at the bottom. The two lines meet at the `phase:` commit. Deleting the merged
branch removes its name. Both commits remain reachable from `main`.

To see how a query reads an earlier revision, [compare the Git objects behind two answers](inside-a-query.md#the-graph-inside-a-commit).

For work that runs a manifest of steps, see the
[phase commands](cli-reference.md#a-phase-carries-what-it-began-from-and-says-so-after-an-interruption).
The [phase guidelines](../yidam/prelude/PHASES.md) explain how to handle a stalled inquiry.

For an agent draft, [compare the proposal branch with the reviewed commit](inside-a-proposal.md#the-reviewed-commit--r).

## Collective governance

In collective mode, each elector starts and settles phases on their own `ma/`
branch. [Resolution](sangha-resolution-flow.md) brings those positions together.

### `ma/<elector>` — individual positions

Each elector (human or agent) maintains one branch as their working position. Commits here
are free — no consensus required. Positions are expected to diverge.

### `rigpa/<evolution>` — settled evolutions

When the sangha synthesizes individual positions into shared understanding, a new
`rigpa/<evolution>` branch is created. Named for what it represents. This is a stable
checkpoint; elector branches diverge again from here.

**The semantic distinction is ontological, not procedural.** `ma/` is a voice moving
toward recognition. `rigpa/` is recognition.

## Phase types

| Phase type | What happens | Outputs |
|------------|-------------|---------|
| Investigation | Agent explores a question using connectors and calculators | New corpus nodes, catalog edges, open questions |
| Extraction | Structured data pulled from a primary source | Generated nodes linked to catalog entries |
| Synthesis | Existing nodes linked or merged across threads | New edge-bearing nodes, resolved tensions |
| Assessment | Competing hypotheses evaluated against evidence | Hypothesis nodes updated, questions narrowed |
