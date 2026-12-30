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
