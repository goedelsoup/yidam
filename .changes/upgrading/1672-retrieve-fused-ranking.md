### `retrieve` with a local index fuses vector and keyword rankings

**With a local vector index, `retrieve` now ranks by reciprocal rank fusion of cosine and BM25 (#1672).**

It used to rank by embedding alone, so an exact token the model knew nothing of ranked low.
A statute number, a gauge id or `7Q10` now ranks near the top when a node says it.
`score` on such an answer is the fused score, about 0.03 at best, not a cosine.
Compare scores only within one response.
A degraded answer is unchanged: keyword search alone, at its BM25 score.
A remote index is not fused.
A query term now loses its leading and trailing punctuation, so `discharge?` finds `discharge`.
The MCP contract is now 0.38.0.
