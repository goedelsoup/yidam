### A file a later yidam wrote is not overwritten

Three files hold a format number that no earlier release checked. An older yidam read a later
format as its own, and wrote over it. Each is now left as it is.

- **A phase record, `.yidam/phases/<slug>.yml`.** `yidam phase run` and `yidam phase settle` stop
  with exit code 2. `yidam phases` prints a warning that names the record, and lists the phase
  without it.
- **The session ledger, `.yidam/loop/session.ledger`.** `yidam cycle --record` records the round and
  says that it was not counted. A new session renames the ledger and opens its own.
- **An export's `.yidam-export.json`.** `yidam export` stops with exit code 2 and writes nothing.
  `--force` does not change that.

Each message gives the format found and the format this release reads. It also names the release to
install, where `.yidam.toml` names a later one.

You have nothing to change. All three files keep the format they had.
