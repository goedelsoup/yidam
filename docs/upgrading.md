# Upgrade notes

*What changes when you move to a new release, where a version number cannot say it.*

Most releases need nothing here. Semver carries compatibility, `--generate-notes` carries the
list of what changed, and the four layers in [versioning](versioning.md) carry which of them
moved. What none of those can carry is the sentence a person needs before upgrading: **your
working setup will behave differently, and here is the repair.**

A change belongs here when a configuration that works today stops working, or starts
working differently, without the person having changed it. A new feature does not; a bug fix
usually does not; a fix that makes a previously-quiet misconfiguration loud does.

**A note's commands date from its release.** A `YIDAM_REF` older than your pin moves you back. A
task vendored before `cli/v0.37.0` says nothing when it does. A pin older than `cli/v0.19.0` takes unreleased `main` from a bare
`mise run yidam-vendor-update`. In either case, set `YIDAM_REF` to the newest `cli/v*` tag.

## How this reaches a release

A note is written as its own file in [`.changes/upgrading/`](https://github.com/goedelsoup/yidam/tree/main/.changes/upgrading).
The version it ships in is unknown until the release is cut. Name the file `<issue>-<slug>.md` and
open it with the note's `### ` heading.

Notes do not go in this file directly. Each one used to be added at the same line, so two open
pull requests always conflicted.

When a tag is chosen, `mise run file-upgrade-notes <tag>` moves every staged note under
`## <tag>` here. Newest issue comes first. At release time, `.github/workflows/release.yml`
prepends that section to the generated notes. The note then appears in the release itself.

`release.sh` **refuses a tag while a note is still staged.** An unfiled note fails silently in
two ways. It is dropped from the release being cut, or it lands in a later release. The repair
is to run the filing task and commit.

<!-- file-upgrade-notes: new release sections go below this line -->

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

## cli/v0.34.0

### Input from other people is held to a size

**yidam now limits a dependency bundle, a fetched document, a PDF and a request body (#2544).**
Each had no limit, so a small hostile input could fill memory or disk, or never finish.
The [threat model](threat-model.md#limits) lists every limit.

**What changes for you: a source larger than 1 GiB is refused until you raise the limit.**
Set `YIDAM_FETCH_MAX_BYTES` to the number of bytes to allow, where `catalog fetch` runs.
The pages of a paged source may hold a quarter of that together.

**A bundle that unpacks to more than 1 GiB is refused, with no setting to raise it.**
A request body past 1 MiB gets `413` from `serve --http`.
A PDF that takes more than 120 seconds to read is reported as not read.

`serve --bundle` now ignores a `config.toml` in the bundle. `yidam bundle` never wrote one.

### `yidam migrate scaffold` reads comments in `.vscode/mcp.json`

**`--entry vscode-mcp` accepts comments and trailing commas (#2574).** VS Code allows both. A file
that registers `yidam` now counts as in place. It was refused before, which stopped the migration.

A file that cannot be read is refused with the parse error. The file is never edited.

### `yidam migrate scaffold` can wire Codex's session hooks

**`--entry codex-hooks` writes `.codex/hooks.json` (#2561).** A Codex session is then handed the
brief, and you are told what each turn moved. See [the hooks](cli-reference.md#the-hooks-hand-a-session-the-loop).

Nothing changes unless you ask for it. To add it:

```bash
yidam migrate scaffold --entry codex-hooks
```

A `.codex/hooks.json` of your own is not edited; the command prints what to add. Trust the project
in Codex, then review the hooks in `/hooks`. Until you do, Codex skips them.

`AGENTS.md` now names both hook files. A re-vendor does not rewrite your copy of that paragraph.

### `yidam migrate scaffold` can register the MCP server for Codex

**`--entry codex-mcp` writes `.codex/config.toml` (#2560).** Codex then starts the server from your
`.yidam/bin/` pin. See [Codex](mcp-server.md#codex).

Nothing changes unless you ask for it. To add it:

```bash
yidam migrate scaffold --entry codex-mcp
```

A `.codex/config.toml` of your own is not edited; the command prints the table to add. Trust the
project in Codex before you expect the server.

If you copied the old snippet with `command = "yidam"`, it skips the pin. `yidam doctor` now warns
about it. The server's startup banner also names the binary it runs.

### The yidam plugin installs into ChatGPT and Codex

**`yidam/plugin/` is now a Codex plugin too (#2559).** It carries the same skills and MCP
server, from a marketplace at the repository root. See [the plugin's README][codex-plugin].

Nothing changes unless you install it. It runs `YIDAM_BIN` or `yidam` on `PATH`, never a
binary from the folder you open, and wires no hook.

[codex-plugin]: https://github.com/goedelsoup/yidam/blob/main/yidam/plugin/README.md#chatgpt-and-codex

### `yidam migrate scaffold` can wire Antigravity's session-start hook

**`--entry antigravity-hooks` writes `.agents/hooks.json` (#2554).** A new Antigravity
conversation is then handed the brief. See [the hooks](cli-reference.md#the-hooks-hand-a-session-the-loop).

Nothing changes unless you ask for it. To add it:

```bash
yidam migrate scaffold --entry antigravity-hooks
```

A `.agents/hooks.json` of your own is not edited; the command prints what to add. Antigravity runs
hooks only once you trust the folder. Pin a release that takes `--harness` in `.yidam/bin`. An
older binary there makes the hook answer `{}`, and the session gets no brief.

### The yidam plugin installs into Antigravity

**`yidam/plugin/` is now an Antigravity plugin too (#2553).** It carries the same skills and MCP
server, and hands a new conversation the brief. See [the plugin's README][antigravity-plugin].

Nothing changes unless you install it. It runs `YIDAM_BIN` or `yidam` on `PATH`. It never runs
a binary from the folder you open. A repository with its own Antigravity hook keeps it, and gets
one brief.

[antigravity-plugin]: https://github.com/goedelsoup/yidam/blob/main/yidam/plugin/README.md#antigravity

### `doctor` reports a migration that stopped partway

**`yidam doctor` has a `migration` check (#2550).** It fails on a record in `.yidam/migrations/`
that is marked `unfinished: true`, or that does not parse. The remedy says how to undo the run.

`yidam migrate` already refuses beside such a record. A CI job that runs `doctor` now fails there
too. Do nothing where every migration finished.

### `yidam hook` answers Antigravity as well as Claude Code

**`yidam hook` takes `--harness antigravity` (#2231).** `session-start` then prints the brief in
the JSON form Antigravity reads. `stop` prints `{}` there, and the next session's brief reports
what moved. See [the hooks](cli-reference.md#the-hooks-hand-a-session-the-loop).

Do nothing for Claude Code. The command in `.claude/settings.json` needs no flag, and its output is
the same. For Antigravity, `yidam migrate scaffold --entry antigravity-hooks` writes one.

A hook no longer reads a corpus above the git repository it was started for. A repository checked
out inside a corpus, and not one itself, now gets no brief.

### The server now owns the plugin launcher's checks

`yidam serve --mcp` refuses a directory that is not a corpus. Its refusal names `YIDAM_ROOT` when that variable chose the directory. The server also reads `YIDAM_SERVE_TOOLS` as `--tools`, so every MCP client can limit the served tools. The plugin's `serve.sh` finds the binary and still passes that variable as `--tools`. A client that starts the server in a non-corpus project now sees the refusal from the server. Disable the server for that project, or remove it from the client's configuration there.

### `yidam fit` says what was asked for and is not modeled

**`yidam fit` ends with a new section, read from the record `[serve] record` keeps (#2135, RFC-0095).**
It lists what callers asked for more than once and did not find.
Each row names its questions, by tool and digest.
A corpus that keeps no record is told that nothing is known.
[`fit`](cli-reference.md#measuring-the-corpus) describes the four lists.

**If your corpus sets `[serve] record`, each line now also says why an answer was empty.**
The new keys are `reason`, `class`, `relationship` and `words`.
A reader that rejects unknown keys must accept them.
`class` and `relationship` only ever hold names your corpus already has.
`words` stays null unless you set the key below.

**Your next `yidam record --fold` commits more than the last one did.**
`.yidam/consumption.json` gains those reasons, with keyed digests of the questions behind them.
It never holds a caller's words.

**Committed question digests are now keyed (#2552).**
A plain digest let anyone with the repository check a guessed question.
The first fold makes a secret at `.yidam/record/question.key`.
Keep that file: without it, a repeat question gets a new id and a new count.
Delete `calls.jsonl` if you need the space, and not the whole directory.
The same question served from two machines counts as two, unless you copy the secret.
Your next fold also keys the plain digests an older one committed.
Plain digests already in your git history stay there.
[The question secret](configuration.md#the-question-secret) has the details.

**Upgrade every machine that folds or runs `yidam record`.**
An older binary refuses `.yidam/consumption.json` once this release has counted a call into it.
Before that, an older binary that folds still commits plain digests.

**`[serve] record_words = true` keeps the words your corpus had no name for.**
It is off by default, because those words are your callers' own.
They stay in the gitignored `.yidam/record/calls.jsonl`.
[`record_words`](configuration.md#serve-record_words) says what is kept before you turn it on.
An older binary refuses a `config.toml` that holds this key.

### `propose` can draft a change to a class

**`yidam propose` now drafts `revise:` commits that add a declaration to a class (#2134, RFC-0096).**
It drafts a relationship to declare, a set to close with `values:`, or `edge_policy: characteristic`.
It does so only under a new key, [`[propose] revise_class_after`](configuration.md#propose-revise_class_after).

**What changes for you: nothing is drafted until you declare the key.**
`yidam fit` prints one new list, of sets a description holds and `values:` does not.
A consumer of `propose` JSON sees two new fields, `withheld` and `revise_class_after`.
Its `verb` can now be `revise`.
The MCP contract is 0.62.0.

**To decline a draft, name it under `declines:` in a decision record.**
`propose` does not draft it again, and lists it with that record.

**Declare the key only once every reader has this release.**
An older binary refuses a `config.toml` that holds a key it does not know.

The Claude Code plugin gains a skill, `revising-a-class`, that runs the whole dialogue.

**`propose` no longer drops a finding when two of its commits touch one file.**
Each commit was drafted from the file on disk, so the later one took the earlier one's record out.
Now each starts from what the commit before it left.
This affects any corpus where two checks gate on one node, with or without the new key.
**If you merged such a branch, run `yidam propose` again:** it drafts whatever is still failing and unrecorded.

### `migrate` moves a property or an edge to another class

**`yidam migrate move-property` and `yidam migrate move-edge` (#2133).** Each moves the
declaration. Each value or link then goes to the instance of the new class its owner is linked with.

```sh
yidam migrate --dry-run move-property scene lineage band --assign birmingham=napalm-death
```

An owner linked with none, or with several, is refused until `--assign` names one. `--keep` leaves
those values and the declaration where they were, and lists the values.

### `migrate` promotes a list to a class, and names a decision

**`yidam migrate promote` (#2133).** It turns each entry of a list property into a node. The
list then goes from every instance and from the class. Each new node links back to its owner.

```sh
yidam migrate --dry-run promote model parameters parameter --name-from symbol --cites source
```

An entry with nothing to be named by is refused, with its line.
[RFC-0093](rfcs/0093-a-restructuring-is-one-command.md) has the argument.

**Every class change now writes a decision record too.** This covers `class`, `property`,
`retype`, `value` and `edge` as well. Without `--decision`, a draft appears in
`.yidam/decisions/`. Its rationale is marked `[open]`, and it is yours to write.

- **If you have written the decision**, pass its id: `yidam migrate --decision <id> class …`.
- **If a script commits `.yidam/corpus/` and `.yidam/migrations/` by path**, add
  `.yidam/decisions/`.

### `migrate` removes a property or an edge

**`yidam migrate remove-property` and `yidam migrate remove-edge` (#2133).** Each deletes the
declaration, and every value or link under it.

```sh
yidam migrate --dry-run remove-property criterion decidable
```

The dry run prints what it would delete. The migration record keeps its
source text under `removed:`.

**No `migrate` record is written over.** A second run of one migration writes its own record and
decision, ending `-2`.

**`migrate` refuses to run after one that stopped partway.** The refusal names the record marked
`unfinished: true` and says how to undo it. A record in `.yidam/migrations/` that does not parse is
refused too: repair it, or restore it from git.

### `migrate` splits, merges and retires a class

**`yidam migrate split`, `yidam migrate merge` and `yidam migrate retire` (#2133).** An instance that
changes class moves to its new directory, keeps its age, and every link to it is respelled.

```sh
yidam migrate --dry-run split reach canyon lower-canyon
yidam migrate --dry-run merge canyon reach
yidam migrate --dry-run retire canyon
```

A merge or a retire keeps the source text of each deleted declaration in the migration record,
under `removed:`.

### `due` gains a tenth clock, for an ontology nobody has reviewed

**`yidam due` now reads an `ontology` clock, declared as `[due] ontology_after` (#2132, RFC-0094).**
It counts the corpus commits since the last recorded review of the ontology.
A decision record marked `reviews: ontology` is that review, whether or not a class changed.
Editing a class file does not discharge the clock.
[`ontology_after`](configuration.md#due-ontology_after) has the rules.

**What changes for you: one more row, and nothing is owed until you declare the key.**
The new row reads `undeclared`, and `due` counts one more clock with no interval.
A consumer that counted the clocks in `due` or `cycle` JSON now sees ten.
`yidam cluster admit` never admits a run on this clock, because no run reviews an ontology.

**Declare the key only once every reader has this release.**
An older binary refuses a `config.toml` that holds a key it does not know.

## cli/v0.33.0

### Three old environment variable names are no longer read

The cli/v0.32.0 release renamed three variables and read the old names with a warning.
The cli/v0.33.0 release stops reading them, and ignores them without a warning.
Set `YIDAM_CACHE_DIR` where you set `YIDAM_VAULT_CACHE`.
Set `YIDAM_ROOT` where you set `YIDAM_EDIT_ROOT` for the web editor.
An elector reads its seat's digest from `YIDAM_CONFIG_DIGEST`.
`YIDAM_CONFIG` is no longer set on an elector's process.
Change any elector that reads it.
A `pass_env` entry of `YIDAM_VAULT_CACHE` no longer hands on `YIDAM_CACHE_DIR`.
Declare `YIDAM_CACHE_DIR` instead.

### The hyphenated `index-*` and `catalog-*` commands are removed

`yidam index-build`, `index-push`, `index-verify` and `index-status` are gone.
So are `catalog-audit`, `catalog-fetch`, `catalog-extract` and `catalog-profile`.
They ran as hidden aliases for one release, and now clap refuses them as unknown commands.
Use `yidam index build`, `index push`, `index verify` and `index status`.
Use `yidam catalog audit`, `catalog fetch`, `catalog extract` and `catalog profile`.
Move any CI step, mise task or script that still spells the hyphenated name.
An `.github/workflows/index.yml` installed before `cli/v0.32.0` still runs `yidam index-build`.
A re-vendor does not rewrite that file.
Replace that line with `yidam index build`.
REGEN block names and the built-in cluster step names keep their hyphens.
The MCP contract is 0.61.0, because the `retrieve` notes now spell the new commands.

### `yidam lint` warns on an edge key outside the edge shape

An edge may carry `target`, `relationship`, `note`, `claim_tag` and `source`.
Any other key used to pass every check.
`yidam lint` now reports it as `edge-key-undeclared`, a warning that does not gate.
No tool ever read such a key.
Remove it, or move what it said into a node of its own.
`yidam graph-check` is unchanged.

### A relationship declared acyclic reaches the warehouse and TextQL exports

**`yidam export --format warehouse` writes the groups a class declares `acyclic:` into `contract.json` (#2381).**
A class table gains `acyclic`, one entry per group the class declares loop-free.
Each names the `relationship`, `direction` and `targets`, and the `groups` it names.
A table that declares none is written as before, and `format_version` stays 1.
No DDL changes.

**Removing `acyclic:` from a group is now refused as breaking.**
Pass `--allow-breaking` to write it to `ddl/<dialect>/breaking/<n>.sql` for review.
Adding it is not compared.

**`--format textql` adds a Loop-free column to Links where the class declares one.**
A recursive query over those link tables terminates.
A page whose class declares none is unchanged.

### `intersect collate --land` commits the table, and a collation is a cluster step

**`intersect collate <name> --land` commits `.yidam/runs/intersect/<name>/record.json` (#2355).**
The record names the template and every seat at its pin, and holds a row per cell.
The `[[derive.records]]` mapping a binding's record uses holds this one too.
One unpinned seat refuses the whole landing, and so does a withheld column or cell.
To land the other columns, take the seat out of the collation file and commit that.
`cluster workflow` adds each collation as a step, with one pod per seat before it.
`cluster step intersect/<name>` takes `--seat` and `--columns` for those pods.
See the Phase 6 amendment to [RFC-0086](rfcs/0086-a-role-is-read-against-many-subjects.md).
Nothing is owed on upgrade.

### `yidam intersect collate` reads one role against many corpora

**`intersect collate <name>` prints one table, a row per norm and a column per seat (#2353).**
A collation is a file under `.yidam/intersections/` with `[template]` and `[[seats]]`.
Each seat names a corpus and gives its own `classes`, `properties` and `relationships`.
Each column is what `intersect run` would say of that seat alone.
A norm a seat cannot be asked is `unaligned` there, and is never counted as zero.
A seat that cannot be read is withheld by name, and the run exits non-zero.
`intersect check` reads every collation beside the bindings.
`intersect run` refuses a collation, and `intersect collate` refuses a binding.
A degree predicate over an unbound relationship now leaves a norm `unaligned`, not `partial`.
See [RFC-0086](rfcs/0086-a-role-is-read-against-many-subjects.md).
Nothing is owed on upgrade.

### A gather may hop and count across peers

**A gather's query may now hop over a relationship, and count it with `#rel` or `#^rel`** (#2352).
A `[peers.<name>]` table may be written the way a binding's layer is.
A class may map to a list, and `properties` may be nested per pair of classes.
`relationships` binds a local relationship to the peer's, with `direction = "same"` or `"reversed"`.
See [`gather`](cli-reference.md#gather-cites-its-peers-and-merges-nothing).

**Every gather spec that ran before runs to the same report.** No file needs to change.

**A peer that does not bind a relationship the query names is `unaligned`.**
So is a peer where a class the query lands on has no `answer` or `key` bound.
A peer that cannot be asked every class combination is `unaligned` too, rather than asked a part.

**A cluster's ask record gains an `also` field for a peer asked several queries.**
It is written only for such a peer.
An asker from an older release drops it, and its record is refused rather than half-read.

### `doctor --remote` names the key exchange each S3 vault negotiates

`yidam doctor --remote` adds one check, `vault-kx`. It opens a TLS handshake to each `s3://` vault.
It reports the group negotiated: `X25519MLKEM768` is the hybrid, and `X25519` is a classical fallback.
It is always `ok`, so no exit code changes and `--strict` is unaffected.
Without `--remote` the check reads `skip`, and `doctor` still makes no network call.

### Outbound connections offer a post-quantum key exchange

**Every connection yidam opens now offers `X25519MLKEM768` first** (#2213).
It is a hybrid of ML-KEM-768 and X25519, as RFC 10024 defines it.
A recorded session then stays private even against a future quantum computer.
S3, STS and S3 Vectors already accept it.

**A server without it still connects.** It picks X25519, as before.
`api.github.com` is one such server, and the GitHub App path works unchanged.

**The first message of each connection grows by about 1.2 kB.**
A middlebox that mishandles a split `ClientHello` would show as a connection failure.
There is nothing to configure, and nothing to turn off.

## cli/v0.32.0

### Every MCP tool error begins with a code from the contract's `refusals` map

The contract has a new top-level `refusals` map, from each code to what it means.
Every tool error's text begins with one of its codes and a colon.

These refusals were free text and now carry a code:

- An unknown tool name begins `unknown-tool:`. It began `unknown tool:`.
- `neighbors` on a dependency's node begins `crosses-corpus:`.
- `licensed_edges` on a class it cannot find begins `unknown-class:`, and on one it cannot parse `class-unreadable:`.
- `search_sources` and `resolve_source` failures begin `source-failed:`.
- Under the OpenAI profile, `fetch` of an unknown notice begins `unknown-node:`.

A client matching on `unknown tool` must match `unknown-tool:`.
The MCP contract is 0.56.0.

### MCP `list_nodes` answers a page, with descriptions cut to their first paragraph

`list_nodes` returns at most 50 nodes unless `limit` says otherwise.
`offset` skips that many matching nodes, in corpus order.
The answer adds `returned`, `total` and `next_offset`, which is null on the last page.

Each description is now its first paragraph, folded to one line.
Pass `descriptions: "whole"` for the description as written, or read the node with `get_node`.

A client that read every node in one call must now page with `next_offset`.
A `limit` of at least `total` also returns every node.
The `yidam://corpus/<class>` resource is unchanged and still lists every node in full.
The MCP contract is 0.55.0.

### MCP refusals of an argument or a node id say how to recover

Every argument refusal now begins `invalid-argument:`, where it began `invalid argument:`.
A missing argument reads `invalid-argument: id is required`.
An undeclared argument also lists the arguments the tool takes.

`get_node` and `neighbors` refuse an unknown id with text beginning `unknown-node:`.
It began `node not found:`.
The refusal names every id one edit from the one written.
A bare name, such as `traversal`, is answered with the ids that carry it.
`paths` and `yidam query --paths` add the same hint to their `unknown-node` rejection.

A client matching on the old prefixes must match the new ones.
A string of digits is still refused where an integer is declared.
The MCP contract is 0.54.0.

### Every MCP tool lists `annotations`

`tools/list` now carries MCP's four behaviour hints on every tool.
A client reads `readOnlyHint` to decide whether a call needs a person's approval.
Before, no tool carried them, so a client treated every `retrieve` as a possible write.

`readOnlyHint` is false on `propose` and `doubt`, and true on the other 18 tools.
Neither write is destructive, and both are idempotent.
`openWorldHint` is true on `search_sources` and `resolve_source` only.
Under `--profile openai`, `search` and `fetch` carry the hints of `retrieve` and `get_node`.

The MCP contract is 0.53.0.

### The index and catalog commands are subcommand groups

**`yidam index` and `yidam catalog` are groups, like `vault` and `source` (#2446).**
Each command keeps its arguments, and only the hyphen becomes a space.

| Was | Is |
|---|---|
| `index-build` | `index build` |
| `index-push` | `index push` |
| `index-verify` | `index verify` |
| `index-status` | `index status` |
| `catalog-audit` | `catalog audit` |
| `catalog-fetch` | `catalog fetch` |
| `catalog-extract` | `catalog extract` |
| `catalog-profile` | `catalog profile` |

The hyphenated names still run for this release, and `--help-all` no longer lists them.
Each one says on stderr what it is called now, and its report on stdout is unchanged.
The next release removes them, so move CI steps, mise tasks and scripts now.

The REGEN blocks keep their names, so `yidam regen index-status` still refreshes that block.
The built-in cluster steps also keep theirs, `catalog-fetch` and `catalog-extract`.

**`catalog-reconcile` is removed.** It has written nothing since an entry stopped storing `used-by:`.
A guard that still runs it fails now, so delete that step.
Its report field, `reconciled`, is gone from the report schema.

### Report commands only read, and `yidam regen` is the one writer

**`yidam status` and the other REGEN generators no longer write their block when run (#2445).**
That covers `status`, `open-questions`, `corpus-index`, `catalog-audit` and `index-status`.
It covers the five `-index` and `-status` commands, `gates` and `routes`.
It covers `decisions-log`, `practice`, bare `kuten`, and `count` and `signal` with no argument.

Each one prints its report as before and leaves the file alone.
A block it finds stale is named on stderr, with the command that refreshes it.

`yidam regen` writes every block, and `yidam regen <name>` writes one generator's.
`--check`, `--commit` and `--fold` take the name too.
A script that ran `yidam status` to refresh the README should run `yidam regen status`.
`yidam regen --check` and `mise run regen` are unchanged.

### `yidam show` and `yidam claims` read one node from a shell

**Two commands answer what an agent read with `cat` (#2443).**
`yidam show <class>/<slug>` prints one node, as the MCP `get_node` tool answers it.
`--select` narrows it to the fields you name, such as `links`, `properties.<name>` or `body`.
`yidam claims` lists claims and their standing, as the MCP `claims` tool does.
It takes `--node`, `--standing`, `--class` and `--k`. See [the CLI reference](cli-reference.md).

A new repository's `AGENTS.md` now names both as the way to read a node.
`init` never rewrites an `AGENTS.md` that is already there.
To give your agents the same guidance, add this paragraph to yours:

```markdown
To read a node, use the command line rather than the file. `yidam show <class>/<slug>`
prints its label, description and links, and `--select` narrows it to the
fields you name, such as `properties.<name>` or `body`. `yidam claims --node
<class>/<slug>` lists what it asserts and at which standing. Open the YAML
to edit it.
```

### `serve --mcp --tools` serves a subset of the canonical tools

`serve --mcp --tools retrieve,get_node,open_questions` serves only the named tools.
A corpus can set the same list as `[serve] tools` in `.yidam/config.toml`, and the flag overrides it.
The plugin's launcher passes `YIDAM_SERVE_TOOLS` as `--tools`.
Every other canonical tool refuses with `not-in-profile`.

The handshake gains `capabilities.yidam.tools`, null when every tool is served.
Its `instructions` end with a sentence naming the tools, when there is a list.
The MCP contract is 0.57.0.

Nothing changes for a server started without the flag or the key.

### MCP `retrieve` and `yidam retrieve` answer each hit with a snippet

Each hit's `text` is now about 320 characters around the first query word it contains.
Every row carries `snippet`, true where its text was cut.
Pass `text: "passage"`, or `yidam retrieve --text passage`, for the whole passage as before.
A hit from another corpus sharing the index keeps its whole passage.

A client that quoted a hit's `text` as the node's content should read the node with `get_node` or `yidam show`.
The MCP contract is 0.58.0.

### The MCP `claims` tool names the decision records a claim rests on

Each `claims` item gains an always-present `decisions` array.
It holds the ids of the decision records the claim's node rests on.
It is `[]` when the node rests on none.
A claim that rests on a record alone has `sources: []` and a non-empty `decisions`.
`sources` still holds catalog entries only.
The MCP contract is 0.60.0.

### An anchored `yidam query --across` answers

`yidam query 'concept~"…"' --across`, and the MCP `query` tool with `across: true`, was refused `anchor-across`.
It now enters each corpus through that corpus's own nodes, and each corpus's walk starts from its own entries.
`--anchor-k` counts per corpus, so a spanning anchor can open on more entries than `k`.

The `anchor` report carries `k_per: "corpus"`, on every anchor.
Each entry carries `origin`: null for this repository, the package name for a dependency.
A dependency's entry is qualified `pkg::class/name.yml`.
Without an index, every corpus is entered by keyword, and `degraded` says so once.

`anchor-across` remains for an index that holds no rows for a dependency the anchor could enter.
That is a remote index (`[index.remote]`), or a local index built before the dependency was installed or with `merge_imported_index` off.
For the local case, run `yidam embed && yidam index build`.

A client that read `anchor.entries` as one corpus's entries should read each entry's `origin`.
The MCP contract is 0.59.0.

### `[[precedence]]` marks a quantity as it marks a verdict

A binding's `[[precedence]]` now reaches quantities too ([RFC-0087](rfcs/0087-a-formula-reads-its-parameters-from-its-norm.md)).
Where both sides measure one node, the `over` side's quantity rows there gain `preempted_by`.
Matching is by node, not by quantity name. A verdict marks no quantity, and a quantity no verdict.

No row is removed and no value changes.
A binding with precedence between two measured layers gains the field in its report and its landed record.
A consumer that compares reports byte for byte sees it, and a landed record lands once more.

### A `measures` script reads the parameters its norm holds

A role may declare `[norms.parameters.<name>]` with `type = "number"`.
A norm's property of that name is then passed to its `measures` script.
The script reads it on each selected node's signal row, beside `selected`.

`intersect run` and `intersect check` reports gain `parameters` on a norm's row.
A landed record carries the field with the row.

An older CLI refuses a role that declares parameters, because `role.toml` admits no unknown key.
A rule corpus that adds one asks its hosts to upgrade the CLI.

### `yidam intersect diff` reads links and values through the role

**Each layer of `intersect diff` now lists the links and values a change touched (#2341).**
`links.lost` and `links.gained` name a link in the role's relationship and direction.
A lost link says `endpoint-left`, `link-removed` or `relationship-unbound`.
A gained link says `endpoint-entered`, `link-added` or `relationship-bound`.
`values` lists a carried node whose bound property changed, with its term in the role's name.
A link whose only change is a renamed end is not listed.
Only what the binding binds is read: an unbound relationship or property never appears.
Both fields are new on a layer, so a consumer that reads only `nodes` is unaffected.
Nothing is owed on upgrade. See [RFC-0085](rfcs/0085-a-change-is-read-at-two-revisions.md).

### `yidam intersect diff` reports what each norm said at both commits

**`intersect diff` now evaluates each commit as `intersect run` does, and joins the two (#2340).**
Each norm lists the nodes it applies to at one commit only, as `entered` and `left`.
It lists each verdict and each quantity that differs, with `was` on a node that moved.
A side with no value says why: `absent`, `not-selected`, `not-evaluated` or `no-value`.
The gaps are listed as `opened` and `closed`, and the carried ones are counted.
A norm that fails at either commit is listed under `failures` with that commit, and has no rows.
The command exits non-zero on a load error or a failure at either commit.
A transition to `violated` leaves the exit status at zero.
Nothing is owed on upgrade.

### `yidam intersect diff` reads a binding at two commits

**`intersect diff <name> <base>..<head>` says which bound nodes a change touched (#2339).**
It reads both commits from their trees and checks neither out.
It lists each seat, and whether it moved between the two commits.
Each layer lists its bound nodes as `entered`, `left`, `moved` and `carried`.
A node renamed with `yidam rename` is one node, through its `moved-from:` line.
A `moved-from:` that pairs nothing is listed under `unresolved_moves`, with the reason.
It refuses a live path seat, and a dependency seat whose pin moved between the commits.
See [RFC-0085](rfcs/0085-a-change-is-read-at-two-revisions.md).
Nothing is owed on upgrade.

### RDF export renders locators when `public_base` is declared

`export --format rdf` now names each node `<public_base>/node/<class>/<name>` when `.yidam/config.toml` declares a top-level `public_base`.
Without one, subjects stay `urn:yidam:` names, byte for byte as before.

A corpus that declares `public_base` gets new subjects on its next export.
Triples already loaded into a store under the old `urn:yidam:` names no longer match.
Reload the store, or add `owl:sameAs` links, if anything points at them.

A dependency's node keeps its `urn:yidam:` name, because the lock records no base for it.
The corpus's own dataset subject also stays a `urn:yidam:` name.
A `public_base` that is not an absolute `http` or `https` URL now refuses the export.
See [Configuration](configuration.md#public_base).

### The hooks ask the template's origin at most once a day

`yidam hook` no longer runs `git ls-remote` on every turn that changed something.
It keeps the origin's release listing in `.yidam/loop/template.releases`, which git ignores.
It asks again once that listing is a day old, and gives the read two seconds.
A stalled network cost a stop up to ten seconds of its 30 s timeout before.

A read that fails keeps the last listing, so the `template` row does not flip each turn.
`yidam due` and `yidam cycle` still read the origin live. Nothing is owed.

### Three environment variables are renamed

| Old name | New name | Where |
|---|---|---|
| `YIDAM_VAULT_CACHE` | `YIDAM_CACHE_DIR` | the CLI's vault cache |
| `YIDAM_CONFIG` | `YIDAM_CONFIG_DIGEST` | what an elector is handed |
| `YIDAM_EDIT_ROOT` | `YIDAM_ROOT` | the web editor's server |

Each old name still works until cli/v0.33.0.
Reading `YIDAM_VAULT_CACHE` or `YIDAM_EDIT_ROOT` prints a warning on stderr that names the new one.
The new name wins when both are set.
An elector gets `YIDAM_CONFIG` beside `YIDAM_CONFIG_DIGEST`, with the same value.
An elector script should read `YIDAM_CONFIG_DIGEST` before cli/v0.33.0.

`YIDAM_CACHE_DIR` keeps the old value's meaning: the directory that holds `sha256/`.
The old name sat among a vault's own credential names, `YIDAM_VAULT_<NAME>_*`.
`yidam-edit` now also defaults `--root` to `YIDAM_ROOT`, as every CLI command does.

`YIDAM_VERSION` in `install.sh` now takes `1.2.3` or `v1.2.3` as well as `cli/v1.2.3`.

Test and CI names changed with no fallback.
`YIDAM_S3_TEST` is `YIDAM_TEST_S3`, and `YIDAM_S3VECTORS_*` is `YIDAM_TEST_S3VECTORS_*`.
`YIDAM_STS_EMULATOR_TEST` is `YIDAM_TEST_STS_EMULATOR`.
`cluster/e2e/run.sh` reads `YIDAM_E2E_CNI`, `YIDAM_E2E_RUN_SECS` and `YIDAM_E2E_STALL_SECS`.
These test switches and `YIDAM_REQUIRE_CONTRACT` now take `1`, `true`, `0` or `false`.
A value of `0` turns them off.
See [Environment variables](configuration.md#environment-variables).

### Every committed receipt re-records once

**Receipts are now `format_version: 3`** (#991).
The input state is hashed over JSON, and before it was hashed over YAML.
The YAML library under yidam changes in this release, and its writer gives other bytes.
So no input state recorded by an older yidam can be computed again.

**What changes for you: each step runs once more.**
`run --dry-run` and `doctor` show each format-2 receipt as stale.
They say it was recorded under format 2, and they do not say that its inputs moved.
The next `run` runs the step again and commits a format-3 receipt.
It commits even where the outputs have the same bytes.
After that, the step is fresh until something it reads changes.

**Every elector seat registers its `Config` again.**
The dispatch `Config` digest is now hashed over JSON in the same way.
`dispatch` refuses a seat whose registered `Config` is an older digest.
Write the digest from that refusal into the registry row, and commit it.

An older CLI reads a format-3 receipt as stale and runs the step again.

### yidam reads and writes YAML with a new parser

**The YAML library under yidam is now `serde-saphyr`** (#991).
It is safe Rust, and it replaces `serde_yaml_ng` and the archived C scanner under it.
Its options were measured over 17,935 tracked documents in 20 repositories.
Every document read to the same tree as before.

**What changes for you: files yidam writes may quote differently.**
A string is quoted with `"` where it used to be quoted with `'`.
A string that a YAML 1.1 reader takes for something else is now quoted too.
That covers `yes`, `no`, `on`, `y`, a date such as `2024-01-02`, and `<<`.
Each file reads back as the same values, so a rewritten file is a change of bytes only.
`.yidam/computed/` and similar files change once, the next time they are written.

**A few rare documents read differently:**

- A custom tag such as `!thing` is dropped, and the value under it is read as usual.
- An integer past 64 bits is read as a float. The old parser refused some of these.
- A float past the range of `f64`, such as `1e400`, is infinity. It used to be text.
- A quoted number such as `"7"` reads into a field that wants a number.
  As a property value it is still text, which `property-type` checks.
- A tab that indents a whole document is accepted.
- Nesting deeper than 64 levels is refused. The old parser allowed 128.

No tracked document in those 20 repositories uses any of these.

**Error messages are worded differently.**
A position is written `line 2, column 8` where it was `line 2 column 8`.
A script that matches yidam's YAML errors by their text needs a look.

## cli/v0.31.0

### `yidam diff` reports an edge whose `claim_tag` changed

An edge whose `claim_tag` changed, with its target and relationship held, is now a `modified` row.
Each `edges[]` row carries `claims_changed`, zero for an added or removed edge.
Such a change was invisible before, because the node's count masks the `links:` block.

### An unattended round run can be given a budget

Set `YIDAM_BUDGET_ROUNDS`, `YIDAM_BUDGET_MINUTES`, or both before starting an agent on the loop.
The session brief says what the run may spend.
Each `yidam cycle --record` then closes with the rounds and minutes used against it.
Nothing is enforced, and nothing changes for a run that sets neither.
See [the hooks](cli-reference.md#the-hooks-hand-a-session-the-loop).

### `vault pull`, `status`, `materialize`, `push` and `verify` take a selection

**Each catalog form of these five commands now takes targets and filters (#2399).**
A target is a sha256, or a catalog entry named by its slug or path.
`--media-type` keeps one type, or `type/*` for every subtype.
`--readings` keeps only readings, and `--no-readings` keeps only the bytes the records name.
[Selecting artifacts](cli-reference.md#selecting-artifacts) describes them.

**What changes for you: `vault materialize --entry` refuses a name that matches nothing.**
Before, it placed nothing and exited 0.
Now it exits nonzero and names the target, as every other selection does.
A script that relied on the silent case must check the entry exists first.

`push --artifact` and `materialize --entry` stay, each read as one more target.
A selection beside `--index`, `--embeddings` or `--bundle` is refused.
`vault verify` given digests alone still needs no repository.

### Relationships that name one acyclic group are walked as one order

**An edge may write `acyclic: <group>` in place of `acyclic: true` (#2382).**
Every relationship naming one group is walked by `edge-cycle` as one graph.
A loop through two of them is one finding, and it names both.
A group name is kebab-case, such as `prerequisite`.
The words `yes`, `no`, `on`, `off`, `y` and `n` name no group.
Any other string reads as absent, as before.

`true` is a group of one, so every existing finding stands.
Two relationships that each say `true` are still walked apart.
Never put a relationship and its inverse in one group.
They loop by construction.

`yidam graph --format json` and `licensed_edges` carry the group's name as `acyclic`.
They still carry `true` where the edge says `true`.
A client that read `acyclic` as a boolean may now meet a string.
The MCP contract is 0.52.0.
The SDKs gain `acyclic_group`: yidam-core 0.23.0, and the TypeScript and Python SDKs 0.19.0.
The parity suite is 0.32.0.

### `yidam diff` counts a retag as one changed claim

`claims_changed` now counts the claims `status` and `claims` read, paired by their text.
A retag counts one, where it counted two.
A scoped tag gained or changed now counts.
A link's `claim_tag`, a named tag and a fenced tag no longer count.
A reworded claim still counts two: one gone and one come.

### The SDKs mask finding records

**A REGEN block in a finding record is not a block to the SDKs (#2378).**
Each SDK has `mask_findings`, which blanks a document's top-level `yidam:` block and keeps every index.
Each has `update_node_regen`, which writes a node file's REGEN blocks as the CLI does.

`scan_markers`, `parse_markers` and `update_regen` are unchanged and read every character they are given.
A caller that passes them a node file's text should mask it first, or write with `update_node_regen`.
Before this, `update_regen` wrote a value into a record's `detail`, and the record no longer matched its id.

The CLI's regen behaviour is unchanged: it now calls the same functions in yidam-core.
The Rust SDK is yidam-core 0.22.0, and the TypeScript and Python SDKs are 0.18.0.
The parity suite is 0.31.0.

### `doubt` refuses the same words, for a reason that is true again

**The MCP contract's note for `doubt` is reworded, and the contract moves from 0.50.0 to 0.50.1 (#2371).**
The tool refuses words that hold an evidence tag, a markdown link or a bare URL.
The note said the gate would count such words as the node's own.
Since #2360 the gate skips the `yidam:` key, so it counts none of them.
The refusal stays because a reviewer and every later reader still see the words.
The note now says so, and says the count is taken over the node's whole text.

**What changes for you: nothing, unless you wrote your own server.**
The tool's arguments, answers and refusals are unchanged.
A server that measures with scanners that skip the `yidam:` key refuses nothing.
It must count the whole text, as the two refusal cases under `cases/doubt/` require.

### A dependency's index rows can be reported stale

**`index-status`, `status`, `doctor` and `retrieve` now say when a dependency's rows are stale (#2349).**
They used to measure this corpus's files alone, so `tonpa update` left the index reported current.

**`index-status --format json` carries `stale_dependencies`.**
Each entry names a dependency and a reason: `behind`, `not_indexed`, `uninstalled` or `unrecorded`.
`stale_nodes` keeps its meaning.

**What changes for you: run `yidam embed && yidam index-build` on a corpus with dependencies.**
An index built before this release cannot say which pin its dependency rows came from.
Until you rebuild, each installed dependency is reported `unrecorded` or `not_indexed`.

### Vector retrieval spans installed dependencies

**`embed` and `index-build` now index each installed dependency's nodes (#2333).**
Their rows go to `.yidam/index/tonpa.arrow`, beside `corpus.arrow`.
An indexed `retrieve` ranks them with this corpus's rows.
It used to rank this corpus alone, so the keyword fallback was the wider search.

**Every `retrieve` result now carries `origin`.**
It is the package name for a dependency's node and `null` for a local one.
A vector result used to carry no `origin` key. The MCP contract is 0.49.0.

**`[index] merge_imported_index` in `tonpa.toml` now does what it says.**
It defaults to `true`. Set it to `false` to keep the index to this corpus.

**`bundle`, `index-push` and `export --format sqlite` still publish this corpus alone.**
None of them reads `tonpa.arrow`. `vault push --index` stores the directory whole.

**What changes for you: run `yidam embed && yidam index-build` on a corpus with dependencies.**
The index grows by the dependencies' nodes, and the build takes longer.
Until you rebuild, `retrieve` answers as it did before.
See [Sharing a derivation](sharing-derivations.md#what-changes-once-a-dependency-is-installed).

### `tonpa add org/repo` declares the latest release's tag

**`add org/repo` writes the release's `tag` and locks `releases/download/<tag>/bundle.yiz` (#2327).**
It used to lock `releases/latest`, which serves new bytes after every release. A fresh clone
then failed `install` with a hash mismatch.

**`update` now moves an `org/repo` dependency to the latest release, even one declared at a tag.**
It rewrites `tag` and the lock together. To hold a dependency, leave it out of `update`.

**What changes for you: run `yidam tonpa status`.** A dependency marked `[moving]` was locked at
`releases/latest`. Run `yidam tonpa update <name>` to pin its tag, then commit both files.

### `lint`, `propose` and `cycle` refuse a `config.toml` that does not load

**A `config.toml` that does not parse now stops `lint`, `propose`, `cycle` and `vault-status` (#2318).**
They used to run on the default settings and say nothing.

**What changes for you: a gate that passed beside a typo now fails on it.**
Run `yidam doctor --only config` and fix each key it names.

### A server that serves `act` also serves `doubt`

**The `act` tier has a third tool, `doubt`, since MCP contract 0.50.0 (#2304).**
An agent reading a node calls it with the node and its own words. The server writes one
`open:` commit on a `propose/doubt/<head>` branch. The commit records those words under the
node's `yidam:` key. Nothing merges, and the checkout does not move.
[The MCP server](mcp-server.md) says what the tool may write.

**What changes for you: a corpus with `[serve] act` set gains this tool with no edit.**
Before, the tier wrote only what the corpus's own lint findings say. Now it also writes a
caller's words, bounded to one line of 500 characters. Review a `propose/doubt/` branch as you
review any proposal. Delete the branch to reject it.

Once merged, the question stays on the node until a person removes it. `yidam propose` never
drafts a `close:` for one. Where `[cluster] max_open_proposals` is set, a doubt branch counts
against it.

### An edge may declare it never loops

**An edge may carry `acyclic: true`, and `edge-cycle` reports a loop over it (#2302).**
It covers the relationship in that direction, whatever the target.
The key is optional, so nothing is owed by an existing corpus.

`edge-cycle` is an error and gates.
It reports each set of nodes that reach one another by that relationship once.
A node linking to itself is a set of one.
Remove a link from the loop, or drop the key from a relationship that loops by design.

`yidam graph --format json` and `licensed_edges` carry `acyclic: true` where declared.
The MCP contract is 0.51.0.
The SDKs read the key: yidam-core 0.21.0, and the TypeScript and Python SDKs 0.17.0.
The parity suite is 0.30.0.

### A `[verified]` claim may rest on a decision record

**`verified-unsourced` no longer reports a node that reaches a decision record this corpus holds (#2300).**
A record is a file under `.yidam/decisions/`.
The rule is [RFC-0091](rfcs/0091-a-verified-claim-rests-on-a-decision-record.md).

A node reaches a record in one of four ways.
A `links:` target or a markdown link in its prose points at the record's file.
An edge's `source:` or an evidenced entry's `source:` names the record's `id:` or file stem.
A bare mention of the record does not count, and neither does a `source:` written as a path.

**What changes for you: findings can only disappear.**
The check is a warning and still is.
A node that links nothing is reported as before.

A record is not counted as a citation of any catalog entry.
`catalog-uncited`, `catalog audit` and the MCP `claims` tool's `sources` are unchanged.
The MCP contract does not move.

### `due` gains a ninth clock, for a date a node carries

**`yidam due` now reads a `dates` clock, declared under `[[due.dates]]` (#2297, RFC-0090).**
A table names a class, a `date` property on it and `within`, a count of days.
A node is owed when its date is on or before today plus `within`.
A date already past stays owed until a commit moves it, removes it or ends the instance.
[`[[due.dates]]`](configuration.md#duedates) has the keys and the rules.

**What changes for you: one more row, and nothing is owed until you declare a table.**
The new row reads `undeclared`, and `due` counts one more clock with no interval.
A consumer that counted the clocks in `due` or `cycle` JSON now sees nine.
`yidam cluster admit` never admits a run on this clock, because no run moves a date.

**Declare the table only once every reader has this release.**
An older binary refuses a `config.toml` that holds a key it does not know.

### `cluster workflow` lands each intersection's record

**A regenerated workflow has one more step per binding in `.yidam/intersections/` (#2286).**
The step is `intersect/<name>`, after the last capability. It builds what `intersect run
<name> --land` builds. The lander commits it to the branch as `compute:`.

**What changes for you: nothing, until you regenerate the workflow.** Then a binding whose
dependencies are locked bundles lands its record on every run. Add the mapping `--land`
prints, so `derive check` holds it. A binding over a path dependency is not a step. The header
names it, and you keep landing it from a checkout.

### `yidam init` writes an `AGENTS.md`

`yidam init` now writes an `AGENTS.md` when the project has none.
It names the gate, the commit vocabulary and where the prelude is published.
A project with its own `AGENTS.md` keeps it, and `init` prints the section to add.
In a repository with no vendored prelude, `doctor`'s `contract` remedy links the published class contract.
Its `routes` row skips there rather than naming a task the repository lacks.

### `config.toml` and `tonpa.toml` refuse a key they do not know

**Every table in both files now refuses an unknown key (#2246).**
A misspelled key used to read as absent, so the feature it meant to set stayed off.

**What changes for you: an unknown key now stops every command that reads the file.**
Before upgrading, run `yidam doctor --only config` on the release before this one.
Fix or remove each key it names.
See [Troubleshooting](troubleshooting.md#config-names-a-key-nothing-reads).

## cli/v0.30.0

### `intersect run` checks a dependency subject against its lock

**`yidam intersect run` now holds a dependency subject to `tonpa.lock`, as it holds a layer (#2285).**
Before this release, it read the installed subject copy as it stood.
The report still named the locked pin.

**What changes for you: a run over an edited or uninstalled subject now refuses.**
The message names the subject.
Run `yidam tonpa install` to restore the copy the lock pins.
A live path subject is still read in place and reported `unpinned`.

### The SDKs read the step contract

**`yidam-core` 0.20.0 and the Python and TypeScript SDKs 0.16.0 add a `step` module (#2266).**
`read_step_contract` reads the names `yidam run` hands a step, through a lookup you pass.
It refuses a missing name in the calculator kit's words.

**What changes for you: nothing, unless you launch or inspect steps from your own code.**
A calculator still reads the contract through the prelude kit, which it lists in `reads`.
The Python kit now treats only Unicode `White_Space` as blank, as the Rust kit does.

### The calculator kit reads the whole step contract

**`yidam_kit` gains `in_dir`, `out_dir`, `computed_dir`, `step` and `input_commit`, in Python and Rust (#2250).**
A calculator no longer builds `$YIDAM_OUT/.yidam/computed` by hand.
`computed_dir()` returns that directory, made if it is not there.

**What changes for you: `table()` now refuses a missing `$YIDAM_IN`.**
Before this release it read the table from the working directory instead.
Under `yidam run` the variable is always set, so a step sees no change.
Outside a run, set `$YIDAM_IN`, or pass `root` to the Python `table()`.

### A calculator is handed only the environment it declares

**A step or elector now starts from a cleared environment plus a short base list (#2245).**
Before this release, a calculator saw every variable in the caller's shell except credentials.
What it computed could depend on who ran `yidam run`.

**What changes for you: nothing, unless a calculator or elector read a variable of its own.**
`yidam run`, `cluster` and `dispatch` now hand on only `PATH`, `HOME`, `TMPDIR`, `LANG`, `LC_*`, `TZ` and `TERM`.
The step contract variables are set as before.
A tool found through mise shims may need `MISE_*` variables, which are no longer passed.
The repair is to name each variable the step needs in its declaration.
Add `pass_env = ["AWS_PROFILE"]` to the capability in `.yidam/capabilities.toml`.
An elector declares `pass_env` in `.yidam/sangha/dispatch/<name>.toml`, and it changes the seat's `Config` hash.
A credential named in `pass_env` is handed on, because the committed declaration is your consent.
An older `yidam` refuses a manifest that declares `pass_env`, so upgrade every runner first.

### `doctor` names a config key nothing reads, and where each setting came from

**Two new `doctor` checks, `config` and `env` (#2243).**
Several `.yidam/config.toml` and `.yidam/tonpa.toml` tables still accept keys they do not know.
A misspelled key there was read as absent, without a word.

`config` now lists each such key with its file and line, and the nearest real key.
A file that does not parse fails, naming the line.
`env` lists the root, the caches, the fetch limits and each vault's credentials, with where each came from.

**What changes for you: `doctor --strict` fails on an unknown key.**
Run `yidam doctor --only config` and fix or remove each key it names.
A later release refuses unknown keys outright, so a key left in place will then stop every command.
See [Troubleshooting](troubleshooting.md#config-names-a-key-nothing-reads).

### A blank environment variable is unset, for every variable yidam reads

**Every variable is now read through one registry, by one rule (#2240).**
A value that is empty, or only whitespace, reads as unset.
A value is used with its surrounding whitespace removed.
`YIDAM_SERVE_TOKEN` is the one exception: an empty token still refuses to start.

**What changes for you: three variables that were read differently.**
`YIDAM_ROOT` and `FASTEMBED_CACHE_DIR` set to whitespace alone were taken as a path; both now read as unset.
`HF_HOME` set to the empty string was reported by `model` as the cache; the configured cache is reported instead.
A `YIDAM_CONTACT`, region or STS endpoint that is not UTF-8 is an error naming the variable.
It was silently ignored before.

### A calculator no longer inherits your credentials

**A step's process no longer sees the caller's credential variables (#2237).**
Before this release, every calculator and elector inherited the whole shell environment.
That handed vendored code your cloud keys and every pack token.

**What changes for you: nothing, unless a calculator read one of these variables.**
`yidam run`, `cluster` and `dispatch` now remove every `AWS_*`, `YIDAM_VAULT_*` and `YIDAM_INDEX_*` variable.
They also remove `YIDAM_SERVE_TOKEN` and each installed pack's `auth` variable.
A calculator that fetched data with them now fails or sees nothing.
The repair is to commit that data and list it in the step's `reads`.

### `AGENTS.md` states the session loop for every agent

**A new corpus's `AGENTS.md` states the loop as every agent's contract (#2228).**
Before this release it opened a session with the brief only when Claude Code's hooks ran.
An agent in another harness read the loop as a feature it lacked.

**What changes for you: one paragraph, by hand, if you want it.**
`AGENTS.md` is written once, at genesis, and no command rewrites it.
In *Reading the corpus*, replace the paragraph that begins "A session opens with" with this one:

```markdown
**Every session runs the loop, whatever agent runs the session.** Open with
`yidam cycle --brief --record`: what moved since the last round, and the next act. Take the
first `next` act of kind `tool`, verify with `yidam lint`, and close with
`yidam cycle --since-last --record`. Where `.claude/settings.json` runs the loop's hooks,
Claude Code does the opening and closing steps for you.
```

The hooks and the commands are unchanged.

### `gather` and `dispatch` are held to `max_open_proposals`

**`yidam gather` and `yidam dispatch` now read `[cluster] max_open_proposals` (#2225).**
Their `propose/*` branches always counted against the cap, but neither command checked it.
A gather could push the count over the cap, and the next `propose` was refused.

**What changes for you: nothing, unless your corpus sets the cap.**
At the cap, neither command opens a new branch. Re-landing onto a branch that stands is allowed.
`dispatch` refuses the seat before its elector runs. See [configuration.md](configuration.md).

### The `act` tier asks for a git committer, not an author

**`serve --mcp` now reads the committer when it decides whether to declare `act` (#2202).**
Before this release it read the author, which no `act` tool uses.
Each tool names itself as the author, and git supplies the committer.

**What changes for you: nothing, where `user.name` and `user.email` are set.**
Both identities resolve from those two keys.

It changes where the identity comes from the environment alone, as in CI or a container.
A server given only `GIT_AUTHOR_NAME` and `GIT_AUTHOR_EMAIL` no longer declares `act`.
It declared the tier before, and every `propose` call then failed inside git.
Set `GIT_COMMITTER_NAME` and `GIT_COMMITTER_EMAIL` as well.

A server given only the committer pair now declares `act`, and was refused before.

### `intersect run` can land its rows as a record

**`yidam intersect run <name> --land` commits the report's rows to `.yidam/runs/intersect/<name>/record.json` (#2124, RFC-0079).**
A plain run still writes nothing.

Each landed row names the binding, the rule files and the pins it rests on.
Landing is refused while a seat is a live path dependency, or while it differs from `HEAD`.

`[[derive.records]]` gains a `package` key, a relative pointer from a record to those packages.
`yidam derive check` then reports `derive-record-stale` once a pin, a named file or the subject has moved.

**What changes for you: nothing, until you land a record.**
An older CLI does not know `package`, and refuses a config that sets it.
Pin your CLI at this release before you commit that mapping.

### A rule corpus can be a pinned or bundled layer

**`yidam intersect` now reads a rule layer from a pinned path dependency or a fetched bundle (#2123, RFC-0079).**
Before this release, only a live path dependency could be a layer.

A pinned path now carries the sibling's `.yidam/roles/` into `.yidam/tonpa/<name>/roles/`.
`tonpa.lock` hashes each role in a `[package.roles]` table.
`tonpa verify` names a role whose installed files moved.
A bundle now carries `roles/`, and an older CLI skips that entry.

**What changes for you: pin your CLI at this release if you pin a rule corpus.**
An older CLI rewrites `tonpa.lock` without the role hashes.
`intersect run` then refuses the layer until `yidam tonpa install` locks them again.
A bundle built before this release has no `roles/`, so rebuild it to use it as a layer.

### A role that names `measures` now needs its script

**`yidam intersect` now evaluates a norm's `measures` script (#2120).**
Before this release, the property was read and ignored, so a missing script went unnoticed.

**What changes for you: nothing, unless a norm in one of your roles names `measures`.**
The value must be a bare file name ending `.glu`, and the file must sit beside `role.toml`.
`intersect run` and `intersect check` refuse the role otherwise, and name the norm.

A binary built without `calculators-gluon` reports the measure as `declined` and does not fail.
A binary built with it writes the norm's `quantities`, and fails a script that breaks the law.

### A Rego rule that runs past five seconds now fails

**The policy engine's five-second evaluation limit is now enforced (#2119).**
Before this release, the build read no clock, so the limit stopped nothing.
A rule that looped or ran long was waited on until it finished.

**What changes for you: nothing, unless one of your rules takes longer than five seconds.**
That rule now fails with a time-limit error in `lint`, `policy test` and every other reader.
The repair is to make the rule cheaper, usually by narrowing a comprehension over `input`.

### `serve --http` accepts an identity provider's access tokens

**`serve --mcp --http --oauth <file>` verifies OAuth access tokens and names each caller (#427).**
yidam is the resource server only. It never issues a token.
The file names the issuer, its key set, and this server's URL as the token's audience.
The server publishes `/.well-known/oauth-protected-resource`, and a `401` points at it.
`[serve.oauth.authors]` in `.yidam/config.toml` maps a token's `sub` to a committer.

**What changes for you: nothing, unless you pass `--oauth`.**
A static token still works as before, but not beside `--oauth`; the pair refuses to start.
`[serve] act` stays refused off loopback; its refusal now says what is still missing.

### `serve --mcp --profile openai` serves `search` and `fetch`

**`--profile openai` serves two tools for ChatGPT deep research (#426).**
`search` renders `retrieve`, and `fetch` renders `get_node`.
Every canonical tool refuses under it, with `not-in-profile`.
It needs a base for each `url`: `--public-base <url>`, or a top-level `public_base` in `.yidam/config.toml`.
See [the profile](mcp-server.md#as-two-tools-for-chatgpt-deep-research).

**What changes for you: nothing, unless you pass `--profile`.**
The MCP contract is 0.47.0. The handshake gains `profile`, null on a canonical server.
A corpus with `[serve] act = true` refuses the profile at startup.

## cli/v0.29.0

### `vault gc --damaged` deletes the cached copies whose bytes are wrong

**`yidam vault gc --damaged` re-hashes every cached artifact (#2198).**
It lists each copy whose bytes do not match its digest, whether this repository names it or not.
With `--yes` it deletes those copies, and nothing else.
Orphans and interrupted writes are left for a plain `gc`.

**It is the remedy for a damaged copy no vault holds.**
`pull --verify` replaces a damaged copy a vault holds.
A copy recorded `vault: none` has no such source, and plain `gc` keeps it because the corpus names it.
After the delete, file the right bytes again with `yidam vault put`.

**What changes for you: `vault verify` names the new remedy.**
Its error now points at `gc --damaged --yes` where it said to delete by hand.
`pull --verify` says the same for a damaged copy recorded `vault: none`.
A script that matched the old error text needs the new wording.

### `vault pull --verify` replaces a damaged cached artifact

**`yidam vault pull --verify` re-hashes each cached artifact before it skips it (#2192).**
A copy whose bytes no longer match its digest is fetched again from its vault.
The fresh copy replaces the damaged one in the cache.
A plain `pull` still counts any cached copy as held, without reading it.

**A damaged copy no vault holds stays in place.**
The run names it and exits non-zero, so you can delete it and file the right bytes again.

**What changes for you: `vault verify` names the new remedy.**
Its error now points at `pull --verify` instead of a manual delete.
A script that matched the old error text needs the new wording.

### Materialize refuses a damaged artifact

**`vault materialize` re-hashes each cached artifact and refuses one that no longer matches its digest (#2164).**

It places nothing for that artifact and removes the file an earlier run placed for it.
It names the cache's copy on stderr and exits non-zero with the remedy `vault verify` gives.
Delete that copy, then run `vault pull`: the cache counts a damaged copy as held.
Stdout still lists only the paths placed, and a run with nothing damaged prints what it did before.

### MCP propose refusal names no --force

**The MCP `propose` tool no longer advises `--force` when its branch already exists (#2159).**

The tool takes no `force`, so the refusal names the review command instead.
It says replacing or rejecting the branch is a person's act: merge it or delete it.
The refusal still begins `propose-refused`, and the CLI text is unchanged.

### gather asks a pinned path dependency

**`yidam gather` asks a path dependency pinned with `rev` instead of refusing it (#2153).**

It reads the copy under `.yidam/tonpa/<name>/` and cites the commit the lock pins.
A copy that no longer matches its lock entry is refused, naming `yidam tonpa install`.
A path dependency with no `rev` is still refused, as a working tree has no commit to cite.
A cluster gather refuses a pinned path, because an asker has no bundle to fetch for it.

### A vault can live inside the repository

**A `file:` vault url with no slashes names a directory inside the repository (#2148).**

`url = "file:vault"` names `vault/` beside `.yidam/`, in every copy of the repository.
The path is read from the repository root, not the working directory.
A path that leaves the repository with `..` is refused.
`file:/path`, one slash short of absolute, is refused rather than guessed at.
A cluster run refuses a relative vault, because a pod mounts its vault at an absolute path.
`yidam vault list` shows the absolute path the url resolved to.

### An edge target that is not a string is an error

**`yidam lint` gains `edge-target-not-a-string`, an error that gates (#2102).**
It reports a class file whose edge writes `target:` as a number, a boolean, a list or a mapping.
Such a value names no class.
The CLI gate read it as a class spelled that way, and the SDKs read it as any class.

A corpus that declares one now fails `yidam lint`.
Write the class's name, in quotes if it is spelled like a number or a boolean.
An edge with no `target:` is not reported.

### `[object] paths` takes `!` exceptions

**A glob in `[object] paths` that starts with `!` gives what it covers back to the corpus (#2078).**

Before, the register could not leave out one directory inside the artifact.
A run that commits derived files into the site meant listing every other part of the site by hand.
Now `paths = ["web", "!web/src/feeds"]` says the site is artifact except its feeds.
An exception wins in any order, and nothing beneath it can be claimed back.
A capability may declare `writes` inside an exception.
A `writes` glob reaching the rest of the artifact is still refused.

**What changes for you: nothing to do.**
A repository that hand-listed its artifact to carve out a directory can collapse the list.
Doing so moves commits between registers, so `kuten check` and `practice` may read differently.

### A step that reads a block its own commit refreshes is fresh after the run

**`yidam run` invokes a step again when its commit's REGEN fold rewrites a file the step reads (#2072).**

Before, the receipt named that file as it stood before the fold.
`yidam doctor` then reported the step stale as of the commit that ran it.
The next run invoked it again, reproduced the receipt, and wrote a note.
Now the second invocation reads the file as the commit lands it, and that receipt is the one committed.
A block that moves with every receipt cannot settle, and the run names the file to leave out.

**What changes for you: nothing to do.**
If you narrowed a step's `reads` to leave out a file holding a REGEN block, you may widen it again.
A run of such a step may invoke it more than once.

### The scaffold's `.gitignore` now ignores `.yidam/embeddings/`

**`yidam embed` writes one record per node and per catalog source, and `git add -A` would have staged them all (#2066).**

`sadhana/root/gitignore` already ignored `.yidam/index/`, the other half of the same build.
It now ignores `.yidam/embeddings/` too.

**What changes for you: a re-vendor does not carry `.gitignore`, so add the line yourself.**
Add `.yidam/embeddings/` to your repository's `.gitignore`.
New derivations get it from the scaffold.
Nothing in `.yidam/embeddings/` was ever meant to be committed, so if you already committed it, `git rm -r --cached .yidam/embeddings/`.

### A local index no longer counts a restored file as changed

**A local index's stale count now compares against the commit it was built from (#2064).**

Before, any corpus file written after the build counted, whatever its bytes.
A `git checkout --` or a branch switched away and back raised the count.
Now a file counts when it differs from the indexed commit and was written since the build.
A deleted file counts too.

**What changes for you: nothing to do.**
`yidam doctor`, `yidam index-status` and the `due` index clock may report fewer stale files.
A `[due] index_after` clock may come due later than it did.
An index with no recorded commit is still judged by modification time.

### A node can say an edge its class authors is absent on purpose

**`only-instance-of` now reads a node's `withholds:` list (#2052).**

Each entry names a `relationship:` the node's class authors and a `span:`.
The span quotes the sentence of the node's own prose that says why the edge would be false.
The finding stops naming a relationship withheld that way.
Once every relationship the class authors is withheld, the node is not reported.

**What changes for you: a node left bare on purpose can say so, with its reason.**
Write the reason in the node's prose first, then quote it under `withholds:`.
An entry whose span the prose does not hold withholds nothing, and the finding names it.

A corpus that writes no `withholds:` sees no change.
`yidam-core` 0.17, the Python and TypeScript SDKs 0.14 and parity 0.27 read the new field.

### An edge into an open question is no longer measured against it

**`edge-standing-unheld` now skips an endpoint whose `label` begins with `?` (#2051).**

A question's claim property says whether it is answered.
It does not say how well the corpus knows what bears on it.
So a `verified` edge from a measure into an open question is no longer reported.
The other end is still compared, as before.

**What changes for you: mark an open question's label with `?` to take its edges out of the check.**
Quote the label, as `.yidam/.vendor/prelude/GRAPH.md` says.
Take the `?` off when the question closes.

A corpus that writes no `?` sees no change.
The marker still gates nothing, and no check reports a missing one.

### A number after "at" is no longer read as a commit

**`prose-commit-unpinned` no longer reports a decimal number that resolves nowhere (#2050).**

"Gauged at 04187100" names a stream gauge, not a commit.
A token of digits only, found in no repository, is now left alone.
A site number, a FIPS code or a compact date no longer needs rewording.

**What changes for you: nothing to do.**
A token with a letter `a` to `f` that resolves nowhere is still reported.
A number that resolves in a `path` dependency is still reported, with its owner.
Prose reworded to avoid the warning can stay as it is.

### A declared table may open with `#` lines

**Every reader of a declared table now skips the `#` and blank lines a file opens with (#2033, RFC-0059).**

The header is the first line after them.
`lint`, `yidam run`, a `#row=` link, `catalog-profile` and both kits read it the same way.
A finding names the line of the file, so a header mismatch is reported on the header's line.
A kit numbers a TSV row by its line in the file, too.

**What changes for you: a dataset whose file opens with `#` lines can now be declared.**
`catalog-profile` no longer refuses such a file.
Its draft says which line it read as the header.

A header that is commented out is not read.
Uncomment that one line, or the first data line is taken as the header and `lint` reports it.

A `#` line after the header is still a row, so `table-shape` still reports it.
Move such notes above the header, or into the catalog entry.

Both kits are vendored under `.yidam/.vendor/prelude/kit/`, so your next re-vendor brings the new ones.
Until then a step's kit still takes line 1 as the header.

### A declaration carries its review, read from git history

**MCP contract 0.46.0 adds an optional `review` to each `licensed_edges` edge (Refs #1914).**

The `yidam graph` JSON report adds the same optional `review` to classes, properties and edges.
It holds a `state` of `drafted`, `attested` or `unattested`, and the `commit` that wrote the declaration.
Nothing is stored in a class file. The field is derived from git history and omitted where history cannot say.

**What changes for you: nothing to do.**
A consumer that validates with `additionalProperties: false` against an old schema copy must take the new one.
`attested` depends on the reading clone's signing configuration, and it gates nothing.

### The warehouse export writes DuckDB too

**`export --format warehouse --dialect duckdb` writes the contract in DuckDB's SQL (#1912, RFC-0074).**

It writes the DDL, each migration, the breaking file, the feeds and the corpus load.
Without `--dialect`, the export writes what it wrote before.

**What changes for you: nothing, unless you want DuckDB.**
A feed file may now carry `dialect: duckdb`, and a feed without it is BigQuery's.
A DuckDB export lists a BigQuery feed as not rendered, and the reverse.

Each export folder holds one dialect, under `ddl/bigquery/` or `ddl/duckdb/`.
An export of the other dialect into a folder is refused, naming both.
Use a second `--out` folder to try DuckDB beside BigQuery.

A refused type change now names the contract's types, `float` and `string`, not BigQuery's.

### Two nodes of one kind that cannot be told apart are now reported

**`label-shared` and `class-shape-shared` are new warnings (#1911).**

`label-shared` reports two instances of one class whose labels match.
It reports two classes whose labels match the same way.
Case and prose punctuation are folded; signs, digits, decimal points and a leading `?` are kept.
So `+0.02` and `−0.02` are two labels, and `ρ²` and `ρ` are two labels.
Instances of different classes are never compared, and a class is never compared with an instance.
A pair is not reported once either links the other.

`class-shape-shared` reports two classes that declare the same properties and the same edges.
A class declaring no properties is not compared.

**What changes for you: a corpus that slices one measure several ways under one label sees warnings.**
Each such instance gets one `label-shared` warning, naming its twins.
Warnings do not gate.
Put what tells them apart in the label, link the two if they are related, or merge them.
For `class-shape-shared`, declare the property or edge that differs, or merge the classes.

A corpus with no shared labels and no two classes of one shape sees no change.

### `catalog-profile` drafts a table's declaration

**`yidam catalog-profile <entry>` reads a dataset's TSV or CSV whole and prints a draft of its `columns:` and `key:` (#1908).**

The entry's one `file` location must name a tracked `.tsv` or `.csv`.
Each column gets a type, `required`, and closed `values:` where few values repeat.
A key is drafted only on ten or more rows, and only when one column or pair is unique.
Each line carries its counts as a comment, so a person can judge it.
The draft is held to the file before it is printed, and one `lint` would reject is refused.

**What changes for you: nothing until you run it.**
It writes nothing. Paste the draft into the entry yourself, and `lint` then holds the file to it.

### `bench` goals can expect an absence

**A goal in `.yidam/bench/goals.yml` can now have "nothing" as its correct answer (#1907).**

Before, `bench` refused a goal with an empty `expect`, so a goal set could only ask answerable questions.
A negative goal carries no `expect`.
It carries `expect_absent:` with one of the absence codes `yidam query` reports.
The anchored arm passes when it returns nothing and gives that code.
The flat arm has no verdict on the index route, and is scored under `--keyword`.
These goals are in none of the means, and the summary counts them on their own line.
See [Measuring the corpus](cli-reference.md#measuring-the-corpus).

**What changes for you: nothing to do.**
A goal set with no negative goal reads and scores as before.
The JSON report gains `expect_absent` on each goal and `negative` in the summary, both null there.
A goal set that uses `expect_absent` fails to parse on an older build.

### `covers` says which words of a question the corpus names

**A new core MCP tool, `covers`, says which words of a question the corpus has no name for (#1906).**

**Its twin is the new command `yidam covers "<question>"`.**

The MCP contract moves from 0.43.0 to 0.44.0.
The tool reads names only: classes, properties, relationships, node labels and slugs.
It reads no description, makes no model call and makes no retrieval call.
A pass is advisory and does not mean the question is answerable.

**The call record gains an `unmatched` key on every line.**
It counts the words of a `covers` question that matched no name, and is null for every other tool.
It never holds the words.

**What changes for you: nothing, unless a reader of the call record rejects an unknown key.**
Such a reader must now accept `unmatched`.
A client that never calls `covers` sees one more tool in the listing.

### A node or a class can declare the other names it goes by

**`aliases:` is read on nodes and classes, and `alias-declaration-invalid` checks it (#1905).**

Each entry is a string, or a `name` with a `kind` of `former` or `abbreviation`.
A class may also name `alias_properties:`, properties whose values are further names.
Names are compared as labels are, with case and prose punctuation folded.
A full stop or apostrophe joins, so `U.A.W.` is `UAW`.
Signs, digits and symbols are kept, so `AT&T` is not `ATT`.

**What changes for you: a wrong alias is reported, and on a class it gates.**
An unreadable entry, an empty name, punctuation alone, or one equal to the label or another alias is a finding.
An `alias_properties:` entry must name a declared `string` or list-of-`string` property.
It must not name a `retrievable:` one.
An instance's finding is a warning, and a class's finding is an error.

**`alias-collides` reports an alias that is already another name (#1905).**
An instance alias equal to another same-class node's label, alias or slug is a warning.
A class alias equal to another class's name, label or alias is an error.
The two scopes never cross, and an entry already reported as invalid is not compared.

A corpus that writes no `aliases:` and no `alias_properties:` sees no change.
`yidam-core` 0.18, the Python and TypeScript SDKs 0.15 and parity 0.28 read the new field.

**A `class` argument may name a class by one of its aliases (#1905).**
`retrieve`, `list_nodes`, `claims` and `licensed_edges` try the class name first, then each kept alias.
An answer that went through an alias carries `class_resolved_from`, the argument as written.
An alias two classes share is rejected as `unknown-class`, naming both classes.
`yidam retrieve --class` resolves the same way.

**Reads carry the other names (#1905).**
`get_node` serves `aliases`, the node's own entries and its class's `alias_properties:` values.
Each entry is `{name}`, with `kind` when it declares one.
`licensed_edges` lists the class's own `aliases`.
A `retrieve` result carries `matched_alias` when one of its aliases is the whole query.
It is null otherwise, and it never changes the rank.
`yidam graph --format json` gives `nodes[].aliases` and `classes[].aliases` when they are not empty.
The MCP contract moves from 0.44.0 to 0.45.0.

**`export-rdf` writes aliases as SKOS labels (#1905).**
A node or class alias is a `skos:altLabel` in both Turtle and JSON-LD.
A `former` alias is a `skos:hiddenLabel` instead.
A node's labels include its class's `alias_properties:` values; a class's own are not inherited.
A corpus with no aliases exports exactly what it did.

**The embed text carries a node's other names (#1905).**
`yidam embed` writes them right after the label, as `(also <names>)`.
They are the node's `aliases:` and its class's `alias_properties:` values.
Only a node's first passage carries them, and a class's own aliases are not embedded.
`embed.config.json` moves to `format_version` "3" and records `"aliases": "after-label"`.

**What changes for you: an existing index must be rebuilt.**
Run `yidam embed && yidam index-build`, since `index-build` alone reuses the old text.
Until then the index still reads, and `yidam doctor` warns that it predates aliases.
`yidam index-push` refuses a remote index built before this, so push to a new one.
A corpus that declares no aliases embeds exactly the text it did.

### `initialize` now returns `instructions`

**The MCP handshake carries an `instructions` string saying which tool to start from and how the rest sequence (#1904).**

The MCP contract moves from 0.41.1 to 0.42.0.
The string is `tools.json`'s own top-level `instructions`, the same for every corpus and tier.
It names `retrieve` as the place to start and `estimate` as the call before `query` or `pack`.
It says an empty answer carries an `absence` code, and that `propose` is the one tool that writes.
It points at `capabilities.yidam` for what this server backs and does not restate it.

**What changes for you: nothing, unless a client shows `instructions` to its model.**
Such a client now sends about two hundred more words at connect time.
A client that ignores the field is unaffected, and no tool, argument or answer moves.

### An instance's links are counted against its class's edge bounds

**Two checks count each instance's links against an edge's `cardinality:` (#1903).**
They count distinct nodes of a target class, leaving an instance for `out` and arriving for `in`.

`edge-cardinality-exceeded` is an error and gates.
It fires when an instance reaches more than one node through a `one` or `zero-or-one` edge.
A corpus that declares a bound its links already break fails the gate on the first lint.
Remove the extra links, or declare the bound `many` or `one-or-more`.

`edge-cardinality-unmet` warns when an instance reaches no node through a `one` or `one-or-more` edge.
It does not gate.

A class that declares no `cardinality:` sees neither check.

### A class may declare its metrics, and an edge how many

**A class file may carry `metrics:`, and an edge may carry `cardinality:` (#1902, #1903).**
A metric names an `aggregate`, the `number` it is taken `over`, and the `string` it is grouped `by`.
A `cardinality` is `one`, `zero-or-one`, `one-or-more` or `many`.
Both are optional, so nothing is owed by an existing corpus.

Three checks judge the declarations.
`metric-declaration-invalid` and `edge-cardinality-invalid` are errors and gate.
`metric-sums-a-ratio` warns on a `sum` over a property whose `unit:` is a percent or ratio.
It does not gate.

`yidam migrate property` now rewrites a metric's `over:` and `by:` with the property.
`yidam migrate retype` refuses a change that would leave a metric invalid, and names the metric.

The SDKs read both keys: yidam-core 0.16.0, and the TypeScript and Python SDKs 0.13.0.
The parity suite is 0.26.0.

### A class's metrics and an edge's bound reach the warehouse and TextQL exports

**`yidam export --format warehouse` writes a class's `metrics:` and its edges' `cardinality:` into `contract.json` (#1902, #1903).**
A class table gains `metrics`, one entry per metric the class declares.
Each names its `aggregate`, `over` and `by`, the `unit` of its property, and its `description`.
The table also gains `cardinality`, one entry per edge the class declares with a bound.
Each names the `relationship`, `direction`, `targets` and the bound.
A table that declares neither is written as before, and `format_version` stays 1.
Neither key adds a column, so no DDL changes.
A metric or bound that `yidam lint` rejects is left out, and the export prints it as `not exported`.

**`--format textql` writes a Metrics section on each class page that has one.**
It follows Columns and says how two of a metric's figures combine.
Links gains a Bound column where the class declared a bound.
A page whose class declares neither is unchanged.

**Some later edits are now refused as breaking, as a removed column is.**
Removing a metric, or changing its `aggregate`, `over` or `by`, is refused.
A metric that becomes invalid reads as removed and is refused too.
Loosening a bound is refused: `one` to anything else, or `zero-or-one` to `one-or-more` or `many`.
So is `one-or-more` to `zero-or-one` or `many`, or removing any of those three.
Adding a metric, editing its description, or tightening a bound is not a change.
`--allow-breaking` records each under `ddl/bigquery/breaking/` with a reason and no statement.
BigQuery holds neither a metric nor a bound, so there is no statement to write.

### The graph report and licensed_edges show the declarations

**`yidam graph --format json` carries a class's metrics and an edge's bound (#1902, #1903).**
Each class may gain `classes[].metrics`, and each edge `classes[].edges[].cardinality`.
A metric is listed when it has a name, even one `lint` reports.
It carries the `unit` of the property it is taken `over`, except on a `count`.
A class that declares neither emits exactly what it emitted before.

The MCP tool `licensed_edges` gives each edge its `cardinality` when it declares one.
An edge without one has no `cardinality` key, rather than a null.
The MCP contract moves from 0.42.0 to 0.43.0.

### `cluster network-policy` can write Cilium policies

**`--flavour cilium` writes `CiliumNetworkPolicy`, naming the remote and the vault by host (#1255).**

`--remote <URL>` names the git remote for that flavour, and overrides `[cluster] remote`.
The default, `--flavour plain`, is the output you have today, unchanged.

**What changes for you: nothing, unless you run Cilium and want names instead of CIDRs.**
Regenerate with `--flavour cilium`, and list the new file in place of the old one.
You can then drop the `executor`, `vault` and `sts` lists from `[cluster.egress]`.
Keep `remote`, since the internet pods still take it as an `except` list.
The flavour refuses `--executor`, `--vault-cidr` and `--sts-cidr`.

### A procedure two repositories wrote is not sent upstream whole as a skill

**A new guideline, `repeated-procedures.md`, says where a repeated procedure goes (#1183).**
It names four homes: a domain function, a calculator, a rule, or a skill.
Only the judgment no function computes and no rule decides is a skill.
`upstream.md` and `.yidam/skills/README.md` now send a repeated procedure through it.

**The economics domain gains `deflate`.**
It multiplies a nominal value by the ratio of two index values, and holds no index data.
Your own calculator chooses the index and aligns the periods, then calls it.

**What changes for you: read the guideline before filing a `from:derived-skill` report.**
The vendor update does not rewrite an existing `.yidam/skills/README.md`.
Its old sentence sends a repeated skill upstream whole; edit it by hand if you want the new route.

### Building from source needs Rust 1.89

**The minimum Rust version moves from 1.88 to 1.89, and `yidam-core` moves to 0.19.0 (#991).**
The toolchain this repository pins moved with it, so every build still verifies the floor.

A released binary is unaffected.
`cargo install yidam` and a source build now need Rust 1.89 or newer.
On an older toolchain, cargo resolves `yidam-core` 0.18 and nothing newer.
Your next re-vendor brings the 1.89 pin in `mise.yidam.toml`, which a source build of your pin uses.

### `yidam-core` reads YAML through its own `yaml` module

**`yidam-core` 0.19.0 adds `yidam_core::yaml`, and five public items now name its types (#991).**
Nothing is read or written differently, because the same parser and emitter sit underneath.
A corpus, a receipt and every report are byte for byte what they were.

A released binary needs nothing from you.

**What changes for you: only Rust code of your own that depends on `yidam-core`.**
`CorpusLink.claim_tag` holds a `yaml::Value`.
`CorpusInstance.properties` and `CorpusInstance.extra` hold a `yaml::Mapping`.
`alias::shape` and `alias::alias_verdicts` take the same two types.
Where your code touches those, write `yidam_core::yaml::` in place of `serde_yaml::`.
The types keep their method names, so nothing else in that code moves.

## cli/v0.28.0

### A `tonpa.toml` that does not load stops `due`

**`yidam due` now exits 1 beside a `.yidam/tonpa.toml` that does not load (#2009).**

Before, four of its clocks read such a file as declaring no dependencies.
A catalog entry pinned in a sibling repository went from `due` to `?`.
So `yidam due --strict` exited 0 over a repository that owed a re-read.
Now `due` prints the one line `yidam lint` prints, naming `tonpa.toml`, and no report.
`yidam cycle` and `yidam cluster admit` read the same clocks and stop the same way.
A syntax error and a refused dependency name are treated alike.

A `tonpa.lock` that does not parse is unchanged: the asks clock still answers and names it (#1665).

**What changes for you: fix the line the error names.**
A scheduled `due --strict` now fails on such a file instead of passing.
A missing `tonpa.toml` is not an error: it means no dependencies are declared.
`yidam doctor` still reports such a file as a failed check.

### propose and cycle stop on a file lint refuses

**`yidam propose` and `yidam cycle` now exit 1 beside a file `yidam lint` refuses (#2007).**

The files are `.yidam/tonpa.toml`, `.yidam/tonpa/tonpa.lock` and `.yidam/authorship.yml`.
Both commands run lint's checks, and the checks read a file that does not load as empty.
Before, `propose` exited 0 beside a `tonpa.toml` or `tonpa.lock` that did not load.
It drafted a proposal saying a cited dependency "is not installed".
`cycle` exited 0 and listed the same citation as blocked.
Now both print the error `lint` prints, naming the file and the line in it.
The `propose` and `cycle` tools of `yidam serve --mcp` return it as an error.
`yidam hook session-start` prints no brief beside such a file.
`yidam due` still answers beside the lock and `authorship.yml`.
A `tonpa.toml` that does not load stops it too (#2009).
A missing file is not an error, as before.

**What changes for you: fix the line the error names, then run the command again.**

### A `tonpa.toml` that does not load stops the graph's readers

**A `tonpa.toml` that does not load now stops a command that reads the dependency set (#2003).**

Before, such a file read as no path dependencies.
`yidam query --across` answered without them, exited 0 and printed no warning.
Now `yidam query`, `count`, `pack`, `estimate`, `check-diff` and `serve` exit 1.
They already did so over such a `tonpa.lock`.
The error is the one line `yidam lint` and `yidam tonpa verify` already print, naming `tonpa.toml`.
A syntax error and a refused dependency name are treated alike.

**What changes for you: fix the line the error names.**
A missing `tonpa.toml` is not an error: it means no dependencies are declared.
`yidam doctor` still reports such a file as a failed check.

### No segment of a dependency name starts with a dot

**`yidam tonpa add` refuses a dependency name with a segment that starts with a dot, at any depth (#2000).**

Before, only the first segment was checked, so `org/.kept` or `a/.b/c` was accepted.
It installed, was locked, and passed `yidam tonpa verify`.
The graph never read it, because a directory whose name starts with a dot is never read as a dependency.
Now `org/.kept`, `a/.b/c` and `a/b/.c` are refused, as `.kept` already was.
A dot inside or after a segment is still fine: `org/k.ept`, `org/kept.` and `a.b/c`.
`add` refuses before it fetches or writes anything.

**What changes for you: such a name already in `tonpa.toml` or `tonpa.lock` is an error.**
It is refused where those files are read, and the error names the file and the name on one line.
Every `tonpa` subcommand that reads the file refuses to run, and so does `yidam lint`.
A fetched or pinned dependency under such a name was never read, so nothing is lost by renaming it.
A path dependency that is not pinned was read, under that name.
Its `tonpa.toml` now fails to load until you rename the table there, and that is the only edit it needs.
After the rename, its nodes read as `org/kept::<class>/<name>`.
Pick a name without a leading dot, such as `org/kept` for `org/.kept`.
Change the name in `.yidam/tonpa.toml`.
Change the `name` of its entry in `.yidam/tonpa/tonpa.lock` to match.
Rename the directory `.yidam/tonpa/org/.kept` to `.yidam/tonpa/org/kept`.
Then run `yidam tonpa verify`.

### A renamed dependency may not share a directory with its old name

**`yidam tonpa install` and `update` refuse a declared name that shares a directory with a lock-only name (#1997).**

Renaming `a` to `a/b` in `tonpa.toml` by hand left `a` in `tonpa.lock`.
The same held for renaming `up` to `Up`.
Before, `install` and `update` fetched the new name and wrote a lock naming both.
They exited 0, and every `tonpa` subcommand then refused that lock.
Now both compare each declared name with each name only `tonpa.lock` holds.
The rules are those `tonpa add` applies to a new name.
They refuse before anything is fetched or written, and exit 1.
A lock-only name apart from every declared one is kept, as before.
A path dependency's name is compared too, pinned or not.

**What changes for you: the error names both names and both files, and the way out.**
Put the old name back in `tonpa.toml` in place of every new name the error lists.
Run `yidam tonpa remove <old>`.
Then declare the new names again and run `yidam tonpa install`.

One case that worked before is now refused.
An unpinned path dependency `a/b` beside a stale lock entry `a` passed `install` and `verify`.
`install` wrote nothing for it.
Now `install` and `update` exit 1 until the stale entry is dropped by the way out.
`query` and `lint` still read the dependency.

A `tonpa.lock` an earlier build already wrote with such a pair is refused where it is read.
Edit it by hand: delete the `[[package]]` entry for the name `tonpa.toml` no longer declares.
Delete that name's directory under `.yidam/tonpa/`.
Then run `yidam tonpa install`.

### The graph reads fetched dependencies by the names `tonpa.lock` holds

**A fetched copy under `.yidam/tonpa/` is read only when `tonpa.lock` names it (#1995).**

Before, the graph read every directory under `.yidam/tonpa/` that held a `manifest.yml`.
A copy made or renamed by hand was queried and cited, though `yidam tonpa verify` never checked it.
Now `query --across`, `lint` citations and every other reader take the names from `tonpa.lock`.
A copy the lock does not name is not read, and a citation into it reads as not installed.
Path dependencies are unchanged: they are still read from `tonpa.toml`.

**What changes for you: add a copy you still want with `yidam tonpa add`.**
`add` fetches the bundle, writes the lock entry and installs the copy under the name you give.

**A `tonpa.lock` that does not load now stops a command that reads the dependency set.**
`yidam query`, `yidam lint` and `yidam check-diff` exit 1.
The error is one line that names `tonpa.lock`.
Before, such a lock read as no fetched dependencies, and answers silently left them out.
`yidam serve` refuses to start on such a lock.
`yidam doctor` still reports it as a failed check when `tonpa.toml` declares a dependency.
A missing `tonpa.lock` is not an error: it means no fetched dependencies.

**A dependency's name is the lock's spelling, not the disk's.**
On a disk that folds letter case, `Org/x` then `org/y` share one `Org/` directory.
The second was read as `Org/y`, a name nothing declared.
It now reads as `org/y`, as the lock spells it.

### Two dependency names may not differ only in letter case

**`yidam tonpa add` refuses a dependency name that differs from a declared one only in letter case (#1994).**

On a disk that folds letter case, `up` and `Up` are one directory, `.yidam/tonpa/up/`.
Before, `tonpa remove` of either deleted the copy the other still declared.
Names are now compared in Unicode lowercase, segment by segment, on every platform.
So `a` beside `A/b` is refused as one name inside the other.
`Org/x` beside `org/y` is still allowed: they are two directories under one parent.
Unicode lowercase approximates a disk's folding rule.
Unicode normalization (NFC/NFD) is not compared.
`add` refuses before it fetches or writes anything, and checks `tonpa.lock` as well as `tonpa.toml`.

**What changes for you: `up` beside `Up` is now refused, even on a case-sensitive disk.**
On a case-sensitive disk the pair worked before.
A `tonpa.toml` or `tonpa.lock` that holds such a pair is now an error where it is read.
The error names the file and both names on one line.
Every `tonpa` subcommand that reads the file refuses to run, `tonpa remove` included.
Rename one of the two dependencies by hand in both files.
Then run `yidam tonpa install`.

### A fetched dependency under a nested name is read

**The graph reads a fetched dependency installed under a nested name such as `org/up` (#1992).**

Before, only the directories directly under `.yidam/tonpa/` were read as dependencies.
A copy at `.yidam/tonpa/org/up/` was installed, locked and verified, and then ignored.
Now the read walks down from `.yidam/tonpa/` and stops at each directory holding a `manifest.yml`.
That directory is a dependency named by its path, such as `org/up`.
A directory whose name starts with a dot is skipped at any depth.
A path dependency of the same name still wins over a fetched copy.

**What changes for you: a nested dependency's nodes now appear wherever dependencies are read.**
`query --across` lists them as `org/up::<class>/<name>`.
`yidam lint` now checks citations into `org/up`.
A citation it used to call not installed may now report a missing node or a moved span.

### Two dependency names may not hold one another

**`yidam tonpa add` refuses a dependency name that sits under a declared one, or above one (#1991).**

A dependency named `a/b` installs at `.yidam/tonpa/a/b/`, inside the directory of one named `a`.
Before, `tonpa add`, `tonpa update` and `tonpa remove` of `a` replaced or deleted that directory, and the copy of `a/b` with it.
`tonpa.toml` and `tonpa.lock` went on naming `a/b`, and `tonpa verify` failed.
Names are compared by whole `/`-separated segments, exactly.
`a` and `a/b/c` overlap; `a` and `ab` do not, nor `a/b` and `a/c`.
`add` refuses before it fetches or writes anything, for a fetched dependency and a path dependency alike.
It checks the names in `tonpa.lock` as well as those in `tonpa.toml`.

**What changes for you: a `tonpa.toml` or `tonpa.lock` that already holds such a pair is an error.**
It is refused where the file is read, as a file that does not parse is.
The error names the file and both names on one line.
The `tonpa` subcommands that read the file refuse to run, `tonpa remove` included.
So the file has to be edited by hand.
Rename one of the two dependencies in both files, then run `yidam tonpa install`.

### A dependency name stays under `.yidam/tonpa/`

**`yidam tonpa add` refuses a dependency name that would leave `.yidam/tonpa/` or take tonpa's own files (#1986).**

Before, `--name ..` unpacked the bundle into your own `.yidam/`.
`tonpa remove ..` then deleted that directory, your corpus included.
Refused now: an empty name, an absolute one, and any empty, `.` or `..` segment.
A backslash is refused on every platform; `/` is the only separator.
A name starting with a dot is refused, and so is `tonpa.lock` in any case.
`add` refuses before it fetches or writes anything.
A nested name such as `org/up` still installs at `.yidam/tonpa/org/up/`.

**What changes for you: such a name already in `tonpa.toml` or `tonpa.lock` is an error.**
It is refused where those files are read, as a file that does not parse is.
The error names the file and the name on one line.
`yidam doctor` fails its `corpora` check on it, and the `tonpa` subcommands that read the file refuse to run.
Rename the dependency in both files, then run `yidam tonpa install`.

### A bundle fetch that gets no answer now fails

**`tonpa add`, `install` and `update`, and the bundle fetch in `cluster ask`, now fail instead of waiting without limit (#1984).**

Before, a server that accepted the connection and never answered held the command forever.
It printed nothing after `fetching …`.
Now a fetch fails when nothing arrives for 30 seconds.
That covers connecting, waiting for the answer, and any gap inside the body.
A fetch also fails when the whole bundle has not arrived after 300 seconds.
The error names the address and says it timed out.
It says which limit fired and how long it was.
It names the variable that raises it.
`YIDAM_FETCH_IDLE_SECS` sets the first limit and `YIDAM_FETCH_TOTAL_SECS` the second.
Each holds whole seconds.
A value that is not a positive whole number is refused before any request is sent.
A refused connection still fails at once.

**What changes for you: a bundle that takes more than 300 seconds to arrive now fails unless `YIDAM_FETCH_TOTAL_SECS` is raised.**
Set it where the fetch runs, in CI or on a slow link.

### `tonpa` replaces a fetched dependency's copy whole

**`yidam tonpa install`, `update` and `add` now replace a fetched dependency's directory only after the new bundle reads (#1982, #1983).**

Before, they unpacked the fetched bytes over `.yidam/tonpa/<name>/` as they read them.
Bytes that were not a bundle still replaced the cached `bundle.yiz`, and `tonpa verify` then failed.
A file the new bundle no longer carried stayed, and the lock's `nodes` counted it.
Now the bundle is unpacked into `.yidam/tonpa/.swap/` and moved into place once it has read whole.
A failed fetch leaves the installed copy as it was.

**What changes for you: `tonpa update` removes what the new bundle lacks.**
Everything under `.yidam/tonpa/<name>/` is replaced, including anything you wrote there by hand.
A node its producer removed is gone after the next `update`, and `nodes` drops to match.
Pinned path dependencies were already replaced this way.

### `tonpa install` and `update` go on past a fetched dependency that fails

**`yidam tonpa install` and `tonpa update` now save what moved when a fetched dependency fails, and try the rest (#1979).**

Before, a fetched dependency that failed stopped the command at once.
Pins already moved on disk were then missing from `tonpa.lock` and `tonpa.toml`.
`tonpa verify` then failed those pins with a hash mismatch.
A corrected node count was printed and not saved.
Now a fetched dependency that fails is handled as a pinned path that fails is.
The command prints `FAIL <name>: <cause>` on stderr and goes on to the next dependency.
It saves the lock, and for `update` the declaration, for every dependency that moved.
It then exits non-zero with `could not install: <names>` or `could not update: <names>`.

**What changes for you: the top-level error names the dependency, and the cause is on the `FAIL` line.**
A script that matched the fetch error in the `Error:` line should match the `FAIL` line instead.
Dependencies after the failing one are now installed or updated in the same run.

### An absolute root written with a `..` names the directory it lands on

**An absolute root that holds a `..` is now read as the directory it names (#1975).**

Before, the walk up to a `.yidam/` started from the root as written.
So `--root /work/repo/../side` read the repository at `/work/repo` and exited 0.
`YIDAM_ROOT` set to the same path did the same.
Now the root is normalized lexically first, as a relative root has been since #1967.
A root that names no corpus but passed through a repository is now refused.
A root whose `..` stays inside a repository still walks up to it.
A `..` after a symlink is read lexically, and not as the kernel reads it.
A root printed back is printed normalized, in the JSON `root` and in a refusal.
A `.`, a doubled `/` and a trailing `/` are dropped from it as well.

**What changes for you: an absolute root with a `..` that read a repository it passed through is now refused.**
Check any script that builds a root by joining a `..` onto another path.

### `graph`, `graph-check` and `lint` check a link's file under a relative root

**A root written relative to the working directory is now read as the absolute path it names (#1967).**

Before, a link resolved under a relative root could lose a leading `..` and name the wrong path.
A root that climbs, such as `--root ../repo` or `YIDAM_ROOT=../repo`, misread every link this way.
Any other relative root, such as `--root repo` or `--root .`, misread a link that climbs past the working directory.
`graph` and `graph-check` then reported a link to a file that is there as missing.
A link to a missing file read as present when a look-alike sat below the working directory.
`lint` reported the same links as `dangling-edge`.
Now each command answers as it does under an absolute root.
A link climbing into another directory named `repo` now reads as outside the corpus.

A relative root below a repository now walks up to it, as an absolute one does.
Before, `--root .` run from `.yidam/corpus/a` was refused.
A root that names no corpus is now refused from anywhere, as #1000 meant.
Before, `--root ../nothing-here` run inside a corpus quietly read that corpus.
A root written with a `..` after a symlink is read lexically and may now be refused.

The `root` in every JSON report is now absolute when the root was given relative.
So is the path in a refusal that names the root.

**What changes for you: a relative root that read the wrong corpus or none may now succeed or fail.**
Check any script that passes a relative `--root` or reads the JSON `root` as written.

### `graph` and `neighbors` find a node's links under a dotted root

**`yidam graph` and `yidam neighbors` now resolve a link when the root is written with a `.` or a `..` (#1962).**

Only a root spelled with a `.` or a `..` is affected.
That is `--root .`, `--root ./repo`, `--root ../repo` or `YIDAM_ROOT=.`.
Before, `graph` printed each link as written and its JSON carried an empty `resolved`.
`neighbors` reported no neighbours, and both exited 0.
Now each link resolves as it does under `--root repo` or an absolute root.
A link is inside the corpus by the rule the model, `pack` and the exports use.
That rule strips the corpus directory with its `.` and `..` resolved.
A root that climbs, such as `../repo`, is read as the absolute path it names (#1967).

### `tonpa install` and `update` correct a locked node count

**`yidam tonpa install` and `tonpa update` now correct a `nodes` count in `tonpa.lock` that the graph does not read (#1960).**

Before, they wrote the count only when they unpacked or materialized a copy.
A copy that verified, or an update with nothing new, kept the lock's old number.
A lock written before #1945 counted class files too, so it held 5 where the graph read 3.
Now each command counts the installed copy and corrects the entry when the two differ.
Only `nodes` changes, and each command says so in one line per dependency corrected.
That line reads `upstream: tonpa.lock nodes 5 → 3`.
An entry with no count gets one, and its line reads `nodes (none) → 3`.
`install` then prints `tonpa.lock updated.`, as it does whenever it writes the lock.
A lock whose counts are already right is not rewritten.
`tonpa verify`, `status` and `list` still only read the number.

**What changes for you: the first `install` or `update` on an older lock changes `tonpa.lock`.**
That is true in CI too: a job that checks for a clean tree fails until the lock is committed.
Run `yidam tonpa install` locally and commit the corrected lock.

### A node's class is the first directory under the corpus

**A node below its class directory is now that class, and `lint` checks a node's `class:` against its path (#1958).**

Before, `.yidam/corpus/gage/sub/outlet.yml` was the class `sub`, the directory holding it.
No `query` anchor reached it, `*` included, and `lint` held it to no class.
Now it is a `gage`, as its top directory says, and its id is still `gage/sub/outlet`.
`query`, `embed`, `due`, `lint` and the exports read the class this way.
`graph` and `status` still read the `class:` field.

The new check `class-directory-mismatch` is an error.
It reports a node whose `class:` names a declared class other than its top directory.
`unknown-class` and `missing-class` still report a field that is undeclared or absent.

**What changes for you: run `yidam lint`.**
A nested node is now held to its class's required properties, and may newly fail.
Move a misfiled node, or correct its `class:` field.
An index built before this still answers queries, but no longer narrows a remote search by class.
Run `yidam embed` and then `yidam index-build` once to restore that.

### `neighbors` refuses an id that names no node

**`yidam neighbors` now exits 1 when its id names no node, as `query --paths` does (#1956).**

Before, it printed `Node not found.` and exited 0.
Now it prints a `rejected (unknown-node)` line naming the id, and exits 1.
The JSON report keeps its shape, with an empty `node`, and also exits 1.

Four readers of a typed node id now share one rule.
They are `neighbors`, `query --paths`, a `bench` goal's `expect` and a citation's `node:`.
Each accepts `a/x`, `a/x.yml`, a leading `./` or `/`, and a leading `.yidam/corpus/`.
So `neighbors ./a/x` now finds `a/x`, where it was refused before.
Only one trailing `.yml` comes off now.
So `a/x.yml.yml` names a node called `a/x.yml.yml`, not `a/x`.

**What changes for you: a script that runs `neighbors` on an unknown id now sees a failure.**
Check the exit code, or test the id with `yidam query` first.
An id written with two `.yml` endings now needs one.

### A `\` in a link target is a separator in every command

**`yidam graph`, `yidam lint` and `yidam graph-check` now read a `\` in a link target as a `/` (#1951).**

Only a link target that holds a `\` is affected, on macOS and Linux.
The model, `yidam pack` and the exports already read it that way.
Before, `graph` and `lint` asked the filesystem, where a `\` is a character in a file name.
A link `b\x.yml` in `a/n.yml` now reaches `a/b/x.yml`.
`lint` no longer reports that link as a `dangling-edge`.
A link at a file whose name really holds a `\` is now reported as missing.
Such a file can no longer be linked to.
Every check that follows a link, and `query`, now follows a `\` link too.
On Windows a `\` is already a separator to the standard library.

### `tonpa` counts a dependency's nodes as the graph reads them

**`yidam tonpa add`, `install` and `update` now lock the number of nodes the graph reads from a dependency (#1945).**

Before, the count was every file under the dependency's `corpus/`, so each class file counted as a node.
A dependency with 3 nodes in 2 classes was locked, listed and reported as 5.
Fetched and pinned dependencies are both counted this way now.
The `add` line and `tonpa list` show the new number, as does `tonpa status` for a fetched dependency.

**What changes for you: nothing needs doing.**
Nothing but `tonpa list` and `tonpa status` reads the number, and `tonpa verify` does not check it.
A committed `tonpa.lock` keeps its old number until the next `tonpa install` or `tonpa update`.
Either one corrects it, as the note for #1960 says.

### A cache file is an artifact only under its exact digest

**`vault verify` no longer counts a cache file named for a digest plus whitespace (#1928).**

Before, `sha256/f7/<digest> ` with a trailing space was listed as that digest's artifact.
Every reader looks for it without the space, so it was never read.
`vault verify` counted it, warned it `disappeared`, and said `All intact.`
`vault gc` listed it at 0 bytes, and `vault gc --yes` failed to remove it and exited 1.

Now a file is an artifact only when its name is exactly a digest.
`vault verify` names any other such file on a `misnamed` line, quoted, and does not count it.
That line does not change the exit code, as a `misplaced` line does not.
`vault gc` passes over the file and leaves it where it is.

**What changes for you: nothing, unless `vault verify` prints a `misnamed` line.**
Then rename the file to its digest, or delete it.

### `yidam-build-source` leaves out `vector-read` on glibc below 2.39

**`mise run yidam-build` now compiles the keyword set on a Linux host with glibc below 2.39 (#1855).**

Before, a source build compiled the default set on every host.
That set includes `vector-read`, which links ONNX Runtime's prebuilt.
The prebuilt needs glibc 2.38 and a newer libstdc++, so an older host probably could not link it.
Now the task reads the host's glibc and builds the default set without `vector-read` below 2.39.
It prints one notice saying so, and retrieval from that binary is keyword-only.

A repository whose `[build] features` asks for `vector-read` gets a warning and no change.
That includes `index` and `full`, which pull it in.
The task still compiles exactly what was asked for.
A host with glibc 2.39 or newer, a musl host and macOS build as before.

You get this the next time you re-vendor.

### `retrieve` is no longer described as semantic search

**The `retrieve` tool's description now opens "Search over corpus nodes." instead of "Semantic search over corpus nodes." (#1853).**

The MCP contract moves from 0.41.0 to 0.41.1.
With a local index the tool returns a ranking fused from the vector and keyword rankings.
The old opening named only the vector half.
The rest of the description is unchanged, and so are the tool's arguments and answers.

**What changes for you: nothing, unless a client matches the old description text.**
Such a client should read the new text from `tools.json`.

### `search_sources` lists a `summary` its answers fit

**The `outputSchema` of `search_sources` now types `candidates[].summary` as an object or `null` (#1852).**

The MCP contract is now 0.40.1.
The schema said a string, and a build with source transforms answers the describe as an object.
The object is `{name, type, date, description, by}`, as the tool's notes always said.
A client that validates `structuredContent` refused every described candidate until now.
The answers themselves are unchanged.

**What changes for you: nothing, unless a client froze the old `outputSchema`.**
Such a client should read the new one from `tools.json`.

### `yidam-build` picks the Linux build your glibc can load

**`mise run yidam-build` now reads the host's glibc, as `install.sh` does (#1805).**

Before, it fetched the default Linux build on every glibc.
That binary needs glibc 2.39, so on older hosts it installed and then failed to start.
On glibc 2.35 to 2.38 the task now fetches the `-keyword` asset, and says so.
Below glibc 2.35 it skips the download and builds from source.
On glibc 2.39 or newer, on macOS, and on a host that is not glibc, nothing changes.
A repository whose `[build] features` requires `vector-read` still declines the keyword build and compiles.
Re-run `mise run yidam-vendor-update` to take the new task file.
Homebrew, mise's `github:` backend and binstall still need glibc 2.39.

### The design components and the exported minimap follow the dark set

**The design components and an exported page's link minimap now change colour in dark (#1804).**

Before, eight components and the minimap read colours that the dark set does not change.
Badge, Tag, Tabs, Toast and Tooltip kept their light grounds, and some drew light text on them.
They now read the semantic tokens, so they follow `prefers-color-scheme: dark` and `data-theme="dark"`.
A component of your own that copies one of these should read the same tokens.
Re-export a published page to pick up the minimap.
The new `--tone-gold-*`, `--tone-rigpa-*` and `--tone-ma-*` tokens carry the brand-hue chip colours.

### `search_sources` and `resolve_source` carry the pack's licence

**Both MCP tools now return `licence`, the pack's `[licence]` table or `null` (#1802).**

The MCP contract is now 0.40.0.
The table has the shape `yidam source list --format json` gives it.
It appears once per answer, not on each candidate or location.
A `null` says the pack states no single licence, and nothing about the terms.
Only `legislation-uk` ships a table. The other five packs say why in their manifests.
See [Source packs](source-packs.md#licence).

**What changes for you: nothing, unless a client refuses unknown keys.**
A client validating against the old `outputSchema` should read the new one from `tools.json`.

### `vault gc` lists what an interrupted push left in a `file://` store

**`yidam vault gc` now reads every `file://` store the repository declares, and lists the `.part` files an interrupted `yidam vault push` left there (#1704).**

This covers a catalog push and a push with `--index`, `--embeddings` or `--bundle`.
A push that fails now removes the temporary it was writing, so only a killed one leaves a file.
Two machines can share a store directory, so the process id in the name proves nothing.
A store temporary over 24 hours old is listed, and `--yes` removes it.
A younger one is counted as possibly in progress, and is left even under `--yes`.
A store that cannot be read is named, and the run exits nonzero.
Stores of any other scheme are never opened.
Output for a repository with no `file://` store, or a clean one, is unchanged.

### A staged run and `vault gc` leave another user's running process alone

**A process this user may not signal now reads as running, not exited (#1703).**

Before, `kill -0` failing for any reason read as "exited".
It also fails for a live process another user owns.
So a staged run's sweep removed that user's scratch worktree or index copy under the git directory.
`yidam vault gc` listed that user's `.part` file as left by an interrupted write, and `--yes` deleted it.
Now only "No such process" reads as exited.
A `kill` that cannot run, or reports anything else, reads as running, and its files are left alone.
A pid from another PID namespace still reads as exited, so two containers should not share one git directory.

### The TypeScript and Python SDKs trim embed text and references the way the CLI does

**`compose_embed_text` and `parse_reference` now give the same answer in all three SDKs (#1699).**

The Rust SDK and the CLI are unchanged.
In TypeScript and Python, text is now trimmed by the Unicode `White_Space` set that Rust's `str::trim` uses.
So U+0085 counts as whitespace, and U+FEFF and U+001C to U+001F do not.
The prose reader in each SDK follows the same rule.
A node or reference holding these characters may now embed or parse differently from either SDK.
Most nodes and references hold none of them and read exactly as before.

### `migrate pins`, `routes`, `scaffold` and `references` keep a CRLF file's line endings

**These four `yidam migrate` subcommands now write a CRLF file back as CRLF (#1693).**

Before, one edit rewrote every line of the file to LF, so its diff showed the whole file changed.
Now only the lines the command changes differ.
A line the command adds takes the file's own ending, which is the ending of its first line.
A file with mixed endings keeps each untouched line's own ending.
A file with LF endings is written exactly as before.
`migrate pins` also refuses a pin planned against line 0, where it used to fail on an underflow.

### `rename catalog/<entry>` rewrites `target:` edges into the entry

**`yidam rename catalog/<entry>` now rewrites an edge whose `target:` is the entry (#1692).**

Before, such an edge was listed as a prose reference left unrewritten.
It then pointed at nothing, and `yidam lint` failed with `dangling-edge`.
The `target:` is now rewritten from the file that holds it and counted with the other citations.
A `target:` that names anything else is left alone.

### `rename catalog/<entry>` rewrites a titled or angle-bracket link in place

**`yidam rename catalog/<entry>` now rewrites a markdown link that carries a title or angle brackets (#1691).**

Before, `[x](entry.md "title")` and `[x](<entry.md>)` were planned but could not be placed on their line.
Since #1614 that refused the whole rename, so one such link blocked it until you edited the link by hand.
The rename now reads each link the way lint does, and keeps the title or the brackets.
A link inside an inline code span is still left alone, as lint leaves it alone.

### An MCP argument outside its enum is refused

**A `tools/call` string argument outside the values its `inputSchema` lists is now a tool error (#1690).**

Only `claims` declares one: `standing` takes `verified`, `inference` or `open`.
It used to filter on whatever it got, so `"verifed"` answered with an empty list.
That looked the same as a corpus with no such claims.
The error names the argument and the values it takes: `invalid argument: standing must be one of verified, inference, open, got "verifed"`.
An absent `standing`, or one sent as `null`, still returns every claim.
A client that sent a misspelled standing now gets an error instead of an empty list.

### An MCP tool argument the tool does not declare is refused

**A `tools/call` argument whose name its tool's `inputSchema` does not declare is now a tool error (#1689).**

The MCP contract is now 0.41.0.
Every `inputSchema` says `additionalProperties: false`.
A misspelt `kk` used to be read as absent, so `retrieve` answered with the default `k`.
The error names the argument and the tool: `invalid argument: kk is not an argument of retrieve`.
The name is refused even when its value is `null`, and the tool does not run.

**What changes for you: nothing, unless a client sends a name the schema does not list.**
Such a client should drop the name, or spell it as the schema does.

### An exported web page follows the reader's dark preference

**`export --format web` writes a page that turns dark when the reader's system asks for it (#1683).**

Before, the page was light for every reader.
It now uses the design system's dark set under `prefers-color-scheme: dark`.
It also stops animating under `prefers-reduced-motion: reduce`.
Re-export a published page to pick this up; the command and its flags are unchanged.
A page you embed or restyle can set `data-theme="light"` on `<html>` to stay light.

### The `legislation-uk` source pack, and a pack's licence

**The template ships `legislation-uk` 0.1.0, for UK Acts and statutory instruments (#1682).**
`legislation:` reads an Act or instrument in its latest revised text, such as `legislation:ukpga/2018/12/section/1`.
`legislation-at:` reads the same text as it stood on a date, or `@enacted` or `@made`.
EU-derived types such as `eur` are refused. Acts cited by regnal year are not addressed.
See [Source packs](source-packs.md).

**It needs a contact, and waits five seconds between requests.**
Set `YIDAM_CONTACT`. No key is needed.

**A pack may state its publisher's licence in a `[licence]` table.**
`source list` shows the licence, its attribution and its exclusions. Its JSON gives them as `licence`.
A pack without the table loads as before, and its `licence` is `null`.
An older `yidam` refuses a pack that has the table, so upgrade before vendoring one.

**What changes for you: nothing, until you pin it.**
Add `legislation-uk@^0.1` under `prelude_sources`, then run `mise run yidam-vendor-update`.

### An exported web page carries its own fonts

**`export --format web` writes the design system's four font families into `assets/fonts/` (#1680).**

Before, the first rule of `assets/main.css` imported four font families from Google Fonts.
Every reader of a published page made that request on open, and no config named it.
The families are now vendored as woff2 files under `yidam/design/tokens/fonts/`, each with its OFL licence.
`tokens/fonts.css` is `@font-face` rules over those files, in place of the Google Fonts `@import`.
An exported page renders in the brand typography offline, and requests no font host.
Re-export a published page to pick this up; the command and its flags are unchanged.
The module URLs under `cdn` in `web.config.json` are unchanged, and are still the page's only remote loads.
The docs site loads the same files, and no longer asks Google for fonts either.
DM Sans is the static cut, so it has no optical-size axis.

### MCP tools list an `outputSchema` and return `structuredContent`

**Every `yidam serve` tool now lists an `outputSchema`, and every result carries `structuredContent` (#1677).**

These are fields of MCP revision 2025-06-18. The MCP contract is now 0.39.0.
`structuredContent` holds the same value as the text block, as JSON.
The text block is unchanged, so a client that parses it needs no change.
The server sends both fields on every protocol revision. An older client ignores them.
A tool error carries no `structuredContent`.
In `tools.json`, each tool's required response keys moved from `response.required` to `outputSchema.required`.
A harness that read `response.required` should read `outputSchema.required` instead.

### `prompts/list` returns the corpus's skills as prompts

**`yidam serve` now serves one MCP prompt per skill in `.yidam/skills/` (#1677).**

It used to answer `prompts/list` with an empty list, and `prompts/get` was not a method.
Each prompt takes the name of its `yidam://skills/{name}` resource, and the skill's `description:`.
`prompts/get` returns one user message holding the text `resources/read` returns for that skill.
A skill takes no arguments, and a call that passes one is refused with `-32602`.
`initialize` now declares the `prompts` capability.
The plugin's skills are not served, since a derived corpus holds no copy of them.
This change does not move the MCP contract, since `tools.json` is unchanged.
A client that never calls the methods needs no change.

### `resources/templates/list` returns the four URI shapes that take a value

**`yidam serve` now answers `resources/templates/list` with four resource templates (#1677).**

It used to answer an empty list.
The four are `yidam://corpus/{class}`, `yidam://corpus/{class}/{name}`, `yidam://skills/{name}` and `yidam://decisions/{name}`.
Each is an RFC 6570 template with a `name`, a `description` and a `mimeType` of `text/plain`.
`resources/read` already took all four shapes, so no URI is new.
`yidam://graph/summary` takes no value, so it stays in `resources/list` and has no template.
The server reads a filled-in value as written and decodes no percent-escape.
This change does not move the MCP contract, since `tools.json` is unchanged.
A client that never calls the method needs no change.

### The spec asset carries a conformance case for most error-severity checks

**`conformance/cases/` gains 38 cases, one per error-severity check a single commit can fire (#1676).**

Each new case is named for the check it shows.
Its `expected.json` records that check at error.
The case format and `conformance/VERSION` are unchanged, so a runner that reads version 1 reads them all.
A validator that implements a subset of the checks still filters `lint` by `check`.
Ten error-severity checks have no case: they need an elector branch, a second commit, the vault cache or another build.

### `source import` drafts catalog entries from a bibliography

**`yidam source import <file>` reads BibTeX or CSL-JSON (#1675).**

Each record becomes a draft catalog entry, written `obtained: false`.
A record's DOI is resolved through the pack that declares `doi`.
No publisher is asked, and no request is made.
The entries are committed on a `propose/import/…` branch, not the checkout.
Review the branch, then merge it.
Each refused record is named, with its reason, and the exit is nonzero.
Nothing changes for a corpus that does not run it.

### `import notes` drafts nodes from a folder of Markdown notes

**`yidam import notes <dir> --class <class>` reads linked Markdown notes (#1675).**

Each note becomes a draft node of the one class, named by its file stem.
Each `[[wikilink]]` is left in the body as its text.
A link to another note, or to an existing node, also becomes an edge.
Every edge has the relationship `untyped-wikilink`, so `lint` names it to type.
A link to nothing is reported by note and line, and gives no edge.
No claim is tagged, and frontmatter is not carried into the node.
The nodes are committed on a `propose/import/…` branch, not the checkout.
Each refused note is named, with its reason, and the exit is nonzero.
Nothing changes for a corpus that does not run it.

### A prebuilt binary for glibc 2.35 to 2.38

**Each release carries a keyword build of both Linux targets, which needs glibc 2.35 (#1674).**

The default Linux build needs glibc 2.39, so Debian 12, Ubuntu 22.04 and RHEL 9 had to build from source.
The new asset is `yidam-<version>-<target>-keyword.tar.gz`, with its own `.sha256`.
It is the default set without `vector-read`, so retrieval is keyword-only and `index-build` is absent.
`install.sh` now reads the host's glibc version and picks the build.
On glibc 2.39 or newer it installs the default build, as before.
On glibc 2.35 to 2.38 it installs the keyword build, and says so.
Below glibc 2.35 it refuses, and names the floor.
A host whose C library is not glibc gets the default build, as before.
Homebrew, mise and binstall still fetch only the default build, so each needs glibc 2.39.
A release cut before this one has no keyword build, so pinning one with `YIDAM_VERSION` fails on older glibc.
See [Installation](installation.md#check-which-build-you-have) for what the keyword build lacks.

### `bench --keyword` measures keyword search

**`yidam bench --keyword` scores the goal set over keyword search, index or not (#1672).**

A corpus with no index is still refused without the flag.
The refusal now names `--keyword` as the way to measure keyword search on purpose.
Under the flag, every arm that resolves text runs on keyword search, and no model loads.
The report says `retrieval: keyword`, and its text opens with the same line.
These numbers are not comparable with a run without the flag.
The flag never fails on its scores, and it records no baseline.
`--keyword` with `--scaling` is refused, because `--scaling` holds the one recorded baseline.
To compare keyword search with the index, run `bench` both ways on an indexed corpus.

### `retrieve` with a local index fuses vector and keyword rankings

**With a local vector index, `retrieve` now ranks by reciprocal rank fusion of cosine and BM25 (#1672).**

It used to rank by embedding alone, so an exact token the model knew nothing of ranked low.
A statute number, a gauge id or `7Q10` now ranks near the top when a node says it.
`score` on such an answer is the fused score, about 0.03 at best, not a cosine.
Compare scores only within one response.
A degraded answer is unchanged: keyword search alone, at its BM25 score.
A remote index is not fused.
A query term now loses its leading and trailing punctuation, so `discharge?` finds `discharge`.
The MCP contract is now 0.38.0.

### The web export gains a graph view

**`yidam export --format web` now draws the whole corpus as a graph (#1671).**

A `graph` tab sits beside search on the exported page.
It draws every node and link the bundle already carries.
Two filters narrow it, by class and by standing.
A node's links hide with it, and a node left without links is drawn as isolated.
Selecting a node, by click or from the keyboard, opens its detail view.
The bundle format is unchanged, and the page makes no new request.
Re-export to get the new page.

### `yidam serve --lsp` completes link relationships and targets

**The language server now answers `textDocument/completion` where a link is being written (#1670).**

A `relationship:` line offers the class's declared relationships first, then the ones in use.
A `target:` line offers nodes, as paths from the node being edited.
This is the list the VS Code extension already shows, ranked the same way.
Neovim, Helix and any other LSP client now get it with no configuration change.
The line is read from the buffer, and the candidates come from the graph as of the last save.
The VS Code extension is unchanged and still computes its own list.

### The TypeScript and Python SDKs classify commits the way the CLI does

**`classify_commit` now gives the same verb, subject and kind in all three SDKs (#1666).**

The Rust SDK and the CLI are unchanged.
In TypeScript and Python, a commit's first line now ends only at a newline.
The line, verb and subject are trimmed by the Unicode `White_Space` set that Rust's `str::trim` uses.
So U+0085 counts as whitespace, and U+FEFF and U+001C to U+001F do not.
A subject holding U+2028, a form feed or a lone carriage return is no longer cut short in Python.
A commit message holding these characters may now get a different kind from either SDK.
Most commit messages hold none of them and classify exactly as before.

### due's asks clock names a tonpa.lock it could not read

**`yidam due` now says when its asks clock could not read `tonpa.lock` (#1665).**

The clock still answers, and `due` still exits zero.
Its line used to give a count as if the lock had been read.
With the lock unreadable, each pin is the declared `rev`, so an ask can read as moved.
The line now adds `could not read <file>` and says each pin is the declared `rev`.
With `[due] asks_after` set, a count that would read `ok` reads `unmeasurable` instead.
`yidam doctor` still fails its `corpora` check over the file and names the line.
A repository with no lock, or no open asks, sees no change.

A `tonpa.toml` that does not load is not covered here: it stops `due` (#2009).

### `vault gc` sweeps what an interrupted write left

**`yidam vault gc` reports stale `.part` and `.packing` files in the cache, and `--yes` removes them (#1658).**

An interrupted fetch, put or push leaves one of these, and it can be as large as the artifact.
Before this, no command reported them or reclaimed the space.
Each file is named for the process that wrote it.
A file whose process is still running is a write in progress, and `gc` leaves it alone.
Only names a cache writer produces are swept; any other file in the cache is untouched.
Without `--yes`, `gc` still reports and removes nothing.

### A tonpa.lock that does not parse is an error

**A `.yidam/tonpa/tonpa.lock` with a syntax error no longer reads as a lock that pins nothing (#1657).**

`yidam doctor` fails its `corpora` check and names the file, line and column.
It used to warn that every fetched dependency was declared but never pinned.
`yidam gather` refuses the file too.
The `tonpa` subcommands already refused it, and now name the line on one line.
`due`'s asks clock still reads it as no lock, and `doctor` is what reports it.
A repository with no `tonpa.lock` still has nothing locked, and nothing changes for it.

### A node below its class directory is named by its whole path

**A node file nested below its class directory now has its whole path as its id (#1637).**

Only a corpus with a node file below its class directory is affected.
A node directly under its class directory keeps its `<class>/<name>` id.
Before, `.yidam/corpus/a/b/x.yml` was named `b/x`, and so was `.yidam/corpus/c/b/x.yml`.
Now they are `a/b/x` and `c/b/x`.
`yidam export` in GraphML, llms and RDF, `yidam bundle`, `record`, the warehouse and MCP `list_nodes` use the new id.
A dependency read from a bundle names its nested nodes the same way.
A bundle now carries each nested node at its own path, so the two `x` files no longer collide.
A link in a nested node resolves from the directory holding its file.
A node's class is the first directory under the corpus, as #1958 describes.
`yidam record` no longer matches a recorded call that named a nested node by the old `b/x` form.

### A link resolves to the same node everywhere

**The exports, `yidam pack`, MCP and the warehouse resolve a link the way `yidam lint` does (#1637).**

Only a link that leaves the corpus directory and comes back, an absolute target, or a `\` is affected.
A link written `../../corpus/a/x.yml` in `.yidam/corpus/a/n.yml` now reaches node `a/x`.
Before, those readers kept it as written, and no edge was drawn.
An absolute target such as `/abs.yml` is now kept as written, and no longer read as `a/abs`.
On macOS and Linux, a `\` in a target is now a `/` in the id, so `b\x.yml` reaches `a/b/x`.
A link that leaves the corpus and stays out, such as a catalog link, is kept as written, as before.

### A class file's stem names its class, and a class file that does not parse is an error

**`parse_class` now returns an error for a class file that does not parse (#1636).**

The Rust SDK is 0.15.0, and the TypeScript and Python SDKs are 0.12.0.
In Rust, `parse_class` returns a `Result`, and the error is a `ClassParseError`.
In TypeScript and Python, it throws or raises a `ClassParseError`.
A document whose top level is not a mapping is also an error.
An empty document still reads as a class that declares nothing.
The file's stem names the class in all three SDKs.
A `class:` field inside the document is no longer read.
The CLI already used the stem, so its class names do not change.
`yidam schema` no longer writes an open schema for a class file that does not parse.
It skips that file and names it on stderr.
`yidam migrate` refuses to plan against a class file that does not parse.
The MCP `licensed_edges` tool refuses one too.
`yidam lint` already reports such a file as `malformed-yaml`.

### `yidam doctor` lines up its check ids

**`yidam doctor` pads every check id to the longest id, so each detail starts in one column (#1626).**

The id column was 12 wide and `run-output-stamps-input-commit` is 30.
It is now 30 wide on every line, and a remedy is indented to match.
The JSON report and the ids themselves are unchanged.
A script that reads the text output by column position should read `--format json` instead.

### embed removes the records of nodes that are gone

**`yidam embed` now removes every record under `.yidam/embeddings/` that the run did not write (#1625).**

A node that was deleted, renamed or moved to another class used to keep its old record.
`index-build` then indexed it, and `retrieve` could return a node the corpus no longer has.
The next `embed` removes those records and says how many it removed.
Run `yidam embed` and then `yidam index-build` once to clear an index built before this.
`embed --no-catalog` now removes the catalog records an earlier run wrote.
A node that fails to parse keeps its last record, as before.
`embed --dry-run` still writes and removes nothing.

### An MCP tool argument of the wrong type is refused

**A `tools/call` argument whose JSON type its tool's `inputSchema` does not declare is now a tool error (#1624).**

It used to be read as absent, so `"k": "20"`, `20.0` and `-1` each answered with the default `k`.
`propose` with `"dry_run": "true"` used to write the branch a dry run exists to avoid.
The error names the argument and its type: `invalid argument: k must be a non-negative integer, got "20"`.
An absent argument, or one sent as `null`, still takes its default.
A client that sent a count as a string or a float now sends it as an integer.

### The TypeScript and Python SDKs read markers the way the CLI does

**`parse_markers`, `scan_markers` and `update_regen` now give the same answer in all three SDKs (#1620).**

The Rust SDK and the CLI are unchanged.
In TypeScript and Python, a line now ends only at a newline.
Whitespace is now the Unicode `White_Space` set that Rust's `str::trim` uses.
So U+0085 counts as whitespace, and U+FEFF and U+001C to U+001F do not.
A TEMPLATE line that does not close is now scanned for an inline REGEN block.
A file holding these characters may now report different markers from either SDK.
Most files hold none of them and read exactly as before.

### A catalog entry saved with CRLF line endings is read

**Frontmatter written with CRLF line endings is now read, so lint may report findings it missed (#1618).**

Before, such an entry read as having no header, and every check of its fields was silent.
Expect new findings on those entries. The catalog audit now fills the columns it showed as blank.
A column-zero line that only starts with `---`, such as `----`, no longer closes the header.
A header with nothing between its two `---` lines now reads as an empty header.

### A date that does not exist is no longer read as a later day

**A `retrieved:` date must be a real `YYYY-MM-DD` day before a TTL counts from it (#1617).**

`2024-02-31` was read as 2 March, and `2024-2-3` as 3 February.
Neither is read now, so the entry has no date to measure against.
`lint` reports such an entry under a TTL as `catalog-expired`, and `doctor` and `due` count it.
The finding says nothing records when the entry was fetched, though the field is there.
Correct the date, with a month and day of two digits each.
`doctor` also warns on a vendored-prelude pin date of that kind, where it gave an age.

### A tonpa.toml that does not parse is an error

**A `.yidam/tonpa.toml` with a syntax error no longer reads as a file declaring no dependencies (#1616).**

`yidam doctor` fails its `corpora` check and names the file, line and column.
`yidam lint` refuses to run until the file parses.
`yidam gather`, `query --dependency` and `derive check` refuse it too.
`migrate pins` reports it as blocked.
A repository with no `tonpa.toml` still declares nothing, and nothing changes for it.
A file that was quietly ignored before now stops these commands, so run `yidam doctor` after upgrading.

### `migrate` and `rename` refuse an edit they cannot make, and keep CRLF

**`yidam migrate` and `yidam rename` now refuse a planned edit they cannot write, and write nothing (#1614).**

Before, such an edit was dropped, and the summary and commit subject still counted it.
`rename` hit this on a markdown link with a title, such as `[x](entry.md "title")`.
That link was left pointing at the old name.
A file saved with CRLF line endings now keeps them, and only the edited lines change.
A blocked `migrate` no longer prints `Error: migrate: blocked` under its refusal.
It still exits 1, as a blocked `rename` does.

### `cycle` blocks on a baseline that `lint` fails

**`cycle` and the editor read `.yidam/lint-baseline.yml` through the gate `lint` uses (#1613).**

`cycle` reported nothing blocked on a baseline whose `expire_record` named no decision record.
It now lists a `lint` block for it, and `cycle --strict` fails.
The same holds when the record states another `expire_after`.
A baseline that does not parse was read as empty, and is now a `lint` block too.
The editor shows that parse error once and keeps the findings it last published.
Run `yidam lint` to see the failure, then correct `expire_record` or the file.

### A source pack's request permits gzip

**`catalog-fetch` sends `Accept-Encoding: gzip` to a publisher, and holds a gzip-coded answer decoded (#1603).**

A server that refused an uncompressed request, such as eCFR's versioner, now answers.
A server that already answered uncompressed sends the same bytes, so its records keep their sha256.
A server may gzip its answer unasked, as an S3 object stored with `Content-Encoding: gzip` does.
Such an answer was held compressed and is now held decoded.
Its next fetch records a new sha256, of the content rather than of its coding.
A body that is itself a gzip file is still held as served.
That is a body served as `application/gzip`, or at a `.gz` or `.tgz` path.
Decoding stops once a body passes 200 times the bytes sent, past a 64 MiB floor, and nothing is held.
Vault, bundle and cluster downloads still keep the stored bytes exactly, since reqwest decodes nothing in this build.

### A step can declare the outputs that carry its input commit

**`stamps_input_commit` names an output whose consumer requires `$YIDAM_INPUT_COMMIT` (#1598, #1600).**

A re-run compares that output with the commit masked, so an unchanged answer writes a note, not a commit.
`yidam doctor` reports such an output as declared and no longer warns about it.
It warns about a declared output that no longer carries the commit.
Each entry is a path, not a glob, and a `writes` glob must cover it.
An older `yidam` refuses a manifest that uses the key, so update the pinned binary first.
See [RFC-0052 §2.7](rfcs/0052-receipt-revalidation.md).

### A pack's credential names the host it is sent to

**An `auth` entry takes `host`, and is sent only on a request to that host (#1596).**

`source check` now refuses a pack reaching two or more hosts with an unscoped credential.
Add `host = "<the publisher's host>"` to each entry in such a pack.
An unset scoped variable leaves the pack ready, and only requests to that host are refused.
See [Source packs](source-packs.md).

### `catalog-fetch --archive` reads the capture it adds

**Each added `wayback:` location now gets its own artifact record in the same commit (#1589).**

The report's archived row gains `sha256` and `matches`.
`matches` says whether the capture's bytes equal the source's.
A mismatch never fails the run; an unreadable capture is added with `matches` null.
A listed capture with no record from its location is read on the next run.
That covers captures added before this release, and reads that failed.
`matches` is null for a paginated source, whose capture is one page.
A digest is now skipped only when held from the same location.
A held record with no `from:` still blocks the digest from any location.
The report and the commit body say when that happens.
The `superseded` clock now counts a digest per location.
A location whose bytes change to another location's is a new edition.
See [`catalog-fetch`](cli-reference.md).

### `lint` names a set `escalate_after`

If `.yidam/config.toml` sets `[lint] escalate_after`, `yidam lint` now opens its report with one line.
The line names the key, its value and its file.
`--format json` carries the value as `gate.escalate_after`, absent when unset.
A corpus without the key sees no change.
A script that reads the text report's first line should skip this one.
See [configuration.md](configuration.md#a-set-value-is-named-where-the-build-fails).

### `catalog-fetch --archive` asks for the capture nearest the retrieved date

**The Wayback lookup now sends the `retrieved:` date of the bytes the entry holds (#1366).**

A re-run can add a different, older capture than before. New bytes still ask for today's.
The added location's description names the date asked for beside the capture date.
`--archive=url` also looks up `kind: url` locations. Bare `--archive` is unchanged.
A run that finds nothing to look up now says so on stderr.
See [`catalog-fetch`](cli-reference.md).

### The `courts` source pack

**The template ships `courts` 0.1.0, for court opinions and dockets (#1344).**
`courtlistener:` reads CourtListener's clusters, opinions and dockets, such as `courtlistener:clusters/105221`.
`caselaw:` reads a case from the Caselaw Access Project's static volumes, such as `caselaw:us/347/0483-01`.
See [Source packs](source-packs.md).

**`courtlistener:` needs `COURTLISTENER_TOKEN`, and sends it only to `www.courtlistener.com`.**
A `caselaw:` case needs no token, so the pack is ready without one.

**What changes for you: nothing, until you pin it.**
Add `courts@^0.1` under `prelude_sources`, then run `mise run yidam-vendor-update`.

### The `socrata` source pack

**The template ships `socrata` 0.1.0, for open-data portals (#1344).**
`socrata:` reads a dataset on any Socrata portal, such as `socrata:data.cdc.gov/bi63-dtpu`.
Its metadata names the rows as a `socrata-rows:` location, read page by page to the last row.
`arcgis:` reads every feature of an ArcGIS REST layer, such as `arcgis:sampleserver6.arcgisonline.com/arcgis/rest/services/Census/MapServer/0`.
See [Source packs](source-packs.md).

**A portal keeps no earlier version of a dataset.**
What was read is what the digest records, so the pack sets `ttl_days` to 90.

**What changes for you: nothing, until you pin it.**
Add `socrata@^0.1` under `prelude_sources`, then run `mise run yidam-vendor-update`.

### The `us-federal` source pack

**The template ships `us-federal` 0.2.0, for federal law and statistics (#1344).**
`ecfr:` reads a CFR section as it stood on a date, such as `ecfr:2024-01-01/40/60.1`.
`govinfo:` reads a GovInfo package's record, and names its PDF as a `govinfo-pdf:` location.
`uscode:` reads one US Code title, pinned to the release point that was read.
`fec:`, `fec-filing:`, `bls:`, `census:` and `census-api:` read FEC, BLS and Census records.
`eia:`, `irs:`, `nces:` and `ncei:` read an EIA, IRS, NCES or NCEI file by its path (#1608).
`irs-990:` reads one year's IRS 990 e-file index or zip, by `<year>/<file>`.
See [Source packs](source-packs.md).

**The FEC and the Census Data API need a key.**
Set `FEC_API_KEY` and `CENSUS_API_KEY`. Each is sent only to its own API host.

**What changes for you: nothing, until you pin it.**
Add `us-federal@^0.2` under `prelude_sources`, then run `mise run yidam-vendor-update`.

## cli/v0.27.0

### A plan lands once, as one commit per verb

**`yidam run` moves the branch once, after every operational step has run (#1536).**

Consecutive steps with one verb land as one commit, such as `compute: 8 steps — 23 files at <parent>`.
A tool that finds a step's commit by `: <step> ` in the subject now finds only a group of one.
The commit body names every step it carries.

A plan in which any operational step fails lands nothing.
Re-run it after the fix, and a calculator lands what it computed before.
A step that declares `ageing_days` runs again, and may give a different answer.
A branch that moves during a plan discards every step the plan had finished.

See [RFC-0067](rfcs/0067-one-landing-per-plan.md).

### Dated reads can become commit pins

**A new migration, `yidam migrate pins`, writes `commit:` on a `file` location from the read its entry's prose dates (#1527).**

It takes the last "read at <commit>" or "read again at <commit>" in the body.
The commit is written in full, with `repo:` when only one `path` dependency has it.
The prose is not changed. A read it cannot place is listed with its reason.

It is opt-in. Run `yidam migrate --dry-run pins` first.

### A coverage universe can report the nodes whose keys it dropped

**`[[due.coverage]]` takes `orphans` and `except` (#1526).**

With `orphans = true`, the coverage clock also lists each instance whose key no member names.
It respects `scope` and `matches`, and a stale or empty list reads no orphans.
`except` leaves out instances kept on purpose, by a property or by `label`.
Each instance it leaves out is counted in the detail.
A declaration without `orphans` reports exactly what it did.

### A coverage universe can be a registry kept as code

**`[[due.coverage]]` reads TOML, and a pinned source needs no fetch (#1525).**

`select` walks a TOML file with the path syntax it uses for JSON.
A file is TOML when its name ends in `.toml`.
A source with a pinned `file` location is read from that file at the pin's `commit`.
Nothing is fetched or cached for it.
When the file changes after the read, a zero gap reads as stale coverage.
Existing universes read as before.

### A symbol pin can be measured at the symbol

**A new non-default feature, `symbol-pins`, measures a pinned read that names a `symbol` by that item (#1524).**

Built with it, the read is due only when the named item's text changes.
An edit elsewhere in the file no longer makes it due.
Rust, Python and TypeScript files are parsed; every other file is read at file grain.
The released binary does not carry the feature, so the same reads come due as before.
The catalog clock's line for a symbol pin now names the symbol and the grain it read at.
A script that matches that line exactly needs updating.

### Prose that names a sibling's commit is reported

**A new check, `prose-commit-unpinned` (warning), reads prose under `.yidam/` for "at <hex>" (#1523).**

It reports a commit that this repository does not have.
The finding names the `path` dependency in `.yidam/tonpa.toml` that has the commit.
A commit in this repository is left alone, and `docs/` is not read.

The fix is to move the read into a `file` location with `commit` and `repo`.
A warning does not fail `lint`, so existing prose costs nothing until you next touch it.

### A pinned read comes due when its code changes

**`due`'s catalog clock measures a pinned `file` location by change, not by age (#1522).**

A pinned read is due when its file at the reference revision is a different object.
The reference is `HEAD` for this repository and the tonpa `rev` for a dependency.
`ttl_days` no longer applies to an entry whose every location is pinned.
Such an entry stops expiring in `due`, `lint` and `status`.

The `superseded` clock now treats a move of `commit:` as a new edition only if the file changed.
Re-dating a read of unchanged code asks nothing of the nodes that cite it.

### A `file` location can pin the commit it was read at

**A `file` location takes optional `commit`, `repo` and `symbol` keys (#1521).** An entry without them reads as before.

`commit` is the commit the file was read at, written in full. `value` is then a path from the repository's top level.
`repo` names a dependency in `.yidam/tonpa.toml`. Leave it out for this repository.
`symbol` names what was read. Its last segment must occur as a word in the file at `commit`.

Five checks resolve each pin, with one `git cat-file` per repository:

- `catalog-pin-unresolved` (error): the commit, the `repo` or the path is not there.
- `catalog-pin-ambiguous` (error): an abbreviated commit matches more than one commit.
- `catalog-pin-abbreviated` (info): the finding gives the full commit to write.
- `catalog-pin-symbol-missing` (warning): the symbol does not occur in the file.
- `catalog-pin-unchecked` (info): a shallow clone, or a dependency with no local checkout.

A binary older than this one ignores the new keys.

### The plugin's launcher honours `YIDAM_ROOT`

**Set `YIDAM_ROOT` to serve one corpus in every project (#1520).** The Claude Code plugin's
launcher served the git toplevel only, and refused any project without a `.yidam/`. It now
serves the directory `YIDAM_ROOT` names, as every other command that reads a corpus does. Set
it in the shell or in Claude Code's settings `env`. Unset or empty, nothing changes.

The corpus is the nearest `.yidam/` at or above the named directory, as for every other
command. A `YIDAM_ROOT` that is not a directory, or is in no corpus, is refused by name. Before,
the launcher ignored the variable, so a session could be refused while the variable named a
corpus.

A local build in `.local/bin/yidam` is still looked for in the project the session opened. It
is not looked for in the shared corpus. `YIDAM_BIN` and `PATH` still come first.

No variable needs threading through by hand. The launcher `exec`s the server with its whole
environment, `FASTEMBED_CACHE_DIR` and the `HF_*` variables included. Since #1516 the model
cache is under the corpus root by default, so a shared corpus finds its own cache.

The plugin is version 0.3.1.

### A corpus gate can check what is staged

**`graph-check`, `lint` and `regen --check` take `--staged` (#1519).** Each one checks the tree
the next commit would hold, which is the index, not the working tree. Unstaged edits and
untracked files are left out. The run happens in a scratch worktree of HEAD under the git
directory. Every check that reads history still reads it. The report names the repository,
never the scratch tree. No file you author moves.

A staged run needs a commit at HEAD and an index with no unmerged paths. `lint --staged` does
not combine with `--commits`, `--bless` or `--init-baseline`.

If a pre-commit script exports the index with `git checkout-index` before running the gates,
replace the export with `--staged`. The configuration page gives a reference script.

**`yidam doctor` counts a local hook as a gate.** Its `ci` check used to read only
`.github/workflows/`. It now also reads `pre-commit` and `pre-push` in the hooks directory git
uses, `core.hooksPath` included. A repository gated only by such a hook now passes `ci`. The
check names the hook and the checkouts it binds. A hook that is not executable is named
and does not count.

A pre-commit gate counts only when it carries `--staged`. The flag may sit in the hook or in
the `mise run` task it calls. Without it, the check names the gate and the missing flag. A
pre-push gate counts as written, with a note that it reads the working tree. A hook under the
git directory binds this clone and its linked worktrees.

Each staged gate checks out the staged tree once. Smudge filters other than Git LFS run for it.

### `vocabulary --check` exits 1 on a violation

**`yidam vocabulary --check <subject>` now exits 1 when the subject breaks a rule (#1518).**
It printed the verdict and exited 0 before, so a script reading the exit code refused nothing.
Listing mode, `yidam vocabulary` with no subject, still exits 0.

**A subject git wraps is judged by what the wrapper holds.**
`Revert "…"` and `Reapply "…"` are checked by the reverted subject.
`fixup!` and `squash!` are checked by the target's subject after the marker.
`amend!` is checked by the replacement subject on the first line of its body.
So `Revert "wip"` is refused, and `Revert "establish: a node"` passes.
`lint --commits` judges a revert the same way, and still reports an autosquash marker in history as unsquashed.

**Two subjects are not judged at all.**
A generated merge subject is exempt while a merge is in progress, read from `MERGE_HEAD`.
A commit whose staged paths are all `[object] paths` is exempt, as `lint --commits` exempts it.

**The MCP tool `check_subject` reads the repository the same way.**
Its contract is unchanged, and its `violations` now agree with `--check` on every subject above.
`recognized` still says only whether `verb` is in the vocabulary.
So a wrapped or exempt subject can read `recognized: false` with no violations; `violations` is the verdict.

See [the CLI reference](cli-reference.md).

### A git worktree reads the main checkout's index

**`retrieve` in a worktree answers by vector search (#1517).** `.yidam/index/` is gitignored,
so a `git worktree add` checkout had no index and answered every `retrieve` by keyword. A
worktree with no index of its own now reads the main worktree's. It does so only when that
index was built at the branch's HEAD or an ancestor of it. No file you author moves.

An index built on a commit the branch does not contain is refused, and `retrieve` degrades
under `no_index` as before. This happens when the main checkout rebuilds after the baseline
moves. `yidam doctor` names the refused commit. Merge the baseline, or run `yidam index-build`
in the worktree. A worktree's own index always wins.

**The MCP contract is 0.37.0.** The `corpus` capability block and every `retrieve` response
carry `index_source`: `local`, `shared`, `remote`, or null. On `retrieve` it is null whenever
`degraded` is true. `index-status --format json` gains `index_source` and `index_path`.

`export`, `bundle` and `index-push` still package only a worktree's own index.

### `retrieve` answers by keyword when the model cannot load

**A missing model no longer fails the call (#1516).** Before, `retrieve` returned an error when
the embedding model was neither cached nor downloadable. It now answers by keyword search.
`degraded_reason` is the new value `model_unavailable`. The MCP contract is 0.36.0.

A client that switches on `degraded_reason` should handle the new value. It describes a call,
as `remote_unavailable` does. The server retries the load on every search.

**The model cache moved to the corpus root.** It was `.fastembed_cache` under the working
directory. It is now `.fastembed_cache` under the corpus root, unless `[index] cache_dir` or
`$FASTEMBED_CACHE_DIR` names another place. A server started from another directory read the
wrong cache and downloaded the model again. If your model sits elsewhere, set the key:

```toml
[index]
cache_dir = "/srv/models"
```

**Seed the cache offline with `yidam model fetch --from <dir>`.** Copy a cache from a machine
that can download, then pass it. The command copies the files and checks the model loads.

The download still uses rustls with the bundled Mozilla roots. A gateway that re-signs TLS with
a private root still fails it. Seed the cache instead.

### `doctor` dates its offers, and a decline names its record

**`doctor` separates an offer from a defect (#1512, RFC-0066).** An offer is something a
release added since you adopted yidam. An undecided offer warns and names that release.
A declined one does not warn, so `--strict` passes it.

**`[doctor.declined]` declines an offer by its id, naming a decision record.** The ids are
offer ids, not check ids. A declined offer reads `declined`, and the report counts it.

```toml
[doctor.declined]
routes = "agents-by-hand"
```

A key naming no offer is listed under `unknown_declines`, and `--strict` fails on it.

**`[schema] owner = "repository"` says this repository writes `.yidam/schemas/`.** `yidam schema`
then writes nothing, and `--force` refuses. The `cli/v0.17.0` note (#1057) was wrong for such a repository.
It said to run `--force`, which replaces your schemas with the generic ones. A guard task
around `mise run schema` is no longer needed.

**`expire_after` in `.yidam/lint-baseline.yml` now wants a record.** Write one in
`.yidam/decisions/` stating the same `expire_after` in its frontmatter. Name it as
`expire_record`, and nothing else is owed. Without one, `lint` prints a warning. A record
stating another number fails the ratchet.

**`--bless` keeps the baseline's argument block, and each entry's `note:`.** You no longer restore
them by hand after a bless.

### A pin names its release, and `due` counts the releases since

**`.yidam.toml` gains a sixth field, `release` (#1511, RFC-0065).** It names the `cli/vX.Y.Z`
release the pin installs. `cli` still names the binary that wrote the file, which is often not
that one. Your next `mise run yidam-vendor-update` writes the field, and nothing else is owed.

**`template` reads differently after that re-vendor.** It names the nearest template tag and the
commits past it, as `v0.13.0+6`. It read `untagged` whenever the pin was not on a tag.

**`yidam due` has an eighth clock, `template`, and it reads the network.** It makes one bounded
`git ls-remote` against the pin's `origin` and counts newer releases. An origin it cannot reach
reads `undeclared` until you set an interval and `unmeasurable` after, so no exit code changes.
Declining the clock skips the read. Declare an interval to make it come due:

```toml
[due]
template_after = 1
```

A repository with no `.yidam.toml` reports no `template` row. A consumer that counted seven
clocks now sees eight wherever there is a pin.

### A generated corpus can declare itself a projection

**A corpus written by a program can now say so in `.yidam/config.toml` (#1510).**

Add a `[corpus]` table with `mode = "projection"` and `generated_by`, naming the producer.
The producer also writes `.yidam/corpus/corpus.toml` with an `id` on every run.
That id names the corpus in RDF subjects and vector keys, in place of the genesis hash.
Keep the id stable across runs, since a new id re-keys everything published.

In a projection, commands that write the corpus refuse and name the producer.
`doctor` skips its vendoring checks, and `status` reports `mode` and no genesis date.

Two changes apply to every corpus.
A class may declare `outgoing: optional` to exempt its instances from `orphan-out`.
Every command that reads a corpus takes `--root`, and `YIDAM_ROOT` names one when `--root` does not.

Nothing is owed by an authored corpus. See [RFC-0064](rfcs/0064-a-projected-corpus.md).

### tonpa pins a dependency's export, and `derive check` reads it at that pin

**A pinned path dependency may declare `export = "<file>"` (#1508, RFC-0063).**

`tonpa add <path>@<rev> --export <file>` reads the file at the pin.
It unpacks it to `.yidam/tonpa/<name>/export/` and hashes it in the lock.
It is refused when the corpus moved after the commit that last wrote the file.
With an export, `tonpa update` moves to the commit on HEAD's history that last wrote it.
`tonpa verify` fails an export the lock does not hash, and `tonpa install` hashes it.

**`query --dependency <name>` answers from a pinned path dependency at its locked commit.**

It reads exactly as `--root <path> --at <rev>` does, both taken from tonpa.

**`[[derive.records]]` holds a JSON file's span records as citations.**

Each record's node must resolve, and its span must be in the node's file.
Its governing quote must sit in one paragraph that carries a standing tag.
A pointer, or a mapping, matching nothing is `derive-record-unmatched`, an error.
See [Configuration](configuration.md#derive-records) for the mapping's keys.

**`[derive]` now refuses unknown keys.**

A misspelt key under `[derive]` fails every command that reads the config.
Fix the key, or remove it.

**`derive check --format json` gains `records`, the number of records matched.**

Hold it above zero in CI, so an older CLI that reads no records fails.
It is `0` with no mappings, and no other output changes.

### kuten check reads the corpus register

**`kuten check` and `practice` leave out a commit touching only `[object] paths` (#1507, RFC-0062).**

They read the same population `lint --commits` already reads.
`cohort` still counts every authored commit.
A corpus with no object declared reads exactly as before.
A path under `.yidam/` is corpus whatever the globs say.

**The verdict names what it left out.**

A line reads `register: 1432 object-only commit(s) left out ([object] paths)`.
The same line goes on to the unscoped phase and off-vocabulary shares.
The `--json` measurement gains four `object_only_` counts, each 0 with no object.

**A `PRACTICE.md` REGEN block may go stale.**

Its figures now count the scoped population, so run `yidam regen` once.
See [RFC-0062](rfcs/0062-kuten-reads-the-corpus-register.md) for the measurement behind the change.

### An open claim may say the record cannot answer it

**Write `[open — unanswerable: <reason>]` on an open claim the record cannot answer (#1506, RFC-0061).**

The reason is one of three: `not in the public record`, `out of scope` or `superseded`.
The claim stays open, listed and counted.
See [RFC-0061](rfcs/0061-unanswerable-open-claims.md) for why the list is closed.

**The questions clock in `due` stops counting a node once every open claim on it is marked.**

A marked question is named beside the count, as in `2 open, 1 unanswerable`.
With none marked, every `due` line reads exactly as before.
`status` names the count beside its open questions, and `--json` gains `unanswerable`.

**`open_questions` gains `unanswerable` and `reasons` (MCP contract 0.35.0).**

An entry whose every open claim is marked carries `unanswerable`, its first reason.
An entry with at least one marked carries `reasons`, every marked claim's reason.
Both are absent on a plain entry.

**`claim-tag-malformed` names two misuses of the form.**

A reason outside the three reads as a plain `[open]` and stays owed.
The word on a claim that is not open is no claim at all.
No corpus wrote the form before this, so no existing output changes.

### A long node is indexed as passages

**`index-build` now splits a long node's text into passages of at most 1,200 characters (#1505).**

Each passage is embedded on its own, so a phrase deep in a long node is findable again.
A node that fits in one passage is one row, exactly as before.
A search returns a node once, with the passage that scored best.
See [RFC-0060](rfcs/0060-embed-passages.md) for how the text is split.

**Rebuild the index with `yidam index-build`.**

The witness in `embed.config.json` now reads `format_version: "2"` and records its `passages`.
An index built before this keeps working, with every row read as passage 0.
`yidam doctor` reports such an index as stale and names `index-build`.
This release refuses an index whose `format_version` it does not know.

**Move the producer and every consumer of a shared remote index together.**

A rebuilt remote index keys a passage as `path#n`.
An older pin cannot resolve those keys, and several passages of one node can fill its results.
A consumer on this release refuses the older witness, so the mismatch is never silent here.

**`retrieve` gains `passage` (MCP contract 0.34.0).**

A vector result's `text` is the passage that scored, and `passage` numbers it from 0.
`k` counts nodes, not passages.
Keyword search and an index built before this answer 0.

**`index-status` gains `row_count`.**

`node_count` still counts distinct nodes, and `row_count` counts the passages they were split into.
An index built before this reports its `node_count` as its `row_count`, one row per node.

**`export-sqlite` writes one row per passage, with a `passage` column.**

A `vec0` query returns rows, so group by `path` to get one answer per node.
[Domain computers](domain-computer.md) shows the query.

**One new check, `node-too-many-passages`, warns on a node past 32 passages.**

That is about 38,000 characters of composed text, in any class.
The finding names the passage and character counts and suggests where the node splits.
This release is a minor bump.

### A table is a catalog entry that declares its columns

**A `dataset` entry may now declare its table with `columns:` and `key:` (#1504, RFC-0059).**

The entry's one `file` location must name a tracked `.tsv` or `.csv`.
Each column takes a `name` and a `type`: `string`, `number`, `date` or `ref`.
A column may also take `required`, `unit` and `values`, as a list property's `fields:` do.

```yaml
type: dataset
location:
  - kind: file
    value: data/sos-receipts.tsv
columns:
  - { name: report_id, type: string }
  - { name: line, type: number }
  - { name: amount, type: number, unit: USD }
key: [report_id, line]
```

**Three new checks read a declared table.**

`table-declaration-invalid` is an Error on a declaration that cannot be held to.
`table-shape` is an Error on a file that departs from its declaration.
`table-ref-unresolved` is a warning on a `ref` cell that names no node.
An entry outside `type: dataset` that carries `columns:` or `key:` is not read for either.
A `dataset` entry already using `columns:` for something else is reported by the first check.

**`yidam run` checks a declared table before it reads one and after it writes one.**

A failing read stops the step before it starts.
A failing write fails the run, and nothing is committed.
An undeclared table is read as before.

**The kit gains `table(path)` in Python and Rust.**

It reads a declared table into rows typed by its columns.
`yidam run` names the declarations in `$YIDAM_TABLES`, and the receipt records their digest.
An older pin sets no `$YIDAM_TABLES`, so `table()` refuses there; update the pin first.

**A markdown link may cite one row, as `sos-receipts.md#row=OH-2025-88412,3`.**

The fragment holds the key's values in `key:` order, joined by `,`.
`broken-prose-link` reports a key no row holds, or the wrong number of values.
An older pin reads the fragment as a heading anchor, and the link still cites the entry.
This release is a minor bump.

### A signal quoted in prose is a block that regen refreshes

**A new REGEN generator, `yidam signal`, writes one computed signal into prose (#1503, RFC-0058).**

In a node file, `yidam signal <name>` reads the node's own row.
Anywhere else, `yidam signal <node-ref> <name>` names the node first.
Three modifiers shape a number: `places=N`, `percent` and `grouped`.

```yaml
description: |
  Travels as <!-- REGEN: yidam signal travels_as -->open<!-- /REGEN --> below the impoundment.
```

**REGEN is now read in node files, inline blocks only.**

`regen --check`, `unclaimed` and `malformed-regen-block` all read `.yidam/corpus/` node files.
No node file held a REGEN block when this shipped, so no output changes until one is written.
`yidam run` refreshes every signal block in its `compute:` commit.
`yidam count` refreshes an inline count block in a node file too.
A write that would leave a node file unreadable as YAML is refused, and the file is kept.

**Readers strip the markers from node prose.**

`embed`, `export` and `lint`'s prose checks read a block's body and never its tags.
An older pin indexes the tags as prose without saying so.
That is why this release is a major bump.
Update the pin before writing the first block.

A corpus adopts the block by wrapping a quoted value in one whose body is that value.
The first `regen --check` passes, because nothing moved.

### A paragraph can be ruled not a refusal, and a corpus can ask to be asked

**A node may now declare `not_refusals:` beside `refuses:` (#1502, RFC-0057).**

Each entry's `span` quotes a paragraph a person ruled declines nothing.
`derive check` no longer proposes that paragraph as `derive-refusal-candidate`.
Neither list is read as the node's prose.

**`refusal-span-drift` now reports four more errors.**

It fails a drifted `not_refusals:` span, as it fails a drifted `refuses:` span.
It fails a span on either list that crosses a blank line.
It fails a span found in more than one paragraph.
It fails a paragraph that holds a span from each list.
No corpus declared a refusal when this shipped, so no existing corpus should see these.

**A new Info check, `refusal-undeclared`, runs only where a corpus asks.**

To turn it on, add this block to `.yidam/corpus/universal.yml`.

```yaml
refusals:
  propose: true
```

It names each paragraph that reads like a refusal and that neither list rules on.
It never gates, because about four in ten of the paragraphs it names are not refusals.

A corpus that keeps a refusal ledger can move it into its nodes.
Each `refusal` row becomes a `refuses:` entry, and each `not-a-refusal` row a `not_refusals:` entry.
An older pin reads `not_refusals:` strings as prose, so update the pin in the same commit.

### A run reads what a step wrote, and a kit writes it

**`yidam run` now refuses a step whose output would not read (#1501).**

Every `.yml`, `.yaml` and `.json` output must parse. The refusal quotes the failing line.
A file directly under `.yidam/computed/` must pass the rules `yidam doctor` applies to signal tables.
A computed `.yaml` is refused, because only `.yml` is read there.
Nothing is committed when a step is refused.

A step that already lands a parseable table is unaffected.
A report artifact, such as a TSV or a nested file, keeps every form it has.

**The prelude now ships a calculator kit under `.vendor/prelude/kit/`.**

It reads `$YIDAM_GRAPH` and writes a signal table, in Python or in Rust.
Add `.yidam/.vendor/prelude/kit/**` to a step's `reads` to import it.
See [the CLI reference](cli-reference.md).

### The watch ledger moves to its own branch

**`watch.yml` now commits its rows to a `yidam/watch` branch, not the default branch (#1500, RFC-0055).**

A quiet month was thirty heartbeat commits in a history every reader counts.
The ledger keeps its path and format, on an orphan branch that holds nothing else.
The `watch` job in `ci.yml` fetches it from there and reads it with the same gate.
The round's guard is stricter: the checkout may hold no change at all.

**What changes for you: nothing, unless your watch is armed.**
Copy both workflows from `sadhana/github/workflows/` and move the ledger in the same change:

```bash
git show HEAD:.github/watch/heartbeats.tsv > "$TMPDIR/heartbeats.tsv"
git switch --orphan yidam/watch
mkdir -p .github/watch && cp "$TMPDIR/heartbeats.tsv" .github/watch/heartbeats.tsv
git add .github/watch/heartbeats.tsv
git commit -m "establish: the watch ledger, moved off main"
git push origin yidam/watch
git switch -
git rm .github/watch/heartbeats.tsv
```

Then commit the deletion with the two workflows.
A ledger left on the default branch fails the gate, and the failure prints these commands.
Old watch commits stay in history; only new rounds go to the branch.

A watch of your own, with a gate that compiles its ledger in, can read it from `origin/yidam/watch` instead.

### REGEN refreshes ride in the commit that caused them

**`settle --merge`, `yidam run` and a new `yidam regen --fold` stop writing separate `regen:` commits (#1499).**

`settle --merge` writes the refreshed blocks into the merge, and `merged.regen` is always null.
Each `compute:` commit from `yidam run` carries the blocks it made stale.
`yidam regen --fold` amends the blocks into an unpushed HEAD, with a `Regen:` trailer.
The practice block now reads the history before the commit carrying it, so one reading shifts by one commit.

Run `yidam regen --check` after upgrading. Fold any stale block, or commit it with `--commit`.
See [RFC-0054](rfcs/0054-fold-derived-commits.md).

### A catalog entry no longer lists what cites it

**Run `yidam migrate --dry-run used-by`, then `yidam migrate used-by` (#1498, RFC-0053).**

It deletes every `used-by:` block from the catalog. `catalog-audit` still reports the citers as `cited_by`.
Read the names it says the list held and nothing cites. Each one is a stale name or a missing citation.
The migration writes nothing to git. Commit the change under the `migrate:` subject it prints.

`catalog-used-by-drift` is gone. `catalog-used-by-declared` warns on an entry that still declares a list.

`catalog-reconcile` is retired and leaves the built-in cluster steps. It writes nothing and exits 0.
Its report keeps `reconciled`, always empty. The next release removes the command.

`propose withdraw` no longer edits a catalog entry. In `catalog-audit`, `drift` is always null.

### A re-run that reproduces its receipt writes a note, not a commit

**`yidam run` no longer commits a receipt-only change when a re-run writes the outputs it already committed (#1497, RFC-0052).**

It appends a line to a note on the committed receipt, in `refs/notes/yidam-runs`, and the branch does not move.
A step whose input moved and whose answer did not is then fresh on the next run.
The JSON run report gains `noted` on each step. It is null when no note was written.

Notes are not shared by default. To share them, fetch the ref, merge with `cat_sort_uniq`, and push it.
`yidam doctor` warns when a clone holds notes no remote fetches. A new check, `run-output-stamps-input-commit`, warns about an output that contains its own input commit.

### A coverage universe can be narrowed, and its class scoped

**`[[due.coverage]]` takes two optional keys (#1495).** A table without them reads as before.

**`matches` filters a mixed list.** Point the clock at the published list itself, not at a copy
your fetcher filtered. Identifiers the pattern rejects are outside the universe. The detail
counts them:

```toml
matches = '^(HB|SB|HJR|SJR)\b'
```

**`scope` handles identifiers that repeat across periods.** Only an instance carrying the edge
covers a member. Declare one table per period:

```toml
scope = { relationship = "introduced-in", target = "general-assembly/136th-general-assembly.yml" }
```

If you added a property unique across periods only to suit the clock, `scope` replaces it.

### The kuten profile gives the right reason for an empty `thresholds`

**`KUTEN.md` no longer says escalation arrives as a policy override (#1361).** `escalate_after` is
this corpus's own `[lint]` setting in `config.toml`. A kuten still proposes no threshold. Only
the stated reason changed, so a re-vendor shows a three-line diff and changes no behaviour.

## cli/v0.26.0

### `due` reports a seventh clock, for what a corpus lacks

**`yidam due` and `yidam cycle` now report seven clocks (#1491).** The new one is `coverage`. It
stays `undeclared` until you declare a `[[due.coverage]]` universe, so no exit code changes. A
consumer that counted the clocks, or listed their ids, sees one more.

**If your corpus tracks a published list, declare it.** A session's bills and a body's meetings
are lists. Name the catalog entry that holds the list, how to read it, and the class that
should cover it. `select` takes a JSON path, and `column` takes a CSV header:

```toml
[[due.coverage]]
source = "lis-136-legislation-list"
select = "$.items[*].number"
class = "bill"
property = "number"
```

`due` then counts the members no instance carries, and `--format json` names each one. A list
past its TTL, or an empty one, cannot vouch for a zero gap. The clock reads `unmeasurable` there,
not `ok`.

### The MCP `open_questions` tool lists asks

`open_questions` over MCP now returns `asks` beside `open_questions` (#1486).
It is the same list `open-questions --format json` gives.
An ask is an open question to a dependency, kept under `.yidam/asks/<package>/`.
It is never counted among `open_questions`.

The MCP contract is now 0.33.0, and `asks` is required.
A server that has no asks sends `[]`.
Treat a missing `asks` as an older server, not as an empty list.

### `due` reports a sixth clock, and questions to another corpus have a home

**`yidam due` and `yidam cycle` now report six clocks (#1467).** The new one is `asks`. It stays
`undeclared` until you set `[due] asks_after`, so no exit code changes. A consumer that counted
the clocks, or listed their ids, sees one more.

**A question for a corpus you depend on now goes in `.yidam/asks/<package>/`.** You may have
kept such questions by hand, as a folder of drafts or a README table. Move each into its own file
there, with `pin:` and `status:` frontmatter. `lint` checks the header, and `due` tells you when
the dependency has moved past an open ask's pin. The format is in `agent-conduct.md`, under "When you
have a question for a corpus you depend on." `open-questions --format json` gains an `asks` array
beside `open_questions`.

## cli/v0.25.0

### A coined property type is now reported

**`property-type-unknown` warns on a `type:` that nothing reads (#1391).** Its values were never checked.
Known types are `string`, `text`, `ref`, `date`, `number`, `claim`, `quotation` and `list`.
For entries that are records, declare a `list` with `fields:`.
The finding is a warning and does not gate.

## cli/v0.24.0

### `phase settle --merge` writes the phase merge, and `max_open_proposals` is read locally

`yidam phase settle --merge` writes the merge that `settle` drafts. It is authored by `yidam phase`, with you as committer.
It refuses a phase that is not ready, or a baseline that has moved on. It also refuses a checkout that is not the commit.
`--summary "<text>"` replaces the drafted tally in the merge subject.
Plain `yidam phase settle` is unchanged and still commits nothing.

`[cluster] max_open_proposals` is now read by `yidam propose` and `yidam run`, against local `propose/*` branches.
At the cap, neither opens a new proposal branch. A corpus without the key sees no change.
See [cli-reference.md](cli-reference.md) and [configuration.md](configuration.md).

### New derivations may write proposals, where an identity allows it

New derivations ship `[serve] act = "when-identity"` in `.yidam/config.toml`.
`serve --mcp` then serves `propose` and `cycle` wherever a git author identity resolves.
Without one, the server still starts, with the read tools only.
It says why at startup and in every refusal of `propose` or `cycle`.
An HTTP bind beyond loopback is treated the same way.

An existing repository keeps what its file says.
Write `act = "when-identity"` under `[serve]` to adopt the new default.
`act = true` still refuses to start where a condition fails.

The MCP contract is now 0.32.0.

### Sessions now open with the loop's brief

New derivations ship `.claude/settings.json` with two Claude Code hooks.
The SessionStart hook prints `yidam cycle --brief` into the session.
The Stop hook records the round and tells you what each turn moved.

Run `yidam migrate scaffold` to add the hooks to an existing repository.
It creates `.claude/settings.json`, or adds the hooks to yours.
It refuses a settings file that already declares `hooks`.
Add the two entries by hand there, as `sadhana/root/claude-settings.json` does.

`yidam doctor` warns when a repository with a `CLAUDE.md` has no hooks.
The hooks run the binary in `.yidam/bin`, so pin a release that has `yidam hook`.
An older binary makes the hooks silent, never a failure.

### `cycle` can now say what moved since the last round

`yidam cycle --record` keeps this round under `.yidam/loop/<branch>.json`.
`yidam cycle --since-last` reports what arrived and what left since that record.
It covers findings, due clocks, stale steps, refs in flight and local proposals.
Each branch keeps its own record, and a detached HEAD keeps `HEAD.json`.

The directory writes its own `.gitignore`, so nothing in it is ever staged.
No migration is needed.

With no record, `since_last` is absent and `since_last_unread` says why.
Never read that as nothing having moved.

`yidam cycle --brief` prints a short report within a token budget.
The default budget is 500 tokens, and `--budget` changes it.
It refuses `--format json`.

Without these flags, `cycle` prints exactly what it printed before.

### `cycle` acts now say whether a command does them

Each act in `cycle`'s `next`, and each clock naming a remedy, now carries `kind`.
It is `tool` or `person`.
A `tool` act carries `argv`, and running it from the report's `root` is the act.
A `next` item also carries `targets`, naming the nodes, steps or refs it is about.

A loop can now run `tool` acts without parsing the prose `act` string.
Treat a missing `kind` as `person`, because an older `yidam` sends none.

The MCP contract is now 0.31.0.
Its `cycle` notes now also describe `stale_steps` and `stale_steps_unread`.

### `cycle` now reports stale manifest steps as owed

`yidam cycle` now reads `.yidam/capabilities.toml` the way `yidam run --dry-run` does.
A step whose receipt does not match the tip is listed under `stale_steps`.
It adds one `yidam run` act to `next`.

`cycle --strict` now exits nonzero on a stale step, as it does on a due clock.
A scheduled job using `--strict` may start failing where it passed before.
Run `yidam run`, or drop `--strict` if you only wanted the report.

When the steps cannot be planned, `stale_steps_unread` says why.
A detached HEAD is the common case, so CI checkouts will see it.

### `cycle` now spells an in-flight act `in_flight`

**`next[].source` for an in-flight phase is `"in_flight"`. It used to be `"inflight"` (#1439).** The schema always declared `"in_flight"`, so a validating consumer rejected any `cycle` report with a phase in flight.

**If you match on `source`, match `"in_flight"`.** This applies to a script or a prompt that reads `cycle --format json` or the MCP `cycle` tool. A match on `"inflight"` will stop finding anything.

## cli/v0.23.1

### The bootstrap skill is no longer vendored

**A re-vendor now removes `.yidam/.vendor/prelude/skills/` (#1435).** The bootstrap skill made your repository and never runs in it again.

**Delete the bootstrap row from `.yidam/skills/README.md` by hand.** It sits under *Inherited from prelude*, and its link now goes nowhere.
A re-vendor never rewrites that file, so nothing else will remove it.
Delete the whole table if that row was its only entry.

## cli/v0.23.0

### `index-build` embeds each record alone

**`index-build` now embeds one record per call (#1428).** Each record is embedded the way a query is.
Before, records went in batches of 256. Each vector then depended on the records batched with it.

**Rebuild your index with `yidam index-build`.** An old index still works, but its vectors sit slightly apart from its queries.
On one corpus, a record used as a query kept 92% of its top ten.

**A shared remote index should be rebuilt by every corpus that pushes to it.** Then all its vectors come from one build.

**The build is also faster and smaller.** One corpus took 23 seconds instead of 43, and 0.2 GB instead of 12 GB.
`[index] batch_size` restores batching, but its vectors drift from the queries again. See [configuration](configuration.md).

## cli/v0.22.0

### `type: list` is now a checked type

**A property declared `type: list` is now read (#1391, RFC-0050).** Before, `list` was a coined type and nothing checked it.
Its value must now be a non-empty list.
A single value not wrapped in a list is reported by `property-type`.

**`items:` and `fields:` say what each item is.** `fields:` declares a record, closed to keys it does not name.
A misspelled key in a record is now an error.
See [configuration](configuration.md) for the forms.

**A tag inside a property is no longer the node's standing (#1382).** Standing is read from top-level `type: claim` properties only.
To grade each entry, declare the property `type: list` with a `claim` field.
`claim-property-undeclared` now suggests exactly that.

**The warehouse contract no longer refuses a `list` property.** It gets no column, as a `claim` does.

## cli/v0.21.0

### Semantic retrieval is in every released binary

**`vector-read` joined the default feature set (#442).** Every install channel now carries `index-build` and semantic `retrieve`.
`yidam --version` lists `vector-read index` among its features.
The binary grows from about 23 MB to 56 MB.

**What changes for you: `retrieve` turns semantic once the corpus has an index.**
Run `yidam embed && yidam index-build`, or `yidam vault pull --index` where a vault holds one.
A corpus with no index answers by keyword, as before.
Semantic retrieval does not span `tonpa` dependencies; keyword retrieval does.

**On an Intel Mac, install ONNX Runtime 1.24 or newer.** `brew install onnxruntime` provides it.
The Homebrew tap installs it for you.
Elsewhere set `ORT_DYLIB_PATH` to a `libonnxruntime.dylib`.
Without it, only commands that embed fail, and each names the fix.

**On Linux, the release binaries now need glibc 2.39 or newer.** Debian 13 and Ubuntu 24.04 qualify.
Debian 12, Ubuntu 22.04 and RHEL 9 do not, and fail with `version GLIBC_2.39 not found`.
The cluster image moved to Debian 13 for the same reason.

**To keep the old build, install from source.** Pass `--no-default-features` with the other default features.
[Installation](installation.md#check-which-build-you-have) has the command.

## cli/v0.20.0

### Export an ontology to BigQuery and TextQL

**`yidam export --format warehouse` writes your ontology as a BigQuery contract (#1394).**
It writes one table per class, a link table per edge and a value table per closed set.
The first export writes `ddl/bigquery/0001_init.sql`.
A later export writes the next numbered migration, and refuses a change that would lose data.

**A feed maps a pipeline's landing table onto the contract.**
Declare one in `.yidam/warehouse/feeds/<feed>.yml`, and the export writes a `MERGE` script per table.
It refuses a feed that maps anything the ontology does not declare.

**`--with-corpus` adds your nodes as rows, and `--format textql` writes a TextQL Ontology folder.**
See [From a corpus to a warehouse](walkthroughs/corpus-to-warehouse.md) for the whole route.

**What changes for you: nothing, until you run the export.**
Never run a snapshot feed over an empty landing table, because it deletes every row that feed wrote.

## cli/v0.19.0

### `catalog-location-malformed` reports a `url` with a `#` fragment

**A `url` location that names a member with `#` is now a finding (#1352).**
A fragment never reaches the server, so `catalog-fetch` downloads the whole file.
The entry then reads as if it held only the part the fragment names.
The finding names the file actually fetched.

**What changes for you: a corpus holding such a location gets a new warning.**
Move the part after `#` under `members:` to read one file inside a zip.
See [Read a file inside a zip](source-packs.md#read-a-file-inside-a-zip).

### A file inside a zip is read as a reading

**A location can list `members:`, paths inside the zip it names (#1351).**
`catalog-extract` unpacks each into the cache and records it under the zip's `readings:`.
Each such reading carries `member:` and `by: unzip`.
See [Read a file inside a zip](source-packs.md#read-a-file-inside-a-zip).

**Lint refuses a member path that leaves the archive.**
`catalog-location-malformed` names a path with `..`, a leading `/`, a drive letter or a backslash.

**What changes for you: nothing.**
An entry without `members:` reads as before.

### Source packs that pin a mutable identifier

**A scheme can pin an identifier that names a moving target (#1343).**
Declare `[scheme.<name>.pin]` with `mutable`, `read`, `media`, `value` and `pinned`.
`source add` asks the read once, and writes the version it answered into the identifier.
See [Source packs](source-packs.md#when-an-identifier-names-a-moving-target).

**`archive` 0.2.0 adds `github` and `wikipedia`.**
`github:<owner>/<repo>@<ref>/<path>` is pinned to the commit the ref names.
`wikipedia:<lang>/<title>` is pinned to the article's current revision.
A bare `wayback:<url>` is pinned to the capture the archive names.

**`catalog-fetch` refuses the mutable form, with how to pin it.**
It never asks the read.

**The MCP contract is now 0.30.0.**
`resolve_source` returns the pinned identifier in `locations`, and `answered` counts the read.

**What changes for you: re-pin `archive` to use the new schemes.**
`archive@^0.1` does not admit 0.2.0. Change it to `archive@^0.2`, then run `mise run yidam-vendor-update`.
Every `wayback:<timestamp>/<url>` location resolves as before.

### Source packs that read a listing or a catalog

**A scheme can resolve through a page that lists its files (#1342).**
Write `resolve = { listing = "…", match = '…' }`, or `resolve = { dcat = "<host>" }` for a DCAT-US `data.json`.
Use one where a release date or a fresh path in the address defeats a template.
See [Source packs](source-packs.md#when-no-template-reaches-the-file).

**`source add` writes the file it picked into the identifier.**
The location reads `scheme:local-id@<pin>`, and `catalog-fetch` follows only the pin.
An identifier in such a scheme without a pin is skipped, with a message saying how to pin it.

**A `resolve` without `template` now parses.**
A pack with no `template`, `listing` or `dcat` still fails `source check`, now with that message.

**The MCP contract is now 0.29.0.**
`resolve_source` returns the pinned identifier in `locations`, and `answered` counts a page read.

**What changes for you: nothing.**
Every template pack resolves as before.

### Source packs that read a paged answer to its end

**A scheme can declare `paginate` (#1341).**
Name the offset parameter, the record array, and how to know the last page.
`catalog-fetch` asks for every page, and records one artifact holding every record.
See [Source packs](source-packs.md#when-a-service-answers-in-pages).

**`catalog-fetch` refuses an answer with `exceededTransferLimit: true` from a scheme without `paginate`.**
The refusal is a finding on the entry, and the run fails.

**What changes for you: nothing, unless an entry fetched a cut-short answer.**
Such an entry recorded the first page only. Declare `paginate` on its scheme, and fetch it again.

### `catalog-location-malformed` checks identifiers against your packs

**Once you enable a source pack, identifier locations are held to it (#1328).**
`yidam lint` reports a scheme that no enabled pack declares.
It also reports a local id that the scheme's `pattern` refuses.

When a template pack declares the scheme, the finding names that pack.
For example, `wayback:` names `archive`. Pin it under `prelude_sources` to clear the finding.

**What changes for you: nothing, until you pin a pack.**
A corpus with no packs is checked for the `scheme:local-id` shape alone, as before.

### `doctor` checks that your binary was built at the pin

**`yidam doctor` has a new `commit` check (#1324).**
It compares the running binary's build commit with `.yidam.toml`'s `commit`.
They agree when one hash is a prefix of the other.

**What changes for you: a stale `.yidam/bin/yidam` now fails `doctor`.**
That is the binary a re-vendor leaves behind when nobody rebuilt it.
The finding names both commits. Run `mise run yidam-build` to repair it.

A repository with no `.yidam/bin/yidam` gets a warning instead, since another `yidam` answered.
A binary that records no build commit also warns, because nothing can be compared.

### The `scholarly` and `archive` source packs

**The template ships its first two source packs (#1320).**
`scholarly` reads papers by `doi:`, `pmc:` and `arxiv:`, through Crossref, Europe PMC and arXiv.
`archive` reads Wayback Machine snapshots and Internet Archive items.
See [Source packs](source-packs.md).

**One `source add --fetch doi:…` reaches a paper's open-access full text.**
The DOI leads to a `europepmc:` location, and that one to `pmc:` when Europe PMC holds the text.
`catalog-extract` then reads the full text as plain text, without the reference list.

**`scholarly` requires `YIDAM_CONTACT`.**
Every request it makes names that contact, and it waits three seconds between requests to one host.

**What changes for you: nothing, until you pin a pack.**
Add `scholarly@^0.1` or `archive@^0.1` under `prelude_sources`, then run `mise run yidam-vendor-update`.

### `search_sources` and `resolve_source` over MCP

**`serve --mcp` answers two source-pack questions, and writes nothing (#1319).**
`search_sources` is `yidam source search`. `resolve_source` is `yidam source add --dry-run`.
Both sit at a new `sources` tier, true where the corpus enables a pack.
The MCP contract is now 0.28.0. See [MCP server](mcp-server.md#asking-a-source-pack-and-writing-nothing).

**`[serve] offline_sources = true` answers both from the packs' recorded fixtures.**
Each answer says which route it took, in `answered`.

**What changes for you: nothing, until you enable a pack.**
A client that pins the contract version sees 0.28.0, with `sources` in the capability block.

### Source pack transforms, and `readings:` on a catalog artifact

**A source pack's scheme may name a `describe` and an `extract` transform (#1318).**
Each is a `.glu` file under the pack's `transforms/`, run in the calculator arm's closed prelude.
The binary parses the response as JSON, XML or CSV and hands the transform the parsed value.
`yidam source check` admits each transform and runs it over the scheme's fixtures.

**Transforms need the `source-transforms` feature, which is outside the default build.**
It implies `calculators-gluon`, and adds 3 packages and 0.12 MB over it.
A build without it checks the rest of a pack, and says it did not check the transforms.

**`catalog-extract` records a reading under `readings:`, not `text:`.**
Each reading names its digest, its media type, and what took it in `by:`.
An artifact fetched from an identifier whose pack declares `extract` is read by that transform.
A build without `source-transforms` reports that artifact as skipped.

**What changes for you: nothing you must do.**
An entry that holds its reading under `text:` keeps it, and lint and the vault still read it.
A PDF that already has a `text:` reading is not read again.

### `catalog-fetch` follows identifiers through source packs

**`catalog-fetch` now fetches a `kind: identifier` location through the pack declaring its scheme (#1317).**
An identifier no enabled pack declares is skipped, as before.
See [Fetching an identifier](cli-reference.md#fetching-an-identifier).

**Every request now names the tool in its User-Agent.**
Set `YIDAM_CONTACT` to an email address or URL to add it there.
A pack with `contact = "required"` fetches nothing without it.

**A refused request now fails the run.**
A non-success status is recorded under `refused` and not retried.
Before, it stopped the whole run with an error.

**`[transport] auth` now names where each credential goes.**
Write `{ env = "VAR", header = "Name" }` or `{ env = "VAR", query = "param" }`.
`source check` now reports a bare variable name as an error.

**`--archive` adds the nearest Wayback capture as a pinned location.**
It needs an enabled pack declaring the `wayback` scheme.

### `yidam source list`, `search` and `add`

**`yidam source add doi:…` writes a draft catalog entry from a pack (#1316).**
It follows the scheme's `then` chain and records each identifier as a location.
The entry is `obtained: false`, and its body is the pack's eight prompts, unanswered.
Each entry is its own `catalog:` commit. `--fetch` then runs `catalog-fetch` on it.

**`yidam source search <pack> <query>` prints the identifiers a pack's search answers with.**
A pack declares that endpoint in a new `[search]` table. `source check` holds it to the format.
See [Source packs](cli-reference.md#source-packs).

**Set `YIDAM_CONTACT` before asking a pack that requires a contact.**
It goes in the user agent. `source list` shows what each pack needs and whether it is set.
`--offline` answers from a pack's recorded fixtures and asks nothing.

**What changes for you: nothing, until you enable a pack.**

### Source packs, `prelude_sources`, and `yidam source check`

**A source pack names a family of sources by identifier, such as `doi:` or `pmc:` (#1315).**
It is a directory holding `pack.toml` and `entry.md`, with optional `transforms/` and `fixtures/`.
See [Source packs](cli-reference.md#source-packs) for the format.

**`yidam source check` holds every pack and every pin to that format, offline.**
It exits nonzero on an error, so a repository that writes its own pack runs it in CI.

**`prelude_sources` in `.yidam/decisions/proposals.yml` pins the packs a re-vendor copies.**
Write `<pack>@<range>`, or `<pack>@<range> from <repo>@<commit>` for another corpus's pack.
`mise run yidam-vendor-update` copies each into `.yidam/.vendor/sources/`.
It refuses a pin the pack's version does not meet, and then changes nothing.

**What changes for you: nothing, until you pin a pack.**
A repository with no `prelude_sources` vendors no packs, and `source check` passes.

### Catalog locations gain `identifier`, and the catalog gains four types

**A catalog location can be `kind: identifier`, with a value of `scheme:local-id` (#1314).**
For example, `doi:10.1167/tvst.8.5.14` or `pmc:PMC6753881`.

`kind: doi` and `kind: pmc` are still reported by `catalog-location-malformed`.
The finding now names the fix, `yidam migrate locations`. Run it with `--dry-run` first to see each rewrite.
A value that is a URL is reported and left for you to rewrite.

**The catalog `type` set gains `statute`, `report`, `standard` and `document`.**
`yidam lint` now reports `catalog-type-unknown` at `Warn` for any other word.
`primary` is reported too, because it names a standing, not a form.
Nothing maps it for you: pick the type that fits each source.

### The SDKs are no longer vendored

**The SDKs moved from `yidam/prelude/sdks/` to `yidam/sdks/` (#1311).** The prelude copy no longer carries them.
The next `yidam-vendor-update` deletes `.yidam/.vendor/prelude/sdks/`, which held 66 to 377 files.
It does so even when the pinned ref predates the move.

**What changes for you: probably nothing.** No derived repository we know of builds the vendored SDKs.
If yours depends on one by path, depend on the published `yidam-core` crate instead.
Its manifest now sits at `yidam/sdks/rust/Cargo.toml` upstream.

### Every scaffolded CI job downloads yidam before compiling it

**The privacy job and both release jobs now download a released binary first (#1308).**
Before, they cloned yidam and compiled it at every pin, released or not.
Only the `corpus` job tried the download.

**What changes for you depends on the file.**
The privacy job sits in `ci.yml`'s `YIDAM:CI` region, so your next re-vendor brings it.
`release.yml` is yours, so take the new `.github/workflows/release.yml` on upgrade.
Its `guard` and `bundle` jobs then skip the toolchain whenever your pin has a release.

`index.yml` still compiles, because no release carries `--features index`.

### A re-vendor takes the newest release, not the origin's HEAD

**`yidam-vendor-update` now pins the newest `cli/v*` release by default (#1308).**
A release is a pin `yidam-build` can download, so no compiler runs.
An untagged pin compiled the CLI from a clone, in every repository that took it.

**What changes for you: your next re-vendor may land on a release, not on main.**
To keep pinning unreleased main, run `YIDAM_REF=HEAD mise run yidam-vendor-update`.
A repository pinned ahead of the newest release is refused rather than rolled back.
The refusal prints both commands: stay on main, or take the release on purpose.

`yidam-vendor-status` and the CI staleness report now measure against the newest release too.

### A kuten profile with a populated `policy` slot is refused

**A kuten proposes no severities, and a profile that tries is no longer read (#1305).**
The `policy` slot was parsed and then ignored, so a proposed severity reached nothing.
The policy layer decides disclosure only. Nothing in it changes a check's severity.

**What changes for you: nothing, unless you author a kuten profile.**
Every shipped profile carries `proposes_overrides: []`, which still parses.
A non-empty list now stops `kuten check` with an error, and `doctor` warns. Both name the slot.

### `check-diff` stops offering a candidate on a repeated suffix

**Some words are no longer compared when `check-diff` looks for a near-miss (#1298).**
Such a word ends three or more of the report's type names and appears nowhere else in them.
Nine error types are no longer each offered `margin-of-error` because they share `error`.
The finding rows are unchanged; only the `nearest` lead goes.

## cli/v0.18.0

### `index-build` moves into `vector-read` and needs no protoc

**`index-build` no longer writes a LanceDB table, so building an index needs no protoc (#1287).**
Nothing ever read that table. Every reader decodes `corpus.arrow`, which `index-build` now writes directly.

`index-build` is now in the `vector-read` build. `index` is kept as an alias for it.
An install with `--features index` or `--features full` still builds, without protoc.

A `vector-read` build now lists `index` in `yidam --version` and the report's `features`.
A client that read `index` as "this build needs protoc" should read it as "this build can make an index".

An index built before this upgrade is still read. Its `corpus.lance/` directory is no longer used.
The next `index-build` removes it.

### `yidam run` plans every epistemic step last

**A run that both lands and proposes now proposes at the head it leaves (#1237).**
Before, a proposal planned between two landings named a head the branch had already passed.
The next run found no `propose/<head>` for the new tip, and proposed again.

**What changes for you: nothing to do.** Dependencies still run first. A step's report may list in a new order.

### The cluster base creates the executor's token secret

**`yidam/cluster/base` now creates `yidam-<corpus>-run.service-account-token` (#1237).**
Without it, every pod of a generated workflow waited in `Init` on a mount that never arrived.

**What changes for you: move your base reference to this release's tag.** An overlay that copies the base needs the secret too.
See [cluster-runs.md](cluster-runs.md#apply-it).

### Regenerate a cluster workflow

**A workflow from `yidam cluster workflow` stopped after its first landing (#1237).**
Its expressions named hyphenated tasks with a dot, which Argo could not resolve. Nothing failed, and the run waited.
They now name each task in brackets, as `tasks['land-x']`.

**A run not admitted now ends Succeeded, not in Error.** Each task waits for the one before to succeed.
A skipped `pin` used to let the first step start and read an output nothing wrote.

**A `CronWorkflow` now lists its time under `spec.schedules`.** Argo Workflows 4 refuses the old `spec.schedule`.
Argo 3.6, the oldest version the run supports, reads either form.

**What changes for you: regenerate every committed workflow.** Run `yidam cluster workflow` again with the flags you used.

### `cluster status` reports what a run did, from records

**`yidam cluster status` lists a corpus's recent cluster runs (#1236).** For each run it gives the admission and its reason.
Each step is landed, proposed, refused with the lander's reason, or not reached. Each gather peer has its outcome.
It reads the records Argo keeps on each `Workflow`, through `kubectl`, and never a log.
See [cluster-runs.md](cluster-runs.md#when-something-looks-wrong).

**A refused landing now writes a record to `--out`.** The record holds `refused` and the lander's reason, and the pod still fails.

**What changes for you: nothing, until you upgrade the image.** A lander from an older image writes no refusal record.
`status` shows its refusals as `failed`, pointing at the pod's message.

### A push can submit a cluster run, and every run holds a per-corpus mutex

**`yidam cluster workflow --on-push github` writes an Argo Events `EventSource` and `Sensor` (#1235).**
A push to the branch submits the same run the cron does, and the run asks `admit` first.
The lander's own push submits a run too, and that run finds nothing owed.
See [cluster-runs.md](cluster-runs.md#run-on-push).

**Every generated workflow now holds a mutex, `yidam-<corpus>`.** Two runs of one corpus queue instead of racing.
The field is `synchronization.mutexes`, which needs Argo Workflows 3.6 or later.

**What changes for you: regenerate your workflow, on Argo Workflows 3.6 or later.** A manifest written before this upgrade still runs, without the mutex.
Running on push is opt-in. It needs Argo Events and the `streamflow-on-push` overlay's two extra objects.

### An S3 vault can assume a role by web identity

**A vault can use a role from IRSA instead of a stored key (#1234).** The `default` vault
assumes `AWS_ROLE_ARN` with the token in `AWS_WEB_IDENTITY_TOKEN_FILE`. Another vault names its
own with `YIDAM_VAULT_<NAME>_ROLE_ARN` and `…_WEB_IDENTITY_TOKEN_FILE`. It never inherits
`AWS_ROLE_ARN`. The remote index reads `YIDAM_INDEX_ROLE_ARN` the same way. See
[cli-reference.md](cli-reference.md#s3-compatible-stores) and
[cluster-runs.md](cluster-runs.md#two-vault-backends).

**What changes for you: nothing, unless you opt in.** Keys you export for a vault still win over
an injected role. A vault given both its own role and its own keys is now refused. `doctor` now
says where each vault's credentials come from.

**Fenced clusters need STS.** Pods that assume a role call STS first. Add its interface
endpoint's addresses to `[cluster.egress] sts`, then regenerate the policies.

**Update the image first.** An older binary refuses `.yidam/config.toml` once it holds
`[cluster.egress] sts`.

### The lander can push as a GitHub App

**`yidam cluster land` can push with a short-lived GitHub App token instead of a deploy key
(#1233).** Set `[cluster] git_auth = "github-app"` and `[cluster.github_app] app_id`. Put the
App's key in the write secret as `private-key.pem`. The lander mints a token for the one
repository, with `contents: write`, and pushes over HTTPS. See
[cluster-runs.md](cluster-runs.md#push-as-a-github-app).

**What changes for you: nothing, unless you opt in.** Deploy keys stay the default. To switch,
regenerate your workflow. If you set `[cluster.egress] remote`, include the GitHub API's
addresses too.

**Update the image first.** An older binary refuses `.yidam/config.toml` once it holds
`git_auth` or `[cluster.github_app]`.

### Cluster pods are labelled by what they may reach, and a new command fences them

**`yidam cluster workflow` labels every pod, and `yidam cluster network-policy` writes the
policies that select them (#1232).** Each pod carries `yidam.dev/corpus` and `yidam.dev/egress`:
`remote`, `vault` or `internet`. A step pod, where a calculator runs, reaches the vault and
nothing else. `catalog-fetch` now runs from its own template, `step-catalog-fetch`.

**What changes for you: regenerate your workflow.** Then set the API server's addresses in
`[cluster.egress] executor` and write the policies into your overlay. An `s3://` vault also
needs `vault`. See [cluster-runs.md](cluster-runs.md#limit-what-each-pod-reaches). Without a
CNI that enforces NetworkPolicy, the policies apply and enforce nothing.

**Update the image first.** An older binary refuses `.yidam/config.toml` once it holds
`[cluster.egress]`.

### Every generated cluster pod is bounded, and every run is cleaned up

**`yidam cluster workflow` now writes resources, a deadline, retries and cleanup (#1231).**
Each pod requests 250m CPU and 512Mi memory, is limited at 2 CPU and 2Gi, and fails after an hour.
`pin`, `survey` and `step` retry twice. `land` never does. Argo deletes a pod that succeeded,
and a workflow a day after it succeeds or a week after it fails.

**What changes for you: regenerate your workflow.** Set other sizes in `[cluster.pod]` and
`[cluster.cleanup]`. A calculator can set its own under `[capability.<name>.cluster]`.
See [cluster-runs.md](cluster-runs.md#resources-deadlines-and-cleanup).

**Update the image first.** The pods read `.yidam/config.toml` and `.yidam/capabilities.toml`.
An older binary refuses either file once it holds one of these tables.

### Every generated cluster pod meets the `restricted` Pod Security Standard

**`yidam cluster workflow` now writes a security context on every template (#1230).**
Each pod runs as uid 1000, with a read-only root filesystem and no capabilities.
It writes only to two `emptyDir` volumes, `/tmp/yidam` and `/home/yidam`, and a `file://` vault.

**What changes for you: regenerate your workflow.** A manifest written before this upgrade still runs.
It is refused by a namespace that enforces `restricted`. See [cluster-runs.md](cluster-runs.md#a-restricted-namespace).

### A cluster corpus deploys with one `kubectl apply -k`

**The objects around a generated workflow are now a Kustomize base and overlay (#1229).**
The service account, both git secrets and the vault claim come from `yidam/cluster/`.

**What changes for you: `docs/cluster/argo-rbac.yml` is gone.**
Its objects live in the base, which your overlay names by URL at your `cli/v*` tag.
Copy the streamflow overlay, set its prefix to your corpus, and add your key files.
Then run `kubectl apply -k`. See [cluster-runs.md](cluster-runs.md#deploy-a-corpus).
Objects you already created keep working, since the names are unchanged.

### Each corpus on a cluster names its own secrets and service account

**`yidam cluster workflow` now names every object for its corpus, as `yidam-<corpus>-<role>` (#1228).**
Two corpora in one namespace used to share `yidam-git-write`, so either lander could move the other's refs.

**What changes for you: a regenerated workflow refers to new names.**
Your cluster still holds `yidam-run`, `yidam-git-read`, `yidam-git-write` and `yidam-vault`.
Recreate each under its new name, and apply the Kustomize overlay in [cluster-runs.md](cluster-runs.md#deploy-a-corpus).
Or keep the old names by setting them in `[cluster.names]`. See [configuration.md](configuration.md#cluster).
Keep old names only when one corpus runs in the namespace.

### A gather runs on a cluster, and each peer's answer has a receipt

**`yidam cluster workflow` now adds a gather's tasks for each file in `.yidam/gathers/` (#1217).**
Each peer is asked in its own pod, and nothing but the lander holds a git credential.

**What changes for you: a local `yidam gather` now commits receipts too.**
They land at `.yidam/runs/gather/<name>/<peer>.yml`, one per peer that answered or came back empty.
A gather branch you already proposed holds none, so a repeat run builds a different tree.
Pass `--force` to replace it, or delete the branch first.
A corpus without `.yidam/gathers/` gets the same workflow as before.

### `regen` and `vault push` author their own commits

**`yidam regen --commit` and `yidam vault push --commit` write the `regen:`, `index:` and `bundle:` commits (#1215).**
Each commits only the tracked files it changed, under its own author, and commits nothing when nothing changed.
It refuses a file that already has uncommitted edits.

The index workflow now runs `yidam vault push --index --commit` and pushes. Its `Commit the lock` step is now `Push the lock commit`.
Take the new `.github/workflows/index.yml` on upgrade. `index-build` and `bundle` still commit nothing, because their output is gitignored.

### An interval's target may mark its line of holders finished

**`interval:` accepts `complete:`, naming a property on the `exclusive_over` target (#1213).**
Write `complete: line_complete` on a tenure class, and `line_complete: true` on each finished office.

The new `interval-gap` check then warns on a span inside that line held by fewer than it seats.
Spans before the first holder and after the last are not gaps. Targets without the mark are unchecked.

### A calculator the corpus cannot run yet is declared, not stubbed as a skill

**A capability in `.yidam/capabilities.toml` may omit `run` (#1184).** It parses as declared and not built.
Every `yidam run` plan holding it is refused by name, and nothing lands.

The bootstrap now declares an unrun calculator there instead of writing a skill stub in `.yidam/skills/`.
An existing calculator stub can move the same way. Declare its `reads`, `writes` and `verb`, then delete the skill.
Until it gains a `run`, a bare `yidam run` refuses the whole manifest.

### `lint` reports a skill that does not say whether it is built

**`yidam lint` now reports `skill-status-unstated` at `Info` (#1182).** It names each skill in `.yidam/skills/` whose `status:` is missing.
It also names a skill whose value is neither `built` nor `stub`.

Every skill written before #1063 is reported after this upgrade. Nothing gates on it.
Add `status: built` or `status: stub` to each one, then run `yidam skills-index`.

### The consumption record names the nodes `retrieve` returned

**A `retrieve` line in `.yidam/record/calls.jsonl` now carries `node_ids` (#1020).**
It lists the ids `retrieve` returned, in rank order. Every other tool records `null`.

`yidam record` uses them to name the corpus nodes no recorded `retrieve` returned.
Its JSON report gains `consumption.reach`, which is `null` over a record written before this change.
A line without the key is still read. Nothing needs to change in a corpus.

### `yidam record --fold` commits the consumption record

**The record `[serve] record` keeps can now reach the history (#1018).**
`yidam record --fold` counts the new lines of `.yidam/record/calls.jsonl` into `.yidam/consumption.json`.
It commits that file alone, as one `refresh:` commit on the current branch.
The commit is operational, so no proposal branch and no author are involved.

The file is never truncated. The fold remembers how many bytes it counted, and takes only complete lines.
A line a server writes during the fold is counted by the next one.
With nothing new to count, the fold writes no commit, so it can run on a clock.

`yidam record` now reads the committed counts and the file together.
Its JSON report gains `consumption.folded`, which is `0` in a corpus that has never folded.
Nothing needs to change in a corpus until you choose to fold.

### `serve --mcp --http` can require a bearer token

**Set `YIDAM_SERVE_TOKEN` or pass `--token-file`, and every request needs the token (#939).**
A request without it gets `401` on every path. Nothing changes until one is set.

**What changes for you: check the environment you serve from.** An empty `YIDAM_SERVE_TOKEN` now refuses to start.
So does setting the variable and `--token-file` together.

A token does not lift the loopback rule for `[serve] act`. See [mcp-server.md](mcp-server.md#a-bearer-token).

### A bind off loopback warns at startup

**`serve --mcp --http --bind` with a non-loopback address now prints a warning (#939).**
The transport authenticates nobody. Anyone who reaches the port can call every read tool.
The warning names each served tool, and the two repairs.

**What changes for you: nothing, unless you watch stderr.** The server still starts and answers.
Bind `127.0.0.1`, or require a bearer token. A token silences the warning.

### Domain libraries are vendored beside the prelude, not inside it

**The domain libraries moved from `yidam/prelude/domains/` to `yidam/domains/` (#934).** The prelude copy no longer carries them.
`yidam-vendor-update` copies only the domains named in `prelude_domains` into `.yidam/.vendor/domains/`.
Without that key, it keeps the domains this repository already vendored.

**What changes for you: a vendored domain changes path.** The next re-vendor moves it from `.yidam/.vendor/prelude/domains/<domain>/` to `.yidam/.vendor/domains/<domain>/`.
Re-point any `crates/Cargo.toml` path or `packages/` dependency that names the old path.
A repository that vendors no domain sees no change.

### Every vector index needs rebuilding

**The embedding runtime moved to fastembed 7, and it embeds into a different vector space (#536).**
Its ONNX Runtime is newer, and the quantized kernels answer about 3e-4 differently per dimension.
The TypeScript SDK moved with it, because transformers.js 4.3 answers the same way.

**What changes for you: re-run `yidam index-build`.** Re-run `yidam index-push` too if you push one.
Until then, semantic `retrieve` reports `stale_contract` and answers with keyword search instead.
It does not rank against vectors from the old space. An index built before the witness existed is not checked.
`yidam index-verify` reports `mismatch` on an old index, and `match` once it is rebuilt.

### `yidam dispatch` runs an agent seat as a run

**`yidam dispatch <question> --seat <name>` runs the elector a seat declares in `.yidam/sangha/dispatch/<name>.toml` (#477).**
The position lands on a `propose/*` branch with a receipt of what ran. The seat's registry row must already record that model, version and config hash.

**What changes for you: nothing, unless you dispatch a seat.** `.yidam/sangha/dispatch/` is new and absent by default.
`yidam lint` gains `elector-receipt-disagrees`, a warning that is silent until a dispatch receipt exists.
See [cli-reference.md](cli-reference.md) for the declaration's shape.

### `yidam gather` asks pinned peers a question

**`yidam gather <name>` runs the question in `.yidam/gathers/<name>.toml` against each `tonpa` peer (#476).**
Each peer's answers land as `cites:` on one `?` question node, on a `propose/*` branch.

**What changes for you: nothing, unless you write a gather.** `.yidam/gathers/` is new and absent by default.
No existing command changed. See [cli-reference.md](cli-reference.md) for the file's shape.

### `yidam cluster` runs the manifest on Argo Workflows

**`yidam cluster workflow`, `admit`, `pin`, `step`, `land` (#475, RFC-0026 §7).** The same
run as `yidam run`, one pod per act. `workflow` generates the Argo manifest from
`.yidam/capabilities.toml` and `[cluster]` in `.yidam/config.toml`. The step pod holds no
credential that can move a ref; only the lander does. [cluster-runs.md](cluster-runs.md) is the
deployment guide, for a `file://` vault that needs no credentials and for `s3://`.

**What changes for you: nothing, unless you deploy it.** `[cluster]` is a new config table and
is absent by default. No existing command changed its behaviour.

**Every workflow also runs the catalog.** `catalog-fetch`, `catalog-extract` and `catalog-reconcile`
run ahead of your manifest's steps. A manifest that declares one of those names has no workflow.
Rename the capability.

**Receipts are now `format_version: 2`.** A receipt can record `version`, and `image_digest` on a
cluster. The digest is recorded only for an image pinned by `@sha256:`. Version 0.17.0 reads these
receipts unchanged.

### `check-diff` offers fewer nearest names

**A `nearest` candidate now needs a shared root of five characters, up from four (#390).**
Across fourteen derived corpora, more than half of the four-character candidates were wrong.
Most shared a truncation such as `stat`, offering `status` for `statement`.

**What changes for you: fewer candidates, and no findings.** Every `unmodelled-concept` row is
still reported. A few right candidates on four-letter words are gone, such as `vote`.

## cli/v0.17.0

### An interval's target may seat more than one

**`interval:` accepts `capacity:`, naming a property on the `exclusive_over` target (#1205).**
Write `capacity: seats` on a tenure class. Then an office with `seats: 3` may have three
holders at once. A target that omits the property holds one. Quoted digits such as `"3"` count.
A value that is not a whole number of at least one is reported on the target.

`interval-overlap` now reports each holder once, naming every earlier holder it overlaps. It
used to report once for each overlapping pair.

### A class may declare its interval

**`interval:` names an instance's start and end (#1201).** Write `start:` and `end:`, each a
`date` property the class declares. Add `exclusive_over:` with a relationship from `edges:`.
No two instances may then link one target by it at once.

A new `interval-overlap` lint check is an error for each overlapping pair, and for an end before
its start. Intervals are half-open. They compare as `query` orders dates, at the precision both
sides share. So `1893` and `1893-06-01` meet rather than overlap. An absent end is still open.

Nothing changes until a class declares `interval:`. A declaration with a misspelled key, or no
`end:`, is a malformed class.

### A new version of a source names the nodes that read the old one

**`yidam catalog-fetch` names every node citing an entry when it records a new version (#1200).**
A new version is a digest from a location the entry already held a digest from. The report and
the `refresh:` commit both list the nodes. The JSON row gains a `superseded` list.

**`yidam due` gains a fifth clock, `superseded`.** It lists each node citing a source that has
changed since the node was last committed. Set `[due] superseded_after` in days to let it come
due. A commit touching the node discharges it. A new text reading of a PDF is not a new version.

Nothing needs changing. The clock reads `undeclared` until the key is set, and still reports
what it measured.

### F2 rewrites the moved node's own links

**An editor rename between classes now re-relativizes the moved node's links (#1193).** Before,
F2 moved the file and rewrote inbound links. It dropped every edit to the moved node itself. A
link written as `./sibling.yml` was left pointing into the wrong class. `yidam rename` was not
affected.

*What to do.* Run `yidam lint` after any cross-class F2 rename made before this release.
`graph-check` reports each link it left dangling.

### A class rename keeps its instances' ages

**`yidam migrate class` writes `moved-from:` into every instance it moves (#1192).** Before, a
class rename restarted both commit counts for each instance. Every orphan's escalation clock
reset. Every open question dropped off `due`'s overdue list.

The line is the one `yidam rename` writes, for example `moved-from: ../gage/canyon-outlet.yml`.
An instance that already declared one has it replaced. The migrate plan lists each line it adds.
The JSON report gains a `moved_from` list. Class renames made before this release are not
backfilled.

### A renamed node keeps its ages

**`yidam rename` writes `moved-from:` into the node it moves (#1180).** Before, a rename
restarted two counts of commits. One is how long nothing has cited a node, which `orphan-in`
escalates on. The other is how long a question has stood `[open]`, which `due` reads. A renamed
overdue question dropped out of `due` entirely, and its clock read Ok.

The new line names the old path the way a `target:` does, for example
`moved-from: ../concept/low-flow.yml`. Both counts now carry across the move. A move that also
adds a citation or answers the question still ends that count. F2 in an editor writes the same
line. A second rename replaces it.

A move made without the command still restarts both counts. To keep them, add the line by hand
in the commit that moves the file. Moves made before this release are not backfilled. The
`rename` JSON report gains a `moved_from` object.

### A quotation of a PDF is checked against a text reading

**New command, `yidam catalog-extract` (#1172).** It takes a text reading of each PDF artifact.
It files the reading in the vault cache and records it under the PDF as `text:`. It commits the
change as `extract:`.

**Lint compares a quotation of a PDF with that reading.** Before, every such quotation was
`quotation-unchecked`. Now a span missing from the reading is `quotation-span-drift`, an error.
Run `catalog-extract` on the machine that holds the PDFs, then run `yidam lint`.

**Nothing changes until you run it.** A PDF with no reading stays `quotation-unchecked`. An older
binary ignores the `text:` key.

### `yidam rename` moves a catalog entry

**`yidam rename catalog/old new` renames a catalog entry (#1159).** Before, the command
took corpus nodes only. Renaming an entry by hand left every edge `source:` naming its old
stem, which `edge-source-unresolved` then reported.

The command now moves `.yidam/catalog/old.md` to `new.md` and rewrites every citation of it.
An edge `source:` is rewritten in the spelling its author used, stem or path. A markdown link
under `.yidam/` that resolved to the entry is re-relativized from the file that holds it. That
covers node prose, other entries, decision records and the catalog README. On the largest
corpus we measured, one rename rewrote 107 citations across 41 files. Lint was identical
before and after.

Anything that names the old file without linking it is reported and not rewritten. The
report's `corpus_dir` is `.yidam` for a catalog entry, and `from` and `to` read
`catalog/<name>.md`. `--dry-run` prints the plan and changes nothing. Nothing changes for a
corpus node rename.

### An edge `source:` counts as a citation

**`catalog-uncited` and `verified-unsourced` read edge sources (#1158).** Before, only a
`links:` target or a prose link to a catalog entry counted as a citation. An entry cited only
from edge `source:` values was reported uncited. A node whose `[verified]` claim rested on such
an edge was reported unsourced. Yet `edge-source-unresolved` resolved every one of those edges.

Now the resolver every citation count shares reads edge sources too. It admits the same two
catalog spellings: the entry's file stem, or a path written as a `target:` is. `catalog audit`
and the MCP claim surface read the same function, so their counts move with the gate's.

Two checks may change on upgrade. `catalog-used-by-drift` compares an entry's hand-written
`used-by` list to the nodes citing it. More citations can mean more drift. On the largest corpus
we measured it rose from 79 to 86 findings, all Warn. `catalog-unobtained-but-cited` is Error and
now fires for an edge resting on an `obtained: false` entry. No corpus we measured had one.

### The graph report says what omitting a property costs

**A new field, `omission`, on each class property in `yidam graph --format json` (#1155).**
Its value is `gates`, `reported` or `licensed`: the verdict `missing-property` gives when an
instance omits the property. Before, the report carried only `required`, one bool. A property
marked `required: false` and one that said nothing both arrived as `false`. The web
editor labelled a licensed omission **reported**.

`required` is unchanged. The web editor reads `omission` and labels a licensed property
**allowed**. Against a binary older than the field, it labels a `false` property **does not
gate** rather than guessing. Nothing changes for a corpus.

### `doctor` asks whether the ontology ever stated its contract

**A new `contract` check (#1078).** It warns when no property in the ontology says `required:`.
It also warns when no class with edges says `edge_policy:`. Either way, `missing-property` or
`unlicensed-edge` can warn there and never gate.

Writing the key is the answer, whatever its value. `required: false` counts, and so does
`edge_policy: characteristic`. One class answering answers for the whole ontology.

It is a `warn`, so `doctor` still exits 0. **`doctor --strict` does not.** Of 16 derived
ontologies measured, 14 warn.

`doctor --only <id>` reports only the named checks. `yidam-vendor-update` runs
`doctor --only contract` after it re-vendors. A binary that predates the flag prints nothing
there, so the first re-vendor after an upgrade may stay quiet.

### Lint warns on a node linked only to its class

**`only-instance-of` is a new warning (#1072).** It reports a node whose only link is to its
own `.ont.yml`. The finding names the relationships its class declares. Add one of them to
the node, or delete the node if it is a stub.

A class the ontology names only as an edge's target is a leaf by design. Its instances are
exempt. The warning never fails the gate.

### A `quotation` property type

**A property may be declared `type: quotation` (#1070, RFC-0046).** Its value names a catalog
entry in `of:` and holds the copied words in `span:`. Add `sha256:` when the entry holds more
than one artifact. `quotation-span-drift` fails when the entry's cached bytes lack the words.
`quotation-unresolved` fails when `of:` or the pin names nothing. Where the bytes are not in
this machine's vault cache, or are not text, `quotation-unchecked` reports it at Info. A CI
runner with no cache sees only Info findings.

Nothing changes until a class declares the type. A corpus that coined `quotation` for itself
is now checked against this shape. `yidam rename` rewrites `of:` with the entry.

A quotation's `of:` is a citation of its entry (#1174). `catalog-uncited` and
`verified-unsourced` count it, as they count an edge `source:`.

### Lint reports a decision or a URL nothing registers

**New Info finding, `decision-uncited` (#1068).** It reports a decision record nothing in the
repository refers to. A markdown link to the record counts. So does its path, `decisions/<stem>`,
named in any file git tracks, code included. A `links:` target or an edge `source:` naming its
`id:` counts. So does a `decision/<id>` entry in `references:`, or another record's `supersedes:`.
Text inside a REGEN block, or in a vendored or generated region, does not count. Across 13
derived corpora, it reported 29 of 346 records. Info, not a gate: your exit code does not change.

**New Info finding, `source-unregistered` (#1068).** It reports a URL in a node or a catalog
body that no catalog `location:` covers. A location covers its own path and every path beneath
it on that host. A corpus that declares no `url` or `url_template` location is not read. To
clear a finding, register the source, or add the URL as a `location:` on its entry. Info, not a
gate: your exit code does not change.

### An edge `source:` is resolved

**A new Error check, `edge-source-unresolved` (#1067).** Before, lint checked only that a
`verified` edge wrote a `source:`. A value naming a renamed or nonexistent catalog entry passed.

Lint now resolves the value on every edge that writes one, whatever its tag. Three spellings
resolve: a catalog entry's file stem, a path written the way `target:` is, or a decision
record's `id:`. Every edge source in every derived corpus we measured already resolves. A
corpus that writes none has nothing to do.

If the check fires, the finding names the edge and the value as written. Rename the value to
the entry's current stem, or baseline the finding.

### The scaffolded `.gitignore` ignores `.vscode/settings.json`

**The yidam extension writes this file itself (#1065).** At activation its vendor guard marks
`.yidam/.vendor/**` read-only. Its schema wiring adds the `yidam schema --settings` mapping. Both
land in `.vscode/settings.json`. A `git add -A` then commits the file. Three derived repositories
did.

*Why that matters.* Other extensions write machine paths into the same file, such as a Python
interpreter under your home directory. A tracked copy publishes the next one.

*What to do.* A new repository gets the rule at genesis. It matches at any depth. An existing
repository can copy it from `sadhana/root/gitignore`. If the file is already committed,
`git rm --cached .vscode/settings.json` untracks it. The extension re-applies the guard in every
window, so no protection is lost. To keep sharing the file on purpose, add
`!.vscode/settings.json` after the rule.

### `skills-index` reports whether a skill is built

**A skill's frontmatter may say `status: built` or `status: stub` (#1063).** `yidam
skills-index` adds a Status column and a count line above the table. A skill that says neither
is reported as `unstated`, never as built. The bootstrap now writes `status: stub` into each
calculator stub it leaves.

After this upgrade, `yidam regen --check` reports `.yidam/skills/README.md` as stale. Run
`yidam skills-index` and commit the table. Every existing skill reads `unstated` until you add
the field. Nothing gates on the value.

A built skill that another derivation also wrote can now be sent upstream. `upstream.md` names
the `from:derived-skill` label and its template.

### `yidam schema` leaves a schema file it did not write alone

**Repo-owned schemas (#1057).** Every file `yidam schema` writes now carries a marker in its
`$comment`. When a target in `.yidam/schemas/` has no marker, the run refuses before writing
anything, and names the files. A repository that compiles its own, stricter schemas into that
directory keeps them. It needs no guard task around `mise run schema` any more.

Files an earlier release wrote have no marker either. The first run after this upgrade
refuses them. If this repository writes its own schemas, the refusal is correct. Declare
`[schema] owner = "repository"` in `.yidam/config.toml` instead (see
[Configuration](configuration.md)). Otherwise `--force` replaces those files with the generic
ones. Run it once, and commit the result:

```sh
yidam schema --force
```

`yidam schema --settings` is unchanged. It reads no schema file and writes none.

### `required: false` silences `missing-property`

**An omission the class licensed is no longer a warning (#1055).** Before, `missing-property`
warned on every omitted property that was not `required: true`. A property marked
`required: false` warned the same as one that said nothing.

It is now silent on `required: false`. A property that says nothing still warns, and
`required: true` still gates. To accept a standing `missing-property` floor, write
`required: false` on the properties an instance may omit. No baseline is needed.

### A re-vendor names the workarounds it makes unnecessary

**Cited issues (#1054).** Record a workaround with the upstream issue it works around, as
`yidam#587` or as the issue's URL. After a re-vendor, `yidam-vendor-update` lists each cited issue that a commit at
the new pin fixes. The workaround for it can go. `git grep yidam#587` finds it.

It reads tracked files only, and skips `.yidam/.vendor/` and `.yidam/corpus/`. It needs no
network beyond the clone the re-vendor already makes.

### A re-vendor now reaches `ci.yml` and `CLAUDE.md`

**Scaffold regions (#1054).** Genesis installs `.github/workflows/ci.yml` and `.claude/CLAUDE.md`
once. Until now no re-vendor touched them again. So a gate added upstream never reached your CI.

The scaffold now marks the part of each file that is yidam's. In `ci.yml` that is the `privacy`
and `corpus` jobs, between `# <!-- YIDAM:CI -->` and `# <!-- /YIDAM:CI -->`. In `CLAUDE.md` it is
the template's sections, between `<!-- YIDAM:CLAUDE -->` and `<!-- /YIDAM:CLAUDE -->`.
`mise run yidam-vendor-update` rewrites each region from the scaffold at the new pin. It never
reads the rest of the file.

An existing repository has no markers. Install them once, then re-vendor:

```sh
yidam migrate --dry-run scaffold   # see what each region takes in
yidam migrate scaffold             # do it
mise run yidam-vendor-update       # fill the regions
```

Commit the migration as a `migrate:` commit. **Anything inside a region is replaced.** A step you
added to the `privacy` or `corpus` job shows in the re-vendor's diff as removed. Move it to a job
of your own, outside the markers.

A workflow with neither job gets an empty region, and the re-vendor fills it. A `CLAUDE.md` with
none of the template's headings is yours, and is left unmarked. The migration refuses when one of
your sections sits between two of the template's. Move it, then run it again.

`yidam doctor` has two new checks. `scaffold` warns while a file has no region. `ci` warns when no
workflow runs a corpus gate. It reads `.github/workflows/` only, and follows a `mise run` into
your own `mise.toml`.

### A node may declare a refusal, and `derive check` holds an argument to it

**`refuses:` is a named node field (#1053, RFC-0045).** It lists the sentences in which a node
declines an inference. A new `refusal-span-drift` lint check is an error when one quotes text
the node's prose no longer holds. A corpus that declares no refusals sees nothing new.

**`yidam derive check` reads artifacts under `[derive] paths`.** Without that key, it reads
nothing and passes. With it, every memo or dossier there needs a `reach:` and `cites:` spans.
It must also answer each declared refusal in a paragraph it cites.

SDK parity moves 0.16.0 → 0.17.0 and `yidam-core` 0.10.0 → 0.11.0, for the new field. An SDK
that predates it keeps `refuses:` in `extra`, where nothing reads it.

### `export --format llms` prints instead of writing `llms.txt`

**Stdout by default (#919).** Without `--out`, `yidam export --format llms` wrote `llms.txt` at
the repository root. A reader who only meant to look at the corpus got an untracked file.

It now prints the pack to stdout. The summary line goes to stderr. With `--out`, nothing
changes. A script that reads `llms.txt` after the export needs `--out llms.txt`.

### A domain article is checked, as the genesis commit holds it

**Four new checks read `.yidam/constitution/` (#593, RFC-0047).** Bootstrap now writes a
constitutional augmentation there, with its Rego rule and cases. `yidam lint` reads each rule
from the genesis commit. `domain-article-violated` fails on a rule's refusal.
`domain-article-edited` fails when a file there differs from the genesis commit.
`domain-article-unproven` warns on a rule with no cases, or a failing case.
`domain-article-unverifiable` warns in a shallow clone, where no rule is read.

**Nothing changes without the directory.** No derived repository has one yet. An article appended
to the vendored `CONSTITUTION.md` did not survive `yidam-vendor-update`, and none was found.

### A resolution record must name its rounds and positions

**New check, `resolution-deliberation-unrecorded` (#592).** It names a resolution record missing
`rounds:` or `positions:`. It also names a `rounds:` that is not a count of at least one.
PROTOCOL.md has asked for both fields since 2026-08-20. No record in any derived repository
carries them.

**Old records warn. New ones gate.** Git ancestry decides which is which. A record gates when the
commit that added it descends from the commit that put `rounds:` into your PROTOCOL.md. A
repository bootstrapped after 2026-08-20 has that line from genesis, so every record it adds
gates. A repository whose vendored PROTOCOL.md lacks the line only warns, until it re-vendors.

**The repair is two lines of frontmatter.** Write `rounds: 1` if the loop ran once. List every
position file the loop read under `positions:`. A shallow clone cannot see the ancestry, so there
every finding warns.

## cli/v0.16.0

### A multi-line value leaves an inline block that shares its line

**The marker contract (#1137).** `update_regen` wrote a value that holds a newline in block
form. Block form is read by line. The open tag must start its line, and the close tag must
stand alone on its own. An inline block inside a sentence has neither, and the rewrite broke it
two ways. With text before the open tag, the tag became prose and the block was never read
again. With text after the close tag, the next run read on to a later block's close tag. It
then wrote over that block too.

Such a block is now left as it is. An inline block with its line to itself still takes the
block form. SDK parity moves 0.15.0 → 0.16.0.

**What changes for you: nothing, unless a generator returned more than one line into a block
inside a sentence.** No generator does today. `count` returns one number. If one does, `yidam
regen` leaves that block unchanged and `regen --check` does not report it. Move the block onto
a line of its own.

### `AGENTS.md` reads by occasion, and a new generator writes it

**`yidam routes` (#972, RFC-0039).** A new derivation's `AGENTS.md` no longer lists every
prelude file to read before acting. It carries a `<!-- REGEN: yidam routes -->` block instead:
what every occasion reads, then one heading per occasion, each a list of section links. An
occasion is named by the commit verb it ends in. The block is rendered from
`.yidam/.vendor/prelude/routes.yml`, so a re-vendor brings the new routes and `regen --check`
reports a stale block.

An existing derivation's `AGENTS.md` has no markers, and a generator writes nothing where it
finds none. So `yidam regen` leaves the file as it is, and the whole-file list keeps working.

### `yidam migrate routes` puts the routes block into an existing `AGENTS.md`

**`yidam migrate routes` (#1135).** Re-vendor first, so the prelude carries `routes.yml`. Then:

```sh
yidam migrate --dry-run routes   # see which list it replaces
yidam migrate routes             # do it
```

It replaces the bullet list under *Before taking substantive action* with the rendered block.
No other line of the file changes. Commit the result as a `migrate:` commit. From then on,
`yidam regen` keeps the block current, and a stale one fails `regen --check`.

It refuses when the heading is missing or has no list under it. So does a bullet in that list
linking anything but a vendored prelude file. That line is yours.
Each refusal prints the block to paste by hand. `yidam doctor` warns under `routes` until the
block is there.

### The skills README no longer explains where `judge` went

**`sadhana/skills/README.md` (#1077).** The scaffold's skills README ended with a paragraph
about `judge`. It said the skill used to be listed there, and why it left. That is a note about
the template, and every repository installed it at genesis. A reader there has never met
`judge`.

`judge` scores runs of yidam's own bootstrap test harness. It lived in `prelude/skills/`, so
every derived repository vendored it. The bootstrap skill also read it before starting work.
In `cli/v0.2.0` it moved to `yidam/tests/`, beside the harness that calls it. A derived
repository has no copy of that harness.

**What changes for you: nothing.** New repositories get the table only. In an existing
repository, the paragraph under "Inherited from prelude" in `.yidam/skills/README.md` can be
deleted.

### A scaffold for watching a source, where unreachable is not unchanged

**`sadhana/github/workflows/watch.yml` (#1073).** A derived repository polled a source on a
schedule. For 24 rounds the source was unreachable. The job saw no diff, so the build stayed
green.

The new workflow runs a round you write at `.github/watch/round`. It appends one row per round
to `.github/watch/heartbeats.tsv`, and commits nothing else. A round that crashes, or prints no
verdict, is filed `unreachable`. A `watch` job in `ci.yml` reads the ledger. It fails after
seven unreachable rounds in a row, or seven days with no round.

**What changes for you: nothing until you arm it.** The workflow ships with no schedule. The
gate runs only when the ledger exists. An existing repository can copy both workflow changes
from `sadhana/github/workflows/`. The header of `watch.yml` says how to arm it.

### `yidam lint` reads the artifact's links into the corpus

**`broken-object-link` (#577, RFC-0028 Erratum 6).** A repository declaring `[object] paths`
holds a corpus and an artifact that cite each other. A node's link into the artifact was already
checked. A link from a crate README to a node was read by nothing. Deleting the node left it
dead, and no finding named the README.

**What changes for you: new warnings, if you declare an object.** `yidam lint` now reads the
tracked `.md`, `.rs` and `.ts` files `[object] paths` claims. Each relative link into `.yidam/`
must resolve. A dead one is a warning at the line that holds it. Warnings do not fail the
build, and `escalate_after` cannot raise these. Fix the link, or drop it if the node is gone
on purpose. A `#L` range on such a link is now held by the line-citation checks too. A
repository without `[object] paths` sees nothing new.

**`kuten check` gains a `coupling` field.** It counts the links each way. For nodes, decisions
and catalog entries, it says how many the artifact cites and how many cite it. It is `null`
without an object, and for a `projected` corpus. The field is not required in the report
schema, so output from an older CLI still validates.

### A derived repository overrides inherited tasks from `mise.overrides.toml`

**The scaffold ships an include slot for overriding inherited tasks (#1064).** A task in
`mise.toml` cannot override one from `mise.yidam.toml`. In mise, an included task wins over the
file that includes it. Among includes, the later one wins. A repository that needed to replace
an inherited task had to invent a second include. It also had to learn that rule. New
repositories now get `mise.overrides.toml` at genesis, empty and listed last. No vendor update
writes it.

**What changes for you: nothing, unless you want the slot.** An existing repository keeps its
`mise.toml`, which the vendor update does not rewrite. To adopt it, list the file after the
inherited layer:

```toml
[task_config]
includes = ["mise.yidam.toml", "mise.overrides.toml"]
```

A missing include is skipped without a word, so the line is safe before the file exists. A
repository that already keeps its own override include can keep it, or rename it. Do not use
`mise.local.toml`: mise also loads that name as a config file and warns about every task in it.

### `migrate value` renames one value of a closed set

**A value of a declared `values:` set can be renamed as one event (#1120).** Declaring a set
closes it. So `creek` → `stream` could not be done in two steps. Renaming the declaration
first puts every instance in violation. Renaming the instances first puts them outside the
set. `yidam migrate value <class> <property> <from> <to>` does both halves together. It
rewrites the item on the declaration and the value on every instance holding it. It writes a
migration record. Quoting follows what was written. A value outside the set is refused. So is
a rename onto a value already in the set.

### A class declares a closed value set, and `property-type` holds instances to it

**`values:` on a `string` property (#1052, RFC-0044).** A class could not declare the set of
values a property admits. So 40 properties across seven corpora spelled one in the
description, as `extant | demolished | ruin`. Nothing read it there. 33 instances held a
value outside the set their own class documented. A `string` property now declares the set as
`values: [extant, demolished, ruin]` beside `type:`. Declaring it closes it.

**What changes for you: nothing until a class declares a set.** No corpus carries `values:`,
and a property without one is unbounded, as before. Once a class declares the set,
`property-type` reports every instance holding a value outside it and names the set. The
finding gates, as the check always has. Each report is one of two things. A value the set
should have carried is one line on the declaration. Prose in a token field is a value to
restore. The match is exact: `In operation` is not `in operation`. The compiled class schema
now carries the set as `enum`, and the gate is no looser than the schema.

**`migrate retype` into `string` is held to the set.** A set on any other type is carried and
ignored, so it starts to bind at the retype. An instance outside it is reported and blocks
before anything is written.

**A class file carrying `values:` is refused by every earlier CLI.** The class-file schema is
closed. An older CLI would compile the set to nothing and validate the drift as fine. Upgrade
before adopting the field. SDK parity moves 0.14.0 → 0.15.0 and `yidam-core` 0.9.0 → 0.10.0.
Both are for the new `OntologyProperty.values` field, which every compiler emits.

### `phase settle` refreshes the REGEN blocks, and a `gates` generator writes the gate table

**`yidam phase settle` (#1066).** Closing a phase requires the REGEN blocks to be current, and
`settle` never touched them. Every repository ran `regen` by hand one commit before the phase
commit. In the reporting corpus that was 101 of 118 phase commits. `settle` now asks what
`regen --check` asks, refreshes what is stale, stages it, and asks again. The printed sequence
opens with the `regen:` commit when there is one to write.

**What changes for you: a phase with a stale block is not ready.** `settle` used to say
*ready* over a block CI would have called stale. It now says *not ready*, with the remedy.
A block no generator writes is not ready either. Nothing is refreshed from a checkout that
differs from `HEAD`. `settle` names the files and the sync instead. A block generated from
that tree would not hold against the commit. The report carries a `regen` object: what
passed, what is stale, what was staged, and what was dirty.

**`yidam gates` (#1066).** A new generator, run by `yidam regen` with the others. It writes
a table of every `run:` step in `.github/workflows/ci.yml` into the README's `yidam gates`
block. The scaffold's README carries the block in place of the sentence that named three
gates by hand. An existing repository adds the block where that sentence is, and runs `regen`.

### A declared gluon calculator is now refused by `yidam lint`

**`yidam lint` (#1099).** A capability declaring `run = { gluon = "..." }` was only checked when
it ran. A script at a path that does not exist, or one invoking a macro, was quiet until the
step. `lint` now refuses all three failures from the manifest, without invoking a calculator.

The three are reported as separate checks. `calculator-script` covers a path that does not read
and a script invoking a macro. `calculator-scope` covers a name the closed prelude does not bind.
`calculator-type` covers a script that is not `Corpus -> Computed`.

**What changes for you: a corpus with a broken calculator now fails `lint` where it passed.** The
repair is the one the step would have demanded anyway. Nothing here is a new rule about what a
calculator may say — `lint` and `run` call one admission function.

**`calculator-scope` and `calculator-type` need a typechecker.** They are absent from the report
of a binary built without `calculators-gluon`, which is the one `install.sh` downloads. A build
that held no script to the prelude should not report that it did. `calculator-script` is text, so
it gates in every build.

Bless either of the two from a full build and lint from a light one. The entry is carried
(#1114). The light run did not ask the check, so it neither compares the entry nor reports it
stale. It prints the ids it did not ask. A blessing from the light build keeps the entry too.
The same holds for `unrecognized-verb` without `--commits`. An entry under a check no build has
any more is still stale, and still fails.

### A re-fetched artifact record keeps the `redistributable:` the entry already carried

**`yidam catalog-fetch` (#1074).** A record's `vault:` and `redistributable:` are decisions a
person makes. A fetch left both blank on every record it wrote. That is right for a first
capture: nothing an HTTP 200 establishes is a licence. It was wrong for a re-capture. A source
you had cleared produced a new record silent on the question. `vault push` then refused the new
bytes, and one licensing decision had to be re-entered by hand per edition.

Both fields are now carried forward from the entry's latest record for that same location. The
`refresh:` commit body names each field it carried and the digest it came from. A licence on a
new record is reviewable as continued rather than established.

**What changes for you: a re-capture may now arrive already cleared.** The assertion is still
yours. The command reproduces the record you wrote and never invents one. A first capture is
unchanged and still records neither field. Only the latest record for a location is consulted.
Change your answer and every edition after it inherits the new one.

**Entries whose latest record the old command wrote need one edit.** That record is silent, and
a silent record carries nothing forward. Nothing here can tell a silence you intended from one
the command left, so it does not guess. Put `redistributable:` on the newest record for that
location once, and `vault:` if you had one. It carries from there. A record with no `from:` names
no location and is never a source for a carry. Those are written by hand or by a bulk importer.

### A REGEN block written on one line stays on one line

**The marker contract (#1094, RFC-0043).** `update_regen` wrote every block the same way. A
newline after the open tag, the content, a newline before the close tag. A block written inside
a sentence came back as four lines, the sentence broken across them. That is the shape
RFC-0043's `count` generator needs, and the reason no generator writes one today. A block whose
body holds no newline is now written back without newlines. It stays where its author put it.

**What changes for you: nothing, unless you had already written one.** No generator emits an
inline block today, so no existing document changes shape. If you hand-wrote one and watched
`yidam regen` unwrap it, it will now survive. A value holding a newline of its own still goes
back in block form. It cannot fit on the line. A body that did not match its form would be
rewritten on the next run.

### `update_regen` finds the block `scan_markers` sees

**The marker contract (#1094).** The two halves of the contract located a block differently.
`scan_markers` required the open tag to begin its line. `update_regen` searched the bytes and
took the first *prefix* match. Three consequences, all silent:

- A block in the middle of a line was invisible to the reader and rewritten by the writer.
- A block at column 0 whose close tag sat alone on a line swallowed the *next* block too.
- `update_regen` matched a command that merely began with the one asked for.

There is now one locator. `update_regen` asks `scan_markers` for every block. It updates each
one whose command is *equal* to the one requested — every one, not the first.

**What changes for you: a document with two blocks for the same generator now updates both.**
That was the intent all along. The old behaviour updated the first and left the rest stale.
`regen --check` then reported drift the command could not clear. A command that is a prefix of
another generator's name no longer matches it.

### A capability may declare a typed calculator

**`.yidam/capabilities.toml` (#1091, RFC-0042).** `run` takes a second shape. A table naming one
gluon script sits beside the sequence it has always taken:

```toml
run = { gluon = ".yidam/capabilities/travel-tier.glu", calls = 2000000 }
```

The script's entry point is declared `Corpus -> Computed`. It is applied in this process. So a typed
calculator gets no scratch tree, no child process, and none of the five environment variables.

**What changes for you: nothing, unless you write the new form.** Every existing `run = ["sh", …]`
parses and runs as before. A receipt already committed for one keeps its bytes.

Two things are worth knowing before you write the table form. A typed calculator must declare its
own `.glu` under `reads`, the same rule the shell arm has. A declaration that does not is refused by
name. The script's digest goes in the receipt and in the input state, so editing a calculator makes
its step stale.

The arm is also behind `--features calculators-gluon`, which is **outside** the default set. The
binary `install.sh` downloads parses the declaration and plans it. It then declines that step by
name, and says which feature would run it. A corpus that wants the downloaded binary to run it
writes the sequence form.

### `regen --check` reports a block no generator writes

**`yidam regen --check` (#1062).** A REGEN block whose command names no generator used to be
skipped in silence. Nothing wrote it, nothing reported it, and the gate passed. It now fails,
naming the file and the command.

**What changes for you: a repository that passed may now go red.** The cause is a marker
whose name is wrong, usually a typo. The block has been stale since it was written. Correct
the name, or delete the block. `yidam regen` does not clear it, because no generator carries
that name.

Only commands beginning `yidam` are judged, so a block your own tooling refreshes is
untouched. Measured across twenty-two repositories carrying REGEN blocks, the check found
none, so most upgrades will see no change.

### `yidam count` — a number in prose, checked against the graph

**New command and new REGEN generator (#1071, RFC-0043).** `yidam count <query>` prints how
many nodes a query matches. With no query it is the generator `yidam regen` runs: it refreshes
every `<!-- REGEN: yidam count <query> -->` block in the tracked markdown set. Inline, so the
number sits inside its sentence. A figure published in prose is now checked by
`yidam regen --check` instead of remembered.

**What changes for you: nothing until you write a block.** No existing document has one. To
adopt it, replace a hand-counted figure with a block and run `yidam regen`:

```markdown
The map has <!-- REGEN: yidam count district -->44<!-- /REGEN --> districts.
```

Two things are worth knowing before you do.

A query that does not typecheck **refuses its block and fails the run**. It does not write a
`0`. A query that cannot run has not counted zero of anything. The block keeps what it holds,
and the error names the file, the query and the diagnostic. Under `--format json` the run emits
no report at all, so read the exit code.

A block naming no query — `<!-- REGEN: yidam count -->` — is reported as *unclaimed*, not
written. No run can fill it. That verdict's wording changed with this release. It used to say
the command named a generator that does not exist. It now says the command is one no generator
writes, which is the true statement for this block.

### `migrate retype` requotes an instance instead of refusing it

**`yidam migrate retype` (#1044).** Retyping to `number` now unquotes an instance holding
`"24"`. Retyping to `string` or `date` quotes a bare `24`. Both are repairs `property-type`
already named, carried out on the instances and nowhere else.

**What changes for you: the command writes where it used to refuse.** A retype across the
quoting boundary used to exit nonzero. It now edits each instance value, and the corpus still
passes its own gate. A value with no number in it still refuses, and names what it tried.
`about 24` and `~24` are unchanged.

### `malformed-yaml` reads your catalog and your decisions

**`yidam lint` now gates on a catalog entry or a decision record whose YAML does not parse
(#1056).** The check covered instances and classes. The other two records read through
`unwrap_or_default()`, which turns a file nobody can read into a record declaring nothing. One
corpus lost a catalog entry's TTL for its whole history, and a decision record that governed a
phase. One unclosed quote each.

**What changes for you: a lint run that passed may now fail.** Nothing about your corpus
changed. What changed is that the silence ended, and the file the finding names was never being
read. The repair is the parse error the finding quotes; it carries the parser's own line and
column.

Two states are worth knowing before you look.

A catalog entry whose frontmatter did not parse was read as `obtained: true`. `obtained:` was
absent from the empty record, and absent means obtained. It carried no TTL, no `used-by` and no
artifacts, so `catalog-expired`, `catalog-used-by-drift` and `catalog-artifact-malformed` each
passed with nothing to check.

A decision record that did not parse was read as a record with no `id:` and no `summary:`.
`yidam decisions` renders that under the file's stem, with an em dash. It is how the log renders
a record nobody has filled in.

A file with no frontmatter, and a file with nothing in it, are both unchanged. Neither has
contradicted anything, and neither is reported. A frontmatter block that opens with `---` and
never closes **is** reported: an opened header claims a document follows.

Every other finding about an unreadable file is suppressed, as it has been for instances and
classes since #676. Fix the parse error and they come back, correct this time.

### `retrieve` takes a `where`, and the index carries the properties it reads

**`yidam retrieve --where '<predicate>'` (#1029, RFC-0041).** The text inside a `query` step's
`[...]`, verbatim: `--where 'began<=1893,ended>?1893'`. Same grammar, same check, same
comparison, applied before the `k` cut. It returns the rows `query` would, ranked.
The MCP `retrieve` tool takes the same string as `where`. A predicate that cannot be asked is
rejected with `query`'s code. An empty answer the predicate caused is `predicate-unsatisfied`.

**What changes for you: re-embed and re-index.** The index gains a `properties` column holding
each row's declared `date` and `number` values. An index built before this reads as it did, and
`retrieve` without a `where` is unchanged over it. A `where` against it is refused as
`where-unindexed`. The repair is the two commands you already run:

```sh
yidam embed && yidam index-build
```

The same re-index repairs #1047. Every `corpus.arrow` before this held the first ten rows of
its corpus, whatever `meta.json` said. The export read them back through a query with
lancedb's default limit. `retrieve` on a local index and the web shell read that file. A
`class-unindexed` answer over a class the corpus holds was this.

The embedding record gains a `properties` object, absent where a node has no ordered property.
A corpus without one writes the records it wrote before. The SQLite export gains a
`properties` column. `meta.json` lists the index's `columns`.

**A remote index does not carry the column.** `index-push` leaves it behind on purpose, and a
server backed by one refuses a `where` as `where-remote`. Keyword search answers one in every
build.

**MCP contract 0.25.0 → 0.26.0.** `retrieve` gains an optional `where`. A client built against
0.25.0 never sends one and sees the response it saw.

### A property can be a number, and a number can be ordered

**`type: number` exists (#1030, RFC-0040).** Declare it on a class property, and write the
values unquoted: `length_km: 24`. A quoted `"24"` is text, and `property-type` now says so.
The four ordering operators are licensed on it, and `=` compares numerically. So
`reach[length_km>9]` returns the reach measuring `10`, and `length_km=7.0` matches a stored `7`.

**A unit is declared once, on the column.** `unit: km` sits beside `type: number` on the
declaration. Instances carry bare numbers, and the compiled class schema publishes the unit
as `x-yidam-unit`, an annotation nothing validates against. A class file carrying `unit:`
is refused by every earlier CLI's class-file schema, which is the correct refusal.

**MCP contract 0.24.0 → 0.25.0. SDK parity 0.12.0 → 0.13.0. `yidam-core` 0.7.0 → 0.8.0.**
`unordered-property`'s message names `date` and `number`; the code is unchanged.
`OntologyProperty` gains `unit` in all three SDKs. In Rust that is a new public field on a
struct a caller can write as a literal. The crate moves a minor version for it. A client built against 0.24.0 never asks to order a number, so nothing it
does today behaves differently. Nothing on disk changes: no corpus has a `number` yet.
`examples/streamflow` retypes `reach.length_km` and its two instances drop their tildes.


### `doctor --strict` now asks about `.yidam/computed/`

**`doctor` gained a `computed` question (#1028).** A calculator's `writes` glob governed the
executor and nothing else. So a corpus could compute an answer, commit it, and have no surface
that read it back. `doctor` now reads what is in `.yidam/computed/`. It attributes each file to the
capability that declares it, and says whether the answer still stands.

**What changes for you, and only if you have that directory.** A computed file is now a `warn`
when its inputs have moved since its receipt. So is one whose bytes are not the ones the receipt
recorded. Both were silent before. `doctor` still passes on a warning; **`doctor --strict` does
not.** So strict CI that was green yesterday can go red today, with no file changed. The repair is
the one the check prints: `yidam run`, then commit what it lands.

**The window right after a run reads differently from a stale answer.** `yidam run` writes a commit
and deliberately leaves your working tree alone. Between the run and the sync, the files it produced
are at HEAD and not in your checkout. That is its own warning, remedied by
`git restore --source=HEAD --worktree --staged -- .yidam/`, rather than a report of never having
run.

**A file that is not a signal table is not a problem.** Reading requires a top-level
`format_version: 1` and a `signals:` list. Anything else is listed and ignored.
[cli-reference](cli-reference.md) has the shape, and RFC-0026 §4.2 the argument.

### `yidam embed` attaches computed signals

**An embedding record now carries a `signals` object (#1028)** where a signal table names that
node. The key is **absent** where there is none. So a corpus that computes nothing writes the
records it wrote before, byte for byte. An index already built stays valid.

**What changes for you.** If you have signal tables, re-run `yidam embed` and `yidam index-build`
to pick the signals up. Nothing forces this. The records you have are still readable, and a stale
one carries no signals rather than wrong ones. Signals are not part of the embedded text, so the
vectors do not move.

### The keyword arm can rank

**`retrieve` without a vector index now ranks by BM25 (#1026).** It scored the fraction of query
terms a node held. Every node holding all of them scored exactly `1.0`. The tie broke on the node
id. So a two-term query over forty matching nodes returned the first `k` alphabetically.

**This is the only retrieval a released binary performs.** `--features vector-read` is not in the
release matrix. So the shipped channel degrades to keyword search, and that arm could not order its
answers.

**What changes for you.** The same nodes come back. Only the order is new. A short node about your
query now outranks a long one that merely mentions it. A rare term outweighs a common one.

**A degraded `score` is no longer a fraction of one.** BM25 is unbounded. Across the walkthrough
corpora in this repository the anchor score now lands between 3 and 6. Every one of them used to
read exactly `1.00`. Nothing dropped out: the IDF is the `+1` variant, which stays positive even
for a term every node holds.

**An anchored `query` ranks the same way**, over the step's candidate classes. `retrieve` also
reaches installed dependencies, so the same term can weigh differently in the two arms. That
follows from the candidate sets, which differ on purpose.

### `yidam serve --mcp` can say whether a corpus has ever been read

**`serve --mcp` wrote nothing at all before this (#719).** Not a log, not a counter, not a cache.
Thirteen tools dispatched, returned, and the process forgot. So this repository could say who
asserted every node, and when, and under what review. It could not say whether any node had ever
been **read**.

**One key turns the other side on**, in the corpus's own `.yidam/config.toml`:

```toml
[serve]
record = true
```

With it, one line goes to `.yidam/record/calls.jsonl` per `tools/call`, over either transport:

```json
{"at":1758758400,"commit":"2bb499a","tool":"retrieve",
 "args_digest":"sha256:9f3a…","outcome":"ok","results":3,
 "degraded":true,"rejected":false,"ms":12}
```

That makes four questions answerable that were not. Which queries came back empty — previously
discarded, and the most direct evidence of what a corpus is missing. Whether the degraded keyword
path served real traffic. `retrieve` always reported `degraded` per call, and nothing aggregated
it. So *this corpus has answered from keyword search for a month* was not a statement anyone could
make. Whether anything ever acted on a clock. And how much of the read surface is used at all.

**Nothing changes for a corpus that does not write the key**, which is every corpus today. Absent,
the server writes nothing, exactly as before.

**Your query text is never recorded.** A digest of the arguments and nothing else, on both
transports. Over `--http` a server answers callers it cannot authenticate. The record must not
become a file of their questions. The digest is stable, so the same call digests alike.

**`.yidam/record/` must be gitignored.** A server that declared `record` refuses to start until it
is. A derived repository gets the entry from the template's own `.gitignore`. A repository that has
diverged needs the line added. The check asks `git check-ignore`, so `.git/info/exclude` or a
global ignore file satisfies it too. The rule is `vault materialize`'s. The reason is related: this
project's protocols prescribe `git add -A`, and a tracked record dirties the tree after every
served session.

**The file is a staging buffer, not the record of last resort.** *The history is the graph*, and
folding this into a `refresh:`-class commit is a scheduled run. `git commit-tree` on the read path
would make the cheapest tool call the most expensive thing the server does. A record of what was
retrieved is **operational** under RFC-0026. So it needs no new authority concept and no author.
That fold is not built yet (#1018), and neither is a report over it (#1019).

### `yidam overlay` copies what git tracks

**Each subtree `overlay` copies is now the tracked set under it (#984).** `yidam/`, `sadhana/`
and `samudaya/` used to be walked on the filesystem, minus a list of names. That list is the one
#912 took away from `yidam clone`. It was left standing here. Measured against a working
checkout, six gitignored paths under `yidam/` were reached by no entry in it. Two `.astro/`
build caches. Two `junit.xml` reports. The compiled VS Code extension, and a pytest cache. All
six travelled into every repository `overlay` was run against. That is the half of bootstrap
where the target already holds someone's work.

**What changes for you.** An overlay from here adds no build output and no editor caches.
Nothing tracked stopped travelling. As with `clone`, an uncommitted file in your yidam checkout
will not reach the target. Commit it, or at least `git add` it.

**`overlay` now refuses a source it cannot read a tracked set from.** It does not fall back to
walking the directory. A fallback restores the whole hole in the circumstance nobody tests. The
source has to be a git checkout anyway. The `.yidam.toml` pin it writes is read from that same
git directory.

### `malformed-yaml` reads `.yidam/corpus/universal.yml` too

**`yidam lint` now gates on a universal-declarations file whose YAML does not parse (#1081).**
The check covered the four records a corpus is written in after #1056. The fifth file a lint run
reads was still read through `unwrap_or_default()`. A single unclosed quote in it read as a file
declaring no universals. Every check that consults them then passed over an empty list. A gate
reported clean over declarations it had not read.

**What changes for you: a lint run that passed may now fail.** Nothing about your corpus
changed. The finding names `.yidam/corpus/universal.yml` and quotes the parser's line and
column. Every other finding about that file is suppressed until it reads. A repository with no
such file is unchanged and is not reported. Absent is a legitimate answer; unreadable is not.

### A document whose `yidam:` block is not a findings record is reported

**New `findings-malformed` check (#1081).** An instance or catalog entry may carry a `yidam:`
block in its frontmatter holding findings. The block is ordinary YAML, so the *file* parses.
`malformed-yaml` has nothing to say about it. But a block of the wrong shape decoded to no
findings at all, silently. Three shapes did, all of them legal YAML:

- A list where a mapping was wanted.
- A bare string.
- A mapping whose keys are not the record's.

Each read as a document with no findings.

**What changes for you: a document carrying a block nothing could read now fails the gate.** The
finding quotes the decoding error. A document with no `yidam:` block is not reported, and neither
is one whose block reads. A file whose *frontmatter* is broken is reported by `malformed-yaml` as
before and is not attributed to the block.

### `yidam doctor` counts all four records, and reads your bundle manifests

**`yidam doctor` (#1081).** The corpus line counted instances and classes. It printed
`N file(s), all readable` on a repository with an unreadable catalog entry or decision record.
That is the same silence `malformed-yaml` had before #1056. It was in the command people run to
ask whether a repository is sound. The line now counts all four records, and a failure names how
many of how many do not parse.

**The corpora line now reports an unpacked bundle whose `manifest.yml` does not parse.** That
file is where a dependency's commit, genesis digest and index model are read from. Every field
in it is optional, because an older bundle format legitimately omits them. So a manifest nobody
could read was indistinguishable from an old one. It also switched off the shadow check, which
compares genesis digests and stays quiet when either side is unknown. `tonpa install` now warns
on the same condition as it writes the file.

**What changes for you: `doctor` may now fail where it passed.** The remedy for a manifest is
`mise run tonpa-install`. The remedy for a corpus file is `yidam lint`, which quotes the parse
error. A dependency that is not installed is reported as not installed, and not also as
unreadable.

### `samudaya audit` says when a seed's header did not parse

**`yidam samudaya audit` (#1081).** A seed whose frontmatter does not parse was read as a seed
declaring nothing. The audit then reported the fields it found missing — `kind:` first — rather
than the reason it found nothing. The parse error is now reported for that file. The field-level
complaints are not, since none of them was measured. A seed with no frontmatter at all is
unchanged: it has contradicted nothing.

## cli/v0.15.0

### `yidam clone` copies what git tracks, and refuses a source that is not the template

**A clone is now the tracked set of the checkout it is run from, minus `NOT_INHERITED` (#912).**
It used to walk the working tree and subtract a list of names. A clone taken from a working
checkout was 2,931 files and 22.7 MB. Of that, 1,436 files and 14 MB was `.claude/worktrees/`.
It was gitignored the day that entry was written, and absent from `git ls-files` all along.
The same hole delivered `.local`, and `dist` against `dist-*/` was #900.

**What changes for you.** A derived repository created from here carries no build output, no
install prefix and no agent scratch directories. The same clone now measures 1,433 files and
15 MB. Nothing tracked stopped travelling: the exclusions are unchanged, and every one of them
is a path somebody committed on purpose.

**An uncommitted file in your checkout will not reach the new repository.** That is the point
of the change, and it is the one way it can surprise you. If you were editing the template and
cloning to test the edit, commit it first — or at least `git add` it.

**`clone` now refuses a source that is not the template (#913).** It copies the directory it is
run from, and nothing asked what that directory was. From an empty directory it wrote a target
holding one file, `.yidam.toml`. Quickstart §3 leaves the reader in a copy of
`examples/streamflow`. From there it copied 21 files of another domain. It printed
`Pinned to yidam 2261d6e2` — streamflow's own genesis commit, labelled as a yidam pin. Both
exited 0.

**What changes for you.** `clone` and `overlay` are run from a checkout of yidam. An installed
binary carries the CLI, not the template, so this is the prerequisite:

```sh
git clone https://github.com/goedelsoup/yidam && cd yidam
yidam clone ~/my-corpus
```

The test is `yidam/prelude/` and `sadhana/`. Those are what a *derived* repository does not
have: bootstrap vendors the prelude away and consumes the scaffold at genesis. So a derived
repository is refused too. To move a corpus, copy the corpus.
### A clone that has not been bootstrapped is a state, not a failure

**`yidam doctor` reports a fresh clone as a `warn` and exits 0 (#914).** It used to report
`fail  repository  … is a git repository with no .yidam/`, with the remedy `yidam overlay .` —
overlaying the template onto a copy of the template. `graph-check`, `lint` and the other gates
said `not a yidam repository … Derive one with 'yidam clone <target>'`, naming the command
whose output the reader was standing in.

`.yidam/` is written at genesis, which is step 8 of the bootstrap dialogue. Between `clone` and
genesis a repository has a pin and no corpus. That is not a fault. It is the state bootstrap
starts from, and all three reports now name it and point at `BOOTSTRAP.md`.

**What changes for you.** A CI job that runs `yidam doctor` and keys on the exit code now
passes here, where it used to fail. Three conditions together recognise the state: `.yidam.toml`
present, `.yidam/` absent, and at most one commit. A repository that has been worked in and has
*lost* its `.yidam/` is still a `fail`, with the older message. That is a breakage rather than a
beginning.

**`doctor --strict` still refuses it**, which is the reading a CI job wants. Nothing that gates
on a corpus started passing: `graph-check`, `lint`, `export`, `schema` and `bundle` exit 1 as
before. Only what they say changed.

### `yidam --help` is short, and `--help-all` is the full listing

**`yidam --help` now prints thirteen commands instead of fifty-eight (#921).** It ran to ninety
lines, and the eleven `<!-- REGEN -->` generators — `corpus-index`, `crates-index`,
`bundle-status` and the rest — printed above `graph`, `retrieve` and `query`, which are what
the tool is for. A reader opening it to find out what `yidam` does met a maintenance surface
first.

**What changes for you.** Nothing about the commands themselves: every one still exists, still
takes the same flags, and `yidam <command> --help` is unchanged. What moved is where the whole
roster is printed. `yidam --help-all` is the ninety-line grouped listing, `*` markers and all.

**If you parse `yidam --help`, read `--help-all` instead.** A script deriving the command set
from the short listing will now see thirteen commands, not fifty-eight. One deriving the set
that writes will see five, not thirty-two. Neither will fail while doing it. That is the one
way this change is quiet, so it is the one worth checking. `docs/cli-reference.md` documents
the full surface, and a gate holds it to `--help-all`.

`yidam` with no arguments now prints the short listing. It used to print an error about a
missing subcommand. Both exit 2; only the text changed.

### The `web-install`, `web-dev` and `web-build` tasks are gone

**`packages/web/` has been deleted, and its three inherited tasks with it (#942).** The
browser shell read an exported `.yiz` bundle. #236 closed it by decision. The tasks outlived
that decision in `mise.yidam.toml`, which every derived repository inherits.

**What changes for you.** `mise run web-install`, `mise run web-dev` and `mise run web-build`
no longer resolve. In a derived repository they could not run anyway. Each began with `cd
packages/web`, and the shell was never part of the scaffold. The removal makes that visible
in the task list rather than at the prompt.

Nothing replaces them. RFC-0030 records why a rendered reader is a derived repository's own
object, not a template surface.

## cli/v0.14.0

### `yidam lint` reads a quote set off in a blockquote

**A citation that shows its passage under the link is now held to it (#899).** The house
writes a quote two ways: inline, or set off below the citation.

The set-off fence has been read since #758. The blockquote had not. So a citation carrying
its evidence on the page was scored as carrying none.

**What changes for you.** A citation of that shape may now report `slid-line-citation`
instead of `unverified-line-citation`. That is Error, and under the baseline ratchet.

The finding is not new rot. The quote was already wrong about the lines; nothing read it.
Re-point the citation, or `yidam lint --bless` if the debt is inherited. The finding names
the range the passage moved to, so the repair is a transcription.

The rule is adjacency, as it is for a fence. Everything between the link and the `>` must be
punctuation. It must contain the colon or dash that introduces it. An aside that follows a
full stop is not adopted.

### `yidam policy --format json` now emits the report contract, and one key was renamed

**All four `policy` subcommands gained the report envelope (#893).** `check`, `eval`, `gate`
and `test` printed their fields with no envelope around them. RFC-0024 named its dependency as
*"RFC-0001 (the report contract `policy check --format json` emits on)"*, so this is the
contract arriving, not changing.

**The addition is safe to ignore.** The envelope carries the report flattened, so every key
these commands already emitted keeps its name and its place. A consumer reading `.ok`,
`.allow`, `.deny` or `.tests` needs no change. What it gains is `format_version`, `yidam` and
`root`.

**One rename, and it is breaking: `policy test`'s `passed` is now `passing`.** It was a count.
This contract gives `passed` exactly one meaning: the gate verdict, a boolean, in
`graph-check`, `regen --check`, `index-verify` and `doctor`. One key cannot carry two types for
two commands. If you read `.passed` from `policy test`, read `.passing`. Nothing else moved:
`.failed` and `.changed_by_override` are unchanged, and `tests[].passed` is a different,
nested key that was always a boolean.

**Why none of this was caught before.** `report_goldens.rs` requires every `--format`-bearing
command to have its fields checked. It found those commands by scanning top-level `--help`, and
clap does not print a group's children's flags. So `policy`'s four — and `kuten check`, and
`phase`'s three — were never in its population. The scan now descends.

### `yidam phases` grew two columns and a fifth state

**`phases` rows carry `type` and `source`, and `state` can now be `interrupted` (#473).** A
phase gained a record: `.yidam/phases/<name>.yml`, written by the new `yidam phase start`.
Where a ref carries one, it decides whether the phase is running or stopped partway. Ref shape
cannot see that difference, which is why the value is new rather than a renaming.

**`report.schema.json` declares `state` as a closed enum.** A validating consumer that pinned
the four-member list will reject a report carrying `interrupted`. Widen it. The five members
are `active`, `interrupted`, `settled`, `rewritten` and `position`, and `git::REF_STATES` is
the roster both sides are held to.

**Nothing in your repository has to change, and no phase you already have is affected.** Every
existing `phase/*` ref carries no record, reads exactly as it did, and is marked `source: ref`.
RFC-0028 §3 keeps that arm permanently rather than as a migration window. `type` is *absent* on
those rows, never blank. There is no default phase-type list, and a consumer must render the
absence rather than supply one.

**If you consume `cycle`'s `in_flight` or `due`'s phase clock, they now include interrupted
phases.** Both filtered on `state == "active"`, which was the whole of *in flight* while
`active` was the only unsettled state. A run that stopped partway is more in flight than one
nobody touched today, so it counts.

### `yidam run` is a plan, and the domain-computer indexes gained a column

**`yidam crates-index` and `yidam packages-index` write a third column (#472).** It names the
capability that runs that crate, read from `.yidam/capabilities.toml`. A crate nothing declares
gets an em dash. Before, that crate and one implementing a connector produced the same row.

**Your `regen --check` will report those blocks stale until you re-run them.** Nothing about
your repository changed; the generator's output did. `yidam regen` rewrites both and the gate
goes green again. This is the only thing here that turns a passing gate red.

**A fresh step is now skipped rather than invoked.** `yidam run <step>` compares the step's
input state to its committed receipt *before* invoking it, and runs nothing where they match.
It used to invoke every time and discard the result when the bytes came back identical. So a calculator's side effects stop happening on a run with
nothing to recompute. A log it appends to, say, or a request it makes. Declare `ageing_days = <n>` on the capability to re-run it on a
cadence regardless. That is what the key is for.

**`yidam run <step>` now also runs what the step declares it comes `after`.** `after` is new,
so nothing you have declared can be affected — a manifest carrying it did not parse before.
`yidam run` with no step argument runs the whole manifest, and `--dry-run` resolves the plan
and writes nothing.

**`yidam run --format json` changed shape.** It emitted one step's fields at the top level:
`step`, `verb`, `route`, `committed`. It now emits `steps`, an array of those, beside
`requested`, `dry_run`, `ran`, `skipped` and `committed`. A consumer reading the old shape must
move down one level. The envelope's `format_version` is unchanged, and deliberately: `run`'s own
fields were never in the frozen contract. `report.schema.json` declares the envelope, not this
command's body.

**A capability that does not declare its own implementation is now refused by name.** The step
is invoked in a tree holding exactly what `reads` resolves to, so `run = ["sh",
".yidam/capabilities/x.sh"]` needs `.yidam/capabilities/**` in its `reads`. Such a manifest never
worked; it failed at invocation with `sh: no such file or directory`. Now it says which
declaration is missing.
### Committed REGEN blocks no longer report build artifacts

**Three gated blocks stopped asserting things no commit carries (#895).** The rule is the one
`cli/v0.12.0` states below. A committed, gated block may only report what every checkout of that
commit agrees on.

**`yidam status` drops its index cell.** The block no longer renders `index present` or `index not
initialized`. **`yidam index-status` and `yidam bundle-status` now write a pointer.** Their blocks
say where the answer lives instead of answering.

*Why.* The vector index and the bundle are build artifacts. Neither is in any commit. The blocks
stat-ed them anyway, so `yidam regen --check` answered about the machine.

Measured on one derived corpus, same tree and same commit: moving `.yidam/index/` aside flipped
the gate. Exit 1 became exit 0. CI has no index and so never saw the failure. It landed on the
contributors who had adopted `--features index`.

*What to do.* Run `yidam regen` once and commit the result as a `regen:` commit. If you move a
local index aside before `mise run ci`, you can stop.

*Where the measurements went.* `yidam index-status` and `yidam bundle-status` still print them.
`yidam doctor`'s `index` check and `yidam due`'s index row still report freshness. `yidam status
--format json` still carries `index_present`. Nothing reading a report loses a field.

**The scaffolded `.gitignore` now ignores `.yidam/index/` and `.yidam/bundle.yiz`.** Only
`*.lance/` was ignored before, so `meta.json` and `embed.config.json` stayed tracked.

*Why that matters.* `yidam index-build` writes `indexed_commit` as the current HEAD. Committing
the index then advances HEAD past it by one. The commit writing "up-to-date" was itself the change
that made it stale.

*What to do.* A new repository gets both rules at genesis. An existing one can copy them from
`sadhana/root/gitignore`. If an index is already committed, `git rm -r --cached .yidam/index`
untracks it.

### `yidam serve --lsp` lints an unsaved buffer as a node

**A buffer whose file does not exist yet is now checked (#607).** Before, no check saw it. Its
findings were none, which is what a clean node's are. Now it is a node, if its path is one the
corpus walker would accept.

**Your editor may show new findings on a new file.** They are the findings `yidam lint` would
report once you save. Nothing changes for a buffer whose file is on disk.

**The server declares it.** The `initialize` result carries
`experimental.yidam.unsavedInstances: true`. A client that needs this can check for it.

### A seat can say what it holds, and `yidam lint` reads it across the seat's own history

**Four new findings about `ma/*` branches (#294).** A seat may now keep
`.yidam/sangha/commitments/<elector>.md` on its own branch. It carries two sections, `## What
this seat holds` and `## What this seat has withdrawn`. Each item links the position that
argued it. The file is never transported onto the baseline.

**One new Info finding fires whether or not you adopt it.**
`elector-commitments-absent` reports a seat that has filed a position and carries no
commitments file. A repository with three such seats gains three Info findings and nothing
else. Your exit code does not change. The other three are silent until a commitments file
exists.

**Two of the other three gate, and only over a file you wrote.**
`elector-commitments-malformed` is an Error when the file does not carry both headings. A file
with no headings parses to two empty sections, which would turn the next check off.
`elector-commitment-vanished` is an Error when a ground disappears. A position named under
`holds` at one commit, and in neither section at a later one, is the finding. Deleting the file
counts, because it takes the grounds it held with it. `elector-position-unindexed` is Info and
reports one of the seat's own positions that neither section names.

**The item's identity is the position it links, never its prose.** Reword an item freely. What
must not disappear is the link. Moving it to `## What this seat has withdrawn` is always the
answer. Withdrawing a ground is the act the loop exists to produce, and is never reported.

**The commitments file is read from the branch, so a thin clone reports less rather than
differently.** A checkout without the `ma/*` commits sees no seats at all, like
`resolution-independence-mismatch`. Fetch the elector branches to get the real answer in CI.

### `yidam lint` now derives a resolution's `independence:`

**New Info finding, `resolution-independence-mismatch` (#823).** It reports a record whose
stated `independence:` is not the one its seats derive. The derived value rides in the finding,
so the finding is also the repair. Info, not a gate: your exit code does not change.

**It is silent unless your registry binds `Kind`, `Model`, `Version` and `Config`.** Without
those columns every record derives `unrecorded`. A record that states nothing over an
`unrecorded` derivation is passed over. Filling the columns in is what arms it.

**The registry is read at each seat's own tip, not at HEAD.** A checkout without the `ma/*`
commits reads `unrecorded` rather than falling back. `--depth 1` and `--single-branch` are both
that checkout. So a record that *does* state a value will report there. Fetch the elector
branches to get the real answer in CI. `resolution-scope-unverifiable` already warns about the
same thin clone.

**`yidam sangha --json` gains `resolutions[].independence`**, a string, empty where the record
carries none. Not required by the schema, for the reason `synthesized_by` is not.

## cli/v0.13.0

### Several corpora can share one vector index, and a query can ask across them

**MCP contract 0.23.0 → 0.24.0.** `retrieve` takes an optional `corpora` argument, every
response carries `scope`, and every result carries `corpus` (#835). A server built against
0.23.0 answers every call unchanged. A client built against it never asks to span, so nothing
it does today behaves differently.

**Nothing on disk or in a bucket moves.** Vector keys have carried the corpus since the first
push. So has `corpus`, as a filterable metadata key. An index several corpora already push to
can be asked a spanning question, with no re-push by any of them.

**Only a remote index can answer one.** A local `.yidam/index/` is one corpus by construction.
A call that asks to span it is not an error. It is not silently honoured either: it answers
locally and reports `scope: "local"`. Compare `scope` against what you asked to know whether
the span happened.

**A result from another corpus cannot be fetched.** Its `id` is the reference grammar's
absolute form: `yidam://<corpus>/node/<class>/<name>`. `get_node` cannot resolve it, because
that corpus is not installed here. Its `text` is all you get. `corpus` is null for
this server's own rows, so a client can tell the two apart without parsing anything.

**`corpus` is not `origin`.** `origin` names an installed dependency under `.yidam/tonpa/`,
whose nodes this server read and whose ids it resolves. A corpus that merely shares an index is
neither. One word for both would say a row is followable when it is not.

### `yidam retrieve`, and one vector space per index

**A new command, and a new refusal from `index-push`.** Neither changes a corpus. `yidam
retrieve <words>` is the retrieval `serve --mcp` performs, dispatched through the same tool
call, with `--k`, `--class` and `--corpora`. It had no terminal route before.

**`index-push` now refuses an index built in another vector space.** An index carries one
embedding contract and every push overwrites it. Two spaces in one index would let a spanning
query rank one corpus's rows against the other's. The scores would look ordinary. If your push
starts refusing, that index already holds a contract your `embed.config.json` disagrees with.
Push to a different index, or rebuild with the settings it declares.

**Where the contract cannot be read, the push proceeds and says so.** A write-only credential
is a legitimate shape for a pusher. So a 403 on `GetVectors` is a printed note, not a
refusal. A push also now reports the other corpora it found in the index, with a row count
each. `--dry-run` is the read-only way to ask.

### `yidam migrate findings` lifts the questions an earlier `propose` wrote

A finding is a record under the node's `yidam:` key. It used to be an English sentence appended
to `description:`. It was found again by grepping the prose for its opening words. Paragraphs an
earlier release wrote are still recognised and still closed. **Nothing was stranded, and nothing
here is urgent.** This is the one-time lift (#728).

```
yidam migrate --dry-run findings   # what it would do
yidam migrate findings             # do it
```

**Two numbers move, and only for a corpus that runs it.** The `[open]` claim counts **drop**. A
carried question stops being counted among the claims the corpus makes. That is the whole point
of the record. `open-questions` does **not** change: the record is still an open question on the
node.

A corpus publishing a claim tally in a generated block will see that tally fall. Roughly by the
number of questions `propose` has open. Re-run `yidam corpus-index` after the lift.

**A paragraph you reworded stays prose.** The lift matches the marker, the check in brackets and
the fixed framing sentence exactly. A sentence you rewrote is yours, and this will not guess where
the tool's words ended. Those are counted in the report and left alone, `[open]` tag included. So
a reworded paragraph keeps counting as a claim until you decide otherwise.

**A catalog entry with no frontmatter is refused rather than lifted.** Removing the paragraph
there would leave nowhere findable to put the record. The run reports the file and writes
nothing at all.

The migration is idempotent and writes a record under `.yidam/migrations/`.

### A `retrieve` result says whether its text is all of it

**MCP contract 0.22.0 → 0.23.0.** Every entry of `results` carries `truncated`, a boolean
(#853). It is `false` on keyword search and on a local index. Neither has a per-row ceiling to
cut against. Only a corpus served out of a remote vector index can answer `true`. A server built
against 0.22.0 still answers every call. A client built against it reads a cut row as a whole
one, which is the state this ends.

**A remote index stores each row's text under a 40 KB ceiling.** `yidam index-push` already cut
the rows that exceeded it, and already said so in its report. What was missing was the other
end. The flag travelled back with the row and `retrieve` dropped it. So half a document rendered
exactly like all of one. Nothing about what is stored changes here, and no index needs
rebuilding.

**Expect almost no `true`.** Across sixteen measured corpora, one row in 3,246 is cut. It is a
catalog source rather than a node. A node's text is the fields somebody wrote; a source's is a
whole markdown document that no format caps. A remote index over catalog sources is where this
bites. It is where you find out which of them you have been reading half of.

### An edge may no longer assert a standing its endpoints contradict

`edge-standing-unheld` is a new `warn` (#858). It reports an edge asserting a standing **stronger**
than one its own endpoints declare. `claim_tag: verified` between two nodes graded `[open]` claims
more about the relation than the corpus claims about either end.

**It reports in every corpus, with no declaration**, like `edge-verified-unsourced`. Writing the
tag is the opt-in. A relationship listed under `structural:` is not exempt. Bookkeeping that
asserts more than the nodes it files has stopped being bookkeeping.

**A node's standing is a property its class declared `type: claim`.** Nothing else. Not the
weakest marker in its prose. A synthesis node carries all three tags by design, so reading its
weakest would grade your best-made nodes `[open]`. A corpus whose classes declare no claim-typed
field therefore sees nothing here, however its edges are tagged.

**It is one-directional.** An `open` edge between two `verified` nodes is never reported. Such a
corpus knows both things and does not say they are related. That is the vocabulary working.

**This check's population is not empty by construction, and it is the only one here.** That is why
it is `warn`, and why it stays `warn`. Both sides of the comparison are opted into separately. So a
corpus can adopt edge tags on nodes graded years earlier, and inherit findings it did not write.
The repair is a demotion on the edge, or a promotion on the node with a reason. Nothing proposes
the promotion for you. `yidam lint` reports more findings and `mise run ci` passes.

### An edge's standing is now counted and listed, and where it used to be counted it was the node's

`claim_tag` on a link was graded by two lint checks and read by nothing else. `open-questions`,
`status`, `corpus-index` and the MCP `claims` and `open_questions` tools now read it too (#857).
A corpus that tags no edge sees none of this. Every figure and every table below appears only
where there is something to report.

**A bracketed edge tag stops being counted as a node's claim.** A link writing `claim_tag:
"[open]"` was visible to the byte scan over the node's file. That is the spelling a corpus
adopts after being told the prose scan needs brackets. So the edge's standing was already being
reported — as an `[open]` in the node's own prose. It now belongs to the edge.

If your corpus writes the bracketed form on links, expect three things. `status` and
`corpus-index` will show **fewer** node claims. A new edge figure will carry the difference.
And the node will leave `open-questions`, with the edge arriving in its own right. The bare
form — `claim_tag: open` — was never counted anywhere and only gains.

**`status` and `corpus-index` grow a second figure rather than a bigger one.** `claims` still
counts a node's prose and its claim-typed properties; `edges` is the same three over its links.
A corpus-wide total is the two added, and nothing adds them for you. An edge is in no node's
text, and it belongs to two nodes at once. One merged number would answer about a denominator
nobody chose. The `edges` segment and the `Edges` column render only where some edge is tagged.
That keeps `yidam regen --check` green in a repository that has not made the distinction.

**An open edge is its own entry in `open-questions`, not a promotion of the node.** It is listed
under the node's label, with the triple beside it. The link still points at the node, because
that is the file it is written in. The JSON gains `scope` — `node` or `edge` — on every entry,
and `relationship` and `target` on the edge ones.

**MCP contract 0.20.0 → 0.21.0.** `claims` serves edge claims with `scope: edge`;
`open_questions` gains the edge arm and `scope` on every entry. A server built against 0.20.0
still answers every call, because the additions are new fields and new entries. But it
under-reports a corpus that tags edges, in exactly the way the CLI did before this.

### An edge may say what it rests on, and a `verified` one is asked for a source

A link could always be written with extra keys and nothing read them. `claim_tag:` and `source:`
are now part of the link shape, and two checks read them (#587).

**`edge-verified-unsourced` reports in every corpus, with no declaration.** A link writing
`claim_tag: verified` and no `source:` is a new warning where there was none. Tagging edges is the practice this came from, and the published schema used to
underline it as invalid. If your corpus does it, expect one finding per verified link with
nothing behind it. The repair is a `source:` or a demotion to `inference`. Which of the two is
yours to decide; nothing proposes a promotion.

**`edge-untagged` reports nothing until you ask for it.** Its population is every edge, so it
runs only where `.yidam/corpus/universal.yml` says so:

```yaml
edge_claims:
  required: true
  structural:
    - instance-of
    - concerns
    - subject-of
```

`structural:` names the relationships that are bookkeeping rather than empirical. Both keys are
new and both are optional; a corpus that writes neither is checked exactly as it was. Writing
`structural:` alone records the exemption and switches nothing on.

Both checks are `warn`, so neither reaches the baseline and neither turns the gate red.
`yidam lint` reports more findings and `mise run ci` passes.

**The editor stops underlining the two keys.** The link item in the published node schema listed
`target`, `relationship` and `note`, and closed the object. So a corpus writing edge provenance
got a red squiggle on every tagged link. Rerun `yidam schema` to pick up the new shape, and
`edge_claims:` in the `universal.yml` schema with it.

### The MCP contract has a write tier, and a server's corpus snapshot is no longer fixed at startup

The contract goes to **0.22.0** and gains one tier, `act`, holding two tools: `propose` and
`cycle`. Both are **absent from every server that has not been told to write**. That is every
server today, so nothing about an existing deployment changes until somebody writes the key.

Two things to know if you consume this surface.

**The freshness sentence narrowed, and today nothing you can read moves.** Contract 0.9.1 said
that every read came from the corpus built on disk at startup. Freshness was a restart.
That is now *startup, **or the server's own last write***.

A change made **outside** the server is still invisible until a restart, exactly as before. An
edit, a `tonpa install`, a commit from another process: all unchanged.

The second half is the part worth having before you change any client code. `propose` builds its
commits against a temporary index and creates the ref with `update-ref`. The working tree is
untouched and HEAD does not move. Every read tool answers byte-identically across the write.

So the reload is a correct no-op for the only write this tier has, and **no response observably
differs**. The rule is in the contract for two reasons. It costs one corpus re-walk on a call that
already wrote to git. And the first act tool that touches the working tree should not also have to
be a contract change.

If you cached a handshake's `corpus.commit`, it is still correct today. It is no longer guaranteed
to be.

**`act` is the one capability in the block that is permission rather than ability.** Every other
key is filled from what the server can back. This one is false unless the corpus says otherwise,
even on a server that could write perfectly well. A client must never infer it.

To turn it on, in the corpus's own `.yidam/config.toml`:

```toml
[serve]
act = true
```

And three clauses must hold, or **the server refuses to start** rather than quietly serving the
read tools:

- a git author identity resolves in the corpus being served — `user.name` and `user.email`, the
  values the commit would take. A checkout with none cannot declare `act` on any transport,
  stdio included;
- the declaration is this key and nothing else. A flag would make *may a tool write into this
  corpus* a property of whoever launched the server;
- `serve --mcp --http` binds loopback. A server reachable from another machine may not declare
  it, because no author exists for a remote caller yet.

The refusal is the point rather than an inconvenience. An operator wrote the key and got a
running server. They would read that as the answer to the question they asked.

**What `propose` may write is unchanged from the CLI.** Three verbs go onto a `propose/<head>`
branch: `open`, `withdraw`, `close`. Never onto the baseline, and nothing merges itself.

There is no `--force` on this surface. Replacing a proposal branch discards commits nobody has
reviewed, and that repair is a person's.

`yidam cycle` also ships as a CLI command, available in every build and needing none of this.

### `used-by: []` is now a claim the drift check reads

`catalog-used-by-drift` compares a catalog entry's declared `used-by` against the nodes that
cite it. It skipped that comparison whenever the list was empty. An empty list and an absent key arrived at
the check as one value. So `used-by: []` was a silent opt-out.

**An entry sitting at `used-by: []` while nodes cite it now draws a warning it did not draw
before.** Nothing in a repository changes to bring this about. It is the state a hand-authored
entry starts in. The entries most likely to be affected are the newest ones.

`used-by:` with no key at all is unchanged and still exempt. Absence declares nothing. A command that
filled it would decide an entry should make a claim its author never made.
The two states have always been different; only one of them was being read.

The gate does not go red. The check is `warn` severity, and warnings never reach the
baseline — `yidam lint` reports one more finding and `mise run ci` passes. The repair is:

```
yidam catalog-reconcile
```

which substitutes the citations for the empty list and commits as `reconcile:`. It still
leaves an entry with no `used-by:` key alone.

One thing to know if you read the report rather than the terminal. In `catalog-audit --format
json`, the `drift` field distinguishes the two states and `used_by` does not. Both render as
`[]`. `drift` is `null` for an absent key, and an object for a declared-empty one. A
client switching on `used_by.length === 0` was never telling them apart and still is not.

### `degraded_reason` has a fourth value, and it is not a property of the deployment

The MCP contract goes to **0.20.0**. `retrieve` and an anchored `query` may now report
`remote_unavailable`, alongside `no_index`, `no_vector_support` and `stale_contract`.

**A client that validates the field against a closed set of three will reject a valid
response.** Nothing in a repository changes to bring this about. The new value appears when a
corpus declares `[index.remote]` and the service behind it does not answer.

If you wrote that validation, widen it. The set is frozen in
`yidam/sdks/parity/mcp/tools.json`, which is the file to read it from.

There is a second thing to know, and it is the part a cache gets wrong. The three older values
are properties of a **deployment**: true when the server starts, true for its lifetime. The new
one describes a **call**. A server may report it on one request and nothing on the next. A
client that reads `degraded_reason` once at handshake and remembers it will be wrong about its
second question.

Nothing else moves. A corpus that declares no `[index.remote]` — which is every corpus today —
answers exactly as it did.

### `yidam regen` now populates two more blocks, so `--check` can newly fail

`vault-status` and `decisions-log` write REGEN blocks. `yidam regen` did not run either of
them, and `yidam regen --check` did not report them stale.

**Both now run, and `mise run ci` can go red on a repository nobody changed.** The README's
Artifacts block is the one to expect. Most corpora still hold the placeholder the template
ships there — the italic line telling you to run the generator. It was never checked, so it
never had to be true.

The repair is the ordinary one:

```
mise run regen
git commit -am 'regen: populate the vault-status block'
```

Read the diff before committing it. The block reports the arrangement your `.yidam/config.toml`
declares — which stores exist, who may read each, what routes where. If it says something you
did not intend, the block is right and the configuration is the thing to fix.

Two other corrections travel with it. `yidam decisions-log` no longer describes itself as
read-only; it writes a block when `.yidam/decisions/README.md` carries one. And `yidam policy`
no longer carries the `*` write marker in `--help`, because it writes nothing.

### A property can be retrievable without being prose

`prose: true`, added in cli/v0.11.0, is right for what a node *says*. A gage's `parameter` and
its `units` are not that. Neither string was in any vector. A query for `cubic feet per second`
could not reach the node that writes the phrase. Identifiers, codes and units are what a reader
types verbatim, and they were the part excluded.

Flagging them `prose: true` would reach the embedding. It would also make `node-too-long` count
the code. And `missing-description` would accept a node that says nothing but the code. So
there is a second flag:

```yaml
# <class>.ont.yml
properties:
  - name: parameter
    type: string
    retrievable: true
    description: The measured quantity, by its publisher's parameter code.
```

**Who this affects.** Any corpus keeping identifiers, codes or units in a property. Nothing
changes for a corpus that flags none. Absent means false, exactly as `required:` and `prose:`
are.

**What changes when you flag one.** No report. `yidam embed` composes the property, and nothing
else reads the flag. So **re-run `yidam index-build`**, and expect no movement in `lint`. A
property already flagged `prose: true` needs nothing. Prose reaches the embedding already, and
a property flagged both is composed once.

**What it does not reach.** A property holding anything but a string. A prose key holding a
list is not prose either. It is a real state, and guessing a rendering would put words in the
corpus's mouth.

## cli/v0.12.0

### The README status block no longer counts phases, and refuses a shallow clone

Two changes to `yidam status` and one to `yidam regen`. Both follow one rule: **a committed,
gated block may only report what every checkout of that commit agrees on.**

**Phase counts leave the block.** `yidam status` no longer renders `N active phase(s)` into the
README. The counts read branch refs, and which refs a checkout holds is a property of how it was
fetched. So for one commit there was no value that passed `yidam regen --check` everywhere. A default CI
checkout and a machine that had run `git fetch` wanted different numbers. The gate was unwinnable
rather than wrong. The count also moved with no commit at all. Pushing a phase branch reddened
the gate on every open pull request.

*What to do.* Run `yidam regen` once and commit the result as a `regen:` commit. Your block loses
one cell. Your CI may have added an all-branches `git fetch` to make the two agree. It is no longer needed
for this. Check whether anything else you run wants it before removing it.

*Where the counts went.* `yidam phases` prints them, and being current is the point there.
`yidam status --format json` still carries `active_phases`, `settled_phases`,
`rewritten_phases` and `positions`. Nothing reading the report loses a field.

**`yidam regen` now refuses a shallow clone.** The block reports the corpus genesis, which is the
repository's first commit. A `--depth 1` checkout does not have it, and git does not say so: it
names the boundary commit a root. The block was therefore written from a date the clone invented,
and `--check` asked you to commit it. Measured on one corpus: `genesis 2026-08-28` from a full
clone, `2026-09-07` from a shallow clone of the same commit.

*What to do.* Check out with `fetch-depth: 0`, or run `git fetch --unshallow`. The scaffolded
`.github/workflows/ci.yml` already does the former. If yours does not, this step now fails with a
refusal naming the remedy rather than reporting a stale block.

**`genesis` reads `unknown` in a shallow clone**, in every command, not just this block. That is
the same change from the other side. A corpus whose history is absent has no genesis to name.
`yidam bundle` writes `genesis_hash: null` there, which consumers already handle.

### A qualified evidence tag is now a claim, so two numbers move

`[verified — as proposed]` used to match none of the three tokens exactly. It counted as **no
claim at all**. `claim-tag-malformed` filed a finding on it, and that finding's own advice was
that there was nothing to do. Such a tag now reads as one claim at its standing. It carries the
qualifier as free text, and the finding is gone.

**Two numbers change in your corpus, and neither is a defect.**

- **Claim counts rise.** `yidam status`, `corpus` and the `claims` MCP tool all count the tags
  they were silently dropping. Run `yidam regen` so the README blocks that publish those
  counts agree again. A stale REGEN block is a failing build in a derived repo.
- **`claim-tag-malformed` findings fall**, by exactly the number of claims gained. Your
  `.yidam/lint-baseline.yml` will report them as *expired*. Run `yidam lint --bless` once.

Measured over the six corpora that write these details, 38 findings became 38 claims. Three
corpora move by nothing; the others:

| corpus | findings | claims |
|---|---|---|
| ohio-education-funding | 535 → 506 | 1362 → 1391 |
| allen-recorder | 13 → 6 | 420 → 427 |
| demi-moore | 10 → 8 | 1678 → 1680 |

**What is unchanged.** A bracket that folds in a *citation* — `[verified — Pearl 2009]` — is
still not a tag, and still reported; move it into `references:`. A bracket holding *two
standings* — `[verified for the arithmetic; inference for the reading]` — is still not a tag
either. Its advice now says so: write two claims. Nothing on disk needs editing for this.

The MCP contract goes to **0.19.0**, because it is the contract that states what counts as a
claim.

### A bundle now says which corpus it is

`manifest.yml` gains `genesis_hash`: the full SHA of the corpus's first commit. `genesis` was
already there and is a *date*, so it can order two bundles and cannot tell them apart. Two
corpora created on one day share a date; no two share a root commit.

`bundle_version` stays `"1"`. Adding a field is not a breaking change. Nothing that could
read a bundle before can fail to read one now. **Nothing on disk needs editing.** Rebuild with
`yidam export --format bundle` for a bundle that carries the field. Bundles you have already
published stay valid without it.

**If you read `manifest.yml` yourself,** absence means the corpus is unidentified. It does not
mean zero, and no placeholder should be substituted. One constant would name every bundle
built before this alike — the confusion the field exists to prevent.

`yidam doctor`'s `corpora` check uses it for one new finding. A path dependency and an unpacked
bundle can claim one name, and the checkout is what gets read. That is normal when the two are
one corpus in two forms. It is a **failure** when their genesis hashes differ, because then
`tonpa.lock` pins a corpus nobody is reading. The check is silent when either hash is unknown.

### `export`, `bundle` and `schema` refuse a directory that is not a corpus

They used to succeed. In a directory with no `.yidam/`, every export format wrote an
artefact and exited 0. An empty bundle, an RDF graph of nothing, a `llms.txt` with no nodes.
`--format bundle`, `--format web` and `schema` also **created `.yidam/` on the way**, which is
the marker every check tests for. One run in the wrong directory left a tree that `graph-check`,
`lint` and `doctor` would all accept.

**If a script of yours runs one of these outside a corpus, it now exits 1** and names the
directory. That is the change to look for. Nothing changes inside a repository, and an empty
corpus still exports. An hour-old repository with no nodes is a corpus, not a missing one.

`schema --settings` is unaffected. It prints a compiled-in editor mapping and reads no corpus,
so there is nothing for it to refuse over.

### A corpus nested in another repository has no identity, and RDF export says so

`genesis_hash` — the corpus's first commit — was read by running git at the corpus root. Git
resolves **upward**, so a corpus that is a directory inside a repository was described by
whichever repository encloses it.

Every corpus under this template's `examples/` was in that position. All four minted RDF
subjects under `urn:yidam:094509a128f4`, which is the template's own first commit. Their four
`owl:Ontology` resources were one resource asserting four different labels.

**`export --format rdf` now refuses such a corpus** rather than naming it with its host's
identity. `manifest.yml`'s `genesis_hash` is `null` for it, and `genesis` reads `unknown`
instead of the host's date. Every other export format is unaffected: only RDF names subjects.

**If this affects you, give the corpus its own repository.** Copy it out and `git init` there,
or `yidam clone` a fresh one. A corpus that is already its own repository changes by nothing,
and **no subject that was correct before moves.**

That is why this refuses rather than falling back to the corpus's own earliest commit. Such a
fallback would have kept the four exports working, and changed each identity the day its corpus
was extracted.

### A phase merged with GitHub's rebase or squash button is no longer counted as active

`yidam status` and `yidam phases` decided a phase had settled by asking whether its ref is an
ancestor of the baseline. That is true only of the merge `PHASES.md` prescribes — `--no-ff`,
keeping the synthesis event.

GitHub's *Rebase and merge* and *Squash and merge* both write a single-parent commit onto the
baseline. Neither moves the branch tip. So the ancestry test was false, permanently, and the
phase read `active` forever. One repository reached **22 phases in flight**, every one of
them complete. The number could not fall from inside the repository, because it is computed over
refs.

**Your active-phase count may drop, and that is the fix rather than a loss.** Those phases now
read `rewritten` — settled by a merge that rewrote their commits. `yidam status` names them
separately from `settled`, because the repair is different. The ref can never become an
ancestor, so deleting it is the only way the count falls.

**If you consume the JSON,** `status --format json` gains `rewritten_phases`, and `phases` rows
can carry `state: "rewritten"`. It is a new field rather than a fold into `settled_phases`. A
consumer watching `active_phases` fall needs somewhere to see where the difference went.

One case is knowingly not covered: a squash-merged branch whose files the baseline later edits
again still reads `active`. Detecting it needs the branch's combined patch searched through the
baseline's history, which is exact and unbounded in cost. The error is in the safe direction.

## cli/v0.11.0

### `score` says why the criteria are the template's, in four states

`score` read a range's kuten at the range's tip. Then it wrote a sentence about the
*repository*. A range ending before your adoption said you hold no kuten. So did a range whose
declared profile is not vendored. That state is one `kuten check` and `doctor` both warn about.

**Who this affects.** Anyone scoring a range older than their adoption. That is nearly every
range: both early adopters declared in their last two commits.

**What changes.** The report names one of four states. The unreadable-profile state is now a
warning. `--format json` gains `source`, `declared` and `holds_now`.

**One JSON field narrows.** `revision` used to carry what the range's tip declared, even where
the criteria were the template's. A record could read `held: false` beside `revision: 1`. It is
now null whenever `held` is false, and what the tip declared is under `declared`.

### `query`'s rejection codes: three you may be matching on have never fired

`rejected.code` is frozen so a client can branch on it without matching prose. The frozen
list and the codes `serve --mcp` actually emits had never been compared. They disagreed in
both directions for nine contract versions.

**Three frozen names are `yidam lint` check ids, and no query rejection has ever carried
one** — `unknown-property`, `unlicensed-edge`, `edge-target-class`. They are gone from the
list. Five the server does emit were frozen nowhere and are now in it: `undeclared-property`,
`unlicensed-hop`, `unsatisfiable-predicate`, `unordered-property`, `anchor-across`.

**Who this affects.** Anything branching on `rejected.code` — a custom MCP client, or a
script reading `yidam query --format json`.

**Why this is more than a spelling.** `unknown-property` and `undeclared-property` are the
same thing to a person and different strings to a `match`. The `else` arm of such a branch is
usually *unknown rejection*. So a misspelled property name arrived unclassified at the caller
the code set exists to serve. Silently, and in the direction that hides it.

**The repair.** Compare your match arms against the list in
`yidam/sdks/parity/mcp/tools.json`. Arms for the three removed names are dead code;
add the five. `diagnostics[].code` is enumerated in the same file for the first time. A
client can branch on that too, rather than matching its prose.

### `yidam propose` records a question instead of writing a sentence

A question this tool opened used to be a paragraph spliced into `description:`. It was found
again by searching the prose for the sentence it had written. It is a record under the node's
`yidam:` key now. The key is a digest of the check and the finding's words.

**Who this affects.** Any corpus that has run `yidam propose`.

**What gets better.** A question survives an author rewriting the node's prose — it is closed
by id. A carried question stops being counted among the corpus's own open questions. And a
node whose `description:` is a plain scalar can now be asked about at all. It used to be
refused: a paragraph could not be appended without reformatting a line.

**Nothing strands.** Paragraphs written by an earlier release are still recognised and still
closed when their finding goes away. Lifting them into records is not automatic; the questions
stay askable and closable either way.

**One number moves.** The `[open]` claim counts drop by however many questions this tool had
carried. Those were never the corpus's own. `yidam open-questions` still lists the nodes, so
what shrinks is the claim tally and not the worklist.

### Prose is what the ontology declares, and `description` is no longer required by name

`node-too-long` and `missing-description` read `description` and nothing else, while the claim
counter reads the whole file. A corpus keeping prose in a `summary` or a `findings` was
measured on a fraction of what it wrote. One reads 21 lines a node against a true 34. And a
node with a `summary` and no `description` was reported as having nothing said about it.

A class now declares which of its top-level keys hold prose. The corpus may declare it once
for every class:

```yaml
# <class>.ont.yml
prose: [findings]

# universal.yml
prose: [summary, findings]
```

The effective set is `{description} ∪ universal ∪ class`. `description` never has to be
listed and naming other keys does not unname it.

**Who this affects.** Any corpus writing prose in a top-level key other than `description`.
Nothing changes for a corpus that does not: absent both declarations the set is
`[description]`, exactly as before.

**What changes when you declare.** `node-too-long` counts more lines, so findings may rise —
this is the number the ceiling was always about. `missing-description` findings fall.
`yidam embed` composes the full prose, so **re-run `yidam index-build`**. An index built
before this embedded a node's label and its edge names. It did not embed what the node said.

`description` has also been dropped from the node schema's `required` list. The check no
longer asks for that key by name. An editor will stop underlining a node that says what it
knows in a field the corpus declared.

### A property can hold prose too

The declaration above reaches a top-level key. Most prose that is not in `description` is not
there. Measured over sixteen corpora and 2,763 nodes: 68.6% hold a nested block scalar. 83% of
that sits under `properties:`. A `method` or a `verbatim` is the node
saying something. Nothing that read prose could see it.

A property now says so itself:

```yaml
# <class>.ont.yml
properties:
  - name: method
    type: string
    prose: true
    description: How the figure was computed.
```

**Who this affects.** Any corpus keeping prose in a property. Nothing changes for a corpus that
flags none: absent means false, exactly as `required:` is.

**What changes when you flag one.** `node-too-long` counts those lines. On one public corpus,
flagging 14 declarations moved it from 58 findings to 94. That is the length those nodes
always were.
`missing-description` stops reporting a node whose substance is a transcription in a property.
And `yidam embed` composes the property, so **re-run `yidam index-build`**. On that corpus the
flag adds 10.4% more prose and rewrites the text of 380 nodes of 694.

**What it does not reach.** Prose under `links:`, and prose nested under a coined top-level
key. Together those are 17% of the nested prose measured. The first belongs to the edge
vocabulary. The second needs a class contract that describes the key. Neither is in this
release.

A baseline holding the old counts still passes, so nothing goes red. It also leaves room for
regressions that nothing will report.

### The `inquiry` kuten is at revision 2, and two bands are gone

`nodes-per-commit` and `median-node-lines` measured how old a repository is, not how it works.
Nothing read them at matched maturity, and every member of the fit exits both bands by ageing.
One left both within six hours of the fit that used it.

**Who this affects.** Any repository holding `inquiry`. Nothing is broken and nothing gates.

**What changes.** `kuten check` reports three findings where it reported five. The `AGENTS.md`
block loses its **Shape** line. The two numbers are still measured and still in the report; no
band judges them.

**The repair.** Re-vendor, then record a superseding decision:

On a later pin, this ref moves you back. Use the newest `cli/v*` tag instead.

```sh
YIDAM_REF=v0.5.0 mise run yidam-vendor-update
```

Until you do, `doctor` warns that your record names revision 1 and the vendored profile is at 2.
That is the revision model working, not a fault.

### `kuten check` rows read in one unit, and a divergent row says which side

A row read `declared 0.12–0.27  measured 12%` — two halves of one comparison, in two units.
Worse, `12%` is inside `0.12–0.27` when you convert it, and the row was reporting divergence.

**Who this affects.** Anyone reading `kuten check`, and any consumer parsing its JSON.

**What changes.** Bands render in the value's unit: `declared 12%–27%`. Shares carry a decimal:
`measured 11.9%`. A divergent value names the side it fell on: `11.9% (below 12%)`.

**Why the last one.** The verdict compares a float and the display was rounded. So a divergent
row could show a number that reads as inside its own band. Precision alone cannot close that;
naming the side can.

## cli/v0.10.0

### A corpus can declare what its practice is aimed at

`yidam kuten` is new. A kuten declares what this corpus's work is **for**, as the ontology
declares what it is *about*.

It ships as vendored prelude and carries a revision. A decision record adopts it. Holding
none is a supported state, and it reports as one.

**Who this affects.** Every repository, on its next re-vendor. Nothing changes until you
adopt one.

**The repair.** Nothing is broken. To adopt, re-vendor and then declare:

On a later pin, this ref moves you back. Use the newest `cli/v*` tag instead.

```sh
YIDAM_REF=v0.4.0 mise run yidam-vendor-update
yidam kuten adopt inquiry
```

`adopt` copies the revision out of the vendored profile rather than asking for it. It also
adds the `AGENTS.md` section and fills it, because the scaffold carrying that section is
consumed at genesis.

Where there is no `AGENTS.md` at all, it writes none and says so. It prints the section for
you to paste. `yidam doctor` reports it until a file carries the block.

Then `yidam kuten check` reads your history against what you declared. It writes nothing and
exits zero however far a corpus has drifted.

### `yidam score <range>` reads a session's work

The genesis rubric scores a repository's birth, once. Nothing said whether a *session's* work
was any good.

`score` reports one row per declared criterion, each with the evidence it came from. There is
no overall number: a single score over a range names somebody's session.

Criteria come from the kuten's `rubric` slot, or from the template where no kuten is held. The
report says which, every time.

### `node-too-long` counts the description, and your baseline is now loose

The check counted the whole file — frontmatter, properties and links included — while its own
rationale argues about prose. The two came apart once corpora began recording where their
edges come from.

One derived corpus reported 212 findings, and 207 came from a single class. Its fixed
structure runs 18 lines before a word of prose.

**Who this affects.** Any corpus whose nodes record provenance on their links. Findings fall,
often sharply.

**The repair.** Re-bless after upgrading:

```sh
yidam lint --bless
```

### `lint --commits` can be scoped to the corpus register

A repository with an artifact beside its corpus has two commit registers, and yidam modelled
one. A `feat:` on `web/` was reported as a corpus-vocabulary violation.

Name the artifact's paths and it no longer is:

```toml
[object]
paths = ["web/**", "crates/**"]
```

**Who this affects.** Nobody who leaves the key unset. The default is unchanged.

**One asymmetry, deliberate.** `yidam vocabulary --check` reads a subject line before the
commit exists. It cannot ask git for paths, so it still warns where `lint` now stays quiet.
Its callers are a contributor at a terminal, the VS Code commit box, and the MCP tool
`check_subject`. Tracked as #652.

*Corrected 2026-09-07 (#693): this note first named a commit-msg hook, which this project does
not ship.*

### A citation naming a line is held to what the line says

`lint` now checks `#L42` fragments on prose links, reading the quoted passage against the
lines cited.

**Who this affects.** Repositories whose prose cites files by line number. Most do not.

## cli/v0.9.0

### `serve` refuses a directory that is not a corpus

`yidam serve --mcp` and `serve --mcp --http` now fail at the command when started somewhere
with no `.yidam/` directory, instead of starting and serving an empty corpus.

**Who this affects.** Anyone whose MCP client launches the server from a directory other than
the corpus. That configuration was always wrong and never said so, which is why this is worth
reading rather than merely noting: **the symptom changes from a server that answers every
question with nothing into a server that does not come up.**

The old behaviour was worse than "serves nothing". The handshake for a directory that was not
a corpus was identical in shape to one for a repository bootstrapped an hour ago — `nodes: 0`,
`skills: 0`, `decisions: 0` in both — and the only field that differed, `domain`, was derived
from the directory's own name. An agent had no way to tell "this corpus is empty" from "this
is not a corpus", and the warning that would have said so went to stderr, which an HTTP client
cannot read.

**The repair.** Point the client at the corpus. For a client that starts its servers somewhere
else, pin it:

```json
{
  "mcpServers": {
    "yidam": {
      "command": "sh",
      "args": ["-c", "cd /abs/path/to/my-corpus && exec yidam serve --mcp"]
    }
  }
}
```

The [Claude Code plugin](mcp-server.md#claude-code-as-a-plugin) does this for you and checks
before it spawns.

**What is not affected.** A repository that has been bootstrapped and has nothing written into
it yet is still served. The test is `.yidam/`, not corpus content — an empty corpus is a
legitimate corpus, and saying otherwise to its author is the one thing this change must not
do.

See [#549](https://github.com/goedelsoup/yidam/issues/549).
