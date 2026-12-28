### `yidam catalog` escapes a value it writes, and one goal no longer stops the others

**A catalog value that YAML would misread is now quoted and escaped (#2936).** This is a value in
`artifacts:` or `location:`, or in a drafted table declaration. Before, a control character was written as
it was. So was a value such as `~`, `True` or `- a`. The entry could then fail to parse, or read back as
something else. Values with neither keep their bytes.

- **`migrate property` and `migrate value` rewrite more goals.** A query in `goals.yml` over two lines could
  stop the rewrite of every other goal. Now only that goal is named and left.
- **`migrate value` prints a line break in a value as `\n`.** Its `Migrated` line stays on one line.

**What to do.** Nothing, unless a catalog entry has such a value. `yidam lint` names an entry that does
not parse. For the rest, correct the value by hand.
