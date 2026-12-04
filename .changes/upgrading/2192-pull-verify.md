### `vault pull --verify` replaces a damaged cached artifact

**`yidam vault pull --verify` re-hashes each cached artifact before it skips it (#2192).**
A copy whose bytes no longer match its digest is fetched again from its vault.
The fresh copy replaces the damaged one in the cache.
A plain `pull` still counts any cached copy as held, without reading it.

**A damaged copy no vault holds stays in place.**
The run names it and exits non-zero, so you can delete it and file the right bytes again.

**What changes for you: `vault verify` names the new remedy.**
Its error now points at `pull --verify` instead of a manual delete.
A script that matched the old error text needs the new wording.
