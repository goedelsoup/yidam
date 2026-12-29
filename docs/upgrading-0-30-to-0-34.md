# Upgrade notes, 0.30 to 0.34

*The notes of the releases from `cli/v0.30` to `cli/v0.34`.*

[Upgrade notes](upgrading.md) holds the newest releases and lists every older page.

**A note's commands date from its release.** Read
[what to set first](upgrading.md) before you run one from this page.

## cli/v0.34.0

### Input from other people is held to a size

**yidam now limits a dependency bundle, a fetched document, a PDF and a request body (#2544).**
Each had no limit, so a small hostile input could fill memory or disk, or never finish.
The [threat model](threat-model.md#limits) lists every limit.

**What changes for you: a source larger than 1 GiB is refused until you raise the limit.**
Set `YIDAM_FETCH_MAX_BYTES` to the number of bytes to allow, where `catalog fetch` runs.
The pages of a paged source may hold a quarter of that together.

**A bundle that unpacks to more than 1 GiB is refused, with no setting to raise it.**
A request body past 1 MiB gets `413` from `serve --http`.
A PDF that takes more than 120 seconds to read is reported as not read.

`serve --bundle` now ignores a `config.toml` in the bundle. `yidam bundle` never wrote one.

### `yidam migrate scaffold` reads comments in `.vscode/mcp.json`

**`--entry vscode-mcp` accepts comments and trailing commas (#2574).** VS Code allows both. A file
that registers `yidam` now counts as in place. It was refused before, which stopped the migration.

A file that cannot be read is refused with the parse error. The file is never edited.

### `yidam migrate scaffold` can wire Codex's session hooks

**`--entry codex-hooks` writes `.codex/hooks.json` (#2561).** A Codex session is then handed the
brief, and you are told what each turn moved. See [the hooks](cli-reference.md#the-hooks-hand-a-session-the-loop).

Nothing changes unless you ask for it. To add it:

```bash
yidam migrate scaffold --entry codex-hooks
```

A `.codex/hooks.json` of your own is not edited; the command prints what to add. Trust the project
in Codex, then review the hooks in `/hooks`. Until you do, Codex skips them.

`AGENTS.md` now names both hook files. A re-vendor does not rewrite your copy of that paragraph.

### `yidam migrate scaffold` can register the MCP server for Codex

**`--entry codex-mcp` writes `.codex/config.toml` (#2560).** Codex then starts the server from your
`.yidam/bin/` pin. See [Codex](mcp-server.md#codex).

Nothing changes unless you ask for it. To add it:

```bash
yidam migrate scaffold --entry codex-mcp
```

A `.codex/config.toml` of your own is not edited; the command prints the table to add. Trust the
project in Codex before you expect the server.

If you copied the old snippet with `command = "yidam"`, it skips the pin. `yidam doctor` now warns
about it. The server's startup banner also names the binary it runs.

### The yidam plugin installs into ChatGPT and Codex

**`yidam/plugin/` is now a Codex plugin too (#2559).** It carries the same skills and MCP
server, from a marketplace at the repository root. See [the plugin's README][codex-plugin].

Nothing changes unless you install it. It runs `YIDAM_BIN` or `yidam` on `PATH`, never a
binary from the folder you open, and wires no hook.

[codex-plugin]: https://github.com/goedelsoup/yidam/blob/main/yidam/plugin/README.md#chatgpt-and-codex

### `yidam migrate scaffold` can wire Antigravity's session-start hook

**`--entry antigravity-hooks` writes `.agents/hooks.json` (#2554).** A new Antigravity
conversation is then handed the brief. See [the hooks](cli-reference.md#the-hooks-hand-a-session-the-loop).

Nothing changes unless you ask for it. To add it:

```bash
yidam migrate scaffold --entry antigravity-hooks
```

A `.agents/hooks.json` of your own is not edited; the command prints what to add. Antigravity runs
hooks only once you trust the folder. Pin a release that takes `--harness` in `.yidam/bin`. An
older binary there makes the hook answer `{}`, and the session gets no brief.

### The yidam plugin installs into Antigravity

**`yidam/plugin/` is now an Antigravity plugin too (#2553).** It carries the same skills and MCP
server, and hands a new conversation the brief. See [the plugin's README][antigravity-plugin].

Nothing changes unless you install it. It runs `YIDAM_BIN` or `yidam` on `PATH`. It never runs
a binary from the folder you open. A repository with its own Antigravity hook keeps it, and gets
one brief.

[antigravity-plugin]: https://github.com/goedelsoup/yidam/blob/main/yidam/plugin/README.md#antigravity

### `doctor` reports a migration that stopped partway

**`yidam doctor` has a `migration` check (#2550).** It fails on a record in `.yidam/migrations/`
that is marked `unfinished: true`, or that does not parse. The remedy says how to undo the run.

`yidam migrate` already refuses beside such a record. A CI job that runs `doctor` now fails there
too. Do nothing where every migration finished.

### `yidam hook` answers Antigravity as well as Claude Code

**`yidam hook` takes `--harness antigravity` (#2231).** `session-start` then prints the brief in
the JSON form Antigravity reads. `stop` prints `{}` there, and the next session's brief reports
what moved. See [the hooks](cli-reference.md#the-hooks-hand-a-session-the-loop).

Do nothing for Claude Code. The command in `.claude/settings.json` needs no flag, and its output is
the same. For Antigravity, `yidam migrate scaffold --entry antigravity-hooks` writes one.

A hook no longer reads a corpus above the git repository it was started for. A repository checked
out inside a corpus, and not one itself, now gets no brief.

### The server now owns the plugin launcher's checks

`yidam serve --mcp` refuses a directory that is not a corpus. Its refusal names `YIDAM_ROOT` when that variable chose the directory. The server also reads `YIDAM_SERVE_TOOLS` as `--tools`, so every MCP client can limit the served tools. The plugin's `serve.sh` finds the binary and still passes that variable as `--tools`. A client that starts the server in a non-corpus project now sees the refusal from the server. Disable the server for that project, or remove it from the client's configuration there.

### `yidam fit` says what was asked for and is not modeled

**`yidam fit` ends with a new section, read from the record `[serve] record` keeps (#2135, RFC-0095).**
It lists what callers asked for more than once and did not find.
Each row names its questions, by tool and digest.
A corpus that keeps no record is told that nothing is known.
[`fit`](cli-reference.md#measuring-the-corpus) describes the four lists.

**If your corpus sets `[serve] record`, each line now also says why an answer was empty.**
The new keys are `reason`, `class`, `relationship` and `words`.
A reader that rejects unknown keys must accept them.
`class` and `relationship` only ever hold names your corpus already has.
`words` stays null unless you set the key below.

**Your next `yidam record --fold` commits more than the last one did.**
`.yidam/consumption.json` gains those reasons, with keyed digests of the questions behind them.
It never holds a caller's words.

**Committed question digests are now keyed (#2552).**
A plain digest let anyone with the repository check a guessed question.
The first fold makes a secret at `.yidam/record/question.key`.
Keep that file: without it, a repeat question gets a new id and a new count.
Delete `calls.jsonl` if you need the space, and not the whole directory.
The same question served from two machines counts as two, unless you copy the secret.
Your next fold also keys the plain digests an older one committed.
Plain digests already in your git history stay there.
[The question secret](configuration.md#the-question-secret) has the details.

**Upgrade every machine that folds or runs `yidam record`.**
An older binary refuses `.yidam/consumption.json` once this release has counted a call into it.
Before that, an older binary that folds still commits plain digests.

**`[serve] record_words = true` keeps the words your corpus had no name for.**
It is off by default, because those words are your callers' own.
They stay in the gitignored `.yidam/record/calls.jsonl`.
[`record_words`](configuration.md#serve-record_words) says what is kept before you turn it on.
An older binary refuses a `config.toml` that holds this key.

### `propose` can draft a change to a class

**`yidam propose` now drafts `revise:` commits that add a declaration to a class (#2134, RFC-0096).**
It drafts a relationship to declare, a set to close with `values:`, or `edge_policy: characteristic`.
It does so only under a new key, [`[propose] revise_class_after`](configuration.md#propose-revise_class_after).

**What changes for you: nothing is drafted until you declare the key.**
`yidam fit` prints one new list, of sets a description holds and `values:` does not.
A consumer of `propose` JSON sees two new fields, `withheld` and `revise_class_after`.
Its `verb` can now be `revise`.
The MCP contract is 0.62.0.

**To decline a draft, name it under `declines:` in a decision record.**
`propose` does not draft it again, and lists it with that record.

**Declare the key only once every reader has this release.**
An older binary refuses a `config.toml` that holds a key it does not know.

The Claude Code plugin gains a skill, `revising-a-class`, that runs the whole dialogue.

**`propose` no longer drops a finding when two of its commits touch one file.**
Each commit was drafted from the file on disk, so the later one took the earlier one's record out.
Now each starts from what the commit before it left.
This affects any corpus where two checks gate on one node, with or without the new key.
**If you merged such a branch, run `yidam propose` again:** it drafts whatever is still failing and unrecorded.

### `migrate` moves a property or an edge to another class

**`yidam migrate move-property` and `yidam migrate move-edge` (#2133).** Each moves the
declaration. Each value or link then goes to the instance of the new class its owner is linked with.

```sh
yidam migrate --dry-run move-property scene lineage band --assign birmingham=napalm-death
```

An owner linked with none, or with several, is refused until `--assign` names one. `--keep` leaves
those values and the declaration where they were, and lists the values.

### `migrate` promotes a list to a class, and names a decision

**`yidam migrate promote` (#2133).** It turns each entry of a list property into a node. The
list then goes from every instance and from the class. Each new node links back to its owner.

```sh
yidam migrate --dry-run promote model parameters parameter --name-from symbol --cites source
```

An entry with nothing to be named by is refused, with its line.
[RFC-0093](rfcs/0093-a-restructuring-is-one-command.md) has the argument.

**Every class change now writes a decision record too.** This covers `class`, `property`,
`retype`, `value` and `edge` as well. Without `--decision`, a draft appears in
`.yidam/decisions/`. Its rationale is marked `[open]`, and it is yours to write.

- **If you have written the decision**, pass its id: `yidam migrate --decision <id> class …`.
- **If a script commits `.yidam/corpus/` and `.yidam/migrations/` by path**, add
  `.yidam/decisions/`.

### `migrate` removes a property or an edge

**`yidam migrate remove-property` and `yidam migrate remove-edge` (#2133).** Each deletes the
declaration, and every value or link under it.

```sh
yidam migrate --dry-run remove-property criterion decidable
```

The dry run prints what it would delete. The migration record keeps its
source text under `removed:`.

**No `migrate` record is written over.** A second run of one migration writes its own record and
decision, ending `-2`.

**`migrate` refuses to run after one that stopped partway.** The refusal names the record marked
`unfinished: true` and says how to undo it. A record in `.yidam/migrations/` that does not parse is
refused too: repair it, or restore it from git.

### `migrate` splits, merges and retires a class

**`yidam migrate split`, `yidam migrate merge` and `yidam migrate retire` (#2133).** An instance that
changes class moves to its new directory, keeps its age, and every link to it is respelled.

```sh
yidam migrate --dry-run split reach canyon lower-canyon
yidam migrate --dry-run merge canyon reach
yidam migrate --dry-run retire canyon
```

A merge or a retire keeps the source text of each deleted declaration in the migration record,
under `removed:`.

### `due` gains a tenth clock, for an ontology nobody has reviewed

**`yidam due` now reads an `ontology` clock, declared as `[due] ontology_after` (#2132, RFC-0094).**
It counts the corpus commits since the last recorded review of the ontology.
A decision record marked `reviews: ontology` is that review, whether or not a class changed.
Editing a class file does not discharge the clock.
[`ontology_after`](configuration.md#due-ontology_after) has the rules.

**What changes for you: one more row, and nothing is owed until you declare the key.**
The new row reads `undeclared`, and `due` counts one more clock with no interval.
A consumer that counted the clocks in `due` or `cycle` JSON now sees ten.
`yidam cluster admit` never admits a run on this clock, because no run reviews an ontology.

**Declare the key only once every reader has this release.**
An older binary refuses a `config.toml` that holds a key it does not know.

## cli/v0.33.0

### Three old environment variable names are no longer read

The cli/v0.32.0 release renamed three variables and read the old names with a warning.
The cli/v0.33.0 release stops reading them, and ignores them without a warning.
Set `YIDAM_CACHE_DIR` where you set `YIDAM_VAULT_CACHE`.
Set `YIDAM_ROOT` where you set `YIDAM_EDIT_ROOT` for the web editor.
An elector reads its seat's digest from `YIDAM_CONFIG_DIGEST`.
`YIDAM_CONFIG` is no longer set on an elector's process.
Change any elector that reads it.
A `pass_env` entry of `YIDAM_VAULT_CACHE` no longer hands on `YIDAM_CACHE_DIR`.
Declare `YIDAM_CACHE_DIR` instead.

### The hyphenated `index-*` and `catalog-*` commands are removed

`yidam index-build`, `index-push`, `index-verify` and `index-status` are gone.
So are `catalog-audit`, `catalog-fetch`, `catalog-extract` and `catalog-profile`.
They ran as hidden aliases for one release, and now clap refuses them as unknown commands.
Use `yidam index build`, `index push`, `index verify` and `index status`.
Use `yidam catalog audit`, `catalog fetch`, `catalog extract` and `catalog profile`.
Move any CI step, mise task or script that still spells the hyphenated name.
An `.github/workflows/index.yml` installed before `cli/v0.32.0` still runs `yidam index-build`.
A re-vendor does not rewrite that file.
Replace that line with `yidam index build`.
REGEN block names and the built-in cluster step names keep their hyphens.
The MCP contract is 0.61.0, because the `retrieve` notes now spell the new commands.

### `yidam lint` warns on an edge key outside the edge shape

An edge may carry `target`, `relationship`, `note`, `claim_tag` and `source`.
Any other key used to pass every check.
`yidam lint` now reports it as `edge-key-undeclared`, a warning that does not gate.
No tool ever read such a key.
Remove it, or move what it said into a node of its own.
`yidam graph-check` is unchanged.

### A relationship declared acyclic reaches the warehouse and TextQL exports

**`yidam export --format warehouse` writes the groups a class declares `acyclic:` into `contract.json` (#2381).**
A class table gains `acyclic`, one entry per group the class declares loop-free.
Each names the `relationship`, `direction` and `targets`, and the `groups` it names.
A table that declares none is written as before, and `format_version` stays 1.
No DDL changes.

**Removing `acyclic:` from a group is now refused as breaking.**
Pass `--allow-breaking` to write it to `ddl/<dialect>/breaking/<n>.sql` for review.
Adding it is not compared.

**`--format textql` adds a Loop-free column to Links where the class declares one.**
A recursive query over those link tables terminates.
A page whose class declares none is unchanged.

### `intersect collate --land` commits the table, and a collation is a cluster step

**`intersect collate <name> --land` commits `.yidam/runs/intersect/<name>/record.json` (#2355).**
The record names the template and every seat at its pin, and holds a row per cell.
The `[[derive.records]]` mapping a binding's record uses holds this one too.
One unpinned seat refuses the whole landing, and so does a withheld column or cell.
To land the other columns, take the seat out of the collation file and commit that.
`cluster workflow` adds each collation as a step, with one pod per seat before it.
`cluster step intersect/<name>` takes `--seat` and `--columns` for those pods.
See the Phase 6 amendment to [RFC-0086](rfcs/0086-a-role-is-read-against-many-subjects.md).
Nothing is owed on upgrade.

### `yidam intersect collate` reads one role against many corpora

**`intersect collate <name>` prints one table, a row per norm and a column per seat (#2353).**
A collation is a file under `.yidam/intersections/` with `[template]` and `[[seats]]`.
Each seat names a corpus and gives its own `classes`, `properties` and `relationships`.
Each column is what `intersect run` would say of that seat alone.
A norm a seat cannot be asked is `unaligned` there, and is never counted as zero.
A seat that cannot be read is withheld by name, and the run exits non-zero.
`intersect check` reads every collation beside the bindings.
`intersect run` refuses a collation, and `intersect collate` refuses a binding.
A degree predicate over an unbound relationship now leaves a norm `unaligned`, not `partial`.
See [RFC-0086](rfcs/0086-a-role-is-read-against-many-subjects.md).
Nothing is owed on upgrade.

### A gather may hop and count across peers

**A gather's query may now hop over a relationship, and count it with `#rel` or `#^rel`** (#2352).
A `[peers.<name>]` table may be written the way a binding's layer is.
A class may map to a list, and `properties` may be nested per pair of classes.
`relationships` binds a local relationship to the peer's, with `direction = "same"` or `"reversed"`.
See [`gather`](cli-reference.md#gather-cites-its-peers-and-merges-nothing).

**Every gather spec that ran before runs to the same report.** No file needs to change.

**A peer that does not bind a relationship the query names is `unaligned`.**
So is a peer where a class the query lands on has no `answer` or `key` bound.
A peer that cannot be asked every class combination is `unaligned` too, rather than asked a part.

**A cluster's ask record gains an `also` field for a peer asked several queries.**
It is written only for such a peer.
An asker from an older release drops it, and its record is refused rather than half-read.

### `doctor --remote` names the key exchange each S3 vault negotiates

`yidam doctor --remote` adds one check, `vault-kx`. It opens a TLS handshake to each `s3://` vault.
It reports the group negotiated: `X25519MLKEM768` is the hybrid, and `X25519` is a classical fallback.
It is always `ok`, so no exit code changes and `--strict` is unaffected.
Without `--remote` the check reads `skip`, and `doctor` still makes no network call.

### Outbound connections offer a post-quantum key exchange

**Every connection yidam opens now offers `X25519MLKEM768` first** (#2213).
It is a hybrid of ML-KEM-768 and X25519, as RFC 10024 defines it.
A recorded session then stays private even against a future quantum computer.
S3, STS and S3 Vectors already accept it.

**A server without it still connects.** It picks X25519, as before.
`api.github.com` is one such server, and the GitHub App path works unchanged.

**The first message of each connection grows by about 1.2 kB.**
A middlebox that mishandles a split `ClientHello` would show as a connection failure.
There is nothing to configure, and nothing to turn off.

## cli/v0.32.0

### Every MCP tool error begins with a code from the contract's `refusals` map

The contract has a new top-level `refusals` map, from each code to what it means.
Every tool error's text begins with one of its codes and a colon.

These refusals were free text and now carry a code:

- An unknown tool name begins `unknown-tool:`. It began `unknown tool:`.
- `neighbors` on a dependency's node begins `crosses-corpus:`.
- `licensed_edges` on a class it cannot find begins `unknown-class:`, and on one it cannot parse `class-unreadable:`.
- `search_sources` and `resolve_source` failures begin `source-failed:`.
- Under the OpenAI profile, `fetch` of an unknown notice begins `unknown-node:`.

A client matching on `unknown tool` must match `unknown-tool:`.
The MCP contract is 0.56.0.

### MCP `list_nodes` answers a page, with descriptions cut to their first paragraph

`list_nodes` returns at most 50 nodes unless `limit` says otherwise.
`offset` skips that many matching nodes, in corpus order.
The answer adds `returned`, `total` and `next_offset`, which is null on the last page.

Each description is now its first paragraph, folded to one line.
Pass `descriptions: "whole"` for the description as written, or read the node with `get_node`.

A client that read every node in one call must now page with `next_offset`.
A `limit` of at least `total` also returns every node.
The `yidam://corpus/<class>` resource is unchanged and still lists every node in full.
The MCP contract is 0.55.0.

### MCP refusals of an argument or a node id say how to recover

Every argument refusal now begins `invalid-argument:`, where it began `invalid argument:`.
A missing argument reads `invalid-argument: id is required`.
An undeclared argument also lists the arguments the tool takes.

`get_node` and `neighbors` refuse an unknown id with text beginning `unknown-node:`.
It began `node not found:`.
The refusal names every id one edit from the one written.
A bare name, such as `traversal`, is answered with the ids that carry it.
`paths` and `yidam query --paths` add the same hint to their `unknown-node` rejection.

A client matching on the old prefixes must match the new ones.
A string of digits is still refused where an integer is declared.
The MCP contract is 0.54.0.

### Every MCP tool lists `annotations`

`tools/list` now carries MCP's four behaviour hints on every tool.
A client reads `readOnlyHint` to decide whether a call needs a person's approval.
Before, no tool carried them, so a client treated every `retrieve` as a possible write.

`readOnlyHint` is false on `propose` and `doubt`, and true on the other 18 tools.
Neither write is destructive, and both are idempotent.
`openWorldHint` is true on `search_sources` and `resolve_source` only.
Under `--profile openai`, `search` and `fetch` carry the hints of `retrieve` and `get_node`.

The MCP contract is 0.53.0.

### The index and catalog commands are subcommand groups

**`yidam index` and `yidam catalog` are groups, like `vault` and `source` (#2446).**
Each command keeps its arguments, and only the hyphen becomes a space.

| Was | Is |
|---|---|
| `index-build` | `index build` |
| `index-push` | `index push` |
| `index-verify` | `index verify` |
| `index-status` | `index status` |
| `catalog-audit` | `catalog audit` |
| `catalog-fetch` | `catalog fetch` |
| `catalog-extract` | `catalog extract` |
| `catalog-profile` | `catalog profile` |

The hyphenated names still run for this release, and `--help-all` no longer lists them.
Each one says on stderr what it is called now, and its report on stdout is unchanged.
The next release removes them, so move CI steps, mise tasks and scripts now.

The REGEN blocks keep their names, so `yidam regen index-status` still refreshes that block.
The built-in cluster steps also keep theirs, `catalog-fetch` and `catalog-extract`.

**`catalog-reconcile` is removed.** It has written nothing since an entry stopped storing `used-by:`.
A guard that still runs it fails now, so delete that step.
Its report field, `reconciled`, is gone from the report schema.

### Report commands only read, and `yidam regen` is the one writer

**`yidam status` and the other REGEN generators no longer write their block when run (#2445).**
That covers `status`, `open-questions`, `corpus-index`, `catalog-audit` and `index-status`.
It covers the five `-index` and `-status` commands, `gates` and `routes`.
It covers `decisions-log`, `practice`, bare `kuten`, and `count` and `signal` with no argument.

Each one prints its report as before and leaves the file alone.
A block it finds stale is named on stderr, with the command that refreshes it.

`yidam regen` writes every block, and `yidam regen <name>` writes one generator's.
`--check`, `--commit` and `--fold` take the name too.
A script that ran `yidam status` to refresh the README should run `yidam regen status`.
`yidam regen --check` and `mise run regen` are unchanged.

### `yidam show` and `yidam claims` read one node from a shell

**Two commands answer what an agent read with `cat` (#2443).**
`yidam show <class>/<slug>` prints one node, as the MCP `get_node` tool answers it.
`--select` narrows it to the fields you name, such as `links`, `properties.<name>` or `body`.
`yidam claims` lists claims and their standing, as the MCP `claims` tool does.
It takes `--node`, `--standing`, `--class` and `--k`. See [the CLI reference](cli-reference.md).

A new repository's `AGENTS.md` now names both as the way to read a node.
`init` never rewrites an `AGENTS.md` that is already there.
To give your agents the same guidance, add this paragraph to yours:

```markdown
To read a node, use the command line rather than the file. `yidam show <class>/<slug>`
prints its label, description and links, and `--select` narrows it to the
fields you name, such as `properties.<name>` or `body`. `yidam claims --node
<class>/<slug>` lists what it asserts and at which standing. Open the YAML
to edit it.
```

### `serve --mcp --tools` serves a subset of the canonical tools

`serve --mcp --tools retrieve,get_node,open_questions` serves only the named tools.
A corpus can set the same list as `[serve] tools` in `.yidam/config.toml`, and the flag overrides it.
The plugin's launcher passes `YIDAM_SERVE_TOOLS` as `--tools`.
Every other canonical tool refuses with `not-in-profile`.

The handshake gains `capabilities.yidam.tools`, null when every tool is served.
Its `instructions` end with a sentence naming the tools, when there is a list.
The MCP contract is 0.57.0.

Nothing changes for a server started without the flag or the key.

### MCP `retrieve` and `yidam retrieve` answer each hit with a snippet

Each hit's `text` is now about 320 characters around the first query word it contains.
Every row carries `snippet`, true where its text was cut.
Pass `text: "passage"`, or `yidam retrieve --text passage`, for the whole passage as before.
A hit from another corpus sharing the index keeps its whole passage.

A client that quoted a hit's `text` as the node's content should read the node with `get_node` or `yidam show`.
The MCP contract is 0.58.0.

### The MCP `claims` tool names the decision records a claim rests on

Each `claims` item gains an always-present `decisions` array.
It holds the ids of the decision records the claim's node rests on.
It is `[]` when the node rests on none.
A claim that rests on a record alone has `sources: []` and a non-empty `decisions`.
`sources` still holds catalog entries only.
The MCP contract is 0.60.0.

### An anchored `yidam query --across` answers

`yidam query 'concept~"…"' --across`, and the MCP `query` tool with `across: true`, was refused `anchor-across`.
It now enters each corpus through that corpus's own nodes, and each corpus's walk starts from its own entries.
`--anchor-k` counts per corpus, so a spanning anchor can open on more entries than `k`.

The `anchor` report carries `k_per: "corpus"`, on every anchor.
Each entry carries `origin`: null for this repository, the package name for a dependency.
A dependency's entry is qualified `pkg::class/name.yml`.
Without an index, every corpus is entered by keyword, and `degraded` says so once.

`anchor-across` remains for an index that holds no rows for a dependency the anchor could enter.
That is a remote index (`[index.remote]`), or a local index built before the dependency was installed or with `merge_imported_index` off.
For the local case, run `yidam embed && yidam index build`.

A client that read `anchor.entries` as one corpus's entries should read each entry's `origin`.
The MCP contract is 0.59.0.

### `[[precedence]]` marks a quantity as it marks a verdict

A binding's `[[precedence]]` now reaches quantities too ([RFC-0087](rfcs/0087-a-formula-reads-its-parameters-from-its-norm.md)).
Where both sides measure one node, the `over` side's quantity rows there gain `preempted_by`.
Matching is by node, not by quantity name. A verdict marks no quantity, and a quantity no verdict.

No row is removed and no value changes.
A binding with precedence between two measured layers gains the field in its report and its landed record.
A consumer that compares reports byte for byte sees it, and a landed record lands once more.

### A `measures` script reads the parameters its norm holds

A role may declare `[norms.parameters.<name>]` with `type = "number"`.
A norm's property of that name is then passed to its `measures` script.
The script reads it on each selected node's signal row, beside `selected`.

`intersect run` and `intersect check` reports gain `parameters` on a norm's row.
A landed record carries the field with the row.

An older CLI refuses a role that declares parameters, because `role.toml` admits no unknown key.
A rule corpus that adds one asks its hosts to upgrade the CLI.

### `yidam intersect diff` reads links and values through the role

**Each layer of `intersect diff` now lists the links and values a change touched (#2341).**
`links.lost` and `links.gained` name a link in the role's relationship and direction.
A lost link says `endpoint-left`, `link-removed` or `relationship-unbound`.
A gained link says `endpoint-entered`, `link-added` or `relationship-bound`.
`values` lists a carried node whose bound property changed, with its term in the role's name.
A link whose only change is a renamed end is not listed.
Only what the binding binds is read: an unbound relationship or property never appears.
Both fields are new on a layer, so a consumer that reads only `nodes` is unaffected.
Nothing is owed on upgrade. See [RFC-0085](rfcs/0085-a-change-is-read-at-two-revisions.md).

### `yidam intersect diff` reports what each norm said at both commits

**`intersect diff` now evaluates each commit as `intersect run` does, and joins the two (#2340).**
Each norm lists the nodes it applies to at one commit only, as `entered` and `left`.
It lists each verdict and each quantity that differs, with `was` on a node that moved.
A side with no value says why: `absent`, `not-selected`, `not-evaluated` or `no-value`.
The gaps are listed as `opened` and `closed`, and the carried ones are counted.
A norm that fails at either commit is listed under `failures` with that commit, and has no rows.
The command exits non-zero on a load error or a failure at either commit.
A transition to `violated` leaves the exit status at zero.
Nothing is owed on upgrade.

### `yidam intersect diff` reads a binding at two commits

**`intersect diff <name> <base>..<head>` says which bound nodes a change touched (#2339).**
It reads both commits from their trees and checks neither out.
It lists each seat, and whether it moved between the two commits.
Each layer lists its bound nodes as `entered`, `left`, `moved` and `carried`.
A node renamed with `yidam rename` is one node, through its `moved-from:` line.
A `moved-from:` that pairs nothing is listed under `unresolved_moves`, with the reason.
It refuses a live path seat, and a dependency seat whose pin moved between the commits.
See [RFC-0085](rfcs/0085-a-change-is-read-at-two-revisions.md).
Nothing is owed on upgrade.

### RDF export renders locators when `public_base` is declared

`export --format rdf` now names each node `<public_base>/node/<class>/<name>` when `.yidam/config.toml` declares a top-level `public_base`.
Without one, subjects stay `urn:yidam:` names, byte for byte as before.

A corpus that declares `public_base` gets new subjects on its next export.
Triples already loaded into a store under the old `urn:yidam:` names no longer match.
Reload the store, or add `owl:sameAs` links, if anything points at them.

A dependency's node keeps its `urn:yidam:` name, because the lock records no base for it.
The corpus's own dataset subject also stays a `urn:yidam:` name.
A `public_base` that is not an absolute `http` or `https` URL now refuses the export.
See [Configuration](configuration.md#public_base).

### The hooks ask the template's origin at most once a day

`yidam hook` no longer runs `git ls-remote` on every turn that changed something.
It keeps the origin's release listing in `.yidam/loop/template.releases`, which git ignores.
It asks again once that listing is a day old, and gives the read two seconds.
A stalled network cost a stop up to ten seconds of its 30 s timeout before.

A read that fails keeps the last listing, so the `template` row does not flip each turn.
`yidam due` and `yidam cycle` still read the origin live. Nothing is owed.

### Three environment variables are renamed

| Old name | New name | Where |
|---|---|---|
| `YIDAM_VAULT_CACHE` | `YIDAM_CACHE_DIR` | the CLI's vault cache |
| `YIDAM_CONFIG` | `YIDAM_CONFIG_DIGEST` | what an elector is handed |
| `YIDAM_EDIT_ROOT` | `YIDAM_ROOT` | the web editor's server |

Each old name still works until cli/v0.33.0.
Reading `YIDAM_VAULT_CACHE` or `YIDAM_EDIT_ROOT` prints a warning on stderr that names the new one.
The new name wins when both are set.
An elector gets `YIDAM_CONFIG` beside `YIDAM_CONFIG_DIGEST`, with the same value.
An elector script should read `YIDAM_CONFIG_DIGEST` before cli/v0.33.0.

`YIDAM_CACHE_DIR` keeps the old value's meaning: the directory that holds `sha256/`.
The old name sat among a vault's own credential names, `YIDAM_VAULT_<NAME>_*`.
`yidam-edit` now also defaults `--root` to `YIDAM_ROOT`, as every CLI command does.

`YIDAM_VERSION` in `install.sh` now takes `1.2.3` or `v1.2.3` as well as `cli/v1.2.3`.

Test and CI names changed with no fallback.
`YIDAM_S3_TEST` is `YIDAM_TEST_S3`, and `YIDAM_S3VECTORS_*` is `YIDAM_TEST_S3VECTORS_*`.
`YIDAM_STS_EMULATOR_TEST` is `YIDAM_TEST_STS_EMULATOR`.
`cluster/e2e/run.sh` reads `YIDAM_E2E_CNI`, `YIDAM_E2E_RUN_SECS` and `YIDAM_E2E_STALL_SECS`.
These test switches and `YIDAM_REQUIRE_CONTRACT` now take `1`, `true`, `0` or `false`.
A value of `0` turns them off.
See [Environment variables](configuration.md#environment-variables).

### Every committed receipt re-records once

**Receipts are now `format_version: 3`** (#991).
The input state is hashed over JSON, and before it was hashed over YAML.
The YAML library under yidam changes in this release, and its writer gives other bytes.
So no input state recorded by an older yidam can be computed again.

**What changes for you: each step runs once more.**
`run --dry-run` and `doctor` show each format-2 receipt as stale.
They say it was recorded under format 2, and they do not say that its inputs moved.
The next `run` runs the step again and commits a format-3 receipt.
It commits even where the outputs have the same bytes.
After that, the step is fresh until something it reads changes.

**Every elector seat registers its `Config` again.**
The dispatch `Config` digest is now hashed over JSON in the same way.
`dispatch` refuses a seat whose registered `Config` is an older digest.
Write the digest from that refusal into the registry row, and commit it.

An older CLI reads a format-3 receipt as stale and runs the step again.

### yidam reads and writes YAML with a new parser

**The YAML library under yidam is now `serde-saphyr`** (#991).
It is safe Rust, and it replaces `serde_yaml_ng` and the archived C scanner under it.
Its options were measured over 17,935 tracked documents in 20 repositories.
Every document read to the same tree as before.

**What changes for you: files yidam writes may quote differently.**
A string is quoted with `"` where it used to be quoted with `'`.
A string that a YAML 1.1 reader takes for something else is now quoted too.
That covers `yes`, `no`, `on`, `y`, a date such as `2024-01-02`, and `<<`.
Each file reads back as the same values, so a rewritten file is a change of bytes only.
`.yidam/computed/` and similar files change once, the next time they are written.

**A few rare documents read differently:**

- A custom tag such as `!thing` is dropped, and the value under it is read as usual.
- An integer past 64 bits is read as a float. The old parser refused some of these.
- A float past the range of `f64`, such as `1e400`, is infinity. It used to be text.
- A quoted number such as `"7"` reads into a field that wants a number.
  As a property value it is still text, which `property-type` checks.
- A tab that indents a whole document is accepted.
- Nesting deeper than 64 levels is refused. The old parser allowed 128.

No tracked document in those 20 repositories uses any of these.

**Error messages are worded differently.**
A position is written `line 2, column 8` where it was `line 2 column 8`.
A script that matches yidam's YAML errors by their text needs a look.

## cli/v0.31.0

### `yidam diff` reports an edge whose `claim_tag` changed

An edge whose `claim_tag` changed, with its target and relationship held, is now a `modified` row.
Each `edges[]` row carries `claims_changed`, zero for an added or removed edge.
Such a change was invisible before, because the node's count masks the `links:` block.

### An unattended round run can be given a budget

Set `YIDAM_BUDGET_ROUNDS`, `YIDAM_BUDGET_MINUTES`, or both before starting an agent on the loop.
The session brief says what the run may spend.
Each `yidam cycle --record` then closes with the rounds and minutes used against it.
Nothing is enforced, and nothing changes for a run that sets neither.
See [the hooks](cli-reference.md#the-hooks-hand-a-session-the-loop).

### `vault pull`, `status`, `materialize`, `push` and `verify` take a selection

**Each catalog form of these five commands now takes targets and filters (#2399).**
A target is a sha256, or a catalog entry named by its slug or path.
`--media-type` keeps one type, or `type/*` for every subtype.
`--readings` keeps only readings, and `--no-readings` keeps only the bytes the records name.
[Selecting artifacts](cli-reference.md#selecting-artifacts) describes them.

**What changes for you: `vault materialize --entry` refuses a name that matches nothing.**
Before, it placed nothing and exited 0.
Now it exits nonzero and names the target, as every other selection does.
A script that relied on the silent case must check the entry exists first.

`push --artifact` and `materialize --entry` stay, each read as one more target.
A selection beside `--index`, `--embeddings` or `--bundle` is refused.
`vault verify` given digests alone still needs no repository.

### Relationships that name one acyclic group are walked as one order

**An edge may write `acyclic: <group>` in place of `acyclic: true` (#2382).**
Every relationship naming one group is walked by `edge-cycle` as one graph.
A loop through two of them is one finding, and it names both.
A group name is kebab-case, such as `prerequisite`.
The words `yes`, `no`, `on`, `off`, `y` and `n` name no group.
Any other string reads as absent, as before.

`true` is a group of one, so every existing finding stands.
Two relationships that each say `true` are still walked apart.
Never put a relationship and its inverse in one group.
They loop by construction.

`yidam graph --format json` and `licensed_edges` carry the group's name as `acyclic`.
They still carry `true` where the edge says `true`.
A client that read `acyclic` as a boolean may now meet a string.
The MCP contract is 0.52.0.
The SDKs gain `acyclic_group`: yidam-core 0.23.0, and the TypeScript and Python SDKs 0.19.0.
The parity suite is 0.32.0.

### `yidam diff` counts a retag as one changed claim

`claims_changed` now counts the claims `status` and `claims` read, paired by their text.
A retag counts one, where it counted two.
A scoped tag gained or changed now counts.
A link's `claim_tag`, a named tag and a fenced tag no longer count.
A reworded claim still counts two: one gone and one come.

### The SDKs mask finding records

**A REGEN block in a finding record is not a block to the SDKs (#2378).**
Each SDK has `mask_findings`, which blanks a document's top-level `yidam:` block and keeps every index.
Each has `update_node_regen`, which writes a node file's REGEN blocks as the CLI does.

`scan_markers`, `parse_markers` and `update_regen` are unchanged and read every character they are given.
A caller that passes them a node file's text should mask it first, or write with `update_node_regen`.
Before this, `update_regen` wrote a value into a record's `detail`, and the record no longer matched its id.

The CLI's regen behaviour is unchanged: it now calls the same functions in yidam-core.
The Rust SDK is yidam-core 0.22.0, and the TypeScript and Python SDKs are 0.18.0.
The parity suite is 0.31.0.

### `doubt` refuses the same words, for a reason that is true again

**The MCP contract's note for `doubt` is reworded, and the contract moves from 0.50.0 to 0.50.1 (#2371).**
The tool refuses words that hold an evidence tag, a markdown link or a bare URL.
The note said the gate would count such words as the node's own.
Since #2360 the gate skips the `yidam:` key, so it counts none of them.
The refusal stays because a reviewer and every later reader still see the words.
The note now says so, and says the count is taken over the node's whole text.

**What changes for you: nothing, unless you wrote your own server.**
The tool's arguments, answers and refusals are unchanged.
A server that measures with scanners that skip the `yidam:` key refuses nothing.
It must count the whole text, as the two refusal cases under `cases/doubt/` require.

### A dependency's index rows can be reported stale

**`index-status`, `status`, `doctor` and `retrieve` now say when a dependency's rows are stale (#2349).**
They used to measure this corpus's files alone, so `tonpa update` left the index reported current.

**`index-status --format json` carries `stale_dependencies`.**
Each entry names a dependency and a reason: `behind`, `not_indexed`, `uninstalled` or `unrecorded`.
`stale_nodes` keeps its meaning.

**What changes for you: run `yidam embed && yidam index-build` on a corpus with dependencies.**
An index built before this release cannot say which pin its dependency rows came from.
Until you rebuild, each installed dependency is reported `unrecorded` or `not_indexed`.

### Vector retrieval spans installed dependencies

**`embed` and `index-build` now index each installed dependency's nodes (#2333).**
Their rows go to `.yidam/index/tonpa.arrow`, beside `corpus.arrow`.
An indexed `retrieve` ranks them with this corpus's rows.
It used to rank this corpus alone, so the keyword fallback was the wider search.

**Every `retrieve` result now carries `origin`.**
It is the package name for a dependency's node and `null` for a local one.
A vector result used to carry no `origin` key. The MCP contract is 0.49.0.

**`[index] merge_imported_index` in `tonpa.toml` now does what it says.**
It defaults to `true`. Set it to `false` to keep the index to this corpus.

**`bundle`, `index-push` and `export --format sqlite` still publish this corpus alone.**
None of them reads `tonpa.arrow`. `vault push --index` stores the directory whole.

**What changes for you: run `yidam embed && yidam index-build` on a corpus with dependencies.**
The index grows by the dependencies' nodes, and the build takes longer.
Until you rebuild, `retrieve` answers as it did before.
See [Sharing a derivation](sharing-derivations.md#what-changes-once-a-dependency-is-installed).

### `tonpa add org/repo` declares the latest release's tag

**`add org/repo` writes the release's `tag` and locks `releases/download/<tag>/bundle.yiz` (#2327).**
It used to lock `releases/latest`, which serves new bytes after every release. A fresh clone
then failed `install` with a hash mismatch.

**`update` now moves an `org/repo` dependency to the latest release, even one declared at a tag.**
It rewrites `tag` and the lock together. To hold a dependency, leave it out of `update`.

**What changes for you: run `yidam tonpa status`.** A dependency marked `[moving]` was locked at
`releases/latest`. Run `yidam tonpa update <name>` to pin its tag, then commit both files.

### `lint`, `propose` and `cycle` refuse a `config.toml` that does not load

**A `config.toml` that does not parse now stops `lint`, `propose`, `cycle` and `vault-status` (#2318).**
They used to run on the default settings and say nothing.

**What changes for you: a gate that passed beside a typo now fails on it.**
Run `yidam doctor --only config` and fix each key it names.

### A server that serves `act` also serves `doubt`

**The `act` tier has a third tool, `doubt`, since MCP contract 0.50.0 (#2304).**
An agent reading a node calls it with the node and its own words. The server writes one
`open:` commit on a `propose/doubt/<head>` branch. The commit records those words under the
node's `yidam:` key. Nothing merges, and the checkout does not move.
[The MCP server](mcp-server.md) says what the tool may write.

**What changes for you: a corpus with `[serve] act` set gains this tool with no edit.**
Before, the tier wrote only what the corpus's own lint findings say. Now it also writes a
caller's words, bounded to one line of 500 characters. Review a `propose/doubt/` branch as you
review any proposal. Delete the branch to reject it.

Once merged, the question stays on the node until a person removes it. `yidam propose` never
drafts a `close:` for one. Where `[cluster] max_open_proposals` is set, a doubt branch counts
against it.

### An edge may declare it never loops

**An edge may carry `acyclic: true`, and `edge-cycle` reports a loop over it (#2302).**
It covers the relationship in that direction, whatever the target.
The key is optional, so nothing is owed by an existing corpus.

`edge-cycle` is an error and gates.
It reports each set of nodes that reach one another by that relationship once.
A node linking to itself is a set of one.
Remove a link from the loop, or drop the key from a relationship that loops by design.

`yidam graph --format json` and `licensed_edges` carry `acyclic: true` where declared.
The MCP contract is 0.51.0.
The SDKs read the key: yidam-core 0.21.0, and the TypeScript and Python SDKs 0.17.0.
The parity suite is 0.30.0.

### A `[verified]` claim may rest on a decision record

**`verified-unsourced` no longer reports a node that reaches a decision record this corpus holds (#2300).**
A record is a file under `.yidam/decisions/`.
The rule is [RFC-0091](rfcs/0091-a-verified-claim-rests-on-a-decision-record.md).

A node reaches a record in one of four ways.
A `links:` target or a markdown link in its prose points at the record's file.
An edge's `source:` or an evidenced entry's `source:` names the record's `id:` or file stem.
A bare mention of the record does not count, and neither does a `source:` written as a path.

**What changes for you: findings can only disappear.**
The check is a warning and still is.
A node that links nothing is reported as before.

A record is not counted as a citation of any catalog entry.
`catalog-uncited`, `catalog audit` and the MCP `claims` tool's `sources` are unchanged.
The MCP contract does not move.

### `due` gains a ninth clock, for a date a node carries

**`yidam due` now reads a `dates` clock, declared under `[[due.dates]]` (#2297, RFC-0090).**
A table names a class, a `date` property on it and `within`, a count of days.
A node is owed when its date is on or before today plus `within`.
A date already past stays owed until a commit moves it, removes it or ends the instance.
[`[[due.dates]]`](configuration.md#duedates) has the keys and the rules.

**What changes for you: one more row, and nothing is owed until you declare a table.**
The new row reads `undeclared`, and `due` counts one more clock with no interval.
A consumer that counted the clocks in `due` or `cycle` JSON now sees nine.
`yidam cluster admit` never admits a run on this clock, because no run moves a date.

**Declare the table only once every reader has this release.**
An older binary refuses a `config.toml` that holds a key it does not know.

### `cluster workflow` lands each intersection's record

**A regenerated workflow has one more step per binding in `.yidam/intersections/` (#2286).**
The step is `intersect/<name>`, after the last capability. It builds what `intersect run
<name> --land` builds. The lander commits it to the branch as `compute:`.

**What changes for you: nothing, until you regenerate the workflow.** Then a binding whose
dependencies are locked bundles lands its record on every run. Add the mapping `--land`
prints, so `derive check` holds it. A binding over a path dependency is not a step. The header
names it, and you keep landing it from a checkout.

### `yidam init` writes an `AGENTS.md`

`yidam init` now writes an `AGENTS.md` when the project has none.
It names the gate, the commit vocabulary and where the prelude is published.
A project with its own `AGENTS.md` keeps it, and `init` prints the section to add.
In a repository with no vendored prelude, `doctor`'s `contract` remedy links the published class contract.
Its `routes` row skips there rather than naming a task the repository lacks.

### `config.toml` and `tonpa.toml` refuse a key they do not know

**Every table in both files now refuses an unknown key (#2246).**
A misspelled key used to read as absent, so the feature it meant to set stayed off.

**What changes for you: an unknown key now stops every command that reads the file.**
Before upgrading, run `yidam doctor --only config` on the release before this one.
Fix or remove each key it names.
See [Troubleshooting](troubleshooting.md#config-names-a-key-nothing-reads).

## cli/v0.30.0

### `intersect run` checks a dependency subject against its lock

**`yidam intersect run` now holds a dependency subject to `tonpa.lock`, as it holds a layer (#2285).**
Before this release, it read the installed subject copy as it stood.
The report still named the locked pin.

**What changes for you: a run over an edited or uninstalled subject now refuses.**
The message names the subject.
Run `yidam tonpa install` to restore the copy the lock pins.
A live path subject is still read in place and reported `unpinned`.

### The SDKs read the step contract

**`yidam-core` 0.20.0 and the Python and TypeScript SDKs 0.16.0 add a `step` module (#2266).**
`read_step_contract` reads the names `yidam run` hands a step, through a lookup you pass.
It refuses a missing name in the calculator kit's words.

**What changes for you: nothing, unless you launch or inspect steps from your own code.**
A calculator still reads the contract through the prelude kit, which it lists in `reads`.
The Python kit now treats only Unicode `White_Space` as blank, as the Rust kit does.

### The calculator kit reads the whole step contract

**`yidam_kit` gains `in_dir`, `out_dir`, `computed_dir`, `step` and `input_commit`, in Python and Rust (#2250).**
A calculator no longer builds `$YIDAM_OUT/.yidam/computed` by hand.
`computed_dir()` returns that directory, made if it is not there.

**What changes for you: `table()` now refuses a missing `$YIDAM_IN`.**
Before this release it read the table from the working directory instead.
Under `yidam run` the variable is always set, so a step sees no change.
Outside a run, set `$YIDAM_IN`, or pass `root` to the Python `table()`.

### A calculator is handed only the environment it declares

**A step or elector now starts from a cleared environment plus a short base list (#2245).**
Before this release, a calculator saw every variable in the caller's shell except credentials.
What it computed could depend on who ran `yidam run`.

**What changes for you: nothing, unless a calculator or elector read a variable of its own.**
`yidam run`, `cluster` and `dispatch` now hand on only `PATH`, `HOME`, `TMPDIR`, `LANG`, `LC_*`, `TZ` and `TERM`.
The step contract variables are set as before.
A tool found through mise shims may need `MISE_*` variables, which are no longer passed.
The repair is to name each variable the step needs in its declaration.
Add `pass_env = ["AWS_PROFILE"]` to the capability in `.yidam/capabilities.toml`.
An elector declares `pass_env` in `.yidam/sangha/dispatch/<name>.toml`, and it changes the seat's `Config` hash.
A credential named in `pass_env` is handed on, because the committed declaration is your consent.
An older `yidam` refuses a manifest that declares `pass_env`, so upgrade every runner first.

### `doctor` names a config key nothing reads, and where each setting came from

**Two new `doctor` checks, `config` and `env` (#2243).**
Several `.yidam/config.toml` and `.yidam/tonpa.toml` tables still accept keys they do not know.
A misspelled key there was read as absent, without a word.

`config` now lists each such key with its file and line, and the nearest real key.
A file that does not parse fails, naming the line.
`env` lists the root, the caches, the fetch limits and each vault's credentials, with where each came from.

**What changes for you: `doctor --strict` fails on an unknown key.**
Run `yidam doctor --only config` and fix or remove each key it names.
A later release refuses unknown keys outright, so a key left in place will then stop every command.
See [Troubleshooting](troubleshooting.md#config-names-a-key-nothing-reads).

### A blank environment variable is unset, for every variable yidam reads

**Every variable is now read through one registry, by one rule (#2240).**
A value that is empty, or only whitespace, reads as unset.
A value is used with its surrounding whitespace removed.
`YIDAM_SERVE_TOKEN` is the one exception: an empty token still refuses to start.

**What changes for you: three variables that were read differently.**
`YIDAM_ROOT` and `FASTEMBED_CACHE_DIR` set to whitespace alone were taken as a path; both now read as unset.
`HF_HOME` set to the empty string was reported by `model` as the cache; the configured cache is reported instead.
A `YIDAM_CONTACT`, region or STS endpoint that is not UTF-8 is an error naming the variable.
It was silently ignored before.

### A calculator no longer inherits your credentials

**A step's process no longer sees the caller's credential variables (#2237).**
Before this release, every calculator and elector inherited the whole shell environment.
That handed vendored code your cloud keys and every pack token.

**What changes for you: nothing, unless a calculator read one of these variables.**
`yidam run`, `cluster` and `dispatch` now remove every `AWS_*`, `YIDAM_VAULT_*` and `YIDAM_INDEX_*` variable.
They also remove `YIDAM_SERVE_TOKEN` and each installed pack's `auth` variable.
A calculator that fetched data with them now fails or sees nothing.
The repair is to commit that data and list it in the step's `reads`.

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

### `gather` and `dispatch` are held to `max_open_proposals`

**`yidam gather` and `yidam dispatch` now read `[cluster] max_open_proposals` (#2225).**
Their `propose/*` branches always counted against the cap, but neither command checked it.
A gather could push the count over the cap, and the next `propose` was refused.

**What changes for you: nothing, unless your corpus sets the cap.**
At the cap, neither command opens a new branch. Re-landing onto a branch that stands is allowed.
`dispatch` refuses the seat before its elector runs. See [configuration.md](configuration.md).

### The `act` tier asks for a git committer, not an author

**`serve --mcp` now reads the committer when it decides whether to declare `act` (#2202).**
Before this release it read the author, which no `act` tool uses.
Each tool names itself as the author, and git supplies the committer.

**What changes for you: nothing, where `user.name` and `user.email` are set.**
Both identities resolve from those two keys.

It changes where the identity comes from the environment alone, as in CI or a container.
A server given only `GIT_AUTHOR_NAME` and `GIT_AUTHOR_EMAIL` no longer declares `act`.
It declared the tier before, and every `propose` call then failed inside git.
Set `GIT_COMMITTER_NAME` and `GIT_COMMITTER_EMAIL` as well.

A server given only the committer pair now declares `act`, and was refused before.

### `intersect run` can land its rows as a record

**`yidam intersect run <name> --land` commits the report's rows to `.yidam/runs/intersect/<name>/record.json` (#2124, RFC-0079).**
A plain run still writes nothing.

Each landed row names the binding, the rule files and the pins it rests on.
Landing is refused while a seat is a live path dependency, or while it differs from `HEAD`.

`[[derive.records]]` gains a `package` key, a relative pointer from a record to those packages.
`yidam derive check` then reports `derive-record-stale` once a pin, a named file or the subject has moved.

**What changes for you: nothing, until you land a record.**
An older CLI does not know `package`, and refuses a config that sets it.
Pin your CLI at this release before you commit that mapping.

### A rule corpus can be a pinned or bundled layer

**`yidam intersect` now reads a rule layer from a pinned path dependency or a fetched bundle (#2123, RFC-0079).**
Before this release, only a live path dependency could be a layer.

A pinned path now carries the sibling's `.yidam/roles/` into `.yidam/tonpa/<name>/roles/`.
`tonpa.lock` hashes each role in a `[package.roles]` table.
`tonpa verify` names a role whose installed files moved.
A bundle now carries `roles/`, and an older CLI skips that entry.

**What changes for you: pin your CLI at this release if you pin a rule corpus.**
An older CLI rewrites `tonpa.lock` without the role hashes.
`intersect run` then refuses the layer until `yidam tonpa install` locks them again.
A bundle built before this release has no `roles/`, so rebuild it to use it as a layer.

### A role that names `measures` now needs its script

**`yidam intersect` now evaluates a norm's `measures` script (#2120).**
Before this release, the property was read and ignored, so a missing script went unnoticed.

**What changes for you: nothing, unless a norm in one of your roles names `measures`.**
The value must be a bare file name ending `.glu`, and the file must sit beside `role.toml`.
`intersect run` and `intersect check` refuse the role otherwise, and name the norm.

A binary built without `calculators-gluon` reports the measure as `declined` and does not fail.
A binary built with it writes the norm's `quantities`, and fails a script that breaks the law.

### A Rego rule that runs past five seconds now fails

**The policy engine's five-second evaluation limit is now enforced (#2119).**
Before this release, the build read no clock, so the limit stopped nothing.
A rule that looped or ran long was waited on until it finished.

**What changes for you: nothing, unless one of your rules takes longer than five seconds.**
That rule now fails with a time-limit error in `lint`, `policy test` and every other reader.
The repair is to make the rule cheaper, usually by narrowing a comprehension over `input`.

### `serve --http` accepts an identity provider's access tokens

**`serve --mcp --http --oauth <file>` verifies OAuth access tokens and names each caller (#427).**
yidam is the resource server only. It never issues a token.
The file names the issuer, its key set, and this server's URL as the token's audience.
The server publishes `/.well-known/oauth-protected-resource`, and a `401` points at it.
`[serve.oauth.authors]` in `.yidam/config.toml` maps a token's `sub` to a committer.

**What changes for you: nothing, unless you pass `--oauth`.**
A static token still works as before, but not beside `--oauth`; the pair refuses to start.
`[serve] act` stays refused off loopback; its refusal now says what is still missing.

### `serve --mcp --profile openai` serves `search` and `fetch`

**`--profile openai` serves two tools for ChatGPT deep research (#426).**
`search` renders `retrieve`, and `fetch` renders `get_node`.
Every canonical tool refuses under it, with `not-in-profile`.
It needs a base for each `url`: `--public-base <url>`, or a top-level `public_base` in `.yidam/config.toml`.
See [the profile](mcp-server.md#as-two-tools-for-chatgpt-deep-research).

**What changes for you: nothing, unless you pass `--profile`.**
The MCP contract is 0.47.0. The handshake gains `profile`, null on a canonical server.
A corpus with `[serve] act = true` refuses the profile at startup.
