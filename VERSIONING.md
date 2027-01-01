# Versioning

Yidam has four versioning layers. They share a monorepo, and three of them are released on
separate trains with separate semantics. The template rides the CLI's train and has no version
of its own. Understand the layers before bumping anything.

**This is the maintainer's reference, and there is a reader's page beside it.**
[`docs/versioning.md`](docs/versioning.md) is published on the documentation site and answers
what the layers are, how a derived repository pins and adopts one, and how a release is cut.
This file carries what that page does not: the semver table for every layer, the release
history behind each protocol bump, and the arguments for what is deliberately *not* a layer.
It stays at the repository root rather than moving under `docs/` because it is part of the
template root `clone` withholds and the bootstrap skill deletes — a derived repository does
not release yidam's layers — and because `yidam/cli/tests/gates/versioning_layers.rs` and
`yidam/cli/tests/suite/release_script.rs` read it here to check that what it promises is what the
manifests, constants and workflows do. Both documents are held to the tree: every path either
one names must resolve, and the two must name the same set of tag prefixes.

---

## Layer 1 — Template

The template layer covers everything a derived repo inherits at bootstrap time:
directory layout, prelude documents, REGEN marker format, `mise.toml` shape, the
`samudaya/` and `sangha/` scaffolding, and the `BOOTSTRAP.md` entry prompt.

