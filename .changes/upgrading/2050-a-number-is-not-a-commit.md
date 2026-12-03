### A number after "at" is no longer read as a commit

**`prose-commit-unpinned` no longer reports a decimal number that resolves nowhere (#2050).**

"Gauged at 04187100" names a stream gauge, not a commit.
A token of digits only, found in no repository, is now left alone.
A site number, a FIPS code or a compact date no longer needs rewording.

**What changes for you: nothing to do.**
A token with a letter `a` to `f` that resolves nowhere is still reported.
A number that resolves in a `path` dependency is still reported, with its owner.
Prose reworded to avoid the warning can stay as it is.
