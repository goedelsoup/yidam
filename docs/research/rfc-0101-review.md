# Review of RFC-0101: catching up a new corpus

Independent review, 2026-12-27. It covers the RFC-0101 draft and the bootstrap replay as they stood
uncommitted that day, read against `main` at `bbdf05db`. Downstream repositories were only read.
Unpublished corpora are lettered: **X**, **Y** and **Z** are the three whose agent transcripts reach
back to genesis.

**What became of it.** The draft reviewed here, and the replay's script and README, were never committed.
Section 10's split was followed: [RFC-0101](../rfcs/0101-a-corpus-declares-what-it-must-answer.md) and
[RFC-0102](../rfcs/0102-an-elector-authorizes-a-run-in-advance.md) replace that draft, and the
[pilot](unattended-rounds/README.md) is step 2 of the roadmap in section 8. "RFC-0101" below means the
replaced draft.

Each finding carries a label:

- **[M]** measured in this review.
- **[I]** inferred from measurements.
- **[H]** hypothesis, not tested.
- **[D]** design recommendation.

## 1. Executive assessment

**The problem is real, but seed size is not its cause.** The operator is mostly not directing research.
They are granting permission to continue.

| Finding | Evidence |
|---|---|
| Little of what the operator types is direction | 199 of 1,347 operator turns (15%) were direction they wrote themselves. 591 (44%) were "continue", "what's next?" or "push/merge it". 693 (51%) picked an option the agent had already written [M] |
| Seed size predicts almost nothing | Rank correlation between seed size and first-day growth factor is 0.12 across 22 corpora [M] |
| A better instruction cut the burden sharply, once | In X, turns per merged phase fell from 0.83 to 0.22 after an unattended-rounds prompt with a decision inbox. One corpus, before and after [M] |
| yidam's loop has no research work to offer | `cycle` ranks gate failures, clocks, stale steps and open branches. X has 964 open questions, and `cycle` proposes an index rebuild and "open a question" [M] |
| The Ohio gap was mostly an extraction omission | On import day, 1,480 of 1,534 bills named their affected sections in the data being imported. None of it was extracted [M] |

**Verdict on RFC-0101.** Its diagnosis of inventory against comparison is right, and so are its evidence
rules. Its mechanism is too weak and partly duplicates what exists. It proposes a prose guideline and a
hand-kept handoff file. It does not mention `yidam cycle`, the session hooks, the `running-a-round`
skill, run budgets, or epic #1438, which measured this same problem in November.

**Recommendation.** Do not accept it as written. Split it into three pieces:

1. **Objectives:** the corpus declares what it must be able to answer, and yidam derives the worklist.
2. **Mandates:** the elector authorizes a body of work in advance, and design decisions queue up.
3. **A small bootstrap change:** ask for the objective and the mandate, and leave the seed count alone.

## 2. The empirical evidence

### What reproduces

The replay script reproduces every growth figure in the README exactly [M]. The Ohio figures also
reproduce at HEAD: 1,544 bills, 26 with a version, 19 with a path to a section, 180 recorded as
effective, enacted or sent to the governor, and 8 of those with a path [M]. I did not re-derive the
earlier Ohio checkpoints.

### What weakens it

- **The sample is smaller than 22.** Five geneses fall within 36 minutes on 18 October [M]. All 22
  come from one operator's practice.
- **"Doubled within 24 hours" is close to guaranteed.** The median seed is 27.5 nodes and agents keep
  working after genesis. The figure shows that work continued, not that the seed was too small [I].
- **The default was usually accepted.** 13 of 22 records hold exactly the computed default [M]. That
  does not contradict the operator's experience. It suggests people cannot tell at that moment what
  number they need [I].
- **"A path to a section" overstates comparison coverage.** Of the 19 bills with a path, only 5 model
  every section their long titles name [M]. HB 96 models 5 of 2,384, counted over all its versions.
- **The key claim of ignorance is wrong.** The README says git records no user turns, so an experiment
  is needed. Git does not, but local agent transcripts do.

I also tested one doubt that failed. I expected some activity in weeks three and four to be template
upgrades. In none of the 15 active corpora was it only mechanical commits [M].

### What growth consists of

