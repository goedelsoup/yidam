# The yidam plugin, for Claude Code, Antigravity and Codex

One folder, installed by any of the three. The sections below describe the Claude Code install;
[Antigravity](#antigravity) and [ChatGPT and Codex](#chatgpt-and-codex) say what differs there.

`/plugin install yidam@yidam` — the MCP server and the practice it enforces, in one step.

```
/plugin marketplace add goedelsoup/yidam
/plugin install yidam@yidam
```

## What it installs

**The server.** [`.mcp.json`](.mcp.json) registers `yidam serve --mcp` over stdio, which is
the surface RFC-0005 froze: seventeen read tools over the corpus, three more at the `act` tier
that a corpus has to ask for, a capability block that declares its holes at connect time, and
an `absence` field on every empty answer saying which kind of nothing it is.

**Thirteen skills**, in [`skills/`](skills/) — one per decision the corpus constrains, two for
the decision of what to do next, one for answering somebody outside the corpus, one for the
project that is not a corpus yet, and four for work only the CLI does:

| Skill | Fires before | Calls |
|---|---|---|
| `starting-a-corpus` | there being a corpus at all | nothing — the server is not running yet |
| `starting-a-session` | choosing what to work on | `cycle`, `propose` |
| `running-a-round` | working the loop rather than one task | `cycle`, then each `tool` act's `argv`; `propose` to draft commits, `check_subject` for their subjects |
| `writing-a-corpus-commit` | a commit subject | `check_subject` |
| `tagging-a-claim` | an evidence tag | `claim_tags` |
| `linking-a-node` | a link between nodes | `licensed_edges`; `neighbors` where the class contract is absent |
| `citing-a-dependency` | a `cites:` into a dependency | `check_citation` |
| `reading-a-corpus` | answering from the corpus | `retrieve`, `get_node`, `query`, …; `doubt` where a node does not hold |
| `answering-from-a-corpus` | telling somebody outside the corpus what it says | `retrieve`, `get_node`, `claims`, `open_questions`, `check_citation`; `doubt` where it is wrong |
| `upgrading-a-corpus` | a re-vendor or a migration | nothing — runs `yidam migrate` and the vendor task |
| `revising-a-class` | a change to what a class declares | nothing — runs `yidam fit`, `yidam propose` and `yidam migrate` |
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

## What it adds to Claude Code

The plugin also carries a hooks module, in [`hooks/`](hooks/), which changes Claude Code's own
interface where the skills and the server cannot.

**A branch review.** `/yidam-review [range] [--root DIR]` opens a pane that reads a corpus
branch from yidam's own reports, side by side: the commits in the range, the nodes and edges
the range changes, the gates a derived repository's CI runs (`graph-check`,
`lint --commits --range`, `regen --check`) and the advisory reports CI never runs
(`check-diff`, `score`). With no range it reads the work since the branch left the mainline.
The pane's buttons hand the review to Claude or ask for a pull request description from it;
both fill the prompt and submit nothing.

**A review tool.** Where the session's folder holds `.yidam/`, Claude can call `review_range`
and get the same review in one call. It only reads, and the pane then shows what Claude read.
The server has no tool over a range, which is the gap this fills.

**A loop row.** One row above the prompt, read from `yidam cycle`: what is blocking, what is
due, what is in flight, and the next act. Its button hides it for the session, and it is
absent where there is no corpus.

The module keeps the rule the editors keep (RFC-0016): TypeScript arranges what a report says,
and the CLI computes every verdict. A section the CLI declines carries the CLI's own sentence
for why. [`hooks/yidam.ts`](hooks/yidam.ts) is the one file that starts a process, and every
`yidam` invocation it can make is a row of one table there. None of them writes: `regen` is
only ever run as `regen --check`.
[`plugin_mod.rs`](../cli/tests/gates/plugin_mod.rs) holds each field that table reads to the
report schema and the goldens, and `claude_plugin.rs` holds each command to the binary's own
`--help`: it exists, it answers `--format json`, and a command that writes is run with the
flag that stops it.

