### `serve --http` accepts an identity provider's access tokens

**`serve --mcp --http --oauth <file>` verifies OAuth access tokens and names each caller (#427).**
yidam is the resource server only. It never issues a token.
The file names the issuer, its key set, and this server's URL as the token's audience.
The server publishes `/.well-known/oauth-protected-resource`, and a `401` points at it.
`[serve.oauth.authors]` in `.yidam/config.toml` maps a token's `sub` to a committer.

**What changes for you: nothing, unless you pass `--oauth`.**
A static token still works as before, but not beside `--oauth`; the pair refuses to start.
`[serve] act` stays refused off loopback; its refusal now says what is still missing.
