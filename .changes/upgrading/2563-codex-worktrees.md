### A detached worktree can be set up in one line, and can start a phase

**`mise run worktree-setup` makes a fresh git worktree usable (#2563).** It copies the pinned
`yidam`, the dependencies and the embedding model from your main checkout. What is not there, it
builds or fetches. The task arrives with `mise run yidam-vendor-update`, and nothing runs it unless you do.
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
