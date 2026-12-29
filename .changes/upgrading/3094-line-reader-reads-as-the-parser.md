### `migrate` and `rename` read a quoted value and a comment as YAML does

**Nothing to change (#3094).** It matters only where a file has one of the three lines below.

`yidam migrate` and `yidam rename` edit a file one line at a time. They read three kinds of line
differently from the YAML parser. They now read each as the parser does.

- **`class:gage`, with no blank after the colon.** YAML reads one string, as it reads
  `https://example.test`. The commands read a key and its value. `yidam migrate class gage station`
  rewrote that string where it stood in a list of declared values. It is now left alone.
- **`units: "ft #3"`.** The value ends at its closing quote. The commands cut it at the `#`.
  `yidam migrate value` refused such a value, and now renames it.
- **`moved-from: # never moved`.** YAML reads no value and a comment. The commands read the comment
  as the value. `yidam rename --format json` reported it in `moved_from.from`, which is now empty.

A comment may follow a tab as well as a space. `yidam migrate value` refused a value with such a
comment beside it. It now renames the value and keeps the comment.

A quoted value that does not close on its own line is not read at all. Neither is one with more
than a comment after it. A command that finds one refuses, as it does for any line it cannot place.

**What to look for.** A `yidam migrate value` or `yidam rename` that was refused may now go through.
