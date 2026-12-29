# Section 3 — When should a search widen?

A class filter can cheaply discard the only relevant document. Let G be the
nonempty set of required nodes and F the candidates retained before ranking.
Report both the fraction retained, |F| / N, and the best possible downstream
recall within that filter, |F ∩ G| / |G|. A downstream reader restricted to F
cannot repair an omission. For questions requiring every source, also count
how often F contains all of G.

[Sun et al. (2018)](https://arxiv.org/abs/1809.00782) use question-specific
subgraphs combining linked text and knowledge-base facts and vary knowledge-base
completeness. Their design motivates a separate missing-edge test. Hide a
required edge in a copy of the graph while retaining the answer text. Compare
widening the entry shortlist with searching the text directly. More starting
nodes may still leave the evidence unreachable.

## Proposed routing experiment

1. On development goals, record the gap between the two highest entry scores
   and the number of eligible neighbors. Group paraphrases of one intent
   together. A score gap has no inherent probability interpretation.
2. Compare fixed widths one and two with a policy that widens on a small gap,
   unions endpoints and removes duplicates. If the union exceeds the reading
   budget, apply a predetermined ranking. If no path survives, use independent
   text retrieval within the remaining budget.
3. Choose the gap threshold on development data to maximize complete evidence
   sets under the budget. Freeze it before testing on unseen corpora. Report
   fallback frequency, extra calls, recovered answers and new false positives.

Include confident wrong entries and questions with no answer. An empty walk
can trigger recovery. A plausible wrong endpoint, like the
[downstream gage](yidam-case.md), passes that check unnoticed.
