### The MCP contract now covers what `serve --http` answers before a tool

**The MCP contract is now 0.65.0, and `tools.json` has a `transport` section (#2603).** It lists `/mcp`, `/healthz`,
`/readyz` and `/.well-known/oauth-protected-resource`. For each it gives the methods, the statuses
and the refusal codes. Changing any of them now moves the contract version.

**No path, status or code changed.** The words after one code did: `body-unreadable` now opens
with a sentence of its own, before the library's message.

**What to do.** Nothing. If your client reads a refusal's body, match the word before the colon and
not the words after it. The words may change in any release. Response headers are not covered.
