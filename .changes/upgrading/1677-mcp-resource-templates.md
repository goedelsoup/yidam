### `resources/templates/list` returns the four URI shapes that take a value

**`yidam serve` now answers `resources/templates/list` with four resource templates (#1677).**

It used to answer an empty list.
The four are `yidam://corpus/{class}`, `yidam://corpus/{class}/{name}`, `yidam://skills/{name}` and `yidam://decisions/{name}`.
Each is an RFC 6570 template with a `name`, a `description` and a `mimeType` of `text/plain`.
`resources/read` already took all four shapes, so no URI is new.
`yidam://graph/summary` takes no value, so it stays in `resources/list` and has no template.
The server reads a filled-in value as written and decodes no percent-escape.
This change does not move the MCP contract, since `tools.json` is unchanged.
A client that never calls the method needs no change.
