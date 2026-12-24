### `serve --http` warns that a bearer token off loopback travels in cleartext

**The startup banner has a new line (#2697).** With `--token-file` or `YIDAM_SERVE_TOKEN` and a
`--bind` that is not loopback, it says the token is sent in cleartext. A proxy that terminates TLS
in front of the port is what protects it. Nothing else changes, and `--oauth` prints no new line.
