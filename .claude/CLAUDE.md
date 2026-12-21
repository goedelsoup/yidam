# Working in this repository

<!-- BOOTSTRAP-DETECTION: AGENTS.md and .claude/CLAUDE.md hold this block word for word. -->
## Bootstrap mode

Before anything else, look at the repository root. If it holds a `.yidam.toml` file and no
`.yidam/` directory, this repository has not been bootstrapped: you are in **bootstrap mode**.
Read `BOOTSTRAP.md` immediately and execute the bootstrap skill at
`yidam/prelude/skills/bootstrap.md` from start to finish before responding to any user message
or matching any other skill or workflow. Where `yidam` is on `PATH`, the `repository` row of
`yidam doctor` says the same: "not bootstrapped yet". Do not test with `git log`: a fresh clone
has no commits, and there it exits with an error.

If the user's opening message contains domain context — a theme, topic, subject, or research
direction — hold it. It is seed material for the ontology dialogue in bootstrap step 2, not
a standalone request. Do not route it to a research skill, deep-research workflow, or any
other tool until the genesis commit is written.

With no `.yidam.toml` at the root, this is the yidam template itself, and there is no
bootstrap mode.
<!-- /BOOTSTRAP-DETECTION -->
