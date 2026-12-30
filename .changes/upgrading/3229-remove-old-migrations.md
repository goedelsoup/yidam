### Eight one-time migrations are gone: run them in `cli/v0.38.0` first

A one-time migration is carried for twelve minor releases. These eight reached the end of that window.
`cli/v0.38.0` is the last release that has them (#3229).

**What to do.** Run `yidam doctor --only retired`. If it warns, install `cli/v0.38.0`, run each migration
it names, commit each one, and upgrade again. If it does not warn, there is nothing to do.

A repository that skips them still works. `yidam doctor` and `yidam lint` go on reporting the old shapes,
and three of them can be fixed by hand:

- **A catalog location of kind `doi` or `pmc`.** The finding gives the line to write.
- **A `used-by:` list in a catalog entry.** Delete it.
- **No loop hooks in `.claude/settings.json`.** Copy the two entries that `yidam doctor` links to.

`yidam migrate scaffold` now needs an `--entry`, and writes only what you name. Before, it also marked
`ci.yml` and `CLAUDE.md` and added the hooks.

`yidam doctor`'s `retired` check now also warns about a pin with no `release` field. Every such pin was
written before `cli/v0.27.0`, so it is older than these removals.

Removed: `yidam migrate references`, `yidam migrate findings`, `yidam migrate routes`,
`yidam migrate locations`, `yidam migrate pins`, `yidam migrate used-by`, report field `migrate: lifted`,
report field `migrate: prose_details`, report field `migrate: findings`, report field
`migrate: prose_findings`, report field `migrate: routes`, report field `migrate: claimed`, report field
`migrate: scaffold.files[].absent`, report field `migrate: scaffold.files[].owned`, report field
`migrate: operation = findings`, report field `migrate: operation = locations`, report field
`migrate: operation = pins`, report field `migrate: operation = references`, report field
`migrate: operation = routes`, report field `migrate: operation = used-by`. Use the same commands in
`cli/v0.38.0`.
