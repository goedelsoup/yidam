### An older binary says when a binding is too new for it

**A binding or a collation with an unknown key now names its cause where the pin explains it (#2763).**
The line is the one `.yidam/config.toml` already gets. It names the release to install. It opens the
error where the `release` in `.yidam.toml` is newer than the binary. A role's fixtures get it too.

An unknown word now gets the line as well as an unknown key, in every file that has it. One example is
a `direction` that is neither `same` nor `reversed`.

`yidam intersect diff` compares each binding with the pin at its own commit. Its error opens with that
commit, and the line follows.

The exit code is still 2. A pin that is no newer than the binary changes nothing.
See [Versioning](versioning.md#how-a-derived-repo-adopts-a-newer-one).
