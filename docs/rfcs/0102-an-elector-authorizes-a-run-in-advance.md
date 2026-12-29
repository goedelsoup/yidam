# RFC-0102 — An elector authorizes a run in advance

- **Status:** Draft
- **Commands:** `mandate grant`, `mandate status`, `mandate audit`
- **Track:** I85
- **Relates to:**
  - RFC-0101 (objectives). It names the work. This says who may land it.
  - RFC-0103 (claim review), which proposes a page where a person could do the reading §5 asks for.
  - #1438 and its decisions of 2026-11-04. The first let `phase settle` write a merge once a person
    has decided. §3 lets the person decide earlier.
  - #1452 (`phase settle --merge`), whose checks and author this keeps.
  - #2406 (run budgets) and #2421 (the ledger of acts). §6 reads both.
  - RFC-0078 §8, proposed for #2923 (the agents a commit names). §2 reads the same line.
  - RFC-0091 (a claim may rest on a decision record). It is why §4 keeps an undecided record
    out of that directory.
  - RFC-0012, which divides weight from record. A mandate gives an agent's work no weight.
- **Versioning layers touched:**
  - **The bump.** None while this is a Draft. Minor, when built.
  - **Prelude.** `PHASES.md` changes one rule (§3). `directories.md` gains the mandate and the
    proposed record. The constitution does not change.
  - **CLI.** A `mandate` group. `phase settle --merge` gains a refusal under a mandate, and
    `hook stop` gains one answer, off by default.
  - **Decision records.** A record may carry `mandate:` or `audits:`. No existing record changes
    meaning.
  - **Reports.** One new report. `cycle` carries the live mandate and the count of proposed
    decisions.
  - **Template.** One directory, `.yidam/decisions/proposed/`, and one permission rule in the
    scaffolded `.claude/settings.json`.
  - **Plugin.** `running-a-round` reads the mandate.
  - **MCP contract.** Minor, for `cycle`. Granting is never a tool.
  - **Class schema, node files, SDK parity functions, bundle, index.** None.
- **Downstream reference case:**
  - One unpublished corpus whose operator wrote the prototype by hand. The Problem section measures
    it.

## Summary

A person may authorize a body of research once. The authorization is a decision record called a
**mandate**. It names the objectives, the kinds of phase that may land, the limits and an end date.

Inside those bounds an agent may land its own finished phases. When it meets a choice that is not
its to make, it writes the choice down with its options and carries on with other work. The person
rules on the queue in one sitting, and then checks a sample of what landed.

**A mandate never covers a push, a change to the ontology or a resolution between electors.**

## Problem

### Landing is a quarter of what a person types

Of 1,347 messages people sent in 83 sessions over 14 corpora, 25% were "push", "merge" or "open a
pull request". Another 31% picked an option the agent had written. RFC-0101 gives the full table
and the [review](../research/rfc-0101-review.md) gives the method.

`phase settle --merge` made each landing one command, but a person still has to ask for each one.
Nothing in yidam can say "land the ones that pass until Friday".

### One operator built the answer

On 2026-12-15 the operator of one corpus had an agent write a standing prompt. It said to run rounds
without stopping, merge each one, never push, write down design decisions instead of asking, and stop at
ten of them.

| | Before | After |
|---|---:|---:|
| Messages from the operator | 228 | 99 |
| Phases merged | 274 | 451 |
| Messages per merged phase | 0.83 | 0.22 |

**This is promising, not proven.** It is one corpus, before and after, and it was maturing. Nobody
measured whether the evidence was as good. In the week after, without the prompt, the figure rose to
1.79.

### What the prototype lacks

- **It is in no history.** The prompt is an untracked file. No commit says that a person authorized
  451 merges, or on what terms.
- **Its decision log is not either.** It holds 226 decisions in 6,694 lines in one checkout.
  Accepted ones became records. The options turned down, and why, exist nowhere else.
- **It checks nothing.** The limits are sentences the agent is asked to follow.
- **It buys no attention back.** Of 203 decisions with a recorded ruling, 199 were ruled as
  recommended. That can mean good recommendations or a rubber stamp, and nothing there tells which.

