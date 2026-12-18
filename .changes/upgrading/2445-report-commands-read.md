### Report commands only read, and `yidam regen` is the one writer

**`yidam status` and the other REGEN generators no longer write their block when run (#2445).**
That covers `status`, `open-questions`, `corpus-index`, `catalog-audit` and `index-status`.
It covers the five `-index` and `-status` commands, `gates` and `routes`.
It covers `decisions-log`, `practice`, bare `kuten`, and `count` and `signal` with no argument.

Each one prints its report as before and leaves the file alone.
A block it finds stale is named on stderr, with the command that refreshes it.

`yidam regen` writes every block, and `yidam regen <name>` writes one generator's.
`--check`, `--commit` and `--fold` take the name too.
A script that ran `yidam status` to refresh the README should run `yidam regen status`.
`yidam regen --check` and `mise run regen` are unchanged.
