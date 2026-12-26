# Contributing

yidam is a template and a toolchain, not an application. The thing being maintained is the
model a derived repository inherits, the CLI that keeps it honest, and the harness that proves
a bootstrap still works. That shapes what a good change looks like here.

## Get set up

```sh
git clone https://github.com/goedelsoup/yidam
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

Five jobs are left out because mise does not install what they need. `verify` needs Lean and
Dafny, `semver` needs the published crate, `receipt-compat` needs the last release,
`cross` needs a cross-linker and `quality` needs the other jobs' artifacts. `mark-guard` is
left out of the design job because it needs `rsvg-convert`. The npm-backed tasks install their
packages on first run, so nothing has to be installed by hand.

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

The same job then builds the test targets of the first two and runs the tests that only those
builds run. Those are the tests behind a `#[cfg(feature ...)]`, or ignored by a
`cfg_attr(feature ...)`, on themselves or on a module they are in. The tasks are
`test-features-without-vector-read` and `test-features-all-features`. Each runs a filter
committed under `yidam/cli/tests/goldens/feature-tests/`, and a gate derives that filter from
the attributes. When you add, remove or re-gate such a test, that gate fails until you
regenerate the filter:

```sh
UPDATE_GOLDENS=1 cargo test --manifest-path yidam/cli/Cargo.toml --test gates feature_tests::
```

A test whose behaviour changes through a `cfg!` in its body is not selected. Neither is the
`reports` build, whose tests fail on purpose. **The rest of the full-feature test run is on
`main` and weekly, not on PRs.** Each merge queue entry runs it too, and `ci (cli · full
features)` is a required check, so a failure there holds the entry back. See [The merge
queue](#the-merge-queue).

So run `mise run check-features` and both `test-features-*` tasks before you push a change
behind a feature, `vector-read` included. Its `#[cfg(not(...))]` arms compile only there now.
Prefer taking gated facts as arguments, so the logic around them stays testable from every
build.

## The merge queue

A pull request's checks run against `main` as it was when they started. Two green pull requests
that each add a line to one hand-kept list, or one that shifts a line another cites, can merge
to a red `main`. The merge queue closes that: an entry is a temporary branch holding `main` plus
the pull request, `ci.yml` runs on it through its `merge_group` trigger, and `main` only moves
to a commit that passed.

The queue is a repository setting, and it is part of the ruleset `Main`. It needs:

| Setting | Value |
|---|---|
| Required status checks | `ci (cli)`, `ci (quality report)`, `ci (cli · full features)` |
| Merge method | Merge commit, as `main`'s history already is |
| Maximum entries to build | 5 |
| Minimum / maximum entries to merge | 1 / 1 |
| Status check timeout | 60 minutes |

A group of 1 tests each entry on its own: a bigger group is faster per merge, and when it fails
it takes the whole group down with it to find which pull request was at fault.

What each required check does on each event:

- `ci (cli)` has no condition and reports on both.
- `ci (quality report)` is `always()` and reports on both. It waits for the full-feature jobs,
  so on a queue entry it reports last.
- `ci (cli · full features)` is skipped on a pull request and runs on a queue entry. GitHub
  counts a skipped job as passing its required check, so a pull request is not held for it.
  The entry is. That is the point: it is the job that reads the whole gated suite, and it
  failed on `main` after green pull requests before the queue existed.

`merge_group` takes no path filter, so every entry runs the whole workflow. The queue does not
replace running `mise run ci` before you push: it keeps a red tree off `main`, and a failed
entry costs a full run to learn what a local run would have said.

Two gates in `yidam/cli/tests/gates/ci_reporting.rs` hold the workflow side:
`the_workflow_runs_for_a_merge_queue` and `every_required_check_reports_on_a_merge_queue_entry`.
`REQUIRED_CHECKS` in that file is a hand copy of the ruleset's list, so a check added to the
ruleset is added there in the same change.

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
mise run docs-dev     # http://localhost:4321/yidam/
mise run docs-build   # what CI runs
```

**A new page needs a sidebar entry in `yidam/web/docs/astro.config.mjs` or the build fails.**
That is deliberate and runs in both directions: Starlight would otherwise render a page nobody
can reach, and a sidebar entry naming a page that no longer exists is a dead link. The check
names the file and tells you which side is wrong.

`docs/README.md` is deliberately not published — the sidebar is the site's contents table, and
publishing the file would ship a second copy that goes stale the first time the two disagree.

## Secrets and variables the workflows read

A fork or a fresh clone needs these set under *Settings → Secrets and variables → Actions* before
the jobs below can ship. Each secret is exported under its own name, except where the tool reading
it fixes another. `GH_TOKEN` is the one name for the GitHub token: `${{ github.token }}`, which
every run has and nothing to configure.

| Secret or variable | Read by | If it is missing |
| --- | --- | --- |
| `secrets.CARGO_REGISTRY_TOKEN` | `publish-crates.yml`, job `publish`, called from `release.yml` on a `cli/v*` tag | The job fails and names the crate it did not publish. Add the secret and re-run the job; no re-tag. |
| `secrets.HOMEBREW_TAP_TOKEN` | `tap.yml`, job `tap`, called from `release.yml` | The job fails with the PAT to create (Contents: read and write on the tap repository). Dispatch the Tap workflow with the tag; no re-tag. |
| `vars.HOMEBREW_TAP_REPO` | `tap.yml`, job `tap` | Optional. The tap repository defaults to `goedelsoup/homebrew-tap`. |
| `secrets.NPM_TOKEN` | `edit.yml`, job `publish`, exported as `NODE_AUTH_TOKEN` | The job fails and `@goedelsoup/yidam-edit` is not published. Re-run it. `setup-node` reads `NODE_AUTH_TOKEN`, which is why that name stays. |
| `secrets.OVSX_PAT` | `editor.yml`, job `publish`, step Open VSX | The step fails; Open VSX is a delivered channel. Re-run the job. |
| `secrets.VSCE_PAT` | `editor.yml`, job `publish`, step VS Code Marketplace | A notice and a pass. The Marketplace is not a delivered channel yet. |
| `secrets.YIDAM_VAULT_DEFAULT_ACCESS_KEY_ID`, `secrets.YIDAM_VAULT_DEFAULT_SECRET_ACCESS_KEY` | The derived-repository `index.yml` (from `sadhana/`), step Store the index | The upload to the vault fails. A dry run does not need them. |

`MISE_GITHUB_TOKEN` in `install-channels.yml` is the name mise reads, and `repo-token` in
`sadhana/github/workflows/index.yml` is the input name of `arduino/setup-protoc`; both carry
`github.token`.

## Reporting a problem

[Issues](https://github.com/goedelsoup/yidam/issues). For anything about a specific repository's
behaviour, `yidam doctor` and `yidam --version` between them answer most of the first round of
questions — see [Troubleshooting](troubleshooting.md).

A first run that did not work has its own issue template, which asks for the install channel
and the output of `yidam --version` and `yidam doctor`. A vulnerability goes through GitHub's
private vulnerability reporting, as [SECURITY.md](https://github.com/goedelsoup/yidam/blob/main/.github/SECURITY.md)
says, not the tracker.

Discussions are off. Issues and their templates are the one support surface a single
maintainer can keep, so there is no second place to watch. A code of conduct and a support
commitment stay out of scope, as #231 and #420 set them.
