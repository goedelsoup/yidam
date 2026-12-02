### A cache file is an artifact only under its exact digest

**`vault verify` no longer counts a cache file named for a digest plus whitespace (#1928).**

Before, `sha256/f7/<digest> ` with a trailing space was listed as that digest's artifact.
Every reader looks for it without the space, so it was never read.
`vault verify` counted it, warned it `disappeared`, and said `All intact.`
`vault gc` listed it at 0 bytes, and `vault gc --yes` failed to remove it and exited 1.

Now a file is an artifact only when its name is exactly a digest.
`vault verify` names any other such file on a `misnamed` line, quoted, and does not count it.
That line does not change the exit code, as a `misplaced` line does not.
`vault gc` passes over the file and leaves it where it is.

**What changes for you: nothing, unless `vault verify` prints a `misnamed` line.**
Then rename the file to its digest, or delete it.
