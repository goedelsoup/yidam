# Upgrade notes, 0.35 to 0.39

*The notes of the releases from `cli/v0.35` to `cli/v0.39`.*

[Upgrade notes](upgrading.md) holds the newest releases and lists every older page.

**A note's commands date from its release.** Read
[what to set first](upgrading.md) before you run one from this page.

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

## cli/v0.35.0

### A seat you run yourself says what its `Config` hash covers

**`electors.md` gains an optional `Covers` column (#2610).** It says in words what the seat's
`Config` hash covers, such as *the system prompt and the tool list*. A seat that `yidam dispatch`
runs leaves it blank. Its declaration already fixes what the hash covers.

**An agent seat you run yourself now reads as `unrecorded` until it fills in `Covers`.** Before,
two such seats with different hashes read as `distinct-seats`. Two people can hash one setup
differently, so that answer was not safe. Nothing changes for these seats:

- a human seat
- a seat whose branch carries `.yidam/sangha/dispatch/<name>.toml` at the tip that was read
- seats with the same `Model`, `Version` and `Config`, which still read as `shared-configuration`
- a seat that leaves `Model`, `Version` or `Config` blank, which was already `unrecorded`

**A settled resolution can gain a finding.** `resolution-independence-mismatch` reports one that
states `distinct-seats` over such a seat. The finding is Info, so it does not gate. The registry is
read at the tips the record names, so adding `Covers` today does not clear it. Change the
record's `independence:` to `unrecorded`, or leave the finding. A record that states no value is no
longer asked to write `distinct-seats` over such a seat.

**To adopt it,** add the column to your registry after `Config`, and fill it in on each seat's own
branch. Columns are found by their header, so a registry without it still parses. An older `yidam`
ignores the column. If your registry already has a `Covers` column of its own, rename that one.

**`PROTOCOL.md` answers two more questions (#2608, #2609).** Your copy was installed once, so add
these by hand. The first goes at the end of step 4, and the second under "What binds, and what does
not":

```markdown
   **Where the positions together entail an important claim that none of them states, you may open
   a `ma/*` position carrying it**, as `[inference]`, for a later resolution to settle. This is
   permitted, not required: recording it as an open question under `What remains open` is enough.
```

```markdown
- **A later conflict with an abstainer's un-adopted position is an ordinary tension.** When a later
  resolution reads that position, the conflict becomes an open-question node or a new synthesis
  like any other.
```

### `yidam lint --resolve` merges a lint baseline left in conflict

**Two branches that each bless a finding no longer cost one of them its clock (#2607).**
Run `yidam lint --resolve` during the merge, once every other file is resolved and added. It keeps both
sides' entries, each with its own `since` and `note`. It stages nothing.
[Troubleshooting](troubleshooting.md#a-merge-conflicts-in-the-lint-baseline) shows the steps.

**Stop taking one side and running `yidam lint --bless`.** That restarted the other side's `since` and
dropped its notes. A merge you resolved that way keeps the later `since`, and nothing here repairs it.

**The error on a conflicted baseline now names this command.** It was a YAML parse error before.

### `neighbors` lists what rests on a node

**`yidam neighbors` takes `--in`, `--out` and a repeatable `--rel <relationship>` (#2543).** They
apply at every hop. `yidam neighbors <node> --in --rel supported-by --depth 5` is the dependents of
a node. [The reference](cli-reference.md#what-rests-on-a-node) says how an unknown name is reported.

Without a new flag the output is unchanged. Do nothing unless you want the filter.

### `yidam serve --lsp` offers quick fixes

**The language server now answers `textDocument/codeAction` (#2539).** It offers the edits
`yidam lint --fix` makes, one finding at a time. Your editor applies them, and the server writes no file.

Five of the six checks it covers read Markdown. If your Neovim or Helix configuration starts yidam only for
YAML, add Markdown to it. [Editor setup](editor-setup.md#neovim) has the new configuration.

If you fix a finding your baseline lists, the gate fails until you remove that entry.

The web editor does not show quick fixes yet.

**A line citation is now checked against the unsaved text of the file it cites.** Before, a link
with `../` in it was checked against the saved file.

### `yidam lint --fix` makes the repairs that leave no choice

**`yidam lint --fix` edits files for six checks (#2539).** They are the three line-citation checks,
`property-type`, `broken-prose-link` and `catalog-pin-abbreviated`. Each repairs only a finding with
exactly one correct edit. Run `yidam lint --fix --dry-run` first to read the diff.
[The reference](cli-reference.md#checks-and-gates) says when each applies.

**It never writes `.yidam/lint-baseline.yml`.** If it repairs a finding your baseline lists, the gate
fails until you remove that entry. `--fix` names each one.

**A finding in `lint --format json` may now carry `fix`.** It is a new field, and `format_version` is
still `"1"`. Each edit says which file and range to replace, what is there now, and what to write.
Do nothing unless you want to read it.

### The VS Code extension offers quick fixes

**The extension now offers the repairs `yidam lint --fix` makes (#2539).** It offers them one finding at
a time, with the titles the language server uses. VS Code applies the edit, and you save the file.

You need extension 0.5.0 or later, and `yidam` 0.35.0 or later. With an older `yidam`, the
extension offers nothing and reports no error.

If a line has changed since the last lint, it is offered nothing. Save the file to lint it again.

### `yidam regen --resolve` settles a merge conflict inside a REGEN block

**Two branches that each add a node no longer need a hand-edited index (#2538).**
Run `yidam regen --resolve` during the merge. It regenerates each block in conflict and leaves
every other conflict as it was. It stages nothing.
[Troubleshooting](troubleshooting.md#a-merge-conflicts-inside-a-regen-block) shows the steps.

**Your `AGENTS.md` does not name it yet.** That file is installed once, so add this to its gate
section by hand:

```markdown
**A merge conflict inside a REGEN block** is right on neither side. Resolve and `git add` any
conflicted node first, then run `yidam regen --resolve`: it regenerates those blocks and lists
every conflict it left for you. It stages nothing.
```

**A practice block refreshed during a merge now reads both parents.** It read HEAD alone, so it
could be stale in the commit that carried it.

### A proposal is reviewed with `propose list` and `propose accept`

**`yidam propose list` shows every open `propose/*` branch (#2537).** It gives each draft's verb and
files, and says whether the branch still holds the commit it was drafted from.

**`yidam propose accept <commit>...` takes the drafts you name and runs the gate.** A conflict or a
new failure takes none of them, and your branch stays where it was.
[The reference](cli-reference.md#reviewing-what-propose-drafted) has each case.

**Deleting a proposal branch does not refuse a draft.** It comes back at the next `HEAD`.
To refuse one for good, name it under `declines:` in a decision record:

```yaml
declines:
  - node: .yidam/corpus/concept/low-flow.yml
    finding: orphan-in
```

Class changes are declined as before. An entry under `declines:` that cannot be read is now always
reported. Before, only a corpus that sets `[propose] revise_class_after` saw it.

In `propose` JSON, `withheld` now lists declined findings beside declined class changes.
An older binary ignores a `node:` entry, and drafts the finding again.
Do nothing if you do not use `propose`.

### A norm can list what its rule reads

**A role may name a `reads` property under `[norms]` (#2511).** A norm then lists there the role
properties its `judges` module or `measures` script reads. A class that leaves one unbound is no
longer judged or measured by that norm. The norm is `partial`, and the `unbound-term` gap names it.

A norm that lists nothing is evaluated as before, so nothing is owed. To use it, add
`reads = "reads"` to `role.toml` and declare the property on the norm's class. Then write
`reads: [decision]` on the norm. An older CLI refuses a `role.toml` that has the key, so upgrade
every reader of the role first. [RFC-0079 §4](rfcs/0079-rules-read-another-corpus-through-a-role.md#4-translating-selects)
says what a list covers.

### A link may carry a qualifier its class declares

**An edge in a class file may hold `qualifiers:`, and `yidam query` filters a hop on one (#2496).**
Each entry is a `name` and a closed list of string `values`. A link then writes the key beside
`relationship`, such as `status: pending`. The query is `agency -permits[status=pending]-> site`.
[Class files](configuration.md) says how to declare one.
[Filtering a hop](cli-reference.md#filtering-a-hop) says how to ask.

**Two new checks are errors and gate.** They are `edge-qualifier-invalid` and `edge-qualifier-value`.
Neither can fire until a class writes `qualifiers:`. `edge-key-undeclared` is still a warning, and it
now skips a key that a class declares.

**Run `yidam schema` after declaring one.** Your editor underlines the new key until you do.

**An older `yidam` ignores the declaration.** Its `lint` warns `edge-key-undeclared` on each link that
carries the key, and does not gate. Its `query` refuses the filtered hop as `parse`. Move every
checkout and CI pin to this release before you rely on the two checks.

The SDKs, the exports and the MCP tools do not carry link qualifiers yet. Do nothing unless you want
to declare one.

### A quoted number is no longer read into a number field

**A setting that wants a number now refuses a quoted one, such as `"7"` (#2474).**
The YAML parser moved to `serde-saphyr` 3.1.0, which reads quoted text as text.
Releases cli/v0.32.0 to cli/v0.34.0 read the quoted number.
Earlier releases refused it, as this one does.

To fix a refused file, remove the quotes. The error names the line and the column.
A property value does not change: a quoted number there was always text.

Both parser versions were compared over 23,653 tracked documents in 23 repositories.
Every document read to the same tree and was written back to the same bytes.

### `yidam cycle settle` records an act a round tried, kept or undone

**An undone round no longer leaves no trace (#2421).** `yidam cycle settle` records one act, what it
did to the gates, and why. `yidam cycle acts` lists them. The plugin's `running-a-round` skill now
calls both.

**The record is a branch named `yidam/acts`.** It appears the first time an act is settled. It shares
no history with yours, and no report counts it.

**Nothing pushes it.** Run `git push origin yidam/acts` to keep it past the checkout.
[The reference](cli-reference.md#the-ledger-keeps-what-a-round-tried) says what is stored, and how
two machines' ledgers join.

**A branch named exactly `yidam` blocks it.** Git cannot hold both names. Rename yours first.

### Open questions in class files are listed, aged and closed

**Your count of open questions may rise.** `propose` can record a question in a class file, and
`yidam open-questions` and the `questions` clock of `yidam due` read only nodes. Both now read class
files too. No question is new: each was already in a file. If the clock turns due, a question there
is older than your `[due] questions_after`.

`yidam open-questions` writes its list into the root `README.md`. If a class file holds a question,
`yidam regen --check` fails until you run `yidam regen`.

In JSON, `class_questions` is new and `open_questions` is unchanged. `yidam status` and the MCP
`open_questions` tool still count nodes only.

**`propose` now drafts a `close:` for these.** It does so once the finding is gone, as it already did
on nodes. [The reference](cli-reference.md#a-question-in-a-class-file) says when.

**`findings-malformed` now reads class files.** It is an error, so a `yidam:` block there that does
not read as findings fails `yidam lint`. Repair the block, or remove it.

`propose` no longer drafts a question onto a file whose `yidam:` block does not read. The draft
replaced the block, and lost every record in it.

### `propose` can ask about a gap callers keep hitting

**A new key, `[propose] open_gap_after`, licenses it (#1909).** It is a number of recorded calls.
Past it, `yidam propose` drafts an `open:` question for a class with no instance, or a relationship
no instance authors. The question goes in the class file, marked as raised from usage.

Unset, nothing is drafted. To use it, set `[serve] record` and run `yidam record --fold`, since only
the committed counts are read. [The reference](cli-reference.md#a-question-raised-from-usage) says
what is skipped and how to decline one.

In `propose` JSON, `open_gap_after` is new. The MCP tool's answer has no new field.
An older binary refuses a configuration key it does not know. Upgrade every reader before you set it.

### A server other machines reach can take proposals

**`yidam serve --mcp --http --drafts` offers `propose` off loopback (#429).** The server holds no git key.
It leaves each proposal in your vault as a draft. A scheduled sweep lands it on `propose/<head>`, or
refuses it and records why.

**Nothing changes until you pass `--drafts`.** Without it `[serve] act` is still refused off loopback.
The flag needs `--oauth`, `--vault-url` and a caller mapped in `[serve.oauth.authors]`.
Each draft commits as that person. `doubt` stays on local servers.

- **To land drafts**, run `yidam cluster land --drafts`, or schedule it with
  `yidam cluster workflow --sweep "*/5 * * * *"`. On S3 the sweep needs to list the bucket under `drafts/`.
- **To see what became of one**, call `propose` with `draft` set to the id it answered with.
- **If you call `cluster land` with neither flag**, it now refuses. It takes `--step-output` or `--drafts`.

[Cluster runs](cluster-runs.md#land-what-a-server-drafted) has the permissions and an example overlay.

**The MCP contract is 0.63.0.** Two more things in it affect a client you already run:

- **`propose` takes `draft`.** On a server that drafts, its answer carries a `draft` field, and `written` is null.
  A client must not read `branch` there as a branch that exists.
- **`query`, `pack` and `estimate` take a filter on a hop**, as `yidam query` does.
  They refused one with the code `parse` before.

### `serve --bundle` takes the bundle a landing names

The cluster guide said to serve a landing's `next.bundle`. That bundle is a git bundle, and the
server could read only a `.yiz`. It failed with "invalid gzip header". It now reads both.

A git bundle brings the corpus's own config. The server applies `[serve] tools` and the rest of it, and
withholds `act` unless you pass `--drafts`.
