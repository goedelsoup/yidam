# Agent Instructions

This is **yidam** — a meta-template repository. It does not contain an application.
It contains the scaffolding, prelude, and harness used to instantiate yidam-derived
repositories: living knowledge artifacts whose git history is the knowledge graph.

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

## If you are working in this repo directly

You are maintaining a template and its toolchain, not an application:

- `yidam/prelude/` — the model every derived repository vendors
- `yidam/cli/` — the `yidam` binary. [Its own AGENTS.md](yidam/cli/AGENTS.md) has the Rust rules
- `yidam/sdks/`, `yidam/domains/` — implementations in several languages, held to shared fixtures
- `yidam/editors/`, `yidam/plugin/` — the editor surfaces and the agent plugin
- `yidam/tests/` — test harness and evaluation rubric for bootstrap runs
- `sadhana/` — template content scaffolded into derived repos during bootstrap
- `docs/` — yidam's own documentation, built by `yidam/web/docs/`
- `BOOTSTRAP.md` — the agent entry prompt consumed by derived repos

[Contributing](docs/contributing.md) is the full guide. These rules are the ones most often missed:

- **The gates are cargo tests.** `yidam lint` does not run here: the template has no `.yidam/`.
  There is no `Cargo.toml` at the root either, so pass `--manifest-path`. Run `mise run ci`
  before a push.
- **A commit subject is one verb from the closed list, with no scope.** `fix:` and `implement:`
  are on it; `fix(cli):`, `feat:`, `docs:` and `test:` are not. Ask a `yidam` built from this tree:
  `yidam vocabulary --check "<subject>"`. A merge commit keeps git's default subject.
- **`mise run ci` does not read prose.** After editing `docs/*.md` or `.changes/upgrading/`, run
  `node scripts/check-prose.mjs` in `yidam/web/docs`. Split a long sentence; never raise the baseline.
- **`git add` a new file before you test it.** Many gates list files with `git ls-files`, and a
  file it does not list is missing to them. The gates on upgrade notes and on the MCP
  contract's ledger read commits, so run those again after committing.
- **In `docs/`, cite code as `file.rs#symbol`**, not by line. Any edit above a line moves it.
- **Keep a pull request to one scope.** File anything else you find as an issue, with what you
  measured. GitHub closes an issue on "does not close #N" too, so reword that.
- **Wait for every CI job.** Only some are required, so a pull request can merge with one red.
- **Check again after merging `main`.** Two branches can each be green, pick the same next
  version or RFC number, and merge without a conflict.
- **A local failure may be the machine's.** AWS credentials in the shell, a `yidam` in
  `~/.cargo/bin` and tools only `mise exec` finds each fail tests that pass in CI. Compare with an
  unchanged tree before you blame the change or excuse it.

## Conduct norms (applies in all yidam-derived repos)

**Commit deliberately.** Every commit is a permanent knowledge event. The message should
read as a legible description of what changed and why — not a diff summary.

**Link generously.** New nodes must connect to existing ones. Orphan files weaken the graph.

**Stay within scope.** Do not add nodes speculatively. Add a node when an edge needs a
target that does not yet exist.

**Make synthesis explicit.** Adding edges between existing nodes is a first-class
contribution, not housekeeping.

**Preserve provenance.** Do not delete or rewrite committed nodes without a record of why.

## Full context

Read the prelude before taking substantive action:

<!-- REGEN: yidam routes
Regenerated by: `yidam regen routes` in a derived repository. This template has no `.yidam/`:
                nothing regenerates this copy; `both_agents_md_hold_the_rendered_block`
                holds it to what `yidam/prelude/routes.yml` renders.
Reads: `yidam/prelude/routes.yml`. Edit the routes there, never here.
-->
Read by occasion. Find the occasion your next commit belongs to, then read *On every occasion* and that occasion's list, in order. A link with a `#` names one section: read from its heading and stop at the next heading of the same level or higher. *Reference* is every file whole, for an occasion not named here.

### On every occasion

