### `catalog-profile` drafts a table's declaration

**`yidam catalog-profile <entry>` reads a dataset's TSV or CSV whole and prints a draft of its `columns:` and `key:` (#1908).**

The entry's one `file` location must name a tracked `.tsv` or `.csv`.
Each column gets a type, `required`, and closed `values:` where few values repeat.
A key is drafted only on ten or more rows, and only when one column or pair is unique.
Each line carries its counts as a comment, so a person can judge it.
The draft is held to the file before it is printed, and one `lint` would reject is refused.

**What changes for you: nothing until you run it.**
It writes nothing. Paste the draft into the entry yourself, and `lint` then holds the file to it.