**Tags:** none of its own. The template ships in the `cli/v*` release, and a change to it takes
the bump its row names in [the CLI's table](#layer-4--tooling). A prelude erratum is a CLI patch.

**The `v*` series ended at `v0.26.0`.** The template had its own tags, 28 of them from `v0.1.0`.
Every one is on a commit a `cli/v*` tag names too: `v0.26.0` is `cli/v0.36.0`. So two numbers
described one event each time, and no change ever needed the template's alone (#2593). The 28
stay, because `YIDAM_REF=v0.2.0` in somebody's script or notes still checks one out. Cut no
more: `release.sh` refuses the layer, and `yidam/cli/tests/gates/template_pin.rs` fails on a
tag past the last.

**Pinning in derived repos.** Every derived repo carries a `.yidam.toml` at its root, written
by `clone`/`overlay` and rewritten by `mise run yidam-vendor-update`. These five fields, and
no others — `src/provenance.rs::render` is what emits them:

```toml
[yidam]
origin    = "git@github.com:rigpai/yidam.git"
commit    = "88edd17f4c2a1b09e3d5f7a8c6b4e2d1a9f0c3b5"
committed = "2026-08-27"
release   = "cli/v0.16.0"       # the cli/v* release the pin installs, or "unreleased"
cli       = "0.16.0 (ce5e738)"  # the yidam binary in use when this was written
```

`commit` is the resolvable pin — it is what the re-vendor procedure and CI check out.
`release` is the nearest `cli/v*` tag at or behind `commit`, pre-releases excluded: the release
the pin installs, and what `yidam due`'s `template` clock counts newer releases against. When
`n` commits follow the tag it reads `<tag>+<n>`, and it reads `unreleased` only when no
ancestor carries one (RFC-0065). It is the one version a pin records.
`committed` is the *pinned commit's* author date, not the date the repo last re-vendored.
`cli` is the binary that wrote the file, not the template and often not the release: `clone` records itself, and the re-vendor records the
`yidam` it resolves. A tree copied wrongly at a correct `commit` is attributed by this field.

**There is no `template` field any more.** It named the nearest `v*` tag, and nothing compared
it. A pin written before `cli/v0.37.0` has one, and every reader ignores it. A re-vendor runs
the task the repository already holds, so the first one after an upgrade still writes the field
and the next does not. Read `release` instead.

**There is no `bootstrap` field.** This document described one for several releases; nothing
wrote it and nothing read it. The protocol version a repo's snapshots are valid for is
recorded by the harness, not by this file — see Layer 3.

`mise run yidam-vendor-status` reads `.yidam.toml` and reports drift against the origin. It runs
`yidam vendor status` where the pinned binary has that command, and its own shell where it does not.
`mise run yidam-vendor-update` re-vendors `.yidam/.vendor/prelude/` at the newest `cli/v*`
release — a pin `yidam-build` can download rather than compile (#1308) — and re-pins the
file, leaving domain-owned content (`corpus/`, `agents/`, `crates/`) untouched;
`YIDAM_REF=<tag>` targets a specific tag or branch, and `YIDAM_REF=HEAD` unreleased main.

**Prelude errata propagate by re-vendor, not by freezing.** A typo or vocabulary fix to the
prelude is a CLI **patch**. Derived repos adopt it by re-vendoring at the new release:
`mise run yidam-vendor-update` applies the forward change to the inherited prelude while leaving
domain content untouched. A derived repo is never frozen at its birth prelude: a correction made
upstream reaches it with the next release it adopts.

---

## Layer 2 — SDKs

Three independently-versioned packages living under `yidam/sdks/`:

| Package | Manifest | Registry |
|---|---|---|
| `yidam-core` | `yidam/sdks/rust/Cargo.toml` | crates.io |
| `@yidam/core` | `yidam/sdks/typescript/package.json` | not published |
| `yidam-core` | `yidam/sdks/python/pyproject.toml` | not published |

Only the Rust package is released, and it is tagged `sdk/rust/v{major}.{minor}.{patch}`.
The other two are versioned in their manifests and move with the parity surface; they have
no release tag, because a tag whose only meaning is "CI publishes this" would name nothing.

**npm and PyPI were considered and reversed, not deferred.** This table named all three
registries from the day it was written, and for that whole time none of the three packages
was published anywhere. The parity SDKs exist to hold three language implementations to one
spec, and the consumer of that is the parity harness in this repository. Publishing them
would buy a distribution channel for something nothing outside this repository imports, at
the cost of two more release trains, two more credential sets, and two more versions free
to drift from the Rust one.

`yidam-core` is on crates.io for a reason that has nothing to do with distribution: the
`yidam` CLI depends on it by `{ path, version }`, so crates.io must hold a matching
`yidam-core` before the CLI can publish at all.

**Two of its modules are outside the crate's version promise (#2706).** `yidam_core::yaml` and
`yidam_core::frontmatter` are the CLI's own library. No other SDK has either, and they are in
the crate only because the CLI's publish needs them there. Both are `#[doc(hidden)]` in
`yidam/sdks/rust/src/lib.rs`, and that one attribute does three things:

- docs.rs does not list them;
- `mise run semver-check` does not read them, because `cargo semver-checks` counts a hidden
  item as no part of a crate's public API;
- a change to either takes no bump of the crate. A patch release may re-sign or remove
  anything in them.

Every other public module is checked as before, `markdown` included. A public field of one of
those modules may hold a `yaml` type, as `corpus::CorpusInstance::extra` holds a `yaml::Mapping`.
The field and the type it names are covered; that type's own methods are not.

Hiding the two was itself a breaking change, and `yidam-core` 0.27.0 carries it. It is not
known whether anything outside this repository reads YAML through this crate. A consumer that
does pins an exact version, `yidam-core = "=0.27.0"`, and reads each release's notes.

`core_semver_scope.rs` holds the exclusion to these two modules: a third hidden module, a
hidden item anywhere else in the crate, a parity function moved into one of the two, or a
semver-checks override in the manifest fails it. Widening the exclusion is an owner decision
recorded here first.

**What would reverse it back: an external consumer asking for one.** That condition is
written down because a deferral with no condition attached is how a promise survives the
decision not to keep it — which is what the previous version of this table was.

**`yidam-core` is outside the CLI's 1.0 promise.** The Rust crate stays at 0.x, where a
breaking change takes a minor, and a CLI 1.0 promises nothing about its API. It may not reach
1.0 until its data types are `#[non_exhaustive]` and have constructors. Without the attribute,
a new field on a public struct breaks every literal that builds one. `versioning_layers.rs`
refuses a manifest past major 0 while any public struct under `yidam/sdks/rust/src` lacks it.

**The parity surface.** The authoritative list is the `functions` loop in the
`parity-check` task in `mise.toml`, which fails if any of them has no fixture — this
document deliberately does **not** restate it. It used to, and said "the nine" while the
loop walked ten: a document naming an authoritative source and then copying it is the drift
the loop exists to prevent, one file over. A change to any parity function's contract requires:

1. Update all three SDK implementations in the same PR
2. Update parity fixtures in `yidam/sdks/parity/fixtures/`
3. All three SDK packages release with a matching major bump (if breaking)

SDK packages may diverge from each other on non-parity additions. They must never
diverge on the parity surface — the parity test suite enforces this.

**Semver meaning for SDK packages:**

| Bump | What changed |
|---|---|
| Patch | Bug fix with no contract change |
| Minor | New public API not on the parity surface |
| Major | Parity surface change OR breaking type / return-value change |

---

## Layer 3 — Bootstrap protocol

The bootstrap protocol covers the harness contract: which structural checks exist,
what the genesis commit must contain, the scenario schema, the result snapshot format,
and the judge rubric thresholds.

The protocol version is a `const` in the harness crate:

```rust
// yidam/tests/harness/yidam-harness/src/lib.rs
pub const PROTOCOL_VERSION: &str = "0.6.0";
```

Every result snapshot records the protocol version its verdicts are valid for. Regression
comparisons are only valid between snapshots at the same protocol version; the harness
rejects cross-version diffs with an explicit error rather than silently producing misleading
output. See *How a repo records it* below for what a bump therefore costs every existing
baseline.

**Tags:** `bootstrap/v{major}.{minor}.{patch}` (e.g. `bootstrap/v0.1.0`).

**How a repo records it.** Not in `.yidam.toml` — that file has no `bootstrap` field, and
this document described one for several releases that nothing wrote and nothing read. The
protocol version travels with the artifact it qualifies: **every result snapshot records the
`PROTOCOL_VERSION` its verdicts are valid for**, which is what lets the harness refuse a
cross-version diff.

**A bump leaves every existing baseline uncomparable, and that is a gate going inert rather
than red.** After a bump, a fresh run stamps the new version and `harness diff` refuses
against any baseline recorded under the old one — so the regression comparison the rubric's
thresholds exist to make is simply unavailable, while nothing anywhere fails. Two ways back,
and `every_baseline_is_comparable_under_the_current_protocol` fails until one of them is
taken:

- **Re-run** the scenario under the new protocol. Thorough, and costs a bootstrap plus a
  judge call.
- **Revalidate** with `harness rebaseline --result <dir> --reason <why>`, which needs no
  model. It refuses unless the recorded verdicts are exactly what the new protocol's checks
  produce for that corpus and the recorded bands are the criteria `rubric.md` states now.
  Both are necessary and neither is sufficient — a check that got *stricter* can agree on a
  baseline and still turn a candidate's honest pass into a fail — so the caller supplies the
  argument that the verdicts carry, and it is stored in the snapshot as `revalidated.reason`.

**Semver meaning for this layer:**

| Bump | What changed |
|---|---|
| Patch | Rubric clarification; new optional scenario field |
| Minor | New structural check (S-check) added; existing passing repos still pass |
| Major | Existing S-check removed or changed; genesis commit requirements changed; snapshot format changed |

**0.5.0 → 0.6.0.** A snapshot can now record the owner's acceptance of a Codex run
whose CLI reported only the requested model. This format change is a major bump.
The structural checks, rubric and requirement for a resolved Claude model are unchanged.

**0.4.0 → 0.5.0.** The snapshot now records the bootstrap runner and can include its
CLI version and token counts. This format change is a major bump. Older run records
default to Claude. The structural checks and quality rubric are unchanged.

**0.3.0 → 0.4.0.** S4 changed meaning: it accepts the verbs step 8's commit-sequence block
actually names — `establish:` and `implement:` from step 7, `regen:` from step 8.5 — where it
had accepted only `consume:` and `vendor:` after the root. A major by the table above: an
existing S-check changed, and it changed so that a history which used to fail now passes.
A run that followed the bootstrap skill exactly could not pass S4, and had not been able to
for as long as step 7 has prescribed those commits. It went unseen because the only baseline
the harness holds produced none of the three — its scenario approved no implied edges, folded
its stubs into the genesis commit, and predates step 8.5. Reported by a derived repository,
which hit it on its first bootstrap. The verb list is now pinned to the skill's own block in
both directions rather than maintained by remembering.

**0.2.0 → 0.3.0.** Q8 added — *edges assert only relationships the domain supports*. Found by
the harness itself: the first committed baseline passed all seven structural checks and was
judged `pass` overall, and the judge reported three unsupportable edges in its summary because
no criterion covered them. Q4 asks whether an edge is a relationship rather than a filing
gesture; nothing asked whether the relationship was true.

**0.1.0 → 0.2.0.** S1–S3 and S5–S7 restated against the instance corpus at `.yidam/corpus/`.
The checks had been written against a flat markdown corpus at the repository root, a layout
[`yidam/prelude/skills/bootstrap.md`](yidam/prelude/skills/bootstrap.md) last produced
twenty-two revisions ago; three of them passed by iterating an empty node list. The snapshot now records the protocol version it was
taken under, and `harness diff` refuses to compare across versions rather than attributing a
changed check to a changed model.

---

## Layer 4 — Tooling

The tooling layer covers the three things a *person* runs rather than a derived repo
inherits: the `yidam` CLI and the two editor clients.

| Artifact | Manifest | Tag | Registry |
|---|---|---|---|
| `yidam` CLI | `yidam/cli/Cargo.toml` | `cli/v{major}.{minor}.{patch}` | crates.io, GitHub releases, `rigpai/homebrew-tap` |
| `goedelsoup.yidam-vscode` extension | `yidam/editors/vscode/package.json` | `editor/v{major}.{minor}.{patch}` | Open VSX, GitHub releases |
| `@goedelsoup/yidam-edit` | `yidam/editors/web/package.json` | `edit/v{major}.{minor}.{patch}` | npm |

**The VS Code Marketplace is not in that row, and its absence is the point.** The `goedelsoup`
publisher needs an Azure DevOps organisation that has not been created (#314), so `VSCE_PAT`
does not exist and `editor.yml`'s Marketplace step notices and skips rather than failing a
release for a channel nothing claims.

This table names registries this project *delivers to*, never ones it intends to. That rule
was set when Layer 2 stopped naming npm and PyPI, and it holds here for the same reason: a
registry named in a versioning document is read as a promise, and #232 is what a promise
nobody can keep costs — `cargo binstall yidam` stood in the README for a release cycle while
`yidam` did not exist on crates.io.

Restoring the Marketplace means restoring three things together, and a test refuses any
subset: the row above, the publish path in `editor.yml`, and the channel check in
`install-channels.yml`. **Open VSX does not serve VS Code proper** — it serves VSCodium,
Cursor, Windsurf, Gitpod and code-server — so until then a VS Code user installs the `.vsix`
from the GitHub release, which is why that asset is attached before either registry is tried.

**`@goedelsoup/yidam-edit` is the third artifact, and npm is its only channel.** It publishes no
GitHub release, because there is nothing to attach: the package *is* the artifact, `npx` fetches
it from the registry, and a release carrying no asset would be a row in the release list that
answers for a layer while serving nobody. That makes it the one artifact here whose version
cannot be resolved from the releases API, so `install-channels.yml` resolves it from the tag —
see `edit-released` there.

The name was settled on #610 and the reason is this table's rule rather than a preference: the
npm scope `goedelsoup` is held by this project with nothing published under it, so the row could
be written on the day it was true. `@yidam/edit` was the design's lean and would have needed a
registration first. A 404 on a *package* says nothing about a scope —
`https://registry.npmjs.org/-/org/<scope>/user` is the endpoint that answers, and it answered
404 for `yidam` and `{"goedelsoup":"owner"}` for this one.

**The `.mcpb` bundle is not a layer, and does not earn a version.** #421 asked which, and the
answer is neither: a bundle is the CLI binary in a different wrapper, cut on the same `cli/v*`
tag by the same workflow step that cuts the tarballs, and its manifest carries the version of
the binary inside it. Giving it a version of its own would put the CLI's version in a second
place — the failure this document already argues at length about the Homebrew formula, and the
reason `render-manifest.sh` renders the manifest rather than a file being hand-edited.

It is a sixth channel and a third asset, not a fifth artifact. What it changes is *who* the
CLI reaches: every other channel ends with a binary on a `PATH` and a client config file, and
this one ends with a person dragging a downloaded file onto Claude Desktop. macOS and Windows,
where Claude Desktop runs, which is why `release.yml`'s matrix carries `mcpb_platform` on those
three entries and on no Linux one.

**The Claude Code plugin is not a layer either, and it has no tag.** It carries its own version in
`yidam/plugin/.claude-plugin/plugin.json`, because Claude Code decides an update by that number. It
ships on the CLI's train: `release.yml` moves the `plugin-release` branch to each `cli/v*` commit,
and `.claude-plugin/marketplace.json` installs from that branch (#2602). Nobody commits to it.

The CLI's five channels are one artifact reached five ways, and only the first is built:
`.github/workflows/release.yml` cross-compiles the default build for four targets and
publishes them as release assets. `install.sh`, the Homebrew formula, mise's `github:` backend
and `cargo binstall` all download *those* assets — the tap's formula is rendered from their
checksums by the same workflow (`render-formula.sh`), never maintained by hand. The two Linux
targets also get a `-keyword` asset without `vector-read`, for glibc 2.35 to 2.38 (#1674). Only
`install.sh` and `[yidam-build]` pick it, by reading the host's glibc (#1805). Windows gets that
`-keyword` build alone, as a `.zip` and an `.mcpb` that a person downloads (#1673). crates.io
carries the source, which is what makes `cargo install` and `cargo binstall` both work.

**mise is where one release list holding four layers becomes a caller's problem.** Its
declaration must carry `version_prefix = "cli/v"`, or `latest` resolves whichever layer was
tagged most recently — and when that is `editor/v*` the install does not degrade, it fails,
because that release ships only a `.vsix`. That is the same defect `releases/latest` caused in
`install.sh` and `tap.yml`, arriving through a third party's resolver instead of ours.

A hand-edited formula is the failure this arrangement is shaped against: it is a second place
the version lives, it goes stale on the first release nobody remembers to follow, and the
staleness is invisible from here — it shows up as a stranger installing an old binary.

**Three artifacts, one layer — the same shape as Layer 2.** The SDKs are three packages held
together by one joint contract, the parity surface, of which one is released. This layer is the same arrangement with three artifacts and
a different contract: `format_version`.

That is what makes separate tags safe. A Marketplace release needs a public, semver-shaped
version and its own cadence; a CLI patch should not imply an editor release, and an editor
patch should not imply a CLI one. No artifact's version is what any two of them negotiate on.

**`edit/v*` and `editor/v*` are two patterns four characters apart, and they are disjoint.**
`edit/v0.1.0` does not match `editor/v*` and `editor/v0.1.0` does not match `edit/v*`, because
the separator is part of the prefix — but every other place in this repository that resolves "a
tag" has at some point answered for the wrong layer, so the three workflows say which pattern is
theirs and `every_publishing_workflow_triggers_on_its_own_tag_pattern_only` refuses any of them
listening on another's.

### The contract between them is `format_version`

```rust
// yidam/cli/src/report.rs
pub const FORMAT_VERSION: &str = "1";
```

Every `yidam <command> --format json` carries it, alongside the CLI's own version and build
commit. A consumer versioned independently of the binary a repository pins reads it first
and **degrades loudly** on an unknown major — says so, and disables verdict features rather
than mis-parsing.

| Bump | What changed |
|---|---|
| No bump | A **new field**. Consumers must ignore what they do not know, so adding one is not a break. |
| Major | A removed field, a changed meaning, a narrowed type — anything a consumer that understood the previous version would mis-read. |

There is no minor or patch: it answers one question, and the answer is yes or no.

**The removed-field row binds the releases after `cli/v1.0.0`.** Up to and including that one, a
removal is recorded and not versioned. The first to leave was `reconciled`, in `cli/v0.32.0`, with `format_version` at
"1" on both sides. It stays "1". The field had been empty since `cli/v0.27.0`, and a bump now
would make every consumer refuse reports it can read. That exception is the first line of
[the removals ledger](yidam/cli/surface/removals.toml).

**Raising the minimum Rust version is a minor bump, at least.**

`rust-version` is a promise to anyone building from source, and `yidam-core` is on crates.io
where the promise is load-bearing: a consumer on an older toolchain stops being able to
resolve the crate at all. Cargo enforces it, so raising it does not break a compile — it
makes the version invisible to that consumer, which is the same outcome arriving quietly.

Both crates moved 1.85 → 1.88.0 in #463. They read 1.85 while every gate built 1.88.0 and
nothing compiled the floor, so it was an unverified claim rather than a lower one; the pin is
now the floor and every build verifies it. The next raise is a decision with a cost, and this
is where the cost is written down.

Both crates moved 1.88.0 → 1.89.0 for #991, and `yidam-core` went 0.18.0 → 0.19.0 with it. The
reason is one dependency: `serde-saphyr`, the safe-Rust YAML parser #991 moves to, needs 1.89.
The cost is that a consumer on 1.88 resolves `yidam-core` 0.18 and nothing newer. The pin moved
in the same change, so the floor is still the toolchain every gate builds with.

**Semver meaning for the CLI and the extension.** The template's rows are the CLI's, which is
the release that carries it:

| Bump | What changed |
|---|---|
| Patch | Bug fix; no new command, flag, or report field |
| Patch | Template: a typo or documentation fix in the prelude |
| Minor | New command, new flag, new report field, new editor affordance |
| Minor | Template: a new prelude document, a new skill, a new optional REGEN section |
| Major | A command or flag removed; the meaning of an existing verdict changed; `format_version` bumped |
| Major | Template: a directory layout change, a REGEN marker format change, a constitutional revision |

**That table binds `stable` names only** (#2536, RFC-0099). A command, a flag, a config key or an
environment variable is `stable` or `experimental`, and one that
[`tiers.rs`](yidam/cli/src/tiers.rs) does not list is `stable`. A stable name changes by addition
in a minor. It leaves at a major, after one release that shipped it `deprecated`, with the release
it leaves in and the name that replaces it. An experimental name may change or leave in any minor,
with an upgrade note. A report field is not marked by itself: it has the tier of the command that
emits it, so a report from an experimental command is experimental whole.

A config key is a key of any file with a section on the roster below: a repository's `config.toml`,
a binding, `tonpa.toml`, `role.toml` and the rest (#2764, #2765).
[The CLI reference](docs/cli-reference.md#stability) lists those files, and the kinds that have no
section, such as a class file or a decision record. The keys of those have no tier, and nothing
refuses a rename of one.

Two things are `experimental` so far: every key of a dispatch declaration, and `scopes_supported` in
the file that `serve --oauth` names (#2765). Setting one prints nothing. Only a name
with a notice prints a line: one that is deprecated, or that becomes experimental at a major.

**These rules bind the releases after `cli/v1.0.0`:** the first is the one whose predecessor is
1.0.0 or later. `cli/v1.0.0` may itself drop a stable name that was never deprecated, with a line in
the removals ledger, because no release before it promised to keep one. So may every 0.x minor.

Five more things bind with them:

- **A notice holds until the release it gave** (#2751). A name shipped as leaving in `cli/v3.0.0` is
  still there in `cli/v2.0.0`, whichever tier it has. A later release may give a later date or
  withdraw the notice. It may not give an earlier one.
- **A withdrawn notice still counts** (#2787). A new deprecation notice for a name may never name a
  release earlier than any earlier notice for that name did, withdrawn ones included. The same holds
  for the marker that says a name becomes experimental. `yidam/cli/tests/gates/surface_roster.rs`
  holds this against the roster of every final release since `cli/v1.0.0` (#2976).
- **A name may not leave before any release a user was told** (#3033). Withdrawing a notice does not
  free the name to leave sooner: one that `cli/v1.4.0` shipped as leaving in `cli/v3.0.0` is there
  until then, or for longer. A name shipped as stable until `cli/v3.0.0` may not leave in
  `cli/v2.0.0` either, and no notice may say that it does. The same file holds both.
- **A demotion has a notice of its own** (#2753). An experimental name may leave in any minor, so
  making a stable one experimental is a removal in two steps. It needs a major, and a final release
  before it that shipped the name with the marker for that major or an earlier one. The marker is
  the tier `Tier::StableUntil(2)` in `tiers.rs`. It says that the name is stable until `cli/v2.0.0`
  and experimental from then on. Using the name prints that on stderr, with no word of leaving and
  nothing to use instead. The roster carries it as `experimental_in`. Mark the name
  `Tier::Experimental` once the manifest says that major or a candidate for it, and at the latest in
  the pull request that sets the final version. From there
  `yidam/cli/tests/gates/surface_tiers.rs` refuses the marker. A `deprecated` notice does not count
  as this one, since it said that the name leaves.
- **A release candidate is not a release** (#2752). A notice that only `cli/v2.0.0-rc.1` carried is
  no notice in `cli/v2.0.0`. A notice names a final release, and a candidate for that release may
  already be without the name.

**No name leaves in a patch**, of either tier and before 1.0 too (#2772). `0.x.z` is a patch where `z`
is not 0. An experimental name leaves in a minor or a major.

**Every removal is listed in an upgrade note**, before 1.0 too (#2754), and so is every demotion. The
ledger is for maintainers, and the note is what a user reads. One name answers for what is below it.

**The upgrade floor for 1.x is `cli/v0.15.0`.** Any 1.x binary upgrades a repository that release
bootstrapped, which `yidam/cli/tests/suite/upgrade_journey.rs` holds. A one-time migration it needs
may be in an older release, which `yidam doctor` names. The floor may rise at a major and not in between.

The other direction is a refusal that names its cause. An older binary that meets a key it does
not know, in the corpus's config, its dependency manifest, a role, a binding or a collation,
compares itself with the pin's `release`, and names that release where it is newer. A
repository with no pin, or one authored with a newer binary than it pins, gets the plain error.
[`docs/versioning.md`](docs/versioning.md) lists the other cases that do.

### Every public name is on one roster

[`roster.json`](yidam/cli/surface/roster.json) lists the names a script, an editor or a corpus
can depend on: commands, flags, report paths and config keys with their closed values, check
ids with their severities, and environment variables. The variables are the ones the binary
reads, and the `YIDAM_` ones that `install.sh`, the plugin's launchers and `mise.yidam.toml`
read. It is generated, and `UPDATE_GOLDENS=1` rewrites it with the other goldens. Cargo feature
names and mise task names are not on it.

The keys of eighteen kinds of file are on it, each in a section of its own, such as `config`,
`binding` and `tonpa`. `Kind::FILES` in [`tiers.rs`](yidam/cli/src/tiers.rs) is the list. Each
section is read from a schema that the types parsing the file derive. For every one but `config`,
`yidam/cli/src/cmd/file_keys.rs` also gives the parser a key it does not know in every table, and
compares the names in its refusal with the schema and the roster. A table that ignores such a key,
or refuses it without naming the ones it takes, is compared with the names its type reads.

A closed set of values is listed where the parser itself refuses any other. A set checked after the
parse, such as a question's `kind`, is not on the roster. Neither is a name the author picks.

A new type that refuses unknown keys fails a test in that file until the file it parses has a
section, or `NOT_PROMISED` there says why not. A file whose parser ignores unknown keys is not
caught, so give it a section by hand.

To add a key to one of these files, add it to the full document in the `keys` module beside its
types, then regenerate. To rename one and ship both spellings, keep the old key as a field of its own
and refuse a file that sets both. A `serde` alias fails that test, because a schema derive does not
list it.

[`removals.toml`](yidam/cli/surface/removals.toml) is written by hand, one line for each name
that left, with the release and the reason. A golden regenerates, so on its own the roster
cannot refuse a removal. `yidam/cli/tests/gates/surface_roster.rs` does that, by comparing it
with the roster the last final `cli/v*` release carried: a name that is gone and has no line fails.
So does a line for the next release that no upgrade note lists. The note lists it in a paragraph that
starts `Removed:`, in backticks and as the ledger writes it. A command or a flag has `yidam` in
front. A key has its file's section of the roster in front, and a report path has `report field`,
since a key does not say which file it is in:

```text
Removed: `yidam catalog fetch`, `yidam lint --range`, `YIDAM_ROOT`, config key `vaults.*.url`,
binding key `subject`, report field `status: index_present`, report field `graph: nodes[].label`.
```

The list is the names, with a comma or an "and" between two. The first other word ends it, so the
paragraph can go on to say what to use instead. A name anywhere else in a note does not count, since
notes name commands for other reasons. A name
that was stable and is now experimental is listed in the same way, in a paragraph that starts
`Now experimental:`.

A tag with a hyphen, such as `cli/v1.0.0-rc.1`, is a candidate, and the gate never compares with
one. It sorts before its own release and after every earlier one, and two candidates of one release
are not told apart. So a name that only a candidate had may go without a line.

Each entry carries its tier, and the release it leaves in where it is deprecated. In a release
after `cli/v1.0.0` the gate also fails a `stable` name that leaves below a major, or that the last
release did not ship as deprecated, and a name that leaves before the release its notice gave. It
fails a `stable` name that becomes `experimental` on the same three grounds, by the notice for that,
and a notice that moved earlier. In any release it fails a name that leaves in a patch. A report
path, a check id and one value of a closed set cannot be marked, so a stable one needs the line and
the major.
`cli/v0.36.0` carried none, so the comparison starts once a **final** release after it is out, and
until then the gate reports itself skipped. A candidate that carries a roster does not start it. So
if `cli/v1.0.0` were the first final release with one, nothing would have been compared for it. A
final `cli/v0.37.0` avoids that.

Every path of a report is listed once for each command that emits it, as `status: index_present`
or `graph: nodes[].label`. So it cannot leave `graph` unnoticed while `corpus-index` still has it
([#2789](https://github.com/rigpai/yidam/issues/2789)). Each value of a closed set is listed the
same way: `query: kind` has the three values that `query` prints, and not `gather`'s. Only the
envelope's own fields have no command, since every report has them.

The commands come from `x-commands` in `report.schema.json`, and tests compare that list
with the reports they read from each command it names. A field added to one of those reports
fails them until it is listed, and regenerating the roster then picks it up. A new command that
prints a report fails them too, until its fields are listed. `NO_REPORT` in `report_goldens.rs`
excuses a command that file cannot run, and says where its fields are declared all the same.

Where commands use one name for several shapes, such as `record`, each shape in the schema has an
`x-commands` of its own. A test fails where one is missing, or names a command the field does not.
Where one report has a definition in several places, and only some of them have a path, the
definition is split.

Each of those entries has its command's tier. So after `cli/v1.0.0` an experimental command may drop
a path in a minor, with a line in the ledger, and the same path of a stable command still waits for
a major. One line for a command covers every path of its reports, and no other command's.

`cli/v0.37.0` is the first release with a roster. From then on a change to how it writes a name is a
change to every name written that way, and the gate would read each as removed. Such a change has to
translate the last release's roster too.

Three things about reports are not on the roster, or not fully held:

- The schema is kept by hand. A test fails where the roster lists a path of a command and no report
  it reads has it, in that place. But a path the test excuses, because its fixture cannot make it,
  can stop being emitted while the schema still has it. So can every path below that one. A build
  without an optional feature excuses what that feature prints.
- The values of a closed set are not compared with the ones each command prints
  ([#2809](https://github.com/rigpai/yidam/issues/2809) has both).
- `claims`, `covers`, `retrieve` and `show` print the answer of an MCP tool. Their fields are
  declared in `yidam/sdks/parity/mcp/tools.json`, and have no entry here.

### How strict a gate is sits outside semver

A gate may refuse in one release what it passed in the last (#2590, RFC-0099 D3). A derived
repository pins a release and its CI runs that binary, so the pin holds its check set. It meets a
new check when its owner moves the pin, with the upgrade note in hand.

| Change | When | What is owed |
|---|---|---|
| A new check | A minor may add one at any severity, error included. A patch may not add one at error | An upgrade note that names it, where it is new at error |
| A changed severity | A minor may raise one, which is the same event as a new error check. A patch may not | An upgrade note that names it, where it rose |
| A new value in a set | A minor may add one to any set of values a report publishes. A consumer treats a value it does not know as unknown | Nothing. A value that leaves is a removed name, and needs a line in the ledger |

The rule is the same for `lint`, `doctor` and `graph-check`. No config key holds a new check at
warning. `yidam/cli/tests/gates/surface_roster.rs` holds the first two rows as far as a roster can
show them, by comparing its severities with the last final release's. So a check that got stricter
after `cli/v0.37.1-rc.1` is refused in `cli/v0.37.1`, as it was before the candidate (#2750). Like the rest of that gate, it is
skipped until a release after `cli/v0.36.0` has been cut.

A note names a check in backticks, as the roster writes it: `lint:edge-cycle`. The bare id is
enough where it has a hyphen, as `edge-cycle` does. A `doctor` check always needs its prefix, as in
`doctor:index`, because most of those ids are words a note uses for something else.

The gate is not exactly the rule:

- **It refuses more for `doctor`.** Those checks declare no severity, so the gate takes any new one
  as one that can fail. It needs a note in a minor and is refused in a patch, even if it only warns.
- **It sees only the declared severity.** A `lint` check declared at `warn` can raise one finding to
  `error`, as `missing-property` does for a property its class requires. A change there moves
  nothing on the roster.
- **It does not see `graph-check`,** whose issues have no id.

Review and `mise run fleet-check` hold the last two.

### A one-time migration is carried for twelve minor releases

`yidam migrate` holds two kinds of operation (#2702). The ones that change a class are permanent:
an ontology changes for as long as it is used. The others are **one-time lifts**. Each moves a
corpus off a shape an earlier release wrote, and a corpus runs it once.

A lift is carried for twelve minor releases, counting the one that introduced it. The next minor
release removes it. A lift introduced in `cli/v0.12.0` is last carried in the `0.23` series, and
`cli/v0.24.0` is the first release without it. A patch release never removes one. A new major
release may remove any lift, and its upgrade notes say which.

**The window is keyed on the release a repository pins.** That is the `release` field of
`.yidam.toml`. A repository pinned inside a lift's window has a binary that carries the lift. One
that upgrades across the removal installs the last release that carried it, runs the lift there,
and goes on. Twelve minors is long enough that a repository re-vendored once in the window never
meets this.

Four things hold it:

- **The release that introduced each lift** is in `LIFTS`, in
  `yidam/cli/src/cmd/migrate_lifts.rs`. Every operation's `lifts` answers into it, and the
  compiler holds that: an operation that does not answer does not build.
- **The window** is `overdue`, in the same file. The test `no_lift_is_carried_past_its_window`
  fails once this crate's version is past a lift's window. Its message names what to delete and
  what to record.
- **What was removed** is `RETIRED`, in the same file: a name, the release that introduced it,
  and the last release that carried it. Review holds it. The gate's message asks for the record.
- **The upgrade path** is `yidam doctor`'s `retired` check, which reads `RETIRED` and the pin.
  Its tests hold it.

**A removal owes an upgrade note** that names the last release to carry the lift, like any other
removed name.

**A lift past its window may be held**, by one line in `LIFTS` that names the issue removing it and
the last release allowed to carry it. A hold on a lift that is not yet due is refused, and a hold
expires when the crate's version passes that release. Six lifts were past the window on the day it
was decided. They were held until `cli/v0.38.0`, and #3229 removed them with the two that came due.

### Pinning in derived repos

Nothing new in `.yidam.toml`. The CLI is already pinned by the `commit` field that records
which yidam a corpus was vendored from — [`[yidam-build]`](mise.yidam.toml) builds from it —
and the editor client resolves a binary rather than bundling one, so a repository never has
two opinions about which yidam governs it.

`format_version` is the compatibility axis, and it is carried in the data rather than
declared in a manifest. A third pin would be a third thing to get out of step.

### The first release is `cli/v0.2.0`, not `cli/v0.1.0`

`yidam/cli/Cargo.toml` declared `0.1.0` from the commit that created it until the day the
first release workflow existed — through every command the CLI now has, the report contract,
and the feature partition. Nothing was ever tagged, so no consumer was misled; but `0.1.0`
had by then named a hundred different binaries, and reusing it for the first one anybody can
actually obtain would make the only version that ever meant something ambiguous.

So the tooling layer starts at `0.2.0`. `0.1.0` is not skipped for superstition — it is
retired because it was spent.

### What this layer is not

Not the vendored prelude — that is Layer 1, and a derived repo carries none of `yidam/cli/`
or `yidam/editors/`. Not the parity SDKs, which the CLI depends on and does not release.

---

## The MCP contract

What `yidam serve --mcp` answers is a versioned contract. It is not a fifth layer. The CLI
carries it, as it carries `format_version`, and it has no tag of its own.

Its version is the `contract` field of `yidam/sdks/parity/mcp/tools.json`, which the CLI
compiles in and every handshake states. `yidam/sdks/parity/mcp/VERSION` repeats it, and
`yidam/sdks/parity/mcp/CONTRACT_SHA` records the digest of the document each version names.

| Bump | What changed |
|---|---|
| Patch | Prose only. No name, argument, key, code or route moved |
| Minor | An addition: a tool, an optional argument, a result key, a refusal code, a route |
| Major | A call that worked now fails, or a result a client would mis-read |

A tool's tier and a profile's tools are part of the contract. A tool that changes tier can turn
a working call into a refusal.

**Below 1.0.0 the minor is the breaking position**, so what the table calls a major takes a
minor there. The contract becomes 1.0.0 in the release that makes the CLI 1.0.0. After that, a
contract major needs a CLI major, because `serve` broke. A CLI major needs no contract major.

`yidam/cli/tests/gates/mcp_contract_bump.rs` compares `tools.json` with its copy at the last
`cli/v*` tag. It refuses each of these unless the version moved in the breaking position:

- a removed tool, argument, result key, refusal code or capability key, and a changed tier
- a newly required argument, and a result key that is no longer always sent
- a replaced `type`, an argument that accepts less, and a result that may hold more
- an undeclared argument that was accepted and is now refused

From 1.0.0 it also refuses an addition under a patch. It reads structure and not meanings. A
refusal added for a call that used to work, or a change in what an answer means, is for whoever
makes the bump to place in the table.

---

## Release process

1. **Decide which layers are affected** by the changeset. The tooling layer is the one an RFC
   header means when it writes "tooling (`yidam` CLI)". A template change is a `cli` release.
2. **Update the relevant manifests** (`Cargo.toml` version, `package.json`, `pyproject.toml`,
   or the `PROTOCOL_VERSION` const). For a `cli` release, then run
   `UPDATE_GOLDENS=1 cargo test --manifest-path yidam/cli/Cargo.toml --test gates cluster_image::`.
   It moves the image tag in the manifests under `yidam/cluster/` to the new version. The same
   test without the variable fails until they match.
3. **Run `mise run ci`** — all tests must pass.
   For a `cli` release, also run `mise run fleet-check`. It compares the last released binary
   with this tree over the derived repositories listed in `.local/fleet.txt`, on the machine that
   has them. It fails on a changed verdict that no upgrade note names.
4. **For SDK changes**, run `mise run parity` — all three SDK parity suites must pass.
   The `ci (parity)` job runs it on every push and pull request.
5. **Tag** the affected layers with [`./release.sh`](release.sh) — `mise run release
   sdk/rust 0.2.0`, `mise run release cli 0.2.1`, and so on. It refuses a version the
   manifest does not declare, a dirty tree, a commit that is not `origin/main`, a tag whose
   workflow is not present at that commit, and — for `cli` — a `yidam-core` that is not yet
   on crates.io or a missing `HOMEBREW_TAP_TOKEN`. Add `--dry-run` to see the checks without
   tagging. The TypeScript and Python SDKs are not tagged; see Layer 2.
6. **Push tags** to origin. CI publishes to registries on matching tag patterns.
   `sdk/rust/v*` must be published before `cli/v*`: the CLI's own publish fails on a
   missing `yidam-core` until it is. `release.sh` enforces that ordering, which is the
   reason it exists — the ordering was documented in a workflow comment and then not
   followed by the person who had written it a few hours earlier.
7. **Watch the [Release](.github/workflows/release.yml) run** on a `cli/v*` tag. It is one run,
   in this order: build every target, publish the GitHub release, then the tap, the cluster
   image, the crate and the plugin's branch, then [Install channels](.github/workflows/install-channels.yml). A
   target that does not build blocks everything after it, the crate included, because
   `cargo publish` is the step that cannot be undone. Install channels runs each documented
   install line on a clean machine and asserts the version it gets. It first waits for the
   crates.io index to list the version, so a red there is a channel and not the lag.
8. **Move the release that `record-compat` compares with.** After a `cli` release is published, set
   `YIDAM_PREVIOUS_VERSION` in `[tasks.record-compat]` of [`mise.toml`](mise.toml) to it, in a pull
   request. Run `mise run record-compat`, and delete each line of `EXPECTED` in
   `yidam/cli/tests/suite/record_compat.rs` that it says no longer holds. Until then the job warns
   on every run. The pull request that prepares the next `cli` release fails if this was missed.

A job that fails is retried with *Re-run failed jobs* on that run, which also re-runs Install
channels. After GitHub stops offering that, dispatch the one workflow: Tap with the tag as its
input, [Publish crates](.github/workflows/publish-crates.yml) on the tag as its ref, or Install
channels. Publish crates refuses a CLI tag that has no GitHub release. The plugin's branch has no
workflow of its own: its job prints the `git push` that moves it, for a person to run.

### Keep a corpus from the release

Other fixtures are rewritten when a format moves. A directory
`yidam/cli/tests/fixtures/corpus-from-v<release>/` is not. It holds a small corpus as that
release's binary wrote it, and what that release's `lint` and `graph-check` said of it. The
suite test `kept_corpus` loads each one on every build. It fails if a recorded finding is no
longer reported, or is reported at a lower severity. A new finding passes. It also fails if a
record beside the nodes is no longer read: a receipt, a phase record, a lock file or a landed
`intersect` record.

Add one for `cli/v1.0.0`, for each later major, and for each release that ships a migration. The
released binary writes it, so do it in a pull request after the release is published:

```sh
release=1.0.0
new=yidam/cli/tests/fixtures/corpus-from-v$release
dl=$(mktemp -d)
gh release download "cli/v$release" --repo rigpai/yidam --dir "$dl" \
  --pattern "yidam-$release-aarch64-apple-darwin.tar.gz*"   # or your host's target
mkdir "$new"
cp yidam/cli/tests/fixtures/corpus-from-v0.39.0/recipe.sh "$new/"
"$new/recipe.sh" "$dl/yidam-$release-aarch64-apple-darwin.tar.gz"
```

The recipe checks the archive against its `.sha256`, then writes the bundle, the findings and
their provenance. Commit all four files. The test finds the directory by its name. If the
release added a file format, extend the copied recipe to write one. Never regenerate an older
directory to make the test pass: a recorded finding that stopped is what it is there to catch.

### Two credentials the release needs

`CARGO_REGISTRY_TOKEN` publishes both crates. `HOMEBREW_TAP_TOKEN` is a fine-grained PAT
with *Contents: read and write* on `rigpai/homebrew-tap` — a second repository, which
this one's `GITHUB_TOKEN` cannot reach. `vars.HOMEBREW_TAP_REPO` overrides the destination
if the tap moves.

Missing either one, the release still publishes everything else and goes red at the one job.
That is on purpose — a skip would leave a channel stale with nothing anywhere red — but red
is not the same as fixed, and on `cli/v0.2.1` the tap served the previous release in
between. `release.sh` now asks about the tap token *before* the tag, which is the only point
at which the answer can still change anything.

If a tap push does fail, no re-tag is needed:
[Tap](.github/workflows/tap.yml) is dispatchable with a release tag, and renders the formula
from that release's own `SHA256SUMS`. It refuses a tag that is not the latest release, since
the tap serves one formula and an older one is a downgrade.

Never bump a layer as a side effect of another layer's release. Each bump is an
intentional signal to downstream consumers.
