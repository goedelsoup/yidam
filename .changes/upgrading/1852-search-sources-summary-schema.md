### `search_sources` lists a `summary` its answers fit

**The `outputSchema` of `search_sources` now types `candidates[].summary` as an object or `null` (#1852).**

The MCP contract is now 0.40.1.
The schema said a string, and a build with source transforms answers the describe as an object.
The object is `{name, type, date, description, by}`, as the tool's notes always said.
A client that validates `structuredContent` refused every described candidate until now.
The answers themselves are unchanged.

**What changes for you: nothing, unless a client froze the old `outputSchema`.**
Such a client should read the new one from `tools.json`.
