### `yidam serve --http` answers calls at once

**Nothing to do (#2715).** The server answered one tool call at a time. A call that waited on a
remote service held every other call, for up to 122 seconds.

It now answers each connection's call beside the others. A `get_node` is answered while a
`propose` or a `retrieve` waits on a remote that never answers.

`propose` and `doubt` still run one at a time. A read sent while one of them runs does not wait.
It answers from the corpus as it was before the write. A read sent after the write was answered
reads what it wrote, as before.

A client that sent a read beside its own `propose` used to get the corpus after the write. It may
now get the one before. Wait for the `propose` to answer first.

`[serve] record` lines are appended as calls finish, which is no longer the order they arrived in.
[Calls at once](mcp-server.md#calls-at-once) has the rest. The stdio server is unchanged.
