# When evidence changes

[Two agents agreed](when-agents-disagree.md) to keep the Canyon Outlet records
from before and after a regulation change separate. Then the station register
issued a correction. **The earlier rows belonged to another station.**

Should the next agent pool the rows after all? Neither treatment makes sense
for this station alone. The correction removes the premise that Canyon Outlet
has two periods to compare.

## Run the history

From the template root, run the [evidence lab](../scripts/evidence-lab.py)
with Python 3, Git and the [yidam CLI](installation.md) on your path.

```sh
python3 scripts/evidence-lab.py
```

The lab copies [streamflow](../examples/streamflow/README.md) into a new
temporary Git repository. It adds a fictional register, replays the review
and leaves six local tags to explore. No model or network access is needed.
Use the `cd` command printed at the end for the rest of this guide.

The script plays both the publisher and reviewer. **The corrections are
scripted decisions.** Yidam reports changed sources, traverses links and
checks the result. An agent or maintainer still has to read the evidence.

<details>
<summary>Which commands work on my CLI?</summary>

The lab ran on 0.27.0 and 0.36.0. The examples below use 0.36.0.
On 0.27.0, use `yidam catalog-audit --format json` for the audit and
`yidam neighbors gage/canyon-outlet --depth 2` for the unfiltered walk.
Read the Low flow file with `git show reviewed:.yidam/corpus/concept/low-flow.yml`
in place of `yidam claims`. The older lint run did not flag the evaluation question.
The script selects the available audit and traversal commands automatically.

</details>

## 1. Notice which source changed

![The catalog clock becomes due when the register changes. Updating the pin makes superseded due. Both clocks clear before Low flow is fixed.](../yidam/web/docs/public/diagrams/evidence-clocks.png)

[Enlarge the clock comparison](../yidam/web/docs/public/diagrams/evidence-clocks.svg)

<!-- replay: evidence -->

Compare the first edition with the correction and then inspect the catalog pin.

```sh
git diff settled source-changed -- register.txt
git diff source-changed repinned -- .yidam/catalog/station-register.md
```

A pin is the `commit` beside a `file` location. The catalog records which
version the reviewer read. Two separate commits make the handoff visible.

| Checkpoint | What `yidam due` observed during the run | What the reader does |
| --- | --- | --- |
| `settled` | The pinned file matches the checkout. | Recover the reasoning behind the original claim. |
| `source-changed` | `catalog` names the changed file. The pin still points to the first edition. | Compare the bytes and confirm the correction concerns this station. |
| `repinned` | `superseded` names `gage/canyon-outlet.yml`. | Reread the citing node against the corrected edition. |
| `gage-revised` | Both clocks read `ok`. | Check what else relied on the old coverage. |
| `reviewed` | Both clocks still read `ok`. | Verify the revised claim and its new citation. |

The lab sets `[due] superseded_after = 0` so review is due immediately.
A repository without this interval reports the clock as undeclared.
The [version check](../yidam/cli/src/cmd/catalog/superseded.rs) also recognizes
a new artifact digest from the same origin and resource. A first download
of a different resource is a separate case.

**Try the intermediate state.** In the lab, `yidam due` reads the current
checkout. To reproduce a past report, use a separate detached worktree.

```sh
snapshot=$(mktemp -d)
git worktree add --detach "$snapshot" repinned
(cd "$snapshot" && yidam due --format json && yidam catalog audit --format json)
git worktree remove "$snapshot"
```

Find `superseded` in `clocks` and `station-register.md` in `sources`.
The clock's `subjects` and the audit's `cited_by` both point to Canyon Outlet.
Only the gage cited this register at that time.

## 2. Find the claims that depend on the correction

![The gage cites the register. Incoming links reach Tailwater and Lower canyon. Outgoing links reach Hydropeaking and Low flow. Only Low flow needs new advice.](../yidam/web/docs/public/diagrams/evidence-impact.png)

[Enlarge the affected neighborhood](../yidam/web/docs/public/diagrams/evidence-impact.svg)

