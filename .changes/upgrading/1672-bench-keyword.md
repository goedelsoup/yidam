### `bench --keyword` measures keyword search

**`yidam bench --keyword` scores the goal set over keyword search, index or not (#1672).**

A corpus with no index is still refused without the flag.
The refusal now names `--keyword` as the way to measure keyword search on purpose.
Under the flag, every arm that resolves text runs on keyword search, and no model loads.
The report says `retrieval: keyword`, and its text opens with the same line.
These numbers are not comparable with a run without the flag.
The flag never fails on its scores, and it records no baseline.
`--keyword` with `--scaling` is refused, because `--scaling` holds the one recorded baseline.
To compare keyword search with the index, run `bench` both ways on an indexed corpus.