| Window after genesis | Commits | Largest commit types | Nodes added by |
|---|---:|---|---|
| Day 1 | 6,821 | `catalog` 22%, `regen` 16%, `refresh` 16% | `establish` 57%, `extract` 37% |
| Days 2–7 | 12,475 | `catalog` 19%, `regen` 18%, `revise` 14% | `establish` 72%, `extract` 18% |
| Weeks 2–4 | 13,185 | `refresh` 19%, `revise` 15%, `catalog` 15% | `extract` 56%, `establish` 37% |

[M], all branches, merges excluded. Early work is mainly source handling and bookkeeping. The Ohio
import supplies most of the weeks 2–4 extraction. The class list itself is stable: the median corpus
gained one class after genesis, and 8 of 22 gained none. Properties, values and edges change much more.
X added 251 decision records in days 2–7.

### Corpora follow different trajectories

| Reached 90% of present size | Corpora | Reading |
|---|---:|---|
| Within 2 days | 8 | Bounded subject, single dataset, or work stopped |
| 7 to 14 days | 6 | Sustained research |
| 18 days or more | 8 | Bulk import, ongoing tracking, or a revival |

[M] for the counts, [I] for the readings. Young corpora are cut off by today's date. "Weeks of catch-up"
describes about a third of the population, so one lifecycle should not be imposed on all of it.

### The better proxy: operator turns

I read the local Claude Code transcripts for the 14 corpora that have them, from 19 November on: 83
sessions with at least ten tool calls. The transcript marks which messages a human sent.

| Operator turn | All corpora | Without X |
|---|---:|---:|
| Picked or approved an offered option | 31% | 35% |
| Land it: push, merge, open a PR | 25% | 21% |
| Wrote a direction | 15% | 20% |
| Continue, next round | 13% | 0% |
| Upgrades, index, vault | 8% | 12% |
| What's next? | 6% | 8% |
| Tooling output | 2% | 3% |
| **Turns** | **1,347** | **677** |

[M], by keyword rules I checked by sampling. X supplies half the turns, hence the second column. Picks
include real choices, so not all are waste. "Direction" includes trivial messages, so 15% leans high.

The first 24 hours show two different problems [M]:

| Corpus | Turns | Agent running | Operator-written directions |
|---|---:|---:|---:|
| Z | 101 | 4.1 h | 0 |
| X | 112 | 4.0 h | 2 |
| Y | 18 | 0.7 h | 13, mostly naming sources to obtain |

Z and X were short of permission. Y was short of sources. A larger seed fixes neither.

### The natural experiment

On 15 December the operator had an agent write X a standing prompt: run rounds, merge each one, never
push, record design decisions instead of stopping, and stop at ten.

| | Before | After |
|---|---:|---:|
| Operator turns | 228 | 99 |
| Phases merged | 274 | 451 |
| Turns per merged phase | 0.83 | 0.22 |
| Median run when given a stopping rule | 3 min (20 runs) | 26 min (11 runs) |

[M]. Two cautions. This is one corpus, and it was maturing. Nobody measured whether evidence quality
held. The week after, without the prompt, the figure rose to 1.79.

*Corrected 2026-12-27.* This table first read 0.82 and 0.15. It had counted one session's turns against
every phase merged while that session ran, and so missed turns typed in sessions beside it. These counts
cover all sessions between two commits.

The decision log is just as telling. Of 203 decisions with a recorded ruling, **199 were ruled as
recommended** [M]. Asking one at a time cost a stop every few minutes for a 2% change rate. That log is
6,694 lines, untracked, and in one checkout. The accepted decisions became records. The rejected options
and their reasons exist nowhere else.

## 3. Root causes

| Candidate | Verdict |
|---|---|
| **Excessive human orchestration** | The burden itself. Its causes are the next three rows |
| **No authority to proceed** | **Primary.** Landing, continuing and choosing each need a turn |
| **No derived worklist** | **Primary.** Nothing in yidam names the next substantive act |
| **Missing convergence criteria** | **Primary.** Without a definition of done, "what's next?" never ends |
| Weak bulk extraction | **Primary for trackers.** Ohio dropped the field that mattered most |
| Source acquisition | Primary for literature-bound corpora such as Y |
| Baseline reconstruction | Real for Ohio, and downstream of the extraction gap |
| Poor continuity | Secondary. There were 391 compactions against 83 sessions, and the session hooks re-brief after each where installed (9 of 22 corpora). What gets lost is the *mandate*, not the state |
| Poor visibility | A symptom of having no objective |
| Premature ontology | Minor for classes. Material for values and edges, where each change needs an elector |
| Undersized seed | Not supported as a cause |

