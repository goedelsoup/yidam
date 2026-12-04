### `[object] paths` takes `!` exceptions

**A glob in `[object] paths` that starts with `!` gives what it covers back to the corpus (#2078).**

Before, the register could not leave out one directory inside the artifact.
A run that commits derived files into the site meant listing every other part of the site by hand.
Now `paths = ["web", "!web/src/feeds"]` says the site is artifact except its feeds.
An exception wins in any order, and nothing beneath it can be claimed back.
A capability may declare `writes` inside an exception.
A `writes` glob reaching the rest of the artifact is still refused.

**What changes for you: nothing to do.**
A repository that hand-listed its artifact to carve out a directory can collapse the list.
Doing so moves commits between registers, so `kuten check` and `practice` may read differently.
