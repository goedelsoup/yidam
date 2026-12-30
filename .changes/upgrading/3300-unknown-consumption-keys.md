### `record --fold` keeps a key in `consumption.json` that a later yidam wrote

An older yidam that folded the consumption record rewrote `.yidam/consumption.json`. That dropped
every key it did not know, and committed the loss as a `refresh:`.

`yidam record --fold` now stops with exit code 2 where it has something to write and the file holds
such a key. The message names the keys, and the release to install where `.yidam.toml` names a later
one. Nothing is written or committed, and the calls are still in `.yidam/record/calls.jsonl` for the
next fold.

`yidam record` reads such a file as before. So does a fold with nothing new to count.

If you typed such a key yourself, delete it, commit the file and run the command again.
