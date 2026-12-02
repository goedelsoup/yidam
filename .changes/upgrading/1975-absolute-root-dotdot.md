### An absolute root written with a `..` names the directory it lands on

**An absolute root that holds a `..` is now read as the directory it names (#1975).**

Before, the walk up to a `.yidam/` started from the root as written.
So `--root /work/repo/../side` read the repository at `/work/repo` and exited 0.
`YIDAM_ROOT` set to the same path did the same.
Now the root is normalized lexically first, as a relative root has been since #1967.
A root that names no corpus but passed through a repository is now refused.
A root whose `..` stays inside a repository still walks up to it.
A `..` after a symlink is read lexically, and not as the kernel reads it.
A root printed back is printed normalized, in the JSON `root` and in a refusal.
A `.`, a doubled `/` and a trailing `/` are dropped from it as well.

**What changes for you: an absolute root with a `..` that read a repository it passed through is now refused.**
Check any script that builds a root by joining a `..` onto another path.
