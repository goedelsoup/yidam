# Configuration

Choose the file that controls the behavior you want to change.
A small graph can run checks and serve MCP without these four files.

| File | Purpose | Who updates it |
|---|---|---|
| [`.yidam.toml`](#yidamtoml) | Template revision and associated release | `clone`, `overlay` and `mise run yidam-vendor-update` |
| [`.yidam/config.toml`](#yidamconfigtoml) | Project settings for checks, search and agents | You |
| [`.yidam/lint-baseline.yml`](#yidamlint-baselineyml) | Findings the project already knows about | `yidam lint --init-baseline` or `yidam lint --bless` |
| [`.yidam/tonpa.toml`](#yidamtonpatoml) | Other graphs this project uses | `yidam tonpa add` |

## Common settings

| Task | Setting |
|---|---|
| Choose how often to review sources | [Default source lifetime in days](#catalog-ttl_days) and [review intervals](#due) |
| Change semantic search | [Embedding model](#index-model), [model cache](#index-cache_dir) and [build performance](#index-batch_size-threads-session_options) |
| Control agent access | [Draft permissions](#serve-act), [available tools](#serve-tools) and [request logging](#serve-record) |
| Diagnose a configuration error | [Unknown keys](troubleshooting.md#config-names-a-key-nothing-reads) and [editor settings](#editor-settings) |
| Override a setting for a process | [Environment variables](#environment-variables) and [credentials](#credentials) |

## `.yidam.toml`

This generated file records the [template pin](vocabulary.md#checks-and-revisions) at the repository root. You rarely need to edit it.

```toml
[yidam]
origin    = "git@github.com:rigpai/yidam.git"
commit    = "88edd17f4c2a1b09e3d5f7a8c6b4e2d1a9f0c3b5"
committed = "2026-08-27"
release   = "cli/v0.16.0"
cli       = "0.16.0 (ce5e738)"
```

| Field | Meaning |
|---|---|
| `origin` | Where the template came from |
| `commit` | **The resolvable pin** — what the re-vendor procedure and CI check out |
| `committed` | That commit's author date — i.e. how old the vendored prelude is |
| `release` | The nearest `cli/vX.Y.Z` release at or behind that commit, which the pin installs, as `<tag>+<n>` when `n` commits follow it, or `"unreleased"`. [`due`'s `template` clock](cli-reference.md#template-how-far-behind-the-origin) counts from it |
| `cli` | The `yidam` binary in use when the file was written: version and build commit. Often not the one the pin installs |

### `[build]` — yours, and preserved

```toml
[build]
features = ["export-sqlite"]
```

| Field | Meaning |
|---|---|
| `features` | Features this repository's `yidam` binary must have beyond the released default set |

Every path that can produce a binary reads it:

| Path | What it does |
|---|---|
| `mise run yidam-build` (download) | asks the downloaded binary's `--version` and compiles instead if it is short |
| `yidam-build-source` (compile) | passes it to `cargo install --features` |
| `mise run worktree-setup` | runs `yidam-build` if a binary it finds is short |
| `mise run yidam-vendor-update` | withholds the `[tools]` entry, so `mise install` cannot make the swap |

On a Linux host below glibc 2.39, `yidam-build-source` compiles the default set without
`vector-read` and adds these features to it. If a declared feature asks for `vector-read`, it
warns and compiles what you asked for.

Declare features here. A template update replaces `mise.yidam.toml`. In `.yidam.toml` it moves the
five `[yidam]` fields above and keeps every other byte, your own tables and comments included.
It stops before changing anything if it cannot edit the file.
The list may take one line or several, and any TOML spelling of the table works. If a task cannot
read the list, it stops and names the line. It does not build or download anything.
The updater can still use a release that includes every requested feature.

A template pin written before `cli/v0.37.0` also has a `template` field. It named the nearest tag
of a `v*` series that [ended at `v0.26.0`](versioning.md#layer-1--template). Nothing reads it, and
the second re-vendor after the upgrade drops it. A script that read it should read `release`.

`committed` is the *pinned commit's* date, not the date this repository ran the vendor step.
That is what makes `yidam doctor`'s prelude-age check meaningful.

This file is also how the editor surface decides which binary may speak for a corpus. It
records which yidam governs the repository, and only that one gets to say.

## `.yidam/config.toml`

Add the sections your project needs. Check each key’s default below before removing a setting.
An unknown key can stop commands from running.

Bootstrap supplies a commented list of settings alongside active choices.
For example, new scaffolds set [`act = "when-identity"`](#serve-act).
Review the active values in your own file.

Bootstrap also copies `.yidam/config.schema.json`, a JSON Schema derived from the binary's own
config types. The scaffold's first line, `#:schema ./config.schema.json`, points a TOML
language server at it, such as Taplo or Even Better TOML. The editor then completes keys and
marks an unknown one before any command runs. A repository made before the schema shipped can
copy it from `sadhana/config.schema.json` and add the same first line.

The following values illustrate individual settings. Review the permissions and paths before adopting any of them.

```toml
[lint]
escalate_after = 100

[propose]
withdraw_uncited_after = 400
revise_class_after = 5
open_gap_after = 20

[catalog]
ttl_days = 180

[due]
questions_after = 100
phases_after = 60
index_after = 25
superseded_after = 14

[due.declined]
index = "due-clocks"

[doctor.declined]
routes = "agents-by-hand"

[index]
model = "BAAI/bge-small-en-v1.5"

[object]
paths = ["web/**", "crates/**"]

[derive]
paths = ["dossier/**"]

[schema]
owner = "repository"

[serve]
act = true
offline_sources = true
record = true
tools = ["retrieve", "get_node", "open_questions"]
```

For a [shared vector index](cli-reference.md#index-and-embeddings), configure `[index.remote]`.
For [artifact storage](artifact-vaults.md), configure `[vault.<name>]`.
Both sections require additional fields. The scaffold lists them in comments.

### `[lint] escalate_after`

Set how many commits touching the corpus a dated warning can survive before it becomes an error.
Omit this key to keep warnings at their original severity.

#### It reaches one check, and the report says which

"A dated finding" is a small population. Escalation needs two things at once: this threshold,
and a finding carrying a clock. Most checks date nothing. So most of the report is unreachable
by *every* value of `escalate_after`. Arming it today escalates aged `orphan-in` findings and
nothing else.

That is not a number to keep here, where it would go stale. Each check declares it instead.
`yidam lint --format json` carries the declaration on every check, including the ones that
found nothing. That is the case that matters when you are deciding whether to adopt:

```
$ yidam lint --format json | jq -r '.checks[] | select(.escalation_eligible) | .id'
orphan-in
```

`yidam lint --explain` says the same thing beside a check it is already printing.

`escalation_eligible: true` does not mean anything escalated. That is
`violations[].severity`, and it also depends on this number being set. True means the
threshold can reach this check at all.

**Worth reading before deciding not to adopt.** Suppose your report is mostly one undated
finding shape. Arming this changes nothing about that shape. So "most of our findings are
awaiting an editorial pass" is not by itself an argument against it.

#### A set value is named where the build fails

When this key is set, `yidam lint` opens its report with one line naming it.
It does so only when the run includes a check that dates its findings:

```
lint: `[lint] escalate_after = 100` in .yidam/config.toml — a dated finding older than 100 corpus commit(s) fails the build
```

`--format json` carries the same number as `gate.escalate_after`. Unset, both say nothing.
Nothing requires this. RFC-0024 forbids only loosening a gate silently, and this key tightens
one. It is shown because a person asking why a build failed reads `lint`, not this file.
`doctor` does not report it. RFC-0028's Erratum 9 records the decision.

### `[propose] withdraw_uncited_after`

Corpus-touching commits an uncited node may hold before [`yidam propose`](cli-reference.md#propose-is-deliberately-small)
drafts its withdrawal.

Absent means no withdrawal is ever drafted, which is every corpus until someone turns it on.

**This is not `escalate_after` under another name.** `escalate_after` declares when a finding
becomes a build failure — a statement about the gate. This declares when an uncited node stops
being a sweep in progress and becomes over-collection — a statement about the corpus. A
repository may reasonably hold the first and not the second, and most will. Failing the build
asks a person to look; drafting a deletion decides what they would have concluded.

### `[propose] revise_class_after`

Instances that must show a class lacks a declaration before [`yidam propose`](cli-reference.md#propose-is-deliberately-small)
drafts it. It counts nodes and not links. One number holds for all three drafts: a relationship to
declare, a set to close and a policy to state. `0` reads as `1`.

Absent means no class change is ever drafted. `yidam fit` reports the same rows either way.

How many instances make a kind depends on how many the corpus holds, so no default is offered.
`yidam fit` prints the counts to choose from. A coinage below the number is not a fault, and
neither is one above it: nothing gates on this key.

A person [declines a draft](cli-reference.md#refusing-a-draft) in a decision record, and it is not drafted again.

### `[propose] open_gap_after`

Recorded calls that must hit one gap before [`yidam propose`](cli-reference.md#a-question-raised-from-usage)
drafts an `open:` question for it. A gap is a class with no instance, or a relationship no instance
authors. `0` reads as `1`.

Absent means no question is ever drafted from usage. `yidam fit` reports the same gaps either way.

**It counts calls, not distinct questions.** One question asked of two machines has two ids in the
record, so a count of questions would run high.

It reads only `.yidam/consumption.json`, which `yidam record --fold`
commits. So it needs `[serve] record`, and calls not yet folded do not count.

### `[catalog] ttl_days`

Set the default number of days before a catalog source needs review.
An entry’s own `ttl_days:` takes precedence. Without either setting, the entry never expires.

For entries with every file location pinned to a commit, `due` checks for changes instead of age.

### `[cluster]`

What `yidam cluster workflow` needs to write an Argo manifest, and what `cluster admit` caps.
Every key outside `git_auth`, `[cluster.names]`, `[cluster.pod]`, `[cluster.cleanup]` and
`[cluster.github_app]` has a flag that overrides it. See
[cluster-runs.md](cluster-runs.md).

```toml
[cluster]
remote = "git@github.com:you/corpus.git"
branch = "main"
image  = "ghcr.io/rigpai/yidam-cluster:<version>"
vault  = "default"
namespace = "yidam"
max_open_proposals = 1
```

`remote` and `image` have no default, and the generator refuses without them. `branch` is
`main`. `vault` names a `[vault.<name>]` table, and its `url` is the workflow's `vault-url`.
`namespace` is written into the manifest's metadata when set.

`max_open_proposals` is the cap `cluster admit` reads. A run that would propose while that
many `propose/*` branches stand open on the remote is not admitted. Absent means no cap.
Every local writer of a `propose/*` branch reads it too: `propose`, `run`, `import`, `gather`
and `dispatch`. The MCP `doubt` tool reads it as well. At the cap, none opens a new branch. Re-proposing onto a branch that already
exists is still allowed. This
is the throughput judgement RFC-0026 §3 leaves to the corpus. It never decides what a run may
author.

`git_auth` is what the lander pushes with. `deploy-key`, the default, is an SSH key.
`github-app` is a GitHub App's private key, from which the lander mints a token per push:

```toml
[cluster]
git_auth = "github-app"

[cluster.github_app]
app_id  = 123456
api_url = "https://github.example.com/api/v3"
```

`app_id` is required. `api_url` is for GitHub Enterprise Server and defaults to
`https://api.github.com`. The generator refuses a `remote` that names no GitHub repository,
and an `api_url` that is not HTTPS. It also refuses the table without
`git_auth = "github-app"`, since the lander would ignore it. See
[cluster-runs.md](cluster-runs.md#push-as-a-github-app).

`[cluster.names]` sets the Kubernetes objects the workflow refers to by name. Each defaults to
a name derived from the corpus, its root directory's name lowercased:

```toml
[cluster.names]
service_account = "yidam-corpus-run"
git_read        = "yidam-corpus-git-read"
git_write       = "yidam-corpus-git-write"
vault_secret    = "yidam-corpus-vault"
vault_claim     = "yidam-corpus-vault"
events_account  = "yidam-corpus-events"
webhook_secret  = "yidam-corpus-webhook"
```

`events_account` and `webhook_secret` are read only by `--on-push`. The first is the account
the Sensor creates the run as. The second holds the secret a push is checked against.

The defaults differ per corpus, so two corpora in one namespace share no write key. Override
one only to keep a name you already have. Two corpora given one `git_write` share its key.
The generator refuses a name Kubernetes would refuse: lowercase letters, digits, `-` and `.`.

`[cluster.pod]` sets what every pod requests, may use and may run for. The values shown are
the defaults:

```toml
[cluster.pod]
cpu_request      = "250m"
memory_request   = "512Mi"
cpu_limit        = "2"
memory_limit     = "2Gi"
deadline_seconds = 3600
```

A quantity is spelled as Kubernetes spells it, and the generator refuses one it would refuse.
A capability may set any of these keys under `[capability.<name>.cluster]` in
`.yidam/capabilities.toml`. Only that step's pod changes, and each key it leaves unset comes
from here.

`deadline_seconds` directly under `[capability.<name>]` is a different key. It bounds the step's
process, and a local `yidam run` allows ten minutes where it is absent. In a pod it holds where
it is declared, and the ten-minute default does not apply.
[The `run` section](cli-reference.md#run-is-a-plan-and-only-an-operational-commit-advances-your-branch) has the rest.

A step on a cluster is handed the same environment as a local run. That is `PATH`, `HOME`,
`TMPDIR`, `LANG`, `LC_*`, `TZ`, `TERM`, its contract, and the names its `pass_env` lists.

`[cluster.cleanup]` sets when Argo deletes a finished run:

```toml
[cluster.cleanup]
pod_gc                = "OnPodSuccess"
seconds_after_success = 86400
seconds_after_failure = 604800
```

`pod_gc` is Argo's `podGC` strategy. The two `seconds_*` keys are the workflow's `ttlStrategy`.

`[cluster.egress]` is what [`yidam cluster network-policy`](cluster-runs.md#limit-what-each-pod-reaches)
lets each pod reach. A NetworkPolicy cannot name a host, so each key is a list of CIDRs:

```toml
[cluster.egress]
executor = ["172.18.0.2/32"]
remote   = ["140.82.112.0/20"]
vault    = ["10.20.0.0/16"]
sts      = ["10.20.8.0/24"]
```

`executor` is the API server's endpoint addresses. Argo's executor sidecar reports through
them from inside every pod, and the generator refuses without them. `remote` is optional.
Unset, the pods holding a git key reach anywhere. Under `git_auth = "github-app"` the lander
also calls the GitHub API, so `remote` must cover it too. `vault` is required for an `s3://` vault and
refused for a `file://` one. `sts` is needed only when pods assume a role by web identity, as
IRSA gives them. List the regional STS interface endpoint's addresses. See
[cli-reference.md](cli-reference.md#s3-compatible-stores). Each CIDR must be a network address: `10.0.0.1/8` is
refused.

With `--flavour cilium` the generator reads only `remote`, for the internet pods' `except`.
It names the others by host. See [cluster-runs.md](cluster-runs.md#on-cilium).

### `[due]`

[Replay a source correction](new-evidence.md) or [follow a revised chapter in a design bible](walkthroughs/design-bible.md).

The intervals [`yidam due`](cli-reference.md#the-practice) reads. Each is an age a subject may
reach before that clock comes due. An absent key means the clock reports what it measured and
never comes due.

| Key | Subject | Unit |
|---|---|---|
| `questions_after` | An owed open question, not one marked `unanswerable` | corpus-touching commits |
| `phases_after` | A bounded inquiry ref still missing from the baseline branch | days |
| `index_after` | Corpus files changed since the index was built | files |
| `superseded_after` | A node citing a source that gained a new version since the node was last read | days |
| `rests_on` | Not an interval: the relationships [the `superseded` clock follows](#due-rests_on) past a citing node | names |
| `asks_after` | An open ask in `.yidam/asks/<package>/` whose `pin:` the dependency has since moved from | days |
| `template_after` | A release the template's origin has cut past the one `.yidam.toml`'s `release` names | releases |

**The catalog clock's interval is not here.** `due` also reads a source record's TTL, and that
is [`[catalog] ttl_days`](#catalog-ttl_days) and each entry's own `ttl_days:`, where it already
lived. Restating it under `[due]` would create two places to set one number.

**Three of these count days and three do not.** How long a question has gone unanswered is a fact
about the repository, and the repository's clock is `HEAD`. A corpus that has not committed has
not ignored anything. A phase's time in flight is a fact about the world, which is the same
argument `ttl_days` makes. Work does not stop having been open for four months because nobody
committed to the corpus.

`index_after = 1` means any change at all makes a rebuild due. A larger number is a corpus
saying it is content for retrieval to lag its own edits by that much.

`superseded_after` counts from the commit that recorded the new version, not from the node's
last edit. A new version is a digest from a location the entry already held one from. A new
text reading of a PDF is not one. Nor is a record whose `same_text_as:` names the record before it.

**What counts as reading a node again.** A later commit that changes the node discharges it, and
the commit's verb decides:

| The commit | Counts |
|---|---|
| An epistemic verb, such as `revise:` or `assess:` | yes |
| `extract:`, which takes a claim from a source | yes |
| A verb outside the vocabulary, or none | yes |
| Any other operational verb, such as `fix:`, `regen:` or `migrate:` | no |
| Any verb, where the commit adds the node | yes |

A scope changes nothing: `fix(corpus):` is read as `fix:`. A revert is read by the subject it
reverts. So a sweep that appends a blank line to every node clears none of them. To say that a
node still holds, edit it and commit it as `revise:`.

Renames are followed. `yidam rename` suggests `migrate:`, so a node that was owed is still owed
under its new name. One that was read before the move stays discharged. Git follows a rename with
edits while half the file is unchanged. Past that the node reads as added, and is discharged.

`asks_after` counts from the commit that moved the dependency's pin in
`.yidam/tonpa/tonpa.lock`, not from the ask's own date. That commit is when this repository
started reading the far side's new text. It is the first day an answer could have been seen.
An ask whose `pin:` still matches the dependency is owed nothing, however old it is. It is
waiting on the far side, and there is nothing new to read. Marking it `answered`, or moving its
`pin:` to the new commit after reading, discharges it.
A `tonpa.lock` that does not parse still lets the clock answer. Its line names the file and how
the count is off. A clean count over it reads `unmeasurable`, not `ok`. `yidam doctor` fails
over the same file and names the line. A `tonpa.toml` that does not load stops `yidam due`
instead. It exits 2 on the line naming the file, since four clocks read the dependencies it
declares.

`template_after` counts releases, not days, because a date cannot tell a quiet upstream from a
stale pin. `template_after = 1` makes any newer release due. `0` means the same, since a pin at
the newest release is owed nothing. It is the one clock that reads the network: one bounded
`git ls-remote` against the pin's `origin`. An origin it cannot reach makes it `unmeasurable`.
`yidam hook` asks at most once a day and keeps the answer. See
[the template clock](cli-reference.md#template-how-far-behind-the-origin).
Re-vendoring with `mise run yidam-vendor-update` discharges it.

### `[[due.coverage]]`

The universes this corpus means to cover, for `due`'s `coverage` clock. Each one names a list in
the catalog and the class whose instances should account for every member of it.

```toml
[[due.coverage]]
source = "lis-136-legislation-list"
select = "$.items[*].number"
class = "bill"
property = "number"
```

| Key | Meaning |
|---|---|
| `source` | The catalog entry, by file stem or `name:`. Its pinned file, or its newest artifact with a digest, is the list |
| `resource` | Optional. Read the newest artifact recorded under this `resource:`, or the pin with this path |
| `select` | A path to the identifiers in JSON or TOML: `$`, `.key`, `['key']`, `[n]`, `[*]` and `.*` |
| `column` | A CSV header naming the column of identifiers |
| `class` | The class whose instances should cover the list |
| `property` | The property on those instances that carries the identifier |
| `matches` | Optional. A regular expression an identifier must match to be a member |
| `scope` | Optional. An edge a covering instance must carry: `{ relationship, target }` |
| `orphans` | Optional. Also report each instance whose property names no member |
| `except` | Optional. Instances `orphans` leaves out: `{ field, matches }`, or a list of them |

Give exactly one of `select` and `column`. A path ending in an array reads its elements, so
`$.numbers` and `$.numbers[*]` select the same members. Members and properties are compared with
case, spaces and punctuation removed.

**Narrow a mixed list with `matches`.** A legislation list may hold resolutions this corpus leaves
out. The pattern is matched against each identifier as the list gives it. The clock's detail
counts the identifiers it excluded, so a pattern that drops too much shows.

**Scope a class whose identifiers repeat.** Bill numbers restart every assembly. With `scope`,
only an instance carrying that edge covers a member. Write `target` as a path under
`.yidam/corpus/`. Declare one table per period:

```toml
[[due.coverage]]
source = "lis-136-legislation-list"
select = "$[*].number"
matches = '^(HB|SB|HJR|SJR)\b'
class = "bill"
property = "number"
scope = { relationship = "introduced-in", target = "general-assembly/136th-general-assembly.yml" }
```

A pattern that does not compile reads `unmeasurable`. So does a scope whose target is no node.
Neither is reported as a gap.

The bytes are read from the vault cache under the artifact's digest. Run
`yidam catalog fetch <entry>` to record and cache a new list. A clone without the bytes can run
`yidam vault pull`.

**A registry kept as code needs no fetch.** Give the entry a pinned `file` location, and the list
is that file at the pin's `commit`. A path ending in `.toml` is read as TOML. So is an artifact
whose `resource:`, origin or media type names TOML. `select` walks TOML the way it walks JSON:

```toml
[[due.coverage]]
source = "ce-gameplay-defaults"
select = "$.entry[*].id"
class = "engine-choice"
property = "key"
```

A pinned registry has no TTL. When its file changes after the read, a zero gap reads as stale
coverage. A gap found at the pin is still due.

**Ask the other direction with `orphans`.** A registry that drops a key leaves the node that
carried it. With `orphans = true`, each instance whose key no member names is listed beside the
missing members. It respects `scope` and `matches`. A stale or empty list reads its orphans as
not read, because it may simply predate the key.

`except` leaves out instances kept on purpose. Its `field` is a property name, or `label`. An
instance whose `field` matches is no orphan, and the detail counts it:

```toml
[[due.coverage]]
source = "ce-gameplay-defaults"
select = "$.entry[*].id"
class = "engine-choice"
property = "key"
orphans = true
except = { field = "label", matches = '\(retired\)$' }
```

yidam has no retired standing. The corpus says what retired means in the declaration itself.

**A gap is a worklist, not a defect.** The clock never fails a gate. `--strict` treats it like
any other due clock. Narrow a universe that lists more than this corpus means to hold.

### `[[due.dates]]`

The dates this corpus watches, for `due`'s `dates` clock (RFC-0090). Each table names a class,
a property on it declared `type: date`, and how many days ahead to look.

```toml
[[due.dates]]
class = "obligation"
property = "renews"
within = 90
```

All three keys are required. An unknown key stops the load, as it does in every table here.

**The window is one date.** The clock adds `within` to today and asks what `query` asks. A node
is owed when its date is on or before that date. So the row is the answer to
`query 'obligation[renews<=DATE]'`. A date written as `2027` or `2027-03` is compared at the
precision it was written to. A list of dates makes one subject, on its earliest owed date.

**A date already past stays owed.** Leaving it out would shrink the worklist on the day a
renewal was missed. Three things discharge a subject, and each is a commit.

- The date moves past the window.
- The property is removed.
- The instance ends. That needs an `interval:` on the class, and an `end` date that has passed.

An `end` written only to the year or month has not passed while today falls inside it. Where
`property` is the interval's own `end`, the third rule does not apply.

**What the clock does not read as clear.** A class this corpus does not define reads
`unmeasurable`. So does a property not declared `type: date`. A value that is not a date is
counted on the row. The clock then reads `unmeasurable` while nothing else is owed. A node
without the property is not a subject.

The clock reads this repository's nodes only. Its remedy is a person's. It is never a reason
for [a cluster run](cluster-runs.md), because no step of a run moves a date.

### `[due] rests_on`

The relationships by which a node rests on what it links to, for `due`'s `superseded` clock.

```toml
[due]
superseded_after = 14
rests_on = ["depends-on"]
```

A class declares a relationship's name and its two ends. It does not say whether one supports the
other, so the corpus says it here. Use the names your classes declare. The node that writes the
link rests on its target. A relationship written from the evidence to the conclusion, such as
`supports`, cannot be named.

With the key set, the clock follows those links back from each node citing a changed source. It
lists every node it reaches, with the path. There is no depth limit, and each node is listed once,
so a cycle ends. A node that cites the source itself is listed for that and not again here. The
walk stays in this corpus.

**What discharges a listed node.** It is read again with, or after, the citing node its path starts
from. Both must come after the source's new version. A node resting on two citing nodes needs that
for each. [The commit's verb decides](#due), as it does for a citing node. An empty commit changes
no node, so a conclusion that still holds needs an edit that says so.

`superseded_after` sets the interval for both lists. It counts from the new version, so a long
one can pass before the citing node is reviewed. The conclusion is then due at once.

**Name few.** Measured on eight corpora, one to five support relationships listed 0 to 138 nodes
for a source. Nine sources in ten listed 9 or fewer in seven of the eight. Following every
relationship reached tens to hundreds.

A name that no class declares and no link carries is reported on the row. The clock then reads
`unmeasurable` where it would have read `ok`. Without the key the clock reads one link out. A
release before this key refuses a config that holds it.

### `[due] ontology_after`

How many corpus commits the ontology may go without a review, for `due`'s `ontology` clock
(RFC-0094).

```toml
[due]
ontology_after = 200
```

The clock counts commits that touch `.yidam/corpus/`. It counts from the latest recorded review.
Where there is none, it counts from the first class file. `0` reads as `1`.

**A review is a decision record marked `reviews: ontology`.** Write a new one each time, whether
or not a class changed:

```yaml
id: ontology-review-2027-03
summary: Read every class against its instances; none changed.
reviews: ontology
```

The commit that first marks the record is the date of the review. Editing or moving the record
later does not change it. A marker nobody has committed does not count, and the row says so.

**Editing a class does not discharge the clock.** A typo fix is not a review. The row reports
when a class last changed, and does not count from it.

A due row names up to five classes to read first. They are the ones `yidam fit` finds furthest
from their instances. A clone without the whole history reads `unmeasurable`.

### `[due.declined]`

Clocks this corpus decided it does not want, each naming the record that argues it.

```toml
[due.declined]
index = "due-clocks"
```

The key is the clock's id: `index`, `catalog`, `questions`, `phases`, `superseded`, `asks`, `coverage`, `template`, `dates` or `ontology`. The value
is a decision record in `.yidam/decisions/`, by its `id:` or its file stem.

**Unset and declined are different states.** Without this key they report the same. A corpus
that examined a vector index and chose against it looks like one that never considered it. The
only remedy on offer is to declare an interval for work nobody intends. That clock is then
permanently due, and a permanently red row is one a reader learns to skip.

A declined clock reports `declined`. It still prints what it measured, and it prints the
record. It is not counted among the clocks with no interval declared.

**The record is required.** That is what makes this a declaration rather than a mute button.
If the named record is missing, the decline is not honoured. The clock reverts to what it
really is, and says so. A key naming no clock is reported too. The property is
`.yidam/lint-baseline.yml`'s: a decline that no longer has anything behind it goes red rather
than quiet.

Declaring an interval and declining the same clock is a contradiction. The interval wins, and
the row names the contradiction.

### `[doctor.declined]`

Offers this repository examined and does not want, each naming the record that argues it.

```toml
[doctor.declined]
routes = "agents-by-hand"
```

`doctor` separates an offer from a defect. A defect is something wrong with this repository.
An offer is something a release added since the repository adopted yidam. Among them are the
managed `AGENTS.md` routing, the scaffold regions and hooks, and the contract settings. An
undecided offer warns and names the release that made it, and `--strict` fails on it as on any
warning. A declined one does not warn.

The key is the offer's id: `routes`, `scaffold-regions`, `scaffold-hooks`, `ci`,
`contract-required` or `contract-edge-policy`. It is not the check's id, because one check can
carry offers from two releases. Declining the check would silence the later offer before
anyone examined it. The value is a decision record in `.yidam/decisions/`, by its `id:` or its
file stem.

The rule is `[due.declined]`'s. A declined offer reads `declined` and names its record, and the
report counts it at the top level. If the record is missing, the decline is not honoured and
the offer warns again. A key naming no offer is listed under `unknown_declines`, and that is
the one thing about declines `--strict` fails on.

### `[schema] owner`

Who writes `.yidam/schemas/`. Absent, the owner is `yidam`, and `yidam schema` writes the
generic schemas.

```toml
[schema]
owner = "repository"
```

A repository that compiles its own schemas declares `repository`, and `yidam schema` changes
in three ways:

- **It writes nothing and exits 0.** It says the directory is the repository's own, so an
  inherited `schema` task succeeds and changes nothing.
- **`--force` refuses** and names this key. To regenerate the generic schemas, remove the
  declaration.
- **`--settings` maps only the files that exist.** A schema under a name yidam does not know
  is not mapped, and the output says so.

Any other value fails the run and names the two it accepts.

### `[index] model`

`yidam index build` uses `Xenova/all-MiniLM-L6-v2` by default.
Set `model` to change it for this project. Pass `--model` to override it for one build.
A keyword build accepts this setting but cannot build an index.

### `[index] batch_size`, `threads`, `session_options`

How `index build` runs the model on this machine.

| Key | Absent | Set |
|---|---|---|
| `batch_size` | 1 record per call | Records per call, and how often progress prints |
| `threads` | One per logical core | ONNX Runtime intra-op threads; `0` lets ONNX Runtime choose |
| `session_options` | No entries | ONNX Runtime session config entries, passed through unread |

```toml
[index]
batch_size      = 1
threads         = 0
session_options = { "mlas.disable_kleidiai" = "1" }
```

Leave `batch_size` at 1. The default model quantizes with one scale per batch. In a larger
batch, a record's vector depends on what shares its batch. It then drifts from the query
vectors, which are always embedded alone (#1428). Batch 256 was also slower when measured. It
used 12 GB of memory where batch 1 used 0.2 GB.

`threads` and `session_options` left the vectors unchanged when measured. Queries always embed
with the defaults.

### `[index] cache_dir`

Where the embedding model is cached. Every reader uses it: `index build`, each search, and
`yidam model fetch`.

```toml
[index]
cache_dir = "/srv/models"   # relative paths resolve from the corpus root
```

Absent, the cache is `$FASTEMBED_CACHE_DIR` when that is set. Otherwise it is
`.fastembed_cache` under the corpus root. It is not under the working directory, so a server
started elsewhere reads the same copy. `$HF_HOME` is read before all three, because fastembed
prefers it. `$HF_ENDPOINT` and `$HF_TOKEN` reach the download as well.

The first search downloads the model from Hugging Face when the cache lacks it. That needs
network access and a certificate chain that rustls trusts. A gateway that re-signs TLS with a
private root fails it, because the download trusts only the bundled Mozilla roots.

When the download cannot work, `retrieve` answers by keyword under `model_unavailable`. It does
not fail. Copy a cache from a machine that can download, and seed it here:

```sh
yidam model fetch --from ./copied-cache
```

`--from` takes a Hugging Face cache, one model's `models--<org>--<name>` folder, or the files
alone. The command copies them and then loads the model. A server already running reads the
seeded cache on its next search.

### `[object] paths`

Globs naming the artifact this corpus is *about*, relative to the repository root. A repository
with a `web/` site or a `crates/` workspace beside its corpus has two commit registers. This
key is how it says which paths are the second one.

`**` spans any number of path segments and `*` any run within one. A glob also claims
everything beneath what it names, so `"web"` and `"web/**"` say the same thing.

A glob that starts with `!` is an exception. What it covers is corpus, even where another glob
claims it. A site whose derived feeds a run commits as corpus work says so in two globs:

```toml
[object]
paths = ["web", "!web/src/feeds"]
```

An exception wins in any order, and nothing beneath it can be claimed back. That is what lets
a capability's `writes` lie inside the exception. The executor still refuses a `writes` glob
that reaches the rest of the artifact. Exceptions alone declare no object.

Read by [`yidam lint --commits`](cli-reference.md#checks-and-gates). A commit touching **only** these paths
is not checked against the corpus vocabulary. `feat:` on the artifact is not a corpus
violation. Two derived repositories carry 30 and 72 such commits, every one reported today.

Three rules govern the rest, and each is deliberate:

| The commit touches | Governed by |
|---|---|
| Only declared object paths | Nothing — the corpus vocabulary does not reach it |
| Both registers | The corpus |
| No paths at all | The corpus |

**A mixed commit raises no new finding.** The export act crosses the registers by design: it
turns the corpus into `web/`. A rule firing on it would fire hardest on the best-behaved
repositories. That measurement is in RFC-0028 §4.

**A commit with no paths is corpus work.** `git log --name-only` lists nothing for a merge, so
an authored merge arrives here with an empty list. Absence of evidence is not a declaration of
jurisdiction.

Absent means the repository has **one** register, and every commit is corpus work. That is
what every repository did before this key existed, and it is what all six defining corpora do
today.

**It also names the artifact `yidam lint` reads for links into the corpus.** Those are the
tracked `.md`, `.rs` and `.ts` files these globs claim. A relative link from one of them into
`.yidam/` must resolve. One that does not is a `broken-object-link` warning at the line that
holds it. It warns and never fails the build. A file under a region in `.yidam/authorship.yml`
is skipped, because its links are its upstream's citations. The other direction was already
checked: a node's link into the artifact is held by `broken-prose-link`.

**`yidam kuten check` counts the links both ways.** Its report adds a coupling section. It
says how many nodes, decisions and catalog entries the artifact cites, and how many cite it.
Nothing is a finding there, because no rule says a node must be cited. The section is empty
when no object is declared, or when the kuten declares the corpus `projected`.

**`kuten check` and `yidam practice` read their history under this key (RFC-0062).** A commit
touching only these paths is left out of both readings, as `lint --commits` leaves it out. The
report prints the unscoped shares beside the verdict, so the list's effect stays visible.

**A path under `.yidam/` is corpus whatever these globs say.** So `paths = ["**"]` cannot
empty a reading.

**`yidam vocabulary --check` reads the staged paths under this key.** No commit exists
yet, so it reads the index instead. A change staging only these paths is exempt, as
`lint --commits` exempts the commit it becomes. The MCP tool `check_subject` reads the same
index. The VS Code commit box calls the same check, so all three surfaces agree with the lint.

**This project ships no commit-msg hook.** The stance is conformance, not hooks (RFC-0004).

**A pre-commit hook can run the corpus gates.** None is shipped, and none is installed. This
one checks what the commit holds, through `--staged`
([RFC-0070](rfcs/0070-a-gate-reads-the-staged-tree.md)):

```sh
#!/bin/sh
# .githooks/pre-commit — enable with: git config core.hooksPath .githooks
set -e
yidam graph-check --staged
yidam lint --staged
yidam regen --check --staged
```

Without `--staged`, a gate reads the working tree. An unstaged fix would then hide a staged
break. `doctor`'s `ci` check counts a pre-commit gate only when it carries `--staged`. The flag
can sit in the hook or in the `mise run` task the hook calls. A pre-push gate counts as written. Its note
says the working tree can hold edits the pushed commits do not. The check says the hook
binds only the checkouts that enable it, because CI is still what checks every change.

A staged run has a cost. Each gate checks out the staged tree once, into a scratch worktree
under the git directory. Git LFS is told to skip its smudge filter there. Any other smudge
filter the repository configures runs for every file it covers, on every staged run. Each submodule
that is checked out here is written there too, at the commit in the index. All of its files are, whether or
not the gate reads them. Nothing is fetched for it, though a git older than 2.44 may fetch a file that a partial clone
lacks. The checkouts that `phase settle` and `yidam run` generate blocks in are filled the same way. All of them
run git with `submodule.recurse=false`, whatever you have set.

### `[derive] paths`

Globs naming the arguments this repository derives from its corpus: the memos, dossiers and
findings that carry a claim out. [`yidam derive check`](cli-reference.md#derive) reads them. It
holds each one to the three rules in `agent-conduct.md` for a claim leaving the repository.

The grammar is `[object] paths`'s, without the `!` exception. Under these globs, a `.yml` or `.yaml` file is an artifact.
So is a `.md` file that opens with YAML frontmatter. A `.md` without frontmatter is prose kept
beside the artifacts, and is skipped.

No directory is compiled in. The repositories that built this gate keep their arguments in
`dossier/`, `briefs/` and `analysis/`. Where an argument lives is a fact about a repository.

Absent means `derive check` has nothing to read, and it passes.

### `[derive] records`

JSON span records, each held as a citation
([RFC-0063](rfcs/0063-tonpa-pins-an-export.md)). A producer that computes over its corpus can
write what it computed to JSON. Each value it quotes there names a node and a span.

```toml
[[derive.records]]
export = "traffic-design"   # or paths = ["packs/**"] for this repository's own JSON
records = ["/models/*/formulation", "/fixtures/*/target/source"]
node = "0/node"             # the defaults: the record's own node and span
span = "0/span"
governing = "0/tier_span"   # optional; defaults to span
tier = "1/tier"             # optional; compared to the governing paragraph's tag
```

`records` are JSON pointers, with `*` matching every member of an array or object. `node`,
`span`, `governing` and `tier` are relative pointers from each record. `export` names a pinned
path dependency's export, and its records cite that dependency's corpus as installed at the pin.
`derive check` refuses the mapping until `tonpa install` has written it. `paths` takes the
`[derive] paths` grammar over `.json` files, and its records cite this corpus.

A mapping can hold each record to what it rests on, and quote no span
([RFC-0079](rfcs/0079-rules-read-another-corpus-through-a-role.md#amendment--the-landed-record-2026-12-05)).
This one reads the records `yidam intersect run <name> --land` commits:

```toml
[[derive.records]]
paths = [".yidam/runs/intersect/**"]
records = ["/rows/*"]
package = "0/rests_on"
```

`package` is a relative pointer from each record to one package, or to a list of them. A
package is `{corpus, pin, digest, files}`, and each file is `{path, sha256}`. `corpus` is `.`
for this repository at pin `local`, or a dependency's name at its `tonpa.lock` pin. A mapping
that gives `package` takes `paths` and `records`, and none of the other five keys.

`[derive]` refuses unknown keys, so a key a later release adds fails an older CLI's parse.

### `public_base`

The absolute URL this corpus is published under, if it has one. It is a top-level key, so it goes
above the first section header.

```toml
public_base = "https://corpus.example.org"
```

A node's locator is `<public_base>/node/<class>/<name>`, after
[RFC-0032](rfcs/0032-reference-grammar.md) §4.2. It is the link a stranger can follow. A
`yidam://` identifier cannot be followed, so it is never put where a link is expected.

Publish a [web export](domain-computer.md#the-web-agent) at the base and each locator opens its
node. The key only names the address. It publishes nothing.

Three readers use it. `serve --mcp --profile openai` renders every `url` from it, and refuses
to start without one. `--public-base <url>` names a base for one run instead, and overrides this
key. A tunnel or `http://localhost:8787` is accepted. The refusal is about a missing base, not a
private one. See [the profile](mcp-server.md#as-two-tools-for-chatgpt-deep-research).

A corpus that installs this one is the second. `yidam bundle` writes the key into the bundle's
manifest, and the installing corpus records it in `tonpa.lock`. Its ChatGPT citations of your nodes
then open on your site. A base with a user name, a query or a fragment is not passed on, and
`bundle` warns. See [Let others cite your nodes](sharing-derivations.md#let-others-cite-your-nodes).

It belongs to the corpus and not to `[serve]`, because a server is not its only reader. The RDF
export renders the corpus's own nodes as `<public_base>/node/<class>/<name>` under it, and as
`urn:yidam:` names without one. A dependency's node keeps its `urn:yidam:` name either way. `--public-base` does not apply to `export`.

### `[serve] act`

Whether a server started against this corpus may write to it.

An MCP server is read-only unless this key says otherwise ([RFC-0029](rfcs/0029-write-tier.md)).
With it, `serve --mcp` serves three more tools. `propose` drafts the epistemic commits this corpus's
own findings license onto a `propose/<head>` branch. `doubt` records a reader's question against
one node. It is one `open:` commit on a `propose/doubt/<head>` branch
([RFC-0088](rfcs/0088-a-reader-records-a-doubt.md)). `cycle` reports where the repository is in
its loop.

Without it, all three are absent from `tools/list`. A call to any of them is refused
`capability-not-supported`.

**Declaring the tier declares all of it.** `propose` writes only what this corpus's own findings
say. `doubt` writes words a caller sent, bounded and unmerged, and no key serves one without the
other.

**This is the one capability a server declares that is permission rather than ability.** That is
why it is a key here, and not something a server works out.

Every other capability is filled from what the server *can* do. A corpus with no `.ont.yml` has no
class contract, so `ontology` is false because it cannot be true. `act` is false on a server that
could write perfectly well, until this file says otherwise.

A server allowed to discover that it may write has discovered a policy. A policy nobody stated is
not one.

**It is a key in this file and not a flag, deliberately.** A flag puts the declaration in the
launcher's argv — a client config, a desktop manifest, a shell alias. *May a tool write into this
corpus* would then be a fact about who started the server. It is a fact about the corpus, and this
file is the corpus saying it.

The key takes three values. `false`, or no key, declares nothing. `true` and `"when-identity"`
both declare the tier, and both are necessary and not sufficient. Two more conditions are
checked at startup:

| Condition | Why |
|---|---|
| A git committer identity resolves — `user.name` and `user.email`, or `GIT_COMMITTER_NAME` and `GIT_COMMITTER_EMAIL` | The history these tools write into *is* the knowledge graph. A commit recording what a process did rather than who decided it is what this clause prevents. It applies on every transport, stdio included |
| Every listening socket is loopback — `serve --mcp --http --bind 0.0.0.0` is refused, with a bearer token, with `--oauth`, or with neither | A server reachable from another machine has no author for a remote caller. A shared token says a caller holds it, not who they are. `--oauth` verifies who they are, and [`[serve.oauth.authors]`](#serveoauthauthors) maps them to committers. `--drafts` lifts this condition, and asks the one above of each caller instead: see [Drafting for callers on other machines](mcp-server.md#drafting-for-callers-on-other-machines). Vacuous over stdio, where the transport has one peer and it is the process that started the server |

What a failed condition does depends on the value:

| Value | Where a condition fails |
|---|---|
| `true` | **The server refuses to start.** Serving the read tools and declaring `act: false` would be a silent downgrade, and whoever wrote `true` would read a running server as the answer to their question |
| `"when-identity"` | **The server starts with the read tools only.** It declares `act: false`, prints which condition failed, and appends that sentence to every refusal of an `act` tool. The downgrade is stated, never silent |

The scaffold writes `act = "when-identity"`, by the owner's decision on
[#1438](https://github.com/rigpai/yidam/issues/1438). A fresh clone with no `user.name` still
serves every read. Write `true` where a missing tier should stop the server.

**The loopback rule is not a security boundary and should not be read as one.** Anything on the
host reaches loopback. A tunnel in front of a loopback port is the remote case wearing this
clause's clothes.

What it separates is *this machine* from *another machine*, without inventing an authenticator.
That is the most a server can see from inside. Whether a caller is the person these conditions
describe is the operator's declaration, and nothing detects it. That is why this is configuration
in the first place.

**A proposal is not a merge.** `propose` writes to a branch and nothing else. No commit lands on
the baseline and nothing merges itself. There is no `establish`, no new node and no edge.

You review the branch as commits and reject it by deleting it. The CLI's `--force` is not offered
over MCP: replacing a proposal branch discards commits nobody has read.

Absent means read-only, which is what every server did before this key existed.

### `[serve.oauth.authors]`

Who each verified caller of `serve --http --oauth` commits as.

```toml
[serve.oauth.authors]
"00u1a2b3c4" = "Ada Lovelace <ada@example.com>"
```

Each key is a token's `sub`, as the identity provider issues it. Each value is a committer, as
`git` writes one. A value that is not `Name <email>` is refused when the config loads.

**It is configured, never read from a token.** A provider controls its own claims, `email` among
them. Who may commit to this corpus is the corpus's decision, so it is written here.

Two readers use it. A server started with
[`--drafts`](mcp-server.md#drafting-for-callers-on-other-machines) commits each caller's proposal as
the person mapped here. It refuses a caller who is not. The sweep checks a draft's committer against the same map. Without `--drafts` nothing writes as a mapped author. The
provider itself is configured outside the corpus; see
[`mcp-server.md`](mcp-server.md#behind-an-identity-provider).

### `[serve] offline_sources`

Whether a server answers `search_sources` and `resolve_source` from the packs' recorded fixtures.

Absent, those two tools ask the publisher, as `yidam source search` does. With it, they read
each pack's `fixtures/` and make no request. It is `--offline` for the server, which takes no
per-call flag.

Every answer says which route it took. `answered` is `network`, `fixture`, or null when nothing
was asked. A list read from a fixture is not the publisher's answer today, and the field says
so. ([RFC-0048](rfcs/0048-source-packs.md) asked whether it should. This is the answer.)

**It is declared, not detected.** A server that guessed it was offline would read fixtures
during a network blip. A client could not tell that from a deliberate choice.

It reaches only the source tools. A remote vector index is still asked, and `retrieve` still
reports `remote_unavailable` when it does not answer.

### `[serve] tools`

Which canonical tools a server started against this corpus serves.

Absent, it serves every tool its tiers back. With it, `tools/list` lists only these. Every other
canonical tool refuses with `not-in-profile`. A client is sent every tool definition with every
request. A tool it never calls costs tokens on each one.

```toml
[serve]
tools = ["retrieve", "get_node", "open_questions"]
```

It narrows and never widens. A named tool whose tier is not backed is still refused. The handshake
lists the tools in `capabilities.yidam.tools`, and its `instructions` end by naming them. A name
that is not a canonical tool refuses the server at startup.

`serve --mcp --tools` overrides it for one run. A profile ignores it, because its own tools replace
the canonical ones. [Connecting an agent](mcp-server.md#serving-fewer-tools) says which list suits
which repository.

The key narrows every session the corpus serves. For one project that reads a shared corpus, set
`YIDAM_SERVE_TOOLS` for that project's sessions instead.

### `[serve] announce`

Whether an HTTP server started against this corpus announces itself to the programs its user runs.

Absent, the bind decides. A server on loopback announces, and a server on any other bind does not.
`false` means no server of this corpus announces. `true` means every HTTP server of it does.

```toml
[serve]
announce = false
```

`serve --announce` and `--no-announce` override it for one run. `YIDAM_SERVE_ANNOUNCE` overrides it
for every server one person starts. The announcement is one file outside the checkout, and it
never holds a token. [Connecting an agent](mcp-server.md#finding-a-running-server) says what it
holds and where it goes. The key is `experimental`.

### `[serve] record`

Whether a server started against this corpus keeps a record of what it was asked.

With it, `serve --mcp` appends one line per `tools/call` to `.yidam/record/calls.jsonl`. It does
this over either transport. Absent, it writes nothing at all. That is what every server did before
this key existed.

**The asymmetry this closes.** This repository can say, for every node, who asserted it and when.
It can say under what review, and what the node looked like at any commit. Until this key it could
not say whether any node had ever been **read**. Thirteen tools dispatched, returned, and the
process forgot.

[RFC-0015](rfcs/0015-epistemic-log.md) exists to make testimony visible rather than merely
asserted. Its argument: a philosophy you cannot see is a philosophy you cannot use. The same
argument applies unchanged to the consumption side, where nothing was visible at all.

Four questions a corpus cannot ask about itself without this, and can with it:

| Question | What answers it |
|---|---|
| Which queries came back empty? | `outcome: "ok"` with `results: 0` and `rejected: false` — the most direct empirical evidence of what a corpus is missing |
| Did the degraded keyword path serve real traffic? | `degraded` per line. `retrieve` always reported it per call, and nothing aggregated it, so *this corpus has been answering from keyword search for a month* was not a statement anyone could make |
| Did anything act on a clock? | A `cycle` or `propose` line. Four freshness clocks, and no closing evidence that one was ever discharged through this surface |
| How much of the read surface is used at all? | `tool` and `ms` across the file |
| Which nodes has `retrieve` never returned? | `node_ids` on `retrieve` lines, against the corpus. A row count has no complement; the ids do (#1020) |

One line per call, and every key is present on every line. `null` where a key does not apply to the
tool in hand. So a reader never has to tell *nothing to report* from *a writer too old to report
it*:

```json
{"at":1758758400,"commit":"2bb499a","tool":"retrieve",
 "args_digest":"sha256:9f3a…","outcome":"ok","results":3,
 "node_ids":["concept/a","concept/b","concept/c"],
 "degraded":true,"rejected":false,"unmatched":null,
 "reason":null,"class":null,"relationship":null,"words":null,"ms":12}
```

`reason` is the code an answer carried when it held nothing, such as `class-unpopulated`. `class`
and `relationship` are what that code is about. Each is written only where this corpus has the
name, so neither can hold a caller's text. [`yidam fit`](cli-reference.md#measuring-the-corpus)
lists the ones that recur.

`commit` is why a line is evidence. A reading becomes attributable to a corpus state, the way every
other claim here is. Without it the record says a query came back empty. It cannot say what the
query was asked of. The value is read live. So a `propose` that reloads the snapshot is followed by
lines naming what that write produced.

**Never the query text, unless [`record_words`](#serve-record_words) is set.** The digest and
nothing else. Over `--http` a server answers callers it cannot authenticate. A plaintext record
would be a file of their questions, accumulating in a working tree. The digest still answers every
question above — *which queries came back empty* is a set with counts either way. It answers them
identically on both transports, so no transport-conditional shape exists for anyone to reason about.
This digest is plain, so whoever can read the file can check a guessed question against it. What
`yidam record --fold` commits is [keyed](#the-question-secret) instead.

**`node_ids` is closer to the query, and is kept anyway.** It is on `retrieve` lines only, and null
on every other tool. Two calls that got the same ids asked related things. That is more than a
digest says. Three things bound it. Every id is a name `list_nodes` already publishes to any caller.
No line names a caller, so the ids link one anonymous call to another. And an empty answer records
an empty set, so the questions a corpus could not answer stay digests.

**`yidam record` reads it.** It answers the four questions above in sentences, below a table of
calls per tool. Pass `--format json` for the same counts as a report. A line from an older
writer is read as far as its keys go. A line that is not JSON is counted as unreadable, not
dropped. [`yidam record --node <id>`](cli-reference.md#serving-the-domain-computer) lists the calls
that reached one node, by checking guesses against these digests.

**The file is gitignored, and `serve` refuses to start until it is.** `.yidam/record/` must be
ignored, on the same rule as `.yidam/vault/`. The reason is related: this project's protocols
prescribe `git add -A`. A tracked record is a working tree that is dirty after every served
session. The check asks `git check-ignore` rather than grepping, because ignoring can come from
`.git/info/exclude` or a global file.

**It is a staging buffer, not the record of last resort.** *The history is the graph* is this
project's premise. Folding this file into a `refresh:`-class commit is a scheduled run, not
something a tool call does. `git commit-tree` on the read path would make the cheapest tool call
the most expensive thing the server does. It would also give `serve` a git-write path that the
`act` tier's identity gate currently guards alone. A record of what was retrieved is
**operational** under [RFC-0026](rfcs/0026-orchestrator-layer.md). It is closest to `index:` in the
commit vocabulary's own table, so it needs no new authority concept.

**`yidam record --fold` is that run.** It counts the file's new lines into `.yidam/consumption.json`
and commits it as one `refresh:` commit on the current branch. The tracked file holds counts, not
lines, so the history grows with distinct tools and nodes rather than with traffic. A returned
node keeps how often it came back, and loses which call it came back with. The fold never
truncates the file. It remembers how many bytes it has counted, and takes only complete lines past
that point. A line a server is writing during the fold is the next fold's, so none is lost or
counted twice. A key this yidam does not know stops the fold with exit code 2. The tracked file
is left as it is. A later yidam may have added the key, and writing the file would drop it. With
nothing new, the fold writes no commit, so it is safe on a clock. `yidam record`
then reads both: the committed counts, and whatever the file has gained since. Deleting
`calls.jsonl` after a fold loses nothing, but only the operator knows no server is still writing to
it. Delete that file and not the directory, because [the question secret](#the-question-secret) is
beside it.

**Not `[serve] act` under another name.** `act` declares what a server may write *into the graph*.
It carries an identity gate, because the history it writes is the knowledge graph. This key
declares that the server keeps an operational record of what it was asked. It needs no author,
because nothing it writes is testimony. Nor is this the `record` in `disclose/record` below. That
one is a catalog entry's record of a source, judged for disclosure.

#### The question secret

**A committed question is named by a keyed digest.** It reads `hmac-sha256:…`. The secret is
`.yidam/record/question.key`, which the first fold makes and only its owner can read. Without it,
nobody can check a guessed question against `.yidam/consumption.json`. The fold refuses to make it
until git ignores it, and nothing prints it.

- **Keep the file.** If it is lost, a question asked again gets a new id and its count starts
  again. Deleting `.yidam/record/` loses it, and so does `git clean -fdX`.
- **A damaged one is an error**, for `record`, `record --fold` and `fit`. It is never replaced for
  you. Restore it, or delete it and accept new ids.
- **Each working tree makes its own.** One question served from two machines counts as two. To
  count it as one, copy the file to the second before it folds. Send it as you would a password.
- **Plain digests an older fold committed are keyed by the next fold.** The commits that already
  hold them stay in git history.
- **An older `yidam` refuses the file** once this one has counted a call into it. Upgrade every
  machine that folds or runs `yidam record`.

### `[serve] record_words`

Whether a line of that record also keeps the words this corpus had no name for. Off by default.

```toml
[serve]
record = true
record_words = true
```

It keeps two things:

- a word [`covers`](cli-reference.md#asking-whether-the-corpus-has-words-for-a-question) could not
  place
- a class or relationship a `query` named that nothing declares

`yidam fit` lists the ones asked for more than once. Without the key, it says how many questions
there were and not what they named.

**These are callers' words, so read this before setting it.** A name nobody declared can be a
person's name. Over `--http` a server answers callers it cannot authenticate.

- The question is not kept. Neither is a word that matched, an anchor, or a predicate's value.
- The words are written to `.yidam/record/calls.jsonl` and nowhere else. That file is gitignored.
- `yidam record --fold` counts the line and commits none of its words.
- `yidam fit` prints them, as text and as JSON. Sharing that output shares the words.
- Deleting the file deletes them.

Without `record = true` there is no line to keep them on, and the server refuses to start.
[RFC-0095](rfcs/0095-what-was-asked-for-and-is-not-modeled.md) argues the choice.

### `[corpus] mode` and `generated_by`

A corpus a program writes declares it here. Absent means `mode = "authored"`, which is every
corpus people write.

```toml
[corpus]
mode = "projection"
generated_by = "example-producer mirror"
```

Both keys or neither: a projection with no producer is refused, and so is a producer on an
authored corpus. `generated_by` is the command a reader runs to regenerate the tree, and every
refusal names it. A projection changes four things (RFC-0064):

- **Its name.** The producer writes `.yidam/corpus/corpus.toml` holding `id`, twelve lowercase
  hex characters. That id replaces the genesis hash in RDF subjects and vector keys. Keep it
  stable, since a new id re-keys everything already published.
- **Writers refuse.** A command that writes under `.yidam/corpus/`, or commits for the corpus,
  stops and names the producer. Its output would be gone on the next run.
- **The corpus directory is generated.** Findings there are attributed to the producer, with
  no `authorship.yml` entry needed.
- **`doctor` skips the vendoring checks**, and `status --format json` reports `mode`
  and `genesis: null`.

#### When a program writes some rows and people write the rest

The mode covers the whole corpus. No key marks one class as written by a program. Choose by who
writes the nodes:

| Who writes | Use |
|---|---|
| A program writes every node | `mode = "projection"` |
| People write every node | `mode = "authored"`, the default |
| A program writes rows, and people decide things about them | `mode = "authored"`, with the rows kept out of the corpus |

In the third case, load the rows into a warehouse through a
[feed](walkthroughs/corpus-to-warehouse.md#feeds-the-pipelines-fill-the-contract). Write a node
only for a row that carries a decision, an open question or an exception.
[`examples/cloud-inventory`](../examples/cloud-inventory/README.md) works this way. Its
[decision record](../examples/cloud-inventory/.yidam/decisions/the-fleet-arrives-by-feed.yml)
gives the reason.

A mode per class would not protect what people write. The next refresh would still overwrite
anything a person had added to a node the program owns. A `generated:` entry in
`.yidam/authorship.yml` does not protect it either. It changes how findings are reported, not who
may write.

The pattern has costs:

- **A row without a node cannot be linked to.** Somebody must write the node before a decision
  can link to it.
- **The corpus cannot see a row change.** "Which decisions rest on a row that has since changed?"
  is a question for the warehouse. A feed updates rows in place, so the warehouse must also keep
  their history.
- **There are two places to look.** A node and its row have different ids. To join them, record
  the source system's id as a property of the node. The example does not do this.

Two corpora are another possible route: a projection holds the rows, and an authored corpus cites
it as a dependency. No example shows this, and it is untested.
[RFC-0064](rfcs/0064-a-projected-corpus.md#alternatives-considered) records why there is no mode
per class.

## `.yidam/policy/`

The CLI supplies a complete policy. Add [Rego](https://www.openpolicyagent.org/docs/policy-language) files here to override individual decisions (RFC-0024).

```
.yidam/policy/
  record.rego        # package yidam.disclose.record  — supersedes the default
  record_test.rego   # your cases for it
```

The package name selects the decision to replace. For example, `package yidam.disclose.record` replaces the entire recording decision.
Other decisions keep their defaults.

A local rule can allow more than the default. Run `yidam policy test` to compare it with inherited test cases.

These reports identify overrides. An override alone does not fail a build.

| Where | What it says |
|---|---|
| `yidam policy check` | the decision is local, and the file it came from |
| `yidam lint` — `policy-override`, `Info` | one finding per overridden decision, in the JSON report and therefore in the editor |
| `yidam doctor` — `policy` | how many decisions are this repository's, and whether every rule compiles |

`yidam doctor` fails if a rule cannot compile or uses a built-in function unavailable in your build.
The inherited CI workflow runs this check.

Read the defaults in `.yidam/.vendor/prelude/policy/`. A template update replaces those files.
Keep credentials out of policy files. Git tracks these rules.

## `.yidam/lint-baseline.yml`

The lint baseline records existing findings. `yidam lint` compares the current results with that record to identify new problems.

An entry is matched to a finding by its check and node. Where one node has several, equal messages
pair first, and the rest pair the oldest entry first. Entries are sorted for review.
Use the commands below to update them. `--bless` preserves four kinds of manual edits.

- **The argument block.** Everything after the line
  `# ── this repository's argument: kept by --bless, written by people ──` is copied through
  verbatim. A header an earlier release wrote is recognised and replaced. Lines that are
  neither are kept and listed when the file is written.
- **An entry's `note:`**, which says why that finding stands.
- **`expire_after`**, the commits a baselined finding may stand before the ratchet fails on it.
- **`expire_record`**, the decision record in `.yidam/decisions/` that argues `expire_after`.

`expire_after` is a judgement, so a record argues it. The record states the same number as
`expire_after:` in its YAML, or in its frontmatter for a Markdown record. `lint` reads the two
and names the record when they agree. When they disagree it fails and names both numbers: a
raise changes the record too. It also fails when `expire_record` names a record this
repository does not hold. From `cli/v0.40.0` it fails when a baseline has `expire_after` and no
`expire_record`. Write the record and name it:

```yaml
# .yidam/decisions/baseline-expiry.yml
id: baseline-expiry
summary: A baselined finding may stand for 40 commits that touch the corpus.
rationale: Why this repository gives a finding that long, and no longer.
expire_after: 40
```

```yaml
# .yidam/lint-baseline.yml
expire_after: 40
expire_record: baseline-expiry
```

Each entry's `since:` is the commit its clock counts from. `--bless` writes it for a new entry and
keeps it for an old one. It starts the clock at the newest corpus commit in two more cases:

- **The entry has no `since:`.** Until then it never expires.
- **Its `since:` names no commit in this history.** A squash, a rebase or a filtered copy does that.
  `lint` names each such entry. The gate still passes, and none of them expires until you bless.

A shallow clone cannot tell whether a commit is gone. There `lint` names none, and `--bless` keeps
every `since:` it finds.

```sh
yidam lint --init-baseline   # write it only if absent — the adoption path, safe to re-run
yidam lint --bless           # rewrite it from this run, accepting the current findings
yidam lint --resolve         # merge both sides of it, when a merge left it in conflict
```

Four consequences worth knowing:

- **A fixed finding leaves a stale entry.** The stale entry fails the build. Review the remaining findings before running `yidam lint --bless`.
- **A quotation this machine cannot check keeps its entry.** `quotation-span-drift` needs the
  document in the vault cache. Without it, `yidam lint` and `--bless` leave the entry as it stands
  and say so. An entry whose words the node no longer quotes is stale on every machine.
- **An entry follows a node that `yidam rename` or `yidam migrate` moves.** It keeps its `since` and
  `note`. A move that ends a finding leaves a stale entry, as any other fix does.
- **The editor displays existing findings as hints.** [Adjust their visibility](editor-setup.md) without changing the checks.

Commit-vocabulary findings are baselined by **commit**, not by file: history is immutable, so a
baselined commit stays baselined.

A baseline that does not parse fails `lint`. Under `--warn`, which always exits 0, `--format
json` reports as if the baseline were empty. `gate.baseline_unreadable` names the file and the
parser's reason, and `gate.passed` is false.

## `.yidam/decisions/proposals.yml`

Bootstrap writes this decision record when you approve its proposals. Two of its fields are read
again on every re-vendor:

```yaml
prelude_domains: []
prelude_sources:
  - scholarly@^0.1
  - us-oh-legislature@^0.3 from github.com/<owner>/<corpus>@<commit>
```

**`prelude_domains`** names the domain libraries to vendor into `.yidam/.vendor/domains/`.
A domain is vendored only when this field names it. `mise run yidam-vendor-update` copies exactly
those, with the index and the parity harness. An empty list vendors none, and is the common case.
Write the field even when it is empty, because the empty list is a decision. Where the field is
absent, the update keeps exactly what the repository already vendored. To vendor a domain later,
add its name and re-run the update.

**`prelude_sources`** pins the source packs a re-vendor copies into `.yidam/.vendor/sources/`.
`<pack>@<range>` names a pack the template ships. A pin ending `from <repo>@<commit>` names one
another corpus wrote, at a full 40-character commit. A pin the update cannot satisfy refuses
the whole update, before anything changes. No pins vendors no packs.
[Source packs](source-packs.md) covers the pack format and `yidam source check`.

Write either list on one line, or one name to a line. Quotes and comments are fine. The update stops
at a list it cannot read, and at a domain the template does not have. It has then changed nothing,
and its message says what to write.

## `.yidam/tonpa.toml`

Bundle dependencies on other derived corpora. Written by `yidam tonpa add`; the lock file
beside it records the hashes `tonpa verify` checks.
A key no table knows is refused here too.

```toml
[package]
name = "my-domain"

[dependencies.upstream-hydrology]
github = "someone/hydrology-corpus"
tag    = "v1.2.0"
```

A dependency is named by exactly one source — `github`, `url`, or `path`. A `path` may add
`rev = "<full sha>"` to read the sibling at that commit instead of its working tree. A pinned
path may also add `export = "<file>"`. That file is read at the pin, unpacked to
`.yidam/tonpa/<name>/export/` and hashed in the lock. It is refused when the corpus moved
after the commit that last wrote it.

A pinned path may also add `remote = "<git url>"`. `tonpa install` fetches the commit from it
on a machine with no sibling at `path`, such as a CI runner. See
[pinned path dependencies](sharing-derivations.md#pinned-path-dependencies).

`[index] merge_imported_index` says whether the vector index holds the dependencies' nodes
beside this corpus's. It defaults to `true`.

```toml
[index]
merge_imported_index = false
```

Set to `false`, `yidam embed` writes no dependency records and removes the ones it wrote
before. `retrieve` stops ranking the dependency rows an index already holds. Keyword
search spans the dependencies either way.
[Sharing a derivation](sharing-derivations.md#what-changes-once-a-dependency-is-installed) says
what the index holds and what is published from it.
An empty dependency list has the same effect as omitting the file. Both are valid.

## `.yidam/corpus/<class>.ont.yml`

Each class file defines the properties and relationships its instances can use.
See [the class file structure](information-architecture.md#ontology-class-definitions) for a complete example.

**`required`** determines what happens when a node omits a property.

| Value | Result of an omission |
|---|---|
| `true` | `missing-property` reports an error |
| `false` | The check accepts the omission silently |
| Omitted | The check warns and allows the omission |

**`implemented_by`** names a Rust `struct` or `enum` under `crates/`.
When you set this key, `unimplemented-class` fails if it cannot find the type.
Use the exact spelling. Rust distinguishes `HTTPServer` from `HttpServer`.
Omit the key for [classes without a matching Rust type](ontology/what-an-ontology-is.md#an-ontology-is-not-a-specification-of-the-code).

**`type`** supports `string`, `text`, `date`, `number`, `ref`, `claim`, `quotation` and `list`.
The CLI accepts other type names without validating their values.

- Write a `number` without quotes. Declare its `unit` once on the property.
- For a `quotation`, set `of` to the catalog entry and `span` to the quoted words.
  Lint compares them with the cached source. Include `sha256` when the entry holds several artifacts.

**A `list` holds several values**, and declares what they are in one of two ways.
`items: number` makes every item a number. `fields:` makes every item a record, declared in
the grammar a property is:

```yaml
  - name: effects
    type: list
    fields:
      - { name: label,     type: string, required: true }
      - { name: value,     type: number, unit: elasticity }
      - { name: claim_tag, type: claim }
      - { name: source,    type: ref }
```

A record is closed, as a class is: `property-type` reports a key no field names. A `claim`
field is the standing of that entry, not of the node, and is counted once per entry. In an
entry that has one, `source` must resolve as a link's `source:` does
(`entry-source-unresolved`). A bare `type: list` holds any non-empty list. Declaring both
`items:` and `fields:`, or a field typed `list` or `quotation`, is reported by
`list-declaration-invalid`. See RFC-0050.

**A `string` may declare the values it admits**, as `values: [extant, demolished, ruin]`
beside `type:`. Declaring the set closes it. `property-type` reports an instance holding
anything else and names the set. The compiled class schema carries the set as `enum`. The
match is exact, as written. The field binds `string` only. On every other type it is carried
through unchanged. A set on a coined type constrains nothing until the property is retyped.

**A coined type is read by nothing.** Its values pass every check, so
`property-type-unknown` warns on it, for a property or a record field. The known types are
`string`, `text`, `ref`, `date`, `number`, `claim`, `quotation` and `list`. A value holding
records is a `list` with `fields:`. The finding does not gate.

**`metrics:` names the figures a class's instances add up to.** It sits beside `properties:`
and `edges:`. It is a statement about the instances, not a node class. A class named `metric`
or `measure` is unrelated to it.

```yaml
metrics:
  - name: total_cases
    aggregate: sum
    over: cases
    by: region
    description: Reported cases, summed per region.
  - name: reports
    aggregate: count
```

`aggregate` is one of `count`, `sum`, `avg`, `min` or `max`. Every aggregate but `count`
names a `number` property in `over`. A `by` names a `string` property and splits the figure.
A metric may not share a name with a property or another metric.
`metric-declaration-invalid` reports an entry that breaks a rule, and only that entry.
`metric-sums-a-ratio` warns on a `sum` over a property whose `unit` is `percent`, `%` or
`ratio`. See RFC-0071.

**`cardinality:` on an edge says how many nodes each instance links to.** It is one of `one`,
`zero-or-one`, `one-or-more` or `many`. The bound covers one relationship in one direction,
whatever the target. So every entry of that relationship and direction declares the same
value, or none does. An entry with no `direction` counts as `out`.
`edge-cardinality-invalid` reports a value outside the four, and a group that disagrees.
Absent bounds nothing. See RFC-0072.

Two checks count each instance's links against a valid bound. They count distinct nodes that are
instances of a target class. For `out`, that is the nodes an instance links to. For `in`, it is
the nodes linking to it. `edge-cardinality-exceeded` is an error: more than one node reached through `one`
or `zero-or-one`. `edge-cardinality-unmet` warns when no node is reached through `one` or
`one-or-more`. It does not gate.

**`acyclic: true` on an edge says following it never comes back.** A prerequisite, an
amendment or a part may say it. One entry covers its relationship in its direction, whatever
the target. `edge-cycle` is an error. It reports each set of nodes that reach one another by
it once, on the node whose path sorts first. A node that links to itself is a set of one. A
symmetric relationship, written at both ends, loops by design and does not declare it. `false`
and absent check nothing. See RFC-0089.

**`acyclic: <group>` walks several relationships as one order.** `requires` and `builds-on`
may both mean "taken first". When both write `acyclic: prerequisite`, a loop through the two is
one `edge-cycle` finding, and it names both. A group name is kebab-case. `true` is a group of
one, so two relationships that each say `true` are still walked apart. A relationship and its
inverse loop by construction, so never put the two in one group. See the amendment to RFC-0089.
To ask which node comes first or last, see
[Counting links](cli-reference.md#counting-links).

**An edge's `target:` names a class of this corpus.** `edge-target-unknown-class` is an error where
no `<class>.ont.yml` has that name. An entry with no `target:` names no class, and is fine.

**One end is enough.** A class may declare an edge its own instances write, with `direction: out`.
Or the class they link to may declare it, with `direction: in`. Here only `gage` says that concepts
link to gages, and a concept may write the link:

```yaml
# gage.ont.yml
edges:
  - relationship: measured-by
    target: concept
    direction: in
```

An `in` entry covers links that land on its own class, and no other. That holds under every
[`edge_policy`](../yidam/prelude/GRAPH.md#which-classes-are-source-classes-and-which-end-declares-it).

**`qualifiers:` on an edge names a key its links may carry, and the values it may hold.** Call it
a *link qualifier*. A claim's qualifier is a different thing: the scope inside an evidence tag.

```yaml
# agency.ont.yml
edges:
  - relationship: permits
    target: site
    direction: out
    qualifiers:
      - name: status
        values: [pending, issued, revoked]
```

An instance writes it beside `target` and `relationship`:

```yaml
links:
  - target: ../site/mill.yml
    relationship: permits
    status: pending
```

It is optional on every link. Its values are strings, and the list is closed. There is no
default, no `required` and no free text; use `note` for that. A name may not be `target`,
`relationship`, `note`, `claim_tag` or `source`.

Three checks read it. `edge-qualifier-value` is an error: a link holds a value outside the list,
or one that is not a string. `edge-qualifier-invalid` is an error on the class: a declaration that
cannot be read. `edge-key-undeclared` warns on a key that no class declares for that relationship.

**Either end may declare it.** An `out` entry covers the links its instances write to `target`. An
`in` entry covers the links `target` writes to it. If both ends declare one name for the same
links, they must list the same values. If they differ, `edge-qualifier-invalid` reports it
once. Until that is fixed, a link may hold a value from either list.

[Filtering a hop](cli-reference.md#filtering-a-hop) shows how to query one. `yidam lint`,
`yidam query` and `yidam schema` read link qualifiers, and nothing else does yet. The SDKs, the
exports, the `yidam graph` report and the MCP tools do not carry them. See
[RFC-0097](rfcs/0097-an-edge-declares-a-link-qualifier.md).

**Metrics and edge bounds are read back as written.** `yidam graph --format json` gives each class a `metrics`
list and each edge its `cardinality`. A metric is listed when it has a name, valid or not. It
carries the `unit` of the property its `over` names, except on a `count`. The MCP tool
`licensed_edges` gives each edge its `cardinality` too. Both carry `acyclic` where it is
declared: `true`, or the group's name. A class that declares neither reads as
before: the keys are omitted, not empty.

**Each declaration reads its `review` from git history.** `licensed_edges` edges carry it. So do
the classes, properties and edges of the `yidam graph` report. It holds a `state` and the `commit` that
wrote the content. The state is `drafted`, `attested` or `unattested`. `attested` depends on the
reading clone's signing configuration and gates nothing. The key is omitted where history cannot say.
It can also name [the agents that commit credits](#which-co-authors-are-agents).
See [RFC-0078](rfcs/0078-a-declaration-reads-its-review-from-history.md).

**`outgoing: optional` exempts a class from `orphan-out`.** Some classes end a path: a
reading, a measurement, a leaf the rest of the graph points at. Their instances link to nothing
and are complete. Declaring it on the class means `orphan-out` does not fire for any of its
instances. It is per class, never per node, so the exemption is reviewed where the ontology is.
Any other value, or none, is `required`.

### Which co-authors are agents

A `review` also carries `agents` when the commit that wrote the content names an agent as a
co-author. It is a list of those `Co-Authored-By:` values, as written and in order:

```json
"review": {
  "state": "attested",
  "commit": "5f0c2b9e7a414d0c9d3e6a1b8c2f7e55d1a4b3c6",
  "agents": ["Claude Opus 5.6 <noreply@anthropic.com>"]
}
```

**`attested` beside `agents` is not a review.** It is a signed commit that an agent took part in.
No field says that a person read the declaration.

**A co-author is an agent by its address.** The address in angle brackets must be one of these. Case
does not matter:

| Address | Written by |
|---|---|
| `noreply@anthropic.com` | Claude Code |
| `noreply@openai.com` | Codex, when its attribution is on |

The name is never read, so a person called Claude does not match. The list is built in, and no
setting changes it.

**No `agents` key means unknown.** A harness can leave the line out, and a rewritten message can
drop it. Git must read the line as a trailer, so one in the body of the message does not count.

## Environment variables

Every variable the CLI reads or sets is registered once, in
[`src/env.rs`](../yidam/cli/src/env.rs). One rule covers how each is read:

- A value that is empty after trimming counts as unset.
- A value is used trimmed.
- An invalid value is refused, and the error names the variable. It never falls back to a default.

There are two exceptions. An empty `YIDAM_SERVE_TOKEN` is refused, because unset would mean
"no token". `ORT_LOG` belongs to ONNX Runtime's `ort`, which reads it untrimmed, so `yidam` does.

Each table gives a variable's **type** and its **default**. The **Empty** column says what an
empty value does. `unset` is the rule above. `refused` stops the command. `set` means presence
alone counts, so an empty value still switches the knob on.

A gate, [`env_reference.rs`](../yidam/cli/tests/gates/env_reference.rs), holds these tables to
the code. A variable read anywhere and missing here fails it, and so does a row nothing reads.

### Corpus and runtime

| Variable | Type | Default | Empty | Read by | Effect |
|---|---|---|---|---|---|
| `YIDAM_ROOT` | path | — | unset | commands that accept `--root`, `cluster`, `yidam-edit` | Unless `--root` overrides it, yidam searches this directory and its parents for the nearest `.yidam/`. If the search fails, the error names `YIDAM_ROOT`. `bin/yidam-edit.mjs` sets it from `--root` for the editor's server |
| `YIDAM_SERVE_TOOLS` | string | every tool | unset | `serve --mcp` | A comma-separated list of the canonical tools to serve, as `--tools`. The flag wins; naming it beside `--profile` is refused. See [`[serve] tools`](#serve-tools) |
| `YIDAM_SERVE_ANNOUNCE` | flag | by the bind | unset | `serve --mcp --http` | Whether a server announces itself where no flag says: `0` for never, `1` for always. It outranks [`[serve] announce`](#serve-announce). Experimental |
| `YIDAM_ANNOUNCE_DIR` | path | a per-user directory | unset | `serve --mcp --http`, `serve --list` | Where announcements are written and read. See [Finding a running server](mcp-server.md#finding-a-running-server). Experimental |
| `YIDAM_SERVE_TOKEN` | string | — | refused | `serve --mcp --http` | The bearer token every request must carry. Setting it beside `--token-file` is refused. A secret: never printed |
| `YIDAM_FETCH_IDLE_SECS` | secs | `30` | unset | `tonpa add`, `install`, `update`; `cluster ask` | A bundle fetch fails when no bytes arrive for this long. Whole seconds, positive; anything else is refused before a request is sent |
| `YIDAM_FETCH_TOTAL_SECS` | secs | `300` | unset | `tonpa add`, `install`, `update`; `cluster ask` | A bundle fetch fails when it is not complete within this long. Validated as `YIDAM_FETCH_IDLE_SECS` is |
| `YIDAM_FETCH_MAX_BYTES` | count | `1073741824` | unset | `catalog fetch`, `source` | The most one answer may hold, as sent and as decoded. A larger one is refused and nothing is kept. The pages of a paged source may hold a quarter of it together |
| `YIDAM_GITHUB_URL` | string | `https://github.com` | unset | `tonpa add`, `install`, `update` | The host an `org/repo` dependency resolves against: its latest release is read from the redirect at `<host>/org/repo/releases/latest/download/bundle.yiz`. Set it for a GitHub Enterprise host |
| `YIDAM_CACHE_DIR` | path | `$XDG_CACHE_HOME/yidam/vault` | unset | every vault command, `catalog`, `source` | Where vault artifacts are cached on this machine. It wins outright; a step sees it only through `pass_env` |
| `YIDAM_BUDGET_ROUNDS` | count | — | unset | `hook session-start`, `cycle --record` | How many rounds an unattended run of the loop may take. Read once, when the session opens. Told in the brief, not enforced |
| `YIDAM_BUDGET_MINUTES` | count | — | unset | `hook session-start`, `cycle --record` | How many minutes an unattended run of the loop may take. Read as `YIDAM_BUDGET_ROUNDS` is |
| `YIDAM_CONTACT` | string | — | unset | `catalog fetch`, `source` | Appended to the fetcher's user agent as `(+<contact>)`. A pack declaring `contact = "required"` is refused without it |
| `XDG_CACHE_HOME` | path | `$HOME/.cache` | unset | the vault cache | The base of the vault cache when `YIDAM_CACHE_DIR` is unset |
| `XDG_RUNTIME_DIR` | path | — | unset | `serve --mcp --http`, `serve --list`, on Linux | The base of the announcement directory |
| `XDG_STATE_HOME` | path | `$HOME/.local/state` | unset | `serve --mcp --http`, `serve --list`, on Linux | The base of the announcement directory when `XDG_RUNTIME_DIR` is unset |
| `LOCALAPPDATA` | path | — | unset | the vault cache, on Windows | Where Windows keeps the vault cache when neither name above is set: `%LOCALAPPDATA%\yidam\vault`. Not read elsewhere |
| `HOME` | path | — | unset | the vault cache; a step's process | The last fallback for the vault cache. Handed to every step and elector |
| `PATH` | string | — | unset | `doctor`; a step's process | Searched for tools. Handed to every step and elector |
| `FASTEMBED_CACHE_DIR` | path | — | unset | `index build`, `retrieve`, `model fetch` | The model cache when `[index] cache_dir` is unset |
| `HF_HOME` | path | — | unset | `model`, `doctor`, the model download | Beats every other model cache setting. Read by fastembed too |
| `HF_ENDPOINT`, `HF_TOKEN` | string | — | unset | the model download | Read by fastembed, not by `yidam`: a mirror, and a token for a gated model |
| `ORT_DYLIB_PATH` | path | `libonnxruntime.dylib` | unset | embedding, on an Intel Mac build | The ONNX Runtime library to load. Unset leaves the search to the system loader |
| `ORT_LOG` | string | `error` | unset | embedding | The least severe of ONNX Runtime's own lines to print on stderr: `verbose`, `info`, `warning`, `error` or `fatal`. It is read exactly, so any other value is `error`, one with a space included. Under `serve --http` they [never hold up an answer](mcp-server.md#its-stderr-and-who-reads-it) |
| `GIT_INDEX_FILE` | path | — | unset | the staged gates, under a git hook | The index git exported to the hook. A relative path is taken against the top level |
| `CLAUDE_PROJECT_DIR` | path | — | unset | `hook` | The project Claude Code runs a hook for. The hook reads it after its working directory, and never for Antigravity |
| `GIT_SSH_COMMAND`, `GIT_SSH` | string | — | unset | `due` | The ssh `due` probes a remote with. It adds batch-mode flags to the first, and leaves a `GIT_SSH` wrapper alone |

### Credentials

None of these is printed, and none reaches a step or an elector unless its declaration names it
in `pass_env`.

| Variable | Type | Default | Empty | Read by | Effect |
|---|---|---|---|---|---|
| `YIDAM_VAULT_<NAME>_ACCESS_KEY_ID`, `YIDAM_VAULT_<NAME>_SECRET_ACCESS_KEY`, `YIDAM_VAULT_<NAME>_SESSION_TOKEN` | string | — | unset | every vault command | One vault's keys. `<NAME>` is the vault's name upper-cased, hyphens as underscores |
| `YIDAM_VAULT_<NAME>_ROLE_ARN`, `YIDAM_VAULT_<NAME>_ROLE_SESSION_NAME` | string | — | unset | every vault command | One vault's role, assumed by web identity. A vault given its own role and its own keys is refused |
| `YIDAM_VAULT_<NAME>_WEB_IDENTITY_TOKEN_FILE` | path | — | unset | every vault command | The token file for that role |
| `YIDAM_INDEX_ACCESS_KEY_ID`, `YIDAM_INDEX_SECRET_ACCESS_KEY`, `YIDAM_INDEX_SESSION_TOKEN` | string | — | unset | the remote index | Keys for the vector index `[index.remote]` declares |
| `YIDAM_INDEX_ROLE_ARN`, `YIDAM_INDEX_ROLE_SESSION_NAME` | string | — | unset | the remote index | A role for that index, assumed by web identity. Its own role and keys together are refused |
| `YIDAM_INDEX_WEB_IDENTITY_TOKEN_FILE` | path | — | unset | the remote index | The token file for that role |
| `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_SESSION_TOKEN` | string | — | unset | the `default` vault and the remote index only | The fallback keys when their own variables are unset. Never read for any other vault |
| `AWS_ROLE_ARN`, `AWS_ROLE_SESSION_NAME` | string | — | unset | the `default` vault and the remote index only | The fallback role, on the same terms |
| `AWS_WEB_IDENTITY_TOKEN_FILE` | path | — | unset | the `default` vault and the remote index only | The fallback token file |
| `YIDAM_TONPA_TOKEN` | string | — | unset | `tonpa add`, `install`, `update` | A token for private dependencies. Sent as a bearer to the host of a bundle's `url`, to the GitHub API for an `org/repo` release, and to git as the password for a pinned path's `https://` remote. Never sent to a host a request redirects to. See [private dependencies](sharing-derivations.md#private-dependencies) |
| `YIDAM_TONPA_TOKEN_<NAME>` | string | — | unset | `tonpa add`, `install`, `update` | One dependency's own token, which wins over `YIDAM_TONPA_TOKEN` for it. `<NAME>` is the dependency's name in capitals, every other character an underscore |
| `AWS_ENDPOINT_URL_STS` | string | — | unset | web identity | The STS endpoint. Unset, the regional one is used |
| `AWS_REGION`, `AWS_DEFAULT_REGION` | string | — | unset | web identity | The region of that endpoint, `AWS_REGION` first. Neither set means the global endpoint |

### Step and elector contract

The CLI sets these on the process it runs. It never reads them as input. A step is handed the
step contract, an elector the elector contract. Both also get `PATH`, `HOME`, `TMPDIR`, `LANG`,
`TZ`, `TERM`, the `LC_*` names, and what their `pass_env` names.

| Variable | Type | Default | Empty | Read by | Effect |
|---|---|---|---|---|---|
| `YIDAM_IN` | path | — | unset | a step | The scratch tree holding what the step declared in `reads`. The step runs there |
| `YIDAM_OUT` | path | — | unset | a step, an elector | The scratch tree the process writes into. Only declared paths are committed |
| `YIDAM_STEP` | string | — | unset | a step | The step's name |
| `YIDAM_INPUT_COMMIT` | string | — | unset | a step | The commit the inputs were read from |
| `YIDAM_GRAPH` | path | — | unset | a step | The resolved corpus, sliced to what the step reads. Absent when its `reads` admit no corpus node |
| `YIDAM_TABLES` | path | — | unset | a step | The declarations of the tables the step reads. Absent when it reads none |
| `YIDAM_SEAT` | string | — | unset | an elector | The seat being dispatched |
| `YIDAM_QUESTION` | string | — | unset | an elector | The question it answers |
| `YIDAM_POSITION` | string | — | unset | an elector | Where its position is expected, under `YIDAM_OUT` |
| `YIDAM_MODEL`, `YIDAM_MODEL_VERSION` | string | — | unset | an elector | The model and version the seat's registry row records |
| `YIDAM_CONFIG_DIGEST` | string | — | unset | an elector | The digest of the seat's declaration that row records. Not a config path |

[`dispatch`](cli-reference.md#dispatch-runs-an-agent-seat-and-proposes-what-it-wrote) and
[`run`](cli-reference.md#run-is-a-plan-and-only-an-operational-commit-advances-your-branch)
say what each process may write.

### Install and tooling

| Variable | Type | Default | Empty | Read by | Effect |
|---|---|---|---|---|---|
| `YIDAM_BIN_DIR` | path | `~/.local/bin` | unset | `install.sh` | Where the binary is installed |
| `YIDAM_VERSION` | string | the newest release | unset | `install.sh` | Install this release rather than the newest: a tag, `cli/v1.2.3`, or a bare `1.2.3` or `v1.2.3` |
| `YIDAM_REPO` | string | `rigpai/yidam` | unset | `install.sh`, `render-formula.sh` | Resolve releases from a fork |
| `YIDAM_API` | string | `https://api.github.com` | unset | `install.sh` | The GitHub API origin, for an Enterprise host |
| `GITHUB_TOKEN`, `GH_TOKEN` | string | — | unset | `install.sh` | Raises the release-listing rate limit, `GITHUB_TOKEN` first. The anonymous limit is 60 an hour per IP |
| `YIDAM_REF` | string | the newest `cli/v*` release | unset | `yidam-vendor-update`, `yidam-vendor-status` | Target a tag, a branch or `HEAD` instead |
| `YIDAM_SOURCE_ORIGIN`, `YIDAM_SOURCE_COMMIT` | string | — | unset | `yidam-build-source` | The repository and commit to build. `yidam-vendor-update` sets both; the task refuses to run without them |
| `YIDAM_BIN` | path | `yidam` on `PATH` | unset | the Claude Code plugin's launcher; the extension tests | The binary to run. The launcher refuses one that is not executable |
| `YIDAM_CODE` | string | `code` | unset | `ext-dev` | The editor CLI |
| `YIDAM_EDIT_PORT` | number | the editor's own | unset | `edit-dev` | Passed to `yidam-edit` as `--port` |
| `YIDAM_BUILD_COMMIT` | string | the checkout's `HEAD` | unset | `build.rs` | The commit `yidam --version` reports |

### Contributor and test knobs

These matter only inside this repository.

| Variable | Type | Default | Empty | Read by | Effect |
|---|---|---|---|---|---|
| `YIDAM_REQUIRE_CONTRACT` | flag | — | unset | the extension tests | `1` or `true` turns a missing or stale binary from a skip into a failure. CI sets it |
| `YIDAM_PACK_OUT` | path | — | unset | `editors/web/scripts/check-package.mjs` | Keeps the checked tarball at this path, so the publish job ships what was inspected |
| `YIDAM_QUALITY_REPORT` | path | — | unset | the docs build | The quality report `/quality/` renders. Unset, the page says none was available |
| `YIDAM_FULL_LCOV` | path | — | unset | the docs build | The all-features LCOV behind the line coverage on `/quality/coverage/` and the README badge. Unset, the badge says unavailable |
| `YIDAM_QUALITY_SERIES` | path | — | unset | the docs build | The history behind the quality trend. Unset, the series is empty |
| `YIDAM_EMBED_PARITY` | string | — | unset | the embed parity tests | `1` runs the cross-SDK embedding parity check; anything else skips it |
| `YIDAM_TEST_S3` | flag | — | unset | `vault_s3` | `1` or `true` runs the vault tests against a local MinIO |
| `YIDAM_TEST_S3VECTORS` | flag | — | unset | `s3vectors_live` | `1` or `true` runs the remote index tests against real S3 Vectors |
| `YIDAM_TEST_S3VECTORS_BUCKET` | string | — | unset | `s3vectors_live` | The bucket those tests use. They fail without it |
| `YIDAM_TEST_S3VECTORS_REGION` | string | `us-east-1` | unset | `s3vectors_live` | Its region |
| `YIDAM_TEST_STS_EMULATOR` | flag | — | unset | `vault_web_identity` | `1` or `true` runs the web identity tests against an STS emulator |
| `YIDAM_PREVIOUS_VERSION` | string | — | unset | `receipt-compat`, `record-compat` | The released CLI to compare this tree with, as `0.17.0` or `cli/v0.17.0`. Each task sets its own |
| `YIDAM_PREVIOUS_BIN` | path | — | unset | `receipt_compat`, `record_compat` | That release's binary. The task downloads it; the tests fail without it |
| `YIDAM_JOURNEY_TRANSCRIPT` | flag | — | unset | the session journeys | `1` or `true` prints a passing journey's transcript too |
| `YIDAM_E2E_CNI` | string | `calico` | unset | `cluster/e2e/run.sh` | `calico` or `cilium`: the CNI that enforces the egress policy |
| `YIDAM_E2E_IMAGE` | string | built | unset | `cluster/e2e/run.sh` | An image already built from `yidam/cluster/Dockerfile` |
| `YIDAM_E2E_KEEP` | flag | — | unset | `cluster/e2e/run.sh` | `1` or `true` leaves the cluster up afterwards |
| `YIDAM_E2E_ARTIFACTS` | path | a temporary directory | unset | `cluster/e2e/run.sh` | Where diagnostics go on failure |
| `YIDAM_E2E_BREAK` | string | — | unset | `cluster/e2e/run.sh` | A deliberate defect, to show the job can go red |
| `YIDAM_E2E_RUN_SECS` | secs | `1800` | unset | `cluster/e2e/run.sh` | How long the run may take |
| `YIDAM_E2E_STALL_SECS` | secs | `180` | unset | `cluster/e2e/run.sh` | How long the run may go without progress |
| `YIDAM_LINT_INSTALL_PAUSE_SECS` | secs | `5` | unset | `scripts/mise-install-lint-tools.sh` | The pause between attempts to install the lint tools |

## Editor settings

The VS Code extension contributes five settings; [Editor setup](editor-setup.md) explains when
each matters.

| Setting | Default | Effect |
|---|---|---|
| `yidam.path` | `""` | An explicit binary path, outranking every other resolution step |
| `yidam.lint.showBaselined` | `true` | Show findings the baseline already records, as faded Hints |
| `yidam.diagnostics.debounceMs` | `400` | Wait after a save before re-running the reports — they walk the whole corpus per run |
| `yidam.claims.decorate` | `true` | Tint `[verified]` / `[inference]` / `[open]` inline |
| `yidam.vendor.protect` | `true` | Guard `.yidam/.vendor/` against edits the next re-vendor would discard |

High-contrast themes always disable inline claim colors, even when `yidam.claims.decorate` is on.

Turning off `yidam.lint.showBaselined` hides existing findings in the editor.
The CLI still checks them against `.yidam/lint-baseline.yml`.
