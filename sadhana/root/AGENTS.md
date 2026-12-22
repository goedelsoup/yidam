# Agent Instructions

<!-- TEMPLATE
Replace this block with two or three sentences naming the domain and the central question,
so an agent arriving cold knows what it is working on before it reads anything else.
-->

This repository is a living knowledge artifact. Its git history is the knowledge graph:
files are nodes, commits are knowledge events, links are edges.

## The short version

- **Nodes** are files in [`.yidam/corpus/`](.yidam/corpus/), one concept each, each linking
  to at least one other. Add one when an edge needs a target that does not exist yet, never
  speculatively. An edge between existing nodes is a contribution in its own right.
- **Sources** are files in [`.yidam/catalog/`](.yidam/catalog/). Nodes cite them by link,
  not inline.
- **Claims** carry `[verified]`, `[inference]` or `[open]`. Untagged inference is a defect.
- **Commits** are permanent knowledge events. Every subject begins `<verb>: ` from the closed
  vocabulary in [GRAPH.md](.yidam/.vendor/prelude/GRAPH.md), with no `(scope)`, and says
  what changed and why — a merge too. Epistemic and operational commits never mix.
  `yidam vocabulary --check "<subject>"` asks before the commit exists.
- **Provenance is kept.** Do not delete or rewrite a committed node without a record of why.
- **`.yidam/.vendor/` is read-only.** An edit there is discarded by the next
  `mise run yidam-vendor-update`. Nothing upstream can see this repository, so send a
  prelude defect back in one of the two shapes
  [upstream.md](.yidam/.vendor/prelude/guidelines/upstream.md) gives.

## Reading the corpus

**Do not navigate this corpus with `grep`.** It is a typed graph: `grep` finds a string, and
these find nodes, edges and coverage gaps.

```sh
yidam cycle                     # where the loop stands, and the next act — start here
yidam due                       # what is owed — stale index, expired sources, open questions
yidam query '<class> -<rel>-> <class>'   # a typed path; `<-rel-` walks it backwards
yidam neighbors <class>/<node>.yml       # one node's neighbourhood, both directions
yidam estimate '<query>'                 # what an answer would cost, before paying it
yidam pack '<query>' --budget 4000       # that answer as prose, filled to a budget
```

**Every session runs the loop, whatever agent runs the session.** Open with
`yidam cycle --brief --record`: what moved since the last round, and the next act. Take the
first `next` act of kind `tool`, verify with `yidam lint`, and close with
`yidam cycle --since-last --record`. Where `.claude/settings.json` or a trusted `.codex/hooks.json`
runs the loop's hooks, both steps happen for you.

**An empty `query` says why**: the class is not declared, it holds nothing, none of its
instances carries that value (and here are the values they do), or nothing authors that
relationship. Zero `grep` hits say none of that. A misspelled class or relationship is
**rejected with the near miss named**, never returned empty, and `mise run ci` never sees a
query, so nothing else will tell you.

[Reading the corpus](.yidam/.vendor/prelude/guidelines/reading-the-corpus.md) has the full
surface and the worked examples.

<!-- TEMPLATE
Replace the three placeholder queries above with real ones against this corpus's own classes
and relationships — the ones an agent starting a session here would actually want. Run each
before pasting it: a documented query that does not parse teaches an agent the surface is
broken. Delete this block afterwards.
-->

## The gate

```
mise run regen           # refresh REGEN blocks, then commit the result as `regen:`
mise run ci              # the whole gate; the README's gate table lists its steps
```

`mise run ci` is what CI runs, held to it by a test upstream. Run it before committing, and
run it whole: `graph-check` is blind to a stale REGEN block and `regen --check` to a broken
edge.

**A merge conflict inside a REGEN block** is right on neither side. Resolve and `git add` any
conflicted node first, then run `yidam regen --resolve`: it regenerates those blocks and lists
every conflict it left for you. It stages nothing.

`yidam lint` gates against `.yidam/lint-baseline.yml`, not against zero: it asks whether
*this change* made the corpus less clean. It fails on an error-severity violation not in the
baseline, and on a baseline entry that no longer occurs, because a baseline that over-lists
silently re-permits what it over-lists. Fix the corpus, then `mise run graph-lint-bless` and
commit the diff.

Three checks report and never gate:

