### `AGENTS.md` states the session loop for every agent

**A new corpus's `AGENTS.md` states the loop as every agent's contract (#2228).**
Before this release it opened a session with the brief only when Claude Code's hooks ran.
An agent in another harness read the loop as a feature it lacked.

**What changes for you: one paragraph, by hand, if you want it.**
`AGENTS.md` is written once, at genesis, and no command rewrites it.
In *Reading the corpus*, replace the paragraph that begins "A session opens with" with this one:

```markdown
**Every session runs the loop, whatever agent runs the session.** Open with
`yidam cycle --brief --record`: what moved since the last round, and the next act. Take the
first `next` act of kind `tool`, verify with `yidam lint`, and close with
`yidam cycle --since-last --record`. Where `.claude/settings.json` runs the loop's hooks,
Claude Code does the opening and closing steps for you.
```

The hooks and the commands are unchanged.
