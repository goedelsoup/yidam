### Historical corpus witnesses must be regular files

In collective repositories, `yidam lint` now checks the file mode Git recorded at each participating tip.
A symlink cannot witness a corpus node or supply its outgoing links.
Replacing a symlink with a regular file introduces a node, even when the stored bytes match.
Executable files still count as regular files.

Run `yidam lint --warn` and review changed `resolution-scope-unheld` findings.
Use `git ls-tree <tip> -- <path>` to inspect the original mode.
For pending resolutions, commit the regular file on a participating branch before synthesis.
Preserve historical records when reviewing earlier findings.
