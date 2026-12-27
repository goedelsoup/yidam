### `yidam-vendor-update` refuses a `YIDAM_REF` that is not a ref

**A `YIDAM_REF` that names a path of the template now fails (#2856).** `YIDAM_REF=yidam` or
`YIDAM_REF=docs` checked out that directory, moved nothing, and vendored the default branch at its
newest commit. The task exited 0. So did a value that git reads as an option, such as `-f`. The task
now exits 1 before it writes anything.

**What to do.** Nothing, if your `YIDAM_REF` is a branch, a tag or a commit. If it was not, look at
the `commit` in `.yidam.toml`. It may be a commit you did not mean to take. Run
`mise run yidam-vendor-update` again with the ref you want.