**The architectural limit is narrow.** `Actor` in `yidam/cli/src/cmd/due.rs` has two values: `Tool`, a
command to run, and `Person`, a judgement. Research is neither. An agent told to take only `tool` acts
must hand back once the bookkeeping is clean, which is when research should start.

## 4. Critical review of RFC-0101

### Keep

- Inventory, baseline and comparison are different kinds of coverage.
- A fixed first cohort is reported separately from later arrivals.
- Proposal, enactment and commencement stay distinct, and a proposal never edits the text in force.
- Continuation can ship alone if it accounts for the gains.

### Change

1. **It misses the prior art.** #1438 found "every round is still typed by a person". It shipped
   `cycle --record`, `--since-last` and `--brief`, hooks, and a round skill. #2406 added budgets and
   #2421 a ledger of acts. The RFC should say why those did not end the typing.
2. **It relies on prose where prose has been tried.** The round skill was loaded in none of the 83
   sessions [M]. The plugin that carries it may simply not be installed, which is its own finding.
3. **The handoff file contradicts the RFC.** It warns that "a copied task list will drift", then asks
   for a hand-kept `docs/catch-up.md` holding the phase, blockers and next action. Derive those.
4. **It leaves out landing.** A quarter of operator turns are push or merge. The RFC only says to follow
   "existing merge authority".
5. **It leaves out the decision queue.** "Ask only for decisions that change scope, authority, cost or
   interpretation" still stops the run each time.
6. **It spends its first section on the seed.** Computing `corpus_depth` from a cohort is careful work
   on the weakest lever.
7. **A large genesis costs provenance.** One `genesis:` commit of 150 nodes hides which were extracted
   and which were reasoned. The same nodes after genesis arrive as separate, checkable commits.
8. **It treats comparison as uniformly manual.** It never says to read the source's own fields before
   estimating the work.
9. **Some constants have no basis.** One catch-up batch per live batch, and two clean source checks for
   readiness, are guesses. The second means nothing for an annual source.
10. **Three paired runs cannot settle it.** Run-to-run variation is unknown and probably large.

## 5. Alternative designs

| Design | For | Against | Verdict |
|---|---|---|---|
| Larger seed | Trivial | Wrong cause, worse provenance | Reject as primary |
| RFC-0101 as drafted | No code | Prose, drifting handoff, no authority | Salvage parts |
| Formal catch-up stage | Clear label | A corpus can be mature on one question and new on another | Reject. Make it per objective |
| Stored work queue | Familiar | A second source of truth that drifts | Reject. Derive it |
| **Objectives with a derived frontier** | Uses `query`; gives progress, readiness and next act | Needs a declaration and a third kind of act | **Adopt** |
| **Standing mandate and decision queue** | Best measured effect | Changes who settles a phase, and when | **Adopt, in its own RFC** |
| Background service or scheduler | Truly unattended | Agent hosts and `cluster` already run things | Reject for now |
| Coordinated parallel agents | Faster | Speeds up unprioritized work; merge conflicts | Defer until a frontier exists |
| Full baseline import | Complete | Ohio bills already name 10,106 sections | Per domain, as text and not nodes |
| Demand-driven baseline | Cheap, relevant | Needs an index of demand first | **Adopt, with that index** |
| Shared baseline corpora | Ends repeat work | Needs an owner and a refresh promise | Later. Start with a source pack |

### What already exists

| Capability requested | Status |
|---|---|
| Inventory reconciliation | Exists: `[[due.coverage]]` |
| Resumable execution | Exists for manifest steps: `phase run`, `run` |
| Session re-briefing | Exists: `cycle --brief` and the hooks |
| Resource budgets | Exists: `YIDAM_BUDGET_ROUNDS` and `YIDAM_BUDGET_MINUTES`. Advisory only |
| Unattended deterministic steps | Exists: `run`, `cluster` |
| Dated baselines | Partial: `interval:`, the rulebook example, the `legislation-uk` pack. No Ohio Code pack ships here |
| Reusable corpora | Exists: `tonpa`, `gather`. No legal baseline corpus exists |
| Coverage objectives | **Compose:** `query` can already express the gap |
| Readiness criteria | **Compose:** an objective whose gap is empty |
| Dependency-aware ordering | **Small addition:** rank by how many subjects an item unblocks |
| A research act an agent may take | **New** |
| Advance authority to settle | **New** |
| Pending decisions as records | **New** |

