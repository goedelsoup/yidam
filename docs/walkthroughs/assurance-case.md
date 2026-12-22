# Assurance case walkthrough

*The owner of a safety case is asked the same two things before every review: which top-level
claims rest on one piece of evidence, and which rest on evidence nobody has looked at since it
was written. Every document needed to answer is in the folder. The answer is in how many there
are and how old each is, and a folder says neither.*

**This is a sketch.** There is no `examples/` corpus for it. What is runnable is the seed set at
[`samudaya/examples/assurance-case/`](../../samudaya/examples/assurance-case/). The command
output below was produced by running those commands against a scratch corpus built from the
ontology on this page, eight nodes and four catalog entries, kept out of this repository. It is
not held by the transcript gate that re-runs the worked pages, so if you change the ontology it
will not go red. Run the commands yourself before you trust the numbers. The ages are counted
from the day the scratch corpus was run, 22 December 2026, and yours will differ.

Goal Structuring Notation is a real convention: a top-level goal is argued through strategies
into smaller goals, and each smaller goal rests on a solution, which is evidence. The braking
controller, its hazards, its test reports and its auditor are invented.

## The work, before a corpus

An assurance case is usually a diagram and a binder. The diagram shows the argument: one goal
at the top, a strategy under it, the subgoals under that, the evidence at the bottom. The
binder holds what the evidence boxes point at: a bench test report, a fault-injection report,
an independent auditor's letter, a calibration certificate.

Two things go wrong, and neither is visible in either place. A box in the diagram has one
document behind it, and the diagram draws it exactly as it draws a box with four. And a
document in the binder was true of the design in March, and the design has moved on since, but
the binder has no date that anyone reads.

A review asks about both, and gets its answer from whoever knows the case best, from memory.

## The ontology dialogue

Bootstrap asks what the irreducible kinds are, what relates them, and what is out of scope.
Three classes.

**`goal`.** A claim the case makes: that the system is acceptably safe, or that one hazard is
controlled. A goal is argued through a strategy into smaller goals, or it rests on evidence
directly.

**`strategy`.** The reason a set of smaller goals is enough for the larger one: argue over each
hazard, or over each part of the design. It is not decoration. A strategy is the step a reviewer
challenges most.

**`evidence`.** A test report, an audit letter or a certificate. The node says what the record
shows. The record is a catalog entry.

### The class that was rejected: `assumption`

Goal Structuring Notation has a symbol for it, and a case does rest on things nobody has shown:
that the operating temperature stays in range, that the maintenance interval is kept.

**No.** An assumption is a claim the case does not support. The claim vocabulary already has a
word for that: `[open]`, or `[inference]` where a reason exists and no source does. A node class
would also hide it. A reader asks `yidam claims` for what the case asserts without support, and
if assumptions are a class of their own, the one list that answers it is missing the most
important entries. Keep an assumption a goal tagged `[open]`, and it appears where a reviewer
looks.

### The edges

Two relationships are declared on the goal, and one on the strategy.

```yaml
# the shape, as the scratch corpus ran it
class: goal
edges:
  - relationship: argued-by
    target: strategy
    direction: out
  - relationship: solved-by
    target: evidence
    direction: out
```

```yaml
# the shape, as the scratch corpus ran it
class: strategy
edges:
  - relationship: splits-into
    target: goal
    direction: out
```

The edge from goal to evidence is called `solved-by` and not `supported-by`. The count of that
one relationship is what the later query reads, and a name that says what it is keeps the query
legible.

## The corpus

The scratch corpus has the top-level goal, one strategy that argues over each hazard, three
subgoals and three pieces of evidence. The top goal is argued by the strategy. The strategy
splits into three goals:

- **H1**, the brake cannot release unintended, rests on the bench test report.
- **H2**, braking is not lost on a single fault, rests on the fault-injection report and on the
  auditor's letter.
- **H3**, the software meets its specification, rests on the auditor's letter alone.

