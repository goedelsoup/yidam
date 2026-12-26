### `intersect diff` reports a gap for each norm that empties

**`intersect diff` may list gaps it left out before (#2817).** An `empty-norm` or `unaligned-norm`
gap is now matched between the two commits by its norm. Before, all the `empty-norm` gaps of one
layer were read as one. So were the `unaligned-norm` gaps that lack the same terms. A norm that
stopped selecting anything was not listed if another norm of its layer was already empty.

- `gaps.opened` and `gaps.closed` can hold more rows, and `gaps.carried` can be a larger number.
- No field of the JSON report was added, removed or renamed. Each row of these two kinds still
  holds one norm in `norms`.
- In the text report, a row of these two kinds now ends with its norm: `(norm/settled)`.
- The exit status does not change. An opened gap does not fail `intersect diff`.
