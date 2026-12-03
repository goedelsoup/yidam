### A declared table may open with `#` lines

**Every reader of a declared table now skips the `#` and blank lines a file opens with (#2033, RFC-0059).**

The header is the first line after them.
`lint`, `yidam run`, a `#row=` link, `catalog-profile` and both kits read it the same way.
A finding names the line of the file, so a header mismatch is reported on the header's line.
A kit numbers a TSV row by its line in the file, too.

**What changes for you: a dataset whose file opens with `#` lines can now be declared.**
`catalog-profile` no longer refuses such a file.
Its draft says which line it read as the header.

A header that is commented out is not read.
Uncomment that one line, or the first data line is taken as the header and `lint` reports it.

A `#` line after the header is still a row, so `table-shape` still reports it.
Move such notes above the header, or into the catalog entry.

Both kits are vendored under `.yidam/.vendor/prelude/kit/`, so your next re-vendor brings the new ones.
Until then a step's kit still takes line 1 as the header.
