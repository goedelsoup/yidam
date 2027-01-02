# CLI reference

Run `yidam --help` for common commands or `yidam --help-all` for every command in your build.
Use `yidam <command> --help` to check flags. A `*` marks commands that can write repository files.

<!-- Each block between `GENERATED: yidam usage` and `/GENERATED` is written from the clap
     definitions by `UPDATE_GOLDENS=1 cargo test --test suite cli_reference::` in yidam/cli. To change
     one, edit the flag's doc comment under yidam/cli/src and run that. The prose around a block is
     written by hand. -->

| Task | Commands and options |
|---|---|
| Start or extend a graph | [`init`, `clone` and `overlay`](#deriving-and-maintaining-a-repository) · [Import notes](#import-notes) |
| Check a change | [`doctor`, `graph-check` and `lint`](#checks-and-gates) · [CI checks](#the-gates-from-any-ci) · [Exit codes](#exit-codes) |
| Find a node | [Search by text](#retrieval-and-the-corpora-it-can-reach) · [Query by relationship](#the-query-language) · [Inspect dependencies](#what-rests-on-a-node) |
| Review edits | [`diff`, `log` and `rename`](#the-corpus-and-its-history) · [Review agent drafts](#reviewing-what-propose-drafted) · [Migrate a class](#migrate-subcommands) |
| Maintain a repository | [Check outstanding work](#the-practice) · [Refresh README blocks](#readme-blocks) · [Rebuild the search index](#index-and-embeddings) |
| Work with sources | [Catalog checks](#what-lint-holds-a-catalog-entry-to) · [Source packs](#source-packs) · [Artifact storage](#artifacts) |
| Share a graph | [Export formats](#export) · [MCP and editor servers](#serving-the-domain-computer) · [Install dependencies](#tonpa-subcommands) |

[Follow a query from the CLI to the files it reads](inside-a-query.md) for a worked example.

## Command conventions

**Available features.** Run `yidam --version` to see the features in your binary.
[Compare builds](installation.md#check-which-build-you-have) if a command is missing. The label *(no flags)* means the command takes no options.

**Output.** Most commands print text by default. For scripts, use `--format json` and the [report contract](rfcs/0001-report-contract.md).
Text can change between releases. The first line of `yidam --version` keeps the form `yidam <version> (<commit>) [<features>]`.

**Repository selection.** Reports use `--root <DIR>` first, then [`YIDAM_ROOT`](configuration.md#corpus-and-runtime), then the current Git repository.
Check the `root` field in a JSON report to see which directory yidam selected.

- With `--root` or `YIDAM_ROOT`, yidam searches the named directory and its parents for the nearest `.yidam/`. It fails if it finds none.
- With neither set, yidam uses `git rev-parse --show-toplevel`. Outside Git, it uses the current directory. Reports warn on stderr if the root lacks a graph. Gates refuse to run there.
- Generators and builds that write under `.yidam/` can also accept `--root`. Commands that create commits or derive repositories use the current repository and ignore `YIDAM_ROOT`.
- `vault push --commit` refuses `--root`. Check the command’s help before pointing a write at another directory.

## Exit codes

Every command exits with one of these. This table is the only copy of it
([RFC-0001](rfcs/0001-report-contract.md)).

| Code | Meaning |
|---|---|
| `0` | The command ran, and any gate passed |
| `1` | A gate ran and the repository failed it. The report says why |
| `2` | The command could not run: a usage error, a file that does not load, any other error |

So a CI step that reads 2 has no complete verdict, and usually a broken install or setup.
`gates run` can hold both: it exits 2 where any gate could not run, and still names each gate that
failed. The code does not depend on `--format`. A panic exits 101 and is a defect in `yidam`.

Some commands that are not gates also answer no, and exit 1:

- `query`, `retrieve`, `count`, `estimate`, `pack` and `neighbors` print a report of what they
  refused. The query names a class this corpus does not declare, for example.
- `rename`, `migrate`, `dispatch`, `import notes`, `source import` and `catalog fetch` print a
  report of what they refused.
- `vault path` exits 1 where the cache does not hold the artifact.
- `phase settle --merge` and `propose accept` exit 1 where their check of the repository fails.
- A command that publishes exits 1 where `.yidam/private-paths` covers what it would send. A plain
  `vault push` is the exception. It skips a catalog artifact it refuses, and exits 0.

Some codes depend on what the command was asked:

- `doctor` exits 1 on a config that does not load. The setup is what it checks, so that is its
  finding.
- `source check` exits 1 on a pack that does not parse, for the same reason.
- `intersect` exits 1 where a binding names a node, class, property, relationship, role or norm that
  is gone. The repository has to fix the binding. One that does not parse exits 2, and so does one
  whose `[[precedence]]` entries form a circle.
- `intersect run` exits 1 on a `violated` verdict only where the binding sets `fail_on_violated`.
  Other verdicts exit 1 too: a rule that failed, or a name that is gone. Some print no report.
  So exit 1 is a violation only where stdout parses as JSON and `violations` is not empty.
  With `--land` the record is committed before that exit. `intersect run x --land && git push`
  then never pushes it.
- `serve --lsp` exits 1 where its client sends `exit` with no `shutdown` first, as the LSP
  specification asks. A `shutdown` it refused does not count. It exits 2 on
  [input it cannot read on from](editor-setup.md#what-a-client-gets-for-input-it-got-wrong).
- `show` and `signal` exit 2 on a name they do not know, because they print no report.
  `neighbors` prints one that says it refused, and exits 1.

---

## Stability

Every command, flag, config key and environment variable is `stable` or `experimental`. One that
no table here lists is `stable`.

A config key is a key of one of these files:

- `.yidam/config.toml`, `tonpa.toml`, `capabilities.toml` and `authorship.yml`
- a binding or a collation, `.yidam/intersections/<name>.toml`
- a role's `role.toml`, and its fixtures
- a gather, `.yidam/gathers/<name>.toml`
- a dispatch declaration, `.yidam/sangha/dispatch/<name>.toml`
- a warehouse feed, `.yidam/warehouse/feeds/<feed>.yml`
- a source pack's `pack.toml`
- `corpus.toml` and `universal.yml` under `.yidam/corpus/`
- `questions.yml` and `goals.yml` under `.yidam/bench/`
- the `kuten` and `revision` keys of `.yidam/decisions/kuten.yml`
- the file that `serve --oauth` names

These other kinds of file have no tier, and no rule below covers their keys:

- class files (`.ont.yml`) and nodes
- the frontmatter of any Markdown file
- decision records, `.yidam/decisions/*.yml`, apart from the two keys above
- `.yidam/lint-baseline.yml`
- the YAML files under `[derive] paths` that [`derive check`](#derive) reads
- the files a calculator writes under `.yidam/computed/`
- a kuten's profile and `.yidam.toml`

| Tier | What a release may do to it |
|---|---|
| `stable` | A minor release only adds to it. It leaves at a major release, and one release before that ships it as deprecated |
| `experimental` | Any minor release may change or remove it, with an [upgrade note](upgrading.md) |

A command's tier covers its subcommands, its flags and its report. The rules bind the releases after
`cli/v1.0.0`. That release may itself drop a stable name with no notice.
[Versioning](versioning.md#a-stable-name-leaves-at-a-major-release) has the details.

`--help` marks each listed command and flag. `--help-all` puts the experimental commands in a group
of their own. Using a deprecated name prints one line on stderr. It gives the release the name
leaves in, and the name to use instead. The name works until that release.

A stable name can also become experimental at a major release. A release before that prints one line
on stderr when the name is used, and `--help` marks it. The name stays, and it is stable until the
release the line gives. In the table below, its tier reads `stable` until that release.

The line for an environment variable or a config key can repeat where a command runs `yidam` again.
`gates run` does that for each gate, and `--staged` does it once. `intersect diff` reads a binding at
two commits, and prints the line where either sets the key.

Using an experimental name prints nothing. These are the names that are experimental or have a
notice:

| Surface | Kind | Tier | Leaves in | Use instead |
|---|---|---|---|---|
| `scopes_supported` | oauth key | `experimental` | | |
| `config` | dispatch key | `experimental` | | |
| `model` | dispatch key | `experimental` | | |
| `pass_env` | dispatch key | `experimental` | | |
| `reads` | dispatch key | `experimental` | | |
| `run` | dispatch key | `experimental` | | |
| `version` | dispatch key | `experimental` | | |
| `serve --announce` | flag | `experimental` | | |
| `serve --no-announce` | flag | `experimental` | | |
| `serve --list` | flag | `experimental` | | |
| `serve --format` | flag | `experimental` | | |
| `serve.announce` | config key | `experimental` | | |
| `YIDAM_SERVE_ANNOUNCE` | environment variable | `experimental` | | |
| `YIDAM_ANNOUNCE_DIR` | environment variable | `experimental` | | |
| `tonpa split` | command | `experimental` | | |

So every key of a dispatch declaration is experimental, and one key of the file that `serve --oauth`
names. `yidam dispatch` and the `--oauth` flag are themselves `stable`.

Everything that [announces a running server](mcp-server.md#finding-a-running-server) is
experimental too: four flags of `serve`, one config key and two variables.

One command is experimental: [`tonpa split`](#tonpa-split), with its flags and its report. The
design it reports for is only partly built, and the report may change with it.

---

## Checks and gates

Read-only, and they [exit 1](#exit-codes) on a problem — which is what makes them usable as CI steps.

| Command | What it answers |
|---|---|
| `doctor` | Is this setup sound? One verdict per check, and a remedy where something is owed. `--strict` makes warnings fail. `--only <id>` reports only that check. `--remote` also asks which key exchange each S3 vault negotiates, the one question that opens a connection. See [Troubleshooting](troubleshooting.md) |
| `graph-check` | The graph gate: orphans, broken links, links that leave the corpus, missing labels. `--staged` checks the index instead of the working tree. `--format` as [`lint`](#findings-on-a-pull-request) |
| `lint` | Check for errors outside the [lint baseline](vocabulary.md#checks-and-revisions) |
| `index verify` | Does an embedding provider reproduce this index's contract? `--remote` reads the contract from the vector index `[index.remote]` declares |
| `gates run` | Every gate a derived repository inherits, in one command for any CI. See [below](#the-gates-from-any-ci) |
| `samudaya-audit` | Inspect and validate `samudaya/` seed files *(no flags)*. A constitutional augmentation with no `.rego` rule, or a rule with no cases, is a note and not a problem |
| `derive check` | Does each argument under `[derive] paths` hold to the corpus it cites? See [below](#derive) |

Each command's usage, arguments and flags are written from its `--help`:

<!-- GENERATED: yidam usage group: Checks and gates -->
`yidam derive [OPTIONS] <COMMAND>`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam derive check [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--format <FORMAT>` | Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam doctor [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--strict` | Treat warnings as failures. For a CI job that wants the strictest reading |
| `--only <ID>` | Report only this check, by its id. Repeat to name more than one |
| `--remote` | Also ask the questions that open a connection: the key exchange each `s3://` vault negotiates. Without it `doctor` makes no network call |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam graph-check [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--staged` | Check the tree the next commit would hold — the index — not the working tree. Needs a commit at HEAD |
| `--format <FORMAT>` | Output format. `github` and `sarif` put each finding where a pull request shows it; `json` is the machine-readable report contract (RFC-0016). Values: `text` (Human-readable prose), `json` (The machine-readable report contract (RFC-0016)), `github` (One line per finding for the job log, then a GitHub Actions annotation for each), `sarif` (SARIF 2.1.0, for a code-scanning upload). Default: `text` |

`yidam samudaya-audit [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
<!-- /GENERATED -->

`lint` carries the most flags of any command, because it is the one with a ratchet:

<!-- GENERATED: yidam usage lint -->
`yidam lint [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--warn` | Report findings but always exit 0 |
| `--explain` | Print each check's rationale alongside its findings |
| `--commits` | Also check the git log against the commit vocabulary in GRAPH.md |
| `--range <RANGE>` | Restrict --commits to a revision range (e.g. main..HEAD). One that names no commit here is refused |
| `--bless` | Rewrite .yidam/lint-baseline.yml from this run instead of gating on it |
| `--init-baseline` | Write .yidam/lint-baseline.yml only if it does not exist, then exit. Safe to run unconditionally — this is the adoption path, called by `mise run yidam-vendor-update` |
| `--staged` | Check the tree the next commit would hold — the index — not the working tree. Needs a commit at HEAD |
| `--fix` | Make the repairs with exactly one correct edit, then lint again. Never writes the baseline |
| `--dry-run` | With --fix, print the edits as a diff and write nothing |
| `--resolve` | Merge both sides of a .yidam/lint-baseline.yml in conflict, then lint. Keeps every `since` and `note`, and stages nothing |
| `--format <FORMAT>` | Output format. `github` and `sarif` put each finding where a pull request shows it; `json` is the machine-readable report contract (RFC-0016). Values: `text` (Human-readable prose), `json` (The machine-readable report contract (RFC-0016)), `github` (One line per finding for the job log, then a GitHub Actions annotation for each), `sarif` (SARIF 2.1.0, for a code-scanning upload). Default: `text` |
<!-- /GENERATED -->

`--commits` checks against the [commit vocabulary](what-yidam-is.md#two-kinds-of-commits-and-no-others).
`graph-check` takes the same four `--format` values. See [below](#findings-on-a-pull-request).

**`--staged` checks what a commit would hold** ([RFC-0070](rfcs/0070-a-gate-reads-the-staged-tree.md)).
`graph-check`, `lint` and `regen --check` each take it. The index is checked out over a scratch
worktree of HEAD, and the gate runs there. Unstaged edits and untracked files are left out.
History checks still read the repository's history. The report names the repository, not the
scratch tree, and the scratch tree is removed before the command exits. It needs a commit at
HEAD, the corpus in the index, and no unmerged paths there.

Each of these exits 2 and names a step:

- **The corpus is not in the index.** It is unstaged, ignored or deleted, or it is a link to files that
  are not staged.
- **A link in the corpus leads out of the commit.** An absolute link does, even one into this working
  tree. The commit holds the link alone.
- **A submodule that the gate reads could not be read whole** at the commit in the index. For all three
  gates that is one that holds `.yidam` or `.yidam/corpus`, or a part of the corpus. `lint` also reads `catalog`, `decisions`,
  `sangha` and `skills`, and `regen --check` reads what its blocks list. Nothing is fetched.

Any other link that leads out, or submodule that cannot be read, is a warning. The gate runs without it.
[RFC-0070 §2.1](rfcs/0070-a-gate-reads-the-staged-tree.md) has the whole rule.
`lint --staged` takes no `--commits`, `--bless` or `--init-baseline`.

**`--fix` makes only the edits that leave no choice** ([#2539](https://github.com/rigpai/yidam/issues/2539)).
None of them changes what the corpus claims. Eleven checks attach one:

| Check | The edit | When |
|---|---|---|
| `dead-line-citation`, `slid-line-citation`, `citation-label-not-cited` | Moves the `#L` range, and the label's copy of it | The quoted or named passage is in one place, and the citation is exactly as wide |
| `property-type` | Adds or removes the quotes | The other spelling says the same thing and has the declared type |
| `broken-prose-link` | Spells the path from the file | The path resolves from the repository root, and its first directory is not beside the file |
| `catalog-pin-abbreviated` | Writes all 40 digits | The abbreviation names one commit |
| `dangling-edge`, `broken-prose-link`, `local-citation-unresolved`, `reference-unresolved`, `question-cite-unresolved`, `goal-node-missing` | Writes the node's present name | Exactly one node has the missing path in its `moved-from:` |

A finding outside its *when* has no repair, and stays for a person. So does one in a REGEN block, a
declared authorship region, a projected corpus or a domain article. A sangha resolution or position
is a record, so a finding there has none either. `--fix` runs until no
repair is left, so a second run changes nothing. It skips a file that changed while it ran,
and a repair that overlaps another, and names each.

**A reference to a renamed node says where the node is now**
([#3254](https://github.com/rigpai/yidam/issues/3254)). One branch can rename a node while another
links to its old name. Each branch passes, and the merge does not. The finding then ends with
`the node is now at` and the path, and `--fix` writes that name as `rename` would. Nothing resolves
through the old name, so the gate fails until the reference is rewritten.

- **Two nodes that were at the path** give no answer. The finding names neither.
- **Only the last move is followed.** A second rename replaces the `moved-from:` of the first.
- **A record that must stay as written** says where the node went, and is not edited.
- **Where the list already holds the new name**, the finding says so and has no repair.

**It never writes the baseline.** Repairing a baselined finding leaves its entry stale, and a stale
entry fails the gate. `--fix` lists those entries. Remove them, or run `lint --bless`, which also
accepts every new error. Where a command settles a finding, `--fix` names it and does not run it.

`--fix` takes no `--bless`, `--init-baseline` or `--staged`. The first two write the baseline, and the
third reads a tree that is thrown away. `--commits` and `--range` still add their check to the report,
and it has no repairs. The exit code is the second lint's, so an error left behind still fails. A dry
run exits 0. With `--format json`, stdout holds the report alone and the list of edits goes to stderr.
`--fix --dry-run --format json` is refused, because each finding in `lint --format json` already
carries its repair as `fix`. `serve --lsp` offers the same edits as
[quick fixes](editor-setup.md#what-it-serves), one finding at a time.

**`--resolve` merges a baseline that conflicts** ([#2607](https://github.com/rigpai/yidam/issues/2607)).
Two branches that each bless a finding can conflict in `.yidam/lint-baseline.yml`. Taking one side and
blessing again restarts the other side's `since` and drops its notes. `--resolve` keeps both sides:

- An entry either side recorded stays while its finding still occurs. The rest are dropped and named.
- An entry on both sides keeps the older `since`. One that names no commit in either history gives way
  to one that does. Two different notes are both kept, ours first.
- A finding whose words changed takes the entry that `lint` matches it to. No clock is started.
- A finding neither side recorded is not written. The lint that follows reports it as introduced.
- Sides that differ on `expire_after`, `expire_record` or the argument block are not chosen between.
  Only that part stays in conflict, and the run fails until you settle it.
- An entry for a check this run did not ask is kept, unless one side removed it.

Nothing is staged. It refuses, and leaves the file as it was, while any other file is unmerged. It
does the same where a side does not parse, or where one side deleted the file. With no conflict it
only lints. It takes no `--bless`, `--init-baseline`, `--fix`, `--staged` or `--warn`.

A passing run can still report findings the project has accepted.
[Review the lint baseline](configuration.md#yidamlint-baselineyml) before accepting new findings.

### Files `lint` refuses because yidam does not read them

yidam knows a file under `.yidam/corpus/` or `.yidam/decisions/` by its name and its place:

| File | Read as |
|---|---|
| `.yidam/corpus/<class>/<name>.yml`, at any depth below the class | A node |
| `.yidam/corpus/<class>.ont.yml` | A class file |
| `.yidam/decisions/<name>.yml` | A decision record |

It skips any other file there. **`file-not-read`** is an Error on each one git tracks
([#3332](https://github.com/rigpai/yidam/issues/3332)). A node named `two.yaml` used to be in the
repository, in no report, and behind a passing gate. The message says which rule the file missed.

These files belong there and are allowed:

- `README.md`, at any depth.
- `ACTIONS.md` in the directory of a class.
- `universal.yml` and `corpus.toml` directly in `.yidam/corpus/`.
- `.gitkeep`, `.gitignore` and `.gitattributes`, at any depth. Git reads the last two itself.

Nothing else is, and that includes an image beside a node. Register a source in `.yidam/catalog/`.
Keep other material outside `.yidam/`.

- **A file that is not staged yet is not reported.** Neither is one git ignores, or a tracked file that
  is not on disk.
- **A symbolic link is reported**, even where its name ends in `.yml`. yidam follows none here.
- **A git directory is one finding**, on the directory.
- **A submodule is left alone.** Git lists it as one entry, and its files are its own repository's.
- **A name in the wrong case is reported.** `two.YML` and `README.MD` are other names on Linux.

`yidam rename` takes only a node that yidam reads, so rename the file with `git mv`. Then run
`yidam lint` again. Each link that still has the old name is a `dangling-edge`.

Where git cannot list its files, the check says so in one warning and does not gate.

### Findings on a pull request

**`lint` and `graph-check` can put each finding on the file it is about**
([#2540](https://github.com/rigpai/yidam/issues/2540)). `--format github` prints one line per
finding, and then one GitHub Actions annotation for each. An annotation carries the path, the line
where there is one, the check id and the check's rationale. The scaffold's `ci.yml` uses it.
`--format sarif` prints a SARIF 2.1.0 file. No exit code depends on the format.

| Finding | `github` | `sarif` |
|---|---|---|
| Error severity | error | `error` |
| Warn severity | warning | `warning` |
| Info severity | notice | `note` |
| Already in the baseline | notice, titled as such | `note`, with a suppression |
| Expired or stale in the baseline | error | `error` |

**A finding about a commit or a branch has no file.** `--commits` reports these. In `github` the
annotation names the commit and sits on the run's summary page. In `sarif` it is a tool
notification and not a result, because code scanning shows no result without a location. So code
scanning does not list it.

**Only some findings carry a line.** The rest annotate the file. `graph-check` finds a line for a
link that is broken or leaves the corpus, and for nothing else.

**GitHub keeps ten annotations of each level from one step.** Where there are more, the first
notice says how many were kept, and so does the log. The log always lists every finding.

Paths are relative to the top of the git repository, whichever directory the command ran in.
Neither format runs beside `--fix`, `--bless`, `--init-baseline` or `--resolve`, which write files.
Neither is covered by the report contract's `format_version`. Read `--format json` for a verdict.

**SARIF needs GitHub code scanning**, which not every private repository has. To use it, add a job
of your own outside the `YIDAM:CI` markers. Install `yidam` there as the `corpus` job does, then:

```yaml
      - run: yidam lint --format sarif > lint.sarif
      - uses: github/codeql-action/upload-sarif@v4
        if: always()
        with:
          sarif_file: lint.sarif
```

The job also needs `permissions: security-events: write`. A failed gate fails its step, so the
upload needs `if: always()`.

### The gates from any CI

**`yidam gates run` is every gate yidam gives a derived repository**
([#2542](https://github.com/rigpai/yidam/issues/2542)). It runs them in this order:

| Gate | Runs | Fails when |
|---|---|---|
| `private-paths` | `policy gate disclose/at_rest` | A path in `.yidam/private-paths` holds material and the repository is public |
| `graph-check` | `graph-check` | An edge is broken or leaves the corpus, or a node has no class, label or outgoing link |
| `lint` | `lint --commits` | The change adds an error the baseline does not hold |
| `regen` | `regen --check` | A REGEN block is stale |

A gate that fails does not stop the next one. The last line names each gate that failed, and the
exit code is then 1. A gate that could not run is named on a line of its own. The exit code is then
2, whatever the others said. Name gates to run only those: `yidam gates run lint regen`.

<!-- GENERATED: yidam usage gates run -->
`yidam gates run [OPTIONS] [GATE]...`

| Argument or flag | Effect |
|---|---|
| `[GATE]...` | The gates to run; all of them when none is named. Values: `private-paths` (No path in `.yidam/private-paths` sits in a public repository), `graph-check` (Every edge resolves, and every node has a class, a label and a link), `lint` (No lint error the baseline does not hold), `regen` (Every REGEN block is current) |
| `--private` | The forge says this repository is private, so `private-paths` refuses nothing. Without it the repository is taken to be public. Pass it only where the forge itself says so, such as `github.event.repository.private`. |
| `--range <RANGE>` | The commits `lint` checks against the commit vocabulary, such as `origin/main..HEAD`. Defaults to what HEAD adds to the first of its upstream, `origin/HEAD` and `origin/main` that is here, and to the whole log when none is. That check reports and never fails. |
| `--format <FORMAT>` | Values: `text` (Human-readable prose), `github` (`graph-check` and `lint` also annotate the file each finding is about, on GitHub Actions). Default: `text` |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
<!-- /GENERATED -->

With `--format github`, `graph-check` and `lint` print [annotations](#findings-on-a-pull-request).

The scaffold's `ci.yml` calls it once per gate. `mise run ci` calls it once, and then checks
`crates/`.

**A CI on another forge calls it itself.** Yidam ships a workflow for GitHub alone, and this command
has not been run on another forge's CI. It reads no `GITHUB_*` variable. A job there does this:

```bash
mise trust
mise run yidam-build
.yidam/bin/yidam gates run --range origin/main..HEAD
```

The job has to provide:

- **The whole git history.** Many forges clone a few commits by default. `regen` refuses a shallow
  clone, so the job fails and says why.
- **The branch a change is against**, as `origin/main` or the name you put in `--range`. A range
  that is not there is named in the log, and no commit's verb is checked.
- **The `yidam` this repository pins.** `mise run yidam-build` needs `mise`, `curl` and the network.
  It downloads the pinned release, or compiles where the pin has none. The gates need neither
  `mise` nor the network, so any other way to put that `yidam` there works too.
- **Access to the template pin's origin.** `.yidam.toml` may record a `git@` address, which a job without a
  key cannot read. For a public origin, have git use HTTPS:
  `git config --global url."https://github.com/".insteadOf git@github.com:`. A private origin needs
  a credential of its own.
- **Whether the repository is private.** Pass `--private` from the forge's own variable, never as a
  constant. A constant stays true on the day the repository is made public.

No submodule is needed. The prelude is committed as files, and the gates install no dependency.

**What stays GitHub's.** These are parts of the scaffold that this command does not replace:

- The annotations, and the report of how far the pin is behind.
- `release.yml`, `index.yml` and `watch.yml`, and the `watch` job that reads the watch's ledger.
- The `crates`, `packages` and `web` jobs. They are yours, not yidam's. On another forge, run the
  commands those jobs list in a job of your own.

### `derive`

[Trace a claim through three repositories](trace-a-claim.md) to compare a citation failure with a failed memo check.

The [obligations register](walkthroughs/obligations-register.md#quoting-the-contract) shows how to check a quotation against its source.

A memo, dossier or finding carries a claim out of the repository. `agent-conduct.md` gives
that claim three rules, and `derive check` holds it to them
([RFC-0045](rfcs/0045-derivation-check.md)). It reads every artifact under
[`[derive] paths`](configuration.md#derive-paths):

```yaml
claim: The dam's release schedule governs discharge below it.
reach: attributed
cites:
  - node: reach/tailwater
    span: Discharge tracks the release schedule
answers:
  - node: reach/tailwater
    refusal: The record does not say the dam caused the 2019 avulsion.
    answer: This memo claims the schedule, not the avulsion.
```

**Each span must sit in one paragraph of the node it names.** Resolution, drift and a declared
`tag:` are checked as `lint` checks a node's own local citation.

**The weakest [evidence standing](vocabulary.md#checks-and-revisions) among the cited spans determines the tier.** `public` admits
`[verified]` only, `attributed` admits `[inference]` and stronger, and `internal` admits
anything. An artifact citing nothing is `[open]`.

**A declared refusal is owed an answer.** A node declares one under `refuses:`. When an
artifact cites that paragraph, it names the refusal under `answers:` and says why the claim
survives it. Quoting the refusal itself owes nothing.

| Finding | Severity |
|---|---|
| `derive-unresolved`, `derive-span-drift`, `derive-span-crosses-paragraph`, `derive-tag-drift` | error |
| `derive-beyond-reach`, `derive-no-reach` | error |
| `derive-unanswered-refusal`, `derive-stale-answer` | error |
| `derive-record-unmatched`, `derive-record-stale` | error |
| `derive-refusal-candidate` | info |

The candidate is a cited paragraph that reads like a refusal and declares none. It is a
question for a person and never fails the check. A paragraph holding a `not_refusals:` span is
never proposed.

**A JSON span record is a citation too** ([RFC-0063](rfcs/0063-tonpa-pins-an-export.md)).
[`[[derive.records]]`](configuration.md#derive-records) names JSON files and the pointers to
the records in them. Each record's node must resolve, and its span must be in the node's file.
Its governing quote must sit in one blank-line paragraph of that file, which carries a standing
tag. That standing is the record's tier. A pointer or mapping matching nothing, or a record whose node or span is
not a string, is `derive-record-unmatched`. A record has no reach and owes no answers. The JSON
report counts the records matched in `records`.

**A record can be held to what it rests on** instead
([RFC-0079](rfcs/0079-rules-read-another-corpus-through-a-role.md#amendment--the-landed-record-2026-12-05)).
A mapping that gives `package` points at a package, or a list of them, beside each record. A
package names a corpus, its pin, and files with their hashes. A pin, a file or this
repository's corpus that has moved since is `derive-record-stale`. A dependency that is not
installed at its pin is `derive-record-unmatched`, and so is a record naming no package.

No `[derive] paths` and no `[[derive.records]]` means nothing is read, and the check passes.

## The practice

Six commands, and none is a gate. Each exits zero however much is owed, however far a
corpus has drifted, and however a contribution reads.

| Command | What it answers |
|---|---|
| `due` | Check ten [clocks](vocabulary.md#checks-and-revisions) for work that needs attention — index staleness, catalog TTL, unanswered questions, phases in flight, superseded citations, stale asks, universe coverage, template releases, dates a node carries, an ontology nobody has reviewed. `--strict` exits nonzero on a due clock |
| `cycle` | Where is this repository in its loop, and what is the next act? Owed, in flight, blocked, next — composed from `due`, `phases`, `lint` and `graph-check`. `--strict` exits nonzero on owed or blocked |
| `hook` | The loop's session hooks, for Claude Code, Codex and Antigravity. `session-start` prints the brief; `stop` says what a turn moved. Always exits zero |
| `kuten` | What is this corpus's practice aimed at? Prints the declaration's `AGENTS.md` block; `regen kuten` writes it. `kuten check` reads the history against it; `kuten adopt <name>` declares one |
| `practice` | What has this corpus practiced? Prints a sampled series of its conduct for `PRACTICE.md`, which `regen practice` writes, each point read against the kuten that point's own tree held. Regenerated, never authored |
| `score` | How did this session's work read? One row per declared criterion, with its evidence |

Each command's usage, arguments and flags are written from its `--help`:

<!-- GENERATED: yidam usage group: The practice -->
`yidam due [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--strict` | Exit nonzero when a clock is due. For a cron or CI job that wants a signal |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam cycle [OPTIONS]` or `yidam cycle <COMMAND>`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--strict` | Exit nonzero when anything is owed or blocked. For a cron or CI job that wants a signal off the whole loop rather than off one of its halves |
| `--record` | Record this round under `.yidam/loop/<branch>.json`, after any comparison. Local state, never committed: the directory ignores itself |
| `--since-last` | Report what arrived and what left since the round last recorded on this branch. With no record, says so — that is not the same as nothing having moved |
| `--brief` | A short text rendering cut to `--budget` tokens, to open a session with. Includes the delta whenever a round is recorded |
| `--budget <TOKENS>` | The brief's ceiling, in `pack`'s tokens (one per four bytes) |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam cycle settle [OPTIONS] <OUTCOME> -- <ARGV>...`

| Argument or flag | Effect |
|---|---|
| `<OUTCOME>` | What became of the act. Values: `kept` (Its result stands), `undone` (It ran, and its result was taken back), `refused` (It did not run, or ran and changed nothing: the command or a rule refused it) |
| `<ARGV>...` | The act, as `next` gave it |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--reason <TEXT>` | Why, in one line of your own words. Required unless the act was kept. It is published with the branch, so quote no output, argument or person |

`yidam cycle acts [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam hook [OPTIONS] <EVENT>`

| Argument or flag | Effect |
|---|---|
| `<EVENT>` | Which hook is firing. Values: `session-start` (The harness's SessionStart: put the brief into the session's context), `stop` (The harness's Stop: record the round and tell the person what moved), `vendor-guard` (Before a file is written: refuse a path under `.yidam/.vendor/`), `commit-subject` (Before a shell command runs: refuse a `git commit` subject outside the vocabulary), `lint-edit` (After a file is edited: tell the agent what lint finds in it) |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--harness <HARNESS>` | The agent harness running the hook; read from the hook's input when not given. Values: `claude-code`, `antigravity` |
| `--unless-wired` | For a plugin's `session-start`: say nothing where the repository's `.agents/hooks.json` already runs it |

`yidam kuten [OPTIONS] [COMMAND]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam kuten check [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--format <FORMAT>` | Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam kuten adopt <NAME>`

| Argument or flag | Effect |
|---|---|
| `<NAME>` | The profile to adopt, by its directory name under the vendored `kuten/` |

`yidam practice [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam score [OPTIONS] <RANGE>`

| Argument or flag | Effect |
|---|---|
| `<RANGE>` | Git range, e.g. `main..HEAD`, `HEAD~5`, `abc123..def456`. Required, as `diff`'s is. A default range would produce a number about a scope nobody chose. |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--brief` | Also print the questions a person answers and nothing scores |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |
<!-- /GENERATED -->

### `cycle` gives the loop an object

Four surfaces each answered a quarter of *where am I, and what next*. `due` says what is owed,
`phases` says what is in flight, `lint` and `graph-check` say what is blocked. A person opening
a session runs none of them, or one.

`cycle` is those four read together, in four headed halves:

| Half | What it reads |
|---|---|
| **owed** | `due`'s ten clocks, through `due`'s own reader |
| **in flight** | the unsettled inquiry refs `yidam phases` lists — `active`, never a settled phase or a standing position |
| **blocked** | what would fail `lint` or `graph-check` **today** |
| **next** | one act per half, each carrying the finding, clock or declaration behind it |

It **composes rather than computes**. Every number is read from the command that already owns
it. So this report and its sources cannot come to disagree. That is what `status` did: it
reported 26 active phases against a true count of 1.

**Blocked means what a gate would fail on, not what the corpus was forgiven.** Take a corpus
carrying two hundred blessed error-severity findings. It is not blocked by them: it agreed to
them, and `yidam lint` is green over it.

What appears here is what `lint` itself gates on. Four things do:

- a finding introduced against the baseline;
- an entry past its expiry;
- a stale entry the run no longer reproduces;
- an `expire_after` that no decision record argues.

**The order under `next` is the command's, not a kuten's.** No kuten profile declares a phase
order. The `phases` slot is a *set* of four type names and a commit-share band. Nothing reads
it as a sequence.

What a kuten does declare is named as what it is. Two things are: the phase types a phase
opened now would be named from. And the kind of question the practice presses toward.

The ranking itself is blocked, owed, in flight, practice. It is an argument the command makes,
and it states it at the bottom of every report.

**A repository holding no kuten gets the other three halves** and is told that one needs a
declaration. Holding none is a supported state.

Like `due`, it exits zero however much is owed. `--strict` exits nonzero when anything is owed
*or* blocked. That is the union of the two signals it composes. A scheduled job wants one signal
off the whole loop. It should not go quiet because the half that fired was the other one. It
drafts no commit.

### A round remembers the last one

`cycle --record` writes this round to `.yidam/loop/<branch>.json`. That is local state, and the
directory ignores itself. `cycle --since-last` reports what arrived and what left since then. A
branch with no record is told so, which is not the same as nothing having moved.

`cycle --brief` is the report cut to a token budget, 500 by default. `--budget` changes it. A cut
brief still says what is blocking and what is in flight.

### The ledger keeps what a round tried

A round that undoes its act leaves the tree as it found it. So the history cannot say the act was
tried. `cycle settle` writes that down, and `cycle acts` reads it back:

```bash
yidam cycle settle undone --reason "the build left a dangling link" -- yidam index build
```

| Outcome | What it means |
|---|---|
| `kept` | The act's result stands. `--reason` is optional |
| `undone` | It ran, and its result was taken back. Settle it before you undo it, so the gates are still as it left them |
| `refused` | It did not run, or it changed nothing |

Each entry holds the time, the branch, the commit, the act, the outcome and the reason. It also
holds the counts of `lint` and `graph-check`, before and after. *Before* is the last round
`cycle --record` or a hook kept on this branch. With none, there is no before.

`cycle acts` lists the acts that failed the last time they were tried. Then it lists those settled
since the last round, and then the rest. `--format json` carries every entry. An undone act is a fact
about the pipeline. It opens no question and makes no claim.

**The ledger is a branch, `yidam/acts`, that shares no history with yours.** Settling an act leaves
your files, index, `HEAD` and current branch alone. No report that counts branches or commits reads
it. Two sessions or worktrees may settle at once, and both entries land. While a worktree has the
branch checked out, `cycle settle` refuses.

**Nothing is pushed.** The ledger outlives the checkout only once you push it:

```bash
git push origin yidam/acts
```

A plain clone then has it, and `cycle acts` reads it from there. A `--single-branch` clone does
not, and the report says so.

**Two machines' ledgers join without a conflict,** because each act is a file of its own. When the
push is refused, run `git fetch origin`. The next `cycle settle` joins the two, and then the push
works. With no act to settle, merge them by hand:

```bash
git worktree add ../acts yidam/acts
```

```bash
git -C ../acts merge --allow-unrelated-histories origin/yidam/acts
```

```bash
git worktree remove ../acts
```

**What is stored is what is safe to publish:**

- **The act's words, only when `cycle` or `due` hands them out.** Today those are `yidam run`,
  `yidam index build` and `yidam propose`. Any other command may hold a secret or somebody's words.
  So none of it is stored, and the entry says the argv was withheld.
- **The reason, exactly as written.** Nothing checks it for secrets. It is one line of at most 200
  characters. Write it as you would a commit subject.
- **Check names and counts, and no node.** The branch name and the commit are stored as they are.
- **No identity.** Each ledger commit is by `yidam cycle`, as author and as committer.

### The hooks hand a session the loop

`yidam hook` is what `.claude/settings.json` and `.codex/hooks.json` run, so you rarely type it. The
scaffold installs both files. In an older repository, copy the two entries of
[the scaffold's settings](https://github.com/rigpai/yidam/blob/main/sadhana/root/claude-settings.json) by hand.

| Event | What it does |
|---|---|
| `session-start` | Prints `cycle --brief` into the session's context and records the round. It runs after a compaction too |
| `stop` | Records the round a turn ended on. When something moved, it tells the person what |

**`--unless-wired` is for a plugin's `session-start`.** It says nothing where the repository's
`.agents/hooks.json` already runs that event. It is also silent where no directory the
event names is in a corpus. The plugin's own folder is not briefed instead. The Antigravity
plugin passes it, so a conversation gets one brief.

**A hook never fails the session.** It exits zero on every path. Outside a corpus, or on any
failure, it prints nothing. Antigravity expects JSON every time, so there it prints `{}`.

**`--harness` names the agent.** It takes `claude-code` or `antigravity`. Without it, the hook
reads the agent from the event on its input. An event it does not recognise counts as Claude
Code's. Pass the flag in an Antigravity hook, because the event can be missing or malformed.

| | Claude Code | Antigravity |
|---|---|---|
| `session-start` prints | The brief, as text | The brief, as one step in `injectSteps` |
| `stop` prints | A `systemMessage`, when something moved | `{}`, always |
| The root, in order | The working directory, `CLAUDE_PROJECT_DIR`, the event's `cwd` | The event's `cwd`, its `workspacePaths`, the working directory |

**In Antigravity, `stop` says nothing and records nothing.** Its `Stop` hook can only show text by
making the model take another turn. The next `session-start` reports what moved since the last one
instead. Antigravity documents that event as firing once, when a new conversation starts.

`--root` and `YIDAM_ROOT` win over every source in the table. A directory from the event or from
`CLAUDE_PROJECT_DIR` is searched upward, and the search stops at its own git repository.

`yidam migrate scaffold` writes one file for each `--entry` you name. Preview all changes with `yidam migrate --dry-run scaffold --entry <NAME>`.

`yidam migrate scaffold --entry gemini` adds a `GEMINI.md` that imports `AGENTS.md`, and
`--entry vscode-mcp` adds `.vscode/mcp.json` with `yidam serve --mcp`.
`--entry antigravity-hooks` adds `.agents/hooks.json`, which runs `session-start` for Antigravity.
`--entry codex-hooks` adds `.codex/hooks.json`, which runs both events for Codex.
`--entry codex-mcp` adds `.codex/config.toml`, which starts [the MCP server for Codex](mcp-server.md#codex).
None of these is written unless asked for, and an existing file is left for you to merge by hand.

**Codex takes the Claude Code format.** It needs no `--harness` value. Codex runs a project's
hooks only once you trust the project. It also asks you to review each hook: open `/hooks` there,
and again after the file changes. Until then, run the loop by hand, as `AGENTS.md` says.

Codex runs matching hooks from every source. Your `~/.codex/hooks.json`, or a plugin you
install, may run `yidam hook` too. Then keep one source and disable the other in `/hooks`.
The command finds the root with git, so a subdirectory works. A linked worktree with no
`.yidam/bin` uses the `yidam` on `PATH`. A detached worktree records its round in
`.yidam/loop/HEAD.json`.

**A quiet turn costs one `git status`.** The round records a fingerprint of the checkout. A stop
that matches it reads nothing else.

**A hook stops reading after 20 seconds.** The scaffold gives it 30, and a hook killed there loses
its round. At 20 it records what it has and names each part it did not read. The parts are read in
this order: the phases in flight, the findings, the due clocks, the manifest's steps.

A part that was not read is never recorded as clean. The record lists it under `unread`. It keeps
what the last round to read that part saw, so nothing that moved is lost. `yidam doctor` warns
until a full round replaces it. `yidam cycle --record` reads every part, with no limit.

**A hook reads the network at most once a day.** The `template` clock's
[listing is kept](#template-how-far-behind-the-origin) in `.yidam/loop/`. A refresh gets two seconds.

**A run can be given a budget.** The runner sets `YIDAM_BUDGET_ROUNDS`, `YIDAM_BUDGET_MINUTES`, or
both. `session-start` reads them once and opens a ledger in `.yidam/loop/`. The brief says what
the run may spend. After a compaction, it also says what the run has spent.

Each `cycle --record` counts one round. Its last line reads like `session: round 3 of 5 · 14 of
30 minute(s)`. Once a cap is reached, the line says to hand back. Nothing enforces the budget.
The skill makes it binding, and the runner's own timeout stays the hard limit.

### Hooks around a tool call

Three more events check one tool call each. All are off until you ask for them.

| Event | Runs | What it does |
|---|---|---|
| `vendor-guard` | Before a file edit | Refuses a write under `.yidam/.vendor/` |
| `commit-subject` | Before a shell command | Refuses a `git commit` that `yidam vocabulary --check` would refuse |
| `lint-edit` | After a file edit | Reports the lint errors and warnings about that file, if it is in `.yidam/` |

The first two install together. Pick the entries for the agent you use:

| Agent | Both guards | The lint report | File |
|---|---|---|---|
| Claude Code | `claude-guard-hooks` | `claude-lint-hook` | `.claude/settings.json` |
| Codex | `codex-guard-hooks` | `codex-lint-hook` | `.codex/hooks.json` |
| Antigravity | `antigravity-guard-hooks` | `antigravity-lint-hook` | `.agents/hooks.json` |

```bash
yidam migrate scaffold --entry claude-guard-hooks
```

**These entries add to a file you have.** Every other hook in it stays as written. A file that
already declares `PreToolUse` or `PostToolUse` is refused, and the refusal prints what to add. For
Codex and Antigravity, ask for the session's hooks in the same command if you want both. That
entry creates its file and does not add to one. To turn a hook off, delete it from the file.

**A hook that cannot run lets the call through and says so.** A missing `yidam` does this, and so
does one too old for these events. So does a call the hook cannot read. Claude Code and Codex show
the note as a warning. Antigravity takes no note after a call, so there a missing lint report is
silent. A hook the agent itself stops, such as at its timeout, says nothing of its own.

**The guards catch mistakes, not intent.** These get past them:

- **A shell command that writes into `.yidam/.vendor/`**, such as `sed -i`. The guard reads the
  agent's file tools. Codex also shows it a patch applied from the shell.
- **A commit message the command line does not hold.** That is one from an editor, a variable, or
  a script the command runs. `yidam lint --commits` reads those afterward.
- **A commit that stages in the same line, where [`[object] paths`](configuration.md#object-paths) are
  declared.** Which files are staged decides whether the subject is held to the vocabulary.

The path check follows `..`, symlinks and absolute paths before it answers.

**On Windows, every hook line needs `sh`**, which [Git for Windows](installation.md#windows) provides.
`commit-subject` does not follow a Git Bash path such as `cd /c/work`, so it skips a commit made there.
No hook line has been run on Windows.

**Codex needs your trust first.** Open `/hooks` there to review them, as for the session's hooks.
**In Antigravity the matchers name its current tools**: `write_file`, `edit_file` and `run_command`.
A version that calls them something else runs none of these hooks.

These were run as each agent's documentation describes. No live Codex or Antigravity has run them.

### Built skills in an agent's own list

A corpus skill is one file, `.yidam/skills/<name>.md`. Codex and Antigravity list skills from
`.agents/skills/`, so they do not show it. `native-skills` puts an entry there for each built skill:

```bash
yidam migrate scaffold --entry native-skills
```

```bash
yidam regen native-skills
```

The first writes `.agents/skills/README.md`, which turns this on. The second writes the entries and
a table in that file. From then on `yidam regen` keeps both current, and `--check` reports a
stale one. Commit all of it.

**An entry holds no procedure.** It carries the skill's name and description, and a link to the file
in `.yidam/skills/`. The MCP prompt of the same name returns that same file. A symlink would not do:
Codex skips a linked `SKILL.md`.

| To | Do |
|---|---|
| Add a skill | Write `.yidam/skills/<name>.md` with `name`, `description` and `status: built`, then run `yidam regen` |
| Change one | Edit that file, then run `yidam regen`. Never edit the entry |
| Rename or delete one | Rename or delete that file, then run `yidam regen`. The old entry goes |
| Replace one with your own | Delete the `yidam:native-skill` line from its `SKILL.md`, then edit it. `yidam` leaves the file alone from then on, and the table says `conflict` |
| Turn it all off | Delete `.agents/skills/README.md` and each folder whose `SKILL.md` has that line |

**The table says why a skill has no entry.** A stub is not offered. Neither is one that lacks
`status:` or `description:`. Nor is one whose `name:` differs from its filename. A skill under a
[private path](sharing-derivations.md#two-audiences-are-two-repositories) is counted and not named.

**Your own skill wins a name.** Where `.agents/skills/` already has one of that name, the table says
`conflict` and nothing is written. Rename one of the two. The table also notes a name the yidam
plugin uses. It cannot see skills under your home directory. Codex lists both when two share a name.

In Codex, type `$` and the name, or open `/skills`. No live Codex or Antigravity has loaded one of
these entries yet.

### Working in a Codex worktree

Codex can work in your checkout (Local) or in a [worktree][codex-worktree] it makes for the task.
A worktree starts at the branch you pick, on a **detached HEAD**. It holds what git tracks and
nothing else. The pinned `yidam`, the unpacked dependencies and the embedding model are missing.

**Set it up with one line.** Once this works in a terminal, add it as the setup script of a
[local environment][codex-environment] in Codex's settings:

```bash
mise run worktree-setup
```

Codex runs that script when it makes a worktree for a new chat. Yidam does not write the
environment for you, because Codex does not document its file format. The task works in a worktree
you made with `git worktree add` too.

| It provides | From |
|---|---|
| `.yidam/bin/yidam` | The main checkout, if its binary is at this pin. Otherwise `yidam-build` |
| `.yidam/tonpa/` | The main checkout, checked against `tonpa.lock`. Otherwise `tonpa-install` |
| The embedding model | The main checkout's `.fastembed_cache`. It is never downloaded here |
| The index | Nothing is copied. A worktree [reads the main checkout's](mcp-server.md#in-a-git-worktree) |

**It makes no commit, moves no branch and starts no phase.** Every file it writes is gitignored,
except that `tonpa-install` corrects a `tonpa.lock` that is out of date. Run it again whenever you
like: it repeats only what is missing.

**It says what it could not do.** A missing binary or dependency ends with `INCOMPLETE` and exit
1. An origin that does not answer is named. A missing index or model is reported, and exits 0. So is a git
directory the sandbox blocks, which ends with `Ready for reading only`.

**Where to do what:**

| To | In Local | In a worktree |
|---|---|---|
| Read only | Any reading command | The same, on the detached HEAD. No phase is needed |
| Start a phase | `yidam phase start <name> --type <type>` | Add `--from main`. Then `git switch phase/<name>` |
| Resume a phase | `git switch phase/<name>` | The same, unless another checkout has it. Continue it there, or hand off |
| Settle a phase | `yidam phase settle`, then `--merge` | `yidam phase settle`, then the commands it prints |

**A detached HEAD cannot serve as the baseline branch.** `main` and an elector's `ma/<name>` can stand
at one commit, so you name the one you mean. `--from` works while `main` is checked out elsewhere.
It refuses if this checkout is not at that branch's tip, and prints the command that moves it.

**Start the phase before you commit.** A commit on a detached HEAD is on no branch. Codex deletes
a worktree when you archive its chat, or once it holds too many. It saves a snapshot first, but
your corpus history does not hold that. Prefer `yidam phase start` to Codex's
**Create branch here**: it records what the phase began from.

**Handoff moves the chat and its branch, not the ignored files.** Commit first. Your Local checkout
uses its own binary and index. If the pin moved, run the setup line there too.

**Review before you settle.** Run `yidam lint`, `yidam regen --check` and `yidam phase settle`, and
read the diff. The merge is written where `main` is checked out, so `settle` prints commands that
run there.

**A scheduled task should only read.** Codex runs one with nobody watching, in Local or in a new
worktree. Choose a worktree and the read-only sandbox. These write nothing: `status`, `lint`,
`graph-check`, `regen --check`, `phases`, `due` and `cycle`.

Leave out `regen`, `run`, `propose`, `cycle --record`, and `phase start`, `run` or `settle`. Each
writes files, commits or refs. Yidam turns none of them on for you. In a read-only sandbox the
setup line cannot write either, so an unattended run may find no pinned `yidam`.

These steps were tested on a detached worktree made with plain git. No live Codex has run them.

[codex-worktree]: https://learn.chatgpt.com/docs/environments/git-worktrees
[codex-environment]: https://learn.chatgpt.com/docs/environments/local-environment

### A kuten declares what the work is for

A repository declares what it is *about* — in its ontology, its classes, its central question.
It had no way to say what its work is **for**. A kuten is that declaration.

It is vendored with the prelude, and it carries a revision. A decision record in
`.yidam/decisions/kuten.yml` adopts it. `yidam regen kuten` writes it into `AGENTS.md`, so an agent
meets it at session start.

**A kuten narrows the loop and may not widen the model.** Five things it may not do:

- add a commit verb — it may declare a subset of the closed list and gloss it;
- add or alter a claim standing;
- contradict Articles I–VI;
- change the graph encoding;
- loosen a gate. It proposes no severity, and a profile that tries is refused.

**A repository holding no kuten is a supported state.** It reports as one.

### Adopting one in a corpus that already exists

The bootstrap writes the decision record at genesis. A repository older than the layer has
none. Re-vendor the prelude first, build the CLI it pins, then adopt:

```sh
YIDAM_REF=<tag> mise run yidam-vendor-update
mise run yidam-build
yidam kuten adopt inquiry
```

`<tag>` is the newest [`cli/v*` release](https://github.com/rigpai/yidam/releases). Name it: a pin
older than `cli/v0.19.0` holds an older task, which takes unreleased `main` when you name no ref.
The task does not refuse a named ref, so a pin
[ahead of that release](troubleshooting.md#the-update-refuses-because-the-pin-is-ahead) moves back.

`adopt` copies the revision from the vendored profile. Typing it by hand is the error the
revision exists to survive.

It also adds the `AGENTS.md` section when that file has none. The scaffold carrying that
section is deleted at genesis, so repositories predating the layer never received it.

Where there is no `AGENTS.md` at all, it writes none. Conjuring one reaches past what was
asked. It says so instead, and prints the section to paste. `doctor`'s `kuten-read` check
warns until a file carries the block.

It refuses when a record already exists. Changing a kuten is a `decide:` commit carrying a
superseding record.

### `kuten check` asks a question and never fails

It reads the declaration and the repository's own history. Then it says where they disagree —
*you declared `inquiry` and have settled no phase in two hundred commits.*

That is a question for a person, not a defect. `due`'s argument applies verbatim: a corpus that
has drifted is owed a look. So the command writes nothing and exits zero. Anything that refuses
arrives through [the policy layer](#the-rules-this-repository-writes-about-itself), visible as
an override.

It exits 2 only where git could not give it the history. It says why and prints no counts.

**Vintage is never reported as divergence.** Every consumer reads the kuten and the prelude
this repository *vendored*, not the current ones. A repository whose vendored `GRAPH.md` has no
`phase` verb has not stopped running phases. It never could, and the check says so.

**A comparison across revisions is annotated, never silently made.** The vendored profile may
have moved past the revision the decision record names. The report says so, and the numbers
stay readable.

**It also counts what the artifact cites.** A repository that declares
[`[object] paths`](configuration.md#object-paths) gets a coupling section. It counts the
relative links between the corpus and the artifact, in both directions. It says how many
nodes, decisions and catalog entries the artifact cites. The JSON lists the uncited ones by id.
They are not findings, because no rule says a node must be cited. A dead link from the artifact
is a `broken-object-link` warning in `yidam lint`.

### `score` reads a contribution, not a repository

The genesis rubric scores a repository's birth. It fires once. After that nothing said whether
a *session's* work was any good. The gates said only whether it broke something, which is a
floor and not a standard.

`yidam score <range>` reads one range against declared criteria. It reports one row each: a
number, and the commits or nodes that number came from. There is no overall score.

**A single number over a range names somebody's session.** So there is none. Each row is a
reading a person can disagree with by looking at its evidence.

The range is required, as `diff`'s is. A default range answers about a scope nobody chose.

**The criteria come from the kuten's `rubric` slot.** Where a repository holds no kuten, the
template's own criteria are used. The report says which, every time.

It also says *why*. The report names one of four states:

- the criteria are the corpus's own;
- the repository holds no kuten;
- the range ends before the adoption the repository now holds;
- a kuten is declared and no profile is vendored for it.

The last is a warning, the same one `kuten check` and `doctor` give.

`--brief` adds four questions a person answers. Nothing scores them.

**It writes nothing and exits zero however it reads.** A kuten binds nobody. A score that gated
would be a gate decided by one. It refuses in one case. A range spanning a kuten revision has
no single set of criteria. It names both revisions and stops. It also exits 2, with the reason,
where git could not give it the range.

### `due` is not `doctor`, and the difference is the point

`doctor` answers *is this setup sound now*. It is read under suspicion, and it exits nonzero on
what is wrong. `due` answers *is it time*, and it is read on a cadence. That might be a cron job,
a weekly ritual, or the start of a session.

**A corpus with three expired sources is not unhealthy. It is owed.** Nothing about it is broken,
no traversal will lie, and the gate is green. Fold that into `doctor`'s warnings and it reads as a
problem. The repository is doing exactly what it is meant to do. The reader would learn to skip
the line. So the two reports are separate. `due` has its own verdicts: `due`, `ok`, `undeclared`,
`declined`, `unmeasurable`. It exits zero unless you pass `--strict` to ask for a signal.
There is one exception. A `config.toml` or `tonpa.toml` that does not load stops it with exit 2,
on the line naming the file.

### Every interval is declared, and a clock nobody set never comes due

A clock is an age and an interval. The age is measured. The interval is always something the
corpus said about itself, never a number in the binary. The reasoning is
[`escalate_after`](configuration.md#lint-escalate_after)'s.

| Clock | Measures | Interval | Unit |
|---|---|---|---|
| `index` | Corpus files changed since the index was built | `[due] index_after` | files |
| `catalog` | How long since a source record was retrieved, or whether a pinned read's file changed | `[catalog] ttl_days`, or an entry's own; none for a pinned read | days; changed files |
| `questions` | How long an owed question has gone unanswered; one marked `unanswerable` is named, not counted | `[due] questions_after` | corpus commits |
| `phases` | How long a bounded inquiry has been in flight | `[due] phases_after` | days |
| `superseded` | How long a node has cited a source that changed since it was last read | `[due] superseded_after` | days |
| `asks` | How long an open question to another corpus has stood against a pin that corpus has since moved from | `[due] asks_after` | days, from the re-pin |
| `coverage` | Members of a declared universe that no instance carries | `[[due.coverage]]` | members |
| `template` | Releases the origin has cut past the one this pin installs | `[due] template_after` | releases |
| `dates` | Dates a node carries that fall inside a declared window | `[[due.dates]]` | days ahead |
| `ontology` | How long the ontology has gone without a recorded review | `[due] ontology_after` | corpus commits |

The catalog clock reads the interval [where it already lived](configuration.md#catalog-ttl_days)
rather than restating it under `[due]`. A source's TTL is a statement about the source. Two places
to set one number means one of them is wrong.

**Each expired source is listed with the nodes that cite it.** The text report prints one line per
source, with its days past and a count. `--format json` names the nodes under `expired`, as
`cited_by`. The most-cited source comes first, so a record under many claims sorts above one nothing
cites. The list is the one `catalog audit` reports as `cited_by`.

```
.yidam/catalog/stage-discharge.md — 309 day(s) past, cited by 2 node(s)
.yidam/catalog/gauge.md — 2501 day(s) past, cited by nothing
```

**A pinned read is measured by change, not by age** (RFC-0051). A `file` location with a `commit`
is due when its file at the reference revision is a different object. That revision is `HEAD` for
this repository and the dependency's `rev` for a sibling. So a branch that changes pinned code sees
the read come due on that branch. A sibling's new commits are owed nothing until its `rev` moves.
`ttl_days` does not apply, and a read of unchanged code is current however old. The line names the
change:

```
game — src/lib.rs changed in 4 commits since 86ba7d0 (now 1d062a6d)
```

Moving `commit:` is a new edition for the `superseded` clock only when the file's object changed.
Re-dating a read of unchanged code supersedes nothing.
[Replay a changed file and a new pin](new-evidence.md) to compare the two clocks in a working example.

**A pin with a `symbol` is measured at the symbol** in a build with the `symbol-pins` feature
(RFC-0051 §4.1). Rust, Python and TypeScript files are parsed, and the grammar follows the
extension. The read is due when the named item's text changes. An edit elsewhere in the file owes
nothing, and neither does re-indenting the item. The clock's detail counts those reads as
`pinned symbol(s) unchanged in a changed file`. Three cases fall back to file grain. The build
lacks the feature, the file has no grammar, or the symbol is not found at the read. File grain
can only report more reads due. The line says which grain it used:

```
game — src/lib.rs `MicroDefaults::load`: symbol changed, in 2 commits since 86ba7d0 (now 1d062a6d)
game — src/lib.rs `MicroDefaults::load`: symbol gone, in 3 commits since 86ba7d0 (now 5f0c11e2)
game — Cargo.toml `package`: file changed (no parser for .toml), in 1 commit since 86ba7d0 (now 1d062a6d)
```

The `superseded` clock compares a symbol pin's move the same way.

**A conclusion can rest on a corrected source without citing it** (#2874). Name the relationships
that carry support in [`[due] rests_on`](configuration.md#due-rests_on). The `superseded` clock then
lists each node resting on one that cites the source. Each line gives the path back to it:

```
.yidam/corpus/claim/d.yml — rests on claim/a, which cites capacity, changed 3 day(s) ago
```

`--format json` carries the rows under `dependents`, with the whole `path`. A row stays until the
node is read again with or after the node it rests on. `--strict` fails until then. The clock
reads `ok` only once both have been looked at. Being listed does not make a node wrong.

**A date a node carries is read against a window** (RFC-0090). A renewal or a filing date is a
property, not an age the repository keeps. [`[[due.dates]]`](configuration.md#duedates) names a
class, a `date` property and `within`, a count of days. A node is owed when its date is on or
before today plus `within`. That is what `query 'obligation[renews<=DATE]'` answers, with the
date computed for you. A date already past stays owed, and is listed first. The line names the
node, the date and how far off it is:

```
obligation/lease.yml — `renews` 2026-02-14, lapsed 15 day(s) ago
obligation/domain.yml — `renews` 2026-03-15, in 14 day(s)
```

The clock reads this repository's nodes only. A dependency's dates are for its own `due`.

A clock with no interval reports what it measured and is never due. Its remedy is the key that
would set it. That is the state of every repository that has not opted in. It is the design, not a
degraded mode.

**A corpus may also decline a clock outright**, under
[`[due.declined]`](configuration.md#duedeclined). That is a different thing from never setting
one. The clock reads `declined`, still prints what it measured, and prints the decision record
behind it. The record is required, so a decline is something a corpus wrote down and can be
asked about.

Five of the ten count days and five do not, which is deliberate. How long a question has gone
unanswered is a fact about the repository, so its clock is `HEAD`. A corpus that has not committed
has not ignored anything. A source's TTL and a phase's time in flight are facts about the world. So are a source's new version and a re-pin of a corpus you asked.
So is a date a node carries.
The world does not stop moving because nobody committed.

### What discharges a clock

`due` reports; it does not act. Only one of the ten clocks is discharged by something
[`propose`](#propose-is-deliberately-small) can draft:

| Clock | What discharges it |
|---|---|
| `index` | `yidam index build`. A build, not a commit |
| `catalog` | `yidam propose`, which already drafts an `open:` against each expired source. A changed pinned read needs a person to re-read the file and move its `commit:` |
| `questions` | A person. Deciding a question is answered is a resolution event, and Article V confines those to a sangha |
| `phases` | A person. Settling a phase or abandoning it is not a mechanical consequence of a finding |
| `superseded` | A person re-reading the source, and a commit to each node it lists. [An operational verb does not count](configuration.md#due), except `extract:`. A node listed for resting on another needs its commit with or after that one's |
| `asks` | A person reading the far side at its new pin, then marking the ask `answered` (with `answered_at:`) or moving its `pin:` to the new commit |
| `coverage` | A person adding an instance for each missing member, or narrowing the universe that lists it |
| `template` | A person reading the release notes since the pin, then running `mise run yidam-vendor-update` |
| `dates` | A person seeing to what the date names, then a commit that moves the date, removes it or ends the instance |
| `ontology` | A person reading the classes, then committing a decision record marked `reviews: ontology`. An edit to a class does not count |

Each clock names its own remedy in the report. The distinction is visible where it matters, not
only here.

### Coverage: what the corpus lacks

[See how a query works](inside-a-query.md) or [find gaps in a curriculum](walkthroughs/curriculum-map.md#the-question-a-folder-cannot-answer).

Every other clock asks whether what a corpus holds is fresh. None of them can see what it lacks.
A corpus that tracks a session's bills can hold 28 of 1,555 and report nothing owed.

A **universe** is a catalog entry whose newest artifact lists identifiers. You declare it under
[`[[due.coverage]]`](configuration.md#duecoverage). You name the class that should cover it and
the property that carries the identifier. `due` reads the artifact's bytes from the vault cache.
It matches each listed member against that property on the class's instances.

Two optional keys narrow it. `matches` keeps only the identifiers a pattern accepts, and counts
the rest. `scope` counts only instances carrying a named edge, such as `introduced-in` an assembly.

Matching ignores case, spaces and punctuation, so `S.B. 214` and `SB214` are one member. The
text report counts the missing members and names the first twenty. `--format json` names every
one, under the clock's `subjects`.

A gap is reported whatever the list's age, since a newer list can only add to it. A **zero** gap
needs a list fit to stand behind it. A list past its TTL, or one with no members, makes a zero
`unmeasurable` rather than `ok`. Its detail says why: stale coverage, not zero gap. A list whose
bytes are not in the cache is `unmeasurable` too. Its detail names the fetch or pull that reads them.

### Template: how far behind the origin

A date cannot tell a quiet upstream from a stale pin. So the `template` clock counts releases
instead (RFC-0065). It reads `release` from [`.yidam.toml`](configuration.md#yidamtoml). That is
the `cli/vX.Y.Z` tag the pin installs. It counts the origin's release tags with a higher version.
Pre-release tags such as `cli/v0.4.0-rc.1` are not counted.

**This is the one clock that reads the network.** It makes one `git ls-remote` against the pin's
`origin`. There is no clone and no fetch. Credential prompts are off and ssh runs in batch mode.
So a CI job without credentials fails in seconds. An origin it cannot read makes the clock
`unmeasurable`, never an error. `--strict` still fails only on a due clock.

**A hook reads it at most once a day.** `yidam hook` keeps the listing in `.yidam/loop/`. It asks
the origin again once the last ask is a day old, and gives that read two seconds. A read that
fails keeps the last listing and waits another day. So a stalled network costs a hook two
seconds a day, not ten seconds a turn. `yidam due` and `yidam cycle` still read live.

A pin written before `release` existed is measured from its `commit`, when a release tag names
that commit. A repository with no `.yidam.toml` has no pin and reports no `template` row.

## README blocks

Each of these prints its own `<!-- REGEN: yidam <name> -->` block and writes nothing. A block it
finds stale is named on stderr, with the command that refreshes it. `regen` is the one writer:
`yidam regen` refreshes every block, and `yidam regen <name>` refreshes one generator's. So only
`regen` carries a `*`. `catalog audit` and `index status` print the blocks named `catalog-audit`
and `index-status`. A block kept its name when its command moved into a group, so `yidam regen
index-status` refreshes the second.

| Command | Block content |
|---|---|
| `regen` * | Refresh every REGEN block in one pass, or one generator's. `--check` reports staleness and writes nothing, and `--check --staged` reports it for the index; `--commit` authors the `regen:` commit for exactly the files that changed; `--fold` amends them into an unpushed HEAD; `--resolve` regenerates the blocks a merge left in conflict |
| `status` | Repository overview: nodes, open questions, catalog, index freshness, genesis |
| `open-questions` | Unresolved questions, newest first |
| `corpus-index` | Every corpus node by class, with label and link count |
| `catalog audit` | Which catalog sources the corpus cites, and which it does not |
| `index status` | Whether the vector index is present, and how stale against the corpus and its installed dependencies |
| `agents-index` | The domain agents in `.yidam/agents/` *(no flags)* |
| `skills-index` | The domain skills in `.yidam/skills/`, each with its `status:` *(no flags)* |
| `native-skills` | The built skills an agent finds in `.agents/skills/`, [once asked for](#built-skills-in-an-agents-own-list) *(no flags)* |
| `crates-index` | The domain-computer crates in `crates/`, each with the capability that runs it *(no flags)* |
| `packages-index` | The domain-computer packages in `packages/`, each with the capability that runs it *(no flags)* |
| `bundle-status` | Freshness of `.yidam/bundle.yiz` against the corpus it was built from *(no flags)* |
| `gates` | The gate table: every `run:` step of every job in `.github/workflows/ci.yml`, in order *(no flags)*. `gates run` [runs them](#the-gates-from-any-ci) |
| `routes` | The reading routes in `AGENTS.md`, by occasion, from the vendored `routes.yml` *(no flags)* |

Each command's usage, arguments and flags are written from its `--help`:

<!-- GENERATED: yidam usage group: README blocks -->
`yidam regen [OPTIONS] [BLOCK]`

| Argument or flag | Effect |
|---|---|
| `[BLOCK]` | Refresh only this generator's blocks, e.g. `status`. Every flag below applies to it alone. Omit it for every block |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--check` | Report which blocks are stale and write nothing. Exits nonzero when any is |
| `--commit` | Refresh the blocks and author the `regen:` commit for exactly the files that changed. Refuses if one of those files has uncommitted edits |
| `--fold` | Refresh the blocks into HEAD by amending it, keeping its author and subject and adding a `Regen:` trailer. Refuses a merge, a commit any other ref holds, or a block file with uncommitted edits |
| `--resolve` | Resolve a merge's conflicts that lie wholly inside a REGEN block, by regenerating it. Every other conflict stays as it is and is listed, and the exit is nonzero while one remains. Refuses while a file the blocks are generated from is unresolved. Stages nothing: `git add` the files yourself |
| `--staged` | Check the tree the next commit would hold — the index — not the working tree. Needs a commit at HEAD |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam status [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam open-questions [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam corpus-index [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam agents-index [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam skills-index [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam native-skills [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam crates-index [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam packages-index [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam bundle-status [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam vault-status [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam gates [OPTIONS]` or `yidam gates <COMMAND>`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam routes [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
<!-- /GENERATED -->

Four more generators are filed by what they report, not by the fact that they generate.
They are [`vault-status`](#artifacts), [`decisions-log`](#the-corpus-and-its-history),
[`kuten`](#the-practice) and [`practice`](#the-practice). `yidam regen` runs all seventeen, and
[`count`](#the-corpus-and-its-history) and [`signal`](#the-corpus-and-its-history) beside them.
Run alone, each of the nineteen only reads.

`gates` reads the workflow and nothing else. With no `ci.yml` it lists what `yidam gates run` runs,
and says that it reads no other forge's configuration. A derived repository's README used to say in a
sentence which checks CI runs. The sentence could not follow the workflow. The table can.
A job that only runs once a layer exists says which path switches it on. A step that reports
without gating says so.

In a derived repository a stale REGEN block is a failing build. Run `mise run regen` before
committing; `yidam regen --check` is what CI runs.

**A refresh rides in the commit that caused it** ([RFC-0054](rfcs/0054-fold-derived-commits.md)).
`yidam regen --fold` amends the refreshed blocks into HEAD. The author, the date and the subject
stay. The body gains a `Regen:` trailer naming the generators. It refuses a merge, a commit another
ref holds, and a block file with uncommitted edits. A pushed commit gets `--commit` instead.
`yidam run` folds on its own: each `compute:` commit carries the blocks stale against it.

The practice block reads the history before the commit that carries it, and names the commit it
reads through. Folded into HEAD, that is HEAD's parents. Written but not committed, it is HEAD, and
the other parent during a merge. Written on any branch but the base branch, it is where the branch
left the base branch. A pull request's own commits are then not in the table until they land, so
no merge button moves it. The base branch is `origin/HEAD`, else the first of `origin/main`,
`origin/master`, `main` and `master`. `regen --check` holds the block to the commit it names. It
does not ask for a newer one, and `yidam regen` writes it.

**A merge conflict inside a block is resolved by regenerating it.** Two branches that each add a
node conflict in the node index, and neither side is right. Run `yidam regen --resolve`:

- A conflict wholly inside a block's body is replaced by the block for the merged tree. So is a
  line whose sides differ only in an inline block's figure.
- Every other conflict keeps its bytes and its markers. That includes one that reaches a block's
  tags, and a block another program writes.
- Every other stale block is refreshed too. A count can merge without a conflict and be wrong.
- The report lists which conflicts were resolved and which were left. The exit is nonzero while
  one is left.
- Nothing is staged. `git add` the files, then finish the merge.

It refuses, and writes nothing, while a file the blocks are generated from is unmerged. A node, a
catalog entry, the configuration and `ci.yml` are such files. Resolve and `git add` those first.

**A block naming a generator that does not exist is a failing build too.** No generator
answers for it, so `yidam regen` never writes it and it keeps whatever it holds. A typo in a
marker name would otherwise turn a generated block into a hand-maintained one, silently.
`yidam regen --check` names the file, the command and every generator there is. Correct the
name, or delete the block.

Only `yidam` commands are judged. A block another program refreshes is left alone, and so is
one a page only shows inside a code fence.

**The `yidam ` prefix is reserved.** A block marked `yidam <name>` belongs to yidam, and
`yidam regen` rewrites it whatever wrote it. Mark your own generator's blocks with your own
program's name: `<!-- REGEN: my-tool <name> -->`.

**A gated block holds only what every checkout of the commit agrees on.** The tree is all they
share. So a block may not report anything read from outside it.

Phase counts broke that rule. They read branch refs, and which refs a checkout holds depends on
how it was fetched. For one commit there was then no count that passed everywhere. CI and a
fetched machine wanted different numbers. Pushing a phase branch also reddened this gate on every
open pull request. The counts moved to `yidam phases` and `yidam status --format json`, which are
reports rather than committed content.

Build artifacts broke the same rule, and for two releases nobody noticed. `yidam status` reported
whether `.yidam/index/` existed. `index status` and `bundle-status` reported what those artifacts
held. None of it is in a commit. So the gate passed or failed on what a machine had built. CI has
neither artifact and never saw it. The three blocks now hold a pointer. The measurements stay in
the commands: `index status`, `bundle-status`, `doctor` and `due`.

A count of expired sources broke it too. It is measured against today's date, so it changes on a
later day with no commit. A source with no `retrieved:` is dated by the last commit to touch it. A
squash merge gives the same tree a new date, and so could change the count. The `status` block now
holds the number of sources only. `yidam status` still prints the count, and `yidam status --format
json` carries it as `catalog_expired`. `doctor`, `due` and `lint`'s `catalog-expired` report it too.

A file git ignores broke it a fourth way. It is in one checkout and in no commit. A block that counted
one passed there and failed in every clone. `yidam regen --commit` committed the wrong count.
A block now leaves out every file git ignores. It does not matter which rule says so: one in a
`.gitignore`, in `.git/info/exclude` or in your global ignore file. A settings file that git ignores,
such as `.yidam/config.toml`, is read as if it were absent. A tracked file is never ignored, even
where a rule matches it. An untracked file that no rule matches still counts.

Only the blocks leave it out. `lint`, `graph-check` and every query read the file. So does a report
such as `yidam status`, which can then print more nodes than its block says. Two cases leave out
nothing. One is a folder outside any git repository. The other is a corpus that git ignores
whole and tracks no file of. No clone has one to compare.

Depth is the other half. `genesis` reads the repository's first commit, which a shallow clone does
not have. Git names the boundary commit a root instead. `yidam regen` refuses in a shallow clone
rather than writing that date. Check out with `fetch-depth: 0`, or run `git fetch --unshallow`.

**Only `regen` writes.** Every other command in this section is safe against a checkout you
only mean to read. `yidam doctor` is the read-only check.

## The corpus and its history

[Follow a correction](new-evidence.md) or [compare two inventory revisions](walkthroughs/a-change-to-an-inventory.md#the-diff).

| Command | What it does |
|---|---|
| `graph` | The corpus graph: nodes, resolved edges, and the classes that license them |
| `neighbors` | One node's neighbourhood — the traversal `serve --mcp` performs. `--depth`, `--in` or `--out`, `--rel` |
| `show` | One node — what `serve --mcp`'s `get_node` answers. `--select` prints only the named fields: `id`, `class`, `label`, `description`, `links`, `aliases`, `origin`, `body`, `properties.<name>`. One field prints bare, so `--select body` is the file's text |
| `claims` | The claims the corpus makes and the standing each is made at — what `serve --mcp`'s `claims` tool answers. `--node`, `--standing`, `--class`, `--k` |
| `retrieve` | Search over corpus nodes, fusing vector and keyword rankings — the retrieval `serve --mcp` performs. `--k`, `--class` (a class name or one of its aliases), `--corpora`, `--where`, `--text` (`snippet`, the default, or `passage`) |
| `query` | A typed path over the resolved graph |
| `pack` | A query's full answer filled to a token budget, with an account of what did not fit |
| `estimate` | What a query would cost before you run it |
| `covers` | Which words of a plain-language question the corpus names, and which it does not. The check `serve --mcp`'s `covers` tool makes. `--across` says which installed dependency names each word. Advisory: exits 0 either way |
| `count` | How many nodes a query matches. With no query, reads every `<!-- REGEN: yidam count <query> -->` block in the tracked markdown set and names the stale ones; `regen count` writes them ([RFC-0043](rfcs/0043-inline-regen-and-count.md)) |
| `signal` | A computed signal's value. `percent`, `places=N`, `grouped` follow the name. With nothing, reads every `<!-- REGEN: yidam signal … -->` block in the tracked markdown and node files and names the stale ones; `regen signal` writes them ([RFC-0058](rfcs/0058-signal-citations.md)) |
| `diff` | Node and edge changes between two git refs |
| `check-diff` | What a code diff names that the ontology does not ([RFC-0021](rfcs/0021-diff-alignment.md)). The ontology includes every installed dependency's classes. Defaults to the merge-base with `main` — this branch's work. An `unmodelled-concept` row may carry a `nearest` declared name: one whose `-`-separated word shares a root of at least five characters with a word of the type's name, the two words' lengths within three. A word that ends three or more of the report's type names and appears nowhere else in them, such as `error` in `FetchError`, is the code's suffix and is not compared. More shared words win, then the longer root, then the name. It is a lead to check, not a match — no model reads either name |
| `log` | Commit history classified as testimony or pipeline work. `--epistemic`, `--operational` |
| `phases` | Active inquiry phases — `ma/*`, `rigpa/*` and `phase/*` branches. `State` is `active`, `interrupted`, `settled`, `rewritten` or `position`. `Source` says which evidence decided it |
| `replay` | Corpus health reconstructed across the repository's whole history. `--every` |
| `cohort` | What a set of derived repositories says about the prelude they inherited: per norm, how many kept it. `--paths` |
| `intersect` * | A dependency's rules read against a corpus through a role ([RFC-0079](rfcs/0079-rules-read-another-corpus-through-a-role.md)). `run <name>` reports which nodes each norm applies to, the verdict of each norm's `judges` module on each of them, the quantities its `measures` script gives them, and every gap the binding leaves. A role may declare `[norms.parameters]`, numbers a norm holds as its own properties ([RFC-0087](rfcs/0087-a-formula-reads-its-parameters-from-its-norm.md)). The norm's script reads them beside `selected`, and its row lists them as `parameters`. A role may also name a `reads` property under `[norms]`, where a norm lists the role properties its rule reads. A class that leaves one unbound is `unasked`, and the norm is `partial` ([RFC-0079 §4](rfcs/0079-rules-read-another-corpus-through-a-role.md#4-translating-selects)). It writes nothing unless `--land` is given; `run <name> --land` commits the rows as `.yidam/runs/intersect/<name>/record.json`, each with the files and pins it rests on, and is refused unless every seat is pinned or committed ([the landed record](rfcs/0079-rules-read-another-corpus-through-a-role.md#amendment--the-landed-record-2026-12-05)). A binding may read several layers. Each is evaluated alone, and `[[precedence]]` marks a verdict `preempted_by` without removing it, and a quantity on a node both sides measure. A side that names only a layer stands for the norm of the same name as the other side's, whatever its class. An unrelated norm preempts nothing ([RFC-0079](rfcs/0079-rules-read-another-corpus-through-a-role.md#amendment--a-bare-layer-name-pairs-norms-by-name-2026-12-25)). To pair two norms of different names, name a norm on each side as `<layer>:<norm>`. Names match exactly, by case and by separator. An entry that pairs no norm at all prints a warning on stderr and changes no exit status. Entries that preempt each other in a circle are refused, and the command exits 2. A narrower entry against a wider one on the same norm is a circle, not an exception ([RFC-0079](rfcs/0079-rules-read-another-corpus-through-a-role.md#amendment--precedence-may-not-form-a-circle-2026-12-25)). Nodes two layers select with no precedence are listed under `overlaps`. A `violated` verdict leaves the exit status at zero. A binding with `fail_on_violated = true` above its `[subject]` makes `run` exit 1 on one instead, after the whole report is printed and any record is landed. The report then lists each as `violations`, with its layer, norm and node. A verdict that is `preempted_by` another does not count, whatever the other says, `undetermined` included ([RFC-0079](rfcs/0079-rules-read-another-corpus-through-a-role.md#amendment--a-binding-may-fail-on-a-violated-verdict-2026-12-25)). `check [name]` also runs every role against its fixtures and every `_test.rego`, and fails on a gap. A module or script whose rows change with how the subject was encoded is a failure, and gives no rows. A build without `calculators-gluon` reports a measure as `declined` and does not fail. `diff <name> <base>..<head>` reads the binding at two commits of the host, checking neither out ([RFC-0085](rfcs/0085-a-change-is-read-at-two-revisions.md)). It lists each seat, and whether it moved. Each layer lists its bound nodes as `entered`, `left`, `moved` and `carried`. A `moved-from:` that pairs nothing is listed under `unresolved_moves`. It refuses a live path seat. A pinned path seat whose pin moved is read at each pin, from its sibling. Each read is held to that commit's lock. A fetched bundle is read only from its installed copy. A bundle pin that moved is refused, naming the archive that is missing. It evaluates each commit as `run` does, and joins the two on identity. Each norm lists the nodes it `applies` to at one commit only, and each verdict and quantity that differs. A row with no value at one commit says why: `absent`, `not-selected`, `not-evaluated` or `no-value`. The gaps are listed as `opened` and `closed`. A norm that failed at either commit is not joined, and neither is its own gap. A `missing-property` gap it found at the other commit only is listed under its failure as `withheld`, unless a norm that did not fail selects the node there. It exits non-zero on a load error or a failure at either commit, and names the commit. A transition to `violated` leaves the exit status at zero. It writes nothing. `collate <name>` reads one role against many corpora and prints one table, a row per norm and a column per seat ([RFC-0086](rfcs/0086-a-role-is-read-against-many-subjects.md)). A collation is a file beside the bindings with `[template]` and `[[seats]]`, each seat with its own maps. Each column is what `run` would say of that seat alone. A norm a seat cannot be asked is `unaligned`, and has no count. A seat that cannot be read has its cells withheld, and a failure names it. It exits non-zero on a load error, a seat not read, or a rule failure, and not on a gap. `run` refuses a collation, and `collate` a binding. `check` reads every collation too. It writes nothing unless `--land` is given; `collate <name> --land` commits the table as `.yidam/runs/intersect/<name>/record.json`, a row per cell with the files and pins it rests on. It is refused unless every seat is pinned or committed and every cell was evaluated ([the Phase 6 amendment](rfcs/0086-a-role-is-read-against-many-subjects.md#amendment--a-collation-is-landed-whole-and-runs-one-pod-per-seat-2026-12-21)) |
| `decisions-log` | Decision records in `.yidam/decisions/`, newest first. Prints the `<!-- REGEN: yidam decisions-log -->` block; `regen decisions-log` writes it where that directory has a README carrying one *(no flags)* |
| `sangha` | Electors, positions, and settled resolutions |
| `vocabulary` | The closed commit vocabulary. `--check <subject>` tests a subject line before the commit exists, and exits 1 on a violation. A subject git wraps is judged by what it holds: the reverted subject inside `Revert "…"` or `Reapply "…"`, the target after `fixup!` or `squash!`, and an `amend!`'s replacement subject. A merge in progress and a change staging only `[object] paths` are exempt |
| `rename` * | Rename a node or a catalog entry (`catalog/old`), rewriting every edge, prose link, `cites:` and `references:` entry that names it. A move between classes sets the node's `class:` and its `instance-of` edge. Lists each line that names it and stays. `--dry-run` |
| `migrate` * | Change an ontology and every instance that adopted it, as one event. `--dry-run` |
| `propose` * | Draft findings as proposed epistemic commits on a `propose/<head>` branch |
| `run` * | Invoke the stale capabilities declared in `.yidam/capabilities.toml`, in dependency order, and commit what each produced with a receipt. Named with a step, runs that step and everything it declares it comes `after`; with nothing, the whole manifest. `--dry-run` plans and writes nothing |
| `phase` * | `start` opens a phase and snapshots what it begins from. `run` invokes its plan, recording each step. `settle` checks it produced outputs and drafts the merge — a person runs it |
| `cluster` * | The same run on Argo Workflows, one pod per act. `workflow` generates the manifest. `network-policy` writes the egress fence. `pin` bundles the branch tip into a vault. `step` runs one capability against a bundle. `land` is the one command that moves a ref. `admit` says whether a run is owed. `survey`, `ask` and `gather` run a gather. `status` reports recent runs |
| `gather` * | Ask pinned peers the question in `.yidam/gathers/<name>.toml`. Their answers land as one cited `?` node on a `propose/*` branch. `--dry-run` asks and writes nothing |
| `dispatch` * | Run the agent electors named by `--seat`, each as its seat declares. Each position lands on a `propose/elector/*` branch with a receipt. `--dry-run` runs them and writes nothing |

Each command's usage, arguments and flags are written from its `--help`:

<!-- GENERATED: yidam usage group: The corpus and its history -->
`yidam graph [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam show [OPTIONS] <NODE>`

| Argument or flag | Effect |
|---|---|
| `<NODE>` | Node id, e.g. `concept/tailwater` or `concept/tailwater.yml` |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--select <SELECT>` | Fields to print, comma-separated: id, class, label, description, links, aliases, origin, body (or content), properties.&lt;name> |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam claims [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--node <NODE>` | Only the claims one node makes, e.g. `concept/tailwater` |
| `--standing <STANDING>` | Only claims made at this standing. Values: `verified`, `inference`, `open` |
| `--class <CLASS>` | Only claims made by nodes of this class, by its name or one of its aliases |
| `--k <K>` | Maximum claims to print. Default: `50` |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam retrieve [OPTIONS] <QUERY>`

| Argument or flag | Effect |
|---|---|
| `<QUERY>` | What to search for, in words |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--k <K>` | Number of results. Default: `5` |
| `--class <CLASS>` | Restrict results to one class, by its name or by one of its aliases. A name no class declares or aliases is rejected rather than searched |
| `--corpora <NAME>` | Also search these corpora, by a name `[index.remote.corpora]` declares or by a genesis hash. Only a shared remote index can answer one; `yidam index push --dry-run` lists the corpora an index holds |
| `--where <PREDICATES>` | Keep only rows whose declared date or number properties satisfy a predicate, in `query`'s filter grammar: `began<=1893,ended>?1893`. Rejected as `query` would reject it. Over an index it is answered from the index's typed property columns; with no index, the keyword search applies it to each candidate before ranking |
| `--text <TEXT>` | How much of each hit's text to show: `snippet`, about 320 characters around the query, or `passage`, the whole passage that scored. `yidam show` reads a node whole. Values: `snippet`, `passage`. Default: `snippet` |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam query [OPTIONS] [QUERY]`

| Argument or flag | Effect |
|---|---|
| `[QUERY]` | The query. Whitespace around a hop is required: `-rel->` and `<-rel-` are single tokens, which is what makes a hyphenated relationship unambiguous |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--paths <FROM> <TO>...` | Print the typed paths between two nodes, fewest hops first, as runnable queries. Nodes are written `class/name`, as `query` prints them |
| `--max-hops <MAX_HOPS>` | With `--paths`: the most hops a path may take [default: 4] |
| `--select <SELECT>` | Fields to project, comma-separated: node, class, label, description, body, or `properties.<name>` |
| `--limit <LIMIT>` | Maximum results shown. The count reported is always the full one — a limit bounds the projection, not the traversal. With `--paths`, the paths shown [default: 50, or 5 with --paths] |
| `--anchor-k <ANCHOR_K>` | How many entry nodes a `class~"…"` anchor opens on. An anchor is a starting point, not an answer — widening it walks from every entry. Default: `1` |
| `--at <REF>` | Answer as of a commit — a sha, tag, or `HEAD~5`. Reconstructed from git objects; the working tree is never touched |
| `--between <A..B>` | Answer at every commit in `a..b` that touched the corpus, as a series. Git's own range meaning: `a` itself is excluded |
| `--across` | Query installed dependencies as well. Every result says whose corpus it came from, and no hop crosses a corpus boundary |
| `--dependency <NAME>` | Answer from a pinned path dependency at its locked commit: `--root <path> --at <rev>`, both read from .yidam/tonpa.toml and the lock |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam pack [OPTIONS] <QUERY>`

| Argument or flag | Effect |
|---|---|
| `<QUERY>` | The query naming the goal, in `yidam query`'s language — including a similarity anchor, e.g. `concept~"hydropeaking" <-exhibits- reach` |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--budget <BUDGET>` | Approximate token budget (1 token ≈ 4 chars). Unbudgeted by default: a default budget would silently truncate the first pack anybody builds |
| `--anchor-k <ANCHOR_K>` | How many entry nodes a `class~"…"` anchor opens on. Default: `1` |
| `--format <FORMAT>` | Output format. `text` prints the pack itself, which is the artefact; `json` wraps it in the report contract (RFC-0016) beside the receipt. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam estimate [OPTIONS] <QUERY>`

| Argument or flag | Effect |
|---|---|
| `<QUERY>` | The query to price, in `yidam query`'s language |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--select <SELECT>` | A projection to price beside the standard three, comma-separated |
| `--limit <LIMIT>` | The `--limit` the quoted call would carry. Projections are priced at it; a pack has no limit and is priced whole. Default: `50` |
| `--budget <BUDGET>` | Token budget to price against. Each row is marked `fits` or `over budget` |
| `--anchor-k <ANCHOR_K>` | How many entry nodes a `class~"…"` anchor opens on. Default: `1` |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam covers [OPTIONS] <QUESTION>`

| Argument or flag | Effect |
|---|---|
| `<QUESTION>` | The question, in plain language |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--across` | Look each word up in every installed dependency as well, and name the corpora that matched it. `spans` lists the corpora a fully covered answer would need |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam count [OPTIONS] [QUERY]`

| Argument or flag | Effect |
|---|---|
| `[QUERY]` | The query to count, in `yidam query`'s language. Omit it to refresh every `count` block instead — the form `yidam regen` runs |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam signal [OPTIONS] [WORDS]...`

| Argument or flag | Effect |
|---|---|
| `[WORDS]...` | `<node-ref> <name> [modifiers]`. Omit them to refresh every `signal` block instead |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam diff [OPTIONS] <RANGE>`

| Argument or flag | Effect |
|---|---|
| `<RANGE>` | Git range, e.g. `main..HEAD`, `HEAD~5`, `abc123..def456` |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam check-diff [OPTIONS] [RANGE]`

| Argument or flag | Effect |
|---|---|
| `[RANGE]` | Git range, e.g. `main..HEAD`, `HEAD~5`, `abc123..def456`. Defaults to the merge-base with `main` (or `master`) — this branch's worth of work |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam rename [OPTIONS] <OLD> <NEW>`

| Argument or flag | Effect |
|---|---|
| `<OLD>` | Node to rename, e.g. `concept/old.yml` or `concept/old`; or a catalog entry, `catalog/old` |
| `<NEW>` | Its new id, e.g. `concept/new` — may move it to another class. For a catalog entry, `new` |
| `--dry-run` | Print the plan and change nothing |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam migrate [OPTIONS] <COMMAND>`

| Argument or flag | Effect |
|---|---|
| `--dry-run` | Print the plan and change nothing |
| `--decision <ID>` | The decision record this change belongs to, by id. Drafted if not given; refused for a migration that changes no class |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam migrate class <OLD> <NEW>`

| Argument or flag | Effect |
|---|---|
| `<OLD>` | The class as it is now, e.g. `gage` |
| `<NEW>` | What it becomes, e.g. `station` |

`yidam migrate property <CLASS> <OLD> <NEW>`

| Argument or flag | Effect |
|---|---|
| `<CLASS>` | The class that declares it |
| `<OLD>` | The property as it is now |
| `<NEW>` | What it becomes |

`yidam migrate retype <CLASS> <PROPERTY> <NEW_TYPE>`

| Argument or flag | Effect |
|---|---|
| `<CLASS>` | The class that declares it |
| `<PROPERTY>` | The property to retype |
| `<NEW_TYPE>` | The new type — `string`, `text`, `date`, `number`, `ref`, `claim`, `quotation`, `list`, or one this corpus coined |

`yidam migrate value <CLASS> <PROPERTY> <FROM> <TO>`

| Argument or flag | Effect |
|---|---|
| `<CLASS>` | The class that declares it |
| `<PROPERTY>` | The property whose `values:` list holds it |
| `<FROM>` | The value as it is now |
| `<TO>` | What it becomes |

`yidam migrate scaffold --entry <ENTRIES>`

| Argument or flag | Effect |
|---|---|
| `--entry <ENTRIES>` | What to write; repeat for more than one. Values: `gemini` (`GEMINI.md`, importing `AGENTS.md`, for Gemini CLI), `vscode-mcp` (`.vscode/mcp.json`, registering `yidam serve --mcp`, for VS Code), `antigravity-hooks` (`.agents/hooks.json`, running `yidam hook session-start`, for Antigravity), `codex-hooks` (`.codex/hooks.json`, running the loop's two `yidam hook` entries, for Codex), `codex-mcp` (`.codex/config.toml`, registering `yidam serve --mcp` at this root's pin, for Codex), `native-skills` (`.agents/skills/README.md`, listing built skills for Codex and Antigravity), `claude-guard-hooks` (Refuse vendored edits and off-vocabulary commits, in `.claude/settings.json`), `claude-lint-hook` (Lint a corpus file after an edit, in `.claude/settings.json`), `codex-guard-hooks` (Refuse vendored edits and off-vocabulary commits, in `.codex/hooks.json`), `codex-lint-hook` (Lint a corpus file after an edit, in `.codex/hooks.json`), `antigravity-guard-hooks` (Refuse vendored edits and off-vocabulary commits, in `.agents/hooks.json`), `antigravity-lint-hook` (Lint a corpus file after an edit, in `.agents/hooks.json`) |

`yidam migrate edge <CLASS> <RELATIONSHIP> <NEW_TARGET>`

| Argument or flag | Effect |
|---|---|
| `<CLASS>` | The class that declares it |
| `<RELATIONSHIP>` | The relationship to re-target |
| `<NEW_TARGET>` | The class it should target instead |

`yidam migrate promote [OPTIONS] <CLASS> <PROPERTY> <TO>`

| Argument or flag | Effect |
|---|---|
| `<CLASS>` | The class that declares the list |
| `<PROPERTY>` | The list property to promote |
| `<TO>` | The class its entries become, drafted if it does not exist |
| `--also <CLASS>` | Another class holding the same list, promoted in the same act. Repeatable |
| `--name-from <KEY>` | The entry key each node is named from, after its owner's name. Default: `name` |
| `--link <RELATIONSHIP>` | The relationship each node carries to its owner. `<TO>-of` if not given |
| `--map <KEY=PROPERTY>` | Write an entry's key as a differently named property. Repeatable |
| `--cites <KEY>` | The entry key holding a catalog entry's name, written as a `cites` link |

`yidam migrate move-property [OPTIONS] <FROM> <PROPERTY> <TO>`

| Argument or flag | Effect |
|---|---|
| `<FROM>` | The class that declares the property |
| `<PROPERTY>` | The property to move |
| `<TO>` | The class it moves to |
| `--via <RELATIONSHIP>` | Follow only links by this relationship to find where a value goes |
| `--assign <FROM=TO>` | Send one instance's value to a named instance of &lt;TO>. Repeatable |
| `--keep` | Leave the declaration on &lt;FROM>, with every value that has no single destination |

`yidam migrate move-edge [OPTIONS] <FROM> <RELATIONSHIP> <TO>`

| Argument or flag | Effect |
|---|---|
| `<FROM>` | The class that declares the edge and authors its links |
| `<RELATIONSHIP>` | The relationship to move |
| `<TO>` | The class it moves to |
| `--via <RELATIONSHIP>` | Follow only links by this relationship to find where a link goes |
| `--assign <FROM=TO>` | Send one instance's links to a named instance of &lt;TO>. Repeatable |

`yidam migrate remove-property <CLASS> <PROPERTY>`

| Argument or flag | Effect |
|---|---|
| `<CLASS>` | The class that declares the property |
| `<PROPERTY>` | The property to remove |

`yidam migrate remove-edge [OPTIONS] <CLASS> <RELATIONSHIP>`

| Argument or flag | Effect |
|---|---|
| `<CLASS>` | The class that declares the edge and authors its links |
| `<RELATIONSHIP>` | The relationship to remove |
| `--target <CLASS>` | Remove only the declaration that names this class, and the links that land in it |

`yidam migrate split <CLASS> <NEW> <INSTANCE>...`

| Argument or flag | Effect |
|---|---|
| `<CLASS>` | The class to split |
| `<NEW>` | The class to create |
| `<INSTANCE>...` | The instances that become the new class's, by name |

`yidam migrate merge <CLASS> <INTO>`

| Argument or flag | Effect |
|---|---|
| `<CLASS>` | The class that goes |
| `<INTO>` | The class its instances become |

`yidam migrate retire <CLASS>...`

| Argument or flag | Effect |
|---|---|
| `<CLASS>...` | The classes to delete |

`yidam propose [OPTIONS]` or `yidam propose <COMMAND>`

| Argument or flag | Effect |
|---|---|
| `--dry-run` | Draft everything and write nothing |
| `--force` | Replace an existing propose/&lt;head> branch rather than refusing it |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam propose list [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam propose accept <COMMIT>...`

| Argument or flag | Effect |
|---|---|
| `<COMMIT>...` | Draft commits to take, as `yidam propose list` names them |

`yidam run [OPTIONS] [STEP]`

| Argument or flag | Effect |
|---|---|
| `[STEP]` | The capability to invoke, as named in .yidam/capabilities.toml, with everything it declares it runs `after`. Omit it to run the whole manifest |
| `--dry-run` | Resolve the plan and report what is stale, invoking nothing and writing nothing — no commit, no ref, no receipt |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam phase <COMMAND>`

`yidam phase start [OPTIONS] --type <TYPE> <NAME>`

| Argument or flag | Effect |
|---|---|
| `<NAME>` | The phase name, in kebab-case — `outcome-axis`, `the-local-half` |
| `--type <TYPE>` | The phase type, checked against the vendored kuten's list where one is held |
| `--from <BRANCH>` | The baseline to branch from, by name: `main`, or an elector's `ma/<name>`. For a checkout on a detached HEAD, which has no branch to read the baseline from, and where `main` is checked out in another worktree. HEAD must stand at that branch's tip, because the snapshot is of this checkout. Nothing is switched. |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016). Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam phase run [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--dry-run` | Resolve the plan and report what is left, invoking nothing and writing nothing |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016). Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam phase settle [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--merge` | Write the merge: the `regen:` commit first when blocks are staged, then the merge, then switch to the baseline and delete the phase branch |
| `--baseline <BRANCH>` | The baseline to settle onto, by name, where the phase's record cannot say. For a phase that an older yidam opened in a repository with `ma/*` branches, and for one whose baseline has been renamed. Refused where it disagrees with a record whose baseline still exists. |
| `--summary <TEXT>` | With `--merge`, what the phase produced — replaces the drafted tally in the subject |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016). Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam cluster <COMMAND>`

`yidam cluster workflow [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--cron <SCHEDULE>` | Write a CronWorkflow on this schedule (five-field cron), gated by `admit` |
| `--on-push <SOURCE>` | Also write an Argo Events EventSource and Sensor that submit the run, gated by `admit`, when the branch is pushed. Values: `github` (GitHub's push webhook, checked against its HMAC signature), `webhook` (Any JSON POST with a bearer token and a top-level `ref`: a GitLab or Gitea push webhook, or a `post-receive` hook on a remote of your own) |
| `--sweep <SCHEDULE>` | Write a CronWorkflow on this schedule that lands what a server drafted, and no run |
| `--image <IMAGE>` | The container image every pod runs; overrides `[cluster] image` |
| `--remote <URL>` | The git remote the lander writes; overrides `[cluster] remote` |
| `--branch <BRANCH>` | The branch a run advances; overrides `[cluster] branch` |
| `--vault-url <URL>` | The vault url bundles travel through; overrides `[vault.<name>] url` |

`yidam cluster network-policy [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--flavour <FLAVOUR>` | The policy API to write: `plain` for any enforcing CNI, `cilium` to match hosts. Values: `plain` (`networking.k8s.io/v1` NetworkPolicy, which any enforcing CNI reads. Places are CIDRs), `cilium` (`cilium.io/v2` CiliumNetworkPolicy. The remote and the vault are named by host). Default: `plain` |
| `--remote <URL>` | The git remote, whose host `--flavour cilium` names; overrides `[cluster] remote` |
| `--vault-url <URL>` | The vault url bundles travel through; overrides `[vault.<name>] url` |
| `--executor <CIDR>` | The API server's endpoint addresses; replaces `[cluster.egress] executor` |
| `--remote-cidr <CIDR>` | Where the git remote is; replaces `[cluster.egress] remote` |
| `--vault-cidr <CIDR>` | Where an s3:// vault's endpoint is; replaces `[cluster.egress] vault` |
| `--sts-cidr <CIDR>` | Where STS is, for pods that assume a role; replaces `[cluster.egress] sts` |

`yidam cluster pin [OPTIONS] --remote <URL> --vault-url <URL>`

| Argument or flag | Effect |
|---|---|
| `--remote <URL>` | The corpus's git remote — an SSH or HTTPS url, or a path |
| `--branch <BRANCH>` | The branch a run advances. Default: `main` |
| `--vault <NAME>` | The vault's name, which decides which credential variables are read. Default: `default` |
| `--vault-url <URL>` | The vault url — `file:///path` or `s3://bucket/prefix` |
| `--vault-region <REGION>` | The S3 region, where the url is an S3 one |
| `--vault-endpoint <URL>` | An S3-compatible endpoint, for a store that is not AWS |
| `--vault-path-style` | Address the bucket in the path rather than the host, for endpoints that need it |
| `--out <FILE>` | Write the pin record — `{branch, sha, bundle}` — to this file, for the next task |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016). Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam cluster step [OPTIONS] --bundle <DIGEST> --vault-url <URL> <NAME>`

| Argument or flag | Effect |
|---|---|
| `<NAME>` | The capability to invoke, as `.yidam/capabilities.toml` names it, or `intersect/<name>` to build a binding's or a collation's landed record |
| `--bundle <DIGEST>` | The vault digest of the bundle to run against — a `pin` or a `land` wrote it |
| `--seat <SEAT>` | For `intersect/<collation>`: evaluate this one seat and put its column in the vault, emitting `{seat, input, column}` for the pod that collates. Lands nothing |
| `--columns <JSON|@FILE>` | For `intersect/<collation>`: build the record from the seats' columns, which `--seat` pods emitted, instead of evaluating every seat here — a JSON array, or `@path` |
| `--image <REF>` | The image reference this pod was started from. Recorded in the receipt only when it pins a digest (`…@sha256:<hex>`); a tag is not read and records nothing |
| `--vault <NAME>` | The vault's name, which decides which credential variables are read. Default: `default` |
| `--vault-url <URL>` | The vault url — `file:///path` or `s3://bucket/prefix` |
| `--vault-region <REGION>` | The S3 region, where the url is an S3 one |
| `--vault-endpoint <URL>` | An S3-compatible endpoint, for a store that is not AWS |
| `--vault-path-style` | Address the bucket in the path rather than the host, for endpoints that need it |
| `--out <FILE>` | Write the step record to this file, for the lander |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016). Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam cluster land [OPTIONS] --remote <URL> --vault-url <URL>`

| Argument or flag | Effect |
|---|---|
| `--step-output <JSON|@FILE>` | The step record — JSON inline, or `@path` to read it from a file |
| `--drafts` | Land the proposals a server left in the vault's drafts area, instead of a step's commit: each on its own `propose/<head>`, or refused with a recorded reason |
| `--remote <URL>` | The corpus's git remote — an SSH or HTTPS url, or a path |
| `--branch <BRANCH>` | The branch a run advances. Default: `main` |
| `--git-auth <GIT_AUTH>` | The push credential: `deploy-key` uses the SSH key `GIT_SSH_COMMAND` names, and `github-app` mints an hour-long installation token from an App's private key. Values: `deploy-key` (An SSH deploy key, which has no expiry), `github-app` (A GitHub App installation token, minted in the lander pod, which expires in an hour). Default: `deploy-key` |
| `--github-app-id <ID>` | The GitHub App's id, with `--git-auth github-app` |
| `--github-app-key <FILE>` | The GitHub App's private key, PEM, with `--git-auth github-app` |
| `--github-api <URL>` | GitHub's REST API, with `--git-auth github-app`. GitHub Enterprise Server's is `https://<host>/api/v3` |
| `--vault <NAME>` | The vault's name, which decides which credential variables are read. Default: `default` |
| `--vault-url <URL>` | The vault url — `file:///path` or `s3://bucket/prefix` |
| `--vault-region <REGION>` | The S3 region, where the url is an S3 one |
| `--vault-endpoint <URL>` | An S3-compatible endpoint, for a store that is not AWS |
| `--vault-path-style` | Address the bucket in the path rather than the host, for endpoints that need it |
| `--out <FILE>` | Write the landing record — what moved, and the next pin — to this file |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016). Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam cluster survey [OPTIONS] --bundle <DIGEST> --vault-url <URL> <GATHER>`

| Argument or flag | Effect |
|---|---|
| `<GATHER>` | The gather, as `.yidam/gathers/<name>.toml` names it |
| `--bundle <DIGEST>` | The vault digest of the pinned bundle to plan from |
| `--vault <NAME>` | The vault's name, which decides which credential variables are read. Default: `default` |
| `--vault-url <URL>` | The vault url — `file:///path` or `s3://bucket/prefix` |
| `--vault-region <REGION>` | The S3 region, where the url is an S3 one |
| `--vault-endpoint <URL>` | An S3-compatible endpoint, for a store that is not AWS |
| `--vault-path-style` | Address the bucket in the path rather than the host, for endpoints that need it |
| `--out <FILE>` | Write the plan to this file, for the askers |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016). Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam cluster ask [OPTIONS] --ask <JSON|@FILE> --vault-url <URL>`

| Argument or flag | Effect |
|---|---|
| `--ask <JSON|@FILE>` | One ask, as `survey` emits it — JSON inline, or `@path` |
| `--image <REF>` | The image reference this pod was started from. Recorded in the peer's receipt only when it pins a digest (`…@sha256:<hex>`) |
| `--vault <NAME>` | The vault's name, which decides which credential variables are read. Default: `default` |
| `--vault-url <URL>` | The vault url — `file:///path` or `s3://bucket/prefix` |
| `--vault-region <REGION>` | The S3 region, where the url is an S3 one |
| `--vault-endpoint <URL>` | An S3-compatible endpoint, for a store that is not AWS |
| `--vault-path-style` | Address the bucket in the path rather than the host, for endpoints that need it |
| `--out <FILE>` | Write the ask record to this file, for `gather` |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016). Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam cluster gather [OPTIONS] --bundle <DIGEST> --asked <JSON|@FILE> --vault-url <URL> <GATHER>`

| Argument or flag | Effect |
|---|---|
| `<GATHER>` | The gather, as `.yidam/gathers/<name>.toml` names it |
| `--bundle <DIGEST>` | The vault digest of the pinned bundle `survey` planned from |
| `--asked <JSON|@FILE>` | The askers' records, as a JSON array — inline, or `@path` |
| `--vault <NAME>` | The vault's name, which decides which credential variables are read. Default: `default` |
| `--vault-url <URL>` | The vault url — `file:///path` or `s3://bucket/prefix` |
| `--vault-region <REGION>` | The S3 region, where the url is an S3 one |
| `--vault-endpoint <URL>` | An S3-compatible endpoint, for a store that is not AWS |
| `--vault-path-style` | Address the bucket in the path rather than the host, for endpoints that need it |
| `--out <FILE>` | Write the step record to this file, for the lander |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016). Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam cluster admit [OPTIONS] --remote <URL>`

| Argument or flag | Effect |
|---|---|
| `--remote <URL>` | The corpus's git remote — an SSH or HTTPS url, or a path |
| `--branch <BRANCH>` | The branch a run advances. Default: `main` |
| `--out <FILE>` | Write the admission record to this file, for the workflow's `when:` |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016). Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam cluster status [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--workflows <FILE>` | Read `kubectl get workflows,cronworkflows -o json` output from this file instead of running kubectl |
| `--namespace <NAMESPACE>` | The namespace to read; overrides `[cluster] namespace` |
| `--context <CONTEXT>` | The kubeconfig context to read |
| `--remote <URL>` | The git remote whose refs are read; overrides `[cluster] remote` |
| `--branch <BRANCH>` | The branch a run advances; overrides `[cluster] branch` |
| `--corpus <NAME>` | The corpus's name in the cluster's objects; defaults to the root directory's |
| `--limit <N>` | How many runs to show, newest first. Default: `5` |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016). Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam gather [OPTIONS] <NAME>`

| Argument or flag | Effect |
|---|---|
| `<NAME>` | The gather to run, as .yidam/gathers/&lt;name>.toml names it |
| `--dry-run` | Ask every peer and report, writing no branch |
| `--force` | Replace an existing gather branch at this HEAD that holds a different answer |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam dispatch [OPTIONS] --seat <SEATS> <QUESTION>`

| Argument or flag | Effect |
|---|---|
| `<QUESTION>` | The question, as the slug positions/&lt;seat>-&lt;question>.md is named by |
| `--seat <SEATS>` | A seat to dispatch, by name (`auditor` for `ma/auditor`); repeat for several |
| `--dry-run` | Run every elector and report, writing no branch |
| `--force` | Replace an existing proposal at this tip that holds a different position |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam log [OPTIONS] [RANGE]`

| Argument or flag | Effect |
|---|---|
| `[RANGE]` | Git range, e.g. `main..HEAD`, `HEAD~20`. Defaults to the current ref's history |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--epistemic` | Show only epistemic commits — the testimony |
| `--operational` | Show only operational commits — the pipeline |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam phases [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam replay [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--every <EVERY>` | Rows to print. 0 prints every commit that touched the corpus. Ignored by `--format json`, which always carries the whole series. Default: `12` |
| `--format <FORMAT>` | Output format. `json` carries every row and the per-class breakdown. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam cohort [OPTIONS] <REPOS>...`

| Argument or flag | Effect |
|---|---|
| `<REPOS>...` | Paths to derived repositories. The nearest `.yidam/` at or above each is the corpus, so pointing at a subdirectory works |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--paths` | Print each repository's path beside its letter |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam intersect [OPTIONS] <COMMAND>`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam intersect check [OPTIONS] [NAME]`

| Argument or flag | Effect |
|---|---|
| `[NAME]` | A binding or a collation under `.yidam/intersections/`, without `.toml` |
| `--format <FORMAT>` | Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam intersect run [OPTIONS] <NAME>`

| Argument or flag | Effect |
|---|---|
| `<NAME>` | A binding under `.yidam/intersections/`, without `.toml` |
| `--land` | Commit the rows as `.yidam/runs/intersect/<name>/record.json`, each with the files and pins it rests on. Refused unless every seat is pinned or committed |
| `--format <FORMAT>` | Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam intersect diff [OPTIONS] <NAME> <RANGE>`

| Argument or flag | Effect |
|---|---|
| `<NAME>` | A binding under `.yidam/intersections/`, without `.toml` |
| `<RANGE>` | Two commits of the host, `<base>..<head>` |
| `--format <FORMAT>` | Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam intersect collate [OPTIONS] <NAME>`

| Argument or flag | Effect |
|---|---|
| `<NAME>` | A collation under `.yidam/intersections/`, without `.toml` |
| `--land` | Commit the table as `.yidam/runs/intersect/<name>/record.json`, a row per cell with the files and pins it rests on. Refused unless every seat is pinned or committed, and every cell was evaluated |
| `--format <FORMAT>` | Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam decisions-log [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam sangha [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam vocabulary [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--check <SUBJECT>` | Check this subject line against the vocabulary, the way `lint --commits` checks a committed one — but before the commit exists |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |
<!-- /GENERATED -->

### Retrieval, and the corpora it can reach

`retrieve` takes words, not a query expression. Reach for it before you know the corpus well
enough to write one. It is the same call `serve --mcp` answers, dispatched by tool name. What
it prints is what an agent sees.

Without a vector index it degrades to keyword search and says so. That arm ranks by BM25 over
the nodes it scanned. With a local index it ranks by both and fuses the two by rank. So a node
naming an exact token the model has no meaning for still ranks near the top.

`--where` keeps only the rows whose declared `date` or `number` properties satisfy a predicate.
The predicate is the text inside a `query` step's `[...]`. It is the same grammar, the same
check and the same comparison. So the two commands below return the same tenures, and the
second returns them ranked:

```sh
yidam query 'tenure[began<=1893, ended>?1893]'
yidam retrieve 'courthouse' --where 'began<=1893, ended>?1893'
```

The predicate runs before the `k` cut. Without `--class` it narrows to the classes that declare
each property with an ordered type. A predicate that cannot be asked is rejected with `query`'s
code. Over a local index built before typed property columns it is `where-unindexed`; run
`yidam embed && yidam index build`. A remote index carries no properties and refuses it.

`--corpora` reaches the other corpora sharing the vector index `[index.remote]` names. This
corpus is always searched, and the named ones are added to it. Every result says which corpus
it came from: a `yidam://<corpus>/node/<class>/<name>` identifier, and a `corpus` field beside
it. A row from another corpus **cannot be opened**. Its text is all you get. That is why a row
the index had to cut says so.

```sh
yidam retrieve 'school funding' --corpora ohio-budget,allen-county
```

A corpus is named either by a nickname this repository declares or by its genesis hash:

```toml
[index.remote.corpora]
ohio-budget = "3f2a9c4d1b70"
```

The nickname is this repository's own. Nothing outside this file knows it, which is why a
result carries the hash. `yidam index push --dry-run` lists the corpora an index holds, with a
row count each. It writes nothing, and it is where the hashes come from.

Only a shared remote index can answer a span. A local `.yidam/index/` is one corpus by
construction. So a `--corpora` against one is not an error. It is not silently honoured
either. The local index answers, and the report reads `scope local`. That is what tells you
your request did not take effect.

### What rests on a node

[Trace a claim to its sources](trace-a-claim.md) or [check a newsroom finding](walkthroughs/investigative-journalism.md#the-question-a-folder-cannot-answer).

`neighbors` follows every link both ways. `--in`, `--out` and `--rel` restrict it, at every hop:

<!-- GENERATED: yidam usage neighbors -->
`yidam neighbors [OPTIONS] <NODE>`

| Argument or flag | Effect |
|---|---|
| `<NODE>` | Node id, e.g. `concept/tailwater.yml` or `concept/tailwater` |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--depth <DEPTH>` | Maximum hops (default 1). Default: `1` |
| `--in` | Follow links in only, at every hop: the nodes that point here, then what points at those |
| `--out` | Follow links out only, at every hop |
| `--rel <RELATIONSHIP>` | Follow only this relationship, at every hop. Repeatable: any one named is followed |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |
<!-- /GENERATED -->

`--in` with `--rel` lists the dependents of a node. This one is from `examples/streamflow`:

```
$ yidam neighbors gage/canyon-outlet --in --rel measured-by --rel downstream-of --depth 5
Canyon Outlet gage — gage/canyon-outlet.yml
2 neighbour(s) within 5 hop(s), inbound by measured-by or downstream-of
  ←- measured-by Tailwater reach  (reach/tailwater.yml)
    ←- downstream-of Lower canyon reach  (reach/lower-canyon.yml)
```

Each node is listed once, at its shortest distance, so a cycle ends. The indent is the distance.
**You name the relationships that carry support.** An ontology declares names and directions, and
not which ones mean "rests on". A node on the list is one to read again, not a defect.

A `--rel` that no class declares and no link carries is reported as a `[warn]` line. It names a
relationship one character away, if there is one. Where every class sets
`edge_policy: exhaustive`, the name is refused as `unlicensed-hop` and the exit is 1. Under
`--format json` the flags and the warnings are in `followed`, and a refusal is in `rejected`.

**The walk stays in this corpus.** It follows no link into the catalog or an installed
dependency. A dependency's node, such as `pkg::class/name`, is refused as a start.

### Asking whether the corpus has words for a question

`covers` takes a question in plain language. It drops the stopwords, then looks each remaining
word up in the names the corpus has written down. Those are its classes, properties,
relationships, node labels and slugs. A class goes by its slug, its label and the names it declares
with `aliases:`. The `aliases:` of a node are not read. It is the same call `serve --mcp` answers, dispatched by
tool name. So `--format json` is the tool's own answer. No model and no index are involved.

```sh
yidam covers 'how many hospitals changed their bed count'
```

Each word prints on its own line, as `matched` or `unmatched`. A matched line names the corpus
word it matched as, and the kinds of name that word was found in. A summary line gives the
share. The unmatched words are the point. They are the terms to rephrase, or the gap to tell a
curator about.

It is advisory, so it exits 0 whether or not the question is covered. A pass means the words are
present, not that the question is answerable. The output says so every time. A question of
only stopwords prints `query-no-terms` in place of a share.

**`--across` says which corpus names each word.** It looks each word up in this corpus and in
each installed dependency, one corpus at a time. A matched line then ends with the corpora that
matched it. This corpus is `.`, and a dependency is the name `tonpa.toml` gives it.

```sh
yidam covers --across 'which parcel is named in a document'
```

```text
covers "which parcel is named in a document" across 2 corpora: ., property (unpinned)
  matched    parcel (as parcel; class, property) in property (unpinned)
  unmatched  named
  matched    document (as document; class, property) in .
2 of 3 words matched (67%) — not covered
spans: ., property (unpinned)
A pass does not mean the question is answerable.
```

`spans` lists the fewest corpora that between them name every matched word. One corpus there
means one corpus has names for all of them. More than one means the question is spread over
several, and `query --across` is the next call. A word that two corpora name needs only one of
them. This corpus is kept where it is one of the two.

- **It reads what `query --across` reads.** A live path dependency is read where it sits, and
  is marked `(unpinned)` wherever it is named. A declared dependency that is not installed is
  not read.
- **A dependency's class files count.** So do the other names a class declares with `aliases:`.
- **With no dependency installed it answers for this corpus.** The first line says that only
  this corpus was read. It is not an error.
- **Without the flag, no line names a corpus.** This corpus and its installed nodes are one list of
  words. A dependency's class files are not read, so its class labels and `aliases:` do not count.

### The query language

[Follow a query through the graph](inside-a-query.md) or [find a recurring incident factor](walkthroughs/incident-retrospectives.md#the-question-a-folder-cannot-answer).

`query`, `pack` and `estimate` share one language. A query is a class anchor and a sequence of
typed hops:

```sh
yidam query 'reach -measured-by-> gage'
yidam query 'concept~"hydropeaking" <-exhibits- reach'
```

**Whitespace around a hop is required.** `-rel->` and `<-rel-` are single tokens, and that is what
lets a hyphenated relationship name be unambiguous. `~"…"` is a similarity anchor. It opens on
`--anchor-k` entry nodes (default 1). An anchor is a starting point, not an answer.
Under `--across` it opens on up to `--anchor-k` entries in each corpus, each through that
corpus's own nodes.

#### Predicates

A step may be filtered by `[…]`, comma-separated. Commas are **and**; there is no **or**.

| Operator | Holds when | Declared types |
|---|---|---|
| `=` | the value equals the operand, compared at the precision the operand was written — so `observed_on=2026-08` matches every day in that month | any |
| `!=` | it does not. On a list, of every element — or `claim_tag: [open, verified]` would satisfy `claim_tag!=open` | any |
| `~` | contiguous, case-insensitive substring of the value's serialized text | any |
| `<` `<=` `>` `>=` | the date, or the number, orders that way | **`date` and `number` only** |
| `?` | written as `prop?` — the node carries no value for it | any |

**Ordering is `date` and `number` only, and asking for it elsewhere is refused rather than
answered.** Comparing a `string` would compare text, ranking `10` before `9` and saying nothing
about it. `yidam query 'reach[regulated<9]'` comes back `unordered-property` with that reason.

**A `number` compares exactly, and `=` on one is numeric.** `reach[length_km>9]` returns the
reach measuring `10`, and `length_km=7.0` matches a stored `7`, so `<`, `=` and `>` are
trichotomous. There is no precision rule: `7` is a point where `1893` is an interval. The
operand is a bare number. The unit is declared once on the class, as `unit: km`, and never
written in a value or a query.

A comparison runs **at the precision the two sides share**. `began<1900-06-01` holds for a
`began: 1893`: 1893 is before 1900 whatever day it fell on. This is deliberately not `=`'s rule.
Ordering at the query's precision would silently drop every node the corpus knows only to the year.

**`?` after an operator means an absent property satisfies it too.** The standing rule is that an
absent property never matches, for any operator including `!=`. `?` is how one predicate opts out
of it, where a reader can see it.

That is what makes the interval question expressible. The filter is a conjunction, and *"ended
after 1893 **or** never ended"* is not:

```sh
# every tenure open at some point in 1893 — the line of office-holders
yidam query 'tenure[began<=1893, ended>?1893] -of-office-> office'

# questions nobody has closed
yidam query 'question[closed?]'
```

`prop?` and `prop>?D` are one character apart and mean different things. The first tests for
absence and takes no operand. The second is a comparison an absent property also satisfies.

#### Counting links

A predicate that starts with `#` counts links, not a property ([RFC-0084](rfcs/0084-a-step-counts-its-links.md)).
`#rel` counts the distinct nodes a node links to over `rel`. `#^rel` counts the distinct nodes
that link to it.

```sh
# every finding that rests on exactly one document
yidam query 'finding[#supported-by=1]'

# every document two or more findings rest on
yidam query 'document[#^supported-by>=2]'
```

Two links to one node count once, which is how an edge's `cardinality:` counts. A node with no
such link counts zero. A count takes `=`, `!=`, `<`, `<=`, `>` and `>=` against a whole
number. It is checked as the hop it counts, so a relationship the class may not author is
`unlicensed-hop`. `retrieve --where` refuses a count, because it filters nodes without their
links.

A count of zero finds the ends of a relationship declared `acyclic:`:

```sh
# the units that can be taken first: they require nothing
yidam query 'unit[#requires=0]'

# the wording in force: nothing amends it
yidam query 'section[#^amends=0]'
```

Every node that ties is in the answer. `query` prints 50 by default; `--limit <n>` raises that.
A node inside a loop has no zero count, so it is missing.
`edge-cycle` is the lint check that names it. No command lists the whole order between the two
ends. [RFC-0089](rfcs/0089-an-edge-declares-it-never-loops.md) says why, and gives a one-line
sort over `yidam graph --format json`.

#### Filtering a hop

A hop may be filtered too, on a **link qualifier**: a key the class declares under an edge's
[`qualifiers:`](configuration.md). The brackets go between the relationship and its arrow.

```sh
# every site with a pending permit
yidam query 'agency -permits[status=pending]-> site'

# the same links, walked backwards
yidam query 'site <-permits[status=pending]- agency'

# every site permitted by a link that gives no status
yidam query 'agency -permits[status?]-> site'
```

It takes `=`, `!=` and `?`. As on a node, a link without the key matches only when `?` asks. So
`status!=pending` leaves it out, and `status!=?pending` keeps it. Commas are **and**, over one
link. Where two links join the same nodes, one matching link is enough.

**`=` is exact here.** On a node's property it also matches a longer value that continues with a
`-`. A link qualifier's values are a closed list, so `status=issued` never matches
`issued-with-conditions`.

A name no class declares for that relationship is refused as `undeclared-property`. A value
outside the declared list is refused as `unsatisfiable-predicate`. Both messages list what is
declared. When the filter leaves no link to follow, the `absence` says how many links were there.

`--at` and `--between` read the qualifier, and its declaration, from the revision asked about.
`--select` cannot project one. The MCP `query`, `pack` and `estimate` tools take the same filter.
`gather` and `intersect` report one as unaligned, because a correspondence
does not map link qualifiers.

| Flag | Applies to | Effect |
|---|---|---|
| `--select` | `query`, `estimate` | Fields to project: `node`, `class`, `label`, `description`, `body`, `properties.<name>`. A list of scalars prints comma-joined; a quotation or a list of records prints as JSON |
| `--limit` | `query`, `estimate` | Bounds the *projection*, not the traversal — the reported count is always the full one (default 50). With `--paths`, the number of paths printed (default 5) |
| `--budget` | `pack`, `estimate` | Approximate token budget, 1 token ≈ 4 chars. `pack` is **unbudgeted by default**, because a default budget would silently truncate the first pack anybody builds |
| `--at <ref>` | `query` | Answer as of a commit, reconstructed from git objects; the working tree is never touched |
| `--between <a..b>` | `query` | Answer at every corpus-touching commit in the range, as a series |
| `--dependency <name>` | `query` | Answer from a pinned path dependency at its locked commit: `--root <path> --at <rev>`, both read from tonpa |
| `--across` | `query` | Query installed dependencies too. Every result says whose corpus it came from, and no hop crosses a corpus boundary. An anchor enters each corpus through its own nodes |
| `--across` | `covers` | Look each word up in every installed dependency too, and name the corpora that matched it. `spans` lists the corpora a fully covered answer would need |
| `--paths <from> <to>` | `query` | Print the typed paths between two nodes, shortest first. Each one is a query that returns `<to>` when run. Takes no query |
| `--max-hops` | `query --paths` | The longest path searched (default 4). A cut-off search names the nearest length that would connect |

**An empty answer says which dependency to look in.** A query that matches nothing reports
`absence.elsewhere`, the installed dependencies that hold the class it asked for. Each
dependency is asked whether it names the class. It may do so by its slug, by its label, or by
another name the class declares with `aliases:`. A dependency is listed only if it also holds an
instance.

The message offers `--across`, which asks each dependency by the same names. Where the dependency
calls the class something else, the message gives that name, and the rows show it. A
`class-resolved` line under the answer says which word matched. Where the word names two of the
dependency's classes, `--across` chooses neither. The message names both, so query that corpus for
one of them.

### `migrate` subcommands

A class definition cannot be corrected in place once the class contract gates. Editing it puts
every instance in violation until each is fixed by hand. These do both halves together and write a
record of what they touched.

| Subcommand | Changes |
|---|---|
| `class` | Rename a class: its definition, its directory, and every edge that named it |
| `property` | Rename a declared property on a class and on every instance carrying it |
| `retype` | Change a declared property's type; requotes an instance value where only the quoting differs, refuses the rest |
| `value` | Rename one value of a declared `values:` set, on the declaration and on every instance holding it |
| `edge` | Point a declared relationship at a different class, and drop the mirror its old target held |
| `promote` | Turn each entry of a list property into a node of its own class, linked back to its owner |
| `move-property` | Move a property's declaration and its values to another class |
| `move-edge` | Move a relationship's declaration and its links to another class |
| `remove-property` | Remove a property's declaration and every value held under it |
| `remove-edge` | Remove a relationship's declaration, at both ends, and every link made by it |
| `split` | Declare a new class as an old one is, and move the instances you name to it |
| `merge` | Move every instance of one class to another, and delete the class |
| `retire` | Delete classes that have no instances, and every edge declared at them |
| `scaffold` | Write another harness's entry point, or the hooks around an agent's tool calls. Changes no class |

#### Migrations a release has dropped

A **one-time lift** moves a corpus off a shape an earlier release wrote, and a corpus runs it once. A
lift is carried for twelve minor releases, counting the one that introduced it. The next minor
release drops it. `cli/v0.38.0` is the last release that has these:

| Lift | Introduced in | What it did |
|---|---|---|
| `references` | `cli/v0.12.0` | [Moved a reference out of an evidence tag](anatomy-of-a-tag.md#migration-of-existing-tags) into the node's `references:` |
| `findings` | `cli/v0.13.0` | Moved a paragraph that `propose` wrote into prose to a `yidam:` record |
| `routes` | `cli/v0.16.0` | Put the `yidam routes` block into `AGENTS.md` |
| `scaffold`, with no `--entry` | `cli/v0.17.0` | Marked what a re-vendor updates in `ci.yml` and `CLAUDE.md`. From `cli/v0.24.0` it also added the loop's hooks |
| `locations` | `cli/v0.19.0` | Rewrote a location of kind `doi` or `pmc` as `kind: identifier` |
| `pins` | `cli/v0.27.0` | Pinned a `file` location to the commit its prose dated a read at |
| `used-by` | `cli/v0.27.0` | Deleted each catalog entry's `used-by:` list |

`yidam doctor` reads the release your `.yidam.toml` pins. Its `retired` check names each lift your
corpus may not have run, and the release to install. Install that release, run the lift, commit, and
upgrade again. [Versioning](versioning.md) states the rule.

`retype` converts an instance value where the two types differ only in how the value is
written. A `number` is an unquoted YAML number. So retyping to `number` unquotes `"24"`, and
retyping to `string` quotes a bare `24`. Each is a repair `property-type` already names. A value
holding no number — `about 24`, `~24` — is refused, and the refusal says what it tried. A retype
into `string` on a property that declares `values:` is held to the set. An instance outside it
is reported and blocks. Widening the set or fixing the value is the author's call.

`value` renames one item of a closed set. The set is closed, so neither half can go first. It
rewrites the item on the declaration and the value on every instance holding it, in one event.
The quoting follows what was written. A value outside the set is refused. So is a rename onto a
value the set already holds, which would merge two.

`edge` is for the class that authors the relationship. One that the class declares `direction: in`
is refused, and the report names the class that authors it.

`promote` is for a list that has outgrown its node. Each entry becomes a node, and the list goes
from every instance and from the class:

```sh
yidam migrate --dry-run promote model parameters parameter --name-from symbol --cites source
```

| Option | Does |
|---|---|
| `--name-from <key>` | Makes each filename from this key of the entry. The default is `name` |
| `--cites <key>` | Reads this key as a catalog entry, and writes a `cites` link instead of a property |
| `--map <key>=<property>` | Renames a key on the way |
| `--also <class>` | Promotes the same list from a second class |
| `--link <relationship>` | Names the link back to the owner. The default is `<to>-of` |

Values keep the bytes they were written with. A class that does not exist is drafted from the
entries. A class that does exist holds the entries to what it declares.

A name for a new class is refused where any class declares it with `aliases:`. Remove the alias
first, or choose another name.

**An entry with nothing to be named by is refused.** So are two entries that would share a
filename. The report gives the line of each. A `required` property no entry supplies is reported
and left to you.

`move-property` and `move-edge` are for something declared on the wrong class. The declaration
moves. Each value or link then goes to the instance of the new class its owner is linked with:

```sh
yidam migrate --dry-run move-property scene lineage band --assign birmingham=napalm-death
yidam migrate --dry-run move-edge recording "covers material by" session
```

| Option | Does |
|---|---|
| `--via <relationship>` | Follows only this relationship when looking for the linked instance |
| `--assign <from>=<to>` | Names the instance one value or link moves to. Repeat it for each. An instance in a directory below its class is named by its path there, as `up/tailwater` |
| `--keep` | `move-property` only. Leaves the declaration, and any value with no single destination, on the class it came from. The report lists each value left |

**A value linked with no instance of the new class, or with several, is refused** until
`--assign` names one. So are two different values that would land on one instance. A link's target
is respelled for its new file, and the declaration at the other end follows. An edge declared
`direction: in` is refused, and the report names the class that authors it.

`remove-property` and `remove-edge` delete, so each says what it deleted. The dry run prints every
value and link, and the migration record keeps their source text under `removed:`, by file:

```sh
yidam migrate --dry-run remove-property criterion decidable
yidam migrate --dry-run remove-edge label implies --target definition
```

`--target <class>` narrows `remove-edge` to the declaration naming that class, and the links that
land in it. A property a metric or `alias_properties` reads is refused until that reader goes. An
edge declared `direction: in` is refused, as for a move.

`split`, `merge` and `retire` change which classes there are:

```sh
yidam migrate --dry-run split reach canyon lower-canyon upper-canyon
yidam migrate --dry-run merge canyon reach
yidam migrate --dry-run retire canyon
```

An instance that changes class moves to the new directory, and keeps its path below it. So
`reach/upper/x.yml` becomes `canyon/upper/x.yml`. It keeps its age through `moved-from:`.

`class`, `split` and `merge` all move nodes. Each one respells every link to a moved node. It also
respells each Markdown link, `cites:` entry and `references:` entry that names one. They edit the
same files as `yidam rename`.

- A link to the class file, or to a directory that moves whole, follows a class rename.
- After a merge the class file is gone. A link to it, or to its directory, stays as it was.
- A file that is not yours to edit stays too: a sealed record, or a region that
  `.yidam/authorship.yml` declares.

The report lists each line that stays. `--dry-run` prints the same lists.

- **`split`** copies every property and edge of the class file, so nothing an instance holds goes
  undeclared. Every edge at the old class is declared at both. The new label and description are yours to
  write. `remove-property` and `remove-edge` then narrow each class.
  - The old class keeps its `aliases:`, and the new class is written without any.
  - An alias of the old class that is the new class's name is dropped. The migration record keeps it
    under `removed:`.
  - A new name that a third class declares as an alias is refused.
- **`merge`** keeps the declarations of the class that stays. It is refused where the two classes
  declare one property differently, or where both have an instance at one path. It is also refused where an
  instance holds a property that class does not declare. A link that would be left undeclared, at
  either end of the deleted class, stops it too.
- **`retire`** is refused while the class has an instance, or while a node links to the class file.

`merge` and `retire` keep the source text of each deleted declaration in the migration record,
under `removed:`.

**A class change names its decision.** Every subcommand from `class` to `retire` in the
table writes a migration record that names a decision record. Pass `--decision <id>` before the
subcommand to name one you have written. Without it, one is drafted in `.yidam/decisions/`, and its
rationale is marked `[open]` for you to write. [RFC-0093](rfcs/0093-a-restructuring-is-one-command.md)
has the argument. Running one migration a second time writes a second pair, ending `-2`.

**A record marked `unfinished: true` is a run that stopped partway.** It holds each file as it was
under `before:`. Put those back, delete the files under `creating:` and the record, and run again. Until then every
`migrate` subcommand is refused, with `--dry-run` too. So is one run beside a record that does not
parse. `yidam doctor` fails on both, on its `migration` row.

**`rename`, `class`, `split` and `merge` also edit `.yidam/lint-baseline.yml`**
([#3462](https://github.com/rigpai/yidam/issues/3462)). An entry on a node that moves names the new
path, and keeps its `since` and `note`. A name in its `detail` follows where the new words are certain.

- A baseline that cannot be read stays as it was, and the report names it.
- A `node:` that cannot be rewritten as text refuses the command. Write it on one line.
- A move can end a finding, such as a link the old class did not allow. Its entry is then stale.
- A move can also cause a finding. No entry accepts that one.

**`rename` and `migrate` stage nothing.** Each writes to the working tree and leaves the index as it
was. It then prints the `git add` that stages what it wrote, and the subject to commit it under:

```
stage: git add -A .yidam/corpus/concept/changed.yml .yidam/corpus/concept/example.yml …
commit: migrate: concept/example.yml → concept/changed.yml (1 inbound link(s) rewritten)
```

- Run the `stage:` line first. Without it, `git commit` records none of the change.
- It stages each file whole, so your own unstaged edits in those files go in too.
- It names up to ten files. Past ten it names their directories, such as `.yidam/corpus`, and those
  can hold other edits of yours.
- Commit one of these commands before you run the next. If you do not, the line can become
  `git add -A .yidam`, which stages the changes of both there.
  - **It then also stages every other edit and every untracked file under `.yidam/`.** Read `git status` first.
  - It widens where a tracked file under `.yidam/` is missing that this command did not move or delete.
  - It also widens where a file it names already had unstaged edits, and `.yidam/` holds another unstaged change.
  - Your own deletion or edit looks the same as an earlier command's, so it widens the line too.
  - It does not name a file outside `.yidam/` that only the earlier command edited, such as a page in `docs/`.
    Stage that one yourself.
- What you had staged stays staged, and goes into the same commit. A staged edit to a node that moved
  is still staged at the old path until you run the line.
- A path git ignores is left out and listed.
- Write a drafted decision's rationale before you stage it.
- `--format json` lists the paths of the `stage:` line under `to_stage`, relative to `root` and not
  quoted. A script runs `git -C <root> --literal-pathspecs add -A -- <paths>`.
- **If `to_stage` is empty, do not run `git add`.** With no paths, that command stages every change in
  the repository. The array is empty where nothing was written, where git ignores all that was, and
  outside a git repository.
- JSON omits a path git ignores and does not say so. Only the text report lists those.

Git pairs the two paths of a move by their content, at 50% or more in common. `git log --follow` then
reads through it. A short node can fall below that. In a class rename, so can one whose links are
mostly to its own class. Yidam reads `moved-from:`, so its ages carry either way.

### `propose` is deliberately small

[Follow a proposal into Git](inside-a-proposal.md) or [see how expired evidence prompts a draft](walkthroughs/assurance-case.md#the-question-a-folder-cannot-answer).

Four acts only. `open` records a finding's question against the node it is about. `withdraw`
deletes a node this corpus declared over-collected via `[propose] withdraw_uncited_after`.
`close` retires a question this command opened whose finding stopped failing the gate.
`revise` adds one declaration to a class, where `[propose] revise_class_after` instances already show
it is missing.

Under `[propose] open_gap_after`, `open` also records [a question raised from usage](#a-question-raised-from-usage).

Nothing merges itself and nothing synthesizes — no node is linked, no claim is re-tagged, no node
is authored. It writes git objects and one ref. The working tree, the index and `HEAD` are
untouched, so it is safe to run mid-edit. [RFC-0020](rfcs/0020-proposal-surface.md) has the
argument for why the surface is this small.

`revise` reads three rows of `yidam fit`:

| The row | What is drafted |
|---|---|
| A relationship instances author and the class does not declare | an `edges:` entry for each class it lands on |
| A set the description of a `string` property lists, as `a \| b \| c` | `values:` holding that set |
| A class with no `edge_policy:`, whose instances keep coining | `edge_policy: characteristic` |

`edge_policy: exhaustive` is never drafted. A set is skipped, with the reason, while an instance
holds a value outside it. No instance is changed.

#### A question raised from usage

Set [`[propose] open_gap_after`](configuration.md#propose-open_gap_after) to a number of calls.
`propose` then drafts an `open:` question for each gap that many recorded calls have hit:

| What the calls found | Where the question goes |
|---|---|
| A declared class with no instance | That class's `.ont.yml` |
| A declared relationship no instance authors | The `.ont.yml` of the class that declares it |

**The question says it was raised from usage, and by how many calls.** Nobody asked it in those
words. It holds the declared name and the count, and nothing a caller typed.

It is skipped, with the reason, when several classes declare the relationship or none does. It is
not drafted once the corpus has filled the gap, or while the question stands in the class file.

The other reasons a call records are not drafted. They are about one question's words, or about the
nodes it reached. `yidam fit` lists them.

Once the class has an instance, or the relationship is authored, `propose` drafts a `close:` for the
question. If the gap still stands and you do not want the question, remove its record and decline
it. Otherwise the next run drafts it again.

#### A question in a class file

A usage question sits in a class file, under `yidam:`. So does a question about a lint finding on
the class. `yidam open-questions` lists each one after the nodes, by its check. The `questions`
clock in `yidam due` counts and ages it. `--format json` holds its words too, in `class_questions`.

`yidam status` and the MCP `open_questions` tool count nodes only, so their figures leave it out.

`propose` drafts a `close:` when `lint` no longer reports the finding at any severity. It never
removes a record you wrote or edited, or one a reader left. When the finding is gone from a record
you edited, the run says so. Removing it is then yours.

A class file holds one question for each check. Its question stands while `lint` reports that check
there, even about another finding. The run then lists the finding that has no question, and names the
question that stands.

#### A question on a node

`propose` closes a question on a node or a catalog entry once its finding stops failing the gate. The
`close:` commit says which of these happened:

| What became of the finding | What the commit says |
|---|---|
| No check reports it | The finding is gone |
| `lint` reports that check there only in other words | `lint` no longer reports it in these words. What it reports may be the same finding changed |
| `lint --bless` put it in the baseline | The baseline now forgives it. `lint` still reports it |
| It is no longer an error | It no longer fails the gate. `lint` still reports it |

Many findings name or count other nodes, so an edit elsewhere can change their words.

A node gets one question for each check, about the first finding there that fails the gate. Say that
finding is fixed and another still fails. `propose` then drafts a `close:` for the first and an `open:`
for the other. A finding whose words changed is treated the same way.

A question whose check this build did not ask is left standing. So is one whose check no build knows.
Removing that one is yours.

Blessing a finding is this corpus answering for it, so its question closes. If the entry expires, the
finding fails the gate again and `propose` asks again. A class file is held to more: a blessing does
not close a question there.

#### A question in a decision record

A decision record in `.yidam/decisions/*.yml` takes a question too, under `yidam:`. It is asked and
closed as one on a node is.

The rest of the file is yours. `propose` never removes a record you wrote or edited. It adds nothing to
a `yidam:` block that you wrote in, such as one with a comment. The run lists the finding instead, with
the reason. `yidam cluster land --drafts` refuses a draft that changes anything else in the file.

`yidam open-questions` and the `questions` clock do not read decision records.

### Reviewing what `propose` drafted

[Inside a proposal](inside-a-proposal.md) walks through a review in a disposable repository.
[Review two dependent drafts](two-agents.md) to see how a failed pick affects the review branch.

`yidam propose list` shows every open `propose/*` branch, whoever wrote it. Each draft is listed
with its commit, its verb and the files it changes. It says whether the current branch still holds
the commit the proposal was drafted from. It marks a draft the branch already holds, and one a
decision record declined.

`yidam propose accept` takes the drafts you name onto the current branch and runs the gate over
the result:

```sh
yidam propose list
yidam propose accept 57f3909 a1b2c3d
```

**Either every draft you name lands, or the branch stays where it was.** A non-zero exit always
means the second. Nothing is pushed, and the proposal branch is not touched.

| What it meets | What it does |
|---|---|
| `.yidam/` is uncommitted, or something is staged | Refuses. The gate would judge those edits too |
| An unstaged edit elsewhere | Leaves it alone. If a draft changes that file, nothing is taken |
| A conflict | Aborts, and names the files. It also names an earlier draft on the same file that you left out |
| A finding the drafts bring to the gate | Puts the branch back, and prints the finding |
| A gate that was already red | Takes the drafts, and lists what still fails |
| A draft that lowers `escalate_after` or `expire_after`, so that a finding fails | Takes the drafts, and says that they brought it |
| A baselined finding that a draft fixes | Takes the drafts, and says to run `yidam lint --bless`. It names each expired finding a blessing leaves red |
| A finding that a draft moves to another line | Takes the drafts, and names both lines. If the baseline holds the finding, blessing it drops its `note` and restarts its `since` |
| An `expire_after` that no decision record argues | Takes the drafts and says so, unless a draft caused it |

It says `The gate passes` only where `yidam lint` exits 0 on the same tree.

A red gate is not refused, and that is deliberate. An `open:` draft records a failing finding and does not fix it.

Findings are counted, as `lint` counts them. A second finding of one check on one node is a failure the
drafts bring. A draft that fixes one and adds another of the same check on that node brings none.

A seat's position on `propose/elector/*` is refused here. It belongs on that seat's `ma/` branch.

#### Refusing a draft

**Deleting the branch refuses nothing for long.** The same draft comes back at the next `HEAD`.
To refuse it for good, name it under `declines:` in a decision record and commit that:

```yaml
id: low-flow-stands-alone
summary: Nothing cites low-flow yet, and it stays.
declines:
  - node: .yidam/corpus/concept/low-flow.yml
    finding: orphan-in
  - class: well
    edge: near        # or `values: <property>`, or `edge_policy: characteristic`
```

A finding's draft is named by its node and its check. The commit's `Finding:` trailer holds both.
One entry covers every verb, so a declined withdrawal does not come back as a question.
A class change is named by its class.

A question raised from usage is named the same way, as `finding: usage/class-unpopulated/well`.
That holds the gap whole, so it stays refused when the count grows or another class declares the name.

`propose` lists each one as withheld, beside the record that declined it. The finding still fails
the gate. A `node:` entry that held nothing back is reported too, since its path may be mistyped.
A decline stands until another record names this one in `supersedes:`.
[RFC-0020](rfcs/0020-proposal-surface.md#what-a-reviewer-does) has the argument, and
[RFC-0096](rfcs/0096-the-ontology-is-revised-in-a-dialogue.md) has it for class changes.

### `gather` cites its peers and merges nothing

A gather asks every installed `tonpa` peer one question. You write it in `.yidam/gathers/<name>.toml`:

```toml
question = "What peak discharge has each gage recorded?"
query    = "gage[state=VA]"   # a path in this corpus's own classes
answer   = "peak_cfs"         # the property whose value is the answer
key      = "station"          # optional: answers under one key are compared
lands_as = "question"         # the local class the question node is written as

[peers.usgs]
classes    = { gage = "station" }
properties = { station = "usgs_id", peak_cfs = "flood_peak", state = "state" }
```

Each `[peers.<name>]` says which of that peer's classes and properties mean yours. Nothing is matched by spelling.
A class or property the correspondence leaves out makes that peer `unaligned`, and it is not asked.

A peer table may also be written the way a binding's layer is:

```toml
[peers.ridgeline]
classes       = { paper = ["main-track-paper", "position-paper"], reviewer = "referee" }
relationships = { reviewed_by = { relationship = "reviews", direction = "reversed" } }

[peers.ridgeline.properties.paper.main-track-paper]
title = "name"

[peers.ridgeline.properties.paper.position-paper]
title = "heading"
```

A list asks one of your classes of several of the peer's.
Nested `properties` name a property per pair of classes. Write a peer's `properties` flat or nested, not both.
A bound relationship lets the query hop over it, or count it with `#rel` or `#^rel`.
`direction = "reversed"` means the peer writes the link from the other end.
A peer whose maps leave out a relationship the query names is `unaligned`.
So is one where a class the query lands on has no `answer` or `key` bound.
The query takes no `~"…"` anchor, and every step names a class.

`yidam gather <name>` translates the query per peer and runs it against the pinned bundle.
Every answer becomes a `cites:` entry with the package, node, the bundle's commit, and a verbatim span.
It lands as one `? …` node on `propose/gather/<name>/<head>`, as an `open:` commit.
Peers that give different answers under one key get a second `?` node citing each answer.

The first node is `gather-<name>.yml`, in the directory of the `lands_as` class.
So `<name>` is what a node's name may be: lowercase letters, digits, and single hyphens between them.
Another name, such as `a--b` or `a-`, is refused before a peer is asked.
Each disagreement has its own file, `gather-<name>-<key>.yml`.
A name holds lowercase letters, digits and single hyphens, and has at most 160 characters.
A key that does not fit is shortened. A short hash of the whole key then follows it.
So `C` and `C++` are both `gather-<name>-c-<hash>.yml`, with two hashes.

A gather stops before it writes a branch where it would replace a file that another gather wrote.
For example, `peaks` with a key `c` and a gather called `peaks-c` both name `gather-peaks-c.yml`.
The node's description says which gather wrote it, and the receipts say so where you rewrote that.
A file that you wrote yourself is replaced on the `propose/*` branch, for you to review.

A gather leaves its own file alone once you change it, for example to answer the question.
It names each such file, under `landed.left` in the JSON report, and proposes the rest.
It compares the file's sha256 with the one its receipts hold, so any change counts.
To ask a question again, remove its file, commit that, and run the gather again.
A file that no receipt of the gather lists counts as one you wrote yourself.

Nothing is imported, no edge is drawn, and no claim is merged. Deciding between answers is yours.
Every peer is reported: `answered`, `empty`, `unaligned`, `refused`, `missing` or `undeclared`.
A live path dependency is `refused`, because a working tree has no commit to cite.
A pinned path is asked from its copy under `.yidam/tonpa/`, at its locked commit.
A repeat over unchanged peers writes nothing and reports `unchanged`.
Each asked peer gets a receipt at `.yidam/runs/gather/<name>/<peer>.yml`, in the first commit.
Its `outputs` are the files that run wrote.
Its `earlier_outputs` are the files that only earlier runs wrote, such as one it left alone.

### `dispatch` runs an agent seat and proposes what it wrote

An agent seat declares what runs it in `.yidam/sangha/dispatch/<name>.toml`, on its own `ma/<name>` branch:

```toml
model   = "claude-opus-4-8"          # must equal the row's Model
version = "1"                        # must equal the row's Version
run     = ["sh", "elector.sh"]       # the argv
reads   = ["elector.sh", ".yidam/corpus/**"]
config  = ["elector.sh"]             # the files hashed into Config
pass_env = ["ANTHROPIC_API_KEY"]     # optional: variables it is handed, hashed into Config
```

Every key of this file is [experimental](#stability): a minor release may change or remove one, with an upgrade note.

`yidam dispatch <question> --seat <name>…` reads the declaration, the registry row and the corpus at each seat's tip.
A row must already record the model, version and config hash. A seat whose row does not is refused, and the report gives the hash to record.
A human seat is refused.

The elector runs in a scratch tree with `$YIDAM_SEAT`, `$YIDAM_QUESTION`, `$YIDAM_POSITION`, `$YIDAM_MODEL`, `$YIDAM_MODEL_VERSION` and `$YIDAM_CONFIG_DIGEST` set.
It gets the same base environment as a step, plus the names in its `pass_env`, and nothing else.
It may write `.yidam/sangha/positions/<name>-<question>.md` and its commitments file, and nothing else.

The position and a receipt land as one `open:` or `revise:` commit on `propose/elector/<name>/<question>/<tip>`.
The seat does not move until you take the commit: `git merge --ff-only <proposal>`, or `git cherry-pick -S <proposal>` if the row binds a `Key`.
A repeat over an unchanged tip reports `unchanged`. `--dry-run` runs the elector and writes no branch.

The report derives `independence:` over the seats that ran and never counts positions.
The command exits non-zero if any seat is refused or fails.

### `cohort` reports about the prelude, not about a corpus

`replay` and `kuten check` answer about *a* corpus. Neither can see that a rule lost
everywhere. That is the question
[`docs/post-genesis-measurement.md`](post-genesis-measurement.md) had to ask by hand.

```sh
yidam cohort ../repo-a ../repo-b ../repo-c
```

The rows are norms and the columns are repositories. A rule every derivation fails is one
finding about the rule, not five findings about five corpora.

Read-only: nothing is checked out and nothing is written. It is safe against repositories
somebody is working in, and it exits zero however much lost.

Two controls, both printed rather than divided out. A repository whose *vendored* prelude does
not state a rule is reported as `vintage`, never as having broken it. Members are ordered by
authored commit count, the count beside every row. No rate is normalised by age.

A rule a repository never had the chance to break is `unmeasurable`, not kept. Every share is
quoted over the repositories the question could be asked of. Norms that **held** are reported
too: a negative result about coverage is the only durable record that coverage was checked.

A rule git could not be asked about is `unread`, with git's reason. It is in no share. A
repository whose history git cannot read is not surveyed at all, and is listed with the reason.

Members are lettered rather than named. Most derived repositories are private, and this report
is written to be pasted somewhere. `--paths` opts back in.

One section is a measurement with no verdict per member: **accretion**. It fits the two
candidates RFC-0028 named for `inquiry`'s retired `classes` bands. Each is replayed over every
member's history. A candidate any member leaves as it ages is printed as rejected.
The trailing window is read over the last 25, 50 and 100 authored commits.
RFC-0028 names no window, so the candidate is rejected only if it fails at all three.

Each member also carries `upstream`: how many commits cite an issue on the template's tracker.
It is a count. No norm is scored on it.

### `run` is a plan, and only an operational commit advances your branch

`.yidam/capabilities.toml` declares what may run. Per entry: a `kind`, the argv to invoke, the
globs it `reads` and `writes`, and the commit verb it authors.

The `kind` is one of the three capability types the domain computer is built from —
`calculator`, `connector`, `featurizer`. All three are declarable and only a calculator
is invoked. A plan holding one of the other two is refused before any of it runs. The refusal
names the step, its kind, and why that kind is not invoked. A connector reaches a network and a
credential path. Feature engineering is declarable and not yet built.

```toml
[capability.travel-tier]
kind   = "calculator"
run    = ["sh", ".yidam/capabilities/travel-tier.sh"]
reads  = [".yidam/corpus/**", ".yidam/capabilities/**"]
writes = [".yidam/computed/**"]
verb   = "compute"
```

`yidam run travel-tier` checks the declared `reads` out of `HEAD` into a scratch directory. It
invokes the step there, with `$YIDAM_IN`, `$YIDAM_OUT`, `$YIDAM_STEP` and `$YIDAM_INPUT_COMMIT`
set. A step whose `reads` admit a corpus node gets a fifth, `$YIDAM_GRAPH`. It names a file
holding the corpus as `yidam` parsed it. Classes, labels, properties, and every link with its
target already resolved. So a calculator writes no parser of its own.
A list arrives one row per item, keyed `<key>[<i>]`. A record in a list adds one row per field,
keyed `<key>[<i>].<field>`.

That file is sliced to what the step reads. Its digest is part of the input state. Changing how
`yidam` resolves a link therefore makes every calculator's step stale. A step that reads no corpus
node is handed no `$YIDAM_GRAPH`. The name is removed from the environment rather than left empty,
so a script can test for it. A step whose `reads` cover a table a `dataset` entry declares gets
`$YIDAM_TABLES`. It names a JSON file holding those declarations. Its digest, with the declarations
of the tables the step writes, is part of the input state. Each table the step reads is checked as
`lint` checks it, before the step starts. Each one it writes is checked after, and a failure
commits nothing.
Beside those, the step gets only `PATH`, `HOME`, `TMPDIR`, `LANG`, `LC_*`, `TZ` and `TERM` from
the caller's environment. Everything else is cleared, credentials included. A step that needs
another variable names it in `pass_env`, for example `pass_env = ["AWS_PROFILE"]`. A name listed
there is handed on even when it is a credential. A typed calculator is handed no environment, so
it may not declare `pass_env`.

A step's process has a deadline. It is ten minutes unless the capability declares another:

```toml
[capability.travel-tier]
deadline_seconds = 7200
```

The step runs in a process group of its own. Past the deadline `yidam run` kills every process
in that group. It then fails with exit code 2, and commits nothing for that step. The message
names the step, the deadline, and how long the step ran. Steps earlier in the plan have landed.

The step is over when its process has exited and its output has closed. A job the step started
and left running holds that output open. So the deadline covers that job too, and the kill
reaches it. A process that left the group, with `setsid`, is not reached.

If `yidam run` is interrupted, a watcher process ends the step's group. It asks first, and kills
two seconds later. It needs `sh`.

On Windows there is no group and no watcher. The step's own process is killed at the deadline.
What it started runs on. The run still fails at the deadline, and does not wait for those.
They inherit the pipe `yidam run` writes to, if it has one. A program reading that pipe to its
end waits for them.

`deadline_seconds` is a whole number of seconds above zero. Any other value is refused when the
manifest loads. A typed calculator is no process, so it may not declare one. Its `calls` budget
bounds it. An elector that `yidam dispatch` runs has no deadline.

**A local `yidam run` executes the corpus's code as you.** The scratch directory, the cleared
environment and the deadline catch mistakes. None of them is a sandbox. A step can read and
write whatever your account can, and reach the network. For a corpus you did not write, run it
on [a cluster](cluster-runs.md). A pod and a network policy contain each step there.
What the step wrote lands on the current branch, with a receipt at `.yidam/runs/<step>.yml`.
The receipt names the input commit and every digest.

A re-run can write the outputs it already committed. Then its receipt differs only in its input,
and it lands no commit. It adds a line to a note on the committed receipt, in
`refs/notes/yidam-runs`. The next run reads that note. A step whose input moved and whose answer
did not is fresh. The JSON
report names the note under `noted`. Notes are not fetched or pushed by default. `yidam doctor`
warns when a clone holds them and no remote fetches them. It also warns about an output that
contains its own input commit.

Some consumers require that commit in the output. Name each such output by its path under
`stamps_input_commit = ["<path>"]`. A `writes` glob must cover it. A re-run then compares that
output with its commit masked, and `doctor` reports it as declared. A declared output that no
longer carries the commit is warned on as stale.

Both declarations are load-bearing. The step sees what `reads` resolves to and nothing else. It
cannot quietly depend on a file it did not name. A step that writes outside `writes` is refused,
with nothing committed.

**What a step writes must read.** Every `.yml` and `.yaml` output must parse as YAML, and every
`.json` as JSON. A refusal quotes the line the parser stopped at. A file directly under
`.yidam/computed/` is held to the signal-table rules `yidam doctor` applies. They are checked over
the tree the commit would have. So a row keyed on a missing node is refused, and so is a name
another committed table claims. A computed `.yaml` is refused, because the reader lists `.yml`
only. A defect in a file this step did not write does not block it. Anything else, such as a
TSV or a nested report, has to be UTF-8 and nothing more.

**The calculator kit reads the graph and writes the table.** `yidam/prelude/kit/` holds it twice.
`yidam_kit.py` is Python 3.9 or later. `yidam_kit.rs` is one Rust file to include by path. Both
use only their standard library. A derived repository vendors them under
`.yidam/.vendor/prelude/kit/`, so a step lists that path in its `reads`. `read()` parses
`$YIDAM_GRAPH`, and `signals(rows, method=…)` writes a table every reader reads back as given.
`table(path)` reads a declared table into rows typed by its columns, from `$YIDAM_TABLES`.
`yidam`'s tests hold both kits to its own reader and writer. `examples/streamflow` runs one as
`travel-support`.

**The verb decides the destination.** An operational verb advances the current branch. An
**epistemic** verb — `establish`, `revise`, `resolve` — loads and runs just the same. But its
commit lands on `propose/<head>`, and the branch does not move. A person merges that branch to
accept it, or deletes it to reject it. So a run may open a question and may not decide one.

There is no route field and no policy key. A corpus that could write that permission for
itself could license its own runs to author `establish:` on its baseline.

It writes git objects and refs: the current branch, `propose/<head>`, or both when a plan holds
both kinds of verb. The working tree and the index are untouched, so it is safe to run mid-edit. It therefore leaves your checkout behind `HEAD`. The report says so, and names
the path-scoped `git restore` that syncs it. A re-run whose inputs have not moved writes no commit
at all.

A manifest is a plan. An entry's `after` names the steps it waits for. `yidam run travel-tier`
runs that step and everything it comes `after`, dependencies first. `yidam run` alone runs the
whole manifest.

**One invocation moves the branch once.** Each step is checked out from what the steps before it
wrote. The operational steps then land together, one commit per run of consecutive steps with one
verb. Eight `compute` steps land as `compute: 8 steps — 23 files written at <parent>`, whose body names
each step. A step's receipt names that parent, which is on the branch. If any operational step
fails, or the branch moves meanwhile, nothing lands and no note is written.
[RFC-0067](rfcs/0067-one-landing-per-plan.md) has the design. An `after` that forms a cycle is refused with the cycle named, and nothing runs.
A step may not come `after` an epistemic one. That step's output is on `propose/<head>`, not in
the tree a dependent is checked out from. So every epistemic step runs last, at the head the
branch steps leave.

A step whose input state matches its committed receipt is skipped, not invoked. The report names
each skipped step and why. A step that reads what the repository does not hold declares
`ageing_days`. It is re-run on that cadence even when its inputs have not moved. On the branch,
that re-run lands a commit even when the answer is the same. The commit records the check. An
epistemic re-run that reproduces its pending proposal lands nothing. The proposal already holds
that answer.

`--dry-run` resolves the plan and reports what is stale. It invokes nothing and writes nothing: no
commit, no ref, no receipt.

A receipt that a later yidam wrote stops the run before any step, with exit code 2. The message
names the receipt and its format. It also names the release to install, where `.yidam.toml` does.
`--dry-run` stops the same way.

[RFC-0026](rfcs/0026-orchestrator-layer.md) has the argument for what a run may author. Its §6
has the argument for freshness.

### The second arm: a calculator that is a typed function

`run` takes a second shape. A table naming one script declares a **typed calculator**
([RFC-0042](rfcs/0042-typed-calculator-arm.md)).

```toml
[capability.class-of]
kind   = "calculator"
run    = { gluon = ".yidam/capabilities/class-of.glu", calls = 2000000 }
reads  = [".yidam/corpus/**", ".yidam/capabilities/**"]
writes = [".yidam/computed/**"]
verb   = "compute"
```

The script's entry point is declared `Corpus -> Computed`. It is applied to the resolved corpus in
this process. There is no scratch tree and no child process, so none of the five variables is set.
A calculator that cannot perform an effect needs no sandbox to stand in.

`Corpus` is a record of three fields. `nodes` is every corpus node its `reads` cover, with each
node's properties, its links and where each link resolves. `classes` is the ontology. `signals` is
what the calculators before it committed. It is read back from the `.yidam/computed/` files its
`reads` cover. One row per node, in the shape the entry point returns.

That third field is what lets a pipeline's second stage be typed. A calculator whose input is
another capability's answer declares that file under `reads`, and is handed it. One that declares no
computed path is handed an empty `signals`. So is one in a corpus where nothing has been computed,
and a script cannot tell those apart.

A row's `node` is a reference — `gage/canyon-outlet` — and so is a node's `id`. A script that wants
both matches one against the other. The signals are not attached to the nodes, and the reason is the
declaration. A second stage may read a computed file and no corpus path. Its signals are then about
nodes that are not in `nodes`. Attaching them would mean the typed arm needed a *wider* declaration
than the shell arm to compute the same rule.

`Computed` is a record of two fields and both are required. `signals` is the table below, one row
per node. `summary` is what the calculator counted about the run as a whole. It is
written under a top-level `summary:`, not against any node. A calculator that summarizes nothing writes
`summary = []` and the key is left out of the document. Gluon records are exact, so a script that
omits either field is refused as not a calculator.

It must still declare its own script under `reads`. A declaration that does not is refused by name,
because the script's digest belongs in the input state. That digest goes in the receipt too. So
editing a typed calculator makes its step stale, exactly as it does for the shell arm.

`calls` caps how many calls the script may make. Omitted, the binary's default applies. A
calculator that does not finish is refused rather than warned about.

**The arm is a feature, and the released binary has it from `cli/v0.38.0`.** A build without it
parses this declaration and plans it. It then declines the step by name, and says which feature
would run it. A corpus that must run on such a build writes the sequence form.

### What a run computes, and how it reaches a search

A calculator writes into `.yidam/computed/`, which is committed. Nothing read it until #1028. A
corpus could compute how far each assertion may travel, and commit the answer. It had no way to
ask a search for the nodes that may leave the repository.

A file there is read as a **signal table** when it says it is one. Saying so is a top-level
`format_version: 1` and a `signals:` list. Every row of that list names a node.

```yaml
format_version: 1
signals:
  - node: gage/canyon-outlet
    travels_as: open
    downgraded: true
```

Every other key in a row is a signal about that node. `yidam embed` attaches it to that node's
embedding record as a `signals` object. The object is absent where there is none. A corpus that
computes nothing writes the records it wrote before.

A signal is deliberately not folded into the embedded text. A tier a query can *filter* on is
worth more than one a sentence embedding is nudged by. Concatenating it would also move every
vector already built. Index columns are a separate decision and are not made here.

Rows are keyed in the reference grammar and in nothing else. That is `gage/canyon-outlet`,
`node/gage/canyon-outlet`, or the absolute `yidam://<corpus>/node/<path>` form naming this corpus.
A revision pin is refused rather than ignored. A signal computed against a past commit is not a
signal about the node as it stands. A signal name is repository-wide. Two files claiming one name
is refused with both named, rather than resolved in favour of either.

A file with no `format_version` is listed and not read. A calculator whose output is a report
rather than a table stays legal. `yidam doctor`'s `computed` check reports what is there, and what
no capability declares it writes. It also reports whether the answer still stands. That includes
the window right after a run, when the files are at HEAD and not in your checkout. `yidam status
--format json` carries `computed_files`, `computed_signals`, `computed_nodes` and
`computed_unowned`.

### A phase carries what it began from, and says so after an interruption

[PHASES.md](../yidam/prelude/PHASES.md) specifies a phase as a branch, a declared input state,
a body of agent work and a `--no-ff` merge. Nothing in a repository held any of it. `yidam
phases` read a phase's state off its ref's namespace, so *active* meant *a ref matching a
glob*. A phase whose run died halfway through looked exactly like one opened this morning.

```
yidam phase start outcome-axis --type Investigation
git switch phase/outcome-axis
yidam phase run
yidam phase settle
```

**`start`** opens `phase/<name>` and commits the snapshot to `.yidam/phases/<name>.yml`. The
snapshot is the baseline's name and commit, the digests of `.yidam/capabilities.toml` and
`.yidam/config.toml`, and the kuten revision. Each is read from that commit, never from your
checkout. Where one of those files differs in the working tree, `start` names it in one `note:` line
on stderr. The declared `--type` is checked against the phase types the **vendored** kuten
declares. `--from <branch>` names the baseline where the checkout is on none, as in
[a detached worktree](#working-in-a-codex-worktree). A repository holding no kuten records the type and validates it against nothing.
There is no default list, and inventing one would put a phase-type roster in this binary
([RFC-0028 §3](rfcs/0028-kuten-layer.md)).

**A phase name is used once on a baseline.** Settling a phase deletes its branch and leaves its
record on the baseline. Settling a second phase of that name would replace the record. So `start` refuses
a name whose record is in the commit it opens from, and makes no branch. Choose another name. It refuses
whatever the file holds. Where this yidam cannot read the record, or does not know a key in it, the
message says so. An abandoned phase leaves no record on the baseline, so its name is free again.

The record is committed rather than written to the working tree, and that is what makes it
useful. `yidam phases` reads remote-tracking refs. A record living only on disk would answer
for the one branch you are standing on. The commit's verb is `scaffold:` — operational, so the
pipeline advanced and no understanding changed.

**`run`** resolves the manifest's plan and writes it to the record *before* the first step is
invoked. Each step's completion is committed as it happens. That order is the whole design. A
record that learned its plan on the way through could say which steps ran, and never which did
not. A step already recorded is not re-entered, so a run killed partway completes rather than
restarts.

The plan holds only the steps this binary can invoke. A `kind = "connector"` is refused by
design, so it is left out of the plan. So is any step that runs `after` a refused one. The
report names each under `refused`, with its reason. If no step can run, nothing is committed.
The commits move the branch and not your checkout. The run prints the `git restore` line that
takes them, whether it finished or stopped.

A record can hold a key this yidam does not know, because a later one wrote it. A run that would
change such a record stops before its first step, with exit code 2. It names each key and commits
nothing. `yidam phases` and `yidam phase run --dry-run` still read the record.

Until every step of the resolved plan is recorded, the phase reads `interrupted`. That is true
in `yidam phases`, in `yidam status` and in `yidam due`'s phase clock. The state has no ref
shape — only the record knows it.

**`settle`** refreshes the REGEN blocks, checks the phase produced outputs and drafts the
merge subject. **Without a flag it commits nothing.** `phase:` is an epistemic verb. `due`
states who decides a phase is done: *a person.* *Merging a phase, or abandoning it, is not a
mechanical consequence of a finding.* So `settle` validates and hands back the commands to run.

**`settle --merge`** writes them, once you have decided. The `--no-ff` merge is authored by
`yidam phase`, with you as committer. It carries the refreshed blocks itself, so no `regen:`
commit comes before it. Then it switches to the baseline
and deletes the phase branch. `--summary "<text>"` replaces the drafted tally in the subject.
Nothing is pushed.

**The baseline is the one the phase was opened from.** The record names it: `main`, or an elector's
`ma/<name>`. `settle` reads it there, and `yidam phases` and `yidam status` compare the phase with
it. A phase opened from `ma/<name>` never moves `main`.

A record can name none. An older yidam wrote it, or the phase was opened from a branch that is no
baseline. With no `ma/*` branch in the repository, that phase settles onto `main`. With one, `settle`
refuses and asks for `--baseline <branch>`. It asks the same where the recorded branch has been
renamed or deleted. `--baseline` never overrules a record whose branch still exists,
here or on a remote. Where only a remote has it, `settle` prints the `git branch` that makes it here.

`yidam phases` does not refuse such a record. It compares the phase with `main`. While the phase is
in flight, the foot of the table names it as one whose baseline was assumed. In `--format json` the
row has `baseline_assumed: true`, settled or not.

**A phase in which nothing happened is not ready.** The record `phase start` commits is not an
output. Neither is a file whose only change is a refreshed REGEN block. A phase that looked and found
nothing says so in a question node, and that node is an output. A step that *ran* is work too, though
it reproduced the bytes already committed. `settle` then says that no file changed. A step that was
*skipped* is not. To abandon an empty phase, switch to its baseline,
then delete the branch: `git branch -D phase/<name>`.

It refuses anything it would have to resolve. The baseline must be an ancestor of the phase.
The checkout must be the commit, apart from the blocks `settle` staged. A staged file is a refreshed
block only where it is exactly what `regen` writes from the commit. Text staged beside a block is
refused, and so is a new file that holds one. The baseline must not
be checked out in another worktree. There, `settle` prints the commands that merge in that
worktree. Each refusal says *Nothing was merged.* It never merges a
`propose/*` branch. [RFC-0026 §2](rfcs/0026-orchestrator-layer.md) and PHASES.md state the
licence.

The REGEN step is `regen --check`, then `regen`, then `regen --check` again. A stale block is
refreshed and staged. `--merge` writes them into the merge. The printed sequence opens with the
`regen:` commit instead, because `git merge --no-ff` refuses a dirty index. A block still stale after the refresh, or one no
generator writes, is *not ready*, with the remedy `regen --check` prints. Nothing is refreshed
from a checkout that differs from `HEAD`, or that holds an untracked file a block would count. A
block generated from that tree would not hold against the commit. `settle` names the files and what
to do about them instead. A block already committed with such a count is *not ready* too, though it
looks current in your checkout. `settle` asks this of the commit alone. It runs `regen` in a temporary
checkout of the commit, every time. So the phase is ready only where `regen --check` would pass on a
fresh clone. The files here only explain a wrong count. Where none does, `settle` says so and names
the block. A change staged or edited in the block's own file does not excuse it. Only a staged refresh
does. A shallow clone is refused, because a block needs the whole history. Where git's directory
cannot be written, no checkout can be made. The phase is then *not ready*, with the reason
`blocks-not-checked`. A block that no generator writes is read from the commit too. A file whose
change git was told not to show, by `skip-worktree` or `assume-unchanged`, is named and not refreshed.
A refresh is written only over the tracked file itself. Where a sparse checkout leaves that file out,
or something else is in its place, `settle` writes nothing. It names the file and says how to bring
it back. A block is compared as git stores it, so `core.autocrlf` makes none stale.

**A ready phase can still hold files that `--merge` refuses.** `settle` lists each file here that is
staged or edited and is not a refresh, and says how it differs. While one is staged beside a
refreshed block, it prints no commands. The `regen:` commit would take that file. In `--format json`
the files are `merge_refuses`. An empty list does not promise a merge. `--merge` also refuses where
`baseline_ahead` is above 0, or where the baseline is checked out in another worktree. Where the phase is not ready,
`not_ready` gives each reason. Both lists hold a word in `reason` and a sentence in `because`. Match
on the word: the sentence can change.

**A baseline that has moved on is a warning.** The baseline can gain commits after the phase
branched from it. The merge then combines two trees. A check that passed on the phase does not show
that the merged tree passes it. One side can delete a node that the other links to. `settle` warns,
and `baseline_ahead` in `--format json` counts the commits that the phase lacks. It is 0 where the
baseline has not moved. The warning changes neither `ready` nor the exit code. To check what you will
merge, bring the baseline into the phase with `git merge <baseline>`, then settle again.

`settle` also asks one question of the template. Did the phase add files outside the laid-out
directories, and cite no issue on the template's tracker? Then it drafts a `from:derived-repo`
report and prints the `gh issue create` line. Nothing is filed. The laid-out directories are the
sections of `guidelines/directories.md`.

Like `run` and `propose`, all three write git objects and one ref, except `settle --merge`. They touch neither the
working tree nor the index, so they are safe mid-edit. They therefore leave your checkout
behind the branch. `git reset --hard HEAD` or a path-scoped `git restore` syncs it.

**A phase opened by hand is not broken.** `git switch -c phase/<name>` is PHASES.md's own
documented flow, and every phase in every repository predates this record. Those rows are still
listed, and their state is still read from the ref. The table says how many rows are an
inference. RFC-0028 §3 ranks the two sources rather than replacing one with the other. The ref
answers *what is this ref*; the record answers *what happened in this run*. Only the ref can say
whether a phase has landed on the baseline.

### A run on a cluster is the same run, and the ref write is a credential

[cluster-runs.md](cluster-runs.md) is the deployment guide. This is the command surface.

```
yidam cluster workflow --cron "0 6 * * *" > yidam.cronworkflow.yml
yidam cluster network-policy --executor 10.0.0.1/32 > deploy/corpus.netpol.yml
yidam cluster admit --remote git@host:corpus.git
yidam cluster pin   --remote git@host:corpus.git --vault-url file:///var/yidam/vault --out pin.json
yidam cluster step  travel-tier --bundle <digest> --vault-url file:///var/yidam/vault --out step.json
yidam cluster land  --step-output @step.json --remote git@host:corpus.git --vault-url file:///var/yidam/vault
yidam cluster land  --drafts --remote git@host:corpus.git --vault-url file:///var/yidam/vault
yidam cluster survey units --bundle <digest> --vault-url file:///var/yidam/vault --out survey.json
yidam cluster ask   --ask '<one of survey.asks>' --vault-url file:///var/yidam/vault --out ask.json
yidam cluster gather units --bundle <digest> --asked '[…ask records…]' --vault-url file:///var/yidam/vault --out step.json
yidam cluster status --remote git@host:corpus.git
```

**`workflow`** reads `.yidam/capabilities.toml` and `[cluster]` in `.yidam/config.toml`, and
prints an Argo `Workflow`. With `--cron` it prints a `CronWorkflow` that admits itself. With
`--on-push` it also prints an Argo Events `EventSource` and `Sensor`. A push to the branch
then submits the run, which admits first. It
runs in a checkout and writes nothing. Every flag it takes overrides one `[cluster]` key.
It exits 2 and prints no manifest where a binding or a collation is wrong on its own. The message is
the one `intersect check` gives.
`--sweep <SCHEDULE>` prints one `CronWorkflow` that runs `land --drafts`, and no run.
`--image` names the container image every pod runs. A binding over a path dependency is not a
step. The header names it, and stderr warns with what lands its record instead.
It does not check a binding. One that `intersect check` refuses still gets a step, and its pod fails.

**`network-policy`** prints the NetworkPolicies that limit what each kind of pod reaches.
Every pod reaches DNS and the API server.
`remote` pods reach the remote. `vault` pods reach the vault and nothing else.
`internet` pods reach anywhere but the remote.
A policy matches addresses, so each place is a CIDR list from `[cluster.egress]`.
Each flag replaces its key, and each may be repeated:

| Flag | Replaces | What it is |
|---|---|---|
| `--executor <CIDR>` | `[cluster.egress] executor` | The API server's endpoint addresses. The generator refuses without them |
| `--remote-cidr <CIDR>` | `[cluster.egress] remote` | Where the git remote is |
| `--vault-cidr <CIDR>` | `[cluster.egress] vault` | Where an `s3://` vault's endpoint is |
| `--sts-cidr <CIDR>` | `[cluster.egress] sts` | Where STS is, for pods that assume a role |

`--flavour <plain\|cilium>` picks the output. `plain`, the default, is the NetworkPolicy above.
`cilium` writes `CiliumNetworkPolicy`, which names the remote and the vault by host. It
refuses `--executor`, `--vault-cidr` and `--sts-cidr`. `--remote <URL>` is the git remote
whose host `cilium` names, and overrides `[cluster] remote`. `plain` refuses it.

`--vault-url` overrides the vault's url, as it does for `workflow`. Apply the output with the
corpus's overlay. [cluster-runs.md](cluster-runs.md#limit-what-each-pod-reaches) says what each
address should be.

**`admit`** clones the branch and reads `due`'s clocks, the manifest's staleness and the count
of open `propose/*` branches. Its record says `admitted` either way, and it exits zero either
way. A corpus with nothing owed is not a failure. The generated workflow submits no step when
`admitted` is false.

**`pin`** bundles `refs/heads/<branch>` and puts the bundle in the vault. The record names the
sha and the bundle's digest. Everything downstream reads the pin, never the remote.

**`step`** fetches a bundle, clones it into scratch and invokes one capability there. It is
`run`'s loop body with the ref write removed. What it builds is a commit in a second bundle,
and its record carries `{sha, class, verb, receipt, bundle}`. The command has no `--remote` and
no `--branch`. That is the point of it, and a test holds it.
Its `--image` is the reference the pod started from. The receipt records it only when it pins a digest.
Named `intersect/<binding>`, it builds that binding's landed record instead, with the refusals
of `intersect run --land`. It installs each dependency the binding reads from the vault, or from
its lock url. A path dependency, live or pinned, has neither, so it never runs here. The lander
lands that record on the branch and nothing else (RFC-0026 §8.2).
Named `intersect/<collation>`, it builds the collation's record, with the refusals of
`intersect collate --land`. With `--seat <seat>` it reads that one seat and puts its column in
the vault, landing nothing. With `--columns` it builds the record from those columns. The
workflow runs one `--seat` pod per seat, then the `--columns` pod (RFC-0086, Phase 6).

**`land`** reads a step record and verifies the bundle. It reads the class off the commit, not
off the record. Then it pushes the commit to `main` or to `propose/<input>`, with
`--force-with-lease`. If the branch moved, it rebuilds the commit on the new tip. That holds
only when nothing the step reads moved. Otherwise it refuses. It also refuses where the branch
holds the step's receipt, or the intersection's record, in a later format. Its last act is a fresh pin,
which the next step reads. With `--git-auth github-app` it mints an installation token from
`--github-app-key` and pushes over HTTPS. The token goes to git's environment and nowhere else.
`--github-app-id` names the App. `--github-api` is GitHub's REST API, `https://api.github.com` by default.
For GitHub Enterprise Server, pass `https://<host>/api/v3`.

With `--drafts`, `land` takes no step record. It lands the proposals a server left in the vault's
`drafts/` area. It checks each from its commits, then pushes it unchanged to a new
`propose/<head>` or refuses it. The outcome and the reason go in `drafts/settled/`. A refusal
exits zero. A draft it could not try is left for the next sweep, and the exit code is non-zero.
[cluster-runs.md](cluster-runs.md#land-what-a-server-drafted) says how to schedule it.

**`survey`**, **`ask`** and **`gather`** run a gather, one pod per peer. None takes `--remote`.
`survey` plans at the pin and translates each peer's query there. Its `asks` list feeds the fan-out.
`ask` takes the peer's bundle from the vault, or fetches its lock url when the vault lacks it.
It checks the bytes against the lock, runs the query, and always puts a record in the vault.
Like `step`, it records `--image` in the peer's receipt only when it pins a digest.
`gather` holds every record to the plan. A peer with no record is `refused`, never dropped.
It builds the tree a local `yidam gather` would, and `land` pushes it to `propose/gather/*`.
The lander refuses a gather commit that is not `open:`, or that touches other files.
The generated workflow adds these four tasks per file in `.yidam/gathers/`.
A file whose name no gather can have is left out, and a warning names it.

The records are the pod contract, versioned by `format_version`. Under `--format json`
each sits under a `record` key in the report envelope.

**`status`** reports what the recent runs did. It reads the records Argo keeps on each
`Workflow`, through `kubectl` or from `--workflows <file>`. For each run it gives the admission
and its reason. It gives each step's outcome: landed, proposed, refused with the lander's
reason, or not reached. It gives each gather peer's outcome. With `--remote`, or `[cluster]
remote`, it reads the branch tip and says whether each proposal is still open. A run whose
records are gone is `unknown`, with the reason. It never reads a log, and it commits nothing.
Under `--format json` it is a report, not a pod record.
`--limit` sets how many runs it shows, newest first; the default is 5.
`--namespace` overrides `[cluster] namespace`, and `--context` picks the kubeconfig context.
`--corpus` is the corpus's name in the cluster's objects. It defaults to the root directory's name.

Every pod that reads the vault takes the same vault flags:

| Flag | What it is |
|---|---|
| `--vault <NAME>` | The vault's name, which decides which credential variables are read. Default `default` |
| `--vault-url <URL>` | `file:///path` or `s3://bucket/prefix` |
| `--vault-region <REGION>` | The S3 region, for an `s3://` url |
| `--vault-endpoint <URL>` | An S3-compatible endpoint, for a store that is not AWS |
| `--vault-path-style` | Address the bucket in the path rather than the host |

The generated workflow writes these from the config, so a person rarely types them.

When `land` refuses, it still writes a record to `--out`, holding `refused` and the reason.
The pod still fails. That record is what `status` shows.

## Index and embeddings

[Inside retrieval](inside-retrieval.md) traces one node from YAML to passage vectors and a context pack.

The [language documentation walkthrough](walkthroughs/language-documentation.md) shows a keyword search without an index.

| Command | What it does |
|---|---|
| `embed` * | Extract embedding text from corpus instances, and from each installed dependency's, to `.yidam/embeddings/`. `--no-catalog`, `--dry-run` |
| `index build` * | Build the vector index as Arrow IPC (`corpus.arrow`, and `tonpa.arrow` for dependencies' rows), which `retrieve` and the web shell read. `--model`. Needs `vector-read`, which is in the default set |
| `index push` | Mirror `.yidam/index/` into the vector bucket `[index.remote]` declares. `--dry-run`, `--create`. Needs `vector-read`, which is in the default set |
| `model fetch` * | Put the embedding model in the corpus's model cache and check it loads. `--from <dir>` copies it from a directory instead of downloading; `--model`. Needs `vector-read` |

Each command's usage, arguments and flags are written from its `--help`:

<!-- GENERATED: yidam usage group: Index and embeddings -->
`yidam embed [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--no-catalog` | Do not embed `.yidam/catalog/` — corpus nodes only. The catalog is walked by default: in a real derived corpus it was 51.3% of the indexable text against the corpus's 41.9%, and leaving it out was a scope decision nobody had made on purpose. |
| `--dry-run` | Compose every record, write nothing, and report the metadata footprint a push would carry — against the 40 KB per-vector and 2 KB filterable ceilings |

`yidam index <COMMAND>`

`yidam index build [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--model <MODEL>` | Embedding model to use (overrides .yidam/config.toml [index] model and the default) |

`yidam index push [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--dry-run` | Report what would be written and deleted, print the canonical request, send nothing |
| `--create` | Create the vector index if it does not exist yet. Its dimension, distance metric and non-filterable metadata keys are fixed at creation and cannot be changed afterwards, so this is deliberately not the default. |

`yidam index verify [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--index <INDEX>` | Index directory (default: `.yidam/index`) |
| `--provider <CMD>` | Command that embeds the probe: reads it on stdin, writes a JSON array of floats on stdout |
| `--runtime <NAME>` | Name this runtime, so a `known_delta` declared for it can apply |
| `--remote` | Read the contract from the vector index `[index.remote]` declares, not from a directory. A remote index carries the same `embed.config.json` as the metadata of a reserved record. Everything downstream — the verdict, the tolerance, `--provider` — is unchanged. |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam index status [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam model [OPTIONS] <COMMAND>`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam model fetch [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--from <FROM>` | Copy the model from this directory instead of downloading it. A Hugging Face cache (holding `models--<org>--<name>/`), one model's folder within one, or a directory holding the model's files themselves. |
| `--model <MODEL>` | The model to fetch (overrides [index] model and the default) |
<!-- /GENERATED -->

`embed` walks `.yidam/catalog/` by default. In a real derived corpus the catalog was 51.3% of
the indexable text, against the corpus's 41.9%. Leaving it out had been a scope decision nobody
made on purpose.

**`embed` removes the records it did not write.** `index build` indexes every record under
`.yidam/embeddings/`. So a node that is deleted, renamed or moved must leave no record there.
`embed` says how many it removed. With `--no-catalog` it removes the catalog's records too. A node
that fails to parse keeps its last record.

`embed --dry-run` composes every record and writes none of them — not the record, not
`.yidam/embeddings/`, not the directory. It reports what a push would carry: the composed
`text` distribution, split by node and source. It names the largest row against the 40 KB
per-vector ceiling. It names the largest filterable half against the 2 KB one. Any row whose
text would be cut is listed. Run it before declaring a remote index. It is also how
[RFC-0033 §8.3](rfcs/0033-remote-vector-index.md) was measured, over corpora nothing was
written into.

**A long node is several rows.** `index build` splits each record's text into passages of at
most 1,200 characters, on line breaks where it can. Each passage is embedded on its own. So a
phrase deep in a long node is still findable. A short node is one passage, exactly as before.
`embed --dry-run` reports the passage count beside the node count. A search returns a node once,
with the passage that scored best ([RFC-0060](rfcs/0060-embed-passages.md)).

**A node's other names are embedded after its label.** `embed` writes them as `(also <names>)`,
joined by `; `. They are the node's `aliases:` and its class's `alias_properties:` values. Only
the first passage carries them. A class's own aliases are not embedded, since no node is the
class. A node with no aliases composes the same text as before. An index built without them is
rebuilt with `yidam embed && yidam index build`
([RFC-0076](rfcs/0076-a-node-or-class-declares-other-names.md)).

**A git worktree reads the main checkout's index.** Every command that reads the index looks in
this order. First, the checkout's own `.yidam/index/`, which always wins. Then, in a linked
worktree, the main worktree's index, if it was built at HEAD or an ancestor of it. Otherwise
there is none. An index built on a commit the branch does not contain is refused, and `doctor`
names that commit. `index status` reports which index it read as `index_source` and
`index_path`. `index build` still writes the checkout's own. `export`, `bundle` and `index push`
read only that one ([RFC-0069](rfcs/0069-a-worktree-reads-the-main-index.md)).

`index push` is a mirror. It writes every row the local index holds, and deletes the ones this
corpus no longer has. A node removed from the corpus stops being findable. It never touches a
record that is not this corpus's.

Several corpora may share one index. A push reports the ones it found there — `shares:
<corpus> (<n> row(s))` — from the listing it already reads. With `--dry-run` that is a
read-only way to ask an index who is in it. It is how a `[index.remote.corpora]` table gets
written.

**One index holds one vector space.** An index carries a single embedding contract, and every
push overwrites it. So a push into an index built with different embedding settings is refused.
Two spaces in one index would let a spanning query rank one corpus's rows against the
other's. The scores would be in the range a correct ranking has. Where the contract cannot be
read at all — a write-only credential, a throttle — the push says so and proceeds.

**The index carries typed properties, and the push does not forward them.** `index build` writes
a `properties` column: a JSON object of each row's declared `date` and `number` values. A row
with none holds null, and `meta.json` lists the `columns`. That is what `retrieve --where` reads.
The push leaves the column behind, deliberately. A remote index refuses a `where` rather than
answering it from metadata that only sometimes fits ([RFC-0041](rfcs/0041-typed-property-columns.md)).

## Artifacts

Bytes a corpus rests on or produces are large, derived, or licensed — a fetched source, a built
index. Git is the wrong place for all three. A **vault** holds them; the repository holds the
record of which bytes. RFC-0023 states the constraint: *a vault stores bytes, git stores the
record of them*, . So every pointer into a vault is a committed file. Losing a vault costs no
knowledge claim, only the time to re-fetch.

| Command | What it does |
|---|---|
| `vault list` | Every store this repository declares — its `audience`, what it `holds`, how many artifacts route to it |
| `vault put` * | Hash a file into the local cache; prints the content address on stdout |
| `vault get` * | From the cache, else from the vault. `--out` also writes a named copy |
| `vault path` | Where the artifact sits locally, or exit 1 — so `… \|\| fetch` works |
| `vault verify` | Re-hash every cached artifact; exits 1 if any is not what it claims. A [selection](#selecting-artifacts) narrows |
| `vault push` * | Upload what the corpus names and the vaults lack. `--dry-run` prints the exact string that would be signed; a [selection](#selecting-artifacts) and `--vault` narrow; `--index`/`--embeddings`/`--bundle` send what this repository *computed* instead, and `--commit` authors the `index:` or `bundle:` commit for the lock entry it wrote. `--allow-uncommitted` sends a bundle that says `uncommitted: true` |
| `vault pull` * | Fetch what the corpus names and the cache lacks; a [selection](#selecting-artifacts) and `--vault` narrow; `--verify` re-hashes each cached artifact first and replaces a damaged one; `--index`/`--embeddings`/`--bundle` fetch and unpack what `.yidam/index.lock` records |
| `vault status` | Where each named artifact goes and where it is, grouped by store. A [selection](#selecting-artifacts) narrows. `--remote` asks each vault — one HEAD per record, never a bucket listing |
| `vault gc` | Report cached artifacts no committed file names; `--yes` deletes them; `--damaged` re-hashes the whole cache and acts only on copies whose bytes do not match their digest |
| `vault materialize` | Hardlink cached artifacts into `.yidam/vault/<slug>/` under names a person can open; a [selection](#selecting-artifacts) narrows |
| `vault-status` | Prints the `<!-- REGEN: yidam vault-status -->` block of README.md; `regen vault-status` writes it. Committed files only — never the cache, never the network. `yidam vault status`, a hyphen apart, asks the stores |
| `catalog fetch` * | Follow a catalog entry's declared address, cache the bytes under their digest, record them in `artifacts:`, and commit it as `refresh:`. `--location` narrows to one address; `--bind name=value` fills a `url_template` slot; `--archive` adds the Wayback capture nearest the retrieved date of each identifier whose pack allows it, and `--archive=url` of each url location too; `--dry-run` resolves and writes nothing. Exits nonzero if a publisher refused a location |
| `catalog extract` * | Take each reading an artifact lacks — a PDF's text, a [source pack](#source-packs)'s `extract`, or a zip member its location lists under `members:` — file it in the cache, record it under the artifact in `readings:`, and commit it as `extract:`. `--dry-run` reports and reads nothing |
| `catalog profile` | Read a `dataset` entry's tracked TSV or CSV whole and print a draft of its `columns:` and `key:`, each line commented with its counts. The draft is held to the file before it is printed, and one `lint` would reject is refused. Writes nothing |
| `source check` | Hold every [source pack](#source-packs) and every `prelude_sources` pin to the pack format, offline, and run each transform over its fixtures. Exits nonzero on an error |
| `source list` | Print each enabled pack, its schemes, and what its transport needs: `YIDAM_CONTACT` and any auth variables, each marked set or not. Never prints a value |
| `source search` | Ask the pack's `[search]` endpoint and print the identifiers it answers with. `--limit` caps them; `--offline` answers from the pack's fixtures. Writes nothing |
| `source add` * | Resolve each identifier through its pack and commit a draft catalog entry, `obtained: false`, as `catalog:`. `--fetch` then runs `catalog fetch` on it; `--offline` answers from fixtures; `--dry-run` writes nothing |
| `source import` * | Draft a catalog entry per record of a BibTeX or CSL-JSON file, and commit them as one `catalog:` on a `propose/import/…` branch. The checkout is not touched. `--from` names the format; `--dry-run` writes nothing; `--force` replaces an earlier import's branch. Exits nonzero if a record was refused |

Each command's usage, arguments and flags are written from its `--help`:

<!-- GENERATED: yidam usage group: Artifacts -->
`yidam vault [OPTIONS] <COMMAND>`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam vault list`

`yidam vault put <PATH>`

| Argument or flag | Effect |
|---|---|
| `<PATH>` | The file to take in |

`yidam vault get [OPTIONS] <SHA256>`

| Argument or flag | Effect |
|---|---|
| `<SHA256>` | The artifact's sha256, as 64 lowercase hex characters |
| `--out <OUT>` | Write a copy here as well, with a name a person can use |

`yidam vault path <SHA256>`

| Argument or flag | Effect |
|---|---|
| `<SHA256>` | The artifact's sha256, as 64 lowercase hex characters |

`yidam vault verify [OPTIONS] [TARGET]...`

| Argument or flag | Effect |
|---|---|
| `[TARGET]...` | What to act on: a content address, or a catalog entry's slug or path. Several are a union; none is everything the catalog names |
| `--media-type <TYPE>` | Keep only artifacts of this media type, or `type/*` for every subtype |
| `--readings` | Keep only the readings of what the catalog names |
| `--no-readings` | Keep only the bytes the catalog names, without their readings |

`yidam vault push [OPTIONS] [TARGET]...`

| Argument or flag | Effect |
|---|---|
| `[TARGET]...` | What to act on: a content address, or a catalog entry's slug or path. Several are a union; none is everything the catalog names |
| `--dry-run` | Show what would be sent — including the exact string that would be signed — and send nothing |
| `--artifact <ARTIFACT>` | One more target, as a positional one is read. It must still be named by a catalog entry: `--artifact` narrows what is pushed, it never bypasses the guard |
| `--media-type <TYPE>` | Keep only artifacts of this media type, or `type/*` for every subtype |
| `--readings` | Keep only the readings of what the catalog names |
| `--no-readings` | Keep only the bytes the catalog names, without their readings |
| `--vault <VAULT>` | Restrict to one vault. Narrows what is sent; never re-routes an artifact into a store its record did not send it to |
| `--index` | Send the built index (`.yidam/index/`) instead of the catalog's artifacts, and record it in `.yidam/index.lock` |
| `--embeddings` | Send the embeddings the index was built from |
| `--bundle` | Send `.yidam/bundle.yiz` |
| `--allow-uncommitted` | Send the bundle though its manifest says `uncommitted: true`, which is refused otherwise: the commit it names does not hold its contents |
| `--commit` | Commit `.yidam/index.lock` once it records what was sent: an `index:` commit for the index or its embeddings, a `bundle:` commit for the bundle, one per artifact. Only with `--index`, `--embeddings` or `--bundle` |

`yidam vault pull [OPTIONS] [TARGET]...`

| Argument or flag | Effect |
|---|---|
| `[TARGET]...` | What to act on: a content address, or a catalog entry's slug or path. Several are a union; none is everything the catalog names |
| `--media-type <TYPE>` | Keep only artifacts of this media type, or `type/*` for every subtype |
| `--readings` | Keep only the readings of what the catalog names |
| `--no-readings` | Keep only the bytes the catalog names, without their readings |
| `--vault <VAULT>` | Restrict to one vault — useful where one store is reachable and another is not |
| `--index` | Fetch the index `.yidam/index.lock` records and unpack it into `.yidam/index/` |
| `--embeddings` | Fetch the recorded embeddings |
| `--bundle` | Fetch the recorded bundle |
| `--verify` | Re-hash each cached artifact first, and fetch a fresh copy of any that is damaged |

`yidam vault gc [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--yes` | Actually delete. Without it this reports and removes nothing |
| `--damaged` | Re-hash every cached artifact, and act only on those whose bytes do not match their digest |

`yidam vault materialize [OPTIONS] [TARGET]...`

| Argument or flag | Effect |
|---|---|
| `[TARGET]...` | What to act on: a content address, or a catalog entry's slug or path. Several are a union; none is everything the catalog names |
| `--entry <ENTRY>` | One more target, as a positional one is read |
| `--media-type <TYPE>` | Keep only artifacts of this media type, or `type/*` for every subtype |
| `--readings` | Keep only the readings of what the catalog names |
| `--no-readings` | Keep only the bytes the catalog names, without their readings |

`yidam vault status [OPTIONS] [TARGET]...`

| Argument or flag | Effect |
|---|---|
| `[TARGET]...` | What to act on: a content address, or a catalog entry's slug or path. Several are a union; none is everything the catalog names |
| `--remote` | Ask each vault about the artifacts routed to it. One HEAD per record — bounded by the catalog, never by the bucket, because nothing here lists a store |
| `--vault <VAULT>` | Restrict to one vault |
| `--media-type <TYPE>` | Keep only artifacts of this media type, or `type/*` for every subtype |
| `--readings` | Keep only the readings of what the catalog names |
| `--no-readings` | Keep only the bytes the catalog names, without their readings |

`yidam catalog <COMMAND>`

`yidam catalog audit [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam catalog fetch [OPTIONS] [ENTRY]`

| Argument or flag | Effect |
|---|---|
| `[ENTRY]` | One entry, by file stem or `name:`. Absent means every entry with an address |
| `--location <LOCATION>` | One location, by its index in that entry's own `location:` list — the same index an artifact record's `from:` carries |
| `--bind <NAME=VALUE>` | Fill a `url_template` slot: `--bind site=09380000`. Repeatable. Every slot must be bound. A template fetched with a slot still in it would retrieve whatever the server makes of a literal `{site}`, and that would be committed as something this corpus obtained. |
| `--dry-run` | Resolve every address and report what would be fetched. Writes nothing |
| `--archive <url>` | Look each identifier up in the Wayback Machine, where its source pack says `archive = "wayback"`, and add the capture nearest its bytes' `retrieved:` date as a `wayback:` location. `--archive=url` looks each `kind: url` location up as well. A read of the availability API: it never asks the archive to capture anything. Needs an enabled pack declaring the `wayback` scheme. Values: `url` |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam catalog extract [OPTIONS] [ENTRY]`

| Argument or flag | Effect |
|---|---|
| `[ENTRY]` | One entry, by file stem or `name:`. Absent means every entry recording an artifact |
| `--dry-run` | Report which artifacts would be read. Reads and writes nothing |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam catalog profile <ENTRY>`

| Argument or flag | Effect |
|---|---|
| `<ENTRY>` | The `dataset` entry: its stem, as a node links to it, or its repository-relative path |

`yidam source [OPTIONS] <COMMAND>`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam source check [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--format <FORMAT>` | Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam source list [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--format <FORMAT>` | Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam source search [OPTIONS] <PACK> <QUERY>`

| Argument or flag | Effect |
|---|---|
| `<PACK>` | The pack, by name |
| `<QUERY>` | What to search for |
| `--limit <LIMIT>` | The most candidates to print, and the `{limit}` the endpoint is asked for. Default: `10` |
| `--offline` | Answer from the pack's recorded `[search] fixtures`, and ask nothing |
| `--format <FORMAT>` | Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam source add [OPTIONS] <IDENTIFIERS>...`

| Argument or flag | Effect |
|---|---|
| `<IDENTIFIERS>...` | One or more `scheme:local-id` |
| `--fetch` | Then run `catalog fetch` on each new entry, as a second commit |
| `--offline` | Answer each describe from the pack's recorded `[fixtures]`, and ask nothing |
| `--dry-run` | Resolve and report; write nothing, commit nothing |
| `--format <FORMAT>` | Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam source import [OPTIONS] <FILE>`

| Argument or flag | Effect |
|---|---|
| `<FILE>` | A `.bib` file, or a CSL-JSON `.json` file |
| `--from <FROM>` | The file's format, when its extension does not say. Values: `bibtex` (`.bib`, as BibTeX and BibLaTeX write it), `csl-json` (A CSL-JSON array, as Zotero and pandoc write it) |
| `--force` | Replace the proposal branch when it already holds a different import |
| `--dry-run` | Read and draft every record, and report; write nothing |
| `--format <FORMAT>` | Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |
<!-- /GENERATED -->

### Following an address

A catalog entry has always carried a machine-shaped address. The gate has always checked its
syntax: `catalog-location-malformed` fails a `url_template` with no `{…}` slot. Until #720
nothing dereferenced one. `url_template` appeared four times in the CLI — twice in the type,
twice in that check.

`catalog fetch` is the path between them. Four steps: **address → bytes → cache → record →
commit.**

```console
$ yidam catalog fetch local-registry --location 0
local-registry
  location 0 — /repo/sources/registry-2026.csv
    sha256:9f2c… (118 bytes)
    push route: sources (s3://newsroom-sources/yidam)
  a41f3c8 refresh: local-registry from sources/registry-2026.csv
```

The four location kinds are not equally followable, and the difference is reported rather than
hidden:

| Kind | What a fetch does |
|---|---|
| `file` | Reads it, relative to the repository root. **No network, and no feature gate** — this works in every build |
| `url` | `GET`s it |
| `url_template` | `GET`s it once **every** slot is bound. A partly-bound template is refused, naming the slots left |
| `address` | Nothing. A records office is a real way to hold a source and not an endpoint; it is passed over in silence beside a location that can be followed, and explained when named by `--location` |

A template is refused rather than half-filled. A URL still carrying a literal `{year}` is one a
server answers with *something*. That something would then be committed as a digest this corpus
obtained.

```console
$ yidam catalog fetch local-registry --location 1
local-registry
  location 1 skipped — `https://registry.example/…?year={year}` has a slot nothing bound:
    `{year}`. Supply it — for example `--bind year=…`
```

Bindings are not inferred from the corpus. A gage node carrying `properties.parameter: "00060"`
looks like it could fill a slot of that name. It might. That has not been checked against more
than one corpus, so nothing guesses.

### What `lint` holds a catalog entry to

Two checks read a catalog entry's shape. Both are Warn.

**`catalog-type-unknown`** reports a `type:` outside the closed set. The set is `paper`,
`dataset`, `api`, `database`, `statute`, `report`, `standard`, `document` and `other`. A word
outside it is reported, never mapped. The finding asks which of the four newer types it is.
`primary` gets one more clause: it is a standing, not a form. A primary source can be a statute,
a dataset or a report. Only someone who read it can choose, so no migration maps it.

**`catalog-location-malformed`** reports a location with no `kind` or no `value`. It also reports
a kind outside `url`, `url_template`, `address`, `file` and `identifier`. Several locations need a
`description` each. A value must match its kind:

| Kind | Refused |
|---|---|
| `url` | A value that does not start `http://` or `https://`, or that carries a `#` fragment |
| `url_template` | A value with no `{…}` slot |
| `identifier` | A value that is not `scheme:local-id`, has no local id, or is a URL |

Once the corpus enables a source pack, an `identifier` is also held to the packs. Its scheme must be
one an enabled pack declares, and its local id must match that scheme's `pattern`. When a template
pack declares the scheme, the finding names the pack to pin. A corpus that enables no pack is held
to the shape alone. See [Source packs](source-packs.md).

A fragment is never sent to the server, so `catalog fetch` downloads the whole file. The finding
names that file. To read one file inside a zip, list it under `members:`. See
[Read a file inside a zip](source-packs.md#read-a-file-inside-a-zip).

`kind: doi` and `kind: pmc` were written before `identifier` existed. The finding for either gives the
line to write instead: the same value under its scheme, such as `value: doi:10.1167/tvst.8.5.14`.

A `file` location with a `commit` is a pinned read of code (RFC-0051). Five checks resolve it.
Every pin in one repository goes to one `git cat-file` process.

| Check | Severity | Reports |
|---|---|---|
| `catalog-pin-unresolved` | Error | A commit, `repo` or path that is not there, or a malformed pin |
| `catalog-pin-ambiguous` | Error | An abbreviated commit that matches more than one commit |
| `catalog-pin-abbreviated` | Info | A commit shorter than 40 digits; the finding gives the full one |
| `catalog-pin-symbol-missing` | Warn | A `symbol` whose last segment is not a word in the file |
| `catalog-pin-unchecked` | Info | A shallow clone without the commit, or a dependency with no checkout |

`prose-commit-unpinned` (Warn) reads node and catalog prose under `.yidam/` for "at <hex>". It
reports a commit that this repository does not have, and names the `path` dependency it resolves
in. A commit in this repository is left alone, and `docs/` is not read. A number found nowhere,
such as a site number or a date, is not reported. Move the read into a `file` location with
`commit` and `repo`.

### Where a fetch stops

**At the record, and at the local cache.** Two boundaries, each closing a shortcut.

It never authors a node. That is `establish:`, which is epistemic. RFC-0026 confines those to a
person. *A run authors operational commits directly. Every epistemic commit goes to a proposal
branch.* `refresh:` and `reconcile:` are both operational, so both land on your current branch. The commit writer checks its own subject against `classify_commit` rather than trusting
its callers.

It never uploads. Bytes land in the machine-wide cache. Sending them is `vault push`, which
consults `redistributable`. That is a decision a person makes after looking at what arrived.

The record carries the digest, the size, the media type the server declared, the date, and the
location. On a **first** capture it omits two fields deliberately. `vault:` is left out because
routing is `.yidam/config.toml`'s decision, and freezing it per record would make that routing
dead. `redistributable:` is left out because it is a licensing fact, and no HTTP 200 establishes
one.

On a **re-capture** of a location the entry already holds a record for, both are carried forward
from that record. They are your statements, not the command's. Carrying one reproduces a
decision you made about that source. Inventing one would assert a licence on the strength of a
response code.

Only the latest record for that location is consulted. Change your answer and every edition
after it inherits the new one. A record that says nothing carries nothing forward.

A re-capture with **new bytes** is a new version of the source. Every node citing the entry was
read against an earlier one. The report and the `refresh:` commit both name them, and `yidam due`
keeps naming each one until it is read again:

```console
$ yidam catalog fetch local-registry --location 0
local-registry
  location 0 — /repo/sources/registry-2026.csv
    sha256:4be1… (131 bytes)
    push route: sources (s3://newsroom-sources/yidam)
  c07d2e9 refresh: local-registry from sources/registry-2026.csv
  a new version — 1 node(s) cite an earlier one, and `yidam due` holds them until each is re-read:
    .yidam/corpus/record/hydrant-count.yml
```

"Of the source" means the same location and the same `resource:`. A location serving one file per
state, or an API asked at several endpoints, is many sources. Record which one each artifact is
with `resource:`. A new state's file is then not read as a new version of the others.

New bytes that **say the same** are not a new version. The fetch compares HTML and XML with the
latest record of the source, leaving out scripts, comments and layout. A pack's
[`ignore`](source-packs.md#when-only-a-timestamp-changes) names paths to leave out. Where the two
match, the new record names the earlier one in `same_text_as:`. The report and the commit say `bytes changed, text did not`,
and no node is owed a re-read. The answer is on the record, so `yidam due` needs neither artifact.
Any other format, and any document that cannot be read, is compared by digest alone.

The `refresh:` commit body names each field it carried and the digest it came from. So a licence
appearing on a new record is reviewable as continued rather than established.

Without this, one licensing decision had to be re-entered by hand per edition. `vault push`
refused every re-capture of a source you had already cleared. A `vault: none` hold-back lapsed
the same way, routing new bytes to a store you kept the previous edition out of.

Re-running is free. A fetch that finds bytes the entry already records writes nothing and
commits nothing. That is what makes it safe to put on a `ttl_days` clock. A source that
*changed* appends a second record beside the first rather than replacing it. Overwriting would
delete the provenance of every claim resting on the older bytes.

### Source packs

A source pack names a family of sources by identifier (RFC-0048). A catalog location
`kind: identifier, value: doi:10.1167/tvst.8.5.14` names the scheme `doi`, and a pack declares
how that scheme resolves to an address. [Source packs](source-packs.md) is the task page: pinning,
writing, every manifest key, and the transform contract. A pack is a directory:

```
<pack>/
  pack.toml          # schemes, resolution, transport, defaults, fixtures
  entry.md           # the body a new catalog entry starts from
  transforms/*.glu   # optional
  fixtures/          # recorded responses
```

```toml
[pack]
name    = "scholarly"
version = "0.1.0"

[scheme.doi]
pattern = '^10\.\d{4,9}/\S+$'
type    = "paper"
resolve = { template = "https://api.crossref.org/works/{id}", media = "application/json" }

[transport]
contact      = "required"
min_interval = "100ms"

[fixtures]
"doi:10.1167/tvst.8.5.14" = "crossref-tvst.json"
```

A template slot is `{id}` or a named group in the pattern. `[fixtures]` maps an identifier to
a file under `fixtures/`, and every file there must be named. A manifest refuses a key it does
not know.

A corpus writes its own packs in `.yidam/sources/`. It vendors others by pinning them in
`.yidam/decisions/proposals.yml`:

```yaml
prelude_sources:
  - scholarly@^0.1
  - us-oh-legislature@^0.3 from github.com/<owner>/<corpus>@<40-hex commit>
```

`mise run yidam-vendor-update` copies each pinned pack into `.yidam/.vendor/sources/`. A pin
without `from` names a pack the template ships. One with `from` names a pack another
corpus wrote, at that commit. The copy records the pin and its origin under `[vendored]`.

A range is `^X.Y`, `~X.Y.Z`, `=X.Y.Z` or a bare `X.Y`, with cargo's bounds. A commit holds one
version of a pack, so a `from` range is checked, never resolved. The update refuses a pin the
pack's version does not satisfy and copies nothing. An authored pack is read before a vendored
pack of the same name.

`source check` is the CI gate for an authored pack. It reads no network, and exits 1 on an
error. `--format json` emits `passed`, `packs` and `pack_findings`; `text` is the default.

A scheme may name two transforms, `describe` and `extract`, as `.glu` files under
`transforms/`. They run in the calculator arm's closed prelude, over the response the scheme
resolves to. The binary parses that response as JSON, XML or CSV, by the scheme's `media`. A
`describe` returns a draft entry. An `extract` returns a reading of the artifact, which
`catalog extract` records. `source check` admits each transform and runs it over the scheme's
fixtures. A `then` that reads `describe.<key>` must be answered by at least one fixture.

Transforms need the `source-transforms` feature, which the released binary includes. A build
without it checks the rest of the pack and says it did not check the transforms. `catalog extract` reports each reading it could
not take as skipped.

A pack may declare one search endpoint. `source search` asks it:

```toml
[search]
scheme   = "doi"
template = "https://api.crossref.org/works?query={query}&rows={limit}"
media    = "application/json"
items    = "message/items/*"
id       = "DOI"
title    = "title/0"
fixtures = { "retinal imaging" = "crossref-search.json" }
```

Each field matching `items` is one result, and `*` matches any one name. `id` and `title` are
paths below it, named the way a transform names them. A search is read by path, so it needs no
transform. JSON is read in every build. XML and CSV need `source-transforms`.

`source add` writes a draft entry for each identifier and commits each as `catalog:`. It
follows the scheme's `then`, and adds each identifier found as another location. Where the
build runs transforms, `describe` fills the title, type, date and description. The entry is
`obtained: false`, with the pack's `ttl_days`. Its body is the pack's `entry.md`, or a
template of eight prompts. `source add` never writes a node and never writes
`obtained: true`. It refuses an identifier the catalog already holds. If one identifier fails,
it writes nothing.

`source import` reads a bibliography: BibTeX, or CSL-JSON as a reference manager exports it.
Each record becomes a draft entry named by its key, `obtained: false`. A DOI is resolved
through the enabled pack that declares `doi`, which gives the entry that pack's `ttl_days`. A
URL is a `kind: url` location. No publisher is asked, so the title, date and description come
from the record. The entries go on one `catalog:` commit on a branch named
`propose/import/<file>/<HEAD>`. Review it, then merge it.

Each refused record is named, with its reason. A record is refused when it has no key, or no title, DOI or URL.
It is refused when its type maps to no catalog type, or its key or DOI is on another record.
It is also refused when the catalog already holds its entry or its DOI. The rest are still
drafted, and the exit is nonzero. A file that does not parse writes nothing, and a BibTeX
error names its line. Run again at the same `HEAD`, the import changes nothing.

`source search` and `source add` ask a publisher the way `catalog fetch` does, under the
pack's `[transport]`, described below. A pack missing its contact or a credential is not
asked. `--offline` answers from the pack's recorded fixtures and asks nothing.

### Fetching an identifier

`catalog fetch` resolves a `kind: identifier` location through the enabled pack that declares
its scheme. It then fetches the address as that pack's `[transport]` says:

```toml
[transport]
contact      = "required"
min_interval = "250ms"
auth = [
  { env = "COURTLISTENER_TOKEN", header = "Authorization", prefix = "Token ", host = "www.courtlistener.com" },
  { env = "BLS_KEY", query = "registrationkey", host = "api.bls.gov" },
]
archive = "wayback"
```

- **Contact.** Every request sends `User-Agent: yidam-catalog/<version>`, plus `(+$YIDAM_CONTACT)`
  when that variable is set. A pack with `contact = "required"` is skipped without it, before any
  request.
- **Auth.** Each credential is read from the named variable and sent in the header or query
  parameter the pack names. A bare name is refused, since it says nothing of where to send it.
  A credential with a `host` is read and sent only on a request to that host. A request to a host
  no credential names is refused, naming both, and the run exits 1. The exception is a host the pack's
  addresses write out, where they [write out every `host` too](source-packs.md#transport).
  No credential reaches the report, the entry or the commit. A credentialed request follows
  redirects only on its own scheme, host and port. Any other is recorded under `refused`. A
  request to an address with a user name or password in it follows the same rule. Write a key in an
  `auth` entry, not in an address.
- **Spacing.** `min_interval` holds between two requests to one host, across one run.
- **Atomic write.** The body streams into a `.partial` file and is renamed once complete.
- **Refusals.** A non-success status is recorded under `refused` on the entry, and the run exits
  nonzero. It is not retried. The entry's other locations are still fetched and recorded.

An identifier in a scheme no enabled pack declares is passed over, as before packs existed.

**What the host will not do.** It sends no browser User-Agent and takes no step around a 403. A
pack for a publisher that refuses automated clients says `blocked = "<why>"`. Its identifiers are
refused with that reason. Record a manual export as a `kind: file` location instead. The same
holds for a publisher whose TLS chain does not verify: no pack can turn verification off.

**Archive.** `wayback:<timestamp>/<url>` resolves to the capture's `id_` form, the original bytes.
`catalog fetch --archive` looks up the successful capture of each identifier whose pack says
`archive = "wayback"`. `--archive=url` also looks up each `kind: url` location. A `url_template`
is never looked up, nor an address already on `web.archive.org`. The lookup asks for the capture
nearest the `retrieved:` date of the bytes the entry holds. New bytes, and a location with no
record, ask for none. It appends that capture to the entry's `location:` list as a `wayback:`
identifier. Its description carries the capture date and the date asked for. The run reads the
capture's bytes and records them as that location's artifact. The report's `matches` and a
commit-body line say whether they equal the source's. A mismatch never fails the run. All of it
lands in the same `refresh:` commit. A run that finds nothing to look up says so on stderr. It
reads the Wayback availability API and never asks the archive to capture anything. It needs an
enabled pack declaring the `wayback` scheme.

### Reading a PDF

A quotation of a PDF is compared with a text reading of the PDF. Lint never extracts text
itself. Run `catalog extract` once, on the machine that holds the PDF:

1. Run `yidam vault pull` if the cache lacks the PDF.
2. Run `yidam catalog extract <entry>`.
3. Run `yidam vault push` to share the reading with the other machines.

The command records the reading's digest, media type and extractor under the PDF's record, in
`readings:`. A record that has a reading keeps it. To take a new reading, delete that reading
and run it again. An entry written before `readings:` holds its reading under `text:`, which is
still read.

A scanned page has no text layer. The command refuses a reading with no letters or digits. It
reports that PDF as skipped.

### An entry does not list what cites it

`catalog audit` reports what cites each entry as `cited_by`. It reads the citations, so it cannot
drift from them. An entry used to keep a second copy under `used-by:`, and that copy drifted.

Delete that copy from an entry that still has one, `used-by: []` included. Each draws a
`catalog-used-by-declared` warning. A file it named that does not cite the entry may owe a citation.

`catalog-reconcile` used to rewrite the copy. It was retired, and then removed when the catalog
commands became the `catalog` group.

Every artifact is named by the SHA-256 of its bytes, in lowercase hex. The cache is
**machine-wide** — `$XDG_CACHE_HOME/yidam/vault`, or `YIDAM_CACHE_DIR` — so two repositories
citing the same source store it once. It is deliberately **not** partitioned by vault. A cache hit
answers *do I have these bytes*, never *may I send them*.

`list`, `get`, `push`, `pull` and `status` read `.yidam/config.toml` and need a repository.
`put`, `path` and `verify` touch only the cache and work anywhere.

```toml
[vault.default]
url      = "file:///mnt/archive/yidam"
audience = "Who can read this store, and why that is acceptable."
```

`audience` is required and nothing can check it — it is `.yidam/publishable`'s argument applied
to a store. What is enforced is that somebody wrote one.

A lone vault may be called anything and, if it declares no `holds`, takes everything. What a
name other than `default` gives up is the ambient `AWS_*` fallback below.

### Naming vaults, and routing between them

A repository's own index and a licensed PDF it obtained have different readerships, and one
store cannot express both. Each vault declares what it `holds`:

```toml
[vault.default]
url      = "s3://corpus-artifacts/yidam"
audience = "Anyone who can read this corpus. Derived output only."
holds    = ["index", "embeddings", "bundle"]

[vault.sources]
url      = "s3://licensed-sources/yidam"
audience = "The sangha. Documents obtained under a licence to read, not to host."
holds    = ["catalog"]
```

The kinds are `catalog`, `index`, `embeddings` and `bundle`. Only `catalog` artifacts exist
today. The others are named so a corpus can declare their routes before #417 and #418 start
writing them. That avoids reorganising storage on the release that does.

| | |
|---|---|
| one vault, no `holds` | it holds everything |
| two or more | **every** one declares `holds` — a vault claiming nothing would be a catch-all, and routing by default is how a licensed document reaches the public store |
| a kind claimed by two | refused, naming both |
| a kind claimed by none | refused when something of that kind needs a route, naming the kind |
| a `holds` entry that is not a kind | refused — a typo claims nothing |
| a record's own `vault:` | overrides the route its kind would take |

A kind nobody claims is refused **at the artifact** rather than when the config is read. The
alternative would make the list of kinds a compatibility surface. Adding one in a later release
would turn every multi-vault config red for a kind those corpora have none of.

`--vault <name>` on `push`, `pull` and `status` is a **narrowing** flag. It is useful where one
store is reachable from a runner and another is not. It never re-routes. An artifact routed to
`sources` is not pushed to `default` because somebody typed a flag. Moving an artifact between
stores is an edit to its record, in a commit. That is how every other assertion the repository
makes is done. Stores are opened lazily, one per vault that has work. A vault whose credentials
are absent does not block a push to one whose are present.

### S3-compatible stores

```toml
[vault.default]
url        = "s3://corpus-artifacts/yidam"
region     = "us-east-1"                    # signing scope; MinIO wants one too
endpoint   = "https://s3.example.net"       # omit for AWS
path_style = true                           # defaults true when an endpoint is set
audience   = "Anyone who can read this corpus."
```

Credentials come from the **environment only** — `.yidam/config.toml` is committed and must
never carry one:

| Variable | For |
|---|---|
| `YIDAM_VAULT_<NAME>_ACCESS_KEY_ID` | that vault, always |
| `YIDAM_VAULT_<NAME>_SECRET_ACCESS_KEY` | that vault, always |
| `YIDAM_VAULT_<NAME>_SESSION_TOKEN` | temporary credentials |
| `YIDAM_VAULT_<NAME>_ROLE_ARN` / `YIDAM_VAULT_<NAME>_WEB_IDENTITY_TOKEN_FILE` | that vault, assuming a role by web identity |
| `YIDAM_VAULT_<NAME>_ROLE_SESSION_NAME` | optional, with a role |
| `AWS_ACCESS_KEY_ID` / `AWS_SECRET_ACCESS_KEY` | **the vault named `default`, and no other** |
| `AWS_ROLE_ARN` / `AWS_WEB_IDENTITY_TOKEN_FILE` | **the vault named `default`, and no other** |
| `YIDAM_INDEX_ACCESS_KEY_ID` / `YIDAM_INDEX_SECRET_ACCESS_KEY` / `YIDAM_INDEX_SESSION_TOKEN` | the remote vector index `[index.remote]` declares |
| `YIDAM_INDEX_ROLE_ARN` / `YIDAM_INDEX_WEB_IDENTITY_TOKEN_FILE` / `YIDAM_INDEX_ROLE_SESSION_NAME` | the remote index, assuming a role by web identity |

A vault's own variables are tried first: its role, then its keys. Setting both is refused.
Then, for `default` only, the `AWS_*` keys, then `AWS_ROLE_ARN`.

The remote index follows the same order under `YIDAM_INDEX_`. It may fall back to `AWS_*`, as
`default` does. A corpus declares at most one remote index, so there is no second store to
confuse it with.

A role is exchanged with STS's `AssumeRoleWithWebIdentity`, as IRSA on EKS sets it up. The
token file is read on each exchange, and credentials are renewed before they expire. STS is
`AWS_ENDPOINT_URL_STS` when set, else the regional endpoint for `AWS_REGION`. The file is a
path the platform projects, never a key, so it counts as the environment.

The `AWS_*` asymmetry is deliberate. An ordinary AWS environment is plausibly already configured for
the store a repository publishes its own output to. A *second* vault exists because its readership
differs. That is the only reason to declare one. Letting it inherit whatever happens to be
exported is the failure the boundary was drawn to prevent.

A single `PUT` caps at 5 GiB, and multipart upload is not built. Over the cap the upload is
refused with a message that says so. It does not fail at the server as `EntityTooLarge`.

No redirect is followed, from the store, the remote index or STS. The error names where it points.
S3 sends one for a bucket in another region than the vault's `region`.

### The artifacts this repository computes

`.yidam/index/` is built by `yidam index build`, and nothing keeps it in git. Building one is
minutes of embedding, so the vault carries it from the machine that built it to every other:

```sh
yidam vault push --index --commit   # on a machine that has one; commits .yidam/index.lock
yidam vault pull --index            # anywhere else; unpacks into .yidam/index/
```

`--embeddings` and `--bundle` do the same for `.yidam/embeddings/` and `.yidam/bundle.yiz`.

**These flags are an either/or, not an addition.** `vault push` alone sends what the catalog
names; `vault push --index` sends the index and nothing else. An index is hundreds of megabytes.
`--index` quietly also uploading a corpus of papers would be a surprise in the direction nobody
wants.

An index is a directory and a vault stores one object. So a directory is packed into a single
archive and hashed as a whole. A `corpus.arrow` from one build beside a `meta.json` from another
is a corrupt index that nothing would notice. The archive is deterministic (sorted entries, zeroed
mtimes), so pushing an unchanged index does nothing. A `.yiz` is already one object and is stored
verbatim.

#### `.yidam/index.lock`

Committed, and the only thing that travels through git:

```toml
format_version = 1

[index]
sha256 = "9f2c8e…"
bytes  = 41943040
vault  = "default"
```

It names **the store as well as the hash**. A pull reads the store from *there*, not by
re-deriving it from `holds`. A `holds` edit made after the push would otherwise send the pull to
somewhere the bytes are not. That is a mutable ref wearing a lock file's clothes — the one thing
this design exists to avoid.

A later yidam may add a key to this file. A push that would change an entry then stops with exit
code 2 and names the key. It sends nothing, because writing the file would drop the key.

#### What `push --index` refuses

**An index is not a file that happens to sit in `.yidam/index/`.** It is a re-encoding of
everything walked to build it, and each row carries the node's text verbatim. So the question
is not whether the index may leave but whether *everything it was derived from* may:

| Artifact | Derived from |
|---|---|
| `index` | `.yidam/corpus`, `.yidam/catalog`, and `.yidam/index` itself |
| `embeddings` | `.yidam/corpus`, `.yidam/catalog`, and `.yidam/embeddings` itself |
| `bundle` | `.yidam/corpus`, `.yidam/catalog`, `.yidam/skills`, `.yidam/decisions`, `.yidam/roles`, `.yidam/index`, and `.yidam/bundle.yiz` itself |

A path `.yidam/private-paths` declares private that **intersects** one of those — in either
direction — refuses the push, naming the path. This is the rule
`sadhana/github/workflows/release.yml` already applies to a bundle, for the reason it gives:
*the artifact outlives the access.* A declared directory holding only a `README.md` or a
`.gitkeep` is intent rather than material and does not refuse. `.yidam/bundle.yiz` is an output, so
declaring it refuses the bundle before one is built. Every other command that publishes
[asks the same rule](sharing-derivations.md#two-audiences-are-two-repositories).

**A bundle that says `uncommitted: true` is refused**, because the commit it names does not hold its
contents. `--allow-uncommitted` accepts it. It is taken only with `--bundle`.

**A refused `--index`, `--embeddings` or `--bundle` exits 1**, and so does its `--dry-run`. Another
artifact named in the same command is still sent, recorded and committed first. The refused one is
not. A catalog artifact that is refused is skipped and leaves the exit at 0.

Unlike a catalog artifact, a repository's own output is pushed **by default**. There is no
`redistributable` to set, because there is no third party whose licence it could be.

### Reclaiming space, and opening a file

`yidam vault gc` reports cached artifacts that no committed file names. The live set is exactly
computable, because every pointer into a vault is a committed file. It deletes nothing until
`--yes`.

It also reports the `.part` and `.packing` files an interrupted write left in the cache.
Each is named for the process that wrote it. One whose process is still running is left alone.

It reads each `file://` store the repository declares for the `.part` files a cut-off `vault push` left.
Another machine may share a store directory, so there age decides, not the process. A file over
24 hours old is listed under its store and removed by `--yes`. A younger one may be a write in
progress, and is counted and left. A store that cannot be read is named, and the run exits
nonzero. A store of any other scheme is never opened.

**Read the list before you pass it.** The cache is machine-wide and shared by every yidam
repository on this machine. An artifact another one names looks exactly like an orphan from here.
Usually deleting one costs a re-fetch. The exception is an artifact recorded `vault: none`, which
is in a cache and nowhere else *by decision*. For that one the cache is the only copy.

`yidam vault gc --damaged` is a different sweep. It re-hashes every cached artifact and lists
each one whose bytes do not match its digest, named here or not. It leaves orphans and
temporaries alone. Deleting a damaged copy loses nothing, because no repository can use its
bytes. So `--damaged --yes` is safe where a plain `--yes` needs reading first. It reads every
byte in the cache. Use it for a damaged copy no vault holds, such as one recorded `vault: none`.
`pull --verify` replaces one that a vault does hold.

`yidam vault materialize` hardlinks cached artifacts to `.yidam/vault/<entry slug>/<slug>.<ext>`.
Content addressing is right for storage and useless for opening. Nobody wants to hand a colleague
`9f2c8e…` with no extension. The extension comes from the record's `media_type`, and an unlisted
type becomes `.bin` rather than a guess. A hardlink shares the bytes; a copy is the fallback when
the cache is on another filesystem.

It **refuses to write until `.yidam/vault/` is ignored**. It asks `git check-ignore` rather than
grepping `.gitignore`. A repository ignoring it some other way is not reported as broken. A
licensed document in a tracked path is the leak `push` refuses, arriving through `git add -A`
instead.

It **re-hashes each cached artifact before placing it**. One whose bytes no longer match its digest
is not placed. A file an earlier run placed for it is removed. The run names the cache's copy and
exits non-zero. `pull --verify` fetches a fresh copy from the vault the corpus routes it to.
`gc --damaged --yes` deletes one no vault holds.

### Selecting artifacts

`vault push`, `pull`, `status`, `materialize` and `verify` act on everything they cover.
Each takes a selection to act on less.

```bash
yidam vault pull pearl-2009                      # one entry: its bytes and their readings
yidam vault materialize pearl-2009 --no-readings # just the PDF
yidam vault status --media-type 'text/*'         # every text artifact
```

A **target** is a sha256 or a catalog entry. An entry is named by its slug or its path.
Several targets are a union. The catalog is flat, so a slug names exactly one entry.

Three flags filter what the targets chose, or everything when there are none.
`--media-type` keeps one type, or `type/*` for every subtype.
`--readings` keeps only readings, and `--no-readings` keeps only the bytes the records name.

**A selection that matches nothing is refused.** A target no entry carries exits nonzero and names
itself. So does a filter that leaves nothing. A typo is never a successful run over nothing.

`verify` checks only the cache. Given digests alone, it needs no repository, and each must be cached.
A slug or a filter reads the catalog, so that form needs one. It counts what is not fetched yet.

`push --artifact` and `materialize --entry` are each one more target. A selection names catalog
artifacts, so it is refused beside `--index`, `--embeddings` or `--bundle`.

### What `push` refuses

**`vault push` is the first egress channel `yidam` itself opens.** An artifact must clear two
independent checks, and neither implies the other:

- **`.yidam/private-paths`** — about *this repository*. An artifact whose record sits under a
  declared path is never uploaded, whatever its licence says. Same rule the release workflow
  applies to a bundle, for the reason it gives: *the artifact outlives the access.* A line that
  is not a path, such as `x/*`, refuses the whole push and is quoted.
- **`redistributable`** — about *the source*. A catalog artifact is **not pushed unless its record
  says `redistributable: true`.** A default of "upload unless told otherwise" would make the first
  push anybody runs a redistribution nobody chose. A catalog is full of papers.

**Both checks are [policy](#the-rules-this-repository-writes-about-itself)**, not code in this
binary. `disclose/record` covers an artifact the catalog names, `disclose/derived` one this
repository computed. What they say is unchanged. A repository may state its own rule in
`.yidam/policy/`, and `yidam policy check` names it if it has.

Refusals are grouped by the store they were headed for, each under that store's own `audience`.
The reader learns what they were about to publish to, and with several vaults, which boundary
held. A selection and `--vault` narrow what is sent and never bypass either check. A digest the
corpus does not record is refused, because it carries no `redistributable` and no path to check.

`yidam doctor` warns when two vaults resolve to the same credentials. That is legal, since one
account can own two buckets. It is also what a half-finished isolation setup looks like. The two
are indistinguishable from outside, so it reports the shape and lets the reader decide.

## The rules this repository writes about itself

A gate's refusals are rules. A rule compiled into this binary is one the corpus it governs cannot
argue with. RFC-0024 makes the rule a committed file instead: **git stores the rule, and `yidam`
evaluates it.** The rules are [Rego](https://www.openpolicyagent.org/docs/policy-language),
evaluated in-process — there is no daemon, no sidecar, and no network.

| Command | What it does |
|---|---|
| `policy check` | Compile every rule; report each decision and whether it is inherited or this repository's own. Exits 1 if a rule names a builtin this build does not carry, and 2 if a rule does not compile |
| `policy eval --decision <name>` | Ask one decision about one situation. Reads the input as JSON from `--input <file>` or stdin; `--explain` names the rule that fired |
| `policy gate` | Ask a decision about *this repository* and exit 1 if it refuses. The form a workflow calls. With `--kind bundle` it also refuses a `.yidam/bundle.yiz` that says `uncommitted: true`, unless `--allow-uncommitted` is passed |
| `policy test` | Run every `test_*` rule in every `*_test.rego` |

Each command's usage, arguments and flags are written from its `--help`:

<!-- GENERATED: yidam usage group: The rules this repository writes about itself -->
`yidam policy [OPTIONS] <COMMAND>`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam policy check [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--format <FORMAT>` | Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam policy eval [OPTIONS] --decision <DECISION>`

| Argument or flag | Effect |
|---|---|
| `--decision <DECISION>` | `family/name` — see `yidam policy check` for the set |
| `--input <INPUT>` | The decision input, as JSON. Reads stdin when absent |
| `--explain` | Name every rule that fired, not just the verdict |
| `--format <FORMAT>` | Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam policy gate [OPTIONS] <DECISION>`

| Argument or flag | Effect |
|---|---|
| `<DECISION>` | `family/name` — see `yidam policy check` for the set |
| `--kind <KIND>` | Which computed artifact, for `disclose/derived`. Values: `index`, `embeddings`, `bundle` |
| `--public` | This repository is publicly readable, for `disclose/at_rest`. Absent means private, which refuses nothing. In CI this is `github.event.repository.private`, which the runner already has — no API call, so the job stays hermetic. |
| `--allow-uncommitted` | Accept a bundle whose manifest says `uncommitted: true`, for `--kind bundle`. `.yidam/bundle.yiz` is refused otherwise, where it is there: the commit it names does not hold its contents. |
| `--format <FORMAT>` | Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam policy test [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--format <FORMAT>` | Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |
<!-- /GENERATED -->

`check`, `eval` and `test` need no repository. The default policy is compiled in. Somebody
working out why a push was refused can ask without a checkout. `gate` is the exception. It builds
its input from the working tree, and there is nothing to answer about without one.

`--format json` emits the report contract on all four. It did not until #893 — the fields
arrived with no envelope around them, against RFC-0024's own stated dependency on RFC-0001.
If you read `policy test`'s `passed`, it is now `passing`. This contract reserves `passed`
for a gate verdict, which is a boolean.

### The decisions

The first family is **disclosure** — what this repository may let leave.

| Decision | Asks |
|---|---|
| `disclose/at_rest` | May this material sit in this repository, given whether it is public? |
| `disclose/record` | May these bytes be uploaded, given what their catalog record says? |
| `disclose/derived` | May this computed artifact — an index, an embedding set, a bundle — be uploaded, given what it was built from? |

`disclose/record` and `disclose/derived` are separate because their evidence is. A record-bearing
artifact is judged by what its record says. A computed one has no record, so it is judged by what
it encodes. Neither consults whether the repository is private, and `at_rest` does — *the artifact
outlives the access*.

**Routing is not a policy decision.** Which vault an artifact goes to is [`vault
list`](#artifacts)'s question. Whether it may go at all is this one. The two are kept apart
because they fail differently. A route is edited casually by somebody reorganising storage. A
licence is not something that edit is allowed to undo.

### Overriding a rule

Write `.yidam/policy/<name>.rego` declaring the same package. **That rule then decides** —
including by being more permissive than the default. RFC-0024 records the argument for and
against that.

An override is never silent. `policy check` names it and the file it came from. `policy test` runs
the *inherited* cases against your rule, and reports which expectations it no longer meets:

```
$ yidam policy test
  ok       test_no_overlap_permits
  changed  test_a_private_path_beats_a_licence
  changed  test_silence_is_not_a_licence

10 passed, 0 failed, 5 changed by an override
```

Those are not failures; a repository is entitled to decide. They are the list to read before
concluding the override says what you meant. `policy check` compares *text*. Whether a rule is
more permissive than the one it replaced is a question about every possible input. Nothing here
claims to have answered it. The `changed` list is the closest thing to an answer.

A repository's *own* `*_test.rego` failing is a failure, and it exits 1.

An override is also reported by `yidam lint` as `policy-override` at `Info`. It therefore reaches
the JSON report and the editor. `yidam doctor` reports it too, and is where a policy that does not
compile is caught, as a `fail`. Neither gates: the repository decided. What neither permits is
deciding *quietly*.

## Export

| Command | What it does |
|---|---|
| `export` * | Export the domain model. `--format`, `--out`, `--list`, `--force`, `--prefix`, `--allow-breaking`, `--with-corpus`, `--dialect` |
| `bundle` * | Alias for `export --format bundle`, kept for compatibility *(no flags)* |
| `schema` * | Emit JSON Schema for the corpus shapes into `.yidam/schemas/`. A file it did not write is left alone, and the run refuses; `--force` replaces it. `--settings` prints the editor `yaml.schemas` mapping instead |

Each command's usage, arguments and flags are written from its `--help`:

<!-- GENERATED: yidam usage group: Export -->
`yidam export [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--format <FORMAT>` | Output format (use --list to see available formats and their status). Values: `bundle`, `web`, `rdf`, `graphml`, `sqlite`, `llms`, `warehouse` (RFC-0049: the ontology as a warehouse contract (DDL and `contract.json`), in BigQuery's dialect or, with `--dialect duckdb`, DuckDB's (RFC-0074)), `textql` (RFC-0049: Markdown and CSV for TextQL's git-synced Ontology folder) |
| `--out <OUT>` | Output path (default: format-specific, e.g. .yidam/bundle.yiz for bundle; stdout for llms) |
| `--webllm-model <MODEL_ID>` | WebLLM model id for the web format's chat panel (default: Llama-3.2-1B-Instruct) |
| `--rdf-format <FORMAT>` | RDF serialization for the rdf format (default: both Turtle and JSON-LD). Values: `turtle`, `jsonld` |
| `--token-budget <TOKENS>` | Approximate token budget for the llms format (1 token ≈ 4 chars; default: unlimited) |
| `--force` | Overwrite generated files edited since the last export (warehouse, textql). A file yidam did not generate is never touched |
| `--prefix <DIR>` | Where the folder sits in the TextQL repository, for the navigation row the textql format prints (default: the output folder's name) |
| `--allow-breaking` | Write a breaking contract change (a removed or retyped column, a removed value) to ddl/&lt;dialect>/breaking/ for review instead of refusing it (warehouse) |
| `--with-corpus` | Add the corpus's own nodes as the feed `corpus`: NDJSON rows, their load scripts and load.sh, under feeds/corpus/ (warehouse) |
| `--dialect <DIALECT>` | SQL dialect for the warehouse format: bigquery or duckdb (default: bigquery). Values: `bigquery`, `duckdb` |
| `--list` | List available export formats and their implementation status |

`yidam bundle [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam schema [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--settings` | Print the editor `yaml.schemas` mapping instead of writing schema files |
| `--force` | Replace a schema file `yidam schema` did not write, rather than refusing the run. For files an earlier release wrote before it marked its output; a repository that compiles its own schemas into .yidam/schemas/ should not run this at all |
<!-- /GENERATED -->

`yidam export --list` reports each format and its implementation status in *your* build. That is
the reliable answer, because two of the nine are feature-gated:

| Format | Produces | Needs |
|---|---|---|
| `bundle` | `.yidam/bundle.yiz` — corpus, ontology, skills, decisions, roles, index. A role is packed without its dot-named files and directories | default |
| `web` | Feeds for the browser shell. `--webllm-model` names the chat panel's model. A graph view beside search draws every node, filtered by class and by standing | default |
| `graphml` | GraphML for graph tools | default |
| `llms` | A flattened corpus for a context window, on stdout unless `--out` names a file. `--token-budget` | default |
| `rdf` | Turtle and JSON-LD. `--rdf-format` picks one. Subjects are locators under a declared `public_base`, else `urn:yidam:` names | `export-graph` |
| `sqlite` | SQLite + sqlite-vec | `export-sqlite` |
| `warehouse` | `warehouse/`: the ontology as a warehouse contract (`contract.json` and migrations under `ddl/<dialect>/`), plus one load script per table for each feed under `.yidam/warehouse/feeds/` (`feeds/<feed>/<table>.sql`). `--dialect` is `bigquery` (the default) or `duckdb`. A feed's `dialect:` says which it targets, and a feed of the other is listed as not rendered. A folder holds one dialect, and an export of the other into it is refused. The first export writes `0001_init.sql`. Each later one diffs against the `contract.json` it left. An additive change writes the next numbered migration, and no change writes none. A class table lists the class's valid `metrics:`, the `cardinality:` bounds of the edges it declares, and the edge groups it declares `acyclic:`; an invalid one is left out and named. None changes the DDL. A breaking change (a removed, renamed or retyped column, a removed value, a tightened or newly required column, a removed metric or one whose `aggregate`, `over` or `by` changed, a loosened bound, a removed `acyclic:`) is refused; `--allow-breaking` writes it to `ddl/<dialect>/breaking/<n>.sql` for review. A feed that does not fit the contract is refused, and classes no feed maps are listed. A file edited since the last export is refused; `--force` overwrites it, except a migration, whose edit it records and keeps. A file it did not write is left alone. `--with-corpus` adds the feed `corpus`: each table's rows as `feeds/corpus/<table>.ndjson`, its `.sql` (and for BigQuery a schema file), and a `load.sh` that loads and merges them. A row's `id` is the node's reference. A node the contract cannot place is refused, naming it. Without the flag, no instance data is written. See [RFC-0049](rfcs/0049-warehouse-contract.md) and, for DuckDB, [RFC-0074](rfcs/0074-duckdb-is-the-second-warehouse-dialect.md) | default |
| `textql` | `textql/`: the same contract as Markdown and CSV for a TextQL Ontology folder. It writes a `README.md` navigation table, `warehouse.md` (provenance columns, feeds, date precision), one `classes/<class>.md` per class (with a Metrics section, and a Bound column on its Links where it declared one) and one `vocab/<class>__<property>.csv` per value set. It writes no `ANA.md`; it prints the row to add there, under `--prefix` (default: the output folder's name). The ownership rules are `warehouse`'s, and `--force` works the same way | default |

**A directory that is not a corpus is refused, not exported empty.** `export`, `bundle` and
`schema` check for `.yidam/` first. `schema --settings` is the exception: it prints a
compiled-in mapping and reads no corpus.

**A bundle over uncommitted edits says so.** Where a file it packs differs from `HEAD`, `bundle`,
`export --format bundle` and `export --format web` warn and write `uncommitted: true` in the
bundle's manifest. They exit 0. `vault push --bundle` and `policy gate` then refuse to send it,
unless you pass `--allow-uncommitted`. See [What a bundle is](sharing-derivations.md#what-a-bundle-is).

**A declared private path refuses the export.** `export`, in every format, and `bundle` write
nothing when `.yidam/private-paths` covers part of what they read. `index push`, `cluster pin` and
a `serve --mcp --http` that others can reach refuse the same way. See
[Two audiences are two repositories](sharing-derivations.md#two-audiences-are-two-repositories).

## Serving the domain computer

| Command | What it does |
|---|---|
| `serve --mcp` | MCP over stdio — the agent surface. See [Connecting an agent](mcp-server.md) |
| `serve --mcp --http` | The same server over HTTP, for a client that takes a URL rather than spawning a process. `--bind` (loopback by default; an address off loopback with no token prints a startup warning naming every tool it serves), `--port`, `--allow-origin`, `--token-file` (or `YIDAM_SERVE_TOKEN`) to require a bearer token, or `--oauth <file>` to accept an identity provider's access tokens instead and serve `/.well-known/oauth-protected-resource`. `--bundle` serves a `.yiz`, or the git bundle `cluster pin` made, read-only. `--drafts` leaves what `propose` would write in `--vault-url`'s vault, for [`cluster land --drafts`](cluster-runs.md#land-what-a-server-drafted); it needs `--oauth`. `/healthz` and `/readyz` need no token. It [never waits for its stderr to be read](mcp-server.md#its-stderr-and-who-reads-it) |
| `serve --mcp --profile openai` | `search` and `fetch` in place of the canonical tools, for ChatGPT deep research. Renders `retrieve` and `get_node`; every canonical tool refuses with `not-in-profile`. Needs `--public-base <url>` or a top-level `public_base`. Read-only. See [Connecting an agent](mcp-server.md#as-two-tools-for-chatgpt-deep-research) |
| `serve --mcp --tools <names>` | Only the named canonical tools, comma-separated; every other refuses with `not-in-profile`. Overrides `[serve] tools`. Not with `--profile`. See [Connecting an agent](mcp-server.md#serving-fewer-tools) |
| `serve --list` | The `serve --mcp --http` servers you are running on this machine. It serves nothing. Each announced server is asked whether it is still there, and a dead one is reported as `stale`. `--format json` is for a program. A loopback server announces by default; `--no-announce` and `--announce` decide for one server. See [Finding a running server](mcp-server.md#finding-a-running-server) |
| `serve --lsp` | LSP over stdio — the editor surface. See [Editor setup](editor-setup.md) |
| `record` | What `serve --mcp` was asked, read from the record `[serve] record` keeps. Reads only, and exits 0 |
| `record --node <id>` | The recorded calls that returned one node or asked for it by id, and how many more may have. Reads only, and exits 0 |
| `record --fold` | Commits the record's new lines into `.yidam/consumption.json` as one `refresh:` commit, naming each question by a keyed digest. Commits nothing when nothing is new |

Each command's usage, arguments and flags are written from its `--help`:

<!-- GENERATED: yidam usage group: Serving the domain computer -->
`yidam serve [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--mcp` | Serve MCP over stdio — the agent surface. In the light default; `retrieve` fuses vector and keyword rankings, or degrades to keyword search without an index |
| `--lsp` | Serve LSP over stdio — the editor surface. In the light default |
| `--profile <NAME>` | Serve a profile's tools instead of the canonical ones (RFC-0027). `openai` serves `search` and `fetch`, for ChatGPT deep research and company knowledge. A rendering of `retrieve` and `get_node`, not a second implementation; every canonical tool refuses with `not-in-profile`. Read-only, so a corpus declaring `[serve] act = true` is refused. Needs a public base. Values: `openai` (`search` and `fetch`, for ChatGPT deep research and company knowledge) |
| `--public-base <URL>` | The absolute URL every `url` a profile renders sits under, for this run. Overrides a top-level `public_base` in `.yidam/config.toml`. A loopback base such as `http://localhost:8787` is accepted, so a tunnel or a local test needs no deployment. |
| `--tools <NAMES>` | Serve only these canonical tools, comma-separated, for this run (#2442). Every other canonical tool refuses with `not-in-profile`, and the handshake lists the ones served. Overrides `[serve] tools` in `.yidam/config.toml`. A consulting repository needs only `retrieve,get_node,open_questions`. |
| `--http` | Serve MCP over HTTP instead of stdio — the remote agent surface (#423). Every platform that reaches a corpus by URL needs this; none of them can spawn a subprocess on someone else's machine. It serves the tiers the server declares; `act` needs RFC-0029's conditions, loopback bind among them. One corpus. With no token it authenticates nobody; set YIDAM_SERVE_TOKEN or `--token-file` to require one. |
| `--bind <BIND>` | IP address to bind `--http` to; a name such as `localhost` is refused. Defaults to loopback, which the MCP spec asks for: a server on 0.0.0.0 is reachable by anything on the network, and this one authenticates nobody. Any other address prints a warning naming the tools it exposes. Default: `127.0.0.1` |
| `--port <PORT>` | Port for `--http`. Default: `8787` |
| `--allow-origin <URL>` | A browser origin that may reach `--http`. Repeatable. The spec requires Origin validation against DNS rebinding, where a page on another site drives a server bound to localhost. A request carrying no Origin — curl, and every server-to-server client — is not a cross-origin request and passes without this flag. |
| `--token-file <PATH>` | A file holding the bearer token `--http` requires on every request. Or set YIDAM_SERVE_TOKEN; not both. There is no flag taking the token itself, because argv is visible in `ps` and in shell history. A token does not lift the loopback rule for `[serve] act`. |
| `--oauth <PATH>` | A TOML file naming the OAuth issuer whose access tokens `--http` accepts. yidam is the resource server and never issues a token. The file names this server's `resource`, the `issuer` and its `jwks_uri`. Not with a static token. |
| `--drafts` | Leave what `propose` drafts in `--vault-url`, for `yidam cluster land --drafts` to land. For a server other machines reach. Each call drafts as the person `[serve.oauth.authors]` maps its verified subject to. The server writes no branch and holds no git key, and it does not serve `doubt`. The corpus must declare `[serve] act`. |
| `--bundle <DIGEST|PATH>` | Serve a bundle instead of a checkout: a file, or its sha256 to fetch from `--vault-url`. Either a `.yiz` or the branch bundle `yidam cluster pin` makes. It is unpacked into scratch and served read-only, unless `--drafts` is given with a branch bundle. A digest is verified before anything is unpacked. |
| `--vault-url <URL>` | The vault a `--bundle` digest is fetched from and `--drafts` are left in — `file:///path` or `s3://bucket/prefix` |
| `--vault <NAME>` | The vault's name, which decides which credential variables are read. Default: `default` |
| `--announce` | [experimental] Announce this server to other programs you run, whatever its bind (RFC-0104). A server on loopback announces without this. It writes one file in a directory only you can read, naming its endpoint, corpus, pid, version and whether it needs a token, and never the token. `serve --list` reads those files. |
| `--no-announce` | [experimental] Do not announce this server. Overrides `[serve] announce` and YIDAM_SERVE_ANNOUNCE |
| `--list` | [experimental] List the `serve --http` servers you are running on this machine, and serve nothing. Each announced server is asked whether it is still there. One that is gone is reported as stale and its file removed. `--format json` is for a program. |
| `--format <FORMAT>` | [experimental] Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |
| `--vault-region <REGION>` | The S3 region, where `--vault-url` is an S3 one |
| `--vault-endpoint <URL>` | An S3-compatible endpoint, for a store that is not AWS |
| `--vault-path-style` | Address the bucket in the path rather than the host, for endpoints that need it |

`yidam record [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--fold` | Commit the file's new lines into `.yidam/consumption.json` as a `refresh:` commit |
| `--node <ID>` | List the recorded calls that returned this node or asked for it, and count the ones that cannot be told |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |
<!-- /GENERATED -->

**`--root <DIR>` matters most here**, and `serve` is where it started (#421). A client
configures a command line, not a working directory. Without the flag the corpus depends on
wherever the client happened to spawn the process. That is what
[Connecting an agent](mcp-server.md#the-working-directory-is-load-bearing) used to document a `sh
-c 'cd … && exec …'` workaround for. A directory that is not in a corpus is refused, not served
empty.

**Both transports are in the default build**, and so is `vector-read`. It upgrades MCP's
`retrieve` from keyword search alone to a fusion of vector and keyword rankings. It adds nothing else. A build without it still
serves every other tool. It says `degraded` on the calls where the difference shows.

**`serve --mcp` writes nothing unless the corpus says to.** With `[serve] record = true` in
`.yidam/config.toml` it appends one line per `tools/call` to `.yidam/record/calls.jsonl`. The line
names the tool, a digest of its arguments, the row count and the latency. It also names whether
retrieval was degraded, and the corpus commit it answered from. Never the query text.
`[serve] record_words = true` is the one exception: it keeps the words the corpus had no name for.
`.yidam/record/` must be gitignored and the server refuses to start until it is. See
[Configuration](configuration.md#serve-record).

**`yidam record` reads that file.** It prints the calls per tool, then one sentence per
question the record answers. Those are the empty answers, degraded retrieval, `act`-tier calls,
and tools never called. It also names the corpus nodes no recorded `retrieve` returned. A missing file is reported as *nothing was recorded*. That is not the same
as *nothing was asked*, and the command says which one it found. It never gates: the file is
gitignored, so a fresh clone or CI runner does not have it.

**`yidam record --node concept/a` lists the calls that reached one node**, for when you withdraw or
revise it. Each has its time, the commit served, the tool, the outcome and the row count:

```
$ yidam record --node concept/a
concept/a: 3 recorded calls returned it or asked for it, of 6 in .yidam/record/calls.jsonl.
It is not in the corpus now. Commit 2bb499a is the last that touched it.

  2026-12-23T14:02:11Z  2bb499a  retrieve  ok, 5 rows
  2026-12-23T14:02:12Z  2bb499a  get_node  ok
  2026-12-23T14:02:12Z  2bb499a  claims    ok, 4 rows

1 more call may have returned it, and the record cannot say:
  claims  1  it was filtered by class or not at all, or named a node with arguments not tried

This is a lower bound: it lists the recorded calls that can be matched to this id. No match does not mean that nobody read the node.
Only the id concept/a was searched for. If the node was renamed, search for each id it had.
```

A `retrieve` line names the nodes it returned. For `get_node`, `fetch`, `claims` and `neighbors` the
command digests the arguments a client would send. Then it looks for that digest. **It is always a
lower bound**, and the report says so each time:

- An unusual argument is missed. The limits and depths tried are the common ones.
- A call that names no node is counted by tool and not listed. That is an unfiltered `claims`, and
  any `query`, `pack` or `list_nodes`.
- A read of another node that the corpus has now is ruled out, and is not in that count. Neither is
  a refused call, which returned nothing.
- Calls that only the committed fold holds are counted and not searched. The fold keeps no call.

The id need not exist. The report says whether the corpus has it now. If not, it says whether this
branch's history does. So a mistyped id does not read as a node nobody asked for.
[RFC-0095](rfcs/0095-what-was-asked-for-and-is-not-modeled.md#7-which-calls-reached-a-node) has the
reasons.

A record line also carries `unmatched`. For a `covers` call it counts the question's words that
matched no corpus name. It is null for every other tool, and it never holds the words.

`reason`, `class` and `relationship` say why an answer held nothing. The first is the code the
answer carried. The other two are names the corpus has. `--fold` commits all three, with a keyed
digest of the question. `yidam fit` is what reads them.

**`--fold` keeps a secret in `.yidam/record/question.key`**, and makes it the first time it needs
one. It keys the digests, so that nobody with the repository can check a guessed question against
them. Losing it gives repeat questions new ids. See
[Configuration](configuration.md#the-question-secret).

## Measuring the corpus

| Command | What it does |
|---|---|
| `bench` | The committed goal set: anchored traversal against flat retrieval. `--budget`, `--scaling`, `--write`, `--corpus`, `--keyword` |
| `fit` | Where each class and its instances have parted: what is authored and not declared, and declared and not used. Then what was asked for and is not modeled. `--class` |

Each command's usage, arguments and flags are written from its `--help`:

<!-- GENERATED: yidam usage group: Measuring the corpus -->
`yidam bench [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--budget <BUDGET>` | The flat arm's budget — `retrieve`'s `k`, defaulting to the 5 `serve --mcp` uses. Default: `5` |
| `--scaling` | Measure the arms that are functions of N over generated corpora, rather than this repository's corpus. Needs no index: the flat arm is constant in N and is excluded by argument |
| `--keyword` | Measure keyword search: every arm runs on it, index or not, and needs no model. Reports scores and never fails on them; not comparable with a run without it |
| `--write <DIR>` | With `--scaling`: write generated corpora as git repositories, each in its own directory under DIR, and measure nothing. For timing a command at a size |
| `--corpus <NAME>` | With `--write`: the generated corpus to write, or the set of them. Default: `table` |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam fit [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |
| `--class <NAME>` | Report one class instead of every class the corpus owns |
<!-- /GENERATED -->

`--scaling` measures the arms that are functions of N, over generated corpora rather than this
repository's own. It needs no index. The flat arm is constant in N, and is excluded by argument
rather than by omission.

`--scaling --write <dir>` writes generated corpora to disk and measures nothing. Each is a git
repository with a catalog and a history, in its own directory. Use one to time a command at a
size no example has. `--corpus` names one corpus, or a set of them, and an unknown name prints
both lists. It defaults to `table`, which is five corpora of up to 64,000 nodes. A directory
that already holds something is refused.

Without an index, `bench` refuses to run. `--keyword` runs every arm on keyword search instead,
index or not, with no model. The report says `retrieval: keyword`, and the run never fails on
its scores. Comparing keyword search with the index stays a manual run on an indexed corpus:
run `bench` with and without `--keyword`.

A goal may be negative: its correct answer is that the corpus has nothing. It carries no
`expect`. It carries `expect_absent:` with one of the absence codes `yidam query` reports,
such as `predicate-unsatisfied`. The anchored arm passes when it returns nothing and gives
that code. Nothing returned for another reason is a fail. The flat arm passes when
`retrieve` returns nothing, and fails under `--keyword` when it returns nodes. On the index
route it has no verdict, because it returns the nearest nodes for any question. A negative
goal is in none of the means. The summary counts these goals on a line of their own.

A goal can expect a node the corpus does not have, after a deletion for example. No arm can return
it, so every arm's recall falls for a reason that is not the arm's. The report names the node under
the goal, and `--format json` lists it in `expect_missing`. The scores are printed and counted in the
means as before, and the run still exits zero.

### What `lint` holds a goal set to

Where `.yidam/bench/goals.yml` exists, `yidam lint` holds each goal's `expect` to the corpus. You do
not have to run `bench` to learn that a goal is stale.

| Check | Level | What it reports |
|---|---|---|
| `goal-node-missing` | Error | A goal expects a node that does not exist |

The finding gives the goal, the node and its line. Correct the id, or remove the goal.

- **A node that does not parse is not missing.** `malformed-yaml` reports it.
- **A goal may name a node of a dependency**, as `pkg::class/name` or by its path under
  `.yidam/tonpa/`. It is reported where the installed copy has no such node, or where nothing
  declares the package. A declared package that is not installed here gives no finding.
- **A file `bench` would refuse is one finding of this check.** No other check reads `goals.yml`.
- **A negative goal names no node**, so there is nothing to hold.

`rename` and `migrate` edit `expect` with the node, so neither leaves a finding.

### What `lint` holds a question set to

`.yidam/bench/questions.yml` holds questions with the nodes a correct answer cites. No command
scores one yet. Where the file exists, `yidam lint` holds it to the corpus. The corpus can change
after the questions were written.

| Check | Level | What it reports |
|---|---|---|
| `question-set-malformed` | Error | The file is not a question set. The first fault is given, with its line |
| `question-cite-unresolved` | Error | A question cites a node the corpus does not have |
| `question-unsupported` | Warn | The cited nodes exist, and no longer show what the question needs |

`question-unsupported` has three causes. No spelling of the question's `value` is in a cited node as
a whole word. No sentence or link in a cited node is tagged at the question's `standing`. Or the
question is `multi-hop` and no links join its nodes. A property that declares a standing counts only
where the node tags no sentence. Each set under `also` is held alone.

**A clean run does not prove a question true.** The check sees that a node makes an open claim. It
does not see that it is the claim the question is about.

A finding names the question and never prints the `value` or the `standing` it expects. A person may
be labelling answers without knowing what was expected.

`yidam rename` rewrites a node's id wherever a question's `cites` or `also` names it. It does the same
in a goal's `expect`, in `goals.yml`. So does each `yidam migrate` step that moves nodes: `class`,
`split` and `merge`. An `expect` entry keeps the form it was written in, with or without `.yml`.
Comments, order and every other byte stay as written. The plan lists each of these edits, and the
count includes them.

`migrate class` also renames the class in a goal's `anchored` query. A `split` or a
`merge` rewrites no query, because it cannot say which class a step meant.

`migrate property` and `migrate value` rewrite a query's filters, at each step that names the class.
Some filters are left as they are:

- A `*` step, because it is at any class.
- A value filter that would then select other values. An example is `~` with part of a value.

The report names each goal it leaves, with the reason, and changes nothing in that goal.
Ten more migrations rewrite no query. They name each goal whose query uses what changed:

| Migration | The goals it names |
|---|---|
| `move-property`, `remove-property`, `retype`, `promote` | Those that filter on the property |
| `move-edge`, `remove-edge` | Those that follow the edge, or count its links |
| `edge` | Those that follow the edge to the old target. A `*` step still reads the links |
| `split` | Those with a step at the class, which now has fewer instances |
| `merge` | Those with a step at either class. One is gone, and the other has more instances |
| `retire` | Those with a step at a retired class, a hop that ends there included |

A named goal can still be right, after a `split` for example. In `--format json` these goals are rows
of `unhandled`.

A set that cannot be read is left alone, and the report names it. An id or a query
with an escape in it cannot be edited in place. It refuses the whole command. So does a goal that
would then expect one node twice.

`fit` reads the working tree and writes nothing. It exits zero whatever it finds. Each class
gets four readings. `undeclared` lists the relationships its instances author that its
`edges:` does not name. `unauthored` lists the `edges:` entries no link exercises.
`uncarried` lists the `properties:` entries no instance carries. `edge_policy` is the fourth,
and reads `unstated` where the class wrote none.

Nothing in the report is a finding. A relationship under `undeclared` is one `lint` licenses
wherever the class is `characteristic`. The report counts those and dates them. `since` is
the commit the relationship has stood undeclared from, with the corpus-touching commits
after it. It is left out where history cannot say: outside git, and in a shallow or partial
clone.

An unused declaration carries the `review` state `graph` reports for it. The text puts the
[agents its commit names](configuration.md#which-co-authors-are-agents) after it. An `unattested`
edge nothing authors is one somebody wrote and the corpus never took up. `--class` narrows
the report to one class, and the totals with it.

**The last section is what was asked for and is not modeled** (RFC-0095). It reads the record
`[serve] record` keeps, and the counts `yidam record --fold` committed:

| List | A row is |
|---|---|
| `words` | A word `covers` could not place, with every form asked. It leaves once a class, a node or a relationship goes by it, or a class declares it with `aliases:` |
| `undeclared` | A class or relationship a query named that the corpus does not have |
| `gaps` | An absence or rejection code, with the class and relationship it is about |
| `empty` | One question that keeps coming back empty, for a reason naming no declaration |

A row needs a second call. Rows are ordered by the days from the first call to the last. What
was wanted for longest comes first. **Each row names its questions**, as a tool and a
digest. It is the keyed digest a fold commits, or the plain one where this clone has never folded.
The text shows three of them and the JSON shows all.

The first two lists hold callers' words. They need
[`[serve] record_words`](configuration.md#serve-record_words). They are read only on the
machine that served the calls. Without the key, the section counts the questions it could not
name.

What the corpus has gained since is counted as *modeled since* and not listed. A corpus that
keeps no record is told that nothing is known. That is not the same as nothing being asked.
Calls from an older yidam kept no reason, and are counted apart. The section is left out under
`--class`, because a word nothing declares belongs to no class.

## Deriving and maintaining a repository

| Command | What it does |
|---|---|
| `init` * | Write the smallest runnable corpus into the repository you are standing in. `--class` (repeatable), or `--example <name>` for a worked corpus, committed |
| `clone` * | Copy the template into a new directory and `git init` it. Target must not exist |
| `overlay` * | Add yidam infrastructure to an existing git repo. `--backfill`, `--backfill-ref` |
| `backfill` * | Write a decision record for each epistemic commit in history. `--since` |
| `import notes` * | Draft a node of `--class` per Markdown note in a folder, on a `propose/import/…` branch. The checkout is not touched. `--dry-run` writes nothing; `--force` replaces an earlier import's branch. Exits nonzero if a note was refused |
| `tonpa` * | Manage bundle dependencies in `.yidam/tonpa/`. **Needs `tonpa`** (a default) |
| `vendor status` | The yidam commit this repository is pinned to, and whether its origin has a newer release. `--ref <ref>`, `--root`, `--format json` |

Each command's usage, arguments and flags are written from its `--help`:

<!-- GENERATED: yidam usage group: Deriving and maintaining a repository -->
`yidam init [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--class <NAME>` | A class to declare; repeat for each. Defaults to `concept` and `observation` |
| `--example <NAME>` | Write a worked example corpus instead, and commit it; `streamflow` is the quickstart's |

`yidam clone [OPTIONS] <TARGET>`

| Argument or flag | Effect |
|---|---|
| `<TARGET>` | Directory to create (must not already exist) |
| `--ref <REF>` | Copy the template at this tag, branch or commit of the checkout, not at its newest release. `HEAD` is the commit the checkout is on; uncommitted changes are left out |

`yidam overlay [OPTIONS] <TARGET>`

| Argument or flag | Effect |
|---|---|
| `<TARGET>` | Root of an existing git repository |
| `--ref <REF>` | Copy the template at this tag, branch or commit of the checkout, not at its newest release. `HEAD` is the commit the checkout is on; uncommitted changes are left out |
| `--backfill` | Scan the repo's git history and write a decision record into .yidam/decisions/ for each epistemic commit (heuristic verb classification; corpus nodes are not extracted) |
| `--backfill-ref <REF>` | Only scan history reachable from HEAD but not from this ref (e.g. v1.0.0, main~100) |

`yidam backfill [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--since <REF>` | Only scan history reachable from HEAD but not from this ref (e.g. v1.0.0, main~100) |

`yidam import [OPTIONS] <COMMAND>`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam import notes [OPTIONS] --class <CLASS> <DIR>`

| Argument or flag | Effect |
|---|---|
| `<DIR>` | The folder of notes. Read at any depth; files that are not `.md` are skipped |
| `--class <CLASS>` | The class every note becomes. It must be one the corpus declares |
| `--force` | Replace the proposal branch when it already holds a different import |
| `--dry-run` | Read and draft every note, and report; write nothing |
| `--format <FORMAT>` | Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam tonpa [OPTIONS] <COMMAND>`

| Argument or flag | Effect |
|---|---|
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |

`yidam tonpa add [OPTIONS] <SOURCE>`

| Argument or flag | Effect |
|---|---|
| `<SOURCE>` | Bundle URL (https://...), GitHub shorthand (org/repo[@tag]), or a sibling repository path (../sibling), optionally pinned to a commit (../sibling@&lt;sha>) |
| `--name <NAME>` | Override the package name derived from the URL |
| `--export <EXPORT>` | A file in a pinned path dependency's repository to read at the pin, unpack to .yidam/tonpa/&lt;name>/export/ and lock |
| `--remote <REMOTE>` | A git URL that holds a pinned path dependency's commit, for `tonpa install` to fetch it from on a machine with no sibling at the path, such as a CI runner |

`yidam tonpa install`

`yidam tonpa remove <NAME>`

| Argument or flag | Effect |
|---|---|
| `<NAME>` | Package name to remove |

`yidam tonpa list`

`yidam tonpa status`

`yidam tonpa verify`

`yidam tonpa update [NAME]`

| Argument or flag | Effect |
|---|---|
| `[NAME]` | Package name to update (omit to update all) |

`yidam tonpa split [OPTIONS] <CLASS>...`

| Argument or flag | Effect |
|---|---|
| `<CLASS>...` | The classes to move. Every instance of a named class moves, and no other does |
| `--dry-run` | Report only. Required: the split that moves files is not built |
| `--into <DIR>` | Where the new corpus would be written. Optional on a dry run, which reports whether it exists |
| `--as <SIDE>` | Which side depends on the other, and so holds the seams: `dependent` for the new corpus, `dependency` for this one. Required, with no default. Values: `dependent` (The new corpus depends on the origin, and holds every seam), `dependency` (The origin depends on the new corpus, and holds every seam) |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |

`yidam vendor <COMMAND>`

`yidam vendor status [OPTIONS]`

| Argument or flag | Effect |
|---|---|
| `--ref <REF>` | Compare the pin with this tag, branch or commit, not the newest `cli/v*` release |
| `--root <DIR>` | The corpus to act on. Defaults to `YIDAM_ROOT`, then to wherever this process started |
| `--format <FORMAT>` | Output format. `json` emits the machine-readable report contract (RFC-0016); `text` is unchanged and remains the default. Values: `text` (Human-readable prose, byte-identical to what this CLI has always printed), `json` (The machine-readable contract in this module). Default: `text` |
<!-- /GENERATED -->

`init` is the one of these that runs anywhere. `clone` and `overlay` copy the template out of
the yidam checkout the shell is standing in. In your own project neither of them does anything.
That was the whole of #1035.

`init` reads no template. It writes a class file per `--class`, one example node in each, and a
catalog entry. `--class` defaults to `concept` and `observation`. The tree it leaves passes
`graph-check` and `lint` as written. Every placeholder says what to replace it with. Each node
carries an `[open]` claim, so the first `open-questions` answers with something.

Two things it deliberately does not do. It does not run `git init`. A corpus is a git history
with a gate over it. Creating one where you are standing is a larger thing to do unasked.
`init` refuses and names the one line instead. It does not commit either. The first commit's
subject is a `genesis:` naming your domain. `export` and `bundle` read it back later, and only
you know the domain.

It also refuses, before writing anything, where git ignores a file it would write. `git add -A`
would leave that file out of the genesis commit without saying so. The message names each file and
the rule (#3027).

It refuses a tree that already holds a `.yidam/`, the way `clone` and `overlay` do. To add a
class to a corpus that exists, write its `.ont.yml` beside the others.
[first-corpus-by-hand.md](first-corpus-by-hand.md) explains the shape `init` writes.

`init --example <name>` writes one of the worked corpora under `examples/` instead. The binary
carries them, so no clone of the template is needed (#2271). It needs a repository with no
commits, and it commits the corpus, because an example's domain is known. An example with a
`history.toml` gets that history, dates included. The rest get one `genesis:` commit. Only the
example's own files are staged. It refuses, before writing anything, an index that already
holds a file, and names the first ten (#2850). `git rm --cached <file>` takes one out and keeps
it on disk. Each commit names its own paths, so a file staged while it runs stays staged. It
also refuses, before writing anything, where git ignores one of the example's files. The message
names each file and the rule (#2869). An
unknown name is refused with the names the binary carries.

`clone` copies the top-level paths `INHERITED` names in `cmd/payload.rs`, and no others (#2710).
`NOT_INHERITED`, beside it, names the paths known to be withheld. A gate holds every path at the
template root to one of the two lists. When `--ref` names a commit with a root path in neither
list, `clone` leaves it behind and prints its name.
Two of the withheld paths are `docs/` and `examples/`. The documentation here describes yidam itself. An example
is a whole foreign corpus that a new repository should not be born holding. The rest is machinery
this repository runs against itself. Also excluded: its installer, release and render scripts, its
packaging and its `.github/`. So are its plugin manifest, its editor launch configuration and its
demo shell.
A derived repository can neither run nor update any of it (#807).
`clone` ends by naming two routes out of the state it leaves. One is an agent at `BOOTSTRAP.md`.
The other is the by-hand page, given as a URL because `docs/` does not travel (#2269).
`overlay` refuses a target that already has a `.yidam/`. It also refuses a
target whose `.yidam.toml` holds anything besides the pin yidam writes, before it copies a file. It refuses the checkout it copies from,
by any path, since copying a file onto itself empties it (#1880). It also refuses a target whose
`yidam/`, `sadhana/` or `samudaya/` holds that checkout. It adds `yidam/`, `sadhana/`,
`BOOTSTRAP.md`, `mise.yidam.toml` and the `.yidam.toml` pin, without touching the repository's own
content. It also adds `samudaya/`, but only when this checkout holds seeds of its own.
Each subtree it copies is what git tracks under it. That is the answer `clone` already gives for
the whole template. A file this checkout does not track is not part of yidam. Build output, install
prefixes and editor caches therefore have no route into a repository that already holds your work.
Both commands need a git checkout of yidam as their source. Neither falls back to walking the
directory when it cannot read a tracked set.

`backfill`'s classification is **heuristic** — it reads leading verbs. It does not extract
corpus nodes, and the records it writes are a starting point for a person, not testimony.

`yidam lint` counts those records in one `decision-uncited` line, on `.yidam/decisions`. A record
leaves the count when something refers to it. It is named on its own line once a person adds a field
to it, such as `rationale:`.

It writes no record for four kinds of commit, and prints each one it skips:

- **An operational verb**, with or without a scope. `fix(cli):` is skipped as `fix:` is.
- **A merge whose subject git wrote**, such as `Merge pull request #7 from …`. A merge a
  person named is read.
- **A bot's commit under a verb outside the vocabulary**, such as a dependency bump. A bot is
  an author whose name ends in `[bot]`. One that writes `establish:` is recorded.
- **The `genesis:` or `overlay:` commit.** Bootstrap writes that commit's records itself.

Every other commit is recorded, including one written before the repository had a vocabulary.

### `import notes`

`import notes <dir> --class <class>` reads a folder of Markdown notes, such as an Obsidian
vault. Each note becomes a draft node of the one class. The class must exist, or the run
stops and lists the classes there are.

A node is named by its note's file stem, as a slug. Its `label:` is the stem as written. Its
`description:` is the note's body. Folders inside `<dir>` name nothing. Files that are not
`.md` are listed as skipped. Names that start with `.` are passed over.

Frontmatter is not carried into the node. The report lists its keys for each note. No claim
is tagged, and a note whose prose already carries an evidence tag is refused.

Each link is left in the body as its text: `[[T]]` as `T`, and `[[T|shown]]` as `shown`.
`[[T#heading]]` keeps the heading. A link inside code is not read. A link to another note in
the import, or to an existing node, also becomes an edge. Every edge has the relationship
`untyped-wikilink`. No ontology declares it, so `lint` names each edge as one to type. A class
with no `edges:`, or with `edge_policy: characteristic`, would hide them. Such a class is
refused for a run that would write an edge.

A link that names nothing is reported with its note and line. It gives no edge, and the note
is still drafted. No stub node is written for it.

A note is refused, with its reason, rather than given a guessed name. That happens when two
notes share a name, or the class already has a node of that name. It also happens when a
stem has no letter or digit. An embed, `![[T]]`, is refused by line. So is a link that names
nodes in two classes. The rest are still drafted, and the exit is nonzero.

The nodes go on one `migrate:` commit on `propose/import/<dir>/<HEAD>`. Review it, type the
edges `lint` names, and merge it. Run again at the same `HEAD`, the import changes nothing.

### `tonpa` subcommands

[Run the two-repository lab](across-repositories.md) to see which version the consumer reads before and after an update.

| Subcommand | Effect |
|---|---|
| `add` | Add a dependency, fetch it, and update the lock file. `../sibling@<sha>` pins a path dependency to a commit, and `--export <file>` locks a file read at that commit. `--remote <git url>` names where `install` fetches the commit from when the sibling is absent. A binding over a path dependency does not run on a cluster; a fetched one does |
| `install` | Install everything declared in `.yidam/tonpa.toml` |
| `remove` | Remove a dependency and delete its installed files |
| `list` | Installed packages with node counts and model info |
| `status` | Per-dependency: installed / missing / stale |
| `verify` | Check installed bundle hashes against the lock file |
| `update` | Re-fetch one or all dependencies to the latest bundle. A pinned path moves to the sibling's `HEAD`, or with an export to the commit that last wrote it |
| `split --dry-run <class>...` | Report what moving the named classes into a new corpus would cross. It writes nothing. `--as dependent\|dependency` is required; `--into <dir>` is optional. See [`tonpa split`](#tonpa-split) |

A bundle address with a user name or password follows redirects only on its own scheme, host and port.

[Sharing a derivation](sharing-derivations.md) covers publishing a `.yiz` and consuming one,
and what a cross-corpus citation is and is not.

### `tonpa split`

`tonpa split` is experimental ([RFC-0100](rfcs/0100-a-corpus-is-split-along-a-measured-cut.md)).
Only its report is built. Without `--dry-run` it is refused, and nothing here moves a file.

```sh
yidam tonpa split --dry-run parameter profile-point --as dependent
```

A split names classes. Every instance of a named class would move to a new corpus, and no other
instance would. The report says what that cut crosses:

- **moves** and **stays**: each class, its nodes, and the crossing edges that leave it and arrive.
- **edges**: the links that land on a node, inside each part and crossing. The crossing ones are
  counted by relationship, and by which side authors them.
- **sources**: the catalog entries cited from both sides, from the moved part only, and from the
  rest only.
- **declarations**: each class edge declaration whose `target` is a class on the other side.
- **names a moved node**: the decision records, skills, bench sets and bindings that do.
- **seams**: which corpus would hold them, and how many edges it would rewrite from the far end.

`--as` says which side depends on the other, and that side holds every seam. `dependent` makes the
new corpus depend on this one. `dependency` makes this one depend on the new corpus. An edge the
holding side already authors becomes a seam as written. An edge the other side authors is
rewritten from the far end. The node that wrote it loses the link. The report gives both
counts for the `--as` you chose, and for the other one.

An edge here is a `links:` entry that lands on a node, which is the edge `query` walks. A citation
is what `catalog-uncited` counts as one. A decision record, a skill, a bench set and a binding are
read as text. A mention is a moved node's `<class>/<name>` with nothing joined to either end. A
binding is also read for the moved classes its `classes` tables name.

`--into <dir>` is where the new corpus would go. A dry run does not need it. Given, the report
says whether the directory exists, which a split refuses.

The command is refused, with exit 2, where:

- a named class is not a class of this corpus. The refusal gives the count and the names.
- every class is named, so nothing would stay.
- `--as` is missing. It has no default, because the report is what tells you which is right.
- `--dry-run` is missing.

`--format json` puts the same fields under `cut`.

### `vendor status`

`vendor status` reads the pin in `.yidam.toml` and asks the pin's origin what is there now. It
compares the pin with the newest `cli/v*` release. `--ref` names a tag, branch or commit to
compare with instead. `mise run yidam-vendor-status` runs this command, and passes it `YIDAM_REF`.

It writes nothing in the repository. It exits zero whether the pin is current, old or ahead, and
also when the origin does not answer. It exits 2 when there is no `.yidam.toml` to read, or when
the origin has no such ref.

With `--format json`, `vendor.state` is one of these:

| State | Meaning |
|---|---|
| `up-to-date` | The ref is the pin |
| `newer` | The ref contains the pin |
| `ahead` | The pin contains the ref, as a pin on unreleased `main` does |
| `diverged` | Neither contains the other |
| `pin-not-held` | The origin does not have the pinned commit |
| `not-fetched` | The origin answered, and could not be cloned |
| `unreachable` | The origin did not answer |

To move the pin, run [`mise run yidam-vendor-update`](versioning.md#how-a-derived-repo-adopts-a-newer-one).
