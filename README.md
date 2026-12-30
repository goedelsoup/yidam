<h1><picture>
  <source media="(prefers-color-scheme: dark)" srcset="yidam/design/assets/logo-dark.svg">
  <img src="yidam/design/assets/logo.svg" alt="yidam" width="198">
</picture></h1>

[![CI on main][ci-badge]][ci-link] [![Docs build on main][docs-build-badge]][docs-build-link] [![Latest CLI release][cli-release-badge]][cli-release-link]
[![yidam on crates.io][crate-badge]][crate-link] [![CLI line coverage with all features][coverage-badge]][coverage-link] [![MIT license][license-badge]][license-link]

**Build a knowledge graph in Git with people and AI agents.** Keep claims and sources in files. Use `yidam rename` to move a concept and update its incoming links together.

[Documentation](https://yidam.goedelsoup.io/docs/) · [Quickstart](https://yidam.goedelsoup.io/docs/quickstart/) · [Explore a graph](https://yidam.goedelsoup.io/docs/main/corpora/streamflow/) · [Connect an agent](#an-agent-in-a-corpus) · [Contribute](docs/contributing.md)

## Getting started

```sh
brew install goedelsoup/tap/yidam
```

Homebrew needs glibc 2.39 or newer on Linux.
As an alternative on macOS and Linux, the install script verifies the release checksum and installs to `~/.local/bin`.
On Linux with glibc 2.35–2.38, it selects the keyword build.

```sh
curl -fsSL https://raw.githubusercontent.com/goedelsoup/yidam/main/install.sh | sh
```

On Windows, [install the CLI from the ZIP](https://yidam.goedelsoup.io/docs/installation/#windows).
Run `yidam --version` to verify your installation.

### Try a working graph

Start outside an existing repository with Git identity configured. Choose an unused directory name.

```sh
git init -q streamflow && cd streamflow
yidam init --example streamflow
yidam graph-check
yidam lint
```

All eight nodes should pass. The [quickstart](https://yidam.goedelsoup.io/docs/quickstart/) shows
how to break three links and repair them together. If you already created `streamflow`, skip to the rename exercise.

### Create a graph

Choose this route for a small graph you can edit yourself. For inherited guidance and CI,
[start with the full template](#a-full-repository) before creating `.yidam/`.

Start in a fresh terminal outside the sample repository. Use an unused directory name.

```sh
git init -q my-domain && cd my-domain
yidam init
yidam graph-check && yidam lint
git add -A && git commit -m 'genesis: my-domain'
```

The two checks print the following results before the first commit.

```text
Checked 2 instances across 2 classes — all clean.
lint: 0 finding(s), no errors
```

`yidam init` creates two classes, one node of each class and a source entry.
[Build your first graph by hand](https://yidam.goedelsoup.io/docs/first-corpus-by-hand/)
explains how to replace the placeholders with your own material.

### An agent in a corpus

Install the CLI first. Open your graph in Claude Code and install the plugin.

```
/plugin marketplace add goedelsoup/yidam
/plugin install yidam@yidam
```

The plugin registers the MCP server and adds thirteen skills. To register only the server,
run `claude mcp add yidam -- yidam serve --mcp` from your repository.
[Connect another client](https://yidam.goedelsoup.io/docs/mcp-server/) or check which tools your agent can use.
You can also install the plugin in [Antigravity](yidam/plugin/README.md#antigravity) and
[ChatGPT and Codex](yidam/plugin/README.md#chatgpt-and-codex).

MCP Registry name: `mcp-name: io.github.goedelsoup/yidam`

This example uses a repository that [allows agent drafts](https://yidam.goedelsoup.io/docs/mcp-server/).
The agent calls MCP tools (`~`). A person runs Git commands (`$`). Ellipses mark omitted output.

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

The agent drafts a change on a `propose/` branch. The server refuses a second draft at the same commit.
A person reviews and merges the branch. After reconnecting, the agent finds nothing left to propose.

## The model

Most knowledge systems keep the graph in a database and the prose in files, then spend their
lives keeping the two in agreement. yidam removes the database. In a yidam-derived repository
the graph is the repository:

| In Git | In the knowledge graph |
|---|---|
| A corpus file such as `gage/canyon-outlet.yml` | A node representing one thing in the study |
| A `links:` entry | A named, directional relationship between nodes |
| A commit and its message | A record of what changed and why |
| A `phase/` branch | A bounded inquiry that can proceed alongside others |
| A merge into the baseline branch | The point where the inquiry joins the shared record |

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

**[yidam.goedelsoup.io/docs](https://yidam.goedelsoup.io/docs/)** renders everything under
[`docs/`](docs/README.md) with a sidebar, search and working cross-links. It documents the
current release. Earlier releases keep their own paths, and
[`/docs/main/`](https://yidam.goedelsoup.io/docs/main/) documents unreleased tooling.

Start at [What yidam is](https://yidam.goedelsoup.io/docs/what-yidam-is/) for the model,
the [CLI reference](https://yidam.goedelsoup.io/docs/cli-reference/) for a command or a flag,
[Configuration](https://yidam.goedelsoup.io/docs/configuration/) for a key or an environment
variable, and [RFCs](https://yidam.goedelsoup.io/docs/rfcs/README/) for a design under review.

| Follow a workflow | Illustrated guides |
|---|---|
| Learn the model | [From files to a merged inquiry](docs/visual-guide.md) · [From question to answer](docs/agent-walkthrough.md) |
| Follow an agent | [Query](docs/inside-a-query.md) · [Retrieval](docs/inside-retrieval.md) · [Proposal](docs/inside-a-proposal.md) |
| Review changes | [Concurrent drafts](docs/two-agents.md) · [Conflicting claims](docs/when-agents-disagree.md) · [New evidence](docs/new-evidence.md) |
| Check sources | [Across repositories](docs/across-repositories.md) · [Trace a claim](docs/trace-a-claim.md) |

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

[Vocabulary](https://yidam.goedelsoup.io/docs/vocabulary/) has the full definitions, the
`[verified]`, `[inference]` and `[open]` claim markers among them.

## A full repository

The full template adds inherited guidance, automated checks and a record of the template revision.
Start outside your example repositories. Get a fresh checkout of the template.

```sh
git clone https://github.com/goedelsoup/yidam && cd yidam
```

From that checkout, choose **one** command. Use an unused path for a new repository.
For an existing project, choose a repository without `.yidam/`.

```sh
yidam clone ../my-corpus       # new repository
```

```sh
yidam overlay ../existing-repo # existing project
```

Both copy the newest release, so the new repository downloads its `yidam` and compiles nothing.
Add `--ref HEAD` to copy the commit your checkout is on.

Open the destination in your agent. Describe the questions you want the graph to answer.
The [bootstrap dialogue](https://yidam.goedelsoup.io/docs/bootstrap-flow/) helps you choose classes
and relationships before the first knowledge commit. You can [supply seed files](samudaya/README.md) beforehand.

For editors, `yidam serve --lsp` is a language server in the binary you installed, and a VS
Code extension renders the same verdicts.
[Editor setup](https://yidam.goedelsoup.io/docs/editor-setup/) has the line for each.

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
[CLI reference](https://yidam.goedelsoup.io/docs/cli-reference/) has every command, and
[Check which build you
have](https://yidam.goedelsoup.io/docs/installation/#check-which-build-you-have) is the one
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
[Contributing](https://yidam.goedelsoup.io/docs/contributing/) has what a change needs
before it is pushed.

## Status

Pre-1.0. The template, the bootstrap protocol, and the CLI version independently on separate
release trains — see [VERSIONING.md](VERSIONING.md) before bumping anything. Derived repos pin
what they inherited in their own `.yidam.toml`.

## License

[MIT](LICENSE).

[ci-badge]: https://github.com/goedelsoup/yidam/actions/workflows/ci.yml/badge.svg?branch=main
[ci-link]: https://github.com/goedelsoup/yidam/actions/workflows/ci.yml?query=branch%3Amain
[docs-build-badge]: https://github.com/goedelsoup/yidam/actions/workflows/docs.yml/badge.svg?branch=main
[docs-build-link]: https://github.com/goedelsoup/yidam/actions/workflows/docs.yml?query=branch%3Amain
[cli-release-badge]: https://img.shields.io/github/v/release/goedelsoup/yidam?filter=cli%2Fv*&label=CLI&color=2254a4
[cli-release-link]: https://github.com/goedelsoup/yidam/releases
[crate-badge]: https://img.shields.io/crates/v/yidam
[crate-link]: https://crates.io/crates/yidam
[coverage-badge]: https://img.shields.io/endpoint?url=https%3A%2F%2Fyidam.goedelsoup.io%2Fdocs%2Fmain%2Fquality%2Fcoverage.json
[coverage-link]: https://yidam.goedelsoup.io/docs/main/quality/coverage/
[license-badge]: https://img.shields.io/badge/license-MIT-7b5d00
[license-link]: LICENSE
