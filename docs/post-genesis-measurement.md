# Post-genesis measurement

How does a corpus change after its first commit?
The harness scores the genesis commit against the [bootstrap rubric](quality-rubric.md).
The `yidam lint` command checks the current corpus. To see a trend, you need measurements from several points in its history.

This study began with a manual review of three derived repositories on 2026-08-22.
Two are private, so the study identifies all three by letter.
The first sections describe the tools and findings at the time of the review.

Today, `yidam replay` reconstructs changes in one corpus.
Use [`yidam cohort`](#the-reading-is-a-command-now) to compare how several repositories follow the same guidance.

## The repositories read

The review reconstructed each historical state in a scratch directory with `git archive <sha> | tar -x`.
This left the working trees untouched. Each repository’s own `.yidam/bin/yidam` supplied the figures where available.

| | A | B | C |
|---|---|---|---|
| Commits | 695 | 201 | 363 |
| Instance nodes | 99 | 96 | — |
| Open questions | 72 | 86 | — |
| Claims `v`/`i`/`o` | 456 / 105 / 227 | 109 / 288 / 171 | — |
| Vector index | not initialized | not initialized | — |
| `graph-check` | clean | clean | never run |
| `lint` findings | 113 (1 error, baselined) | 35 (all INFO) | never run |

C reached 363 commits without a local `.yidam/bin/yidam`. The review could examine its commit log but could not run its gates.
The change `improvement(template): install yidam per repository, not per machine` introduced a local installation without enforcing it.

## Reachability is a per-class property, not a corpus rate

Sampling the `orphan-in` check — nodes nothing points at — across each repository's history.
These are the figures as first measured, with every uncited node counted:

| Instance nodes | ~31 | ~45 | ~67 | ~96 |
|---|---|---|---|---|
| **B** | 22% | 26% | 31% | 36% |

| Instance nodes | ~47 | ~88 | ~90 | ~99 |
|---|---|---|---|---|
| **A** | 0% | 0% | 0% | 0% |

B’s rate rose at every sample. A’s stayed at zero.
Those figures alone tell us little about how carefully the authors linked their nodes.

**Use the corrected figures for B.** The original count included nodes designed to have only outgoing edges.
After accounting for those classes, `yidam replay` showed a rise from 7% to 18%.
The upward trend remained, but the rates were roughly half the original estimates.

In B, **every** `person` node is orphaned, and **every** `boundary-case` node. They are not
neglected; they are richly out-linked. A person node carries edges reading `played on`,
`played in`, `carried`, `advanced` — four outbound relationships and no inbound one. In B's
ontology edges flow outward from people: a person carries a technique into a band into a
scene. `person` is a **source class**, and having no in-edges is what it is *for*.

A has no source classes. In A’s citation network, the class corresponding to B’s `person` receives many incoming edges.
The two ontologies explain much of the difference in rates.

### The ontology already said so

The original check overlooked a distinction the classes already declared.
For example, `person.ont.yml` declares `played in` with `direction: out`.
The corresponding entry in `band.ont.yml` declares `direction: in`.

A **source class** declares at least one edge and no incoming edges.
The check can read this directly from the ontology.

Derived that way, the prediction is exact in both repositories:

| | Classes deriving as source classes | Classes 100% orphaned in practice |
|---|---|---|
| **A** | none | none |
| **B** | `boundary-case`, `person` | `boundary-case`, `person` |

Exempting source classes reduced B’s findings from 35 to 18.
Each remaining finding identified an uncited node in a class where other instances had citations.

A missing `edges:` list leaves the direction of links unknown.
Treating those classes as sources could exempt every instance in a corpus with an incomplete ontology.

### What survives decomposition

The rise is real. Decomposed by class, it has a single cause:

| B, at commit ordinal | 50 | 125 | 200 |
|---|---|---|---|
| `recording` | 1 | 1 | **13** |
| `person` | 3 | 5 | 12 |
| `boundary-case` | 3 | 4 | 5 |
| other | 1 | 4 | 5 |

Twelve uncited `recording` nodes arrived over roughly 75 commits.
The log shows the pattern the [graph model](../yidam/prelude/GRAPH.md) describes for a breadth sweep.
The `scope:` commits expanded the search and reported what it found.
The `establish:` commits recorded evidence from the sources.

The corpus accumulated evidence faster than its authors could use it.
Definitions and boundary cases cited the canonical recordings.

**The measurable quantity is residence time, not level.** A node uncited for five commits is a
sweep in progress and entirely healthy. A node uncited for two hundred is over-collection. A
flat percentage cannot distinguish them, because it sums three unrelated situations: source
classes (structural), evaluation inputs (deliberate), and uncited breadth (the only signal).

A corpus-wide orphan rate is therefore not a metric worth recording. Per class, against an
expectation the class declares, and aged, is.

## Only error severity gates

Of the three `lint` severities, only errors could block a build.
Neither repository with a local CLI had an error outside its lint baseline.

- **B** — 35 findings, all `INFO [orphan-in]`. No `lint-baseline.yml` exists, so the ratchet
  was never installed.
- **A** — 113 findings across three checks, of which exactly one is error severity. Its
  baseline file holds exactly that one entry.

Both repositories passed `graph-check` and reported `lint … no regression`.
Yet the initial count found no incoming links for roughly a third of B’s nodes.
Those findings fell below the severity that could block a build.

The [graph model](../yidam/prelude/GRAPH.md) explains why commit checks issue warnings. Correcting a verb in an old commit would require rewriting history.
Authors can still repair an orphaned node by linking it or removing it.
That makes the current graph a better candidate for a blocking check.

## Phase refs and the status line

At the time of the review, `yidam status` reported **26 active phases** for A.
Only one phase was active. The [current CLI](cli-reference.md#the-practice) distinguishes ongoing work from settled phases and standing positions.

The old `active_phase_count` combined local and remote-tracking refs and removed duplicates.
It counted every `ma/*` and `rigpa/*` ref while missing the branches that [the phase guide](../yidam/prelude/PHASES.md) prescribed.

- **Phase branches.** The counter ignored all 27 `phase/*` refs.
- **Settled evolutions.** It counted all 23 `rigpa/*` refs, even though the baseline branch already included their resolutions.
- **Elector positions.** It counted three unmerged `ma/*` refs. These positions can diverge indefinitely without representing active investigations.

Of A’s 27 `phase/*` branches, 26 had merged and one remained active.
The first draft mistook the 26 reported phases for those 26 merged branches.
The totals matched by coincidence. The counter had read an entirely different set of refs.

The phase guide recommends `git merge --no-ff -m "phase: …"` followed by `git branch -d phase/<name>`.
All 26 merged phase branches remained in A.

Deleting merged branches makes `git branch` easier to scan, especially in a repository like A with 69 branches.
The merge commit preserves the phase and its outcome.
Keeping a branch gives readers a convenient name for the commits.
Once the reflog expires, recovering the old branch name and tip can be difficult.

**Counting active work and retaining branches are separate decisions.**
Checking which phase branches had merged would have yielded the correct count of one.
The evidence supported fixing the counter but left the retention question open.

## The commit vocabulary holds

The review also checked commit subjects to see whether authors followed other guidance from the same prelude.
The results provide a comparison for branch cleanup.

- **B** — zero commit findings across 201 commits.
- **C** — drifted badly early, with several verbs outside the vocabulary and roughly
  fifty-five subjects carrying a `phase(scope)` suffix. Every one predates both the
  scope-suffix rule and C's own re-vendor of the prelude. It self-corrected on contact with
  the newer document.
- **A** — Most findings concerned hand-written subjects for three-parent merges.
  The authors followed the graph model’s advice to write their own subjects but opened them with `merge`.
  The vocabulary offers `resolve`, `adopt` and `phase` for these cases.

## Prose holds a norm inside the act and loses a step after completion

Authors choose a verb while committing. The `lint --commits` check reports an unfamiliar verb as a warning.
This gives authors feedback on a choice they make during the task.

Deleting a branch takes a separate step after the merge.
In A, all 26 merged phase branches remained. The old status report gave authors no feedback about those branches.

The comparison suggests two ways to support cleanup.

- **A CLI subcommand** can combine the main task and cleanup. Authors still need to know the command exists.
  The inherited prelude can introduce it where the agent reads the instructions for the task.
- **A gate** can require a correction when authors can still change the affected state.
  They can edit refs and corpus files without rewriting old commits.

## Where each problem belongs

| Problem | Mechanism | Reasoning |
|---|---|---|
| Phase counting | Read `phase/*`; separate merged from unmerged | The counter reads the wrong namespace entirely, and `ma/*` is not a phase. Deletion stays optional once the number is right. |
| Orphan residence | Measure first; no gate | Nothing can be thresholded before it is decomposed. Source classes fall out of `edges[].direction`; age comes from replaying the graph, and `orphan-in` now dates every finding. |
| The series itself | `yidam replay` | Reconstructing it by hand is what found all of this, and what got the level wrong. A tool that costs 360ms should not be a script somebody rewrites. |
| Commit vocabulary | Leave it | It is working, and it is the control case that makes the argument above legible. |
| Merge subjects | Prose — one worked example | A norm exercised during the act, which is where prose works. |
| Unused index | A scope decision | Roughly 1,250 commits of revealed preference. Decide whether it earns its place rather than letting neglect decide. |
| Lived-repo evaluation | Replay before generate | Three repositories already hold 1,259 commits of real practice; replay costs seconds, generation costs $2.16 per genesis. |

## On extending the harness

The harness runs a real bootstrap and scores the result.
The stored baseline records a cost of $2.16 and 825 seconds for one genesis.
Testing subsequent phases would require additional runs.

**Replay** reconstructs measurements from existing history in seconds and uses no model tokens.
The three repositories supplied 1,259 commits of real practice, including the case that exposed the phase counter defect.
A generated scenario might never have reproduced that combination of branches.
The harness remains useful for testing proposed prelude changes that no repository has tried yet.

The `yidam replay` command uses the same history traversal that dates `orphan-in` findings.
Both reconstruct the same graph at each commit. Here is the output for B.

```
Date         Commit    Nodes   Orphans   Share
2026-08-21   a0ab68b      26         2      7%
2026-08-21   8be6603      31         1      3%
2026-08-22   f3e3217      70        10     14%
2026-08-22   73cfe0f      98        18     18%

Uncited at HEAD, by class
  recording                13 of 20
  session                  2 of 4
```

The manual count included every uncited node and rose from 22% to 36%.
Replay excluded source classes from the orphan count and showed an increase from 7% to 18%.
Both methods found an increase. The class definitions explain why the original estimates were too high.

## The reading is a command now

Everything above was assembled by hand on 2026-08-22, and that is what this document was for.
It is also what made it an anecdote: evidence that cannot be regenerated when the prelude
changes says what was true once. `yidam cohort` is the same reading as a command (#288).
Point it at a set of derived repositories; it reports, per norm, how many kept it.

```sh
yidam cohort ../repo-a ../repo-b ../repo-c
```

Read-only, like the hand-run and for the same reason. Nothing is checked out and nothing is
written, so it is safe against repositories somebody is working in. It exits zero however much
lost: a norm its derivations do not keep is a question for whoever wrote it.

**The rows are norms and the columns are repositories.** That is the framing rather than the
formatting. A rule every derivation fails is one finding about the rule, not five findings about
five corpora. A report organised the other way round has to be transposed by eye before it says
so.

Both controls are printed rather than divided out. A repository whose vendored prelude does not
state a rule is reported as **vintage**, never as having broken it — `kuten check`'s existing
mechanism, reused. Members are ordered by authored commit count, the count beside every row. That
is `kuten.yml`'s own `measured.members` convention. Nothing here is normalised by age: the
`classes` slot retired from that profile is the record of what happens when one is.

And a rule a repository never had the chance to break is **unmeasurable**, not kept. Every share
is quoted over the repositories the question could be asked of.

### What fourteen repositories said, 2026-09-18

Lettered by commit count, so these letters are **not** the A/B/C above.

| Norm | | |
|---|---|---|
| `cli-installed` | **lost 6 of 14** | no `.yidam/bin/yidam`, so the repository has never run a gate against itself |
| `commit-vocabulary` | lost 4 of 9 | 5 more hold a prelude that does not declare the list closed |
| `phase-branch-deleted` | lost 4 of 9 | 5 never settled a phase |
| `vendored-prelude-unedited` | lost 1 of 13 | two commits edited the vendored prelude outside a re-vendor |

Two of these change what is written above.

**The branch-deletion finding does not generalise the way one repository suggested.** A's 26
of 27 is real, and it is nearly the whole of the loss. Thirty merged `phase/*` refs stand across
the cohort; 26 are in that one repository. Of the nine that settled a phase at all, five deleted
their branches. A norm that loses catastrophically in one place and holds in five is a different
problem from a norm nobody keeps. Only the cohort could tell them apart.

**The missing CLI is the finding that did generalise.** C was one repository running for 363
commits with nothing to run; six of fourteen are in that state. That is the largest single
number here and it is upstream's: the per-repository install is not self-enforcing, and
nothing anywhere says so.

**The commit vocabulary no longer reads as clean, and the reason is a scoping decision rather
than a change in practice.** `cohort` counts every authored commit, not the corpus register
alone. That was argued then as a conformance figure a corpus could move by widening
`[object] paths`; `Measurement::whole` now states why the cohort keeps it. One repository reads 211 of
566 under that counting. It is the object-coupled case the kuten profile already excludes from
its band. Read this column as *what the repository did, whole*, and `lint --commits` as *what a
reader is asked to act on*. Since #1507 `kuten check` reads the corpus register
([RFC-0062](rfcs/0062-kuten-reads-the-corpus-register.md)); `cohort` still counts whole.

### One norm was withdrawn before it shipped

The first draft scored a fifth rule: every class declaring an inbound edge has all its
instances cited. It read **lost in twelve of the thirteen** repositories it could be asked of,
which looked like the strongest finding in the run.

It was a check against the document it cited. GRAPH.md argues the opposite two sections below
the one the rule was drawn from: *"The measurable quantity is residence time, not level. A node
uncited for five commits is a sweep in progress and entirely healthy."* So the rule would have
published a finding about every corpus that is working normally. The quantity is still measured
and printed beside each member; no verdict is attached.

That is the failure the norm list is now built against. Each row carries the sentence it is
derived from, and the test suite holds every quote to the prelude file it names. A rule reworded
upstream goes red rather than quietly measuring something nobody states. It does not close the
other direction. A norm written upstream tomorrow is invisible here until somebody adds a row.
No discovery can close that: which sentences of a document are rules is a judgement.

## Two invented histories beside the six (2026-12-24)

[RFC-0062](rfcs/0062-kuten-reads-the-corpus-register.md) declined a second kuten profile,
because no measured band separated one. This section asks what two examples from outside
research can add: [the rulebook](../examples/rulebook/history.toml) and
[the register of obligations](../examples/obligations/history.toml) (#2312).

**Both rows are predictions from invented histories.** An example's verb mix is its author's
choice and not a measurement. They record roughly where the author expects a real rulebook or
register corpus to sit, if one is ever measured. No band can be fitted to them.

### The table

| Corpus | Authored commits | Phase commits | `phases.commit_share` | Off-vocabulary | Phase-type share |
|---|---|---|---|---|---|
| rulebook, invented | 10 | 0 | 0.00 | 0 | — (no phase commits) |
| obligations, invented | 4 | 0 | — (too few commits) | 0 | — (no phase commits) |
| measured, 1 of 6 | 73 | 11 | 0.15 | 0 | — (not published) |
| measured, 2 of 6 | 82 | 13 | 0.16 | 0 | — (not published) |
| measured, 3 of 6 | 122 | 32 | 0.26 | 2 | — (not published) |
| measured, 4 of 6 | 157 | 24 | 0.15 | 0 | — (not published) |
| measured, 5 of 6 | 247 | 54 | 0.22 | 0 | — (not published) |
| measured, 6 of 6 | 1,313 | 164 | 0.12 | 3 | — (not published) |

One commit moves a share by 0.10 in the rulebook history and by 0.25 in the obligations one.
The `inquiry` band for phase share, 0.12 to 0.27, is 0.15 wide. So the obligations share is
left empty, and the rulebook's 0.00 is one commit away from 0.09 or 0.10.

The verb mix, as counts:

| Corpus | Authored commits | `genesis` | `extract` | `transport` | `resolve` | `decide` | `build` | `scaffold` | Build verbs |
|---|---|---|---|---|---|---|---|---|---|
| rulebook | 10 | 1 | 3 | 3 | 1 | 0 | 1 | 1 | 2 of 10 |
| obligations | 4 | 1 | 2 | 0 | 0 | 1 | 0 | 0 | 0 of 4 |

No verb mix is published for any of the six, so their rows are absent. "Build verbs" is
RFC-0062's group: `implement`, `build`, `fix` and `scaffold`. It reports that share running
from 0.03 to 0.26 across all the corpora it read, with no gap. It does not give the figure for
each of the six. The same is true of phase types. RFC-0062 puts about 95% of phases in
Investigation and names four corpora, without saying which of the six they are, if any.

### How each figure was obtained

The six rows are copied from `measured.members` in the
[`inquiry` profile](../yidam/prelude/kuten/inquiry/kuten.yml), fitted 2026-10-01. Those
repositories were not read again. The shares are phase commits divided by authored commits.

The two example rows come from `yidam` 0.35.0, run in an empty directory for each example:

```sh
git init -q . && yidam init --example rulebook
```

```sh
yidam kuten check --format json
```

The `measurement` object holds `commits`, `phase_commits` and `off_vocabulary_commits`. The
verb counts are the text before `: ` in each `git log --format=%s` subject. Merge subjects git writes itself are left out, as the
kuten code leaves them out. Both were checked
against a hand count of each `history.toml`.

**The population is what `HEAD` reaches.** The rulebook history has 16 authored commits over
all its branches. Three `open:` and three `adopt:` commits sit on elector branches that `main`
never merges, so `kuten check` does not count them. The phase count is zero either way.

Neither replay vendors a prelude, so `kuten check` would report the phase metric there as
`vintage` and not as a divergence. The zeros above are what was counted, not a finding the
command would raise.

### What would count as a gap

A gap is a figure that the first real corpus outside inquiry shows and all six measured
repositories do not. It needs a corpus long enough for one commit not to decide it; the
shortest of the six has 73. By the table, two figures would count. One is a phase share under 0.12 or over 0.27,
where the prelude has the `phase` verb. The other is an off-vocabulary share over 0.02. A share of
build verbs or a phase type cannot be tested this way until the six have published figures.

One limit applies to the phase figure. The six were chosen from nine repositories whose
prelude had the verb, and the other three settled no phase
([RFC-0028](rfcs/0028-kuten-layer.md)). A second-kuten run that finds no phases in a rulebook
corpus has found something `inquiry` does not describe, and not something new to yidam.

### The ending: no band

The two histories give no band, and no predicted gap. Neither settles a phase, but that is how
they were written. They are also too short to show it. The lowest share among the six
is 0.12. At that rate, independent commits would give no phase commit in 10 about one time in
four. In 4 they would give none more often than not. Commits are not independent, so read those odds as rough. The rulebook's build
verbs, 2 of 10, fall inside the 0.03 to 0.26 that RFC-0062 found no break in.

The next evidence is a real corpus, and #2111's run over adopters is where a second instance
would first appear.

## What is not established

- **C contributes only a commit log.** With no CLI installed there are no `status`,
  `graph-check` or `lint` figures for it.
- **"Source class" was first read off instance link direction**, and described here as
  undeclared. That was wrong in an instructive way: the class definitions declare it, in
  `edges[].direction`, and had all along. The remedy was not a new field but a check that
  reads the ontology already written.
- **A’s zero rate has several possible explanations.** The graph structure explains much of the difference.
  A also runs phases and has three electors. B has neither.
  The review could not isolate how much the resolution protocol encouraged authors to add links.
- **The harness baseline was read as stored**, not re-run.
- **Skill convergence was weaker than predicted.** The expectation was that independent
  repositories would invent the same generic skills; they mostly did not, and their skills are
  genuinely domain-specific. The one duplicate in spirit is provenance auditing, which one
  repository built and the one that needs it most did not.
