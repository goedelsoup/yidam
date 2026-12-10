### `vault pull`, `status`, `materialize`, `push` and `verify` take a selection

**Each catalog form of these five commands now takes targets and filters (#2399).**
A target is a sha256, or a catalog entry named by its slug or path.
`--media-type` keeps one type, or `type/*` for every subtype.
`--readings` keeps only readings, and `--no-readings` keeps only the bytes the records name.
[Selecting artifacts](cli-reference.md#selecting-artifacts) describes them.

**What changes for you: `vault materialize --entry` refuses a name that matches nothing.**
Before, it placed nothing and exited 0.
Now it exits nonzero and names the target, as every other selection does.
A script that relied on the silent case must check the entry exists first.

`push --artifact` and `materialize --entry` stay, each read as one more target.
A selection beside `--index`, `--embeddings` or `--bundle` is refused.
`vault verify` given digests alone still needs no repository.
