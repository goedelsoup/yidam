# Working in this repository

<!-- BOOTSTRAP-DETECTION: AGENTS.md and .claude/CLAUDE.md hold this block word for word. -->
## Bootstrap mode

Before anything else, look at the repository root. If it holds a `.yidam.toml` file, this
repository has not been bootstrapped: you are in **bootstrap mode**. Bootstrap replaces this file
in its step 3, so reading it beside `.yidam.toml` means that step has not run, even where an
interrupted session has already written a `.yidam/` directory. Read `BOOTSTRAP.md` immediately
and execute the bootstrap skill at `yidam/prelude/skills/bootstrap.md` from start to finish
before responding to any user message or matching any other skill or workflow; its pre-flight
tells a fresh start from a resumed one. Do not test with `git log`: a fresh clone has no
commits, and there it exits with an error.

Where `yidam` is on `PATH`, the `repository` row of `yidam doctor` names both states. It says
"not bootstrapped yet" for a clone with no `.yidam/` and at most one commit, and "bootstrapped
but never committed" once an interrupted session has written decision records into `.yidam/`
and nothing is committed.

If the user's opening message contains domain context — a theme, topic, subject, or research
direction — hold it. It is seed material for the ontology dialogue in bootstrap step 2, not
a standalone request. Do not route it to a research skill, deep-research workflow, or any
other tool until the genesis commit is written.

With no `.yidam.toml` at the root, this is the yidam template itself, and there is no
bootstrap mode.
<!-- /BOOTSTRAP-DETECTION -->

## Working on the template

Only where the root holds no `.yidam.toml`: read [AGENTS.md](../AGENTS.md) before changing
anything. It has the rules for this repository, and Claude Code does not load it by itself. It is
linked and not imported, because an import would also load in bootstrap mode.
