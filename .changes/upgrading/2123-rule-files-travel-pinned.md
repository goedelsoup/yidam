### A rule corpus can be a pinned or bundled layer

**`yidam intersect` now reads a rule layer from a pinned path dependency or a fetched bundle (#2123, RFC-0079).**
Before this release, only a live path dependency could be a layer.

A pinned path now carries the sibling's `.yidam/roles/` into `.yidam/tonpa/<name>/roles/`.
`tonpa.lock` hashes each role in a `[package.roles]` table.
`tonpa verify` names a role whose installed files moved.
A bundle now carries `roles/`, and an older CLI skips that entry.

**What changes for you: pin your CLI at this release if you pin a rule corpus.**
An older CLI rewrites `tonpa.lock` without the role hashes.
`intersect run` then refuses the layer until `yidam tonpa install` locks them again.
A bundle built before this release has no `roles/`, so rebuild it to use it as a layer.
