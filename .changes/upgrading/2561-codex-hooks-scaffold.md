### `yidam migrate scaffold` can wire Codex's session hooks

**`--entry codex-hooks` writes `.codex/hooks.json` (#2561).** A Codex session is then handed the
brief, and you are told what each turn moved. See [the hooks](cli-reference.md#the-hooks-hand-a-session-the-loop).

Nothing changes unless you ask for it. To add it:

```bash
yidam migrate scaffold --entry codex-hooks
```

A `.codex/hooks.json` of your own is not edited; the command prints what to add. Trust the project
in Codex, then review the hooks in `/hooks`. Until you do, Codex skips them.

`AGENTS.md` now names both hook files. A re-vendor does not rewrite your copy of that paragraph.
