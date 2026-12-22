# RFC-0080 — A class reads its fit from what its instances carry

- **Status:** Implemented
- **Commands:** `fit`
- **Track:** I63
- **Relates to:**
  - #2131 (nothing reports how far a class has drifted from what it declares), which this
    answers, and #2130, the epic whose measurement it has to reproduce.
  - RFC-0078 (a declaration reads its review state from history). Its `review` is derived for
    every declaration and read by no report about fit. This RFC is a reader of it (§4).
  - RFC-0001 (the report contract). `fit --format json` is a report under that contract: a
    schema entry and a golden (§7).
  - [`docs/post-genesis-measurement.md`](../post-genesis-measurement.md), for two rules this
    RFC keeps: a state is reported with how long it has held, and a norm is measured before
    anything gates on it.
- **Versioning layers touched:**
  - **CLI.** One command, `yidam fit`, and two rows in `cohort` (§6). No lint check, no
    severity and no flag on an existing command.
  - **Reports.** `report.schema.json` gains the `fit` report, with a golden pair. The
    `classes` key it shares with `graph` becomes a `oneOf` (§5).
  - **Prelude.** `GRAPH.md` gains one sentence (§7). No rule changes.
  - **MCP contract, SDKs, parity, class schema.** None. No `.ont.yml` key is added.
  - **The bump.** Minor for the CLI. A derived repository owes nothing on upgrade.
- **Downstream reference case:**
  - The nineteen local derivations measured for #2130 on 2026-12-03: about 26,900 commits,
    238 classes, 11,372 instances and 44,661 links between instances.

## Summary

`yidam fit` prints, for each class, where its declarations and its instances have parted:
the relationships its instances author that it does not declare, the edges it declares that
nothing authors, the properties it declares that nothing carries, and whether it has stated
an `edge_policy` at all. An undeclared relationship is dated: the report says how many
commits it has stood undeclared.

It is read-only and exits zero. It reads the predicates `lint` already runs and reports
them where `lint` is silent by design. Nothing gates on it, and `characteristic` keeps its
meaning. `cohort` gains two rows that ask the same question of ontology *change* across
derivations.

The ontology is confirmed once, at bootstrap. This is the first surface that asks afterwards
whether it still fits.

## Problem

### The ontology is written once and read forever

`docs/ontology/what-an-ontology-is.md` says a class file is written at bootstrap and is what
every gate reads afterwards. The gates run in one direction: an instance is checked against
its class. Nothing checks the class against its instances.

So a class can go on declaring an edge no instance has authored since genesis, and a corpus
can carry a third of its links on a relationship no class names. Both are legal, and neither
is visible from inside the repository.

### `lint` is silent where the drift is, and it is right to be

`unlicensed_edge` in `yidam/cli/src/cmd/lint/checks/edges.rs` skips a class whose
`edge_policy` is `characteristic`, and a class whose `edges:` is empty. `GRAPH.md` gives the
reason: under `characteristic` a verb outside `edges:` is "a deliberate coinage", and silence
about edges is still silence.

That is a rule about what may be *refused*. It is not a rule about what may be *counted*. Of
the 238 classes measured, 135 are `characteristic`, 63 `exhaustive` and 40 state no policy.
The undeclared relationships are in the `characteristic` corpora, which is where `lint` says
nothing:

| Corpus | Undeclared relationships | Links on them | Share of its links |
|---|---|---|---|
| `traffic-design` | 22 | 882 | 41% |
| `ohio-education-funding` | 139 | 221 | 39% |
| `allen-county-ohio` | 23 | 656 | 36% |
| `city-engine` | 3 | 387 | 30% |

The shapes differ, and the difference is the finding. In `allen-county-ohio` one
`relates-to` pair carries 431 links, and in `city-engine` one `related-to` pair carries 235:
a generic verb standing where a model would be. In `ohio-education-funding` 102 of the 139
are authored exactly once: a verb coined per link. Neither is a typo, and neither is what a
class "defined by" its `edges:` looks like.

### A declaration nothing uses is read by every gate

Across the nineteen, 65 of 843 edge declarations name a relationship no instance authors,
and 18 of 1,054 declared properties are carried by no instance. `query`, `licensed_edges`
and the editor's completion all offer them. Nothing says which declarations are load-bearing
and which were a guess at genesis that the corpus never took up.

