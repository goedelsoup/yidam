# Versioning and releases

yidam has **four versioning layers**. They share a monorepo, and three of them release on separate
trains with separate semantics. The template is the exception: what a derived repository
*inherits* ships in the CLI's release and takes its version.

| Layer | What it covers | Tag |
|---|---|---|
| 1 — Template | Everything a derived repo inherits at bootstrap: directory layout, prelude documents, REGEN marker format, scaffolding, `BOOTSTRAP.md` | none; it ships in `cli/v{x.y.z}` |
| 2 — SDKs | The prelude model implemented in Rust, TypeScript, Python | `sdk/rust/v{x.y.z}` |
| 3 — Bootstrap protocol | The bootstrap sequence and the harness that scores it | `bootstrap/v{x.y.z}` |
| 4 — Tooling | The `yidam` CLI and the editor client | `cli/v{x.y.z}`, `editor/v{x.y.z}` |

**One namespace, several tag series.** Because all of them release from one repository, they
routinely tag the same commit — and a question phrased as "what is the latest release?" answers for whichever
layer happened to tag last. That has broken real things: at one commit carrying `cli/v0.4.0`,
`sdk/rust/v0.3.0` and `editor/v0.1.0` at once, a bare `git describe` answered `editor/v0.1.0`,
so every repository cloned there recorded a VS Code extension's version as the version of its
template. Any code asking "which tag?" must name the layer it means.

