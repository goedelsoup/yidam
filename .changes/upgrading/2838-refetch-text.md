### A re-fetch that changes only a timestamp or markup no longer asks for a re-read

**This affects a corpus that re-fetches HTML or XML with `yidam catalog fetch`.** A changed digest was
always a new version, and `yidam due` held every node citing the entry. Now the fetch compares what the
new bytes say with the record before them. Where they say the same:

- the new record names the earlier one in a new key, `same_text_as:`
- the report and the commit say `bytes changed, text did not`
- no citing node is owed a re-read

Whitespace, comments, styles and executable scripts do not count. Nor does an HTML attribute, other
than `alt` and `value`. In XML every attribute counts. Both digests stay on the entry.

Records already on an entry read as they did. So does any other format, and any document that cannot
be read.

**What to do.** Nothing, for a page whose scripts or comments change. Where a feed states its own build
date, list that path in the scheme's new `ignore` key. A last name of `@name` is an XML attribute. See
[When only a timestamp changes](source-packs.md#when-only-a-timestamp-changes).

An older `yidam` ignores `same_text_as:` and still counts that record as a new version. Upgrade each
machine that runs `yidam due`.