### The ontology accretes and does not prune

Of about 26,900 commits, 182 after the root touch a class file. Among them, 58 add a
property and 68 add an edge, while 8 remove a property and 3 remove an edge. No class was
renamed in any of the nineteen.

That may be the right history for all of them. The point is that nobody can tell, because
the reading that would tell them was three scratch scripts over `git log`, run from outside.

### What exists, and what does not join

- `yidam graph` prints every class with its declarations, and every node with its links. It
  does not compare them.
- `yidam replay` reads per-class orphans and uncited nodes across history. It reads nothing
  about declarations.
- `history.rs` already replays class blobs per commit, and `Age` already counts a condition
  in corpus-touching commits.
- RFC-0078 derives who wrote each declaration. No report reads it beside usage.

Each half is in the tree. Nothing joins them into an answer about one class.

## Proposal

### 1. The command

```sh
yidam fit                # every class the corpus owns
yidam fit --class gage   # one class
yidam fit --format json
```

`--format` is the flag every report takes. A class the corpus does not declare is refused,
and the refusal lists the classes there are. That is the command's only failure.

It reads the working tree, as `lint` and `graph` do, and git history for §3 and §4 only. It
writes nothing. It exits zero whatever it finds: there is no `--strict`, because a verdict
needs a threshold and no corpus has declared one (§Open questions).

It reads the classes the corpus owns. A class installed from a dependency under
`.yidam/tonpa/` is another sangha's declaration and is not reported.

### 2. Four readings per class

Every reading is stated against a predicate the tree already runs, so `fit` and `lint`
cannot come to disagree about what a declaration covers.

**`edge_policy`.** One of `exhaustive`, `characteristic` or `unstated`: the words `yidam
schema` publishes for the key. `declares_edges` is beside it, as `licensed_edges` spells that
one. A class with an empty
`edges:` has named no relationships. Its instances' links are listed under `undeclared`
like any other, and `declares_edges: false` is what tells a reader the list is the class's
whole vocabulary rather than its overflow.

**`undeclared`.** The relationships instances of the class author that the class does not
declare. The predicate is `unlicensed_edge`'s, with its two exemptions lifted: the policy is
not consulted, and an empty `edges:` does not skip the class. A link counts when it lands on
another instance, which is `Edges::instance_links`: the `instance-of` link, a citation into
`catalog/` and a dangling edge are not relationships here either.

Each row carries the relationship, how many links bear it, how many nodes author it, the
classes those links land on, and `since` (§3).

**`unauthored`.** The `edges:` entries no link exercises. An entry is the triple RFC-0078
keys a declaration by: `relationship`, `target` and `direction`. It is exercised when at
least one link bears the relationship and joins the two classes the way the entry says:

| `direction` | Exercised by |
|---|---|
| `out` | an instance of this class authoring the relationship onto an instance of `target` |
| `in` | an instance of `target` authoring it onto an instance of this class |
| absent | either |

An entry with no `target` is exercised by a link onto any class, as `edge_target_class`
reads it.

**`uncarried`.** The `properties:` entries no instance of the class carries. A property is
carried when the key is present under an instance's `properties:`, whatever its value. A
class with no instances lists every property, and its `instances: 0` says why.

Each class also carries two counts, `instances` and `links`, so every row can be read as a
share. `links` is the class's own authored links that land on another instance.

### 3. `since`: how long a relationship has stood undeclared

A count of undeclared links is a level. `GRAPH.md` §"Residence time" says a level has no
clock, and that the measurable quantity is how long the condition has held.

The condition for a pair (class, relationship) holds at a commit when both are true there:

1. at least one instance of the class authors a link bearing the relationship onto another
   instance;
2. the class file at that commit has no `edges:` entry naming the relationship.

`since` is the commit at which the condition began to hold without interruption up to
`HEAD`, its date, and the number of corpus-touching commits it has held for. That is `Age`
in `history.rs`, unchanged: commits and not days, and only commits that touched
`.yidam/corpus`.

A relationship that was declared and later undeclared dates from the commit that removed
the declaration. One that was authored, dropped and authored again dates from the second
authoring. Both follow from reading the condition per frame, as `open_question_age` does.

