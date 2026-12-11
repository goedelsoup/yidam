### A dependency's index rows can be reported stale

**`index-status`, `status`, `doctor` and `retrieve` now say when a dependency's rows are stale (#2349).**
They used to measure this corpus's files alone, so `tonpa update` left the index reported current.

**`index-status --format json` carries `stale_dependencies`.**
Each entry names a dependency and a reason: `behind`, `not_indexed`, `uninstalled` or `unrecorded`.
`stale_nodes` keeps its meaning.

**What changes for you: run `yidam embed && yidam index-build` on a corpus with dependencies.**
An index built before this release cannot say which pin its dependency rows came from.
Until you rebuild, each installed dependency is reported `unrecorded` or `not_indexed`.