## 6. Recommended architecture

### 6.1 Objectives

[D] An objective is a question, a cohort, and what each member needs before the answer is supported.

```toml
[[objective]]
id       = "what-each-new-law-changed"
question = "What did each bill sent to the governor change in the Code?"
cohort   = 'bill[stage=sent-to-governor]'
as_of    = 2026-12-31
priority = 1

[[objective.requires]]
name = "a bill version"
met  = 'bill-version -version-of-> bill'

[[objective.requires]]
name = "at least one recorded change"
met  = 'code-change -made-by-> bill-version -version-of-> bill'
```

Each `met` query returns members of the cohort's class. The gap is a set difference, so nothing is stored
and nothing drifts. This already works by hand in Ohio [M]:

| Query | Result |
|---|---:|
| `bill[stage=sent-to-governor, #^version-of=0]` | 50 of 53 |
| `bill[stage=enacted, #^version-of=0]` | 23 of 26 |
| `bill[stage=effective, #^version-of=0]` | 99 of 103 |

Rules that keep it honest:

- **Exceptions name a decision record**, as `[due.declined]` does.
- **Structure is not support.** The report says "structurally complete". Only an audit sample supports a
  claim about correctness.
- **A subject set can come from a computed file.** Requiring that every section a bill names is modeled
  needs this. It is a second step, not part of the first version.
- **No objective is a valid state.** Conceptual corpora may never declare one.

### 6.2 The frontier in `cycle`

[D] Add a third actor, `Agent`: research a mandate permits, landing on a phase branch. `cycle` lists
unmet objective members after owed items, ranked by priority and then by how many members each unblocks.
Readers that do not know the new kind must treat it as a person's act, the existing rule for a missing
kind.

### 6.3 Mandates

[D] A mandate is a decision record the elector signs once.

```yaml
id: mandate-2027-01
mandate:
  objectives: [what-each-new-law-changed]
  may_settle: [Extraction, Investigation]
  may_push: false
  decisions: queue
  stop_when: { queued_decisions: 10, rounds: 40, gate: red }
  expires: 2027-01-31
```

- **Settling.** `phase settle --merge` already writes only a merge it has checked. The change is that a
  person may decide in advance, within bounds. That amends PHASES.md and needs checking against
  Article V, so it deserves its own RFC.
- **The decision queue.** Give decision records a `proposed` state with options, a recommendation and
  what each blocks. Affected facts stay in prose until the ruling. The elector rules in one sitting.
- **What it never covers.** Pushing, spending, publishing, changing the ontology and widening scope stay
  with the person unless named.
- **Continuing.** `yidam hook stop` reports today. With a live mandate and work left, it could ask the
  host to continue. This is opt-in and must stop on no progress. Host support needs checking [H].

### 6.4 Bootstrap

[D] Change two things and keep the seed default.

- **Step 2** asks which question must be answerable first, and what may proceed without asking.
- **Step 9** replaces "Continue?" with the mandate, then starts the first objective.

Add one instruction to extraction: **list every field the source carries, and record which were left
out and why.** That would have caught the Ohio gap.

### 6.5 The legislative case

**What was available on import day** [M]:

| From the LIS records of 17 November | Count |
|---|---:|
| House and Senate bills | 1,534 |
| Bills naming at least one section | 1,480 |
| Distinct sections named | 9,873 |
| Sections named by two or more bills | 3,663 |

The scan misses some five-digit section numbers, so these run slightly low.

**Current state.** The `coverage` clock reports 1,566 of 1,566 measures covered and 0 missing, while
1,541 of the 1,570 bill nodes have no version [M]. That is true of the list and easy to read as finished.

| Need | Approach |
|---|---|
| Bill inventory | Done. Keep the clock |
| Bill-to-section index | Compute it from long titles into `.yidam/computed/`. About 17,500 pairs should not become nodes |
| Law enacted this session | First cohort: 180 bills, 177 naming 4,244 sections, or 2,750 without HB 96 |
| Text in force | Fetch only the sections a cohort names, each with its effective date |
| Prior text | Read each bill's marked-up version. The corpus's own catalog notes that struck and underlined text shows old and new law, and that its PDF extraction loses both |
| Awaiting commencement | Compare signature and effective dates in the same records. 26 signed bills take effect after today |
| Older history | Only when a question needs it |
| Dependencies | Build the declared `section-collision` calculator, which has no `run`. 2,068 sections in the new-law cohort are also named by another bill in the session |
| Changes during catch-up | Diff successive LIS snapshots. Four are already in the vault |

