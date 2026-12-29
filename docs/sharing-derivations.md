# Sharing a derivation

*How one derived corpus is published, how another consumes it, and what changes — and
pointedly does not change — once it has.*

A yidam corpus is built by one repository's sangha, under one ontology, with one revision
history. Composition is what makes it useful to anyone else: a `.yiz` bundle leaves the
repository that built it and is read somewhere that did not.

That crossing is the whole subject of this document. Everything below is either a mechanism
for making it happen or a limit on what it is allowed to mean.

## Producer and consumer, side by side

| | Producer | Consumer |
|---|---|---|
| Declares intent | `.yidam/publishable` | `.yidam/tonpa.toml` |
| Runs | tag `v*` → `release.yml` | `yidam tonpa add`, `install`, `update` |
| Produces | `bundle.yiz` on a GitHub release | `.yidam/tonpa/<name>/`, `.yidam/tonpa/tonpa.lock` |
| Gate | the publish guard, then `graph-check` | `yidam tonpa verify` |

## What a bundle is

A `.yiz` file is a gzipped tar archive. It is a **corpus**, laid out the way the repository
that produced it lays out its own. So the code that reads an installed dependency is the code
that reads local instances. A change to instance parsing cannot apply to one and not the other.

```text
manifest.yml               provenance and counts
corpus/<name>.ont.yml      class schemas
corpus/<class>/<name>.yml  instances
skills/<name>.md           skills
decisions/<name>.yml       decision records
roles/<role>/<path>        every file of every role, but those with a dot-named part
index/corpus.md            rendered instance table
index/graph.md             graph integrity report
index/decisions.md         rendered decisions table
index/skills.md            rendered skills table
index/corpus.arrow         Arrow IPC, if an index was present
index/meta.json            vector index metadata, if an index was present
index/embed.config.json    embedding reproducibility contract, if an index was present
```

**A dot-named file in a role is left out.** That is a file such as `.DS_Store` or an editor's
`.role.toml.swp`, and every file below a directory such as `.cache/`. A fixture, judge, measure or
role that a consumer needs must have a name with no leading dot. A left-out fixture is not reported
to the bundle's consumer. A dependency pinned to a commit keeps the dot-named files that commit
holds.

`manifest.yml` carries `bundle_version`, `commit`, `genesis`, `genesis_hash`,
`generated_at`, `domain`, and counts of `classes`, `instances`, `skills` and `decisions`,
plus `vector_index_model` — which is `null` when the bundle carries no index. It carries
`public_base` only where the corpus declares one.

It carries `uncommitted: true` where `commit` does not hold what the bundle does. That is a class,
instance, skill, decision or role file with an edit that is not committed. A file that was never
committed counts, and so does one that was removed. `bundle` and `export` print a warning that
names the files, and `tonpa` prints one when it installs the bundle. Neither refuses. A bundle of a
clean tree does not have the field. Neither does one built before `cli/v0.37.0`, so its absence is
no promise.

**Sending such a bundle is refused.** `yidam vault push --bundle` refuses it, and so does `yidam
policy gate disclose/derived --kind bundle`, which `release.yml` runs before it publishes. Commit the
edits and build the bundle again. To send it as it is, pass `--allow-uncommitted` to either command.
A rule in `.yidam/policy/` does not accept one.

The field is what git reports, and that has limits.

- **Not seen:** an edit behind a symlinked `.yidam` or `.yidam/corpus`, or in a file marked
  `assume-unchanged` or `skip-worktree`. An uncommitted change to `public_base` is copied to the
  manifest and does not set the field. The vector index is not compared.
- **Not seen in a submodule:** a file that the submodule's own `.gitignore` covers, though the bundle
  packs it. Nor a submodule that was never checked out, as after a `git clone` without
  `--recurse-submodules`. Its directory is empty, so the bundle lacks those files and does not say
  so. Nor any edit in a submodule whose `.git` is missing.
- **Seen, though `commit` holds the same bytes:** an edit staged and then undone on disk. So is a
  change of file mode alone. So is a file still there after `git rm --cached`.
- **Seen whole:** a submodule or another repository inside the corpus. An edit that git reports
  there sets the field, whichever file it is in. The warning names the directory.

