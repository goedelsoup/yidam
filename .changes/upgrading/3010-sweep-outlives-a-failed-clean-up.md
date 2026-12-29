### `cluster land --drafts` goes on when a scratch clone cannot be removed

**Nothing to do (#3010).** The sweep makes a scratch clone for each draft and removes it. When one
removal failed, that draft and every draft after it were left for the next sweep. The command then
exited with an error.

Each draft now has a clone at a path of its own. A failed removal prints a warning on stderr and
changes no outcome. The draft lands or is refused as it would have been, and so do the rest.

The failure seen came from git itself. `git fetch` starts `git maintenance` in the background,
which could write into the clone during the removal. The sweep now turns that off for its clones.
