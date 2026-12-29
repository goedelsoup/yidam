# Troubleshooting

## Start with `yidam doctor`

It answers, in one screen, the questions that were previously spread across a stderr warning, a
CI step and three reports. It writes nothing and does no network unless you pass `--remote`, so it is safe against a
checkout you only mean to inspect — which the rest of the reports are not.

```console
$ yidam doctor
yidam doctor — /home/you/my-domain

  ok    repository                     /home/you/my-domain
  ok    config                         every key is one this binary reads
  ok    env                            root from the working directory; vault cache /home/you/.cache/yidam/vault (HOME); model cache /home/you/my-domain/.fastembed_cache (default); fetch limits 30s (default) idle, 300s (default) total
  ok    mode                           authored — no `[corpus]` in .yidam/config.toml
  fail  provenance                     .yidam.toml records no resolvable commit
                                       → mise run yidam-vendor-update
  ok    binary                         this repository pins no binary — nothing can be shadowed
  skip  commit                         .yidam.toml records no resolvable commit to compare against — see provenance
  skip  release                        .yidam.toml records release `unreleased`, which names no release to compare against
  ok    path                           this repository pins no binary — PATH order does not matter
  warn  prelude                        no .yidam/.vendor/prelude/ — this repository carries no vendored prelude
                                       → mise run yidam-vendor-update
  warn  index                          no /home/you/my-domain/.yidam/index
                                       → yidam index build (needs the `index` feature)
  ok    computed                       this corpus computes nothing about itself, and declares no calculator
  ok    run-output-stamps-input-commit no committed output contains the commit its receipt was computed from
  ok    regen                          every REGEN block holds what its generator produces
  warn  routes                         `AGENTS.md` has no `yidam routes` block, so no re-vendor reaches its reading list
                                       → mise run yidam-vendor-update, then yidam migrate routes
  warn  scaffold                       no YIDAM region in `.github/workflows/ci.yml` or `.claude/CLAUDE.md`, so no re-vendor reaches the part that is yidam's
                                       → yidam migrate scaffold, then mise run yidam-vendor-update
  ok    ci                             runs yidam gates run (graph-check), yidam gates run (lint), yidam gates run (regen)
  ok    workflows                      19 `yidam` call(s) in 4 workflow(s), none this binary lacks
  ok    catalog                        no TTL declared — 1 source(s) never expire. Set `[catalog] ttl_days` or declare `ttl_days:` on an entry.
  fail  corpora                        not installed: hydrology
                                       → mise run tonpa-install
  ok    corpus                         no corpus files yet
  ok    contract                       no classes yet
  ok    migration                      no unfinished migration recorded
  ok    vault                          none declared
  skip  vault-kx                       opens a connection to each vault; pass `--remote` to ask
  ok    remote-index                   no remote index declared
  ok    policy                         3 decision(s), all inherited
  ok    governance                     single-elector — no .yidam/sangha/electors.md
  ok    kuten                          none — the loop runs on the template's defaults
  skip  kuten-read                     no kuten is declared, so nothing carries one
  ok    hook-stop                      no unfinished stop hook recorded
  ok    build                          <version> (<commit>) with features: reports, export-graph, tonpa, serve-http, vault-s3, s3-vectors, catalog-fetch, pdf-text

2 failing check(s), 4 warning(s).
```

The version and commit are redacted; your own run prints them. Pinning a pair here would
only mean every release falsifies it. Each finding names its own remedy; a check with
nothing to do names none. **It exits nonzero on what is wrong now**; warnings — no index, an old pin — are reported and do not affect the
exit code unless you pass `--strict`, which is the reading a CI job wants.

