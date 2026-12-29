# Upgrade notes, 0.15 to 0.19

*The notes of the releases from `cli/v0.15` to `cli/v0.19`.*

[Upgrade notes](upgrading.md) holds the newest releases and lists every older page.

**A note's commands date from its release.** Read
[what to set first](upgrading.md) before you run one from this page.

## cli/v0.19.0

### `catalog-location-malformed` reports a `url` with a `#` fragment

**A `url` location that names a member with `#` is now a finding (#1352).**
A fragment never reaches the server, so `catalog-fetch` downloads the whole file.
The entry then reads as if it held only the part the fragment names.
The finding names the file actually fetched.

**What changes for you: a corpus holding such a location gets a new warning.**
Move the part after `#` under `members:` to read one file inside a zip.
See [Read a file inside a zip](source-packs.md#read-a-file-inside-a-zip).

### A file inside a zip is read as a reading

**A location can list `members:`, paths inside the zip it names (#1351).**
`catalog-extract` unpacks each into the cache and records it under the zip's `readings:`.
Each such reading carries `member:` and `by: unzip`.
See [Read a file inside a zip](source-packs.md#read-a-file-inside-a-zip).

**Lint refuses a member path that leaves the archive.**
`catalog-location-malformed` names a path with `..`, a leading `/`, a drive letter or a backslash.

**What changes for you: nothing.**
An entry without `members:` reads as before.

### Source packs that pin a mutable identifier

**A scheme can pin an identifier that names a moving target (#1343).**
Declare `[scheme.<name>.pin]` with `mutable`, `read`, `media`, `value` and `pinned`.
`source add` asks the read once, and writes the version it answered into the identifier.
See [Source packs](source-packs.md#when-an-identifier-names-a-moving-target).

**`archive` 0.2.0 adds `github` and `wikipedia`.**
`github:<owner>/<repo>@<ref>/<path>` is pinned to the commit the ref names.
`wikipedia:<lang>/<title>` is pinned to the article's current revision.
A bare `wayback:<url>` is pinned to the capture the archive names.

**`catalog-fetch` refuses the mutable form, with how to pin it.**
It never asks the read.

**The MCP contract is now 0.30.0.**
`resolve_source` returns the pinned identifier in `locations`, and `answered` counts the read.

**What changes for you: re-pin `archive` to use the new schemes.**
`archive@^0.1` does not admit 0.2.0. Change it to `archive@^0.2`, then run `mise run yidam-vendor-update`.
Every `wayback:<timestamp>/<url>` location resolves as before.

### Source packs that read a listing or a catalog

**A scheme can resolve through a page that lists its files (#1342).**
Write `resolve = { listing = "…", match = '…' }`, or `resolve = { dcat = "<host>" }` for a DCAT-US `data.json`.
Use one where a release date or a fresh path in the address defeats a template.
See [Source packs](source-packs.md#when-no-template-reaches-the-file).

**`source add` writes the file it picked into the identifier.**
The location reads `scheme:local-id@<pin>`, and `catalog-fetch` follows only the pin.
An identifier in such a scheme without a pin is skipped, with a message saying how to pin it.

**A `resolve` without `template` now parses.**
A pack with no `template`, `listing` or `dcat` still fails `source check`, now with that message.

**The MCP contract is now 0.29.0.**
`resolve_source` returns the pinned identifier in `locations`, and `answered` counts a page read.

**What changes for you: nothing.**
Every template pack resolves as before.

### Source packs that read a paged answer to its end

**A scheme can declare `paginate` (#1341).**
Name the offset parameter, the record array, and how to know the last page.
`catalog-fetch` asks for every page, and records one artifact holding every record.
See [Source packs](source-packs.md#when-a-service-answers-in-pages).

**`catalog-fetch` refuses an answer with `exceededTransferLimit: true` from a scheme without `paginate`.**
The refusal is a finding on the entry, and the run fails.

**What changes for you: nothing, unless an entry fetched a cut-short answer.**
Such an entry recorded the first page only. Declare `paginate` on its scheme, and fetch it again.

### `catalog-location-malformed` checks identifiers against your packs

**Once you enable a source pack, identifier locations are held to it (#1328).**
`yidam lint` reports a scheme that no enabled pack declares.
It also reports a local id that the scheme's `pattern` refuses.

When a template pack declares the scheme, the finding names that pack.
For example, `wayback:` names `archive`. Pin it under `prelude_sources` to clear the finding.

**What changes for you: nothing, until you pin a pack.**
A corpus with no packs is checked for the `scheme:local-id` shape alone, as before.

### `doctor` checks that your binary was built at the pin

**`yidam doctor` has a new `commit` check (#1324).**
It compares the running binary's build commit with `.yidam.toml`'s `commit`.
They agree when one hash is a prefix of the other.

**What changes for you: a stale `.yidam/bin/yidam` now fails `doctor`.**
That is the binary a re-vendor leaves behind when nobody rebuilt it.
The finding names both commits. Run `mise run yidam-build` to repair it.

A repository with no `.yidam/bin/yidam` gets a warning instead, since another `yidam` answered.
A binary that records no build commit also warns, because nothing can be compared.

### The `scholarly` and `archive` source packs

**The template ships its first two source packs (#1320).**
`scholarly` reads papers by `doi:`, `pmc:` and `arxiv:`, through Crossref, Europe PMC and arXiv.
`archive` reads Wayback Machine snapshots and Internet Archive items.
See [Source packs](source-packs.md).

**One `source add --fetch doi:…` reaches a paper's open-access full text.**
The DOI leads to a `europepmc:` location, and that one to `pmc:` when Europe PMC holds the text.
`catalog-extract` then reads the full text as plain text, without the reference list.

**`scholarly` requires `YIDAM_CONTACT`.**
Every request it makes names that contact, and it waits three seconds between requests to one host.

**What changes for you: nothing, until you pin a pack.**
Add `scholarly@^0.1` or `archive@^0.1` under `prelude_sources`, then run `mise run yidam-vendor-update`.

### `search_sources` and `resolve_source` over MCP

**`serve --mcp` answers two source-pack questions, and writes nothing (#1319).**
`search_sources` is `yidam source search`. `resolve_source` is `yidam source add --dry-run`.
Both sit at a new `sources` tier, true where the corpus enables a pack.
The MCP contract is now 0.28.0. See [MCP server](mcp-server.md#asking-a-source-pack-and-writing-nothing).

**`[serve] offline_sources = true` answers both from the packs' recorded fixtures.**
Each answer says which route it took, in `answered`.

**What changes for you: nothing, until you enable a pack.**
A client that pins the contract version sees 0.28.0, with `sources` in the capability block.

### Source pack transforms, and `readings:` on a catalog artifact

**A source pack's scheme may name a `describe` and an `extract` transform (#1318).**
Each is a `.glu` file under the pack's `transforms/`, run in the calculator arm's closed prelude.
The binary parses the response as JSON, XML or CSV and hands the transform the parsed value.
`yidam source check` admits each transform and runs it over the scheme's fixtures.

**Transforms need the `source-transforms` feature, which is outside the default build.**
It implies `calculators-gluon`, and adds 3 packages and 0.12 MB over it.
A build without it checks the rest of a pack, and says it did not check the transforms.

**`catalog-extract` records a reading under `readings:`, not `text:`.**
Each reading names its digest, its media type, and what took it in `by:`.
An artifact fetched from an identifier whose pack declares `extract` is read by that transform.
A build without `source-transforms` reports that artifact as skipped.

**What changes for you: nothing you must do.**
An entry that holds its reading under `text:` keeps it, and lint and the vault still read it.
A PDF that already has a `text:` reading is not read again.

### `catalog-fetch` follows identifiers through source packs

**`catalog-fetch` now fetches a `kind: identifier` location through the pack declaring its scheme (#1317).**
An identifier no enabled pack declares is skipped, as before.
See [Fetching an identifier](cli-reference.md#fetching-an-identifier).

**Every request now names the tool in its User-Agent.**
Set `YIDAM_CONTACT` to an email address or URL to add it there.
A pack with `contact = "required"` fetches nothing without it.

**A refused request now fails the run.**
A non-success status is recorded under `refused` and not retried.
Before, it stopped the whole run with an error.

**`[transport] auth` now names where each credential goes.**
Write `{ env = "VAR", header = "Name" }` or `{ env = "VAR", query = "param" }`.
`source check` now reports a bare variable name as an error.

**`--archive` adds the nearest Wayback capture as a pinned location.**
It needs an enabled pack declaring the `wayback` scheme.

### `yidam source list`, `search` and `add`

**`yidam source add doi:…` writes a draft catalog entry from a pack (#1316).**
It follows the scheme's `then` chain and records each identifier as a location.
The entry is `obtained: false`, and its body is the pack's eight prompts, unanswered.
Each entry is its own `catalog:` commit. `--fetch` then runs `catalog-fetch` on it.

**`yidam source search <pack> <query>` prints the identifiers a pack's search answers with.**
A pack declares that endpoint in a new `[search]` table. `source check` holds it to the format.
See [Source packs](cli-reference.md#source-packs).

**Set `YIDAM_CONTACT` before asking a pack that requires a contact.**
It goes in the user agent. `source list` shows what each pack needs and whether it is set.
`--offline` answers from a pack's recorded fixtures and asks nothing.

**What changes for you: nothing, until you enable a pack.**

### Source packs, `prelude_sources`, and `yidam source check`

**A source pack names a family of sources by identifier, such as `doi:` or `pmc:` (#1315).**
It is a directory holding `pack.toml` and `entry.md`, with optional `transforms/` and `fixtures/`.
See [Source packs](cli-reference.md#source-packs) for the format.

**`yidam source check` holds every pack and every pin to that format, offline.**
It exits nonzero on an error, so a repository that writes its own pack runs it in CI.

**`prelude_sources` in `.yidam/decisions/proposals.yml` pins the packs a re-vendor copies.**
Write `<pack>@<range>`, or `<pack>@<range> from <repo>@<commit>` for another corpus's pack.
`mise run yidam-vendor-update` copies each into `.yidam/.vendor/sources/`.
It refuses a pin the pack's version does not meet, and then changes nothing.

**What changes for you: nothing, until you pin a pack.**
A repository with no `prelude_sources` vendors no packs, and `source check` passes.

### Catalog locations gain `identifier`, and the catalog gains four types

**A catalog location can be `kind: identifier`, with a value of `scheme:local-id` (#1314).**
For example, `doi:10.1167/tvst.8.5.14` or `pmc:PMC6753881`.

`kind: doi` and `kind: pmc` are still reported by `catalog-location-malformed`.
The finding now names the fix, `yidam migrate locations`. Run it with `--dry-run` first to see each rewrite.
A value that is a URL is reported and left for you to rewrite.

**The catalog `type` set gains `statute`, `report`, `standard` and `document`.**
`yidam lint` now reports `catalog-type-unknown` at `Warn` for any other word.
`primary` is reported too, because it names a standing, not a form.
Nothing maps it for you: pick the type that fits each source.

### The SDKs are no longer vendored

**The SDKs moved from `yidam/prelude/sdks/` to `yidam/sdks/` (#1311).** The prelude copy no longer carries them.
The next `yidam-vendor-update` deletes `.yidam/.vendor/prelude/sdks/`, which held 66 to 377 files.
It does so even when the pinned ref predates the move.

**What changes for you: probably nothing.** No derived repository we know of builds the vendored SDKs.
If yours depends on one by path, depend on the published `yidam-core` crate instead.
Its manifest now sits at `yidam/sdks/rust/Cargo.toml` upstream.

### Every scaffolded CI job downloads yidam before compiling it

**The privacy job and both release jobs now download a released binary first (#1308).**
Before, they cloned yidam and compiled it at every pin, released or not.
Only the `corpus` job tried the download.

**What changes for you depends on the file.**
The privacy job sits in `ci.yml`'s `YIDAM:CI` region, so your next re-vendor brings it.
`release.yml` is yours, so take the new `.github/workflows/release.yml` on upgrade.
Its `guard` and `bundle` jobs then skip the toolchain whenever your pin has a release.

`index.yml` still compiles, because no release carries `--features index`.

### A re-vendor takes the newest release, not the origin's HEAD

**`yidam-vendor-update` now pins the newest `cli/v*` release by default (#1308).**
A release is a pin `yidam-build` can download, so no compiler runs.
An untagged pin compiled the CLI from a clone, in every repository that took it.

**What changes for you: your next re-vendor may land on a release, not on main.**
To keep pinning unreleased main, run `YIDAM_REF=HEAD mise run yidam-vendor-update`.
A repository pinned ahead of the newest release is refused rather than rolled back.
The refusal prints both commands: stay on main, or take the release on purpose.

`yidam-vendor-status` and the CI staleness report now measure against the newest release too.

### A kuten profile with a populated `policy` slot is refused

**A kuten proposes no severities, and a profile that tries is no longer read (#1305).**
The `policy` slot was parsed and then ignored, so a proposed severity reached nothing.
The policy layer decides disclosure only. Nothing in it changes a check's severity.

**What changes for you: nothing, unless you author a kuten profile.**
Every shipped profile carries `proposes_overrides: []`, which still parses.
A non-empty list now stops `kuten check` with an error, and `doctor` warns. Both name the slot.

### `check-diff` stops offering a candidate on a repeated suffix

**Some words are no longer compared when `check-diff` looks for a near-miss (#1298).**
Such a word ends three or more of the report's type names and appears nowhere else in them.
Nine error types are no longer each offered `margin-of-error` because they share `error`.
The finding rows are unchanged; only the `nearest` lead goes.

## cli/v0.18.0

### `index-build` moves into `vector-read` and needs no protoc

**`index-build` no longer writes a LanceDB table, so building an index needs no protoc (#1287).**
Nothing ever read that table. Every reader decodes `corpus.arrow`, which `index-build` now writes directly.

`index-build` is now in the `vector-read` build. `index` is kept as an alias for it.
An install with `--features index` or `--features full` still builds, without protoc.

A `vector-read` build now lists `index` in `yidam --version` and the report's `features`.
A client that read `index` as "this build needs protoc" should read it as "this build can make an index".

An index built before this upgrade is still read. Its `corpus.lance/` directory is no longer used.
The next `index-build` removes it.

### `yidam run` plans every epistemic step last

**A run that both lands and proposes now proposes at the head it leaves (#1237).**
Before, a proposal planned between two landings named a head the branch had already passed.
The next run found no `propose/<head>` for the new tip, and proposed again.

**What changes for you: nothing to do.** Dependencies still run first. A step's report may list in a new order.

### The cluster base creates the executor's token secret

**`yidam/cluster/base` now creates `yidam-<corpus>-run.service-account-token` (#1237).**
Without it, every pod of a generated workflow waited in `Init` on a mount that never arrived.

**What changes for you: move your base reference to this release's tag.** An overlay that copies the base needs the secret too.
See [cluster-runs.md](cluster-runs.md#apply-it).

### Regenerate a cluster workflow

**A workflow from `yidam cluster workflow` stopped after its first landing (#1237).**
Its expressions named hyphenated tasks with a dot, which Argo could not resolve. Nothing failed, and the run waited.
They now name each task in brackets, as `tasks['land-x']`.

**A run not admitted now ends Succeeded, not in Error.** Each task waits for the one before to succeed.
A skipped `pin` used to let the first step start and read an output nothing wrote.

**A `CronWorkflow` now lists its time under `spec.schedules`.** Argo Workflows 4 refuses the old `spec.schedule`.
Argo 3.6, the oldest version the run supports, reads either form.

**What changes for you: regenerate every committed workflow.** Run `yidam cluster workflow` again with the flags you used.

### `cluster status` reports what a run did, from records

**`yidam cluster status` lists a corpus's recent cluster runs (#1236).** For each run it gives the admission and its reason.
Each step is landed, proposed, refused with the lander's reason, or not reached. Each gather peer has its outcome.
It reads the records Argo keeps on each `Workflow`, through `kubectl`, and never a log.
See [cluster-runs.md](cluster-runs.md#when-something-looks-wrong).

**A refused landing now writes a record to `--out`.** The record holds `refused` and the lander's reason, and the pod still fails.

**What changes for you: nothing, until you upgrade the image.** A lander from an older image writes no refusal record.
`status` shows its refusals as `failed`, pointing at the pod's message.

### A push can submit a cluster run, and every run holds a per-corpus mutex

**`yidam cluster workflow --on-push github` writes an Argo Events `EventSource` and `Sensor` (#1235).**
A push to the branch submits the same run the cron does, and the run asks `admit` first.
The lander's own push submits a run too, and that run finds nothing owed.
See [cluster-runs.md](cluster-runs.md#run-on-push).

**Every generated workflow now holds a mutex, `yidam-<corpus>`.** Two runs of one corpus queue instead of racing.
The field is `synchronization.mutexes`, which needs Argo Workflows 3.6 or later.

**What changes for you: regenerate your workflow, on Argo Workflows 3.6 or later.** A manifest written before this upgrade still runs, without the mutex.
Running on push is opt-in. It needs Argo Events and the `streamflow-on-push` overlay's two extra objects.

### An S3 vault can assume a role by web identity

**A vault can use a role from IRSA instead of a stored key (#1234).** The `default` vault
assumes `AWS_ROLE_ARN` with the token in `AWS_WEB_IDENTITY_TOKEN_FILE`. Another vault names its
own with `YIDAM_VAULT_<NAME>_ROLE_ARN` and `…_WEB_IDENTITY_TOKEN_FILE`. It never inherits
`AWS_ROLE_ARN`. The remote index reads `YIDAM_INDEX_ROLE_ARN` the same way. See
[cli-reference.md](cli-reference.md#s3-compatible-stores) and
[cluster-runs.md](cluster-runs.md#two-vault-backends).

**What changes for you: nothing, unless you opt in.** Keys you export for a vault still win over
an injected role. A vault given both its own role and its own keys is now refused. `doctor` now
says where each vault's credentials come from.

**Fenced clusters need STS.** Pods that assume a role call STS first. Add its interface
endpoint's addresses to `[cluster.egress] sts`, then regenerate the policies.

**Update the image first.** An older binary refuses `.yidam/config.toml` once it holds
`[cluster.egress] sts`.

### The lander can push as a GitHub App

**`yidam cluster land` can push with a short-lived GitHub App token instead of a deploy key
(#1233).** Set `[cluster] git_auth = "github-app"` and `[cluster.github_app] app_id`. Put the
App's key in the write secret as `private-key.pem`. The lander mints a token for the one
repository, with `contents: write`, and pushes over HTTPS. See
[cluster-runs.md](cluster-runs.md#push-as-a-github-app).

**What changes for you: nothing, unless you opt in.** Deploy keys stay the default. To switch,
regenerate your workflow. If you set `[cluster.egress] remote`, include the GitHub API's
addresses too.

**Update the image first.** An older binary refuses `.yidam/config.toml` once it holds
`git_auth` or `[cluster.github_app]`.

### Cluster pods are labelled by what they may reach, and a new command fences them

**`yidam cluster workflow` labels every pod, and `yidam cluster network-policy` writes the
policies that select them (#1232).** Each pod carries `yidam.dev/corpus` and `yidam.dev/egress`:
`remote`, `vault` or `internet`. A step pod, where a calculator runs, reaches the vault and
nothing else. `catalog-fetch` now runs from its own template, `step-catalog-fetch`.

**What changes for you: regenerate your workflow.** Then set the API server's addresses in
`[cluster.egress] executor` and write the policies into your overlay. An `s3://` vault also
needs `vault`. See [cluster-runs.md](cluster-runs.md#limit-what-each-pod-reaches). Without a
CNI that enforces NetworkPolicy, the policies apply and enforce nothing.

**Update the image first.** An older binary refuses `.yidam/config.toml` once it holds
`[cluster.egress]`.

### Every generated cluster pod is bounded, and every run is cleaned up

**`yidam cluster workflow` now writes resources, a deadline, retries and cleanup (#1231).**
Each pod requests 250m CPU and 512Mi memory, is limited at 2 CPU and 2Gi, and fails after an hour.
`pin`, `survey` and `step` retry twice. `land` never does. Argo deletes a pod that succeeded,
and a workflow a day after it succeeds or a week after it fails.

**What changes for you: regenerate your workflow.** Set other sizes in `[cluster.pod]` and
`[cluster.cleanup]`. A calculator can set its own under `[capability.<name>.cluster]`.
See [cluster-runs.md](cluster-runs.md#resources-deadlines-and-cleanup).

**Update the image first.** The pods read `.yidam/config.toml` and `.yidam/capabilities.toml`.
An older binary refuses either file once it holds one of these tables.

### Every generated cluster pod meets the `restricted` Pod Security Standard

**`yidam cluster workflow` now writes a security context on every template (#1230).**
Each pod runs as uid 1000, with a read-only root filesystem and no capabilities.
It writes only to two `emptyDir` volumes, `/tmp/yidam` and `/home/yidam`, and a `file://` vault.

**What changes for you: regenerate your workflow.** A manifest written before this upgrade still runs.
It is refused by a namespace that enforces `restricted`. See [cluster-runs.md](cluster-runs.md#a-restricted-namespace).

### A cluster corpus deploys with one `kubectl apply -k`

**The objects around a generated workflow are now a Kustomize base and overlay (#1229).**
The service account, both git secrets and the vault claim come from `yidam/cluster/`.

**What changes for you: `docs/cluster/argo-rbac.yml` is gone.**
Its objects live in the base, which your overlay names by URL at your `cli/v*` tag.
Copy the streamflow overlay, set its prefix to your corpus, and add your key files.
Then run `kubectl apply -k`. See [cluster-runs.md](cluster-runs.md#deploy-a-corpus).
Objects you already created keep working, since the names are unchanged.

### Each corpus on a cluster names its own secrets and service account

**`yidam cluster workflow` now names every object for its corpus, as `yidam-<corpus>-<role>` (#1228).**
Two corpora in one namespace used to share `yidam-git-write`, so either lander could move the other's refs.

**What changes for you: a regenerated workflow refers to new names.**
Your cluster still holds `yidam-run`, `yidam-git-read`, `yidam-git-write` and `yidam-vault`.
Recreate each under its new name, and apply the Kustomize overlay in [cluster-runs.md](cluster-runs.md#deploy-a-corpus).
Or keep the old names by setting them in `[cluster.names]`. See [configuration.md](configuration.md#cluster).
Keep old names only when one corpus runs in the namespace.

### A gather runs on a cluster, and each peer's answer has a receipt

**`yidam cluster workflow` now adds a gather's tasks for each file in `.yidam/gathers/` (#1217).**
Each peer is asked in its own pod, and nothing but the lander holds a git credential.

**What changes for you: a local `yidam gather` now commits receipts too.**
They land at `.yidam/runs/gather/<name>/<peer>.yml`, one per peer that answered or came back empty.
A gather branch you already proposed holds none, so a repeat run builds a different tree.
Pass `--force` to replace it, or delete the branch first.
A corpus without `.yidam/gathers/` gets the same workflow as before.

### `regen` and `vault push` author their own commits

**`yidam regen --commit` and `yidam vault push --commit` write the `regen:`, `index:` and `bundle:` commits (#1215).**
Each commits only the tracked files it changed, under its own author, and commits nothing when nothing changed.
It refuses a file that already has uncommitted edits.

The index workflow now runs `yidam vault push --index --commit` and pushes. Its `Commit the lock` step is now `Push the lock commit`.
Take the new `.github/workflows/index.yml` on upgrade. `index-build` and `bundle` still commit nothing, because their output is gitignored.

### An interval's target may mark its line of holders finished

**`interval:` accepts `complete:`, naming a property on the `exclusive_over` target (#1213).**
Write `complete: line_complete` on a tenure class, and `line_complete: true` on each finished office.

The new `interval-gap` check then warns on a span inside that line held by fewer than it seats.
Spans before the first holder and after the last are not gaps. Targets without the mark are unchecked.

### A calculator the corpus cannot run yet is declared, not stubbed as a skill

**A capability in `.yidam/capabilities.toml` may omit `run` (#1184).** It parses as declared and not built.
Every `yidam run` plan holding it is refused by name, and nothing lands.

The bootstrap now declares an unrun calculator there instead of writing a skill stub in `.yidam/skills/`.
An existing calculator stub can move the same way. Declare its `reads`, `writes` and `verb`, then delete the skill.
Until it gains a `run`, a bare `yidam run` refuses the whole manifest.

### `lint` reports a skill that does not say whether it is built

**`yidam lint` now reports `skill-status-unstated` at `Info` (#1182).** It names each skill in `.yidam/skills/` whose `status:` is missing.
It also names a skill whose value is neither `built` nor `stub`.

Every skill written before #1063 is reported after this upgrade. Nothing gates on it.
Add `status: built` or `status: stub` to each one, then run `yidam skills-index`.

### The consumption record names the nodes `retrieve` returned

**A `retrieve` line in `.yidam/record/calls.jsonl` now carries `node_ids` (#1020).**
It lists the ids `retrieve` returned, in rank order. Every other tool records `null`.

`yidam record` uses them to name the corpus nodes no recorded `retrieve` returned.
Its JSON report gains `consumption.reach`, which is `null` over a record written before this change.
A line without the key is still read. Nothing needs to change in a corpus.

### `yidam record --fold` commits the consumption record

**The record `[serve] record` keeps can now reach the history (#1018).**
`yidam record --fold` counts the new lines of `.yidam/record/calls.jsonl` into `.yidam/consumption.json`.
It commits that file alone, as one `refresh:` commit on the current branch.
The commit is operational, so no proposal branch and no author are involved.

The file is never truncated. The fold remembers how many bytes it counted, and takes only complete lines.
A line a server writes during the fold is counted by the next one.
With nothing new to count, the fold writes no commit, so it can run on a clock.

`yidam record` now reads the committed counts and the file together.
Its JSON report gains `consumption.folded`, which is `0` in a corpus that has never folded.
Nothing needs to change in a corpus until you choose to fold.

### `serve --mcp --http` can require a bearer token

**Set `YIDAM_SERVE_TOKEN` or pass `--token-file`, and every request needs the token (#939).**
A request without it gets `401` on every path. Nothing changes until one is set.

**What changes for you: check the environment you serve from.** An empty `YIDAM_SERVE_TOKEN` now refuses to start.
So does setting the variable and `--token-file` together.

A token does not lift the loopback rule for `[serve] act`. See [mcp-server.md](mcp-server.md#a-bearer-token).

### A bind off loopback warns at startup

**`serve --mcp --http --bind` with a non-loopback address now prints a warning (#939).**
The transport authenticates nobody. Anyone who reaches the port can call every read tool.
The warning names each served tool, and the two repairs.

**What changes for you: nothing, unless you watch stderr.** The server still starts and answers.
Bind `127.0.0.1`, or require a bearer token. A token silences the warning.

### Domain libraries are vendored beside the prelude, not inside it

**The domain libraries moved from `yidam/prelude/domains/` to `yidam/domains/` (#934).** The prelude copy no longer carries them.
`yidam-vendor-update` copies only the domains named in `prelude_domains` into `.yidam/.vendor/domains/`.
Without that key, it keeps the domains this repository already vendored.

**What changes for you: a vendored domain changes path.** The next re-vendor moves it from `.yidam/.vendor/prelude/domains/<domain>/` to `.yidam/.vendor/domains/<domain>/`.
Re-point any `crates/Cargo.toml` path or `packages/` dependency that names the old path.
A repository that vendors no domain sees no change.

### Every vector index needs rebuilding

**The embedding runtime moved to fastembed 7, and it embeds into a different vector space (#536).**
Its ONNX Runtime is newer, and the quantized kernels answer about 3e-4 differently per dimension.
The TypeScript SDK moved with it, because transformers.js 4.3 answers the same way.

**What changes for you: re-run `yidam index-build`.** Re-run `yidam index-push` too if you push one.
Until then, semantic `retrieve` reports `stale_contract` and answers with keyword search instead.
It does not rank against vectors from the old space. An index built before the witness existed is not checked.
`yidam index-verify` reports `mismatch` on an old index, and `match` once it is rebuilt.

### `yidam dispatch` runs an agent seat as a run

**`yidam dispatch <question> --seat <name>` runs the elector a seat declares in `.yidam/sangha/dispatch/<name>.toml` (#477).**
The position lands on a `propose/*` branch with a receipt of what ran. The seat's registry row must already record that model, version and config hash.

**What changes for you: nothing, unless you dispatch a seat.** `.yidam/sangha/dispatch/` is new and absent by default.
`yidam lint` gains `elector-receipt-disagrees`, a warning that is silent until a dispatch receipt exists.
See [cli-reference.md](cli-reference.md) for the declaration's shape.

### `yidam gather` asks pinned peers a question

**`yidam gather <name>` runs the question in `.yidam/gathers/<name>.toml` against each `tonpa` peer (#476).**
Each peer's answers land as `cites:` on one `?` question node, on a `propose/*` branch.

**What changes for you: nothing, unless you write a gather.** `.yidam/gathers/` is new and absent by default.
No existing command changed. See [cli-reference.md](cli-reference.md) for the file's shape.

### `yidam cluster` runs the manifest on Argo Workflows

**`yidam cluster workflow`, `admit`, `pin`, `step`, `land` (#475, RFC-0026 §7).** The same
run as `yidam run`, one pod per act. `workflow` generates the Argo manifest from
`.yidam/capabilities.toml` and `[cluster]` in `.yidam/config.toml`. The step pod holds no
credential that can move a ref; only the lander does. [cluster-runs.md](cluster-runs.md) is the
deployment guide, for a `file://` vault that needs no credentials and for `s3://`.

**What changes for you: nothing, unless you deploy it.** `[cluster]` is a new config table and
is absent by default. No existing command changed its behaviour.

**Every workflow also runs the catalog.** `catalog-fetch`, `catalog-extract` and `catalog-reconcile`
run ahead of your manifest's steps. A manifest that declares one of those names has no workflow.
Rename the capability.

**Receipts are now `format_version: 2`.** A receipt can record `version`, and `image_digest` on a
cluster. The digest is recorded only for an image pinned by `@sha256:`. Version 0.17.0 reads these
receipts unchanged.

### `check-diff` offers fewer nearest names

**A `nearest` candidate now needs a shared root of five characters, up from four (#390).**
Across fourteen derived corpora, more than half of the four-character candidates were wrong.
Most shared a truncation such as `stat`, offering `status` for `statement`.

**What changes for you: fewer candidates, and no findings.** Every `unmodelled-concept` row is
still reported. A few right candidates on four-letter words are gone, such as `vote`.

## cli/v0.17.0

### An interval's target may seat more than one

**`interval:` accepts `capacity:`, naming a property on the `exclusive_over` target (#1205).**
Write `capacity: seats` on a tenure class. Then an office with `seats: 3` may have three
holders at once. A target that omits the property holds one. Quoted digits such as `"3"` count.
A value that is not a whole number of at least one is reported on the target.

`interval-overlap` now reports each holder once, naming every earlier holder it overlaps. It
used to report once for each overlapping pair.

### A class may declare its interval

**`interval:` names an instance's start and end (#1201).** Write `start:` and `end:`, each a
`date` property the class declares. Add `exclusive_over:` with a relationship from `edges:`.
No two instances may then link one target by it at once.

A new `interval-overlap` lint check is an error for each overlapping pair, and for an end before
its start. Intervals are half-open. They compare as `query` orders dates, at the precision both
sides share. So `1893` and `1893-06-01` meet rather than overlap. An absent end is still open.

Nothing changes until a class declares `interval:`. A declaration with a misspelled key, or no
`end:`, is a malformed class.

### A new version of a source names the nodes that read the old one

**`yidam catalog-fetch` names every node citing an entry when it records a new version (#1200).**
A new version is a digest from a location the entry already held a digest from. The report and
the `refresh:` commit both list the nodes. The JSON row gains a `superseded` list.

**`yidam due` gains a fifth clock, `superseded`.** It lists each node citing a source that has
changed since the node was last committed. Set `[due] superseded_after` in days to let it come
due. A commit touching the node discharges it. A new text reading of a PDF is not a new version.

Nothing needs changing. The clock reads `undeclared` until the key is set, and still reports
what it measured.

### F2 rewrites the moved node's own links

**An editor rename between classes now re-relativizes the moved node's links (#1193).** Before,
F2 moved the file and rewrote inbound links. It dropped every edit to the moved node itself. A
link written as `./sibling.yml` was left pointing into the wrong class. `yidam rename` was not
affected.

*What to do.* Run `yidam lint` after any cross-class F2 rename made before this release.
`graph-check` reports each link it left dangling.

### A class rename keeps its instances' ages

**`yidam migrate class` writes `moved-from:` into every instance it moves (#1192).** Before, a
class rename restarted both commit counts for each instance. Every orphan's escalation clock
reset. Every open question dropped off `due`'s overdue list.

The line is the one `yidam rename` writes, for example `moved-from: ../gage/canyon-outlet.yml`.
An instance that already declared one has it replaced. The migrate plan lists each line it adds.
The JSON report gains a `moved_from` list. Class renames made before this release are not
backfilled.

### A renamed node keeps its ages

**`yidam rename` writes `moved-from:` into the node it moves (#1180).** Before, a rename
restarted two counts of commits. One is how long nothing has cited a node, which `orphan-in`
escalates on. The other is how long a question has stood `[open]`, which `due` reads. A renamed
overdue question dropped out of `due` entirely, and its clock read Ok.

The new line names the old path the way a `target:` does, for example
`moved-from: ../concept/low-flow.yml`. Both counts now carry across the move. A move that also
adds a citation or answers the question still ends that count. F2 in an editor writes the same
line. A second rename replaces it.

A move made without the command still restarts both counts. To keep them, add the line by hand
in the commit that moves the file. Moves made before this release are not backfilled. The
`rename` JSON report gains a `moved_from` object.

### A quotation of a PDF is checked against a text reading

**New command, `yidam catalog-extract` (#1172).** It takes a text reading of each PDF artifact.
It files the reading in the vault cache and records it under the PDF as `text:`. It commits the
change as `extract:`.

**Lint compares a quotation of a PDF with that reading.** Before, every such quotation was
`quotation-unchecked`. Now a span missing from the reading is `quotation-span-drift`, an error.
Run `catalog-extract` on the machine that holds the PDFs, then run `yidam lint`.

**Nothing changes until you run it.** A PDF with no reading stays `quotation-unchecked`. An older
binary ignores the `text:` key.

### `yidam rename` moves a catalog entry

**`yidam rename catalog/old new` renames a catalog entry (#1159).** Before, the command
took corpus nodes only. Renaming an entry by hand left every edge `source:` naming its old
stem, which `edge-source-unresolved` then reported.

The command now moves `.yidam/catalog/old.md` to `new.md` and rewrites every citation of it.
An edge `source:` is rewritten in the spelling its author used, stem or path. A markdown link
under `.yidam/` that resolved to the entry is re-relativized from the file that holds it. That
covers node prose, other entries, decision records and the catalog README. On the largest
corpus we measured, one rename rewrote 107 citations across 41 files. Lint was identical
before and after.

Anything that names the old file without linking it is reported and not rewritten. The
report's `corpus_dir` is `.yidam` for a catalog entry, and `from` and `to` read
`catalog/<name>.md`. `--dry-run` prints the plan and changes nothing. Nothing changes for a
corpus node rename.

### An edge `source:` counts as a citation

**`catalog-uncited` and `verified-unsourced` read edge sources (#1158).** Before, only a
`links:` target or a prose link to a catalog entry counted as a citation. An entry cited only
from edge `source:` values was reported uncited. A node whose `[verified]` claim rested on such
an edge was reported unsourced. Yet `edge-source-unresolved` resolved every one of those edges.

Now the resolver every citation count shares reads edge sources too. It admits the same two
catalog spellings: the entry's file stem, or a path written as a `target:` is. `catalog audit`
and the MCP claim surface read the same function, so their counts move with the gate's.

Two checks may change on upgrade. `catalog-used-by-drift` compares an entry's hand-written
`used-by` list to the nodes citing it. More citations can mean more drift. On the largest corpus
we measured it rose from 79 to 86 findings, all Warn. `catalog-unobtained-but-cited` is Error and
now fires for an edge resting on an `obtained: false` entry. No corpus we measured had one.

### The graph report says what omitting a property costs

**A new field, `omission`, on each class property in `yidam graph --format json` (#1155).**
Its value is `gates`, `reported` or `licensed`: the verdict `missing-property` gives when an
instance omits the property. Before, the report carried only `required`, one bool. A property
marked `required: false` and one that said nothing both arrived as `false`. The web
editor labelled a licensed omission **reported**.

`required` is unchanged. The web editor reads `omission` and labels a licensed property
**allowed**. Against a binary older than the field, it labels a `false` property **does not
gate** rather than guessing. Nothing changes for a corpus.

### `doctor` asks whether the ontology ever stated its contract

**A new `contract` check (#1078).** It warns when no property in the ontology says `required:`.
It also warns when no class with edges says `edge_policy:`. Either way, `missing-property` or
`unlicensed-edge` can warn there and never gate.

Writing the key is the answer, whatever its value. `required: false` counts, and so does
`edge_policy: characteristic`. One class answering answers for the whole ontology.

It is a `warn`, so `doctor` still exits 0. **`doctor --strict` does not.** Of 16 derived
ontologies measured, 14 warn.

`doctor --only <id>` reports only the named checks. `yidam-vendor-update` runs
`doctor --only contract` after it re-vendors. A binary that predates the flag prints nothing
there, so the first re-vendor after an upgrade may stay quiet.

### Lint warns on a node linked only to its class

**`only-instance-of` is a new warning (#1072).** It reports a node whose only link is to its
own `.ont.yml`. The finding names the relationships its class declares. Add one of them to
the node, or delete the node if it is a stub.

A class the ontology names only as an edge's target is a leaf by design. Its instances are
exempt. The warning never fails the gate.

### A `quotation` property type

**A property may be declared `type: quotation` (#1070, RFC-0046).** Its value names a catalog
entry in `of:` and holds the copied words in `span:`. Add `sha256:` when the entry holds more
than one artifact. `quotation-span-drift` fails when the entry's cached bytes lack the words.
`quotation-unresolved` fails when `of:` or the pin names nothing. Where the bytes are not in
this machine's vault cache, or are not text, `quotation-unchecked` reports it at Info. A CI
runner with no cache sees only Info findings.

Nothing changes until a class declares the type. A corpus that coined `quotation` for itself
is now checked against this shape. `yidam rename` rewrites `of:` with the entry.

A quotation's `of:` is a citation of its entry (#1174). `catalog-uncited` and
`verified-unsourced` count it, as they count an edge `source:`.

### Lint reports a decision or a URL nothing registers

**New Info finding, `decision-uncited` (#1068).** It reports a decision record nothing in the
repository refers to. A markdown link to the record counts. So does its path, `decisions/<stem>`,
named in any file git tracks, code included. A `links:` target or an edge `source:` naming its
`id:` counts. So does a `decision/<id>` entry in `references:`, or another record's `supersedes:`.
Text inside a REGEN block, or in a vendored or generated region, does not count. Across 13
derived corpora, it reported 29 of 346 records. Info, not a gate: your exit code does not change.

**New Info finding, `source-unregistered` (#1068).** It reports a URL in a node or a catalog
body that no catalog `location:` covers. A location covers its own path and every path beneath
it on that host. A corpus that declares no `url` or `url_template` location is not read. To
clear a finding, register the source, or add the URL as a `location:` on its entry. Info, not a
gate: your exit code does not change.

### An edge `source:` is resolved

**A new Error check, `edge-source-unresolved` (#1067).** Before, lint checked only that a
`verified` edge wrote a `source:`. A value naming a renamed or nonexistent catalog entry passed.

Lint now resolves the value on every edge that writes one, whatever its tag. Three spellings
resolve: a catalog entry's file stem, a path written the way `target:` is, or a decision
record's `id:`. Every edge source in every derived corpus we measured already resolves. A
corpus that writes none has nothing to do.

If the check fires, the finding names the edge and the value as written. Rename the value to
the entry's current stem, or baseline the finding.

### The scaffolded `.gitignore` ignores `.vscode/settings.json`

**The yidam extension writes this file itself (#1065).** At activation its vendor guard marks
`.yidam/.vendor/**` read-only. Its schema wiring adds the `yidam schema --settings` mapping. Both
land in `.vscode/settings.json`. A `git add -A` then commits the file. Three derived repositories
did.

*Why that matters.* Other extensions write machine paths into the same file, such as a Python
interpreter under your home directory. A tracked copy publishes the next one.

*What to do.* A new repository gets the rule at genesis. It matches at any depth. An existing
repository can copy it from `sadhana/root/gitignore`. If the file is already committed,
`git rm --cached .vscode/settings.json` untracks it. The extension re-applies the guard in every
window, so no protection is lost. To keep sharing the file on purpose, add
`!.vscode/settings.json` after the rule.

### `skills-index` reports whether a skill is built

**A skill's frontmatter may say `status: built` or `status: stub` (#1063).** `yidam
skills-index` adds a Status column and a count line above the table. A skill that says neither
is reported as `unstated`, never as built. The bootstrap now writes `status: stub` into each
calculator stub it leaves.

After this upgrade, `yidam regen --check` reports `.yidam/skills/README.md` as stale. Run
`yidam skills-index` and commit the table. Every existing skill reads `unstated` until you add
the field. Nothing gates on the value.

A built skill that another derivation also wrote can now be sent upstream. `upstream.md` names
the `from:derived-skill` label and its template.

### `yidam schema` leaves a schema file it did not write alone

**Repo-owned schemas (#1057).** Every file `yidam schema` writes now carries a marker in its
`$comment`. When a target in `.yidam/schemas/` has no marker, the run refuses before writing
anything, and names the files. A repository that compiles its own, stricter schemas into that
directory keeps them. It needs no guard task around `mise run schema` any more.

Files an earlier release wrote have no marker either. The first run after this upgrade
refuses them. If this repository writes its own schemas, the refusal is correct. Declare
`[schema] owner = "repository"` in `.yidam/config.toml` instead (see
[Configuration](configuration.md)). Otherwise `--force` replaces those files with the generic
ones. Run it once, and commit the result:

```sh
yidam schema --force
```

`yidam schema --settings` is unchanged. It reads no schema file and writes none.

### `required: false` silences `missing-property`

**An omission the class licensed is no longer a warning (#1055).** Before, `missing-property`
warned on every omitted property that was not `required: true`. A property marked
`required: false` warned the same as one that said nothing.

It is now silent on `required: false`. A property that says nothing still warns, and
`required: true` still gates. To accept a standing `missing-property` floor, write
`required: false` on the properties an instance may omit. No baseline is needed.

### A re-vendor names the workarounds it makes unnecessary

**Cited issues (#1054).** Record a workaround with the upstream issue it works around, as
`yidam#587` or as the issue's URL. After a re-vendor, `yidam-vendor-update` lists each cited issue that a commit at
the new pin fixes. The workaround for it can go. `git grep yidam#587` finds it.

It reads tracked files only, and skips `.yidam/.vendor/` and `.yidam/corpus/`. It needs no
network beyond the clone the re-vendor already makes.

### A re-vendor now reaches `ci.yml` and `CLAUDE.md`

**Scaffold regions (#1054).** Genesis installs `.github/workflows/ci.yml` and `.claude/CLAUDE.md`
once. Until now no re-vendor touched them again. So a gate added upstream never reached your CI.

The scaffold now marks the part of each file that is yidam's. In `ci.yml` that is the `privacy`
and `corpus` jobs, between `# <!-- YIDAM:CI -->` and `# <!-- /YIDAM:CI -->`. In `CLAUDE.md` it is
the template's sections, between `<!-- YIDAM:CLAUDE -->` and `<!-- /YIDAM:CLAUDE -->`.
`mise run yidam-vendor-update` rewrites each region from the scaffold at the new pin. It never
reads the rest of the file.

An existing repository has no markers. Install them once, then re-vendor:

```sh
yidam migrate --dry-run scaffold   # see what each region takes in
yidam migrate scaffold             # do it
mise run yidam-vendor-update       # fill the regions
```

Commit the migration as a `migrate:` commit. **Anything inside a region is replaced.** A step you
added to the `privacy` or `corpus` job shows in the re-vendor's diff as removed. Move it to a job
of your own, outside the markers.

A workflow with neither job gets an empty region, and the re-vendor fills it. A `CLAUDE.md` with
none of the template's headings is yours, and is left unmarked. The migration refuses when one of
your sections sits between two of the template's. Move it, then run it again.

`yidam doctor` has two new checks. `scaffold` warns while a file has no region. `ci` warns when no
workflow runs a corpus gate. It reads `.github/workflows/` only, and follows a `mise run` into
your own `mise.toml`.

### A node may declare a refusal, and `derive check` holds an argument to it

**`refuses:` is a named node field (#1053, RFC-0045).** It lists the sentences in which a node
declines an inference. A new `refusal-span-drift` lint check is an error when one quotes text
the node's prose no longer holds. A corpus that declares no refusals sees nothing new.

**`yidam derive check` reads artifacts under `[derive] paths`.** Without that key, it reads
nothing and passes. With it, every memo or dossier there needs a `reach:` and `cites:` spans.
It must also answer each declared refusal in a paragraph it cites.

SDK parity moves 0.16.0 → 0.17.0 and `yidam-core` 0.10.0 → 0.11.0, for the new field. An SDK
that predates it keeps `refuses:` in `extra`, where nothing reads it.

### `export --format llms` prints instead of writing `llms.txt`

**Stdout by default (#919).** Without `--out`, `yidam export --format llms` wrote `llms.txt` at
the repository root. A reader who only meant to look at the corpus got an untracked file.

It now prints the pack to stdout. The summary line goes to stderr. With `--out`, nothing
changes. A script that reads `llms.txt` after the export needs `--out llms.txt`.

### A domain article is checked, as the genesis commit holds it

**Four new checks read `.yidam/constitution/` (#593, RFC-0047).** Bootstrap now writes a
constitutional augmentation there, with its Rego rule and cases. `yidam lint` reads each rule
from the genesis commit. `domain-article-violated` fails on a rule's refusal.
`domain-article-edited` fails when a file there differs from the genesis commit.
`domain-article-unproven` warns on a rule with no cases, or a failing case.
`domain-article-unverifiable` warns in a shallow clone, where no rule is read.

**Nothing changes without the directory.** No derived repository has one yet. An article appended
to the vendored `CONSTITUTION.md` did not survive `yidam-vendor-update`, and none was found.

### A resolution record must name its rounds and positions

**New check, `resolution-deliberation-unrecorded` (#592).** It names a resolution record missing
`rounds:` or `positions:`. It also names a `rounds:` that is not a count of at least one.
PROTOCOL.md has asked for both fields since 2026-08-20. No record in any derived repository
carries them.

**Old records warn. New ones gate.** Git ancestry decides which is which. A record gates when the
commit that added it descends from the commit that put `rounds:` into your PROTOCOL.md. A
repository bootstrapped after 2026-08-20 has that line from genesis, so every record it adds
gates. A repository whose vendored PROTOCOL.md lacks the line only warns, until it re-vendors.

**The repair is two lines of frontmatter.** Write `rounds: 1` if the loop ran once. List every
position file the loop read under `positions:`. A shallow clone cannot see the ancestry, so there
every finding warns.

## cli/v0.16.0

### A multi-line value leaves an inline block that shares its line

**The marker contract (#1137).** `update_regen` wrote a value that holds a newline in block
form. Block form is read by line. The open tag must start its line, and the close tag must
stand alone on its own. An inline block inside a sentence has neither, and the rewrite broke it
two ways. With text before the open tag, the tag became prose and the block was never read
again. With text after the close tag, the next run read on to a later block's close tag. It
then wrote over that block too.

Such a block is now left as it is. An inline block with its line to itself still takes the
block form. SDK parity moves 0.15.0 → 0.16.0.

**What changes for you: nothing, unless a generator returned more than one line into a block
inside a sentence.** No generator does today. `count` returns one number. If one does, `yidam
regen` leaves that block unchanged and `regen --check` does not report it. Move the block onto
a line of its own.

### `AGENTS.md` reads by occasion, and a new generator writes it

**`yidam routes` (#972, RFC-0039).** A new derivation's `AGENTS.md` no longer lists every
prelude file to read before acting. It carries a `<!-- REGEN: yidam routes -->` block instead:
what every occasion reads, then one heading per occasion, each a list of section links. An
occasion is named by the commit verb it ends in. The block is rendered from
`.yidam/.vendor/prelude/routes.yml`, so a re-vendor brings the new routes and `regen --check`
reports a stale block.

An existing derivation's `AGENTS.md` has no markers, and a generator writes nothing where it
finds none. So `yidam regen` leaves the file as it is, and the whole-file list keeps working.

### `yidam migrate routes` puts the routes block into an existing `AGENTS.md`

**`yidam migrate routes` (#1135).** Re-vendor first, so the prelude carries `routes.yml`. Then:

```sh
yidam migrate --dry-run routes   # see which list it replaces
yidam migrate routes             # do it
```

It replaces the bullet list under *Before taking substantive action* with the rendered block.
No other line of the file changes. Commit the result as a `migrate:` commit. From then on,
`yidam regen` keeps the block current, and a stale one fails `regen --check`.

It refuses when the heading is missing or has no list under it. So does a bullet in that list
linking anything but a vendored prelude file. That line is yours.
Each refusal prints the block to paste by hand. `yidam doctor` warns under `routes` until the
block is there.

### The skills README no longer explains where `judge` went

**`sadhana/skills/README.md` (#1077).** The scaffold's skills README ended with a paragraph
about `judge`. It said the skill used to be listed there, and why it left. That is a note about
the template, and every repository installed it at genesis. A reader there has never met
`judge`.

`judge` scores runs of yidam's own bootstrap test harness. It lived in `prelude/skills/`, so
every derived repository vendored it. The bootstrap skill also read it before starting work.
In `cli/v0.2.0` it moved to `yidam/tests/`, beside the harness that calls it. A derived
repository has no copy of that harness.

**What changes for you: nothing.** New repositories get the table only. In an existing
repository, the paragraph under "Inherited from prelude" in `.yidam/skills/README.md` can be
deleted.

### A scaffold for watching a source, where unreachable is not unchanged

**`sadhana/github/workflows/watch.yml` (#1073).** A derived repository polled a source on a
schedule. For 24 rounds the source was unreachable. The job saw no diff, so the build stayed
green.

The new workflow runs a round you write at `.github/watch/round`. It appends one row per round
to `.github/watch/heartbeats.tsv`, and commits nothing else. A round that crashes, or prints no
verdict, is filed `unreachable`. A `watch` job in `ci.yml` reads the ledger. It fails after
seven unreachable rounds in a row, or seven days with no round.

**What changes for you: nothing until you arm it.** The workflow ships with no schedule. The
gate runs only when the ledger exists. An existing repository can copy both workflow changes
from `sadhana/github/workflows/`. The header of `watch.yml` says how to arm it.

### `yidam lint` reads the artifact's links into the corpus

**`broken-object-link` (#577, RFC-0028 Erratum 6).** A repository declaring `[object] paths`
holds a corpus and an artifact that cite each other. A node's link into the artifact was already
checked. A link from a crate README to a node was read by nothing. Deleting the node left it
dead, and no finding named the README.

**What changes for you: new warnings, if you declare an object.** `yidam lint` now reads the
tracked `.md`, `.rs` and `.ts` files `[object] paths` claims. Each relative link into `.yidam/`
must resolve. A dead one is a warning at the line that holds it. Warnings do not fail the
build, and `escalate_after` cannot raise these. Fix the link, or drop it if the node is gone
on purpose. A `#L` range on such a link is now held by the line-citation checks too. A
repository without `[object] paths` sees nothing new.

**`kuten check` gains a `coupling` field.** It counts the links each way. For nodes, decisions
and catalog entries, it says how many the artifact cites and how many cite it. It is `null`
without an object, and for a `projected` corpus. The field is not required in the report
schema, so output from an older CLI still validates.

### A derived repository overrides inherited tasks from `mise.overrides.toml`

**The scaffold ships an include slot for overriding inherited tasks (#1064).** A task in
`mise.toml` cannot override one from `mise.yidam.toml`. In mise, an included task wins over the
file that includes it. Among includes, the later one wins. A repository that needed to replace
an inherited task had to invent a second include. It also had to learn that rule. New
repositories now get `mise.overrides.toml` at genesis, empty and listed last. No vendor update
writes it.

**What changes for you: nothing, unless you want the slot.** An existing repository keeps its
`mise.toml`, which the vendor update does not rewrite. To adopt it, list the file after the
inherited layer:

```toml
[task_config]
includes = ["mise.yidam.toml", "mise.overrides.toml"]
```

A missing include is skipped without a word, so the line is safe before the file exists. A
repository that already keeps its own override include can keep it, or rename it. Do not use
`mise.local.toml`: mise also loads that name as a config file and warns about every task in it.

### `migrate value` renames one value of a closed set

**A value of a declared `values:` set can be renamed as one event (#1120).** Declaring a set
closes it. So `creek` → `stream` could not be done in two steps. Renaming the declaration
first puts every instance in violation. Renaming the instances first puts them outside the
set. `yidam migrate value <class> <property> <from> <to>` does both halves together. It
rewrites the item on the declaration and the value on every instance holding it. It writes a
migration record. Quoting follows what was written. A value outside the set is refused. So is
a rename onto a value already in the set.

### A class declares a closed value set, and `property-type` holds instances to it

**`values:` on a `string` property (#1052, RFC-0044).** A class could not declare the set of
values a property admits. So 40 properties across seven corpora spelled one in the
description, as `extant | demolished | ruin`. Nothing read it there. 33 instances held a
value outside the set their own class documented. A `string` property now declares the set as
`values: [extant, demolished, ruin]` beside `type:`. Declaring it closes it.

**What changes for you: nothing until a class declares a set.** No corpus carries `values:`,
and a property without one is unbounded, as before. Once a class declares the set,
`property-type` reports every instance holding a value outside it and names the set. The
finding gates, as the check always has. Each report is one of two things. A value the set
should have carried is one line on the declaration. Prose in a token field is a value to
restore. The match is exact: `In operation` is not `in operation`. The compiled class schema
now carries the set as `enum`, and the gate is no looser than the schema.

**`migrate retype` into `string` is held to the set.** A set on any other type is carried and
ignored, so it starts to bind at the retype. An instance outside it is reported and blocks
before anything is written.

**A class file carrying `values:` is refused by every earlier CLI.** The class-file schema is
closed. An older CLI would compile the set to nothing and validate the drift as fine. Upgrade
before adopting the field. SDK parity moves 0.14.0 → 0.15.0 and `yidam-core` 0.9.0 → 0.10.0.
Both are for the new `OntologyProperty.values` field, which every compiler emits.

### `phase settle` refreshes the REGEN blocks, and a `gates` generator writes the gate table

**`yidam phase settle` (#1066).** Closing a phase requires the REGEN blocks to be current, and
`settle` never touched them. Every repository ran `regen` by hand one commit before the phase
commit. In the reporting corpus that was 101 of 118 phase commits. `settle` now asks what
`regen --check` asks, refreshes what is stale, stages it, and asks again. The printed sequence
opens with the `regen:` commit when there is one to write.

**What changes for you: a phase with a stale block is not ready.** `settle` used to say
*ready* over a block CI would have called stale. It now says *not ready*, with the remedy.
A block no generator writes is not ready either. Nothing is refreshed from a checkout that
differs from `HEAD`. `settle` names the files and the sync instead. A block generated from
that tree would not hold against the commit. The report carries a `regen` object: what
passed, what is stale, what was staged, and what was dirty.

**`yidam gates` (#1066).** A new generator, run by `yidam regen` with the others. It writes
a table of every `run:` step in `.github/workflows/ci.yml` into the README's `yidam gates`
block. The scaffold's README carries the block in place of the sentence that named three
gates by hand. An existing repository adds the block where that sentence is, and runs `regen`.

### A declared gluon calculator is now refused by `yidam lint`

**`yidam lint` (#1099).** A capability declaring `run = { gluon = "..." }` was only checked when
it ran. A script at a path that does not exist, or one invoking a macro, was quiet until the
step. `lint` now refuses all three failures from the manifest, without invoking a calculator.

The three are reported as separate checks. `calculator-script` covers a path that does not read
and a script invoking a macro. `calculator-scope` covers a name the closed prelude does not bind.
`calculator-type` covers a script that is not `Corpus -> Computed`.

**What changes for you: a corpus with a broken calculator now fails `lint` where it passed.** The
repair is the one the step would have demanded anyway. Nothing here is a new rule about what a
calculator may say — `lint` and `run` call one admission function.

**`calculator-scope` and `calculator-type` need a typechecker.** They are absent from the report
of a binary built without `calculators-gluon`, which is the one `install.sh` downloads. A build
that held no script to the prelude should not report that it did. `calculator-script` is text, so
it gates in every build.

Bless either of the two from a full build and lint from a light one. The entry is carried
(#1114). The light run did not ask the check, so it neither compares the entry nor reports it
stale. It prints the ids it did not ask. A blessing from the light build keeps the entry too.
The same holds for `unrecognized-verb` without `--commits`. An entry under a check no build has
any more is still stale, and still fails.

### A re-fetched artifact record keeps the `redistributable:` the entry already carried

**`yidam catalog-fetch` (#1074).** A record's `vault:` and `redistributable:` are decisions a
person makes. A fetch left both blank on every record it wrote. That is right for a first
capture: nothing an HTTP 200 establishes is a licence. It was wrong for a re-capture. A source
you had cleared produced a new record silent on the question. `vault push` then refused the new
bytes, and one licensing decision had to be re-entered by hand per edition.

Both fields are now carried forward from the entry's latest record for that same location. The
`refresh:` commit body names each field it carried and the digest it came from. A licence on a
new record is reviewable as continued rather than established.

**What changes for you: a re-capture may now arrive already cleared.** The assertion is still
yours. The command reproduces the record you wrote and never invents one. A first capture is
unchanged and still records neither field. Only the latest record for a location is consulted.
Change your answer and every edition after it inherits the new one.

**Entries whose latest record the old command wrote need one edit.** That record is silent, and
a silent record carries nothing forward. Nothing here can tell a silence you intended from one
the command left, so it does not guess. Put `redistributable:` on the newest record for that
location once, and `vault:` if you had one. It carries from there. A record with no `from:` names
no location and is never a source for a carry. Those are written by hand or by a bulk importer.

### A REGEN block written on one line stays on one line

**The marker contract (#1094, RFC-0043).** `update_regen` wrote every block the same way. A
newline after the open tag, the content, a newline before the close tag. A block written inside
a sentence came back as four lines, the sentence broken across them. That is the shape
RFC-0043's `count` generator needs, and the reason no generator writes one today. A block whose
body holds no newline is now written back without newlines. It stays where its author put it.

**What changes for you: nothing, unless you had already written one.** No generator emits an
inline block today, so no existing document changes shape. If you hand-wrote one and watched
`yidam regen` unwrap it, it will now survive. A value holding a newline of its own still goes
back in block form. It cannot fit on the line. A body that did not match its form would be
rewritten on the next run.

### `update_regen` finds the block `scan_markers` sees

**The marker contract (#1094).** The two halves of the contract located a block differently.
`scan_markers` required the open tag to begin its line. `update_regen` searched the bytes and
took the first *prefix* match. Three consequences, all silent:

- A block in the middle of a line was invisible to the reader and rewritten by the writer.
- A block at column 0 whose close tag sat alone on a line swallowed the *next* block too.
- `update_regen` matched a command that merely began with the one asked for.

There is now one locator. `update_regen` asks `scan_markers` for every block. It updates each
one whose command is *equal* to the one requested — every one, not the first.

**What changes for you: a document with two blocks for the same generator now updates both.**
That was the intent all along. The old behaviour updated the first and left the rest stale.
`regen --check` then reported drift the command could not clear. A command that is a prefix of
another generator's name no longer matches it.

### A capability may declare a typed calculator

**`.yidam/capabilities.toml` (#1091, RFC-0042).** `run` takes a second shape. A table naming one
gluon script sits beside the sequence it has always taken:

```toml
run = { gluon = ".yidam/capabilities/travel-tier.glu", calls = 2000000 }
```

The script's entry point is declared `Corpus -> Computed`. It is applied in this process. So a typed
calculator gets no scratch tree, no child process, and none of the five environment variables.

**What changes for you: nothing, unless you write the new form.** Every existing `run = ["sh", …]`
parses and runs as before. A receipt already committed for one keeps its bytes.

Two things are worth knowing before you write the table form. A typed calculator must declare its
own `.glu` under `reads`, the same rule the shell arm has. A declaration that does not is refused by
name. The script's digest goes in the receipt and in the input state, so editing a calculator makes
its step stale.

The arm is also behind `--features calculators-gluon`, which is **outside** the default set. The
binary `install.sh` downloads parses the declaration and plans it. It then declines that step by
name, and says which feature would run it. A corpus that wants the downloaded binary to run it
writes the sequence form.

### `regen --check` reports a block no generator writes

**`yidam regen --check` (#1062).** A REGEN block whose command names no generator used to be
skipped in silence. Nothing wrote it, nothing reported it, and the gate passed. It now fails,
naming the file and the command.

**What changes for you: a repository that passed may now go red.** The cause is a marker
whose name is wrong, usually a typo. The block has been stale since it was written. Correct
the name, or delete the block. `yidam regen` does not clear it, because no generator carries
that name.

Only commands beginning `yidam` are judged, so a block your own tooling refreshes is
untouched. Measured across twenty-two repositories carrying REGEN blocks, the check found
none, so most upgrades will see no change.

### `yidam count` — a number in prose, checked against the graph

**New command and new REGEN generator (#1071, RFC-0043).** `yidam count <query>` prints how
many nodes a query matches. With no query it is the generator `yidam regen` runs: it refreshes
every `<!-- REGEN: yidam count <query> -->` block in the tracked markdown set. Inline, so the
number sits inside its sentence. A figure published in prose is now checked by
`yidam regen --check` instead of remembered.

**What changes for you: nothing until you write a block.** No existing document has one. To
adopt it, replace a hand-counted figure with a block and run `yidam regen`:

```markdown
The map has <!-- REGEN: yidam count district -->44<!-- /REGEN --> districts.
```

Two things are worth knowing before you do.

A query that does not typecheck **refuses its block and fails the run**. It does not write a
`0`. A query that cannot run has not counted zero of anything. The block keeps what it holds,
and the error names the file, the query and the diagnostic. Under `--format json` the run emits
no report at all, so read the exit code.

A block naming no query — `<!-- REGEN: yidam count -->` — is reported as *unclaimed*, not
written. No run can fill it. That verdict's wording changed with this release. It used to say
the command named a generator that does not exist. It now says the command is one no generator
writes, which is the true statement for this block.

### `migrate retype` requotes an instance instead of refusing it

**`yidam migrate retype` (#1044).** Retyping to `number` now unquotes an instance holding
`"24"`. Retyping to `string` or `date` quotes a bare `24`. Both are repairs `property-type`
already named, carried out on the instances and nowhere else.

**What changes for you: the command writes where it used to refuse.** A retype across the
quoting boundary used to exit nonzero. It now edits each instance value, and the corpus still
passes its own gate. A value with no number in it still refuses, and names what it tried.
`about 24` and `~24` are unchanged.

### `malformed-yaml` reads your catalog and your decisions

**`yidam lint` now gates on a catalog entry or a decision record whose YAML does not parse
(#1056).** The check covered instances and classes. The other two records read through
`unwrap_or_default()`, which turns a file nobody can read into a record declaring nothing. One
corpus lost a catalog entry's TTL for its whole history, and a decision record that governed a
phase. One unclosed quote each.

**What changes for you: a lint run that passed may now fail.** Nothing about your corpus
changed. What changed is that the silence ended, and the file the finding names was never being
read. The repair is the parse error the finding quotes; it carries the parser's own line and
column.

Two states are worth knowing before you look.

A catalog entry whose frontmatter did not parse was read as `obtained: true`. `obtained:` was
absent from the empty record, and absent means obtained. It carried no TTL, no `used-by` and no
artifacts, so `catalog-expired`, `catalog-used-by-drift` and `catalog-artifact-malformed` each
passed with nothing to check.

A decision record that did not parse was read as a record with no `id:` and no `summary:`.
`yidam decisions` renders that under the file's stem, with an em dash. It is how the log renders
a record nobody has filled in.

A file with no frontmatter, and a file with nothing in it, are both unchanged. Neither has
contradicted anything, and neither is reported. A frontmatter block that opens with `---` and
never closes **is** reported: an opened header claims a document follows.

Every other finding about an unreadable file is suppressed, as it has been for instances and
classes since #676. Fix the parse error and they come back, correct this time.

### `retrieve` takes a `where`, and the index carries the properties it reads

**`yidam retrieve --where '<predicate>'` (#1029, RFC-0041).** The text inside a `query` step's
`[...]`, verbatim: `--where 'began<=1893,ended>?1893'`. Same grammar, same check, same
comparison, applied before the `k` cut. It returns the rows `query` would, ranked.
The MCP `retrieve` tool takes the same string as `where`. A predicate that cannot be asked is
rejected with `query`'s code. An empty answer the predicate caused is `predicate-unsatisfied`.

**What changes for you: re-embed and re-index.** The index gains a `properties` column holding
each row's declared `date` and `number` values. An index built before this reads as it did, and
`retrieve` without a `where` is unchanged over it. A `where` against it is refused as
`where-unindexed`. The repair is the two commands you already run:

```sh
yidam embed && yidam index-build
```

The same re-index repairs #1047. Every `corpus.arrow` before this held the first ten rows of
its corpus, whatever `meta.json` said. The export read them back through a query with
lancedb's default limit. `retrieve` on a local index and the web shell read that file. A
`class-unindexed` answer over a class the corpus holds was this.

The embedding record gains a `properties` object, absent where a node has no ordered property.
A corpus without one writes the records it wrote before. The SQLite export gains a
`properties` column. `meta.json` lists the index's `columns`.

**A remote index does not carry the column.** `index-push` leaves it behind on purpose, and a
server backed by one refuses a `where` as `where-remote`. Keyword search answers one in every
build.

**MCP contract 0.25.0 → 0.26.0.** `retrieve` gains an optional `where`. A client built against
0.25.0 never sends one and sees the response it saw.

### A property can be a number, and a number can be ordered

**`type: number` exists (#1030, RFC-0040).** Declare it on a class property, and write the
values unquoted: `length_km: 24`. A quoted `"24"` is text, and `property-type` now says so.
The four ordering operators are licensed on it, and `=` compares numerically. So
`reach[length_km>9]` returns the reach measuring `10`, and `length_km=7.0` matches a stored `7`.

**A unit is declared once, on the column.** `unit: km` sits beside `type: number` on the
declaration. Instances carry bare numbers, and the compiled class schema publishes the unit
as `x-yidam-unit`, an annotation nothing validates against. A class file carrying `unit:`
is refused by every earlier CLI's class-file schema, which is the correct refusal.

**MCP contract 0.24.0 → 0.25.0. SDK parity 0.12.0 → 0.13.0. `yidam-core` 0.7.0 → 0.8.0.**
`unordered-property`'s message names `date` and `number`; the code is unchanged.
`OntologyProperty` gains `unit` in all three SDKs. In Rust that is a new public field on a
struct a caller can write as a literal. The crate moves a minor version for it. A client built against 0.24.0 never asks to order a number, so nothing it
does today behaves differently. Nothing on disk changes: no corpus has a `number` yet.
`examples/streamflow` retypes `reach.length_km` and its two instances drop their tildes.


### `doctor --strict` now asks about `.yidam/computed/`

**`doctor` gained a `computed` question (#1028).** A calculator's `writes` glob governed the
executor and nothing else. So a corpus could compute an answer, commit it, and have no surface
that read it back. `doctor` now reads what is in `.yidam/computed/`. It attributes each file to the
capability that declares it, and says whether the answer still stands.

**What changes for you, and only if you have that directory.** A computed file is now a `warn`
when its inputs have moved since its receipt. So is one whose bytes are not the ones the receipt
recorded. Both were silent before. `doctor` still passes on a warning; **`doctor --strict` does
not.** So strict CI that was green yesterday can go red today, with no file changed. The repair is
the one the check prints: `yidam run`, then commit what it lands.

**The window right after a run reads differently from a stale answer.** `yidam run` writes a commit
and deliberately leaves your working tree alone. Between the run and the sync, the files it produced
are at HEAD and not in your checkout. That is its own warning, remedied by
`git restore --source=HEAD --worktree --staged -- .yidam/`, rather than a report of never having
run.

**A file that is not a signal table is not a problem.** Reading requires a top-level
`format_version: 1` and a `signals:` list. Anything else is listed and ignored.
[cli-reference](cli-reference.md) has the shape, and RFC-0026 §4.2 the argument.

### `yidam embed` attaches computed signals

**An embedding record now carries a `signals` object (#1028)** where a signal table names that
node. The key is **absent** where there is none. So a corpus that computes nothing writes the
records it wrote before, byte for byte. An index already built stays valid.

**What changes for you.** If you have signal tables, re-run `yidam embed` and `yidam index-build`
to pick the signals up. Nothing forces this. The records you have are still readable, and a stale
one carries no signals rather than wrong ones. Signals are not part of the embedded text, so the
vectors do not move.

### The keyword arm can rank

**`retrieve` without a vector index now ranks by BM25 (#1026).** It scored the fraction of query
terms a node held. Every node holding all of them scored exactly `1.0`. The tie broke on the node
id. So a two-term query over forty matching nodes returned the first `k` alphabetically.

**This is the only retrieval a released binary performs.** `--features vector-read` is not in the
release matrix. So the shipped channel degrades to keyword search, and that arm could not order its
answers.

**What changes for you.** The same nodes come back. Only the order is new. A short node about your
query now outranks a long one that merely mentions it. A rare term outweighs a common one.

**A degraded `score` is no longer a fraction of one.** BM25 is unbounded. Across the walkthrough
corpora in this repository the anchor score now lands between 3 and 6. Every one of them used to
read exactly `1.00`. Nothing dropped out: the IDF is the `+1` variant, which stays positive even
for a term every node holds.

**An anchored `query` ranks the same way**, over the step's candidate classes. `retrieve` also
reaches installed dependencies, so the same term can weigh differently in the two arms. That
follows from the candidate sets, which differ on purpose.

### `yidam serve --mcp` can say whether a corpus has ever been read

**`serve --mcp` wrote nothing at all before this (#719).** Not a log, not a counter, not a cache.
Thirteen tools dispatched, returned, and the process forgot. So this repository could say who
asserted every node, and when, and under what review. It could not say whether any node had ever
been **read**.

**One key turns the other side on**, in the corpus's own `.yidam/config.toml`:

```toml
[serve]
record = true
```

With it, one line goes to `.yidam/record/calls.jsonl` per `tools/call`, over either transport:

```json
{"at":1758758400,"commit":"2bb499a","tool":"retrieve",
 "args_digest":"sha256:9f3a…","outcome":"ok","results":3,
 "degraded":true,"rejected":false,"ms":12}
```

That makes four questions answerable that were not. Which queries came back empty — previously
discarded, and the most direct evidence of what a corpus is missing. Whether the degraded keyword
path served real traffic. `retrieve` always reported `degraded` per call, and nothing aggregated
it. So *this corpus has answered from keyword search for a month* was not a statement anyone could
make. Whether anything ever acted on a clock. And how much of the read surface is used at all.

**Nothing changes for a corpus that does not write the key**, which is every corpus today. Absent,
the server writes nothing, exactly as before.

**Your query text is never recorded.** A digest of the arguments and nothing else, on both
transports. Over `--http` a server answers callers it cannot authenticate. The record must not
become a file of their questions. The digest is stable, so the same call digests alike.

**`.yidam/record/` must be gitignored.** A server that declared `record` refuses to start until it
is. A derived repository gets the entry from the template's own `.gitignore`. A repository that has
diverged needs the line added. The check asks `git check-ignore`, so `.git/info/exclude` or a
global ignore file satisfies it too. The rule is `vault materialize`'s. The reason is related: this
project's protocols prescribe `git add -A`, and a tracked record dirties the tree after every
served session.

**The file is a staging buffer, not the record of last resort.** *The history is the graph*, and
folding this into a `refresh:`-class commit is a scheduled run. `git commit-tree` on the read path
would make the cheapest tool call the most expensive thing the server does. A record of what was
retrieved is **operational** under RFC-0026. So it needs no new authority concept and no author.
That fold is not built yet (#1018), and neither is a report over it (#1019).

### `yidam overlay` copies what git tracks

**Each subtree `overlay` copies is now the tracked set under it (#984).** `yidam/`, `sadhana/`
and `samudaya/` used to be walked on the filesystem, minus a list of names. That list is the one
#912 took away from `yidam clone`. It was left standing here. Measured against a working
checkout, six gitignored paths under `yidam/` were reached by no entry in it. Two `.astro/`
build caches. Two `junit.xml` reports. The compiled VS Code extension, and a pytest cache. All
six travelled into every repository `overlay` was run against. That is the half of bootstrap
where the target already holds someone's work.

**What changes for you.** An overlay from here adds no build output and no editor caches.
Nothing tracked stopped travelling. As with `clone`, an uncommitted file in your yidam checkout
will not reach the target. Commit it, or at least `git add` it.

**`overlay` now refuses a source it cannot read a tracked set from.** It does not fall back to
walking the directory. A fallback restores the whole hole in the circumstance nobody tests. The
source has to be a git checkout anyway. The `.yidam.toml` pin it writes is read from that same
git directory.

### `malformed-yaml` reads `.yidam/corpus/universal.yml` too

**`yidam lint` now gates on a universal-declarations file whose YAML does not parse (#1081).**
The check covered the four records a corpus is written in after #1056. The fifth file a lint run
reads was still read through `unwrap_or_default()`. A single unclosed quote in it read as a file
declaring no universals. Every check that consults them then passed over an empty list. A gate
reported clean over declarations it had not read.

**What changes for you: a lint run that passed may now fail.** Nothing about your corpus
changed. The finding names `.yidam/corpus/universal.yml` and quotes the parser's line and
column. Every other finding about that file is suppressed until it reads. A repository with no
such file is unchanged and is not reported. Absent is a legitimate answer; unreadable is not.

### A document whose `yidam:` block is not a findings record is reported

**New `findings-malformed` check (#1081).** An instance or catalog entry may carry a `yidam:`
block in its frontmatter holding findings. The block is ordinary YAML, so the *file* parses.
`malformed-yaml` has nothing to say about it. But a block of the wrong shape decoded to no
findings at all, silently. Three shapes did, all of them legal YAML:

- A list where a mapping was wanted.
- A bare string.
- A mapping whose keys are not the record's.

Each read as a document with no findings.

**What changes for you: a document carrying a block nothing could read now fails the gate.** The
finding quotes the decoding error. A document with no `yidam:` block is not reported, and neither
is one whose block reads. A file whose *frontmatter* is broken is reported by `malformed-yaml` as
before and is not attributed to the block.

### `yidam doctor` counts all four records, and reads your bundle manifests

**`yidam doctor` (#1081).** The corpus line counted instances and classes. It printed
`N file(s), all readable` on a repository with an unreadable catalog entry or decision record.
That is the same silence `malformed-yaml` had before #1056. It was in the command people run to
ask whether a repository is sound. The line now counts all four records, and a failure names how
many of how many do not parse.

**The corpora line now reports an unpacked bundle whose `manifest.yml` does not parse.** That
file is where a dependency's commit, genesis digest and index model are read from. Every field
in it is optional, because an older bundle format legitimately omits them. So a manifest nobody
could read was indistinguishable from an old one. It also switched off the shadow check, which
compares genesis digests and stays quiet when either side is unknown. `tonpa install` now warns
on the same condition as it writes the file.

**What changes for you: `doctor` may now fail where it passed.** The remedy for a manifest is
`mise run tonpa-install`. The remedy for a corpus file is `yidam lint`, which quotes the parse
error. A dependency that is not installed is reported as not installed, and not also as
unreadable.

### `samudaya audit` says when a seed's header did not parse

**`yidam samudaya audit` (#1081).** A seed whose frontmatter does not parse was read as a seed
declaring nothing. The audit then reported the fields it found missing — `kind:` first — rather
than the reason it found nothing. The parse error is now reported for that file. The field-level
complaints are not, since none of them was measured. A seed with no frontmatter at all is
unchanged: it has contradicted nothing.

## cli/v0.15.0

### `yidam clone` copies what git tracks, and refuses a source that is not the template

**A clone is now the tracked set of the checkout it is run from, minus `NOT_INHERITED` (#912).**
It used to walk the working tree and subtract a list of names. A clone taken from a working
checkout was 2,931 files and 22.7 MB. Of that, 1,436 files and 14 MB was `.claude/worktrees/`.
It was gitignored the day that entry was written, and absent from `git ls-files` all along.
The same hole delivered `.local`, and `dist` against `dist-*/` was #900.

**What changes for you.** A derived repository created from here carries no build output, no
install prefix and no agent scratch directories. The same clone now measures 1,433 files and
15 MB. Nothing tracked stopped travelling: the exclusions are unchanged, and every one of them
is a path somebody committed on purpose.

**An uncommitted file in your checkout will not reach the new repository.** That is the point
of the change, and it is the one way it can surprise you. If you were editing the template and
cloning to test the edit, commit it first — or at least `git add` it.

**`clone` now refuses a source that is not the template (#913).** It copies the directory it is
run from, and nothing asked what that directory was. From an empty directory it wrote a target
holding one file, `.yidam.toml`. Quickstart §3 leaves the reader in a copy of
`examples/streamflow`. From there it copied 21 files of another domain. It printed
`Pinned to yidam 2261d6e2` — streamflow's own genesis commit, labelled as a yidam pin. Both
exited 0.

**What changes for you.** `clone` and `overlay` are run from a checkout of yidam. An installed
binary carries the CLI, not the template, so this is the prerequisite:

```sh
git clone https://github.com/goedelsoup/yidam && cd yidam
yidam clone ~/my-corpus
```

The test is `yidam/prelude/` and `sadhana/`. Those are what a *derived* repository does not
have: bootstrap vendors the prelude away and consumes the scaffold at genesis. So a derived
repository is refused too. To move a corpus, copy the corpus.
### A clone that has not been bootstrapped is a state, not a failure

**`yidam doctor` reports a fresh clone as a `warn` and exits 0 (#914).** It used to report
`fail  repository  … is a git repository with no .yidam/`, with the remedy `yidam overlay .` —
overlaying the template onto a copy of the template. `graph-check`, `lint` and the other gates
said `not a yidam repository … Derive one with 'yidam clone <target>'`, naming the command
whose output the reader was standing in.

`.yidam/` is written at genesis, which is step 8 of the bootstrap dialogue. Between `clone` and
genesis a repository has a pin and no corpus. That is not a fault. It is the state bootstrap
starts from, and all three reports now name it and point at `BOOTSTRAP.md`.

**What changes for you.** A CI job that runs `yidam doctor` and keys on the exit code now
passes here, where it used to fail. Three conditions together recognise the state: `.yidam.toml`
present, `.yidam/` absent, and at most one commit. A repository that has been worked in and has
*lost* its `.yidam/` is still a `fail`, with the older message. That is a breakage rather than a
beginning.

**`doctor --strict` still refuses it**, which is the reading a CI job wants. Nothing that gates
on a corpus started passing: `graph-check`, `lint`, `export`, `schema` and `bundle` exit 1 as
before. Only what they say changed.

### `yidam --help` is short, and `--help-all` is the full listing

**`yidam --help` now prints thirteen commands instead of fifty-eight (#921).** It ran to ninety
lines, and the eleven `<!-- REGEN -->` generators — `corpus-index`, `crates-index`,
`bundle-status` and the rest — printed above `graph`, `retrieve` and `query`, which are what
the tool is for. A reader opening it to find out what `yidam` does met a maintenance surface
first.

**What changes for you.** Nothing about the commands themselves: every one still exists, still
takes the same flags, and `yidam <command> --help` is unchanged. What moved is where the whole
roster is printed. `yidam --help-all` is the ninety-line grouped listing, `*` markers and all.

**If you parse `yidam --help`, read `--help-all` instead.** A script deriving the command set
from the short listing will now see thirteen commands, not fifty-eight. One deriving the set
that writes will see five, not thirty-two. Neither will fail while doing it. That is the one
way this change is quiet, so it is the one worth checking. `docs/cli-reference.md` documents
the full surface, and a gate holds it to `--help-all`.

`yidam` with no arguments now prints the short listing. It used to print an error about a
missing subcommand. Both exit 2; only the text changed.

### The `web-install`, `web-dev` and `web-build` tasks are gone

**`packages/web/` has been deleted, and its three inherited tasks with it (#942).** The
browser shell read an exported `.yiz` bundle. #236 closed it by decision. The tasks outlived
that decision in `mise.yidam.toml`, which every derived repository inherits.

**What changes for you.** `mise run web-install`, `mise run web-dev` and `mise run web-build`
no longer resolve. In a derived repository they could not run anyway. Each began with `cd
packages/web`, and the shell was never part of the scaffold. The removal makes that visible
in the task list rather than at the prompt.

Nothing replaces them. RFC-0030 records why a rendered reader is a derived repository's own
object, not a template surface.
