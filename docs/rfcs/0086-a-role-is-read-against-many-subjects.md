# RFC-0086 — A role is read against many subjects and collated (`intersect collate`)

- **Status:** Implemented
- **Commands:** `intersect collate`
- **Surface:** `path docs/walkthroughs/one-role-over-many-corpora.md`
- **Track:** I69
- **Relates to:**
  - RFC-0079 (the role, the binding's three maps, the reduct and the law. This RFC evaluates
    them once per subject and adds nothing to any of them).
  - RFC-0026 §8 (`gather`, which asks many peers one question through a correspondence. §9
    puts that correspondence and the binding's maps on one type).
  - RFC-0084 (the degree predicate, `#rel`, which the worked example's question is written
    with)
  - RFC-0085 (the other follow-up to RFC-0079. It reads one binding at two revisions, and
    this one reads one role over many subjects. Neither needs the other).
  - RFC-0018 (the query language a `selects` and a gather's `query` are written in)
  - RFC-0001 (the report contract `intersect collate --format json` emits on)
- **Versioning layers touched:**
  - **CLI.** One subcommand, `intersect collate`, beside `check` and `run` (§1, §8).
    `intersect check` also reads a collation file (§7). `gather` reads a wider spelling of a
    peer's maps (§9). `intersect run` does not change.
  - **Reports.** One new report schema, the `intersect collate` report (§8). The `intersect`
    report and the `gather` report are unchanged.
  - **Directories.** No new directory. `.yidam/intersections/` gains a second shape of file
    (§1, Migration).
  - **The gather spec.** `[peers.<name>]` accepts class sets, properties per class pair and
    `relationships`. Every spec written today is read as it was (§9).
  - **Bundle format, lock, prelude, MCP contract, SDKs, parity functions, class schema.**
    None.
  - **The bump.** Minor for the CLI in each phase. A derived repository owes nothing on
    upgrade (Migration).
- **Parent epic:** #2116 — this RFC answers #2126, and specifies #2351 through #2355, one
  per phase
- **Downstream reference case:** a scratch set built in the suite, one template corpus and
  three corpora that fill its role in three vocabularies (Roadmap, Phase 5), read by
  `docs/walkthroughs/one-role-over-many-corpora.md`. Phase 5 kept it out of `examples/` (open
  question 4). No external consumer has asked for this. The request is #2126.

## Summary

RFC-0079 reads one corpus's rules against one other corpus. This RFC reads one role against
many. The role is a **template**. Each corpus that fills it takes a **seat**, and each seat
has its own maps. `intersect collate <name>` evaluates the role's norms once per seat and
prints one table, with a row per norm and a column per seat.

A collation is defined as its seats' evaluations placed side by side. No evaluation holds two
subjects. No rule learns which seat it is reading. A column says exactly what `intersect run`
would say of that seat alone.

A seat whose maps leave a term unbound shows that as a gap in its own column, and the run
goes on. A seat that cannot be read has its column withheld by name, the other columns are
still printed, and the run exits non-zero.

`gather` and `intersect` come to share one type for the maps and one translator. A gather
spec written today is read as it is. A peer's maps may also name relationships, which lifts
gather's limit of one step.

## Problem

### One question, ten corpora

A programme office keeps a corpus, `review-standards`. Ten venues each keep a corpus of their
own submissions. The office wants one number per venue: how many papers have fewer than three
reviewers.

Each venue says it differently. Three of the ten:

| Venue corpus | A paper is | A reviewer is | The link is written |
|---|---|---|---|
| `harbor-2026` | `submission` | `pc-member` | `reviewed-by`, from the paper |
| `ridgeline-2026` | `main-track-paper`, `position-paper` | `referee` | `reviews`, from the referee |
| `tidewater-2026` | `submission` | not kept | not kept |

Three routes exist today, and each stops short.

**Ten bindings.** The office can write ten files under `.yidam/intersections/`, each with one
venue as the subject, and run `intersect run` ten times. It gets ten reports. Nothing joins
them. A venue whose run stopped on a load error is a report that is not there, and a reader
collating by hand has to notice the absence. A binding's `[[layers]]` does not help: it is
the opposite shape, several rule corpora over one subject.

**`gather`.** It is the command built to ask many peers one thing. Before Phase 3 its doc
comment said where it stopped:
*"No hop and no anchor"*
([`mod.rs:147` at `3eead35`](https://github.com/goedelsoup/yidam/blob/3eead35df59b54e0b69093636421335dcb09a8d8/yidam/cli/src/cmd/gather/mod.rs#L147)). The question needs a count of
links, and gather's translator refused one:
*"counts links, and a correspondence maps properties only"*
([`mod.rs:494` at `3eead35`](https://github.com/goedelsoup/yidam/blob/3eead35df59b54e0b69093636421335dcb09a8d8/yidam/cli/src/cmd/gather/mod.rs#L494)). Its
[`Correspondence`](https://github.com/goedelsoup/yidam/blob/3eead35df59b54e0b69093636421335dcb09a8d8/yidam/cli/src/cmd/gather/mod.rs#L174) mapped a class to one class, so
`ridgeline-2026`'s two kinds of paper could not both be asked. Phase 3 lifts all three. A
gather still lands citations of values. It runs no rule, so it gives no verdict and no
quantity.

**`query --across`.** It matches classes by spelling. No two of the three venues spell a
paper the same way, and the two that do spell it `submission` did not agree to.

`intersect` already has what the question needs. Its
[`translate`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/intersect/maps.rs#L104) binds a count through a layer's
relationships:
*"A degree predicate names a relationship, so it is bound the way a hop is"*
([`maps.rs:162`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/intersect/maps.rs#L162)). So
`paper[#reviewed_by<3]` is a `selects` a role can carry today. What is missing is a way to
ask it of ten subjects in one run and get one table back.

### What RFC-0079 left for this

RFC-0079 reads one subject, and says so:
*"The reduct is built from one subject, and no evaluation holds two subjects."*
([`RFC-0079:896-897`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0079-rules-read-another-corpus-through-a-role.md#L896-L897)) It left
gather alone and named where the two would meet:
*"Converging the two is the template shape in the roadmap, not this RFC."*
([`RFC-0079:898-899`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0079-rules-read-another-corpus-through-a-role.md#L898-L899)) Its
roadmap describes this shape in one clause:
*"One role read against several subjects and collated"*
([`RFC-0079:1009`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0079-rules-read-another-corpus-through-a-role.md#L1009)).

#2126 lists four questions as not decided. Each is settled here.

| Question in #2126 | Decision | Where |
|---|---|---|
| Is `gather` rewritten over the binding, or converted at the edge | Converted at the edge. One type and one translator in code. Every gather spec stays valid as written. | §9 |
| Is a seat that fails to bind a gap, or a run failure | Both exist, and they differ. An unbound term is a gap in that seat's column. A seat that cannot be read is a failure that withholds that column only. | §5 |
| How are seats listed, and may one be pinned and another local | In a `[[seats]]` list in a collation file. Any form may fill a seat, and forms may be mixed. Each seat reports its own pin. | §1, §3 |
| Do rows carry a seat key, and what does that do to the law | Every cell, gap and failure carries `seat`. The law is RFC-0079's, once per seat, plus two clauses about the seats themselves. | §7, §8 |

## Proposal

Four words are used below. A **template** is a role and the corpus that holds it. A **seat**
is one subject, with a name and its own maps. A **collation** is a template and its seats, in
one file. A **cell** is what one norm says of one seat.

The running example is the office's. Its corpus holds the role `submission`:

```toml
description = "A submission to a reviewed venue, and who reviewed it."

[norms]
class = "standard"
selects = "selects"
judges = "judges"
measures = "measures"
reads = "reads"

[classes.paper]
description = "Something submitted for review."

[classes.paper.properties]
decision = { type = "string", description = "What the venue decided." }

[classes.reviewer]
description = "Whoever wrote a review of a paper."

[relationships.reviewed_by]
from = "paper"
to = "reviewer"
description = "The reviewer reviewed the paper."
```

It carries two norms. `standard/under-reviewed` has a `selects` and no rule. Its `selects` is
`paper[#reviewed_by<3]`, so the nodes it applies to are the answer to the office's question.
`standard/decision-recorded` selects every `paper`, and its `judges` module says a paper with
a `decision` is `satisfied`. It lists `decision` under `reads`, as what its module reads of a
paper (RFC-0079 §4).

### 1. The collation file

A collation is a file the host authors, `.yidam/intersections/<name>.toml`, beside its
bindings. `[subject]` and `[[layers]]` make a binding. `[template]` and `[[seats]]` make a
collation. A file with both is refused.

```toml
# .yidam/intersections/reviewing.toml, in review-standards

[template]
corpus = "."
role = "submission"

[[seats]]
name = "harbor"
corpus = "harbor-2026"

[seats.classes]
paper = ["submission"]
reviewer = ["pc-member"]

[seats.properties.paper.submission]
decision = "outcome"

[seats.relationships.reviewed_by]
relationship = "reviewed-by"
direction = "same"

[[seats]]
name = "ridgeline"
corpus = "ridgeline-2026"

[seats.classes]
paper = ["main-track-paper", "position-paper"]
reviewer = ["referee"]

[seats.properties.paper.main-track-paper]
decision = "verdict"

# The role writes `reviewed_by` from the paper. This venue writes `reviews` from the referee.
[seats.relationships.reviewed_by]
relationship = "reviews"
direction = "reversed"

[[seats]]
name = "tidewater"
corpus = "tidewater-2026"

# This venue keeps no reviewers. Only `paper` is bound, and the report says what that costs.
[seats.classes]
paper = ["submission"]

[seats.properties.paper.submission]
decision = "status"
```

`[template]` names one corpus and one role in it. `corpus` is `"."` for the host or the name
of a dependency, as it is in a binding.

Each `[[seats]]` entry has:

- `corpus`, which is `"."` or the name of a dependency.
- `name`, which is the key the seat has in every report. It defaults to `corpus`. A name is
  unique in the file.
- `classes`, `properties` and `relationships`, the seat's maps (§2).

Seats are evaluated and reported in the order the file lists them.

`intersect run` refuses a collation file and names `intersect collate`. `intersect collate`
refuses a binding and names `intersect run`. Each command has one shape of file and one
report.

### 2. A seat's maps

A seat's three maps are a layer's three maps (RFC-0079 §3), with nothing added and nothing
removed. In the code they are one type,
[`Maps`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/intersect/maps.rs#L29):

- `classes` gives each role class a set of the seat's classes.
- `properties` gives a role property its name in the seat, per pair of role class and seat
  class.
- `relationships` gives a role relationship its name in the seat, and a `direction` of `same`
  or `reversed`.

In a binding, the maps sit under the layer, because a binding has one subject and may have
several rule corpora. In a collation they sit under the seat, because a collation has one
role and many subjects. The maps go on the side that varies.

The host writes them. RFC-0079's rule for a binding holds for a collation:
*"It is never inferred."*
([`RFC-0079:347-348`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0079-rules-read-another-corpus-through-a-role.md#L347-L348)) The
office, not the venue, says that a `position-paper` counts as a paper. Open question 1 asks
whether a venue should be able to say it for itself.

### 3. What may fill a seat

Any form RFC-0079 lets fill a subject may fill a seat: the host's own corpus, a pinned
dependency, or a live path dependency. One collation may mix them. A seat's entry in the
report carries its own `pin`, with RFC-0079's three spellings: the locked revision, `unpinned`
or `local`. A reader can tell from the report which columns can be had again.

Three things are refused when the file is loaded, each with a message that names the seat:

- A seat whose corpus is the template's corpus. RFC-0079 refuses the same for a layer and its
  subject:
  *"are read against another corpus"*
  ([`binding.rs:360`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/intersect/binding.rs#L360)).
- Two seats with one name.
- A seat with no `classes` at all, which could be asked nothing.

Two seats may name one corpus, under two names. A corpus with two programmes can fill the
role twice, through two sets of maps. §7 uses this in a test.

### 4. One evaluation per seat

A collation over `k` seats is `k` RFC-0079 evaluations. Each is the evaluation `intersect run`
would make of a binding whose subject is that seat's corpus and whose one layer is the
template with that seat's maps. It goes through the function `run` uses,
[`evaluate_binding`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/intersect/evaluate.rs#L353), or through what that
function is split into.

Everything about one evaluation is RFC-0079's and is not restated here: how a `selects` is
translated, how the reduct is built, what a `judges` module and a `measures` script are
handed, and the three variations `run` applies before it reports a row.

Three things follow from the definition.

- **No evaluation holds two subjects.** RFC-0079's sentence stays true. The seats meet in the
  report, as cells.
- **No rule sees a seat.** A seat's name and its corpus's name are not in the reduct. A rule
  cannot branch on which venue it is reading.
- **No number is computed across seats.** There is no total row, no mean and no rank. A
  `measures` script's summary is about one seat. A reader who adds a row up does so knowing
  what §6 says about the columns.

RFC-0079's `[[precedence]]` orders verdicts between layers. A collation has one template, so
it has none.

The cost is `k` times one run's. A venue is read once, whatever the number of norms.

### 5. Gaps, and a seat that cannot be read

Two different things can go wrong with a seat, and the report keeps them apart.

**The maps do not cover the role.** `tidewater` binds `paper` and nothing else. That is a
true statement about `tidewater-2026`, which keeps no reviewers. RFC-0079's five gap kinds
apply to a seat exactly as they apply to a layer, and each gap names its seat:

- `reviewer` and `reviewed_by` are each an `unbound-term` for `tidewater`.
- `standard/under-reviewed` names `reviewed_by`, so for `tidewater` it is an
  `unaligned-norm`. It is not evaluated there.
- `ridgeline` binds `decision` for one of its two paper classes, so `paper.decision` is an
  `unbound-term` for `position-paper`. `standard/decision-recorded` lists `decision` under
  `reads`, so it is `partial` there, the gap names it, and no position paper is judged. Without
  the list it would be `aligned`, and each position paper would be judged as one with no
  decision (RFC-0079 §4, #2511).

None of these fails the run. A gap is the report working.

**The seat cannot be read.** This is a different event. It covers:

- a mistake in the seat's maps, such as a class the seat's corpus does not declare;
- a dependency that is not installed, or is not the copy the lock names;
- a corpus whose own schema does not load.

Each is a failure that names the seat. Every cell of that seat is withheld. The other seats
are evaluated and reported as if the failed seat were not listed, and §7 holds the binary to
that. The run exits non-zero, for the reason RFC-0079 gives for a rule failure:
*"because the report is then incomplete"*
([`RFC-0079:775-776`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0079-rules-read-another-corpus-through-a-role.md#L775-L776)).

The seat still has its column. `gather` set this rule for peers, and it is the right one
here:
*"Every peer has an outcome, and absence is one of them."*
([`RFC-0026:985`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0026-orchestrator-layer.md#L985)) A table of nine venues, from a file that
lists ten, would read as a survey of nine. RFC-0026 names that failure:
*"A gather that silently asked fewer peers than it names would read as a consensus it does
not have."*
([`RFC-0026:991-992`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0026-orchestrator-layer.md#L991-L992))

A mistake in the template is not a seat's failure. A role that does not load stops the run
before any seat is read, as it stops `intersect run`. A rule that does not compile fails on
every seat it is asked of, as it fails on `intersect run`'s one subject, and each of its cells
is withheld.

A rule that fails on one seat's reduct, or breaks the law there, withholds that one cell. The
failure names the seat and the norm.

### 6. The table

The table has a row per norm and a column per seat. A cell is in one of four states:

| State | Meaning | What the cell holds |
|---|---|---|
| evaluated | The norm ran for this seat. Its `alignment` is `aligned` or `partial`. | counts, and the names they count |
| not asked | The norm is `unaligned` for this seat. | nothing but the alignment |
| rule withheld | The norm's rule failed for this seat. | nothing. A failure names it. |
| seat withheld | The seat could not be read. | nothing. A failure names it. |

**A cell that was not asked is never a zero.** `tidewater` has no papers with fewer than
three reviewers on record, because it has no reviewers on record. A `0` in that cell would
say the venue reviews well. The cell says `unaligned`, and a gap says why.

An evaluated cell holds four counts where they apply: nodes the norm applies to, and nodes
`satisfied`, `violated` and `undetermined`. It holds the `measures` script's summary values
where the norm has one. It also holds the names: the ids the norm applies to, and a verdict
or a quantity per node, as `intersect run` reports them. A count with no names beside it
cannot be checked.

For the example, with four of the ten seats shown and `summit` not installed:

| Norm | `harbor` | `ridgeline` | `tidewater` | `summit` |
|---|---|---|---|---|
| `standard/under-reviewed` | applies to 2 | applies to 1 | not asked | withheld |
| `standard/decision-recorded` | 61 of 61 satisfied | 88 of 88 satisfied, partial (unasked: `position-paper`) | 40 of 40 satisfied | withheld |

**What the table does not say.** It does not say two columns measure the same thing.
`ridgeline` counted two classes as papers and `harbor` one. Each venue's `decision` holds its
own words. The maps say what each seat counted, and they are in a file the host commits. The
law in §7 is about names. It says nothing about values, as RFC-0079's says nothing.

### 7. The law for a collation

Write `evaluate(S, B)` as RFC-0079 §8 does. Write `column(n)` for every cell, gap and failure
of a collation whose seat is `n`.

```text
A collation is a template T and seats (n1, S1, B1) … (nk, Sk, Bk).

Per seat. For every i, and every g that RFC-0079's law lets rename and reorder Si:

    replacing (ni, Si, Bi) with (ni, g·Si, g·Bi) turns column(ni) into g·column(ni)
    and changes no other column.

    The unbound-nodes clause holds for each Si in the same way.

Independence. For every i:

    column(ni) = evaluate(Si, Bi), with ni written on each row

    whatever the other seats are, whether they could be read, and in whatever
    order the file lists them.

Seat names. Replacing ni with a name no other seat has changes the key on
column(ni), and nothing else in the report.
```

**Why it holds.** §4 defines a collation as its seats' evaluations. If the binary does what
§4 says, the first clause is RFC-0079's law applied `k` times, and the other two are the
definition read back.

**What can still break it.** An implementation can share something between seats that the
definition does not. A node is named `class/name`, and two venues that number their papers
will both have a `submission/0001`. A cache, a token map or a row index keyed by that id, and
not by seat and id, would let one seat's answer reach another's. A seat name passed into a
reduct would let a rule read it.

**What the suite plants.** Each case has a control, so a test that cannot fail is noticed.

1. **Shared ids.** Two seats whose corpora hold the same node ids and different links. Each
   column must equal what the seat gives when it is the only seat. The control gives the two
   seats the same links and requires the columns to agree.
2. **One corpus, two names.** One corpus listed twice, under two names, with one set of maps.
   The two columns must be equal but for the key.
3. **A seat that cannot be read.** A collation of three seats is run with and without a
   fourth that is not installed. The three columns must be identical in both reports. The
   run with the fourth must exit non-zero and name it.
4. **Order.** The same file with its seats reversed. Every column must be identical, and only
   their order may differ.

**`check` reads a collation.** `intersect check <name>` checks each seat's maps against the
role and against that seat's schema, the checks a layer's maps get. It applies RFC-0079's
three variations per seat, since a norm that holds the law on one venue's nodes has not been
shown to hold it on another's. With no argument it covers every collation under
`.yidam/intersections/`, as it covers every binding.

### 8. The report, and the exit status

`intersect collate reviewing --format json`, with the example cut to three norm cells. The
envelope RFC-0001 gives every report is omitted, and hashes are cut short.

```json
{
  "collation": "reviewing",
  "template": {
    "corpus": ".",
    "role": "submission",
    "pin": "local",
    "files": [
      { "path": ".yidam/roles/submission/role.toml", "sha256": "5d0c…" },
      { "path": ".yidam/corpus/standard/under-reviewed.yml", "sha256": "a91e…" }
    ]
  },
  "seats": [
    { "seat": "harbor", "corpus": "harbor-2026", "pin": "4be19a0c…", "status": "read" },
    { "seat": "ridgeline", "corpus": "ridgeline-2026", "pin": "unpinned", "status": "read" },
    { "seat": "tidewater", "corpus": "tidewater-2026", "pin": "c27f03d1…", "status": "read" },
    { "seat": "summit", "corpus": "summit-2026", "status": "failed" }
  ],
  "norms": [
    {
      "norm": "standard/under-reviewed",
      "cells": [
        {
          "seat": "harbor",
          "alignment": "aligned",
          "counts": { "applies": 2 },
          "applies_to": ["submission/0417", "submission/0533"]
        },
        {
          "seat": "ridgeline",
          "alignment": "aligned",
          "counts": { "applies": 1 },
          "applies_to": ["position-paper/0012"]
        },
        { "seat": "tidewater", "alignment": "unaligned" },
        { "seat": "summit", "withheld": "seat" }
      ]
    }
  ],
  "gaps": [
    {
      "seat": "tidewater", "kind": "unbound-term",
      "term": "reviewed_by", "norms": ["standard/under-reviewed"]
    },
    {
      "seat": "tidewater", "kind": "unaligned-norm",
      "term": "reviewed_by", "norms": ["standard/under-reviewed"]
    }
  ],
  "failures": [
    {
      "seat": "summit", "code": "seat-not-read",
      "message": "the dependency `summit-2026` is not installed"
    }
  ]
}
```

**Every row carries `seat`.** A cell, a gap and a failure each name their seat. It is not
optional, because an id does not say where it is from: `submission/0417` is a node of
`harbor-2026` here and could be a node of `tidewater-2026` as well. `seat` and an id together
name one node. Neither does alone.

**A cell is `intersect run`'s norm row.** It has that row's fields
([`NormRow`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/intersect/report.rs#L48)), with `seat` where that row has
`layer`, and `counts` added. A gap is RFC-0079's gap
([`Gap`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/intersect/report.rs#L151)) with `seat` where that one has `layer`.
A tool that reads one report can read the other's rows.

**Every norm has a cell for every seat.** A cell that was withheld says which of the two
reasons applies, `seat` or `rule`.

**What the report records about its inputs.** `template.files` lists the role's files with
their hashes, once, since every seat was read through the same ones. Each seat carries its
own `pin`. A seat that could not be read may have none.

**Exit status.** `intersect collate` exits non-zero when the collation file or the template
does not load, when any seat could not be read, and when any rule failed. A gap does not
change the exit status. A `violated` verdict does not either. For `run` a binding may opt in.

The text format prints the table of §6, then the gaps and the failures by seat.

### 9. `gather` reads the same maps

A gather is the same shape with a different yield. It asks many peers one question through a
map per peer. It lands citations of what they said, where a collation reports verdicts. The
maps and the translation are the part the two share, and today they are written twice.

**One type, one translator.** The three maps become one type in the code, used by a binding's
layer, a collation's seat and a gather's peer. One function translates a query through it.
`intersect`'s translator is the wider of the two, so it is the one kept.

**A gather spec is converted when it is read.** No file changes. A spec's `[peers.<name>]`
table is read into the shared type by two rules:

| Written today | Read as |
|---|---|
| `classes = { gage = "station" }` | the set of one class, `gage = ["station"]` |
| `properties = { peak = "max_flow" }` | that property, for every pair of classes `classes` gives |

A gather that parses today parses to the same translation, and its report and its landed
nodes do not change. Phase 2 is that change alone, and the existing goldens are its test.

**A peer's maps may then say more.** From Phase 3 a `[peers.<name>]` table may also be
written the way a seat's maps are:

- a class may be given a list, so one local class is asked of several of the peer's;
- `properties` may be nested per pair of classes, where a property has two names in one peer;
- `relationships` may be given, with a `direction`.

With a relationship bound, a gather's `query` may hop over it, and may count it with `#rel`.
The refusal quoted in the Problem section goes, for a peer that binds the relationship. A
peer that does not is `unaligned`, the outcome a missing class has today.

**What does not change for a gather.** An anchor stays refused, because a peer did not
compute the embedding it would rank by. A live path dependency stays refused
([`PATH_DEPENDENCY`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/gather/mod.rs#L963)), because a gather lands
citations and a citation needs a commit. The six outcomes, the quoted span, the disagreement
node and what is landed are RFC-0026 §8's. RFC-0026 §8 is amended in Phase 3 to say what a
peer's maps may hold.

**A gather is not turned into a collation.** A gather yields what a peer wrote, cited to its
bytes. A collation yields what a rule said. A corpus may want either of the same peers.

### 10. It writes nothing

`intersect collate` reads and reports. It has no `--land`, and it is not a cluster step. Both
exist for `intersect run`, and both need a record whose shape a collation would change: one
commit that depends on `k` pins. Phase 6 and open question 3 carry that.

*Amended in Phase 6 (#2355):* `intersect collate <name> --land` commits a record, and a
collation is a cluster step, one pod per seat. The
[amendment](#amendment--a-collation-is-landed-whole-and-runs-one-pod-per-seat-2026-12-21)
says what the record holds and what it refuses. Without `--land` the command still writes
nothing.

## What this does not touch

- **The role, the norm and its three rule forms.** RFC-0079's, unchanged. A role does not
  know whether it is read by a binding or by a collation.
- **The reduct and the law for one subject.** Unchanged. §7 adds clauses about seats and
  removes none.
- **`intersect run`.** Unchanged, with its report, its landed record and its cluster step.
- **A binding file.** Unchanged. No binding is rewritten as a collation.
- **A gather's yield.** What a gather cites and lands is unchanged. Only what a peer's maps
  may say is wider.
- **Property values.** No value is mapped between seats. Open question 5.
- **No merged graph.** Each evaluation reads one corpus. The seats meet as cells.
- **`lint`.** No check is added. Evaluating a norm stays an act the host chooses by name.

## Migration & compatibility

Additive. A repository with no collation file has nothing for the command to read. A gather
spec is read as it was, and no derived repository rewrites a file.

One thing is worth knowing before the first use. A collation file sits in
`.yidam/intersections/`, where a binary from before Phase 4 expects only bindings. That
binary's `intersect check`, run with no argument, stops on the file as one it cannot parse. A
repository that adds a collation needs a binary that reads one, which is the binary its own
pin names once it upgrades. Alternatives says why the file is not given its own directory.

## Alternatives considered

- **Rewrite `gather` over the binding.** A gather spec would become a collation file with a
  `yield`. One command would be left. It is rejected because every derived repository with a
  gather would rewrite a file for no change in what it gets, and because the two yields are
  different acts. Citing a peer's bytes needs a pin. Running a rule against a peer does not.
- **Leave `gather` alone.** Two types and two translators would stay, and gather would keep
  refusing the count this RFC's own example asks. RFC-0079 kept the question open for this
  RFC to close, and the cost of closing it is one conversion at the edge.
- **Fail the whole run when one seat cannot be read.** It is the simplest rule. With ten
  seats it means one venue's stale pin hides nine good columns, and the reader learns nothing
  until someone else fixes a repository the office does not own.
- **Report a seat that cannot be read as a gap.** The exit status would stay zero. A gap is a
  statement about a corpus that was read. A seat that was not read supports no statement, and
  a table that looks complete with a column missing is the failure §5 quotes RFC-0026 on.
- **A `--seat` flag on `intersect run`, repeated.** The command would be reused. Its report
  has one subject at the top level, and its landed record and cluster step are built on that.
  Each would need a second shape behind one name.
- **`[[seats]]` inside a binding file.** A binding would have layers and seats at once. That
  is a grid of rule corpora by subjects, with precedence inside each column. It may be worth
  having, and it is open question 2. It is not needed to answer #2126.
- **A directory of its own, `.yidam/collations/`.** An older binary would then ignore the
  file and not stop on it. A new directory under `.yidam/` is a new entry in the layout every
  derived repository is told about. A collation and a binding are read by one command family
  and checked by one `intersect check`, so they are kept in one place.
- **Ten bindings and a script.** This is the Problem section. It works when every run
  succeeds and nobody needs to know which ones did not.
- **A total column.** A sum across seats reads as one number about one population. §6 says
  why the columns may not be one population. A reader can add them up, and the report does
  not do it for them.
- **Let a rule see its seat.** "This venue is exempt" is a real rule. It is also a rule about
  one subject by name, which is what a role exists to prevent. An exempt venue is left out of
  the file, or its norm is left unbound for it, and the report says so.

## Falsifier

This RFC is wrong if either of two things is found.

The first is a seat column that differs from that seat's own `intersect run`. The check is
the planted cases of §7. If two seats that share ids give a column that neither gives alone,
then a collation is not its seats' evaluations, and the summary's claim is false.

The second is the reference case. Phase 5 builds three venue corpora in three vocabularies
and a walkthrough of the table. If the office's question is not answered better by that table
than by three `intersect run` reports side by side, the collation adds a file format and no
reading, and a script over the JSON was all that was needed.

A weaker result would count against the first version's scope without sinking the design: if
the first real collation needs a venue's `decision` values put on one scale before any cell
means anything, then value crosswalks (open question 5) are the feature, and this RFC shipped
the table before the thing that makes its columns comparable.

## Roadmap

Each phase is one change with its own tests. Phases 1 to 5 are the first version.

| Phase | Issue | What lands |
|---|---|---|
| 1 | #2126 | This RFC, as a Draft. |
| 2 | #2351 | One type for the three maps and one translator, used by `intersect` and `gather`. A gather spec is converted when read. No behaviour changes, and the existing goldens hold. |
| 3 | #2352 | A peer's maps may hold class sets, properties per class pair and `relationships`, so a gather may hop and count. RFC-0026 §8 is amended. |
| 4 | #2353 | The collation file, `intersect collate`, its report, seat failures, the exit status, `intersect check` over a collation, and the four planted cases. The RFC moves to Accepted. |
| 5 | #2354 | The reference case: three venue corpora built as scratch repositories in the suite, their table asserted there, and the walkthrough, whose files and transcripts the suite holds to that set. The RFC moves to Implemented. |
| 6 | #2355 | Landing a collation, and a collation as a cluster step. |

The status follows the two header lines, as RFC-0079's did. This RFC is a Draft while nothing
its header declares exists. Phases 2 and 3 build nothing the header declares, so it stays a
Draft through them. Phase 4 builds the one declared command, and a Draft may declare nothing
that exists, so the status moves to Accepted there. Phase 5 lands the walkthrough, the one
declared entry then unbuilt, and the status moves to Implemented with the first version.

Phases 3 and 4 both depend on Phase 2 and not on each other.

Phase 5 settled open question 4: the walkthrough did not need the set on disk. The suite
builds the four corpora and re-runs every command the page records against them, so the page
is held as a walkthrough under `examples/` would be, and no example gate walks four more
corpora. The reference case also found that §5 and §6 are wrong about
`standard/decision-recorded`. Its `selects` puts no predicate on `decision`, so ridgeline's
cell is `aligned`, not `partial`, and the rule judges `position-paper` nodes with no decision
as `violated`. The walkthrough reads that cell, and #2511 carries the correction.

## Open questions

1. **May a corpus ship its own maps to a template?** #2126 says each filler binds its own
   vocabulary. The epic settled that a host authors its bindings, and §2 follows the epic:
   the office writes all ten sets of maps. That puts the knowledge of what a `position-paper`
   is in the office's file, where the venue cannot correct it. A venue could ship a file that
   says how it fills a named role, and a collation could take a seat's maps from it. That is
   an authored map, not an inferred one, so it may not contradict the epic. It does make a
   dependency's file an input to the host's evaluation, which no binding does today. The
   first version does not read one.
2. **Should one file hold several layers and several seats?** That is a grid of rule corpora
   by subjects. Each cell of it is defined already, as one RFC-0079 evaluation. What is not
   defined is what `[[precedence]]` means across a row. No request needs it yet.
3. **How is a collation landed, and how does it run on a cluster?** A landed record names the
   pins it was read at. A collation's record would name `k`, and `intersect run --land`
   refuses unless every seat is pinned. Whether one unpinned seat refuses the whole landing,
   or lands the other columns, is the question of §5 asked again where the answer is
   committed. A cluster could evaluate seats in parallel, one pod per seat, and §7's
   independence clause is what would make that safe. Phase 6 decides both.

   *Decided in Phase 6 (#2355):* one unpinned seat refuses the whole landing, and so does a
   withheld column or cell; a host lands the other columns by taking the seat out of the
   file. On a cluster each seat is its own pod. The
   [amendment](#amendment--a-collation-is-landed-whole-and-runs-one-pod-per-seat-2026-12-21)
   says why.
4. **Does the reference case belong under `examples/`?** Three more example corpora are three
   more corpora every gate walks. Phase 5 builds them in the suite as scratch repositories
   unless the walkthrough turns out to need them on disk.
5. **Should values be crosswalked?** This is RFC-0079's open question 3, and a collation makes
   it sharper. One subject's `decision` values need only make sense to the rule. Ten
   subjects' values sit side by side in one row and invite comparison. The first version
   maps names and no values, and §6 says so in the report's own terms.
6. **Should a cell that is `partial` count separately?** `ridgeline`'s second row counts 88
   papers because `position-paper` has no `decision` bound, and the cell says `partial`. A
   reader who skims the counts can miss that. The first version prints the alignment in the
   cell and lists what was unasked. Whether the text format should refuse to print a count
   for a partial cell without its denominator is left to Phase 4.

   *Decided in Phase 4 (#2353):* the text format prints the count, and never without the
   word `partial` and the classes it could not ask beside it, as `applies to 1, partial
   (unasked: position-paper)`. It cannot print a denominator, since the combinations an
   unbound property dropped were not run.
7. **Should `intersect collate` be able to fail on a `violated` cell?** This is RFC-0079's
   open question 1. The position is the same: not by default, and by the same config key if
   one is added. That key is now `fail_on_violated`, on a binding only
   ([RFC-0079's fifth amendment](0079-rules-read-another-corpus-through-a-role.md#amendment--a-binding-may-fail-on-a-violated-verdict-2026-12-25)).
   A collation does not take it yet, so this question stays open.

## Amendment — a collation is landed whole, and runs one pod per seat (2026-12-21)

§10 said a collation writes nothing, and open question 3 left two things to Phase 6: how a
collation is landed, and how it runs on a cluster. This is the decision, taken on #2355. It
adds `--land` to `intersect collate` and a collation to `cluster workflow`. It changes no
column, no cell and no exit status of a collation that is not landed.

**1. The record is RFC-0079's, with a row per cell.** `intersect collate <name> --land` commits
`.yidam/runs/intersect/<name>/record.json`. A collation and a binding share a directory under
`.yidam/intersections/`, so their names cannot collide there either. The record names the
template at its pin and every seat at its own, once each, and then holds one row per cell,
norm by norm and in the file's seat order within each norm:

```json
{
  "format_version": 1,
  "collation": "reviewing",
  "version": "0.33.0",
  "template": { "corpus": ".", "role": "submission", "pin": "local" },
  "seats": [
    { "seat": "harbor", "corpus": "harbor-2026", "pin": "4be19a0c…" },
    { "seat": "ridgeline", "corpus": "ridgeline-2026", "pin": "77e2c1d0…" }
  ],
  "rows": [
    {
      "norm": "standard/under-reviewed",
      "seat": "harbor",
      "alignment": "aligned",
      "counts": { "applies": 2 },
      "applies_to": ["submission/0417", "submission/0533"],
      "rests_on": [
        {
          "corpus": ".",
          "pin": "local",
          "files": [{ "path": ".yidam/intersections/reviewing.toml", "sha256": "c80b…" }]
        },
        { "corpus": "harbor-2026", "pin": "4be19a0c…", "files": [] },
        {
          "corpus": ".",
          "pin": "local",
          "files": [
            { "path": ".yidam/roles/submission/role.toml", "sha256": "5d0c…" },
            { "path": ".yidam/corpus/standard/under-reviewed.yml", "sha256": "a91e…" }
          ]
        }
      ]
    }
  ],
  "gaps": []
}
```

A row is one cell of the report (§8) with `norm` beside it and `rests_on` added. Its packages
are the three RFC-0079's landed record gives a row: the host's, with the collation file, and
with `digest` when the row's seat is the host; the seat's, with its lock pin, when the seat is
a dependency; and the template's, with `role.toml` and the files this one norm used. A row's
packages name its own seat and no other, so a moved pin makes that seat's rows stale and
leaves the other columns current. `gaps` is the report's, each with its seat.

The pointers are a binding's, `/rows/*` and `0/rests_on`, so the one `[[derive.records]]`
mapping RFC-0079 gives holds a collation's record too, and `derive check` holds each row to
its pins as it holds a binding's.

**2. One unpinned seat refuses the landing.** `--land` refuses unless the template and every
seat are pinned, or are the host at `HEAD`, as `intersect run --land` refuses. A live path
seat, a seat not the copy `tonpa.lock` pins, and a collation file, `tonpa.toml`, `tonpa.lock`
or local input that differs from `HEAD` each stop it, and nothing is written. The message
names the seat.

The other columns are not landed without it. A landed row is a receipt for named inputs, and
a record that leaves out a seat the file lists reads as a record of every seat the file
lists. That is the failure §5 quotes RFC-0026 on, made worse by a commit. A host that wants
the other columns landed takes the seat out of the collation file and commits that. The
record then rests on a file that lists only the seats it holds, by hash, and a reader sees
the absence in the file's history. The Alternatives already leave an exempt venue out of
the file in the same way.

**3. A withheld cell refuses the landing.** A table with a withheld column, a seat that was
not read (`seat-not-read`), may not be landed. Neither may one with a cell withheld for its
rule, or a measure this build declined. This is RFC-0079's rule that a record with a row
missing reads as a record of all of them, applied per cell. A seat that was not read differs
from an unpinned one in one way that settles it. It supports no statement about any pinned
input: it failed on the machine that ran it, because a copy was not installed or a map named
a class its corpus does not declare. A record cannot rest on that, and `derive check` could
never say when it went stale. The repair is the same as decision 2: read the seat, or take
it out of the file.

§5 still holds for printing. `intersect collate` without `--land` prints every column it can
and withholds the rest by name. Only the commit is whole or nothing.

**4. The independence clause is what makes a partial file safe, not a partial record.** §7
says a column is the same whatever the other seats are and whether they could be read. So
taking a seat out of the file leaves every remaining column as it was, and the record landed
from the shorter file holds the same rows for them. The suite lands both and compares them.

**5. A collation is a cluster step, one pod per seat.** `cluster workflow` adds a step
`intersect/<name>` for each collation, as RFC-0079's second amendment adds one per binding,
after every capability. A collation's step is three tasks where a binding's is two:

| task | what it runs |
|---|---|
| one `seat` pod per seat | `cluster step intersect/<name> --seat <seat>`: installs the template and that seat from the vault or the lock url, evaluates the one seat at the pin, and puts its column in the vault |
| the `collate` pod | `cluster step intersect/<name> --columns <outputs>`: reads every seat's column from the vault, collates them, refuses what `--land` refuses, and builds the record on the pin |
| the `land` pod | the lander every intersection has, unchanged |

A seat pod evaluates exactly what `intersect collate` evaluates for that seat, through the
same function. Its column names its seat and nothing of the collation's other seats, so a
seat over the same pin with the same maps gives the same column bytes in any collation, and
the vault holds them once. The `collate` pod refuses a column built at another pin, a column
for a seat the file does not list, two columns for one seat, and a seat with no column. A
seat pod that fails stops the step, since its seat would have no column, and decision 3
refuses a table without it.

Without `--columns`, `cluster step intersect/<name>` evaluates every seat in its own pod and
builds the same record. The suite holds the two paths, and `--land` from a checkout of the
landed branch, to the same bytes.

A collation with a seat or a template no pod can install is not a step, as a binding is not
(RFC-0079, third amendment). The workflow's header names it, and its record lands from a
checkout.

A collation that is wrong on its own is refused by `cluster workflow`, and nothing is written
(#2770). So is one with a seat whose maps contradict each other. `collate` withholds that seat
and reads the others (§5), but no table that withholds a seat lands.

**What this does not decide.**

- **A seat pod is not landed on its own.** Its column is a vault object, not a commit, and
  the lander refuses an `intersect/<name>` step record that is not one commit writing the
  record. A landing per seat would be `k` records that each read as the table.
- **Fewer pods.** A collation of many small seats might be cheaper in one pod. The workflow
  always fans out; a host that wants one pod runs the step without `--columns`.

**Falsifier.** This amendment is wrong if a record landed from the seat pods differs in a byte
from one landed with `--land` from a checkout of the same pin, or if a column differs
between a collation and the same seat collated alone. The cluster suite runs §7's four
planted cases through the seat pods, compares the columns' digests, and lands the table.
