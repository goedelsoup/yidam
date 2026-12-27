# yidam

**yidam turns a git repository into a knowledge graph that people and agents write together,
and ships the CLI that checks every change to it.**

[Explore yidam in diagrams](docs/visual-guide.md), from the first files in a repository to a merged inquiry.

[Inside a query](docs/inside-a-query.md) follows a read through the CLI, MCP and Git.
[Inside retrieval](docs/inside-retrieval.md) follows a phrase from search to agent context.
[Inside a proposal](docs/inside-a-proposal.md) follows a write from preview to merge.
[From question to answer](docs/agent-walkthrough.md) ties the three paths together in one streamflow example.
[Two agents, one graph](docs/two-agents.md) follows concurrent drafts through review and a merge conflict.
[When agents disagree](docs/when-agents-disagree.md) follows a clean merge through evidence review and collective resolution.
[When evidence changes](docs/new-evidence.md) traces a correction back to a settled claim in a runnable lab.
[Across repositories](docs/across-repositories.md) follows a disputed citation through three upstream editions.
[Trace a claim](docs/trace-a-claim.md) follows a memo through three repositories to the original logs.

## Getting started

Install the CLI. It ships as a binary, so no toolchain is needed:

```sh
curl -fsSL https://raw.githubusercontent.com/goedelsoup/yidam/main/install.sh | sh
```

