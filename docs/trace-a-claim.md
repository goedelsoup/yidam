# Trace a claim

A memo says **“Flag the earlier rows for review.”** Who recorded those rows?
Who disputed them? Which editions did the memo's author read?

This lab adds a third repository, `briefing`, to the
[registry and analysis example](across-repositories.md). Follow the memo
backwards to two competing records. Then follow a correction forwards to see
where the original advice breaks.

![Briefing cites analysis. Analysis disputes the registry using its own installation log. The registry cites its original station log.](../yidam/web/docs/public/diagrams/trace-sources.png)

[Enlarge the evidence trace](../yidam/web/docs/public/diagrams/trace-sources.svg)

## Run the three-repository lab

From the template root, run the [citation lab](../scripts/citation-lab.py)
with Python 3, Git and the [yidam CLI](installation.md) on your path.

```sh
python3 scripts/citation-lab.py --chain
```

Change into the **`briefing` directory** on the last line. The lab leaves
the corrected memo on `main`. The local tags `flagged` and `excluded` preserve
the original and revised readings. All three repositories are disposable.
The records are fictional, and the lab scripts the editorial decisions.

```sh
cat ../flagged-trace.json
cat ../excluded-trace.json
```

Each file contains the memo and three ordered steps. Each step gives the
repository, commit, node and local log at that commit. The script follows
one citation per node in this fixture. In a real investigation, follow every
supporting citation and record which sources contradict the conclusion.

## 1. Read the original evidence at the original commits

The memo quotes two passages in one local node. Start at the version that
made the recommendation.

```sh
node=.yidam/corpus/gage/canyon-outlet.yml
lock=.yidam/tonpa/tonpa.lock
log=.yidam/catalog/log.md
git show flagged:.yidam/briefs/coverage.yml
git show "flagged:$node"
git show "flagged:$lock"
```

The request names the station. The advice to flag earlier rows is an
inference. The node's `cites` block quotes the analysis repository.

> Our installation log puts the earlier rows in doubt.

Compare the citation's `commit`
with the `analysis` package's `rev` in the lock from **that same revision**.

### Cross into analysis

Each lab lock contains one pinned sibling. The commands below read that
single `rev`. With multiple packages, select the entry matching `package`
before taking its revision.

```sh
analysis_rev=$(git show "flagged:$lock" | awk -F'"' '/^rev = / {print $2}')
git -C ../analysis show "$analysis_rev:$node"
git -C ../analysis show "$analysis_rev:$log"
git -C ../analysis show "$analysis_rev:$lock"
```

Here the trail forks. The installation log says the station opened after
the regulation change. The external citation quotes a registry that says
it covered both periods. **The quote records what the analyst challenged.**
Counting it as a second supporting source would reverse the argument.

### Cross into the registry

```sh
registry_rev=$(git -C ../analysis show "$analysis_rev:$lock" | awk -F'"' '/^rev = / {print $2}')
git -C ../registry show "$registry_rev:$node"
git -C ../registry show "$registry_rev:$log"
```

The first register really did assign both periods to Canyon Outlet. Reading
today's register instead would make the original analyst's objection look
unfounded. The two contemporaneous logs explain why review was appropriate.

**What can an MCP agent see?** From `briefing`, `retrieve` finds the local
node and `analysis::gage/canyon-outlet`. The registry is a dependency of
analysis. Installing analysis alone gives briefing no registry search result.

Use `get_node` to inspect the direct dependency. To continue, access the
analysis repository at the cited revision and read its own lock. A live
server on today's analysis checkout may hold a different snapshot.
[`check_citation`](across-repositories.md) tests the installed dependency
one hop at a time. If the historical objects or original logs are unavailable,
record where the trace stops and which claims remain unverified.

## 2. Decide how far the claim can travel

![A verified request can be public. Adding inferred advice limits the memo to attributed use. Adding an open question limits it to internal use.](../yidam/web/docs/public/diagrams/trace-standing.png)

[Enlarge the audience comparison](../yidam/web/docs/public/diagrams/trace-standing.svg)

<!-- replay: audience -->

