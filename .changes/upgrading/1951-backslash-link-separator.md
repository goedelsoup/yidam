### A `\` in a link target is a separator in every command

**`yidam graph`, `yidam lint` and `yidam graph-check` now read a `\` in a link target as a `/` (#1951).**

Only a link target that holds a `\` is affected, on macOS and Linux.
The model, `yidam pack` and the exports already read it that way.
Before, `graph` and `lint` asked the filesystem, where a `\` is a character in a file name.
A link `b\x.yml` in `a/n.yml` now reaches `a/b/x.yml`.
`lint` no longer reports that link as a `dangling-edge`.
A link at a file whose name really holds a `\` is now reported as missing.
Such a file can no longer be linked to.
Every check that follows a link, and `query`, now follows a `\` link too.
On Windows a `\` is already a separator to the standard library.
