### The pin's `template` field is gone, and the template has no tags of its own

**`.yidam.toml` no longer gets a `template` field (#2593).** Nothing to do. A pin that has one
still loads, and every other field keeps its meaning.

The field goes at your second re-vendor, not your first. `mise run yidam-vendor-update` runs the
task your repository already holds, and that task writes the field once more. It also installs the
task that does not.

**A script that read `template` should read `release`.** `release` names the `cli/vX.Y.Z` release
the pin installs. `yidam doctor` and `mise run yidam-vendor-status` now print it where they printed
`template`.

**No new `v*` tag will be cut.** The series ended at `v0.26.0`. Its 28 tags stay, so
`YIDAM_REF=v0.2.0` still works. A change to the prelude now arrives in a `cli/v*` release and takes
its version. See [versioning](versioning.md#layer-1--template).
