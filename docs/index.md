# Knowledge graphs in Git

People and agents build a graph together. Files are nodes, links are edges and Git records every change.
The yidam CLI checks the links before you commit.

- [**Try the quickstart** Install the CLI and repair a broken link in a sample graph.](quickstart.md)
- [**Explore in your browser** Follow the links in a river flow study without installing anything.](https://goedelsoup.github.io/yidam/main/corpora/streamflow/)
- [**Guides** Build a graph by hand or follow an agent’s work.](guides.md)
- [**Reference** Find a command, setting or error message.](reference.md)

## The gate, once

[See the three incoming links in a diagram](visual-guide.md#the-neighborhood-of-low-flow).

This runs against [`examples/streamflow/`](../examples/streamflow/), a worked corpus of eight
instances on streamflow below dams. First, rename a node the obvious way:

<!-- transcript-setup -->
```sh
mv .yidam/corpus/concept/low-flow.yml .yidam/corpus/concept/low-flow-statistics.yml
```

```console
$ yidam graph-check
Checked 8 instances across 3 classes — 5 clean, 3 with issues:

  .yidam/corpus/concept/hydropeaking.yml
    - broken link: ./low-flow.yml
  .yidam/corpus/concept/instream-flow-right.yml
    - broken link: ./low-flow.yml
  .yidam/corpus/gage/canyon-outlet.yml
    - broken link: ../concept/low-flow.yml
Error: 3 instance(s) have issues
```

The gate refuses it. Three other files had edges into that node, and none of them was touched.

Put the file back and rename it with the command that rewrites edges:

<!-- transcript-setup -->
```sh
mv .yidam/corpus/concept/low-flow-statistics.yml .yidam/corpus/concept/low-flow.yml
```

```console
$ yidam rename concept/low-flow concept/low-flow-statistics
Renamed concept/low-flow.yml → concept/low-flow-statistics.yml
3 inbound link(s), 2 question citation(s) and 2 expected answer(s) rewritten across 5 file(s)
  .yidam/corpus/concept/hydropeaking.yml:20  ./low-flow.yml → ../concept/low-flow-statistics.yml
  .yidam/corpus/concept/instream-flow-right.yml:21  ./low-flow.yml → ../concept/low-flow-statistics.yml
  .yidam/corpus/gage/canyon-outlet.yml:26  ../concept/low-flow.yml → ../concept/low-flow-statistics.yml
  .yidam/bench/questions.yml:88  concept/low-flow → concept/low-flow-statistics
  .yidam/bench/questions.yml:141  concept/low-flow → concept/low-flow-statistics
  .yidam/bench/goals.yml:83  concept/low-flow.yml → concept/low-flow-statistics.yml
  .yidam/bench/goals.yml:113  concept/low-flow.yml → concept/low-flow-statistics.yml

The moved node records where it came from, so its ages carry:
  .yidam/corpus/concept/low-flow-statistics.yml:23  moved-from: ../concept/low-flow.yml

stage: git add -A .yidam/bench/goals.yml .yidam/bench/questions.yml .yidam/corpus/concept/hydropeaking.yml .yidam/corpus/concept/instream-flow-right.yml .yidam/corpus/concept/low-flow-statistics.yml .yidam/corpus/concept/low-flow.yml .yidam/corpus/gage/canyon-outlet.yml
commit: migrate: concept/low-flow.yml → concept/low-flow-statistics.yml (3 inbound link(s), 2 question citation(s) and 2 expected answer(s) rewritten)

$ yidam graph-check
Checked 8 instances across 3 classes — all clean.
```

The same edit now passes. That loop is what yidam is for: an edge is a commitment the gate
holds you to.

## Where to go next

**With an agent.** The [quickstart](quickstart.md) installs the CLI and walks this loop in a
copy you own. Its last step bootstraps a corpus of your own in an agent dialogue.

**By hand.** [Your first corpus, by hand](first-corpus-by-hand.md) builds one in an editor. It
takes six files and no agent session.

**Reading only.** [What yidam is](what-yidam-is.md) sets out the model: files as nodes, links
as edges, commits as knowledge events.
