### A remote whose name has a slash is read

**A branch held only on a remote such as `team/origin` is now found (#2921).** This applies to `ma/*`,
`rigpa/*` and `phase/*` branches. Before, `yidam phases` and `yidam status` left it out. `yidam phase
settle --baseline main` accepted a phase opened from such a position, and `--merge` landed it on `main`.

**What to do.** Nothing, where no remote's name has a slash. Otherwise run `yidam regen`, because the
counts `yidam status` writes may change.