Each string is in double quotes, and escaped as JSON escapes one. So `domain` reads back as the
genesis subject has it. A `yidam` before `cli/v0.37.0` escaped nothing. Where the subject held a
`"` or a `\`, its manifest does not parse.

Two of those name the first commit, and they answer different questions. `genesis` is its
ISO date, so it can order two bundles. `genesis_hash` is its full SHA. It is the only field
that says *which corpus this is*. Two corpora created on one day share a date. No two share a
root commit. A name is chosen and can be changed; this cannot.

`genesis_hash` is `null` when the corpus has no first commit of its own. It is **absent**
from any bundle built before the field existed. Two cases give `null`. A tree with no commits
at all. And a corpus that is a *directory inside* a repository, rather than one itself. Git
answers such a directory with the enclosing repository. That repository's genesis names
something else, and is shared by every corpus nested in it. Absence means the corpus is unidentified. It never means
zero, and a reader must not substitute a placeholder. One constant would name every such
bundle alike. That is the confusion the field exists to prevent.

Note what is **not** in the list: no `sangha/`, no `catalog/`, no git history. A bundle
carries the corpus's claims, not the record of who settled them or what they were checked
against. That absence is load-bearing and the section on citation returns to it.

### The version contract

`bundle_version` is `"1"`. It is incremented **only on a breaking change**: removing a
field, renaming a field, changing a field's type, or removing a file from the archive
layout. Adding a field or a new archive entry is not breaking.

`yidam` refuses a bundle with any other `bundle_version`. The message names the value it read.
`tonpa` does not install such a bundle, and `serve --bundle` does not serve it.

`genesis_hash` is the first field added under that rule, and it shows where the rule stops.
Old readers are safe: they ignore what they do not recognise. New readers are not, because
they meet bundles written before the field existed. So the burden is theirs — every reader
of a manifest field must have an answer for its absence.

The obligation this places on a consumer is the usual one, and it is not optional: **ignore
unknown fields and unknown archive paths.** A consumer that fails on an unrecognized entry
converts every additive change into a breaking one. The version number then stops meaning
anything.

The authority for this is [`cmd/bundle.rs`](../yidam/cli/src/cmd/bundle.rs)'s
`render_bundle` doc comment, which is where the layout is actually defined. If this document
and that comment disagree, the comment is right and this document is stale.

## Publish a bundle

### 1. Opt in, in the repository

Create `.yidam/publishable`. Say in it **who may read this corpus and why that is
acceptable.**

The file is not a security control — anyone who can push a tag can add a file. It is a
statement of intent that lives in the repository and outlasts the person who made it.
Without it, `git tag v1 && git push --tags` would publish an entire corpus, and *"I did not
know the tag did that"* is not something anyone can take back after the first download.

### 2. Tag

`sadhana/github/workflows/release.yml` runs on `v*`. It also runs on `workflow_dispatch`,
which builds and guards without publishing — use it. **A publishing workflow nobody has ever
run is a workflow that gets debugged for the first time on the day it matters.**

The workflow fails closed at every step. A check that cannot establish that publishing is
safe refuses to publish.

1. **`.yidam/publishable` must exist.**
2. **No declared-private material may enter the bundle.** See below.
3. **`yidam graph-check` must pass.** Publishing a corpus that fails its own gate ships
   broken edges to every consumer, where they read as the producer's claims.
4. **`yidam export --format bundle`** builds the bundle.
5. **The bundle must not say `uncommitted: true`.** The workflow asks `yidam policy gate
   disclose/derived --kind bundle` again, now that there is a bundle to read. To publish one on
   purpose, add `--allow-uncommitted` to that line of your `release.yml`. This step also asks your
   own `disclose/derived` rule, even where there is no `.yidam/private-paths`.
6. **The bundle is attached to the release as `bundle.yiz`** — that exact name, because that is
   what the consumer resolves.

### The privacy guard, and why it is not ci.yml's

`ci.yml` already has a privacy job. The release guard is stricter, and the difference is the
point:

> `ci.yml` protects material that sits **in** the repository, and permits declared-private
> material as long as the repository is private. That is the right rule for a checkout and
> the wrong one for an artifact. **The artifact outlives the access.**

So `.yidam/private-paths` is read again at release time, against the directories that actually
enter a bundle. A match fails the release *whether or not the repository is private*. Private
material inside a published bundle is one download away from anywhere.

Five of those directories the archive carries as files: `.yidam/corpus`, `.yidam/skills`,
`.yidam/decisions`, `.yidam/roles` and `.yidam/index`. The sixth is `.yidam/catalog`, and it is
not obvious — **no catalog file is in a bundle at all.** A bundle carries `index/corpus.arrow`,
and that index has a `text` column. The embedding step composes that text from the catalog as
well as the corpus. So a private catalog entry's prose ships inside the archive while no catalog
file does.

There is one list, in the binary that packs the archive. The workflow keeps no copy. It runs
`yidam policy gate disclose/derived --kind bundle`, which reads the list that `yidam vault push
--bundle` and `yidam export` read. A test packs a bundle and fails if the list differs from what
came out.

**Declaring the bundle itself refuses too.** A line that is exactly `.yidam/bundle.yiz` refuses
`--kind bundle` and `yidam vault push --bundle`, whether or not the file is there. A release asks
before it builds one, so it stops at the guard. Any other declared path counts only where it holds
something, so you can declare a directory before you fill it. To publish the bundle, take the line
out. A rule of your own in `.yidam/policy/disclose/derived.rego` decides this in place of ours.

### Two audiences are two repositories

`.yidam/private-paths` names what must not leave. It does not name what may. So every command
that publishes refuses the whole artifact when a declared path covers part of it. The refusal
names the path, and nothing is written.

| Command | Refuses when a declared path covers |
|---|---|
| `yidam export --format bundle` or `web`, `yidam bundle` | `.yidam/corpus`, `catalog`, `skills`, `decisions`, `roles` or `index` |
| `yidam export --format sqlite`, `yidam index push` | `.yidam/corpus`, `catalog` or `index` |
| `yidam export --format warehouse` or `textql` | `.yidam/corpus`, `catalog` or `warehouse` |
| `yidam export --format rdf` | `.yidam/corpus` or `config.toml` |
| `yidam export --format graphml` or `llms` | `.yidam/corpus` |
| `yidam serve --mcp --http`, off loopback or with `--oauth` | `.yidam/corpus`, `catalog`, `skills`, `decisions`, `index`, `asks` or `sources`, or the corpus of a `path` dependency |
| `yidam cluster pin`, `step`, `gather` and `land` | anything git tracks |

No command leaves the private part out and publishes the rest. A node's label is also in the
index of `.yidam/corpus/README.md`. Its text is also in the vector index, and in git history.

**To serve two audiences, keep two repositories.** Put what anyone may read in one, and publish
it. Put the rest in another, and have that one depend on the first:

```sh
# in the private repository
yidam tonpa add org/public-corpus
```

The dependency runs one way. The private corpus cites the public one, and the public one never
names the private one. Publish from the public repository only.

Some reads are not publication, and none of them refuses. `query`, `pack`, `show` and `retrieve`
answer the person who holds the checkout. So does `yidam serve` over stdio or on loopback.

- **An export for your own use refuses too.** The command cannot tell who will read the file.
- **A line that is not a path refuses**, and is quoted. `../x`, `/x`, `x/*` and `x # why` are
  examples. So does a file that cannot be read. An absent or empty file declares nothing.
  `yidam vault push` and `yidam policy gate` read the file the same way.
- **A `.yiz` carries no declaration.** `yidam serve --bundle` cannot check one, so the check is
  made when the bundle is written. A bundle `yidam cluster pin` made is a branch, and is checked.
- **A repository can state its own rule** in `.yidam/policy/disclose/derived.rego`. All of these
  commands ask it, as `yidam vault push` does.

### Let others cite your nodes

A corpus that installs yours can link each of your nodes to your own site. ChatGPT gets that
link through [the `openai` profile](mcp-server.md#as-two-tools-for-chatgpt-deep-research). Without
a base, your nodes are left out of its `search`.

1. Publish a web export of the corpus. `yidam export --format web` writes one.
2. Declare its address in `.yidam/config.toml`, above the first section header, and commit it:

   ```toml
   public_base = "https://corpus.example.org"
   ```

3. Publish a new bundle. `bundle` copies the address into `manifest.yml`.
4. Ask each consumer to run `yidam tonpa update <name>`.

The address must be an absolute `http` or `https` URL. It may have a path, and no user name, query
or fragment. `bundle` and `export` warn where they cannot use it, and the bundle carries none.

A consumer gets the address of the revision they pinned. **If your site moves, keep the old address
answering.** A consumer's links change only when they update. A consumer who installs you by a live
path gets no address. One who pins a path gets it from the pinned commit. They get none if you keep
part of what a site is made from private.

A base makes nothing public. The site decides who may read a page.

### An index is opt-in, by omission

`export --format bundle` includes a vector index **only when one is already built and
committed**, so publishing never builds one.
A corpus is useful to a consumer without an index. Requiring the ML stack in order to publish
would put sharing behind a toolchain nobody needs to read Markdown.

## Consume a bundle

`tonpa` is in the CLI's default feature set, so every published binary carries it.

### Fetched dependencies

```sh
yidam tonpa add org/repo          # → the latest release's tag, then as below
yidam tonpa add org/repo@v1.2.0   # → releases/download/v1.2.0/bundle.yiz
yidam tonpa add https://…/bundle.yiz
```

`org/repo` reads the latest release's tag and declares the dependency at it. The
`releases/latest` address serves new bytes after every release, so it is never locked.
`YIDAM_GITHUB_URL` names another host, such as GitHub Enterprise.

`add` writes the declaration to `.yidam/tonpa.toml`, fetches the bundle, records its
`sha256` in `.yidam/tonpa/tonpa.lock`, and unpacks it to `.yidam/tonpa/<name>/`. **Commit
both files.** The unpacked directory is a build product; the declaration and the lock are
the record. The derived `.gitignore` ignores `.yidam/tonpa/*/` and keeps the lock. `yidam lint`
does not read the unpacked prose: its links resolve in the corpus it came from, not here.

| Command | Answers |
|---|---|
| `tonpa status` | Is each declared dependency installed, locked, and intact? |
| `tonpa list` | What is installed — node counts, embedding model, genesis date |
| `tonpa verify` | Do the installed bundles still hash to what the lock says? Does each pin declare the `public_base` the lock records? Nonzero if not |
| `tonpa install` | Bring the tree into agreement with the lock, fetching at the pinned hash |
| `tonpa update [name]` | Re-fetch at the *latest* bundle and move the pin. An `org/repo` dependency moves to the latest release, whatever `tag` it declares |
| `tonpa remove <name>` | Drop the declaration, the lock entry, and the files |

The distinction that matters is `install` versus `update`. **`install` fetches at the hash
in the lock; `update` fetches whatever is published now and rewrites the lock.** A CI job
runs `install` and `verify`. A person decides to `update`.

The lock also records the `public_base` a dependency declares, if it declares one. A lock written by
an older `yidam` has none. `install` and `update` add it from the copy already installed, once, and
print the line. An entry with no base does not change.

The lock records `uncommitted = true`, beside `commit`, for a bundle whose manifest says so. The
locked commit then does not hold all of what is installed. The field is absent for any other
bundle. A lock written before `cli/v0.37.0` does not have it, and still reads. `install` and
`update` add it from the bundle already installed, and print the line.

A fetched dependency is **stale by construction**: it is whatever was published, until
someone updates it. That is not a defect. It is the only property that makes a consumer's
build reproducible when the producer's corpus is under active revision.

### Path dependencies

[See how a pin works](across-repositories.md) or [compare two rule corpora](walkthroughs/two-ceilings-over-one-inventory.md).

A sibling repository, read where it sits:

```sh
yidam tonpa add ../sibling-corpus
```

Nothing is fetched, hashed, or locked — **hashing a working tree that changes under you records
nothing.** `tonpa status` reports it as `[linked]` and unpinned. `install` skips it, and
`update` declines it and says why.

This is the only form that supports a development loop. An edit in the producer is visible in
the consumer without cutting a release. That is how you find out whether the ontologies
actually meet, before either side commits to a version.

A name declared as a path dependency **wins over an unpacked bundle of the same name**. The
path form is the one someone is actively editing. Silently preferring a stale unpacked copy
would make an edit appear to have no effect. That is the one failure a development loop must
not have.

### Pinned path dependencies

A sibling repository, read **at a commit**:

```sh
yidam tonpa add ../sibling-corpus@6ca345d
```

This is for siblings with no releases that you still need to read reproducibly. `add` resolves
the commit to its full SHA and records it as `rev` in `.yidam/tonpa.toml`. It reads the corpus
out of the sibling's git objects at that commit. The working tree is never read. The corpus is
written to `.yidam/tonpa/<name>/`, where a fetched bundle would unpack.

The lock records the commit as the entry's identity. Its `sha256` is a digest of the corpus
files, not of an archive. `verify` and `doctor` check that digest against the files on disk.

| Command | On a pinned path |
|---|---|
| `tonpa install` | Writes the corpus back from the sibling at the locked commit |
| `tonpa update [name]` | Moves the pin to the sibling's `HEAD`, in the declaration and the lock |
| `tonpa status` | `[ok]`, `[not installed]`, `[hash mismatch]`, or `[pin moved]` |

`install` reads the sibling checkout when it is on this machine. A missing sibling fails that
dependency and not the others, unless the declaration names a remote.

#### In CI, where there is no sibling

The copy under `.yidam/tonpa/` is ignored by git, so a CI runner has the lock and no corpus.
Name a git remote that holds the commit:

```sh
yidam tonpa add ../sibling-corpus@6ca345d --remote https://github.com/someone/sibling-corpus
```

That writes `remote = "…"` beside `rev` in `.yidam/tonpa.toml`. `install` still reads the
sibling whenever it is there. When it is not, `install` fetches the locked commit from the
remote. It checks the corpus against the lock's digest, as it does for a sibling. The scaffolded
`ci.yml` runs `yidam tonpa install` before its gates.

A remote is an `https://`, `ssh://` or `file://` git URL. It must be the repository whose top
level is the sibling. Without a remote, a `cites:` into the dependency fails lint in CI.
A private remote needs a token, as [private dependencies](#private-dependencies) describes.

### Private dependencies

Set `YIDAM_TONPA_TOKEN` to a token that can read the dependency. `add`, `install` and `update`
read it. Nothing is written to `tonpa.toml` or the lock, and the token is never printed.

| Declared as | What the token does |
|---|---|
| `url` | Sent as a bearer token to that address |
| `github`, as `org/repo` | The release is read through the GitHub API, and the bundle is downloaded from the asset it names |
| a pinned path with an `https://` remote | Given to git as the password for that remote's host |

The token goes to the host asked, and never to a host that request redirects to. An `ssh://`
remote uses your ssh keys and ignores the token.

Two dependencies on hosts that share no token each take their own variable. It is
`YIDAM_TONPA_TOKEN_<NAME>`, with the name in capitals and every other character an underscore.
`org/up-stream` reads `YIDAM_TONPA_TOKEN_ORG_UP_STREAM`. It wins over the shared one.

In CI, add a repository secret named `YIDAM_TONPA_TOKEN`. The scaffolded `ci.yml` hands it to
`yidam tonpa install`. A pull request from a fork is given no secrets, so the step fails there.
For GitHub, a fine-grained token with read access to the dependency's contents is enough.

`yidam query --dependency <name>` answers from the sibling at its locked commit. It reads as
`--root <path> --at <rev>` does, both taken from the declaration and the lock.

### A pinned export

A sibling that computes over its corpus can commit the result, such as a JSON pack. Declare it
on the pin, and it is read at that commit too
([RFC-0063](rfcs/0063-tonpa-pins-an-export.md)):

```sh
yidam tonpa add ../sibling-corpus@6ca345d --export .yidam/computed/pack.json
```

The file is unpacked to `.yidam/tonpa/<name>/export/` and hashed in the lock as
`export_sha256`. `verify` re-hashes it. The commit that last wrote the export must have the
corpus that the pin has. Otherwise `add`, `install` and `update` refuse and name both commits,
because the export was computed from an older corpus. With an export, `update` moves the pin to
the commit on `HEAD`'s history that last wrote it.

[`[derive] records`](configuration.md#derive-records) holds the spans the export quotes against
the corpus at the pin.

## What changes once a dependency is installed

[Trace a citation across repositories](across-repositories.md) or [compare three corpora through one role](walkthroughs/one-role-over-many-corpora.md).

Deliberately narrow: **readable and searchable, never an edge target.**

**Retrieval spans dependencies, on both arms.** `serve --mcp`'s `retrieve` and
`yidam retrieve` return a dependency's nodes alongside local ones. Each result carries an
`origin` field: the package name for a dependency's node, and `null` for a local one. `null`
rather than absent, so a client testing the key never has to distinguish "this node is local"
from "this server is old and never said."

Keyword search reads every installed dependency's nodes as it reads this corpus's.
`yidam embed` writes one record for each of them under `.yidam/embeddings/_tonpa/<pkg>/`, and
`yidam index build` writes their rows to `.yidam/index/tonpa.arrow`, beside `corpus.arrow`.
The text of each is composed under the dependency's own `ontology.yml` and class
declarations. Its keyword row is read under the same ones. Where both arms find a node they fuse
into one result.

The index learns of a dependency at the next `yidam embed && yidam index build`. One installed
since the last build answers on the keyword arm alone until then. One removed stops answering
at once. A row is searched only while its package is installed, whatever the index still holds.
`yidam index status`, `yidam status` and `yidam doctor` name each dependency the index does not
hold as installed (#2349). `embed` stamps a fetched dependency's records with its digest in
`tonpa.lock`. `index build` records them in `.yidam/index/tonpa.json`. A digest that differs from
the lock's is behind. A live path dependency has no digest. It is behind when a file under its
corpus was written after the build. `yidam retrieve` adds a stale notice for each such dependency
whose row it shows.

**`[index] merge_imported_index = false` keeps the index to this corpus.**
[It is set in `tonpa.toml`](configuration.md#yidamtonpatoml). `embed` then writes
no dependency records and removes the ones it wrote before. `retrieve` stops ranking the
rows an index already holds, without waiting for a rebuild. Keyword search still spans the
dependencies.

**What is published is this corpus's alone.** `yidam bundle`, `yidam index push` and
`yidam export --format sqlite` read `corpus.arrow` and never `tonpa.arrow`. A bundle does not
redistribute a dependency's text, and a remote index holds none of its rows. So a corpus with
`[index.remote]` declared ranks its own rows by meaning, and no dependency's.
`yidam vault push --index` stores the index directory whole, dependency rows included. A
vault restores this repository's own build to another checkout of it, and is not a release.

**A `where` is asked of each corpus in that corpus's own terms.** A predicate over a property
is checked against the dependency's ontology for the dependency's rows. A dependency that
does not declare the property contributes no row, on either arm.

**A shared vector index is a different reach, and it is not this one.** Several corpora may
push to one remote index, and `retrieve`'s `corpora` argument searches across them (#835).
That is not dependency spanning. A corpus sharing an index is not installed here. Its rows
carry a `corpus` field and an identifier, and `get_node` can fetch neither. Two reaches, two
sets of fields.

**An anchored `query --across` enters each corpus through its own rows.** `class~"text"`
enters a query by similarity, and under `--across` it is resolved once for each corpus
(#2348). `--anchor-k` counts per corpus. Without an index every corpus is entered by keyword.
A remote index holds no dependency's rows, so it refuses the query `anchor-across`. So does a
local index built before the dependency was installed.

**`covers --across` says which corpus has names for a question.** Plain `covers` reads one
vocabulary, this corpus and its installed nodes together. It does not say where a word was
found. With `--across`, each corpus keeps a vocabulary of its own. Every matched line then names
the corpora that matched it, with this corpus as `.`. The `spans` line lists the fewest corpora
that name every matched word. More than one corpus there means `query --across` is the next
call.

It reads the dependencies `query --across` reads, a live path dependency included. That one is
marked `(unpinned)`, because its words came from a working tree. With nothing installed it
answers for this corpus and says so. The MCP `covers` tool takes the same `across`.

**An empty query says which dependency holds the class.** `absence.elsewhere` lists each
installed dependency that names the class and holds an instance of it. A dependency names a
class by its slug, by its label, or by a name the class declares with `aliases:`. So a
dependency that files your `organization` as `company` is still found.

Where the names differ, the message gives the dependency's own name for the class. `--across`
runs the query as written in each corpus, and a dependency that does not know the word is
excluded. Query that dependency for its own name.

**Foreign ids are qualified.** A dependency's node is `pkg::class/name`, and `get_node`
accepts that form. An id a client is shown and cannot then fetch is a worse affordance than
not surfacing the node at all.

**Its `path` points into the dependency** — `.yidam/tonpa/<pkg>/corpus/<class>/<name>.yml`,
never into the local corpus. An agent that opens the file gets someone else's file.

**Graph traversal stays inside each corpus.** A local edge cannot resolve to a foreign
node. A local `cites:` entry can name one. Lint checks its target and quoted span
against the installed dependency. The [two-repository lab](across-repositories.md)
shows how a moved pin and a changed sentence produce different findings.

> **Both halves are in the same build.** `serve --mcp` used to need `--features index`
> while `tonpa` was in the light default set, so the binary that could fetch a dependency
> was not the binary that could read one. It is now, and both retrieval arms read what it
> fetched. [mcp-server.md](mcp-server.md) says what an agent should do with `origin`.

> **Worked example.** `examples/journalism/` declares `examples/property/` as a path
> dependency and asks its pre-publication question across both — see
> [the investigative journalism walkthrough](walkthroughs/investigative-journalism.md#the-research-this-newsroom-does-not-own).
> The newsroom's open question is *who owns the terminal site*; the title research that would
> answer it has an unresolved gap of its own, and the finding stays `[open]` because a local
> claim may not rest on a foreign node. `yidam/cli/tests/suite/example_corpus.rs` gates it.

## The epistemic status of a cross-corpus citation

The graph model says an **edge is a claim**, and the constitution has articles about who may
assert one. A citation into a corpus with a different ontology, its own electors, and its
own revision history is not the same object as a local edge — and it does not become one by
arriving as a side effect of a package manager.

So the boundary above is not an implementation stage. It is the answer:

- A foreign node may be **read** and **retrieved**. It is evidence an agent can consult.
- A foreign node may **not** be an edge target. A local claim cannot rest on it structurally.
- Foreign nodes carry their own links, for display. They resolve within their own corpus.

`graph-check` needs a rule for what happens when the far side moves or a pinned bundle goes
stale — and under this boundary it needs none, because nothing local depends on the far side
holding still. That is most of why the boundary is where it is.

Recall what a bundle omits: no sangha, no elector register, no resolution history. A
consumer receives a producer's conclusions without the full deliberation behind them. A claim tag that means *"this elector body checked this"* in the producing
repository means *"someone's elector body checked something"* here.

Put `cites:` beside `links:` in the local file. The citation preserves the other
corpus’s words and observed standing. Explain agreement or disagreement in local prose.

## Working in a repository that has dependencies

Guidance for an agent; see also
[`prelude/guidelines/agent-conduct.md`](../yidam/prelude/guidelines/agent-conduct.md).

**Check `origin` on every retrieval result.** A result with a non-null `origin` is not this
corpus's claim: it was settled by another sangha, under another ontology, and this
repository's constitution never governed it. The key is on every result, from either arm,
and `get_node` answers with it too.

**You may reason from a foreign node. You may not cite it as though it were local.** Put
what you took from it in a local node, in this corpus's own terms, tagged at this corpus's
own standard — and say in prose where it came from. That local node is the thing this
sangha becomes accountable for.

**A foreign node's claim tag is the producer's tag, not yours.** `[verified]` there means
*that* corpus's electors accepted *that* provenance. It does not transfer. The rule that a
derived assertion travels only as far as the weakest claim beneath it applies across the
boundary too, and the boundary is a place where "weakest" is genuinely unknown — nothing in
the bundle tells you how that corpus adjudicates.

**Two ontologies agreeing on a word is not agreement.** Classes are named per-corpus. A
`concept/risk` in a dependency and a `concept/risk` here are two nodes that share a string.
Treat a shared name as a question worth investigating, not as an identity.

**A stale dependency is a normal state, not a finding.** It is pinned. If its currency
matters to a conclusion, read `tonpa list` for the genesis date and the pinned commit, and
say in the node which pin you read.

## Related

- [what-yidam-is.md](what-yidam-is.md) — the graph model, and why an edge is a claim
- [information-architecture.md](information-architecture.md) — the corpus layout a bundle mirrors
- [web-interface.md](web-interface.md) — the other bundle contract, for the web shell
- [constitutional-governance.md](constitutional-governance.md) — who may assert an edge
- [post-genesis-measurement.md](post-genesis-measurement.md) — why a report counting foreign nodes would be meaningless
