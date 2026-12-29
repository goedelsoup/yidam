# RFC-0105 — An organization bounds what a corpus may configure, through properties its repository carries

- **Status:** Draft
- **Commands:** `managed check`, `managed fetch`
- **Surface:** `path yidam/cli/src/managed.rs`
- **Track:** I88
- **Relates to:**
  - #2236 and #2251, which gave configuration one resolver and one rule of precedence. §4 adds
    the first layer that resolver was written to take.
  - RFC-0029 (the write tier). §3 bounds `[serve] act`, and keeps its line between withholding
    the tier and stopping the server.
  - RFC-0026 (the orchestrator layer) and #1233 (the lander's App token). §5.3 reads the
    properties with the token the lander already mints.
  - RFC-0024 (policy as code). §7 adds one key to the document a decision is asked about, and
    changes no default rule.
  - #2240, which gave environment variables one registry. §1 keeps the bounds in a table of the
    same kind.
  - RFC-0099 D1 (tiers). Every name here ships `experimental`.
  - #3125, the epic, and #3126, which tracks this RFC and the Roadmap below. #3127, #3128 and
    #3129 are the three uses it leaves out.
- **Versioning layers touched:**
  - **CLI.** Minor. One command group, one environment variable and one `doctor` check.
  - **Reports.** One report, for `managed check`. The lander's record gains one field.
  - **Policy input.** One optional key, `repo.properties`.
  - **Template.** One step in the inherited CI workflow.
  - **Config file, MCP contract, bundle format, lock, prelude, SDKs, class schema.** None.
  - **The bump.** A CLI minor at the next release.
- **Downstream reference case:** none yet. No derived repository has asked for this. The
  evidence is a test in an organization on the free plan on 2026-12-29 and public reads of four
  organizations that already use properties as controls. The Problem section gives both.

## Summary

A corpus's configuration is one committed file, and anyone who can write to the repository can
change it. An organization that runs many corpora cannot say that none of them may turn on the
write tier, or that every one must push with a credential that expires.

GitHub lets an organization attach properties to a repository that the repository's own
writers cannot change. This RFC reads a small, closed set of those properties as **bounds** on
configuration keys. A new command, `yidam managed check`, compares the committed file against
them. A command that reads a bounded key holds the bound at run time, and the cluster's lander
holds it before it pushes.

The properties reach the binary as a file somebody hands it. yidam fetches them only when
asked. A checkout that is handed none behaves as it does today, and §8 says where that leaves
enforcement.

## Problem

### Configuration has one author

`Config::resolve` in [`config.rs`](../../yidam/cli/src/config.rs) carries the comment *"The one
place precedence is decided: today, the file over the defaults."* The file is
`.yidam/config.toml`, and it is committed.

[The threat model](../threat-model.md) says who may write it. *"The corpus author is trusted"*,
and an agent in the checkout reaches *"every tracked file, git, and `yidam` itself"*. For one
corpus that is the right model. Three keys show what it leaves an organization without:

| Key | What it decides |
|---|---|
| `[serve] act` | Whether a server of this corpus may commit |
| `[cluster] git_auth` | Whether the lander pushes with a key that has no expiry, or a token that lasts an hour |
| `[cluster] max_open_proposals` | How many proposals may wait for a person before a run is declined |

Each is one line in a file the bounded party edits. A review of that edit, by that corpus's own
maintainers, is the only control. Nobody holds one line across twenty corpora.

### Organizations already hold controls this way

These are unauthenticated reads of public repositories, taken on 2026-12-29.

| Repository | Properties | Among them |
|---|---|---|
| `hashicorp/terraform` | 16 | `GHA_Pinned_Hashes_Check`, `compliance_scoped`, `SRE_Reliability_Checks` |
| `github/docs` | 12 | `CodeQL-Block`, `dependency-review-action-enabled`, `deployable` |
| `elastic/elasticsearch` | 2 | `security_level`, `renovate_require_pr` |
| `microsoft/vscode` | 6 | `activeRepoStatus`, `global-rulesets-opt-out` |

The names say what they are for: a property switches a tool on, off, or into a stricter mode
for one repository. The `hibernate` organization goes one step further in its own workflows,
and picks a runner from `github.event.repository.custom_properties`.

### What the mechanism does, as measured

Two properties were defined in an organization on the free plan, read from a new repository on which
no value had been set, and deleted. The other rows are read from GitHub's published API
description and its permission data.

