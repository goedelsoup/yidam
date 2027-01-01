# Contributing

yidam is a template and a toolchain, not an application. The thing being maintained is the
model a derived repository inherits, the CLI that keeps it honest, and the harness that proves
a bootstrap still works. That shapes what a good change looks like here.

## Get set up

```sh
git clone https://github.com/rigpai/yidam
cd yidam
mise install          # provisions rust, python, uv, node
mise run yidam-build  # installs the full-feature binary into .local/bin
mise tasks            # everything available
```

[mise](https://mise.jdx.dev) manages both toolchains and tasks. Rust is pinned once, in the
root `rust-toolchain.toml`. mise reads it, and so does a bare `cargo` through rustup.

`yidam-build` is `--features full` deliberately: working on the CLI means being able to run
`index build`, the semantic retrieval path, and the sqlite/rdf exports. That is why `mise
install` provisions what it does, and why it is the *maintainer's* setup rather than the
one [Installation](installation.md) describes.

It installs to `.local/bin`, which `mise.toml` puts first on `PATH`, so every task below runs
the binary built from this tree. That is per-repository on purpose — a per-machine install
location meant building here clobbered every derived repo's pinned binary, and building in one
of those clobbered this.

### On Windows

Set two things **before** you clone, as CI and the release build do:

```sh
git config --global core.symlinks true
git config --global core.autocrlf false
```

Windows must also let you create symlinks. Turn on Developer Mode, or clone from an elevated
shell ([Git for Windows on symbolic links](https://gitforwindows.org/symbolic-links.html)).

Five entries under `yidam/cli/` are symlinks, so that `cargo package` picks up files from outside
the crate: `design`, `example-corpora`, `mcp-contract.json`, `plugin-skills` and `policy`.
Without `core.symlinks`, Git writes each as a small text file holding a path. The crate then does
not compile, and `build.rs` reports that `design/tokens.css` is unreadable. With `core.autocrlf`
on, the files compiled into the binary carry CRLF, and its scaffolds differ from every other
build's.

To check a clone you already have, run `git config core.symlinks`. If it prints `false`, set it
in that clone and check the five out again:

```sh
git config core.symlinks true
git checkout -- yidam/cli/design yidam/cli/example-corpora yidam/cli/mcp-contract.json yidam/cli/plugin-skills yidam/cli/policy
```

If `core.autocrlf` was on, clone again instead.

CI builds only the keyword feature set on Windows, and runs a few of the suite's tests there. Some
`mise` tasks [do not run on Windows](installation.md#windows). For the full setup above, use WSL.

## Before you push

```sh
mise run ci
```

This runs the task behind each pull-request job in `.github/workflows/ci.yml`: the harness,
the CLI, the domain crates and their parity tests, the extension, the editor surface and its
lint self-test, the SDK parity suite, the design lint, the supply-chain gate, the scaling bench,
the feature-gated compile check and the feature-gated tests. A gate fails when a pull-request job is missing from it.
**Check it by exit code**, not by reading the output: a task that fails mid-pipeline still
prints a lot of green.

Six jobs are left out because mise does not install what they need. `verify` needs Lean and
Dafny, `semver` needs the published crate, `receipt-compat` and `record-compat` need a released CLI,
`cross` needs a cross-linker and `quality` needs the other jobs' CI artifacts. The npm-backed tasks
install their packages on first run, so nothing has to be installed by hand.

Run `mise run record-compat` after a change to a file yidam commits. It downloads the last released
CLI, and each of the two binaries reads and rewrites every record the other wrote. It fails where
one is lost, or where the release now refuses a file it used to read. If you meant that, add a line
to `EXPECTED` in `yidam/cli/tests/suite/record_compat.rs` that says why. A new committed file format
needs an entry in the same test.

`mise run ci` is the wrong size between two edits. `mise run ci-fast` is the smaller pass:
format, lint and tests for the harness, the CLI and the domain crates. For the CLI suite alone,
with an optional filter:

```sh
mise run test-cli                 # the whole CLI suite
mise run test-cli rename_         # only the tests whose name contains this
```

Anything after the task name reaches `cargo nextest`. The command itself is `ci-cli`'s own,
held to it by a gate, so a filtered run is the gate on a subset.

A change to a parser the [threat model](threat-model.md#parsers) names is worth a minute of
fuzzing, which no pull-request job does:

```sh
FUZZ_SECONDS=60 mise run fuzz query   # one target; with no name, all of them
```

A failing input goes in `yidam/cli/fuzz/seeds/<target>/` with its fix, and every later run of the
suite replays it.

CI runs `ci-cli-cov`, not `ci-cli`: the same steps, with the test run measured for coverage
instead of run twice. A gate holds the two equal, so `mise run ci` is still the gate you get.

One thing `mise run ci` does *not* cover, and it has bitten:

```sh
mise run docs-build   # the docs site — an unlisted page fails the build
```

CI runs those tasks as parallel jobs on every PR, plus the five left out above. A pull request also compiles
the feature-gated code: `ci (cli · feature check)` runs the three clippy lines `ci-cli-full`
runs: over the default set without `vector-read`, over `--all-features` and over
`--no-default-features --features reports`.

In parallel, `ci (cli · individual features)` runs Clippy on each remaining feature
in isolation. It reads the feature list from Cargo metadata. Run `mise run check-features`
to reproduce both sets of Clippy checks locally. The same job then runs `test-lib-no-features`,
the library's unit tests with no feature on.

The feature check job also builds the test targets of the first two combinations and runs
the tests that only those builds run. Those are the tests behind a `#[cfg(feature ...)]`, or ignored by a
`cfg_attr(feature ...)`, on themselves or on a module they are in. The tasks are
`test-features-without-vector-read` and `test-features-all-features`. Each runs a filter
committed under `yidam/cli/tests/goldens/feature-tests/`, and a gate derives that filter from
the attributes. When you add, remove or re-gate such a test, that gate fails until you
regenerate the filter:

```sh
UPDATE_GOLDENS=1 cargo test --manifest-path yidam/cli/Cargo.toml --test gates feature_tests::
```

A test whose behaviour changes through a `cfg!` in its body is not selected. Neither is the
`reports` build, where some tests outside the library fail on purpose. **The rest of the full-feature test run is on
`main` and weekly, not on PRs.** When a merge queue is on, each queue entry runs it too. The
ruleset requires `ci (cli · full features)`, so its failure holds an entry back. On a pull
request that job is skipped, and GitHub counts a skipped job as passed: a green pull request has
not run it.

So run `mise run check-features` and both `test-features-*` tasks before you push a change
behind a feature, `vector-read` included. Its `#[cfg(not(...))]` arms compile only there now.
Prefer taking gated facts as arguments, so the logic around them stays testable from every
build.

That job also runs the only tests that bound what a command costs at thousands of nodes, in
`yidam/cli/tests/suite/scale_journey.rs`. Before you merge a change to how the corpus is loaded,
run the job on your branch. That means a change under `yidam/cli/src/`, to `corpus/`, `walk.rs`,
`cmd/lint/`, `cmd/status.rs`, `cmd/regen.rs` or `cmd/regen/`. Push the branch, then:

```sh
gh workflow run ci.yml --ref <branch>
gh run list --workflow ci.yml --event workflow_dispatch   # the run's id
gh run view <run-id> --log | grep "cost over"             # once it has finished
```

It takes about 25 minutes, and longer when runners are busy. The dispatch cannot start that job
alone: it runs about twenty, most of them the ones your pull request already ran. Leave the `mutants`
input off, because it adds up to three hours. Quote the five "cost over `status`, in CPU" lines in
the pull request. A failed journey prints its line too, and names every bound it missed.

## What a change needs

**Every behaviour change needs a test.** Prefer testing library functions directly; use the
integration tests only for end-to-end CLI behaviour.

**Prefer discovering a set over listing one.** A hardcoded file list in a guard test stops
covering new files without ever going red. Where a test asserts something about "all the X",
find the X's rather than naming them.

**Break a new guard on purpose before trusting it green.** A file-scanning test that looks at
nothing passes.

**Run what you cite.** An RFC or a doc page that quotes code accurately can still contradict it;
if a page contains an example, run the example.

## Commit messages

This repository is bound by the same commit vocabulary a derived corpus is — the distinction
between an **epistemic** commit (what is known changed; the message is testimony) and an
**operational** one (the pipeline advanced) is enforced by `yidam lint --commits`.

```sh
yidam vocabulary                      # the closed list, with reasoning
yidam vocabulary --check "fix(cli): …" # check a subject before the commit exists; exits 1 here
yidam lint --commits --range main..HEAD
```

A subject line here is one verb from that list, alone and with no `(scope)`, then a colon and a
clause naming the actual defect or change, not a summary of the diff. `git log` is the best guide.

## Repository layout

| Path | What it is |
|---|---|
| `yidam/prelude/` | The inherited model — the only directory a derived repo vendors |
| `yidam/cli/` | The `yidam` binary |
| `yidam/editors/` | LSP notes and the VS Code extension |
| `yidam/design/` | A copy of the design system, from [rigpai/design](https://github.com/rigpai/design) |
| `yidam/tests/` | Bootstrap harness, scenarios, rubric, judge |
| `yidam/web/docs/` | This site |
| `sadhana/` | The scaffold copied into derived repos |
| `samudaya/` | The seed layer, consumed at genesis |
| `docs/` | Documentation for yidam itself — the source of this site |
| `examples/` | Worked corpora, gated by CI |

Three layers meet in a derived repo with three different lifetimes: `yidam/` is vendored and
re-vendored, `sadhana/` becomes the repo's own content at genesis, `samudaya/` is consumed and
deleted. Changing one is not the same kind of act as changing another.

## Where a change goes

**Changing the model** — the node model, the graph invariants, conduct norms — is a change to
`yidam/prelude/`, and every derived repository inherits it at its next re-vendor. That is the
highest-consequence directory in the repository.

**Changing behaviour** belongs in `yidam/cli/`, and the SDK boundary matters: the CLI consumes
the Rust prelude implementation as `yidam-core` rather than re-implementing the
parse-and-classify surface, so drift between the tool and the model becomes a test failure
instead of a mystery.

**A default is a claim about every corpus at once.** The recurring lesson here is that a number
compiled into the binary is one repository's judgement arriving as a build failure in another
that never agreed to it. Where a threshold is genuinely a corpus's own business, it belongs in
[`.yidam/config.toml`](configuration.md) with the argument for it, absent-means-off.

**Changing the design system** — a token, a component, a logo — happens in
[rigpai/design](https://github.com/rigpai/design), not here. `yidam/design/`, the docs logo files and
the VS Code icons are a copy of one of its releases. A gate fails when a copied file differs from
`yidam/design.lock`. When your change is in a release, bring it here and commit the diff:

```sh
mise run design-update 0.1.0
```

## Adding a `migrate` operation

An operation is a type that implements `Migration`, in `yidam/cli/src/cmd/migrate_op.rs`. The
trait has no default for anything an operation can get wrong, so the compiler asks for each:

| What | Where | Held by |
|---|---|---|
| A variant of `Operation` and of `MigrateCommand`, and the `From` arm between them | `cmd/migrate.rs` | The compiler |
| The type that performs it | `Operation::op`, one match with every variant named | The compiler |
| Its name | A variant of `Kind`, and `Kind::as_str` | The compiler |
| `summary`, `changes_a_class`, `restructures`, `plan` | The `Migration` impl | The compiler |
| `goal_changes`: what a goal's query may name of it | The impl. Answer `vec![]` only for one that changes nothing a query can ask for | The compiler |
| `counted`: what the commit subject counts | The impl. `Counted::edits` only where the unit of work is an edit | The compiler |
| `apply`: every write | The impl. `write_edits` only where each edit is `(file, line, from, to)` | The compiler |
| `render`: the report as prose | The impl, and its arm in `render_migrate` | The compiler |
| `lifts`: the one-time lifts it carries | The impl, and `LIFTS` in `cmd/migrate_lifts.rs` | The compiler, and the test `the_table_is_what_the_operations_say_they_carry` |
| The module | `cmd/mod.rs` | The compiler |
| The row in the command table | [`docs/cli-reference.md`](cli-reference.md) | `command_roster.rs`, for the parent `migrate` row |
| Its usage and flags on that page | The `migrate` block. `UPDATE_GOLDENS=1 cargo test --test suite cli_reference::` writes it from clap | `cli_reference.rs` |
| The row in the `migrate` subcommands table, and its paragraph | [`docs/cli-reference.md`](cli-reference.md#migrate-subcommands) | Nobody. Write it |
| A sample of it | `sample` in `cmd/migrate_lifts.rs`'s tests | The compiler |

`--dry-run` is "plan, and skip `apply`". Put every filesystem write in `apply` and it holds.

**A one-time lift says so.** If the operation moves a corpus off a shape an old release wrote, add
a `Lift` to `cmd/migrate_lifts.rs` with the release that will first carry it, and return it from
`lifts`. It is removed twelve minor releases later. A test fails when that release arrives and the
lift is still there, and its message says what to delete and what to record.
[Versioning](versioning.md) states the rule.

## The SDKs and parity

`yidam/sdks/` implements the prelude model three times — Rust (the reference),
TypeScript, and Python — held to the same TOML fixtures.

```sh
mise run parity          # cross-language parity for the SDK functions
mise run domain-parity   # the domain calculators in yidam/domains/
mise run embed-parity    # embedding reproducibility across runtimes
mise run verify          # Dafny specs and Lean 4 proofs (dafny + lake installed separately)
```

A change to one implementation that is not made in the others is a parity failure, which is the
point.

## The editor extension

```sh
mise run ext-dev       # compile, stage a fixture, open an Extension Development Host
mise run ext-fixture   # rebuild the staged fixture
mise run ext-package -- dist/yidam-vscode.vsix
```

**F5** from the repository root runs the same two steps as its `preLaunchTask`. The workspace it
opens is a staged copy of the reports fixture — the extension activates on `.yidam.toml` or
`.yidam/**`, and this repository is not a derived repository, so launching against the repo root
would activate nothing.

Tests need no editor:

```sh
cd yidam/editors/vscode && npm run test:unit
```

Hold the line from [RFC-0016](rfcs/0016-editor-surface.md): **TypeScript computes affordances,
the CLI computes verdicts.** A TypeScript re-implementation of a check is the drift the whole
RFC set exists to close.

## Proposing a design

Substantial changes get an RFC in [`docs/rfcs/`](rfcs/README.md) before they become behaviour —
a proposal held open for review, written in the same register as the rest of `docs/`: precise,
evidenced, and honest about what is not yet settled.

The set has a through-line worth reading before adding to it: yidam's parity surface used to
certify that three SDKs parse *Markdown* identically while the products a consumer actually
depends on drifted freely. The RFCs move the contract boundary to where integration happens.

## Documentation

This site is built from `docs/` at the repository root by an Astro/Starlight project in
`yidam/web/docs/`.

```sh
mise run docs-dev     # http://localhost:4321/docs/
mise run docs-build   # what CI runs
```

**A new page needs a sidebar entry in `yidam/web/docs/astro.config.mjs` or the build fails.**
That is deliberate and runs in both directions: Starlight would otherwise render a page nobody
can reach, and a sidebar entry naming a page that no longer exists is a dead link. The check
names the file and tells you which side is wrong.

`docs/README.md` is deliberately not published — the sidebar is the site's contents table, and
publishing the file would ship a second copy that goes stale the first time the two disagree.

### Prepare an upgrade note

Write a note when a working setup will behave differently after an upgrade.
Name the affected version or configuration, describe the symptom and give the repair.
A new feature needs a note only if it changes existing behavior.

Save each note as `<issue>-<slug>.md` in [`.changes/upgrading/`](https://github.com/rigpai/yidam/tree/main/.changes/upgrading).
Start with a `###` heading. Leave the release number out until the maintainer chooses the tag.

At release time, run `mise run file-upgrade-notes <tag>` and review the diff.
The task files pending notes under the tag in [Upgrade notes](upgrading.md), newest issue first.
It archives older sections by version range. Commit the result before running `release.sh`, which refuses unfiled notes.
The release workflow includes the new section in the published release.

## Secrets and variables the workflows read

A fork or a fresh clone needs these set under *Settings → Secrets and variables → Actions* before
the jobs below can ship. Each secret is exported under its own name, except where the tool reading
it fixes another. `GH_TOKEN` is the one name for the GitHub token: `${{ github.token }}`, which
every run has and nothing to configure.

| Secret or variable | Read by | If it is missing |
| --- | --- | --- |
| `secrets.CARGO_REGISTRY_TOKEN` | `publish-crates.yml`, job `publish`, called from `release.yml` on a `cli/v*` tag | The job fails and names the crate it did not publish. Add the secret and re-run the job; no re-tag. |
| `secrets.HOMEBREW_TAP_TOKEN` | `tap.yml`, job `tap`, called from `release.yml` | The job fails with the PAT to create (Contents: read and write on the tap repository). Dispatch the Tap workflow with the tag; no re-tag. |
| `vars.HOMEBREW_TAP_REPO` | `tap.yml`, job `tap` | Optional. The tap repository defaults to `rigpai/homebrew-tap`. |
| `secrets.NPM_TOKEN` | `edit.yml`, job `publish`, exported as `NODE_AUTH_TOKEN` | The job fails and `@goedelsoup/yidam-edit` is not published. Re-run it. `setup-node` reads `NODE_AUTH_TOKEN`, which is why that name stays. |
| `secrets.OVSX_PAT` | `editor.yml`, job `publish`, step Open VSX | The step fails; Open VSX is a delivered channel. Re-run the job. |
| `secrets.VSCE_PAT` | `editor.yml`, job `publish`, step VS Code Marketplace | A notice and a pass. The Marketplace is not a delivered channel yet. |
| `secrets.YIDAM_VAULT_DEFAULT_ACCESS_KEY_ID`, `secrets.YIDAM_VAULT_DEFAULT_SECRET_ACCESS_KEY` | The derived-repository `index.yml` (from `sadhana/`), step Store the index | The upload to the vault fails. A dry run does not need them. |

`MISE_GITHUB_TOKEN` in `install-channels.yml` is the name mise reads, and `repo-token` in
`sadhana/github/workflows/index.yml` is the input name of `arduino/setup-protoc`; both carry
`github.token`.

## Reporting a problem

Use [Troubleshooting](troubleshooting.md#still-stuck) to choose the issue template for a first run or a derived repository.
Include the CLI version and relevant diagnostic rows. Remove private paths, credentials and corpus content.
For security problems, follow the [private reporting instructions](https://github.com/rigpai/yidam/security/policy).

Discussions are off. Issues and their templates are the one support surface a single
maintainer can keep, so there is no second place to watch. A code of conduct and a support
commitment stay out of scope, as #231 and #420 set them.
