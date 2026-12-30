### `tonpa.lock` and the lint baseline keep a key that a later yidam wrote

An older yidam that rewrote `.yidam/tonpa/tonpa.lock` or `.yidam/lint-baseline.yml` dropped every key it
did not know. Each command that would do so now stops with exit code 2 and names the keys. It also
names the release to install, where `.yidam.toml` names a later one.

- **`yidam tonpa add`, `remove` and `update`** stop before they fetch or delete anything.
- **`yidam tonpa install`** still restores every dependency that the lock already pins. It stops where
  the lock's entries would have to change.
- **`yidam lint --bless` and `yidam lint --resolve`** leave the baseline as it is.

Every command that only reads either file works as before.

If you typed such a key yourself, delete it and run the command again.

Both files are now replaced in one step, as `.yidam/index.lock` is. A command that is killed during the
write leaves the old file whole.
