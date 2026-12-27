### A file is read whatever its name holds

**Reports can change for a corpus with an unusual file name (#2827, #2915).** Git writes a name
that holds a `"`, a backslash, a tab or a newline as a quoted string. Several commands took that
string for the name, and left the file out. They now read it:

- `diff` lists the node.
- `lint`, `replay`, `due` and `score` read its history. A finding can therefore reach
  `[lint] escalate_after`, and fail a gate that passed.
- `lint --commits` matches it against `[object] paths`.
- `phase settle` counts it, and `propose list` prints its name without the quotes.
- `check-diff` reads the types in it. It also skipped a Rust file with a space in its path.
- `cluster land` stops when such an input changed under the step. It landed the result.

`phases`, `status` and `due` call a branch rewritten by whether its own files agree with the
baseline. A `*` in a name matched other files too, and with `GIT_LITERAL_PATHSPECS` set a branch in
flight read as rewritten.

A corpus in a directory whose name holds spaces could have an absent file read as present. It no
longer can. The MCP tool `doubt` now works on a corpus below the top of its repository.

A path that holds a newline still reads as absent in some places. There, a file is asked for by its
path at a commit. `lint` reads a sangha's resolutions that way, and `review` reads class files so.

Nothing changes for a corpus with none of these.
