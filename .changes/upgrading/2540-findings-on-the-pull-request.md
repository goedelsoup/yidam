### `lint` and `graph-check` findings show on the pull request

**`yidam lint` and `yidam graph-check` take `--format github` and `--format sarif` (#2540).** The
first annotates the file each finding is about. The second writes a SARIF 2.1.0 file.
[The reference](cli-reference.md#findings-on-a-pull-request) says what each finding becomes.

**The scaffold's `ci.yml` now runs both gates with `--format github`.** Both steps are inside the
`YIDAM:CI` region. So `mise run yidam-vendor-update` changes them, and you edit nothing by hand.
The job log is one line per finding now, and no exit code changed.

Three cases need an act of yours:

- **Your README carries a `yidam gates` block.** The block quotes both commands, so it is stale
  after the re-vendor. Run `mise run regen` and commit the result, or `yidam regen --check` fails.
- **Your `ci.yml` has no `YIDAM:CI` markers.** Run `yidam migrate scaffold`, then re-vendor.
- **You run a gate in a job of your own.** Nothing rewrites it. Add `--format github` to its
  `yidam lint` or `yidam graph-check` line. The `yidam` it installs must be this release or newer.

Add nothing for SARIF unless your repository has GitHub code scanning. That upload is a job you
write yourself, and the reference shows the steps.

`release.yml` also runs `yidam graph-check`. It is unchanged, since a tag has no pull request.
