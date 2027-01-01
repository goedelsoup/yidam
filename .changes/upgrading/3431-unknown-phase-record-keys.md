### `phase run` keeps a key in a phase record that a later yidam wrote

An older yidam that ran a phase rewrote `.yidam/phases/<name>.yml` on the phase's branch. That dropped
every key it did not know. The released 0.39.0 still does.

`yidam phase run` now stops with exit code 2 where it has something to record and the record holds such
a key. It stops before the first step, so no step runs and nothing is committed. The message names the
keys, and the release to install where `.yidam.toml` names a later one.

`yidam phases`, `yidam phase run --dry-run` and `yidam phase settle` read such a record as before. So
does a run of a phase whose steps are all recorded.

If you typed such a key yourself, delete it, commit the file and run the command again.
