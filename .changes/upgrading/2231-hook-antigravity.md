### `yidam hook` answers Antigravity as well as Claude Code

**`yidam hook` takes `--harness antigravity` (#2231).** `session-start` then prints the brief in
the JSON form Antigravity reads. `stop` prints `{}` there, and the next session's brief reports
what moved. See [the hooks](cli-reference.md#the-hooks-hand-a-session-the-loop).

Do nothing for Claude Code. The command in `.claude/settings.json` needs no flag, and its output is
the same. No scaffold writes an Antigravity hook yet.

A hook no longer reads a corpus above the git repository it was started for. A repository checked
out inside a corpus, and not one itself, now gets no brief.
