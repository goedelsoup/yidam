### A ChatGPT citation opens its node, once you publish a web export at the base

**`yidam export --format web` now writes a file at each node's address (#2566).** The address is
`node/<class>/<name>`, which `serve --mcp --profile openai` already cites and `export --format rdf`
already names. Before, no yidam command served anything there.

**If you set `public_base` or `--public-base`:** export again, and publish the site at that address.
Your addresses have not changed. If something of your own already answers them, do nothing.
[The guide](mcp-server.md#as-two-tools-for-chatgpt-deep-research) has a worked example. It also says
what to set when you deploy only the MCP endpoint.

**One address was wrong and is corrected.** A class named `skill`, `catalog`, `crate`, `decision` or
`issue` had its nodes cited without the `node/` part. RDF subjects were already right.

The page now names the commit it was written from. It says when files had changed since.
