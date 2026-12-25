### `yidam-core` drops its `graph` module

`find_reachable`, `find_citations` and `GraphEdge` are gone from the Rust, TypeScript and Python SDKs (#2708). No `yidam` command called them, so no command, report or tool changes.

**`yidam-core` 0.25.0 → 0.26.0.** The TypeScript and Python packages go 0.19.0 → 0.20.0.

**What to do.** Nothing, unless your own code imports `yidam_core::graph`. If it does, read `nodes[].links[]` from `yidam graph --format json`, or copy the two functions from 0.25.0. In that report, `classes[].edges` holds what a class declares, and not the links between nodes.
