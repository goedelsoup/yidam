### `yidam migrate scaffold` can wire Antigravity's session-start hook

**`--entry antigravity-hooks` writes `.agents/hooks.json` (#2554).** A new Antigravity
conversation is then handed the brief. See [the hooks](cli-reference.md#the-hooks-hand-a-session-the-loop).

Nothing changes unless you ask for it. To add it:

```bash
yidam migrate scaffold --entry antigravity-hooks
```

A `.agents/hooks.json` of your own is not edited; the command prints what to add. Antigravity runs
hooks only once you trust the folder. Pin a release that takes `--harness` in `.yidam/bin`. An
older binary there makes the hook answer `{}`, and the session gets no brief.