The catalog has four entries, and **each declares its own `ttl_days:`**. The bench report,
the fault-injection report and the letter carry 180 days, and the hazard log 365. An annual
certificate and a design document do not age alike, which is why the key lives on the entry and
not once for the corpus. The corpus names a date a record was retrieved and the number of days
it is good for, so the age is a fact about the record.

```sh
yidam graph-check
yidam lint
```

```text
Checked 8 instances across 3 classes — all clean.

WARN [catalog-expired] A source record older than the corpus said it may be — 2 finding(s)
  .yidam/catalog/audit-letter.md: retrieved 2026-01-14 (declared), 342 day(s) ago against a 180-day TTL — 162 day(s) past. 1 node(s) rest on it: evidence/audit-letter.yml.
  .yidam/catalog/bench-test-report.md: retrieved 2026-03-02 (declared), 295 day(s) ago against a 180-day TTL — 115 day(s) past. 1 node(s) rest on it: evidence/bench-test-report.yml.

INFO [orphan-in] Node nothing points to — 1 finding(s)
  .yidam/corpus/goal/braking-controller-is-safe.yml: nothing links to this node — uncited since 2026-12-22, 2 commit(s)
lint: 3 finding(s), no errors
```

The two warnings are the point of the per-entry key. The auditor's letter and the bench report
are past what the corpus said they were good for, and the finding names the evidence node that
rests on each. The `orphan-in` note is the top goal, which nothing points at because nothing
sits above it. It is not a fault.

## Claims, honestly tagged

The tags speak about the case, and the case's evidence is a different thing from the case.

A piece of evidence is `[verified]` when its record has been read and says what the node says.
It stays so after the record ages, which is the second thing a tag cannot say. That is why the
expiry is its own finding and does not reach into the tag.

A goal is `[inference]` until the evidence under it has been read against the claim: someone is
reasoning from the report to the hazard, and the report does not say the hazard is controlled.
A goal tagged `[verified]` that cites no source of its own is reported by `lint` as
`verified-unsourced`, and the scratch corpus did that on the first run, which is why the goals
here carry `[inference]`.

An assumption is a goal tagged `[open]`. The scratch corpus has none, and the page does not
invent one to fill the gap.

## The catalog, and what it does not answer

Four records: the hazard log, the bench test report, the fault-injection report and the
independent audit letter.

Each entry should say what it does not settle. The bench report covers the rig and not the
vehicle. The letter covers the version audited and says nothing of later ones. A catalog that
records only what a record answers will be read as licensing everything it does not forbid, and
in an assurance case that is the sentence that fails a review.

## The question a folder cannot answer

Two questions, and #2298 and #2299 made each of them one command.

**Which goals rest on a single piece of evidence?** The count over one relationship is a
predicate, so the set comes back from one query and not from one query per goal:

```sh
yidam query 'goal[#solved-by=1]' --select label
```

```text
2 result(s)
  H1: the brake cannot release unintended  ()
  H3: the software meets its specification  ()
1 step(s), 0 edge(s) walked, 4 of 8 node(s) read, ~26 token(s)
```

Following those to what they rest on is one more hop:

```sh
yidam query 'goal[#solved-by=1] -solved-by-> evidence' --select label
```

```text
2 result(s)
  Independent audit letter  ()
  Bench test report, rev C  ()
2 step(s), 2 edge(s) walked, 6 of 8 node(s) read, ~18 token(s)
```

Both are the two records `lint` already named as expired. H1 and H3 each stand on one record,
and the record is past its date.

**Which goals rest on evidence past its date?** `due` joins the expired record to the nodes
that cite it:

```sh
yidam due
```

```text
  due   catalog    2 expired, worst 162 day(s) past (.yidam/catalog/audit-letter.md); 4 of 4 source(s) under a TTL
                   → yidam propose  (drafts an `open:` against each expired source)
                     .yidam/catalog/audit-letter.md — 162 day(s) past, cited by 1 node(s)
                     .yidam/catalog/bench-test-report.md — 115 day(s) past, cited by 1 node(s)
```