| Question | Answer |
|---|---|
| What does a required property with a default return, where nothing was set? | The default, as an ordinary value. Nothing marks it as inherited. |
| What does an optional property with no value return? | The repository's own endpoints omit it. The organization's listing gives it as `null`. |
| Who may set a value? | Organization actors only, unless the definition says otherwise. Both test definitions came back `org_actors`. |
| What reads a repository's values? | Any token with `Metadata: read`, which every App installation has. A public repository answers with no token, and a private one answers 404. |
| Does a workflow need an API call? | No. The `repository` object carries the properties as a map in 250 of the 303 webhook payloads, `push` among them. |
| Can a repository token read the definitions? | No. The organization's schema answers 404 to a non-member. |
| What may a value hold? | A string of at most 75 characters, a choice from a list, several choices, `true` or `false`, or a URL. |
| Which repositories have properties? | Those an organization owns. `goedelsoup/yidam` belongs to a user and has none. |

### A fact about the forge already has a route in

`at_rest` in [`policy/input.rs`](../../yidam/cli/src/policy/input.rs) takes one such fact, and
its comment gives the rule: *"`is_private` is a fact about the forge and cannot be discovered
offline, so it is passed in."* The inherited workflow passes it from
`github.event.repository.private` through an environment variable, and the job makes no
network call. This RFC sends the properties by the same route.

## Proposal

### 1. A bound

A bound is a limit on one configuration key, carried by one repository property. The set is
closed. It lives in one table in the binary, the way every environment variable lives in
`REGISTRY` in [`env.rs`](../../yidam/cli/src/env.rs). No rule derives a property's name from a
key's.

The table opens with three rows.

| Property | Define it as | Key | Kind |
|---|---|---|---|
| `yidam-serve-act` | `true_false` | `[serve] act` | permit |
| `yidam-cluster-git-auth` | `single_select` over `deploy-key` and `github-app` | `[cluster] git_auth` | exact |
| `yidam-cluster-max-open-proposals` | `string`, with the pattern `^[0-9]+$` | `[cluster] max_open_proposals` | ceiling |

- **permit.** `false` withdraws what the key would turn on. `true` bounds nothing.
- **exact.** The key must hold this value.
- **ceiling.** The key may not exceed this number, and an unset key takes it.

A property that is absent, or present as `null`, bounds nothing. Both spellings of "unset"
were measured, and they read the same here.

A default on the definition is a value like any other. That is how an organization bounds
every repository at once: it defines `yidam-serve-act` as required, with the default `false`.

A value the kind cannot read is an error that names the property. `yidam-serve-act = "no"` and
a ceiling of `"many"` both stop the command. Neither is read as unset.

`yidam-` is reserved. A property with that prefix that the table does not list fails `managed
check`, because a binary cannot report that a control holds when it cannot read the control.
At run time it prints one line on stderr and goes on.

### 2. The properties document

The properties arrive as a JSON file. GitHub emits two shapes, and both are read.

```json
{ "yidam-serve-act": "false", "security_level": "high" }
```

```json
[ { "property_name": "yidam-serve-act", "value": "false" },
  { "property_name": "security_level", "value": "high" } ]
```

The first is the map in an event payload and on the repository object. The second is what the
values endpoint returns. `null` and `{}` are a document with no properties in it.

Two things name the file.

| Name | Reaches |
|---|---|
| `--properties <FILE>` | `managed check` |
| `YIDAM_MANAGED_PROPERTIES_FILE` | Every command that reads a bounded key, and `managed check` when the flag is absent |

No key in `.yidam/config.toml` names it. A key in the file a bound limits would be a control
its own subject could delete.

### 3. What a bound does to each key

| Key | The file says | The bound says | At run time |
|---|---|---|---|
| `[serve] act` | `"when-identity"` | `false` | The server starts with the read tools. It gives the property as the reason, where it would name a failed clause. |
| `[serve] act` | `true` | `false` | The server does not start, and the error names the property. |
| `[cluster] git_auth` | any other value | a value | Each `cluster` command that reads the key stops, naming both. |
| `[cluster] max_open_proposals` | a larger number | a number | The smaller holds. `admit`'s record gives the cap and says the property set it. |
| `[cluster] max_open_proposals` | nothing | a number | The bound's number is the cap. |

The two `act` rows follow RFC-0029. `"when-identity"` already withholds the tier where a
clause fails and says which. `true` is, in the words of its own comment, *"the form for an
operator who wants a server that cannot write to be no server at all"*. A bound is one more
reason the tier is not available, and each form does with it what it already does with the
others.

A corpus with no `[cluster] remote` runs nothing on a cluster. The two cluster bounds say
nothing about it, and `managed check` reports them as not applying.

No run goes past a bound without saying so. Where a lesser behaviour exists the command takes
it and names the property. Where none exists it stops.

### 4. Where it enters

`Config::resolve` gains one layer. Its comment already reserves the place: a later layer *"is
added in `Self::resolve` and nowhere else"*.

After the file parses, the resolver reads the document that `YIDAM_MANAGED_PROPERTIES_FILE`
names, if it is set. It keeps the bounds beside the parsed file. A reader of a bounded key
asks for the key with its bound, and gets the value, the bound and which of the two held.

