# RFC-0020 — Proposing what a finding already says (`yidam propose`)

- **Status:** Implemented
- **Commands:** `propose`
- **Track:** I15
- **Relates to:**
  - RFC-0019 (whose movement questions this carries into commits)
  - RFC-0008 (the strict reading of Article V this depends on)
  - RFC-0009 (the resolution authority this must stay below)
  - RFC-0001 (the report contract the run emits on)
  - RFC-0003 (the light binary this must run in)
  - RFC-0015 (the epistemic log these commits join)
- **Versioning layers touched:** tooling (`yidam` CLI) / template (`prelude/GRAPH.md` gains a
  ref namespace and one rule; `.yidam/config.toml` gains one declaration) — **no parity-surface
  change and no MCP contract change**; see [What this does not touch](#what-this-does-not-touch)
- **Downstream reference case:** Project BOSC (watermark-directory)
- **Parent epic:** #252 (E4) — this RFC precedes #269, and the proposal halves of #270 and
  #271 are built against it

> **Amended 2026-09-04, by [RFC-0029](0029-write-tier.md).** "What this does not touch" declines
> an MCP `propose` tool: *"an agent that could call `propose` over MCP would be a tool proposing
> to a tool, and the whole design turns on a person reading the branch."* The decline is
> **amended, not overridden**, because the calculus changed after it was written. RFC-0026's run
> invariant — a run authors operational commits directly, every epistemic commit goes to a
> proposal branch, and nothing merges itself — enforces the person-reads-the-branch property on
> the commits themselves, mechanically (`classify_commit` over a run's commits), rather than by
> keeping the transport a shell; and RFC-0029's identity gate ensures a write-capable declaration
> exists only where a git author does, so the caller is never "a tool" with nobody behind it.
> What lapses is only the inference that the transport must therefore stay shell-only. The clause
> this section actually protects — a person reading the branch, nothing merging itself — stands
> in full and is restated by RFC-0029 §3.

> **Amended 2026-12-06, by [RFC-0088](0088-a-reader-records-a-doubt.md) (#2304).** The carriage
> rule below says a commit body must contain *the finding's* `detail` verbatim. The MCP `doubt`
> tool carries a second thing under the same rule: **a reader's words about one node, as they
> were given.** The tool still composes nothing. It quotes, and `Proposal::carries` checks the
> quote as it checks a finding's. The licence sentence further down, *"a finding gates, or a
> declaration invites the question"*, is read for this case by the repository owner: a corpus
> that serves the `act` tier has invited a reader's question. No finding gates one. The record
> is a finding record on the doubted node, with the check name `reader-doubt`, and `propose`
> never drafts a `close` for it. The three acts of `yidam propose` are unchanged, and so is
> everything this RFC forbids a tool: no new node, no edge, no retag.

> **Amended 2026-12-22, by [RFC-0096](0096-the-ontology-is-revised-in-a-dialogue.md) (#2134).**
> A fourth act: `revise` adds one declaration to a class, from a row of `yidam fit`. The licence is
> this RFC's own, a declaration the corpus wrote (`[propose] revise_class_after`), and
> `Proposal::carries` checks the quoted row as it checks a finding. "No edges" below reads as no
> link between nodes. A tool still never revises a node.

> **Amended 2026-12-23 (#2537).** A reviewer has two commands and a record, where this RFC gave
> them bare git. [What a reviewer does](#what-a-reviewer-does) is the new section. Deleting the
> branch is still how a proposal is dropped, and it is no longer how a draft is refused.

> **Amended 2026-12-23 (#1909).** `open` has a second source: a gap that recorded calls keep
> hitting. [A question raised from usage](#a-question-raised-from-usage) is the new section. The
> four acts are unchanged, and so is what this RFC forbids a tool.

## Summary

Every gate this repository ships names a task and hands it to a human who may never come
back. `docs/post-genesis-measurement.md` measured which norms survive that handoff and which
do not, and the rule it landed on is the reason E4 exists: **a norm holds when something
echoes it back inside the act, and decays after it.**

The obvious conclusion — *let the tool make the edit* — is the wrong one, and checking #269's
four proposal rows against the code is what shows it. Of the four, **one survives as written,
one has to become a different verb, and two propose acts the corpus has no finding for and no
authority to take.** The corrections are this RFC's design.

What survives is a smaller command than #269 imagines and a better-founded one. `propose`
does not fix findings. It **carries** them: a finding already phrased as a question becomes an
`open:` commit, a node the corpus itself declared over-collected becomes a `withdraw:` commit,
and a question `propose` opened becomes a `close:` commit once its finding stops gating. Three
acts, each of which asserts nothing that was not already asserted by the finding or by the
corpus's own declarations.

The test that decides all three is not new. `prelude/GRAPH.md` already licenses exactly one
epistemic commit written outside a resolution event, and licenses it on exactly this ground:

> It is carriage and not synthesis, which is what makes it legal outside a resolution event.
> — [`GRAPH.md:746`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/prelude/GRAPH.md#L746), on `transport`

The reason sits in the evidence beside it: *"`transport` is legal outside a resolution event
because Article V confines synthesis to resolutions, and copying a file verbatim introduces no
node, edge or claim that its author did not hold"*
([`GRAPH.evidence.md:549-551`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/prelude/GRAPH.evidence.md#L549-L551)).

`propose` inherits that test and this RFC makes it mechanical: **a proposal's commit body must
contain the finding's own words, verbatim.** That is the constitutional rule expressed as
something a golden fixture can check.

## Problem

### The finding a human never comes back for

The measurement is already in the repository and is not re-argued here. The commit vocabulary
held across 201 commits in one derived repository because the verb is chosen *during* the act
and `lint --commits` echoes it back. Orphan discipline lost, in the same repositories under
the same prelude, because nothing echoes.

A report is not reviewable. A branch of commits is: it can be merged, amended, or deleted, and
each of those is a decision that leaves a trace.

### The four proposals, checked against the code

#### 1. `orphan-in` past its residence threshold — the only row that survives, and not in the form given

#269 proposes: *link it from the node the ontology says should cite it, or propose deletion.*
Three corrections, each measured.

**(a) The ontology names a class, not a node.** `ClassEdge` carries `relationship`, `target`
and `direction` ([`class.rs:76-85`](https://github.com/goedelsoup/yidam/blob/94cea0921be4512b1274ad70456ca8b6770e672c/yidam/cli/src/corpus/class.rs#L76-L85)), and
`target` is *"the class at the other end"*. So for an orphaned node the ontology narrows the
candidates to a set of classes, and every instance of those classes is equally licensed.

Measured on the worked example. `examples/streamflow` holds eight nodes — four `concept`, two
`gage`, two `reach` — and three classes declare an edge whose target is `concept`:
`concept.refines`, `gage.sources-from`, `reach.exhibits`. For an orphaned `concept`, the
licensed candidates are therefore **the other three concepts, both gages and both reaches:
seven candidate edges in an eight-node corpus.** The ontology has narrowed the choice to *any
node but this one.*

Picking one is choosing which node asserts a relationship it does not currently assert. That
is authoring an edge, and an edge is a claim.

**(b) In the worked example the check cannot fire at all.** `is_source_class` reads only the
class's *own* edge list, and is true when that list is non-empty and holds no `direction: in`
entry ([`class.rs:107-114`](https://github.com/goedelsoup/yidam/blob/94cea0921be4512b1274ad70456ca8b6770e672c/yidam/cli/src/corpus/class.rs#L107-L114)). Every class in
`examples/streamflow` declares outbound edges only, so all three derive as source classes and
every instance is exempt.

Verified by construction. Removing all three inbound links to
`.yidam/corpus/concept/low-flow.yml` and running `lint` reports **`0 finding(s)`**. Appending a
single `direction: in` declaration to `concept.ont.yml` and re-running the same corpus reports:

```text
INFO [orphan-in] Node nothing points to — 1 finding(s)
  .yidam/corpus/concept/low-flow.yml: nothing links to this node — uncited since 2026-08-26, 2 commit(s)
```

The corpus did not change between those two runs; one line of the ontology did. `gage` already
declared `sources-from → concept, direction: out` — the same relationship, stated from the
authoring end — and nothing reads it that way. This is E1's own thesis one field short of
where it stopped: *the ontology already knows things the tooling never asks it.* It is a
defect in #255's derivation rather than in this RFC's scope, and is filed as **#336**; but
`propose`'s flagship row depends on a check that is silent in the corpus yidam ships to teach
people what good looks like, and that has to be said here.

**(c) `orphan-in` is the only check that carries an age.** `Violation::age` is `None` for every
finding except those `date_orphans` decorates
([`date_orphans`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/lint/mod.rs#L1201-L1237),
[`Violation::age`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/lint/model.rs#L100)). "Past its residence threshold" is
therefore well-defined for exactly one check today. That is not a problem to fix here — it is a
bound on how much of the corpus `propose` can speak about, and the command should say so rather
than imply generality it does not have.

#### 2. A claim whose catalog source moved — the finding does not exist, and its nearest relative refuses the retag on purpose

#269 proposes: *retag, with the demotion recorded in the message.*

**Nothing detects a catalog source moving.** A catalog entry records `location` (a list of
`url` / `url_template` values), `obtained:` and an optional `used-by:` list. There is no fetch,
no hash of what was fetched, and no TTL — the TTL is #271, unbuilt. The three catalog checks
(`catalog-uncited`, `catalog-unobtained-but-cited`, `catalog-used-by-drift`) check the
catalog's own bookkeeping against the corpus's citations. None of them looks upstream, and
`doctor` is constitutionally barred from doing so.

**And the built machinery for this exact case deliberately does not retag.** E3 shipped it one
epic ago for dependency citations: `citations::moved` compares two surveys and emits a
`Movement` whose payload is a *question* —
`/// Phrased as a question, deliberately. The answer is a person's.` ([`Movement`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/lint/citations.rs#L891-L903)).
The renderer is explicit about the temptation it is refusing
([`render_movements`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/lint/citations.rs#L1013-L1019)):

```text
3 question(s) opened by this update — nothing was changed, and no claim was re-tagged:
```

> **Questions, and a sentence saying nothing was changed.** The temptation on a report like
> this is a summary line that reads like a verdict — *3 claims weakened* — and that is precisely
> the synthesis this must not perform.

Row 2 as written would reverse that, for the weaker case: E3 could at least *see* the far side
move, and still declined to say what it meant. A catalog source cannot even be seen to move.

The correction is not to abandon the row but to notice that E3 already produced the right
artifact and stopped one step short of making it durable. **A `Movement.question` is exactly
what an `open:` commit records.** Row 2 becomes an `open:`, not a `revise:`, and #270's demotion
and #271's expiry both collapse into the same act.

#### 3. A question whose answer already landed — deciding that is the resolution event

`claims::is_open_question` finds open questions (renamed by RFC-0037 to
[`has_open_claim`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/claims/open.rs#L64)). Nothing finds answers, and
nothing could: an open question in this corpus is a paragraph of prose tagged `[open]`, and
deciding that some later paragraph answers it is a judgment about content.

`.yidam/decisions/` records decisions, but matching a decision to a question is the same
judgment wearing a filename. Article V is unambiguous that this belongs to a resolution event,
and `cmd/sangha.rs` already treats the read-only limit as constitutional rather than
convenient ([`sangha.rs:14-16`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/sangha.rs#L14-L16)).

The row does not survive as stated. What survives is a strictly narrower thing that is not a
judgment at all, and it is the closing half of this design: **`propose` may close a question
`propose` itself opened, when the finding that prompted it no longer holds.** It never closes a
human's question. See [The three acts](#the-three-acts).

#### 4. An oversized node — no finding, and a split authors nodes

There is no oversized-node check. `[lint]` in `.yidam/config.toml` declares exactly one field,
`escalate_after` ([`config.rs:25-43`](https://github.com/goedelsoup/yidam/blob/52e299289ac5fc4663f8a2a6f72c4c71d6133753/yidam/cli/src/config.rs#L25-L43)), and no check in
`checks.rs` measures a node's length.

Even given one, a split names two nodes that did not exist, divides the original's claims
between them, and decides which edges follow which half. Every one of those is authoring. The
row is out of scope, and a length check — if a corpus wants one — is an ordinary lint finding
whose proposal, under this design, would be an `open:` like any other.

### What the corrections have in common

Rows 1(a), 2 and 4 all fail the same way: the proposed act **asserts something the finding did
not**. An edge asserts a relationship. A retag asserts a standing. A split asserts two nodes
and a partition of claims. Row 3 fails one step further out — the act would assert that a
question is settled, which is the definition of a resolution.

The acts that survive are the ones that assert nothing new: recording a question, retracting
what nothing came back for, and retiring a question the tool itself raised.

## Proposal

### The test: carriage, not composition

A proposal is legal iff its content is already present in the finding, or in a declaration the
corpus wrote. This is `transport`'s licence, and it is the same licence for the same reason.

Made mechanical: **the commit body must contain the finding's `detail` string verbatim.** A
generated message that paraphrases has composed; one that quotes has carried. The rule is
checkable by a golden fixture, it is the thing to test rather than prose quality, and it fails
closed — a proposal whose finding has no quotable detail is not drafted.

### The three acts

| Act | Verb | What licenses it |
|---|---|---|
| Record the question a finding already phrased | `open` | the finding exists |
| Withdraw a node the corpus declared over-collected | `withdraw` | `propose.withdraw_uncited_after`, declared by the corpus |
| Retire a question `propose` opened, whose finding stopped gating | `close` | the tool's own marker, and a gate the finding does not fail |

Nothing else. No edges, no retags, no new nodes, no splits, no merges.

#### `open:` — where the question goes

An open question in this corpus is **a paragraph inside an existing node, tagged `[open]`** —
not a node of its own. `examples/streamflow` demonstrates it in
`concept/instream-flow-right.yml`, whose third paragraph is a live question tagged `[open]`
under a node carrying `[verified]` and `[inference]` paragraphs above it.

That is where a proposed question goes: appended to the node the finding is about. It creates
no node, so it chooses no class and satisfies no class contract; it is visible to
`open-questions`, to `claims`, to the MCP claim tools and to `status`; and it sits against the
thing it is a question about.

The appended paragraph identifies itself, in its own text, as generated and at what commit:

```yaml
description: |
  … the node's authored prose, untouched …

  Opened by `yidam propose` at 8d35441 — nothing links to this node — uncited since
  2025-11-02, 214 commit(s). The ontology licenses an inbound edge from `concept`,
  `gage` or `reach` and names no node, so none is drawn here. [open]
```

Two properties follow from the marker and both are load-bearing. A reader can tell generated
prose from authored prose without consulting the log — the principle `authorship.rs` already
argues for regions, applied at the paragraph. And a later run can find its own paragraphs
again, which is what makes `close:` possible.

**A source record is the second place a question can land.** The paragraph above goes into a
corpus instance's `description:`, because that finding is about a node. `catalog-expired`
(#271) is a finding about a *catalog entry*, which is markdown with frontmatter and not an
instance — so the question is appended to that entry's body, where `catalog-audit` and the
claim counter already read. The rule is unchanged and so is the marker; only the file shape
differs, and a proposal that cannot find a closing frontmatter fence is reported rather than
written.

That case also settles what licenses an `open:`. It is **not** severity:
`catalog-expired` is Warn and never gates. What licenses it is `ttl_days`, which this corpus
declared about itself — the same shape as `withdraw_uncited_after` licensing a deletion. A
finding gates, or a declaration invites the question; either is a licence, and neither is the
tool deciding on its own.

**`claim_tag` is not touched.** A node carrying `claim_tag: verified` that gains an `[open]`
paragraph arguably ought to be demoted under the rule that *a derived assertion travels only as
far as the weakest claim beneath it* (`agent-conduct.md`). That rule is a norm and not a check,
retagging is composition, and the commit says in as many words that it was not done — the same
sentence `render_movements` prints for the same reason.

#### `withdraw:` — and what licenses a deletion

An orphan can be linked or deleted, and choosing between them is a judgment. What makes the
deletion carriage rather than judgment is that the corpus made the choice first, in a
declaration of its own:

```toml
[lint]
escalate_after = 100

[propose]
# Corpus-touching commits an uncited node may hold before `propose` drafts its withdrawal.
withdraw_uncited_after = 400
```

Same shape as `escalate_after` and for the same argued reason: **declared by the corpus, never
hard-coded, and absent means never.** A number compiled into the binary would be one
repository's judgement arriving as a proposed deletion in another that never agreed to it.
Absent — which is every corpus by default — `propose` drafts questions and nothing else.

Note that `escalate_after` cannot double for this. It declares when a finding becomes a build
failure, which is a statement about the gate; it is not a statement that the node should go.
Two thresholds because they are two claims.

A withdrawal deletes the node and, in the same commit, drops it from any catalog `used-by:`
list that names it — otherwise the proposal would trade one finding for a
`catalog-used-by-drift`. Nothing points at the node, by construction, so no edge is orphaned.

#### `close:` — the only closure that is not a judgment

A `close:` proposal removes a paragraph `propose` wrote, and only when the finding that
produced it no longer holds. The marker is the identity; the finding's absence is the licence.
It never touches a paragraph a person wrote, and it never decides that a question was answered
— only that the observation which raised it is no longer true.

This is what keeps the branch from accumulating: a corpus that fixes an orphan gets the
question retired on the next run, in a commit that says what changed.

### The branch

**`propose/<head>`**, where `<head>` is `git rev-parse --short HEAD`.

The namespace is deliberately not Tibetan. `docs/git-branch-model.md` states that the
distinction between `ma/` and `rigpa/` *"is ontological, not procedural"* — `ma/` is a voice
moving toward recognition, `rigpa/` is recognition. A proposal is neither. It is a draft
awaiting a person, and giving it a name from that vocabulary would be the first move toward
treating it as a standing it does not have. A plain English name says what it is.

Naming the branch after HEAD rather than after a date follows the same argument the residence
clock does: a date is a function of when you ran the command, and a commit is a function of the
repository. The branch names the corpus state it was computed against, so two runs at the same
HEAD address the same branch, and a stale proposal branch is visibly stale.

**Nothing merges itself.** The branch is reviewed as commits and dropped by deleting it.
`propose` never checks it out, never fast-forwards anything onto it, and refuses to write over
an existing `propose/<head>` without `--force`.

### Writing without touching the working tree

Plumbing against a temporary index, so a `propose` run in a dirty working tree is safe and
changes nothing a person can see:

```
GIT_INDEX_FILE=<temp>  git read-tree HEAD
                       git hash-object -w --stdin        # the new blob
                       git update-index --add --cacheinfo 100644,<sha>,<path>
                       git update-index --force-remove <path>     # a withdrawal
                       git write-tree
                       git commit-tree <tree> -p <parent> -F -    # the message on stdin
                       git update-ref refs/heads/propose/<head> <sha>
```

Every command here is one this repository already shells out to git for. The one thing the
plumbing buys that a checkout would not is the guarantee in `--help`: the `*` marker says a
command *rewrites files in the repository it is run against*, and this one does not — it writes
objects and one ref. That distinction is worth keeping true, so `propose` carries the marker
(it writes to the repository) with its long help stating what it does not touch.

### Who authored it

git distinguishes author from committer, and the distinction is exactly the one needed here:

```
Author:    yidam propose <propose@yidam>
Committer: <the identity that ran the command>
```

The tool drafted it; a person ran it; a person will merge it or delete it. That is a true
record without inventing an attestation mechanism — RFC-0012's elector identity work is open
(#274) and a proposal is not an elector's position, so it must not borrow one's name.

### The commit message

The interesting surface, per #269, and the requirement is that it be testimony while being
generated. A generated message reads as a changelog when it describes what the commit did to
the files. It reads as testimony when it says what was observed and what follows — and the tool
has exactly that available, because a `Check` already carries a `rationale` written to explain
why anyone should care, and a `Violation` already carries a `detail` written to describe one
failure.

```text
withdraw: low-flow — collected, and uncited for 214 corpus commits

nothing links to this node — uncited since 2025-11-02, 214 commit(s)

`concept` declares an inbound `sources-from` edge, so this is not a source class
holding: it is a node this corpus collected and did not use. `.yidam/config.toml`
declares `withdraw_uncited_after = 400`, and this finding is past it.

Nothing replaces it. If that is wrong, the fix is an edge, and not this commit.

Finding: orphan-in .yidam/corpus/concept/low-flow.yml
Proposed-from: 8d35441
```

Four things about the shape:

- **The second paragraph is the finding, verbatim.** That is the carriage test, in the place a
  reader reads first.
- **The subject is a subject line, not a diff summary** — `withdraw: <node> — <what held>`, in
  the register GRAPH.md's own examples use.
- **`withdraw` is honoured on its own terms.** GRAPH.md requires a withdrawal to *"say what
  replaces it, or that nothing does"*, so the message says it.
- **Two trailers**, so `log` and `lint` can filter proposals without parsing prose, and so a
  reviewer can find the run that produced a commit.

An `open:` commit takes the same shape with the question in the subject and the appended
paragraph quoted in the body.

### Idempotence, and what a re-run means

Re-running at the same HEAD against the same corpus produces the same set of proposals in the
same order — findings are already emitted in a stable order and the branch is derived from
HEAD. It does not produce byte-identical commits, because the committer date is real and
`propose` will not falsify it. So: a re-run against an existing `propose/<head>` refuses,
naming the branch, and `--force` replaces it.

### Reporting

`propose` emits on the report contract like every other command: `--json` gives the proposals,
their findings, the commits written and the branch. The text form prints what was drafted and
one sentence that is not optional —

```text
4 proposal(s) on propose/8d35441 — nothing was merged, and no claim was re-tagged.
Review them as commits: `git log --reverse main..propose/8d35441`.
Reject them by deleting the branch.
```

— because the failure mode of a command that writes epistemic commits is a reader who assumes
they landed.

## A question raised from usage

*Added 2026-12-23 (#1909).* A gap callers keep hitting is an open question nobody wrote down.
RFC-0095 reports it. Under one key, `propose` drafts it:

```toml
[propose]
open_gap_after = 20
```

**The licence is a count of calls.** Absent, nothing is drafted, as for the other two keys. The
unit is calls and not distinct questions, because a question's id is keyed per machine
(RFC-0095 §4). One question asked of two machines has two ids.

**It reads the committed fold and never the local record.** A draft then depends on the commit it
was made from, and any clone drafts the same one.

**Two codes are drafted.** A code qualifies when it is about the corpus, and names a declaration
somebody can answer for:

| Code | Drafted |
|---|---|
| `class-unpopulated` | On the class |
| `relationship-unauthored` | On the class that declares the relationship |
| `no-edge-from-here`, `edge-lands-elsewhere` | No. Both are said only of a relationship the corpus authors. They are about the nodes one question reached, which its anchor and predicate chose |
| `class-undeclared` | No. It is said only where no class is declared. It cannot be told from a misspelling, and there is no class file to ask in |
| Every other code | No. It is about a value, an unknown name, or how the call was written |

- **A gap filled since is skipped.** The class has an instance now, or the relationship is authored.
- **A relationship several classes declare is skipped, and the report says so.** So is one that none
  declares now. Choosing the class would be the tool's judgement.
- **The record says where it came from.** Its words begin *Raised from usage, and asked by nobody
  in these words*, with the count. The commit quotes them, which is the carriage rule.
- **It holds nothing a caller typed.** The fold has a code, a declared name and counts. The question
  ids it also has are not repeated. A word `covers` could not place is not in the fold, and is not
  offered: a draft would commit it, and RFC-0095 §2 rules that out.
- **Its check is the gap**: `usage/<code>/<name>`. One that stands in the class file is not drafted
  again. One declined on the record stays declined, whatever the count and whichever class declares
  the name.

The MCP `propose` tool drafts it too, in the fields it already answers with.

### A record in a class file

*Added 2026-12-23.* A usage question always lands in a class file, and a lint finding on a class
always has. Until then every reader of open questions read nodes, so a record there was listed
nowhere and stood until a person removed it.

**`open-questions` lists it, and the `questions` clock counts and ages it.** Each record is its own
entry, under `class_questions` and never among `open_questions`. That list is the MCP tool's, whose
arms are frozen and which a server may add none to (RFC-0001, RFC-0005). The MCP tool, `status` and
the kuten measurement still read nodes. Listing it there is a contract change and is not made here.

**`close` retires it once its finding is gone:**

| The record's check | Gone when |
|---|---|
| `usage/class-unpopulated/<class>` | the class holds an instance |
| `usage/relationship-unauthored/<name>` | an instance authors the relationship |
| a lint check | `lint` reports no such finding on the file, at any severity |
| `reader-doubt`, or a name that is neither | never. A person removes it |

- **Neither the key nor the fold is asked.** Removing `open_gap_after`, or losing
  `consumption.json`, says nothing about whether the class has an instance.
- **A forgiven lint finding is still reported, so its question stands.** On a node `close` measures
  against the gate, and there blessing a finding closes its question. A class file is held to the
  stricter reading.
  *Added 2026-12-26 (#2735):* the `close:` on a node says that the baseline forgives the finding, where
  it said that the finding was gone.
  *Added 2026-12-26 (#2862, #2883):* on a node, a question is about one finding. It closes when that
  finding stops failing the gate, whatever else its check reports there. A question whose check the run
  did not ask stands, as it does here.
- **A class file is matched by check and file.** So a question about a fixed finding stands while the
  check reports another there, and the other gets none.
  *Added 2026-12-27 (#2922):* the run reports that finding as skipped, and names the question that stands.
  It does so where the first finding still fails too.
- **Only what this command wrote is removed.** A record's `id` is a digest of its check and its
  words. Where the two no longer agree, a person wrote or edited it, and it stays. Where the block
  holds anything `propose` would not have written, such as a comment, it stays too. The report says
  so in both cases.

### A record in a decision record

*Added 2026-12-29 (#2963).* A lint finding can be on a decision record: a link in its `summary:` that
lands nowhere is one. A question went into the file, and nothing closed it. A lander refused the draft.
`cli/v0.37.0` stopped asking there. A decision record may hold a question again, and both halves now
read it. A decision record here is a `.yml` file directly in `.yidam/decisions/`, which is what every
other reader takes for one.

- **When it is closed is a node's rule.** A question is about one finding, and it closes when that
  finding stops failing the gate. Another finding of the same check in the file is then asked about.
- **What may be removed is a class file's rule.** A record a person settled, reworded or wrote a
  comment beside stays, and the report says so.
- **What may be written is stricter than either.** A decision record is what somebody decided. A
  question that would change anything but the records in its `yidam:` block is not drafted, and the
  finding is listed as skipped.
- **The lander holds a draft to the same.** `cluster land --drafts` takes a commit on a decision
  record that adds one question or removes one, and refuses it where anything else in the file
  differs. It never takes a `withdraw:` or a `revise:` there.

## What a reviewer does

*Added 2026-12-23 (#2537).* One proposal read by the person who ran it needs only `git log`. Ten
proposals, or two reviewers, need three things git does not give.

**See what is open.** `yidam propose list` prints every `propose/*` branch. For each draft it gives
the commit, the verb and the paths it changes. For each branch it says whether the current branch
still holds the commit the proposal was drafted from. A draft whose base is gone was read against a
corpus that no longer exists, and is worth drafting again rather than taking. The base is read off
the branch's name, which every writer of a proposal ends in it.

**Take some of it.** `yidam propose accept <commit>...` cherry-picks the named drafts, oldest first,
and runs the gate over the result. Either all of them land or the branch is where it was:

| What it meets | What it does |
|---|---|
| `.yidam/` uncommitted, or anything staged | refuses before it starts |
| a conflict | aborts, and names the files |
| a finding the gate did not report before | puts the branch back with `git reset --keep` |
| a gate that was already red | takes the drafts, and lists what still fails |

The last row follows from what a draft is. An `open:` carries a failing finding and does not answer
it, so a rule that refused on any red gate would refuse most of what `propose` writes. A warning
that has escalated counts as reported before: the clock moved it, and any commit would have.

*Added 2026-12-26 (#2844):* findings are counted by check and node, as the ratchet counts them. A second
one on a node that had one is a finding the gate did not report before.

*Added 2026-12-26 (#2845):* the run says the gate passes only where `lint` does. A draft that fixes a
baselined finding leaves its entry stale. It is taken, and the run says to bless.

An elector's position is refused. It is held on `ma/<seat>` by whoever answers for the seat.

**Refuse a draft.** A deleted branch is no record. Reproduced at `db7ea7e1`: a draft whose branch was
deleted was drafted again, word for word, at the next `HEAD`. A refusal is therefore written where
RFC-0096 put a declined class change, under `declines:` in a decision record:

```yaml
declines:
  - node: .yidam/corpus/concept/low-flow.yml
    finding: orphan-in
```

`propose` reads it, drafts nothing for it, and lists it under `withheld` with the record. It stands
until another record supersedes that one. It holds back the draft and not the finding, which fails the
gate as before.

**A draft is its node and its finding.** That pair is the lint baseline's identity and the commit's
own `Finding:` trailer. A commit would not do, since each `HEAD` writes new ones, nor would the
finding's words, which count commits. The verb is left out: a refused withdrawal would otherwise come
back as a question about the same finding.

An entry that held nothing back is reported, because the person who wrote it expects it to hold. A
mistyped path and a finding since fixed read the same way, and only a person can tell which it is.

The other two places a refusal could live were a commit trailer and a ref of its own. A trailer needs
a commit to sit on, and refusing makes none. A ref is not reviewed, and is lost to a clone that does
not fetch it.

**Nothing here merges by itself and nothing pushes.** Both commands are a person's, at a shell. The
MCP contract gains neither.

## What this does not touch

- **The parity surface.** No SDK gains a function. `propose` is a CLI surface over findings the
  CLI already computes, exactly as `lint` is.
- **The MCP contract.** No tool is added. An agent that could call `propose` over MCP would be
  a tool proposing to a tool, and the whole design turns on a person reading the branch.
- **The node model.** No field is added to an instance. A proposed question is a paragraph, and
  a paragraph is already what an open question is.
- **`doctor`.** It writes nothing and does no network, and keeps both.
- **Synthesis.** `cmd/sangha.rs` stays read-only and Article V is unchanged.

## Open questions

- **Does the ontology ever narrow to one candidate?** If exactly one instance of exactly one
  class could license an inbound edge, proposing that edge is arguably carriage. It is left out
  of this RFC because the case is rare, the rule is easy to state and hard to keep true as a
  corpus grows, and the cost of getting it wrong is a tool authoring a claim. Worth measuring
  against a real corpus before deciding.
- **Should a withdrawal carry the node's text into its own commit body?** It would make the
  branch self-contained for review — a reviewer would not need to check out the parent to read
  what is being deleted. It would also put an entire authored node into a message, which is
  not what a message is for.
- **What retires a stale `propose/<head>` branch?** Nothing, currently. A corpus that runs
  `propose` weekly accumulates one branch per HEAD it ran at. A `--prune` that deletes proposal
  branches whose HEAD is an ancestor of the current one is the obvious answer and is not
  specified here.
- **`withdraw_uncited_after` has no measured default to recommend.** `escalate_after` has the
  same problem and answers it by having no default at all. That is the right answer for now,
  and it means the deletion half of this design is off in every corpus until someone turns it
  on — which is a fair description of how much confidence it has earned.

## Consequences for E4's other children

- **#270** — part 1 (`[verified]` with no citation) is an ordinary lint check and lands
  independently of this RFC. Part 2 (demotion when a source moves) becomes an `open:` proposal
  carrying the question, not a retag. #270 says *"nothing here may ever propose a promotion"*;
  this design says nothing may propose a retag in either direction, which is stronger and
  removes the need for the asymmetry.
- **#271** — the TTL and its report are independent, and both landed. An expired entry's
  proposal is an `open:` on the entry itself, which is what #271 asked for (*"open a question
  rather than refreshing silently"*). It is what added the second `open:` target above, and
  what established that a declaration licenses a proposal as well as a gate does.
- **#23** — unaffected. Its findings would be proposal-eligible on the same terms as any other,
  once it produces findings.
