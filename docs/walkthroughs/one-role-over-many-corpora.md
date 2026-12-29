# One role over many corpora

*A programme office asks three venues one question. Each venue writes its submissions in its
own words. One file says how each set of words fills the office's role, and one command prints
the answer as a single table.*

**Recorded demonstration.** The design is [RFC-0086](../rfcs/0086-a-role-is-read-against-many-subjects.md), and this page
is its reference case. The four corpora on it are not under `examples/`. The CLI suite builds
them as scratch repositories, side by side, and re-runs every command on this page against
them. Every file shown below is a file in that set, and every block that starts with `$ yidam`
is what the command printed. The office's corpus is `review-standards`, and every command runs
inside it.

## The question

The office keeps standards for reviewed venues. One of them is about reviewing itself: a paper
should have at least three reviewers. Another is about the record: a venue should write down
what it decided about each paper. The office wants each venue's answer to both, in one place.

It writes the question once, against a role of its own, `submission`. The role names two
classes, `paper` and `reviewer`, the relationship `reviewed_by` between them, and one property,
a paper's `decision`:

```toml
# review-standards/.yidam/roles/submission/role.toml
description = "A submission to a reviewed venue, and who reviewed it."

[norms]
class = "standard"
selects = "selects"
judges = "judges"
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

The first standard is a node whose `selects` is the question. `#reviewed_by<3` counts a
paper's reviewers, so the papers it selects are the answer:

```yaml
# review-standards/.yidam/corpus/standard/under-reviewed.yml
class: standard
label: under-reviewed
description: under-reviewed
properties:
  selects: 'paper[#reviewed_by<3]'
```

The second, `standard/decision-recorded`, selects every `paper` and is judged by a Rego
module beside the role. A paper with a `decision` is `satisfied`, and one without is
`violated`. The standard lists what the module reads of a paper under `reads`:

```yaml
# review-standards/.yidam/corpus/standard/decision-recorded.yml
class: standard
label: decision-recorded
description: decision-recorded
properties:
  selects: 'paper'
  judges: recorded.rego
  reads: [decision]
```

```rego
# review-standards/.yidam/roles/submission/recorded.rego
package norm

import rego.v1

decided(t) if {
	some n in input.nodes
	n.id == t
	n.properties.decision
}

satisfied contains t if {
	some t in input.selected
	decided(t)
}

violated contains t if {
	some t in input.selected
	not decided(t)
}
```

Neither standard names a venue. Both are written in the role's words, and nothing else.

## Three vocabularies

Each venue keeps its own corpus, and none of them was written with the office in mind.

**`harbor-2026`** says it the role's way. A `submission` is `reviewed-by` a `pc-member`, the
link is written from the submission, and the decision is its `outcome`. Four submissions:
`h-101` and `h-104` have three reviewers each, `h-102` has one, and `h-103` has none and no
outcome yet.

**`ridgeline-2026`** splits a paper in two, `main-track-paper` and `position-paper`. Its
reviewer is a `referee`, and the link is written from the referee's end, as `reviews`:

```yaml
# ridgeline-2026/.yidam/corpus/referee/f-1.yml
class: referee
label: f-1
description: f-1.
links:
  - target: ../main-track-paper/m-7.yml
    relationship: reviews
  - target: ../main-track-paper/m-8.yml
    relationship: reviews
  - target: ../position-paper/p-2.yml
    relationship: reviews
```

Three papers. `m-7` has three referees, `m-8` two and `p-2` one. Each carries a `verdict`, in
words of the venue's own: `accepted` or `rejected`.

**`tidewater-2026`** keeps a `submission` with a `status`, and no reviewers at all. Three
submissions: `t-31` is `accept`, `t-32` is `desk-reject`, and `t-33` has no status.

All three are path dependencies of `review-standards`.

## The collation

The office says how each venue fills the role in one file, a collation. `[template]` names the
role. Each `[[seats]]` entry names a venue and gives its three maps: the venue's classes for
each role class, the venue's property for each role property, and the venue's relationship
for each role relationship, with the way round it is written.

```toml
# review-standards/.yidam/intersections/reviewing.toml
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

[seats.classes]
paper = ["submission"]

[seats.properties.paper.submission]
decision = "status"
```

The maps are the office's claims about the venues. The office, not ridgeline, says that a
`position-paper` counts as a paper. Ridgeline's `verdict` is bound for its main-track papers
only, and tidewater's seat binds no `reviewer` and no `reviewed_by`, because it has none to
bind.

## The table

```text
$ yidam intersect collate reviewing
reviewing: template `.` role `submission` (local)
  seat `harbor` (`harbor-2026`) (unpinned)  read
  seat `ridgeline` (`ridgeline-2026`) (unpinned)  read
  seat `tidewater` (`tidewater-2026`) (unpinned)  read

  norm                        harbor                        ridgeline                                            tidewater
  standard/decision-recorded  3 of 4 satisfied, 1 violated  2 of 2 satisfied, partial (unasked: position-paper)  2 of 3 satisfied, 1 violated
  standard/under-reviewed     applies to 2                  applies to 2                                         not asked

  harbor:
    missing-property  paper.decision  on submission  at submission/h-103  (standard/decision-recorded, standard/under-reviewed)

  ridgeline:
    unbound-term  paper.decision  on position-paper  (standard/decision-recorded)

  tidewater:
    unbound-term  reviewer
    unbound-term  reviewed_by  (standard/under-reviewed)
    unaligned-norm  reviewed_by  (standard/under-reviewed)
    missing-property  paper.decision  on submission  at submission/t-33  (standard/decision-recorded)
```