The class file is read **at each commit**, not at `HEAD`. Reading today's `edges:` over the
whole walk would date every relationship declared last month as never undeclared, and every
one undeclared last month as undeclared since its first use. `Frame::claim_fields` is built
per frame from the class blobs for the same reason.

`since` is absent, and never null, where history cannot say: outside a git repository, in a
shallow or partial clone, and for a pair that exists only in uncommitted edits. Those are
the cases RFC-0078 §5 lists, for the reasons it gives.

**Cost.** One replay of the corpus, the walk `orphan-in` and `replay` already share. Each
frame parses the links of the nodes that changed. It runs once per `fit`, and not at all
when no class has an undeclared relationship.

### 4. `review` beside usage

Each `unauthored` and `uncarried` row carries the `review` RFC-0078 derives for that
declaration: its state and its writer commit. It is absent where RFC-0078 leaves it absent.

This is the first report to read the field beside whether the declaration is used. The join
is the point: an edge nothing authors that a tool `drafted` is a different finding from one
a person wrote at genesis and the corpus grew away from. The writer commit also dates the
declaration, which is the only clock these two readings get in this RFC (§Open questions).

`fit` reads the field and derives nothing. It calls the function `graph` and
`licensed_edges` call.

### 5. The output

Text, one block per class, classes by name. Rows under `undeclared` are ordered by links,
most first, then by relationship. A class with nothing to report prints one line, because a
reader checking a class needs to see that it was read.

```text
fit: 3 classes, 195 instances, 640 links between instances
     2 undeclared relationships over 65 links · 1 edge nothing authors
     1 property nothing carries · 1 class with edge_policy unstated

concept  (unstated, declares edges · 96 instances, 152 links)
  edge_policy is unstated
  fits what it declares

gage  (characteristic, declares edges · 41 instances, 187 links)
  undeclared relationships
    related-to      64 links from 22 nodes, onto concept, reach   since 2026-03-04, 118 commit(s)
    calibrated-by    1 link from 1 node, onto source              since 2026-11-20, 3 commit(s)
  declared edges nothing authors
    out superseded-by -> gage                                     unattested 2b7e91c0
  declared properties nothing carries
    datum                                                         drafted 8d35441c

reach  (exhaustive, declares edges · 58 instances, 301 links)
  fits what it declares
```

JSON carries the same facts, with full object names:

```json
{
  "corpus_dir": ".yidam/corpus",
  "totals": {
    "classes": 3, "instances": 195, "links": 640,
    "undeclared_relationships": 2, "undeclared_links": 65,
    "unauthored_edges": 1, "uncarried_properties": 1, "policy_unstated": 1
  },
  "classes": [
    {
      "class": "gage",
      "edge_policy": "characteristic",
      "declares_edges": true,
      "instances": 41,
      "links": 187,
      "undeclared": [
        {
          "relationship": "related-to", "links": 64, "nodes": 22,
          "targets": ["concept", "reach"],
          "since": { "commit": "…", "date": "2026-03-04", "commits": 118 }
        }
      ],
      "unauthored": [
        { "relationship": "superseded-by", "target": "gage", "direction": "out",
          "review": { "state": "unattested", "commit": "…" } }
      ],
      "uncarried": [
        { "name": "datum", "review": { "state": "drafted", "commit": "…" } }
      ]
    }
  ]
}
```

`edge_policy` and `review.state` are plain strings in the schema, for the reason RFC-0078 §5
gives: a later word must not stop a reader working.

An absent fact is an absent key, never a null. An `unauthored` row leaves out `target` when
the entry names none, and `direction` when the entry states none. The text prints the
writer commit cut to eight characters, and the JSON carries it whole.

`graph` already publishes a top-level `classes`, holding class definitions. The schema keeps
one key and makes its items a `oneOf`: a definition has a `label`, and a fit row has an
`edge_policy`. A typed reader narrows on the field it needs.

With `--class`, `totals` cover the class listed and nothing else.

The `totals` are the #2130 table for one corpus. A relationship declared at both ends is two
`edges:` entries on two classes, and `unauthored_edges` counts entries: the report is about
declarations, and a declaration is what a person would delete.

### 6. Two rows in `cohort`

