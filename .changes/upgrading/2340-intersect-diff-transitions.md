### `yidam intersect diff` reports what each norm said at both commits

**`intersect diff` now evaluates each commit as `intersect run` does, and joins the two (#2340).**
Each norm lists the nodes it applies to at one commit only, as `entered` and `left`.
It lists each verdict and each quantity that differs, with `was` on a node that moved.
A side with no value says why: `absent`, `not-selected`, `not-evaluated` or `no-value`.
The gaps are listed as `opened` and `closed`, and the carried ones are counted.
A norm that fails at either commit is listed under `failures` with that commit, and has no rows.
The command exits non-zero on a load error or a failure at either commit.
A transition to `violated` leaves the exit status at zero.
Nothing is owed on upgrade.