**An offer is not a defect.** `routes`, `scaffold`, `ci` and `contract` can each carry an offer:
something a release added since this repository adopted yidam. An undecided offer warns and says
which release offered it, so `--strict` fails on it. To decline one, name its id and a
decision record under `[doctor.declined]` in `.yidam/config.toml`. The check then reads
`declined` and names the record. See [Configuration](configuration.md#doctordeclined).

| Check | The question |
|---|---|
| `repository` | Am I in a derived repository? |
| `config` | Do `.yidam/config.toml` and `.yidam/tonpa.toml` parse? |
| `env` | Which settings come from the environment here, and from where? |
| `mode` | Is this corpus authored, or a projection? |
| `provenance` | Does this repository record where it came from? |
| `binary` | Is the running binary the one this repository pins? |
| `commit` | Was the running binary built at the commit this repository pins? |
| `release` | Does the pin name a later release than this binary? |
| `path` | Is `.yidam/bin` ahead on `PATH`? |
| `prelude` | How stale is the vendored prelude? |
| `index` | Is the index built, and is it current? |
| `computed` | What has this corpus computed about itself, and does it still stand? |
| `run-output-stamps-input-commit` | Does any committed output stamp the commit its inputs came from? |
| `regen` | Are the REGEN blocks current? |
| `routes` | Does `AGENTS.md` carry the reading routes a re-vendor updates? |
| `scaffold` | Do `ci.yml` and `CLAUDE.md` mark the part a re-vendor updates? |
| `ci` | Does this repository's CI run a corpus gate? |
| `workflows` | Does this binary have every command the workflows call? |
| `catalog` | Have any source records aged out? |
| `corpora` | Did the corpora this repository depends on arrive? |
| `corpus` | Can every corpus file be read? |
| `contract` | Has the ontology said what its classes require? |
| `migration` | Did every migration that started also finish? |
| `vault` | Can this repository reach its vaults, and where did each vault's credentials come from? |
| `vault-kx` | Which key exchange does each vault connection negotiate? |
| `remote-index` | Is the declared remote vector index usable from here? |
| `policy` | Do this repository's own rules compile, and which are its own? |
| `governance` | Is this repository's governance mode carrying its own weight? |
| `kuten` | Which kuten does this repository hold, and at what revision? |
| `kuten-read` | Can anything in the loop read the kuten this repository holds? |
| `hook-stop` | Did the last stop hook that started also finish? |
| `build` | Which yidam is this, and what can it do? |

A `skip` is not a pass. Every check after `repository` skips when there is no repository to
check, so a screen of skips means the first line is the problem.

---

## `not bootstrapped yet`

```
Error: not bootstrapped yet: /home/you/my-corpus was derived from yidam and has no
  .yidam/ directory
  `yidam clone` copied the template and pinned the commit it came from in .yidam.toml.
  The ontology dialogue that writes .yidam/ has not run, so there is no corpus for this
  command to read yet. Open this repository with an agent and start at BOOTSTRAP.md.
```

Nothing is wrong. `clone` hands you a pinned template; `.yidam/` is written at genesis, which
is step 8 of the [bootstrap dialogue](bootstrap-flow.md). The step you have not done yet is
[Quickstart §4](quickstart.md).

`yidam doctor` reports this as a `warn` rather than a `fail`, and exits 0. A clone is not a red
build before anyone has had the chance to bootstrap it. `--strict` still refuses it, which is
the reading a CI job wants.

## `not a yidam repository`

```
Error: not a yidam repository: /tmp/streamflow is not inside a git repository
  yidam locates a repository with `git rev-parse --show-toplevel` and found none here. To
  start a corpus here, run: git init, then yidam init.
```

Inside a git repository that yidam never bootstrapped, the second line reads differently:

```
Error: not a yidam repository: /tmp/notes has no .yidam/ directory
  This is a git repository, but not one yidam bootstrapped. Write the smallest corpus here with `yidam init`, then edit what it wrote. (`yidam clone` and `yidam overlay` copy the template out of a yidam checkout, so they only run from one — which is why they are not the first suggestion.)
```

`yidam doctor` gives the same remedy on its `repository` row: `yidam init`.

In a checkout of the template itself, the line says `is the yidam template`.
The remedy there is `yidam clone <target>`.
The gates here are the cargo tests under `yidam/cli`.
`yidam init` refuses the template.

**Every command that writes refuses this way, and every check does.** A report does not: it
prints that it found nothing, which is a true answer. So `export`, `bundle`, `schema`,
`graph-check`, `lint` and `doctor` stop here, and `graph` or `log` tell you the corpus is
empty.

yidam finds the corpus by walking up to the git root. Two ways to hit this:

**Nothing is a git repository.** Reading an [example](../examples/README.md) in place has this
shape. Running the binary inside the template's own directory finds *yidam*, which is not a
corpus. The binary carries every example, so write one into a repository of its own:

```sh
git init -q streamflow && cd streamflow
yidam init --example streamflow
yidam graph-check
```

**The git root is not the corpus.** A corpus nested inside a larger repository resolves to the
outer root. Pass `--root <corpus>`, which walks up to the nearest `.yidam/` instead. Run inside the
corpus, the refusal says so and names it:

```
Error: not a yidam repository: /repo has no .yidam/ directory
  With no `--root`, that is where yidam looks for the corpus.
  The working directory is inside the corpus at /repo/sub. Pass `--root .` to read it.
```

A command that writes a commit, such as `rename`, `migrate` or `phase`, takes no `--root`. It works
on the corpus at the git toplevel, and says that. `cluster` reads `YIDAM_ROOT` instead.

That reaches the corpus. One thing still will not work: **`export --format rdf` refuses a
corpus that is not its own git repository.** Its subjects are named with the corpus's first
commit. Git answers a nested directory with the *enclosing* repository. That repository's
genesis names a different corpus, and is shared by every corpus inside it. Copy the corpus out and give it a
repository, as above. Every other format works without an identity.

## `unrecognized subcommand`

The command is real; your build does not carry it. Check what you have:

```console
$ yidam --version
yidam <version> (<commit>) [reports tonpa]
```

That example build has no `index`, so `yidam index build` is not there. The feature table is in
[Installation](installation.md#check-which-build-you-have); released binaries carry the default set.

This failure mode is why `tonpa` is a default feature despite costing an HTTP stack: it was the
one whose absence broke an *instruction* rather than removing a capability, and inside a script
with output redirected `unrecognized subcommand` is indistinguishable from success.

## The gate fails and the finding is not mine

`yidam lint` asks *did this change make the corpus less clean?*, not *is the corpus clean?* If
you have inherited debt, adopt the ratchet rather than fixing everything first:

```sh
yidam lint --init-baseline   # write .yidam/lint-baseline.yml if absent; safe to re-run
```

Existing findings become the baseline; new ones fail. After a genuine cleanup pass, re-bless —
**a baselined finding that is later repaired also fails the build**, because the entry no longer
describes reality and a stale ratchet has stopped ratcheting:

```sh
yidam lint --bless
```

`yidam lint --explain` prints each check's rationale beside its findings, which is usually
faster than guessing what a check is for.

## A REGEN block is stale and CI is red

In a derived repository a stale `<!-- REGEN: … -->` block is a failing build. Refresh them all:

```sh
mise run regen        # or: yidam regen
yidam regen --check   # what CI runs — reports staleness, writes nothing
```

**Careful:** `regen`, `status`, `open-questions` and the other index commands *rewrite files*.
`yidam --help-all` marks each command that does with a `*`. Against a checkout you only
mean to read, `yidam doctor` is the one that is guaranteed not to touch anything.

**`this is a shallow clone, and a REGEN block cannot be generated from one`.** The block reports
the corpus genesis, which is the repository's first commit. A truncated history does not have it,
and git names the boundary commit a root instead. So the block would hold a date the clone
invented. Fetch the history and re-run:

```sh
git fetch --unshallow                        # locally
# in CI: actions/checkout with fetch-depth: 0
```

## A merge conflicts inside a REGEN block

Two branches each added a node and ran `yidam regen`. The merge conflicts in
`.yidam/corpus/README.md`, in lines neither author wrote. Neither side is right, because the merged
corpus holds both nodes. Regenerate the block:

```sh
yidam regen --resolve   # rewrites conflicts inside REGEN blocks, leaves every other one
git add .yidam/corpus/README.md
```

It lists what it resolved and what it left for you. It stages nothing.

**`REGEN blocks are generated from these files, and they are not resolved yet`.** A node or another
input is in conflict too, so any block written now could be wrong. Resolve the files it names,
`git add` them, and run it again. [`regen`](cli-reference.md#readme-blocks) has the full rule.

## A merge conflicts in the lint baseline

**`.yidam/lint-baseline.yml holds merge conflict markers`.** Two branches each blessed a finding, and
their entries sort side by side. Merge the two sides, once every other conflict is resolved and added:

```sh
yidam lint --resolve   # keeps both sides' entries, each with its own since and note
git add .yidam/lint-baseline.yml
```

**Do not take one side and run `yidam lint --bless`.** That restarts the other side's `since`, drops
its notes, and accepts anything the merge itself broke. If you already took a side,
`git checkout -m -- .yidam/lint-baseline.yml` puts the conflict back.

**`The sides disagree on`.** Each side wrote a different `expire_after`, `expire_record` or argument.
The entries are merged already. Keep one version, delete the markers, and run `yidam lint`.
[`lint`](cli-reference.md#checks-and-gates) has the full rule.

## A REGEN block names a command no generator writes

**`1 REGEN block(s) name a command no generator writes`.** No generator writes that block, so
it holds whatever was last typed into it and `yidam regen` leaves it alone. A misspelling is
the usual cause — `statsu` for `status`.

The other cause is a generator whose command takes an argument, given none. `count` is the one:
`<!-- REGEN: yidam count -->` names no query, so no run can fill it. The block wanted is
`<!-- REGEN: yidam count <query> -->`, and the list below shows each generator in the form it is
written.

The check names the file, the command and the generators there are:

```sh
yidam regen --check
```

Correct the command, or delete the block. `yidam regen` cannot clear this one — there is
nothing to run.

Only commands beginning `yidam` are judged. A block your own tooling refreshes is left alone,
as is one a document shows inside a code fence.

## `workflows` names a command this binary does not have

```
  warn  workflows                      yidam 0.36.0 does not have what is called here: `.github/workflows/index.yml:149` calls `yidam index-build` — now `yidam index build`
```

A workflow is yours from genesis, and a re-vendor rewrites only the `YIDAM:CI` region of
`ci.yml`. A command renamed or removed since then is still spelled where it was. Change the
line to the spelling shown.

The check compares each call with the binary you ran it with. Your workflow installs its own
`yidam`, which may be another version, so read the finding against that one. It reads the `run:`
steps of `.github/workflows/` and reports commands and flags, never values. A call it cannot
read, such as a subcommand held in a variable, is named as not judged. A script the workflow
calls, and CI elsewhere, are not read.

## The editor shows nothing, or disagrees with CI

**Nothing at all.** The extension activates only on a workspace containing `.yidam.toml` or
`.yidam/`. Opening the yidam template repository itself activates nothing — it has neither, by
design.

**Nothing rendered, but it activated.** It resolves a binary and never downloads or builds one.
Run `yidam: Show binary and contract status` to see which one answered. If the binary speaks a
report contract the extension does not understand, verdict features are disabled and the status
bar says so.

**Verdicts disagree with CI.** Almost always the wrong binary. The extension prefers the
repository's own build (`.yidam/bin`) over `PATH` precisely because a machine-wide binary is one
per machine while the pin is one per repository. `yidam doctor` answers this directly — the
`binary` and `path` checks exist for it.

**Findings look too mild.** Baseline membership outranks severity: inherited debt renders as a
Hint however severe the finding is. `yidam.lint.showBaselined` controls whether they appear at
all.

**A finding that fails CI renders as a Warning.** If it is not baselined, the extension
predates #655. Older builds read the check's declared severity rather than the finding's own.
`missing-property` raises a `required: true` omission past its check. Update the extension.

## `version GLIBC_2.39 not found` on Linux

The default release binary needs glibc 2.39 or newer, for its ONNX Runtime. Debian 12, Ubuntu
22.04 and RHEL 9 are older. Re-run the install script: from glibc 2.35 it fetches the keyword
build, which leaves `vector-read` out. Retrieval is then keyword-only, and `index build` is
absent. In a derived repository, `mise run yidam-build` makes the same choice. Homebrew, mise's
`github:` backend and binstall fetch only the default build. Below glibc 2.35, build from
source without `vector-read`. [Installation](installation.md#check-which-build-you-have) has the
command.

## `serve --mcp` returns `degraded`

`retrieve` is doing keyword search alone, with no vector ranking to fuse. It says so on every
call rather than returning keyword results as though they were embeddings. Every other MCP tool is
unaffected. `degraded_reason` names the cause. Usually there is no index yet (`no_index`).
Otherwise the binary lacks `vector-read` (`no_vector_support`). That is a binary from before it
joined the default set, or one built `--no-default-features`. An Intel Mac with no ONNX
Runtime is different: `retrieve` over an index is refused, not degraded. The error says to
`brew install onnxruntime`.

To get semantic retrieval you need a current binary and a built index:

```sh
yidam embed
yidam index build
```

[Connecting an agent](mcp-server.md) covers what `degraded` and `origin` mean on the wire.

## The index is stale

`yidam index status` reports freshness against the corpus; `doctor`'s `index` check summarises
it. Rebuild after corpus changes:

```sh
yidam embed && yidam index build
```

If a *provider* is the question rather than the index — whether some other embedding runtime
reproduces this index — `yidam index verify --provider <cmd>` checks it against the index's
reproducibility contract.

## Catalog sources have aged out

`catalog-expired` names each one. TTLs are opt-in in both forms, and absent means nothing
expires: set `[catalog] ttl_days` in `.yidam/config.toml` for a corpus whose sources age alike,
or `ttl_days:` on the individual entry, which is the primary form because a gauge record and a
statute do not age at the same rate. See [Configuration](configuration.md#catalog-ttl_days).

## A corpus a dependency declares is not there

```
fail  corpora      not installed: hydrology
                   → mise run tonpa-install
```

`mise install` fetches the corpora `.yidam/tonpa.toml` declares, through a `postinstall` hook.
**A green `mise install` is not proof they arrived**: mise logs a failing postinstall hook as a
warning and exits 0 anyway, so a corpus that could not be fetched leaves one line in a log that
scrolls past. This check is what still says so afterwards.

Run `mise run tonpa-install` on its own — invoked directly it returns a real exit code — and
read what it says about the dependency it could not get. A URL that has rotted is the common
cause; the remedy is a `tonpa.toml` edit, not a re-run.

Four other readings of the same check:

| Line | What it means |
|---|---|
| `does not match tonpa.lock: <name>` | The bundle on disk is not the one this repository pinned. Re-run the install: it re-fetches at the locked hash. |
| `declared but never pinned: <name>` | A `warn`. Normal between `tonpa add` and the first install — the dependency has no lock entry, so nothing can verify it. |
| `<name>: the unpacked bundle's manifest.yml cannot be read (…)` | The install works and the pin has no commit. Run `yidam tonpa update <name>`, which fetches the bundle again and unpacks it over the copy. If the line stays, the bundle was built broken: its producer has to build it again. A `yidam` before `cli/v0.37.0` wrote such a bundle where the genesis subject held a `"` or a `\`. |
| `N path` | Path dependencies, read from a sibling checkout. Nothing to fetch, and never graded. |

It answers offline. It compares what is unpacked under `.yidam/tonpa/` against `tonpa.lock`,
which is the whole correctness story for a fetched corpus — so it works on a plane, and on a
binary built without the `tonpa` feature, which can read a corpus but not fetch one.

---

## `contract` warns

Your ontology never answered one of two questions. Does an instance have to carry a property?
Is a class's `edges:` list closed? Until one class answers, the checks that read the answer
cannot gate.

Write `required:` on each property, `true` or `false`. Write `edge_policy:` on each class with
edges, `exhaustive` or `characteristic`. `false` and `characteristic` gate nothing, but they
answer the question. See *The class contract* in `.yidam/.vendor/prelude/GRAPH.md`. A repository
`yidam init` wrote has no vendored prelude, so there the remedy links the
[published copy](https://github.com/goedelsoup/yidam/blob/main/yidam/prelude/GRAPH.md#the-class-contract).

## The pin is old, or the prelude is stale

`doctor`'s `prelude` check reports the age of the pinned commit — the *commit's* date, not the
date you last ran the vendor step. To adopt a newer template:

```sh
mise run yidam-vendor-update           # re-vendor and re-pin to the newest cli/v* release
YIDAM_REF=<tag> mise run yidam-vendor-update      # target a tag or branch
```

A pin older than `cli/v0.19.0` holds an older task, which takes unreleased `main` when you name no
ref. There, set `YIDAM_REF` to the newest `cli/v*` tag. A `.yidam.toml` with no `release` may be that
old, so treat it the same.

`release` in `.yidam.toml` is the release you are on, and `mise run yidam-vendor-status` compares
it with the origin's newest. A `YIDAM_REF` older than your pin moves the repository back. The task
takes it and prints a `note:` line, naming the old pin and the new one. A task vendored before
`cli/v0.37.0` prints nothing.

`yidam-vendor-status` compares your pin with the commit that `YIDAM_REF` names. A tag stands for
its commit. A tag wins over a branch of the same name, except the default branch. A name the
origin does not have fails the task. The task runs
[`yidam vendor status`](cli-reference.md#vendor-status) where your pinned binary has it.

It says the ref is newer only when the ref contains your pin. When neither contains the other, it
says the ref `has diverged from the pin`. When the origin does not hold your pin, it says it cannot
compare the two. Each message gives the command that adopts the ref.

[`YIDAM_REF`](configuration.md#install-and-tooling) is in the environment reference.

This re-vendors `.yidam/.vendor/prelude/` and rewrites `.yidam.toml`. It does not touch domain
content. Upgrading the *binary* is a separate act on a separate release train — see
[Versioning and releases](versioning.md).

## The update refuses because the pin is ahead

A pin taken with `YIDAM_REF=HEAD` usually sits ahead of the newest release. A plain
`mise run yidam-vendor-update` would then move it backwards, to an older prelude and binary. So
it refuses and changes nothing:

```console
ERROR: this repository is pinned at <commit>, which <release> (<commit>) does not contain.
       Re-vendoring to the newest release would move it backwards. Either:
         YIDAM_REF=HEAD mise run yidam-vendor-update    # stay on unreleased main (compiles)
         YIDAM_REF=<release> mise run yidam-vendor-update    # take the release, deliberately
```

Pick one. The first keeps you on unreleased `main`, and builds the binary from source. The second
moves back to the release because you named it, and a `note:` line says so. `yidam-vendor-status` says the same thing more
quietly: `pinned ahead of <release> — nothing to adopt until a newer release`.

## `commit` fails

The running binary was built at a different commit than `.yidam.toml`'s `commit` pins:

```console
  fail  commit       this binary was built at 1a2b3c4, but .yidam.toml pins 5d6e7f8
                     → mise run yidam-build
```

This is the ordinary aftermath of a re-vendor. `yidam-vendor-update` rewrites the pin and leaves
`.yidam/bin/yidam` where it was. The prelude is then one commit ahead of the code reading it.
Run `mise run yidam-build` to rebuild the pin at the new commit.

The binary's stamp is a short hash, and the pin is a full one. They match when one is a prefix
of the other. Two cases warn rather than fail:

- **No `.yidam/bin/yidam`.** Whatever answered is a `yidam` from somewhere else. This repository
  never claimed to control it, so a mismatch is a warning.
- **The binary records no build commit.** It cannot be matched to the pin either way.
  `yidam --version` shows `unknown` where the commit should be.

A pin with no resolvable commit is `provenance`'s finding. `commit` skips it rather than report
it twice.

## `release` warns

The pin in `.yidam.toml` names a later release than the binary you ran:

```console
  warn  release                        this corpus is pinned to cli/v<later>, newer than this binary (yidam <version>)
                                       → mise run yidam-build, or install cli/v<later>
```

The later release may have written a key or a word this binary does not know. A command that meets one
stops, and its error opens with the same comparison. Install the release named, or run
`mise run yidam-build` to get the pinned binary.

The row reads the pin and nothing else. It is a `skip` where the pin names no release. It is also a
`skip` where the pin is commits past this binary's own release, as `cli/v<version>+5` is. No later
release holds those commits yet. `commit` compares the builds.

## `config` names a key nothing reads

Every table in `.yidam/config.toml` and `.yidam/tonpa.toml` refuses a key it does not know.
A misspelled key once read as absent, so the feature it meant to set stayed off.
Now every command that reads the file fails, and `config` names the line and the expected keys:

```console
  fail  config                         .yidam/config.toml line 5, column 1: unknown field `questons_after`, expected one of `questions_after`, `phases_after`, `index_after`, `superseded_after`, `asks_after`, `template_after`, `ontology_after`, `coverage`, `dates`, `declined`
```

Fix the spelling, or remove a key this release no longer reads. Where the pin names a later
release than this binary, the line says so first. That release may have added the key, so install it.
If the file is still refused, check the spelling of the key and its value.

`env` lists the settings the environment can move, and where each came from.
That covers the root, the vault and model caches, the fetch limits, and each vault's credentials.
Credentials are named by variable, never by value.
A variable whose value does not read fails, naming the variable.

## `vault-kx` names the key exchange each vault negotiated

`doctor` stays offline, so `vault-kx` is `skip` until you pass `--remote`.
With it, `doctor` opens a TLS handshake to each `s3://` vault's endpoint.
It uses the client configuration every outbound connection uses (RFC-0081).
It sends nothing after the handshake, and reports the group it settled on:

```console
$ yidam doctor --remote --only vault-kx
  ok    vault-kx     `default` b.s3.us-east-1.amazonaws.com: X25519MLKEM768 (hybrid); `old` minio.local:9000: X25519 (classical fallback; this store offers no hybrid group)
```

It is a fact and not a verdict. It is always `ok`, and never changes the exit code, `--strict` included.
`X25519MLKEM768` is the hybrid.
`X25519`, `secp256r1` and `secp384r1` are classical.
A classical row means the store's operator runs a server without the hybrid group.
Nothing in this repository can change that.
A store on TLS 1.2 always reads classical, since the hybrid is TLS 1.3's.
A plain `http://` endpoint has no key exchange, and the row says so.
A store that does not answer, or whose certificate does not verify, gets a row saying why.
Whether the store is up is `yidam vault status --remote`'s question.

## `vault` names where credentials came from

`doctor` stays offline, so `vault` never asks a store anything. For each `s3://` vault it says
which variables its credentials resolved from. Variables are named, never values:

```console
  ok    vault        2 vaults configured (`default` AWS_ACCESS_KEY_ID, `sources` web identity via YIDAM_VAULT_SOURCES_ROLE_ARN); 3 artifact(s) cached
```

A `file://` vault needs no credentials and is not listed. Read the list against what you meant.
A vault you meant to isolate should name its own `YIDAM_VAULT_<NAME>_` variable.

It warns when:

- **A vault has half a pair.** One key without the other, or a role without its token file.
- **A vault has both its own role and its own keys.** The two name different principals, so it
  is refused. Unset one.
- **A role's token file is missing.** On EKS, check the service account's role annotation.
- **Two vaults resolve to the same credentials.** That is legal, but it is also what an unfinished
  isolation setup looks like.

The same rules hold for the remote index under `YIDAM_INDEX_`, which `remote-index` checks.
[Configuration](configuration.md#environment-variables) lists every variable.

## Still stuck

- `yidam <command> --help` is generated from the same source as the behaviour, so it cannot
  disagree with the binary you have.
- [Open an issue](https://github.com/goedelsoup/yidam/issues) with the output of
  `yidam doctor` and `yidam --version` — between them they answer most of the first round of
  questions.