- [Glossary](yidam/prelude/GLOSSARY.md) — *rigpa*, *ma*, *samudaya*, *sadhana*, *kuten*, *tonpa*, *sangha*
- [Identity](yidam/prelude/IDENTITY.md) — what this kind of repository is
- [Encoding](yidam/prelude/GRAPH.md#encoding) — how git encodes knowledge
- [Nodes](yidam/prelude/GRAPH.md#nodes)
- [Edges](yidam/prelude/GRAPH.md#edges)

### Before you write or revise a node

Verbs: `establish`, `revise`, `withdraw`, `extract`, `open`, `close`.

- [The class contract](yidam/prelude/GRAPH.md#the-class-contract) — what an instance may carry, and what `yidam lint` checks it against
- [`.yidam/corpus/`](yidam/prelude/guidelines/directories.md#yidamcorpus)
- [Mark claim confidence](yidam/prelude/guidelines/agent-conduct.md#mark-claim-confidence) — the `[verified]` / `[inference]` / `[open]` tags, and why an edge is a claim

### Before you run a phase

Verbs: `phase`, `assess`, `scope`, `synthesize`.

- [Phases](yidam/prelude/PHASES.md) — how a unit of inquiry is bounded and committed
- [Commits as events](yidam/prelude/GRAPH.md#commits-as-events)
- [Commit vocabulary](yidam/prelude/GRAPH.md#commit-vocabulary)
- [Branches as inquiry](yidam/prelude/GRAPH.md#branches-as-inquiry)

### Before a claim crosses a corpus boundary

A `cites:` written or received, or a claim leaving this repository.

- [Prefer a base rate to a refusal](yidam/prelude/guidelines/agent-conduct.md#prefer-a-base-rate-to-a-refusal)
- [When claims leave the repository](yidam/prelude/guidelines/agent-conduct.md#when-claims-leave-the-repository)
- [When claims arrive from another repository](yidam/prelude/guidelines/agent-conduct.md#when-claims-arrive-from-another-repository)
- [When a claim rests on a node beside it](yidam/prelude/guidelines/agent-conduct.md#when-a-claim-rests-on-a-node-beside-it)
- [When your corpus disagrees with the one it cites](yidam/prelude/guidelines/agent-conduct.md#when-your-corpus-disagrees-with-the-one-it-cites)
- [`.yidam/catalog/`](yidam/prelude/guidelines/directories.md#yidamcatalog)

### Before you change a class

Verbs: `decide`, `migrate`. A `decide` about the ontology, or a `migrate` that moves one.

- [The class contract](yidam/prelude/GRAPH.md#the-class-contract)
- [`.yidam/decisions/`](yidam/prelude/guidelines/directories.md#yidamdecisions)

### Before you retrieve

Before any of the above, once the corpus is too large to hold in view.

- [Reading the corpus](yidam/prelude/guidelines/reading-the-corpus.md) — the retrieval half of the loop, and why `grep` cannot answer what you are asking

### Reference

- [Glossary](yidam/prelude/GLOSSARY.md) — the shortest file here and the one every other assumes
- [Identity](yidam/prelude/IDENTITY.md) — what this kind of repository is
- [Graph model](yidam/prelude/GRAPH.md) — how git encodes knowledge
- [Agent conduct](yidam/prelude/guidelines/agent-conduct.md) — behavioral norms, including the `[verified]` / `[inference]` / `[open]` claim tags
- [Reading the corpus](yidam/prelude/guidelines/reading-the-corpus.md) — the retrieval half of the loop, and why `grep` cannot answer what you are asking
- [Directory conventions](yidam/prelude/guidelines/directories.md) — what belongs where
- [Upstream](yidam/prelude/guidelines/upstream.md) — what an yidam-level change is, and how to send a defect or a misfit back to the template that constitutes this repository
- [Phases](yidam/prelude/PHASES.md) — how a unit of inquiry is bounded and committed
- [Constitution](yidam/prelude/CONSTITUTION.md) — binding on every resolution event *(collective governance only; dormant in a single-elector repository)*
<!-- /REGEN -->
