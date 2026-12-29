### `intersect diff` withholds a missing property that a failed norm found

**A `missing-property` gap is no longer listed as opened or closed because a norm failed (#3022).** A
norm that found the gap at one commit and failed at the other asked after no node there. The gap was
listed as closed, or as opened, with nothing in the subject changed.

- That gap is now in neither `gaps.opened` nor `gaps.closed`. The norm's row under `failures` lists it,
  in a new field `withheld`. The text report prints a `withheld` line under the failure.
- Where a norm that did not fail selects the node at the other commit, the gap is listed as before.
- A gap found at both commits is still counted in `gaps.carried`. The exit status does not change.
