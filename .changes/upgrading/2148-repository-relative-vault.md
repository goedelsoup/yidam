### A vault can live inside the repository

**A `file:` vault url with no slashes names a directory inside the repository (#2148).**

`url = "file:vault"` names `vault/` beside `.yidam/`, in every copy of the repository.
The path is read from the repository root, not the working directory.
A path that leaves the repository with `..` is refused.
`file:/path`, one slash short of absolute, is refused rather than guessed at.
A cluster run refuses a relative vault, because a pod mounts its vault at an absolute path.
`yidam vault list` shows the absolute path the url resolved to.