The last matters most. Removing the stops without adding a check would only grow the corpus faster
with nobody reading it.

## Proposal

### 1. The record

A mandate is a decision record, in `.yidam/decisions/`, with one more block.

```yaml
id: mandate-2027-01
summary: Work through the new-law objective until the end of January.
context: |
  50 of 53 bills sent to the governor have no recorded version.
decision: |
  Extraction and investigation phases may land without asking.
rationale: |
  The work is repetitive, and each phase is checked before it lands.
mandate:
  objectives: [what-each-new-law-changed]
  phases: [Extraction, Investigation]
  until: 2027-01-31
  stop_at:
    rounds: 40
    proposed: 10
  audit: 10
```

| Key | Meaning |
|---|---|
| `objectives` | The objectives it covers, by id |
| `scope` | Instead of `objectives`: one sentence. For a corpus that declares none |
| `phases` | The phase types that may land. Required, with no "all" |
| `until` | Its last day. Required |
| `stop_at` | Optional caps: `rounds`, `minutes` and `proposed`. `proposed` defaults to 10 |
| `audit` | How many claims a person checks at the end (§5). Default 10 |

One mandate is live at a time on a baseline. Two would leave a merge unable to say which allowed it.

A mandate ends on its date. To end one early, commit a record that names it under `supersedes:`,
which is what that key already means.

A mandate written with `scope` is checked by everything below except the subject matter. Nothing
can test a sentence, and `mandate status` says so.

### 2. Who grants it

**An agent may draft a mandate. A person grants it.** An agent that could write its own would have
no limits.

`yidam mandate grant <id>` commits the drafted record under the person's name. `mandate status`
honours a record only when all of these hold:

- it is committed on the baseline, and the checkout's copy matches;
- the commit that wrote its `mandate:` block touches no other file;
- that commit names no agent and no tool, by the reading RFC-0078 §8 proposes.

**This prevents a mistake. It does not prove who typed the command.** In the 22 corpora #2923
measured, 95% of commits to class files name an agent, so an ordinary agent session would leave the
line and fail the test. A session that leaves it out would pass. Git cannot tell a person from a
program with the person's keys.

So the scaffold adds a second barrier where the host can enforce one. `.claude/settings.json` gains
a `deny` rule for `yidam mandate grant`. The person runs it in their own terminal.

### 3. What it permits

It changes one sentence of [PHASES.md](../../yidam/prelude/PHASES.md):

> A person decides a phase is finished, then runs them or has `--merge` write one merge

It becomes: a person decides a phase is finished, **or has decided in a mandate which phases may
land**.

Under a live mandate, `phase settle --merge` lands a phase when everything it checks today passes,
and also:

| Check | Why |
|---|---|
| The phase was opened after the grant, and its record names the mandate | Older work was not what the person had in view |
| Its declared type is in `phases` | |
| `lint` and `graph-check` pass at the phase's tip | A person who lands a red phase can see that it is red |
| It changes no class file | An ontology change is a decision (§4) |
| It changes no existing decision record, and adds none outside `proposed/` | |
| It changes no other file that governs the run: `objectives.yml`, `config.toml`, the lint baseline, the constitution, `.claude/`, the vendored prelude | A phase must not widen what it is judged by |

A phase that fails one of these stays on its branch, and a person may land it as they do now. The
mandate only ever adds a way to land.

**The merge says so.** It carries a trailer, `Mandate: mandate-2027-01`. `git log --grep` then
lists everything that landed without a person looking, which is the first thing a later reader
will want.

**What `cycle` shows.** A phase in flight that the mandate covers becomes an `agent` act, "land it".
The other acts keep the kinds RFC-0101 gives them.

### 4. A choice that is not the agent's

An agent that needs a new class, property, value or edge, or a ruling between two sources, writes a
**proposed decision** in `.yidam/decisions/proposed/`:

