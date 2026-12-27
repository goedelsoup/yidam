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
