# Section 2 — What an anchor supplies

An ontology specifies which kinds of things can be related. An instance
graph records particular assertions. An index helps locate candidates in
either. A question can identify a class unambiguously while leaving the
instance unresolved.

In the [streamflow goals](../../../../examples/streamflow/.yidam/bench/goals.yml),
“which gage” supplies the answer class. “Immediately below the dam” must
distinguish two reaches. The benchmark author already supplied the entry
class, the relation measured-by, its direction and the destination class.
The remaining ranking problem is narrower than translating the entire question.

[Wu et al. (2020)](https://aclanthology.org/2020.emnlp-main.519/) retrieve
candidate entities and then rerank them using mention context and entity
descriptions. Their separation suggests two diagnostics for yidam. How often
does the right reach enter the shortlist? Given that it entered, how often
does it win? Reranking cannot recover an entity omitted at the first stage.

## Isolate the source of a miss

Run each question with a reference entry and reference path, then replace
the entry alone, the path alone and finally both with predictions. Report
the four results separately. A miss with both references calls for checking
graph coverage, the expected answer and the evaluator before tuning retrieval.

For each expected endpoint record the shortest path that respects allowed
relations and directions. Count unreachable endpoints separately and report
the fraction reachable within each hop budget over **all** endpoints. A short
undirected path through a shared class says little about the existence of a
valid provenance path. Measure eligible neighbors at each step as well as depth.
