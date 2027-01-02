### The lint baseline follows a node that moves

An entry of `.yidam/lint-baseline.yml` names its node by path. `yidam rename` used to leave that path. The
finding then failed `yidam lint` as a new one, and its old entry was stale.

`yidam rename`, `yidam migrate class`, `yidam migrate split` and `yidam migrate merge` now edit the entry. It
keeps its `since` and `note`. The rest of the file stays as written. A catalog entry's rename does the same.

- The printed `stage:` line names the baseline when the command edits it. Stage it with the other files.
- A baseline that cannot be read stays as it was, and the report names it.
- A `node:` written over several lines refuses the command. Write it on one line, and run the command again.
- A move between classes can still end a finding or cause one. Run `yidam lint` after it.

No entry needs a change now. One that an earlier rename left behind stays stale until the next
`yidam lint --bless`.