The ontology needs one decision first. `code-section` means the section "as currently in force", with one
text. That cannot hold a pending wording beside the current one. The rulebook example's split between a
rule and its wordings can.

**Full import, demand-driven or hybrid?** Hybrid. Index everything cheaply, hold text for the cohort, and
write nodes only where someone has analysed the change.

**Knowing what it does not know.** Before answering about a bill, compare sections named with sections
modeled, and check each text's date. For HB 96 the honest answer is "5 of 2,384 sections examined". The
draft `evidence` tool in RFC-0098 is the natural place to return that.

### 6.6 Other domains

| Corpus type | Cohort can be listed? | What governs |
|---|---|---|
| Regulatory compliance | Yes | Closest to legislation. Effective dates and jurisdiction |
| Software inventory | Yes, by machine | Extraction does nearly everything. Few human decisions |
| Budgets and finance | Yes, by period | Completing series, as open issue #578 describes. Reconcile totals |
| Scientific literature | Partly | Search protocol, access to papers, saturation |
| Genealogy, history | Partly | Conflicting evidence. "Not in the record" is a valid end |
| Environmental monitoring | Yes, by station and period | Freshness and gaps. Data mostly stays outside the graph |
| Conceptual research | No | No coverage target. Use questions answered and a budget |

Objectives, mandates and the decision queue are common to all. Baselines, completeness tests and stopping
rules belong to the domain.

## 7. The operator's experience

**First conversation.** The operator settles five things: the purpose, the first question that must be
answerable, the authoritative sources, what may land without asking, and the budget.

**First session.** Genesis is a checkpoint and work continues. The agent proves one answer end to end,
lists every field its main source carries, and then works the first cohort. The session ends on budget,
an empty frontier or a full decision queue. It has no node target.

| The person decides | The agent decides |
|---|---|
| Purpose, scope, exclusions | Order within an objective |
| Which source wins a conflict | Which lead to follow |
| Ontology changes, in batches | Phase boundaries and names |
| Publishing, spending, pushing | Settling a phase that passes its checks |
| Accepting an exception | Retrying, or skipping a blocked item |

**After an interruption.** The next session reads the mandate, the frontier and the branches in flight.
All three come from the repository, so "continue" is enough.

**Parallel work.** One agent owns an objective or a disjoint slice. Ontology changes go through the
queue. One agent settles.

**The report.**

> **What each new law changed:** 31 of 53 structurally complete, 4 blocked on a missing text,
> 18 not started. Audit: 10 comparisons checked, 1 corrected.
> **This run:** 12 phases, 9 completed, 2 new arrivals. 40% of budget used.
> **Waiting for you:** 6 decisions, 14 items blocked behind them.

**Useful or mature?** A corpus is *useful* for a question once one member passes its requirements and an
audit. It is *mature* for that question once the frontier is empty or excepted, sources are fresh, and
arrivals clear within budget. Neither word applies to the corpus as a whole.

## 8. Roadmap

Ordered by evidence gained for the effort. Each step can stop the next.

| # | Step | Size | Continue if |
|---|---|---|---|
| 0 | **Save the transcript evidence.** Commit a script that writes counts only. Earliest history found is 19 November, and #1438 reports earlier pruning | Small | Always |
| 1 | **Compute the Ohio bill-to-section index.** Downstream only | Small | It yields a usable priority list |
| 2 | **Pilot the X prompt in three other corpora**, generalized, with tracked decisions. No CLI change | Small | Turns per phase at least halve and audited errors do not rise |
| 3 | **Objectives and frontier** in `due` and `cycle` | Medium | Pilots still ask "what's next?" |
| 4 | **Mandate and proposed decisions** | Medium | Step 2 passes |
| 5 | **Stop-hook continuation** | Small | Agents still stop early under a mandate |
| 6 | **Bootstrap steps 2 and 9**, and the field-listing rule | Small | Steps 3 and 4 have settled names |
| 7 | **Ohio Code source pack** | Medium | Step 1 shows demand in more than one corpus |
| 8 | Parallel agents, shared baseline corpora | Large | Throughput is the limit, not authority |

