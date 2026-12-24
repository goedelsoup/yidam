### Optional hooks can stop two mistakes before an agent makes them

**These are off until you ask for them, and a re-vendor adds none (#2555).** There are three:

- One refuses an agent's edit under `.yidam/.vendor/`, which the next re-vendor would discard.
- One refuses a `git commit` whose subject is outside the vocabulary, before the commit is made.
- One reports what `yidam lint` says of a corpus file just after an agent edits it.

The first two install together. For Claude Code:

```bash
yidam migrate scaffold --entry claude-guard-hooks
```

Codex and Antigravity have their own entries, and so does the lint report.
[Hooks around a tool call](cli-reference.md#hooks-around-a-tool-call) lists all six.

**These entries edit a hooks file you already have.** They add to it and keep the rest. If it
already declares hooks for the same event, nothing is written. The message prints what to add.

A hook that cannot run lets the call through and says so. So a clone without `yidam` still works.