```yaml
id: a-wording-is-its-own-class
summary: Should a section's text and the section be one class or two?
context: |
  A section can have a wording in force and another awaiting commencement.
raised_by:
  - code-section/3313-48
options:
  - id: two-classes
    what: A section, and a dated wording of it, as the rulebook example does.
    cost: Every section already recorded needs a wording node.
  - id: dates-on-the-section
    what: Keep one node, with a list of dated texts.
    cost: An edge cannot point at one wording.
recommends: two-classes
blocks:
  - what-each-new-law-changed
meanwhile: Pending text is described in prose on the bill.
```

**Then it carries on** with work the choice does not block. `cycle` prints how many are waiting and
what each blocks.

**It is not a decision yet, so it does not live among them.** RFC-0091 lets a `[verified]` claim rest
on a decision record. An undecided one in the same directory could support a claim nobody ruled on.
yidam reads only the top level of `decisions/`, so a binary that predates this ignores the
subdirectory.

**A ruling moves the file up.** The record keeps its options and gains a `decision:` and a
`rationale:`, in a `decide:` commit. An option turned down stays in it, with its cost. A proposal
the person declines outright moves up too, with that as the decision. So the queue empties, and
nothing is lost.

An agent may write that commit once the person has ruled in the session, as it does today. It may
not rule.

### 5. The audit

**A mandate trades a glance at every merge for a real look at a few claims.** Without the second
half it should not be granted.

`yidam mandate audit <id>` draws a sample of the claims that landed under the mandate, tagged
`[verified]`. For each it prints the claim, the node and the source it cites. The draw is computed
from the mandate's id and the last merge under it, so it is the same for everyone and nobody picks
it.

The person reads each claim against its source and commits the result:

```yaml
id: audit-mandate-2027-01
summary: Ten claims read against their sources. One was wrong.
audits: mandate-2027-01
findings:
  - node: bill-version/hb-96-as-enrolled
    claim: The section takes effect on the ninetieth day.
    held: false
    note: The act names a date. Corrected in the commit beside this one.
```

**An unread sample blocks the next grant.** `mandate grant` refuses while the last mandate landed
something and has no audit. That is the only friction this RFC adds, and it is on purpose.

An agent may fetch the sources and lay them side by side. It may not say whether a claim held.

Ten claims find a high error rate and miss a low one. If one claim in ten is wrong, a sample of ten
misses it 35% of the time. The number is the person's to raise.

### 6. When it stops

`yidam mandate status` answers one question for the skill and for the hook: may this run go on? It
says no when any of these is true:

