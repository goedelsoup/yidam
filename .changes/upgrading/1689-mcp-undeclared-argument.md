### An MCP tool argument the tool does not declare is refused

**A `tools/call` argument whose name its tool's `inputSchema` does not declare is now a tool error (#1689).**

The MCP contract is now 0.41.0.
Every `inputSchema` says `additionalProperties: false`.
A misspelt `kk` used to be read as absent, so `retrieve` answered with the default `k`.
The error names the argument and the tool: `invalid argument: kk is not an argument of retrieve`.
The name is refused even when its value is `null`, and the tool does not run.

**What changes for you: nothing, unless a client sends a name the schema does not list.**
Such a client should drop the name, or spell it as the schema does.