**There is a second versioning document, and the split is deliberate.** This page is what a
reader consults: what the four layers are, how a derived repository pins and adopts one, and
how a release is cut. [`VERSIONING.md`](https://github.com/rigpai/yidam/blob/main/VERSIONING.md)
at the repository root is the maintainer's reference — the semver table for every layer, the
release history behind each protocol bump, and the decision records for what is *not* a layer.
It stays at the root rather than moving here for two reasons that are not style: it is part of
the template root `clone` withholds and bootstrap deletes, because a derived repository does not
release yidam's layers; and `versioning_layers.rs` and `release_script.rs` parse it at that path
to check that what it promises is what the manifests, constants and workflows actually do. Every
path and every tag prefix either document names is held against the tree, in both directions —
these two may go out of step on prose, never on a fact.

---

## Layer 1 — Template

The template has no version of its own. It ships in the `cli/v*` release, and a change to it takes
the bump named in [the CLI's table](#what-each-bump-of-the-cli-means).

It had its own tags until `v0.26.0`, a bare `v*` series of 28. Each is on a commit that also
carries a `cli/v*` tag. They stay, so a `YIDAM_REF` that names one still works. No more are cut.

### How a derived repo pins it

Every derived repository carries a `.yidam.toml` at its root, written by `clone` or `overlay`:

```toml
[yidam]
origin    = "git@github.com:rigpai/yidam.git"
commit    = "88edd17f4c2a1b09e3d5f7a8c6b4e2d1a9f0c3b5"
committed = "2026-08-27"
release   = "cli/v0.16.0"
cli       = "0.16.0 (ce5e738)"
```

`commit` is the field that makes the pin resolvable — it is what the re-vendor procedure and CI
check out. `release` is the nearest `cli/vX.Y.Z` release at or behind that commit. It reads
`<tag>+<n>` when `n` commits follow the tag, and `"unreleased"` when no ancestor has one. It is
the version the pin installs, and what `yidam due`'s `template` clock counts newer releases
against. `committed` is
that commit's author date, which is how `yidam doctor` reports the prelude's age. `cli` is the
`yidam` binary in use when the file was written: its version and build commit. That is often not
the release the pin installs.

A pin written before `cli/v0.37.0` also has a `template` field, which named the nearest `v*` tag.
Nothing reads it. A re-vendor runs the task the repository already holds, so the first one after
the upgrade still writes the field and the next does not. Read `release` instead.

There is one optional table beside it, and it is the repository's rather than yidam's:

```toml
[build]
features = ["export-sqlite"]
```

**Features this repository's binary must have beyond the released default set.** One
declaration, read by all three paths that can produce a binary: `yidam-build-source` passes it
to `cargo install --features`, `yidam-build` checks the release it just downloaded and compiles
instead if it is short, and `yidam-vendor-update` withholds the `[tools]` entry so `mise
install` cannot make the swap either.

It exists because the download channel used to make that swap silently. A repository
compiling with `--features export-graph` whose pin reached a `cli/v*` tag would have had that
binary replaced by the released one, and `export --format rdf` would start answering `needs
--features export-graph` — which is a *decline*, not a failure, so a test written to skip when
the capability is absent goes on passing while asserting nothing. It was caught by a derived
repository reading the change before adopting it, not by anything here (#532).

`yidam-vendor-update` moves the `[yidam]` fields in place and leaves the rest of the file as it is.

[Configuration](configuration.md#yidamtoml) has the field-by-field detail.

### Which commit a new repository starts on

`yidam clone` and `yidam overlay` pin the newest `cli/v*` release the template checkout holds.
A release has a binary, so `yidam-build` downloads it. `--ref` names another tag, branch or commit.
With `--ref HEAD` they take the commit the checkout is on, and `yidam-build` compiles an unreleased one.

### How a derived repo adopts a newer one

```sh
mise run yidam-vendor-update                     # re-vendor at the newest cli/v* release
YIDAM_REF=HEAD mise run yidam-vendor-update      # unreleased main (yidam-build compiles it)
YIDAM_REF=<tag> mise run yidam-vendor-update      # a tag or branch; an older one moves you back, with a note
mise run yidam-vendor-status                     # is there a newer release?
```

A pin older than `cli/v0.19.0` takes unreleased `main` from the first command, so name the release
there.

[`YIDAM_REF`](configuration.md#install-and-tooling) is in the environment reference.

This re-vendors `.yidam/.vendor/prelude/` and moves the pin in `.yidam.toml`. Domain content is
untouched.

An `origin` at the template's former address moves too, once the new address has a release. A fork's
stays as it is.

**The upgrade floor for 1.x is `cli/v0.15.0`.** Any 1.x binary upgrades a repository that release
bootstrapped, or a later one did. The floor may rise at a major release, and not in between.

**An older binary says when a corpus is too new for it.** It compares its version with the pin's
`release` when it meets a key, a table or a word it does not know in one of these files:

- The corpus's config, or its dependency manifest.
- A role file, or one of the role's fixtures.
- A binding or a collation under `.yidam/intersections/`.
- The capability manifest, or a gather under `.yidam/gathers/`.
- A seat's declaration under `.yidam/sangha/dispatch/`, against the pin on the seat's own branch.
- The authorship manifest, or a feed under `.yidam/warehouse/feeds/`.
- A projection's `corpus.toml`, the `interval:` of a class file, or the `refusals:` of
  `universal.yml`. The rest of those two YAML files ignores a key it does not know.
- A file under `.yidam/corpus/` or `.yidam/decisions/` whose name or place this binary does not read.
  [`file-not-read`](cli-reference.md#files-lint-refuses-because-yidam-does-not-read-them) reports it.
- A source pack's `pack.toml`, whether you wrote it or a re-vendor did.
- `routes.yml`, or the `policy:` of a kuten profile, in the vendored prelude.
- The file `yidam serve --oauth` names, against the pin of the corpus it serves.

```text
Error: this corpus is pinned to cli/v<later>, newer than this binary (yidam <version>), which may be why it is refused: install cli/v<later>
```

`yidam doctor` reports the same comparison as [`release`](troubleshooting.md#release-warns), before
a command fails. The line says "may" because a mistyped key is refused the same way.

These cases get the plain error, with no such line:

- A corpus with no `.yidam.toml`, or one whose pin names no release.
- A repository authored with a newer binary than the one it pins.
- A pin that is commits past the binary's own release, such as `cli/v<version>+5`. No later release
  holds those commits yet.
- A value of the wrong type, or a word refused by a rule of its own, such as `act` under `[serve]`.
- A record the CLI writes, such as a landed derivation or a draft.

A role read from an installed dependency gets a line of its own. The installed copy carries no pin,
and yours says nothing about it, so the line names no release to install:

```text
Error: the installed copy of `<name>` does not record the yidam release it was written for, so this binary (yidam <version>) cannot tell whether a later one added what it refuses
```

**Workflows are the repository's, and a re-vendor reaches only one region of one of them.**
Genesis installs them from [`sadhana/github/workflows/`](https://github.com/rigpai/yidam/tree/main/sadhana/github/workflows):

| Workflow | On re-vendor |
|---|---|
| `ci.yml` | The part between `YIDAM:CI` markers is rewritten from the scaffold. Everything outside them is yours and is never read |
| `release.yml` | Not touched. It publishes your corpus as a `.yiz` bundle, and it belongs to the derived repository |
| `index.yml` | Not touched. It still compiles yidam from the pinned source, since no release carries `--features index` |

`watch.yml` is not touched either. So a fix to any workflow outside the `ci.yml` region reaches
you only by hand. When the release notes name
one, copy the template's new file over yours and review the diff. A repository whose `ci.yml`
has no markers yet gets none from a re-vendor, and `yidam doctor` says how to add them. It also reports a command
in `.github/workflows/` that the running binary does not have, with its file and line.

**Prelude errata propagate by re-vendor, not by freezing.** A derived repository is never frozen
at its birth prelude: a typo or vocabulary fix made upstream is a CLI patch, and it reaches the
repository with the next release it adopts.

## Layer 2 — SDKs

Three packages under `yidam/sdks/`, held together by one joint parity
contract.

| Package | Manifest | Registry |
|---|---|---|
| `yidam-core` (Rust) | `yidam/sdks/rust/Cargo.toml` | crates.io |
| `@yidam/core` | `yidam/sdks/typescript/package.json` | not published |
| `yidam-core` (Python) | `yidam/sdks/python/pyproject.toml` | not published |

Only the Rust package is released, tagged `sdk/rust/v{x.y.z}`. The other two are versioned in
their manifests and move with the parity surface; they carry no release tag, because a tag whose
only meaning is "CI publishes this" would name nothing.

**Two modules of the Rust crate are outside its version promise.** `yidam_core::yaml` and
`yidam_core::frontmatter` are the CLI's own library, published because the CLI's publish needs
them. Since `yidam-core` 0.27.0 both are hidden from the crate's documentation and the semver
check skips them, so any release may change or remove what they hold. Every other module is
checked as before. Pin an exact version if you read YAML through this crate.

**npm and PyPI were considered and reversed, not deferred.** This table names registries the
project *delivers to*, never ones it intends to — a registry named in a versioning document is
read as a promise, and `cargo binstall yidam` once stood in the README for a whole release cycle
while `yidam` did not exist on crates.io.

## Layer 3 — Bootstrap protocol

Tagged `bootstrap/v{x.y.z}`. It covers the bootstrap sequence itself and the harness that scores
a run against the [rubric](quality-rubric.md) — a change here changes what a *good* bootstrap
means, which is why it is not folded into the CLI's release as the template is.

## Layer 4 — Tooling

The three things a *person* runs rather than a derived repo inherits.

| Artifact | Manifest | Tag | Delivered to |
|---|---|---|---|
| `yidam` CLI | `yidam/cli/Cargo.toml` | `cli/v{x.y.z}` | crates.io, GitHub releases, `rigpai/homebrew-tap` |
| `goedelsoup.yidam-vscode` | `yidam/editors/vscode/package.json` | `editor/v{x.y.z}` | Open VSX, GitHub releases |
| `@goedelsoup/yidam-edit` | `yidam/editors/web/package.json` | `edit/v{x.y.z}` | npm |

**The VS Code Marketplace is not in that table, and its absence is the point.** The publisher
needs an Azure DevOps organisation that has not been created, so the Marketplace step notices the
missing credential and skips rather than failing a release for a channel nothing claims. Open VSX
does not serve VS Code proper — it serves VSCodium, Cursor, Windsurf, Gitpod and code-server —
so a VS Code user installs the `.vsix` from the GitHub release, which is why that asset is
attached before either registry is tried. Restoring the Marketplace means restoring three things
together, and a test refuses any subset: the table row, the publish path, and the channel check.

**The CLI's five channels are one release artifact reached five ways**, and only the first is built. The
release workflow cross-compiles the default build for four targets and publishes them as
release assets; `install.sh`, the Homebrew formula, mise's `github:` backend and `cargo binstall`
all download *those* assets. The two Linux targets also get a `-keyword` asset without
`vector-read`, for glibc 2.35 to 2.38. Only `install.sh` and `mise run yidam-build` pick it. The tap's formula is rendered from their checksums by the same
workflow, never maintained by hand — a hand-edited formula is a second place the version lives,
it goes stale on the first release nobody remembers to follow, and the staleness is invisible
from here. It shows up as a stranger installing an old binary.

mise is where one release list holding four layers becomes a caller's problem. Its declaration
must carry `version_prefix = "cli/v"`, or `latest` resolves whichever layer was tagged most
recently — and an `editor/v*` release ships only a `.vsix`, so the install does not degrade, it
fails. See [installation](installation.md#mise).

**`@goedelsoup/yidam-edit` publishes no GitHub release at all**, because npm is its only channel
and the package *is* the release artifact. That makes it the one layer whose version cannot be read off
the release list — the channel check resolves it from the `edit/v*` tag instead. `edit/v*` and
`editor/v*` are four characters apart and disjoint as patterns, so neither tag starts the
other's workflow; a test holds that, because a workflow firing on the wrong tag publishes
nothing and looks exactly like one that has not finished.

### What each bump of the CLI means

| Bump | In the CLI | In the template it carries |
|---|---|---|
| Patch | A bug fix | A typo or documentation fix in the prelude |
| Minor | A new command, flag or report field | A new prelude document, skill or optional REGEN section |
| Major | A command or flag removed, or a verdict's meaning changed | A directory layout change, a REGEN marker format change, or a constitutional revision |

### The contract between the CLI and the editor clients is `format_version`

Not any one of their versions. Every `yidam <command> --format json` carries `format_version`
alongside the CLI's own version and build commit, and a consumer versioned independently of the
binary a repository pins reads that first. It is what makes separate tags safe: a CLI patch
should not imply an editor release, and an editor patch should not imply a CLI one.

It has three consumers now — the CLI declares it, and both editor clients name the major they
will parse. A client that meets a major it does not know says so and disables verdict features
rather than guessing at an envelope it cannot read.

### A stable name leaves at a major release

A command, a flag, a config key or an environment variable is `stable` or `experimental`. The CLI's
semver binds the `stable` ones only. [The CLI reference](cli-reference.md#stability) lists every
name that is experimental or has a notice. A name it does not list is `stable`. A config key is a
key of any file on that page's list. The page also lists the kinds of file whose keys have no tier.

| Tier | May change in a minor | May leave |
|---|---|---|
| `stable` | By addition only | At a major, after one release that shipped it as deprecated |
| `experimental` | In any way, with an upgrade note | In any minor, with an upgrade note |

A deprecation notice names the release the name leaves in. The name stays until that release,
whichever tier it has. A later release may withdraw the notice or name a later release in it, and
may not name an earlier one. A new notice may not name a release earlier than any earlier notice for
that name did, withdrawn ones included. The same holds for the notice that a name becomes
experimental.

A name also may not leave before a release that any earlier notice gave. Withdrawing the notice does
not change that. A name said to be stable until `cli/v3.0.0` does not leave in `cli/v2.0.0`.

A stable name becomes experimental only at a major. A release before that ships it with a notice of
its own, which names the major. The upgrade note of that major lists it.

No name leaves in a patch release, and `0.x.z` is a patch where `z` is not 0.

A release candidate is not a release. A notice that only `cli/v2.0.0-rc.1` carried does not count as
one for `cli/v2.0.0`.

A report field has the tier of the command that emits it. So a report from an experimental command
is experimental as a whole. A stable command that prints the same path still promises its own.

These rules bind the releases after `cli/v1.0.0`. That release may itself drop a stable name that was
never deprecated, and so may each minor before it. Every removal, before that release or after it, is
named in an [upgrade note](upgrading.md) and recorded in
[the removals ledger](https://github.com/rigpai/yidam/blob/main/yidam/cli/surface/removals.toml).

### The MCP contract has a version of its own

What `yidam serve --mcp` answers is versioned apart from the CLI that carries it. The version is
the `contract` field of `yidam/sdks/parity/mcp/tools.json`, and the handshake states it. It has no
tag: a CLI release is what delivers it.

| Bump | What changed |
|---|---|
| Patch | Prose only. No name, argument, key, code or route moved |
| Minor | An addition: a tool, an optional argument, a result key, a refusal code, a route |
| Major | A call that worked now fails, or a result a client would mis-read |

Below 1.0.0 a breaking change takes a minor. So a 0.x client should read the contract again when
the minor moves. The contract becomes 1.0.0 in the release that makes the CLI 1.0.0. After that, a
contract major needs a CLI major. A CLI major needs no contract major.

### Every file yidam writes has a rule for a later one

A repository can meet two releases of the CLI: one person upgrades, and another has not yet. So
yidam states what each file it writes does under an older CLI. The rule for a committed file is that
an older yidam never drops what a later one wrote. It stops, and names the release to install.

A version moves when an older reader would misread the file. A new field alone does not move it. A
file whose version is "none" is known by its keys instead. `tonpa.lock` and the lint baseline are in
version 1, and do not state it until there is a version 2. A row that says "Open" does not follow the
rule yet, and links its issue.

<!-- GENERATED: file formats -->

**Committed**

| File | Version | Read by | One that a later yidam wrote |
|---|---|---|---|
| `.yidam/runs/**/*.yml` | 3 | `run`, `gather`, `dispatch`, `phase`, `cluster` and `lint` | A command that would write over the receipt stops. `lint` says it was not compared. |
| `.yidam/phases/*.yml` | 1 | `phase` | `phase` stops, and leaves the record as it is. A key this yidam does not know stops a `phase run` that would change the file. |
| `.yidam/runs/intersect/**/*.json` | 1 | `derive check` | `derive check` does not read the version. `intersect --land` stops, and leaves the record as it is. |
| `.yidam/index.lock` | 1 | `vault` | It is refused. A key this yidam does not know stops a push that would change the file. |
| `.yidam/tonpa/tonpa.lock` | 1 | `tonpa`, and each command that reads a dependency | It is refused. A key this yidam does not know stops a command that would change the file. |
| `.yidam/lint-baseline.yml` | 1 | `lint`, `cycle` and `propose` | It is refused. A key this yidam does not know stops a command that would change the file. |
| `.yidam/consumption.json` | none | `record` | It is read. A key this yidam does not know stops a `record --fold` that would change the file. |
| `.yidam/migrations/*.yml` | none | `migrate` | Only `unfinished:` is read, and a finished record is never rewritten. |
| `.yidam.toml` | none | each command that reads the pin | It is read. A table this yidam does not know is kept when the pin moves. |
| `.yidam/computed/*.yml` | 1 | `embed`, `signal` and `status`. A calculator writes it | The table is reported, and its signals are not read. |
| `.yidam/bench/goals.yml` | 1 | `bench` and `lint`. A person writes it; `rename` and `migrate` edit it | `bench` refuses it, `lint` reports it, and nothing rewrites it. |
| `.yidam/bench/questions.yml` | 1 | `bench`. A person writes it; `rename` and `migrate` edit it | `bench` refuses it, and nothing rewrites it. |
| `acts/` on the branch `yidam/acts` | 1 | `cycle` | The entry is counted as one that could not be read. No entry is ever rewritten. |
| notes on `refs/notes/yidam-runs` | 1 | `run` | The note is read as no note, so the step runs again. Nothing is added to it. |

**Kept in one checkout, or on one machine**

| File | Version | Read by | One that a later yidam wrote |
|---|---|---|---|
| `.yidam/index/` | 3 | `retrieve`, `query`, `serve`, `bundle`, `index push` and `doctor` | The index is not loaded, and `doctor` says so. The version is in `embed.config.json`. |
| `.yidam/embeddings/**/*.json` | none | `index build` | It is read, without a key this yidam does not know. `embed` writes all of them again. |
| `.yidam/loop/session.ledger` | 1 | `cycle` and `hook` | It is reported and left. A fresh session sets it aside. |
| `.yidam/loop/<branch>.json` | 1 | `cycle` and `hook` | It is reported and not read. The next `cycle --record` replaces it. |
| `.yidam/loop/template.releases` | none | `hook` | One that does not parse is read as none, so the origin is asked again. |
| `.yidam/record/calls.jsonl` | none | `record` | A line is read without a key this yidam does not know. No line is ever rewritten. |
| one file for each running `serve`, in the user's state directory | 1 | `serve --list` | The server is listed as unread, and its file is left. |
| `contract.json` of `export --format warehouse` | 1 | the next export to that folder | The export stops, and leaves the folder as it is. |
| `.yidam-export.json` of `export --format warehouse` | 1 | the next export to that folder | The export stops, and leaves the folder as it is. |

**Passed from one process to another**

| File | Version | Read by | One that a later yidam wrote |
|---|---|---|---|
| the report of `--format json` | 1 | both editor clients, and scripts | An editor says it does not know the version, and turns its verdicts off. |
| `manifest.yml` of a bundle | 1 | `tonpa`, `serve --bundle` and `lint` | The bundle is refused. A copy that is already unpacked is read as stating nothing. |
| what one `cluster` pod tells the next | 1 | the next pod, and `cluster status` | The pod stops. `cluster status` does not compare the version. |
| a peer's answer to a `gather` on a cluster | 1 | the pod that gathers | That peer is reported as refused, and the others are read. |
| a draft that `serve --drafts` leaves in the vault | 1 | the lander, and the server that asks what became of it | The draft is refused with its reason. A later outcome is said to be one. |
| the resolved graph at `$YIDAM_GRAPH` | 1 | a capability's own program | The program decides. A new kind of line does not move the version. |
| `web.config.json` of `export --format web` | 1 | the page exported beside it | The two are always written together. |

<!-- /GENERATED -->

### Text output is not a contract

Text is for a person and may change in any release. A script reads `--format json`. One line is
excepted: the first line of `yidam --version` keeps its form, because tasks in `mise.yidam.toml`
read it.

[RFC-0001](rfcs/0001-report-contract.md) calls report text "the byte-for-byte contract". That means
three implementations render one version alike, and the parity goldens hold them to it. It does not
mean that the text stays the same from one release to the next.

### A gate may get stricter in a minor release

A corpus that passed `lint` under one release can fail under the next with no file changed. How
strict a gate is sits outside semver. Your pin holds your check set, because your CI runs the release
it names. You meet a new check when you move the pin.

| Change | In a minor release | In a patch release |
|---|---|---|
| A new check | At any severity, error included | Not at error |
| A changed severity | It may rise | It does not rise |
| A new value in a set | Any set a report publishes may grow | Not expected |

A candidate for a patch release does not change this. What the patch may do is measured from the last
final release.

A raised severity counts as a new error check. Each one, and each new error check, is named in an
[upgrade note](upgrading.md). The rule is the same for `lint`, `doctor` and `graph-check`. No config
key holds a new check at warning.

A script or an editor that reads `--format json` treats a value it does not know as unknown. It does
not refuse the report.

### Each CLI release ships the spec a producer writes against

A repository that writes `.yidam/` files without building yidam needs the schemas, the commit
vocabulary and the MCP contract of the release it pins, and cases that say what a corpus must
produce. Every `cli/v*` release carries them as one asset, `yidam-spec-<version>.tar.gz`, with a
`.sha256` beside it. It is in `SHA256SUMS` and under the release's attestation like the binaries.
It names no target, so no installer picks it as a binary. RFC-0068 holds the design.

| Path in the asset | What it holds | Copied from |
|---|---|---|
| `manifest.json` | the release, its commit, five versions, and the source of every file | written by `scripts/spec-bundle.sh` |
| `schemas/` | the five schemas `yidam schema` writes for every repository, and the report envelope | `yidam/sdks/conformance/schemas/`, `yidam/sdks/parity/fixtures/reports/report.schema.json` |
| `conformance/` | corpora under `cases/<case>/repo/`, what each must produce in `expected.json`, and how to stage one | `yidam/sdks/conformance/` |
| `mcp/` | the MCP contract, its cases and corpora | `yidam/sdks/parity/mcp/` |
| `vocabulary.json` | each commit verb and its kind | `yidam/sdks/conformance/vocabulary.json` |

A case fixes which checks fire, on which node, at which severity. Messages and rationales are
not part of it. `yidam/sdks/conformance/README.md` says how to run one.

A pin that names its release fetches:

```text
https://github.com/rigpai/yidam/releases/download/cli/v<release>/yidam-spec-<release>.tar.gz
```

It checks the `.sha256`, and can check the attestation with `gh attestation verify`. A pin with
no release, such as an untagged commit, has no asset. It reads the same files from a checkout at
the source paths `manifest.json` lists, which are the same at every commit since the asset
landed.

## Release process

1. **Decide which layers the changeset affects.**
2. **Update the relevant manifests** — `Cargo.toml`, `package.json`, `pyproject.toml`, or the
   protocol-version constant. For a `cli` release, then run
   `UPDATE_GOLDENS=1 cargo test --manifest-path yidam/cli/Cargo.toml --test gates cluster_image::`.
   It moves the image tag in the cluster manifests, and CI fails until that is done.
3. **`mise run ci`** — everything must pass.
4. **For SDK changes, `mise run parity`** — all three suites.
5. **Tag with `./release.sh`**, e.g. `mise run release cli 0.5.1`. It refuses a version the
   manifest does not declare, a dirty tree, a commit that is not `origin/main`, a tag whose
   workflow is not present at that commit, and — for `cli` — a `yidam-core` not yet on crates.io
   or a missing tap token. `--dry-run` shows the checks without tagging.
6. **Push tags.** `sdk/rust/v*` must be published before `cli/v*`, because the CLI's own publish
   fails on a missing `yidam-core`. `release.sh` enforces that ordering, which is the reason it
   exists: the ordering was documented in a workflow comment and then not followed by the person
   who had written it hours earlier.
7. **Watch the [Release](https://github.com/rigpai/yidam/actions/workflows/release.yml) run**
   on a `cli/v*` tag. It builds every target and publishes the GitHub release. The tap, the
   cluster image, the crate and the Claude Code plugin's branch follow, and then the install channels are checked. A target that
   does not build blocks the crate, because `cargo publish` cannot be undone. *Re-run failed jobs*
   retries a job that failed.

### Credentials

`CARGO_REGISTRY_TOKEN` publishes both crates. `HOMEBREW_TAP_TOKEN` is a fine-grained PAT with
*Contents: read and write* on `rigpai/homebrew-tap` — a second repository, which this one's
`GITHUB_TOKEN` cannot reach.

Missing either, the release publishes everything else and goes red at the one job. That is on
purpose — a skip would leave a channel stale with nothing anywhere red — but red is not the same
as fixed, and on one release the tap served the previous version in between. `release.sh` now
asks about the tap token *before* the tag, which is the only point at which the answer can still
change anything.

---

The semver table for each layer, the release history behind every protocol bump, and the
arguments for what is deliberately *not* a layer are in
[VERSIONING.md](https://github.com/rigpai/yidam/blob/main/VERSIONING.md) at the repository
root — see the note under the layer table above for why it lives there rather than here.
