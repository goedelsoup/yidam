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
