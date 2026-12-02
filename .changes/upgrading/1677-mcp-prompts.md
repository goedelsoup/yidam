### `prompts/list` returns the corpus's skills as prompts

**`yidam serve` now serves one MCP prompt per skill in `.yidam/skills/` (#1677).**

It used to answer `prompts/list` with an empty list, and `prompts/get` was not a method.
Each prompt takes the name of its `yidam://skills/{name}` resource, and the skill's `description:`.
`prompts/get` returns one user message holding the text `resources/read` returns for that skill.
A skill takes no arguments, and a call that passes one is refused with `-32602`.
`initialize` now declares the `prompts` capability.
The plugin's skills are not served, since a derived corpus holds no copy of them.
This change does not move the MCP contract, since `tools.json` is unchanged.
A client that never calls the methods needs no change.
