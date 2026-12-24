# Post-genesis measurement

yidam instruments the moment a repository is born and almost nothing after it. The harness
scores the genesis commit against the [rubric](../yidam/tests/rubric.md)'s structural and
quality checks,
and `yidam lint` reports the corpus's present state. Neither records how a corpus changes
across its life, so no question of the form *is this repository getting better or worse?* can
currently be answered.

This document records what three live derived repositories say when that question is asked by
hand, and what it would take to stop asking it by hand.

**On naming.** Two of the three repositories read here are not public. Following the
convention this repository already uses for downstream findings, they are lettered rather than
named; identity is not what carries the argument, and graph shape is.

## The repositories read

Measured 2026-08-22, read-only. Historical states were reconstructed with
`git archive <sha> | tar -x` into a scratch directory, so nothing touched the working trees,
and each repository's own `.yidam/bin/yidam` produced its figures.

| | A | B | C |
|---|---|---|---|
| Commits | 695 | 201 | 363 |
| Instance nodes | 99 | 96 | — |
| Open questions | 72 | 86 | — |
| Claims `v`/`i`/`o` | 456 / 105 / 227 | 109 / 288 / 171 | — |
| Vector index | not initialized | not initialized | — |
| `graph-check` | clean | clean | never run |
| `lint` findings | 113 (1 error, baselined) | 35 (all INFO) | never run |

C has no `.yidam/bin/yidam` installed and has therefore never run a gate against itself. That
absence is the reason it is missing from every row that requires one, and it is a finding: the
per-repository install introduced by `improvement(template): install yidam per repository, not
per machine` is not self-enforcing, and a derived repository can run for 363 commits without
anyone noticing there is nothing to run.

## Reachability is a per-class property, not a corpus rate

Sampling the `orphan-in` check — nodes nothing points at — across each repository's history.
These are the figures as first measured, with every uncited node counted:

| Instance nodes | ~31 | ~45 | ~67 | ~96 |
|---|---|---|---|---|
| **B** | 22% | 26% | 31% | 36% |

| Instance nodes | ~47 | ~88 | ~90 | ~99 |
|---|---|---|---|---|
| **A** | 0% | 0% | 0% | 0% |

B's rate rises monotonically across its whole life. A holds zero across 696 commits. The
obvious reading — that one repository is decaying and the other is not — does not survive
decomposition.

**These numbers overstate B, and the section below is why.** Counting only the nodes
something was meant to point at, `yidam replay` puts the same repository at 7% → 18%: half
the level, the same monotonic shape, and the finding intact. The corrected series is the one
to quote.

In B, **every** `person` node is orphaned, and **every** `boundary-case` node. They are not
neglected; they are richly out-linked. A person node carries edges reading `played on`,
`played in`, `carried`, `advanced` — four outbound relationships and no inbound one. In B's
ontology edges flow outward from people: a person carries a technique into a band into a
scene. `person` is a **source class**, and having no in-edges is what it is *for*.

A has no source classes. Its ontology is a citation network, in which the class analogous to
B's `person` is a target of many edges rather than a source of them. Most of the level
difference between these two repositories is ontology shape, and none of it is discipline.

### The ontology already said so

The class definitions declare this, and the check did not read them. An edge is documented
from both ends: `person.ont.yml` declares `played in` with `direction: out`, and
`band.ont.yml` declares the same relationship with `direction: in`. So a source class is one
that declares edges and none of them inbound — no new field, no new syntax, and a declaration
that cannot fall out of step with the ontology because it *is* the ontology.

Derived that way, the prediction is exact in both repositories:

| | Classes deriving as source classes | Classes 100% orphaned in practice |
|---|---|---|
| **A** | none | none |
| **B** | `boundary-case`, `person` | `boundary-case`, `person` |

Exempting them takes B from 35 findings to 18 — and the 18 are the asymmetry worth reading,
where a class's *other* instances are cited and these are not.

