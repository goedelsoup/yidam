### `yidam gates run` is the whole gate, from any CI

**`yidam gates run` runs every gate yidam gives a derived repository (#2542).** It runs
`private-paths`, `graph-check`, `lint` and `regen`, and names each one that failed. It needs git
history and `yidam`, and no GitHub.
[The reference](cli-reference.md#the-gates-from-any-ci) says what a CI on another forge must provide.
Yidam still ships a workflow for GitHub alone.

**The scaffold's `ci.yml` calls it, one step per gate.** The steps keep their names, their
annotations and their verdicts. They are inside the `YIDAM:CI` region, so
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
