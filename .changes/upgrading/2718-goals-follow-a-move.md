### `rename` and `migrate` rewrite `goals.yml`, and `bench` names a missing node

**A node that moves keeps its goals (#2718).** `yidam rename`, and `yidam migrate class`, `split` and
`merge`, now change the node's id in the `expect` lists of `.yidam/bench/goals.yml`. `migrate class`
also changes the class's name in the `anchored` queries. Before, `bench` scored such a goal against a
node that was gone, at 0% on every arm, and said nothing.

- **The commit subject counts them**, as `3 inbound link(s) and 1 expected answer(s)`.
- **Two goals can stop a move.** One writes the id or the query with an escape or over several lines.
  The other already expects the new id. The refusal names the goal, and nothing is written.
- **Run `yidam bench` once.** It now names each expected node the corpus does not have. An earlier
  rename may have left one. Correct it by hand. The scores and the exit code are as they were.
- `bench --format json` has a new field, `expect_missing`, in each row of `goals`. It is an empty list
  where nothing is missing.
