### `vault gc --damaged` deletes the cached copies whose bytes are wrong

**`yidam vault gc --damaged` re-hashes every cached artifact (#2198).**
It lists each copy whose bytes do not match its digest, whether this repository names it or not.
With `--yes` it deletes those copies, and nothing else.
Orphans and interrupted writes are left for a plain `gc`.

**It is the remedy for a damaged copy no vault holds.**
`pull --verify` replaces a damaged copy a vault holds.
A copy recorded `vault: none` has no such source, and plain `gc` keeps it because the corpus names it.
After the delete, file the right bytes again with `yidam vault put`.

**What changes for you: `vault verify` names the new remedy.**
Its error now points at `gc --damaged --yes` where it said to delete by hand.
`pull --verify` says the same for a damaged copy recorded `vault: none`.
A script that matched the old error text needs the new wording.
