# Knowledge graphs in Git

People and agents record claims, sources and relationships in files. Git keeps the history.
Run `yidam graph-check` before committing to find broken links.

- [**Try the quickstart** Repair three broken links in a sample graph with Git and the CLI.](quickstart.md)
- [**Explore in your browser** Follow the links in a river flow study without installing anything.](https://goedelsoup.github.io/yidam/main/corpora/streamflow/)
- [**Guides** Build a graph by hand or follow an agent’s work.](guides.md)
- [**Reference** Find a command, setting or error message.](reference.md)

## See what happens when you rename a file

In the [streamflow study](../examples/streamflow/), [three files link to Low flow](visual-guide.md#the-neighborhood-of-low-flow).
Moving the file with `mv` leaves those links pointing to its old name.

<details>
<summary>See the three errors from <code>yidam graph-check</code></summary>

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

</details>

If you used `mv`, restore the original filename first.
Use `yidam rename concept/low-flow concept/low-flow-statistics` to move the file and update its references together.
The command also updates two question citations and two expected answers. All eight nodes pass the next check.

<details>
<summary>See the repair and the successful check</summary>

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

</details>

[Try the rename in your own copy](quickstart.md). You can complete the exercise without an agent.

## Choose your next step

- [Build a graph by hand](first-corpus-by-hand.md) with six files and an editor.
- [Design a graph with an agent](quickstart.md#design-a-graph-with-an-agent) to choose classes and relationships together.
- [Connect an agent](connect-an-agent.md) to a graph you already have.
- [Read about the model](what-yidam-is.md) to see how files, links and commits form a knowledge graph.
