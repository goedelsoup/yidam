# Can a worklist reduce requests for direction?

[RFC-0101](../../rfcs/0101-a-corpus-declares-what-it-must-answer.md) names work.
[RFC-0102](../../rfcs/0102-an-elector-authorizes-a-run-in-advance.md) concerns permission
to land it. The [original review](../rfc-0101-review.md) counted both kinds of
interaction. A lower message count alone cannot tell us which intervention helped.

## Reproduce the first objective

Run from the template root with Python 3, PyYAML and an installed yidam with
JSON query support. Use an isolated checkout because the CLI discovers the
graph from the Git root.

```sh
work=$(mktemp -d)
git init -q "$work"
cp -R examples/rulebook/.yidam "$work/"
python3 docs/research/objectives/report.py "$work" docs/research/objectives/rulebook.yml
```

The [declaration](rulebook.yml) asks for every rule with a recorded wording.
The [report](report.py) found three of four using yidam 0.5.0 (4d18cdf).
[The fourth subject](../../../examples/rulebook/.yidam/corpus/rule/effect-before-adoption.yml)
asks whether a backdated wording applies. Adding a provision just to close this
gap would misrepresent the question. Review cohort membership first.

The prototype reads a stable working tree once per query. Keep it unchanged
throughout the run. Each requirement counts subjects in the cohort, and
structural completion requires membership in every result set. Zero subjects
means no coverage information. The prototype accepts only the four fields in
the example, local structural queries and up to one million rows per query.
It omits priority, exceptions, historical cohorts, migration and lint integration.
It never grants authority or updates the corpus.

## Proposed field study

Keep this study separate from the [unattended pilot](../unattended-rounds/README.md).
Introducing a new worklist during corpus C would change the intervention.

1. In two derived corpora, record the preceding two weeks of usual work.
   Keep ordinary approval requirements throughout. Freeze the declaration
   before looking at the follow-up results and record the starting subject IDs.
2. For two weeks, show the report before choosing each phase. Log which gap
   was selected, deferred, judged outside the cohort or already addressed.
   Record changes to the declaration and why. Retain subjects that disappeared
   from the starting set as a separate count.
3. Compare requests for direction per merged phase within each corpus.
   Count approval messages separately. Record elapsed time, operator minutes,
   new claims and phase type. Report periods without merges as unmeasurable.
4. Draw a blinded sample of claims from both periods using the
   [audit procedure](../unattended-rounds/AUDIT.md). Separately check a sample
   of complete subjects against an independent list of expected facts.
   Correct claims can still omit required facts.

Report adoption and evidence quality separately. Two weeks of retained use
in two corpora is the RFC's prerequisite for considering cycle integration.
A before/after comparison leaves changes in the workload uncontrolled.
