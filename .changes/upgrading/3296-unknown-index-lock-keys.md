### `vault push` keeps a key in `index.lock` that a later yidam wrote

An older yidam that pushed an index, embeddings or a bundle rewrote `.yidam/index.lock`. That dropped
every key it did not know.

`yidam vault push --index`, `--embeddings` and `--bundle` now stop with exit code 2 where the file would
have to change. The message names the keys, and the release to install where `.yidam.toml` names a later
one. The artifact is not sent, and `--dry-run` stops in the same way.

`yidam vault pull` reads such a file as before. So does a push of something the file already records.

If you typed such a key yourself, delete it and run the command again.
