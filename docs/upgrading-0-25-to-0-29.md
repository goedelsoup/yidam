# Upgrade notes, 0.25 to 0.29

*The notes of the releases from `cli/v0.25` to `cli/v0.29`.*

[Upgrade notes](upgrading.md) holds the newest releases and lists every older page.

**A note's commands date from its release.** Read
[what to set first](upgrading.md) before you run one from this page.

## cli/v0.29.0

### `vault gc --damaged` deletes the cached copies whose bytes are wrong

**`yidam vault gc --damaged` re-hashes every cached artifact (#2198).**
It lists each copy whose bytes do not match its digest, whether this repository names it or not.
With `--yes` it deletes those copies, and nothing else.
Orphans and interrupted writes are left for a plain `gc`.

**It is the remedy for a damaged copy no vault holds.**
`pull --verify` replaces a damaged copy a vault holds.
A copy recorded `vault: none` has no such source, and plain `gc` keeps it because the corpus names it.
After the delete, file the right bytes again with `yidam vault put`.

**What changes for you: `vault verify` names the new remedy.**
Its error now points at `gc --damaged --yes` where it said to delete by hand.
`pull --verify` says the same for a damaged copy recorded `vault: none`.
A script that matched the old error text needs the new wording.

### `vault pull --verify` replaces a damaged cached artifact

**`yidam vault pull --verify` re-hashes each cached artifact before it skips it (#2192).**
A copy whose bytes no longer match its digest is fetched again from its vault.
The fresh copy replaces the damaged one in the cache.
A plain `pull` still counts any cached copy as held, without reading it.

**A damaged copy no vault holds stays in place.**
The run names it and exits non-zero, so you can delete it and file the right bytes again.

**What changes for you: `vault verify` names the new remedy.**
Its error now points at `pull --verify` instead of a manual delete.
A script that matched the old error text needs the new wording.

### Materialize refuses a damaged artifact

**`vault materialize` re-hashes each cached artifact and refuses one that no longer matches its digest (#2164).**

It places nothing for that artifact and removes the file an earlier run placed for it.
It names the cache's copy on stderr and exits non-zero with the remedy `vault verify` gives.
Delete that copy, then run `vault pull`: the cache counts a damaged copy as held.
Stdout still lists only the paths placed, and a run with nothing damaged prints what it did before.

### MCP propose refusal names no --force

**The MCP `propose` tool no longer advises `--force` when its branch already exists (#2159).**

The tool takes no `force`, so the refusal names the review command instead.
It says replacing or rejecting the branch is a person's act: merge it or delete it.
The refusal still begins `propose-refused`, and the CLI text is unchanged.

### gather asks a pinned path dependency

**`yidam gather` asks a path dependency pinned with `rev` instead of refusing it (#2153).**

It reads the copy under `.yidam/tonpa/<name>/` and cites the commit the lock pins.
A copy that no longer matches its lock entry is refused, naming `yidam tonpa install`.
A path dependency with no `rev` is still refused, as a working tree has no commit to cite.
A cluster gather refuses a pinned path, because an asker has no bundle to fetch for it.

### A vault can live inside the repository

**A `file:` vault url with no slashes names a directory inside the repository (#2148).**

`url = "file:vault"` names `vault/` beside `.yidam/`, in every copy of the repository.
The path is read from the repository root, not the working directory.
A path that leaves the repository with `..` is refused.
`file:/path`, one slash short of absolute, is refused rather than guessed at.
A cluster run refuses a relative vault, because a pod mounts its vault at an absolute path.
`yidam vault list` shows the absolute path the url resolved to.

### An edge target that is not a string is an error

**`yidam lint` gains `edge-target-not-a-string`, an error that gates (#2102).**
It reports a class file whose edge writes `target:` as a number, a boolean, a list or a mapping.
Such a value names no class.
The CLI gate read it as a class spelled that way, and the SDKs read it as any class.

A corpus that declares one now fails `yidam lint`.
Write the class's name, in quotes if it is spelled like a number or a boolean.
An edge with no `target:` is not reported.

### `[object] paths` takes `!` exceptions

**A glob in `[object] paths` that starts with `!` gives what it covers back to the corpus (#2078).**

Before, the register could not leave out one directory inside the artifact.
A run that commits derived files into the site meant listing every other part of the site by hand.
Now `paths = ["web", "!web/src/feeds"]` says the site is artifact except its feeds.
An exception wins in any order, and nothing beneath it can be claimed back.
A capability may declare `writes` inside an exception.
A `writes` glob reaching the rest of the artifact is still refused.

**What changes for you: nothing to do.**
A repository that hand-listed its artifact to carve out a directory can collapse the list.
Doing so moves commits between registers, so `kuten check` and `practice` may read differently.

### A step that reads a block its own commit refreshes is fresh after the run

**`yidam run` invokes a step again when its commit's REGEN fold rewrites a file the step reads (#2072).**

Before, the receipt named that file as it stood before the fold.
`yidam doctor` then reported the step stale as of the commit that ran it.
The next run invoked it again, reproduced the receipt, and wrote a note.
Now the second invocation reads the file as the commit lands it, and that receipt is the one committed.
A block that moves with every receipt cannot settle, and the run names the file to leave out.

**What changes for you: nothing to do.**
If you narrowed a step's `reads` to leave out a file holding a REGEN block, you may widen it again.
A run of such a step may invoke it more than once.

### The scaffold's `.gitignore` now ignores `.yidam/embeddings/`

**`yidam embed` writes one record per node and per catalog source, and `git add -A` would have staged them all (#2066).**

`sadhana/root/gitignore` already ignored `.yidam/index/`, the other half of the same build.
It now ignores `.yidam/embeddings/` too.

**What changes for you: a re-vendor does not carry `.gitignore`, so add the line yourself.**
Add `.yidam/embeddings/` to your repository's `.gitignore`.
New derivations get it from the scaffold.
Nothing in `.yidam/embeddings/` was ever meant to be committed, so if you already committed it, `git rm -r --cached .yidam/embeddings/`.

### A local index no longer counts a restored file as changed

**A local index's stale count now compares against the commit it was built from (#2064).**

Before, any corpus file written after the build counted, whatever its bytes.
A `git checkout --` or a branch switched away and back raised the count.
Now a file counts when it differs from the indexed commit and was written since the build.
A deleted file counts too.

**What changes for you: nothing to do.**
`yidam doctor`, `yidam index-status` and the `due` index clock may report fewer stale files.
A `[due] index_after` clock may come due later than it did.
An index with no recorded commit is still judged by modification time.

### A node can say an edge its class authors is absent on purpose

**`only-instance-of` now reads a node's `withholds:` list (#2052).**

Each entry names a `relationship:` the node's class authors and a `span:`.
The span quotes the sentence of the node's own prose that says why the edge would be false.
The finding stops naming a relationship withheld that way.
Once every relationship the class authors is withheld, the node is not reported.

**What changes for you: a node left bare on purpose can say so, with its reason.**
Write the reason in the node's prose first, then quote it under `withholds:`.
An entry whose span the prose does not hold withholds nothing, and the finding names it.

A corpus that writes no `withholds:` sees no change.
`yidam-core` 0.17, the Python and TypeScript SDKs 0.14 and parity 0.27 read the new field.

### An edge into an open question is no longer measured against it

**`edge-standing-unheld` now skips an endpoint whose `label` begins with `?` (#2051).**

A question's claim property says whether it is answered.
It does not say how well the corpus knows what bears on it.
So a `verified` edge from a measure into an open question is no longer reported.
The other end is still compared, as before.

**What changes for you: mark an open question's label with `?` to take its edges out of the check.**
Quote the label, as `.yidam/.vendor/prelude/GRAPH.md` says.
Take the `?` off when the question closes.

A corpus that writes no `?` sees no change.
The marker still gates nothing, and no check reports a missing one.

### A number after "at" is no longer read as a commit

**`prose-commit-unpinned` no longer reports a decimal number that resolves nowhere (#2050).**

"Gauged at 04187100" names a stream gauge, not a commit.
A token of digits only, found in no repository, is now left alone.
A site number, a FIPS code or a compact date no longer needs rewording.

**What changes for you: nothing to do.**
A token with a letter `a` to `f` that resolves nowhere is still reported.
A number that resolves in a `path` dependency is still reported, with its owner.
Prose reworded to avoid the warning can stay as it is.

### A declared table may open with `#` lines

**Every reader of a declared table now skips the `#` and blank lines a file opens with (#2033, RFC-0059).**

The header is the first line after them.
`lint`, `yidam run`, a `#row=` link, `catalog-profile` and both kits read it the same way.
A finding names the line of the file, so a header mismatch is reported on the header's line.
A kit numbers a TSV row by its line in the file, too.

**What changes for you: a dataset whose file opens with `#` lines can now be declared.**
`catalog-profile` no longer refuses such a file.
Its draft says which line it read as the header.

A header that is commented out is not read.
Uncomment that one line, or the first data line is taken as the header and `lint` reports it.

A `#` line after the header is still a row, so `table-shape` still reports it.
Move such notes above the header, or into the catalog entry.

Both kits are vendored under `.yidam/.vendor/prelude/kit/`, so your next re-vendor brings the new ones.
Until then a step's kit still takes line 1 as the header.

### A declaration carries its review, read from git history

**MCP contract 0.46.0 adds an optional `review` to each `licensed_edges` edge (Refs #1914).**

The `yidam graph` JSON report adds the same optional `review` to classes, properties and edges.
It holds a `state` of `drafted`, `attested` or `unattested`, and the `commit` that wrote the declaration.
Nothing is stored in a class file. The field is derived from git history and omitted where history cannot say.

**What changes for you: nothing to do.**
A consumer that validates with `additionalProperties: false` against an old schema copy must take the new one.
`attested` depends on the reading clone's signing configuration, and it gates nothing.

### The warehouse export writes DuckDB too

**`export --format warehouse --dialect duckdb` writes the contract in DuckDB's SQL (#1912, RFC-0074).**

It writes the DDL, each migration, the breaking file, the feeds and the corpus load.
Without `--dialect`, the export writes what it wrote before.

**What changes for you: nothing, unless you want DuckDB.**
A feed file may now carry `dialect: duckdb`, and a feed without it is BigQuery's.
A DuckDB export lists a BigQuery feed as not rendered, and the reverse.

Each export folder holds one dialect, under `ddl/bigquery/` or `ddl/duckdb/`.
An export of the other dialect into a folder is refused, naming both.
Use a second `--out` folder to try DuckDB beside BigQuery.

A refused type change now names the contract's types, `float` and `string`, not BigQuery's.

### Two nodes of one kind that cannot be told apart are now reported

**`label-shared` and `class-shape-shared` are new warnings (#1911).**

`label-shared` reports two instances of one class whose labels match.
It reports two classes whose labels match the same way.
Case and prose punctuation are folded; signs, digits, decimal points and a leading `?` are kept.
So `+0.02` and `−0.02` are two labels, and `ρ²` and `ρ` are two labels.
Instances of different classes are never compared, and a class is never compared with an instance.
A pair is not reported once either links the other.

`class-shape-shared` reports two classes that declare the same properties and the same edges.
A class declaring no properties is not compared.

**What changes for you: a corpus that slices one measure several ways under one label sees warnings.**
Each such instance gets one `label-shared` warning, naming its twins.
Warnings do not gate.
Put what tells them apart in the label, link the two if they are related, or merge them.
For `class-shape-shared`, declare the property or edge that differs, or merge the classes.

A corpus with no shared labels and no two classes of one shape sees no change.

### `catalog-profile` drafts a table's declaration

**`yidam catalog-profile <entry>` reads a dataset's TSV or CSV whole and prints a draft of its `columns:` and `key:` (#1908).**

The entry's one `file` location must name a tracked `.tsv` or `.csv`.
Each column gets a type, `required`, and closed `values:` where few values repeat.
A key is drafted only on ten or more rows, and only when one column or pair is unique.
Each line carries its counts as a comment, so a person can judge it.
The draft is held to the file before it is printed, and one `lint` would reject is refused.

**What changes for you: nothing until you run it.**
It writes nothing. Paste the draft into the entry yourself, and `lint` then holds the file to it.

### `bench` goals can expect an absence

**A goal in `.yidam/bench/goals.yml` can now have "nothing" as its correct answer (#1907).**

Before, `bench` refused a goal with an empty `expect`, so a goal set could only ask answerable questions.
A negative goal carries no `expect`.
It carries `expect_absent:` with one of the absence codes `yidam query` reports.
The anchored arm passes when it returns nothing and gives that code.
The flat arm has no verdict on the index route, and is scored under `--keyword`.
These goals are in none of the means, and the summary counts them on their own line.
See [Measuring the corpus](cli-reference.md#measuring-the-corpus).

**What changes for you: nothing to do.**
A goal set with no negative goal reads and scores as before.
The JSON report gains `expect_absent` on each goal and `negative` in the summary, both null there.
A goal set that uses `expect_absent` fails to parse on an older build.

### `covers` says which words of a question the corpus names

**A new core MCP tool, `covers`, says which words of a question the corpus has no name for (#1906).**

**Its twin is the new command `yidam covers "<question>"`.**

The MCP contract moves from 0.43.0 to 0.44.0.
The tool reads names only: classes, properties, relationships, node labels and slugs.
It reads no description, makes no model call and makes no retrieval call.
A pass is advisory and does not mean the question is answerable.

**The call record gains an `unmatched` key on every line.**
It counts the words of a `covers` question that matched no name, and is null for every other tool.
It never holds the words.

**What changes for you: nothing, unless a reader of the call record rejects an unknown key.**
Such a reader must now accept `unmatched`.
A client that never calls `covers` sees one more tool in the listing.

### A node or a class can declare the other names it goes by

**`aliases:` is read on nodes and classes, and `alias-declaration-invalid` checks it (#1905).**

Each entry is a string, or a `name` with a `kind` of `former` or `abbreviation`.
A class may also name `alias_properties:`, properties whose values are further names.
Names are compared as labels are, with case and prose punctuation folded.
A full stop or apostrophe joins, so `U.A.W.` is `UAW`.
Signs, digits and symbols are kept, so `AT&T` is not `ATT`.

**What changes for you: a wrong alias is reported, and on a class it gates.**
An unreadable entry, an empty name, punctuation alone, or one equal to the label or another alias is a finding.
An `alias_properties:` entry must name a declared `string` or list-of-`string` property.
It must not name a `retrievable:` one.
An instance's finding is a warning, and a class's finding is an error.

**`alias-collides` reports an alias that is already another name (#1905).**
An instance alias equal to another same-class node's label, alias or slug is a warning.
A class alias equal to another class's name, label or alias is an error.
The two scopes never cross, and an entry already reported as invalid is not compared.

A corpus that writes no `aliases:` and no `alias_properties:` sees no change.
`yidam-core` 0.18, the Python and TypeScript SDKs 0.15 and parity 0.28 read the new field.

**A `class` argument may name a class by one of its aliases (#1905).**
`retrieve`, `list_nodes`, `claims` and `licensed_edges` try the class name first, then each kept alias.
An answer that went through an alias carries `class_resolved_from`, the argument as written.
An alias two classes share is rejected as `unknown-class`, naming both classes.
`yidam retrieve --class` resolves the same way.

**Reads carry the other names (#1905).**
`get_node` serves `aliases`, the node's own entries and its class's `alias_properties:` values.
Each entry is `{name}`, with `kind` when it declares one.
`licensed_edges` lists the class's own `aliases`.
A `retrieve` result carries `matched_alias` when one of its aliases is the whole query.
It is null otherwise, and it never changes the rank.
`yidam graph --format json` gives `nodes[].aliases` and `classes[].aliases` when they are not empty.
The MCP contract moves from 0.44.0 to 0.45.0.

**`export-rdf` writes aliases as SKOS labels (#1905).**
A node or class alias is a `skos:altLabel` in both Turtle and JSON-LD.
A `former` alias is a `skos:hiddenLabel` instead.
A node's labels include its class's `alias_properties:` values; a class's own are not inherited.
A corpus with no aliases exports exactly what it did.

**The embed text carries a node's other names (#1905).**
`yidam embed` writes them right after the label, as `(also <names>)`.
They are the node's `aliases:` and its class's `alias_properties:` values.
Only a node's first passage carries them, and a class's own aliases are not embedded.
`embed.config.json` moves to `format_version` "3" and records `"aliases": "after-label"`.

**What changes for you: an existing index must be rebuilt.**
Run `yidam embed && yidam index-build`, since `index-build` alone reuses the old text.
Until then the index still reads, and `yidam doctor` warns that it predates aliases.
`yidam index-push` refuses a remote index built before this, so push to a new one.
A corpus that declares no aliases embeds exactly the text it did.

### `initialize` now returns `instructions`

**The MCP handshake carries an `instructions` string saying which tool to start from and how the rest sequence (#1904).**

The MCP contract moves from 0.41.1 to 0.42.0.
The string is `tools.json`'s own top-level `instructions`, the same for every corpus and tier.
It names `retrieve` as the place to start and `estimate` as the call before `query` or `pack`.
It says an empty answer carries an `absence` code, and that `propose` is the one tool that writes.
It points at `capabilities.yidam` for what this server backs and does not restate it.

**What changes for you: nothing, unless a client shows `instructions` to its model.**
Such a client now sends about two hundred more words at connect time.
A client that ignores the field is unaffected, and no tool, argument or answer moves.

### An instance's links are counted against its class's edge bounds

**Two checks count each instance's links against an edge's `cardinality:` (#1903).**
They count distinct nodes of a target class, leaving an instance for `out` and arriving for `in`.

`edge-cardinality-exceeded` is an error and gates.
It fires when an instance reaches more than one node through a `one` or `zero-or-one` edge.
A corpus that declares a bound its links already break fails the gate on the first lint.
Remove the extra links, or declare the bound `many` or `one-or-more`.

`edge-cardinality-unmet` warns when an instance reaches no node through a `one` or `one-or-more` edge.
It does not gate.

A class that declares no `cardinality:` sees neither check.

### A class may declare its metrics, and an edge how many

**A class file may carry `metrics:`, and an edge may carry `cardinality:` (#1902, #1903).**
A metric names an `aggregate`, the `number` it is taken `over`, and the `string` it is grouped `by`.
A `cardinality` is `one`, `zero-or-one`, `one-or-more` or `many`.
Both are optional, so nothing is owed by an existing corpus.

Three checks judge the declarations.
`metric-declaration-invalid` and `edge-cardinality-invalid` are errors and gate.
`metric-sums-a-ratio` warns on a `sum` over a property whose `unit:` is a percent or ratio.
It does not gate.

`yidam migrate property` now rewrites a metric's `over:` and `by:` with the property.
`yidam migrate retype` refuses a change that would leave a metric invalid, and names the metric.

The SDKs read both keys: yidam-core 0.16.0, and the TypeScript and Python SDKs 0.13.0.
The parity suite is 0.26.0.

### A class's metrics and an edge's bound reach the warehouse and TextQL exports

**`yidam export --format warehouse` writes a class's `metrics:` and its edges' `cardinality:` into `contract.json` (#1902, #1903).**
A class table gains `metrics`, one entry per metric the class declares.
Each names its `aggregate`, `over` and `by`, the `unit` of its property, and its `description`.
The table also gains `cardinality`, one entry per edge the class declares with a bound.
Each names the `relationship`, `direction`, `targets` and the bound.
A table that declares neither is written as before, and `format_version` stays 1.
Neither key adds a column, so no DDL changes.
A metric or bound that `yidam lint` rejects is left out, and the export prints it as `not exported`.

**`--format textql` writes a Metrics section on each class page that has one.**
It follows Columns and says how two of a metric's figures combine.
Links gains a Bound column where the class declared a bound.
A page whose class declares neither is unchanged.

**Some later edits are now refused as breaking, as a removed column is.**
Removing a metric, or changing its `aggregate`, `over` or `by`, is refused.
A metric that becomes invalid reads as removed and is refused too.
Loosening a bound is refused: `one` to anything else, or `zero-or-one` to `one-or-more` or `many`.
So is `one-or-more` to `zero-or-one` or `many`, or removing any of those three.
Adding a metric, editing its description, or tightening a bound is not a change.
`--allow-breaking` records each under `ddl/bigquery/breaking/` with a reason and no statement.
BigQuery holds neither a metric nor a bound, so there is no statement to write.

### The graph report and licensed_edges show the declarations

**`yidam graph --format json` carries a class's metrics and an edge's bound (#1902, #1903).**
Each class may gain `classes[].metrics`, and each edge `classes[].edges[].cardinality`.
A metric is listed when it has a name, even one `lint` reports.
It carries the `unit` of the property it is taken `over`, except on a `count`.
A class that declares neither emits exactly what it emitted before.

The MCP tool `licensed_edges` gives each edge its `cardinality` when it declares one.
An edge without one has no `cardinality` key, rather than a null.
The MCP contract moves from 0.42.0 to 0.43.0.

### `cluster network-policy` can write Cilium policies

**`--flavour cilium` writes `CiliumNetworkPolicy`, naming the remote and the vault by host (#1255).**

`--remote <URL>` names the git remote for that flavour, and overrides `[cluster] remote`.
The default, `--flavour plain`, is the output you have today, unchanged.

**What changes for you: nothing, unless you run Cilium and want names instead of CIDRs.**
Regenerate with `--flavour cilium`, and list the new file in place of the old one.
You can then drop the `executor`, `vault` and `sts` lists from `[cluster.egress]`.
Keep `remote`, since the internet pods still take it as an `except` list.
The flavour refuses `--executor`, `--vault-cidr` and `--sts-cidr`.

### A procedure two repositories wrote is not sent upstream whole as a skill

**A new guideline, `repeated-procedures.md`, says where a repeated procedure goes (#1183).**
It names four homes: a domain function, a calculator, a rule, or a skill.
Only the judgment no function computes and no rule decides is a skill.
`upstream.md` and `.yidam/skills/README.md` now send a repeated procedure through it.

**The economics domain gains `deflate`.**
It multiplies a nominal value by the ratio of two index values, and holds no index data.
Your own calculator chooses the index and aligns the periods, then calls it.

**What changes for you: read the guideline before filing a `from:derived-skill` report.**
The vendor update does not rewrite an existing `.yidam/skills/README.md`.
Its old sentence sends a repeated skill upstream whole; edit it by hand if you want the new route.

### Building from source needs Rust 1.89

**The minimum Rust version moves from 1.88 to 1.89, and `yidam-core` moves to 0.19.0 (#991).**
The toolchain this repository pins moved with it, so every build still verifies the floor.

A released binary is unaffected.
`cargo install yidam` and a source build now need Rust 1.89 or newer.
On an older toolchain, cargo resolves `yidam-core` 0.18 and nothing newer.
Your next re-vendor brings the 1.89 pin in `mise.yidam.toml`, which a source build of your pin uses.

### `yidam-core` reads YAML through its own `yaml` module

**`yidam-core` 0.19.0 adds `yidam_core::yaml`, and five public items now name its types (#991).**
Nothing is read or written differently, because the same parser and emitter sit underneath.
A corpus, a receipt and every report are byte for byte what they were.

A released binary needs nothing from you.

**What changes for you: only Rust code of your own that depends on `yidam-core`.**
`CorpusLink.claim_tag` holds a `yaml::Value`.
`CorpusInstance.properties` and `CorpusInstance.extra` hold a `yaml::Mapping`.
`alias::shape` and `alias::alias_verdicts` take the same two types.
Where your code touches those, write `yidam_core::yaml::` in place of `serde_yaml::`.
The types keep their method names, so nothing else in that code moves.

## cli/v0.28.0

### A `tonpa.toml` that does not load stops `due`

**`yidam due` now exits 1 beside a `.yidam/tonpa.toml` that does not load (#2009).**

Before, four of its clocks read such a file as declaring no dependencies.
A catalog entry pinned in a sibling repository went from `due` to `?`.
So `yidam due --strict` exited 0 over a repository that owed a re-read.
Now `due` prints the one line `yidam lint` prints, naming `tonpa.toml`, and no report.
`yidam cycle` and `yidam cluster admit` read the same clocks and stop the same way.
A syntax error and a refused dependency name are treated alike.

A `tonpa.lock` that does not parse is unchanged: the asks clock still answers and names it (#1665).

**What changes for you: fix the line the error names.**
A scheduled `due --strict` now fails on such a file instead of passing.
A missing `tonpa.toml` is not an error: it means no dependencies are declared.
`yidam doctor` still reports such a file as a failed check.

### propose and cycle stop on a file lint refuses

**`yidam propose` and `yidam cycle` now exit 1 beside a file `yidam lint` refuses (#2007).**

The files are `.yidam/tonpa.toml`, `.yidam/tonpa/tonpa.lock` and `.yidam/authorship.yml`.
Both commands run lint's checks, and the checks read a file that does not load as empty.
Before, `propose` exited 0 beside a `tonpa.toml` or `tonpa.lock` that did not load.
It drafted a proposal saying a cited dependency "is not installed".
`cycle` exited 0 and listed the same citation as blocked.
Now both print the error `lint` prints, naming the file and the line in it.
The `propose` and `cycle` tools of `yidam serve --mcp` return it as an error.
`yidam hook session-start` prints no brief beside such a file.
`yidam due` still answers beside the lock and `authorship.yml`.
A `tonpa.toml` that does not load stops it too (#2009).
A missing file is not an error, as before.

**What changes for you: fix the line the error names, then run the command again.**

### A `tonpa.toml` that does not load stops the graph's readers

**A `tonpa.toml` that does not load now stops a command that reads the dependency set (#2003).**

Before, such a file read as no path dependencies.
`yidam query --across` answered without them, exited 0 and printed no warning.
Now `yidam query`, `count`, `pack`, `estimate`, `check-diff` and `serve` exit 1.
They already did so over such a `tonpa.lock`.
The error is the one line `yidam lint` and `yidam tonpa verify` already print, naming `tonpa.toml`.
A syntax error and a refused dependency name are treated alike.

**What changes for you: fix the line the error names.**
A missing `tonpa.toml` is not an error: it means no dependencies are declared.
`yidam doctor` still reports such a file as a failed check.

### No segment of a dependency name starts with a dot

**`yidam tonpa add` refuses a dependency name with a segment that starts with a dot, at any depth (#2000).**

Before, only the first segment was checked, so `org/.kept` or `a/.b/c` was accepted.
It installed, was locked, and passed `yidam tonpa verify`.
The graph never read it, because a directory whose name starts with a dot is never read as a dependency.
Now `org/.kept`, `a/.b/c` and `a/b/.c` are refused, as `.kept` already was.
A dot inside or after a segment is still fine: `org/k.ept`, `org/kept.` and `a.b/c`.
`add` refuses before it fetches or writes anything.

**What changes for you: such a name already in `tonpa.toml` or `tonpa.lock` is an error.**
It is refused where those files are read, and the error names the file and the name on one line.
Every `tonpa` subcommand that reads the file refuses to run, and so does `yidam lint`.
A fetched or pinned dependency under such a name was never read, so nothing is lost by renaming it.
A path dependency that is not pinned was read, under that name.
Its `tonpa.toml` now fails to load until you rename the table there, and that is the only edit it needs.
After the rename, its nodes read as `org/kept::<class>/<name>`.
Pick a name without a leading dot, such as `org/kept` for `org/.kept`.
Change the name in `.yidam/tonpa.toml`.
Change the `name` of its entry in `.yidam/tonpa/tonpa.lock` to match.
Rename the directory `.yidam/tonpa/org/.kept` to `.yidam/tonpa/org/kept`.
Then run `yidam tonpa verify`.

### A renamed dependency may not share a directory with its old name

**`yidam tonpa install` and `update` refuse a declared name that shares a directory with a lock-only name (#1997).**

Renaming `a` to `a/b` in `tonpa.toml` by hand left `a` in `tonpa.lock`.
The same held for renaming `up` to `Up`.
Before, `install` and `update` fetched the new name and wrote a lock naming both.
They exited 0, and every `tonpa` subcommand then refused that lock.
Now both compare each declared name with each name only `tonpa.lock` holds.
The rules are those `tonpa add` applies to a new name.
They refuse before anything is fetched or written, and exit 1.
A lock-only name apart from every declared one is kept, as before.
A path dependency's name is compared too, pinned or not.

**What changes for you: the error names both names and both files, and the way out.**
Put the old name back in `tonpa.toml` in place of every new name the error lists.
Run `yidam tonpa remove <old>`.
Then declare the new names again and run `yidam tonpa install`.

One case that worked before is now refused.
An unpinned path dependency `a/b` beside a stale lock entry `a` passed `install` and `verify`.
`install` wrote nothing for it.
Now `install` and `update` exit 1 until the stale entry is dropped by the way out.
`query` and `lint` still read the dependency.

A `tonpa.lock` an earlier build already wrote with such a pair is refused where it is read.
Edit it by hand: delete the `[[package]]` entry for the name `tonpa.toml` no longer declares.
Delete that name's directory under `.yidam/tonpa/`.
Then run `yidam tonpa install`.

### The graph reads fetched dependencies by the names `tonpa.lock` holds

**A fetched copy under `.yidam/tonpa/` is read only when `tonpa.lock` names it (#1995).**

Before, the graph read every directory under `.yidam/tonpa/` that held a `manifest.yml`.
A copy made or renamed by hand was queried and cited, though `yidam tonpa verify` never checked it.
Now `query --across`, `lint` citations and every other reader take the names from `tonpa.lock`.
A copy the lock does not name is not read, and a citation into it reads as not installed.
Path dependencies are unchanged: they are still read from `tonpa.toml`.

**What changes for you: add a copy you still want with `yidam tonpa add`.**
`add` fetches the bundle, writes the lock entry and installs the copy under the name you give.

**A `tonpa.lock` that does not load now stops a command that reads the dependency set.**
`yidam query`, `yidam lint` and `yidam check-diff` exit 1.
The error is one line that names `tonpa.lock`.
Before, such a lock read as no fetched dependencies, and answers silently left them out.
`yidam serve` refuses to start on such a lock.
`yidam doctor` still reports it as a failed check when `tonpa.toml` declares a dependency.
A missing `tonpa.lock` is not an error: it means no fetched dependencies.

**A dependency's name is the lock's spelling, not the disk's.**
On a disk that folds letter case, `Org/x` then `org/y` share one `Org/` directory.
The second was read as `Org/y`, a name nothing declared.
It now reads as `org/y`, as the lock spells it.

### Two dependency names may not differ only in letter case

**`yidam tonpa add` refuses a dependency name that differs from a declared one only in letter case (#1994).**

On a disk that folds letter case, `up` and `Up` are one directory, `.yidam/tonpa/up/`.
Before, `tonpa remove` of either deleted the copy the other still declared.
Names are now compared in Unicode lowercase, segment by segment, on every platform.
So `a` beside `A/b` is refused as one name inside the other.
`Org/x` beside `org/y` is still allowed: they are two directories under one parent.
Unicode lowercase approximates a disk's folding rule.
Unicode normalization (NFC/NFD) is not compared.
`add` refuses before it fetches or writes anything, and checks `tonpa.lock` as well as `tonpa.toml`.

**What changes for you: `up` beside `Up` is now refused, even on a case-sensitive disk.**
On a case-sensitive disk the pair worked before.
A `tonpa.toml` or `tonpa.lock` that holds such a pair is now an error where it is read.
The error names the file and both names on one line.
Every `tonpa` subcommand that reads the file refuses to run, `tonpa remove` included.
Rename one of the two dependencies by hand in both files.
Then run `yidam tonpa install`.

### A fetched dependency under a nested name is read

**The graph reads a fetched dependency installed under a nested name such as `org/up` (#1992).**

Before, only the directories directly under `.yidam/tonpa/` were read as dependencies.
A copy at `.yidam/tonpa/org/up/` was installed, locked and verified, and then ignored.
Now the read walks down from `.yidam/tonpa/` and stops at each directory holding a `manifest.yml`.
That directory is a dependency named by its path, such as `org/up`.
A directory whose name starts with a dot is skipped at any depth.
A path dependency of the same name still wins over a fetched copy.

**What changes for you: a nested dependency's nodes now appear wherever dependencies are read.**
`query --across` lists them as `org/up::<class>/<name>`.
`yidam lint` now checks citations into `org/up`.
A citation it used to call not installed may now report a missing node or a moved span.

### Two dependency names may not hold one another

**`yidam tonpa add` refuses a dependency name that sits under a declared one, or above one (#1991).**

A dependency named `a/b` installs at `.yidam/tonpa/a/b/`, inside the directory of one named `a`.
Before, `tonpa add`, `tonpa update` and `tonpa remove` of `a` replaced or deleted that directory, and the copy of `a/b` with it.
`tonpa.toml` and `tonpa.lock` went on naming `a/b`, and `tonpa verify` failed.
Names are compared by whole `/`-separated segments, exactly.
`a` and `a/b/c` overlap; `a` and `ab` do not, nor `a/b` and `a/c`.
`add` refuses before it fetches or writes anything, for a fetched dependency and a path dependency alike.
It checks the names in `tonpa.lock` as well as those in `tonpa.toml`.

**What changes for you: a `tonpa.toml` or `tonpa.lock` that already holds such a pair is an error.**
It is refused where the file is read, as a file that does not parse is.
The error names the file and both names on one line.
The `tonpa` subcommands that read the file refuse to run, `tonpa remove` included.
So the file has to be edited by hand.
Rename one of the two dependencies in both files, then run `yidam tonpa install`.

### A dependency name stays under `.yidam/tonpa/`

**`yidam tonpa add` refuses a dependency name that would leave `.yidam/tonpa/` or take tonpa's own files (#1986).**

Before, `--name ..` unpacked the bundle into your own `.yidam/`.
`tonpa remove ..` then deleted that directory, your corpus included.
Refused now: an empty name, an absolute one, and any empty, `.` or `..` segment.
A backslash is refused on every platform; `/` is the only separator.
A name starting with a dot is refused, and so is `tonpa.lock` in any case.
`add` refuses before it fetches or writes anything.
A nested name such as `org/up` still installs at `.yidam/tonpa/org/up/`.

**What changes for you: such a name already in `tonpa.toml` or `tonpa.lock` is an error.**
It is refused where those files are read, as a file that does not parse is.
The error names the file and the name on one line.
`yidam doctor` fails its `corpora` check on it, and the `tonpa` subcommands that read the file refuse to run.
Rename the dependency in both files, then run `yidam tonpa install`.

### A bundle fetch that gets no answer now fails

**`tonpa add`, `install` and `update`, and the bundle fetch in `cluster ask`, now fail instead of waiting without limit (#1984).**

Before, a server that accepted the connection and never answered held the command forever.
It printed nothing after `fetching …`.
Now a fetch fails when nothing arrives for 30 seconds.
That covers connecting, waiting for the answer, and any gap inside the body.
A fetch also fails when the whole bundle has not arrived after 300 seconds.
The error names the address and says it timed out.
It says which limit fired and how long it was.
It names the variable that raises it.
`YIDAM_FETCH_IDLE_SECS` sets the first limit and `YIDAM_FETCH_TOTAL_SECS` the second.
Each holds whole seconds.
A value that is not a positive whole number is refused before any request is sent.
A refused connection still fails at once.

**What changes for you: a bundle that takes more than 300 seconds to arrive now fails unless `YIDAM_FETCH_TOTAL_SECS` is raised.**
Set it where the fetch runs, in CI or on a slow link.

### `tonpa` replaces a fetched dependency's copy whole

**`yidam tonpa install`, `update` and `add` now replace a fetched dependency's directory only after the new bundle reads (#1982, #1983).**

Before, they unpacked the fetched bytes over `.yidam/tonpa/<name>/` as they read them.
Bytes that were not a bundle still replaced the cached `bundle.yiz`, and `tonpa verify` then failed.
A file the new bundle no longer carried stayed, and the lock's `nodes` counted it.
Now the bundle is unpacked into `.yidam/tonpa/.swap/` and moved into place once it has read whole.
A failed fetch leaves the installed copy as it was.

**What changes for you: `tonpa update` removes what the new bundle lacks.**
Everything under `.yidam/tonpa/<name>/` is replaced, including anything you wrote there by hand.
A node its producer removed is gone after the next `update`, and `nodes` drops to match.
Pinned path dependencies were already replaced this way.

### `tonpa install` and `update` go on past a fetched dependency that fails

**`yidam tonpa install` and `tonpa update` now save what moved when a fetched dependency fails, and try the rest (#1979).**

Before, a fetched dependency that failed stopped the command at once.
Pins already moved on disk were then missing from `tonpa.lock` and `tonpa.toml`.
`tonpa verify` then failed those pins with a hash mismatch.
A corrected node count was printed and not saved.
Now a fetched dependency that fails is handled as a pinned path that fails is.
The command prints `FAIL <name>: <cause>` on stderr and goes on to the next dependency.
It saves the lock, and for `update` the declaration, for every dependency that moved.
It then exits non-zero with `could not install: <names>` or `could not update: <names>`.

**What changes for you: the top-level error names the dependency, and the cause is on the `FAIL` line.**
A script that matched the fetch error in the `Error:` line should match the `FAIL` line instead.
Dependencies after the failing one are now installed or updated in the same run.

### An absolute root written with a `..` names the directory it lands on

**An absolute root that holds a `..` is now read as the directory it names (#1975).**

Before, the walk up to a `.yidam/` started from the root as written.
So `--root /work/repo/../side` read the repository at `/work/repo` and exited 0.
`YIDAM_ROOT` set to the same path did the same.
Now the root is normalized lexically first, as a relative root has been since #1967.
A root that names no corpus but passed through a repository is now refused.
A root whose `..` stays inside a repository still walks up to it.
A `..` after a symlink is read lexically, and not as the kernel reads it.
A root printed back is printed normalized, in the JSON `root` and in a refusal.
A `.`, a doubled `/` and a trailing `/` are dropped from it as well.

**What changes for you: an absolute root with a `..` that read a repository it passed through is now refused.**
Check any script that builds a root by joining a `..` onto another path.

### `graph`, `graph-check` and `lint` check a link's file under a relative root

**A root written relative to the working directory is now read as the absolute path it names (#1967).**

Before, a link resolved under a relative root could lose a leading `..` and name the wrong path.
A root that climbs, such as `--root ../repo` or `YIDAM_ROOT=../repo`, misread every link this way.
Any other relative root, such as `--root repo` or `--root .`, misread a link that climbs past the working directory.
`graph` and `graph-check` then reported a link to a file that is there as missing.
A link to a missing file read as present when a look-alike sat below the working directory.
`lint` reported the same links as `dangling-edge`.
Now each command answers as it does under an absolute root.
A link climbing into another directory named `repo` now reads as outside the corpus.

A relative root below a repository now walks up to it, as an absolute one does.
Before, `--root .` run from `.yidam/corpus/a` was refused.
A root that names no corpus is now refused from anywhere, as #1000 meant.
Before, `--root ../nothing-here` run inside a corpus quietly read that corpus.
A root written with a `..` after a symlink is read lexically and may now be refused.

The `root` in every JSON report is now absolute when the root was given relative.
So is the path in a refusal that names the root.

**What changes for you: a relative root that read the wrong corpus or none may now succeed or fail.**
Check any script that passes a relative `--root` or reads the JSON `root` as written.

### `graph` and `neighbors` find a node's links under a dotted root

**`yidam graph` and `yidam neighbors` now resolve a link when the root is written with a `.` or a `..` (#1962).**

Only a root spelled with a `.` or a `..` is affected.
That is `--root .`, `--root ./repo`, `--root ../repo` or `YIDAM_ROOT=.`.
Before, `graph` printed each link as written and its JSON carried an empty `resolved`.
`neighbors` reported no neighbours, and both exited 0.
Now each link resolves as it does under `--root repo` or an absolute root.
A link is inside the corpus by the rule the model, `pack` and the exports use.
That rule strips the corpus directory with its `.` and `..` resolved.
A root that climbs, such as `../repo`, is read as the absolute path it names (#1967).

### `tonpa install` and `update` correct a locked node count

**`yidam tonpa install` and `tonpa update` now correct a `nodes` count in `tonpa.lock` that the graph does not read (#1960).**

Before, they wrote the count only when they unpacked or materialized a copy.
A copy that verified, or an update with nothing new, kept the lock's old number.
A lock written before #1945 counted class files too, so it held 5 where the graph read 3.
Now each command counts the installed copy and corrects the entry when the two differ.
Only `nodes` changes, and each command says so in one line per dependency corrected.
That line reads `upstream: tonpa.lock nodes 5 → 3`.
An entry with no count gets one, and its line reads `nodes (none) → 3`.
`install` then prints `tonpa.lock updated.`, as it does whenever it writes the lock.
A lock whose counts are already right is not rewritten.
`tonpa verify`, `status` and `list` still only read the number.

**What changes for you: the first `install` or `update` on an older lock changes `tonpa.lock`.**
That is true in CI too: a job that checks for a clean tree fails until the lock is committed.
Run `yidam tonpa install` locally and commit the corrected lock.

### A node's class is the first directory under the corpus

**A node below its class directory is now that class, and `lint` checks a node's `class:` against its path (#1958).**

Before, `.yidam/corpus/gage/sub/outlet.yml` was the class `sub`, the directory holding it.
No `query` anchor reached it, `*` included, and `lint` held it to no class.
Now it is a `gage`, as its top directory says, and its id is still `gage/sub/outlet`.
`query`, `embed`, `due`, `lint` and the exports read the class this way.
`graph` and `status` still read the `class:` field.

The new check `class-directory-mismatch` is an error.
It reports a node whose `class:` names a declared class other than its top directory.
`unknown-class` and `missing-class` still report a field that is undeclared or absent.

**What changes for you: run `yidam lint`.**
A nested node is now held to its class's required properties, and may newly fail.
Move a misfiled node, or correct its `class:` field.
An index built before this still answers queries, but no longer narrows a remote search by class.
Run `yidam embed` and then `yidam index-build` once to restore that.

### `neighbors` refuses an id that names no node

**`yidam neighbors` now exits 1 when its id names no node, as `query --paths` does (#1956).**

Before, it printed `Node not found.` and exited 0.
Now it prints a `rejected (unknown-node)` line naming the id, and exits 1.
The JSON report keeps its shape, with an empty `node`, and also exits 1.

Four readers of a typed node id now share one rule.
They are `neighbors`, `query --paths`, a `bench` goal's `expect` and a citation's `node:`.
Each accepts `a/x`, `a/x.yml`, a leading `./` or `/`, and a leading `.yidam/corpus/`.
So `neighbors ./a/x` now finds `a/x`, where it was refused before.
Only one trailing `.yml` comes off now.
So `a/x.yml.yml` names a node called `a/x.yml.yml`, not `a/x`.

**What changes for you: a script that runs `neighbors` on an unknown id now sees a failure.**
Check the exit code, or test the id with `yidam query` first.
An id written with two `.yml` endings now needs one.

### A `\` in a link target is a separator in every command

**`yidam graph`, `yidam lint` and `yidam graph-check` now read a `\` in a link target as a `/` (#1951).**

Only a link target that holds a `\` is affected, on macOS and Linux.
The model, `yidam pack` and the exports already read it that way.
Before, `graph` and `lint` asked the filesystem, where a `\` is a character in a file name.
A link `b\x.yml` in `a/n.yml` now reaches `a/b/x.yml`.
`lint` no longer reports that link as a `dangling-edge`.
A link at a file whose name really holds a `\` is now reported as missing.
Such a file can no longer be linked to.
Every check that follows a link, and `query`, now follows a `\` link too.
On Windows a `\` is already a separator to the standard library.

### `tonpa` counts a dependency's nodes as the graph reads them

**`yidam tonpa add`, `install` and `update` now lock the number of nodes the graph reads from a dependency (#1945).**

Before, the count was every file under the dependency's `corpus/`, so each class file counted as a node.
A dependency with 3 nodes in 2 classes was locked, listed and reported as 5.
Fetched and pinned dependencies are both counted this way now.
The `add` line and `tonpa list` show the new number, as does `tonpa status` for a fetched dependency.

**What changes for you: nothing needs doing.**
Nothing but `tonpa list` and `tonpa status` reads the number, and `tonpa verify` does not check it.
A committed `tonpa.lock` keeps its old number until the next `tonpa install` or `tonpa update`.
Either one corrects it, as the note for #1960 says.

### A cache file is an artifact only under its exact digest

**`vault verify` no longer counts a cache file named for a digest plus whitespace (#1928).**

Before, `sha256/f7/<digest> ` with a trailing space was listed as that digest's artifact.
Every reader looks for it without the space, so it was never read.
`vault verify` counted it, warned it `disappeared`, and said `All intact.`
`vault gc` listed it at 0 bytes, and `vault gc --yes` failed to remove it and exited 1.

Now a file is an artifact only when its name is exactly a digest.
`vault verify` names any other such file on a `misnamed` line, quoted, and does not count it.
That line does not change the exit code, as a `misplaced` line does not.
`vault gc` passes over the file and leaves it where it is.

**What changes for you: nothing, unless `vault verify` prints a `misnamed` line.**
Then rename the file to its digest, or delete it.

### `yidam-build-source` leaves out `vector-read` on glibc below 2.39

**`mise run yidam-build` now compiles the keyword set on a Linux host with glibc below 2.39 (#1855).**

Before, a source build compiled the default set on every host.
That set includes `vector-read`, which links ONNX Runtime's prebuilt.
The prebuilt needs glibc 2.38 and a newer libstdc++, so an older host probably could not link it.
Now the task reads the host's glibc and builds the default set without `vector-read` below 2.39.
It prints one notice saying so, and retrieval from that binary is keyword-only.

A repository whose `[build] features` asks for `vector-read` gets a warning and no change.
That includes `index` and `full`, which pull it in.
The task still compiles exactly what was asked for.
A host with glibc 2.39 or newer, a musl host and macOS build as before.

You get this the next time you re-vendor.

### `retrieve` is no longer described as semantic search

**The `retrieve` tool's description now opens "Search over corpus nodes." instead of "Semantic search over corpus nodes." (#1853).**

The MCP contract moves from 0.41.0 to 0.41.1.
With a local index the tool returns a ranking fused from the vector and keyword rankings.
The old opening named only the vector half.
The rest of the description is unchanged, and so are the tool's arguments and answers.

**What changes for you: nothing, unless a client matches the old description text.**
Such a client should read the new text from `tools.json`.

### `search_sources` lists a `summary` its answers fit

**The `outputSchema` of `search_sources` now types `candidates[].summary` as an object or `null` (#1852).**

The MCP contract is now 0.40.1.
The schema said a string, and a build with source transforms answers the describe as an object.
The object is `{name, type, date, description, by}`, as the tool's notes always said.
A client that validates `structuredContent` refused every described candidate until now.
The answers themselves are unchanged.

**What changes for you: nothing, unless a client froze the old `outputSchema`.**
Such a client should read the new one from `tools.json`.

### `yidam-build` picks the Linux build your glibc can load

**`mise run yidam-build` now reads the host's glibc, as `install.sh` does (#1805).**

Before, it fetched the default Linux build on every glibc.
That binary needs glibc 2.39, so on older hosts it installed and then failed to start.
On glibc 2.35 to 2.38 the task now fetches the `-keyword` asset, and says so.
Below glibc 2.35 it skips the download and builds from source.
On glibc 2.39 or newer, on macOS, and on a host that is not glibc, nothing changes.
A repository whose `[build] features` requires `vector-read` still declines the keyword build and compiles.
Re-run `mise run yidam-vendor-update` to take the new task file.
Homebrew, mise's `github:` backend and binstall still need glibc 2.39.

### The design components and the exported minimap follow the dark set

**The design components and an exported page's link minimap now change colour in dark (#1804).**

Before, eight components and the minimap read colours that the dark set does not change.
Badge, Tag, Tabs, Toast and Tooltip kept their light grounds, and some drew light text on them.
They now read the semantic tokens, so they follow `prefers-color-scheme: dark` and `data-theme="dark"`.
A component of your own that copies one of these should read the same tokens.
Re-export a published page to pick up the minimap.
The new `--tone-gold-*`, `--tone-rigpa-*` and `--tone-ma-*` tokens carry the brand-hue chip colours.

### `search_sources` and `resolve_source` carry the pack's licence

**Both MCP tools now return `licence`, the pack's `[licence]` table or `null` (#1802).**

The MCP contract is now 0.40.0.
The table has the shape `yidam source list --format json` gives it.
It appears once per answer, not on each candidate or location.
A `null` says the pack states no single licence, and nothing about the terms.
Only `legislation-uk` ships a table. The other five packs say why in their manifests.
See [Source packs](source-packs.md#licence).

**What changes for you: nothing, unless a client refuses unknown keys.**
A client validating against the old `outputSchema` should read the new one from `tools.json`.

### `vault gc` lists what an interrupted push left in a `file://` store

**`yidam vault gc` now reads every `file://` store the repository declares, and lists the `.part` files an interrupted `yidam vault push` left there (#1704).**

This covers a catalog push and a push with `--index`, `--embeddings` or `--bundle`.
A push that fails now removes the temporary it was writing, so only a killed one leaves a file.
Two machines can share a store directory, so the process id in the name proves nothing.
A store temporary over 24 hours old is listed, and `--yes` removes it.
A younger one is counted as possibly in progress, and is left even under `--yes`.
A store that cannot be read is named, and the run exits nonzero.
Stores of any other scheme are never opened.
Output for a repository with no `file://` store, or a clean one, is unchanged.

### A staged run and `vault gc` leave another user's running process alone

**A process this user may not signal now reads as running, not exited (#1703).**

Before, `kill -0` failing for any reason read as "exited".
It also fails for a live process another user owns.
So a staged run's sweep removed that user's scratch worktree or index copy under the git directory.
`yidam vault gc` listed that user's `.part` file as left by an interrupted write, and `--yes` deleted it.
Now only "No such process" reads as exited.
A `kill` that cannot run, or reports anything else, reads as running, and its files are left alone.
A pid from another PID namespace still reads as exited, so two containers should not share one git directory.

### The TypeScript and Python SDKs trim embed text and references the way the CLI does

**`compose_embed_text` and `parse_reference` now give the same answer in all three SDKs (#1699).**

The Rust SDK and the CLI are unchanged.
In TypeScript and Python, text is now trimmed by the Unicode `White_Space` set that Rust's `str::trim` uses.
So U+0085 counts as whitespace, and U+FEFF and U+001C to U+001F do not.
The prose reader in each SDK follows the same rule.
A node or reference holding these characters may now embed or parse differently from either SDK.
Most nodes and references hold none of them and read exactly as before.

### `migrate pins`, `routes`, `scaffold` and `references` keep a CRLF file's line endings

**These four `yidam migrate` subcommands now write a CRLF file back as CRLF (#1693).**

Before, one edit rewrote every line of the file to LF, so its diff showed the whole file changed.
Now only the lines the command changes differ.
A line the command adds takes the file's own ending, which is the ending of its first line.
A file with mixed endings keeps each untouched line's own ending.
A file with LF endings is written exactly as before.
`migrate pins` also refuses a pin planned against line 0, where it used to fail on an underflow.

### `rename catalog/<entry>` rewrites `target:` edges into the entry

**`yidam rename catalog/<entry>` now rewrites an edge whose `target:` is the entry (#1692).**

Before, such an edge was listed as a prose reference left unrewritten.
It then pointed at nothing, and `yidam lint` failed with `dangling-edge`.
The `target:` is now rewritten from the file that holds it and counted with the other citations.
A `target:` that names anything else is left alone.

### `rename catalog/<entry>` rewrites a titled or angle-bracket link in place

**`yidam rename catalog/<entry>` now rewrites a markdown link that carries a title or angle brackets (#1691).**

Before, `[x](entry.md "title")` and `[x](<entry.md>)` were planned but could not be placed on their line.
Since #1614 that refused the whole rename, so one such link blocked it until you edited the link by hand.
The rename now reads each link the way lint does, and keeps the title or the brackets.
A link inside an inline code span is still left alone, as lint leaves it alone.

### An MCP argument outside its enum is refused

**A `tools/call` string argument outside the values its `inputSchema` lists is now a tool error (#1690).**

Only `claims` declares one: `standing` takes `verified`, `inference` or `open`.
It used to filter on whatever it got, so `"verifed"` answered with an empty list.
That looked the same as a corpus with no such claims.
The error names the argument and the values it takes: `invalid argument: standing must be one of verified, inference, open, got "verifed"`.
An absent `standing`, or one sent as `null`, still returns every claim.
A client that sent a misspelled standing now gets an error instead of an empty list.

### An MCP tool argument the tool does not declare is refused

**A `tools/call` argument whose name its tool's `inputSchema` does not declare is now a tool error (#1689).**

The MCP contract is now 0.41.0.
Every `inputSchema` says `additionalProperties: false`.
A misspelt `kk` used to be read as absent, so `retrieve` answered with the default `k`.
The error names the argument and the tool: `invalid argument: kk is not an argument of retrieve`.
The name is refused even when its value is `null`, and the tool does not run.

**What changes for you: nothing, unless a client sends a name the schema does not list.**
Such a client should drop the name, or spell it as the schema does.

### An exported web page follows the reader's dark preference

**`export --format web` writes a page that turns dark when the reader's system asks for it (#1683).**

Before, the page was light for every reader.
It now uses the design system's dark set under `prefers-color-scheme: dark`.
It also stops animating under `prefers-reduced-motion: reduce`.
Re-export a published page to pick this up; the command and its flags are unchanged.
A page you embed or restyle can set `data-theme="light"` on `<html>` to stay light.

### The `legislation-uk` source pack, and a pack's licence

**The template ships `legislation-uk` 0.1.0, for UK Acts and statutory instruments (#1682).**
`legislation:` reads an Act or instrument in its latest revised text, such as `legislation:ukpga/2018/12/section/1`.
`legislation-at:` reads the same text as it stood on a date, or `@enacted` or `@made`.
EU-derived types such as `eur` are refused. Acts cited by regnal year are not addressed.
See [Source packs](source-packs.md).

**It needs a contact, and waits five seconds between requests.**
Set `YIDAM_CONTACT`. No key is needed.

**A pack may state its publisher's licence in a `[licence]` table.**
`source list` shows the licence, its attribution and its exclusions. Its JSON gives them as `licence`.
A pack without the table loads as before, and its `licence` is `null`.
An older `yidam` refuses a pack that has the table, so upgrade before vendoring one.

**What changes for you: nothing, until you pin it.**
Add `legislation-uk@^0.1` under `prelude_sources`, then run `mise run yidam-vendor-update`.

### An exported web page carries its own fonts

**`export --format web` writes the design system's four font families into `assets/fonts/` (#1680).**

Before, the first rule of `assets/main.css` imported four font families from Google Fonts.
Every reader of a published page made that request on open, and no config named it.
The families are now vendored as woff2 files under `yidam/design/tokens/fonts/`, each with its OFL licence.
`tokens/fonts.css` is `@font-face` rules over those files, in place of the Google Fonts `@import`.
An exported page renders in the brand typography offline, and requests no font host.
Re-export a published page to pick this up; the command and its flags are unchanged.
The module URLs under `cdn` in `web.config.json` are unchanged, and are still the page's only remote loads.
The docs site loads the same files, and no longer asks Google for fonts either.
DM Sans is the static cut, so it has no optical-size axis.

### MCP tools list an `outputSchema` and return `structuredContent`

**Every `yidam serve` tool now lists an `outputSchema`, and every result carries `structuredContent` (#1677).**

These are fields of MCP revision 2025-06-18. The MCP contract is now 0.39.0.
`structuredContent` holds the same value as the text block, as JSON.
The text block is unchanged, so a client that parses it needs no change.
The server sends both fields on every protocol revision. An older client ignores them.
A tool error carries no `structuredContent`.
In `tools.json`, each tool's required response keys moved from `response.required` to `outputSchema.required`.
A harness that read `response.required` should read `outputSchema.required` instead.

### `prompts/list` returns the corpus's skills as prompts

**`yidam serve` now serves one MCP prompt per skill in `.yidam/skills/` (#1677).**

It used to answer `prompts/list` with an empty list, and `prompts/get` was not a method.
Each prompt takes the name of its `yidam://skills/{name}` resource, and the skill's `description:`.
`prompts/get` returns one user message holding the text `resources/read` returns for that skill.
A skill takes no arguments, and a call that passes one is refused with `-32602`.
`initialize` now declares the `prompts` capability.
The plugin's skills are not served, since a derived corpus holds no copy of them.
This change does not move the MCP contract, since `tools.json` is unchanged.
A client that never calls the methods needs no change.

### `resources/templates/list` returns the four URI shapes that take a value

**`yidam serve` now answers `resources/templates/list` with four resource templates (#1677).**

It used to answer an empty list.
The four are `yidam://corpus/{class}`, `yidam://corpus/{class}/{name}`, `yidam://skills/{name}` and `yidam://decisions/{name}`.
Each is an RFC 6570 template with a `name`, a `description` and a `mimeType` of `text/plain`.
`resources/read` already took all four shapes, so no URI is new.
`yidam://graph/summary` takes no value, so it stays in `resources/list` and has no template.
The server reads a filled-in value as written and decodes no percent-escape.
This change does not move the MCP contract, since `tools.json` is unchanged.
A client that never calls the method needs no change.

### The spec asset carries a conformance case for most error-severity checks

**`conformance/cases/` gains 38 cases, one per error-severity check a single commit can fire (#1676).**

Each new case is named for the check it shows.
Its `expected.json` records that check at error.
The case format and `conformance/VERSION` are unchanged, so a runner that reads version 1 reads them all.
A validator that implements a subset of the checks still filters `lint` by `check`.
Ten error-severity checks have no case: they need an elector branch, a second commit, the vault cache or another build.

### `source import` drafts catalog entries from a bibliography

**`yidam source import <file>` reads BibTeX or CSL-JSON (#1675).**

Each record becomes a draft catalog entry, written `obtained: false`.
A record's DOI is resolved through the pack that declares `doi`.
No publisher is asked, and no request is made.
The entries are committed on a `propose/import/…` branch, not the checkout.
Review the branch, then merge it.
Each refused record is named, with its reason, and the exit is nonzero.
Nothing changes for a corpus that does not run it.

### `import notes` drafts nodes from a folder of Markdown notes

**`yidam import notes <dir> --class <class>` reads linked Markdown notes (#1675).**

Each note becomes a draft node of the one class, named by its file stem.
Each `[[wikilink]]` is left in the body as its text.
A link to another note, or to an existing node, also becomes an edge.
Every edge has the relationship `untyped-wikilink`, so `lint` names it to type.
A link to nothing is reported by note and line, and gives no edge.
No claim is tagged, and frontmatter is not carried into the node.
The nodes are committed on a `propose/import/…` branch, not the checkout.
Each refused note is named, with its reason, and the exit is nonzero.
Nothing changes for a corpus that does not run it.

### A prebuilt binary for glibc 2.35 to 2.38

**Each release carries a keyword build of both Linux targets, which needs glibc 2.35 (#1674).**

The default Linux build needs glibc 2.39, so Debian 12, Ubuntu 22.04 and RHEL 9 had to build from source.
The new asset is `yidam-<version>-<target>-keyword.tar.gz`, with its own `.sha256`.
It is the default set without `vector-read`, so retrieval is keyword-only and `index-build` is absent.
`install.sh` now reads the host's glibc version and picks the build.
On glibc 2.39 or newer it installs the default build, as before.
On glibc 2.35 to 2.38 it installs the keyword build, and says so.
Below glibc 2.35 it refuses, and names the floor.
A host whose C library is not glibc gets the default build, as before.
Homebrew, mise and binstall still fetch only the default build, so each needs glibc 2.39.
A release cut before this one has no keyword build, so pinning one with `YIDAM_VERSION` fails on older glibc.
See [Installation](installation.md#check-which-build-you-have) for what the keyword build lacks.

### `bench --keyword` measures keyword search

**`yidam bench --keyword` scores the goal set over keyword search, index or not (#1672).**

A corpus with no index is still refused without the flag.
The refusal now names `--keyword` as the way to measure keyword search on purpose.
Under the flag, every arm that resolves text runs on keyword search, and no model loads.
The report says `retrieval: keyword`, and its text opens with the same line.
These numbers are not comparable with a run without the flag.
The flag never fails on its scores, and it records no baseline.
`--keyword` with `--scaling` is refused, because `--scaling` holds the one recorded baseline.
To compare keyword search with the index, run `bench` both ways on an indexed corpus.

### `retrieve` with a local index fuses vector and keyword rankings

**With a local vector index, `retrieve` now ranks by reciprocal rank fusion of cosine and BM25 (#1672).**

It used to rank by embedding alone, so an exact token the model knew nothing of ranked low.
A statute number, a gauge id or `7Q10` now ranks near the top when a node says it.
`score` on such an answer is the fused score, about 0.03 at best, not a cosine.
Compare scores only within one response.
A degraded answer is unchanged: keyword search alone, at its BM25 score.
A remote index is not fused.
A query term now loses its leading and trailing punctuation, so `discharge?` finds `discharge`.
The MCP contract is now 0.38.0.

### The web export gains a graph view

**`yidam export --format web` now draws the whole corpus as a graph (#1671).**

A `graph` tab sits beside search on the exported page.
It draws every node and link the bundle already carries.
Two filters narrow it, by class and by standing.
A node's links hide with it, and a node left without links is drawn as isolated.
Selecting a node, by click or from the keyboard, opens its detail view.
The bundle format is unchanged, and the page makes no new request.
Re-export to get the new page.

### `yidam serve --lsp` completes link relationships and targets

**The language server now answers `textDocument/completion` where a link is being written (#1670).**

A `relationship:` line offers the class's declared relationships first, then the ones in use.
A `target:` line offers nodes, as paths from the node being edited.
This is the list the VS Code extension already shows, ranked the same way.
Neovim, Helix and any other LSP client now get it with no configuration change.
The line is read from the buffer, and the candidates come from the graph as of the last save.
The VS Code extension is unchanged and still computes its own list.

### The TypeScript and Python SDKs classify commits the way the CLI does

**`classify_commit` now gives the same verb, subject and kind in all three SDKs (#1666).**

The Rust SDK and the CLI are unchanged.
In TypeScript and Python, a commit's first line now ends only at a newline.
The line, verb and subject are trimmed by the Unicode `White_Space` set that Rust's `str::trim` uses.
So U+0085 counts as whitespace, and U+FEFF and U+001C to U+001F do not.
A subject holding U+2028, a form feed or a lone carriage return is no longer cut short in Python.
A commit message holding these characters may now get a different kind from either SDK.
Most commit messages hold none of them and classify exactly as before.

### due's asks clock names a tonpa.lock it could not read

**`yidam due` now says when its asks clock could not read `tonpa.lock` (#1665).**

The clock still answers, and `due` still exits zero.
Its line used to give a count as if the lock had been read.
With the lock unreadable, each pin is the declared `rev`, so an ask can read as moved.
The line now adds `could not read <file>` and says each pin is the declared `rev`.
With `[due] asks_after` set, a count that would read `ok` reads `unmeasurable` instead.
`yidam doctor` still fails its `corpora` check over the file and names the line.
A repository with no lock, or no open asks, sees no change.

A `tonpa.toml` that does not load is not covered here: it stops `due` (#2009).

### `vault gc` sweeps what an interrupted write left

**`yidam vault gc` reports stale `.part` and `.packing` files in the cache, and `--yes` removes them (#1658).**

An interrupted fetch, put or push leaves one of these, and it can be as large as the artifact.
Before this, no command reported them or reclaimed the space.
Each file is named for the process that wrote it.
A file whose process is still running is a write in progress, and `gc` leaves it alone.
Only names a cache writer produces are swept; any other file in the cache is untouched.
Without `--yes`, `gc` still reports and removes nothing.

### A tonpa.lock that does not parse is an error

**A `.yidam/tonpa/tonpa.lock` with a syntax error no longer reads as a lock that pins nothing (#1657).**

`yidam doctor` fails its `corpora` check and names the file, line and column.
It used to warn that every fetched dependency was declared but never pinned.
`yidam gather` refuses the file too.
The `tonpa` subcommands already refused it, and now name the line on one line.
`due`'s asks clock still reads it as no lock, and `doctor` is what reports it.
A repository with no `tonpa.lock` still has nothing locked, and nothing changes for it.

### A node below its class directory is named by its whole path

**A node file nested below its class directory now has its whole path as its id (#1637).**

Only a corpus with a node file below its class directory is affected.
A node directly under its class directory keeps its `<class>/<name>` id.
Before, `.yidam/corpus/a/b/x.yml` was named `b/x`, and so was `.yidam/corpus/c/b/x.yml`.
Now they are `a/b/x` and `c/b/x`.
`yidam export` in GraphML, llms and RDF, `yidam bundle`, `record`, the warehouse and MCP `list_nodes` use the new id.
A dependency read from a bundle names its nested nodes the same way.
A bundle now carries each nested node at its own path, so the two `x` files no longer collide.
A link in a nested node resolves from the directory holding its file.
A node's class is the first directory under the corpus, as #1958 describes.
`yidam record` no longer matches a recorded call that named a nested node by the old `b/x` form.

### A link resolves to the same node everywhere

**The exports, `yidam pack`, MCP and the warehouse resolve a link the way `yidam lint` does (#1637).**

Only a link that leaves the corpus directory and comes back, an absolute target, or a `\` is affected.
A link written `../../corpus/a/x.yml` in `.yidam/corpus/a/n.yml` now reaches node `a/x`.
Before, those readers kept it as written, and no edge was drawn.
An absolute target such as `/abs.yml` is now kept as written, and no longer read as `a/abs`.
On macOS and Linux, a `\` in a target is now a `/` in the id, so `b\x.yml` reaches `a/b/x`.
A link that leaves the corpus and stays out, such as a catalog link, is kept as written, as before.

### A class file's stem names its class, and a class file that does not parse is an error

**`parse_class` now returns an error for a class file that does not parse (#1636).**

The Rust SDK is 0.15.0, and the TypeScript and Python SDKs are 0.12.0.
In Rust, `parse_class` returns a `Result`, and the error is a `ClassParseError`.
In TypeScript and Python, it throws or raises a `ClassParseError`.
A document whose top level is not a mapping is also an error.
An empty document still reads as a class that declares nothing.
The file's stem names the class in all three SDKs.
A `class:` field inside the document is no longer read.
The CLI already used the stem, so its class names do not change.
`yidam schema` no longer writes an open schema for a class file that does not parse.
It skips that file and names it on stderr.
`yidam migrate` refuses to plan against a class file that does not parse.
The MCP `licensed_edges` tool refuses one too.
`yidam lint` already reports such a file as `malformed-yaml`.

### `yidam doctor` lines up its check ids

**`yidam doctor` pads every check id to the longest id, so each detail starts in one column (#1626).**

The id column was 12 wide and `run-output-stamps-input-commit` is 30.
It is now 30 wide on every line, and a remedy is indented to match.
The JSON report and the ids themselves are unchanged.
A script that reads the text output by column position should read `--format json` instead.

### embed removes the records of nodes that are gone

**`yidam embed` now removes every record under `.yidam/embeddings/` that the run did not write (#1625).**

A node that was deleted, renamed or moved to another class used to keep its old record.
`index-build` then indexed it, and `retrieve` could return a node the corpus no longer has.
The next `embed` removes those records and says how many it removed.
Run `yidam embed` and then `yidam index-build` once to clear an index built before this.
`embed --no-catalog` now removes the catalog records an earlier run wrote.
A node that fails to parse keeps its last record, as before.
`embed --dry-run` still writes and removes nothing.

### An MCP tool argument of the wrong type is refused

**A `tools/call` argument whose JSON type its tool's `inputSchema` does not declare is now a tool error (#1624).**

It used to be read as absent, so `"k": "20"`, `20.0` and `-1` each answered with the default `k`.
`propose` with `"dry_run": "true"` used to write the branch a dry run exists to avoid.
The error names the argument and its type: `invalid argument: k must be a non-negative integer, got "20"`.
An absent argument, or one sent as `null`, still takes its default.
A client that sent a count as a string or a float now sends it as an integer.

### The TypeScript and Python SDKs read markers the way the CLI does

**`parse_markers`, `scan_markers` and `update_regen` now give the same answer in all three SDKs (#1620).**

The Rust SDK and the CLI are unchanged.
In TypeScript and Python, a line now ends only at a newline.
Whitespace is now the Unicode `White_Space` set that Rust's `str::trim` uses.
So U+0085 counts as whitespace, and U+FEFF and U+001C to U+001F do not.
A TEMPLATE line that does not close is now scanned for an inline REGEN block.
A file holding these characters may now report different markers from either SDK.
Most files hold none of them and read exactly as before.

### A catalog entry saved with CRLF line endings is read

**Frontmatter written with CRLF line endings is now read, so lint may report findings it missed (#1618).**

Before, such an entry read as having no header, and every check of its fields was silent.
Expect new findings on those entries. The catalog audit now fills the columns it showed as blank.
A column-zero line that only starts with `---`, such as `----`, no longer closes the header.
A header with nothing between its two `---` lines now reads as an empty header.

### A date that does not exist is no longer read as a later day

**A `retrieved:` date must be a real `YYYY-MM-DD` day before a TTL counts from it (#1617).**

`2024-02-31` was read as 2 March, and `2024-2-3` as 3 February.
Neither is read now, so the entry has no date to measure against.
`lint` reports such an entry under a TTL as `catalog-expired`, and `doctor` and `due` count it.
The finding says nothing records when the entry was fetched, though the field is there.
Correct the date, with a month and day of two digits each.
`doctor` also warns on a vendored-prelude pin date of that kind, where it gave an age.

### A tonpa.toml that does not parse is an error

**A `.yidam/tonpa.toml` with a syntax error no longer reads as a file declaring no dependencies (#1616).**

`yidam doctor` fails its `corpora` check and names the file, line and column.
`yidam lint` refuses to run until the file parses.
`yidam gather`, `query --dependency` and `derive check` refuse it too.
`migrate pins` reports it as blocked.
A repository with no `tonpa.toml` still declares nothing, and nothing changes for it.
A file that was quietly ignored before now stops these commands, so run `yidam doctor` after upgrading.

### `migrate` and `rename` refuse an edit they cannot make, and keep CRLF

**`yidam migrate` and `yidam rename` now refuse a planned edit they cannot write, and write nothing (#1614).**

Before, such an edit was dropped, and the summary and commit subject still counted it.
`rename` hit this on a markdown link with a title, such as `[x](entry.md "title")`.
That link was left pointing at the old name.
A file saved with CRLF line endings now keeps them, and only the edited lines change.
A blocked `migrate` no longer prints `Error: migrate: blocked` under its refusal.
It still exits 1, as a blocked `rename` does.

### `cycle` blocks on a baseline that `lint` fails

**`cycle` and the editor read `.yidam/lint-baseline.yml` through the gate `lint` uses (#1613).**

`cycle` reported nothing blocked on a baseline whose `expire_record` named no decision record.
It now lists a `lint` block for it, and `cycle --strict` fails.
The same holds when the record states another `expire_after`.
A baseline that does not parse was read as empty, and is now a `lint` block too.
The editor shows that parse error once and keeps the findings it last published.
Run `yidam lint` to see the failure, then correct `expire_record` or the file.

### A source pack's request permits gzip

**`catalog-fetch` sends `Accept-Encoding: gzip` to a publisher, and holds a gzip-coded answer decoded (#1603).**

A server that refused an uncompressed request, such as eCFR's versioner, now answers.
A server that already answered uncompressed sends the same bytes, so its records keep their sha256.
A server may gzip its answer unasked, as an S3 object stored with `Content-Encoding: gzip` does.
Such an answer was held compressed and is now held decoded.
Its next fetch records a new sha256, of the content rather than of its coding.
A body that is itself a gzip file is still held as served.
That is a body served as `application/gzip`, or at a `.gz` or `.tgz` path.
Decoding stops once a body passes 200 times the bytes sent, past a 64 MiB floor, and nothing is held.
Vault, bundle and cluster downloads still keep the stored bytes exactly, since reqwest decodes nothing in this build.

### A step can declare the outputs that carry its input commit

**`stamps_input_commit` names an output whose consumer requires `$YIDAM_INPUT_COMMIT` (#1598, #1600).**

A re-run compares that output with the commit masked, so an unchanged answer writes a note, not a commit.
`yidam doctor` reports such an output as declared and no longer warns about it.
It warns about a declared output that no longer carries the commit.
Each entry is a path, not a glob, and a `writes` glob must cover it.
An older `yidam` refuses a manifest that uses the key, so update the pinned binary first.
See [RFC-0052 §2.7](rfcs/0052-receipt-revalidation.md).

### A pack's credential names the host it is sent to

**An `auth` entry takes `host`, and is sent only on a request to that host (#1596).**

`source check` now refuses a pack reaching two or more hosts with an unscoped credential.
Add `host = "<the publisher's host>"` to each entry in such a pack.
An unset scoped variable leaves the pack ready, and only requests to that host are refused.
See [Source packs](source-packs.md).

### `catalog-fetch --archive` reads the capture it adds

**Each added `wayback:` location now gets its own artifact record in the same commit (#1589).**

The report's archived row gains `sha256` and `matches`.
`matches` says whether the capture's bytes equal the source's.
A mismatch never fails the run; an unreadable capture is added with `matches` null.
A listed capture with no record from its location is read on the next run.
That covers captures added before this release, and reads that failed.
`matches` is null for a paginated source, whose capture is one page.
A digest is now skipped only when held from the same location.
A held record with no `from:` still blocks the digest from any location.
The report and the commit body say when that happens.
The `superseded` clock now counts a digest per location.
A location whose bytes change to another location's is a new edition.
See [`catalog-fetch`](cli-reference.md).

### `lint` names a set `escalate_after`

If `.yidam/config.toml` sets `[lint] escalate_after`, `yidam lint` now opens its report with one line.
The line names the key, its value and its file.
`--format json` carries the value as `gate.escalate_after`, absent when unset.
A corpus without the key sees no change.
A script that reads the text report's first line should skip this one.
See [configuration.md](configuration.md#a-set-value-is-named-where-the-build-fails).

### `catalog-fetch --archive` asks for the capture nearest the retrieved date

**The Wayback lookup now sends the `retrieved:` date of the bytes the entry holds (#1366).**

A re-run can add a different, older capture than before. New bytes still ask for today's.
The added location's description names the date asked for beside the capture date.
`--archive=url` also looks up `kind: url` locations. Bare `--archive` is unchanged.
A run that finds nothing to look up now says so on stderr.
See [`catalog-fetch`](cli-reference.md).

### The `courts` source pack

**The template ships `courts` 0.1.0, for court opinions and dockets (#1344).**
`courtlistener:` reads CourtListener's clusters, opinions and dockets, such as `courtlistener:clusters/105221`.
`caselaw:` reads a case from the Caselaw Access Project's static volumes, such as `caselaw:us/347/0483-01`.
See [Source packs](source-packs.md).

**`courtlistener:` needs `COURTLISTENER_TOKEN`, and sends it only to `www.courtlistener.com`.**
A `caselaw:` case needs no token, so the pack is ready without one.

**What changes for you: nothing, until you pin it.**
Add `courts@^0.1` under `prelude_sources`, then run `mise run yidam-vendor-update`.

### The `socrata` source pack

**The template ships `socrata` 0.1.0, for open-data portals (#1344).**
`socrata:` reads a dataset on any Socrata portal, such as `socrata:data.cdc.gov/bi63-dtpu`.
Its metadata names the rows as a `socrata-rows:` location, read page by page to the last row.
`arcgis:` reads every feature of an ArcGIS REST layer, such as `arcgis:sampleserver6.arcgisonline.com/arcgis/rest/services/Census/MapServer/0`.
See [Source packs](source-packs.md).

**A portal keeps no earlier version of a dataset.**
What was read is what the digest records, so the pack sets `ttl_days` to 90.

**What changes for you: nothing, until you pin it.**
Add `socrata@^0.1` under `prelude_sources`, then run `mise run yidam-vendor-update`.

### The `us-federal` source pack

**The template ships `us-federal` 0.2.0, for federal law and statistics (#1344).**
`ecfr:` reads a CFR section as it stood on a date, such as `ecfr:2024-01-01/40/60.1`.
`govinfo:` reads a GovInfo package's record, and names its PDF as a `govinfo-pdf:` location.
`uscode:` reads one US Code title, pinned to the release point that was read.
`fec:`, `fec-filing:`, `bls:`, `census:` and `census-api:` read FEC, BLS and Census records.
`eia:`, `irs:`, `nces:` and `ncei:` read an EIA, IRS, NCES or NCEI file by its path (#1608).
`irs-990:` reads one year's IRS 990 e-file index or zip, by `<year>/<file>`.
See [Source packs](source-packs.md).

**The FEC and the Census Data API need a key.**
Set `FEC_API_KEY` and `CENSUS_API_KEY`. Each is sent only to its own API host.

**What changes for you: nothing, until you pin it.**
Add `us-federal@^0.2` under `prelude_sources`, then run `mise run yidam-vendor-update`.

## cli/v0.27.0

### A plan lands once, as one commit per verb

**`yidam run` moves the branch once, after every operational step has run (#1536).**

Consecutive steps with one verb land as one commit, such as `compute: 8 steps — 23 files at <parent>`.
A tool that finds a step's commit by `: <step> ` in the subject now finds only a group of one.
The commit body names every step it carries.

A plan in which any operational step fails lands nothing.
Re-run it after the fix, and a calculator lands what it computed before.
A step that declares `ageing_days` runs again, and may give a different answer.
A branch that moves during a plan discards every step the plan had finished.

See [RFC-0067](rfcs/0067-one-landing-per-plan.md).

### Dated reads can become commit pins

**A new migration, `yidam migrate pins`, writes `commit:` on a `file` location from the read its entry's prose dates (#1527).**

It takes the last "read at <commit>" or "read again at <commit>" in the body.
The commit is written in full, with `repo:` when only one `path` dependency has it.
The prose is not changed. A read it cannot place is listed with its reason.

It is opt-in. Run `yidam migrate --dry-run pins` first.

### A coverage universe can report the nodes whose keys it dropped

**`[[due.coverage]]` takes `orphans` and `except` (#1526).**

With `orphans = true`, the coverage clock also lists each instance whose key no member names.
It respects `scope` and `matches`, and a stale or empty list reads no orphans.
`except` leaves out instances kept on purpose, by a property or by `label`.
Each instance it leaves out is counted in the detail.
A declaration without `orphans` reports exactly what it did.

### A coverage universe can be a registry kept as code

**`[[due.coverage]]` reads TOML, and a pinned source needs no fetch (#1525).**

`select` walks a TOML file with the path syntax it uses for JSON.
A file is TOML when its name ends in `.toml`.
A source with a pinned `file` location is read from that file at the pin's `commit`.
Nothing is fetched or cached for it.
When the file changes after the read, a zero gap reads as stale coverage.
Existing universes read as before.

### A symbol pin can be measured at the symbol

**A new non-default feature, `symbol-pins`, measures a pinned read that names a `symbol` by that item (#1524).**

Built with it, the read is due only when the named item's text changes.
An edit elsewhere in the file no longer makes it due.
Rust, Python and TypeScript files are parsed; every other file is read at file grain.
The released binary does not carry the feature, so the same reads come due as before.
The catalog clock's line for a symbol pin now names the symbol and the grain it read at.
A script that matches that line exactly needs updating.

### Prose that names a sibling's commit is reported

**A new check, `prose-commit-unpinned` (warning), reads prose under `.yidam/` for "at <hex>" (#1523).**

It reports a commit that this repository does not have.
The finding names the `path` dependency in `.yidam/tonpa.toml` that has the commit.
A commit in this repository is left alone, and `docs/` is not read.

The fix is to move the read into a `file` location with `commit` and `repo`.
A warning does not fail `lint`, so existing prose costs nothing until you next touch it.

### A pinned read comes due when its code changes

**`due`'s catalog clock measures a pinned `file` location by change, not by age (#1522).**

A pinned read is due when its file at the reference revision is a different object.
The reference is `HEAD` for this repository and the tonpa `rev` for a dependency.
`ttl_days` no longer applies to an entry whose every location is pinned.
Such an entry stops expiring in `due`, `lint` and `status`.

The `superseded` clock now treats a move of `commit:` as a new edition only if the file changed.
Re-dating a read of unchanged code asks nothing of the nodes that cite it.

### A `file` location can pin the commit it was read at

**A `file` location takes optional `commit`, `repo` and `symbol` keys (#1521).** An entry without them reads as before.

`commit` is the commit the file was read at, written in full. `value` is then a path from the repository's top level.
`repo` names a dependency in `.yidam/tonpa.toml`. Leave it out for this repository.
`symbol` names what was read. Its last segment must occur as a word in the file at `commit`.

Five checks resolve each pin, with one `git cat-file` per repository:

- `catalog-pin-unresolved` (error): the commit, the `repo` or the path is not there.
- `catalog-pin-ambiguous` (error): an abbreviated commit matches more than one commit.
- `catalog-pin-abbreviated` (info): the finding gives the full commit to write.
- `catalog-pin-symbol-missing` (warning): the symbol does not occur in the file.
- `catalog-pin-unchecked` (info): a shallow clone, or a dependency with no local checkout.

A binary older than this one ignores the new keys.

### The plugin's launcher honours `YIDAM_ROOT`

**Set `YIDAM_ROOT` to serve one corpus in every project (#1520).** The Claude Code plugin's
launcher served the git toplevel only, and refused any project without a `.yidam/`. It now
serves the directory `YIDAM_ROOT` names, as every other command that reads a corpus does. Set
it in the shell or in Claude Code's settings `env`. Unset or empty, nothing changes.

The corpus is the nearest `.yidam/` at or above the named directory, as for every other
command. A `YIDAM_ROOT` that is not a directory, or is in no corpus, is refused by name. Before,
the launcher ignored the variable, so a session could be refused while the variable named a
corpus.

A local build in `.local/bin/yidam` is still looked for in the project the session opened. It
is not looked for in the shared corpus. `YIDAM_BIN` and `PATH` still come first.

No variable needs threading through by hand. The launcher `exec`s the server with its whole
environment, `FASTEMBED_CACHE_DIR` and the `HF_*` variables included. Since #1516 the model
cache is under the corpus root by default, so a shared corpus finds its own cache.

The plugin is version 0.3.1.

### A corpus gate can check what is staged

**`graph-check`, `lint` and `regen --check` take `--staged` (#1519).** Each one checks the tree
the next commit would hold, which is the index, not the working tree. Unstaged edits and
untracked files are left out. The run happens in a scratch worktree of HEAD under the git
directory. Every check that reads history still reads it. The report names the repository,
never the scratch tree. No file you author moves.

A staged run needs a commit at HEAD and an index with no unmerged paths. `lint --staged` does
not combine with `--commits`, `--bless` or `--init-baseline`.

If a pre-commit script exports the index with `git checkout-index` before running the gates,
replace the export with `--staged`. The configuration page gives a reference script.

**`yidam doctor` counts a local hook as a gate.** Its `ci` check used to read only
`.github/workflows/`. It now also reads `pre-commit` and `pre-push` in the hooks directory git
uses, `core.hooksPath` included. A repository gated only by such a hook now passes `ci`. The
check names the hook and the checkouts it binds. A hook that is not executable is named
and does not count.

A pre-commit gate counts only when it carries `--staged`. The flag may sit in the hook or in
the `mise run` task it calls. Without it, the check names the gate and the missing flag. A
pre-push gate counts as written, with a note that it reads the working tree. A hook under the
git directory binds this clone and its linked worktrees.

Each staged gate checks out the staged tree once. Smudge filters other than Git LFS run for it.

### `vocabulary --check` exits 1 on a violation

**`yidam vocabulary --check <subject>` now exits 1 when the subject breaks a rule (#1518).**
It printed the verdict and exited 0 before, so a script reading the exit code refused nothing.
Listing mode, `yidam vocabulary` with no subject, still exits 0.

**A subject git wraps is judged by what the wrapper holds.**
`Revert "…"` and `Reapply "…"` are checked by the reverted subject.
`fixup!` and `squash!` are checked by the target's subject after the marker.
`amend!` is checked by the replacement subject on the first line of its body.
So `Revert "wip"` is refused, and `Revert "establish: a node"` passes.
`lint --commits` judges a revert the same way, and still reports an autosquash marker in history as unsquashed.

**Two subjects are not judged at all.**
A generated merge subject is exempt while a merge is in progress, read from `MERGE_HEAD`.
A commit whose staged paths are all `[object] paths` is exempt, as `lint --commits` exempts it.

**The MCP tool `check_subject` reads the repository the same way.**
Its contract is unchanged, and its `violations` now agree with `--check` on every subject above.
`recognized` still says only whether `verb` is in the vocabulary.
So a wrapped or exempt subject can read `recognized: false` with no violations; `violations` is the verdict.

See [the CLI reference](cli-reference.md).

### A git worktree reads the main checkout's index

**`retrieve` in a worktree answers by vector search (#1517).** `.yidam/index/` is gitignored,
so a `git worktree add` checkout had no index and answered every `retrieve` by keyword. A
worktree with no index of its own now reads the main worktree's. It does so only when that
index was built at the branch's HEAD or an ancestor of it. No file you author moves.

An index built on a commit the branch does not contain is refused, and `retrieve` degrades
under `no_index` as before. This happens when the main checkout rebuilds after the baseline
moves. `yidam doctor` names the refused commit. Merge the baseline, or run `yidam index-build`
in the worktree. A worktree's own index always wins.

**The MCP contract is 0.37.0.** The `corpus` capability block and every `retrieve` response
carry `index_source`: `local`, `shared`, `remote`, or null. On `retrieve` it is null whenever
`degraded` is true. `index-status --format json` gains `index_source` and `index_path`.

`export`, `bundle` and `index-push` still package only a worktree's own index.

### `retrieve` answers by keyword when the model cannot load

**A missing model no longer fails the call (#1516).** Before, `retrieve` returned an error when
the embedding model was neither cached nor downloadable. It now answers by keyword search.
`degraded_reason` is the new value `model_unavailable`. The MCP contract is 0.36.0.

A client that switches on `degraded_reason` should handle the new value. It describes a call,
as `remote_unavailable` does. The server retries the load on every search.

**The model cache moved to the corpus root.** It was `.fastembed_cache` under the working
directory. It is now `.fastembed_cache` under the corpus root, unless `[index] cache_dir` or
`$FASTEMBED_CACHE_DIR` names another place. A server started from another directory read the
wrong cache and downloaded the model again. If your model sits elsewhere, set the key:

```toml
[index]
cache_dir = "/srv/models"
```

**Seed the cache offline with `yidam model fetch --from <dir>`.** Copy a cache from a machine
that can download, then pass it. The command copies the files and checks the model loads.

The download still uses rustls with the bundled Mozilla roots. A gateway that re-signs TLS with
a private root still fails it. Seed the cache instead.

### `doctor` dates its offers, and a decline names its record

**`doctor` separates an offer from a defect (#1512, RFC-0066).** An offer is something a
release added since you adopted yidam. An undecided offer warns and names that release.
A declined one does not warn, so `--strict` passes it.

**`[doctor.declined]` declines an offer by its id, naming a decision record.** The ids are
offer ids, not check ids. A declined offer reads `declined`, and the report counts it.

```toml
[doctor.declined]
routes = "agents-by-hand"
```

A key naming no offer is listed under `unknown_declines`, and `--strict` fails on it.

**`[schema] owner = "repository"` says this repository writes `.yidam/schemas/`.** `yidam schema`
then writes nothing, and `--force` refuses. The `cli/v0.17.0` note (#1057) was wrong for such a repository.
It said to run `--force`, which replaces your schemas with the generic ones. A guard task
around `mise run schema` is no longer needed.

**`expire_after` in `.yidam/lint-baseline.yml` now wants a record.** Write one in
`.yidam/decisions/` stating the same `expire_after` in its frontmatter. Name it as
`expire_record`, and nothing else is owed. Without one, `lint` prints a warning. A record
stating another number fails the ratchet.

**`--bless` keeps the baseline's argument block, and each entry's `note:`.** You no longer restore
them by hand after a bless.

### A pin names its release, and `due` counts the releases since

**`.yidam.toml` gains a sixth field, `release` (#1511, RFC-0065).** It names the `cli/vX.Y.Z`
release the pin installs. `cli` still names the binary that wrote the file, which is often not
that one. Your next `mise run yidam-vendor-update` writes the field, and nothing else is owed.

**`template` reads differently after that re-vendor.** It names the nearest template tag and the
commits past it, as `v0.13.0+6`. It read `untagged` whenever the pin was not on a tag.

**`yidam due` has an eighth clock, `template`, and it reads the network.** It makes one bounded
`git ls-remote` against the pin's `origin` and counts newer releases. An origin it cannot reach
reads `undeclared` until you set an interval and `unmeasurable` after, so no exit code changes.
Declining the clock skips the read. Declare an interval to make it come due:

```toml
[due]
template_after = 1
```

A repository with no `.yidam.toml` reports no `template` row. A consumer that counted seven
clocks now sees eight wherever there is a pin.

### A generated corpus can declare itself a projection

**A corpus written by a program can now say so in `.yidam/config.toml` (#1510).**

Add a `[corpus]` table with `mode = "projection"` and `generated_by`, naming the producer.
The producer also writes `.yidam/corpus/corpus.toml` with an `id` on every run.
That id names the corpus in RDF subjects and vector keys, in place of the genesis hash.
Keep the id stable across runs, since a new id re-keys everything published.

In a projection, commands that write the corpus refuse and name the producer.
`doctor` skips its vendoring checks, and `status` reports `mode` and no genesis date.

Two changes apply to every corpus.
A class may declare `outgoing: optional` to exempt its instances from `orphan-out`.
Every command that reads a corpus takes `--root`, and `YIDAM_ROOT` names one when `--root` does not.

Nothing is owed by an authored corpus. See [RFC-0064](rfcs/0064-a-projected-corpus.md).

### tonpa pins a dependency's export, and `derive check` reads it at that pin

**A pinned path dependency may declare `export = "<file>"` (#1508, RFC-0063).**

`tonpa add <path>@<rev> --export <file>` reads the file at the pin.
It unpacks it to `.yidam/tonpa/<name>/export/` and hashes it in the lock.
It is refused when the corpus moved after the commit that last wrote the file.
With an export, `tonpa update` moves to the commit on HEAD's history that last wrote it.
`tonpa verify` fails an export the lock does not hash, and `tonpa install` hashes it.

**`query --dependency <name>` answers from a pinned path dependency at its locked commit.**

It reads exactly as `--root <path> --at <rev>` does, both taken from tonpa.

**`[[derive.records]]` holds a JSON file's span records as citations.**

Each record's node must resolve, and its span must be in the node's file.
Its governing quote must sit in one paragraph that carries a standing tag.
A pointer, or a mapping, matching nothing is `derive-record-unmatched`, an error.
See [Configuration](configuration.md#derive-records) for the mapping's keys.

**`[derive]` now refuses unknown keys.**

A misspelt key under `[derive]` fails every command that reads the config.
Fix the key, or remove it.

**`derive check --format json` gains `records`, the number of records matched.**

Hold it above zero in CI, so an older CLI that reads no records fails.
It is `0` with no mappings, and no other output changes.

### kuten check reads the corpus register

**`kuten check` and `practice` leave out a commit touching only `[object] paths` (#1507, RFC-0062).**

They read the same population `lint --commits` already reads.
`cohort` still counts every authored commit.
A corpus with no object declared reads exactly as before.
A path under `.yidam/` is corpus whatever the globs say.

**The verdict names what it left out.**

A line reads `register: 1432 object-only commit(s) left out ([object] paths)`.
The same line goes on to the unscoped phase and off-vocabulary shares.
The `--json` measurement gains four `object_only_` counts, each 0 with no object.

**A `PRACTICE.md` REGEN block may go stale.**

Its figures now count the scoped population, so run `yidam regen` once.
See [RFC-0062](rfcs/0062-kuten-reads-the-corpus-register.md) for the measurement behind the change.

### An open claim may say the record cannot answer it

**Write `[open — unanswerable: <reason>]` on an open claim the record cannot answer (#1506, RFC-0061).**

The reason is one of three: `not in the public record`, `out of scope` or `superseded`.
The claim stays open, listed and counted.
See [RFC-0061](rfcs/0061-unanswerable-open-claims.md) for why the list is closed.

**The questions clock in `due` stops counting a node once every open claim on it is marked.**

A marked question is named beside the count, as in `2 open, 1 unanswerable`.
With none marked, every `due` line reads exactly as before.
`status` names the count beside its open questions, and `--json` gains `unanswerable`.

**`open_questions` gains `unanswerable` and `reasons` (MCP contract 0.35.0).**

An entry whose every open claim is marked carries `unanswerable`, its first reason.
An entry with at least one marked carries `reasons`, every marked claim's reason.
Both are absent on a plain entry.

**`claim-tag-malformed` names two misuses of the form.**

A reason outside the three reads as a plain `[open]` and stays owed.
The word on a claim that is not open is no claim at all.
No corpus wrote the form before this, so no existing output changes.

### A long node is indexed as passages

**`index-build` now splits a long node's text into passages of at most 1,200 characters (#1505).**

Each passage is embedded on its own, so a phrase deep in a long node is findable again.
A node that fits in one passage is one row, exactly as before.
A search returns a node once, with the passage that scored best.
See [RFC-0060](rfcs/0060-embed-passages.md) for how the text is split.

**Rebuild the index with `yidam index-build`.**

The witness in `embed.config.json` now reads `format_version: "2"` and records its `passages`.
An index built before this keeps working, with every row read as passage 0.
`yidam doctor` reports such an index as stale and names `index-build`.
This release refuses an index whose `format_version` it does not know.

**Move the producer and every consumer of a shared remote index together.**

A rebuilt remote index keys a passage as `path#n`.
An older pin cannot resolve those keys, and several passages of one node can fill its results.
A consumer on this release refuses the older witness, so the mismatch is never silent here.

**`retrieve` gains `passage` (MCP contract 0.34.0).**

A vector result's `text` is the passage that scored, and `passage` numbers it from 0.
`k` counts nodes, not passages.
Keyword search and an index built before this answer 0.

**`index-status` gains `row_count`.**

`node_count` still counts distinct nodes, and `row_count` counts the passages they were split into.
An index built before this reports its `node_count` as its `row_count`, one row per node.

**`export-sqlite` writes one row per passage, with a `passage` column.**

A `vec0` query returns rows, so group by `path` to get one answer per node.
[Domain computers](domain-computer.md) shows the query.

**One new check, `node-too-many-passages`, warns on a node past 32 passages.**

That is about 38,000 characters of composed text, in any class.
The finding names the passage and character counts and suggests where the node splits.
This release is a minor bump.

### A table is a catalog entry that declares its columns

**A `dataset` entry may now declare its table with `columns:` and `key:` (#1504, RFC-0059).**

The entry's one `file` location must name a tracked `.tsv` or `.csv`.
Each column takes a `name` and a `type`: `string`, `number`, `date` or `ref`.
A column may also take `required`, `unit` and `values`, as a list property's `fields:` do.

```yaml
type: dataset
location:
  - kind: file
    value: data/sos-receipts.tsv
columns:
  - { name: report_id, type: string }
  - { name: line, type: number }
  - { name: amount, type: number, unit: USD }
key: [report_id, line]
```

**Three new checks read a declared table.**

`table-declaration-invalid` is an Error on a declaration that cannot be held to.
`table-shape` is an Error on a file that departs from its declaration.
`table-ref-unresolved` is a warning on a `ref` cell that names no node.
An entry outside `type: dataset` that carries `columns:` or `key:` is not read for either.
A `dataset` entry already using `columns:` for something else is reported by the first check.

**`yidam run` checks a declared table before it reads one and after it writes one.**

A failing read stops the step before it starts.
A failing write fails the run, and nothing is committed.
An undeclared table is read as before.

**The kit gains `table(path)` in Python and Rust.**

It reads a declared table into rows typed by its columns.
`yidam run` names the declarations in `$YIDAM_TABLES`, and the receipt records their digest.
An older pin sets no `$YIDAM_TABLES`, so `table()` refuses there; update the pin first.

**A markdown link may cite one row, as `sos-receipts.md#row=OH-2025-88412,3`.**

The fragment holds the key's values in `key:` order, joined by `,`.
`broken-prose-link` reports a key no row holds, or the wrong number of values.
An older pin reads the fragment as a heading anchor, and the link still cites the entry.
This release is a minor bump.

### A signal quoted in prose is a block that regen refreshes

**A new REGEN generator, `yidam signal`, writes one computed signal into prose (#1503, RFC-0058).**

In a node file, `yidam signal <name>` reads the node's own row.
Anywhere else, `yidam signal <node-ref> <name>` names the node first.
Three modifiers shape a number: `places=N`, `percent` and `grouped`.

```yaml
description: |
  Travels as <!-- REGEN: yidam signal travels_as -->open<!-- /REGEN --> below the impoundment.
```

**REGEN is now read in node files, inline blocks only.**

`regen --check`, `unclaimed` and `malformed-regen-block` all read `.yidam/corpus/` node files.
No node file held a REGEN block when this shipped, so no output changes until one is written.
`yidam run` refreshes every signal block in its `compute:` commit.
`yidam count` refreshes an inline count block in a node file too.
A write that would leave a node file unreadable as YAML is refused, and the file is kept.

**Readers strip the markers from node prose.**

`embed`, `export` and `lint`'s prose checks read a block's body and never its tags.
An older pin indexes the tags as prose without saying so.
That is why this release is a major bump.
Update the pin before writing the first block.

A corpus adopts the block by wrapping a quoted value in one whose body is that value.
The first `regen --check` passes, because nothing moved.

### A paragraph can be ruled not a refusal, and a corpus can ask to be asked

**A node may now declare `not_refusals:` beside `refuses:` (#1502, RFC-0057).**

Each entry's `span` quotes a paragraph a person ruled declines nothing.
`derive check` no longer proposes that paragraph as `derive-refusal-candidate`.
Neither list is read as the node's prose.

**`refusal-span-drift` now reports four more errors.**

It fails a drifted `not_refusals:` span, as it fails a drifted `refuses:` span.
It fails a span on either list that crosses a blank line.
It fails a span found in more than one paragraph.
It fails a paragraph that holds a span from each list.
No corpus declared a refusal when this shipped, so no existing corpus should see these.

**A new Info check, `refusal-undeclared`, runs only where a corpus asks.**

To turn it on, add this block to `.yidam/corpus/universal.yml`.

```yaml
refusals:
  propose: true
```

It names each paragraph that reads like a refusal and that neither list rules on.
It never gates, because about four in ten of the paragraphs it names are not refusals.

A corpus that keeps a refusal ledger can move it into its nodes.
Each `refusal` row becomes a `refuses:` entry, and each `not-a-refusal` row a `not_refusals:` entry.
An older pin reads `not_refusals:` strings as prose, so update the pin in the same commit.

### A run reads what a step wrote, and a kit writes it

**`yidam run` now refuses a step whose output would not read (#1501).**

Every `.yml`, `.yaml` and `.json` output must parse. The refusal quotes the failing line.
A file directly under `.yidam/computed/` must pass the rules `yidam doctor` applies to signal tables.
A computed `.yaml` is refused, because only `.yml` is read there.
Nothing is committed when a step is refused.

A step that already lands a parseable table is unaffected.
A report artifact, such as a TSV or a nested file, keeps every form it has.

**The prelude now ships a calculator kit under `.vendor/prelude/kit/`.**

It reads `$YIDAM_GRAPH` and writes a signal table, in Python or in Rust.
Add `.yidam/.vendor/prelude/kit/**` to a step's `reads` to import it.
See [the CLI reference](cli-reference.md).

### The watch ledger moves to its own branch

**`watch.yml` now commits its rows to a `yidam/watch` branch, not the default branch (#1500, RFC-0055).**

A quiet month was thirty heartbeat commits in a history every reader counts.
The ledger keeps its path and format, on an orphan branch that holds nothing else.
The `watch` job in `ci.yml` fetches it from there and reads it with the same gate.
The round's guard is stricter: the checkout may hold no change at all.

**What changes for you: nothing, unless your watch is armed.**
Copy both workflows from `sadhana/github/workflows/` and move the ledger in the same change:

```bash
git show HEAD:.github/watch/heartbeats.tsv > "$TMPDIR/heartbeats.tsv"
git switch --orphan yidam/watch
mkdir -p .github/watch && cp "$TMPDIR/heartbeats.tsv" .github/watch/heartbeats.tsv
git add .github/watch/heartbeats.tsv
git commit -m "establish: the watch ledger, moved off main"
git push origin yidam/watch
git switch -
git rm .github/watch/heartbeats.tsv
```

Then commit the deletion with the two workflows.
A ledger left on the default branch fails the gate, and the failure prints these commands.
Old watch commits stay in history; only new rounds go to the branch.

A watch of your own, with a gate that compiles its ledger in, can read it from `origin/yidam/watch` instead.

### REGEN refreshes ride in the commit that caused them

**`settle --merge`, `yidam run` and a new `yidam regen --fold` stop writing separate `regen:` commits (#1499).**

`settle --merge` writes the refreshed blocks into the merge, and `merged.regen` is always null.
Each `compute:` commit from `yidam run` carries the blocks it made stale.
`yidam regen --fold` amends the blocks into an unpushed HEAD, with a `Regen:` trailer.
The practice block now reads the history before the commit carrying it, so one reading shifts by one commit.

Run `yidam regen --check` after upgrading. Fold any stale block, or commit it with `--commit`.
See [RFC-0054](rfcs/0054-fold-derived-commits.md).

### A catalog entry no longer lists what cites it

**Run `yidam migrate --dry-run used-by`, then `yidam migrate used-by` (#1498, RFC-0053).**

It deletes every `used-by:` block from the catalog. `catalog-audit` still reports the citers as `cited_by`.
Read the names it says the list held and nothing cites. Each one is a stale name or a missing citation.
The migration writes nothing to git. Commit the change under the `migrate:` subject it prints.

`catalog-used-by-drift` is gone. `catalog-used-by-declared` warns on an entry that still declares a list.

`catalog-reconcile` is retired and leaves the built-in cluster steps. It writes nothing and exits 0.
Its report keeps `reconciled`, always empty. The next release removes the command.

`propose withdraw` no longer edits a catalog entry. In `catalog-audit`, `drift` is always null.

### A re-run that reproduces its receipt writes a note, not a commit

**`yidam run` no longer commits a receipt-only change when a re-run writes the outputs it already committed (#1497, RFC-0052).**

It appends a line to a note on the committed receipt, in `refs/notes/yidam-runs`, and the branch does not move.
A step whose input moved and whose answer did not is then fresh on the next run.
The JSON run report gains `noted` on each step. It is null when no note was written.

Notes are not shared by default. To share them, fetch the ref, merge with `cat_sort_uniq`, and push it.
`yidam doctor` warns when a clone holds notes no remote fetches. A new check, `run-output-stamps-input-commit`, warns about an output that contains its own input commit.

### A coverage universe can be narrowed, and its class scoped

**`[[due.coverage]]` takes two optional keys (#1495).** A table without them reads as before.

**`matches` filters a mixed list.** Point the clock at the published list itself, not at a copy
your fetcher filtered. Identifiers the pattern rejects are outside the universe. The detail
counts them:

```toml
matches = '^(HB|SB|HJR|SJR)\b'
```

**`scope` handles identifiers that repeat across periods.** Only an instance carrying the edge
covers a member. Declare one table per period:

```toml
scope = { relationship = "introduced-in", target = "general-assembly/136th-general-assembly.yml" }
```

If you added a property unique across periods only to suit the clock, `scope` replaces it.

### The kuten profile gives the right reason for an empty `thresholds`

**`KUTEN.md` no longer says escalation arrives as a policy override (#1361).** `escalate_after` is
this corpus's own `[lint]` setting in `config.toml`. A kuten still proposes no threshold. Only
the stated reason changed, so a re-vendor shows a three-line diff and changes no behaviour.

## cli/v0.26.0

### `due` reports a seventh clock, for what a corpus lacks

**`yidam due` and `yidam cycle` now report seven clocks (#1491).** The new one is `coverage`. It
stays `undeclared` until you declare a `[[due.coverage]]` universe, so no exit code changes. A
consumer that counted the clocks, or listed their ids, sees one more.

**If your corpus tracks a published list, declare it.** A session's bills and a body's meetings
are lists. Name the catalog entry that holds the list, how to read it, and the class that
should cover it. `select` takes a JSON path, and `column` takes a CSV header:

```toml
[[due.coverage]]
source = "lis-136-legislation-list"
select = "$.items[*].number"
class = "bill"
property = "number"
```

`due` then counts the members no instance carries, and `--format json` names each one. A list
past its TTL, or an empty one, cannot vouch for a zero gap. The clock reads `unmeasurable` there,
not `ok`.

### The MCP `open_questions` tool lists asks

`open_questions` over MCP now returns `asks` beside `open_questions` (#1486).
It is the same list `open-questions --format json` gives.
An ask is an open question to a dependency, kept under `.yidam/asks/<package>/`.
It is never counted among `open_questions`.

The MCP contract is now 0.33.0, and `asks` is required.
A server that has no asks sends `[]`.
Treat a missing `asks` as an older server, not as an empty list.

### `due` reports a sixth clock, and questions to another corpus have a home

**`yidam due` and `yidam cycle` now report six clocks (#1467).** The new one is `asks`. It stays
`undeclared` until you set `[due] asks_after`, so no exit code changes. A consumer that counted
the clocks, or listed their ids, sees one more.

**A question for a corpus you depend on now goes in `.yidam/asks/<package>/`.** You may have
kept such questions by hand, as a folder of drafts or a README table. Move each into its own file
there, with `pin:` and `status:` frontmatter. `lint` checks the header, and `due` tells you when
the dependency has moved past an open ask's pin. The format is in `agent-conduct.md`, under "When you
have a question for a corpus you depend on." `open-questions --format json` gains an `asks` array
beside `open_questions`.

## cli/v0.25.0

### A coined property type is now reported

**`property-type-unknown` warns on a `type:` that nothing reads (#1391).** Its values were never checked.
Known types are `string`, `text`, `ref`, `date`, `number`, `claim`, `quotation` and `list`.
For entries that are records, declare a `list` with `fields:`.
The finding is a warning and does not gate.