`fit` answers about one corpus at `HEAD`. Whether ontology *change* follows the prelude is a
question about the rule, and `cohort` is the instrument for those. Two rows, each quoting
the sentence it reads, both from `GRAPH.md` §"Changing a class":

| `id` | Statement | Reads |
|---|---|---|
| `class-change-argued` | "The **argument** — why the class was wrong — belongs in `.yidam/decisions/`" | of the commits after the root that change a class file, how many add or change a file under `.yidam/decisions/` in the same commit |
| `migration-recorded` | "Each applied migration writes a record to `.yidam/migrations/` naming the operation" | of the commits that lead with `migrate:` and change a class file, how many touch a file under `.yidam/migrations/` |

As measured for #2130, the first reads 56 of 182 and the second 0 of 12.

As built, and run over the same nineteen on 2026-12-04, the rows read 57 of 183 and 0 of 12.
A plain `git log --name-only` reading of the nineteen agrees with the rows. No class file
changed in any of them after the first measurement, so the one commit is a difference in
the scripts, and it is not explained here.

The second row needs its reading stated, because the sentence is about the command. A
hand-written `migrate:` commit broke no rule: no `yidam migrate` operation was applied. The
row measures **reach**: how much of the restructuring practice went through the command
that writes the record. Zero of twelve is a finding about the command set, which is #2133,
and not about twelve commits. `cohort` already reads a rule that lost everywhere as one
finding about the rule.

The second row counts a commit that touches the directory, where the first draft said
"adds". A record is written once and not edited, so the two readings agree, and the commit
reader `cohort` shares gives paths without a status.

Both rows leave out merge commits, which list no paths. Each row is held only when every
counted commit qualifies, and the evidence carries the ratio.

Both rows are `unmeasurable` for a member with no such commit, and `vintage` for a member
whose vendored `GRAPH.md` does not hold the sentence. No rate is normalised by age.

### 7. Tests and prose

- **Unit tests** for each reading in §2 over a scratch corpus, including the two lifted
  exemptions, each row of the direction table, and a class with no instances.
- **`since`** over a scratch repository: declared then undeclared, authored then dropped
  then authored, and each absent case in §3.
- **Agreement with `lint`.** One test holds that under `exhaustive`, the links `fit` lists
  as `undeclared` are exactly the links `unlicensed-edge` reports. That is what keeps the
  shared predicate shared.
- **Goldens.** `fit.json` and `fit.txt` in `reports/basic/expected`. The staged fixture has
  to reach every new schema path: at least one row of each reading, and `since`. Its
  uncarried property is declared `required: false`, so no gate finding joins the fixture.
- **`cohort`.** The quote test in `tests/suite/cohort.rs` holds the two statements to
  `GRAPH.md`.
- **Prose.** The CLI reference gains the command under "Measuring the corpus", and
  `GRAPH.md` §"Changing a class" gains one sentence naming it as what to read first.

## What this does not touch

- **Lint.** No check is added and none changes. `unlicensed-edge` skips what it skipped.
  2,250 Info findings would be a level with no clock, in the one report a person reads on
  every commit.
- **What `characteristic` means.** A coinage stays licensed. `fit` says how many there are
  and for how long. It does not call one wrong, and its text never uses the word.
- **The class file.** No key is added. A class cannot declare "this edge is expected to be
  unused", and this RFC does not start that vocabulary.
- **`due` and `cycle`.** Whether the ontology is on a clock is #2132, which reads this
  report. Nothing here is owed.
- **`propose`.** Drafting a declaration from a row is #2134, answered by RFC-0096.
- **What was asked for and not modeled.** `covers`, `record` and `query` compare the
  declarations with the questions. That is #2135. This report compares them with the
  instances. (Since RFC-0095 its last section makes the other comparison.)
- **A kuten.** No band is proposed. RFC-0028 retired the `classes` bands of `inquiry`, and
  nothing here revives them.
- **MCP.** No tool. An agent that needs the report runs the command (§Open questions).

## Migration & compatibility

A derived repository owes nothing. No authored file changes and no finding appears in any
gate. The command is new, so no existing output moves.

`cohort --format json` gains two entries in its norm list. A reader that iterates the list reads
them, and one that looks a norm up by `id` is unaffected.

