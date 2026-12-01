### `vault gc` lists what an interrupted push left in a `file://` store

**`yidam vault gc` now reads every `file://` store the repository declares, and lists the `.part` files an interrupted `yidam vault push` left there (#1704).**

This covers a catalog push and a push with `--index`, `--embeddings` or `--bundle`.
A push that fails now removes the temporary it was writing, so only a killed one leaves a file.
Two machines can share a store directory, so the process id in the name proves nothing.
A store temporary over 24 hours old is listed, and `--yes` removes it.
A younger one is counted as possibly in progress, and is left even under `--yes`.
A store that cannot be read is named, and the run exits nonzero.
Stores of any other scheme are never opened.
Output for a repository with no `file://` store, or a clean one, is unchanged.
