# Curriculum map walkthrough

*A head of department can hold every syllabus, scheme of work and paper for a course and still
not be able to say which outcome nothing assesses — because the question is about something
missing, and a folder of files has no place to put an absence.*

**This is a sketch.** There is no `examples/` corpus for it. What is runnable is the seed set at
[`samudaya/examples/curriculum-map/`](../../samudaya/examples/curriculum-map/). The command
output below was produced by running those commands against a scratch corpus built from the
ontology on this page, seven outcomes and nine other nodes, kept out of this repository. It is
not held by the transcript gate that re-runs the worked pages, so if you change the ontology it
will not go red. Run the commands yourself before you trust the numbers.

Curriculum mapping, and the constructive alignment it serves, are real conventions: you state
the outcomes, you plan teaching toward them, and you assess them. The course, the awarding body
and every paper here are invented.

## The work, before a corpus

A course is documented in four places that each answer a different question. The specification
says what the outcomes are. The scheme of work says which unit is taught when. The lesson plans
say what happens in a room. The papers say what is tested.

The conventional way to join them is a grid in a spreadsheet: outcomes down the side,
assessments along the top, a tick where one tests the other. It is a good tool, and it is
maintained by whoever last had the afternoon to do it. A new outcome is added to the
specification in September and the grid is not touched until the next review, so for a year the
grid says what was true of last year's course.

The question the grid exists to answer is the one it answers worst. An empty row is easy to see
in a ten-row grid and invisible in the forty-row one a real course has, and nothing in the file
says that an empty row is a fault. It is only a row.

## The ontology dialogue

Bootstrap asks what the irreducible kinds are, what relates them, and what is out of scope.
Three classes, as the seed set proposes them.

**`outcome`.** One statement of what a learner can do, written so that a person could be shown
to have met it. "Can find the probability of a stated range under a normal model" is an
outcome. "Knows about distributions" is a topic, and the dialogue should send it back.

**`unit`.** A block of teaching planned and timetabled together. Prerequisite order lives here,
because which unit assumes which is a fact about the sequence of teaching and not about any
paper.

**`assessment`.** An instrument that tests outcomes. The paper itself is a catalog entry, and
the node says what it is for.

### The class that was rejected: `lesson plan`

It is the obvious one. A teacher has a lesson plan for every session, the plans are what the
head of department is shown, and it is natural to make each a node.

**No.** A lesson plan is a document a teacher wrote. It has an author, a date and a version, and
it is out of date the first time the class runs differently. That makes it a catalog entry, held
beside the syllabus and the papers, and the corpus cites it.

What the plan establishes is a claim worth keeping: that a unit is meant to serve an outcome.
That is an edge from the unit to the outcome, and the plan is what the edge cites. A plan node
would be a second copy of the document that drifts from it, and it would look exactly like the
nodes that are right.

### The edge, and which end declares it

Everything on this page rests on one declaration, and it is easiest to see beside the one that
would have been the first thing written. An assessment links to the outcomes it tests:

```yaml
# the shape, as the scratch corpus ran it
class: assessment
edges:
  - relationship: assesses
    target: outcome
    direction: out
    description: An outcome this assessment tests.
```

That says what an assessment links to. It cannot say anything about an outcome that has no
assessment, because that outcome has no assessment to carry the statement. The rule has to be
written on the class being pointed at:

```yaml
# the shape, as the scratch corpus ran it
class: outcome
edges:
  - relationship: assesses
    target: assessment
    direction: in
    cardinality: one-or-more
    description: An assessment that tests this outcome. Every outcome has at least one.
```

This is the form [configuration](../configuration.md) documents. `direction: in` says the link
is written in the node at the other end, so the outcome file is never edited when a paper is
set. `cardinality: one-or-more` bounds how many nodes link to each outcome by it: at least one.
For an inbound edge the count is the nodes linking to it, and `lint` reads the declaration with
no query written.

The bound is a property of the outcome and not of any paper. A new outcome added next term is
held to it the day it is written, by a file nobody had to remember to open.

## The corpus

The scratch corpus has three classes. Six units, seven outcomes and three assessments are the
bulk of it, and each cites a catalog entry: the board's specification as a `standard`, the
department's scheme of work, and the papers.

```sh
yidam graph-check
yidam lint
```

```text
Checked 16 instances across 3 classes — all clean.

WARN [edge-cardinality-unmet] Instance links to no node where its class's edge bound requires one — 1 finding(s)
  .yidam/corpus/outcome/state-a-conclusion.yml: `assesses` (in) is bounded `one-or-more`, and no `assessment` node links to this instance by it
lint: 1 finding(s), no errors
```

`graph-check` is clean: every file is well formed and every link lands. The finding is a
different kind of statement. Seven outcomes are declared, six are reached by an assessment, and
the seventh is "state a conclusion in context", which the course teaches in the hypothesis-testing
unit and no paper asks for.

## Claims, honestly tagged

Here the tags are about the map and not about the learners. `[verified]` on an outcome says the
specification states it, and the catalog entry is what that rests on. `[verified]` on an
assessment node says its questions have been read against the outcomes it is linked to.

