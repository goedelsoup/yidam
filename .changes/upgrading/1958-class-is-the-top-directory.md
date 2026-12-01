### A node's class is the first directory under the corpus

**A node below its class directory is now that class, and `lint` checks a node's `class:` against its path (#1958).**

Before, `.yidam/corpus/gage/sub/outlet.yml` was the class `sub`, the directory holding it.
No `query` anchor reached it, `*` included, and `lint` held it to no class.
Now it is a `gage`, as its top directory says, and its id is still `gage/sub/outlet`.
`query`, `embed`, `due`, `lint` and the exports read the class this way.
`graph` and `status` still read the `class:` field.

The new check `class-directory-mismatch` is an error.
It reports a node whose `class:` names a declared class other than its top directory.
`unknown-class` and `missing-class` still report a field that is undeclared or absent.

**What changes for you: run `yidam lint`.**
A nested node is now held to its class's required properties, and may newly fail.
Move a misfiled node, or correct its `class:` field.
An index built before this still answers queries, but no longer narrows a remote search by class.
Run `yidam embed` and then `yidam index-build` once to restore that.
