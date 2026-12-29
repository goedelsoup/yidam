### `migrate`, `rename`, `catalog` and `import` read and write YAML lines by one rule

**Nothing to do (#2703).** Each command found a key on a line by its own rule. Each quoted a
value and found a header's fences by its own rule too. They now share the parser's. What changes:

- `yidam migrate` rewrites a line whose key is quoted, or has a blank before its colon. It
  rewrites one whose key follows a list dash by several spaces. Before, it left
  `"class": gauge` as it was, in a file it moved.
- `yidam rename` leaves `-target: a.yml` alone. YAML reads that key as `-target`, not as a link.
- `yidam migrate` quotes a new value that holds `:`, `&` or `*`. It quotes `inf` and `nan` too.
  A value renamed to `C:\temp` is written `"C:\\temp"`. Every reader takes both as the same text.
- `yidam catalog fetch` writes a value that holds a `"` in single quotes, with no escapes.
- A finding's `detail` may hold a line break or a control character. It is now written in
  double quotes, escaped. Before, the record under it stopped reading. Other details keep
  their bytes.
- A `yidam cluster` manifest escapes a line break or a control character in a quoted string.
- `yidam migrate findings` lifts a question from a catalog entry saved with CRLF line endings.
- `yidam import notes` reads a header whose `---` line ends in blanks.
- In `yidam import notes`, a `...` line no longer closes a header. That note is refused by name.

Run `yidam migrate` and `yidam rename` with `--dry-run` first, as before.
