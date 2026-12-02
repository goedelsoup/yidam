### `graph`, `graph-check` and `lint` check a link's file under a relative root

**A root written relative to the working directory is now read as the absolute path it names (#1967).**

Before, a link resolved under a relative root could lose a leading `..` and name the wrong path.
A root that climbs, such as `--root ../repo` or `YIDAM_ROOT=../repo`, misread every link this way.
Any other relative root, such as `--root repo` or `--root .`, misread a link that climbs past the working directory.
`graph` and `graph-check` then reported a link to a file that is there as missing.
A link to a missing file read as present when a look-alike sat below the working directory.
`lint` reported the same links as `dangling-edge`.
Now each command answers as it does under an absolute root.
A link climbing into another directory named `repo` now reads as outside the corpus.

A relative root below a repository now walks up to it, as an absolute one does.
Before, `--root .` run from `.yidam/corpus/a` was refused.
A root that names no corpus is now refused from anywhere, as #1000 meant.
Before, `--root ../nothing-here` run inside a corpus quietly read that corpus.
A root written with a `..` after a symlink is read lexically and may now be refused.

The `root` in every JSON report is now absolute when the root was given relative.
So is the path in a refusal that names the root.

**What changes for you: a relative root that read the wrong corpus or none may now succeed or fail.**
Check any script that passes a relative `--root` or reads the JSON `root` as written.