One trap sits inside this. A class that declares **no** `edges:` list has said nothing about
its shape, and reading that silence as a declaration would exempt every instance in a corpus
whose ontology is not filled in — switching the check off exactly where the graph is least
trustworthy. A source class must declare edges *and* declare none of them inbound.

### What survives decomposition

The rise is real. Decomposed by class, it has a single cause:

| B, at commit ordinal | 50 | 125 | 200 |
|---|---|---|---|
| `recording` | 1 | 1 | **13** |
| `person` | 3 | 5 | 12 |
| `boundary-case` | 3 | 4 | 5 |
| other | 1 | 4 | 5 |

Twelve uncited `recording` nodes arrived in one stretch of roughly seventy-five commits.
Reading that range of the log, it is a breadth sweep behaving exactly as
[GRAPH.md](../yidam/prelude/GRAPH.md) says a sweep should: `scope:` commits widening the net
and reporting what it caught, `establish:` commits landing what the obtained sources yielded.
The corpus grew evidence faster than its analytical layer consumed it. The `recording` nodes
that *are* cited are the canonical ones the definitions and boundary cases reference.

**The measurable quantity is residence time, not level.** A node uncited for five commits is a
sweep in progress and entirely healthy. A node uncited for two hundred is over-collection. A
flat percentage cannot distinguish them, because it sums three unrelated situations: source
classes (structural), evaluation inputs (deliberate), and uncited breadth (the only signal).

A corpus-wide orphan rate is therefore not a metric worth recording. Per class, against an
expectation the class declares, and aged, is.

## Only error severity gates

`lint` reports at three severities and one of them stops a build. Everything found in either
instrumented repository sits below it:

- **B** — 35 findings, all `INFO [orphan-in]`. No `lint-baseline.yml` exists, so the ratchet
  was never installed.
- **A** — 113 findings across three checks, of which exactly one is error severity. Its
  baseline file holds exactly that one entry.

Both repositories report `graph-check` clean and `lint … no regression` while a third of one
corpus is unreachable by traversal. The ratchet is not failing; it is nearly empty, because
the signal lies outside the severity it governs.

GRAPH.md argues for Warn on the commit checks and the argument is correct — *"history cannot
be rewritten to fix a verb"*, so a gate on immutable state can only ever be noise. The
generalisation is what went wrong: corpus state is not immutable. An orphaned node can be
linked or deleted today, which makes it eligible for a gate in a way a committed verb is not.

## Phase refs and the status line

`yidam status` reports **26 active phase(s)** for A. Not one of them is a phase.

`active_phase_count` reads `ma/*` and `rigpa/*` refs, local and remote-tracking, deduped. For
A that is three elector positions and twenty-three evolutions.
[PHASES.md](../yidam/prelude/PHASES.md) defines a phase in a different namespace entirely —
*"One phase, one branch — `phase/<name>`"* — and the counter never reads it. The number is
wrong three ways at once:

- **The phase namespace is not counted.** A holds twenty-seven `phase/*` refs. The status line
  sees none of them.
- **Settled evolutions are counted as active.** All twenty-three `rigpa/*` refs are merged
  ancestors of the baseline; their resolutions are over.
- **Elector positions are counted as phases.** All three `ma/*` refs are correctly unmerged. A
  standing position is *meant* to diverge from the baseline — it is not a bounded
  investigation and has no settlement to await. Counting it as active work is a category
  error, not a staleness one.

Testing the namespace PHASES.md does define: twenty-six of A's twenty-seven `phase/*` refs are
merged ancestors and exactly one is in flight. The true count is 1 against a reported 26. That
these two numbers coincide is chance, and it is the kind of coincidence that makes a wrong
reading look confirmed — the first pass of this document asserted that the reported 26 *was*
the twenty-six settled phase branches, and it was not.

The norm itself is stated and worked: PHASES.md gives `git merge --no-ff -m "phase: …"`
followed by `git branch -d phase/<name>`, and predicts the failure — *"A merged branch left
behind is not a record of anything: the commits and the merge are the record, and the ref is
indistinguishable from a phase still in progress."* It lost twenty-six times out of
twenty-seven.