- `unauthored-prose-link` covers material this repository did not author, declared in
  `.yidam/authorship.yml`. Fix the generator or raise it upstream. Never baseline it, and never
  edit an import to satisfy a linter.
- `authorship-region-stale` says a declaration there matches nothing on disk.
- `graph-lint-gate` adds `--commits`, this branch's subjects against the closed vocabulary.
  History cannot be rewritten to fix a verb, so ask before committing.

`mise run graph-lint-explain` prints each check's rationale. Read it before deciding a
check is wrong.

<!-- TEMPLATE
If this domain adds gates of its own — a corpus audit, a series reconciliation, a fixture
check — name them here with the command that runs them.
-->

## Before taking substantive action

Read the vendored prelude. It is the model this repository runs on, and it is not
negotiable from inside the repo:

<!-- REGEN: yidam routes
Regenerated by: `yidam regen routes`
Fields: what every occasion reads, each occasion by the commit verbs that end it and the
        sections it reads, then every prelude file whole as reference.
Reads: `.yidam/.vendor/prelude/routes.yml`. Edit the routes there, upstream, never here.
-->
Read by occasion. Find the occasion your next commit belongs to, then read *On every occasion* and that occasion's list, in order. A link with a `#` names one section: read from its heading and stop at the next heading of the same level or higher. *Reference* is every file whole, for an occasion not named here.

### On every occasion

