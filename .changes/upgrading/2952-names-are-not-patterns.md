### A file name is not read as a pattern, and keeps its backslash

**Nothing to do (#2952).** It matters only if a file name holds `*`, `?`, `[` or `\`. git reads
those as a pattern, and yidam passed names that way.

- `catalog fetch`, `source add` and `regen --commit` could refuse over an edit to another file. That
  was a file the name matches as a pattern. They now check and commit the named file alone.
- `due` counted the commits of every file that a pinned name matches. It counts those of the pinned file.

`GIT_LITERAL_PATHSPECS`, `GIT_GLOB_PATHSPECS`, `GIT_NOGLOB_PATHSPECS` and `GIT_ICASE_PATHSPECS` no
longer change what a command reads or stages. With one set, `init --example` failed.

On macOS and Linux, a `\` in a file name was read as a `/`. A node at `a/b\x.yml` had the id `a/b/x`,
which is another node's. Its id is now `a/b\x` in `graph`, `pack` and the exports. `rename` and
`migrate` now edit such a file. They left its links as they were. A link still cannot reach one,
because a `\` in a link is a separator.

A repository in a directory whose name ends in a space is now found.
