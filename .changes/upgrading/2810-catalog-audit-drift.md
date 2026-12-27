### `catalog audit` no longer reports `drift`

**The field `drift` is gone from each row of `yidam catalog audit --format json` (#2810).** It has been
null on every row since `cli/v0.27.0`, when a catalog entry stopped storing what cites it.
`format_version` stays `"1"`.

Removed: report field `catalog audit: sources[].drift`, report field
`catalog audit: sources[].drift.citing_not_claimed`, report field
`catalog audit: sources[].drift.claimed_not_citing`. Read `sources[].cited_by`, which names the nodes
that cite the entry.

**What to do.** Nothing, unless a program of yours requires the key to be there. A script that reads
`.sources[].drift` with `jq` still gets null. The VS Code extension works with or without it.