Only the lines for the catalog clock are shown; `due` prints one line for each of its clocks,
and those not declared in the scratch corpus read `undeclared`. It names the expired catalog
entries and only counts the nodes citing each. The `lint` findings above name those nodes, as
does `due --format json`: each is an evidence node, one step below the claim. To reach the
goals, anchor a query on the letter's node and hop back:

```sh
yidam query 'evidence~"Independent audit" <-solved-by- goal' --select label
```

```text
2 result(s)
  H2: braking is not lost on a single fault  ()
  H3: the software meets its specification  ()
```

The rest of that output is a note that the anchor was matched by keyword and not by similarity,
since the scratch corpus has no index. So H2 and H3 rest on the expired letter. H3 has nothing
else. H2 has the fault-injection report, which is current, so it is weakened and not unsupported.
That difference is the thing a reviewer asks, and it is the difference between the two queries:
the count says how many, the join says how old, and the case needs both read together.

### How this differs from the fleet controls

[Controls over an inventory](controls-over-an-inventory.md) is the reference case for
`intersect`, from #2121. There, one corpus's rules are evaluated against another corpus's
nodes: a control written once in a fleet-controls corpus is run over an inventory it does not
hold, and the finding names the inventory's node. Nothing about the inventory's age or the
number of its sources enters. This page asks the other kind of question of a single corpus: how
many sources a claim rests on and how old each is. A control reads what a node *is*. An
assurance case reads what a claim *rests on*. They meet when a fleet's controls are themselves
the evidence in a case, and this page does not take that step.

## What the seed set gives you

[`samudaya/examples/assurance-case/`](../../samudaya/examples/assurance-case/) holds six files:

| Kind | What it seeds |
|---|---|
| `axiom` | `goal`, `strategy` and `evidence` as irreducible kinds |
| `hint` | a goal is an inference until the evidence is read, and the count of what it rests on is a predicate |
| `constraint` | every evidence record declares its own `ttl_days:` |
| `augmentation` | **an assumption is a goal tagged `[open]`**, not a fourth class |

```sh
yidam clone ../my-assurance-case
cp -R samudaya/examples/assurance-case/*.md ../my-assurance-case/samudaya/
cd ../my-assurance-case && yidam samudaya-audit
```

A seed set seeds the discovery dialogue and does not replace it. Copy what is true of your work
and delete the rest.

## What this example does not show

**A chain of any depth.** `#solved-by` counts the evidence one goal cites directly, and a query
walks only the hops it writes out. No query here says "through any chain". One of a fixed depth
does reach the top-level goal in this example, where one strategy sits between it and the three
goals under it:

```sh
yidam query 'evidence~"Independent audit" <-solved-by- goal <-splits-into- strategy <-argued-by- goal' --select label
```

```text
1 result(s)
  The braking controller is acceptably safe  ()
```

The same query anchored on `evidence~"Bench test"`, the other expired record, returns the same
goal. A case with a second layer of strategies needs two more hops written, and nothing says
when there are enough.

**Which goal is weakened and which is lost.** The two queries together say that H3 rests on
one record and that the record is expired. Reading that off is a person's job. Nothing returns
the goals whose every source is past its date, and the page does not pretend the join above is
that.

**The tool deciding what a stale record means.** `due` says a record has aged and does not say
the claim is false. An expiry says nobody has looked.

**Promotion to a worked corpus.** This is the step not taken. It would be a corpus under
`examples/` with these classes and a history, its transcript re-run by the gate that holds
every other worked page, and its counts held by `example_corpus`. That is a larger piece of
work than the sketch, and the sketch is useful without it.

**No real system appears.** The convention is real: the goal, strategy and solution structure
of Goal Structuring Notation. The braking controller, its hazards, its reports and its auditor
are invented.
