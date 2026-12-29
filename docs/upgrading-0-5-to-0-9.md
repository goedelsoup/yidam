# Upgrade notes, 0.5 to 0.9

*The notes of the releases from `cli/v0.5` to `cli/v0.9`.*

[Upgrade notes](upgrading.md) holds the newest releases and lists every older page.

**A note's commands date from its release.** Read
[what to set first](upgrading.md) before you run one from this page.

## cli/v0.9.0

### `serve` refuses a directory that is not a corpus

`yidam serve --mcp` and `serve --mcp --http` now fail at the command when started somewhere
with no `.yidam/` directory, instead of starting and serving an empty corpus.

**Who this affects.** Anyone whose MCP client launches the server from a directory other than
the corpus. That configuration was always wrong and never said so, which is why this is worth
reading rather than merely noting: **the symptom changes from a server that answers every
question with nothing into a server that does not come up.**

The old behaviour was worse than "serves nothing". The handshake for a directory that was not
a corpus was identical in shape to one for a repository bootstrapped an hour ago — `nodes: 0`,
`skills: 0`, `decisions: 0` in both — and the only field that differed, `domain`, was derived
from the directory's own name. An agent had no way to tell "this corpus is empty" from "this
is not a corpus", and the warning that would have said so went to stderr, which an HTTP client
cannot read.

**The repair.** Point the client at the corpus. For a client that starts its servers somewhere
else, pin it:

```json
{
  "mcpServers": {
    "yidam": {
      "command": "sh",
      "args": ["-c", "cd /abs/path/to/my-corpus && exec yidam serve --mcp"]
    }
  }
}
```

The [Claude Code plugin](mcp-server.md#claude-code-as-a-plugin) does this for you and checks
before it spawns.

**What is not affected.** A repository that has been bootstrapped and has nothing written into
it yet is still served. The test is `.yidam/`, not corpus content — an empty corpus is a
legitimate corpus, and saying otherwise to its author is the one thing this change must not
do.

See [#549](https://github.com/goedelsoup/yidam/issues/549).
