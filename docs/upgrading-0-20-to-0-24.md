# Upgrade notes, 0.20 to 0.24

*The notes of the releases from `cli/v0.20` to `cli/v0.24`.*

[Upgrade notes](upgrading.md) holds the newest releases and lists every older page.

**A note's commands date from its release.** Read
[what to set first](upgrading.md) before you run one from this page.

## cli/v0.24.0

### `phase settle --merge` writes the phase merge, and `max_open_proposals` is read locally

`yidam phase settle --merge` writes the merge that `settle` drafts. It is authored by `yidam phase`, with you as committer.
It refuses a phase that is not ready, or a baseline that has moved on. It also refuses a checkout that is not the commit.
`--summary "<text>"` replaces the drafted tally in the merge subject.
Plain `yidam phase settle` is unchanged and still commits nothing.

`[cluster] max_open_proposals` is now read by `yidam propose` and `yidam run`, against local `propose/*` branches.
At the cap, neither opens a new proposal branch. A corpus without the key sees no change.
See [cli-reference.md](cli-reference.md) and [configuration.md](configuration.md).

### New derivations may write proposals, where an identity allows it

New derivations ship `[serve] act = "when-identity"` in `.yidam/config.toml`.
`serve --mcp` then serves `propose` and `cycle` wherever a git author identity resolves.
Without one, the server still starts, with the read tools only.
It says why at startup and in every refusal of `propose` or `cycle`.
An HTTP bind beyond loopback is treated the same way.

An existing repository keeps what its file says.
Write `act = "when-identity"` under `[serve]` to adopt the new default.
`act = true` still refuses to start where a condition fails.

The MCP contract is now 0.32.0.

### Sessions now open with the loop's brief

New derivations ship `.claude/settings.json` with two Claude Code hooks.
The SessionStart hook prints `yidam cycle --brief` into the session.
The Stop hook records the round and tells you what each turn moved.

Run `yidam migrate scaffold` to add the hooks to an existing repository.
It creates `.claude/settings.json`, or adds the hooks to yours.
It refuses a settings file that already declares `hooks`.
Add the two entries by hand there, as `sadhana/root/claude-settings.json` does.

`yidam doctor` warns when a repository with a `CLAUDE.md` has no hooks.
The hooks run the binary in `.yidam/bin`, so pin a release that has `yidam hook`.
An older binary makes the hooks silent, never a failure.

### `cycle` can now say what moved since the last round

`yidam cycle --record` keeps this round under `.yidam/loop/<branch>.json`.
`yidam cycle --since-last` reports what arrived and what left since that record.
It covers findings, due clocks, stale steps, refs in flight and local proposals.
Each branch keeps its own record, and a detached HEAD keeps `HEAD.json`.

The directory writes its own `.gitignore`, so nothing in it is ever staged.
No migration is needed.

With no record, `since_last` is absent and `since_last_unread` says why.
Never read that as nothing having moved.

`yidam cycle --brief` prints a short report within a token budget.
The default budget is 500 tokens, and `--budget` changes it.
It refuses `--format json`.

Without these flags, `cycle` prints exactly what it printed before.

### `cycle` acts now say whether a command does them

Each act in `cycle`'s `next`, and each clock naming a remedy, now carries `kind`.
It is `tool` or `person`.
A `tool` act carries `argv`, and running it from the report's `root` is the act.
A `next` item also carries `targets`, naming the nodes, steps or refs it is about.

A loop can now run `tool` acts without parsing the prose `act` string.
Treat a missing `kind` as `person`, because an older `yidam` sends none.

The MCP contract is now 0.31.0.
Its `cycle` notes now also describe `stale_steps` and `stale_steps_unread`.

### `cycle` now reports stale manifest steps as owed

`yidam cycle` now reads `.yidam/capabilities.toml` the way `yidam run --dry-run` does.
A step whose receipt does not match the tip is listed under `stale_steps`.
It adds one `yidam run` act to `next`.

`cycle --strict` now exits nonzero on a stale step, as it does on a due clock.
A scheduled job using `--strict` may start failing where it passed before.
Run `yidam run`, or drop `--strict` if you only wanted the report.

When the steps cannot be planned, `stale_steps_unread` says why.
A detached HEAD is the common case, so CI checkouts will see it.

### `cycle` now spells an in-flight act `in_flight`