The file is not rewritten in memory. A reader that prints the configuration prints what is
committed, and says where a bound holds a different value. A reviewer reads one file, and it
is the one on disk.

A document that is named and cannot be read is an error. A corpus that was told it is bounded
does not run as though it were not.

### 5. Three places that hold a bound

#### 5.1 `yidam managed check`

It compares the committed file against the document and prints one row per bound.

| State | Meaning | Exit |
|---|---|---|
| `holds` | The file asks for no more than the bound allows. | 0 |
| `exceeded` | The file asks for more. The row gives both values and the file's line. | 1 |
| `invalid` | The property's value cannot be read as its kind. | 1 |
| `unknown` | A `yidam-` property this binary's table does not list. | 1 |
| `not-applicable` | The key belongs to a feature this corpus does not use. | 0 |

A file value above a ceiling is `exceeded` even though §3 would run with the smaller number.
The check is what keeps the committed file true.

It needs a document. With no flag and no variable it fails, because a check that cannot read
its subject has not passed. A document with no `yidam-` property in it passes, and says that
no bound is set.

`--format json` prints the same rows.

#### 5.2 A step in a workflow

The inherited CI workflow gains one step.

```yaml
- name: The organization's bounds hold
  env:
    PROPERTIES: ${{ toJSON(github.event.repository.custom_properties) }}
  run: |
    printf '%s' "$PROPERTIES" > "$RUNNER_TEMP/properties.json"
    yidam managed check --properties "$RUNNER_TEMP/properties.json"
```

The value goes through `env:` and never into the script's text. A property value is text an
organization member typed, and a workflow linter classes this context as one that can carry
shell. It is the same route `IS_PRIVATE` takes in that file today.

On a repository a user owns, the expression is `null` and the step passes with no bound set.

#### 5.3 The lander

Under `git_auth = "github-app"`, `cluster land` mints an installation token before it pushes.
Any installation token can read the repository's values. The lander reads them, applies §3 to
the configuration at the commit it is about to push, and lands nothing where a bound is
exceeded. Its record names the property.

Under `git_auth = "deploy-key"` the lander holds no token. A public repository still answers,
and a private one does not. The record then says the properties were not read.

One case follows from that and is stated here so that nobody finds it later. A lander on a
deploy key, against a private repository, cannot learn that `yidam-cluster-git-auth` asks for
`github-app`. The workflow step in §5.2 is what catches it, because it reads the committed
`git_auth` against the bound.

### 6. `yidam managed fetch`

The one command here that opens a connection. It asks GitHub for this repository's values and
writes the document, to stdout or to `--out <FILE>`.

- The repository is the one `origin` names, or `--repo <owner>/<name>`.
- The token is `GH_TOKEN`, then `GITHUB_TOKEN`. With neither it asks without one.
- `--api-url` names a GitHub Enterprise Server, as `[cluster.github_app] api_url` does.
- The client is the one [`outbound.rs`](../../yidam/cli/src/outbound.rs) builds.

A person runs it to see what CI will see. A scheduled workflow runs it if its event carries no
repository object, which the first open question asks about.

Where the token can also read the organization's definitions, `fetch` warns on stderr about
any `yidam-` property that repository actors may set. Where it cannot, it says the definitions
were not readable. It never fails on either.

### 7. The organization's own words reach policy

A bound reads three reserved names. Every other property is the organization's own vocabulary,
such as `security_level` or `data-classification`.

When a document is supplied, each decision's input carries the whole map at
`repo.properties`. No default rule reads it. A rule under `.yidam/policy/` can, and may decline
to push a record while `input.repo.properties["data-classification"]` is `restricted`.

That rule is committed in the repository, so this is a corpus using its organization's labels.
It is not an organization holding a line. §8 keeps the two apart.

### 8. What is enforced, and by whom

A bound is held wherever somebody the bounded party cannot overrule supplies the document.

| Place | Who supplies the properties | Who can take them away |
|---|---|---|
| A checkout on someone's machine | That person, with `managed fetch` | That person |
| The inherited CI workflow | The repository's own workflow file | Anyone who can write to the repository |
| A workflow the organization requires by ruleset | The organization | An organization owner |
| The lander | The cluster's operator | The cluster's operator |

The first two rows inform. The last two enforce. An organization that needs a bound to be
unavoidable requires a workflow of its own, which GitHub lets it target by property, and runs
the step in §5.2 there.

The threat model gains one actor and one limit.

| Actor | What they reach | Trusted |
|---|---|---|
| The organization that owns the repository | The bounds, wherever a properties document is supplied | Yes |

Under *What yidam does not protect against*: **a checkout nobody handed the properties.** A
bound is not read from the repository, so a binary run without the document does not know it
exists.

