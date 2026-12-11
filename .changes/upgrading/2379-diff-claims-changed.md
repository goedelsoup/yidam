### `yidam diff` counts a retag as one changed claim

`claims_changed` now counts the claims `status` and `claims` read, paired by their text.
A retag counts one, where it counted two.
A scoped tag gained or changed now counts.
A link's `claim_tag`, a named tag and a fenced tag no longer count.
A reworded claim still counts two: one gone and one come.