The release note says what the command is for and that it gates nothing. No upgrade note is
owed.

## Alternatives considered

- **A section of `yidam graph`.** The graph report is the declarations and the nodes as they
  are, and the editor and the web export read it whole. Fit is a join over them plus a replay
  of history. Every reader of `graph` would pay for a replay it does not want, which is the
  cost RFC-0078 §5 already had to confine to the JSON rendering. `graph` also has no totals,
  and the totals are what #2132 reads.
- **An Info check in `lint` for a coinage under `characteristic`.** `GRAPH.md` says that
  relationship is "not reported", and a class that chose the policy chose that. Reporting it
  in the gate's own output reverses the choice without the class saying anything new.
- **A series in `yidam replay`.** `replay` is one row per commit, and fit is one reading at
  `HEAD` with ages. A series of undeclared links over time is a fair second surface once the
  reading exists. It is not the first one: a person deciding what to declare needs the rows.
- **A compiled list of generic verbs** (`related-to`, `relates-to`), reported as a share.
  The two worst cases measured are exactly those words. A list in the binary is still a
  vocabulary no corpus declared, and the next corpus spells it `associated-with`. The row
  already carries its links beside the class's total, so the share is there to read.
- **Reporting a vocabulary held in a description.** #2130 counted 56 string properties
  whose description opens with an `a | b | c` list and that declare no `values:`. The count
  came from a pattern over prose, and some of those properties carry an argument after the
  tag, so they cannot become `values:` as they stand. A report whose rows a person must
  re-read to believe is not this report. Left out, with a better reading named in
  §Open questions.
- **Crediting a declaration at either end.** `GRAPH.md` has `migrate edge` rewrite "the
  declaration at both ends", and the #2130 scripts credited either. `unlicensed-edge` reads
  the authoring class alone. Two predicates for one word is how a report and a gate drift,
  so `fit` takes the gate's. The draft of this RFC expected the counts to differ from
  #2130's. As built they do not: the nineteen hold 214 undeclared pairs over 2,250 links.
  `unauthored_edges` does differ, 114 against 65. #2130 counted an entry as used when any
  link bore its relationship, and §2 also asks that the link join the two classes named.
- **Keep the scripts.** They are three files outside the repository, they need Ruby and
  Python, and they cannot be run by the agent whose session-start hook reads `due`.

## Open questions

1. **Does a string property with few distinct values belong in the report?** For a `string`
   property with no `values:`, the count of distinct values over the instances carrying it
   is exact, where the description pattern was a guess. It has not been measured. It goes in
   only if the measurement shows it separates a real vocabulary from a free-text field.
2. **Do `unauthored` and `uncarried` get a residence time?** An edge authored for a year and
   then abandoned reads the same here as one never authored. Telling them apart is a second
   condition over the same replay. The writer commit from `review` is what stands in for it
   until a corpus shows the difference matters.
3. **Is the same commit the right window for `class-change-argued`?** A decision recorded in
   the commit before the class change is argued and reads as unargued. The row is specified
   as it was measured. A window of commits, or a link from the decision file to the class,
   would both be stricter readings to try against the nineteen first.
4. **Does a rewording count as a class change?** 116 of the 182 commits touch a description.
   A commit that only rewords one changed no declaration's key, and may owe no argument.
   Narrowing the row to commits that add, remove or retype a declaration is the likely
   answer, and it changes the denominator, so it is measured before it is chosen.
5. **A mirrored ontology.** `city-engine` held 67 class files mirrored from another corpus
   and accounts for 29 of the 182 commits. §1 excludes classes under `.yidam/tonpa/`. A
   mirror committed into `.yidam/corpus/` is indistinguishable from an owned class, and
   whether anything should distinguish it is not settled here.
6. **An MCP tool.** `licensed_edges` tells an agent what a class declares. An agent drafting
   a link under `characteristic` would be helped by knowing a verb is already in use 64
   times undeclared. That is an argument for a field on `licensed_edges`, not for a second
   tool, and it waits on the dialogue in #2134 showing the need.
7. **A threshold.** There is no `--strict` because no number here is a failure. If #2132
   puts the ontology on a clock, the interval is the corpus's to declare, and this report
   stays a reading.