There is a row per standard and a column per venue. Each column is what `intersect run` says of
that venue alone, through that venue's maps, and the suite holds the command to that. Read
across, `standard/under-reviewed` answers the office's question: two papers at
harbor, two at ridgeline, and at tidewater the question was not asked.

**Not asked is not zero.** Tidewater keeps no reviewers, so nothing in its corpus can say a
paper had fewer than three. A `0` in that cell would say the venue reviews well. The cell says
`not asked`, and its gaps say why: `reviewer` and `reviewed_by` are unbound, and so the norm
that counts `reviewed_by` is `unaligned`. In `--format json` the cell holds the seat and the
word `unaligned`, and nothing else. There is no count in it to add up.

**The counts have names.** The text table prints counts. `--format json` holds, beside each
count, the ids it counted in the venue's own vocabulary: `submission/h-102` and
`submission/h-103` at harbor, and `main-track-paper/m-8` and `position-paper/p-2` at
ridgeline. Ridgeline's link is written the other way round, and the count is still of
referees per paper, because the seat said `reversed`.

**Partial is not violated.** Ridgeline's seat binds `decision` for `main-track-paper` and not
for `position-paper`. The rule could not tell a position paper whose verdict is unbound from
one that has none. So `position-paper` is `unasked`, and `p-2` is neither counted nor judged.
The gap `unbound-term paper.decision on position-paper` names the standard it cost. The fix is
one more table in the collation, `[seats.properties.paper.position-paper]`.

**The gaps are per venue.** Harbor's `h-103` has no outcome, so it is a `missing-property`, listed
under both standards that select it. The seat binds `decision`, and the node has none. Tidewater's `t-33`
is the same. These are true things about the venues, and none of them stops the run.

## Checking the maps

`intersect check` reads the same file, applies each norm's law per seat, and fails on any gap:

```text
$ yidam intersect check reviewing
reviewing: template `.` role `submission` (local)
  seat `harbor` (`harbor-2026`) (unpinned)  read
  seat `ridgeline` (`ridgeline-2026`) (unpinned)  read
  seat `tidewater` (`tidewater-2026`) (unpinned)  read

  norm                        harbor                        ridgeline                                            tidewater
  standard/decision-recorded  3 of 4 satisfied, 1 violated  2 of 2 satisfied, partial (unasked: position-paper)  2 of 3 satisfied, 1 violated
  standard/under-reviewed     applies to 2                  applies to 2                                         not asked

  harbor:
    missing-property  paper.decision  on submission  at submission/h-103  (standard/decision-recorded, standard/under-reviewed)

  ridgeline:
    unbound-term  paper.decision  on position-paper  (standard/decision-recorded)

  tidewater:
    unbound-term  reviewer
    unbound-term  reviewed_by  (standard/under-reviewed)
    unaligned-norm  reviewed_by  (standard/under-reviewed)
    missing-property  paper.decision  on submission  at submission/t-33  (standard/decision-recorded)

failed: a norm was refused, a seat was not read, or a map left a gap
```

`collate` exits 0 over the same gaps. It is the reading, and a gap is part of what it reads.
`check` is the gate: an office that wants every venue fully mapped runs it in CI. A seat whose
corpus is not installed, or whose maps name a class its corpus does not declare, would be
withheld from both, with its column still printed.

## What the table does not say

**A list that is missing is not noticed.** Ridgeline's cell is `partial` because
`standard/decision-recorded` lists `decision`. Leave the `reads` line out, and the cell is
`2 of 3 satisfied, 1 violated` and `aligned`. The violated paper is then `p-2`, which has a
verdict, `accepted`. The rule was handed `p-2` with no decision and judged it. The report
translates a `selects`, so it knows which terms that needs. It does not read a module, so it
cannot tell that a list is missing or leaves a property out. The gap
`unbound-term paper.decision on position-paper` is still printed, and it names no standard. A
gap with no standard beside it is worth reading against the modules.

**The columns do not measure the same thing.** Ridgeline counted two classes as papers, and
harbor one. That is in the maps, which the office commits, and nowhere in the table.

**The decisions are not on one scale.** The `decision-recorded` row asks only whether a
decision was written down. Harbor writes `accept` and `reject`, ridgeline `accepted` and
`rejected`, tidewater `accept` and `desk-reject`. The row is sound because it never compares
them. A standard about acceptance would need them on one scale first, and a collation maps
names, not values. That is RFC-0086's open question 5. Until it is answered, a standard that
compares a value across venues belongs in each venue's own words, or nowhere.

**There is no total.** The table has no sum, mean or rank across venues, and the report has no
field for one. Adding up a row is the reader's step, taken knowing the two points above.

## Three runs, and one table

Before `collate`, the office's route was a binding per venue: three files in three venue
repositories, each depending on the office's corpus, and three `intersect run` reports. Each
report says the same as its column here, and lists the ids under each norm in text. The
collation is one file in the office's own corpus. Its table puts the office's question on one
row. It prints tidewater's `not asked` in that row rather than in a third report, and it would
still print a column for a venue that could not be read. A reader of three reports has to
notice a missing one.

## What this example does not show

- **A pinned seat.** All three venues are live paths, so every seat reports `unpinned`.
- **A seat that cannot be read.** The suite plants one, a venue that is not installed, and
  checks that the other columns are unchanged by it.
- **A predicate that makes a cell `partial`.** Neither standard puts one on `decision`. A
  `selects` such as `paper[decision = "accept"]` would be `partial` at ridgeline as
  `standard/decision-recorded` is, with `position-paper` unasked. The suite holds that case too.
- **A landed collation, or a collation as a cluster step.** Every command here reads and
  writes nothing.