Yidam uses ordered evidence tags. [Compare the three standings](anatomy-of-a-tag.md#the-three-evidence-standings). There is no percentage to multiply at
each hop. Two judgments matter.

- **Across repositories**, a citation's `tag` records the producer's
  standing. The receiving repository evaluates its own assertion. The
  registry verified what its first register said. Analysis had independent
  evidence to doubt the attribution.
- **Within a memo**, [`derive check`](cli-reference.md#derive) computes the
  weakest standing among the local spans it can locate. It does not
  recursively authenticate the upstream sources. A reviewer must check
  that each local statement respects the limits of its support.

The lab configures `[derive] paths` to read `.yidam/briefs/*.yml`.
These trials change the cited spans and the requested audience. Only the
first row removes the recommendation from the memo.

| Memo content | Requested reach | Computed tier | Result |
| --- | --- | --- | --- |
| Station request alone | `public` | `verified` | Pass |
| Request and review advice | `public` | `inference` | `derive-beyond-reach` |
| Same two spans | `attributed` | `inference` | Pass |
| Add the unresolved station identity | `attributed` | `open` | `derive-beyond-reach` |
| Same three spans | `internal` | `open` | Pass |

```sh
cat ../request-only.json ../public-trial.json
cat ../open-trial.json ../internal-trial.json
```

The original memo can circulate with attribution. The verified request
alone cannot justify public advice. An open question elsewhere in the
node affects this calculation only when the memo cites it. A reviewer
must still retain any uncertainty material to the recommendation.

## 3. Follow the change downstream

The registry corrects the attribution. Earlier rows belong to another
station. Analysis compares that correction with its installation log and
replaces “in doubt” with “Exclude earlier rows from this station.”

![The original briefing passes both checks. Updating analysis breaks the external citation. Fixing the local advice breaks the old memo. Both pass after the memo is revised.](../yidam/web/docs/public/diagrams/trace-cascade.png)

[Enlarge the failure sequence](../yidam/web/docs/public/diagrams/trace-cascade.svg)

Each repository chooses when to advance its own pin. In this replay, analysis
has already committed its correction when briefing reconstructs the older
reading. The checks below run against real installations of both versions.

| What changed in briefing | What the agent sees | Review action |
| --- | --- | --- |
| Nothing yet | Both checks pass against the old pin. | Compare the pinned history with the available upstream changes. |
| `tonpa update analysis` installs the correction | Lint reports `external-citation-span-drift`. The memo still passes because its local wording survives. | Reread the correction and the independent log. |
| The local node revises the advice and its citation | Lint passes. The memo fails with `derive-span-drift`. | Find and revise the argument that quoted the retired wording. |
| The memo cites the new local advice | Both checks pass at attributed reach. | Review the new conclusion before merging. |

<details>
<summary>Why does the broken memo report a verified tier?</summary>

```sh
cat ../stale-memo.json
```

The request is still `verified`. The missing advice has `standing: null`.
The [derivation checker](../yidam/cli/src/derive.rs) computes the tier from
the spans it located, leaving one verified sentence. It separately reports
an error for the missing advice. The command exits unsuccessfully.

**Check the exit status and findings before using the tier.** The disappearance
of a weak premise cannot strengthen a recommendation.

</details>

## 4. Compare the two conclusions

<!-- replay: trace -->

```sh
git diff flagged excluded -- .yidam/briefs/coverage.yml "$node" "$lock"
yidam tonpa verify
yidam lint
yidam derive check --format json
```

The revised memo says **“Exclude the earlier rows from the Canyon Outlet
comparison.”** It remains an inference. The evidence resolves whether the
rows belong here. Which other station owns them remains open.

Repeat the historical commands with `excluded` in place of `flagged`,
recomputing both revisions. Compare the hashes with `../excluded-trace.json`.
This time the analysis cites the corrected register. Both original commits
remain readable.

### What if the middle repository keeps the same words?

An upstream correction can undermine a reason while leaving the quoted
sentence intact. Inspect the intermediate node's sources, qualifications
and pin changes even if its conclusion survived. A moved pin can warn while
the span still matches. A dependency that has yet to update may show no
finding at all.

For a wider review, use the [affected-node walkthrough](new-evidence.md)
inside each repository. Track each visit by repository, commit and node.
Follow separate branches of evidence back to their sources. If two paths
end at the same log, count that observation once. Keep the memo internal
while a necessary premise remains open.
