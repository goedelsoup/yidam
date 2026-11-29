### `search_sources` and `resolve_source` carry the pack's licence

**Both MCP tools now return `licence`, the pack's `[licence]` table or `null` (#1802).**

The MCP contract is now 0.40.0.
The table has the shape `yidam source list --format json` gives it.
It appears once per answer, not on each candidate or location.
A `null` says the pack states no single licence, and nothing about the terms.
Only `legislation-uk` ships a table. The other five packs say why in their manifests.
See [Source packs](source-packs.md#licence).

**What changes for you: nothing, unless a client refuses unknown keys.**
A client validating against the old `outputSchema` should read the new one from `tools.json`.