- [Glossary](.yidam/.vendor/prelude/GLOSSARY.md) — *rigpa*, *ma*, *samudaya*, *sadhana*, *kuten*, *tonpa*, *sangha*
- [Identity](.yidam/.vendor/prelude/IDENTITY.md) — what this kind of repository is
- [Encoding](.yidam/.vendor/prelude/GRAPH.md#encoding) — how git encodes knowledge
- [Nodes](.yidam/.vendor/prelude/GRAPH.md#nodes)
- [Edges](.yidam/.vendor/prelude/GRAPH.md#edges)

### Before you write or revise a node

Verbs: `establish`, `revise`, `withdraw`, `extract`, `open`, `close`.

- [The class contract](.yidam/.vendor/prelude/GRAPH.md#the-class-contract) — what an instance may carry, and what `yidam lint` checks it against
- [`.yidam/corpus/`](.yidam/.vendor/prelude/guidelines/directories.md#yidamcorpus)
- [Mark claim confidence](.yidam/.vendor/prelude/guidelines/agent-conduct.md#mark-claim-confidence) — the `[verified]` / `[inference]` / `[open]` tags, and why an edge is a claim

### Before you run a phase

Verbs: `phase`, `assess`, `scope`, `synthesize`.

- [Phases](.yidam/.vendor/prelude/PHASES.md) — how a unit of inquiry is bounded and committed
- [Commits as events](.yidam/.vendor/prelude/GRAPH.md#commits-as-events)
- [Commit vocabulary](.yidam/.vendor/prelude/GRAPH.md#commit-vocabulary)
- [Branches as inquiry](.yidam/.vendor/prelude/GRAPH.md#branches-as-inquiry)

### Before a claim crosses a corpus boundary

A `cites:` written or received, or a claim leaving this repository.

- [Prefer a base rate to a refusal](.yidam/.vendor/prelude/guidelines/agent-conduct.md#prefer-a-base-rate-to-a-refusal)
- [When claims leave the repository](.yidam/.vendor/prelude/guidelines/agent-conduct.md#when-claims-leave-the-repository)
- [When claims arrive from another repository](.yidam/.vendor/prelude/guidelines/agent-conduct.md#when-claims-arrive-from-another-repository)
- [When a claim rests on a node beside it](.yidam/.vendor/prelude/guidelines/agent-conduct.md#when-a-claim-rests-on-a-node-beside-it)
- [When your corpus disagrees with the one it cites](.yidam/.vendor/prelude/guidelines/agent-conduct.md#when-your-corpus-disagrees-with-the-one-it-cites)
- [`.yidam/catalog/`](.yidam/.vendor/prelude/guidelines/directories.md#yidamcatalog)

### Before you change a class

Verbs: `decide`, `migrate`. A `decide` about the ontology, or a `migrate` that moves one.

- [The class contract](.yidam/.vendor/prelude/GRAPH.md#the-class-contract)
- [`.yidam/decisions/`](.yidam/.vendor/prelude/guidelines/directories.md#yidamdecisions)

### Before you retrieve

Before any of the above, once the corpus is too large to hold in view.

- [Reading the corpus](.yidam/.vendor/prelude/guidelines/reading-the-corpus.md) — the retrieval half of the loop, and why `grep` cannot answer what you are asking

### Reference

- [Glossary](.yidam/.vendor/prelude/GLOSSARY.md) — the shortest file here and the one every other assumes
- [Identity](.yidam/.vendor/prelude/IDENTITY.md) — what this kind of repository is
- [Graph model](.yidam/.vendor/prelude/GRAPH.md) — how git encodes knowledge
- [Agent conduct](.yidam/.vendor/prelude/guidelines/agent-conduct.md) — behavioral norms, including the `[verified]` / `[inference]` / `[open]` claim tags
- [Reading the corpus](.yidam/.vendor/prelude/guidelines/reading-the-corpus.md) — the retrieval half of the loop, and why `grep` cannot answer what you are asking
- [Directory conventions](.yidam/.vendor/prelude/guidelines/directories.md) — what belongs where
- [Upstream](.yidam/.vendor/prelude/guidelines/upstream.md) — what an yidam-level change is, and how to send a defect or a misfit back to the template that constitutes this repository
- [Phases](.yidam/.vendor/prelude/PHASES.md) — how a unit of inquiry is bounded and committed
- [Constitution](.yidam/.vendor/prelude/CONSTITUTION.md) — binding on every resolution event *(collective governance only; dormant in a single-elector repository)*
<!-- /REGEN -->

## What this corpus's practice is aimed at

<!-- REGEN: yidam kuten
Regenerated by: `yidam regen kuten`
Fields: the kuten this corpus adopted, its revision, and the bands it declares — phase
        types and phase-commit share, nodes per commit and median node length, the
        vocabulary size and the off-vocabulary share it expects.
Reads: `.yidam/decisions/kuten.yml` and the profile it names under
       `.yidam/.vendor/prelude/kuten/`. Holding no kuten is a supported state and is
       reported as one.
-->
_Run `yidam regen kuten` to populate._
<!-- /REGEN -->

The declaration narrows the loop and may not widen the model, and **it binds nobody**:
divergence from it is a question for a person, not a defect. `yidam kuten check` reports
where this repository's history and its declaration disagree, writes nothing, and exits zero.
Change it by a `decide:` commit carrying a superseding decision record — never by editing the
vendored profile, which is discarded on the next re-vendor.

<!-- TEMPLATE
Delete this whole section in a single-elector repository. Keep and fill it if governance is
collective — name the electors and say where positions go.
-->
## Governance

This repository is `governance: collective`. Electors are listed in
[`.yidam/sangha/electors.md`](.yidam/sangha/electors.md); the resolution algorithm is in
[`.yidam/sangha/PROTOCOL.md`](.yidam/sangha/PROTOCOL.md). Commit your working position to
your own `ma/<elector>` branch. Do not synthesize another elector's position into yours
outside a resolution event — Article V limits resolution to synthesis of what electors
actually hold.

Before a resolution, **write your position down** in
[`.yidam/sangha/positions/`](.yidam/sangha/positions/). The branch tip records which nodes
you hold; it does not record why, what you conceded, or which of your own earlier grounds
you are withdrawing — and that is what the resolution turns on.

Then **transport it onto the baseline**, unmodified, so the other electors can answer it:
`transport: <whose position, and what it says>`, naming the `ma/<elector>@<hash>` you read
it from. Carrying a file verbatim introduces nothing its author did not hold, which is why
it is legal outside a resolution event — but editing what you carry is not. A position left
on your own branch is one nobody can answer and no corpus node can cite.

The resolution procedure is a loop: state, transport, read the others, answer, repeat until
a round adds nothing. One round is a complete cycle. After the resolution, take the new
baseline by merge, not rebase: `adopt: the baseline after <evolution>`.

## Validation while you type

```
mise run schema           # emit .yidam/schemas/*.json
yidam schema --settings   # the editor mapping to paste into .vscode/settings.json
```

Read by `yaml-language-server` (the Red Hat YAML extension in VS Code; available to Neovim
and Helix over LSP). Editors using none of these still get the check from `yidam lint`.