yidam also cannot tell who may edit a value. That is in the property's definition, which a
repository token cannot read. An organization that lets repository actors set a `yidam-`
property has a default and no control.

## What this does not touch

- **`.yidam/config.toml`.** It gains no key, and no existing key changes meaning where no
  document is supplied.
- **Writing to the forge.** yidam defines no property and sets no value. An organization does
  both in its own settings.
- **Properties an enterprise sets on an organization.** They can be read, on Enterprise Cloud,
  with an organization permission the default workflow token does not have. No event payload
  carries them. The document has room for them, and the second open question asks when.
- **Marking a repository as a corpus, an inventory of repositories for `intersect`, and a
  source-pack scheme.** #3127, #3128 and #3129, in that order.
- **Other forges.** The document is plain JSON, and anything can write it. Only `managed fetch`
  knows GitHub.
- **Rulesets and the Actions OIDC token.** An organization can put repository properties in
  the token a workflow presents to a cloud role. A role that reads them guards a vault more
  firmly than anything in this RFC, and it needs no change to yidam.

## Migration & compatibility

Nothing changes for a repository whose organization defines no `yidam-` property, or for any
command that is handed no document.

A derived repository gets the workflow step at its next re-vendor. It passes on a repository a
user owns, and on one whose organization has set nothing.

An organization adopts this in three moves. It defines the properties in §1's table. It sets
values, or a default on a required definition. It adds the step in §5.2 to a workflow it
requires, if the bound has to hold against the repository's own writers.

Every name ships `experimental`, so the table, the report and the document's shapes may still
move in a minor with a note.

## Alternatives considered

- **The property overrides the file, silently.** The committed file would say one thing and the
  binary would do another. Every review of the file would then be a review of a value that is
  not in force.
- **A committed copy of the properties, with a check against the forge.** This is how
  `tonpa.lock` works. Here the copy would sit where the bounded party can edit it, and the
  check that catches an edit needs the live read anyway.
- **Read the forge on every run.** Keyword search and the corpus gates run with no network today,
  and the reports are held to goldens. A value that depends on a request would end both.
- **Derive a property for every key.** A property's name and value are short, and a key that
  holds a list or a table does not fit. A mistyped property would also bound nothing, and no
  one would hear of it.
- **Let the repository map the organization's existing names onto bounds.** The mapping would
  belong to the bounded party. The organization's own workflow can rename a property in one
  `jq` expression before it writes the document.
- **Express a bound as a Rego rule.** Rules live in `.yidam/policy/`, which the bounded party
  commits.
- **An organization-wide file in a repository of its own.** Reading it needs a credential for
  a second repository on every run. The properties are already attached, access-controlled and
  present in the event. Such a file could later be one more writer of the same document.
- **Rulesets alone.** A ruleset governs a branch and a push. It does not govern what a server
  does once it is running.

## Roadmap

1. **The table, the document reader and `managed check`.** Useful with nothing else built: an
   organization can require it the same day.
2. **The resolver layer and `YIDAM_MANAGED_PROPERTIES_FILE`**, with the `serve` and `cluster`
   behaviour in §3 and a `doctor` check that reports whether a document was supplied.
3. **`managed fetch`.**
4. **The lander**, as §5.3 has it.
5. **The inherited workflow step**, with the configuration reference and the threat model.
6. **`repo.properties` in the policy input.**

Steps 1 and 5 together are the smallest thing an organization can use.

## Falsifier

- A release after step 5 ships, no organization has defined a `yidam-` property. Then the need
  was supposed and not found, and steps 2, 4 and 6 are not built.
- Organizations set bounds and also require no workflow. Then the feature informs and does not
  enforce, and the documentation should stop describing it as a control.
- The first requests are for keys that hold lists or tables. Then properties are the wrong
  carrier, and the organization-wide file in the alternatives is the design.

## Open questions

1. **Which events carry the repository's properties.** The API description puts them in 250
   webhook payloads. Whether `schedule` is one was not tested. §6 is the fallback.
2. **Properties an enterprise sets on an organization.** The proposal is that the document
   gains an `organization` section and that the stricter of two bounds holds. Whether to build
   it before an Enterprise Cloud organization asks.
3. **An unknown `yidam-` property.** §1 fails `managed check` on one. An organization that
   adopts a bound a newer release added then fails every repository pinned to an older one,
   until each updates. That may be what the organization wants, or it may be a flag.
4. **`managed check` with no document.** §5.1 fails. The other reading is that it passes and
   says nothing was supplied, as `doctor` does.
5. **The next rows of the table.** `[serve] record`, `[cluster.egress]` and whether a vault is
   required are candidates. Each needs a kind that fits, and the third is not one key.
6. **The name.** `managed` says who holds the bound and not what it is. `bounds` is the other
   candidate.
7. **GitHub Enterprise Server.** Which release first carries repository properties was not
   confirmed.
