### MCP tools list an `outputSchema` and return `structuredContent`

**Every `yidam serve` tool now lists an `outputSchema`, and every result carries `structuredContent` (#1677).**

These are fields of MCP revision 2025-06-18. The MCP contract is now 0.39.0.
`structuredContent` holds the same value as the text block, as JSON.
The text block is unchanged, so a client that parses it needs no change.
The server sends both fields on every protocol revision. An older client ignores them.
A tool error carries no `structuredContent`.
In `tools.json`, each tool's required response keys moved from `response.required` to `outputSchema.required`.
A harness that read `response.required` should read `outputSchema.required` instead.