`[inference]` is the honest tag for the case most departments live in: the paper looks as if it
tests the outcome, nobody has checked a question against its wording. An assessment node can
carry that standing without the corpus asserting a coverage it has not confirmed.

`[open]` belongs on the outcome that nothing assesses, if the department has not yet decided
what to do. Either an assessment is written, or the outcome is withdrawn. A finding that sits
there with a name on it is the corpus working.

## The catalog, and what it does not answer

Three sources: the specification, the scheme of work and the papers.

The specification's entry should say what it does not settle. It numbers the outcomes and
weights the papers, and it does not say how a question is to be read against an outcome. Two
markers can disagree about whether a question tests outcome 4, and the specification is no help.

The papers' entry should say that a paper's title says what it is meant to cover, not what its
questions test. The scheme of work's entry should say that it is the school's own and is
revised each summer, so the unit order on this page is the order it gave at the time the corpus
was written.

A catalog that records only what a source answers will be read as licensing everything it does
not forbid.

## The question a folder cannot answer

Two questions, and they are different in kind.

**Which outcomes does nothing assess?** The answer is the lint finding above. A query could
list the outcomes that assessments point at, and the absence would be the difference between that
list and the outcomes there are:

```sh
yidam query 'outcome <-assesses- assessment'
```

```text
3 result(s)
  Coursework: a regression task  (assessment/coursework.yml)
  Paper 1: data, probability and the normal  (assessment/paper-1.yml)
  Paper 2: inference  (assessment/paper-2.yml)
2 step(s), 7 edge(s) walked, 10 of 16 node(s) read, ~72 token(s)
```

That is the three assessments, which is the wrong shape: a query returns what is there, and the
outcome that is missing from the answer appears nowhere in it. You would have to run a second
query and subtract. That is why a standing rule fits better here than a query. The bound states
once what every outcome must have, `lint` reports each one that does not, and the report is
there on the day somebody adds an outcome and forgets the paper.

**What is the route from one unit to another?** A learner who joins at the hypothesis-testing
unit, or a timetable that moves a term, needs the prerequisite chain between two units. `query
--paths` turns two known nodes into the typed path between them:

```sh
yidam query --paths unit/hypothesis-testing unit/data-collection
```

```text
unit -requires-> unit -requires-> unit -requires-> unit -requires-> unit
  4 hop(s); returns 1 node(s) when run; 1 chain(s) realise it, e.g.
    unit/hypothesis-testing.yml → unit/distributions.yml → unit/probability.yml → unit/summary-measures.yml → unit/data-collection.yml
1 of 1 path(s) within 4 hop(s) shown
```

Four hops, and each is a unit the learner must have been taught. A scheme of work lists the
units in order, which is the sequence and not the dependency: regression may be taught after
hypothesis testing and requires neither it nor probability. The path between regression and data
collection is two hops, because regression requires only the summary measures:

```text
unit -requires-> unit -requires-> unit
  2 hop(s); returns 3 node(s) when run; 1 chain(s) realise it, e.g.
    unit/regression.yml → unit/summary-measures.yml → unit/data-collection.yml
1 of 1 path(s) within 4 hop(s) shown
```

## What the seed set gives you

[`samudaya/examples/curriculum-map/`](../../samudaya/examples/curriculum-map/) holds six files:

| Kind | What it seeds |
|---|---|
| `axiom` | `outcome`, `unit` and `assessment` as irreducible kinds |
| `hint` | the `assesses` edge runs from assessment to outcome, and the outcome declares it |
| `constraint` | the awarding body's specification is cited and not copied |
| `augmentation` | **a lesson plan is a document**, and what it establishes is which unit serves which outcome |

```sh
yidam clone ../my-curriculum
cp -R samudaya/examples/curriculum-map/*.md ../my-curriculum/samudaya/
cd ../my-curriculum && yidam samudaya-audit
```

A seed set seeds the discovery dialogue and does not replace it. Copy what is true of your work
and delete the rest.

## What this example does not show

**A prerequisite loop.** Nothing on this page declares one. `requires` here is a plain edge. If
unit A required unit B and B required A, a path query would still answer and nothing would say
the order was impossible. An edge can declare `acyclic: true`, and `edge-cycle` then reports each
set of units that reach one another
([RFC-0089](../rfcs/0089-an-edge-declares-it-never-loops.md)). This seed set does not use it, and
the scratch corpus did not run it.

**The declarations under a gate.** This is the cheapest of the sketches to promote to a worked
corpus: three classes, no vault, no sangha. This page does not promote it, and the transcript
above is a run that nothing re-runs. A worked corpus would have its outputs held by the
transcript gate and its count by `example_corpus`.

**Real learners.** Nothing here records who met an outcome. The corpus says what is assessed,
not how any student did, and a map of coverage is not a map of attainment.

**No real course, board or paper appears.** The conventions are real: outcomes written against a
specification, a scheme of work, and a grid of what assesses what. The course, the Northmarch
Examinations Board and every paper are invented.