The script resolves the latest release for your platform, verifies its checksum, and installs
to `~/.local/bin`. `brew install goedelsoup/tap/yidam` serves the same binary, and
[Installation](https://goedelsoup.github.io/yidam/installation/) has the line for every other
channel, the build from source among them. Then make a corpus, in an empty directory:

```sh
git init -q my-domain && cd my-domain
yidam init
yidam graph-check && yidam lint
git add -A && git commit -m 'genesis: my-domain'
```

The third line is the gate. Over what `init` wrote, it prints:

```text
Checked 2 instances across 2 classes — all clean.
lint: 0 finding(s), no errors
```

`init` writes two classes, one node of each, and one source entry, all placeholders. It does
not pin a CLI version, vendor the inherited model, or lay down the scaffold and CI that
[a full repository](#a-full-repository) carries, and it holds no dialogue about your domain.
[Your first corpus, by hand](https://goedelsoup.github.io/yidam/first-corpus-by-hand/) explains
every key it wrote. The [quickstart](https://goedelsoup.github.io/yidam/quickstart/) takes a
worked corpus through a failing gate and its repair, in about twenty minutes. The binary
carries that corpus, so it needs no clone either:

```sh
git init -q streamflow && cd streamflow
yidam init --example streamflow
yidam graph-check && yidam lint
```

### An agent in a corpus

In Claude Code, two lines install the plugin:

```
/plugin marketplace add goedelsoup/yidam
/plugin install yidam@yidam
```

They add the MCP server registration and thirteen skills, each one saying when to ask the server
rather than guess. The plugin carries no binary, so install the CLI first. Without the plugin,
`claude mcp add yidam -- yidam serve --mcp` registers the server alone, and
[Connecting an agent](https://goedelsoup.github.io/yidam/mcp-server/) covers every other client.
The same folder installs into [Antigravity](yidam/plugin/README.md#antigravity) and into
[ChatGPT and Codex](yidam/plugin/README.md#chatgpt-and-codex).

MCP Registry name: `mcp-name: io.github.goedelsoup/yidam`

A session then reads like this, in lines cut from the transcript one of this repository's
tests prints. `~` is a call the agent makes, `$` a command a person runs, `…` a cut.

<!-- session: journey_smoke_an_agent_session_writes_a_proposal_is_refused_and_reconnects -->
```text
~ get_node concept/release-schedule
    ← … "label":"Release schedule","links":[{"relationship":"relates-to","target":"concept/operating-rule"}] …
~ propose
    ← … "written":{"branch":"propose/d2d73a3","commits":["ebb00ce"]} …
$ git diff --name-only main..propose/d2d73a3
    .yidam/catalog/operating-record.md
~ propose (a second time at this HEAD)
    ← … propose-refused: propose/d2d73a3 already exists — this HEAD has been proposed on already. …
$ git merge --ff-only -q propose/d2d73a3
~ propose, dry run (reconnected)
    ← … "branch":"propose/ebb00ce","head":"ebb00ce","proposals":[] …
```

The agent reads a node and drafts what the corpus owes as a commit on a `propose/` branch. It
cannot merge that branch, and a second write at the same head is turned down. A person merges
it, and the agent reconnects to a corpus with nothing left to propose.

## The model

Most knowledge systems keep the graph in a database and the prose in files, then spend their
lives keeping the two in agreement. yidam removes the database. In a yidam-derived repository
the graph is the repository:

| Git | Graph |
|---|---|
| a file | a node — one concept, relation, artifact, or open question |
| a markdown link `[label](path)` | a directional edge |
| a commit | a knowledge event |
| a branch | a parallel inquiry thread |
| a merge | a synthesis |

Git already keeps provenance, attribution, review, blame and history. yidam adds the model
that makes a repository legible as knowledge, and the tooling to query, lint and export it.

Every commit is one of two kinds. An **epistemic** commit says that what the corpus knows has
changed, and its message is testimony. An **operational** commit says the pipeline advanced:
an extraction ran, or an index was rebuilt. A closed vocabulary of leading verbs carries the
difference (`establish:`, `revise:`, `open:`, `close:` against `extract:`, `refresh:`,
`index:`, `regen:`). The `genesis:` commit above is the first of the first kind, and
`yidam lint --commits` holds every later subject to the list in
[prelude/GRAPH.md](yidam/prelude/GRAPH.md).

**This repository is the template, not an instance of it.** It holds no domain knowledge.

## Read the documentation

**[goedelsoup.github.io/yidam](https://goedelsoup.github.io/yidam/)** renders everything under
[`docs/`](docs/README.md) with a sidebar, search and working cross-links. It documents the
current release. Earlier releases keep their own paths, and
[`/yidam/main/`](https://goedelsoup.github.io/yidam/main/) documents unreleased tooling.

Start at [What yidam is](https://goedelsoup.github.io/yidam/what-yidam-is/) for the model,
the [CLI reference](https://goedelsoup.github.io/yidam/cli-reference/) for a command or a flag,
[Configuration](https://goedelsoup.github.io/yidam/configuration/) for a key or an environment
variable, and [RFCs](https://goedelsoup.github.io/yidam/rfcs/README/) for a design under review.

## Naming

The names are borrowed from Tibetan Buddhist practice, and the register is deliberate. Each
one marks a part of the system:

| Term | Role in the system |
|---|---|
| **yidam** | The chosen form one commits to — here, the durable infrastructure every derived repository carries |
| **sadhana** | *Practice* — the scaffold that gives a derived repository its shape |
| **samudaya** | *Arising* — seed files placed before a bootstrap, consumed at genesis |
| **sangha** | The collective — electors, their positions, and settled resolutions |
| **rigpa** | *Clear seeing* — a settled collective understanding; the branch `rigpa/<evolution>` |
| **ma** | *Voice, position* — one elector's working branch, `ma/<name>` |
| **kuten** | *The form a practice takes* — a declaration of what a corpus's work is aimed at |
| **tonpa** | *The one who shows* — another corpus installed as a bundle dependency, cited and never edited |

[Vocabulary](https://goedelsoup.github.io/yidam/vocabulary/) has the full definitions, the
`[verified]`, `[inference]` and `[open]` claim markers among them.

## A full repository

`yidam init` gives a corpus. A full repository also pins its CLI, vendors the inherited model
under `.yidam/`, and carries the scaffold, the task layer and CI. The two commands that make
one copy the template, so both run from a checkout of it:

```sh
git clone https://github.com/goedelsoup/yidam && cd yidam
yidam clone ../my-domain          # new repo, fresh git history
yidam overlay ../existing-repo    # existing repo, content untouched
```

Neither writes knowledge. Point an agent at the new repository's `BOOTSTRAP.md`. It holds an
ontology dialogue with you before it scaffolds anything, and only then writes the genesis
commit; [Bootstrap flow](https://goedelsoup.github.io/yidam/bootstrap-flow/) is the
specification. Files dropped into `samudaya/` beforehand seed that dialogue, as
[samudaya/README.md](samudaya/README.md) describes.

For editors, `yidam serve --lsp` is a language server in the binary you installed, and a VS
Code extension renders the same verdicts.
[Editor setup](https://goedelsoup.github.io/yidam/editor-setup/) has the line for each.

## Repository map

| Path | Layer |
|---|---|
| [`yidam/prelude/`](yidam/prelude/) | The inherited model: scripture, identity, graph model, constitution, phases, conduct guidelines, skills, SDKs |
| [`yidam/cli/`](yidam/cli/) | The `yidam` binary — corpus analysis, linting, indexing, export, MCP server |
| [`yidam/plugin/`](yidam/plugin/) | The plugin, for Claude Code, [Antigravity](yidam/plugin/README.md#antigravity) and [Codex](yidam/plugin/README.md#chatgpt-and-codex) — server registration, skills, hooks |
| [`sadhana/`](sadhana/) | The scaffold copied into derived repos — directory shape, README stubs, root files, CI |
| [`samudaya/`](samudaya/) | Seed layer — axioms, hints, constraints, augmentations; consumed at genesis |
| [`docs/`](docs/README.md) | Documentation for yidam itself: design docs, RFCs, vocabulary |
| [`examples/`](examples/README.md) | Worked corpora for reading — compiled into the binary, not copied into a derived repository |
| [`BOOTSTRAP.md`](BOOTSTRAP.md) | The agent entry prompt a derived repo is bootstrapped from |
| [`mise.yidam.toml`](mise.yidam.toml) | The inherited task layer derived repos include |

Three layers meet in a derived repo and each has a different lifetime: `yidam/` is vendored
and re-vendored as the template evolves; `sadhana/` becomes the repo's own content at genesis
and diverges from there; `samudaya/` is consumed and deleted, surviving only in history.
[yidam/README.md](yidam/README.md) maps the rest of `yidam/`.

## The CLI

```
yidam doctor              is this setup sound? pin, PATH, prelude age, index, REGEN
yidam graph-check         orphans, broken links, missing labels — the gate CI runs
yidam lint --commits      quality checks against a baseline ratchet, plus the commit vocabulary
yidam due                 the clocks read together: index, catalog TTL, questions, phases, and more
yidam query 'a -rel-> b'  a typed path over the resolved graph
yidam log                 commit history classified as testimony or pipeline work
yidam propose             draft findings as epistemic commits on a `propose/<head>` branch
yidam serve --mcp         serve the corpus to MCP-capable agents over stdio
yidam serve --lsp         the language server — diagnostics, definition, references, rename, quick fixes
yidam export --format …   bundle · web · rdf · graphml · sqlite · llms · textql · warehouse
```

That is a sample. `yidam --help` lists the commands a session usually needs and
`yidam --help-all` lists every one, grouped. Both mark with `*` the commands that rewrite files
in the repository they are run against. `doctor` is the one to reach for when something is off
and you do not yet know what; it writes nothing and uses no network. `due` reports what is owed
and exits zero however much it finds, unless you pass `--strict`. The
[CLI reference](https://goedelsoup.github.io/yidam/cli-reference/) has every command, and
[Check which build you
have](https://goedelsoup.github.io/yidam/installation/#check-which-build-you-have) is the one
table of what each cargo feature adds.

MSRV is Rust 1.89, the toolchain this repo pins; [VERSIONING.md](VERSIONING.md) records why
raising it is a minor bump at least.

## Working on yidam

```sh
mise install             # provision toolchains (rust, python, uv, node)
mise run yidam-build     # install the full-feature binary into .local/bin
mise run ci-fast         # fmt-check, clippy -D warnings, tests (harness, CLI, domains)
mise run parity          # the Rust, TypeScript and Python SDKs against one set of fixtures
mise run verify          # Dafny specs and Lean 4 proofs (dafny + lake installed separately)
mise run docs-dev        # docs site on http://localhost:4321/yidam/
```

This is the maintainer's setup, not the one [Getting started](#getting-started) describes:
`yidam-build` compiles every feature, which is why `mise install` provisions what it does.
[Contributing](https://goedelsoup.github.io/yidam/contributing/) has what a change needs
before it is pushed.

## Status

Pre-1.0. The template, the bootstrap protocol, and the CLI version independently on separate
release trains — see [VERSIONING.md](VERSIONING.md) before bumping anything. Derived repos pin
what they inherited in their own `.yidam.toml`.

## License

[MIT](LICENSE).
