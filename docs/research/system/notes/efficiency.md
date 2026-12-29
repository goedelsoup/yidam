# Section 5 — Efficiency at matched quality

## What grows with the corpus?

For a question, sum the token lengths of every body presented, including
repeats. Add instructions, query planning, tool responses and retries once
each. Record generated tokens separately. An exhaustive pass over N equally
sized bodies of length L presents NL body tokens. A class scan presents CL
for C retained bodies. Their ratio C/N applies only to this component under
the equal-length assumption. With unequal lengths use the sums directly.

Top-k limits the number returned. It leaves ranking quality, index work and
body lengths free to vary. At a fixed class share p, a class scan still reads
pN bodies. Even a large constant reduction can coexist with linear growth.

With an in-memory adjacency index, following one uniquely selected neighbor
per step takes d lookups for d hops. Expanding every eligible neighbor with
fan-out b can instead visit 1 + b + … + b^d nodes in a tree. At b = 5 and
d = 3 that is 156 nodes. On a graph, count distinct nodes, repeated visits
and edges inspected, including rejected edges. Charge separately for graph
loading and resolving the anchor. Even a single hop can reach the whole corpus.

## A reproducible synthetic baseline

Run `yidam bench --scaling`. The local binary was yidam 0.5.0 (4d18cdf),
seed 20260823, mean out-degree parameter 4.18 and 5,900 characters per node.
These are estimates from the installed binary, independent of the checkout's
build. The [generator](../../../../yidam/cli/src/cmd/bench/scaling.rs) takes
the union of classes **from the expected endpoints** and counts all their
members. It estimates one token per four characters and assigns perfect
filter recall by construction.

| Nodes | Exhaustive tokens | Focused tokens | Reduction factor | Focused precision |
|---:|---:|---:|---:|---:|
| 8 | 11,800 | 2,519 | 4.7× | 79.17% |
| 64 | 94,400 | 9,218 | 10.2× | 52.11% |
| 512 | 755,200 | 87,332 | 8.6× | 9.78% |
| 4,096 | 6,041,600 | 378,521 | 16.0× | 1.34% |

At 4,096 nodes the ideal class filter still leaves about 257 bodies per
goal on average. The reduction factor dips between 64 and 512 nodes.
This single seed establishes neither a monotone trend nor the accuracy of
a learned filter. The run executes neither anchoring nor ranked retrieval.
The generated eight-node graph has five classes, unlike the three in the
[authored fixture](../outline.md#earlier-streamflow-run).

## Proposed held-out comparison

- Freeze corpus revisions, model, tokenizer, index, query templates and
  answer sets before scoring. Split by corpus and keep related questions
  together. Include ambiguous siblings, missing edges and cross-class goals.
- Give each route the same natural-language question and reader. Compare
  ranked, predicted-class, anchored and [adaptive](focused-scan.md) routes
  at 1,024, 2,048 and 4,096 evidence tokens. Keep hand-authored paths and
  known classes as diagnostic controls. Log the cost of predicting either.
- At each budget report the paired difference in complete evidence recovery
  against ranked retrieval. Show per-corpus results and 95% intervals from
  resampling corpora, then intent groups within them. With too few independent
  corpora, publish the paired counts and leave generalization open.
- Report precision, recall and independently judged answer correctness.
  Score unanswerable questions separately for correct abstention. Include
  failed attempts in total tokens divided by correct answers. If none
  succeed, report zero successes and leave the ratio undefined.
- Compare median and 95th percentile latency with cold and warm graphs.
  Record index construction and ontology upkeep separately. A claim of
  lower energy use requires measured energy over matched workloads.

If ranked retrieval recovers as many complete sets at every budget, the
proposed advantage has failed on that workload, even if exhaustive reading
costs much more.