Outside a corpus the command still answers, with less. `log` and `diff` read plain git
history; the gates that need `.yidam/` say so in the CLI's words.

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
description has to say which of the two states it fires in. The server's refusal names `yidam
init`, not a command that needs a checkout.

## Which copy of a skill is authoritative

The same skill can reach an agent from three places.

| Where | The copy to follow |
|---|---|
| Claude Code, Antigravity or Codex with this plugin | The plugin's files, in [`skills/`](skills/) |
| Any other client of `yidam serve --mcp` | The binary's copy, compiled from these files and served as prompts and resources |
| A corpus with its own skill of the same name | The corpus's, over both |

The server applies the last row itself: it serves the corpus's skill and not its own. Claude Code
does not. It names this plugin's skills `yidam:<skill>`, so both load, and the corpus's is the one
to follow.

### When the plugin and the binary disagree

In Claude Code the plugin comes from the latest CLI release, so the two agree when both are up to
date. Each is updated on its own, so either can fall behind.

- **The binary is older.** A skill names a tool, command or flag the binary does not have. The
  binary refuses it, and for a command or flag it prints its own version. Upgrade `yidam` from the
  channel you installed it from ([docs/installation.md](../../docs/installation.md)).
- **The plugin is older.** Its skills say nothing of what the binary added. Update it:

```bash
claude plugin marketplace update yidam
```

```bash
claude plugin update yidam@yidam
```

Then restart Claude Code. It does not update this plugin by itself unless you turn on auto-update
for the marketplace.

The [Antigravity](#antigravity) install comes from the latest CLI release too. The Codex install
comes from the default branch, so there the plugin can be ahead of every released binary. The
binary's refusal is the same. If you already have the latest release, wait for the next one.

## What it does not carry

**A binary.** Install `yidam` from any channel in
[docs/installation.md](../../docs/installation.md) first. If it is not on `PATH`,
[`scripts/serve.sh`](scripts/serve.sh) refuses with the install line rather than failing as a
dead server; set `YIDAM_BIN` if it lives somewhere the launcher cannot guess.

**A corpus of its own choosing.** `serve` reads `YIDAM_ROOT`, and the launcher no longer does
(#2230): the project's git toplevel is served unless `YIDAM_ROOT` names another corpus, which is how
one shared corpus reaches sessions opened in other projects (#1520). Set it in the shell or in Claude
Code's settings `env`. A `YIDAM_ROOT` in no corpus is refused by name by the server, whichever client
started it. The launcher is left with the binary: `YIDAM_BIN`, `PATH`, and a local build in `.local/bin/`,
which is the project's, not the shared corpus's. The rest of the environment passes through `exec`
unchanged, `FASTEMBED_CACHE_DIR` and the `HF_*` variables included.

**Only the tools a project calls.** A non-empty `YIDAM_SERVE_TOOLS` reaches `serve --mcp` as
`--tools`: the launcher passes it, because a binary older than cli/v0.34.0 does not read the
variable itself, and a newer one reads it too and lets the flag win. So a project that only consults a shared corpus can be served
`retrieve,get_node,open_questions` and not the authoring tools (#2442). Every tool definition is
sent with every request, so the ones a session never calls are paid for on each one.

A directory with no `.yidam/` is refused by `serve` (#549), not the launcher. A plugin is installed
once and Claude Code starts its servers in every project, so that is the ordinary case. Checking in
the server is what lets every client hear it, at the price of starting a 50 MB binary in each
non-corpus project to be told no. The refusal names the repair that works from any directory,
`yidam init`. It does not name the `starting-a-corpus` skill, which is for deciding the classes
first; ask the agent to make the project a yidam corpus.

## Antigravity

Antigravity reads its own three files from this folder: `.antigravity-plugin/plugin.json`,
[`mcp_config.json`](mcp_config.json) and [`hooks.json`](hooks.json). The skills and
[`scripts/serve.sh`](scripts/serve.sh) are the same files Claude Code uses;
`mcp_config.json` passes the script `--no-project-build`.

No live Antigravity has loaded this plugin yet. It is written from Antigravity's documentation,
and the tests here hold the files to each other and to the binary.

### Install

Install `yidam` first ([docs/installation.md](../../docs/installation.md)). Then install the
plugin from a clone, since no install from a subdirectory of a repository is documented. Clone the
`plugin-release` branch, which holds the latest CLI release:

```bash
git clone --branch plugin-release https://github.com/goedelsoup/yidam
```

```bash
agy plugin install "$PWD/yidam/yidam/plugin"
```

Without `agy`, copy the folder to `~/.gemini/config/plugins/yidam` for every project, or to
`.agents/plugins/yidam` in one.

To update after a release, run `git pull` in the clone, then install or copy the folder again.

### Use

**The server** is named `yidam_yidam`. **The skills** are `/starting-a-session` and the others,
with no plugin prefix.

**The brief.** A conversation started in a corpus is handed `yidam cycle --brief` by
[`scripts/antigravity-hook.sh`](scripts/antigravity-hook.sh). It finds the corpus from the
conversation's directory. It runs `YIDAM_BIN`, else `yidam` on `PATH`. It needs no `jq` or
`python3`, because `yidam` reads the event. With no binary, or one too old to take
`--unless-wired` (before cli/v0.37.0), it answers `{}` and the session starts without a brief. An
application started from the desktop may not have your shell's `PATH`.

**Which binary.** The hook and the server both run `YIDAM_BIN`, else `yidam` on `PATH`. Neither
runs a file from the folder you open: not `.yidam/bin/`, and not the `.local/bin/` build the
Claude Code install falls back to. An installed plugin fires in every folder you open, and
running a file from one would trust it unasked. With neither, the server stops with the install
line. To have the brief come from a repository's pin, wire the repository's own hook:

```bash
yidam migrate scaffold --entry antigravity-hooks
```

**Both hooks at once.** Antigravity runs every hook it finds, so two would hand out two briefs.
The plugin's hook answers `{}` wherever `.agents/hooks.json` runs `yidam hook session-start` at
`SessionStart`. It looks from the event's `cwd` and each of its `workspacePaths`, up to that
repository's top. An event that names no directory is looked for from the plugin's own folder. One that names
directories is never briefed from the corpus around that folder.
The repository's hook is then the only one, and it runs once you trust the folder. A hook you have
set to `"enabled": false` still stands the plugin's down, so delete the entry to hand the brief
back to the plugin.

The file has to be strict JSON with the key spelled `SessionStart`. With a comment, a trailing
comma, a byte order mark or another casing, the plugin counts the repository as unwired. Nobody
has checked whether Antigravity accepts such a file; if it does, the conversation gets two briefs.

**Which corpus the server serves.** `serve` takes `YIDAM_ROOT`, else the git toplevel of the
directory it was started in. Antigravity does not document that directory for a plugin's server.
If `yidam_yidam` reports that it is not in a corpus, name one in a server of your own, in
`~/.gemini/config/mcp_config.json`:

```json
{
  "mcpServers": {
    "yidam-corpus": {
      "command": "yidam",
      "args": ["serve", "--mcp"],
      "env": { "YIDAM_ROOT": "/path/to/your/corpus" }
    }
  }
}
```

Antigravity does not document whether a plugin's server gets your shell's variables. To be sure of
`YIDAM_SERVE_TOOLS` too, set it in that `env`. [The MCP server docs](../../docs/mcp-server.md#antigravity)
cover a server of your own, and sharing one through `.agents/`.

**One rule file is limited to 24,000 bytes.** Antigravity cuts off a longer one. Do not wire
`bootstrap.md`, which is over twice that, as a rule or include it in one with `@`.

### What the Claude Code plugin has and this one does not

- The branch review: no `/yidam-review` pane and no `review_range` tool.
- The loop row above the prompt.
- A one-line install from a marketplace.
- A check at the end of a turn. `yidam hook stop` prints nothing Antigravity reads, so it is not
  wired, and the next conversation's brief reports what moved.
- A known author line. Claude Code ends a commit with a `Co-Authored-By:` line naming the model
  unless its `attribution` setting says otherwise. Antigravity's documentation says nothing about
  one, and nobody has checked what it writes. Ask for the line, which the
  [conduct guideline](../prelude/guidelines/agent-conduct.md#commit-deliberately) wants, and look at
  the first commit.

## ChatGPT and Codex

For Codex's CLI and the ChatGPT desktop app, which run the same plugins on your machine.
Hosted ChatGPT cannot start a server there, and this plugin does not serve it. The marketplace
is [`.agents/plugins/marketplace.json`](../../.agents/plugins/marketplace.json), the manifest is
[`.codex-plugin/plugin.json`](.codex-plugin/plugin.json) and the server is
[`codex.mcp.json`](codex.mcp.json). The skills and [`scripts/serve.sh`](scripts/serve.sh) are
the same files Claude Code uses.

It was tried with Codex 0.179.0: installed into an empty `CODEX_HOME`, updated, disabled and
removed, with the server answering from an example corpus. The desktop app's own screens have
not been tried.

### Install

This install comes from the default branch, not from a release. Codex documents a `git-subdir`
source that could name the `plugin-release` branch. No install of this plugin from one has been
tried, so the entry still names the folder ([#2733](https://github.com/goedelsoup/yidam/issues/2733)).

Install `yidam` first ([docs/installation.md](../../docs/installation.md)). Then:

```bash
codex plugin marketplace add goedelsoup/yidam
```

```bash
codex plugin add yidam@yidam
```

Start a new session afterwards. **The server** is named `yidam`, and **the skills** are
`yidam:starting-a-session` and the others.

### Update

```bash
codex plugin marketplace upgrade yidam
```

A marketplace added from a folder on disk has nothing to upgrade. Run
`codex plugin add yidam@yidam` again after changing the folder.

### Name the model in a commit

The [conduct guideline](../prelude/guidelines/agent-conduct.md#commit-deliberately) wants each commit
an agent writes to name its model in a `Co-Authored-By:` line. Codex does not do that by default.
In the source of Codex 0.180.0, a commit gets `Co-authored-by: Codex <noreply@openai.com>` when you
are signed in with ChatGPT and the workspace has attribution on. That names the product and not the
model. With an API key, or with attribution off, it gets no line. This was read in
[Codex's source](https://github.com/openai/codex/tree/rust-v0.180.0/codex-rs/ext/git-attribution)
and not tried. Ask Codex for a line that names the model.

### Choose the corpus and the binary

`serve` takes `YIDAM_ROOT`, else the git toplevel of the session's directory. Outside a corpus
the server does not start, and Codex reports the MCP startup as failed.

The server runs `YIDAM_BIN`, else `yidam` on `PATH`. It never runs a file from the folder the
session opened, so the `.local/bin/` build the Claude Code install falls back to is not used.

Codex hands a server only the variables its config lists. This one lists `YIDAM_ROOT`,
`YIDAM_BIN`, `YIDAM_SERVE_TOOLS`, `CODEX_HOME` and the four that move the model cache. Set
them in the environment Codex starts from. An application started from the desktop may not have
your shell's variables or its `PATH`. A server of your own names a corpus without them:

```bash
codex mcp add yidam-corpus --env YIDAM_ROOT=/path/to/your/corpus -- yidam serve --mcp
```

### Beside a repository's own server

`yidam migrate scaffold --entry codex-mcp` writes a server named `yidam` into a repository's
`.codex/config.toml` ([the MCP server docs](../../docs/mcp-server.md#codex)). In a project you
trust, that server replaces the plugin's, so there is one `yidam` server. It starts from the
repository's pin. The plugin's skills stay.

### Disable or remove

In `~/.codex/config.toml`:

```toml
[plugins."yidam@yidam"]
enabled = false
```

Or remove it:

```bash
codex plugin remove yidam@yidam
```

### What this install does not have

- A hook. The plugin wires none. A repository that wants the brief wires its own, which Codex
  runs once you trust it: `yidam migrate scaffold --entry codex-hooks`.
- The branch review and the loop row above the prompt, which are Claude Code's.

## Releasing

The marketplace is [`.claude-plugin/marketplace.json`](../../.claude-plugin/marketplace.json)
at the repository root, and `/plugin marketplace add goedelsoup/yidam` reads it from the default
branch. Its entry does not install from there. It names this folder at the `plugin-release`
branch, which holds the commit of the latest `cli/v*` release. The last part of
[`release.yml`](../../.github/workflows/release.yml) moves the branch, once the release's
binaries are published, and it never moves it backwards. So a change here reaches Claude Code at
the next CLI release, not when it merges.

A branch and not a tag, because it moves, and because four layers already publish onto one tag
list (see [VERSIONING.md](../../VERSIONING.md)). Nobody commits to it.
[`plugin_release_ref.rs`](../cli/tests/gates/plugin_release_ref.rs) holds the entry and the
workflow to one branch name, and
[`install-channels.yml`](../../.github/workflows/install-channels.yml) checks after each release
that the branch and the release are the same commit.

The [Antigravity](#antigravity) clone line names that branch too, and the same test holds it.
Codex does not use it yet: it installs from the default branch.

`version` in [`.claude-plugin/plugin.json`](.claude-plugin/plugin.json) is what a person sees
in `/plugin list`; bump it when the skills, the launcher or the hooks module change, and in
[`.antigravity-plugin/plugin.json`](.antigravity-plugin/plugin.json) and
[`.codex-plugin/plugin.json`](.codex-plugin/plugin.json) with it. The path in
[`codex.mcp.json`](codex.mcp.json) names the version too, and a test holds the two together.
Without a bump, `claude plugin update` tells everyone who has the plugin that it is current. A test
fails when these files differ from the last `cli/v*` release and the version is not higher.

Validate before pushing:

```sh
claude plugin validate --strict .              # the marketplace manifest
claude plugin validate --strict yidam/plugin   # the plugin manifest and the hooks module
claude plugin test yidam/plugin                # the hooks module's own tests
agy plugin validate --strict yidam/plugin      # the Antigravity manifest, config and hooks
```

No CI job runs the last two. Codex has no validate command: install into an empty
`CODEX_HOME` and read `codex mcp list`. The hooks module is written against types Claude Code generates
when it loads the plugin, into `.claude-plugin/types/`, which is ignored; nothing in this
repository can install them. What CI does hold is the table of commands, as above.