## 9. Evaluation framework

**Primary measure:** operator turns per objective member completed, with continue, land, choose and
direct counted apart.
**Guardrail:** error rate in a blind audit of `[verified]` claims against their cited sources.
Neither counts without the other.

| Measure | Now, from history | Needs instrumentation |
|---|---|---|
| Turns by kind, restarts, compactions | Transcripts | |
| Agent time and waiting time | Transcripts, roughly | |
| Objective completion over time | `query --between` | |
| Ontology churn, reversals | Git | |
| Arrivals against completions | Git and catalog snapshots | |
| Time to first supported answer | | Fixed question set |
| Human minutes | | Observed sessions |
| Evidence quality | | Blind audit sample |
| Cost per supported finding | Partly, from transcript cost records | Audit results |
| False claims of completeness | | Answer key |
| Recovery and duplicate work | | Injected interruptions |

Waiting time needs care. Sessions run in parallel and people sleep, so I do not quote a total.

**Design.**

1. **Interrupted time series** across real corpora as each adopts a change. Cheapest and most realistic.
2. **Factorial trial** from one frozen genesis with archived sources: objective on or off, mandate on or
   off. Run a few repeats first to learn the variance, then choose the number of runs.
3. **Seed size last**, and only if the first two leave a gap.

Include a bulk import, a late urgent arrival, an item with no relevant change, conflicting editions, a
mid-run interruption, and a source field that is easy to drop. Fix thresholds and the answer key first.

**What would prove me wrong.** Larger seeds alone cut turns per completed member. Or mandates cut turns
while audited errors rise. Or operators rule against recommendations often once decisions are batched.

## 10. Recommended revisions to RFC-0101

**Split it.**

| Document | Content |
|---|---|
| **RFC-0101, rewritten** | "A corpus declares what it must be able to answer": objectives, frontier, the `Agent` act, reporting |
| **A second RFC** | "An elector authorizes a run in advance": mandates, settling, decision queue, continuation |
| **An ordinary bootstrap change** | Steps 2 and 9, after both settle |
| **A downstream issue** | The Ohio index, baseline text and wording split |

**In the rewrite:**

- Open with operator turns, not node growth. Cite #1438, #1443, #1444, #2406 and #2421.
- Delete the cohort-derived `corpus_depth` and the doubled-seed control from the proposal.
- Replace `docs/catch-up.md` with the derived frontier.
- Correct the evidence note: turns can be measured locally, and "a path to a section" is not a comparison.
- Replace fixed ratios and the two-check rule with values the corpus declares.
- Keep section 2, but move the legislative detail into the statute walkthrough.

## 11. Findings nobody had raised

1. **The missing links were already in hand.** The largest reported gap in the motivating case was a
   dropped field, not weeks of research.
2. **A green coverage clock can mislead.** Ohio reads 0 missing with 98% of bills lacking a version.
3. **The operator already built the solution.** X's prompt is a working prototype of a mandate, a
   decision queue and a stopping rule. It is untracked, so no other corpus can benefit.
4. **Decision provenance is leaking.** X's rejected options sit outside git, which yidam exists to prevent.
5. **Near-total agreement has two readings.** Either the recommendations are good or they are being
   rubber-stamped. Audit a sample before relaxing anything.
6. **Agreement is not oversight.** A mandate must buy back attention for auditing, or it will simply
   produce unsupervised growth faster.
7. **The evidence is disappearing.** Transcripts are pruned, and most of these corpora have already lost
   their first weeks.

## Method and limits

- **Transcripts.** Messages whose recorded origin is human, deduplicated by time and text. A turn counts
  as "offered" when it starts with the label of a button in the preceding wrap-up. Buttons are the only
  options matched, so offered turns are undercounted.
- **Classification** is by keyword rules and was checked by sampling, not by a second reader.
- **Phase counts** are `phase:` merge commits within a session's time span, so a parallel session's
  merges could be included.
- **Section counts** are pattern matches on long titles, combined over all versions of a bill except
  where a cohort is given, which uses the latest version.
- **Not measured:** evidence quality, human minutes, cost, and anything about other operators.
- **Privacy.** Transcripts were read locally and only counts are reported here.
