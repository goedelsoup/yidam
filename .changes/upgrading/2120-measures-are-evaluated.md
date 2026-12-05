### A role that names `measures` now needs its script

**`yidam intersect` now evaluates a norm's `measures` script (#2120).**
Before this release, the property was read and ignored, so a missing script went unnoticed.

**What changes for you: nothing, unless a norm in one of your roles names `measures`.**
The value must be a bare file name ending `.glu`, and the file must sit beside `role.toml`.
`intersect run` and `intersect check` refuse the role otherwise, and name the norm.

A binary built without `calculators-gluon` reports the measure as `declined` and does not fail.
A binary built with it writes the norm's `quantities`, and fails a script that breaks the law.
