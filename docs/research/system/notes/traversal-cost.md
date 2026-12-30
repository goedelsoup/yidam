# Section 1 — What does the reader pay for?

A system can score a million passages and show the reader five. It can also
follow one edge and return a document longer than all five combined. Count
search work and reader input separately.

[Karpukhin et al. (2020)](https://aclanthology.org/2020.emnlp-main.550/)
encode questions and passages separately for dense retrieval. This gives us
a useful control. Keep the passage index and question fixed, vary the number
of results passed to the reader, and measure evidence recall. Then hold that
number fixed and add plausible distractors to the corpus. The second experiment
can change the ranking even though the reader still gets five passages.

| Route | Work before reading | Material available to the reader |
|---|---|---|
| Exhaustive | Enumerate the corpus | All node bodies, possibly in batches |
| Ranked | Encode the question and search an index | Up to k ranked bodies |
| Focused | Predict a filter and apply it | Surviving bodies or a ranked subset |
| Anchored | Resolve an entry and evaluate typed steps | Selected endpoints plus any intermediate text shown |

A returned body counts toward input only when presented to the model. Log
truncation and repeated context across calls. Record separately whether the
answer survived retrieval, reached the prompt and appeared in the response.

[Liu et al. (2024)](https://aclanthology.org/2024.tacl-1.9/) found that moving
relevant information within long contexts changed performance on their tasks.
For the reader experiment, rotate evidence position while holding passages
fixed. Otherwise a route that places evidence first could look better simply
because another route buries it in the middle.
