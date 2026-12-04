# The yidam Claude Code plugin

`/plugin install yidam@yidam` — the MCP server and the practice it enforces, in one step.

```
/plugin marketplace add goedelsoup/yidam
/plugin install yidam@yidam
```

## What it installs

**The server.** [`.mcp.json`](.mcp.json) registers `yidam serve --mcp` over stdio, which is
the surface RFC-0005 froze: seventeen read tools over the corpus, two more at the `act` tier
that a corpus has to ask for, a capability block that declares its holes at connect time, and
an `absence` field on every empty answer saying which kind of nothing it is.

**Eleven skills**, in [`skills/`](skills/) — one per decision the corpus constrains, two for
the decision of what to do next, one for the project that is not a corpus yet, and three for
work only the CLI does:

| Skill | Fires before | Calls |
|---|---|---|
| `starting-a-corpus` | there being a corpus at all | nothing — the server is not running yet |
| `starting-a-session` | choosing what to work on | `cycle`, `propose` |
| `running-a-round` | working the loop rather than one task | `cycle`, then each `tool` act's `argv`; `propose` to draft commits, `check_subject` for their subjects |
| `writing-a-corpus-commit` | a commit subject | `check_subject` |
| `tagging-a-claim` | an evidence tag | `claim_tags` |
| `linking-a-node` | a link between nodes | `licensed_edges`; `neighbors` where the class contract is absent |
| `citing-a-dependency` | a `cites:` into a dependency | `check_citation` |
| `reading-a-corpus` | answering from the corpus | `retrieve`, `get_node`, `query`, … |
| `upgrading-a-corpus` | a re-vendor or a migration | nothing — runs `yidam migrate` and the vendor task |
| `resolving-in-a-sangha` | settling a disagreement between electors | nothing — git and `yidam sangha` |
| `storing-an-artifact` | bytes too large or too licensed for git | nothing — runs `yidam vault` |

Four of those tools exist for exactly this reason. The commit vocabulary, the evidence tags
and the licensed edges are documented in the prelude, and an agent that has to hold that
prose in context complies by having remembered; the tools make it cheap to ask instead. The
skills are what put the asking at the point in the loop where the decision is made.

The `Calls` column summarises each skill's `skill.toml`, which declares the state the skill is
for, the tools it calls and where a run of it stops. A test holds the column, the skill's prose
and the MCP contract to that declaration (RFC-0075), so a cell may name fewer tools than the
skill calls but never one it does not.

## What the skills are not

They do not restate the rules. A skill carries *when to ask* and the traps in reading the
answer; the tool carries the content; the prelude carries the reasoning, which is what makes
a rule arguable. A second copy of a closed vocabulary is a second thing to hold in step, and
[`yidam/cli/tests/suite/claude_plugin.rs`](../cli/tests/suite/claude_plugin.rs) fails if a skill writes a
name the frozen contract does not define — or if a tool exists that no skill says when to
reach for.

The last three call no tool because the server has no act for them: an upgrade rewrites the
corpus, a resolution is a loop of git commits, and a vault writes to a store. Each says when to
reach for the CLI and the few traps, and links the page that holds the reasoning.

`bootstrap.md`, the prelude's only skill, does not travel. It is an agent prompt for an
**empty** repository, and this plugin installs into one that already exists.

`starting-a-corpus` is the one skill that fires where the server does not. It is not a copy
of `bootstrap.md` and does not try to be one: it asks the three ontology questions, runs
`yidam init` with the classes they settled, runs the gates over what it wrote, and hands off
to the dialogue for the growing. The reason it exists is #950 — the plugin could serve a corpus and could not
cause one to exist, and the refusal it left a reader holding named two commands that only work
from inside a template checkout. `claude_plugin.rs` holds both halves: every skill's
description has to say which of the two states it fires in, and the launcher's refusal has to
name a skill rather than a command that needs a checkout.

## What it does not carry

**A binary.** Install `yidam` from any channel in
[docs/installation.md](../../docs/installation.md) first. If it is not on `PATH`,
[`scripts/serve.sh`](scripts/serve.sh) refuses with the install line rather than failing as a
dead server; set `YIDAM_BIN` if it lives somewhere the launcher cannot guess.

**A corpus of its own choosing.** The launcher serves the project's git toplevel unless
`YIDAM_ROOT` names another corpus, which is how one shared corpus reaches sessions opened in
other projects (#1520). Set it in the shell or in Claude Code's settings `env`. A `YIDAM_ROOT`
in no corpus is refused by name rather than served. A local build in `.local/bin/` is still
the project's, not the shared corpus's. The rest of the environment passes
through `exec` unchanged, `FASTEMBED_CACHE_DIR` and the `HF_*` variables included.

The launcher also refuses a directory with no `.yidam/`. A plugin is installed once and
Claude Code starts its servers in every project, so that is the ordinary case rather than the
odd one. `serve` refuses it too, as of #549 — checking here is what lets the message be about
the plugin, and what avoids starting a 50 MB binary in every non-corpus project to be told
no. The refusal names the repair, and the repair it names works from any directory: the
`starting-a-corpus` skill, and the page that skill follows.

## Releasing

The marketplace is [`.claude-plugin/marketplace.json`](../../.claude-plugin/marketplace.json)
at the repository root, so `/plugin marketplace add goedelsoup/yidam` reads the default branch
and no tag is involved. That is deliberate: four layers already publish onto one release list
(see [VERSIONING.md](../../VERSIONING.md)), and a fifth tag prefix on it buys nothing here.
`version` in [`.claude-plugin/plugin.json`](.claude-plugin/plugin.json) is what a person sees
in `/plugin list`; bump it when the skills or the launcher change.

Validate before pushing:

```sh
claude plugin validate --strict .              # the marketplace manifest
claude plugin validate --strict yidam/plugin   # the plugin manifest
```