Start with the catalog audit. Then walk the corpus from the gage.
The [neighbors command](cli-reference.md#the-corpus-and-its-history) stays
within the corpus. It cannot start at a catalog file.

```sh
yidam neighbors gage/canyon-outlet --in --rel measured-by --rel downstream-of --depth 2
yidam neighbors gage/canyon-outlet --out --rel sources-from --depth 1
```

The diagram follows the stored arrow directions. The first command walks
against the arrows. The second follows them. These four neighbors are
candidates to inspect. Their relationships alone cannot say which sentences
depend on the disputed dates.

| Read again | Decision | Reason |
| --- | --- | --- |
| Canyon Outlet | Revise | The station began after the change. Remove the claim that it spans both periods. |
| Tailwater and Lower canyon | Keep | The correction changes the dates of coverage. It says nothing about where the reaches lie. |
| Hydropeaking | Keep | The explanation of short-term variation uses no before-and-after comparison. |
| Low flow | Withdraw one instruction | Its guidance for this station assumes observations on both sides of the change. Keep the general definition of 7Q10. |

For MCP, call `neighbors` with `{"id":"gage/canyon-outlet","depth":2}`.
It explores both directions. Use `get_node` to inspect the returned nodes.
The CLI direction and relationship filters narrow the two walks above.
Also check prose and evaluation files for assumptions that have no explicit link.

<details>
<summary>Why can a stale conclusion survive two green clocks?</summary>

The [superseded clock](../yidam/cli/src/cmd/due.rs) counts direct citations
and takes a later commit to the node as evidence of review. A `fix:` does not
count. A wording edit committed as `revise:` still clears it. At `gage-revised` the gage has changed, but Low flow
still tells the reader to compare two periods. No automatic cascade rewrites it.

A corpus can ask for the next link by naming relationships in
[`[due] rests_on`](configuration.md#due-rests_on). This lab names none. Low flow would
not be listed either way, because the gage links to it and not the reverse.

```sh
git show gage-revised:.yidam/corpus/gage/canyon-outlet.yml
git show gage-revised:.yidam/corpus/concept/low-flow.yml
```

</details>

## 3. Withdraw the smallest unsupported claim

![The Low flow ID persists. Its two-period instruction becomes a limit on comparison and it gains a direct citation to the corrected register.](../yidam/web/docs/public/diagrams/evidence-history.png)

[Enlarge the before and after](../yidam/web/docs/public/diagrams/evidence-history.svg)

```sh
git diff settled gage-revised -- .yidam/corpus/gage/canyon-outlet.yml
git diff gage-revised claim-revised -- .yidam/corpus/concept/low-flow.yml
```

The `revise:` commit corrects the gage. The register directly supports the
attribution of the earlier rows, marked `[verified]` in this fictional example.
The `withdraw:` commit replaces the station-specific instruction in Low flow.

> Canyon Outlet alone cannot support a before-and-after 7Q10 comparison. [inference]

The new conclusion follows from the coverage information. The source supplies
no discharge observations and establishes no numeric value. The question of
which other record could support a comparison remains open.
[Follow one attribution through four revisions](anatomy-of-a-tag.md#the-life-of-a-tag) to see when its standing changes.

The same commit adds a `sourced-from` link from Low flow to the register.
Check the new graph.

```sh
yidam catalog audit --format json
yidam claims --node concept/low-flow --format json
```

Now `cited_by` contains **two paths**. Low flow's statement has standing
`inference` and its `sources` include the register. A future edition can
bring both nodes directly to the reviewer's attention.

## 4. Check the questions agents will be asked

A stale premise can survive outside the graph. At `claim-revised`, the lab
runs lint before updating the [evaluation questions](../examples/streamflow/.yidam/bench/questions.yml).
On 0.36.0 it finds one warning. Try to spot the second problem before opening the answer.

```sh
git show claim-revised:.yidam/bench/questions.yml
```

<details>
<summary>Which question did lint miss?</summary>

**The year question.** It asks for the year of the change that the Canyon
Outlet record “spans”. The date is still unknown, but the question itself
now asserts a false premise. The revised question asks when regulation
changed upstream, without assuming that the gage recorded it.

**The pooling question** triggered `question-unsupported`. It expected
an inference from the gage. The corrected gage's tagged sentences were
verified, even though its node property still said `inference`.
The new question asks whether the station alone supports a comparison.
It cites both the gage and the inference in Low flow.

</details>

```sh
git diff claim-revised reviewed -- .yidam/bench/questions.yml
yidam graph-check
yidam lint
```

In the replay, all eight instances passed. The warning cleared and an
unrelated informational finding about `three-classes.yml` remained.
The original question set stays available at `settled`.

## 5. Ask the same question at three commits

```sh
for ref in settled gage-revised reviewed
do
  echo "$ref"
  yidam query 'gage -sources-from-> concept' --select description --at "$ref" --format json
done
git log --graph --oneline --decorate --all
```

Read the Low flow description in each result. At `settled` and `gage-revised`
the old instruction survives. Only `reviewed` among these three includes the
new limit. Projecting labels alone would hide the change. The node IDs and
the number of concepts stayed the same.

The [historical query](inside-a-query.md) reads Git objects without switching
branches. The phase merge keeps the source update, new pin, corrected node,
withdrawal and revised questions as separate events. Use `git show settled:register.txt`
to recover the exact evidence available to the original reviewer.

For a live index, [regenerate the text and vectors and reconnect MCP](agent-walkthrough.md#4-the-next-agent-repeats-the-reads).
If call recording was enabled, `yidam record --node concept/low-flow` can also
identify recorded calls that reached the old node. It cannot tell you which
people relied on the answer.

## 6. Revisit a collective settlement

The lab uses a single maintainer. In a collective repository, keep the
[earlier resolution](when-agents-disagree.md) on `rigpa/pooling` and preserve
the participating `ma/*` histories.

1. An elector commits the corrected evidence and revised position on their
   own branch. They record the withdrawn premise in their commitments file.
2. Transport the revised arguments unchanged. Let the other electors check
   the attribution and respond through the [resolution rounds](sangha-resolution-flow.md).
3. A later `resolve:` event can retire the comparison for Canyon Outlet and
   name any remaining tension. Record the new participating tips and link
   the earlier settlement. Each participating seat merges the new evolution
   with `adopt:`.

The first resolution also asked whether to split or exclude the transition
year. The correction changes that question's relevance to Canyon Outlet.
It supplies no general rule for other stations.

The [annotation protocol](../sadhana/sangha/PROTOCOL.md#annotating-an-open-item-after-the-fact)
allows a dated note under the original `What remains open` item. For example,
a hypothetical later proposal could be recorded this way.

> **Moved 2027-01-08.** The Operations seat proposed revisiting this question
> in `positions/operations-coverage.md` after the station register changed.

Leave the original text intact. The annotation points to new work. Only a
later resolution can close the item.

What happens if the correction belongs to another maintainer? [Follow the citation across repositories](across-repositories.md).
