# RFC-0092 — A session names the corpus it holds, and reaches another one by name

- **Status:** Draft
- **Track:** I75
- **Relates to:**
  - RFC-0005 (the MCP tool contract). §2 and §3 add to its handshake and to the arguments of
    its read tools.
  - #918, which keeps `--root` and `YIDAM_ROOT` away from a command that commits. This RFC
    keeps that line, and §2.3 leans on it.
  - #421, which gave `serve` a `--root`.
  - #1000, which made a named root with no `.yidam/` a refusal. §4.1 extends that to the working directory in one case.
  - #1520, which shares one corpus across projects through `YIDAM_ROOT`. §1.3 says what a
    session shows when that is in force.
  - #1444, the session-start hook. §1.2 changes the first line it prints.
  - RFC-0079 (a rule corpus over one subject).
  - RFC-0086 (a rule corpus over many subjects). They are the reason a person has several corpora open at once. Neither is changed.
  - The [RFC-0083 draft](https://github.com/goedelsoup/yidam/blob/510400335a377dfba8284d486b9fbd55b6f69bcb/docs/rfcs/0083-tonpa-has-no-registry.md)
    argued against a registry that resolves dependency names to addresses.
    [PR #2331](https://github.com/goedelsoup/yidam/pull/2331) closed without merging.
  - RFC-0033 §4.8 (the spanning filter)
  - #835 (`retrieve.corpora`)
  - `query.across`. §2.2 says how the new argument sits beside these.
  - #2326, where a path dependency is absent on a cluster pod. §4.2 is the same absence on a
    laptop, in a linked worktree.
- **Versioning layers touched:**
  - **MCP contract.** Minor. The handshake's `corpus` object gains fields (§1.1). Fourteen
    read tools gain one optional argument, and one tool is added (§2).
  - **CLI.** Minor. `serve` accepts more than one root (§3). `cycle --brief` prints a corpus
    line (§1.2). Root resolution changes in one measured case (§4.1). A path dependency is
    found from a linked worktree (§4.2).
  - **Reports.** The `status` report gains fields beside `root` (§1.1).
  - **Plugin and bundle.** The loop row and the `starting-a-session` skill name the corpus.
    The `.mcpb` manifest's `corpus` setting takes several directories (§3).
  - **Bundle format, lock, prelude, SDKs' parity functions, class schema.** None.
  - **The bump.** None while this is a Draft. It adds no command, flag, key or field yet.
- **Downstream reference case:**
  - city-engine, which declares six dependencies, each a sibling repository. Every one of
    them is the kind §4.2 measures.
  - `examples/cloud-inventory` over `examples/fleet-controls`, the pair every measurement in
    the Problem section was taken on.

## Summary

A person who keeps several corpora opens several sessions in the Claude desktop app, often
one per worktree, and sometimes wants one session to read two corpora. Every surface yidam
has inside Claude holds exactly one corpus, and most of them do not say which.

This RFC makes four changes.

1. **A session says which corpus it holds.** One identity, the same fields everywhere: in
   the MCP handshake, the `status` report, the first line of `cycle --brief`, and the loop
   row above the prompt.
2. **A read tool reaches a dependency by name.** Fourteen read tools take an optional
   `corpus`. It names a dependency the host has declared. The tools that write stay with the
   host.
3. **A server may hold several roots.** This is for the chat app, where one installed
   extension is the only door. With several roots a call has to say which one it means.
4. **Resolution follows the corpus.** A nested corpus is found from inside it, and a sibling
   path dependency is found from a linked worktree.

Nothing here adds a list of the corpora on a machine. A session can reach its own corpus,
what that corpus's `tonpa.toml` declares, and what a person named when they started the
server.

## Problem

Every number below was taken on 2026-12-17 with `yidam 0.30.0 (f1d7fe6e)`, a debug build of
this repository, against contract 0.51.0. The contract on `main` that day was 0.52.0, with
twenty tools.

### 1. A session does not say which corpus it holds

Four surfaces tell a session about its corpus. They disagree about what to say.

| Surface | Names the corpus | Gives the root | Gives the branch |
|---|---|---|---|
| MCP handshake, `capabilities.yidam.corpus` | `domain` | no | no (`commit` only) |
| `status --format json` | no | `root` | no |
| `cycle --brief`, which the session-start hook prints | no | no | yes |
| The loop row above the prompt | no | no | no |

The loop row reads `yidam loop · 0 blocking · 0 due · 0 in flight`. Two sessions on two
corpora show the same row.

The handshake's `domain` is the subject of the genesis commit. For a scratch corpus whose
genesis commit read `genesis: scratch copy`, the handshake reported `"domain": "scratch
copy"`. It is a name a person chose once, and it does not say where the corpus is.

The hook that prints `cycle --brief` exists because of a scan recorded in
`yidam/cli/src/cmd/hook.rs`: 25 of 29 sessions resumed after compaction, and none asked
where the loop stood. A session that does not ask where the loop stands does not ask which
corpus it is in either.

### 2. One server, one root, one name

`yidam serve` holds one root for its whole life. No tool takes an argument that names a
corpus. Two tools reach further, each in its own way: `retrieve` takes `corpora`, which
reads other corpora in a shared remote index, and `query` takes `across`, which reads every
installed dependency at once.

The plugin's `.mcp.json` and the bundle's manifest both name the server `yidam`. A second
server for a second corpus would have to take another name, and the plugin's twelve skills
name their tools under the first.

So a session on `cloud-inventory` that wants to read one node of `fleet-controls`, the rule
corpus it depends on, has no tool for it. The session falls back to reading files from the
dependency's directory, which skips every guarantee the tools exist to give.

### 3. The chat app has one directory picker

The `.mcpb` bundle declares one setting, `corpus`, of type `directory`. Its manifest says the
extension "serves one such repository". A person with three corpora reconfigures the
extension to change which one they are asking about. Nothing in the conversation shows that
the answer came from a different corpus than the last one.

The manifest format already allows more. MCPB 0.3 lets a `directory` setting take
`"multiple": true`, and expands it into one argument per directory, in place. It does not
repeat a flag before each one, so `--root A --root B` cannot be written in a manifest.

### 4. A corpus is found by its repository, and a worktree moves the repository

**A nested corpus.** With no flag, a command resolves the git toplevel. Run from inside
`examples/cloud-inventory`, which holds six nodes and one dependency:

| Command | Answer | Exit |
|---|---|---|
| `yidam status` | `**0 nodes** · 0 open · 0 sources`, with the outer repository's genesis date | 0 |
| `yidam tonpa status` | `No dependencies declared in .yidam/tonpa.toml` | 0 |
| `yidam status --root .` | `**6 nodes** · 1 open · 2 sources` | 0 |

The first two lines are also the true answer for a corpus that is empty. The doc comment on
`resolve_root` in `yidam/cli/src/paths.rs` makes this argument for a named root and stops
there on purpose: "A working directory is not an assertion". §4.1 argues that this one case
is different.

**A linked worktree.** The desktop app gives a session its own worktree, under
`.claude/worktrees/` in the main checkout. A path dependency is written relative to the
repository root, and a worktree's root is somewhere else. Two scratch copies of the example
pair were made sibling repositories, and the host was given a worktree at
`.claude/worktrees/w`:

| Command | Main checkout | Linked worktree |
|---|---|---|
| `tonpa status` | `[linked] fleet-controls → ../fleet-controls (path, unpinned)` | `[path missing] fleet-controls → ../fleet-controls`, exit 0 |
| `doctor`, the `corpora` row | `ok corpora 1 path` | `ok corpora 1 path` |
| `intersect check` | reads the binding | `` `fleet-controls` is not `.` and not a dependency this repository can read: declare it in .yidam/tonpa.toml `` |

The dependency is declared. The error tells the person to declare it. `doctor` reports the
row healthy in both places.

This is city-engine's whole dependency set. All six are sibling paths. A session the app
starts in a worktree of city-engine can read none of them.

## Proposal

### 1. One identity, reported everywhere

#### 1.1 The fields

| Field | Meaning |
|---|---|
| `name` | The `[package] name` in `tonpa.toml` when there is one, else the handshake's `domain` |
| `root` | The absolute path of the corpus this process resolved |
| `checkout` | The main checkout's path when `root` is a linked worktree, else absent |
| `branch` | The branch, or `detached` |
| `commit` | The short hash at `HEAD`, as the handshake gives it today |
| `corpus_id` | The identity derived from the genesis hash, absent where there is none |

The handshake's `corpus` object gains `name`, `root`, `checkout`, `branch` and `corpus_id`.
`domain` and `commit` stay. The `status` report gains `name`, `checkout`, `branch` and
`corpus_id` beside the `root` it has.

#### 1.2 Where a person sees it

- `cycle --brief` prints one line before the rest: the name, the branch, and the root. The
  session-start hook prints the brief, so every session opens with that line, and so does
  every session resumed after compaction.
- The loop row begins with the name: `cloud-inventory · 0 blocking · 0 due · 0 in flight`.
- The `starting-a-session` skill says the name and the branch before it says what is next.

#### 1.3 When the corpus is not the session's folder

`YIDAM_ROOT` sends a session to a corpus other than the folder it was opened in (#1520). The
brief and the loop row then say so: the name is followed by the root. A session whose folder
is the corpus shows the name alone.

### 2. A read tool reaches a dependency by name

#### 2.1 The argument

Fourteen tools gain an optional `corpus`: `retrieve`, `get_node`, `list_nodes`,
`open_questions`, `claims`, `covers`, `neighbors`, `query`, `paths`, `pack`, `estimate`,
`licensed_edges`, `search_sources` and `resolve_source`.

`corpus` is a name from the host's `tonpa.toml`. With it, the tool reads that dependency as
it is installed: the locked copy for a fetched one, the pinned commit for a pinned path, the
sibling's files for a live path. Without it, the tool reads the host, as today.

Every answer given under `corpus` carries the dependency's identity (§1.1) and how it is
held: `locked`, `pinned` or `unpinned`. An answer from a live path says `unpinned`, in the
word `intersect run` already uses for it.

A name that is not declared, or declared and not installed, is refused. The refusal lists
the names that are.

#### 2.2 Beside `across` and `corpora`

`query.across` reads every dependency and merges the rows. `retrieve.corpora` names corpora
in a shared index, which need not be dependencies. Both stay. `corpus` reads one corpus and
merges nothing, which is the case neither covers. `corpus` and `across` together are
refused.

#### 2.3 A new tool, `corpora`

`corpora` takes no argument. It returns the host's identity, then one row per declared
dependency: its name, how it is held, and its state as `tonpa status` gives it. It is how a
session learns what `corpus` may be set to.

#### 2.4 What stays with the host

`propose`, `doubt` and `cycle` take no `corpus`. A session writes to one corpus. This is
#918's line: a command that commits writes to the repository it stands in. A person who
wants to change a dependency opens a session in that dependency.

`check_subject` and `claim_tags` describe the vocabulary of the corpus being written, so
they stay with the host too. `check_citation` already takes a `package`.

There is no tool that lists the corpora on a machine, and no file that records them.
The RFC-0083 draft argued that a dependency already declares where its bytes are.
Which corpora can a session reach? Only the ones its host declares.

### 3. A server may hold several roots

`serve` accepts more than one root. The first is spelled as today, `--root <DIR>`. Further
ones follow as bare arguments, which is the only shape an MCPB manifest can expand a list
into (Problem §3).

The `.mcpb` setting becomes a list of directories. One directory behaves exactly as today.

With several roots:

- The handshake's `corpus` becomes a list of identities, in the order given.
- Every tool call needs `corpus`, set to one of their names. A call without it is refused
  with the list. There is no default, because a default is the wrong-corpus answer this RFC
  exists to remove.
- Two roots with one name are refused at startup, by name.
- The act tier is off. A server holding several roots is read-only, as the bundle already
  is.
- A root's own dependencies are reached as `<root>/<dependency>`.

The Claude Code plugin does not change here. Its server holds the session's corpus, and §2
gives it that corpus's dependencies.

### 4. Resolution follows the corpus

#### 4.1 A nested corpus is found from inside it

With no `--root` and no `YIDAM_ROOT`, a command that reads resolves the nearest `.yidam/` at
or above the working directory, and stops at the git toplevel. This is the rule a named root
already follows. Where the toplevel itself holds the nearest `.yidam/`, nothing changes,
which is every derived repository.

Where no `.yidam/` is found, nothing changes either: the command reports on the toplevel as
it does today. A working directory is still not an assertion.

A command that commits is not touched. `working_root` keeps answering the git toplevel.

#### 4.2 A path dependency is found from a linked worktree

When the corpus root is a linked worktree, and a declared path does not exist relative to
it, the path is tried relative to the main checkout. The main checkout is where the person
wrote that path, and where it was true.

A dependency found this way is reported as found this way: `tonpa status` prints `[linked]`
with `via the main checkout`, and an answer read from it under §2 says the same.

A path that resolves in neither place is `[path missing]`. `doctor`'s `corpora` row then
warns and names the path. `intersect check` says the dependency is declared and its path is
absent, in place of telling the person to declare it.

## What this does not touch

- **Commands that commit.** They ignore `--root`, `YIDAM_ROOT` and `corpus`, as #918 left
  them.
- **The lock and the bundle format.** A dependency is declared, locked and installed as it
  is today.
- **`intersect`, `gather` and `cohort`.** They already read more than one corpus, each by
  its own declaration. None gains an argument.
- **The VS Code extension.** It reads the first workspace folder. That is the same problem
  on another surface, and it is left for its own change.
- **Sessions.** yidam starts no session, opens no folder and arranges no window. The desktop
  app does those. This RFC only makes what yidam prints inside a session say where it is.

## Migration & compatibility

Every field and argument is an addition. A client that sends no `corpus` to a server with
one root gets today's answers.

§4.1 changes an answer in one case: a read command run inside a nested corpus with no flag.
Today it reports on the outer repository. In this repository that is a person standing in
`examples/` and getting `0 nodes` for a corpus that has six. A derived repository has no
nested corpus unless someone put one there, so it owes nothing on upgrade.

§4.2 changes `[path missing]` to `[linked]` in a linked worktree whose main checkout has the
sibling. A script that relied on the miss would see the dependency appear.

## Alternatives considered

**One MCP server per corpus, each under its own name.** This needs no contract change. It
puts twenty tool definitions in the context for each corpus. The plugin's skills name tools
under one server name, and a skill may only name contract words. The `.mcpb` bundle installs
once, so the chat app gets nothing from it.

**A list of corpora under the home directory.** `yidam corpora` would list them and a tool
would switch between them. The list would go stale when a directory moves.
[RFC-0023](0023-remote-vaults.md#rejected-mutable-refs) rejected mutable vault refs for a
related reason. They put a pointer outside git.
It also gives a session a corpus nobody declared a reason to read.

**Letting `corpus` reach the act tier.** A session could then propose into a dependency.
This reverses #918. It would also put a commit on a branch in a checkout the session is not
in, where no hook and no review is watching.

**A default root when a server holds several.** It keeps old calls working against a
multi-root server. The first root would then answer every call that forgot to say, and the
answer would look right.

**Walking up to `.yidam/` in every case, past the toplevel.** This finds a corpus from a
nested git repository inside it, such as a vendored checkout. It also makes a command run in
an unrelated repository report on whatever corpus happens to sit above it.

**Copying path dependencies into each worktree.** The app could be told to do this when it
makes a worktree. The copies would drift from the sibling the person is editing, and a live
path exists to avoid exactly that.

## Roadmap

Each phase stands alone and gets its own issue when this is accepted.

1. **Identity.** §1. The handshake and `status` fields, the brief's first line, the loop
   row, the skill.
2. **Resolution.** §4. The nested walk, the worktree fallback, the `doctor` warning and the
   `intersect` message.
3. **Reaching a dependency.** §2. The `corpus` argument and the `corpora` tool.
4. **Several roots.** §3. `serve` and the bundle manifest.

Phase 2 comes before phase 3 because §2 is of no use in a worktree that cannot find its
dependencies.

## Falsifier

- If a session given the identity line still acts on the wrong corpus as often as one
  without it, §1 is decoration. The measure is a scan of session transcripts of the kind
  #1444 ran, before and after.
- If a session with `corpus` available still reads a dependency's files directly more often
  than it calls a tool, §2 has not replaced the fallback it was written to replace.
- If no bundle user sets a second directory within two releases of phase 4, §3 was not
  wanted and the single picker should come back.
- If a derived repository is found that depends on a read command reporting on the outer
  repository from inside a nested corpus, §4.1 breaks it and needs a flag.

## Open questions

1. **Is `domain` a good enough name?** It is prose from the genesis commit, and
   `yidam/cli/src/model.rs` already says it cannot stand in for which corpus was speaking.
   Two corpora may carry the same one. Whether `name` should refuse to fall back, and
   ask for a `[package] name`, is not decided.
2. **Should a host read a dependency's dependencies?** §2 stops at what the host declares.
   city-engine's six dependencies depend on each other.
3. **Does `corpus` belong on resources and prompts?** The server also offers `yidam://`
   resources and one prompt per corpus skill. §2 covers tools only.
4. **What does the plugin do with a second folder?** A desktop session can hold more than
   one folder. If the second is a corpus the first does not depend on, §2 cannot reach it
   and §3 does not apply to the plugin. Whether the plugin's launcher should pass added
   folders as further roots is open.
5. **Should §4.2 apply to a pinned path?** A pinned path is read at a commit of the
   sibling's history. The fallback finds the sibling. Whether it should also check that the
   pin is still reachable there is not decided.
6. **Is the loop row the right place for the name?** The app already shows a session's
   folder and branch. The row may be repeating it. The case it does not cover is §1.3.