**`next[].source` for an in-flight phase is `"in_flight"`. It used to be `"inflight"` (#1439).** The schema always declared `"in_flight"`, so a validating consumer rejected any `cycle` report with a phase in flight.

**If you match on `source`, match `"in_flight"`.** This applies to a script or a prompt that reads `cycle --format json` or the MCP `cycle` tool. A match on `"inflight"` will stop finding anything.

## cli/v0.23.1

### The bootstrap skill is no longer vendored

**A re-vendor now removes `.yidam/.vendor/prelude/skills/` (#1435).** The bootstrap skill made your repository and never runs in it again.

**Delete the bootstrap row from `.yidam/skills/README.md` by hand.** It sits under *Inherited from prelude*, and its link now goes nowhere.
A re-vendor never rewrites that file, so nothing else will remove it.
Delete the whole table if that row was its only entry.

## cli/v0.23.0

### `index-build` embeds each record alone

**`index-build` now embeds one record per call (#1428).** Each record is embedded the way a query is.
Before, records went in batches of 256. Each vector then depended on the records batched with it.

**Rebuild your index with `yidam index-build`.** An old index still works, but its vectors sit slightly apart from its queries.
On one corpus, a record used as a query kept 92% of its top ten.

**A shared remote index should be rebuilt by every corpus that pushes to it.** Then all its vectors come from one build.

**The build is also faster and smaller.** One corpus took 23 seconds instead of 43, and 0.2 GB instead of 12 GB.
`[index] batch_size` restores batching, but its vectors drift from the queries again. See [configuration](configuration.md).

## cli/v0.22.0

### `type: list` is now a checked type

**A property declared `type: list` is now read (#1391, RFC-0050).** Before, `list` was a coined type and nothing checked it.
Its value must now be a non-empty list.
A single value not wrapped in a list is reported by `property-type`.

**`items:` and `fields:` say what each item is.** `fields:` declares a record, closed to keys it does not name.
A misspelled key in a record is now an error.
See [configuration](configuration.md) for the forms.

**A tag inside a property is no longer the node's standing (#1382).** Standing is read from top-level `type: claim` properties only.
To grade each entry, declare the property `type: list` with a `claim` field.
`claim-property-undeclared` now suggests exactly that.

**The warehouse contract no longer refuses a `list` property.** It gets no column, as a `claim` does.

## cli/v0.21.0

### Semantic retrieval is in every released binary

**`vector-read` joined the default feature set (#442).** Every install channel now carries `index-build` and semantic `retrieve`.
`yidam --version` lists `vector-read index` among its features.
The binary grows from about 23 MB to 56 MB.

**What changes for you: `retrieve` turns semantic once the corpus has an index.**
Run `yidam embed && yidam index-build`, or `yidam vault pull --index` where a vault holds one.
A corpus with no index answers by keyword, as before.
Semantic retrieval does not span `tonpa` dependencies; keyword retrieval does.

**On an Intel Mac, install ONNX Runtime 1.24 or newer.** `brew install onnxruntime` provides it.
The Homebrew tap installs it for you.
Elsewhere set `ORT_DYLIB_PATH` to a `libonnxruntime.dylib`.
Without it, only commands that embed fail, and each names the fix.

**On Linux, the release binaries now need glibc 2.39 or newer.** Debian 13 and Ubuntu 24.04 qualify.
Debian 12, Ubuntu 22.04 and RHEL 9 do not, and fail with `version GLIBC_2.39 not found`.
The cluster image moved to Debian 13 for the same reason.

**To keep the old build, install from source.** Pass `--no-default-features` with the other default features.
[Installation](installation.md#check-which-build-you-have) has the command.

## cli/v0.20.0

### Export an ontology to BigQuery and TextQL

**`yidam export --format warehouse` writes your ontology as a BigQuery contract (#1394).**
It writes one table per class, a link table per edge and a value table per closed set.
The first export writes `ddl/bigquery/0001_init.sql`.
A later export writes the next numbered migration, and refuses a change that would lose data.

**A feed maps a pipeline's landing table onto the contract.**
Declare one in `.yidam/warehouse/feeds/<feed>.yml`, and the export writes a `MERGE` script per table.
It refuses a feed that maps anything the ontology does not declare.

**`--with-corpus` adds your nodes as rows, and `--format textql` writes a TextQL Ontology folder.**
See [From a corpus to a warehouse](walkthroughs/corpus-to-warehouse.md) for the whole route.

**What changes for you: nothing, until you run the export.**
Never run a snapshot feed over an empty landing table, because it deletes every row that feed wrote.
