# Upgrade notes

Run `yidam --version` to find your installed CLI version.
Read each release after that version through your target release. Check the changes that affect your commands, hooks and configuration.

For example, moving from 0.35.0 to 0.37.0 means reading the notes for 0.36.0 and 0.37.0.
Use [older releases](#older-releases) for earlier versions.

- [Update the installed CLI](installation.md#upgrade) using your original installation method.
- To update inherited files, [check the template revision](configuration.md#yidamtoml) first.
  Choose a `cli/v*` tag at least as recent as your pin.

**Check old commands before copying them.** An older `YIDAM_REF` moves the repository back.
Tasks from before `cli/v0.37.0` can do this without warning.
Before `cli/v0.19.0`, `mise run yidam-vendor-update` defaults to unreleased `main`.
For those tasks, set `YIDAM_REF` explicitly to your chosen tag.

## Older releases

<!-- trim-upgrade-notes: index -->

This page holds the newest 3 minor releases that have notes. Older ones are here:

| Page | Releases |
|---|---|
| [0.35 to 0.39](upgrading-0-35-to-0-39.md) | <a id="cliv0350"></a>[0.35.0](upgrading-0-35-to-0-39.md#cliv0350) |
| [0.30 to 0.34](upgrading-0-30-to-0-34.md) | <a id="cliv0340"></a>[0.34.0](upgrading-0-30-to-0-34.md#cliv0340), <a id="cliv0330"></a>[0.33.0](upgrading-0-30-to-0-34.md#cliv0330), <a id="cliv0320"></a>[0.32.0](upgrading-0-30-to-0-34.md#cliv0320), <a id="cliv0310"></a>[0.31.0](upgrading-0-30-to-0-34.md#cliv0310), <a id="cliv0300"></a>[0.30.0](upgrading-0-30-to-0-34.md#cliv0300) |
| [0.25 to 0.29](upgrading-0-25-to-0-29.md) | <a id="cliv0290"></a>[0.29.0](upgrading-0-25-to-0-29.md#cliv0290), <a id="cliv0280"></a>[0.28.0](upgrading-0-25-to-0-29.md#cliv0280), <a id="cliv0270"></a>[0.27.0](upgrading-0-25-to-0-29.md#cliv0270), <a id="cliv0260"></a>[0.26.0](upgrading-0-25-to-0-29.md#cliv0260), <a id="cliv0250"></a>[0.25.0](upgrading-0-25-to-0-29.md#cliv0250) |
| [0.20 to 0.24](upgrading-0-20-to-0-24.md) | <a id="cliv0240"></a>[0.24.0](upgrading-0-20-to-0-24.md#cliv0240), <a id="cliv0231"></a>[0.23.1](upgrading-0-20-to-0-24.md#cliv0231), <a id="cliv0230"></a>[0.23.0](upgrading-0-20-to-0-24.md#cliv0230), <a id="cliv0220"></a>[0.22.0](upgrading-0-20-to-0-24.md#cliv0220), <a id="cliv0210"></a>[0.21.0](upgrading-0-20-to-0-24.md#cliv0210), <a id="cliv0200"></a>[0.20.0](upgrading-0-20-to-0-24.md#cliv0200) |
| [0.15 to 0.19](upgrading-0-15-to-0-19.md) | <a id="cliv0190"></a>[0.19.0](upgrading-0-15-to-0-19.md#cliv0190), <a id="cliv0180"></a>[0.18.0](upgrading-0-15-to-0-19.md#cliv0180), <a id="cliv0170"></a>[0.17.0](upgrading-0-15-to-0-19.md#cliv0170), <a id="cliv0160"></a>[0.16.0](upgrading-0-15-to-0-19.md#cliv0160), <a id="cliv0150"></a>[0.15.0](upgrading-0-15-to-0-19.md#cliv0150) |
| [0.10 to 0.14](upgrading-0-10-to-0-14.md) | <a id="cliv0140"></a>[0.14.0](upgrading-0-10-to-0-14.md#cliv0140), <a id="cliv0130"></a>[0.13.0](upgrading-0-10-to-0-14.md#cliv0130), <a id="cliv0120"></a>[0.12.0](upgrading-0-10-to-0-14.md#cliv0120), <a id="cliv0110"></a>[0.11.0](upgrading-0-10-to-0-14.md#cliv0110), <a id="cliv0100"></a>[0.10.0](upgrading-0-10-to-0-14.md#cliv0100) |
| [0.5 to 0.9](upgrading-0-5-to-0-9.md) | <a id="cliv090"></a>[0.9.0](upgrading-0-5-to-0-9.md#cliv090) |

<!-- /trim-upgrade-notes: index -->

Search all releases with the site search. In a template checkout, use `grep -n 'search term' docs/upgrading*.md`.

<span id="how-this-reaches-a-release"></span>

Contributors can [prepare an upgrade note](contributing.md#prepare-an-upgrade-note) before the release tag is known.

<!-- file-upgrade-notes: new release sections go below this line -->

## cli/v0.38.0

**Read the notes named here if the line is about you.** The other notes ask nothing of most
repositories. Each one says what to do where it does.

- **Your repository holds `PRACTICE.md`.** Run `yidam regen practice` once and commit the result
  (#3111). Run `yidam regen status` too if the README counts expired sources (#3180).
- **Your `.github/workflows/ci.yml` came from the scaffold.** Add a top-level `permissions:` block by
  hand. Until then `yidam doctor` warns (#3115).
- **A script or a hook of yours reads yidam's exit code.** More commands exit 2 when git cannot
  answer (#3175, #3138). `yidam-vendor-status` can exit 2 where it exited 1 (#2711).
- **You wrote in `.yidam.toml` by hand.** Check its `features` list, and look for a table a re-vendor
  dropped (#3132, #3118). `yidam overlay` refuses an edited file (#3131). Two workflows read it by a
  line you change yourself (#3120).
- **A step of `yidam run` takes longer than ten minutes.** It is now killed. Declare
  `deadline_seconds` for it (#2698).
- **You run `yidam serve --http`.** Give it 150 seconds to stop (#2780). It answers calls beside each
  other, so wait for a `propose` before you read (#2715). On loopback it writes a file that
  announces it (RFC-0104).
- **You run `yidam serve --oauth`.** The server has to reach `jwks_uri` while it runs (#3016). A
  token with a `crit` header is refused (#3017).
- **A dependency is a pinned path, or is private.** The scaffolded CI now installs dependencies.
  Name a `remote` for a pinned path (#3088). Set a token for a private one (#3089).
- **You built `yidam` from source for transforms or typed calculators.** The released binary now
  has both. A CI that installs a release starts checking a pack's transforms (#2834).
- **You have not run every one-time `yidam migrate` lift.** Run each with `--dry-run` before you
  upgrade past the `0.38` series (#2702).
- **You keep goals in `.yidam/bench/goals.yml`.** `lint` warns on a goal whose node is gone. The
  warning is an error from 0.39 (#2902).
- **You ran `yidam migrate class`, `merge` or `edge` in an earlier release.** Four notes say what it
  may have left behind (#3046, #3050, #3051, #3024).
- **A code block of yours sits in a list item, or opens with four backticks.** A claim count can
  change (#3137, #3085).
- **Your session hooks are slow.** Each stops reading after 20 seconds and says what it left (#2724).
- **You make repositories with `yidam clone` or `yidam overlay`.** Both now copy the newest release.
  Pass `--ref HEAD` for the commit the checkout is on (#1323).
- **A Rust program of yours reads YAML through `yidam-core`.** Pin 0.27.0 exactly (#2706).
- **A client of yours reads the MCP contract version.** This release ships 0.71.0. `cli/v0.37.0`
  shipped 0.66.0.

### The README `status` block no longer counts expired sources

**Run `yidam regen status` once if your README holds `· N expired`, and commit the result
(#3180).** `yidam regen --check` reports that block stale until you do. A README without the cell
does not change.

**What was wrong.** The count depends on today's date, so a committed block could go stale on a later
day. A source with no `retrieved:` is dated by the last commit to touch its file. A squash merge
gives the same files a new date. So a pull request could pass, and `main` could then fail with
`README.md (status)`.

**Where the count is now.** `yidam status` still prints it. The report field
`status: catalog_expired` is unchanged. `yidam doctor`, `yidam due` and `lint`'s `catalog-expired`
still report expired sources.

### `yidam claims` lists a tagged sentence it left out near the node's own standing

**A node can show one more claim than before (#3177).** A property such as `claim_tag: open` was
placed at the first `open` in the file. The next `[open]` sentence after that word was then taken
for the property and left out. Now only the property's own tag is taken for it. The count from
`yidam claims` agrees with the one from `yidam status`, which did not change.

The MCP tool `claims`, `yidam diff` and the web export read the same list. Where a node holds
several claims, the property is now listed at its own place in the file.

### `score`, `kuten check` and `practice` stop when git cannot give them the history

**Check any script that reads these three commands (#3175).** Each took a `git log` that failed as
a history with no commits, and exited 0. Each now exits 2 with git's reason and prints no counts:

- `score` says that git could not be asked for the commits in the range.
- `kuten check` says so of the repository's commits, in both formats.
- `practice` and `regen practice` say so of the history `PRACTICE.md` reads. The file is not
  written.

**A checked-out branch whose ref file is broken now counts as a failure too.** That holds for every
command that says when git could not be asked. Before, the branch read as one with no commit yet,
and `replay` exited 0. The message names the ref file to delete and says how to put the branch back.

A directory that is no repository, a repository with no commit and a shallow clone read as before.

### `migrate class` onto an alias drops that alias, or is refused

**Nothing to change (#3166).** It matters only if your classes declare `aliases:`.

`yidam migrate class gage station` did not read `aliases:`. Where `gage` declared `station` as an
alias, the renamed class then listed its own name, and `alias-declaration-invalid` failed.

The rename now drops that alias. The plan and the report both say so, and the migration record
keeps the entry. The old name is not added as an alias, because every reference is rewritten.

Where another class declares the new name as an alias, the rename is now refused. The refusal names
that class. Remove the alias there first, or choose another name.

Names are compared as `yidam lint` compares them, so case and punctuation make no difference. An
`aliases:` list in brackets over several lines cannot be edited, and is also a refusal.

### More commands say when git could not be asked

**Check any script that reads `yidam phases`, `yidam replay` or `yidam lint --range` (#3138).**
More readers took a git call that failed as an empty answer. Each now says so, with git's
reason. These three now fail where they passed:

- `phases` and `replay` exit 2. Before, they printed that there was no branch or no history.
- `lint --commits --range X` exits 2 where `X` names no commit here. Before, the check passed.
  `yidam gates run --range X` still says that the range does not resolve and fails nothing.

These writes and refusals change only where a git call fails:

- `propose accept` refuses where git cannot count the commits a baseline's limit counts.
- `phase start --from`, `phase settle` and `check-diff` give git's reason and stop. Before,
  `phase settle` could choose `main` while a position could not be listed.
- `dispatch` refuses the seat with git's reason. Before, it said the seat had no branch.

In `lint`, a check that could not read reports it and the exit code does not change:

- `unrecognized-verb`, `catalog-expired`, `prose-commit-unpinned` and
  `table-declaration-invalid` report it at Warn. `decision-uncited` adds it to its finding.
- `domain-article-unverifiable` reports a genesis commit or an article git could not read.
  Before, a sealed article could read as added or deleted.
- `catalog-pin-unchecked` reports a file whose commit is here and whose content is lost.
  Before, `catalog-pin-unresolved` said the commit never held it, and failed the run.

The reports that hold more than git's answer still exit 0:

- `due` shows `?` for the `phases` and `ontology` clocks. `cycle` says `not read` under
  `in flight`, and a round keeps what the last one saw there.
- `doctor` warns on its `governance` row. `cohort` says why a repository has no series.
- `fit`, `graph`, `sangha`, `status` and `cycle --format json` print a warning on stderr.

A branch under `ma/`, `rigpa/` or `phase/` whose ref file is broken counts as a failure too.
Git leaves it out of the listing and exits 0. The message names the file to delete, and says to
look a local branch's commit up in the reflog first.

A directory that is no repository, a repository with no commit and a shallow clone read as before.

### A code fence may follow a list marker

**Nothing to do (#3137).** It matters only where a code block sits in a list item.

A fence can open on the line of the list marker, as in `- ` and then three backticks. That line was
not read as a fence. So the example was read as prose, and a marker in it was counted as a claim.
The closing line was then read as an opening one. Everything after it was hidden, to the next fence
or the end of the text.

`claims`, `status`, `regen`, the link checks, `rename` and the published page now read such a block
as Markdown does. The SDKs for Rust, Python and TypeScript do too.

A block in a list item also ends with the item when nothing closes it. It used to run on.

**What to look for.** A claim count can change in either direction. Claims after such an example
appear for the first time, so `lint` can report on them. A claim that was only shown goes away.
Check that a closing fence in a list item is indented as far as the item's text. One that is
indented less ends the item and opens a new block, on the page and here.

### The build tasks read every spelling of `[build] features`

**Check how `.yidam.toml` declares `features` (#3132).** `yidam-build`, `yidam-build-source` and
`worktree-setup` read `[build] features` one line at a time. They took these for no declaration:

- an array over several lines
- `build = { features = ["a"] }`
- `build.features = ["a"]`

`yidam-build` then downloaded a release without those features and said nothing. The tasks also
read `['a']` with its quotes, and read a `features` list in any other table as this one.

They now read the file as TOML. A task that cannot read the list stops and names the line. It
builds and downloads nothing.

**What to do.** After the re-vendor, run `mise run yidam-build`, then `yidam --version`. The
version line lists the features the binary has.

- If your list was one of the spellings above, `yidam-build` now compiles where the release lacks a
  feature. That takes longer than a download.
- If you relied on a `features` list in another table, move it to `[build]`. It is no longer read,
  so `yidam-build` would download a release without those features and say nothing.
- If a task stops on the list, write each feature as a plain string: `features = ["a", "b"]`.

### `yidam overlay` refuses a `.yidam.toml` you have edited

**Check a project you overlaid more than once before its bootstrap (#3131).** `yidam overlay`
wrote `.yidam.toml` over whatever the target had, and exited 0. A `[build]` table or a comment you
had added was lost.

The command now refuses such a target before it copies anything. It still replaces a
`.yidam.toml` that yidam wrote and nobody has edited, so an overlay can be run twice.

**What to do.**

- If you had committed the file, `git log -p -- .yidam.toml` shows a table an earlier overlay
  dropped. Put it back by hand.
- If the command refuses, move `.yidam.toml` aside and run it again. Then add your own tables to
  the new file.
- A pin written by another yidam release can differ in its comment, and is refused too. The same
  steps apply.

### The CI workflows read `.yidam.toml` with a comment or CRLF line endings

**Nothing to do, unless you edit `.yidam.toml` by hand or check it out with CRLF (#3120).**

`ci.yml`, `index.yml` and `release.yml` read `commit` and `origin` out of that file. They kept what
followed the closing quote. So `commit = "a1" # note` gave `a1 # note`, and a CRLF file gave a
carriage return at the end. No checkout finds either commit. The tasks in `mise.yidam.toml` already
read both forms, and the workflows now read them the same way.

**What to do.** `mise run yidam-vendor-update` rewrites the marked region of `ci.yml`. It does not
touch the other two files. In `index.yml` and `release.yml`, change each of these reads yourself:

```sh
commit=$(sed -n 's/^ *commit *= *"\([^"]*\)".*/\1/p' .yidam.toml)
origin=$(sed -n 's/^ *origin *= *"\([^"]*\)".*/\1/p' .yidam.toml)
```

### A re-vendor keeps what you wrote in `.yidam.toml`

**Check `.yidam.toml` if you ever wrote in it by hand (#3118).** `mise run yidam-vendor-update`
used to rewrite the whole file. It put back only a `[build] features` array written on one line. It
dropped an array over several lines, an inline `build = { … }`, and any other table or comment. It
exited 0 and said nothing. `yidam-build` could then download a release without those features.

The update now changes the pin's own five fields and keeps every other byte. If it cannot edit the
file, it stops before it changes anything and names the line.

**What to do.**

- Look for a table an earlier update dropped: `git log -p -- .yidam.toml`. Put it back by hand,
  then run `mise run yidam-build`.
- A re-vendor runs the task the repository already holds, so the next one can still drop a table.
  Before it, put `features` on one line. After it, run `git diff .yidam.toml` and restore what is
  missing. The re-vendor after that one keeps it.

The comment at the top of the file is no longer refreshed either. Edit it as you like.

### The scaffold's `ci.yml` declares a read-only token, and `doctor` names a workflow that declares none

**Add two lines to your `.github/workflows/ci.yml` by hand (#3115).** Put them above `jobs:`.

```yaml
permissions:
  contents: read
```

The scaffold's `ci.yml` declared no `permissions:`. Its jobs ran with the repository's default
token. Where that default is read and write, a pull request's code could push. Nothing in the
workflow writes.

**What a new repository gets.** A repository made by `yidam clone` or `yidam overlay` from this
release has the block at the top of `ci.yml`.

**What an existing repository gets, and when.** A re-vendor rewrites only the `YIDAM:CI` region
of `ci.yml`. The top of the file is yours, so the block does not arrive there on its own.

- After the next `mise run yidam-vendor-update`, the `privacy` and `corpus` jobs each carry
  `permissions: contents: read`.
- The jobs outside the region are unchanged: `detect`, `watch`, `crates`, `packages` and `web`.
  They keep the default token until you add the top-level block.

**What `yidam doctor` says.** The `workflows` row now warns on any file in `.github/workflows/`
with no `permissions:`. It names the file. A workflow passes with the block at the top or on
every job. So an existing repository sees a `warn` after the upgrade, until the two lines are in.
A warning fails only `yidam doctor --strict`. The row reads your own workflows too.

**If a job of yours needs to write.** Declaring one permission sets every other to none. Give
that job its own `permissions:` block. The scaffold's other three workflows already declare theirs.

### `backfill` skips merges git named, bot bumps and the commit that began the corpus

**Nothing to do (#3113).** `yidam backfill` and `overlay --backfill` wrote a record for every
commit whose verb was not operational. On a history with no vocabulary that was nearly every
commit. Four kinds now get none:

- An operational verb wearing a scope. `fix(cli):` was recorded while `fix:` was skipped.
- A merge whose subject git wrote. A merge a person named is still read.
- A commit by an author whose name ends in `[bot]`, under a verb outside the vocabulary.
- The `genesis:` or `overlay:` commit, which bootstrap already records.

Each skipped commit is printed with its reason, and the closing line counts them. Records
already written stay. Delete by hand any you do not want.

### Bootstrap after `yidam overlay` keeps the repository's own files

**Nothing to do (#3112).** Step 3 of the bootstrap skill gave an overlaid repository the
instructions written for a fresh clone. It said to overwrite `README.md` and `.gitignore`, and
to delete `.github/workflows/`. What changes:

- A path `git ls-files` names is kept. The step appends the scaffold's blocks and lines to it.
- The scaffold's workflows are added beside the repository's own. A name already taken is left.
- The overwrite and the directory replacement now say they are for empty-repo mode.

A repository already bootstrapped is not touched. The change reaches the next `yidam overlay`.

### `PRACTICE.md` names the commit it reads through, and no merge button makes it stale

**Run `yidam regen practice` once and commit the result (#3111).** A `PRACTICE.md` written by an
older yidam names no commit, so `yidam regen --check` reports it stale until you do. Nothing else
in the repository changes, and no migration is needed.

**What was wrong.** The table samples commits and names each by id. GitHub's *Rebase and merge*
and *Squash and merge* give a pull request's commits new ids. A rebase also drops an empty commit.
So a table that sampled a pull request's own commit was stale the moment it landed. The pull
request was green, and the push to `main` failed with `PRACTICE.md (practice)`.

**What the table reads now.** The block gains one line, `Read through commit …`, under the table.

- On the base branch the table reads through the parents of the commit that carries it, as before.
- On any other branch it reads through the commit where the branch left the base branch. A pull
  request's commits become points after they land, when the next `yidam regen` runs.
- The base branch is `origin/HEAD`. Without one it is the first of `origin/main`, `origin/master`,
  `main` and `master`. A clone with none of them writes the table as on the base branch.

**What the gate checks now.** Both `yidam regen --check` and `yidam doctor` regenerate the table
through the commit the block names, and compare. A table that is behind is no longer stale. A table edited
by hand still is. So is one that names a commit the history no longer holds. The gate then prints
the cause: a rebase merge, a squash merge or a force-push.

**The table is no longer forced forward.** Nothing fails while `PRACTICE.md` lags the history.
Every writer still refreshes it with the other blocks: `yidam regen`, with `--commit` or `--fold`,
and `yidam run`. On the base branch they write the table they always wrote.

**Your merge button.** A pull request whose block was written with the base branch fetched is safe
under all three buttons. [`PHASES.md`](../yidam/prelude/PHASES.md) still asks for *Create a merge
commit*, for the reasons it gives about phases.

### `cohort` says when git could not be asked about a repository

**Nothing to do (#3107).** `yidam cohort` read a git call that failed as an empty answer.
Nothing changes for a repository git reads. What changes where a git call fails:

- A repository whose history git cannot read is listed as skipped, with git's reason. Before,
  the reason said it had no commits. Or it was surveyed, with an authored count of 0.
- `phase-branch-deleted` and `vendored-prelude-unedited` report such a member as not read. Before,
  the rule was held, or never had an occasion.
- A member that was not read is in no other count of the norm.

The JSON report gains two fields. Each of `norms` has `unread`, a count of the members git could
not be asked about. A reading has `unread`, git's reason, only where git failed. Its verdict is
then `unmeasurable`. The report names no path in a reason unless `--paths` is given.

### `lint` says when git could not be asked for the rest of what it reads

**Nothing to do (#3106).** More checks read a git call that failed as an empty answer. An
empty answer is what a clean corpus gives. A blob that a partial clone cannot fetch is one
such call. So is a repository git refuses to open. Each check now names what was not read,
with git's reason. What changes, only where a git call fails:

- `resolution-scope-unverifiable` names a record whose nodes git could not read. Before, both
  scope checks passed.
- `resolution-deliberation-unrecorded` says it could not tell whether the protocol had asked
  for the rounds. Before, it said that nothing had asked. It stays at Warn.
- `resolution-independence-mismatch` says the registry was not read at a record's tips. Before,
  it said a tip named no commit in this clone, or said nothing.
- `elector-receipt-disagrees` names a seat whose receipts were not read. Before, it passed.
- `elector-commitments-absent` names a seat whose commitments were not read. Before, the
  commitments checks passed, or said the file was absent.
- `elector-signature-unverified` says at Warn that branches could not be listed. Before, it
  passed.
- `elector-baseline-undeclared` names each seat where branches, the base branch or a
  settlement could not be read. Before, it passed, or compared with a partial record.
- `orphan-in` says it could not date an orphan. Before, it gave a wrong date or none.
- `lint` prints a warning when it could not hold the baseline to `expire_after`. The exit code
  is as before.
- `lint --bless` and `lint --init-baseline` write no baseline when git could not date its entries.

A directory that is no repository, or has no commit, is still reported as nothing. A
repository git reads without error gets the findings it got before.

### `covers` knows a class by the other names it declares

**Nothing to change (#3098).** It matters only if a class in your corpus has `aliases:`.

A class `organization` can declare `company` as another name. For that word, `yidam covers` said
`unmatched` and `yidam covers --across` said `matched`. Both now say `matched`, with the kind
`class`. The MCP `covers` tool gives the same answer, from contract 0.70.0.

`yidam fit` lists the words that `covers` could not place. A word that a class declares with
`aliases:` leaves that list. A recorded call keeps the `unmatched` count it was written with.

The `aliases:` of a node are not read, as before.

**What to look for.** A question can now be covered where it was not.

### `query --across` finds a class a dependency files under another name

**Nothing to change (#3097).** An answer can hold rows it did not hold before.

`yidam query --across` asked each dependency for a class by the slug you wrote. A dependency that
files the class under another slug was left out, even where it declares your word. It is now asked
by its own slug, then its label, then the names it declares with `aliases:`.

- The row shows the class its own corpus files it under, such as `company` for your `organization`.
- A `class-resolved` line says which word matched, and whether it was a label or another name.
- A word that names two of a dependency's classes chooses neither. That dependency is left out, and
  the `corpus-excluded` line names both classes.

The hint on an empty answer offers `--across` for such a dependency. It offers a run only where the
run will ask that dependency.

`class-resolved` is a new diagnostic code, added in MCP contract 0.69.0.

**What to look for.** A script that counts the rows of a `--across` query may count more of them.
A shared name is not proof that two corpora mean one thing.

### `migrate` and `rename` read a quoted value and a comment as YAML does

**Nothing to change (#3094).** It matters only where a file has one of the three lines below.

`yidam migrate` and `yidam rename` edit a file one line at a time. They read three kinds of line
differently from the YAML parser. They now read each as the parser does.

- **`class:gage`, with no blank after the colon.** YAML reads one string, as it reads
  `https://example.test`. The commands read a key and its value. `yidam migrate class gage station`
  rewrote that string where it stood in a list of declared values. It is now left alone.
- **`units: "ft #3"`.** The value ends at its closing quote. The commands cut it at the `#`.
  `yidam migrate value` refused such a value, and now renames it.
- **`moved-from: # never moved`.** YAML reads no value and a comment. The commands read the comment
  as the value. `yidam rename --format json` reported it in `moved_from.from`, which is now empty.

A comment may follow a tab as well as a space. `yidam migrate value` refused a value with such a
comment beside it. It now renames the value and keeps the comment.

A quoted value that does not close on its own line is not read at all. Neither is one with more
than a comment after it. A command that finds one refuses, as it does for any line it cannot place.

**What to look for.** A `yidam migrate value` or `yidam rename` that was refused may now go through.

### A private dependency is installed with a token

`yidam tonpa add`, `install` and `update` had no way to authenticate. A private dependency could
not be installed in CI.

Set `YIDAM_TONPA_TOKEN` to a token that can read the dependency. Nothing is written to a file.

- A `url` dependency is asked with the token as a bearer.
- An `org/repo` dependency is read through the GitHub API when a token is set.
- A pinned path with an `https://` remote hands the token to git for that host.

The token is never sent to a host a request redirects to. `YIDAM_TONPA_TOKEN_<NAME>` gives one
dependency its own token. See [private dependencies](sharing-derivations.md#private-dependencies).

In CI, add a repository secret named `YIDAM_TONPA_TOKEN`. The scaffolded `ci.yml` passes it to
the install step. Take the new workflow with `mise run yidam-vendor-update`.

A failed fetch that answers 401, 403 or 404 now names the variable on a second line.

### A pinned path dependency is installed in CI from a remote

A dependency's copy under `.yidam/tonpa/` is ignored by git. A CI runner therefore had the lock
and no corpus to read. Every `cites:` into a dependency failed `lint` there, and passed locally.

The scaffolded `ci.yml` now runs `yidam tonpa install` before its gates. Take the new workflow
with `mise run yidam-vendor-update`. A fetched bundle needs nothing more.

A pinned path has no sibling on a runner. Name a git remote that holds the pinned commit:

```toml
[dependencies.sibling]
path = "../sibling"
rev = "<full sha>"
remote = "https://github.com/someone/sibling"
```

`yidam tonpa add <path>@<rev> --remote <git url>` writes the same. `install` reads the sibling
when it is there. Otherwise it fetches the commit from the remote and checks it against the lock.

A pinned path with no `remote` fails the new step on a runner, and the message names the key.
A CLI before this release refuses a `tonpa.toml` that holds `remote`, as it does any unknown key.

### A longer code fence shows a shorter one

**Nothing to do (#3085).** It matters only where a code block opens with more than three
backticks or tildes.

A block of four backticks can show a block of three. The outer block ended at the inner fence, and
the rest of the example was read as prose. So `claims` and `status` counted a marker that was
only shown. `regen` could write into a block in the example. The link checks, `rename` and the
published page read the same text the same way.

A block now closes as it does in Markdown. The closing fence uses the character of the opening one.
It is at least as long, and has nothing after it. A backtick fence with another backtick later on
its line is a code span, and opens no block.

**What to look for.** A count can fall where an example was counted. A block no longer closes at a
fence with a language name after it. Outside a list, a block that nothing closes still runs to the
end of the text.

### A scratch directory that could not be removed is named on stderr

**Nothing to do (#3068).** `yidam run`, `yidam serve --bundle` and the `yidam cluster` commands
work in a scratch directory and remove it. When the removal failed, nothing said so.

A warning now names the directory and the reason. The command's answer and exit code are the same.
Delete the directory by hand.

`cluster land` and `cluster admit` no longer start `git maintenance` in the background. It could
write into the scratch clone while the clone was being removed.

### `migrate edge` removes the mirror at the old target

**Nothing to change (#3051).** It matters only if a class declares an edge `direction: in`.

A class may say from its own end that another class authors an edge to it. That is a mirror.
`yidam migrate edge` rewrote the mirror at the old target to name the new target as the author.
No class declared that, so the mirror was false.

The mirror is now removed, and its text is kept in the migration record. The dry run says so in a
sentence. It also says where the new target declares no mirror. A mirror is optional, and the
command writes none.

The instances are treated as before. Each link that still lands on the old target is listed.
`yidam lint` reports the same links until you re-point or drop them.

A class file whose `edges:` is not in block style is now refused, with nothing written.

**What to look for.** An earlier `yidam migrate edge` may have left a false mirror in a class
file. It names a class that does not author the edge. Remove it by hand.

### `migrate class` renames an edge that the class declares at itself

**Nothing to change (#3050).** It matters only if a class declares an edge whose `target:` is itself.

`yidam migrate class` left that edge naming the old class. Every instance linked by it then
failed `edge-target-class`. The `reach` and `concept` classes of the `streamflow` example each
declare one.

The edge is now renamed with its class, and so is its mirror.

An edge written as a flow mapping on one line is renamed too. One that is on no line the command
can rewrite is now a refusal, with nothing written. Write its `target:` on a line of its own.

**What to look for.** A class renamed by an earlier release may still declare an edge at its old
name. Search each class file for `target:` followed by that name, and write the new one.

### `yidam migrate class` and `merge` keep a nested node's path

**A node in a directory below its class keeps that directory (#3046).** Before, `migrate class a e`
moved `a/b/x.yml` to `e/x.yml`. It now moves it to `e/b/x.yml`. `migrate merge` had the same fault.

- **Two nodes of one file name went to one path.** `class` exited 0 and only the last was left. `merge`
  stopped partway, with each file kept in its record.
- **Links to a nested node broke.** `class` rewrote them to the path the node should have had.
- `split` already kept the path. It no longer leaves an empty directory behind.
- `merge` now names both files where the two classes have an instance at one path.

**What to do.** Nothing, unless a class you renamed or merged had nodes in directories below it. If one
did, run `yidam lint`, which reports each broken link. To find a lost node, look in the migration's
commit for a deleted file that no `moved-from:` line names. Then restore it with `git`.

### `yidam init` refuses where git ignores a file it would write

An exclude rule could cover some of what `init` writes, from `core.excludesFile` or a `.gitignore`.
`init` wrote the files, and the `git add -A && git commit` it printed left the covered ones out. The
gates still passed there, and a clone of the commit held no corpus.

It now refuses before writing anything, and names each ignored file and the rule. Take the rule out
or narrow it, and run the command again. Outside a git repository `init` refuses as it did before.

### `yidam migrate edge` refuses an edge another class authors

**A relationship the class declares `direction: in` is now refused (#3024).** The report names the class
that authors it. Before, the command changed both class files and left them contradicting each other.

- A class can declare one relationship both ways. Then only the edge it authors moves.
- The command is also refused where the class file at the old target does not parse.

**What to do.** Name the class that authors the edge. If you ran this before, read both class files the
migration record names, and correct each `target:`.

### `yidam migrate retire` names the goals it strands

**`retire` now names each goal with a step at a class it deletes (#3023).** The goal is in
`.yidam/bench/goals.yml`, and its `anchored` query cannot run once the class is gone. A query whose hop
ends at the class is one of these. Before, the report did not say so.

- **No query is rewritten.** The report names each goal and gives the reason.
- In `--format json` a named goal is a row of `unhandled`. There is no new field.

**What to do.** Run `yidam bench` once if you retired a class before. It names each query the ontology
rejects.

### `intersect diff` withholds a missing property that a failed norm found

**A `missing-property` gap is no longer listed as opened or closed because a norm failed (#3022).** A
norm that found the gap at one commit and failed at the other asked after no node there. The gap was
listed as closed, or as opened, with nothing in the subject changed.

- That gap is now in neither `gaps.opened` nor `gaps.closed`. The norm's row under `failures` lists it,
  in a new field `withheld`. The text report prints a `withheld` line under the failure.
- Where a norm that did not fail selects the node at the other commit, the gap is listed as before.
- A gap found at both commits is still counted in `gaps.carried`. The exit status does not change.

### `serve --oauth` refuses a token with a `crit` header

**A token whose header has `crit` is now answered `401` (#3017).** `crit` lists extensions a
recipient has to understand before it accepts the token. This server understands none. It used to
ignore the header, which RFC 7515 forbids.

The reason goes to stderr, as for any other refused token. It names the first extension listed.

**What to do.** Nothing, unless stderr now shows this refusal. Then have the provider issue access
tokens without `crit`.

### `serve --oauth` fetches the key set again once it is an hour old

**A key your provider withdraws now stops working on a running server (#3016).** The server fetched
the key set again only when a token named a key it did not hold. A withdrawn key could stay accepted
until a restart.

A key set now has a maximum age: the `max-age` in its `Cache-Control`, between a minute and an hour.
It is an hour where none is stated. The first request with a token after that fetches the set again.

If the fetch fails, the server keeps the keys it holds. It says on stderr that it is `serving on a
stale key set`, at most once a minute.

**What to do.** Nothing, if the server can reach `jwks_uri` while it runs. If it could reach it only
at startup, allow that now, or expect the line above.

### `serve --oauth` keeps its keys when a new key set has none it can use

**Nothing to do (#3015).** The server fetches the key set again when a token names a key it does not
hold. A new set with no signing key for the configured `algorithms` used to replace the keys held.
Every token was then answered `401` until a later fetch succeeded or the server restarted.

The server now keeps the keys it holds and says why on stderr. An empty set is kept out as before,
and stderr now gives the same reason for both.

### `cluster land --drafts` goes on when a scratch clone cannot be removed

**Nothing to do (#3010).** The sweep makes a scratch clone for each draft and removes it. When one
removal failed, that draft and every draft after it were left for the next sweep. The command then
exited with an error.

Each draft now has a clone at a path of its own. A failed removal prints a warning on stderr and
changes no outcome. The draft lands or is refused as it would have been, and so do the rest.

The failure seen came from git itself. `git fetch` starts `git maintenance` in the background,
which could write into the clone during the removal. The sweep now turns that off for its clones.

### `propose` asks about a decision record again, and closes the question

**A finding on a decision record gets a question, and the question is closed (#2963).** The file is a
`.yml` in `.yidam/decisions/`. In `cli/v0.37.0` the finding was listed as skipped. Before that a
question was written there, and nothing removed it.

- **An open question from an earlier release is closed.** `propose` drafts a `close:` once its finding
  no longer fails the gate. Expect one on the first run if a record still holds such a question.
- **Another finding of that check in the file is asked about** once the first is fixed.
- **Only the question changes.** A record you edited stays, and so does a `yidam:` block you wrote in.
  The run lists each with the reason.
- **`yidam cluster land --drafts` lands such a draft.** It refuses one that changes anything else in the
  file. Upgrade the lander with the server, since an older one refuses every draft on a decision record.

**What to do.** Nothing. To keep a question out of a record, name the record and the finding under
`declines:`, as for a node.

### A file name is not read as a pattern, and keeps its backslash

**Nothing to do (#2952).** It matters only if a file name holds `*`, `?`, `[` or `\`. Those are
a pattern to git, and yidam passed names that way.

- `catalog fetch`, `source add` and `regen --commit` could refuse over an edit to another file. That
  was a file the name matches as a pattern. They now check and commit the named file alone.
- `due` counted the commits of every file that a pinned name matches. It counts those of the pinned file.

`GIT_LITERAL_PATHSPECS`, `GIT_GLOB_PATHSPECS`, `GIT_NOGLOB_PATHSPECS` and `GIT_ICASE_PATHSPECS` no
longer change what a command reads or stages. With one set, `init --example` failed.

On macOS and Linux, a `\` in a file name was read as a `/`. A node at `a/b\x.yml` had the id `a/b/x`,
which is another node's. Its id is now `a/b\x` in `graph`, `pack` and the exports. `rename` and
`migrate` now edit such a file. They left its links as they were. A link still cannot reach one,
because a `\` in a link is a separator.

A repository in a directory whose name ends in a space is now found.

### `yidam catalog` escapes a value it writes, and one goal no longer stops the others

**A catalog value that YAML would misread is now quoted and escaped (#2936).** This is a value in
`artifacts:` or `location:`, or in a drafted table declaration. Before, a control character was written as
it was. So was a value such as `~`, `True` or `- a`. The entry could then fail to parse, or read back as
something else. Values with neither keep their bytes.

- **`migrate property` and `migrate value` rewrite more goals.** A query in `goals.yml` over two lines could
  stop the rewrite of every other goal. Now only that goal is named and left.
- **`migrate value` prints a line break in a value as `\n`.** Its `Migrated` line stays on one line.

**What to do.** Nothing, unless a catalog entry has such a value. `yidam lint` names an entry that does
not parse. For the rest, correct the value by hand.

### More migrations name the goals they strand

**Five more `yidam migrate` steps name goals (#2931).** They are `remove-edge`, `edge`, `promote`, `split`
and `merge`. Each can leave the `anchored` query of a goal in `.yidam/bench/goals.yml` wrong. Before,
their reports did not say so.

- **No query is rewritten.** The report names each goal and gives the reason.
- **`split` and `merge` name each goal with a step at a class whose instances changed.** Such a query can
  still be right. Read it and decide.
- In `--format json` a named goal is a row of `unhandled`. There is no new field.

**What to do.** Run `yidam bench` once if you ran one of these steps before. It reports a query the
ontology now rejects. After a `split`, read the goals that name the class, because `bench` can still run
them.

### An agent's commit names the model that wrote it

**Nothing to run (#2924).** The vendored conduct guideline has one new rule. A commit an agent
writes names its model in a `Co-Authored-By:` trailer. An amend or a squash keeps the line.

**What the line is worth.** It records and grants nothing. A missing line means unknown, so your
older commits need no change. No check reads it.

**What your harness does.** Claude Code adds the line by default, and its `attribution` setting can
turn it off. Codex does not name the model by default. What Antigravity writes has not been
checked. [The plugin's README](../yidam/plugin/README.md) says more about both. The scaffold sets nothing.

### A declaration's review names the agents its commit credits

**Nothing to change (#2923).** A `review` has a new optional key, `agents`.

It is a list of the `Co-Authored-By:` values that name an agent, on the commit that wrote the
declaration. `yidam graph --format json` and `yidam fit --format json` carry it. The text of
`yidam fit` prints it too. So do the edges of the MCP tool `licensed_edges`, from contract 0.71.0.
That is the contract this release ships.

**`state` keeps its three words and their meaning.** `attested` beside `agents` is a signed commit
that an agent took part in. It is not a review.

**An agent is matched by its address.** Two addresses are built in, for Claude Code and Codex.
[The configuration page](configuration.md#which-co-authors-are-agents) lists them. A person's address
is not on the list. A missing `agents` means unknown.

**What to look for.** A consumer that validates with `additionalProperties: false` against an old
copy of the schema must take the new one.

### `lint` warns on a goal whose node is gone, and a later release makes it an error

**A new check, `goal-node-missing`, reads `.yidam/bench/goals.yml` (#2902).** It is a warning in
0.38 and an error from 0.39. A repository without that file gets no new finding.

**What it reports.** A goal's `expect` can name a node that was deleted, or renamed by hand. No arm of
`yidam bench` can return that node. The finding gives the goal, the node and the line.

**What to do before 0.39.** Run `yidam lint`. For each finding, correct the id or remove the goal.
In 0.39 an uncorrected one fails the gate. `yidam lint --bless` in 0.39 records those you mean to keep.

- `yidam rename` and `yidam migrate` already edit the goals they affect, so neither causes a finding.
- A goal may name a node of a dependency. It is reported only where the installed copy has no such node.
- A `goals.yml` that `yidam bench` refuses to read is reported by the same check.

### The `stage:` line of `rename` and `migrate` works in every Windows shell

**This affects anyone who runs `yidam rename` or `yidam migrate` on Windows (#2888).** Both print a
`stage: git add -A …` line to run before the commit. It put single quotes around a path that
holds a space. `cmd` does not read those as quotes.

On Windows the line now uses double quotes. `cmd`, PowerShell and Git Bash all read those.

No single quoting of some characters works in all three. They are `%`, `$`, `!`, a backtick and a
curly double quote. A path that holds one is left out of the command. It is printed on a line of its
own, below a note. Quote it for your own shell and stage it with `git add -A`.

**What to do.** Nothing on macOS or Linux, where the line is unchanged. `--format json` is unchanged
on every platform.

### `yidam due` can follow a corrected source past the nodes that cite it

**Nothing to do (#2874).** The `superseded` clock lists the nodes citing a source that changed.
Once each was committed to, it read `ok`. A conclusion resting on one of those nodes was never
named.

Name the relationships that carry support, and the clock lists those conclusions too:

```toml
[due]
superseded_after = 14
rests_on = ["depends-on"]
```

Each line gives the path back to the source. A node stays listed until a commit touches it with or
after the node it rests on. `--strict` fails while one is listed. JSON carries the rows under
`dependents`, in `yidam due` and `yidam cycle`.

**Setting it can list old work.** A conclusion left alone since an earlier correction is owed at
once. Name one relationship first and read the count.

**Set it once every reader has this release.** An older binary refuses a config holding the key.
Without the key, the report is unchanged. See
[`[due] rests_on`](configuration.md#due-rests_on).

### `yidam init --example` refuses where git ignores one of its files

An exclude rule could cover a file of the example, from `core.excludesFile` or a `.gitignore`.
`init --example` then wrote every file and failed at `git add`. A second run was refused.

It now refuses before writing anything, and names each ignored file and the rule. Take the rule out
or narrow it, and run the command again.

### `yidam-vendor-status` no longer calls a diverged ref newer

**Nothing to do (#2857).** The task said a ref was `newer than the pin` whenever your pin did not
contain it. It now says so only when the ref contains your pin.

A ref on another line of history reads `has diverged from the pin`. An origin that does not hold your
pin reads `cannot compare`. That run no longer prints a count of changed prelude files, which was
always 0.

The command it suggests now carries `YIDAM_REF` when you set it. Without it, the update takes the
newest release instead. The exit code stays 0.

Re-vendor to take the new task.

### `yidam init` quotes a class name that YAML would not read as text

`yidam init --class null` wrote a corpus that failed its own gate. So did `true`, `123` and `1e3`.
`init` now quotes such a name where it writes it. Ordinary names are written as before.

A corpus already written this way is not changed. Quote the name after each `class:`, `target:` and
`label:` key by hand, as in `class: "123"`.

### The released binary runs source-pack transforms and typed calculators

**Nothing to do, unless you built from source to get them (#2834).** The default build now
includes `source-transforms` and `calculators-gluon`. Every released binary carries both.
Each grows by 6.5 to 8.0 MB, by target.

What the released binary now does that it did not:

- `yidam source add` runs a pack's `describe`. A DOI's draft gets its name, date and description.
- A `describe` that names a further location is followed, so a DOI reaches its full text.
- `yidam source search` reads a search endpoint that answers XML or RSS.
- `yidam source check` admits each transform and runs it over its fixtures.
- `yidam catalog extract` takes the readings a pack's `extract` declares.
- `yidam run` invokes a calculator declared as `run = { gluon = "…" }`.
- `yidam intersect` evaluates a typed measure, where it reported `declined` before.

**What to do.** If you installed with `--features source-transforms` or
`--features calculators-gluon`, a released binary now serves. A corpus whose CI installs a
release starts checking its packs' transforms. A transform that was never checked can fail there.
A typed step that a released binary declined now runs under a bare `yidam run`.

To build without either, pass `--no-default-features` and name the features you want.
[Installation](installation.md#build-from-source-without-vector-read) shows the form.
[RFC-0048](rfcs/0048-source-packs.md#6-pure-gluon-transforms) has the measurement for each release target.

### `yidam-vendor-update` takes a branch given in full

**Nothing to do (#2832).** `YIDAM_REF=refs/heads/<name>` failed unless `<name>` was the origin's
default branch. The update now takes it, and takes `heads/<name>` too. `yidam-vendor-status` reads
both the same way.

A re-vendor runs the task the repository already holds. Until the next one, give the bare name.

### `intersect diff` leaves out the gap of a norm that failed

**A norm that failed at either commit no longer has its gap listed as opened or closed (#2830).** Its
`empty-norm` or `unaligned-norm` gap was read as if the norm had been evaluated at both commits. An
empty norm refused at `head` was listed as a gap that closed.

- That gap is now in none of `gaps.opened`, `gaps.closed` and `gaps.carried`. `gaps.carried` can be a
  smaller number.
- The norm is listed under `failures`, as before, with the commit it failed at.
- No field of the JSON report was added, removed or renamed. The exit status does not change.

### `covers --across` says which corpus names each word, and the `elsewhere` hint reads names

**Nothing to change (#2800).** `yidam covers` and the MCP `covers` tool take a new argument, and a
call without it is answered exactly as before.

`covers --across` looks each word up in this corpus and in each installed dependency. Every
matched line names the corpora that matched it, with this corpus as `.`. A `spans` line lists the
fewest corpora that name every matched word. A live path dependency is read and marked
`(unpinned)`. With no dependency installed it answers for this corpus and says so.

The MCP tool takes `across: true` for the same answer. A row gains `corpora`, and the answer gains
`across.corpora` and `across.spans`. All of these are new in MCP contract 0.68.0.

An empty `query` already listed the dependencies holding the class, as `absence.elsewhere`. It
looked for a directory of the class's name. It now asks each dependency whether it names the
class. A dependency may do so by slug, by label, or by a name declared with `aliases:`. So a dependency that files the
class under another name is listed, and the message gives that name.

**What to do.** Nothing. A client that read `absence.elsewhere` may now see a dependency it did
not see before. [Asking whether the corpus has words for a
question](cli-reference.md#asking-whether-the-corpus-has-words-for-a-question) has the rest.

### `yidam tonpa split --dry-run` reports what a cut would cross

**Nothing to do (#2799).** This is a new subcommand, and it writes nothing.

```sh
yidam tonpa split --dry-run parameter --as dependent
```

It names the classes a split would move to a new corpus. It reports the nodes that move, and the
edges that cross by relationship and by direction. It reports the catalog entries cited from both
sides. It lists the class edge declarations, decision records, skills, bench sets and bindings
that name the other side. Last, it says which corpus would hold the seams, and how many edges
that corpus would rewrite.

`--as dependent` or `--as dependency` is required. `--format json` puts the report under `cut`.

The command is experimental, so a minor release may change it. Without `--dry-run` it is refused:
nothing here moves a file yet. [`tonpa split`](cli-reference.md#tonpa-split) has the rest.

### `yidam serve --http` finishes its calls before it stops

**This affects what runs the server (#2780).** `SIGTERM` and `SIGINT` ended it at once, and cut off
any call in progress. As process 1 in a container it ignored `SIGTERM`, and was killed 30 seconds
later.

It now takes no new call, answers the calls in progress, and exits 0. It gives them 130 seconds,
and 2 more for the answers to be written. A server with nothing in progress exits at once. A
second signal ends the wait.

While it stops, `/readyz` and a new request to `/mcp` answer `503 stopping`. `/healthz` still
answers `200`. `stopping` is new in the `transport` section of the MCP contract, from 0.67.0.

**What to do.** Give the server more than 132 seconds before you kill it. The cluster component
now sets `terminationGracePeriodSeconds: 150`, so re-apply it. A manifest of your own needs the
same line, since the default is 30. Under `docker stop`, pass `--time 150`.

A client that reads `503` from `/mcp` as "still loading" should read the code. `loading` is worth
a retry against this server, and `stopping` is not. [Stopping](mcp-server.md#stopping) has the
rest.

### More files say when a corpus is too new for the binary

**An unknown key now names its cause in every strict file, where the pin explains it (#2749).** An
older binary already said so for the config, the dependency manifest, roles and bindings. It now
does for these too:

- `.yidam/capabilities.toml`, a gather, and a seat's dispatch declaration.
- `.yidam/authorship.yml`, a warehouse feed, and `.yidam/corpus/corpus.toml`.
- `interval:` in a class file, and `refusals:` in `universal.yml`.
- A source pack, `routes.yml`, and the `policy:` of a kuten profile.
- The file `yidam serve --oauth` names.

The line names the release to install, and the key follows it. Nothing that was accepted is now
refused, and no exit code moves. In `yidam lint`, `yidam graph-check` and `yidam source check` the
line is part of the finding.

**A role refused in an installed dependency opens with a new line.** The installed copy does not
record its release, so the line says that this binary cannot tell. Update the dependency or the
binary. A script that matched the first line of that error needs the new one.

A pin that is absent, `unreleased`, or no newer than the binary changes nothing else. See
[Versioning](versioning.md#how-a-derived-repo-adopts-a-newer-one).

### A session hook stops reading after 20 seconds, and says what it did not read

**This affects a corpus whose `yidam hook stop` or `session-start` is slow (#2724).** The scaffold
gives each hook 30 seconds. A hook that ran past it was killed. The turn waited all that time, and
its round was lost.

Both hooks now stop reading after 20 seconds. They record the round with what they have, and name
each part they did not read:

```text
yidam: not read: the due clocks (still being read after 20 s); the manifest's steps (not started after 20 s) — `yidam cycle --record` reads every part, with no limit
```

Such a part is not a clean one. The round record lists it under `unread`, beside what the last round
to read it saw. The next full round is compared with that. `yidam doctor` warns while the last
round is partial.

**What to do.** Nothing, or run `yidam cycle --record` when you see the message. The 20 seconds do
not follow the `timeout` in your own settings. If you raised that for a slow hook, it
still stops at 20.

### An S3 vault reuses its connections, and the root store is read once

**Nothing to do for a command (#2716).** `vault push`, `vault pull` and the rest opened a new
connection for each request. Each one also read the operating system's root certificates again.

A command now reads the certificates once and reuses its connections. A push of 100 small
artifacts to a local listener on macOS went from 21 seconds to 0.3. A retry still opens a new
connection.

Restart a running `yidam serve` after you add a certificate to the operating system's store. A
draft left in an S3 vault used to pick up the new certificate without a restart.

### `yidam serve --http` answers calls at once

**Nothing to do (#2715).** The server answered one tool call at a time. A call that waited on a
remote service held every other call, for up to 122 seconds.

It now answers each connection's call beside the others. A `get_node` is answered while a
`propose` or a `retrieve` waits on a remote that never answers.

`propose` and `doubt` still run one at a time. A read sent while one of them runs does not wait.
It answers from the corpus as it was before the write. A read sent after the write was answered
reads what it wrote, as before.

A client that sent a read beside its own `propose` used to get the corpus after the write. It may
now get the one before. Wait for the `propose` to answer first.

`[serve] record` lines are appended as calls finish, which is no longer the order they arrived in.
[Calls at once](mcp-server.md#calls-at-once) has the rest. The stdio server is unchanged.

### `yidam vendor status` reports the pin, and the mise task runs it

**This affects anyone who runs `mise run yidam-vendor-status`.** The report is now a command,
`yidam vendor status`. It takes `--ref`, `--root` and `--format json`. The task runs it when the
binary you pinned has it. With an older binary, or none, the task runs the shell it always had.

The words of the report have not changed. Four things around it have:

- `.yidam.toml` is read as TOML. A single-quoted string, a tab, or an inline table is now read.
  The shell read each of those as empty.
- A file that is not TOML is refused, and the message names the line.
- A missing `.yidam.toml`, or a ref the origin does not have, exits 2. The shell exits 1.
- The report is printed at the end. The shell prints its first lines before it asks the origin.

The shell is fixed too. A comment after a value in `.yidam.toml` became part of the value. So did
the carriage return of a CRLF file. Both now read correctly in every vendoring and build task.

**What to do.** Re-vendor to take the new task. A script that tests for exit 1 from
`yidam-vendor-status` should test for any nonzero exit.

### `yidam clone` copies only the root paths it lists

**Nothing to do unless you clone from an old commit (#2710).** `yidam clone` copied every
tracked path at the template root except the ones a list withheld. It now copies the paths a
list names, and no others.

A clone of a current release holds the same files as before. A commit with a root path this
yidam does not list is different. One example is `packages/`, which releases up to `cli/v0.14.0`
held. A checkout on that tag copied it. `yidam clone --ref cli/v0.14.0` now leaves it behind.

The command prints `Not copied:` and the name of each such path. `yidam overlay` is unchanged.

**What to do.** For a commit that old, run the `yidam` built from that commit.

### `yidam lint` reads a null edge entry as no edge

**A null entry under a class's `edges:` is no longer an edge (#2707).** A `-` with nothing after it
used to read as an edge with no relationship, no target and no direction. `orphan-in` then stopped
exempting the class's instances, and no finding named the dash. The SDKs never read it as an edge.

- A `target:` that is null is now no target. Before, `target: ~` named a class called `~`.
- A class file with either form parses as it did. No `malformed-yaml` message changes.

**What to do.** Nothing. Where a class file holds a stray `-`, `orphan-in` may report fewer nodes.

### `yidam-core` 0.27.0 no longer promises anything about its `yaml` and `frontmatter` modules

**Nothing to do for a corpus (#2706).** No `yidam` command, file or output changes.

**Breaking for a Rust program that reads YAML through `yidam-core`.** The Rust SDK is
`yidam-core` 0.27.0. Two of its modules are now outside the crate's version promise:

- `yidam_core::yaml`, the YAML reader and its `Value`, `Mapping` and `Number`;
- `yidam_core::frontmatter`, which finds a header's fences.

Both are the `yidam` CLI's own library. They are in the crate because the CLI's publish needs them.
No TypeScript or Python SDK has either one.

What changes for you:

- Your code still compiles against 0.27.0. No item was removed or renamed in this release.
- Both modules are `#[doc(hidden)]`. The crate's pages on docs.rs no longer list them.
- The crate's semver check no longer reads them.
- Any later release may change or remove an item in either module. A patch release may too.

If you call either module, pin the crate exactly: `yidam-core = "=0.27.0"`. Read the notes of
each release before you move the pin.

Every other module keeps its promise, and a breaking change there still takes a minor.
A field such as `CorpusInstance::extra` holds a `yaml::Mapping`. The field is covered.
The methods of `Mapping` are not. Read such a field through `to_json()` to stay on covered ground.

We do not know whether anyone outside this repository reads YAML through this crate.
If you do, say so in an issue: that is what would reopen the decision.

### `lint` says when git could not be asked about a resolution or an elector branch

**Nothing to do (#2703).** Five checks read git history. A git call that failed was read as
an empty answer. They now tell a failure from an empty answer. What changes:

- `resolution-scope-unverifiable` names each resolution record git could not be asked about,
  with git's reason. Before, the record read as an uncommitted draft and both scope checks
  passed.
- `resolution-scope-unheld` reports nothing for such a record, as before.
- `elector-baseline-unmet` reports nothing for a branch git could not be asked about. Before,
  it said at Error that no record carried the declared evolution, or that the branch did not
  hold it.
- `elector-baseline-undeclared` names such a branch, with git's reason. Before, it said the
  branch held no settlement.
- `elector-holds-unadopted` reports nothing for such a branch, as before.

A directory that is no repository, or has no commit, is still reported as nothing. A
repository git reads without error gets the findings it got before.

### `migrate`, `rename`, `catalog` and `import` read and write YAML lines by one rule

**Nothing to do (#2703).** Each command found a key on a line by its own rule. Each quoted a
value and found a header's fences by its own rule too. They now share the parser's. What changes:

- `yidam migrate` rewrites a line whose key is quoted, or has a blank before its colon. It
  rewrites one whose key follows a list dash by several spaces. Before, it left
  `"class": gauge` as it was, in a file it moved.
- `yidam rename` leaves `-target: a.yml` alone. YAML reads that key as `-target`, not as a link.
- `yidam migrate` quotes a new value that holds `:`, `&` or `*`. It quotes `inf` and `nan` too.
  A value renamed to `C:\temp` is written `"C:\\temp"`. Every reader takes both as the same text.
- `yidam catalog fetch` writes a value that holds a `"` in single quotes, with no escapes.
- A finding's `detail` may hold a line break or a control character. It is now written in
  double quotes, escaped. Before, the record under it stopped reading. Other details keep
  their bytes.
- A `yidam cluster` manifest escapes a line break or a control character in a quoted string.
- `yidam migrate findings` lifts a question from a catalog entry saved with CRLF line endings.
- `yidam import notes` reads a header whose `---` line ends in blanks.
- In `yidam import notes`, a `...` line no longer closes a header. That note is refused by name.

Run `yidam migrate` and `yidam rename` with `--dry-run` first, as before.

### One-time migrations are dropped after twelve minor releases

**A one-time `yidam migrate` lift now has a last release (#2702).** The lifts are `references`,
`findings`, `routes`, `locations`, `pins` and `used-by`. Two parts of `scaffold` are lifts too: the
`ci.yml` and `CLAUDE.md` regions, and the hooks in `.claude/settings.json`. The steps that change a
class are permanent. So are the `--entry` installs of `scaffold`.

- **A lift is carried for twelve minor releases.** That counts the release that introduced it. The
  next minor release drops it.
- **Nothing is dropped in this release.** Six lifts are already past that window. They stay for
  this release, and #3229 removes them. `pins` and `used-by` reach the end of theirs in
  `cli/v0.39.0`.
- **`doctor` has a new check, `doctor:retired`.** It reads the release `.yidam.toml` pins. It warns
  when that release still carried a lift the running binary has dropped. The warning names the last
  release that carried it. Today it has nothing to report.
- Every report and every line `migrate` prints is as it was.

**What to do.** Run each lift once with `--dry-run` before you upgrade past the `0.38` series. A
corpus with nothing to lift says so and writes nothing. Apply and commit any that has work to do.
[`migrate` subcommands](cli-reference.md#migrate-subcommands) lists them with the release each
came in.

### `yidam run` kills a step that runs longer than ten minutes

**This affects a corpus with a step that runs longer than ten minutes (#2698).** A step's
process now has a deadline. Past it, `yidam run` kills the process and every process it started.
The run fails with exit code 2, and nothing is committed for that step. Before, a step ran for as
long as it liked, and one that never exited held the run forever.

The deadline is ten minutes unless the capability declares another. It applies to an argv step.
A typed calculator has its call budget instead.

**What to do.** Declare how long a slow step may run, in `.yidam/capabilities.toml`:

```toml
[capability.fetch-archive]
deadline_seconds = 7200
```

A step that starts a job in the background and exits is also affected. The job is killed at the
deadline if it still holds the step's output open. Close the job's output, or wait for it.

On a cluster nothing changes unless a capability declares `deadline_seconds`. The pod's own
deadline still bounds each step there. On Windows only the step's own process is killed.

A local `yidam run` executes the corpus's code as you. The deadline stops a step that hangs, and
it is not a sandbox. For a corpus you did not write, use [a cluster run](cluster-runs.md).
[The `run` section](cli-reference.md#run-is-a-plan-and-only-an-operational-commit-advances-your-branch)
has the detail.

### A relative link in prose opens its entry on the exported page

**Export again to pick this up (#2659).** `yidam export --format web` showed a relative link in a
node or a catalog entry as raw Markdown. A citation read as
`[A manual](../../catalog/a-manual.md)`, path and all.

The link now opens that catalog entry or node on the page. A link to a file the page does not hold
shows only its words. That covers class files, computed results and anything outside the corpus. The
file as written, at the foot of each entry, still has the path.

Links to other hosts and claim tags are drawn as before. The command and its flags are unchanged.

### `yidam clone` and `yidam overlay` copy the newest release

**Nothing to do for an existing repository (#1323).** Both commands copied the commit the template
checkout was on. That was usually unreleased `main`, which has no binary, so the new repository
compiled `yidam`. What changes:

- They copy the newest `cli/v*` release the checkout holds, and say which one.
- `--ref` names another tag, branch or commit. Use `--ref HEAD` for the old choice.
- A checkout with no release tag still gives the commit it is on.
- Uncommitted changes in the checkout are no longer copied. The pin never named them.
- Seed files under `samudaya/` still come from the checkout. Commit or stage them first.

A template cloned from a directory now pins the address that directory came from. `yidam-build` reads
a local origin the same way, so an existing pin downloads its release after the next re-vendor.

### `yidam serve --http` on loopback announces itself, and `serve --list` finds it

**This affects anyone who starts the HTTP server on loopback (RFC-0104).** The server now writes
one small file outside the checkout once its corpus has loaded. It removes the file when it is
told to stop. A server on any other bind writes nothing.

The file names the endpoint, the corpus root, the domain, the pid, the version and the contract.
It says whether a token is required, and never holds the token. It sits in a directory only you
can read. `/healthz` gains a `Yidam-Instance` response header on a server that announces. Its body
and status are unchanged. This change adds nothing to the MCP contract.

`yidam serve --list` prints the servers that are up, and `--format json` is for a program. It
asks each one whether it is still there. A killed server is reported as `stale`, and its file is
removed.

**What to do.** Nothing, unless you do not want the file. Pass `--no-announce` for one server.
Set `[serve] announce = false` for a corpus, or `YIDAM_SERVE_ANNOUNCE=0` for every server you
start. The flags, the key and the variables are `experimental`.
[Finding a running server](mcp-server.md#finding-a-running-server) has the rest.

## cli/v0.37.0

**Read the notes named here if the line is about you.** The other notes ask nothing of most
repositories. Each one says what to do where it does.

- **A script or a hook of yours reads yidam's exit code.** A command that could not run now exits 2,
  where it exited 1 (#2596). `samudaya-audit` exits 1 when a seed has a problem (#2727).
- **A script commits after `yidam rename` or `yidam migrate`.** Neither stages anything now. Run the
  `stage:` line it prints first (#2847).
- **Your corpus is below the top of its git repository.** Its history is now read, so `yidam lint` may
  fail where it passed (#2826). Check open `propose/*` branches (#2951). `diff` prints other paths (#2818).
- **You run a gate with `--staged`.** It now refuses a corpus that is not staged, or one in a submodule
  it cannot read (#2957, #2995).
- **You settle phases.** With `ma/*` branches, name the baseline of each phase already open (#2840).
  `settle` now needs a full clone (#2919). A phase that holds only its record is not ready (#2852).
- **You send or release a bundle.** One built over uncommitted edits is refused, and so is one declared
  private (#2899, #2677, #2720).
- **You wrote a source pack.** Run `yidam source check`. The rules for `auth`, `paginate` and `until`
  are stricter (#2833, #2901, #2837, #2942).
- **An address you fetch from redirects.** Some redirects that were followed are now refused. The error
  says so (#3004, #3005, #3006, #3007).
- **A binding has `[[precedence]]` entries.** A circle is refused, and a bare layer name pairs fewer norms
  (#2761, #2769). A binding may also be refused over a name that two terms share (#2829).
- **`.yidam`, or anything tonpa writes under it, is a symbolic link.** The commands that change
  dependencies refuse it (#2975).
- **Your corpus, or a dependency, holds a git repository of its own.** Bundles leave its git files out,
  and some pins and pulls are refused (#2955).
- **You ran `yidam propose` on a finding that names a line.** Look for a file named after that line
  (#2937).
- **You use the Claude Code or the Antigravity plugin.** Each now installs from the latest release
  (#2602, #2733). The Antigravity one needs this `yidam` (#2782).
- **A script or an editor of yours speaks LSP to `yidam serve --lsp`.** The order of a session is now
  held, and some answers changed (#2781, #2794, #2808).

### A bundle leaves out dot-named files in a role

**`yidam bundle` packs a role without its dot-named files and directories.** So do `export --format
bundle` and `export --format web`. Before, every file under `.yidam/roles/<role>/` was packed. A
`.DS_Store` or an editor's swap file was one of them. A file below a dot-named directory is left out
too. So is a role whose own name starts with a dot.

The warning about uncommitted edits no longer names these files. A bundle that differs from its
commit only by them does not say `uncommitted: true`. There is one exception: a role inside a
submodule or another nested repository. Git reports that repository as one path, so any change in it
still sets the field.

A dependency pinned to a commit is unchanged. It carries each role as that commit holds it.

**What to do.** Rebuild a bundle to drop these files. One that is already built still holds them, and
still installs and verifies. Rename a fixture, judge, measure or role whose name starts with a dot.

### An address with a user name or password follows redirects only on its own scheme, host and port

**A redirect is followed only on the same origin when the address has a user name or password.** An
example is `https://name:word@example.org/file.csv`. This applies to `yidam catalog fetch`, `yidam
source add` and `yidam source search`. It also applies to the bundle addresses that `yidam tonpa` and
`yidam cluster` download. Before, up to ten redirects were followed, to any address.

Any other redirect is refused, and each command says so in its own way:

- `catalog fetch` reports the address as `refused` and exits nonzero.
- `source add` and `source search` say what the pack's publisher answered.
- `tonpa` stops with an error that names the scheme, host and port the redirect points at.
- `cluster ask` records the peer as `refused`, with that reason.

An address with no user name or password follows redirects as before.

**No request sends a `Referer` header automatically.** Before, one that followed a redirect did.

**What to do.** Nothing, unless a command now reports such a redirect. Then do one of these:

- Write the final address, the one it redirects to.
- Take the user name out of the address, where the publisher does not need it.

A `tonpa` dependency given as `org/repo` has no field for a final address. With a user name in
`YIDAM_GITHUB_URL`, it is refused when its download redirects to another host. Take the user name out
of `YIDAM_GITHUB_URL` where that host does not need it.

### `serve --oauth` follows a key set redirect only on the same scheme, host and port

**A redirect from `jwks_uri` is followed only when scheme, host and port are unchanged.** Before, up
to ten were followed, to any address.

Any other redirect is an error. It names the address asked, and the scheme, host and port the
redirect points at. At startup the server refuses to start. On a later fetch it writes the error to
stderr and keeps the keys it holds.

An `http` address with a username in it is refused in the `--oauth` file.

**What to do.** Nothing, unless the server now reports such a redirect. Then set `jwks_uri` to the
address the provider serves its keys at. The provider's own metadata names it.

### Requests to S3, S3 Vectors, STS and the GitHub App API follow fewer redirects

**A redirect from S3, S3 Vectors or STS is no longer followed.** This covers vaults, drafts, the remote
index and the role a web identity assumes. One from the GitHub App API is followed only when scheme,
host and port are unchanged. Before, up to ten were followed, to any address.

Any other redirect is an error. It names the address asked, and the scheme, host and port the
redirect points at. It is not retried. For a bucket in another region, it also names the region S3 gives.

**What to do.** Nothing, unless a command now reports such a redirect. For a bucket in another region,
set the vault's `region`. Otherwise set the endpoint to the address the service answers at:

- the vault's or the remote index's `endpoint`
- `AWS_ENDPOINT_URL_STS`
- `--github-api`, for a GitHub App

### A credentialed fetch follows redirects only on the same scheme, host and port

**A redirect is followed with a pack's `auth` only when scheme, host and port are unchanged.** This
applies to `yidam catalog fetch`, `yidam source add` and `yidam source search`. Before, only the host
was compared. A default port written out, as in `https://example.org:443`, is the same port.

Any other redirect is refused, as one to another host already was. `catalog fetch` records its
status under `refused` on the entry and exits nonzero. A request with no credential follows
redirects as before.

**What to do.** Nothing, unless a fetch now reports such a redirect. Then write the address it
redirects to in the pack. An `http` address that moved to `https` is the usual case.
The refusal does not print the address redirected to, so look it up at the publisher.

### The `--staged` gates refuse a corpus in a submodule that they cannot read

**`lint`, `graph-check` and `regen --check` with `--staged` no longer pass there (#2995).** Your `.yidam` can be
a submodule, and your clone may lack the commit in the index. Each gate then checked an empty directory
and exited 0, with a warning at most. `regen --check` did so where no block reads the corpus.
Each now exits 2 and names the submodule.

**The same holds in three more cases.** The submodule was never checked out, or it holds
`.yidam/corpus` alone. Or a partial clone lacks some of the corpus files.

**What to do.** Run `git submodule update --init` with the path that the refusal names. Or run the gate
without `--staged`, which reads the working tree. A submodule inside another is never read for a
staged run, so only the second helps there.

**A new linked worktree starts with no submodule checked out.** A pre-commit hook that runs these gates stops
each commit there. Run `git submodule update --init` in the worktree first.

Any other submodule that cannot be read is treated as before.

### Dependencies are not changed through a symbolic link

**`yidam tonpa add`, `install`, `update` and `remove` refuse a `.yidam/tonpa` that is a symbolic link.**
So they do where one of these is a link:

- `.yidam`
- the folder of the dependency, `.yidam/tonpa/<name>`, or `.yidam/tonpa/org` for a name such as `org/up`
- tonpa's own `.yidam/tonpa/.swap`, or what it holds for that dependency
- `.yidam/tonpa/tonpa.lock`
- `.yidam/tonpa.toml`, for the commands that write it: `add`, `update` and `remove`

Each names the link and exits 2. Before, such a link was accepted.
A `path` dependency with no `rev` has no folder here. `install` and `update` pass over it. For one,
`add` writes `.yidam/tonpa.toml` alone, and refuses a link only there or at `.yidam`.

**A `yidam cluster step` over an intersection refuses the same folders.** It does so before it fetches
the dependency. It also refuses a link inside a copy that the corpus commits.

**`mise run worktree-setup` refuses a link at `.yidam` or `.yidam/tonpa`.** It does so in a corpus that
has a `.yidam/tonpa.toml`, before it copies anything, and exits 1.

**`yidam cluster ask` refuses a peer that is not a dependency name.** A name is one or more plain path
segments, as `yidam tonpa add` already requires. The peer's record says `refused`, with the reason.

**What to do.** Put a real directory or file in place of the link that is named. Commit
`.yidam/tonpa.toml` and `.yidam/tonpa/tonpa.lock`, then run `yidam tonpa install`. A corpus with no
such link is not affected.

### `propose accept` tells a moved finding from a new one in two more cases

**A question on a file no longer makes `accept` refuse the question beside it (#2966).** A
`dead-line-citation` finding says how many lines the cited file has. A question adds lines to that
file, so the finding's words changed. `accept` took it for a new finding and refused both drafts.
It now follows a citation by the lines it names and the words it quotes. A question on a file that
cites itself is taken too.

**A new finding on the line that another one moved to is refused.** A draft could fix a finding on
line 9, move another one there, and add a third beside it. `accept` counted the fixed one against
the new one, and took the draft. It now refuses that draft, whether or not the baseline held the
fixed one.

**One swap is still taken.** A draft fixes the only finding on a line and puts another of the same
check on that line. If `accept` followed no other finding of the file to a new line, it takes the draft.

### The `--staged` gates refuse a corpus that is not staged

**`lint`, `graph-check` and `regen --check` with `--staged` no longer read the working tree (#2957).**
That happened where a corpus at the top of its repository was not in the index. The gate then
reported on files the commit would not hold. It now exits 2 and says that the corpus is not staged.

**The refusal under `--root` is corrected.** For a corpus in `sub/` that was not staged, it said that
`sub/` is not inside a git repository. It now says that the corpus there is not staged.

**A `.yidam` that is an absolute link, or a link out of the repository, is refused too.** The commit holds the link and
not the corpus. Run these gates without `--staged` there.

**What to do.** Run `git add .yidam` in the directory it names. A corpus that is staged in part is
still checked as it is staged. A commit that removes the whole corpus is refused by a hook that runs
one of these gates. Take the gate out of the hook first.

### Files in a nested git directory are no longer read into a bundle

**This affects a corpus that holds a git repository of its own**, such as a clone at `.yidam/roles`.
The files git keeps for that repository are no longer read into a bundle.
Before, they were read as the corpus's files, which made the bundle larger. A build could also fail
when git removed a file during it.
A git directory is left out under any name. A bare clone such as `x.git` is one, and so is a `.bare`
that worktrees share. A submodule's `.git` file is left out too.

A bundle of such a corpus is smaller when it is next built, so its digest changes.
An index or embeddings archive that held a git directory changes digest too, at the next push.
No hash in a `tonpa.lock` changes. An installed dependency that holds no git directory still matches
its pin.

**A bundle's git directory is no longer unpacked.** Installing a bundle that an earlier release built
leaves it out. A bundle that would still unpack to one is refused, and what it wrote is removed.

**A pinned path dependency that holds a git directory is refused.** That is one with a `rev` whose
commit has a git directory under `.yidam/corpus` or `.yidam/roles`. The files of a bare clone are one.
Such a pin installed before.

**An installed dependency that holds a git directory is reported.** `yidam tonpa verify`,
`yidam tonpa install` and `yidam doctor` fail on it, and `yidam tonpa status` shows it. So does
`yidam tonpa update` for a pin that has not moved. Commands that check the installed copy, such as
`yidam intersect run`, refuse it. Each names what to delete. A submodule's `.git` file is not reported.

**`yidam vault pull` refuses an index or embeddings archive that holds a git directory.** An earlier
release packed one from a corpus that had it there. The index and embeddings already here are kept.

**`yidam vault push` refuses a symbolic link inside `.yidam/index` or `.yidam/embeddings`.** Before,
it packed what the link led to. Either directory may still be a link itself.

**What to do.** Build the bundle again with `yidam bundle`. If an installed dependency is
reported, delete the path that is named. For a fetched one that is the git directory alone. Keep the
`bundle.yiz` beside it. For a pinned one it is the whole copy, and `yidam tonpa install` makes it again.
If a pull is refused, build the index or embeddings again and push them again. If a pin is
refused, remove the git directory from the dependency, commit, and pin that commit. If a push names a
link, put the files in its place. A corpus with no repository inside it, and no such link, is not
affected.

### Drafts for a corpus in a subdirectory land in that corpus

**Three commands wrote to the wrong place for a corpus in a subdirectory (#2951).** They are
`propose` over `serve --mcp --root sub`, `yidam import --root sub`, and
`yidam source --root sub import`. The branch held the drafted files at the top of the git
repository, outside the corpus. The report named them as if they were in it. They now land in the
corpus the command was given. A corpus at the top of its repository is not affected.

**What to do.** If you ran one of them on such a corpus, look at its open `propose/*` branches before
you merge one. `git diff --stat main...<branch>` shows a path that starts with `.yidam/` in place of
`sub/.yidam/`. Delete that branch and run the command again. If one is already merged, move or remove
the files it added at the top.

### The `--staged` gates read a submodule

**A crate or package in a submodule no longer refuses every commit (#2946).** A `crates-index` or
`packages-index` block can list one. `regen --check --staged` then called that block stale.
A pre-commit hook then stopped each commit, and `yidam regen --commit` did not clear it.
`regen --check`, `lint` and `graph-check` with `--staged` now read the files of a submodule that is
checked out here. They read it at the commit in the index, not the one it stands at.

**Stage the submodule with its block.** Where you moved a submodule and did not stage it, the staged
check still reads the old commit. Run `git add` on both.

**A submodule that cannot be read stops the check where a block reads it.** Your clone may lack the
commit in the index, or some of its files. `regen --check --staged` then exits 2, and names the
submodule and the block. Where no block reads there, the gate prints a warning on stderr and goes on. A submodule that
holds the corpus and cannot be read is refused (#2995).

**Nothing is fetched for a submodule.** Check it out whole at the commit in the index, then run the
gate again. `git submodule update --init` often does that. In a partial or sparse submodule it may
leave files out. Run `git sparse-checkout disable` in that submodule. A git older than 2.44 may still fetch
a file that a partial clone lacks.

**`submodule.recurse=true` no longer stops a `--staged` gate.** It failed with *not a git repository*,
exit code 2.

**It takes longer.** Each gate writes out the files of every submodule that is checked out here.

### A command keeps its exit code where nobody reads stderr

**A closed stderr no longer makes a command exit 101 (#2944).** `yidam lint` writes its verdict there
in lines of its own. With the other end of the pipe closed, `lint` exited 101 and not 1.
`lint --warn` exited 101 and not 0. Now a line that cannot be written is dropped, and the command goes on.

The same holds for the other commands that write lines of their own on stderr. `run`, `regen`, `embed`,
`tonpa` and the `vault` commands are some.

`yidam export --format llms` with no `--out` exited 2 there, after it wrote the whole pack to stdout.
It now exits 0 (#2984).

A closed stdout is a different matter, and has not changed.

### A source pack whose `until` path cannot be found in a page is refused

**This affects a corpus whose own source pack pages by `offset` and declares `until`.** The path is
now refused where it goes inside the records, such as `until = "!data/0/more"` with
`items = "data/*"`. So is any `until` with `items = "*"`, and a path that holds a `*`. Such a path
was never found. With a leading `!`, page 1 was then recorded as the whole source, and nothing said so.

Two more are refused for the same reason. One is a path above the records, such as `until = "!data"`
with `items = "data/rows/*"`, which holds the records and is never true. A cursor's `next` may not
name one either. The other is a path with more than one leading `!`.

`yidam source check` reports the pack. `yidam catalog fetch` skips its locations and asks nothing.
No pack the template ships is affected.

**What to do.** Name a value beside the records, such as `until = "!meta/more"`. Where the page holds
none, remove `until`, and declare `limit` and `size`. Then fetch each entry again, since the artifact
it holds may be the first page only.

### `propose` writes a question into the file, where the finding names a line

**`yidam propose` no longer adds a file named after a line (#2937).** Some checks name a finding by
its line, such as `.yidam/catalog/d.md:7`. `propose` took that for a path. Its `open:` commit added
a file called `d.md:7`, and `d.md` did not change. The question now goes into `d.md`. `lint` still
names the line, and a baseline does not change.

| What changed | Before | Now |
|---|---|---|
| `node` and `paths` of such a draft, and its `Finding:` trailer | `.yidam/catalog/d.md:7` | `.yidam/catalog/d.md` |
| Two findings of one check on two lines of a file | A draft for each | One question, about the first |
| A `declines:` entry whose `node:` names a line | Held back that line's draft | Holds back the question of that check on the file |

**Some findings are now listed as skipped, with the reason:**

- The finding is on no file committed under `.yidam/`. A file in `docs/` is one, and so is a branch.
- The file is not a node, a class or a catalog entry. A decision record is one. Nothing closes a
  question there, and `yidam cluster land` refuses the draft.
- The record would not be read back from the file. Markdown with no frontmatter is one, and so is a
  file whose YAML does not parse.

**`propose accept` takes a draft that moves a finding to another line.** A question adds lines above
the finding, so `lint` then gives another line. `accept` follows a finding by its check, its file and its
words, and says that it moved. Any other new finding is still refused.

If the baseline holds a finding that moved, `lint` fails until you run `yidam lint --bless`. A blessing
matches an entry by its line. The finding therefore loses its `note`, and its `since` starts again.
If another finding was on its new line, it can take that one's instead. Copy a `note` you want to keep before you bless.

**What to do.** Look for a file an earlier release added:

```sh
git ls-files -z .yidam | tr '\0' '\n' | grep -E ':[0-9]+$'
```

Delete each one that holds only a `yidam:` block. Then look for an open proposal that adds one:

```sh
git for-each-ref --format='%(refname:short)' refs/heads/propose/ | while read -r branch; do
  git ls-tree -r -z --name-only "$branch" -- .yidam | tr '\0' '\n' | grep -qE ':[0-9]+$' && echo "$branch"
done
```

`accept` does not refuse such a draft. Delete each branch listed and run `yidam propose` again.

### `migrate` refuses a new name that a query cannot write

**`yidam migrate property` and `migrate retype` no longer leave a file that does not parse (#2928).**
Each wrote the new name as you typed it. A name such as `a: b` then broke the class file, and a
property's name broke every instance too. `migrate class` did the same to a class that nothing links to.

**Such a name is now refused, and nothing is written.** A new class, property or type name takes
letters, digits, `-` and `_`, and starts with a letter or `_`. That is what `yidam query` can name.
YAML readers differ on some words. So `true`, `null`, `yes`, `no`, `on`, `off`, `y` and `n` are
refused too.

**Some names that were taken before are refused now.** `a b` is one, and so are `9a` and `é`. A name
that your corpus already uses keeps working. You can still migrate from it.

**`migrate split` and `migrate promote` hold a new class to it too.** It must still be lowercase, with
single hyphens. `9a` was taken before, and is refused now.

**`migrate promote` holds `--map KEY=PROPERTY` to the same rule** where it drafts the class. It also
drafts a class that parses where the list's own name is quoted.

### `propose` no longer says the gate passes when it fails

**Nothing to do (#2922).** With nothing to draft, `yidam propose` said that no finding is failing the
gate. It said so even where one failed and a question already stood. It now says that the gate is failing.

A class file holds one question for each check. Where that question is about another finding, the run
lists the one that fails, and names the question. In `--format json` it is a row in `skipped`.

### A remote whose name has a slash is read

**A branch held only on a remote such as `team/origin` is now found (#2921).** This applies to `ma/*`,
`rigpa/*` and `phase/*` branches. Before, `yidam phases` and `yidam status` left it out. `yidam phase
settle --baseline main` accepted a phase opened from such a position, and `--merge` landed it on `main`.

**What to do.** Nothing, where no remote's name has a slash. Otherwise run `yidam regen`, because the
counts `yidam status` writes may change.

### `phase settle` is not ready over a stale block on the commit, whatever you have edited beside it

**A staged or unstaged change no longer hides a wrong block (#2919).** `yidam phase settle` checks
the blocks on the commit. It skipped one whose file you had also changed, and said *Ready*. With the
baseline checked out in another worktree, the merge it printed could land that block. The phase is now
*not ready*. The reason is `blocks-read-uncommitted` where an uncommitted file explains the block,
and `blocks-stale-over-edits` otherwise. `settle --merge` refused these already. It now exits 1 for
them, not 2.

**A submodule is read.** `settle` and `yidam run` generate blocks in a temporary checkout, and a
submodule was empty there. So a crate or package in one could make a phase *not ready* for good.
Its files are now read, at the commit yours records.

**The commit alone decides.** `settle` runs `regen` in a temporary checkout of the commit, every time.
It used to look for uncommitted files that a block might count, and it missed some. A `package.json`
was one, and so was anything git ignores. The files here now only explain the answer. Where none does,
`settle` says that it cannot tell which file a block counted.

**It takes longer.** Each `settle` makes that checkout, which took 0.8 seconds on a large repository.

**A shallow clone now stops `settle` with an error, exit code 2.** The check needs the whole history.
Only a commit with no REGEN block is settled there. A CI job that runs `settle` needs a full checkout.
For `actions/checkout`, set `fetch-depth: 0`.

**A new reason: `blocks-not-checked`.** Where git's directory cannot be written, `settle` can check
nothing. It used to say *Ready*. The phase is now *not ready*, and the text says why.

**A marker that no generator writes is read from the commit.** Deleting it in your checkout is not
enough. Commit the deletion.

**A sparse checkout is checked whole.** `settle`, `yidam run` and the `--staged` gates read the files
that yours leaves out. `settle` does not write one of those files. Where a stale block is in one,
the phase is *not ready*. Run `git sparse-checkout disable`, then settle again.

**Line endings make no block stale.** With `core.autocrlf=true`, `regen --check` failed in a fresh clone
over blocks that were right. It now passes, and `settle` agrees with it.

**What to do.** Where `settle` names an edited file, commit or stash it, then settle again. Where it names
only a block, look for a file that git ignores. Commit it or move it, then settle again. In a
shallow clone, run `git fetch --unshallow` first.

### A refusal inside a corpus names that corpus

**A gate run inside a corpus below the git toplevel no longer suggests `yidam init` (#2917).** Say the
corpus is in `sub/` and you run `yidam lint` there. The toplevel is still the root, and `lint` still
refuses it. The refusal now says that you are inside the corpus at `sub/`, and to pass `--root .`.
`cluster`, which has no `--root`, names `YIDAM_ROOT=.`. The `repository` row of `yidam doctor` says
the same.

`rename`, `catalog extract` and the other commands that write a commit take no root. Where the
toplevel holds no corpus, they now say on stderr that the toplevel is what they read. Their stdout and
exit codes do not change.

**Two `--staged` runs that used to proceed now refuse, with exit 2.** Both read the wrong corpus. One is
in a repository that has no corpus and is nested in one. The other is in a linked worktree that has no
corpus, where the main checkout has one. `lint` without `--staged` already refused in both. The same
goes for `graph-check --staged` and `regen --check --staged`.

### A source pack's credential whose `host` is not the host asked now fails the fetch

**This affects a corpus whose own source pack gives an `auth` entry a `host`.** Where no entry names
the host a request asks, the request is refused. The message names both hosts. Before, the request
went out with no credential, and the answer was recorded as the source.

- `catalog fetch` skips that location and exits 1. The entry's other locations are still recorded.
- `source add` and `source search` refuse, and so do the MCP server's source tools.
- A cluster's `catalog-fetch` step fails.

A host the pack writes out in an address is still asked without a credential. The shipped `courts`
pack does this for `static.case.law`. Every `host` in `auth` must be written out in an address too. No pack the template ships is affected, and neither is a pack
with no `auth`.

**What to do.** Run `yidam source check`, and correct each error it reports. It reads no network.
It refuses a `host` that no address of the pack can reach. It does not catch every misspelt `host`.
A slot in an address's host can be filled to read a name. So with `https://{host}/…`, any `host`
name passes.

Then run `yidam catalog fetch`. It settles this for the identifiers the catalog holds. It misses one
case. Where a request takes two `auth` entries and one `host` is misspelt, it sends one credential
and says nothing. Read each refusal:

- Where the identifier names the wrong host, correct the identifier.
- Where the host takes the same credential, add an `auth` entry for that `host`.
- Where the host takes none, resolve it through a pack with no `auth`.

### A bundle built over uncommitted edits is not sent

**`yidam vault push --bundle` refuses a bundle that says `uncommitted: true` (#2899).** So does
`yidam policy gate disclose/derived --kind bundle`, where `.yidam/bundle.yiz` is there. Each exits 1
and names the flag that accepts it, `--allow-uncommitted`. A rule in `.yidam/policy/` does not accept
one. A bundle of a clean tree is sent as before, and so is one an older `yidam` built.

**What to do.** Commit the edits and run `yidam bundle` again. A scaffolded `release.yml` now asks the
gate after it builds the bundle. An existing repository keeps its own `release.yml`. To add the check
there, put this step between the build step and the publish step:

```yaml
- name: The bundle must hold what its commit holds
  run: yidam policy gate disclose/derived --kind bundle
```

That step also asks your own rule, if you have one in `.yidam/policy/disclose/derived.rego`. It asks
even where there is no `.yidam/private-paths`, and there the `guard` job does not (#2908). So a
stricter rule can now refuse a release that passed before.

**The mark is read alike when a bundle is sent and when it is installed (#2908).** A bundle that
another tool wrote or edited may hold two manifests, or one that is not UTF-8. It is marked if any
manifest in it says so. `yidam tonpa install` may then add the mark to an entry of `tonpa.lock`.

**`tonpa.lock` records the mark (#2900).** An entry for such a bundle has `uncommitted = true` beside
its `commit`. A lock without the field still reads. `yidam tonpa install` and `yidam tonpa update` add
it from the bundle already installed. An older `yidam` reads a lock that has the field, and drops the
field when it writes the lock again.

### `phases` says when it assumed a phase's baseline

**`yidam phases` marks a phase it compared with `main` for want of a recorded baseline (#2895).** An
older yidam wrote no baseline into the phase record. Where the repository has `ma/*` branches,
`phase settle` refuses such a record, and `phases` said nothing. It also said nothing where the
recorded branch had been renamed or deleted.

The table now names those phases at its foot while they are in flight. In
`yidam phases --format json`, a `phase/*` row with a phase record has `baseline_assumed`, `true` or
`false`, settled or not. Every other row leaves it out. With no local `main` or `master`, it is
there only where the record names a position that is here.

**What to do.** Read a marked row's state and commit count as measured from `main`. Where
`yidam phase settle` asks for the baseline, name it with `--baseline <branch>`.

### `phase settle` says why a phase is not ready, and what `--merge` would refuse

**New in `yidam phase settle --format json` (#2896, #2897, #2893):**

| Field | What it holds |
|---|---|
| `not_ready` | Each reason the phase is not ready, as a `reason` word and a `because` sentence. Empty when `ready` is true |
| `merge_refuses` | Each `file` staged or edited here that `--merge` refuses over, with a `reason` word and a `because` sentence. It can hold files when `ready` is true |
| `regen.failed` | What a generator said when it refused what it read. Absent otherwise |

The text output names the `merge_refuses` files too.

**A wrong count that is already committed is now refused.** `yidam regen --commit` beside an untracked
node commits a block that counts it, and `settle --merge` landed that count. The phase is now *not
ready* until you commit the node, or remove it and settle again. A node git ignores counts too.

**A commit that `yidam regen` fails on is *not ready*.** `settle` used to stop with an error. It now
prints its report and exits 0, as it does for any phase that is not ready. `settle --merge` still
fails.

**Three smaller fixes.** `settle` prints no commands while something is staged beside a
refreshed block, because the `regen:` commit would take it. `--merge` refuses a staged submodule change even where git is set to hide it. No git
hook of yours runs in the temporary checkouts yidam makes.

**What to do.** Nothing, unless a script reads the exit code of plain `settle` for a failure of
`regen`. Read `ready` instead.

### `migrate property` and `migrate value` rewrite the filters in `goals.yml`

**A goal's query follows a renamed property or value (#2887).** The change is made in the `anchored`
queries of `.yidam/bench/goals.yml`, at each step that names the class. Before, the query kept the
old name. `bench` then rejected it, or it matched nothing.

- **Some goals are only named.** A `*` step is at any class, so its filter is not rewritten. Nor is a
  value filter that would then select other values. The report names each such goal and says why.
- **Four more commands name goals.** They are `move-property`, `remove-property`, `retype` and
  `move-edge`. They rewrite no query.
- In `--format json` a named goal is a row of `unhandled`. There is no new field.

**What to do.** Run `yidam bench` once. A query that an earlier migration left behind is reported as
rejected. Correct it by hand.

### `propose` asks about the finding that fails the gate

**The next `yidam propose` may replace questions you hold (#2883).** A node can have several findings of
one check. `propose` could ask about one that the baseline forgives, and say nothing of the one that fails.
It now asks about the first finding that fails.

A question about a fixed finding now closes while another of its check on the node still fails. The same
run drafts an `open:` for the one that fails. Before, the old question stayed.

Many findings name or count other nodes, so their words can change. A question whose words `lint` no
longer reports is replaced in the same way.

**A question whose check was not asked is no longer closed (#2862).** Some builds leave out the two typed
calculator checks. Such a build drafted a `close:` that said the finding was gone. It now leaves the
question standing. A question whose check no build knows stays too, and removing it is yours.

### `serve --http` answers a search while nobody reads what ONNX Runtime logs

**A full stderr no longer stops a search under `ORT_LOG` (#2871).** ONNX Runtime embeds a query, and
has a log of its own. With `ORT_LOG=info` or `verbose`, it wrote to stderr during the search. On a
pipe that nobody reads, that search never got its answer.

`yidam serve --http` now takes those lines and writes them as it writes its own. Each starts with
`onnxruntime:`, then its level. The time and the process that macOS put before each line are gone.

`ORT_LOG` is read exactly, with no spaces removed, as every other command has it. At the default
level nothing changes. Every other command still leaves ONNX Runtime its own log.

**What to do.** Nothing, unless something matches those lines.

### `yidam migrate` escapes a value it writes

**`yidam migrate value` to a value holding a `\` now leaves files that parse (#2870).** Before, it
wrote the value inside double quotes as it was. The class file and the drafted decision record then
did not parse. Or `\t` read back as a tab, and nothing said so. A line break, a tab and any other
control character are escaped too. A value a YAML 1.1 reader takes for a boolean, such as `yes`, is
now quoted.

**What to do.** Nothing, unless you ran `migrate value` to a value holding a `\`. `yidam lint` names a
file that does not parse. For the other case, read the `values:` list and correct it by hand.

### `serve --http` starts where the pin is shadowed and nobody reads its stderr

**A shadowed pin no longer keeps `yidam serve --http` from starting (#2859).** Where a repository
pins a binary and another one answers, `yidam` warns on stderr before it runs the command. That
warning now goes through the queue `serve --http` has for its other lines.

| Its stderr | Before | Now |
|---|---|---|
| A pipe that is already full | The server never started | It starts, within about 2 seconds |
| Closed | The server exited 101 | It starts, and the warning is lost |

Every other command still waits for a full stderr to be read before it goes on.

**What to do.** Nothing.

### `yidam-vendor-update` refuses a `YIDAM_REF` that is not a ref

**A `YIDAM_REF` that names a path of the template now fails (#2856).** `YIDAM_REF=yidam` or
`YIDAM_REF=docs` checked out that directory, moved nothing, and vendored the default branch at its
newest commit. The task exited 0. So did a value that git reads as an option, such as `-f`. The task
now exits 1 before it writes anything.

**What to do.** Nothing, if your `YIDAM_REF` is a branch, a tag or a commit. If it was not, look at
the `commit` in `.yidam.toml`. It may be a commit you did not mean to take. Run
`mise run yidam-vendor-update` again with the ref you want.

### A bundle built over uncommitted edits says so

**`yidam bundle` warns where the commit it names does not hold what it packs (#2853).** The bundle's
`manifest.yml` gains `uncommitted: true`, and the warning names the files. The files compared are the
classes, instances, skills, decisions and roles. An untracked, ignored or removed file counts,
though not an ignored file inside a submodule.
`yidam export` does the same for its `bundle` and `web` formats. `yidam tonpa` warns when it installs
such a bundle, and `yidam serve --bundle` when it serves one. See
[what the field does not see](sharing-derivations.md#what-a-bundle-is).

A bundle of a clean tree does not have the field, and is what it was. `bundle_version` stays `"1"`.
An older `yidam` installs a bundle with the field and says nothing about it.

**What to do.** Nothing, unless you see the warning. Then commit the files and build again. The exit
codes are what they were.

### A phase in which nothing happened no longer settles

**`yidam phase settle` does not count bookkeeping as an output (#2852).** The record that
`yidam phase start` commits is no longer one. Neither is a file whose only change is a refreshed
REGEN block. A phase holding nothing else is *not ready*, and `--merge` refuses it.

| What the phase holds | Before | Now |
|---|---|---|
| Its record, or refreshed blocks | Ready | Not ready |
| A step that ran and changed no file | Ready | Ready. The drafted subject says that no file changed on the branch |
| Only steps that were skipped | Ready | Not ready |
| A file of its own | Ready | Ready |

**What to do.** Where a phase looked and found nothing, commit a question node that says so. To
drop the phase, switch to its baseline, then run `git branch -D phase/<name>`.

In `yidam phase settle --format json`, `outputs` leaves out the record and the refreshed files.
`regen.staged` still lists the files this run refreshed. The file count in the drafted subject falls
to match.

### `phase start` records the files its commit holds

**A phase record's digests are now those of the files at `input.commit` (#2851).** `yidam phase start`
used to read the manifest, the config and the kuten from the working tree. So an uncommitted edit was
recorded beside a commit that did not hold it.

| Uncommitted | Before | Now |
|---|---|---|
| An edit to `.yidam/capabilities.toml` or `.yidam/config.toml` | The digest of the edited file | The digest of the committed file |
| A new config file | The digest of that file | The digest of nothing, as for no config |
| An adopted or changed kuten | Its name and revision, and `--type` checked against its list | Those the commit holds |

When one of those files differs in the working tree, the command names it in one line on stderr. The
line starts `note:`. The exit code and the report's shape are unchanged.

**What to do.** Commit the manifest, the config and the kuten before you start a phase that should
record them. Records already written keep their digests.

### `yidam bundle` escapes what it writes in `manifest.yml`

**A bundle whose genesis subject holds a `"` or a `\` now has a manifest that parses (#2848).**
Before, `yidam bundle` wrote the subject as it was. `yidam tonpa add` then pinned the bundle without
its commit, genesis or index model. The other string fields are escaped the same way. So are
tabs, line breaks, other control characters and a few Unicode separators. A manifest whose strings
hold none of these keeps its bytes.

**What to do.** If your genesis subject holds a `"` or a `\`, publish the bundle again with this
release. Each consumer then runs `yidam tonpa update <name>`. Nobody else has anything to do.

`yidam doctor` gave `mise run tonpa-install` as the remedy for such a bundle, which changed nothing.
It now names `yidam tonpa update` and says when the producer has to build the bundle again.

### `yidam rename` and `yidam migrate` stage nothing

**Run the `stage:` line they print before you commit (#2847).** Both used to stage the move of a node
and leave the rewritten links unstaged. A `git commit` under the subject they print then recorded
broken links. Now the index is left as it was, and the report prints the `git add` that stages the
whole change:

```
stage: git add -A .yidam/corpus/concept/changed.yml .yidam/corpus/concept/example.yml …
commit: migrate: concept/example.yml → concept/changed.yml (1 inbound link(s) rewritten)
```

- **A script that runs `rename` and then `git commit`** has to stage first. Without that, git answers
  that there is nothing to commit. One that runs `git add -A` needs no change.
- **`git commit -a` is not enough.** It leaves out a file git does not track yet, which a moved node
  now is.
- **`--format json` lists the paths of the `stage:` line under `to_stage` (#2898).** Run
  `git -C <root> --literal-pathspecs add -A -- <paths>`. It omits a path git ignores and does not say
  so. Only the text report lists those.
- **If `to_stage` is empty, do not run `git add`.** With no paths, that command stages every change in
  the repository. The array is empty where nothing was written, where git ignores all that was, and
  outside a git repository.

`git log --follow` finds a moved node's history where the two versions are at least 50% alike. A
short node can fall below that. So can one whose links are mostly to its own class, when the class is
renamed. Yidam's own ages do not depend on it.

### One expired baseline entry no longer expires the others on its node

**`yidam lint` may report fewer expired entries (#2846).** Each entry in `.yidam/lint-baseline.yml` now
expires on its own `since`. Before, one expired entry also expired every newer entry of the same check
on the same node.

A finding takes the entry whose `detail` quotes it. If none does, it takes the oldest entry left on
its node. So repairing the finding whose entry expired clears the expiry.

`yidam lint --bless` pairs them the same way. Each finding keeps its own `since` and `note`. Before, it
went by the order of the file, and could give them to another finding on the node.

In `--format json`, `in_baseline` is now true for the finding the baseline quotes. Where a node had a
new finding and a baselined one, it could be true for the new one.

### `propose accept` says the gate passes only where `lint` does

**Two cases that read `The gate passes` now say what is wrong (#2845).** The exit code is still 0 and
the drafts are still taken.

- A draft fixed a finding the baseline holds, so its entry is stale. The run names the entry and says to
  run `yidam lint --bless`.
- The baseline's `expire_record` does not argue its `expire_after`. The run prints what `yidam lint`
  prints about it.

A draft that causes the second case is now refused, and your branch is put back.

### `propose accept` refuses a second finding on a node that already had one

**`yidam propose accept` may refuse a draft it took before (#2844).** It now counts findings by check and
node, as `yidam lint` does. Say a node has one baselined dangling edge, and a draft adds a second. That
draft turned a passing gate red, and was taken. Now your branch is put back.

It also refuses a draft that removes a finding's entry from the baseline, or that makes a warning an
error. A warning that aged into an error is still taken.

There are two exceptions. A draft that lowers `[lint] escalate_after` can make a warning an error and
still be taken. A draft that lowers the baseline's `expire_after`, and so expires an entry, is taken too.
The run lists the finding, and says that these drafts brought it (#2890). Lowering `expire_after` is still
refused where it makes the decision record that `expire_record` names disagree.

Where the gate is red, the message now reads `The gate is red on N finding(s) these drafts did not
bring`. It read `The gate is still red on N finding(s) reported before these drafts`. `N` counts each
finding, where it counted each check and node once.

### Text staged beside a REGEN block is no longer merged as a refresh

**`yidam phase settle --merge` now checks what is staged, not only which files are (#2843).** It took
any staged change to a file that holds a REGEN block for a refreshed block. So your own unfinished
text could land on the baseline, in a merge authored by `yidam phase`.

`--merge` now accepts a staged file only where it is exactly what `yidam regen` writes from the
commit. It refuses anything else, names the file and moves no ref.

**Untracked files count too.** A block can read an untracked node, and then it holds a count the
commit does not. `settle` now names such files in `regen.dirty` and refreshes nothing.

**What to do.** Commit your text on the phase branch, or unstage it, and settle again.

In `yidam phase settle --format json`, `regen.staged` leaves such a file out. The refusal now reads
*the checkout differs from HEAD, by more than refreshed REGEN blocks*.

**To check past merges.** This prints what each merge by `yidam phase` holds that its phase did not.
Look for text outside a REGEN block that is not a generated `.agents/skills/` entry. Somebody staged
it by hand:

```sh
git log --merges --author='^yidam phase ' --format=%H | while read -r m; do
  echo "merge $m"
  git --no-pager diff "$m^2" "$m"
done
```

### A phase settles onto the baseline it was opened from

**`yidam phase settle` no longer settles an elector's phase onto `main` (#2840).** `yidam phase start`
now records the baseline's name, and `settle` reads it. A phase opened from `ma/<name>` settles onto
`ma/<name>`. `yidam phases` and `yidam status` compare it with that branch too.

| Repository | A phase that is already open |
|---|---|
| With no `ma/*` branch | Settles onto `main`, as before |
| With one | `settle` refuses, and asks for the baseline by name |

**What to do.** In a repository with `ma/*` branches, name the baseline of each phase already open:

```sh
yidam phase settle --baseline ma/<name>
```

`yidam phases` still compares such a phase with `main`, so one merged by hand onto `ma/<name>` reads
`active`. Delete its branch once it is merged.

The record's new key is `input.baseline`. No migration is needed. An older binary ignores the key,
and still settles onto `main`. Its `phase run` also drops the key from the record. So use this release
for the whole of a phase.

`yidam phase start --format json` prints the key under `input`.

### A re-fetch that changes only a timestamp or markup no longer asks for a re-read

**This affects a corpus that re-fetches HTML or XML with `yidam catalog fetch`.** A changed digest was
always a new version, and `yidam due` held every node citing the entry. Now the fetch compares what the
new bytes say with the record before them. Where they say the same:

- the new record names the earlier one in a new key, `same_text_as:`
- the report and the commit say `bytes changed, text did not`
- no citing node is owed a re-read

Whitespace, comments, styles and executable scripts do not count. Nor does an HTML attribute, other
than `alt` and `value`. In XML every attribute counts. Both digests stay on the entry.

Records already on an entry read as they did. So does any other format, and any document that cannot
be read.

**What to do.** Nothing, for a page whose scripts or comments change. Where a feed states its own build
date, list that path in the scheme's new `ignore` key. A last name of `@name` is an XML attribute. See
[When only a timestamp changes](source-packs.md#when-only-a-timestamp-changes).

An older `yidam` ignores `same_text_as:` and still counts that record as a new version. Upgrade each
machine that runs `yidam due`.

### `catalog fetch` refuses one page of an answer that names a next page

**This affects an entry whose source pages by cursor.** Such a service answers with its first page
and a `Link` header with `rel="next"`. Before, that page was recorded as the whole source. Now it
is refused, nothing is recorded, and the run exits 1. This holds for a `url` location and for a
source pack. An HTML answer is recorded as before, since sites send that header for navigation.

**It also affects a source pack that already pages by `offset`.** A last page that says
`exceededTransferLimit: true` is now refused, where it was recorded before. This happens where `size`
is more than the server returns at once. Take `size = 2000` and a server cap of 1000. Page 1 is
shorter than `size`, so it was taken for the last. Lower `size` to the server's cap, or use
`until = "!exceededTransferLimit"`. Then fetch the entry again.

**What to do for a source that pages by cursor.** Declare `paginate` on the pack's scheme. Then
fetch the entry again. It has two new forms:

```toml
paginate = { link = true, items = "*" }
paginate = { cursor = "after", next = "meta/next_cursor", items = "data/*" }
```

The first follows the `Link` header, on the host that answered. The second sends the value at the
path `next` in the query parameter `cursor`. Cite a `url` location by an identifier instead, since
a `url` is fetched in one request. See [Source packs](source-packs.md#when-a-service-answers-in-pages).

An artifact recorded from such a source before this release may hold its first page only.

### A source pack that does not say which host its credential is for is refused by the fetch

**This affects a corpus whose own source pack has an `auth` entry with no `host`.** The credential
is now sent only where every address in the pack names one host, written out. Otherwise
`catalog fetch`, `source search`, `source add` and the MCP server's source tools refuse the
request. `source check` refuses the pack as well, now also where an address takes its host from the
identifier, as `https://{host}/…` does. No pack the template ships is affected.

Before this, such a credential went to any host an identifier named.

**What to do.** Run `yidam source check`. For each entry it names, write the host beside `env`:

```toml
auth = [{ env = "TRACKER_TOKEN", header = "Authorization", host = "acme.example.net" }]
```

Where several tenants take one credential, write one entry for each `host`.

Replace the credential if an identifier you did not write was fetched, added or resolved through
such a pack. That includes one an MCP client passed to `resolve_source`.

**An identifier with `\@` in it is now refused, where the credential names its `host`.** This is for a
pack whose host comes from the identifier, and whose `pattern` admits a backslash, as `\S+` does. With
`other.example\@acme.example.net/…`, the request went to `other.example`, with the credential for
`acme.example.net`. Now nothing is sent, and the message names both hosts. Replace the credential if
such a pack was used with such an identifier.

### A binding must bind one of a class and a relationship that share a name

**`yidam intersect` refuses a binding that binds neither (#2829).** A gap names the class or the
relationship by its name alone. With both unbound, `intersect run` printed the same gap twice. The
command now stops with an error. The error names the role's corpus, its file and the name.

Only that case is refused. A binding that binds the class, the relationship or both works as before.
Where it binds one, the text of `run`, `check`, `collate` and `diff` now says which is unbound:
`relationship owner`, not `owner`. The JSON is the same.

**What to do.** Look for a name that is under both `[classes]` and `[relationships]` in a
`role.toml`. If a binding of that role maps neither, do one of these:

- Bind the class or the relationship.
- Rename one of them in the role. Then change its fixtures, its rules, each norm's `selects` and
  each binding to match.

If the role is another repository's, you cannot rename it. Bind one of the two. If your corpus has
nothing to bind, stay on the yidam you have until that repository renames it. Then move your pin to
the renamed role and upgrade.

In a collation, a seat that binds neither is withheld, and the other seats are read.

`intersect diff` reads the binding at both commits, and refuses a range where either binds neither.
It also carried one gap where the class was unbound at one commit and the relationship at the other.
It now lists one gap closed and one opened.

### A report over no corpus says so on stderr

**A command that read no corpus now prints a note (#2828).** With no `--root` and no `YIDAM_ROOT`,
the root is still the git toplevel. Say the corpus is in `sub/` and you run `yidam status` there.
It printed 0 nodes and exited 0, and nothing said why. It still does, and stderr now has:

```text
note: /repo has no .yidam/ directory. With no `--root`, that is where yidam looks for the corpus.
      The working directory is inside the corpus at /repo/sub. Pass `--root .` to read it.
```

Stdout and exit codes do not change. A script that requires an empty stderr should name its corpus.
A corpus at the top of its repository gets no note.

### A file is read whatever its name holds

**Reports can change for a corpus with an unusual file name (#2827, #2915).** Git writes a name
that holds a `"`, a backslash, a tab or a newline as a quoted string. Several commands took that
string for the name, and left the file out. They now read it:

- `diff` lists the node.
- `lint`, `replay`, `due` and `score` read its history. A finding can therefore reach
  `[lint] escalate_after`, and fail a gate that passed.
- `lint --commits` matches it against `[object] paths`.
- `phase settle` counts it, and `propose list` prints its name without the quotes.
- `check-diff` reads the types in it. It also skipped a Rust file with a space in its path.
- `cluster land` stops when such an input changed under the step. It landed the result.

`phases`, `status` and `due` call a branch rewritten by whether its own files agree with the
baseline. A `*` in a name matched other files too, and with `GIT_LITERAL_PATHSPECS` set a branch in
flight read as rewritten.

A corpus in a directory whose name holds spaces could have an absent file read as present. It no
longer can. The MCP tool `doubt` now works on a corpus below the top of its repository.

A path that holds a newline still reads as absent in some places. There, a file is asked for by its
path at a commit. `lint` reads a sangha's resolutions that way, and `review` reads class files so.

Nothing changes for a corpus with none of these.

### A corpus below the top of its repository has its history back

**Reports change for a corpus in a subdirectory of its git repository (#2826).** Several commands
found no history for such a corpus, or read the files of another corpus at the top. They now report
what they report for a corpus at the top:

- `replay` has its points.
- `lint` dates an orphan and an open question. A finding can therefore reach
  `[lint] escalate_after`, and fail a gate that passed. `lint` also reads the catalog's dates, the
  seats' branches and the commits resolutions landed in.
- `due` reads the ontology, question, catalog and superseded clocks. It counts the commits that
  changed a pinned file, where it said 0.
- `due`, `status` and `phases` see a `phase/` or `rigpa/` branch that is in flight. They called it
  rewritten, so `due` said that nothing was in flight.
- `status` counts expired sources, and `fit` says how long a relationship has gone undeclared.
- `practice` and `score` read the kuten each commit held.
- `[object] paths` are matched from the corpus root.

If a gate fails after the upgrade, `yidam lint` names each finding.

A corpus at the top of its repository reads as before.

### A bad percent-escape in a vault url is refused with a message

**A `file:` vault url with a cut-off escape before a character such as `é` no longer panics (#2824).**
`file:%aé` stopped `yidam doctor`. It is now refused, as `file:%zz` was, and the message quotes the
escape.

**An escape is two hex digits, and a sign is not one.** `%+1` was read as the byte 1. A vault url or
a release redirect that holds it is now refused. A `#row=` citation keeps it as written.

**What to do.** Nothing, unless a vault url holds a bare `%`. Write that as `%25`.

### `diff` names a node the same way wherever the corpus sits in its repository

**A path changes for a corpus below the top of its git repository (#2818).** Say the corpus is in
`sub/`. `yidam diff --root sub` printed a node as `sub/.yidam/corpus/concept/a.yml`. It now prints
`corpus/concept/a.yml`, as it does for a corpus at the top. `YIDAM_ROOT` behaves the same way. So
does `nodes[].node` under `--format json`.

A script that removed the longer prefix can stop. One may have opened that path from the top of the
repository. It should now put the report's `root` and `.yidam/` in front.

`claims_changed` can also change for such a corpus, up or down. `diff` looked for its class files at
the top of the repository. With none there, it missed a retag in a property declared `type: claim`.
With another corpus there, it read that corpus's class of the same name.

With `diff.relative = true` in git's config, `diff` lost such a corpus's labels, edges and claim
counts. It now reports them.

A corpus at the top of its repository reads as before.

### `intersect diff` reports a gap for each norm that empties

**`intersect diff` may list gaps it left out before (#2817).** An `empty-norm` or `unaligned-norm`
gap is now matched between the two commits by its norm. Before, all the `empty-norm` gaps of one
layer were read as one. So were the `unaligned-norm` gaps that lack the same terms. A norm that
stopped selecting anything was not listed if another norm of its layer was already empty.

- `gaps.opened` and `gaps.closed` can hold more rows, and `gaps.carried` can be a larger number.
- No field of the JSON report was added, removed or renamed. Each row of these two kinds still
  holds one norm in `norms`.
- In the text report, a row of these two kinds now ends with its norm: `(norm/settled)`.
- The exit status does not change. An opened gap does not fail `intersect diff`.

### `catalog audit` no longer reports `drift`

**The field `drift` is gone from each row of `yidam catalog audit --format json` (#2810).** It has been
null on every row since `cli/v0.27.0`, when a catalog entry stopped storing what cites it.
`format_version` stays `"1"`.

Removed: report field `catalog audit: sources[].drift`, report field
`catalog audit: sources[].drift.citing_not_claimed`, report field
`catalog audit: sources[].drift.claimed_not_citing`. Read `sources[].cited_by`, which names the nodes
that cite the entry.

**What to do.** Nothing, unless a program of yours requires the key to be there. A script that reads
`.sources[].drift` with `jq` still gets null. The VS Code extension works with or without it.

### `report.schema.json` lists only what each command prints

**No command prints anything different (#2809).** The schema listed values and fields that the
command could not print. It no longer does:

- `cluster ask`: `record.outcome` is never `missing` or `undeclared`.
- `cluster survey`: `record.peers[].outcome` is never `answered` or `empty`.
- `cluster gather`: `record.class` is always `epistemic`, and `record.outcome` is never `fresh`.
- `cluster status`: `runs[].gathers[].outcome` is never `landed` or `fresh`.
- `derive check`: `derivations[].findings[].severity` is never `warn`.
- `source check`: `pack_findings[].severity` is never `warn`.
- `vocabulary`: `subject.violations[].severity` is always `warn`.
- `dispatch`: `independence.value` is never `unrecorded`.
- `run`: `steps[].kind` is always `calculator`.
- `intersect diff`: each `reason` lists only the reasons its own list can give.
- `source add`: `fetched[].archived` and `fetched[].superseded` are always empty.

A type generated from the schema gets narrower. Code that matches one of these values may now
fail to compile, and that branch can be deleted.

### The web editor says when a broken lint baseline stops it judging

**This affects the web editor, and a client that sends `$/yidam/barrier` to `yidam serve --lsp`
(#2808).** Where `.yidam/lint-baseline.yml` does not load, no change is judged.

| What you see | Before | Now |
|---|---|---|
| The answer to `$/yidam/barrier` | `null`, as for a change that was judged | It is refused with `-32603`, and the message says why |
| The web editor's page | A clean node, or the last findings | *Not judged*, with the reason |

A change whose check panicked was already refused with that code. An editor still gets the one
`window/showMessage`.

**The web editor also tells a page when another page's change alters its findings (#2815).** Two
drafts with one label are an example. Before, the page kept its earlier verdict until you edited it.

**What to do.** Nothing, unless a script of yours sends `$/yidam/barrier`. It must take an error as
"not judged", and not as a clean result.

### `serve --http` answers when its stderr is open and nobody reads it

**A full stderr no longer stops `yidam serve --http` (#2797).** A pipe that nobody reads fills up.
The server then waited to write its next line, and answered no request, `/healthz` included. A
client could fill the pipe with no token, by sending something that is not HTTP.

A thread of its own now writes stderr, so no request waits for it.

| What you may see | Why |
|---|---|
| `yidam: 4661 line(s) were dropped here, because stderr did not take them in time` | The server holds 64 KiB of lines for a slow reader, and drops what does not fit |
| A line that ends in `… (cut short: 70000 bytes in all)` | The server keeps the first 32 KiB of one line |
| ``oauth: refused a bearer token: `kid` "kkk"… (400000 bytes in all)`` | A refusal repeats 128 bytes of what a token says, and no more |
| An exit with an error takes up to 2 seconds longer | The server waits for its last lines to be read |
| A start takes up to 2 seconds longer | The same wait, before the first client, on a pipe that is already full |

With stderr read as it is written, neither wait is noticeable. The order of the lines is the same.
A burst of more than 64 KiB can still drop lines, even with stderr on a file. We know of no request
that causes one.

**A signal loses what is still queued.** On SIGTERM or SIGKILL the server ends without writing it.
Before, each line was written before the server moved on.

`yidam serve --mcp` over stdio and `yidam serve --lsp` have not changed.

**What to do.** Nothing, if something reads the server's stderr. If you see dropped lines, read
stderr all the time or send it to a file.

### A closed stderr no longer stops `yidam` from starting

**`yidam` starts, and exits with the code it owes, when its stderr is closed (#2796).** A supervisor
that closes the pipe it started `yidam` on makes every write to stderr fail. `yidam` used to panic
on that.

| With stderr closed | Before | Now |
|---|---|---|
| `yidam serve --mcp` over stdio | Exits 101 before it reads a message | Serves |
| `yidam serve --lsp`, where the pin is shadowed | Exits 101 | Serves |
| Any other command, where the pin is shadowed | Exits 101 | Starts |
| A command that could not run | Exits 101 | Exits 2 |
| A command or a flag that `yidam` does not know | Exits 101 | Exits 2 |

The lines that could not be written are lost. Some commands print lines of their own on stderr, as
`yidam lint` does with findings. Those keep their exit code too (#2944).

A stderr that is open and full is another matter. `yidam serve --mcp` over stdio still waits for
someone to read it.

**What to do.** Nothing.

### `yidam serve --lsp` holds a client to the order of a session

**This affects a script or an editor that speaks LSP to `yidam serve --lsp` (#2794).**

| The client sends | Before | Now |
|---|---|---|
| A request before `initialize` | It was answered | It is refused with `-32002` |
| A notification before `initialize` | It was acted on | It is dropped, except `exit` |
| A second `initialize` | It was answered, and the session started over | It is refused with `-32600` |
| A request after `shutdown` | It was answered | It is refused with `-32600` |
| A notification after `shutdown` | It was acted on | It is dropped, except `exit` |
| A request method with no `id` | It was answered with a null id | It is ignored, and nothing is done |
| `textDocument/didOpen` or another notification with an `id` | It was acted on, and not answered | It is refused with `-32601` |

The same rules hold for `$/yidam/barrier`. A `shutdown` that was refused, or that had no `id`, does
not count. `exit` after one exits 1.

**What to do.** Nothing for the VS Code extension or the web editor. An editor that follows the LSP
specification already sends messages in this order. A script must send `initialize` first, wait for
its answer, and give every request an `id`.

### A re-vendor that moves the pin back now says so

**Nothing to do (#2791).** `yidam-vendor-update` still takes any ref that `YIDAM_REF` names. It now
prints one line on stdout when the new commit does not contain the old pin. The line starts `note:`
and names both pins and their releases. The exit code stays 0.

The same line says when the task could not tell. That happens when the origin's clone lacks the old
commit.

A re-vendor runs the task the repository already holds. So the line first appears on the re-vendor
after the one that reaches this release.

### `report.schema.json` declares what `diff`, `lint --bless` and `lint --init-baseline` print

**No command prints anything different (#2790).** The schema now declares ten nested fields that
it left out:

- `status` and `claims_changed`, in each row of `nodes` that `diff` prints.
- `status`, `from`, `relationship`, `to` and `claims_changed`, in each row of its `edges`.
- `path`, `recorded_violations` and `wrote`, in the `blessed` object. Both
  `lint --bless` and `lint --init-baseline` print it.

A type generated from the schema gains these fields. `edges` was an array of unknown values, and
`blessed` an object with no fields.

### The Antigravity plugin's brief needs cli/v0.37.0

**Upgrade `yidam` if you use the Antigravity plugin (#2782).** Its hook now runs `yidam hook
session-start --unless-wired`. An older binary refuses that flag. The hook then answers `{}`,
and a new conversation starts with no brief.

The hook could hand out the brief twice. It missed a repository's own hook for some events. The
binary now reads the event and decides.

### One bad message no longer ends a `yidam serve --lsp` session

**This affects an editor or a script that speaks LSP to `yidam serve --lsp` (#2781).**

| The client sends | Before | Now |
|---|---|---|
| A body that is not JSON | The server stopped, exited 0 and said nothing | It answers `-32700` and reads on |
| JSON that is not a request | It said nothing, or answered `null` | It answers `-32600` and reads on |
| A message over 64 MiB | It was read, or the process aborted where the memory was not there | It says so on stderr and exits 2 |
| A `didChange` with no whole text | The buffer became empty, and its findings were wrong | The buffer stays as it was |
| `exit` with no `shutdown` first | It exited 0 | It exits 1, as the LSP specification asks |
| A request for a method it does not have | It answered `null` | It answers `-32601` |
| A body cut short, or a header with no `Content-Length` | It exited 0 and said nothing | It says why on stderr and exits 2 |

A request that panics is now answered `-32603`, and the session goes on. It used to end the process.
A change that panics shows one error in the editor. Its findings are out of date until a later
change is judged.

**What to do.** Nothing for Neovim, Helix, the VS Code extension or the web editor. A file over
64 MiB can no longer be edited through this server. A script that
checks the exit code must send `shutdown` before `exit`.

### `serve --http` answers when nobody is reading its stderr

**A write to stderr that fails no longer costs a client its answer (#2779).** `yidam serve --http`
used to stop what it was doing when a diagnostic could not be written. A supervisor that closes the
pipe it started the server on brings that about.

| What was being written | Before | Now |
|---|---|---|
| Why an access token was refused, under `--oauth` | The connection closed | `401`, with `WWW-Authenticate` |
| A warning about the corpus, reloaded after a write | JSON-RPC error `-32603`, though the write was made | The tool's result |
| The banner, at startup | The server exited 101 | The server starts |

The lines that could not be written are lost.

**What to do.** Nothing.

### `serve --http` goes on serving when it cannot accept a connection

**`yidam serve --http` no longer exits when it runs out of file descriptors (#2778).** One failed
`accept()` used to end the process with exit code 2, and every connection on it. It now writes a
line to stderr, waits a moment and tries again. A client that connects meanwhile waits in the queue,
and is answered once a descriptor is free. A client that leaves before it is accepted ends nothing
either.

The line starts `yidam: could not accept a connection:` and names the error. It is written when an
error starts, and again every five minutes while it goes on. It is not written for each failure, and
nothing is written when the error stops.

**What to do.** Look for that line if a supervisor restarted the server for you. The process no
longer exits, so there is no restart to alert on. If the line says `Too many open files`, raise the
descriptor limit. Other errors have other causes, such as a client that left early. The server still
exits 2 if the listener itself is gone.

### `cluster workflow` refuses a binding or a collation that is wrong on its own

**This affects a repository whose `.yidam/intersections/` holds a file `intersect check` refuses
(#2770).** `cluster workflow` used to write a step for it. The pod then failed on every run, and
stopped each step after it. Now the command exits 2 and prints no manifest, not even for the other
steps. This holds for a binding over a path dependency too, which is never a step.

The faults are the ones the file shows alone:

- It does not parse, or it has both `[subject]` and `[template]`.
- It names no layer or no seat, or gives two of them one name.
- A layer or a seat reads the corpus it is read against.
- A seat binds no class.
- One subject class is under two role classes.
- Properties are mapped for a class that is not bound.
- A `[[precedence]]` entry names no layer, or one layer twice.
- The `[[precedence]]` entries form a circle.

The command reads your working tree, and the pods clone the remote. So a draft you have not committed
stops the manifest too, though no pod would read it.

**What to do.** Run `yidam intersect check`, and fix the file it names. It stops at the first such
file, so repeat it until none is refused. A script that redirects the output should check the exit
code, because the shell leaves an empty file behind.

`intersect check`, `run` and `diff` now find two of these faults earlier: contradicting maps and a
bad `[[precedence]]` side. A binding that also names something gone used to exit 1. It now exits 2.

A workflow you already applied is unchanged. Its pod and its lander still refuse such a file.
See [Runs on a cluster](cluster-runs.md).

### A bare layer name in `[[precedence]]` preempts only the same norm

**This affects a binding with a `[[precedence]]` entry that names a layer alone on either side
(#2769).** An entry that names a norm on both sides means what it did.

Such an entry used to preempt a verdict wherever any norm of the other layer judged the node. The two
norms could be about different things. Now it pairs norms by name. `group-controls:control/retention`
is preempted by `site-controls:rule/retention`, and by no other norm of that layer. The name is the
id without its class. Where one side names a norm, the bare side stands for the norm of that name.

**A run can now fail that passed.** With `fail_on_violated = true`, a violation that only an unrelated
norm preempted is counted. `intersect run` then exits 1 and lists it in `violations`. In any binding,
fewer verdicts and quantities carry `preempted_by`, and `overlaps` can list more norms.

**An entry can now do nothing.** Two layers may share no norm name. `intersect run` and `check` then
warn on stderr that the entry preempts nothing. The warning changes no exit status.
An entry that pairs some norms and not others does not warn. Names must match exactly, by case and by
separator, so `Retention` is not `retention`. Look for the unpaired norms in `overlaps`.

**What to do.** Run `intersect run` on each binding with such an entry, and read `violations`,
`overlaps` and any warning. To keep the old behaviour for two norms, write one entry that names both:

```toml
[[precedence]]
over = "group-controls:control/holding-ceiling"
by = "site-controls:rule/custody-limit"
because = "ruling/site-limit-prevails"
```

An old bare entry equals one such entry for each pair of norms. Write only the pairs that ask the same
question.

A record landed with `--land` is not reported as stale, because no file it rests on changed. Run
`intersect run <name> --land` again to bring it up to date. The rule is in
[RFC-0079](rfcs/0079-rules-read-another-corpus-through-a-role.md#amendment--a-bare-layer-name-pairs-norms-by-name-2026-12-25).

### An older binary says when a binding is too new for it

**A binding or a collation with an unknown key now names its cause where the pin explains it (#2763).**
The line is the one `.yidam/config.toml` already gets. It names the release to install. It opens the
error where the `release` in `.yidam.toml` is newer than the binary. A role's fixtures get it too.

An unknown word now gets the line as well as an unknown key, in every file that has it. One example is
a `direction` that is neither `same` nor `reversed`.

`yidam intersect diff` compares each binding with the pin at its own commit. Its error opens with that
commit, and the line follows.

The exit code is still 2. A pin that is no newer than the binary changes nothing.
See [Versioning](versioning.md#how-a-derived-repo-adopts-a-newer-one).

### `[[precedence]]` entries that preempt each other in a circle are refused

**This affects a binding whose `[[precedence]]` entries lead back to where they began (#2761).** The
shortest case is two entries, one with `a` over `b` and one with `b` over `a`. Three layers in a
ring are the same.

Such a binding used to load. Each verdict was then `preempted_by` the next, so the report named none
that you follow. Now `intersect check`, `run` and `diff` exit 2 and name the entries. A cluster step
that builds the binding's record fails too.

**A general rule with an exception on the same norm is a circle too.** Two bare layer names pair every
norm the layers share. So the narrower entry does not override the wider one:

```toml
# Refused: "follow the site, except the group on retention".
[[precedence]]
over = "group-controls"
by = "site-controls"
because = "ruling/site-custody-prevails"

[[precedence]]
over = "site-controls:rule/retention"
by = "group-controls:control/retention"
because = "ruling/group-retention-prevails"
```

**What to do.** Remove one of the entries the message names. To keep the exception, write one entry
for each norm instead:

```toml
[[precedence]]
over = "group-controls:control/custody"
by = "site-controls:rule/custody"
because = "ruling/site-custody-prevails"

[[precedence]]
over = "site-controls:rule/retention"
by = "group-controls:control/retention"
because = "ruling/group-retention-prevails"
```

A norm that either corpus adds later is then in no entry, and needs one of its own.

`intersect diff` also refuses a range where either commit holds the circle. Start the range at the
commit that removed it. `cluster workflow` refuses such a binding too, and writes no step. The rule
is in [RFC-0079](rfcs/0079-rules-read-another-corpus-through-a-role.md#amendment--precedence-may-not-form-a-circle-2026-12-25).

### Nineteen more reports are declared in the report schema

**No command prints anything different (#2747).** `report.schema.json` now declares what each of
these prints with `--format json`: `bench`, `cohort`, `dispatch`, `estimate`, `gather`, `migrate`,
`pack`, `query` and `run`. So does `phase` for `start`, `run` and `settle`. So does `cluster` for
`admit`, `ask`, `gather`, `land`, `pin`, `step` and `survey`.

Twelve fields that other commands already declared gained a shape, such as `corpus` and `withheld`.
**A type generated from the schema is now a union for each of them.** Code that reads one may have
to check which shape it has.

### `yidam-vendor-status` compares a tag by its commit

With `YIDAM_REF` set to an annotated tag, the task compared your pin with the tag object. A current
pin read as `pinned ahead of`. A bare `v0.26.0` could also be answered by `cli/v0.26.0`.

It now matches the whole name and takes the tag's commit. A name the origin does not have exits 1.
Before, it could read as unreachable and exit 0.

Re-vendor to take the new task. `yidam-vendor-update` resolved these names correctly already.

### A `close:` says when the baseline forgave the finding

**Nothing to do (#2735).** `yidam propose` closes a node's question once its finding stops failing the
gate, and blessing the finding does that. The commit said that the finding `is gone`, while `yidam lint`
still reported it.

The commit now says which of these happened. When it closes a question has not changed.

- The finding is gone.
- The baseline now forgives it.
- It is no longer an error.
- `lint` reports the check there only in other words. That may be the same finding changed, or another.

A script that matches the subject of a `close:` commit will see three new wordings:

- `the baseline now forgives this [<check>] finding`
- `this [<check>] finding no longer fails the gate`
- `lint no longer reports this [<check>] finding in these words`

### The Antigravity plugin now installs from the latest CLI release

**The README clones the `plugin-release` branch (#2733).** It holds the plugin that the latest CLI
release shipped. If you installed from an earlier clone, run these in it:

```bash
git fetch origin
```

```bash
git switch plugin-release
```

Then install the plugin again, as
[the plugin README](https://github.com/goedelsoup/yidam/blob/main/yidam/plugin/README.md#antigravity)
says.

### `samudaya-audit` exits 1 when a seed has a problem

**`yidam samudaya-audit` now fails on what it finds (#2727).** It printed each problem and exited 0,
though `yidam --help` lists it with the gates. It exits 1 on any of these:

- a header that does not parse
- a missing `kind:`, or one that is not a seed kind
- a seed with no `# ` title
- an augmentation with no `constitutional:` flag

**Two lines are now notes.** A constitutional augmentation with no `.rego` rule beside it is printed as
`note:`, not `[warn]`. So is a rule with no `_test.rego`. Neither counts as an issue, and neither fails
the audit.

**Seeds are read in a repository under a directory named `examples`.** The audit skipped them all there
and exited 0. It skips only `samudaya/examples/`.

**What to do.** Nothing, if no script runs this command. No workflow or task that yidam scaffolds runs
it. A script that runs it under `set -e`, or before `&&`, now stops at a bad seed. Fix the seed it names.

### A release of a bundle declared private stops before it is built

**A release that worked may now refuse (#2720).** This is for a corpus that has `.yidam/publishable`
and names `.yidam/bundle.yiz` in `.yidam/private-paths`. The release did not count that line, so
it built the bundle and published it.

`yidam policy gate disclose/derived --kind bundle` now refuses for that line whether or not the file
is there, and exits 1. `yidam vault push --bundle` does too. Any other declared path still counts
only where it holds something.

**What to do.** To publish the bundle, take the line out of `.yidam/private-paths`. To keep it
private, remove `.yidam/publishable`, and check whether an earlier release carries the file.

A rule of your own in `.yidam/policy/disclose/derived.rego` still decides. Its input now names
`.yidam/bundle.yiz` among the bundle's sources, and says the path holds nothing until a bundle is
built. A copy of our older rule therefore accepts it at the guard, before the build. It refuses once
the file is there, if your `release.yml` asks the gate again after the build.

### `rename` and `migrate` rewrite `goals.yml`, and `bench` names a missing node

**A node that moves keeps its goals (#2718).** `yidam rename`, and `yidam migrate class`, `split` and
`merge`, now change the node's id in the `expect` lists of `.yidam/bench/goals.yml`. `migrate class`
also changes the class's name in the `anchored` queries. Before, `bench` scored such a goal against a
node that was gone, at 0% on every arm, and said nothing.

- **The commit subject counts them**, as `3 inbound link(s) and 1 expected answer(s)`.
- **Two goals can stop a move.** One writes the id or the query with an escape or over several lines.
  The other already expects the new id. The refusal names the goal, and nothing is written.
- **Run `yidam bench` once.** It now names each expected node the corpus does not have. An earlier
  rename may have left one. Correct it by hand. The scores and the exit code are as they were.
- `bench --format json` has a new field, `expect_missing`, in each row of `goals`. It is an empty list
  where nothing is missing.

### `yidam-core` drops its `graph` module

`find_reachable`, `find_citations` and `GraphEdge` are gone from the Rust, TypeScript and Python SDKs (#2708). No `yidam` command called them, so no command, report or tool changes.

**`yidam-core` 0.25.0 → 0.26.0.** The TypeScript and Python packages go 0.19.0 → 0.20.0.

**What to do.** Nothing, unless your own code imports `yidam_core::graph`. If it does, read `nodes[].links[]` from `yidam graph --format json`, or copy the two functions from 0.25.0. In that report, `classes[].edges` holds what a class declares, and not the links between nodes.

### `serve --http` warns that a bearer token off loopback travels in cleartext

**The startup banner has a new line (#2697).** With `--token-file` or `YIDAM_SERVE_TOKEN` and a
`--bind` that is not loopback, it says the token is sent in cleartext. A proxy that terminates TLS
in front of the port is what protects it. Nothing else changes, and `--oauth` prints no new line.

### A request to a remote that never answers now fails instead of waiting

**This affects anything that reaches S3, S3 Vectors, STS or the GitHub App API (#2696).** Those
requests had no time limit. They now fail with an error that says they timed out:

| Request | Limit |
|---|---|
| S3, for a vault or a draft | 10 s to connect, then 30 s with no bytes moving |
| S3 Vectors | 5 s to connect, 15 s in all, or 120 s for a batch a push writes |
| STS, for a web identity | 3 s to connect, 5 s in all |
| GitHub, for a GitHub App token | 10 s to connect, 30 s in all |

A large vault transfer is not cut short while bytes are moving. S3, S3 Vectors and STS requests are
retried as before.

**`yidam serve --http` answers its probes during a tool call.** `/healthz` and `/readyz` used to
wait for the call. Tool calls still run one at a time.

**What to do.** Nothing, unless a store of yours is slower than this. Then the command that reaches
it reports a timeout, and the store or the path to it needs attention.

### Large corpora answer faster

A one-hop `yidam query` over 64,000 generated nodes takes 3 seconds, where it took 36 minutes.
`yidam lint` takes about a third of the time it did at that size. Catalog entries, and the edges
a class declares, now add little to it. `yidam neighbors`, `yidam retrieve --where` and the MCP
server find a node by its id instead of scanning for it. No answer changed.

`yidam show class/name` now reads two files: the node's and its class's. It does not load the
corpus. **It therefore prints the node, and exits 0, where a fault elsewhere used to stop it:**

- `[serve] act = true` in a checkout with no git committer identity.
- `[index.remote]` with no credentials, in a shallow clone, or with a bad name under `corpora`.
- A local vector index that cannot be read.
- A source packs directory that cannot be read.
- A projection whose declared id is missing or malformed.
- Another class, node, skill or decision file that cannot be read.
- A `tonpa.toml` or `tonpa.lock` that does not parse.

It no longer prints the warnings that loading prints, about the genesis commit and about
`embed.config.json`. It still stops where `config.toml` does not parse, and where the node's
own file or its class's cannot be read.

Any other spelling loads the corpus as before, and so does a dependency's node. So does a
corpus with `[serve] record = true`.

A script that ran `yidam show` to test that a corpus loads should run `yidam claims` instead,
which still loads it. Otherwise there is nothing to do.

### `yidam bench --scaling --write` puts a generated corpus on disk

`yidam bench --scaling --write <dir>` writes generated corpora as git repositories. They run
from 4,000 to 64,000 nodes, and up to 2,000 classes and 8,000 sources. Use one to time a
command at a size your own corpus has not reached. `--corpus` names one corpus or a set of them.

There is nothing to do. `--scaling` without `--write` reports what it did before.

### `vault push --bundle` refuses a bundle declared private itself

**A push that worked may now refuse (#2677).** `yidam vault push --bundle` checked the directories
a bundle is built from, and not `.yidam/bundle.yiz`. Declaring only that file now refuses the push,
which sends nothing and exits 1. `yidam policy gate disclose/derived --kind bundle` refuses too.

`yidam export --format bundle` writes a new bundle and does not send it, so it runs as before.

A bundle you pushed earlier stays in the vault.

### `migrate pins` reads a commit hash that holds no digit

It used to skip an abbreviated hash made of letters only. It now reads one where this
repository, or a `path` dependency, has that commit. A hex word such as `defaced` is still
passed over. Run `yidam migrate --dry-run pins` again to see any read it missed.

### A rename or a migration updates your question set

**A node's new id now reaches `.yidam/bench/questions.yml` (#2670).** Before, `yidam rename` left the
old id there. So did `yidam migrate class`, `split` and `merge`. `yidam lint` then failed on every
question that cited the node.

Each of them now rewrites the id under `cites` and `also`. Nothing else in the file changes. The plan
lists these edits and counts them, so preview with `--dry-run`.

A question set that cannot be read is left alone and named. A citation the command cannot edit in
place refuses the command, and nothing is written.

A question that an earlier rename left behind is not repaired. `yidam lint` names each one.

### The MCP contract now covers resource URIs and the shape of a prompt

**The MCP contract is now 0.66.0, and `tools.json` has a `resources` section (#2604).** It lists the
five `resources/*` and `prompts/*` methods, the `yidam://` URI templates, and a prompt's fields.
Changing a template now moves the contract version.

**A prompt's name is not covered, and never will be.** Each corpus serves its own skills as prompts,
and its own skill replaces a plugin skill of the same name.

**What to do.** Nothing, unless your client has a prompt name written into it. Read the names from
`prompts/list` instead. No URI, method or prompt changed in this release.

### The MCP contract now covers what `serve --http` answers before a tool

**`tools.json` has a `transport` section, added in contract 0.65.0 (#2603).** This release ships
contract 0.66.0, which the note above describes. The section lists `/mcp`, `/healthz`,
`/readyz` and `/.well-known/oauth-protected-resource`. For each it gives the methods, the statuses
and the refusal codes. Changing any of them now moves the contract version.

**No path, status or code changed.** The words after one code did: `body-unreadable` now opens
with a sentence of its own, before the library's message.

**What to do.** Nothing. If your client reads a refusal's body, match the word before the colon and
not the words after it. The words may change in any release. Response headers are not covered.

### The Claude Code plugin now comes from the latest CLI release

**The marketplace entry no longer installs from the default branch (#2602).** It installs from the
commit of the latest `cli/v*` release. The skills then describe a binary you can download.

You do not add the marketplace again. Refresh it, then update the plugin:

```bash
claude plugin marketplace update yidam
```

```bash
claude plugin update yidam@yidam
```

Auto-update is off by default for this marketplace, so nothing changes until you do.

If a skill names a tool or flag your binary lacks, upgrade `yidam`. The Codex install is
unchanged, and still comes from the default branch.

### A bundle of an unknown `bundle_version` is refused

`yidam` now checks `bundle_version` when it unpacks a bundle. A value other than `"1"` is refused, and the message names it. Every bundle written so far says `"1"`, so each still loads. See [sharing derivations](sharing-derivations.md).

The two parity `VERSION` files are deleted, because nothing read them. They were `yidam/sdks/parity/VERSION` and `yidam/domains/parity/VERSION`.

### Text output may change in any release

**The CLI reference no longer calls `text` output byte-stable.** Text is for a person and may change
in any release. A script should read `--format json`, which is the contract.

One line is excepted. The first line of `yidam --version` keeps its form.

### A command that could not run exits 2, and a failed gate still exits 1

**A script that compares the code to exactly 1 may stop matching (#2596).** `yidam` exited 1 for a
failed gate and for any other error. Now 1 means a gate ran and the repository failed it. A config
file that does not load, a missing repository or an unreachable vault now exits 2. A usage error
always did. The table is in [the CLI reference](cli-reference.md#exit-codes).

A step that fails on any non-zero code behaves as before, and the scaffolded workflows are such
steps. Search your scripts for a comparison with 1, such as `[ $? -eq 1 ]`. Decide there whether it
means the finding or the fault.

**A hook of your own that runs `yidam` can now block a tool call.** Claude Code and Codex read exit 2
from a hook as a refusal. They let the call through on exit 1. So a hook that runs `yidam lint`
directly now blocks the call where a config does not load. End its line with an `echo` that lets the call
through. The hooks that `yidam migrate scaffold` adds end that way.

Three gates also pass less often:

- `yidam regen --check` exits 2 in a directory with no `.yidam/`. Before, it read any REGEN block
  there, and passed where it found none.
- `yidam policy check --format json` and `yidam policy test --format json` exit 1 on a failure. They
  exited 0 before, though the same command without `--format json` failed.
- `yidam gates run` exits 2 where a gate could not run, and names that gate on its own line.

`yidam intersect` still exits 1 where a binding names something that is gone. A deleted node or a
renamed class is one. A binding file that does not parse now exits 2. So `intersect check` can tell a
binding to fix from one it could not read.

In the Rust crate, `yidam::report::GateFailed` is no longer a unit struct. Code that builds it as
`GateFailed`, or matches it by value, does not compile. Test for it with
`downcast_ref::<GateFailed>().is_some()`, which works before and after.

### The pin's `template` field is gone, and the template has no tags of its own

**`.yidam.toml` no longer gets a `template` field (#2593).** Nothing to do. A pin that has one
still loads, and every other field keeps its meaning.

The field goes at your second re-vendor, not your first. `mise run yidam-vendor-update` runs the
task your repository already holds, and that task writes the field once more. It also installs the
task that does not.

**A script that read `template` should read `release`.** `release` names the `cli/vX.Y.Z` release
the pin installs. `yidam doctor` and `mise run yidam-vendor-status` now print it where they printed
`template`.

**No new `v*` tag will be cut.** The series ended at `v0.26.0`. Its 28 tags stay, so
`YIDAM_REF=v0.2.0` still works. A change to the prelude now arrives in a `cli/v*` release and takes
its version. See [versioning](versioning.md#layer-1--template).

### An older binary says when a corpus is too new for it

**An unknown key now names its cause where the pin explains it (#2592).** Each release may add a key to
`.yidam/config.toml`, `.yidam/tonpa.toml` or a `role.toml`. An older binary refuses such a file. Where
the `release` in `.yidam.toml` is newer than the binary, the error now opens with one line. That line
names the release to install. The key and its line follow, as before. A mistyped key is refused the
same way. If the file is still refused after the install, check the spelling of the
key and its value.

`yidam doctor` has a new row, `release`, for the same comparison. It warns where the pin is newer. So
`yidam doctor --strict` can fail in a job that runs an older binary than the repository pins.

An MCP refusal from `cycle`, `propose` or `doubt` now carries the whole cause, not its first line.
Each code is unchanged.

A pin that is absent, `unreleased`, or no newer than the binary changes nothing. Binaries released
before this one keep the plain error. See [Versioning](versioning.md#how-a-derived-repo-adopts-a-newer-one).

The upgrade floor for 1.x is now written down. It is `cli/v0.15.0`, and it may rise only at a major.

### A minor release may add a check that fails, and says so here

**This rule is for later releases, and fails nothing by itself (#2590).** A minor release may
add a check at error severity, or raise a severity. A patch release does neither. Your CI runs the
release you pin, so you meet a new check when you move the pin.

Each such check is named in an upgrade note. No config key holds one at warning.

A set of values in a JSON report may also grow in a minor release. A script that reads one should
treat a value it does not know as unknown. It should not fail on it. The table is in
[versioning](versioning.md#a-gate-may-get-stricter-in-a-minor-release).

### A name can now be marked experimental or deprecated

**Two things are experimental in this release, and nothing is deprecated (#2536, #2765).** They are
every key of a dispatch declaration (`.yidam/sangha/dispatch/<name>.toml`), and `scopes_supported` in
the file that `serve --oauth` names. Both work as before, and setting one prints nothing. A later
minor release may change or remove either, with a note here.

Each command, flag, config key
and environment variable is `stable` unless the CLI reference lists it as `experimental`. A config key
is a key of any file on the reference's list, such as `config.toml`, `tonpa.toml` or a `role.toml`.
The reference also lists the kinds of file whose keys have no tier, such as class files and decision
records.

After `cli/v1.0.0`, a stable name leaves only at a major release. One release before that ships it as
deprecated. An experimental name may change or leave in any minor release. No name leaves in a patch.

Using a deprecated name prints one line on stderr. It names the replacement, and the release the name
leaves in. The name stays until that release. A stable name that is to become experimental at a major
release prints a line of its own.

`yidam gates run` can repeat either line for a variable or a config key, once for each gate. A script
that treats any stderr output as a failure will see it. The rules are in [the CLI reference](cli-reference.md#stability).

## cli/v0.36.0

**Read the note named here if the line is about you.** The other notes need nothing
from you, or describe something you turn on.

- **You list a path in `.yidam/private-paths`.** Exporting, serving to others, pushing and releasing
  may now refuse (#2541, #2666).
- **You run `yidam export --format web`.** The page now publishes your catalog entries (#2659).
- **You keep a question set at `.yidam/bench/questions.yml`.** `yidam lint` may now fail on it (#2654).
- **Your README carries a `yidam gates` block.** Run `mise run regen` after you re-vendor, or
  `yidam regen --check` fails (#2542).
- **You depend on a corpus that declares a `public_base`.** `tonpa.lock` may change once (#2568).
- **You pin a dependency by `rev`, and it is a directory inside a larger repository.** An `export`
  or an identity it recorded may be wrong. The note says how to correct it (#2681).
- **Your `.github/workflows/index.yml` was installed before `cli/v0.32.0`.** It calls a command that
  is gone, and `yidam doctor` now says so. Change `yidam index-build` to `yidam index build` (#2601).
- **You declared a path with a backslash or a drive letter.** It is now an error (#1673).

### A pinned path inside a larger repository no longer takes that repository's identity or files

**This affects a dependency pinned with `rev` whose `path` is a directory inside a repository
(#2681).** A sibling that is a repository of its own sees no change.

For such a dependency, `yidam tonpa` read some things from the top of the repository. They now come
from the dependency's own directory:

- **An `export` could be the wrong file.** With `pack.txt` in both places, the one at the top was
  unpacked and locked. With `pack.txt` in the dependency alone, the export was refused.
- **The corpus mode came from the top.** A projection was read as authored, or the reverse.
- **The genesis was the repository's.** Every corpus in that repository was given the same one. A
  nested corpus has no genesis, so all three identity fields are now `null`.

**What to do.** If you declare an `export` for such a dependency, remove it and add it again:

```sh
yidam tonpa remove <name>
yidam tonpa add ../repository/corpus@<rev> --name <name> --export <file>
```

Until you do, a fresh `yidam tonpa install` fails if the locked export was the wrong file. It says the
export does not match `tonpa.lock`. `tonpa verify` checks only the copy on disk, so it still passes.

Without an `export`, delete `.yidam/tonpa/<name>/` and run `yidam tonpa install`. That corrects the
identity in the copy's `manifest.yml`.

### `vault push` and the release gate refuse for a private role, index or embedding set

**A push or a release that worked may now refuse (#2666).** A bundle packs `.yidam/roles` and
`.yidam/index`. `yidam vault push --bundle` and the release gate did not check either one. With a
role declared private, the push sent its text and exited 0. Both now refuse and name the path.

**An index or embedding set declared private is no longer pushed.** `vault push --index` checked the
corpus and the catalog, and not `.yidam/index`. `vault push --embeddings` did not check
`.yidam/embeddings`. Declaring only that directory now refuses the push. `yidam index push`
refuses for it too.

**A refused `--index`, `--embeddings` or `--bundle` push now exits 1.** It exited 0 before, so a
script or a job could go on as if the artifact were stored. `--dry-run` exits 1 too. Another artifact
named in the same command is still sent and recorded first. A catalog artifact skipped for its licence
or a private path still leaves the exit at 0.

The inherited index workflow now fails at its push if `.yidam/index` is declared private. A corpus
that declares nothing private sees no change.

**A line nobody can apply now refuses too.** Before, `../x`, `/x`, `x/*` and `x # why` matched
nothing, so the push went ahead. So did a line in Windows spelling, such as `x\y` or `C:/x`, on every
system (#1673). A leading `./` was also missed, and now names its path. These read
`.yidam/private-paths` strictly now, and quote the line:

- `yidam vault push`, for catalog artifacts, `--index`, `--embeddings` and `--bundle`
- `yidam policy gate` and `yidam gates run private-paths`, one of which the CI privacy job, the
  release gate and the index workflow each run

**What to do.** Write one path per line, relative to the repository root, with `/`. Put a comment on a line of
its own. For a private role, keep two repositories. See
[Two audiences are two repositories](sharing-derivations.md#two-audiences-are-two-repositories).

A bundle, index or embedding set you pushed earlier stays in the vault. If the corpus declared one of
the paths above private, the store may hold that text. The same is true if a line was written in a
form above.

### An exported web page shows each node's text, and now publishes the catalog

**`yidam export --format web` now writes every `.yidam/catalog/` entry into `index.html` (#2659).**
Before, the page cited sources it did not carry. **If a catalog entry holds something you would not
publish, take it out before you export the page again.** `bundle.yiz` still carries no
catalog entry.

The page itself showed `|` where a node's description belonged, and no properties. It now shows both. It
names each link's relationship, lists the corpus before a search and gives every node an address such as
`#concept/low-flow`. The one-hop star is replaced by a list of links.

**A page with a vector index no longer downloads a model as it opens.** Search matches words until the
reader presses "Search by meaning".

`index.html` now holds the corpus and opens from disk. The page no longer accepts a bundle dropped onto it.

Export again to get the new page. One exported earlier does not change.

### `lint` holds a question set to its corpus

**Three new checks read `.yidam/bench/questions.yml` (#2654).** A repository without that file gets no
new finding.

`question-set-malformed` and `question-cite-unresolved` are errors and gate. The first is a file that is
not a question set. The second is a question citing a node the corpus does not have.

`question-unsupported` is a warning. The cited nodes no longer show the value, the standing or the
links the question needs. Reread the question against them.

**If you keep a question set, run `yidam lint` before you upgrade CI.** Correct each question an error
names, or remove it. `yidam lint --bless` records the errors you mean to keep for now. A recorded
error is held by its line, so record it again if you add lines above it.

In this release `yidam rename` and `yidam migrate` do not edit the set. After either, `lint` may name
questions to correct. A later release edits it (#2670).

[What `lint` holds a question set to](cli-reference.md#what-lint-holds-a-question-set-to) says what
each check reads.

### A template read cut off at its deadline leaves nothing running

**The `template` clock now ends git's helpers as well as git (#2646).** Before, only
`git ls-remote` was killed. Its helper `git-remote-http` kept reading for as long as the origin kept
sending. A hook could leave one behind each day.

The deadlines are the same: two seconds in a hook, and twenty for `yidam due` and `yidam cycle`.
Ctrl-C and an ssh wrapper that asks for a passphrase work as before. Do nothing.

A connection that ssh keeps open by itself, with `ControlPersist`, is left alone. On Windows only git
is ended, so a helper can still be left there.

### `yidam doctor` reports a workflow that calls a removed command

A new `workflows` check reads `.github/workflows/` (#2601).
It warns on a command or flag this binary does not have, with the file and line.
It changes nothing, so `--strict` is what turns the warning into a failure.
A re-vendor never rewrote `index.yml`, `release.yml` or `watch.yml`.
An `index.yml` installed before `cli/v0.32.0` still calls `yidam index-build`.
Change it to `yidam index build`. The `cli/v0.33.0` release said that command was gone, and did not name this file.

### ChatGPT can cite a dependency's nodes on the dependency's own site

**`serve --mcp --profile openai` now cites a dependency's node where its owner publishes it (#2568).**
Before, `search` left every dependency's nodes out. Now a node whose owner declared a `public_base`
is a result, with a `url` on that site. A dependency with no base is left out and counted, as before.

`tonpa.lock` gains an optional `public_base` for each package. A bundle's `manifest.yml` carries the
same key. Neither appears where the corpus declares no base.

**What changes for you: your next `tonpa install` or `tonpa update` may change `tonpa.lock`.** It
does so once, for a dependency whose installed copy declares a base. It prints a line that names the
old and new value. Commit the lock. `tonpa verify` passes an older lock, and fails one that holds a
base its pin does not declare.

**If you publish a corpus,** declare `public_base`, then build and publish the bundle with this
release. An older bundle carries no base. See
[Let others cite your nodes](sharing-derivations.md#let-others-cite-your-nodes).

**If you use one,** what to run depends on how you declared it:

| Your dependency | Run |
|---|---|
| A bundle | `yidam tonpa update <name>`, after its owner publishes a new one |
| A path pinned with `rev` | `yidam tonpa install`, if the pinned commit declares a base |
| A live path | Nothing. It has no pin, so its nodes stay out of `search`. |

An older `yidam` reads the new lock, and drops the key if it writes the lock again.

The MCP contract is now 0.64.0. `fetch` gains `metadata.revision`: the commit a dependency's node was
read at, and null for your own nodes.

### A ChatGPT citation opens its node, once you publish a web export at the base

**`yidam export --format web` now writes a file at each node's address (#2566).** The address is
`node/<class>/<name>`, which `serve --mcp --profile openai` already cites and `export --format rdf`
already names. Before, no yidam command served anything there.

**If you set `public_base` or `--public-base`:** export again, and publish the site at that address.
Your addresses have not changed. If something of your own already answers them, do nothing.
[The guide](mcp-server.md#as-two-tools-for-chatgpt-deep-research) has a worked example. It also says
what to set when you deploy only the MCP endpoint.

**One address was wrong and is corrected.** A class named `skill`, `catalog`, `crate`, `decision` or
`issue` had its nodes cited without the `node/` part. RDF subjects were already right.

The page now names the commit it was written from. It says when files had changed since.

### A detached worktree can be set up in one line, and can start a phase

**`mise run worktree-setup` makes a fresh git worktree usable (#2563).** It copies the pinned
`yidam`, the dependencies and the embedding model from your main checkout. It builds or fetches a
missing `yidam` or dependency, and never downloads the model. The task arrives with `mise run yidam-vendor-update`, and nothing runs it unless you do.
[Working in a Codex worktree](cli-reference.md#working-in-a-codex-worktree) says how to have Codex
run it.

**`yidam phase start` takes `--from <baseline>`.** A detached worktree has no branch to begin a
phase from, and git refuses to check out `main` twice. Now `--from main` names it. A detached HEAD
without `--from` is refused, as before.

**`yidam phase settle` prints a merge that works there.** Where `main` is checked out in another
worktree, the printed commands run in that worktree. They used to start with a `git switch` that git refuses.

**A path dependency is found from a worktree.** `../sibling` in `.yidam/tonpa.toml` means beside your
main checkout. A worktree kept elsewhere now looks there when nothing is beside it.

**`mise run yidam-build` stops when the origin does not answer.** It said there was no release at the
pin, then tried to compile from the same origin. Now it names the origin and exits 1.

### A corpus's built skills can appear in Codex's own skill list

**This is off until you ask for it, and nothing changes for you until then (#2562).** Codex and
Antigravity list skills from `.agents/skills/`. A skill in `.yidam/skills/` was only an MCP prompt.

To turn it on, run both commands and commit what they write:

```bash
yidam migrate scaffold --entry native-skills
```

```bash
yidam regen native-skills
```

Each skill with `status: built` gets a small `SKILL.md` that points at your file. Keep editing the
file in `.yidam/skills/`. `yidam regen` updates, renames and removes the entries.

A skill you already keep in `.agents/skills/` is never overwritten. If one has the same name, the
table in `.agents/skills/README.md` says `conflict`, and you rename one of the two.

**Update every clone's `yidam` first.** An older one does not know the block, and its
`yidam regen --check` fails on it. That includes the version your CI installs.

[Built skills in an agent's own list](cli-reference.md#built-skills-in-an-agents-own-list) covers
adding, replacing and turning off.

### Optional hooks can stop two mistakes before an agent makes them

**These are off until you ask for them, and a re-vendor adds none (#2555).** There are three:

- One refuses an agent's edit under `.yidam/.vendor/`, which the next re-vendor would discard.
- One refuses a `git commit` whose subject is outside the vocabulary, before the commit is made.
- One reports what `yidam lint` says of a corpus file just after an agent edits it.

The first two install together. For Claude Code:

```bash
yidam migrate scaffold --entry claude-guard-hooks
```

Codex and Antigravity have their own entries, and so does the lint report.
[Hooks around a tool call](cli-reference.md#hooks-around-a-tool-call) lists all six.

**These entries edit a hooks file you already have.** They add to it and keep the rest. If it
already declares hooks for the same event, nothing is written. The message prints what to add.

A hook that cannot run lets the call through and says so. So a clone without `yidam` still works.

### `yidam gates run` is the whole gate, from any CI

**`yidam gates run` runs every gate yidam gives a derived repository (#2542).** It runs
`private-paths`, `graph-check`, `lint` and `regen`, and names each one that failed. It needs git
history and `yidam`, and no GitHub.
[The reference](cli-reference.md#the-gates-from-any-ci) says what a CI on another forge must provide.
Yidam still ships a workflow for GitHub alone.

**The scaffold's `ci.yml` calls it, one step per gate.** The steps keep their names and their
verdicts. They are inside the `YIDAM:CI` region, so
`mise run yidam-vendor-update` changes them. No required check is renamed.

What to do depends on your repository:

- **Your README carries a `yidam gates` block.** It quotes the old commands, so it is stale after the
  re-vendor. Run `mise run regen` and commit the result, or `yidam regen --check` fails.
- **Your `ci.yml` has no `YIDAM:CI` markers, or you keep the old steps.** Nothing breaks. The old
  commands still work, and `yidam doctor` still counts them as gates. To take the new steps, run
  `yidam migrate scaffold`, then re-vendor.
- **You edited a step inside the markers.** The re-vendor replaces it, as it always has. Move it to a
  job of your own first.
- **You have no `ci.yml`.** The block no longer says that nothing gates a push. It lists what
  `yidam gates run` runs. Run `mise run regen`.

**`mise run graph-lint-gate` now runs `yidam gates run lint`.** It needs the `yidam` your new pin
names. An older one refuses the command, so run `mise run yidam-build` or `mise install` after the
re-vendor. The commits it reads are the same.

**Your `mise.toml` is yours, so its `ci` task does not change.** It still runs three gates by name. Put
`yidam gates run --private` in their place to have each new gate reach it.

### A corpus that declares a private path can no longer be exported or served to others

**This breaks a corpus that lists a path in `.yidam/private-paths` and publishes today (#2541).**
Before, only `yidam vault push` and the release workflow read that file. `yidam export` wrote the
private text into its output and exited 0.

These commands now refuse when a declared path covers part of what they read. Each refusal names the
path, and nothing is written:

- `yidam export`, in every format, and `yidam bundle`
- `yidam index push`, with `--dry-run` too
- `yidam serve --mcp --http` on any address off loopback, or with `--oauth`
- `yidam cluster pin`, `step`, `gather` and `land`, for any declared path that git tracks

**An export for your own use refuses too**, such as a local SQLite file. There is no flag to
override it.

**What to do.** Keep two repositories, and have the private one depend on the public one. Publish
from the public one. See [Two audiences are two repositories](sharing-derivations.md#two-audiences-are-two-repositories).
If a path no longer needs protecting, remove its line.

**Check the file itself.** These commands also refuse a line they cannot apply, such as `../x`,
`/x`, `x/*` or `x # why`. Write one path per line, relative to the repository root.

A corpus with no `.yidam/private-paths`, or an empty one, sees no change. Neither does one whose
declared paths hold nothing yet. `yidam serve` over stdio or on loopback still answers in full.
`yidam vault push` and the release gate read it more strictly too (#2666).

A bundle you published earlier is not recalled. If one was exported from such a corpus, it carries
the private text.

### `lint` and `graph-check` findings show on the pull request

**`yidam lint` and `yidam graph-check` take `--format github` and `--format sarif` (#2540).** The
first annotates the file each finding is about. The second writes a SARIF 2.1.0 file.
[The reference](cli-reference.md#findings-on-a-pull-request) says what each finding becomes.

**The scaffold's `ci.yml` asks for the annotations.** Its `graph-check` and `lint` steps pass
`--format github`. The job log is one line per finding now, and no exit code changed. The
`yidam gates run` note (#2542) says how to take those steps.

**If you run a gate in a job of your own,** nothing rewrites it. Add `--format github` to its
`yidam lint` or `yidam graph-check` line. The `yidam` it installs must be this release or newer.

Add nothing for SARIF unless your repository has GitHub code scanning. That upload is a job you
write yourself, and the reference shows the steps.

`release.yml` also runs `yidam graph-check`. It is unchanged, since a tag has no pull request.

### The plugin has a skill for answering somebody outside the corpus

The plugin ships `answering-from-a-corpus`, and `yidam serve` offers it as a prompt (#2309). It fires
before an answer is sent to a customer or another team. It reads each claim's standing first.

Plugin users get it at version 0.5.4. Run `claude plugin update yidam@yidam`.

### `yidam record --node <id>` lists the calls that reached a node

**After you withdraw or revise a node, ask which recorded calls returned it or asked for it (#2303).**
Each comes with its time, the commit served, the tool and the outcome. It needs the record that
`[serve] record = true` keeps, and searches the file already there, older lines included.

**The list is a lower bound, and says so.** Some calls may have returned the node and cannot be
matched. A `claims` with no filter is one. Those are counted by tool.
[The reference](cli-reference.md#serving-the-domain-computer) has the rest.

Nothing new is recorded, and what `yidam record --fold` commits does not change.

### There is a Windows build, for Claude Desktop and the command line

**Nothing to do unless you use Windows (#1673).** Each release now carries an `.mcpb` bundle and a `.zip`
for x86-64 Windows. Both hold the keyword build, so `retrieve` there matches words only. See
[Installing on Windows](installation.md#windows) for the files, and for what does not work there.

**On every system, a path you declare must use `/`.** A backslash, or a drive such as `C:`, is now an error
in these places:

- a capability's `reads`, `writes` and `stamps_input_commit`
- a pinned `file` location in the catalog, and a table's
- a source pack's `transforms/` and `fixtures/` paths
- a `file:` vault URL inside the repository

On macOS and Linux such a path named nothing. On Windows it could name a place outside the corpus. Write
`/` instead. `.yidam/private-paths` has the same rule, and the `vault push` note (#2666) covers it.

If you built `yidam` for Windows yourself, two things changed:

- Node ids and finding paths now use `/`. Before, `lint` failed on every corpus. If you committed a
  `lint-baseline.yml` written on Windows, run `yidam lint --bless` again.
- The vault cache is now `%LOCALAPPDATA%\yidam\vault` when no other variable names one. `HOME` was used
  before. Set `YIDAM_CACHE_DIR` to keep the old place.