The case for deleting is that the merge commit already carries the phase and its outcome, and
that sixty-nine branches make `git branch` useless for its purpose. The case for keeping is
that a ref is a cheap handle onto a phase's commits, that deletion is effectively irreversible
once the reflog expires, and that `ma/*` demonstrates the model already has long-lived refs
that are not stale by virtue of persisting.

**The disagreement is about the status line, not the refs.** A counter that read `phase/*` and
separated merged from unmerged would report `1 active` for A, and the leftover refs would cost
nothing. Correcting the report is the cheaper change, removes the only measurable harm, and
does not require settling a question this evidence cannot settle.

## The commit vocabulary holds

Recorded because it is the control case for everything below, and because a negative result
about coverage is the only durable record that coverage was checked.

- **B** — zero commit findings across 201 commits.
- **C** — drifted badly early, with several verbs outside the vocabulary and roughly
  fifty-five subjects carrying a `phase(scope)` suffix. Every one predates both the
  scope-suffix rule and C's own re-vendor of the prelude. It self-corrected on contact with
  the newer document.
- **A** — its findings are almost entirely hand-written three-parent merge subjects beginning
  `merge`, which is in no vocabulary list. The repository adopted GRAPH.md's advice to write
  its own merge subjects but not the worked example's verb; `resolve`, `adopt` and `phase` all
  exist and all fit.

## Prose holds a norm inside the act and loses a step after completion

The same prelude produced both a control and a treatment in the same repositories.

The commit vocabulary held. The verb is chosen *during* the act of committing, and something
echoes it back — `lint --commits` reports drift, even at Warn severity.

Branch deletion failed, twenty-six times out of twenty-seven, against a rule at least as
explicit and better argued. Deletion is a cleanup step *after* the satisfying part is
finished, nothing echoes it back, and `status` actively rewards leaving the ref by counting it
as active work.

That is the rule the evidence supports, and it predicts which norms need a mechanism stronger
than careful writing. Of the two stronger mechanisms:

- **A CLI subcommand** makes a sequence atomic, so the cleanup cannot be the part that gets
  skipped. Its failure mode is discovery — a subcommand nobody knows to run is *worse* than
  prose, because prose is vendored into the agent's context and a subcommand is not.
- **A gate** forces compliance, and the severity discussion above gives its boundary: gate
  reversible state, never immutable state. Refs and corpus content are reversible; history is
  not.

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

The harness generates history: it runs a real bootstrap and scores the result. Extending it
past genesis means running phases, at a multiple of the existing cost — the stored baseline
run took $2.16 and 825 seconds for a single genesis.

Every figure in this document was produced by the opposite technique. **Replay** reconstructs
metrics from history that already exists, costs seconds and no model tokens, and caught a
defect a generated scenario would have had to be lucky to reproduce. The two answer different
questions — replay cannot test a prelude change nobody has lived with yet — but for everything
replay does cover it is strictly cheaper, and three derived repositories are a larger corpus
of real practice than the harness will generate for a long time.

`yidam replay` is that technique, as a command rather than a throwaway script. It folds over
the same walk that dates `orphan-in` findings, so a row here and a finding there cannot
disagree about what the graph looked like on a given day:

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

Its first act was to correct this document. The by-hand series counted every uncited node,
including the classes nothing was meant to point at; the command counts only the rest, and
the same repository reads 7% → 18% rather than 22% → 36%. Half the level, the same shape,
the finding intact — which is the argument for measuring by tool rather than by hand made
against the document that made it.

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
- **A's zero was attributed to graph shape.** Shape clearly explains most of it, but A also
  runs phases and a three-elector sangha where B runs neither, and the resolution protocol may
  force linking in ways this reading did not isolate.
- **The harness baseline was read as stored**, not re-run.
- **Skill convergence was weaker than predicted.** The expectation was that independent
  repositories would invent the same generic skills; they mostly did not, and their skills are
  genuinely domain-specific. The one duplicate in spirit is provenance auditing, which one
  repository built and the one that needs it most did not.
