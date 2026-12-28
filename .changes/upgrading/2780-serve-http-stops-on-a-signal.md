### `yidam serve --http` finishes its calls before it stops

**This affects what runs the server (#2780).** `SIGTERM` and `SIGINT` ended it at once, and cut off
any call in progress. As process 1 in a container it ignored `SIGTERM`, and was killed 30 seconds
later.

It now takes no new call, answers the calls in progress, and exits 0. It gives them 130 seconds,
and 2 more for the answers to be written. A server with nothing in progress exits at once. A
second signal ends the wait.

While it stops, `/readyz` and a new request to `/mcp` answer `503 stopping`. `/healthz` still
answers `200`. The MCP contract is now 0.67.0, and `stopping` is new in its `transport` section.

**What to do.** Give the server more than 132 seconds before you kill it. The cluster component
now sets `terminationGracePeriodSeconds: 150`, so re-apply it. A manifest of your own needs the
same line, since the default is 30. Under `docker stop`, pass `--time 150`.

A client that reads `503` from `/mcp` as "still loading" should read the code. `loading` is worth
a retry against this server, and `stopping` is not. [Stopping](mcp-server.md#stopping) has the
rest.
