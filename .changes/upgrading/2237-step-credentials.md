### A calculator no longer inherits your credentials

**A step's process no longer sees the caller's credential variables (#2237).**
Before this release, every calculator and elector inherited the whole shell environment.
That handed vendored code your cloud keys and every pack token.

**What changes for you: nothing, unless a calculator read one of these variables.**
`yidam run`, `cluster` and `dispatch` now remove every `AWS_*`, `YIDAM_VAULT_*` and `YIDAM_INDEX_*` variable.
They also remove `YIDAM_SERVE_TOKEN` and each installed pack's `auth` variable.
A calculator that fetched data with them now fails or sees nothing.
The repair is to commit that data and list it in the step's `reads`.
