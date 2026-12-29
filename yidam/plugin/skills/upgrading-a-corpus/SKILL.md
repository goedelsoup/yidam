---
name: upgrading-a-corpus
description: Use when a yidam repository, one with a .yidam/ directory, is behind the template it was derived from, or an upgrade note says to run a migration. Re-vendoring the prelude and migrating the data are two acts with two commits, and the notes that say which migrations are owed are not on disk. Runs the CLI, since no tool of the server performs either. Triggers on "upgrade yidam", "re-vendor", "the template clock is due", "behind the template", "yidam migrate", "upgrade notes", "a new release came out", "doctor says the pin is old".
---

# Upgrading a corpus

A corpus carries two things that move at different speeds: the prelude vendored under
`.yidam/.vendor/`, and its own data (ontology, nodes, catalog). A release changes the first for
you and tells you, in prose, what it needs of the second. The upgrade is those two steps in that
order, each its own commit, with the notes read in between.

Nothing here is a tool call. The server reads the corpus; it has no act that rewrites one.

## Orient: how far behind, and since when

`yidam due` reports the template clock: how many releases the origin has cut past the pin. It
reads the release pinned in `.yidam.toml`, the `cli/vX.Y.Z` the corpus was last vendored at, and makes one
bounded `git ls-remote`. It exits zero however much is due. `mise run yidam-vendor-status` says
the same from the pin's side.

Write the pin down before anything moves. It is the lower bound for the notes you read next.

## Read the notes before running anything

`docs/upgrading.md` in the template is the page: one section per release, each saying what
changes for a setup that worked yesterday and the repair. It holds the newest releases, and links
the pages beside it that hold the older ones. It is **not vendored**, so a corpus
does not have it on disk. Read it on the docs site, or in a template checkout, from the section
after your pin to the one you are taking.

Every note between the two applies, not only the newest. A migration named three releases ago is
still owed if the corpus skipped that release.

`.changes/upgrading/` in the template holds notes staged for a release not yet cut. They matter
only when taking `YIDAM_REF=HEAD`; a tagged release has already filed its notes into the page.

Tell the person what the notes ask before acting. Most releases ask nothing.

## Re-vendor, then commit it alone

A pin older than `cli/v0.19.0` holds an older task: the bare command below takes unreleased main
and refuses nothing. There, run `YIDAM_REF=<tag> mise run yidam-vendor-update` with the newest
`cli/v*` tag. A `.yidam.toml` with no release key may be that old, so treat it the same.

```
mise run yidam-vendor-update
```

It takes the newest `cli/v*` release and rewrites `.yidam/.vendor/prelude/` and `.yidam.toml`;
`corpus/` and the domain's own files stay. `YIDAM_REF=<tag>` names another release. An older one
is taken, and the task prints a line that starts `note:`. A repository
pinned ahead of the newest release (with `YIDAM_REF=HEAD`) is refused a silent step backwards;
the message names both ways out. The task does not commit. It prints the `git add` and a subject
whose verb is `vendor:`.

Review the diff, then commit it by itself. A re-vendor mixed with a migration cannot be reverted
as either.

## Migrate, one note at a time

For each migration a note names, in the order it names them:

```
yidam migrate --dry-run <subcommand>
yidam migrate <subcommand>
```

`yidam migrate --help` lists the subcommands. Read the dry run: it prints each edit, and what it
**refuses** or leaves alone, which is often the part the person has to decide. A migration does
not stage or commit either. It prints a `git add` line and the subject, whose verb is `migrate:`.
Run the first, then commit each migration on its own.

Three traps:

- **A scaffold's regions are the re-vendor's to rewrite.** `yidam migrate scaffold` wraps the CI
  jobs and `CLAUDE.md` sections a re-vendor owns. A step the corpus added inside one is replaced
  by the next re-vendor, so read the dry run for files that were edited by hand. `CLAUDE.md` is
  Claude Code's file, and its region only imports `AGENTS.md`. Antigravity and Codex read
  `AGENTS.md` itself, which a re-vendor does not rewrite.
- **Hook files are wired once.** A re-vendor does not touch them. `yidam migrate scaffold` wires
  `.claude/settings.json` for Claude Code. It wires `.agents/hooks.json` for Antigravity with
  `--entry antigravity-hooks`, and `.codex/hooks.json` for Codex with `--entry codex-hooks`. It
  does not merge into hooks you wrote; it prints what to add.
- **A class rename is not a find-and-replace.** `yidam migrate class <old> <new>` rewrites the
  definition, the directory and every edge into it as one event. Editing by hand puts every
  instance in violation until each is fixed.

## Verify, and do not silence what appears

Run `yidam doctor`, `yidam graph-check` and `yidam lint`, then `yidam regen --check`. A re-vendor
adds checks, and a corpus that was clean may now report findings that were always true. Report
them. Do not bless them into the lint baseline, or delete the claim that raised one, to turn the
run green.

## Where the reasoning is

[Upgrade notes](https://goedelsoup.github.io/yidam/upgrading/) for the notes themselves, and
[the CLI reference](https://goedelsoup.github.io/yidam/cli-reference/) for what each migration
does. `VERSIONING.md` in the template says what each layer's pin means.
