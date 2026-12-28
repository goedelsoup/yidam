### `intersect diff` leaves out the gap of a norm that failed

**A norm that failed at either commit no longer has its gap listed as opened or closed (#2830).** Its
`empty-norm` or `unaligned-norm` gap was read as if the norm had been evaluated at both commits. An
empty norm refused at `head` was listed as a gap that closed.

- That gap is now in none of `gaps.opened`, `gaps.closed` and `gaps.carried`. `gaps.carried` can be a
  smaller number.
- The norm is listed under `failures`, as before, with the commit it failed at.
- No field of the JSON report was added, removed or renamed. The exit status does not change.