- the mandate is past its date, superseded or not honoured;
- a gate is red and no `tool` act repairs it;
- a cap in `stop_at`, or a budget the runner set (#2406), is spent. The tighter one wins;
- `proposed` is reached, or every remaining objective act is blocked by a proposed decision;
- three phases in a row landed with no change in any objective it covers.

The last catches an agent that is busy and getting nowhere. It cannot be checked for a mandate that
uses `scope`.

The skill then hands back: what landed, each objective before and after, the decisions waiting and
the command for the audit.

**Nothing is pushed.** The hand-back prints the push. One push at the end replaces one per phase,
and publishing stays a person's act.

### 7. Continuing after a turn ends

An agent often stops while its mandate still has work. A host can be told to go on. Claude Code's
`Stop` hook may answer `"decision": "block"` with a reason, and Antigravity's has an equivalent.

`yidam hook stop` deliberately does not do this. The proposal is to let it, **off by default**, with
`continue: true` in the mandate. It answers only when:

- `mandate status` says the run may go on;
- the repository has changed since the last time the hook answered this way;
- no background task is running, in a host that reports them.

The second rule replaces the check on `stop_hook_active` for this one case, and it is what prevents
a loop. Claude Code has a limit of its own: it ends the turn after eight continuations in a row with
no tool call.

**The hook still never fails the session.** Anything it cannot read means it says nothing, and the
turn ends.

This is the last step of the roadmap. A better instruction may be enough: in the prototype, the
median run rose from 3 minutes to 26 with no hook at all.

## Against the constitution

- **Article II (equality).** A mandate grants an agent nothing it can use against another position.
- **Article III (provenance).** Improved. The terms, the merges made under them, the options turned
  down and the audit are all commits.
- **Article V (scope).** The merge introduces nothing, as today. It refuses to merge what it would
  have to resolve. In a collective repository a mandate covers the grantor's own `ma/<name>` only. It never
  covers a resolution.
- **Article VI (minimal authority).** It is bounded by type, subject, count and date, with no way to
  write "everything".

**Deciding stays with a person.** What moves is when. The person rules on a kind of phase before it
exists, and not on each one after. That is a real loss of oversight. The table in §3 bounds it and
§5 pays some of it back.

## What this does not touch

- **`propose` and `cluster`.** A proposal branch lands as it does now, and no mandate covers one.
- **Pull requests.** A repository that settles through them keeps doing so. The mandate applies to
  `phase settle --merge`.
- **Spending.** A mandate caps rounds and minutes. Money belongs to the host.
- **Several agents at once.** One run settles onto a baseline at a time.

## Migration & compatibility

Additive. With no mandate, every command behaves as before.

An older binary reads a mandate as an ordinary decision record and ignores the block. Its
`phase settle --merge` still works when a person runs it.

The `PHASES.md` change reaches a corpus when it moves its pin. The upgrade note quotes the old
sentence and the new one.

## Alternatives considered

- **A setting in `config.toml`.** It has no argument, no end date and no author. An authorization
  needs all three.
- **The prompt, shipped as a template.** Cheapest, and step 0 of the roadmap. It leaves no record
  and enforces nothing.
- **Let an agent land any phase that passes the gates.** The gates read structure. They cannot see a
  wrong claim with a good citation.
- **Allow pushing.** Declined for the first version. A local merge can be reviewed and undone in
  private. A push cannot.
- **Undecided records in `decisions/`, marked `state: proposed`.** Every older reader would take one
  for a ruling.
- **An open question node for each choice.** It would put questions about the ontology in the graph
  beside questions about the subject.
- **Require a signed grant.** Stronger where a person signs by hand with a key the agent cannot use.
  Many machines sign every commit, and there it proves nothing. Open question 2.

## Roadmap

0. **[Pilot the prompt](../research/unattended-rounds/README.md), with no code**, in three other
   corpora. Audit 40 claims from each arm in each corpus, without telling the reader which is which.
   **Go on only if messages per merged phase at least halve and the audit shows no rise in errors.**
   Two corpora have run so far. Messages per phase fell in both, and the audit found no rise in
   errors. In neither did a person read the claims against their sources, so the third corpus has to
   settle it.
1. **Proposed decisions.** Useful with no mandate.
2. **The mandate, the settle checks and the audit.** These ship together. The first without the last
   is what this RFC argues against.
3. **Continuing from the hook.** Only if agents still stop early under a mandate.

## Falsifier

- The pilot's audits find more errors in work landed without a person looking. Then the looking did
  something, and this RFC is withdrawn or narrowed to the phase types where it did not.
- Messages per phase fall and time to a completed objective does not. Then the turns were not what
  was slow.
- People rule against recommendations far more often once decisions come in batches. Then agreement
  under interruption was fatigue, and the queue is worth more than the mandate.
- Audits are committed with every claim held, minutes after the draw. Then the audit is a formality
  too.

## Open questions

1. **Does a repository's own check join the list in §3?** The prototype ran its full CI before each
   merge. A mandate could name a command, and then a committed file decides what a settle runs.
   Recommended: yes, limited to a task the repository already declares.
2. **Should a grant require a trusted signature where one is configured?** RFC-0078 §6 says what a
   signature does and does not show.
3. **Is `[verified]` the right thing to sample?** An `[inference]` has no source to check it against,
   and a missing fact is not a claim at all. An omission needs an answer key.
4. **How large should the sample be?** Ten is what a person will read in one sitting, and not a
   statistical choice. It could grow with the number of phases landed.
5. **What if a person lands a phase during a run?** The merge has no trailer, and the audit leaves it
   out. That seems right. It should be tested.
6. **Should `three phases in a row` be a key?** It is a guess, and the pilot should replace it.
